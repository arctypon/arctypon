// SPDX-License-Identifier: MIT OR Apache-2.0
//! Ring 0 Hardware Broker (`TARGET-001`).
//!
//! Enforces that drivers never run inside Ring 0 TCB:
//! - Grants revocable, page-aligned hardware capabilities (`MMIO_MAP`, `PIO_GRANT`, `DMA_MAP`).
//! - Enforces the No-IOMMU Deny Invariant for bus-master DMA claims unless explicitly
//!   marked `DevOptIn` (which is forbidden in release builds).
//! - Mediates MMIO access via isolated Ring 3 shadow register pages (`UFrame` mapped into
//!   `VmSpace`) backed by exclusive OSTD `IoMem`, revoking mappings immediately on fault.

#![forbid(unsafe_code)]

use alloc::sync::Arc;
use arctypon_abi::CapabilityMask;
use ostd::{
    io::IoMem,
    mm::{
        CachePolicy, FrameAllocOptions, PageFlags, PageProperty, UFrame, VmIo, VmSpace,
        io::util::HasVmReaderWriter,
    },
    task::disable_preempt,
};

/// 單頁大小（4 KiB）
pub const BROKER_PAGE_SIZE: usize = 4096;

/// 平台 IOMMU 硬體保護狀態
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IommuPosture {
    /// 硬體 IOMMU 已啟用並強制 DMA 位址轉譯隔離
    Enforced,
    /// 平台無 IOMMU（例如預設 QEMU TCG 無虛擬 IOMMU），預設拒絕所有 Bus-Master DMA
    Absent,
}

/// 系統啟動模式（區分生產發布與開發審計覆寫）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokerSecurityMode {
    /// 生產模式：嚴格執行無 IOMMU 拒絕 DMA 鐵律，絕不放行未隔離主控傳輸
    ReleaseStrict,
    /// 開發審計模式（顯式標記 `dev`）：允許在無 IOMMU 測試環境下進行受限 DMA 實驗
    DevOptIn,
}

/// Hardware Broker 拒絕原因（完整列舉，無模糊萬配）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokerError {
    /// 原始能力位元包含未定義的保留位（拒絕 `from_bits_retain` 隱式截斷）
    InvalidCapabilityBits,
    /// 膠囊未持有執行此硬體操作所需的 `CapabilityMask`
    PermissionDenied,
    /// 實體位址或長度未對齊 4 KiB 頁邊界，或長度為 0
    UnalignedOrEmptyRange,
    /// 計算實體結束位址時發生整數溢位
    AddressOverflow,
    /// 目標 MMIO 區間已被其他驅動獨佔或超出 OSTD 允許範圍
    MmioAcquireFailed,
    /// 無法分配隔離影子暫存器頁框
    ShadowFrameAllocFailed,
    /// 存取偏移超出授權 MMIO 範圍或未對齊 4 位元組
    OutOfBoundsAccess,
    /// 無 IOMMU 平台預設拒絕 Bus-Master `DMA_MAP`（違反安全鐵律）
    IommuRequiredForDma,
    /// 授權憑證已被 `arctyplance` 熔斷收回
    GrantRevoked,
    /// 頁表映射失敗
    PageMapFailed,
}

/// 嚴格解析外部傳入的原始能力位元字（禁止保留未知位元）。
#[inline]
pub fn decode_strict_caps(raw_bits: u64) -> Result<CapabilityMask, BrokerError> {
    CapabilityMask::from_bits(raw_bits).ok_or(BrokerError::InvalidCapabilityBits)
}

/// 可收回的受控 MMIO 硬體授權憑證（持有 OSTD 獨佔 `IoMem` 與隔離影子暫存器頁 `UFrame`）
#[derive(Debug)]
pub struct MmioGrant {
    device_id: u32,
    paddr_start: usize,
    size: usize,
    iomem: Option<IoMem>,
    shadow_frame: Option<UFrame>,
    revoked: bool,
}

impl MmioGrant {
    /// 取得此授權綁定的設備識別碼。
    #[inline]
    pub const fn device_id(&self) -> u32 {
        self.device_id
    }

    /// 取得授權映射的實體起始位址。
    #[inline]
    pub const fn paddr_start(&self) -> usize {
        self.paddr_start
    }

    /// 取得授權映射的位元組長度。
    #[inline]
    pub const fn size(&self) -> usize {
        self.size
    }

    /// 檢查此憑證是否仍處於有效未收回狀態。
    #[inline]
    pub const fn is_active(&self) -> bool {
        !self.revoked && self.iomem.is_some() && self.shadow_frame.is_some()
    }

    /// 將受控影子暫存器頁映射進 Ring 3 驅動膠囊的隔離 `VmSpace`（先隔離、再上電）。
    pub fn map_into_user_space(
        &self,
        vm_space: &Arc<VmSpace>,
        user_vaddr: usize,
    ) -> Result<(), BrokerError> {
        if !self.is_active() {
            return Err(BrokerError::GrantRevoked);
        }
        let Some(ref shadow) = self.shadow_frame else {
            return Err(BrokerError::GrantRevoked);
        };
        if !user_vaddr.is_multiple_of(BROKER_PAGE_SIZE) {
            return Err(BrokerError::UnalignedOrEmptyRange);
        }
        let vaddr_end = user_vaddr
            .checked_add(BROKER_PAGE_SIZE)
            .ok_or(BrokerError::AddressOverflow)?;

        let preempt_guard = disable_preempt();
        let mut cursor = vm_space
            .cursor_mut(&preempt_guard, &(user_vaddr..vaddr_end))
            .map_err(|_| BrokerError::PageMapFailed)?;

        cursor.map(
            shadow.clone().into(),
            PageProperty::new_user(PageFlags::RW, CachePolicy::Uncacheable),
        );
        drop(cursor);
        drop(preempt_guard);
        Ok(())
    }

    /// 透過 Hardware Broker 仲介寫入 32-bit 設備暫存器（驗證憑證有效與偏移邊界）。
    pub fn mediated_write_u32(&self, offset: usize, value: u32) -> Result<(), BrokerError> {
        if !self.is_active() {
            return Err(BrokerError::GrantRevoked);
        }
        let Some(ref io_mem) = self.iomem else {
            return Err(BrokerError::GrantRevoked);
        };
        if !offset.is_multiple_of(4) || offset.saturating_add(4) > self.size {
            return Err(BrokerError::OutOfBoundsAccess);
        }
        io_mem
            .write_val(offset, &value)
            .map_err(|_| BrokerError::OutOfBoundsAccess)
    }

    /// 熔斷回收：先清零影子頁、撤銷 Ring 3 頁表映射，再釋放底層 `IoMem` 獨佔權（先停用、再回收）。
    pub fn revoke(
        &mut self,
        vm_space: &Arc<VmSpace>,
        user_vaddr: usize,
    ) -> Result<(), BrokerError> {
        if self.revoked {
            return Ok(());
        }
        self.revoked = true;

        if let Some(ref shadow) = self.shadow_frame {
            let zeros = [0u8; 64];
            let mut writer = shadow.writer();
            for _ in 0..(BROKER_PAGE_SIZE / 64) {
                writer.write(&mut zeros.as_slice().into());
            }
        }

        if user_vaddr.is_multiple_of(BROKER_PAGE_SIZE)
            && let Some(vaddr_end) = user_vaddr.checked_add(BROKER_PAGE_SIZE)
        {
            let preempt_guard = disable_preempt();
            if let Ok(mut cursor) = vm_space.cursor_mut(&preempt_guard, &(user_vaddr..vaddr_end)) {
                cursor.unmap(BROKER_PAGE_SIZE);
            }
            drop(preempt_guard);
        }

        let _ = self.shadow_frame.take();
        let _ = self.iomem.take();
        Ok(())
    }
}

/// Ring 0 硬體資源仲介者（根據 IOMMU 狀態與安全模式審批驅動膠囊請求）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HardwareBroker {
    iommu: IommuPosture,
    mode: BrokerSecurityMode,
}

impl HardwareBroker {
    /// 建立新的 Hardware Broker 實例。
    #[inline]
    pub const fn new(iommu: IommuPosture, mode: BrokerSecurityMode) -> Self {
        Self { iommu, mode }
    }

    /// 審批並核發 MMIO 獨佔授權憑證（要求同時持有 `DRIVER_CLAIM` 與 `MMIO_MAP`）。
    pub fn request_mmio_grant(
        &self,
        capsule_caps: CapabilityMask,
        device_id: u32,
        paddr: usize,
        size: usize,
    ) -> Result<MmioGrant, BrokerError> {
        let required = CapabilityMask::DRIVER_CLAIM | CapabilityMask::MMIO_MAP;
        if !capsule_caps.contains(required) {
            return Err(BrokerError::PermissionDenied);
        }

        if size == 0
            || !paddr.is_multiple_of(BROKER_PAGE_SIZE)
            || !size.is_multiple_of(BROKER_PAGE_SIZE)
        {
            return Err(BrokerError::UnalignedOrEmptyRange);
        }

        let paddr_end = paddr
            .checked_add(size)
            .ok_or(BrokerError::AddressOverflow)?;

        let shadow_frame: UFrame = FrameAllocOptions::new()
            .alloc_frame()
            .map_err(|_| BrokerError::ShadowFrameAllocFailed)?
            .into();

        let iomem = IoMem::acquire(paddr..paddr_end).map_err(|_| BrokerError::MmioAcquireFailed)?;

        Ok(MmioGrant {
            device_id,
            paddr_start: paddr,
            size,
            iomem: Some(iomem),
            shadow_frame: Some(shadow_frame),
            revoked: false,
        })
    }

    /// 審批 Bus-Master DMA 映射請求（嚴格執行無 IOMMU 拒絕鐵律）。
    pub fn authorize_dma_claim(&self, capsule_caps: CapabilityMask) -> Result<(), BrokerError> {
        let required = CapabilityMask::DRIVER_CLAIM | CapabilityMask::DMA_MAP;
        if !capsule_caps.contains(required) {
            return Err(BrokerError::PermissionDenied);
        }

        match (self.iommu, self.mode) {
            (IommuPosture::Enforced, BrokerSecurityMode::ReleaseStrict)
            | (IommuPosture::Enforced, BrokerSecurityMode::DevOptIn) => Ok(()),
            (IommuPosture::Absent, BrokerSecurityMode::ReleaseStrict) => {
                Err(BrokerError::IommuRequiredForDma)
            }
            (IommuPosture::Absent, BrokerSecurityMode::DevOptIn) => Ok(()),
        }
    }

    /// 審批受控 PIO 埠位址存取請求（要求同時持有 `DRIVER_CLAIM` 與 `PIO_GRANT`）。
    pub fn authorize_pio_claim(&self, capsule_caps: CapabilityMask) -> Result<(), BrokerError> {
        let required = CapabilityMask::DRIVER_CLAIM | CapabilityMask::PIO_GRANT;
        if capsule_caps.contains(required) {
            Ok(())
        } else {
            Err(BrokerError::PermissionDenied)
        }
    }

    /// 審批硬體中斷向量綁定請求（要求同時持有 `DRIVER_CLAIM` 與 `IRQ_BIND`）。
    pub fn authorize_irq_bind(&self, capsule_caps: CapabilityMask) -> Result<(), BrokerError> {
        let required = CapabilityMask::DRIVER_CLAIM | CapabilityMask::IRQ_BIND;
        if capsule_caps.contains(required) {
            Ok(())
        } else {
            Err(BrokerError::PermissionDenied)
        }
    }
}

#[cfg(ktest)]
mod ktests {
    use super::*;
    use ostd::prelude::ktest;

    /// 測試 1：驗證 `bitflags` 嚴格解析拒絕未知保留位元，且無 IOMMU 時強制拒絕 `DMA_MAP`
    #[ktest]
    fn ktest_hw_broker_enforces_strict_caps_and_no_iommu_dma_deny() {
        // 1. 未知高位元（bit 63）必須被 from_bits 拒絕
        assert_eq!(
            decode_strict_caps(1u64 << 63),
            Err(BrokerError::InvalidCapabilityBits)
        );

        let dma_caps = CapabilityMask::DRIVER_CLAIM | CapabilityMask::DMA_MAP;
        let strict_no_iommu =
            HardwareBroker::new(IommuPosture::Absent, BrokerSecurityMode::ReleaseStrict);

        // 2. 無 IOMMU + ReleaseStrict 必須拒絕 Bus-Master DMA
        assert_eq!(
            strict_no_iommu.authorize_dma_claim(dma_caps),
            Err(BrokerError::IommuRequiredForDma)
        );

        // 3. 有 IOMMU 時放行
        let enforced_broker =
            HardwareBroker::new(IommuPosture::Enforced, BrokerSecurityMode::ReleaseStrict);
        assert_eq!(enforced_broker.authorize_dma_claim(dma_caps), Ok(()));
    }

    /// 測試 2：驗證 MMIO 授權、映射進 Ring 3 `VmSpace` 以及熔斷撤銷後釋放獨佔權
    #[ktest]
    fn ktest_hw_broker_mmio_grant_and_revocation_in_qemu() {
        let broker = HardwareBroker::new(IommuPosture::Absent, BrokerSecurityMode::ReleaseStrict);
        // 選取 QEMU I/O 記憶體範圍（0x8000_0000..0x1_0000_0000）內未佔用的 4 KiB 頁面
        const TEST_MMIO_PADDR: usize = 0x8100_0000;
        const TEST_USER_VADDR: usize = 0x0060_0000;
        // 1. 缺少 MMIO_MAP 能力時必須被拒絕
        let insufficient = CapabilityMask::DRIVER_CLAIM;
        assert!(matches!(
            broker.request_mmio_grant(insufficient, 1, TEST_MMIO_PADDR, BROKER_PAGE_SIZE),
            Err(BrokerError::PermissionDenied)
        ));
        // 2. 持有完整能力時成功取得 Grant 並映射進 Ring 3 VmSpace
        let full_mmio_caps = CapabilityMask::DRIVER_CLAIM | CapabilityMask::MMIO_MAP;
        let Ok(mut grant) =
            broker.request_mmio_grant(full_mmio_caps, 1, TEST_MMIO_PADDR, BROKER_PAGE_SIZE)
        else {
            panic!("valid MMIO grant request must succeed");
        };
        assert!(grant.is_active());
        assert_eq!(grant.mediated_write_u32(0, 0x1234_5678), Ok(()));
        assert_eq!(
            grant.mediated_write_u32(BROKER_PAGE_SIZE, 0),
            Err(BrokerError::OutOfBoundsAccess)
        );
        let vm_space = Arc::new(VmSpace::new());
        assert_eq!(
            grant.map_into_user_space(&vm_space, TEST_USER_VADDR),
            Ok(())
        );
        // 3. 熔斷撤銷後，舊 Grant 徹底失效，且 OSTD 永久佔用保護防止同一物理位址遭二次搶佔
        assert_eq!(grant.revoke(&vm_space, TEST_USER_VADDR), Ok(()));
        assert!(!grant.is_active());
        assert_eq!(
            grant.map_into_user_space(&vm_space, TEST_USER_VADDR),
            Err(BrokerError::GrantRevoked)
        );
        assert_eq!(
            grant.mediated_write_u32(0, 0),
            Err(BrokerError::GrantRevoked)
        );
        assert!(matches!(
            broker.request_mmio_grant(full_mmio_caps, 2, TEST_MMIO_PADDR, BROKER_PAGE_SIZE),
            Err(BrokerError::MmioAcquireFailed)
        ));

        // 4. 合法申請另一段獨立設備 MMIO 頁面（0x8100_1000）可正常取得新 Grant
        let second_grant = broker.request_mmio_grant(
            full_mmio_caps,
            2,
            TEST_MMIO_PADDR + BROKER_PAGE_SIZE,
            BROKER_PAGE_SIZE,
        );
        assert!(second_grant.is_ok());
    }

    /// 測試 3：驗證 CDBUS `sansio` 控制器透過 `HardwareBroker` 受控 MMIO 視窗收發幀與防 DMA 越權
    #[ktest]
    fn ktest_cdbus_driver_capsule_with_mmio_broker_in_qemu() {
        use arctypon_cdbus::{
            CDBUS_MAX_WIRE_LEN, CdbusController, INT_FLAG_RX_PAGE_READY, INT_FLAG_TX_PAGE_FREE,
        };
        use arctypon_types::SimTick;

        let broker = HardwareBroker::new(IommuPosture::Absent, BrokerSecurityMode::ReleaseStrict);
        const CDBUS_MMIO_PADDR: usize = 0x8100_2000;
        const CDBUS_USER_VADDR: usize = 0x0070_0000;

        // 1. 驅動膠囊僅持有最小權限（DRIVER_CLAIM | MMIO_MAP），嚴格禁止 DMA_MAP
        let driver_caps = CapabilityMask::DRIVER_CLAIM | CapabilityMask::MMIO_MAP;
        assert_eq!(
            broker.authorize_dma_claim(driver_caps | CapabilityMask::DMA_MAP),
            Err(BrokerError::IommuRequiredForDma)
        );

        let Ok(mut mmio_grant) =
            broker.request_mmio_grant(driver_caps, 10, CDBUS_MMIO_PADDR, BROKER_PAGE_SIZE)
        else {
            panic!("CDBUS driver capsule MMIO grant must succeed");
        };

        let vm_space = Arc::new(VmSpace::new());
        assert_eq!(
            mmio_grant.map_into_user_space(&vm_space, CDBUS_USER_VADDR),
            Ok(())
        );

        // 2. 執行零堆積 CDBUS sans-IO 雙節點收發閉環，並透過 Mediated MMIO 寫入狀態暫存器
        let mut host_ctrl = CdbusController::new(0x01, 2);
        let mut peer_ctrl = CdbusController::new(0x02, 2);
        assert_ne!(host_ctrl.int_flag & INT_FLAG_TX_PAGE_FREE, 0);

        assert_eq!(
            host_ctrl.stage_and_commit_tx(0x02, b"TELEM_OK", SimTick::new(2)),
            Ok(())
        );
        let mut wire = [0u8; CDBUS_MAX_WIRE_LEN];
        let Ok(wire_slice) = host_ctrl.flush_tx_to_wire(&mut wire) else {
            panic!("CDBUS TX flush must succeed");
        };

        assert_eq!(
            peer_ctrl.deliver_wire_rx(wire_slice, SimTick::new(3)),
            Ok(true)
        );
        assert_ne!(peer_ctrl.int_flag & INT_FLAG_RX_PAGE_READY, 0);

        // 將控制器狀態字透過受檢 MMIO 視窗寫入硬體暫存器偏移 0x00
        assert_eq!(
            mmio_grant.mediated_write_u32(0, peer_ctrl.status_register_word()),
            Ok(())
        );

        let mut rx_buf = [0u8; 32];
        let Ok((src, payload)) = peer_ctrl.consume_and_release_rx(&mut rx_buf) else {
            panic!("CDBUS RX consume must succeed");
        };
        assert_eq!(src, 0x01);
        assert_eq!(payload, b"TELEM_OK");

        // 3. 撤銷授權後，驅動膠囊立即失去 MMIO 寫入能力
        assert_eq!(mmio_grant.revoke(&vm_space, CDBUS_USER_VADDR), Ok(()));
        assert_eq!(
            mmio_grant.mediated_write_u32(0, 0),
            Err(BrokerError::GrantRevoked)
        );
    }
}
