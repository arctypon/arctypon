// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pure `.rgrn` sealed capsule format, cryptographic trailer verification,
//! and monotonic capability admission gate (`#![no_std]`, zero-alloc).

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
use arctypon_bindgen::{EngineSpec, HmodGrainHeader, verify_hmod_spawn_gate};
use arctypon_proof::{PROOF_BUNDLE_VERSION, ProofBackendKind, ProofBundleHeader};

/// Magic bytes identifying a v1 Arctypon Sealed Capsule Manifest (`ARCTCAP1`).
pub const CAPSULE_MANIFEST_MAGIC: [u8; 8] = *b"ARCTCAP1";
/// Magic bytes identifying a v1 Arctypon Sealed Capsule Trailer (`ARCTTRL1`).
pub const CAPSULE_TRAILER_MAGIC: [u8; 8] = *b"ARCTTRL1";

/// Current binary format version for `.acaps` sealed capsules.
pub const CAPSULE_FORMAT_VERSION: u16 = 1;
/// Fixed byte size of [`CapsuleManifest`].
pub const CAPSULE_MANIFEST_SIZE: usize = 64;
/// Fixed byte size of [`CapsuleTrailer`].
pub const CAPSULE_TRAILER_SIZE: usize = 128;

/// Manifest flag permitting monotonic child capsule or hot-reload derivation.
pub const MANIFEST_FLAG_ALLOW_CHILD_DERIVE: u16 = 0x0001;
const MANIFEST_KNOWN_FLAGS: u16 = MANIFEST_FLAG_ALLOW_CHILD_DERIVE;

/// Errors returned during zero-alloc capsule parsing, verification, or admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapsuleError {
    /// Input byte slice is shorter than the required header, payload, or trailer size.
    BufferTooShort,
    /// Manifest magic bytes do not match `ARCTCAP1`.
    InvalidManifestMagic,
    /// Capsule format version is unsupported by this kernel build.
    UnsupportedVersion,
    /// Manifest contains undefined flag bits.
    UnknownManifestFlags,
    /// Reserved alignment field in manifest is non-zero.
    NonZeroReservedField,
    /// Manifest or `.rgrn` FNV-1a checksum verification failed.
    ManifestIntegrityMismatch,
    /// Embedded `.rgrn` bytecode length is zero.
    EmptyGrainPayload,
    /// Total `.acaps` buffer length is not aligned to an 8-byte boundary.
    UnalignedBufferLength,
    /// Alignment padding bytes between `.rgrn` payload and trailer are non-zero.
    NonZeroAlignmentPadding,
    /// Embedded `.rgrn` payload failed `verify_hmod_spawn_gate` checks.
    InvalidGrainBytecode,
    /// Trailer magic bytes do not match `ARCTTRL1`.
    InvalidTrailerMagic,
    /// Trailer hashes or proof header do not match the manifest and `.rgrn` payload.
    TrailerBindingMismatch,
    /// Deterministic 32-byte trailer seal verification failed.
    TrailerSealMismatch,
    /// Capability bitmask contains undefined ghost capability bits.
    UnknownCapabilityBits,
    /// Capsule `policy_epoch` is older than the host/kernel minimum required epoch.
    PolicyEpochRollback,
    /// Requested capabilities exceed the union of `required_caps` and `optional_caps`.
    ExceedsManifestEnvelope,
    /// Manifest `required_caps` exceed the trailer's `signed_caps_ceiling`.
    ExceedsSignedCeiling,
    /// Resulting attenuated capability grant does not cover all `required_caps`.
    MissingRequiredCapability,
    /// Manifest flags forbid child capsule or hot-reload derivation.
    ChildDerivationForbidden,
    /// Derived child capsule requests capabilities or partitions beyond parent grant.
    ChildExceedsParentGrant,
    /// Manifest `max_operations` is zero or exceeds `EngineSpec::V1_DEFAULT`.
    OperationsLimitExceeded,
    /// Post-quantum ML-DSA-65 public key or signature byte length is malformed.
    InvalidPqcKeyOrSignatureFormat,
    /// Post-quantum ML-DSA-65 signature verification failed.
    PqcSignatureVerificationFailed,
}

/// Three-state cross-ring syscall capability verdict (inspired by NØNOS contract dispatch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyscallVerdict {
    /// Capability is held by the admitted capsule instance.
    Allow,
    /// Capability is declared in the manifest envelope, but not granted to this instance (`-EPERM`).
    DenyEperm,
    /// Capability was never declared in the manifest envelope; triggers `arctyplance` kill (`SIGSYS`).
    TerminateSigsys,
}

/// Fixed 64-byte capsule manifest header (`0x00..0x40`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapsuleManifest {
    /// Binary format version (`1`).
    pub version: u16,
    /// Manifest behavioral flags (e.g. [`MANIFEST_FLAG_ALLOW_CHILD_DERIVE`]).
    pub flags: u16,
    /// Monotonic policy epoch to prevent stale policy rollback.
    pub policy_epoch: u32,
    /// Mandatory capabilities required for the capsule to spawn.
    pub required_caps: CapabilityMask,
    /// Optional capabilities that may be granted up to the manifest envelope.
    pub optional_caps: CapabilityMask,
    /// Maximum Grain VM loop/back-edge operation budget.
    pub max_operations: u64,
    /// Exact unpadded byte length of the embedded `.rgrn` payload.
    pub rgrn_len: u32,
    /// Authorized 16-bit `SaveAddress` partition bitmask.
    pub partition_mask: u16,
    /// 64-bit FNV-1a digest of the embedded `.rgrn` bytecode.
    pub rgrn_fnv1a: u64,
    /// 64-bit FNV-1a digest covering the first 56 bytes of this manifest.
    pub manifest_fnv1a: u64,
}

/// FIPS 204 ML-DSA-65 encoded public key length in bytes (`1952`).
pub const MLDSA65_PUBLIC_KEY_LEN: usize = 1952;
/// FIPS 204 ML-DSA-65 encoded detached signature length in bytes (`3309`).
pub const MLDSA65_SIGNATURE_LEN: usize = 3309;

impl<'a> CapsuleView<'a> {
    /// Builds the canonical 32-byte commitment message signed by ML-DSA-65 for this capsule.
    pub fn pqc_commitment_message(&self) -> [u8; 32] {
        let mut msg = [0u8; 32];
        msg[0..8].copy_from_slice(&CAPSULE_MANIFEST_MAGIC);
        msg[8..16].copy_from_slice(&self.manifest.manifest_fnv1a.to_le_bytes());
        msg[16..24].copy_from_slice(&self.manifest.rgrn_fnv1a.to_le_bytes());
        msg[24..32].copy_from_slice(&self.trailer.signed_caps_ceiling.bits().to_le_bytes());
        msg
    }

    /// Deterministically signs this capsule's canonical commitment using a 32-byte ML-DSA-65 seed.
    #[cfg(feature = "pqc-mldsa")]
    pub fn sign_commitment_mldsa65(
        &self,
        seed: &[u8; 32],
    ) -> Result<([u8; MLDSA65_PUBLIC_KEY_LEN], [u8; MLDSA65_SIGNATURE_LEN]), CapsuleError> {
        let msg = self.pqc_commitment_message();
        sign_mldsa65_seed(seed, &msg)
    }

    /// Verifies a detached FIPS 204 ML-DSA-65 signature over this capsule's canonical commitment.
    #[cfg(feature = "pqc-mldsa")]
    pub fn verify_commitment_mldsa65(
        &self,
        public_key_bytes: &[u8],
        signature_bytes: &[u8],
    ) -> Result<(), CapsuleError> {
        let msg = self.pqc_commitment_message();
        verify_mldsa65_bytes(public_key_bytes, &msg, signature_bytes)
    }
}

/// Deterministically derives an ML-DSA-65 keypair from `seed` and signs `message` (`#![no_std]`).
#[cfg(feature = "pqc-mldsa")]
pub fn sign_mldsa65_seed(
    seed: &[u8; 32],
    message: &[u8],
) -> Result<([u8; MLDSA65_PUBLIC_KEY_LEN], [u8; MLDSA65_SIGNATURE_LEN]), CapsuleError> {
    use ml_dsa::signature::Keypair;
    use ml_dsa::signature::Signer;
    use ml_dsa::{MlDsa65, SigningKey};

    let sk = SigningKey::<MlDsa65>::from_seed(&(*seed).into());
    let vk_encoded = sk.verifying_key().encode();
    let sig = sk.sign(message);
    let sig_encoded = sig.encode();

    let vk_slice: &[u8] = vk_encoded.as_ref();
    let sig_slice: &[u8] = sig_encoded.as_ref();

    let mut pk_out = [0u8; MLDSA65_PUBLIC_KEY_LEN];
    let mut sig_out = [0u8; MLDSA65_SIGNATURE_LEN];
    if vk_slice.len() != MLDSA65_PUBLIC_KEY_LEN || sig_slice.len() != MLDSA65_SIGNATURE_LEN {
        return Err(CapsuleError::InvalidPqcKeyOrSignatureFormat);
    }
    pk_out.copy_from_slice(vk_slice);
    sig_out.copy_from_slice(sig_slice);
    Ok((pk_out, sig_out))
}

/// Verifies a FIPS 204 ML-DSA-65 signature over `message` in pure `#![no_std]` mode.
#[cfg(feature = "pqc-mldsa")]
pub fn verify_mldsa65_bytes(
    public_key_bytes: &[u8],
    message: &[u8],
    signature_bytes: &[u8],
) -> Result<(), CapsuleError> {
    use ml_dsa::signature::Verifier;
    use ml_dsa::{EncodedSignature, EncodedVerifyingKey, MlDsa65, Signature, VerifyingKey};

    let enc_vk = EncodedVerifyingKey::<MlDsa65>::try_from(public_key_bytes)
        .map_err(|_| CapsuleError::InvalidPqcKeyOrSignatureFormat)?;
    let enc_sig = EncodedSignature::<MlDsa65>::try_from(signature_bytes)
        .map_err(|_| CapsuleError::InvalidPqcKeyOrSignatureFormat)?;

    let vk = VerifyingKey::<MlDsa65>::decode(&enc_vk);
    let sig = Signature::<MlDsa65>::decode(&enc_sig)
        .ok_or(CapsuleError::InvalidPqcKeyOrSignatureFormat)?;

    vk.verify(message, &sig)
        .map_err(|_| CapsuleError::PqcSignatureVerificationFailed)
}

impl CapsuleManifest {
    /// Returns the union of required and optional capabilities (`manifest_envelope`).
    #[inline]
    pub const fn envelope(&self) -> CapabilityMask {
        self.required_caps.union(self.optional_caps)
    }

    /// Serializes the manifest into a 64-byte little-endian array, computing `manifest_fnv1a`.
    pub fn to_bytes(&self) -> [u8; CAPSULE_MANIFEST_SIZE] {
        let mut out = [0u8; CAPSULE_MANIFEST_SIZE];
        out[0..8].copy_from_slice(&CAPSULE_MANIFEST_MAGIC);
        out[8..10].copy_from_slice(&self.version.to_le_bytes());
        out[10..12].copy_from_slice(&self.flags.to_le_bytes());
        out[12..16].copy_from_slice(&self.policy_epoch.to_le_bytes());
        out[16..24].copy_from_slice(&self.required_caps.bits().to_le_bytes());
        out[24..32].copy_from_slice(&self.optional_caps.bits().to_le_bytes());
        out[32..40].copy_from_slice(&self.max_operations.to_le_bytes());
        out[40..44].copy_from_slice(&self.rgrn_len.to_le_bytes());
        out[44..46].copy_from_slice(&self.partition_mask.to_le_bytes());
        out[46..48].copy_from_slice(&0u16.to_le_bytes());
        out[48..56].copy_from_slice(&self.rgrn_fnv1a.to_le_bytes());

        let digest = fnv1a_64(&out[0..56]);
        out[56..64].copy_from_slice(&digest.to_le_bytes());
        out
    }

    /// Parses and validates a 64-byte manifest slice without heap allocation.
    pub fn from_bytes(raw: &[u8]) -> Result<Self, CapsuleError> {
        if raw.len() < CAPSULE_MANIFEST_SIZE {
            return Err(CapsuleError::BufferTooShort);
        }
        if raw[0..8] != CAPSULE_MANIFEST_MAGIC {
            return Err(CapsuleError::InvalidManifestMagic);
        }

        let version = read_u16_le(raw, 8)?;
        if version != CAPSULE_FORMAT_VERSION {
            return Err(CapsuleError::UnsupportedVersion);
        }

        let flags = read_u16_le(raw, 10)?;
        if (flags & !MANIFEST_KNOWN_FLAGS) != 0 {
            return Err(CapsuleError::UnknownManifestFlags);
        }

        let policy_epoch = read_u32_le(raw, 12)?;
        let req_raw = read_u64_le(raw, 16)?;
        let opt_raw = read_u64_le(raw, 24)?;
        let required_caps =
            CapabilityMask::from_bits(req_raw).ok_or(CapsuleError::UnknownCapabilityBits)?;
        let optional_caps =
            CapabilityMask::from_bits(opt_raw).ok_or(CapsuleError::UnknownCapabilityBits)?;

        let max_operations = read_u64_le(raw, 32)?;
        if max_operations == 0 || max_operations > EngineSpec::V1_DEFAULT.max_operations {
            return Err(CapsuleError::OperationsLimitExceeded);
        }

        let rgrn_len = read_u32_le(raw, 40)?;
        if rgrn_len == 0 {
            return Err(CapsuleError::EmptyGrainPayload);
        }

        let partition_mask = read_u16_le(raw, 44)?;
        let reserved = read_u16_le(raw, 46)?;
        if reserved != 0 {
            return Err(CapsuleError::NonZeroReservedField);
        }

        let rgrn_fnv1a = read_u64_le(raw, 48)?;
        let manifest_fnv1a = read_u64_le(raw, 56)?;

        let computed_digest = fnv1a_64(&raw[0..56]);
        if computed_digest != manifest_fnv1a {
            return Err(CapsuleError::ManifestIntegrityMismatch);
        }

        Ok(Self {
            version,
            flags,
            policy_epoch,
            required_caps,
            optional_caps,
            max_operations,
            rgrn_len,
            partition_mask,
            rgrn_fnv1a,
            manifest_fnv1a,
        })
    }
}

/// Fixed 128-byte cryptographic trailer binding the manifest, `.rgrn` payload, and proof header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapsuleTrailer {
    /// Bound manifest FNV-1a digest (must match [`CapsuleManifest::manifest_fnv1a`]).
    pub manifest_fnv1a: u64,
    /// Bound `.rgrn` FNV-1a digest (must match [`CapsuleManifest::rgrn_fnv1a`]).
    pub rgrn_fnv1a: u64,
    /// Maximum capability ceiling attested by the signer.
    pub signed_caps_ceiling: CapabilityMask,
    /// Embedded 64-byte proof bundle header for `arctypon-proof` verification.
    pub proof_header: ProofBundleHeader,
    /// 32-byte deterministic integrity seal over manifest, payload, ceiling, and verification key.
    pub trailer_seal: [u8; 32],
}

impl CapsuleTrailer {
    /// Computes the deterministic 32-byte seal binding manifest, bytecode, ceiling, and vkey.
    pub fn compute_deterministic_seal(
        manifest_fnv1a: u64,
        rgrn_fnv1a: u64,
        signed_caps_ceiling: CapabilityMask,
        vkey_hash: &[u8; 32],
    ) -> [u8; 32] {
        let mut material = [0u8; 56];
        material[0..8].copy_from_slice(&manifest_fnv1a.to_le_bytes());
        material[8..16].copy_from_slice(&rgrn_fnv1a.to_le_bytes());
        material[16..24].copy_from_slice(&signed_caps_ceiling.bits().to_le_bytes());
        material[24..56].copy_from_slice(vkey_hash);
        let mut seal = [0u8; 32];
        let mut lane: u8 = 0;
        while lane < 4 {
            let mut tagged = [0u8; 57];
            tagged[0..56].copy_from_slice(&material);
            tagged[56] = lane;
            let h = fnv1a_64(&tagged);
            let start = (lane as usize) * 8;
            seal[start..start + 8].copy_from_slice(&h.to_le_bytes());
            lane += 1;
        }
        seal
    }
    /// Serializes the trailer into a 128-byte little-endian array.
    pub fn to_bytes(&self) -> [u8; CAPSULE_TRAILER_SIZE] {
        let mut out = [0u8; CAPSULE_TRAILER_SIZE];
        out[0..8].copy_from_slice(&CAPSULE_TRAILER_MAGIC);
        out[8..16].copy_from_slice(&self.manifest_fnv1a.to_le_bytes());
        out[16..24].copy_from_slice(&self.rgrn_fnv1a.to_le_bytes());
        out[24..32].copy_from_slice(&self.signed_caps_ceiling.bits().to_le_bytes());
        out[32..96].copy_from_slice(&self.proof_header.to_bytes());
        out[96..128].copy_from_slice(&self.trailer_seal);
        out
    }
    /// Parses and validates a 128-byte trailer slice without heap allocation.
    pub fn from_bytes(raw: &[u8]) -> Result<Self, CapsuleError> {
        if raw.len() < CAPSULE_TRAILER_SIZE {
            return Err(CapsuleError::BufferTooShort);
        }
        if raw[0..8] != CAPSULE_TRAILER_MAGIC {
            return Err(CapsuleError::InvalidTrailerMagic);
        }
        let manifest_fnv1a = read_u64_le(raw, 8)?;
        let rgrn_fnv1a = read_u64_le(raw, 16)?;
        let ceiling_raw = read_u64_le(raw, 24)?;
        let signed_caps_ceiling =
            CapabilityMask::from_bits(ceiling_raw).ok_or(CapsuleError::UnknownCapabilityBits)?;
        let proof_header = ProofBundleHeader::parse(&raw[32..96])
            .map_err(|_| CapsuleError::TrailerBindingMismatch)?;
        let mut trailer_seal = [0u8; 32];
        trailer_seal.copy_from_slice(&raw[96..128]);
        Ok(Self {
            manifest_fnv1a,
            rgrn_fnv1a,
            signed_caps_ceiling,
            proof_header,
            trailer_seal,
        })
    }
}
/// Zero-copy validated view over a sealed .acaps binary image (Manifest + .rgrn + Trailer).
#[derive(Debug, Clone, Copy)]
pub struct CapsuleView<'a> {
    manifest: CapsuleManifest,
    rgrn_bytes: &'a [u8],
    trailer: CapsuleTrailer,
}
impl<'a> CapsuleView<'a> {
    /// Parses and cryptographically verifies a complete .acaps binary buffer.
    pub fn from_bytes(buf: &'a [u8]) -> Result<Self, CapsuleError> {
        if buf.len() < CAPSULE_MANIFEST_SIZE + CAPSULE_TRAILER_SIZE {
            return Err(CapsuleError::BufferTooShort);
        }
        if (buf.len() & 7) != 0 {
            return Err(CapsuleError::UnalignedBufferLength);
        }
        let manifest = CapsuleManifest::from_bytes(&buf[0..CAPSULE_MANIFEST_SIZE])?;
        let rgrn_len = manifest.rgrn_len as usize;
        let aligned_rgrn_len = align_up_8(rgrn_len);
        let expected_total = CAPSULE_MANIFEST_SIZE
            .checked_add(aligned_rgrn_len)
            .and_then(|v| v.checked_add(CAPSULE_TRAILER_SIZE))
            .ok_or(CapsuleError::BufferTooShort)?;
        if buf.len() != expected_total {
            return Err(CapsuleError::BufferTooShort);
        }
        let payload_start = CAPSULE_MANIFEST_SIZE;
        let payload_end = payload_start + rgrn_len;
        let aligned_end = payload_start + aligned_rgrn_len;
        // Enforce zero padding bytes to eliminate covert channels.
        let mut pad_idx = payload_end;
        while pad_idx < aligned_end {
            if buf[pad_idx] != 0 {
                return Err(CapsuleError::NonZeroAlignmentPadding);
            }
            pad_idx += 1;
        }
        let rgrn_bytes = &buf[payload_start..payload_end];
        if fnv1a_64(rgrn_bytes) != manifest.rgrn_fnv1a {
            return Err(CapsuleError::ManifestIntegrityMismatch);
        }
        // Enforce Only-.rgrn law: zero residual AST nodes and strict no_float.
        let gate_header = HmodGrainHeader {
            pointer_width: 64,
            int_width: 64,
            float_mode: 0,
            pad: 0,
            residual_ast_count: 0,
            max_operations: manifest.max_operations,
            expected_rgrn_hash: manifest.rgrn_fnv1a,
        };
        verify_hmod_spawn_gate(&gate_header, rgrn_bytes)
            .map_err(|_| CapsuleError::InvalidGrainBytecode)?;
        let trailer = CapsuleTrailer::from_bytes(&buf[aligned_end..expected_total])?;
        if trailer.manifest_fnv1a != manifest.manifest_fnv1a
            || trailer.rgrn_fnv1a != manifest.rgrn_fnv1a
            || trailer.proof_header.rgrn_fnv1a != manifest.rgrn_fnv1a
        {
            return Err(CapsuleError::TrailerBindingMismatch);
        }
        let expected_seal = CapsuleTrailer::compute_deterministic_seal(
            manifest.manifest_fnv1a,
            manifest.rgrn_fnv1a,
            trailer.signed_caps_ceiling,
            &trailer.proof_header.vkey_hash,
        );
        if trailer.trailer_seal != expected_seal {
            return Err(CapsuleError::TrailerSealMismatch);
        }
        Ok(Self {
            manifest,
            rgrn_bytes,
            trailer,
        })
    }
    /// Returns a reference to the validated [CapsuleManifest].
    #[inline]
    pub const fn manifest(&self) -> &CapsuleManifest {
        &self.manifest
    }
    /// Returns the unpadded pure .rgrn bytecode payload slice.
    #[inline]
    pub const fn rgrn_bytes(&self) -> &'a [u8] {
        self.rgrn_bytes
    }
    /// Returns a reference to the validated [CapsuleTrailer].
    #[inline]
    pub const fn trailer(&self) -> &CapsuleTrailer {
        &self.trailer
    }
    /// Evaluates admission policy and computes the monotonically attenuated capability word.
    pub fn admit(&self, req: AdmissionRequest) -> Result<GrantedCapsule, CapsuleError> {
        if self.manifest.policy_epoch < req.min_policy_epoch {
            return Err(CapsuleError::PolicyEpochRollback);
        }
        let envelope = self.manifest.envelope();
        if !envelope.contains(req.requested_caps) {
            return Err(CapsuleError::ExceedsManifestEnvelope);
        }
        if !self
            .trailer
            .signed_caps_ceiling
            .contains(self.manifest.required_caps)
        {
            return Err(CapsuleError::ExceedsSignedCeiling);
        }
        let granted_caps = req
            .requested_caps
            .intersection(envelope)
            .intersection(self.trailer.signed_caps_ceiling)
            .intersection(req.boot_ceiling);
        if !granted_caps.contains(self.manifest.required_caps) {
            return Err(CapsuleError::MissingRequiredCapability);
        }
        Ok(GrantedCapsule {
            policy_epoch: self.manifest.policy_epoch,
            manifest_envelope: envelope,
            granted_caps,
            max_operations: self.manifest.max_operations,
            partition_mask: self.manifest.partition_mask,
            rgrn_fnv1a: self.manifest.rgrn_fnv1a,
            allow_child_derive: (self.manifest.flags & MANIFEST_FLAG_ALLOW_CHILD_DERIVE) != 0,
        })
    }
}
/// Host/Kernel parameters passed into the capsule spawn gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdmissionRequest {
    /// Capabilities requested by the spawning actor or host loader.
    pub requested_caps: CapabilityMask,
    /// Maximum capabilities permitted by the current kernel boot profile.
    pub boot_ceiling: CapabilityMask,
    /// Minimum acceptable policy_epoch enforced by the kernel.
    pub min_policy_epoch: u32,
}
/// Runtime capability token held by an admitted Ring 3 capsule instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrantedCapsule {
    /// Policy epoch under which this capsule instance was admitted.
    pub policy_epoch: u32,
    /// Maximum capability envelope declared in the capsule manifest.
    pub manifest_envelope: CapabilityMask,
    /// Effective attenuated capability word held by this running instance.
    pub granted_caps: CapabilityMask,
    /// Operation budget ceiling enforced on the Grain VM.
    pub max_operations: u64,
    /// Authorized SaveAddress partition mask.
    pub partition_mask: u16,
    /// 64-bit FNV-1a digest of the running .rgrn payload.
    pub rgrn_fnv1a: u64,
    /// Whether child capsule or hot-reload attenuation is allowed.
    pub allow_child_derive: bool,
}
impl GrantedCapsule {
    /// Checks a cross-ring syscall capability request using NØNOS three-state semantics.
    #[inline]
    pub const fn check_syscall(&self, required: CapabilityMask) -> SyscallVerdict {
        if self.granted_caps.contains(required) {
            SyscallVerdict::Allow
        } else if self.manifest_envelope.contains(required) {
            SyscallVerdict::DenyEperm
        } else {
            SyscallVerdict::TerminateSigsys
        }
    }
    /// Monotonically attenuates this capsule grant for a child capsule or hot-reload instance.
    pub const fn attenuate_child(
        &self,
        child_caps: CapabilityMask,
        child_partition_mask: u16,
    ) -> Result<Self, CapsuleError> {
        if !self.allow_child_derive {
            return Err(CapsuleError::ChildDerivationForbidden);
        }
        if !self.granted_caps.contains(child_caps) {
            return Err(CapsuleError::ChildExceedsParentGrant);
        }
        if (child_partition_mask & !self.partition_mask) != 0 {
            return Err(CapsuleError::ChildExceedsParentGrant);
        }
        Ok(Self {
            policy_epoch: self.policy_epoch,
            manifest_envelope: self.manifest_envelope,
            granted_caps: child_caps,
            max_operations: self.max_operations,
            partition_mask: child_partition_mask,
            rgrn_fnv1a: self.rgrn_fnv1a,
            allow_child_derive: self.allow_child_derive,
        })
    }
}
/// Builds a default [`ProofBundleHeader`] bound to a capsule's `.rgrn` digest.
pub const fn build_bound_proof_header(
    vkey_hash: [u8; 32],
    rgrn_fnv1a: u64,
    max_granted_caps: CapabilityMask,
) -> ProofBundleHeader {
    ProofBundleHeader {
        version: PROOF_BUNDLE_VERSION,
        backend: ProofBackendKind::HashAttestedOnly,
        flags: 0,
        vkey_hash,
        rgrn_fnv1a,
        max_granted_caps: max_granted_caps.bits(),
        proof_len: 0,
        public_values_len: 0,
    }
}
/// Rounds val up to the nearest 8-byte boundary.
#[inline]
pub const fn align_up_8(val: usize) -> usize {
    (val + 7) & !7
}
/// Computes a deterministic 64-bit FNV-1a digest over bytes.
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
fn read_u16_le(buf: &[u8], offset: usize) -> Result<u16, CapsuleError> {
    let slice = buf
        .get(offset..offset + 2)
        .ok_or(CapsuleError::BufferTooShort)?;
    let bytes: [u8; 2] = slice.try_into().map_err(|_| CapsuleError::BufferTooShort)?;
    Ok(u16::from_le_bytes(bytes))
}
fn read_u32_le(buf: &[u8], offset: usize) -> Result<u32, CapsuleError> {
    let slice = buf
        .get(offset..offset + 4)
        .ok_or(CapsuleError::BufferTooShort)?;
    let bytes: [u8; 4] = slice.try_into().map_err(|_| CapsuleError::BufferTooShort)?;
    Ok(u32::from_le_bytes(bytes))
}
fn read_u64_le(buf: &[u8], offset: usize) -> Result<u64, CapsuleError> {
    let slice = buf
        .get(offset..offset + 8)
        .ok_or(CapsuleError::BufferTooShort)?;
    let bytes: [u8; 8] = slice.try_into().map_err(|_| CapsuleError::BufferTooShort)?;
    Ok(u64::from_le_bytes(bytes))
}
#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn pack_test_acaps(
        rgrn: &[u8; 8],
        required_caps: CapabilityMask,
        optional_caps: CapabilityMask,
        signed_ceiling: CapabilityMask,
        policy_epoch: u32,
        flags: u16,
    ) -> [u8; 200] {
        let rgrn_hash = fnv1a_64(rgrn);
        let mut manifest = CapsuleManifest {
            version: CAPSULE_FORMAT_VERSION,
            flags,
            policy_epoch,
            required_caps,
            optional_caps,
            max_operations: 4096,
            rgrn_len: 8,
            partition_mask: 0x0003,
            rgrn_fnv1a: rgrn_hash,
            manifest_fnv1a: 0,
        };
        let manifest_bytes = manifest.to_bytes();
        manifest = CapsuleManifest::from_bytes(&manifest_bytes).unwrap();

        let vkey = [0x42u8; 32];
        let proof_header = build_bound_proof_header(vkey, rgrn_hash, signed_ceiling);
        let seal = CapsuleTrailer::compute_deterministic_seal(
            manifest.manifest_fnv1a,
            rgrn_hash,
            signed_ceiling,
            &vkey,
        );
        let trailer = CapsuleTrailer {
            manifest_fnv1a: manifest.manifest_fnv1a,
            rgrn_fnv1a: rgrn_hash,
            signed_caps_ceiling: signed_ceiling,
            proof_header,
            trailer_seal: seal,
        };

        let mut buf = [0u8; 200];
        buf[0..64].copy_from_slice(&manifest_bytes);
        buf[64..72].copy_from_slice(rgrn);
        buf[72..200].copy_from_slice(&trailer.to_bytes());
        buf
    }

    #[test]
    fn sealed_capsule_admits_and_enforces_three_state_syscall_verdict() {
        let fake_rgrn = [0x52, 0x47, 0x52, 0x4e, 0x01, 0x00, 0x00, 0x00];
        let req_caps = CapabilityMask::EXEC_GRAIN | CapabilityMask::READ_TICK;
        let opt_caps = CapabilityMask::EMIT_MSG | CapabilityMask::SAVE_SNAPSHOT;
        let ceiling = req_caps | opt_caps;

        let capsule_buf = pack_test_acaps(
            &fake_rgrn,
            req_caps,
            opt_caps,
            ceiling,
            5,
            MANIFEST_FLAG_ALLOW_CHILD_DERIVE,
        );
        let view = CapsuleView::from_bytes(&capsule_buf).unwrap();

        let granted = view
            .admit(AdmissionRequest {
                requested_caps: req_caps | CapabilityMask::EMIT_MSG,
                boot_ceiling: ceiling,
                min_policy_epoch: 5,
            })
            .unwrap();

        assert_eq!(
            granted.check_syscall(CapabilityMask::EXEC_GRAIN),
            SyscallVerdict::Allow
        );
        assert_eq!(
            granted.check_syscall(CapabilityMask::SAVE_SNAPSHOT),
            SyscallVerdict::DenyEperm
        );
        assert_eq!(
            granted.check_syscall(CapabilityMask::DMA_MAP),
            SyscallVerdict::TerminateSigsys
        );

        let child = granted
            .attenuate_child(CapabilityMask::EXEC_GRAIN, 0x0001)
            .unwrap();
        assert_eq!(child.granted_caps, CapabilityMask::EXEC_GRAIN);

        assert_eq!(
            granted.attenuate_child(
                CapabilityMask::EXEC_GRAIN | CapabilityMask::SAVE_SNAPSHOT,
                0x0001
            ),
            Err(CapsuleError::ChildExceedsParentGrant)
        );
    }

    #[test]
    fn tamper_one_byte_or_exceed_envelope_is_rejected() {
        let fake_rgrn = [0x52, 0x47, 0x52, 0x4e, 0x02, 0x00, 0x00, 0x00];
        let req_caps = CapabilityMask::EXEC_GRAIN;
        let opt_caps = CapabilityMask::READ_TICK;
        let mut capsule_buf =
            pack_test_acaps(&fake_rgrn, req_caps, opt_caps, req_caps | opt_caps, 2, 0);

        let view = CapsuleView::from_bytes(&capsule_buf).unwrap();
        assert_eq!(
            view.admit(AdmissionRequest {
                requested_caps: req_caps | CapabilityMask::DMA_MAP,
                boot_ceiling: CapabilityMask::all(),
                min_policy_epoch: 1,
            }),
            Err(CapsuleError::ExceedsManifestEnvelope)
        );

        assert_eq!(
            view.admit(AdmissionRequest {
                requested_caps: req_caps,
                boot_ceiling: CapabilityMask::all(),
                min_policy_epoch: 3,
            }),
            Err(CapsuleError::PolicyEpochRollback)
        );

        capsule_buf[66] ^= 0x01;
        assert_eq!(
            CapsuleView::from_bytes(&capsule_buf).unwrap_err(),
            CapsuleError::ManifestIntegrityMismatch
        );
    }

    #[test]
    #[cfg(feature = "pqc-mldsa")]
    fn mldsa65_signs_and_rejects_tampered_capsule_commitment() {
        let fake_rgrn = [0x52, 0x47, 0x52, 0x4e, 0x07, 0x00, 0x00, 0x00];
        let req_caps = CapabilityMask::EXEC_GRAIN | CapabilityMask::READ_TICK;
        let opt_caps = CapabilityMask::EMIT_MSG;
        let capsule_buf =
            pack_test_acaps(&fake_rgrn, req_caps, opt_caps, req_caps | opt_caps, 1, 0);

        let view = CapsuleView::from_bytes(&capsule_buf).unwrap();
        let pqc_seed = [0x99u8; 32];
        let (pk, mut sig) = view.sign_commitment_mldsa65(&pqc_seed).unwrap();

        // 1. 合法 ML-DSA-65 後量子簽章通過驗證
        assert_eq!(view.verify_commitment_mldsa65(&pk, &sig), Ok(()));

        // 2. 竄改簽章 1 位元組 -> 必須被 FIPS 204 驗章拒絕
        sig[10] ^= 0x40;
        assert_eq!(
            view.verify_commitment_mldsa65(&pk, &sig),
            Err(CapsuleError::PqcSignatureVerificationFailed)
        );
    }
}
