# PLAN-009：實作 `ml-dsa`（FIPS 204）後量子簽章背書與門禁驗證

* **對應目標卡**：`TARGET-009`
* **狀態**：`READY`（動手修改前請先執行 `bak_first` 並移入 `in_progress_cards/`）

---

## 一、 ⚠️ 強制備份清單（`bak_first`）

修改前先備份以下檔案至 `ai_dev/docs/bak/`：
1. `crates/arctypon-capsule/Cargo.toml` 與 `crates/arctypon-capsule/src/lib.rs`
2. `xtask/Cargo.toml` 與 `xtask/src/main.rs`

---

## 二、 分步實作步驟

### Step 1：在 `crates/arctypon-capsule` 接入 `ml-dsa`（`pqc-mldsa` feature）
* 更新 `crates/arctypon-capsule/Cargo.toml` 加入 `ml-dsa = { version = "0.1.0-rc.0", default-features = false, optional = true }` 與 `pqc-mldsa = ["dep:ml-dsa"]`。
* 在 `crates/arctypon-capsule/src/lib.rs` 實作 `MLDSA65_PUBLIC_KEY_LEN`（1952）、`MLDSA65_SIGNATURE_LEN`（3309）、`CapsuleView::sign_commitment_mldsa65`、`CapsuleView::verify_commitment_mldsa65` 與底層通用 `sign_mldsa65_seed` / `verify_mldsa65_bytes`。
* 新增單元測試 `mldsa65_signs_and_rejects_tampered_capsule_commitment`。

### Step 2：在 `xtask` 啟用 `pqc-mldsa` 並升級 `run_release`
* 更新 `xtask/Cargo.toml` 啟用 `arctypon-capsule = { path = "../crates/arctypon-capsule", features = ["pqc-mldsa"] }`。
* 更新 `xtask/src/main.rs` 的 `run_release` 與 `verify_release_manifest`：自動對 `SHA256SUMS` 與 `BLAKE3SUMS` 簽章並驗證 `.mldsa65.sig`，同時將簽章指紋寫入 `attestation/build-receipt.json`。

### Step 3：執行驗證與 SOP 歸檔
* 執行 `cargo test -p arctypon-capsule --features pqc-mldsa` 與 `cargo run -p xtask -- gate`。
* 建立 `LOG-009`、將卡片移至 `finish_cards/` 並清理 `bak/`。
