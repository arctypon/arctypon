//! Arctypon V2 統一應用膠囊執行期（`膠囊 = rhai{app}` 一級抽象）。
//!
//! 將零殘留 Rhai Grain 位元組碼（`.rgrn`）、單調遞減能力包絡（`CapabilityMask`）與
//! 後量子密封信封（`.acaps`）綁定為確定性、無 I/O 的獨立執行單元。

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

/// 應用膠囊清單、狀態機與單調權限衰減驗證模組。
pub mod manifest;

use alloc::vec::Vec;
use arctypon_abi::{AbiIntent, CapabilityMask};
use arctypon_capsule::{AdmissionRequest, CapsuleView};
use arctypon_runtime::ArctyponVm;
use arctypon_types::SimTick;
pub use manifest::{AppCapsuleError, AppLifecycleState, RhaiAppManifest};

/// `膠囊 = rhai{app}` 一級抽象：綁定清單、有效能力與零殘留 `.rgrn` 位元組碼。
#[derive(Debug, Clone)]
pub struct RhaiAppCapsule {
    manifest: RhaiAppManifest,
    effective_caps: CapabilityMask,
    grain_bytecode: Vec<u8>,
    state: AppLifecycleState,
    last_tick: Option<SimTick>,
}

impl RhaiAppCapsule {
    /// 從已驗證的零殘留 `.rgrn` 位元組碼與 `.acaps` 密封信封建立應用膠囊。
    pub fn from_sealed_capsule(
        manifest: RhaiAppManifest,
        acaps_bytes: &[u8],
        grain_bytecode: Vec<u8>,
        boot_ceiling: CapabilityMask,
        min_policy_epoch: u32,
    ) -> Result<Self, AppCapsuleError> {
        if grain_bytecode.is_empty() {
            return Err(AppCapsuleError::GrainCompileOrResidualFailed);
        }

        let effective_caps = manifest.attenuate_caps(boot_ceiling, min_policy_epoch)?;

        let view =
            CapsuleView::from_bytes(acaps_bytes).map_err(|_| AppCapsuleError::AdmissionDenied)?;

        view.admit(AdmissionRequest {
            requested_caps: effective_caps,
            boot_ceiling,
            min_policy_epoch,
        })
        .map_err(|_| AppCapsuleError::AdmissionDenied)?;

        Ok(Self {
            manifest,
            effective_caps,
            grain_bytecode,
            state: AppLifecycleState::Admitted,
            last_tick: None,
        })
    }

    /// 離線／Host 工具鏈專用：直接從 `.rhai` 源碼編譯為零殘留 `.rgrn` 並封裝膠囊。
    #[cfg(feature = "compiler")]
    pub fn compile_from_source(
        vm: &ArctyponVm,
        manifest: RhaiAppManifest,
        rhai_source: &str,
        boot_ceiling: CapabilityMask,
        min_policy_epoch: u32,
    ) -> Result<Self, AppCapsuleError> {
        let effective_caps = manifest.attenuate_caps(boot_ceiling, min_policy_epoch)?;
        let grain_bytecode = vm
            .compile_grain_bytes(rhai_source)
            .map_err(|_| AppCapsuleError::GrainCompileOrResidualFailed)?;

        Ok(Self {
            manifest,
            effective_caps,
            grain_bytecode,
            state: AppLifecycleState::Admitted,
            last_tick: None,
        })
    }

    /// 執行單一確定性 `SimTick`，輸出純資料 `AbiIntent`（嚴禁內部 I/O）。
    pub fn step(
        &mut self,
        vm: &ArctyponVm,
        tick: SimTick,
    ) -> Result<Vec<AbiIntent>, AppCapsuleError> {
        match self.state {
            AppLifecycleState::Revoked => return Err(AppCapsuleError::CapsuleRevoked),
            AppLifecycleState::Admitted | AppLifecycleState::Running => {
                self.state = AppLifecycleState::Running;
            }
        }

        let result = vm.step_grain_bytes(
            &self.grain_bytecode,
            self.manifest.actor_id,
            tick,
            self.effective_caps,
        );

        match result {
            Ok(intents) => {
                self.last_tick = Some(tick);
                Ok(intents)
            }
            Err(err) => {
                // 執行期違規立即觸發熔斷撤銷（Revoke-Before-Free）
                self.revoke();
                Err(AppCapsuleError::GrainRuntimeFault(err))
            }
        }
    }

    /// 強制停用並撤銷膠囊能力（不可逆）。
    pub fn revoke(&mut self) {
        self.state = AppLifecycleState::Revoked;
        self.effective_caps = CapabilityMask::empty();
    }

    /// 取得膠囊目前的生命週期狀態。
    pub fn state(&self) -> AppLifecycleState {
        self.state
    }

    /// 取得經單調衰減後的實際有效能力遮罩。
    pub fn effective_caps(&self) -> CapabilityMask {
        self.effective_caps
    }

    /// 取得應用膠囊清單的唯讀參考。
    pub fn manifest(&self) -> &RhaiAppManifest {
        &self.manifest
    }

    /// 取得已驗證的零殘留 `.rgrn` 位元組碼切片。
    pub fn grain_bytecode(&self) -> &[u8] {
        &self.grain_bytecode
    }

    /// 取得最近一次成功執行的確定性模擬時鐘刻度。
    pub fn last_tick(&self) -> Option<SimTick> {
        self.last_tick
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;
    use arctypon_runtime::VmConfig;
    use arctypon_types::{ActorId, ResourceId, SimTick};

    fn sample_manifest(declared_caps: CapabilityMask, policy_epoch: u32) -> RhaiAppManifest {
        let app_id = match ResourceId::parse("arctypon:telemetry_sensor") {
            Ok(id) => id,
            Err(_) => unreachable!(),
        };
        RhaiAppManifest {
            app_id,
            actor_id: ActorId(7),
            name: "telemetry-sensor".to_string(),
            policy_epoch,
            declared_caps,
        }
    }

    #[test]
    fn manifest_attenuation_enforces_monotonic_decrease_and_epoch() {
        let ceiling =
            CapabilityMask::EXEC_GRAIN | CapabilityMask::READ_TICK | CapabilityMask::EMIT_MSG;
        let valid = sample_manifest(CapabilityMask::EXEC_GRAIN | CapabilityMask::READ_TICK, 5);
        assert_eq!(
            valid.attenuate_caps(ceiling, 5),
            Ok(CapabilityMask::EXEC_GRAIN | CapabilityMask::READ_TICK)
        );

        let escalated = sample_manifest(CapabilityMask::READ_TICK | CapabilityMask::MMIO_MAP, 5);
        assert_eq!(
            escalated.attenuate_caps(ceiling, 5),
            Err(AppCapsuleError::PrivilegeEscalation)
        );

        let stale = sample_manifest(CapabilityMask::READ_TICK, 4);
        assert_eq!(
            stale.attenuate_caps(ceiling, 5),
            Err(AppCapsuleError::StalePolicyEpoch)
        );
    }

    #[cfg(feature = "compiler")]
    #[test]
    fn compile_step_and_revoke_lifecycle() {
        let vm = ArctyponVm::new(VmConfig::default());
        let ceiling = CapabilityMask::EXEC_GRAIN
            | CapabilityMask::READ_TICK
            | CapabilityMask::EMIT_MSG
            | CapabilityMask::SAVE_SNAPSHOT;
        let manifest = sample_manifest(ceiling, 2);

        let src = r#"
            let t = ctx.tick();
            ctx.emit(42, "arctypon:pulse_ok", t + 1);
            ctx.checkpoint();
        "#;

        let mut capsule = match RhaiAppCapsule::compile_from_source(&vm, manifest, src, ceiling, 2)
        {
            Ok(cap) => cap,
            Err(err) => panic!("compile_from_source failed: {err:?}"),
        };
        assert_eq!(capsule.state(), AppLifecycleState::Admitted);
        assert!(!capsule.grain_bytecode().is_empty());

        let intents = match capsule.step(&vm, SimTick(10)) {
            Ok(list) => list,
            Err(err) => panic!("step failed: {err:?}"),
        };
        let expected_event = match ResourceId::parse("arctypon:pulse_ok") {
            Ok(id) => id,
            Err(_) => unreachable!(),
        };
        assert_eq!(
            intents,
            alloc::vec![
                AbiIntent::EmitActorEvent {
                    source: ActorId(7),
                    target: ActorId(42),
                    event_id: expected_event,
                    arg: 11,
                },
                AbiIntent::RequestCheckpoint {
                    source: ActorId(7),
                    tick: SimTick(10),
                },
            ]
        );
        assert_eq!(capsule.state(), AppLifecycleState::Running);
        assert_eq!(capsule.last_tick(), Some(SimTick(10)));

        // 主動撤銷後能力歸零且不可再次執行
        capsule.revoke();
        assert_eq!(capsule.state(), AppLifecycleState::Revoked);
        assert_eq!(capsule.effective_caps(), CapabilityMask::empty());
        assert_eq!(
            capsule.step(&vm, SimTick(11)),
            Err(AppCapsuleError::CapsuleRevoked)
        );
    }

    #[cfg(feature = "compiler")]
    #[test]
    fn runtime_capability_violation_triggers_automatic_revocation() {
        let vm = ArctyponVm::new(VmConfig::default());
        // 僅授予 EXEC_GRAIN 與 READ_TICK，刻意不授予 SAVE_SNAPSHOT
        let ceiling = CapabilityMask::EXEC_GRAIN | CapabilityMask::READ_TICK;
        let manifest = sample_manifest(ceiling, 2);

        let src = r#"
            let t = ctx.tick();
            ctx.checkpoint();
        "#;

        let mut capsule = match RhaiAppCapsule::compile_from_source(&vm, manifest, src, ceiling, 2)
        {
            Ok(cap) => cap,
            Err(err) => panic!("compile_from_source failed: {err:?}"),
        };

        // 執行期越權呼叫 ctx.checkpoint() 必須觸發 GrainRuntimeFault 並自動撤銷膠囊
        assert!(matches!(
            capsule.step(&vm, SimTick(5)),
            Err(AppCapsuleError::GrainRuntimeFault(_))
        ));
        assert_eq!(capsule.state(), AppLifecycleState::Revoked);
        assert_eq!(capsule.effective_caps(), CapabilityMask::empty());
    }
}
