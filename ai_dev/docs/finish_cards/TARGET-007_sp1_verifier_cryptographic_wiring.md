# TARGET-007：在 `arctypon-proof` 中接線真實密碼學驗證器（`sp1-verifier` Groth16 / Plonk）

* **狀態**：`READY`
* **目標路徑**：`crates/arctypon-proof`、`crates/arctypon-capsule`、`xtask/src/main.rs`、`kernel/src/user_sandbox.rs`
* **安全基線**：鎖定 `sp1-verifier >= 6.8.1`（規避 GHSA-p7v2-jjv3-8p8f 動態張量漏洞，僅啟用固定形狀的 Groth16 / Plonk `no_std` 驗證路徑）
* **前置依賴**：`TARGET-006`（已歸檔）

---

## 一、 核心設計目標（Cryptographic Truth）

將 `arctypon-proof` 從「僅雜湊承諾（`HashAttestedOnly`）」升級為具備**真實零知識證明密碼學驗證能力**的雙模驗證庫，同時嚴守 Ring 0 TCB 的極簡與确定性原則：

1. **純 Rust `#![no_std]` + `alloc` 驗證後端（Feature-Gated `zk-sp1`）**：
   * 在 `crates/arctypon-proof/Cargo.toml` 引入 `sp1-verifier`（設定 `default-features = false`，關閉任何 `std` 與外部 C/FFI 依賴，確保 100% 純 Rust 橢圓曲線配對運算）。
   * 維持 `arctypon-proof` 的 `#![no_std]` 與 `#![forbid(unsafe_code)]` 屬性。
2. **固定形狀 Groth16 / Plonk 雙路徑接線（`Sp1CryptoVerifier`）**：
   * 實作 `Sp1CryptoVerifier` 實作既有的 `ZkProofVerifier` Trait：
     * 針對 `ProofBackendKind::Sp1Groth16`：解析 `public_values`（48 bytes，綁定 `rgrn_fnv1a`、`policy_epoch` 與 `max_granted_caps`），計算公開輸入承諾後呼叫 `sp1_verifier::Groth16Verifier::verify` 驗證配對等式與 `vkey_hash`。
     * 針對 `ProofBackendKind::Sp1Plonk`：呼叫 `sp1_verifier::PlonkVerifier::verify` 執行 Plonk 驗證。
     * 針對 `ProofBackendKind::HashAttestedOnly`：生產模式（`StrictProductionVerifier`）直接拒絕，僅允許明確啟用的開發模式（`DevHashFallbackVerifier`）放行。
3. **無縫對接 `.acaps` 密封膠囊（`arctypon-capsule`）**：
   * 擴充 `CapsuleTrailer` 與 `xtask capsule`，支援 `--sp1-proof <檔案.bin>` 參數將真實 SP1 Groth16/Plonk 證明與公開值嵌入 `.acaps` 密封映像，並在 `DualRingCapsule::seal_from_acaps` 中直接調用真實密碼學驗證器。

---

## 二、 工程交付與驗收標準（Acceptance Criteria）

1. **依賴與安全審計**：
   * `Cargo.lock` 掃描零違規（無 `openssl`、`ring` C 綁定或 `std` 洩漏進 `kernel`）。
   * `cargo xtask capability-audit` 維持 `25 declared, 25 consulted, 0 unenforced`。
2. **密碼學對抗測試（Host + QEMU 裸機 `#[ktest]`）**：
   * 內建一組真實預生成的 SP1 Groth16 測試向量（`vkey_hash` + `public_values` + `proof_bytes`），驗證在 QEMU Ring 0 裸機下通過 `Sp1CryptoVerifier` 配對驗證。
   * 測試竄改證明中任何 1 位元組、`vkey_hash` 不符，或 `public_values` 內的 `rgrn_fnv1a` 與 `.acaps` 實際 `.rgrn` 不一致時，100% 回傳密碼學拒絕錯誤。
3. **門禁全綠**：
   * `cargo run -p xtask -- gate --rapx` 全量綠燈（含雙次構建位元級雜湊比對）。
