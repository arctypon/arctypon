# LOG-008：純 Rust 發布雜湊清單（`SHA256SUMS` / `BLAKE3SUMS`）與建造收據

* **關聯任務**：`TARGET-008` / `PLAN-008`
* **關鍵決策與經驗**：
  1. 復用工作區已鎖定的純 Rust `sha2` 與 `blake3`（關閉預設 C 優化），在 `xtask` 實作 `release` 子命令，零外部 Shell 工具依賴。
  2. 所有產物依檔名字典序確定性排序輸出，確保 `bin/SHA256SUMS`、`bin/BLAKE3SUMS` 與 `attestation/build-receipt.json` 在多次構建下保持 100% 位元級一致。
