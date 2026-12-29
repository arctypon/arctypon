# PLAN-010：實作 `crates/arctypon-cdbus` 與 Ring 3 `.rgrn` 驅動膠囊

* **對應目標卡**：`TARGET-010`
* **前置知識／研究卡**：`RESEARCH-001`、`explain_cards/crates/arctypon-capsule.md`
* **狀態**：`READY`（執行前請先執行 `bak_first` 並移入 `in_progress_cards/`）

---

## 一、 ⚠️ 強制備份清單（`bak_first`）

動手修改前，先備份以下檔案至 `ai_dev/docs/bak/`：
1. `Cargo.toml`（根目錄 Workspace 成員清單）
2. `xtask/src/main.rs`（新增 `cdbus_poll.rhai` 離線編譯與 `.acaps` 封裝預檢）
3. `kernel/Cargo.toml` 與 `kernel/src/hw_broker.rs`（接入 `arctypon-cdbus` 並新增 QEMU 驅動膠囊測試）

---

## 二、 分步實作步驟

### Step 1：建立 `crates/arctypon-cdbus`（純 Rust `#![no_std]` `sansio` 狀態機）
* 建立 `crates/arctypon-cdbus/Cargo.toml` 與 `src/lib.rs`（僅依賴 `arctypon-types` 與 `arctypon-abi`，`default-features = false`）。
* 實作 `modbus_crc16`、`CdbusFrame`（最大 253B 負載、零堆積編解碼）、`CdbusRegMap`（模擬暫存器與 256B RX/TX 影子頁）以及 `CdbusController`（確定性輪詢與狀態轉移）。
* 補齊所有公開項目 `///` 文件註解，撰寫完整 Host 單元測試。

### Step 2：撰寫 Ring 3 驅動策略腳本與 `xtask` 封裝預檢
* 建立 `assets/arctypon/drivers/cdbus_poll.rhai`（純整數邏輯、無浮點數、支援 Grain 編譯）。
* 在 `xtask/src/main.rs` 的 `run_gate` 第 3 階段納入 `cdbus_poll.rhai` → `target/cdbus_driver.rgrn` → `target/cdbus_driver.acaps`（授權 `DRIVER_CLAIM,MMIO_MAP,EXEC_GRAIN,READ_TICK`）的離線編譯與雙次構建雜湊比對。

### Step 3：接入 Ring 0 `HardwareBroker` 並實作 QEMU 裸機 `#[ktest]`
* 在 `kernel/Cargo.toml` 引入 `arctypon-cdbus`。
* 在 `kernel/src/hw_broker.rs` 新增 `ktest_cdbus_driver_capsule_with_mmio_broker_in_qemu`，驗證驅動膠囊在隔離 MMIO 視窗下收發 CDBUS 幀，並在嘗試 `DMA_MAP` 或撤銷授權後被安全隔離。

### Step 4：執行全量門禁與 SOP 歸檔
* 執行 `cargo run -p xtask -- gate` 驗證全量綠燈。
* 撰寫模塊知識卡 `ai_dev/docs/explain_cards/crates/arctypon-cdbus.md` 與日誌卡 `LOG-010`，將卡片移入 `finish_cards/` 並清理 `bak/`。
