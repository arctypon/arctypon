# AGENTS.md — Arctypon v1 工程開發最高憲法

**基準版本**：`SYS-ARCH-ARCTYPON-V1-FINAL`（凍結基準）  
**語言鐵律**：`Rust + Rhai = 100%`（禁止 Python、Shell 業務邏輯、C/C++、獨立 `.s`、Java；底層彙編僅限 `core::arch::asm!` 於 `osdk`/`ostd::arch`）

---

## 一、 雙環三域架構模型

1. **Ring 0（`kernel/` — `osdk run osdk ring 0 { rhai, ostd }`）**：
   * 唯一可信計算基（TCB），純 `#![no_std]`。
   * 僅包含 `ostd` 物理抽象、確定性時鐘（`arctypulse`）、儲存（`SaveAddress u16`）、通訊（`sansio`）與 `no_ast` Rhai Grain VM（只執行預檢通過且 `residual_count == 0` 的 `.rgrn`）。
   * 嚴禁解析 `.rhai` 源碼、嚴禁引入 `std`、Bevy 或外部重型依賴。
2. **Ring 3（`rhai_layer/` — `osdk ring 3 { rhai }` = 策略內核）**：
   * 使用者態能力守門人（`arctypegis`），負責 `.hmod` 驗證、`mod_name` 命名空間、REX 鑑權（`CapabilityMask` + `typed-path` + `capsec`）與 `arctypon-bindgen` 綁定生成。
   * 透過 `ostd::user::UserMode` 與 `#[repr(C)]` 跨環幀與 Ring 0 通訊，遵守「能力只減不增」單調遞減原則。
3. **App 域（`app/arctyperaft/` — `{ std, Rhai, Bevy, Mirui }`）**：
   * 3D 投射（Bevy）、控制台編輯器（Mirui / Ratatui）與域化工具（`arctypon-run` / `arctypon-repl` / `arctypon-dbg`）。
   * 嚴禁直接存取硬體或 Ring 0 記憶體，一律透過 Ring 3 策略內核與受控 IPC 互動。

---

## 二、 八大 v1 邊界紅線（AI 修改強制檢查）

1. **單向依賴**：`app` 不直接呼叫 `kernel`，只經 Ring 3 策略內核與受控 API。
2. **零源碼進 Ring 0**：Ring 0 絕不解析 `.rhai` 源碼，只執行經過 ABI 指紋校驗與 `residual_count == 0` 的 `.rgrn`。
3. **TCB 純淨度**：外部語言、Cedar、jiff、Bevy、Loro、Python/Java/Wine 絕不進入 `ostd` TCB。
4. **能力單調衰減**：所有跨層路徑經 `typed-path`，能力經 `bitflags`，越權即拒，子令牌能力只能縮減不可擴張。
5. **`.hmod` 強制契約**：所有 `.hmod` 必須具備 `bindgen.json`、`capabilities.bitflags` 與 `os/partition.bitflags`。
6. **禁用 `unchecked` 與正確熔斷語意**：全工作區禁止啟用 Rhai `unchecked` feature；`max_operations` 在 Grain 下僅作為迴圈入口／回跳的死循環熔斷，真實 CPU 預算由宿主計費與 `arctypulse` deadline 把關。
7. **研究項隔離**：Lean 4、Verus、多語言相容與 C 驅動全部留待 `verify/` 與 `ai_dev/docs/research/`，不阻塞 v1 主線。
8. **AI 開發工作流（`bak_first`）**：修改任何核心檔案前必須先建立備份，通過全量門禁前不得標記為完成。

---

## 三、 每次提交前必過門禁（`gate`）

1. `Cargo.lock` 禁用詞掃描（嚴禁出現 `unchecked` 等違規依賴特徵）。
2. `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 與全量單元測試。
3. `arctypon-run --preflight`（驗證 `.rgrn` ABI 指紋、`residual_count == 0`、能力表與配額）。
4. `cargo osdk test`（QEMU 裸機 `#[ktest]` 與 `RAPx` 安全靜態分析）。
5. 雙次構建雜湊比對（確保可復現構建）。
