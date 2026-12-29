# LOG-007：`sp1-verifier v6.10.0` 純 Rust `#![no_std]` 接線與 BN254 驗證

* **關聯任務**：`TARGET-007` / `PLAN-007`
* **關鍵決策與經驗**：
  1. 鎖定 `sp1-verifier >= 6.8.1`（實際解析為 `v6.10.0`）並關閉預設 `std` 特性，僅啟用固定形狀的 `Groth16Verifier` 與 `PlonkVerifier` 路徑，規避動態張量維度漏洞（GHSA-p7v2-jjv3-8p8f）且維持 `#![no_std]` 純淨度。
  2. 在 `#![no_std]` 作用域下使用 `alloc::vec::Vec` 進行測試封包組裝，避免依賴 `std`，並透過 `Sp1NoStdVerifier::with_builtin_sp1_vks()` 驗證真實 BN254 配對拒絕偽造證明。
