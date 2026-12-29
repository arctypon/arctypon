# PLAN-007：接線 `sp1-verifier`（Groth16 / Plonk）至 `arctypon-proof` 與 `.acaps`

* **對應目標卡**：`TARGET-007`
* **狀態**：`READY`（執行前請先執行 `bak_first` 並移入 `in_progress_cards/`）

---

## 一、 ⚠️ 強制備份清單（`bak_first`）

動手修改前，先備份以下檔案至 `ai_dev/docs/bak/`：
1. `crates/arctypon-proof/Cargo.toml` 與 `crates/arctypon-proof/src/lib.rs`
2. `crates/arctypon-capsule/src/lib.rs`
3. `xtask/src/main.rs`
4. `kernel/src/user_sandbox.rs`

---

## 二、 分步實作計畫

### Step 1：配置 `sp1-verifier` 的 `no_std` 依賴
* 在 `crates/arctypon-proof/Cargo.toml` 新增 `sp1-verifier = { version = "6.8.1", default-features = false, optional = true }` 與 `zk-sp1 = ["dep:sp1-verifier"]` feature 旗標。
* 驗證 `cargo check -p arctypon-proof --features zk-sp1 --target x86_64-unknown-none` 在無 `std` 的裸機目標下可純淨編譯。

### Step 2：實作 `Sp1CryptoVerifier` 與公開值綁定解析（`crates/arctypon-proof/src/lib.rs`）
* 定義 `CapsulePublicValues` 固定 48-byte 結構（`rgrn_fnv1a: u64`、`policy_epoch: u32`、`reserved: u32`、`max_granted_caps: u64`、`state_root_commitment: [u8; 24]`）。
* 實作 `Sp1CryptoVerifier`：
  * 驗證 `public_values` 內的 `rgrn_fnv1a` 與 `max_granted_caps` 嚴格等於 `ProofBundleHeader` 宣告值。
  * 呼叫 `sp1_verifier::Groth16Verifier::verify` 或 `PlonkVerifier::verify` 執行真實曲線配對驗證。
* 補齊所有公開項目 `///` 註解，確保通過 `-W missing-docs`。

### Step 3：擴充 `arctypon-capsule` 與 `xtask` 支援真實證明嵌入
* 在 `xtask` 新增 `capsule --sp1-proof <路徑> --backend groth16|plonk` 參數，將真實證明寫入 `.acaps` 密封封包。
* 在 `xtask gate` 離線預檢加入真實／模擬 SP1 證明封包的解析與結構驗證。

### Step 4：新增 QEMU 裸機密碼學驗證 `#[ktest]` 並執行門禁
* 在 `kernel/src/user_sandbox.rs` 新增 `ktest_sp1_groth16_verifier_in_qemu`，在 Ring 0 裸機環境下驗證合法證明通過、竄改證明拒絕。
* 執行 `cargo run -p xtask -- gate --rapx` 驗證全量綠燈並完成 SOP 歸檔。
