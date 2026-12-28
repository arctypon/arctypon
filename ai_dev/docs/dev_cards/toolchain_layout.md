# Dev Card：雙工具鏈佈局與 rustup override 機制

- 日期：2026-11-20
- 性質：專案內部開發規約（補充 why_ai_dev_need_many_rules.md）
- 來源：https://rust-lang.github.io/rustup/overrides.html（全文核實）
- 關聯：rule_card_rapx（nightly 釘版）、research_cards/ostd_api_tour.md §9、
  research_cards/rust_1_100.md（語義漂移清單）

## 1. 現行佈局（事實）
| 子目錄 | 工具鏈 | 用途 |
|---|---|---|
| `arctypon/crates/` | **stable 1.100** | host 側 crates（abi/types/sim），crates.io 發布面 |
| `arctypon/kernel/` | **nightly-2026-07-21** | OSTD kernel，與 ostd 0.19.0 及 RAPx 釘版一致 |

## 2. rustup 解析優先序（官方核實）
1. `+toolchain` 命令列快捷（`cargo +nightly-2026-07-21 build`）
2. `RUSTUP_TOOLCHAIN` 環境變數
3. directory override（`rustup override set`）
4. `rust-toolchain.toml` 檔案
5. default toolchain
**例外（易錯）**：3 與 4 皆由 CWD **向上.walk 父目錄**發現，** proximity 優先**——
較近的 rust-toolchain.toml 勝過較遠的 directory override。非嚴格 3>4。

## 3. 關鍵治理點：override 不隨 repo 走
- directory override 存於 **rustup home 的 settings.toml**（機器本地）；
  fresh clone／CI／AI agent 完全看不到。
- 對文檔驅動工作流：**committed `rust-toolchain.toml` 是唯一可攜來源**；
  override 僅作本地便利，不得作為規約依據。
- rustup 官方建議：釘版時 **Cargo.lock 也應入版控**。

## 4. 建議落盤（每個子樹各自committed檔）
```toml
# crates/rust-toolchain.toml
[toolchain]
channel = "1.100.0"          # 釘精確版，勿用 "stable"（會浮動）
components = ["rustfmt", "clippy"]
```
```toml
# kernel/rust-toolchain.toml（鏡像 OSTD 上游）
[toolchain]
channel = "nightly-2026-07-21"
components = ["rust-src", "rustc-dev", "llvm-tools-preview", "rustfmt", "clippy"]
targets = ["x86_64-unknown-none"]
```
- components/targets 對 profile/host 為**附加**；channel 與 path 互斥。
- 升級釘版 = 規則變更 → bak_first + log_card + 全套 gate 重跑（同 RAPx 卡程序）。

## 5. 陷阱清單
1. **CWD 決定解析**：`cargo --manifest-path kernel/Cargo.toml build` 從 root 執行
   用的是 **root 的工具鏈**——rustup 看 CWD 不看 manifest 路徑！须 cd 入子樹或 +toolchain。
2. **單一 workspace 無法按 member 分工具鏈**：crates/ 與 kernel/ 須為獨立 workspace；
   若同 workspace，子目錄檔案只在 CWD 位於其內時生效。
3. `RUSTUP_TOOLCHAIN` 環境洩漏（CI export）會蓋過檔案；+toolchain 蓋過一切。
4.  legacy 純文字 `rust-toolchain` 與 `.toml` 並存時**前者勝**（向後相容）；
   TOML 格式需 rustup ≥ 1.23。
5. **兩側 cargo 版本不同 → target/ 佈局不同**（1.100 新佈局 vs 七月 nightly 舊佈局）：
   gate.sh 取 build 產物一律用 **cargo JSON messages**，禁假設 target/ 路徑。
6. "stable" 浮動 → 釘 "1.100.0"；rustup update 不改變釘版行為。

## 6. 驗證指令（gate.sh 前置斷言候選）
```bash
rustup override list
(cd crates && rustup show active-toolchain && cargo --version)   # 預期 1.100.0
(cd kernel && rustup show active-toolchain && cargo --version)   # 預期 nightly-2026-07-21
```
本地 override 設定（可選便利層）：
```bash
(cd crates && rustup override set 1.100.0)
(cd kernel && rustup override set nightly-2026-07-21)
```

## 7. 與確定性紅線的交互
host stable 1.100 vs kernel nightly-2026-07-21（≈1.98-dev，落後約兩個版本）：
編譯器語義漂移（never fallback、Iterator::min/max 的 Ord 呼叫、closure 捕捉、
Unicode 18）由**重放測試**偵測；整數-only／ASCII-only／合法 Ord 紅線是絕緣層。
詳見 rust_1_100.md §6 watchlist。

## 8. 候選 future_plan_cards
1. `gate_toolchain_assert`：gate.sh 加入子樹工具鏈斷言（fail-fast）。
2. `toolchain_files_commit`：落盤 §4 兩檔 + Cargo.lock 入版控查核。