# LOG-006：實作 `arctypon-capsule` 遇到的三個編譯與測試細節

* **關聯任務**：`TARGET-006` / `PLAN-006`
* **關鍵經驗**：
  1. `ProofBundleHeader::parse` 在 `HashAttestedOnly` 模式下要求 `public_values_len == 0`（不可填 `48`）。
  2. 工作區開啟了 `-W missing-docs`，所有 `pub` 結構體欄位、列舉變體與方法都必須附上 `///` 文件註解，否則 `clippy -- -D warnings` 會報錯。
  3. `CapsuleView::from_bytes` 嚴格校驗總長度為 `64 + align_up_8(rgrn_len) + 128`，單元測試陣列必須精確對齊（如 `8 bytes` 負載對應 `200 bytes` 緩衝區）。
