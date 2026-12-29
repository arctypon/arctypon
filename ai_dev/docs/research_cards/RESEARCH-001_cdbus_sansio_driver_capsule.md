# RESEARCH-001：CDBUS 協定與確定性匯流排仲裁（`sansio` 狀態機 ＋ Ring 3 驅動膠囊）

* **研究日期**：2026-12-28
* **靈感來源**：`dukelec/cdbus`（CDBUS 序列匯流排協定與 IP 核，CERN-OHL-S v2）
* **適用層級**：Ring 3 驅動膠囊（`arctypon-capsule` / `arctypon-bindgen`）與 `sansio` 零堆積通訊協定棧
* **狀態**：`ARCHIVED_FOR_V2`（待後續提煉為驅動與硬體通訊目標卡）

---

## 一、 核心機制提煉

CDBUS 是一種專為 UART / RS-485 / SPI 設計的點對點與多點序列匯流排協定，其硬體與暫存器設計高度契合 Arctypon 的 **零堆積（Zero-Alloc）、確定性（Deterministic）與微內核隔離** 原則：

1. **極簡定界幀格式（≤ 258 Bytes）**：
   * 結構：`[src_addr (1B), dst_addr (1B), data_len (1B)] + payload (0..=253B) + crc16 (2B, MODBUS CRC)`。
   * 優勢：單頁最大固定 `255 bytes`（不含 CRC），無需動態配置記憶體或變長鏈表，可直接映射到 Ring 0 / Ring 3 之間的固定大小共享影子頁（Shadow Page）。
2. **確定性碰撞避免與仲裁機制**：
   * **CDBUS-A（仲裁模式）**：利用類似 CAN 總線的位元仲裁與雙波特率（低速仲裁 `DIV_LS` + 高速資料 `DIV_HS`），衝突節點自動退避並在空閒後重傳。
   * **CDBUS-BS（中斷同步模式）**：各節點配置差異化的 `TX_PERMIT_LEN` 與 `MAX_IDLE_LEN`，透過確定性時間槽避免碰撞，完全不需要隨機退避（Zero-RNG），可直接與 `arctypulse` 確定性時鐘節拍對齊。
3. **透明模式（Transparent Mode）與無鎖頁交換語意**：
   * 透過 `INT_FLAG` 狀態暫存器（如 `bit 0`: RX 頁就緒、`bit 4`: 空閒 TX 頁可用、`bit 5`: 硬體已釋放 TX 頁）與 `CTRL` 控制位（`bit 0`: 提交 TX 頁、`bit 4`: 釋放 RX 頁），形成嚴格的單向所有權交接，避免併發讀寫競爭。

---

## 二、 映射到 Arctypon 架構的演進方案

### 1. 純 `sansio` 協定狀態機（`crates/arctypon-sansio` 或獨立協定模組）
* 實作 `#![no_std]`、零堆積的 CDBUS 編解碼與狀態機，將「幀組裝、MODBUS CRC-16 計算、RX 頁狀態追蹤」與底層 I/O 徹底解耦。
* 可直接復用於現有 `DualUartSink`（COM1 / COM2 `0x2F8`）之外的第三條確定性控制匯流排，或取代部分 ASCII DiagShell 傳輸。

### 2. 作為 Ring 3 純 `.rgrn` 驅動膠囊的首個標竿範例（結合 `TARGET-001` 與 `TARGET-006`）
* **權限最小化配置**：驅動膠囊在 `CapsuleManifest` 中僅宣告 `PIO_GRANT`（或 `MMIO_MAP`）與 `IRQ_BIND`，不宣告 `DMA_MAP`（嚴守無 IOMMU 拒絕鐵律）。
* **純 `.rgrn` 驅動邏輯**：使用純整數（`no_float`、`i64` 位元運算）撰寫的 `.rhai` 編譯為 `.rgrn` 位元組碼，在 Ring 3 沙盒內完成 CDBUS 幀組裝與狀態輪詢，並透過 `HardwareBroker` 受檢寫入對應暫存器，實現「Ring 0 零外設業務邏輯」的完整驗證。

---

## 三、 紅線與邊界檢查（提煉為 `target_card` 時必檢）

* **禁止引入外部 C/Verilog 依賴**：僅借鏡其協定幀結構與暫存器狀態機設計，100% 以純 Rust 與 Rhai Grain 實作。
* **確定性約束**：超時與 `TX_PERMIT_LEN` 計數必須綁定 `arctypulse` 確定性 Tick，嚴禁使用系統牆上時間或隨機退避。
* **邊界防護**：解析 `data_len` 時強制檢查 `<= 253`，防止任何越界讀取。
