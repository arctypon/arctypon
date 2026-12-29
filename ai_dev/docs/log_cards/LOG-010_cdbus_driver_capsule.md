# LOG-010：CDBUS `sansio` 狀態機與 `HardwareBroker` 受控 MMIO 驅動閉環

* **關聯任務**：`TARGET-010` / `PLAN-010`
* **關鍵決策與經驗**：
  1. 將底層 CRC-16 校驗與雙 256B 影子頁交換收斂在純 Rust `#![no_std]` `arctypon-cdbus` 庫中，上層控制策略以純 `.rgrn` 運行，徹底貫徹「Ring 0 零外設業務邏輯」。
  2. 在 QEMU 裸機 `#[ktest]` 中選用未佔用的 `0x8100_2000..0x8100_3000` 4 KiB 頁面測試 CDBUS 受控 MMIO 視窗，避免與既有的 `0x8100_0000` / `0x8100_1000` OSTD `IoMem` 獨佔區段衝突。
