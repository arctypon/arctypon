# Research Card：Asterinas OSDK（arctypon 工具鏈 / gate.sh 進化參考）

- 日期：2026-11-22
- 狀態：research（**工具鏈層參考**；與 `asterinas_user_mode.md`（OSTD 函式庫層）互補）
- 來源：osdk/README.md、osdk/Cargo.toml（v0.19.0）、book/src/osdk/{guide/why.md,
  guide/run-project.md, reference/manifest.md}（2026-11-22 抓取）
- 標籤：osdk, cargo-subcommand, kernel-toolchain, qemu-integration, scheme-manifest,
  arctypon-gate-reference
- 授權註記：⚠️ MPL-2.0（file-level copyleft；設計可自由參考）
- 關聯卡：asterinas_user_mode（OSTD 層）、nonos_microkernel、rule_card_determinism
  （重放測試）、AGENTS.md SOP（gate.sh）

## 0. 直接結論

**🎯 OSDK = 「把 kernel 開發體驗提升到 Rust application 開發體驗」的 cargo 子命令工具鏈**

| 維度 | OSDK（cargo-osdk） | arctypon 現狀 | 進化方向 |
|---|---|---|---|
| **形式** | `cargo osdk <cmd>`（cargo 子命令） | `./gate.sh`（shell 腳本） | `cargo arctypon <cmd>` |
| **Manifest** | `OSDK.toml`（含 scheme 繼承） | 無（Cargo.toml + 紅線卡） | `ARCTYPON.toml`（scheme = 環） |
| **測試** | `cargo osdk test`（boot VMM 跑 kernel-mode 單元測試） | 重放測試（seed → state hash） | 環感知測試 + 重放門禁 |
| **除錯** | `cargo osdk debug`（GDB remote） | 無標準化 | `cargo arctypon debug --ring sim` |
| **Profiling** | `cargo osdk profile`（inferno flamegraph） | 無 | 確定性 profiling（tick-based） |

**採用政策**：
- ✅ **工作流設計全面借鑒**：new/build/run/test/debug/check/clippy/doc/profile 八命令矩陣
- ✅ **scheme 繼承系統 → arctypon 三環**：`[scheme."core"]` / `[scheme."sim"]` / `[scheme."prod"]`
- ✅ **QEMU 整合模式**：log_file（panic/coverage 偵測）+ with_daemons（host 進程生命週期綁定）
- ⚠️ 不直接依賴 cargo-osdk（它綁定 OSTD/framekernel）；參考其設計自製 `cargo-arctypon`

## 1. OSDK 概覽

### 1.1 關鍵技術事實
- **crate 名**：`cargo-osdk` v0.19.0（與 Asterinas kernel 同版號）
- **授權**：MPL-2.0
- **edition**：2024
- **定位**：OS Development Kit——framekernel 架構的專案管理工具
- **類比**：「Much like Cargo for Rust projects, cargo-osdk enables building,
  running, and testing projects conveniently」
- **平台限制**：README 稱僅支援 x86_64 Ubuntu（工具鏈層限制，非架構限制）

### 1.2 八命令矩陣

| 命令 | 功能 | arctypon 對應需求 |
|---|---|---|
| `new` | 建立 kernel 或 library 專案 | `new --actor`（actor crate 脚手架） |
| `build` | 編譯專案與依賴 | 三環 build（core/sim/prod） |
| `run` | 用 VMM（QEMU）啟動 kernel | `run --ring sim`（確定性模擬） |
| `debug` | GDB remote 除錯 | `debug --ring sim` |
| `test` | **boot VMM 跑 kernel-mode 單元測試** | 重放測試 + 環感知測試 |
| `check` | 分析 package 回報錯誤 | gate.sh 靜態層 |
| `clippy` | lint | gate.sh clippy 層 |
| `doc` | 建文件 | explain_cards 自動化輔助 |
| `profile` | flamegraph（inferno） | tick-based 確定性 profiling |

### 1.3 依賴面（cargo-osdk 自身）
cargo-osdk 依賴（值得注意的選擇）
├── linux-bzimage-builder（path dep，OSTD 的 bzImage 打包器）
├── clap 4（CLI derive）
├── rustix 1.0（std+process feature）← host 端 syscall 走 rustix
├── syn 2 + quote（解析 #[ostd::main] 判定 project_type）
├── inferno（flamegraph 生成）
├── indicatif（進度條）
├── signal-hook（daemon 生命週期：SIGTERM→5s→SIGKILL）
├── toml（preserve_order feature）← manifest 解析
├── tempfile / which / whoami / rustc_version
└── rev_buf_reader（反向讀 log 找 panic）


**洞察**：OSDK 自身是**純 host 端工具**——它用 rustix（與 arctypon host 環選型一致）、
syn 做 macro 偵測、rev_buf_reader 做 serial log 反向掃描。這證明「kernel 工具鏈」
本身可以是安全 Rust + 標準 host crate 的普通應用。

## 2. Why OSDK：四大痛點（對照 arctypon 紅線的存在理由）

| # | 痛點（book/src/osdk/guide/why.md 原文要旨） | arctypon 的對應解答 |
|---|---|---|
| 1 | **從零寫 kernel 難**：no stack/heap/threads/stdio，只有 no_std 與架構細節 | OSTD 式分層（`ostd_soundness`）+ explain_cards 界定邊界 |
| 2 | **OS crate 跨專案難重用**：每個 kernel 自己的 DMA API flavor，driver 無法移植 | explain_cards/crates 作為共享知識層；ABI 層狹窄介面 |
| 3 | **單元測試難**：monolithic kernel 測試一片＝boot 整個 kernel；「以整合測試的代價做單元測試的事」 | **host sim 環確定性模擬**：無需 boot，(seed, inputs) → state hash 逐位元重放 |
| 4 | **unsafe 難避免**：page tables/context switch/interrupts 必須 unsafe | OSTD 封裝 unsafe 為 safe APIs；TCB 極小化 |

**關鍵對照**：痛點 3 是 OSDK 與 arctypon 路線分歧點——
- OSDK 解法：**boot VMM 跑 kernel-mode 單元測試**（仍是整合測試代價，但自動化）
- arctypon 解法：**host sim 環在 user space 跑確定性狀態機**（真正單元測試代價，
  且重放可逐位元驗證）——這是 arctypon 三環設計相對 OSDK 的**結構性優勢**

## 3. OSDK.toml Manifest（scheme 繼承系統）

### 3.1 結構總覽

```toml
project_type = "kernel"              # 或 "library"；預設由 #[ostd::main] 推斷
supported_archs = ["x86_64", "riscv64"]

[build]                              # 編譯階段
features = ["no_std", "alloc"]
profile = "dev"
strip_elf = false
encoding = "raw"                     # raw | gzip | zlib（kernel 自解壓）

[boot]                               # 啟動階段
method = "vmm-direct"                # vmm-direct | grub-rescue-iso | grub-qcow2
kcmd_args = ["SHELL=/bin/sh"]        # kernel command line
init_args = ["sh", "-l"]             # init process args
initramfs = "path/to/it"

[grub]
boot_protocol = "multiboot2"         # linux | multiboot | multiboot2
display_grub_menu = false

[qemu]
path = "path/to/qemu"
args = "-machine q35 -m 2G"          # 禁止 -kernel/-initrd（與 OSDK 衝突）
log_file = "qemu.log"                # ← panic/coverage 偵測來源
with_daemons = [{ path = "...", args = [] }]  # ← host 進程綁定 QEMU 生命週期

[run]                                # run 子命令覆寫
[run.build] / [run.boot] / [run.qemu]
[test]                               # test 子命令覆寫
[test.build] / [test.boot] / [test.qemu]

[scheme."custom"]                    # 自訂 scheme（繼承 default scheme）
[scheme."custom".build] / [scheme."custom".run] / [scheme."custom".test]

3.2 Scheme 繼承規則（三層 fallback）
選定 scheme <s> 執行 action（如 test）時，key 的解析順序：
1. scheme.<s>.<action>.<key>        （scheme 的 action 層）
2. scheme.<s>.<key>                 （scheme 的通用層）
3. <action>.<key>                   （default scheme 的 action 層）
4. <key>                            （default scheme 的通用層）
5. 預設值 或 error

對 arctypon 的啟示：這正是三環配置需要的繼承模型——
# 假想的 ARCTYPON.toml
project_type = "kernel"

[build]
features = ["no_std"]

[scheme."core"]                      # core 環：no_std + 確定性
[scheme."core".build]
features = ["no_std"]
no_std_assert = true                 # 自訂鍵：gate 檢查禁 std

[scheme."sim"]                       # host sim 環：確定性模擬
[scheme."sim".test]
replay_seeds = [0, 1, 42]            # 自訂鍵：重放門禁 seed 列表
state_hash_assert = "bitwise"        # 自訂鍵：逐位元比對

[scheme."prod"]                      # host prod 環：真實 I/O
[scheme."prod".run]
qemu_args = "-machine q35 -m 2G"
log_file = "serial.log"

[scheme."wasm"]                      # WASM guest 環
[scheme."wasm".build]
target = "wasm32-unknown-unknown"

3.3 project_type 推斷（macro 偵測）
使用 #[ostd::main] → kernel
否則 → library
實作：cargo-osdk 用 syn 解析源码 偵測 macro（非 build script hack）
對 arctypon 的啟示：#[arctypon::actor] macro 可作為 actor crate 的偵測錨點，
讓工具鏈自動區分 actor crate / library crate / host crate。

4. QEMU 整合的三個成熟模式
4.1 log_file：panic / coverage 偵測
[qemu]
args = "-serial file:qemu-serial.log"
log_file = "qemu-serial.log"
OSDK 只讀 log，不負責建立（QEMU 自己寫）
用途：偵測 kernel panic、讀取 coverage 資料
實作細節：用 rev_buf_reader 反向掃描 log（從尾找 panic）
arctypon 借鑒：gate.sh 的 prod 環測試應採用 serial-log 反向掃描偵測 panic，
而非依賴 exit code。

4.2 with_daemons：host 進程生命週期綁定
生命週期契約：
├── QEMU 啟動前：daemon 啟動，等 1 秒
├── QEMU 運行中：daemon 異常退出 → OSDK 終止 QEMU 並報錯
├──                daemon 正常退出 → reap，不中斷
└── QEMU 退出後：SIGTERM → 5 秒 → SIGKILL（process group）
約束：daemon 必須前台運行（禁止 fork 到背景）
arctypon 借鑒：host prod 環測試需要 host 端配套進程（如 mock network endpoint、
time server）時，採用此生命週期契約，避免 orphan process 污染 CI。

4.3 boot method 三選
method
用途
vmm-direct
QEMU 直接載入（開發預設，最快）
grub-rescue-iso
產出可開機 ISO（真實硬體測試）
grub-qcow2
產出 qcow2 磁碟映像
arctypon 借鑒：三環對應三種產物——sim（user-space binary）、prod-vm（vmm-direct）、
prod-hw（ISO/qcow2）。
5. 測試模型對照（OSDK vs arctypon）
維度
OSDK test
arctypon 重放測試
執行環境
boot VMM（QEMU）跑 kernel-mode 測試
host sim 環 user space
代價
整合測試級（每測試 boot 一次 VM）
單元測試級（process 內跑狀態機）
確定性
不保證（VM 時序、中斷）
保證（tick 傳參、禁 std::time）
重放驗證
無內建
(seed, inputs) → state hash 逐位元
選擇性執行
cargo osdk test foo
應支援 cargo arctypon test --actor foo
失敗診斷
serial log 反向掃描
state hash diff + tick trace
結論：arctypon 不應複製 OSDK 的 VMM-boot 測試模型；
應保留「sim 環 user-space 重放」作為主門禁，僅 prod 環硬體驗證借用 OSDK 的
QEMU 整合模式（log_file + with_daemons + boot method）。
6. 紅線交叉檢查
紅線
OSDK 設計
確定性
⚠️ OSDK 本身不保證（VMM 時序）；arctypon 借用時須隔離於 prod 環
穷尽解构
✅ scheme fallback 是顯式三層規則（非萬配）；可對照實作
擴展安全
✅ manifest 白名單：qemu args 禁 -kernel/-initrd（防衝突注入）；
features 僅限 Cargo.toml 已定義者
bak_first
⚠️ OSDK 無備份概念；arctypon 的 cargo-arctypon 必須內建 bak_first 钩子
7. 候選 target_cards
cargo_arctypon_cli_design：設計 cargo arctypon 子命令矩陣
（new/build/run/test/debug/replay/profile，環感知）
arctypon_toml_manifest：ARCTYPON.toml 規範（scheme = 環 + 三層繼承 +
自訂鍵 replay_seeds/state_hash_assert）
gate_qemu_integration：gate.sh prod 環接入 QEMU（serial-log 反向掃描 +
with_daemons 契約）
actor_macro_detection：#[arctypon::actor] 作為工具鏈偵測錨點（syn 解析）
8. 開放問題
cargo-arctypon 應是 cargo 子命令 crate 還是 gate.sh 的 Rust 重寫？（後者保 bak_first 連續性）
scheme 繼承的三層 fallback 是否足夠表達「環 × profile × 架構」三維配置？
重放門禁的 replay_seeds 應放 manifest 還是 CI matrix？（manifest 可本地重現）
OSDK 的 profile（inferno flamegraph）如何確定性化？（tick-based sampling vs wall-clock）
WASM guest 環的 build scheme 是否需要獨立的 toolchain pin（wasm-ld 版本）？
9. 參考
osdk/README.md（命令矩陣、安裝需求、demo）
osdk/Cargo.toml（v0.19.0 依賴面）
book/src/osdk/guide/why.md（四大痛點）
book/src/osdk/guide/run-project.md（build/run/test 工作流）
book/src/osdk/reference/manifest.md（OSDK.toml 全規格 + scheme 繼承規則）
關聯卡：asterinas_user_mode／nonos_microkernel／rule_card_determinism／AGENTS.md SOP