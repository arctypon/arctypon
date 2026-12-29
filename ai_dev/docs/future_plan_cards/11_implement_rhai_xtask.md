# PLAN-011：實作 `rhai-xtask` 多層建置配方與熱重載引擎

* **對應目標卡**：`TARGET-011`
* **狀態**：`READY`（修改前請先執行 `bak_first` 並移入 `in_progress_cards/`）

---

## 一、 ⚠️ 強制備份清單（`bak_first`）

動手修改前，先備份以下檔案至 `ai_dev/docs/bak/`：
1. `xtask/Cargo.toml`
2. `xtask/src/main.rs`

---

## 二、 分步實作步驟

### Step 1：接入 `rhai` 至 `xtask/Cargo.toml`
* 查看 `crates/arctypon-runtime/Cargo.toml` 中鎖定的 `rhai` 版本（例如 `1.21` 或工作區版本），在 `xtask/Cargo.toml` 加入 `rhai = { version = "...", default-features = false, features = ["std", "no_float"] }`（延續 `no_float` 確定性傳統，關閉 `eval`）。

### Step 2：撰寫宣告式建置配方 `xtask/xtask_gate.rhai` 與覆寫補丁 `xtask/xtask_fast.rhai`
* 建立 `xtask/xtask_gate.rhai`，以 Rhai Object Map 宣告 `step_capsule` 與 `cdbus_driver` 雙膠囊管線。
* 建立 `xtask/xtask_fast.rhai`，覆寫 `run_kernel_tests()` 供快速迭代使用。

### Step 3：在 `xtask/src/main.rs` 實作 `run_script`（多層 AST 合併 ＋ 熱重載監聽）
* 實作 `build_xtask_rhai_engine()` 註冊所有原子 Rust 原語。
* 實作 `run_script` 支援 `--patch`（`clear_statements` + `+=`）與 `--watch`（熱重載監聽迴圈），並將 `run_gate` 預設委派給 `xtask/xtask_gate.rhai` 執行。
* 新增 Host 單元測試 `rhai_xtask_layered_ast_hot_patch_verified`。

### Step 4：執行全量門禁與 SOP 歸檔
* 執行 `cargo run -p xtask -- script xtask/xtask_gate.rhai --patch xtask/xtask_fast.rhai` 與 `cargo run -p xtask -- gate`。
* 建立 `LOG-011`、將卡片移入 `finish_cards/` 並清理 `bak/`。
