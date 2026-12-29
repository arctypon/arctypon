# TARGET-010：CDBUS `sansio` 確定性匯流排狀態機與 Ring 3 純 `.rgrn` 驅動膠囊

* **狀態**：`READY`（V3 演進首張目標卡）
* **研究來源**：`RESEARCH-001`（`dukelec/cdbus` 定界幀格式與透明模式無鎖頁交換）
* **目標路徑**：
  * `crates/arctypon-cdbus`（純 Rust `#![no_std]` + `#![forbid(unsafe_code)]`，零堆積 `sansio` 狀態機）
  * `assets/arctypon/drivers/cdbus_poll.rhai`（Ring 3 驅動輪詢策略腳本，離線編譯為 `.rgrn` / `.acaps`）
  * `kernel/src/hw_broker.rs` 或 `kernel/src/user_sandbox.rs`（QEMU 裸機端到端驅動膠囊實測）
* **前置依賴**：`TARGET-001`（`HardwareBroker`）、`TARGET-006`（`arctypon-capsule` 純 `.rgrn` 准入與三態判決）

---

## 一、 核心設計目標（Sans-IO Core + Pure `.rgrn` Driver Capsule）

驗證「Ring 0 零外設業務邏輯」公理，將一個完整的序列匯流排控制器驅動拆分為「硬體安全邊界 ＋ 確定性 `sansio` 原語 ＋ `.rgrn` 控制膠囊」三層協作：

1. **純 Rust 零堆積 `sansio` 協定與控制器模型（`crates/arctypon-cdbus`）**：
   * **定界幀編解碼（`CdbusFrame`）**：支援標準 `[src_addr, dst_addr, data_len] + payload (0..=253B) + crc16_le` 幀格式；內建查表或位元計算的確定性 MODBUS CRC-16（多項式 `0xA001`，初值 `0xFFFF`），解析時嚴格拒絕 `data_len > 253` 與 CRC 校驗失敗的損毀幀。
   * **透明模式雙頁無鎖狀態機（`CdbusController`）**：模擬 CDBUS 硬體暫存器（`INT_FLAG`、`CTRL`、固定 256B RX 影子頁與 256B TX 影子頁）。透過嚴格的單向所有權交接位元（`RX_PAGE_READY`、`TX_PAGE_FREE`、`CTRL_TX_COMMIT`、`CTRL_RX_RELEASE`）避免任何併發讀寫競爭，完全無需動態配置記憶體（Zero-Alloc）。
   * **確定性時間槽仲裁（`CdbusArbiter`）**：實作 CDBUS-BS 確定性退避計數器，直接綁定 `SimTick` 節拍，無任何隨機數或牆上時鐘依賴。
2. **Ring 3 純 `.rgrn` 驅動控制膠囊（`cdbus_poll.rhai` → `cdbus_driver.acaps`）**：
   * 腳本全程使用純 `i64` 整數運算（`no_float`），編譯後 `residual_count == 0`。
   * 膠囊啟動時透過 `CapsuleView::admit` 僅申請 `DRIVER_CLAIM | MMIO_MAP | EXEC_GRAIN | READ_TICK`；若企圖越界申請 `DMA_MAP` 或在執行期呼叫未宣告的 `IRQ_BIND`，立即觸發 `ExceedsManifestEnvelope` 或 `SyscallVerdict::TerminateSigsys` 熔斷。
3. **QEMU 裸機端到端硬體仲介閉環（`#[ktest]`）**：
   * 在 QEMU 裸機環境下，透過 `HardwareBroker` 為驅動膠囊劃分一塊隔離的 `MMIO` 影子頁（模擬 CDBUS 控制器暫存器視窗），由 `.acaps` 驅動膠囊步進執行收發一幀 CDBUS 遙測封包，並驗證撤銷授權（`revoke`）後驅動立即失去硬體存取權。

---

## 二、 工程交付與驗收標準（Acceptance Criteria）

1. **純淨度與靜態審計**：
   * `crates/arctypon-cdbus` 宣告 `#![no_std]`、`#![forbid(unsafe_code)]`，且滿足 `-W missing-docs` 與全套 `clippy::unwrap_used` / `expect_used` / `panic` 拒絕屬性。
   * `cargo run -p xtask -- capability-audit` 維持 `25 declared, 25 consulted, 0 unenforced`。
2. **跨環境測試全綠**：
   * Host 單元測試覆蓋：MODBUS CRC-16 標準測試向量、超長 `data_len > 253` 越界拒絕、CRC 1 位元翻轉拒絕、`CdbusController` 雙頁收發狀態機完整閉環。
   * QEMU 裸機 `#[ktest]` 驗證：驅動膠囊透過 `HardwareBroker` 受檢操作 CDBUS 控制器完成幀收發，且試圖越權請求 `DMA_MAP` 時被直接拒絕。
   * `cargo run -p xtask -- gate` 全量綠燈（含雙次構建位元級雜湊比對）。
