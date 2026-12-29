//! Ring 3 用戶態策略沙盒（`osdk ring 3` 隔離執行單元）與 `ostd::user` 跨環系統呼叫閘門。
//! 全程零 `unsafe`（`#![forbid(unsafe_code)]`），透過 `VmSpace` 頁表隔離與 REX 能力檢查保護 Ring 0 TCB。

#![forbid(unsafe_code)]

use alloc::sync::Arc;
use alloc::vec::Vec;
use arctypon_abi::AbiIntent;
use arctypon_abi::CapabilityMask;
use arctypon_capsule::{
    AdmissionRequest, CapsuleError, CapsuleView, GrantedCapsule, SyscallVerdict,
};
use arctypon_proof::{
    ProofBundleView, ProofVerifyError, VerifiedCapsuleGrant, ZkProofVerifier, verify_capsule_bundle,
};
use arctypon_runtime::{ArctyponVm, RuntimeError, VmConfig};
use arctypon_types::{ActorId, SimTick};
use ostd::{
    arch::cpu::context::UserContext,
    mm::{
        CachePolicy, FrameAllocOptions, PageFlags, PageProperty, VmSpace,
        io::util::HasVmReaderWriter,
    },
    task::disable_preempt,
    user::{DummyUserHooks, ReturnReason, UserContextApi, UserMode},
};

/// 用戶態沙盒程式碼映射虛擬位址（位於低半部用戶空間）
pub const USER_CODE_VADDR: usize = 0x0040_0000;
/// 用戶態沙盒堆疊頂端虛擬位址
pub const USER_STACK_TOP: usize = 0x0080_0000;
/// 單頁大小（4 KiB）
const PAGE_SIZE: usize = 4096;

/// 計算 64-bit FNV-1a 雜湊（與 `xtask grain` 產出的指紋完全一致）。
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

/// Ring 3 跨環系統呼叫請求結果
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxExit {
    /// 用戶態透過 `syscall` 正常請求服務並通過 REX 能力檢查
    SyscallAllowed {
        /// 系統呼叫編號（`rax`）
        syscall_nr: usize,
        /// 第一個呼叫參數（`rdi`）
        arg0: usize,
    },
    /// 用戶態試圖呼叫未授權能力，遭 REX 門禁拒絕
    SyscallDenied {
        /// 被拒絕的系統呼叫編號（`rax`）
        syscall_nr: usize,
    },
    /// 用戶態觸發硬體異常（如 Page Fault / 非法指令），已被 `arctyplance` 隔離攔截
    TrappedException,
}

/// 單調遞減能力沙盒：持有獨立 `VmSpace` 頁表與授權 `CapabilityMask`
pub struct UserSandbox {
    vm_space: Arc<VmSpace>,
    granted_caps: CapabilityMask,
}

impl UserSandbox {
    /// 建立新的隔離用戶態空間，並將機器碼安全寫入用戶空間頁框（零 `unsafe`）。
    pub fn new(code_bytes: &[u8], granted_caps: CapabilityMask) -> Option<Self> {
        if code_bytes.is_empty() || code_bytes.len() > PAGE_SIZE {
            return None;
        }

        let vm_space = Arc::new(VmSpace::new());

        // 1. 分配程式碼實體頁框並透過安全 VmWriter 寫入用戶機器碼
        let code_frame = FrameAllocOptions::new().alloc_frame().ok()?;
        {
            let mut writer = code_frame.writer();
            writer.write(&mut code_bytes.into());
        }

        // 2. 分配堆疊實體頁框
        let stack_frame = FrameAllocOptions::new().alloc_frame().ok()?;

        // 3. 在隔離 VmSpace 中映射程式碼頁（可讀可執行）與堆疊頁（可讀可寫）
        let preempt_guard = disable_preempt();
        let mut cursor_code = vm_space
            .cursor_mut(
                &preempt_guard,
                &(USER_CODE_VADDR..USER_CODE_VADDR + PAGE_SIZE),
            )
            .ok()?;
        cursor_code.map(
            code_frame.into(),
            PageProperty::new_user(PageFlags::RX, CachePolicy::Writeback),
        );
        drop(cursor_code);

        let stack_base = USER_STACK_TOP - PAGE_SIZE;
        let mut cursor_stack = vm_space
            .cursor_mut(&preempt_guard, &(stack_base..USER_STACK_TOP))
            .ok()?;
        cursor_stack.map(
            stack_frame.into(),
            PageProperty::new_user(PageFlags::RW, CachePolicy::Writeback),
        );
        drop(cursor_stack);
        drop(preempt_guard);

        Some(Self {
            vm_space,
            granted_caps,
        })
    }

    /// 切換至 Ring 3 執行沙盒機器碼，直到發生 `UserSyscall` 或 `UserException`。
    pub fn run_until_trap(&self) -> SandboxExit {
        let mut user_ctx = UserContext::default();
        user_ctx.set_instruction_pointer(USER_CODE_VADDR);
        user_ctx.set_stack_pointer(USER_STACK_TOP - 16);

        let mut user_mode = UserMode::new(user_ctx);
        // 啟用當前沙盒的隔離頁表
        self.vm_space.activate();

        loop {
            let reason = user_mode.execute(&DummyUserHooks);
            match reason {
                ReturnReason::UserSyscall => {
                    let regs = user_mode.context().general_regs();
                    let syscall_nr = regs.rax;
                    let arg0 = regs.rdi;

                    // REX 能力鑑權：例如 syscall_nr == 1 需要 READ_TICK 能力
                    let required = match syscall_nr {
                        1 => CapabilityMask::READ_TICK,
                        2 => CapabilityMask::EXEC_GRAIN,
                        _ => CapabilityMask::all(),
                    };

                    if (self.granted_caps.bits() & required.bits()) == required.bits() {
                        return SandboxExit::SyscallAllowed { syscall_nr, arg0 };
                    }
                    return SandboxExit::SyscallDenied { syscall_nr };
                }
                ReturnReason::UserException => {
                    return SandboxExit::TrappedException;
                }
                ReturnReason::KernelEvent => {
                    // 遇到時鐘或外部中斷時繼續恢復沙盒執行
                }
            }
        }
    }
}

/// 雙環膠囊失敗原因（涵蓋 Ring 3 預檢門禁、.acaps 准入與 Ring 0 執行熔斷）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapsuleLifecycleError {
    /// Ring 3 策略預檢或密碼學證明驗證失敗
    GateRejected(ProofVerifyError),
    /// 純 `.rgrn` 密封膠囊格式、Manifest 包絡或紀元准入失敗
    CapsuleAdmissionFailed(CapsuleError),
    /// 跨環系統呼叫能力檢查拒絕或觸發 SIGSYS 熔斷
    SyscallPolicyViolation(SyscallVerdict),
    /// Ring 0 Grain VM 執行越權或燃料熔斷
    ExecutionTrapped(RuntimeError),
}

/// 雙環密封膠囊（Ring 3 策略預檢憑證 ＋ Ring 0 確定性 `.rgrn` 執行體）。
pub struct DualRingCapsule<'a> {
    rgrn_bytes: &'a [u8],
    grant: VerifiedCapsuleGrant,
    admitted: Option<GrantedCapsule>,
    vm: ArctyponVm,
}

impl<'a> DualRingCapsule<'a> {
    /// Phase 1 & 2（舊版分離式）：驗證證明封包與 `.rgrn` 雜湊，核發單調降權憑證。
    pub fn seal_and_admit<V: ZkProofVerifier>(
        bundle_bytes: &[u8],
        rgrn_bytes: &'a [u8],
        requested_caps: CapabilityMask,
        boot_ceiling: CapabilityMask,
        trusted_vkeys: &[[u8; 32]],
        verifier: &V,
    ) -> Result<Self, CapsuleLifecycleError> {
        let view = ProofBundleView::from_bytes(bundle_bytes)
            .map_err(CapsuleLifecycleError::GateRejected)?;
        let actual_hash = fnv1a_64(rgrn_bytes);

        let grant = verify_capsule_bundle(
            &view,
            actual_hash,
            requested_caps,
            boot_ceiling,
            trusted_vkeys,
            verifier,
        )
        .map_err(CapsuleLifecycleError::GateRejected)?;

        Ok(Self {
            rgrn_bytes,
            grant,
            admitted: None,
            vm: ArctyponVm::new(VmConfig::default()),
        })
    }

    /// Phase 1 & 2（新版純 `.acaps` 密封格式）：執行完整 Manifest 包絡、紀元與密碼學綁定驗證。
    pub fn seal_from_acaps<V: ZkProofVerifier>(
        acaps_bytes: &'a [u8],
        requested_caps: CapabilityMask,
        boot_ceiling: CapabilityMask,
        min_policy_epoch: u32,
        trusted_vkeys: &[[u8; 32]],
        verifier: &V,
    ) -> Result<Self, CapsuleLifecycleError> {
        let capsule_view = CapsuleView::from_bytes(acaps_bytes)
            .map_err(CapsuleLifecycleError::CapsuleAdmissionFailed)?;

        let admitted = capsule_view
            .admit(AdmissionRequest {
                requested_caps,
                boot_ceiling,
                min_policy_epoch,
            })
            .map_err(CapsuleLifecycleError::CapsuleAdmissionFailed)?;

        let header_bytes = capsule_view.trailer().proof_header.to_bytes();
        let proof_view = ProofBundleView::from_bytes(&header_bytes)
            .map_err(CapsuleLifecycleError::GateRejected)?;

        let grant = verify_capsule_bundle(
            &proof_view,
            capsule_view.manifest().rgrn_fnv1a,
            admitted.granted_caps,
            boot_ceiling,
            trusted_vkeys,
            verifier,
        )
        .map_err(CapsuleLifecycleError::GateRejected)?;

        Ok(Self {
            rgrn_bytes: capsule_view.rgrn_bytes(),
            grant,
            admitted: Some(admitted),
            vm: ArctyponVm::new(VmConfig::default()),
        })
    }

    /// 跨環系統呼叫即時能力檢查（依循 NØNOS 三態判決：Allow / DenyEperm / TerminateSigsys）。
    pub fn authorize_cross_ring_call(
        &self,
        required: CapabilityMask,
    ) -> Result<(), CapsuleLifecycleError> {
        match self.admitted {
            Some(admitted_token) => match admitted_token.check_syscall(required) {
                SyscallVerdict::Allow => Ok(()),
                SyscallVerdict::DenyEperm => Err(CapsuleLifecycleError::SyscallPolicyViolation(
                    SyscallVerdict::DenyEperm,
                )),
                SyscallVerdict::TerminateSigsys => Err(
                    CapsuleLifecycleError::SyscallPolicyViolation(SyscallVerdict::TerminateSigsys),
                ),
            },
            None => {
                if self.grant.effective_caps.contains(required) {
                    Ok(())
                } else {
                    Err(CapsuleLifecycleError::SyscallPolicyViolation(
                        SyscallVerdict::DenyEperm,
                    ))
                }
            }
        }
    }

    /// 取得經過單調交集後的最終安全能力遮罩。
    #[inline]
    pub const fn effective_caps(&self) -> CapabilityMask {
        self.grant.effective_caps
    }

    /// Phase 3 & 4：在 Ring 0 確定性執行 `.rgrn` 位元組碼，收集無副作用 `AbiIntent`。
    pub fn step_deterministic(
        &self,
        actor: ActorId,
        tick: SimTick,
    ) -> Result<Vec<AbiIntent>, CapsuleLifecycleError> {
        self.vm
            .step_grain_bytes(self.rgrn_bytes, actor, tick, self.grant.effective_caps)
            .map_err(CapsuleLifecycleError::ExecutionTrapped)
    }
}

#[cfg(ktest)]
mod ktests {
    use super::*;
    use ostd::prelude::ktest;

    /// 測試 1：驗證 Ring 3 用戶態透過 `syscall` 請求服務，並受 REX `CapabilityMask` 單調門禁控制
    #[ktest]
    fn ktest_user_sandbox_syscall_and_capability_gate() {
        // x86_64 機器碼：
        // b8 01 00 00 00    mov eax, 1       (syscall_nr = 1 -> 請求 READ_TICK)
        // bf 2a 00 00 00    mov edi, 42      (arg0 = 42)
        // 0f 05             syscall          (觸發 Ring 3 -> Ring 0 切換)
        const SYSCALL_STUB: [u8; 12] = [
            0xb8, 0x01, 0x00, 0x00, 0x00, 0xbf, 0x2a, 0x00, 0x00, 0x00, 0x0f, 0x05,
        ];

        // 案例 A：授予 READ_TICK 能力 -> 必須放行並正確收到 arg0 = 42
        let Some(allowed_box) = UserSandbox::new(&SYSCALL_STUB, CapabilityMask::READ_TICK) else {
            panic!("alloc allowed sandbox");
        };
        assert_eq!(
            allowed_box.run_until_trap(),
            SandboxExit::SyscallAllowed {
                syscall_nr: 1,
                arg0: 42
            }
        );

        // 案例 B：僅授予空能力（能力衰減） -> 必須被 REX 拒絕
        let Some(denied_box) = UserSandbox::new(&SYSCALL_STUB, CapabilityMask::empty()) else {
            panic!("alloc denied sandbox");
        };
        assert_eq!(
            denied_box.run_until_trap(),
            SandboxExit::SyscallDenied { syscall_nr: 1 }
        );
    }

    /// 測試 2：驗證 Ring 3 試圖讀取未映射位址（0x0）時，硬體 Page Fault 被安全攔截而不影響 Ring 0
    #[ktest]
    fn ktest_user_sandbox_traps_unmapped_page_fault() {
        // x86_64 機器碼：
        // 31 c0             xor eax, eax
        // 8b 00             mov eax, [rax]   (故意讀取空指標 0x0，觸發 Page Fault)
        const FAULT_STUB: [u8; 4] = [0x31, 0xc0, 0x8b, 0x00];

        let Some(fault_box) = UserSandbox::new(&FAULT_STUB, CapabilityMask::READ_TICK) else {
            panic!("alloc fault sandbox");
        };
        assert_eq!(fault_box.run_until_trap(), SandboxExit::TrappedException);
    }

    /// 測試 3：驗證雙環膠囊（Ring 3 策略門禁 ＋ Ring 0 `.rgrn` 執行）與防替換攻擊
    #[ktest]
    fn ktest_dual_ring_capsule_end_to_end_in_qemu() {
        use arctypon_proof::{
            PROOF_BUNDLE_VERSION, ProofBackendKind, ProofBundleHeader, StrictDefaultVerifier,
        };

        // 載入離線編譯的零殘留 AST .rgrn 位元組碼膠囊
        const STEP_RGRN: &[u8] = include_bytes!("../../target/step_capsule.rgrn");
        let rgrn_hash = fnv1a_64(STEP_RGRN);

        let trusted_vk = [0x42u8; 32];
        let signed_caps = CapabilityMask::EXEC_GRAIN
            | CapabilityMask::READ_TICK
            | CapabilityMask::EMIT_MSG
            | CapabilityMask::READ_WORLD;

        let header = ProofBundleHeader {
            version: PROOF_BUNDLE_VERSION,
            backend: ProofBackendKind::HashAttestedOnly,
            flags: 0,
            vkey_hash: trusted_vk,
            rgrn_fnv1a: rgrn_hash,
            max_granted_caps: signed_caps.bits(),
            proof_len: 0,
            public_values_len: 0,
        };
        let bundle_bytes = header.to_bytes();

        // 1. 合法膠囊通過 Ring 3 門禁並核發單調降權憑證
        let Ok(capsule) = DualRingCapsule::seal_and_admit(
            &bundle_bytes,
            STEP_RGRN,
            signed_caps,
            signed_caps,
            &[trusted_vk],
            &StrictDefaultVerifier,
        ) else {
            panic!("valid dual-ring capsule must be admitted");
        };
        assert_eq!(capsule.effective_caps(), signed_caps);

        // 2. 在 Ring 0 確定性執行 .rgrn 位元組碼兩次，驗證相同輸入產生完全一致的 AbiIntent 序列
        let Ok(intents_a) = capsule.step_deterministic(ActorId(1), SimTick::new(10)) else {
            panic!("deterministic .rgrn execution A must succeed");
        };
        let Ok(intents_b) = capsule.step_deterministic(ActorId(1), SimTick::new(10)) else {
            panic!("deterministic .rgrn execution B must succeed");
        };
        assert_eq!(intents_a, intents_b);

        // 3. 若有人竄改 .rgrn 任何 1 個位元組，Ring 3 門禁必須在執行前直接拒絕
        let mut tampered_rgrn = STEP_RGRN.to_vec();
        if let Some(first) = tampered_rgrn.first_mut() {
            *first ^= 0xFF;
        }
        let rejected = DualRingCapsule::seal_and_admit(
            &bundle_bytes,
            &tampered_rgrn,
            signed_caps,
            signed_caps,
            &[trusted_vk],
            &StrictDefaultVerifier,
        );
        assert!(matches!(
            rejected,
            Err(CapsuleLifecycleError::GateRejected(
                ProofVerifyError::RgrnHashMismatch
            ))
        ));
    }

    /// 測試 4：驗證純 `.rgrn` 密封膠囊（`.acaps`）在 QEMU 裸機下的完整准入、三態判決與防竄改熔斷
    #[ktest]
    fn ktest_sealed_acaps_capsule_in_qemu() {
        use arctypon_proof::StrictDefaultVerifier;

        // 載入離線由 `xtask capsule` 封裝並通過自我驗證的純 .acaps 密封映像
        const STEP_ACAPS: &[u8] = include_bytes!("../../target/step_capsule.acaps");
        let trusted_vk = [0x42u8; 32];

        let required_caps = CapabilityMask::EXEC_GRAIN
            | CapabilityMask::READ_TICK
            | CapabilityMask::EMIT_MSG
            | CapabilityMask::READ_WORLD;
        // `xtask capsule` 預設將 SAVE_SNAPSHOT 與 EMIT_LOG 放入 optional_caps
        let boot_ceiling = required_caps | CapabilityMask::SAVE_SNAPSHOT | CapabilityMask::EMIT_LOG;

        // 1. 合法請求（僅申請 required_caps，未申請 optional_caps 中的 SAVE_SNAPSHOT）
        let Ok(capsule) = DualRingCapsule::seal_from_acaps(
            STEP_ACAPS,
            required_caps,
            boot_ceiling,
            1,
            &[trusted_vk],
            &StrictDefaultVerifier,
        ) else {
            panic!("valid sealed .acaps capsule must be admitted in qemu");
        };
        assert_eq!(capsule.effective_caps(), required_caps);

        // 2. 在 Ring 0 確定性執行內嵌的純 .rgrn 位元組碼，驗證產生確定性 AbiIntent 序列
        let Ok(intents_a) = capsule.step_deterministic(ActorId(1), SimTick::new(20)) else {
            panic!("sealed .acaps deterministic step A must succeed");
        };
        let Ok(intents_b) = capsule.step_deterministic(ActorId(1), SimTick::new(20)) else {
            panic!("sealed .acaps deterministic step B must succeed");
        };
        assert_eq!(intents_a, intents_b);

        // 3. 驗證 NØNOS 三態跨環系統呼叫能力判決：
        //    (a) 已授權能力 -> Allow
        assert_eq!(
            capsule.authorize_cross_ring_call(CapabilityMask::EXEC_GRAIN),
            Ok(())
        );
        //    (b) 宣告於 optional_caps 但本次未申請授予 -> DenyEperm (-EPERM)
        assert_eq!(
            capsule.authorize_cross_ring_call(CapabilityMask::SAVE_SNAPSHOT),
            Err(CapsuleLifecycleError::SyscallPolicyViolation(
                SyscallVerdict::DenyEperm
            ))
        );
        //    (c) 從未在 Manifest 宣告的高危硬體能力 -> TerminateSigsys (觸發 arctyplance 熔斷)
        assert_eq!(
            capsule.authorize_cross_ring_call(CapabilityMask::DMA_MAP),
            Err(CapsuleLifecycleError::SyscallPolicyViolation(
                SyscallVerdict::TerminateSigsys
            ))
        );

        // 4. 策略紀元回滾攻擊測試（要求 min_policy_epoch = 99 > 封包內的 epoch = 1）
        let rollback_err = DualRingCapsule::seal_from_acaps(
            STEP_ACAPS,
            required_caps,
            boot_ceiling,
            99,
            &[trusted_vk],
            &StrictDefaultVerifier,
        );
        assert!(matches!(
            rollback_err,
            Err(CapsuleLifecycleError::CapsuleAdmissionFailed(
                CapsuleError::PolicyEpochRollback
            ))
        ));

        // 5. 竄改 .acaps 內嵌 .rgrn 負載區段（offset 64）任何 1 位元組 -> 必須在解析階段直接拒絕
        let mut tampered_acaps = STEP_ACAPS.to_vec();
        if let Some(payload_byte) = tampered_acaps.get_mut(64) {
            *payload_byte ^= 0x5A;
        }
        let tamper_err = DualRingCapsule::seal_from_acaps(
            &tampered_acaps,
            required_caps,
            boot_ceiling,
            1,
            &[trusted_vk],
            &StrictDefaultVerifier,
        );
        assert!(matches!(
            tamper_err,
            Err(CapsuleLifecycleError::CapsuleAdmissionFailed(
                CapsuleError::ManifestIntegrityMismatch
            ))
        ));
    }
}
