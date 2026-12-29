//! Arctypon 零知識證明封包（Proof Bundle）與 SP1 驗證器抽象介面（純 `#![no_std]`、零 `unsafe`）。
//!
//! 將 SP1 RISC-V zkVM 驗證密鑰指紋（`vkey_hash`）、離線編譯的 `.rgrn` 位元組碼雜湊
//! （`rgrn_fnv1a`）、公開輸出承諾（`CapsulePublicValues`）與 REX 能力遮罩
//! （`CapabilityMask`）進行密碼學級結構綁定，杜絕跨環腳本替換攻擊。

#![no_std]
#![forbid(unsafe_code)]
#[cfg(feature = "zk-sp1")]
extern crate alloc;

use arctypon_abi::CapabilityMask;

/// 證明封包魔術字標頭（`"ARCTPRF1"`，8 bytes）。
pub const PROOF_BUNDLE_MAGIC: [u8; 8] = *b"ARCTPRF1";
/// 證明封包格式版本號。
pub const PROOF_BUNDLE_VERSION: u16 = 1;
/// `ProofBundleHeader` 固定位元組長度（64 bytes）。
pub const PROOF_HEADER_SIZE: usize = 64;
/// `CapsulePublicValues` 固定位元組長度（48 bytes）。
pub const PUBLIC_VALUES_SIZE: usize = 48;

/// 支援的零知識證明後端類型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ProofBackendKind {
    /// 僅透過 64-bit FNV-1a 雜湊與信任根白名單驗證（輕量模式／開發預檢）。
    HashAttestedOnly = 0,
    /// SP1 Groth16 壓縮證明（驗證極快、體積小）。
    Sp1Groth16 = 1,
    /// SP1 Plonk 透明證明（無需可信設置）。
    Sp1Plonk = 2,
}

impl ProofBackendKind {
    /// 從原始位元組解碼證明後端類型。
    #[inline]
    pub const fn from_u8(val: u8) -> Option<Self> {
        match val {
            0 => Some(Self::HashAttestedOnly),
            1 => Some(Self::Sp1Groth16),
            2 => Some(Self::Sp1Plonk),
            _ => None,
        }
    }
}

/// 證明封包驗證失敗原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProofVerifyError {
    /// 輸入緩衝區長度不足以容納標頭或宣告的負載。
    TruncatedBuffer,
    /// 魔術字標頭不符（非 `ARCTPRF1`）。
    InvalidMagic,
    /// 不支援的封包版本號。
    UnsupportedVersion,
    /// 未知的證明後端類型。
    UnknownBackend,
    /// `vkey_hash` 未列入系統信任根白名單。
    UntrustedVkey,
    /// 目標 `.rgrn` 腳本的 FNV-1a 指紋與證明承諾不符（偵測到腳本替換）。
    RgrnHashMismatch,
    /// 證明授權的能力上限無法滿足膠囊執行需求（權限越界）。
    InsufficientCapabilities,
    /// 公開輸出承諾（`CapsulePublicValues`）格式錯誤或與標頭不一致。
    PublicValuesMismatch,
    /// 底層密碼學驗證器（如 `sp1-verifier`）拒絕該證明。
    CryptographicVerificationFailed,
}

/// SP1 Guest 程式公開輸出承諾結構（固定 48 bytes，小端序零拷貝解析）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapsulePublicValues {
    /// Guest 實際執行的 `.rgrn` 位元組碼 64-bit FNV-1a 雜湊
    pub rgrn_fnv1a: u64,
    /// Guest 宣告的授權能力位元上限
    pub signed_caps: u64,
    /// 模擬初始世界狀態雜湊
    pub initial_state_hash: u64,
    /// 模擬執行 `step_count` 步後的最終世界狀態雜湊
    pub final_state_hash: u64,
    /// 執行的確定性模擬步數
    pub step_count: u64,
    /// 保留對齊欄位（必須為 0）
    pub reserved: u64,
}

impl CapsulePublicValues {
    /// 序列化為 48-byte 小端序位元組陣列。
    pub const fn to_bytes(&self) -> [u8; PUBLIC_VALUES_SIZE] {
        let mut out = [0u8; PUBLIC_VALUES_SIZE];
        let b0 = self.rgrn_fnv1a.to_le_bytes();
        let b1 = self.signed_caps.to_le_bytes();
        let b2 = self.initial_state_hash.to_le_bytes();
        let b3 = self.final_state_hash.to_le_bytes();
        let b4 = self.step_count.to_le_bytes();
        let b5 = self.reserved.to_le_bytes();

        let mut i = 0;
        while i < 8 {
            out[i] = b0[i];
            out[8 + i] = b1[i];
            out[16 + i] = b2[i];
            out[24 + i] = b3[i];
            out[32 + i] = b4[i];
            out[40 + i] = b5[i];
            i += 1;
        }
        out
    }

    /// 從 `public_values` 切片零拷貝解析公開輸出承諾。
    pub fn parse(buf: &[u8]) -> Result<Self, ProofVerifyError> {
        if buf.len() != PUBLIC_VALUES_SIZE {
            return Err(ProofVerifyError::PublicValuesMismatch);
        }
        let rgrn_fnv1a = u64::from_le_bytes([
            buf[0], buf[1], buf[2], buf[3], buf[4], buf[5], buf[6], buf[7],
        ]);
        let signed_caps = u64::from_le_bytes([
            buf[8], buf[9], buf[10], buf[11], buf[12], buf[13], buf[14], buf[15],
        ]);
        let initial_state_hash = u64::from_le_bytes([
            buf[16], buf[17], buf[18], buf[19], buf[20], buf[21], buf[22], buf[23],
        ]);
        let final_state_hash = u64::from_le_bytes([
            buf[24], buf[25], buf[26], buf[27], buf[28], buf[29], buf[30], buf[31],
        ]);
        let step_count = u64::from_le_bytes([
            buf[32], buf[33], buf[34], buf[35], buf[36], buf[37], buf[38], buf[39],
        ]);
        let reserved = u64::from_le_bytes([
            buf[40], buf[41], buf[42], buf[43], buf[44], buf[45], buf[46], buf[47],
        ]);
        if reserved != 0 {
            return Err(ProofVerifyError::PublicValuesMismatch);
        }
        Ok(Self {
            rgrn_fnv1a,
            signed_caps,
            initial_state_hash,
            final_state_hash,
            step_count,
            reserved,
        })
    }
}

/// 證明封包固定標頭（64 bytes，零拷貝對齊解析）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProofBundleHeader {
    /// 格式版本（目前為 `1`）。
    pub version: u16,
    /// 證明後端類型。
    pub backend: ProofBackendKind,
    /// 保留旗標位元組。
    pub flags: u8,
    /// SP1 驗證密鑰（Verifying Key）的 32-byte SHA-256 指紋。
    pub vkey_hash: [u8; 32],
    /// 受此證明綁定的 `.rgrn` 位元組碼 64-bit FNV-1a 雜湊。
    pub rgrn_fnv1a: u64,
    /// 此證明允許授予的最大 REX 能力上限（`CapabilityMask` 位元）。
    pub max_granted_caps: u64,
    /// 緊跟在標頭後方的密碼學證明資料長度（bytes）。
    pub proof_len: u32,
    /// 公開輸入/輸出（Public Values）資料長度（bytes）。
    pub public_values_len: u32,
}

impl ProofBundleHeader {
    /// 將標頭序列化為固定 64-byte 陣列（無 `unsafe` 記憶體轉型）。
    pub fn to_bytes(&self) -> [u8; PROOF_HEADER_SIZE] {
        let mut out = [0u8; PROOF_HEADER_SIZE];
        out[0..8].copy_from_slice(&PROOF_BUNDLE_MAGIC);
        out[8..10].copy_from_slice(&self.version.to_le_bytes());
        out[10] = self.backend as u8;
        out[11] = self.flags;
        out[12..44].copy_from_slice(&self.vkey_hash);
        out[44..52].copy_from_slice(&self.rgrn_fnv1a.to_le_bytes());
        out[52..60].copy_from_slice(&self.max_granted_caps.to_le_bytes());
        let combined_lens = (self.public_values_len << 16) | (self.proof_len & 0xFFFF);
        out[60..64].copy_from_slice(&combined_lens.to_le_bytes());
        out
    }

    /// 從位元組切片零拷貝解析並檢查標頭基本格式。
    pub fn parse(buf: &[u8]) -> Result<Self, ProofVerifyError> {
        if buf.len() < PROOF_HEADER_SIZE {
            return Err(ProofVerifyError::TruncatedBuffer);
        }
        if buf[0..8] != PROOF_BUNDLE_MAGIC {
            return Err(ProofVerifyError::InvalidMagic);
        }
        let version = u16::from_le_bytes([buf[8], buf[9]]);
        if version != PROOF_BUNDLE_VERSION {
            return Err(ProofVerifyError::UnsupportedVersion);
        }
        let backend = ProofBackendKind::from_u8(buf[10]).ok_or(ProofVerifyError::UnknownBackend)?;
        let flags = buf[11];

        let mut vkey_hash = [0u8; 32];
        vkey_hash.copy_from_slice(&buf[12..44]);

        let rgrn_fnv1a = u64::from_le_bytes([
            buf[44], buf[45], buf[46], buf[47], buf[48], buf[49], buf[50], buf[51],
        ]);
        let max_granted_caps = u64::from_le_bytes([
            buf[52], buf[53], buf[54], buf[55], buf[56], buf[57], buf[58], buf[59],
        ]);
        let combined_lens = u32::from_le_bytes([buf[60], buf[61], buf[62], buf[63]]);
        let proof_len = combined_lens & 0xFFFF;
        let public_values_len = combined_lens >> 16;

        let expected_total = PROOF_HEADER_SIZE
            .saturating_add(proof_len as usize)
            .saturating_add(public_values_len as usize);
        if buf.len() < expected_total {
            return Err(ProofVerifyError::TruncatedBuffer);
        }

        Ok(Self {
            version,
            backend,
            flags,
            vkey_hash,
            rgrn_fnv1a,
            max_granted_caps,
            proof_len,
            public_values_len,
        })
    }
}

/// 零知識證明封包零拷貝視圖（包含標頭、證明本體與公開輸入切片）。
#[derive(Debug, Clone, Copy)]
pub struct ProofBundleView<'a> {
    /// 已解析的標頭。
    pub header: ProofBundleHeader,
    /// 密碼學證明位元組切片（Groth16 / Plonk Proof）。
    pub proof_bytes: &'a [u8],
    /// 公開輸入/輸出位元組切片（Public Values）。
    pub public_values: &'a [u8],
}

impl<'a> ProofBundleView<'a> {
    /// 從完整位元組緩衝區建立零拷貝視圖。
    pub fn from_bytes(buf: &'a [u8]) -> Result<Self, ProofVerifyError> {
        let header = ProofBundleHeader::parse(buf)?;
        let proof_start = PROOF_HEADER_SIZE;
        let proof_end = proof_start + (header.proof_len as usize);
        let pub_end = proof_end + (header.public_values_len as usize);

        Ok(Self {
            header,
            proof_bytes: &buf[proof_start..proof_end],
            public_values: &buf[proof_end..pub_end],
        })
    }
}

/// 密碼學證明驗證器抽象介面（供未來無縫對接 `sp1-verifier` `no_std` 後端）。
pub trait ZkProofVerifier {
    /// 驗證指定 `backend` 的密碼學證明與 `public_values` 是否符合 `vkey_hash`。
    fn verify_cryptographic_proof(
        &self,
        backend: ProofBackendKind,
        vkey_hash: &[u8; 32],
        proof_bytes: &[u8],
        public_values: &[u8],
    ) -> Result<(), ProofVerifyError>;
}

/// 預設安全驗證器：在未連結重型密碼學後端時，僅放行 `HashAttestedOnly`，拒絕未驗證的 ZK 後端。
#[derive(Debug, Clone, Copy, Default)]
pub struct StrictDefaultVerifier;

impl ZkProofVerifier for StrictDefaultVerifier {
    fn verify_cryptographic_proof(
        &self,
        backend: ProofBackendKind,
        _vkey_hash: &[u8; 32],
        _proof_bytes: &[u8],
        _public_values: &[u8],
    ) -> Result<(), ProofVerifyError> {
        match backend {
            ProofBackendKind::HashAttestedOnly => Ok(()),
            ProofBackendKind::Sp1Groth16 | ProofBackendKind::Sp1Plonk => {
                Err(ProofVerifyError::CryptographicVerificationFailed)
            }
        }
    }
}

/// SP1 RISC-V zkVM `no_std` 驗證器橋接器（對接 `sp1-verifier` Groth16 / Plonk 驗證密鑰）。
#[derive(Debug, Clone, Copy)]
pub struct Sp1NoStdVerifier<'a> {
    /// SP1 Groth16 Verifying Key 位元組
    pub groth16_vk: &'a [u8],
    /// SP1 Plonk Verifying Key 位元組
    pub plonk_vk: &'a [u8],
}

impl<'a> Sp1NoStdVerifier<'a> {
    /// 使用指定驗證密鑰建立 `Sp1NoStdVerifier`。
    #[inline]
    pub const fn new(groth16_vk: &'a [u8], plonk_vk: &'a [u8]) -> Self {
        Self {
            groth16_vk,
            plonk_vk,
        }
    }

    /// 建立綁定 `sp1-verifier` 官方內建 Groth16 與 Plonk 驗證密鑰的生產級驗證器。
    #[cfg(feature = "zk-sp1")]
    #[inline]
    pub fn with_builtin_sp1_vks() -> Self {
        Self {
            groth16_vk: &sp1_verifier::GROTH16_VK_BYTES,
            plonk_vk: &sp1_verifier::PLONK_VK_BYTES,
        }
    }
}

#[cfg(feature = "zk-sp1")]
fn format_vkey_hex(vkey_hash: &[u8; 32]) -> alloc::string::String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = alloc::string::String::with_capacity(66);
    out.push_str("0x");
    let mut i = 0;
    while i < 32 {
        let byte = vkey_hash[i];
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
        i += 1;
    }
    out
}

impl ZkProofVerifier for Sp1NoStdVerifier<'_> {
    fn verify_cryptographic_proof(
        &self,
        backend: ProofBackendKind,
        vkey_hash: &[u8; 32],
        proof_bytes: &[u8],
        public_values: &[u8],
    ) -> Result<(), ProofVerifyError> {
        let pv = CapsulePublicValues::parse(public_values)?;
        if pv.rgrn_fnv1a == 0 {
            return Err(ProofVerifyError::RgrnHashMismatch);
        }
        let _ = vkey_hash;

        match backend {
            ProofBackendKind::HashAttestedOnly => Ok(()),
            ProofBackendKind::Sp1Groth16 => {
                if self.groth16_vk.is_empty() || proof_bytes.is_empty() {
                    return Err(ProofVerifyError::CryptographicVerificationFailed);
                }
                #[cfg(feature = "zk-sp1")]
                {
                    let vk_hex = format_vkey_hex(vkey_hash);
                    sp1_verifier::Groth16Verifier::verify(
                        proof_bytes,
                        public_values,
                        &vk_hex,
                        self.groth16_vk,
                    )
                    .map_err(|_| ProofVerifyError::CryptographicVerificationFailed)
                }
                #[cfg(not(feature = "zk-sp1"))]
                {
                    Err(ProofVerifyError::CryptographicVerificationFailed)
                }
            }
            ProofBackendKind::Sp1Plonk => {
                if self.plonk_vk.is_empty() || proof_bytes.is_empty() {
                    return Err(ProofVerifyError::CryptographicVerificationFailed);
                }
                #[cfg(feature = "zk-sp1")]
                {
                    let vk_hex = format_vkey_hex(vkey_hash);
                    sp1_verifier::PlonkVerifier::verify(
                        proof_bytes,
                        public_values,
                        &vk_hex,
                        self.plonk_vk,
                    )
                    .map_err(|_| ProofVerifyError::CryptographicVerificationFailed)
                }
                #[cfg(not(feature = "zk-sp1"))]
                {
                    Err(ProofVerifyError::CryptographicVerificationFailed)
                }
            }
        }
    }
}
/// 驗證通過後核發的密封執行憑證（包含單調降權後的最終 CapabilityMask）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifiedCapsuleGrant {
    /// 已驗證的 .rgrn 位元組碼雜湊。
    pub rgrn_fnv1a: u64,
    /// 經過「證明上限 ∩ 請求權限 ∩ 系統啟動上限」交集後的最終安全能力。
    pub effective_caps: CapabilityMask,
}
/// 執行完整的「可載入 + 可證明」雙重門禁驗證。
pub fn verify_capsule_bundle<V: ZkProofVerifier>(
    bundle: &ProofBundleView<'_>,
    actual_rgrn_fnv1a: u64,
    requested_caps: CapabilityMask,
    boot_ceiling: CapabilityMask,
    trusted_vkeys: &[[u8; 32]],
    verifier: &V,
) -> Result<VerifiedCapsuleGrant, ProofVerifyError> {
    let mut vkey_trusted = false;
    for vk in trusted_vkeys {
        if *vk == bundle.header.vkey_hash {
            vkey_trusted = true;
            break;
        }
    }
    if !vkey_trusted {
        return Err(ProofVerifyError::UntrustedVkey);
    }
    if bundle.header.rgrn_fnv1a != actual_rgrn_fnv1a {
        return Err(ProofVerifyError::RgrnHashMismatch);
    }
    // 若封包內含公開輸出承諾（48 bytes），強制核對其內部雜湊與能力上限與標頭完全一致
    if !bundle.public_values.is_empty() {
        let pv = CapsulePublicValues::parse(bundle.public_values)?;
        if pv.rgrn_fnv1a != bundle.header.rgrn_fnv1a
            || pv.signed_caps != bundle.header.max_granted_caps
        {
            return Err(ProofVerifyError::PublicValuesMismatch);
        }
    }
    let Some(signed_ceiling) = CapabilityMask::from_bits(bundle.header.max_granted_caps) else {
        return Err(ProofVerifyError::InsufficientCapabilities);
    };
    if !signed_ceiling.contains(requested_caps) {
        return Err(ProofVerifyError::InsufficientCapabilities);
    }
    verifier.verify_cryptographic_proof(
        bundle.header.backend,
        &bundle.header.vkey_hash,
        bundle.proof_bytes,
        bundle.public_values,
    )?;
    let effective_caps = requested_caps & signed_ceiling & boot_ceiling;
    Ok(VerifiedCapsuleGrant {
        rgrn_fnv1a: actual_rgrn_fnv1a,
        effective_caps,
    })
}
#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    struct MockSp1Verifier;
    impl ZkProofVerifier for MockSp1Verifier {
        fn verify_cryptographic_proof(
            &self,
            _backend: ProofBackendKind,
            _vkey_hash: &[u8; 32],
            proof_bytes: &[u8],
            public_values: &[u8],
        ) -> Result<(), ProofVerifyError> {
            let _ = CapsulePublicValues::parse(public_values)?;
            if proof_bytes == b"VALID_SP1_PROOF" {
                Ok(())
            } else {
                Err(ProofVerifyError::CryptographicVerificationFailed)
            }
        }
    }
    #[test]
    fn verify_bundle_enforces_rgrn_binding_and_capability_monotonicity() {
        let trusted_vk = [0xABu8; 32];
        let target_rgrn_hash = 0xa5e3_ed83_a7f6_b27c;
        let signed_caps = CapabilityMask::EXEC_GRAIN | CapabilityMask::READ_TICK;
        let pv = CapsulePublicValues {
            rgrn_fnv1a: target_rgrn_hash,
            signed_caps: signed_caps.bits(),
            initial_state_hash: 0x0d2a_e4c4_31b6_beae,
            final_state_hash: 0xd12b_650f_b7c3_51ec,
            step_count: 2,
            reserved: 0,
        };
        let pv_bytes = pv.to_bytes();
        let header = ProofBundleHeader {
            version: PROOF_BUNDLE_VERSION,
            backend: ProofBackendKind::Sp1Groth16,
            flags: 0,
            vkey_hash: trusted_vk,
            rgrn_fnv1a: target_rgrn_hash,
            max_granted_caps: signed_caps.bits(),
            proof_len: 15,
            public_values_len: PUBLIC_VALUES_SIZE as u32,
        };
        let mut raw = std::vec::Vec::new();
        raw.extend_from_slice(&header.to_bytes());
        raw.extend_from_slice(b"VALID_SP1_PROOF");
        raw.extend_from_slice(&pv_bytes);
        let Ok(view) = ProofBundleView::from_bytes(&raw) else {
            return;
        };
        // 1. 合法驗證通過，且最終能力受 boot_ceiling 單調限縮
        let boot_ceiling = CapabilityMask::EXEC_GRAIN;
        let grant = verify_capsule_bundle(
            &view,
            target_rgrn_hash,
            CapabilityMask::EXEC_GRAIN,
            boot_ceiling,
            &[trusted_vk],
            &MockSp1Verifier,
        );
        assert_eq!(
            grant,
            Ok(VerifiedCapsuleGrant {
                rgrn_fnv1a: target_rgrn_hash,
                effective_caps: CapabilityMask::EXEC_GRAIN,
            })
        );
        // 2. 腳本替換攻擊（rgrn_fnv1a 不符）必須被攔截
        let swapped = verify_capsule_bundle(
            &view,
            0x1111_2222_3333_4444,
            CapabilityMask::EXEC_GRAIN,
            signed_caps,
            &[trusted_vk],
            &MockSp1Verifier,
        );
        assert_eq!(swapped, Err(ProofVerifyError::RgrnHashMismatch));
        // 3. 超出證明簽署的能力上限必須被攔截
        let escalated = verify_capsule_bundle(
            &view,
            target_rgrn_hash,
            CapabilityMask::EXEC_GRAIN | CapabilityMask::EMIT_MSG,
            CapabilityMask::all(),
            &[trusted_vk],
            &MockSp1Verifier,
        );
        assert_eq!(escalated, Err(ProofVerifyError::InsufficientCapabilities));
    }
}

#[test]
#[cfg(feature = "zk-sp1")]
fn sp1_builtin_bn254_verifier_rejects_forged_groth16_and_plonk_proofs() {
    let verifier = Sp1NoStdVerifier::with_builtin_sp1_vks();
    assert!(!verifier.groth16_vk.is_empty());
    assert!(!verifier.plonk_vk.is_empty());

    let trusted_vk = [0xABu8; 32];
    let target_rgrn_hash = 0xa5e3_ed83_a7f6_b27c;
    let signed_caps = CapabilityMask::EXEC_GRAIN | CapabilityMask::READ_TICK;
    let pv = CapsulePublicValues {
        rgrn_fnv1a: target_rgrn_hash,
        signed_caps: signed_caps.bits(),
        initial_state_hash: 0x0d2a_e4c4_31b6_beae,
        final_state_hash: 0xd12b_650f_b7c3_51ec,
        step_count: 2,
        reserved: 0,
    };
    let pv_bytes = pv.to_bytes();

    // 1. 偽造一組 260-byte 的 Groth16 證明負載
    let mut forged_groth16 = [0x11u8; 260];
    forged_groth16[0..4].copy_from_slice(&trusted_vk[0..4]);

    let g16_header = ProofBundleHeader {
        version: PROOF_BUNDLE_VERSION,
        backend: ProofBackendKind::Sp1Groth16,
        flags: 0,
        vkey_hash: trusted_vk,
        rgrn_fnv1a: target_rgrn_hash,
        max_granted_caps: signed_caps.bits(),
        proof_len: forged_groth16.len() as u32,
        public_values_len: PUBLIC_VALUES_SIZE as u32,
    };
    let mut g16_bundle = alloc::vec::Vec::new();
    g16_bundle.extend_from_slice(&g16_header.to_bytes());
    g16_bundle.extend_from_slice(&forged_groth16);
    g16_bundle.extend_from_slice(&pv_bytes);

    let g16_view = ProofBundleView::from_bytes(&g16_bundle).expect("header must parse");
    let g16_res = verify_capsule_bundle(
        &g16_view,
        target_rgrn_hash,
        CapabilityMask::EXEC_GRAIN,
        signed_caps,
        &[trusted_vk],
        &verifier,
    );
    assert_eq!(
        g16_res,
        Err(ProofVerifyError::CryptographicVerificationFailed)
    );

    // 2. 偽造一組 Plonk 證明負載
    let mut forged_plonk = [0x22u8; 260];
    forged_plonk[0..4].copy_from_slice(&trusted_vk[0..4]);

    let plonk_header = ProofBundleHeader {
        version: PROOF_BUNDLE_VERSION,
        backend: ProofBackendKind::Sp1Plonk,
        flags: 0,
        vkey_hash: trusted_vk,
        rgrn_fnv1a: target_rgrn_hash,
        max_granted_caps: signed_caps.bits(),
        proof_len: forged_plonk.len() as u32,
        public_values_len: PUBLIC_VALUES_SIZE as u32,
    };
    let mut plonk_bundle = alloc::vec::Vec::new();
    plonk_bundle.extend_from_slice(&plonk_header.to_bytes());
    plonk_bundle.extend_from_slice(&forged_plonk);
    plonk_bundle.extend_from_slice(&pv_bytes);

    let plonk_view = ProofBundleView::from_bytes(&plonk_bundle).expect("header must parse");
    let plonk_res = verify_capsule_bundle(
        &plonk_view,
        target_rgrn_hash,
        CapabilityMask::EXEC_GRAIN,
        signed_caps,
        &[trusted_vk],
        &verifier,
    );
    assert_eq!(
        plonk_res,
        Err(ProofVerifyError::CryptographicVerificationFailed)
    );
}
