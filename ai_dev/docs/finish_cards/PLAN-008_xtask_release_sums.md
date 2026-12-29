# PLAN-008：在 `xtask` 實作 `release` 子命令（`SHA256SUMS` / `BLAKE3SUMS` / `build-receipt.json`）

* **對應目標卡**：`TARGET-008`
* **狀態**：`READY`（執行前請先執行 `bak_first` 並移入 `in_progress_cards/`）

---

## 一、 ⚠️ 強制備份清單（`bak_first`）

動手修改前，先備份以下檔案至 `ai_dev/docs/bak/`：
1. `xtask/Cargo.toml`
2. `xtask/src/main.rs`

---

## 二、 分步實作計畫

### Step 1：接入 `sha2` 與 `blake3` 至 `xtask/Cargo.toml`
* 在 `xtask/Cargo.toml` 加入 `sha2 = "0.10"` 與 `blake3 = { version = "1.8", default-features = false }`（關閉預設 `cc` 建置腳本，保持純 Rust 編譯）。

### Step 2：實作 `run_release` 與 `verify_release_dir`（`xtask/src/main.rs`）
* 新增純 Rust 輔助函式 `compute_sha256_hex(bytes: &[u8]) -> String` 與 `compute_blake3_hex(bytes: &[u8]) -> String`。
* 實作 `cargo xtask release [--dist-dir <目錄>] [--verify]`：
  * 收集已編譯的膠囊與核心產物至 `<dist-dir>/bin/`（若 ISO 尚未建置則先收集 `.acaps`、`.rgrn`、`.proof`、`.hmod`，若 ISO 存在則一併納入）。
  * 生成 `<dist-dir>/bin/SHA256SUMS` 與 `<dist-dir>/bin/BLAKE3SUMS`。
  * 生成 `<dist-dir>/attestation/build-receipt.json`。
  * 當傳入 `--verify` 時，嚴格反向核對所有清單條目與實際檔案雜湊。

### Step 3：接入 `run_gate` 與單元測試
* 在 `run_gate` 第 3 階段加入 `run_release` 與 `--verify` 驗證，並比對兩次生成的 `SHA256SUMS` / `BLAKE3SUMS` 位元級一致。
* 在 `xtask/src/main.rs` 的 `#[cfg(test)] mod tests` 新增 `release_sums_and_tamper_detection_verified` 測試。
* 執行 `cargo run -p xtask -- gate` 驗證全綠並完成 SOP 歸檔。
