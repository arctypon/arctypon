# TARGET-004: SP1 RISC-V zkVM 零知識證明後端接線

- **狀態**: Target (宏觀目標)
- **對應架構規範**: `SYS-ARCH-ARCTYPON-V1-FINAL` 第五章（四層正交防線）
- **核心公理**: Rust 守記憶體與邊界，Rhai Grain 守規則與熔斷，SP1 STARK 守執行正確性。

## 一、 目標定義
在現有 `crates/arctypon-proof`（`ProofBundleHeader` 與 `ZkProofVerifier`）的基礎上，完成真實密碼學驗證接線：
1. **Host 端證明生成（`xtask prove`）**：在 `std` 環境中整合 SP1 SDK，為關鍵狀態轉移邏輯產生 Groth16 / Plonk 壓縮證明並封裝為 `ARCTPRF1` 封包（綁定 `vkey_hash` 與 `.rgrn` 的 FNV-1a 雜湊）。
2. **`no_std` 驗證器接線**：在 `crates/arctypon-proof` 的 `zk-sp1` feature 下對接 `sp1-verifier`（關閉預設 `std`），確保在 Ring 3 策略內核或 Ring 0 可選門禁中完成無堆積驗證。

## 二、 驗收標準
- `Cargo.lock` 掃描確認無 `unchecked` 等禁用詞污染核心依賴。
- 端到端測試驗證：合法 SP1 證明通過 `verify_capsule_bundle`；竄改 `public_values` 或 `vkey_hash` 立即被攔截。
