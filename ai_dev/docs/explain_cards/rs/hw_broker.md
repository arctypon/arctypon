# Explain Card: `kernel/src/hw_broker.rs` (Hardware Broker)

## 1. 職責與邊界
- **定位**：Ring 0 硬體資源仲介者，負責核發可收回的硬體授權憑證（`HardwareGrant`），禁止驅動程式直接進 Ring 0 操作硬體。
- **零 `unsafe` 紀律**：全程 `#![forbid(unsafe_code)]`，頁表映射委託給 OSTD 安全抽象 `VmSpace`。

## 2. `bitflags` 安全守則（REX 鑑權）
- 擴充 `arctypon_abi::CapabilityMask` 新增硬體能力位：
  - `DRIVER_CLAIM` (`1 << 7`)
  - `MMIO_MAP` (`1 << 8`)
  - `PIO_GRANT` (`1 << 9`)
  - `DMA_MAP` (`1 << 10`)
  - `IRQ_BIND` (`1 << 11`)
- **嚴禁 `from_bits_retain`**：外部傳入的原始能力字一律透過 `CapabilityMask::from_bits(raw)` 嚴格解析，任何包含未定義保留位元的請求直接回傳 `HardwareBrokerError::InvalidCapabilityBits`。

## 3. 安全不變量（Invariants）
1. **無 IOMMU 拒絕鐵律**：當 `IommuStatus::Absent` 且非顯式 `DevOptIn` 時，任何 `DMA_MAP` 請求必回傳 `HardwareBrokerError::IommuRequiredForDma`。
2. **先隔離、再上電**：MMIO 區間必須經過 4 KiB 對齊檢查與範圍不重疊檢查後，才透過 `VmSpace::cursor_mut` 映射為 `Uncacheable` 用戶態頁面。
3. **先停 DMA、再回收**：熔斷回收（`revoke_grant`）時，必須將 Grant 標記為 `Revoked` 並主動 `unmap` 對應的 `VmSpace` 虛擬位址區間。
