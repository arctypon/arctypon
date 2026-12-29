# TARGET-011：`rhai-xtask` 宣告式建置、多層配方覆寫與熱重載引擎

* **狀態**：`READY`
* **靈感來源**：Rhai 官方模式庫（`Loadable Configuration`、`Multi-Layered Functions` 與 `Hot Reloading`）
* **核心原則**：貫徹 `Rust + Rhai = 100%`，將建置路徑、膠囊清單、雙次構建比對與發布參數從硬編碼 Rust 抽離為宣告式 `.rhai` 配方；同時嚴守「零源碼進 Ring 0」（`xtask` Rhai 引擎僅在宿主機運行）。
* **目標路徑**：`xtask/Cargo.toml`、`xtask/src/main.rs`、`xtask/xtask_gate.rhai`、`xtask/xtask_fast.rhai`
* **前置依賴**：`TARGET-006` ～ `TARGET-010`（已歸檔）

---

## 一、 核心設計目標（Declarative Build + Hot-Patching）

1. **宿主機受控 Rhai 建置引擎（`XtaskRhaiHost`）**：
   * 在 `xtask` 引入純 Rust `rhai`（透過 `arctypon-runtime` 既有依賴版本对齐，停用 `eval`），註冊原子建置原語：`grain_compile`、`capsule_seal`、`prove_bundle`、`bindgen_hmod`、`release_pack`、`assert_bit_exact`、`capability_audit`、`cargo_step` 與 `cargo_toolchain`。
   * 所有路徑參數均經過工作區邊界檢查，防止路徑穿越（Path Traversal）。
2. **載入式設定與多層覆寫（`base_ast += patch_ast`）**：
   * **`xtask/xtask_gate.rhai`**：宣告式定義工作區內所有 `.rhai` 膠囊（同時納入 `assets/arctypon/policy/step.rhai` 與 `TARGET-010` 新增的 `assets/arctypon/drivers/cdbus_poll.rhai`），自動執行雙次構建位元級雜湊比對與 `SHA256SUMS` / `BLAKE3SUMS` 發布驗證。
   * **`xtask/xtask_fast.rhai`**：示範高層覆寫配方，僅覆寫 `run_kernel_tests()` 跳過 QEMU 啟動，實現快速離線驗證。
3. **外科手術式函數補丁與熱重載（`--patch` / `--watch`）**：
   * 支援 `cargo xtask script xtask/xtask_gate.rhai --patch xtask/xtask_fast.rhai`，使用 `patch_ast.clear_statements()` 與 `+=` 合併覆寫指定函式。
   * 支援 `--watch` 模式，在檔案修改時間戳變化時自動重新編譯 AST 並熱重載執行。

---

## 二、 工程交付與驗收標準（Acceptance Criteria）

1. **多膠囊雙次構建覆蓋**：`xtask_gate.rhai` 同時編譯並比對 `step_capsule.acaps` 與 `cdbus_driver.acaps` 的雙次構建位元級雜湊。
2. **單元測試全綠**：
   * Host 單元測試覆蓋「基礎 `.rhai` 配方執行」與「多層 `+=` 函數熱補丁覆寫」。
   * `cargo run -p xtask -- script xtask/xtask_gate.rhai --patch xtask/xtask_fast.rhai` 與 `cargo run -p xtask -- gate` 全量綠燈。
