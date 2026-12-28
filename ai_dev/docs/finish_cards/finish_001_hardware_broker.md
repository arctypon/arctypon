# TARGET-001: Hardware Broker 與 Ring 3 驅動膠囊隔離

- **狀態**: Target (宏觀目標)
- **對應架構規範**: `SYS-ARCH-ARCTYPON-V1-FINAL` 第二章、第五章
- **核心公理**: Ring 0 只保留微內核機制；所有硬體存取必須透過 Hardware Broker 發放可收回的 Grant，驅動程式以 Ring 3 膠囊運行。

## 一、 目標定義
將目前 `kernel` 內部直接持有硬體資源（如 `hud_task.rs` 的 GOP `IoMem`、`diag_shell.rs` 的 `COM2 IoPort`）的模式，演進為統一的 **Hardware Broker** 能力分發模型：
1. **能力位定義**：於 `arctypon-abi` 擴充硬體能力位 `DRIVER_CLAIM`、`MMIO_MAP`、`PIO_GRANT`、`DMA_MAP`、`IRQ_BIND`。
2. **無 IOMMU 拒絕鐵律**：在 Hardware Broker 中硬性檢查平台 IOMMU 狀態；無 IOMMU 時預設拒絕 `DMA_MAP`（Bus-Master Claim），僅允許顯式 `dev` 標記覆寫（release 構建嚴禁攜帶）。
3. **先隔離、再上電；先停 DMA、再回收**：透過 `ostd::mm::VmSpace` 將受控 MMIO 頁框映射至獲授權的 Ring 3 驅動膠囊，當膠囊觸發 `arctyplance` 熔斷或異常時立即撤銷頁表映射並收回 Grant。

## 二、 驗收標準
- 新增 `kernel/src/hw_broker.rs`，全程 `#![forbid(unsafe_code)]`，嚴格遵守 `rule_card_exhaustive_destructuring.md`（禁用 `..` 與 `_` 萬配）。
- 通過 QEMU 裸機 `#[ktest]`：驗證無 IOMMU 拒絕 `DMA_MAP`、未持 `MMIO_MAP` 拒絕映射、以及熔斷撤銷頁表後 Ring 3 存取立即觸發 `UserException`。
- 通過 `./gate.sh --rapx` 全量審計。
