# 模塊知識卡：`crates/arctypon-cdbus`

* **所屬層級**：Ring 3 驅動膠囊與無堆積確定性匯流排協定原語庫（`#![no_std]`）
* **安全屬性**：`#![forbid(unsafe_code)]`、零堆積配置（Zero-Alloc）、無 `f32`/`f64`
* **關聯目標**：`TARGET-010`（`RESEARCH-001` 落地）
* **核心能力**：提供定界 CDBUS 幀編解碼（最大 253B 負載 + MODBUS CRC-16）、綁定 `SimTick` 的確定性時間槽仲裁（`CdbusArbiter`）以及透明模式雙 256B 影子頁無鎖狀態機（`CdbusController`）。
