// SPDX-License-Identifier: MIT OR Apache-2.0
//! Arctypon 三層契約與 `SaveAddress(u16)` 分區治理（`TARGET-003`）。
//!
//! 實作 `SYS-ARCH-ARCTYPON-V1-FINAL` 第三章規範：
//! - `SaveAddress(u16)`：`4-bit 分區 + 4-bit 目錄 + 8-bit 檔案` 緊湊位元定址。
//! - `CapabilityToken`：嚴格單調遞減能力與分區遮罩派生（能力只減不增）。
//! - `EngineSpec`：App、審計工具與 Ring 0 共用的單一真相來源腳本引擎規格。
//! - `HmodSpawnGate`：驗證 `.hmod` 內嵌 `.rgrn` 的架構指紋、零殘留 AST 與 FNV-1a 雜湊。

#![no_std]
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented,
    clippy::unreachable
)]

use arctypon_abi::CapabilityMask;

/// 16-bit 緊湊存檔與 `arctyparchy` 分區位址（`4-bit 分區 + 4-bit 目錄 + 8-bit 檔案`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[repr(transparent)]
pub struct SaveAddress(pub u16);

impl SaveAddress {
    /// 從 `(partition, dir, file)` 建構位址（超出位元寬度時回傳 `None`）。
    #[inline]
    pub const fn new(partition: u8, dir: u8, file: u8) -> Option<Self> {
        if partition > 0x0F || dir > 0x0F {
            return None;
        }
        let raw = ((partition as u16) << 12) | ((dir as u16) << 8) | (file as u16);
        Some(Self(raw))
    }

    /// 取得所屬 `arctyparchy` 分區編號（`0..=15`）。
    #[inline]
    pub const fn partition(self) -> u8 {
        ((self.0 >> 12) & 0x0F) as u8
    }

    /// 取得分區內目錄槽位（`0..=15`）。
    #[inline]
    pub const fn dir(self) -> u8 {
        ((self.0 >> 8) & 0x0F) as u8
    }

    /// 取得目錄內檔案索引（`0..=255`）。
    #[inline]
    pub const fn file(self) -> u8 {
        (self.0 & 0xFF) as u8
    }

    /// 檢查此位址是否嚴格落於指定的 16-bit 分區授權遮罩內。
    #[inline]
    pub const fn is_allowed_in(self, partition_mask: u16) -> bool {
        (partition_mask & (1u16 << self.partition())) != 0
    }
}

/// 單調遞減能力與分區令牌（嚴格遵守「能力只減不增」鐵律）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapabilityToken {
    caps: CapabilityMask,
    partition_mask: u16,
}

impl CapabilityToken {
    /// 建立根授權令牌（僅限 Ring 0 TCB 初始化時核發）。
    #[inline]
    pub const fn root(caps: CapabilityMask, partition_mask: u16) -> Self {
        Self {
            caps,
            partition_mask,
        }
    }

    /// 取得當前持有的能力位元。
    #[inline]
    pub const fn caps(self) -> CapabilityMask {
        self.caps
    }

    /// 取得當前授權的 `SaveAddress` 分區遮罩。
    #[inline]
    pub const fn partition_mask(self) -> u16 {
        self.partition_mask
    }

    /// 派生子令牌（僅允許縮減或維持能力與分區範圍，試圖擴權回傳 `None`）。
    #[inline]
    pub const fn attenuate(self, sub_caps: CapabilityMask, sub_partitions: u16) -> Option<Self> {
        if !self.caps.contains(sub_caps) {
            return None;
        }
        if (self.partition_mask & sub_partitions) != sub_partitions {
            return None;
        }
        Some(Self {
            caps: sub_caps,
            partition_mask: sub_partitions,
        })
    }

    /// 驗證單次跨環呼叫是否同時滿足能力位元與 `SaveAddress` 分區邊界。
    #[inline]
    pub const fn authorize_call(self, required: CapabilityMask, target: SaveAddress) -> bool {
        self.caps.contains(required) && target.is_allowed_in(self.partition_mask)
    }
}

/// Ring 3 策略內核向 Ring 0 TCB 發起的 `#[repr(C)]` 零拷貝系統呼叫請求幀（40 bytes）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct CrossRingCallFrame {
    /// 魔術標記 `0x4152_4354` (`"ARCT"`)
    pub magic: u32,
    /// `arctypon-bindgen` 分配的宿主函數綁定編號
    pub binding_id: u32,
    /// 目標存檔/分區位址
    pub target_addr: SaveAddress,
    /// 保留對齊欄位
    pub reserved: u16,
    /// 本次呼叫聲明的最低能力需求
    pub required_caps: u64,
    /// 本次呼叫預扣的宿主算力燃料預算
    pub host_fuel_cost: u64,
    /// 使用者空間 Payload 緩衝區位址
    pub payload_ptr: u64,
    /// 使用者空間 Payload 長度（位元組）
    pub payload_len: u32,
    /// 標頭校驗碼
    pub checksum: u32,
}

impl CrossRingCallFrame {
    /// 跨環呼叫魔術常數 `"ARCT"`。
    pub const MAGIC: u32 = 0x4152_4354;

    /// 驗證標頭魔術數與 Payload 長度上限。
    #[inline]
    pub const fn validate_header(&self, max_payload: u32) -> bool {
        self.magic == Self::MAGIC && self.payload_len <= max_payload
    }
}

/// 單一真相來源腳本引擎規格（App、審計工具與 Ring 0 預檢共用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineSpec {
    /// 迴圈入口／回跳熔斷上限（`max_operations`）
    pub max_operations: u64,
    /// 最大函數呼叫深度
    pub max_call_levels: usize,
    /// 最大表達式嵌套深度
    pub max_expr_depth: usize,
    /// 最大字串位元組長度
    pub max_string_size: usize,
    /// 最大陣列元素數量
    pub max_array_size: usize,
    /// 強制禁用 `unchecked` 檢查跳過（必須恆為 `true`）
    pub forbid_unchecked: bool,
}

impl EngineSpec {
    /// V1-FINAL 預設確定性生產引擎規格。
    pub const V1_DEFAULT: Self = Self {
        max_operations: 10_000,
        max_call_levels: 16,
        max_expr_depth: 16,
        max_string_size: 4096,
        max_array_size: 256,
        forbid_unchecked: true,
    };

    /// 驗證引擎規格是否符合 V1-FINAL 安全憲法紅線。
    #[inline]
    pub const fn validate(&self) -> bool {
        self.forbid_unchecked
            && self.max_operations > 0
            && self.max_call_levels > 0
            && self.max_expr_depth > 0
    }
}

/// `.hmod` Spawn Gate 預檢標頭（驗證 Grain ABI 指紋、零殘留 AST 與雜湊簽章）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct HmodGrainHeader {
    /// 目標架構指標寬度（`64`）
    pub pointer_width: u8,
    /// 整數寬度（`64`）
    pub int_width: u8,
    /// 浮點模式（`0` = `no_float` 強制零浮點）
    pub float_mode: u8,
    /// 保留對齊
    pub pad: u8,
    /// 殘留未編譯 AST 節點數（生產環境強制必須為 `0`）
    pub residual_ast_count: u32,
    /// 單次步進最大迴圈回跳熔斷上限
    pub max_operations: u64,
    /// 預期的 `.rgrn` 位元碼 64-bit FNV-1a 雜湊值
    pub expected_rgrn_hash: u64,
}

/// Spawn Gate 拒絕原因（完整列舉）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnGateError {
    /// 目標架構字寬與當前核心不符
    AbiWidthMismatch,
    /// 生產環境禁止啟用浮點數
    FloatNotAllowed,
    /// 偵測到殘留 AST（違反 `residual_count == 0` 紅線）
    ResidualAstDetected,
    /// 配額未設定（`max_operations == 0` 恐導致無窮迴圈）
    ZeroOperationQuota,
    /// `.rgrn` 位元組碼現場雜湊不符（檔案遭竄改或損毀）
    HashMismatch,
}

/// 計算位元組切片的確定性 64-bit FNV-1a 雜湊。
#[inline]
pub const fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    hash
}

/// Ring 0 Spawn Gate 現場驗證 `.hmod` 內嵌的 `.rgrn` 位元組碼是否符合 V1-FINAL 安全憲法。
pub fn verify_hmod_spawn_gate(
    header: &HmodGrainHeader,
    rgrn_bytes: &[u8],
) -> Result<(), SpawnGateError> {
    if header.pointer_width != 64 || header.int_width != 64 {
        return Err(SpawnGateError::AbiWidthMismatch);
    }
    if header.float_mode != 0 {
        return Err(SpawnGateError::FloatNotAllowed);
    }
    if header.residual_ast_count != 0 {
        return Err(SpawnGateError::ResidualAstDetected);
    }
    if header.max_operations == 0 {
        return Err(SpawnGateError::ZeroOperationQuota);
    }
    if fnv1a_64(rgrn_bytes) != header.expected_rgrn_hash {
        return Err(SpawnGateError::HashMismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_address_and_monotonic_token_enforce_partition_isolation() {
        let root_caps = CapabilityMask::READ_DATAPACK | CapabilityMask::EXEC_GRAIN;
        let root = CapabilityToken::root(root_caps, 0b0000_0000_0000_0111); // 允許分區 0, 1, 2

        let Some(child) = root.attenuate(CapabilityMask::READ_DATAPACK, 0b0000_0000_0000_0010)
        else {
            return;
        };

        let Some(addr_p1) = SaveAddress::new(1, 2, 10) else {
            return;
        };
        let Some(addr_p2) = SaveAddress::new(2, 0, 1) else {
            return;
        };

        assert_eq!(addr_p1.partition(), 1);
        assert_eq!(addr_p1.dir(), 2);
        assert_eq!(addr_p1.file(), 10);

        assert!(child.authorize_call(CapabilityMask::READ_DATAPACK, addr_p1));
        assert!(!child.authorize_call(CapabilityMask::READ_DATAPACK, addr_p2));
        assert!(!child.authorize_call(CapabilityMask::EXEC_GRAIN, addr_p1));

        // 試圖擴權必須被拒絕
        assert!(
            child
                .attenuate(CapabilityMask::EXEC_GRAIN, 0b0010)
                .is_none()
        );
        assert!(
            child
                .attenuate(CapabilityMask::READ_DATAPACK, 0b1000)
                .is_none()
        );
    }

    #[test]
    fn spawn_gate_rejects_residual_ast_and_tampered_rgrn() {
        let payload = b"GRAIN_V1_BYTECODE";
        let valid_header = HmodGrainHeader {
            pointer_width: 64,
            int_width: 64,
            float_mode: 0,
            pad: 0,
            residual_ast_count: 0,
            max_operations: EngineSpec::V1_DEFAULT.max_operations,
            expected_rgrn_hash: fnv1a_64(payload),
        };
        assert_eq!(verify_hmod_spawn_gate(&valid_header, payload), Ok(()));
        assert!(EngineSpec::V1_DEFAULT.validate());

        let ast_header = HmodGrainHeader {
            residual_ast_count: 1,
            ..valid_header
        };
        assert_eq!(
            verify_hmod_spawn_gate(&ast_header, payload),
            Err(SpawnGateError::ResidualAstDetected)
        );
        assert_eq!(
            verify_hmod_spawn_gate(&valid_header, b"GRAIN_V1_TAMPERED"),
            Err(SpawnGateError::HashMismatch)
        );
    }
}
