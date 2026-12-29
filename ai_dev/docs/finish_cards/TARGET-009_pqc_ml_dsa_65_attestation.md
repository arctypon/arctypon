# TARGET-009：引入 RustCrypto `ml-dsa`（FIPS 204 後量子簽章，`#![no_std]`）背書 `.acaps` 與發布清單

* **狀態**：`READY`
* **安全基線**：對齊 NIST FIPS 204（`ML-DSA-65`），淘汰 256-bit 古典曲線（Ed25519 / P-256），100% 純 Rust `#![no_std]` 與 `#![forbid(unsafe_code)]`
* **目標路徑**：`crates/arctypon-capsule`、`xtask/Cargo.toml`、`xtask/src/main.rs`
* **前置依賴**：`TARGET-006`（`.acaps`）、`TARGET-007`（`sp1-verifier`）、`TARGET-008`（`SHA256SUMS` / `BLAKE3SUMS`）

---

## 一、 核心設計目標（Post-Quantum Attestation）

1. **純 Rust `#![no_std]` 後量子原語封裝（`arctypon-capsule` `pqc-mldsa`）**：
   * 在 `crates/arctypon-capsule` 新增可選 feature `pqc-mldsa`（引入 `ml-dsa`，`default-features = false`），實作 `CapsulePqcKeypair` 與 `verify_capsule_mldsa65`：
     * 使用確定性 32-byte 種子（`from_seed`）派生 FIPS 204 `ML-DSA-65` 公私鑰對（公鑰 `1952 bytes`、簽章 `3309 bytes`），無需外部隨機數生成器。
     * 簽章訊息嚴格綁定膠囊的 `manifest_fnv1a`、`rgrn_fnv1a` 與 `signed_caps_ceiling`，防範任何表頭欄位或 `.rgrn` 位元組碼替換。
2. **發布清單後量子簽章與驗證（`xtask release`）**：
   * `cargo xtask release` 在生成 `bin/SHA256SUMS` 與 `bin/BLAKE3SUMS` 後，自動使用確定性（或透過 `--pqc-seed-hex` 指定的）`ML-DSA-65` 私鑰簽署兩份雜湊清單，產出：
     * `attestation/release-pubkey.mldsa65`（1952 bytes 公鑰）
     * `attestation/SHA256SUMS.mldsa65.sig`（3309 bytes 簽章）
     * `attestation/BLAKE3SUMS.mldsa65.sig`（3309 bytes 簽章）
   * `cargo xtask release --verify` 除核對檔案雜湊外，強制執行 `ML-DSA-65` 驗章；任何 1 位元組竄改皆回傳明確錯誤。
3. **門禁與跨環境測試全綠**：
   * `Cargo.lock` 掃描零違規；`cargo run -p xtask -- gate` 與 `cargo test -p arctypon-capsule --features pqc-mldsa` 全量綠燈。
