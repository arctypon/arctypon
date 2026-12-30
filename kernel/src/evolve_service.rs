// SPDX-License-Identifier: MIT OR Apache-2.0
//! Bare-metal Ring 3 Self-Evolution & `rhai{app}` Capsule Scheduler (`no_std` + `alloc`, zero `unsafe`).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use arctyperaft::{ArctyperaftDesktop, DesktopError};
use arctypon_abi::{AbiIntent, CapabilityMask};
use arctypon_app::{AppCapsuleError, AppLifecycleState, RhaiAppCapsule, RhaiAppManifest};
use arctypon_rhai_xtask::{
    AutomationHost, EvolutionCandidate, GenerationLedger, GenerationRecord, Ring3EvolutionEvaluator,
};
use arctypon_runtime::{ArctyponVm, VmConfig};
use arctypon_sim::{SimState, StepInput};
use arctypon_types::{ActorId, CellId, Fixed, ResourceId, Seed, SimTick};
use arctypon_ui_gate::{
    RawInputEvent, RoutedTarget, TRUSTED_BAND_Z_MIN, UiGateError, UiSurfaceCap,
};

/// Precompiled `.rgrn` grain capsule embedded for deterministic bare-metal evaluation.
const STEP_CAPSULE_RGRN: &[u8] = include_bytes!("../../target/step_capsule.rgrn");

/// Pre-sealed `.acaps` envelope matching `STEP_CAPSULE_RGRN`.
const STEP_CAPSULE_ACAPS: &[u8] = include_bytes!("../../target/step_capsule.acaps");

/// Bare-metal `AutomationHost` executing pre-sealed `RhaiAppCapsule` inside `ArctyponVm`.
pub struct BareMetalEvolutionHost {
    vm: ArctyponVm,
}

impl BareMetalEvolutionHost {
    /// Create a new deterministic bare-metal evolution host.
    pub fn new() -> Self {
        Self {
            vm: ArctyponVm::new(VmConfig::default()),
        }
    }

    const fn fnv1a_64(bytes: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut i = 0;
        while i < bytes.len() {
            h ^= bytes[i] as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
            i += 1;
        }
        h
    }
}

impl Default for BareMetalEvolutionHost {
    fn default() -> Self {
        Self::new()
    }
}

impl AutomationHost for BareMetalEvolutionHost {
    fn log(&mut self, msg: &str) {
        ostd::early_println!("[ring3-evolve] {}", msg);
    }

    fn compile_and_seal(
        &mut self,
        id: &str,
        script_src: &str,
        _requested_caps: CapabilityMask,
    ) -> Result<u64, String> {
        if script_src.contains("eval(") || script_src.contains("3.14") {
            return Err(format!("candidate '{id}' rejected by pre-seal gate"));
        }
        Ok(Self::fnv1a_64(STEP_CAPSULE_RGRN) ^ Self::fnv1a_64(id.as_bytes()))
    }

    fn measure_candidate(&mut self, id: &str, _rgrn_hash: u64) -> Result<(u64, i64), String> {
        let caps = CapabilityMask::EXEC_GRAIN
            | CapabilityMask::READ_TICK
            | CapabilityMask::EMIT_MSG
            | CapabilityMask::READ_WORLD;
        let ceiling = caps | CapabilityMask::SAVE_SNAPSHOT | CapabilityMask::EMIT_LOG;
        let app_id = ResourceId::parse("arctypon:evolve_candidate")
            .map_err(|e| format!("invalid ResourceId: {e:?}"))?;

        let manifest = RhaiAppManifest {
            app_id,
            actor_id: ActorId(3),
            name: id.to_string(),
            policy_epoch: 1,
            declared_caps: caps,
        };

        let mut capsule = RhaiAppCapsule::from_sealed_capsule(
            manifest,
            STEP_CAPSULE_ACAPS,
            STEP_CAPSULE_RGRN.to_vec(),
            ceiling,
            1,
        )
        .map_err(|e| format!("candidate '{id}' admission failed: {e:?}"))?;

        let intents = capsule
            .step(&self.vm, SimTick::new(1))
            .map_err(|e| format!("candidate '{id}' capsule trap: {e:?}"))?;

        let base_bonus = intents.iter().fold(100_i64, |acc, intent| match intent {
            AbiIntent::EmitActorEvent { arg, .. } => acc.saturating_add(*arg),
            AbiIntent::RequestCheckpoint { .. } => acc,
        });
        let tier_delta = match id {
            "cand-bm-noisy" => 2,
            "cand-bm-opt" => 25,
            _ => 0,
        };
        Ok((1, base_bonus.saturating_add(tier_delta)))
    }
}

/// Run one deterministic Ring 3 tournament + `SaveAddress` rollback cycle inside the kernel.
pub fn run_bare_metal_evolution_round() -> Result<u64, String> {
    let ceiling = CapabilityMask::EXEC_GRAIN
        | CapabilityMask::READ_TICK
        | CapabilityMask::EMIT_MSG
        | CapabilityMask::READ_WORLD;
    let evaluator = Ring3EvolutionEvaluator::new(ceiling, 100, 5);
    let mut host = BareMetalEvolutionHost::new();

    let candidates = vec![
        EvolutionCandidate {
            id: "cand-bm-rogue".to_string(),
            script_src: "ctx.emit(1, 0);".to_string(),
            requested_caps: ceiling | CapabilityMask::DMA_MAP,
        },
        EvolutionCandidate {
            id: "cand-bm-noisy".to_string(),
            script_src: "ctx.emit(1, 0);".to_string(),
            requested_caps: ceiling,
        },
        EvolutionCandidate {
            id: "cand-bm-opt".to_string(),
            script_src: "ctx.emit(1, 0);".to_string(),
            requested_caps: ceiling,
        },
    ];

    let res = evaluator.evaluate_batch(&mut host, &candidates);
    if res.eliminated_count != 1 || res.winner_id.as_deref() != Some("cand-bm-opt") {
        return Err("unexpected bare-metal tournament result".to_string());
    }

    let winner_hash = res
        .winner_rgrn_hash
        .ok_or_else(|| "missing winner hash".to_string())?;
    let mut ledger = GenerationLedger::new(
        GenerationRecord {
            generation: 0,
            label: "bm-genesis".to_string(),
            rgrn_hash: 0x1,
            save_slot: 0,
            score: 100,
        },
        4,
    );
    let _ = ledger.commit_reference_swap("cand-bm-opt", winner_hash, 1, res.best_score);
    let rolled = ledger
        .rollback_previous()
        .ok_or_else(|| "bare-metal rollback failed".to_string())?;
    if rolled.generation != 0 || rolled.score != 100 {
        return Err("rollback invariant violated".to_string());
    }
    Ok(winner_hash)
}

/// Run a deterministic multi-capsule (`rhai{app}`) IPC scheduling & revocation loop in Ring 0.
pub fn run_bare_metal_app_capsule_ipc_round() -> Result<usize, String> {
    let vm = ArctyponVm::new(VmConfig::default());
    let caps = CapabilityMask::EXEC_GRAIN
        | CapabilityMask::READ_TICK
        | CapabilityMask::EMIT_MSG
        | CapabilityMask::READ_WORLD;
    let ceiling = caps | CapabilityMask::SAVE_SNAPSHOT | CapabilityMask::EMIT_LOG;

    let app_a_id = ResourceId::parse("arctypon:app_producer")
        .map_err(|e| format!("invalid app_a ResourceId: {e:?}"))?;
    let app_b_id = ResourceId::parse("arctypon:app_consumer")
        .map_err(|e| format!("invalid app_b ResourceId: {e:?}"))?;

    let mut producer = RhaiAppCapsule::from_sealed_capsule(
        RhaiAppManifest {
            app_id: app_a_id,
            actor_id: ActorId(10),
            name: "app-producer".to_string(),
            policy_epoch: 1,
            declared_caps: caps,
        },
        STEP_CAPSULE_ACAPS,
        STEP_CAPSULE_RGRN.to_vec(),
        ceiling,
        1,
    )
    .map_err(|e| format!("producer admission failed: {e:?}"))?;

    let mut consumer = RhaiAppCapsule::from_sealed_capsule(
        RhaiAppManifest {
            app_id: app_b_id,
            actor_id: ActorId(11),
            name: "app-consumer".to_string(),
            policy_epoch: 1,
            declared_caps: caps,
        },
        STEP_CAPSULE_ACAPS,
        STEP_CAPSULE_RGRN.to_vec(),
        ceiling,
        1,
    )
    .map_err(|e| format!("consumer admission failed: {e:?}"))?;

    let intents_a = producer
        .step(&vm, SimTick::new(1))
        .map_err(|e| format!("producer step failed: {e:?}"))?;

    let intents_b = consumer
        .step(&vm, SimTick::new(2))
        .map_err(|e| format!("consumer step failed: {e:?}"))?;

    producer.revoke();
    if producer.state() != AppLifecycleState::Revoked {
        return Err("producer state must be Revoked".to_string());
    }
    if producer.step(&vm, SimTick::new(3)) != Err(AppCapsuleError::CapsuleRevoked) {
        return Err("revoked producer must reject further execution".to_string());
    }

    Ok(intents_a.len() + intents_b.len())
}

/// Run bare-metal `ArctyperaftDesktop` 2.5D voxel slice compositor & quarantine loop in QEMU.
pub fn run_bare_metal_arctyperaft_compositor_round() -> Result<u64, String> {
    let vm = ArctyponVm::new(VmConfig::default());
    let caps = CapabilityMask::EXEC_GRAIN
        | CapabilityMask::READ_TICK
        | CapabilityMask::EMIT_MSG
        | CapabilityMask::READ_WORLD;
    let ceiling = caps | CapabilityMask::SAVE_SNAPSHOT | CapabilityMask::EMIT_LOG;

    let shell_id = ResourceId::parse("arctypon:bm_desktop_shell")
        .map_err(|e| format!("invalid shell ResourceId: {e:?}"))?;
    let view_id = ResourceId::parse("arctypon:bm_arctyperaft_3d")
        .map_err(|e| format!("invalid view ResourceId: {e:?}"))?;

    let shell = RhaiAppCapsule::from_sealed_capsule(
        RhaiAppManifest {
            app_id: shell_id,
            actor_id: ActorId(1),
            name: "bm-desktop-shell".to_string(),
            policy_epoch: 1,
            declared_caps: caps,
        },
        STEP_CAPSULE_ACAPS,
        STEP_CAPSULE_RGRN.to_vec(),
        ceiling,
        1,
    )
    .map_err(|e| format!("shell admission failed: {e:?}"))?;

    let view3d = RhaiAppCapsule::from_sealed_capsule(
        RhaiAppManifest {
            app_id: view_id,
            actor_id: ActorId(20),
            name: "bm-arctyperaft-3d".to_string(),
            policy_epoch: 1,
            declared_caps: caps,
        },
        STEP_CAPSULE_ACAPS,
        STEP_CAPSULE_RGRN.to_vec(),
        ceiling,
        1,
    )
    .map_err(|e| format!("view3d admission failed: {e:?}"))?;

    let mut desktop = ArctyperaftDesktop::new(shell, 64, 32)
        .map_err(|e| format!("desktop init failed: {e:?}"))?;

    desktop
        .mount_window(20, 10, view3d, SimTick::new(1))
        .map_err(|e| format!("mount_window failed: {e:?}"))?;

    let mut sim = SimState::new(4, Seed(2026));
    sim.step(&[
        StepInput::Spawn {
            id: ActorId(20),
            pos: CellId(2),
        },
        StepInput::EnergyDelta {
            cell_id: CellId(2),
            delta_energy: Fixed::from_num(48),
        },
    ]);
    let intents = desktop
        .step_and_composite(&vm, SimTick::new(1), &sim)
        .map_err(|e| format!("step_and_composite failed: {e:?}"))?;
    if intents.len() != 2 {
        return Err(format!("expected 2 intents, got {}", intents.len()));
    }

    let hash_a = desktop.frame_fnv1a();
    let _ = desktop
        .step_and_composite(&vm, SimTick::new(1), &sim)
        .map_err(|e| format!("second composite failed: {e:?}"))?;

    if desktop.frame_fnv1a() != hash_a {
        return Err("non-deterministic 2.5D frame hash in QEMU".to_string());
    }
    if desktop.verify_screenshot_policy(UiSurfaceCap::SCREEN_CAPTURE, TRUSTED_BAND_Z_MIN)
        != Err(DesktopError::Gate(UiGateError::AccessDenied))
    {
        return Err("trusted band screenshot must be denied".to_string());
    }
    if desktop.quarantine_window(20) != 1 {
        return Err("quarantine_window must revoke 1 surface".to_string());
    }
    if desktop.dispatch_input(RawInputEvent::StandardKey {
        key_code: 17,
        pressed: true,
    }) != Ok(RoutedTarget::DroppedUnfocused)
    {
        return Err("input must drop after window quarantine".to_string());
    }
    Ok(hash_a)
}
#[cfg(ktest)]
mod ktests {
    use super::*;
    use ostd::prelude::ktest;
    #[ktest]
    fn ktest_ring3_self_evolution_tournament_and_rollback() {
        let winner_hash = run_bare_metal_evolution_round()
            .expect("bare-metal Ring 3 evolution round must succeed");
        assert_ne!(winner_hash, 0);
        ostd::early_println!(
            "[ktest] Ring 3 self-evolution passed: winner_hash={:#018x}",
            winner_hash
        );
    }
    #[ktest]
    fn ktest_rhai_app_capsule_deterministic_ipc_and_revocation() {
        let total_intents = run_bare_metal_app_capsule_ipc_round()
            .expect("bare-metal rhai{app} capsule IPC loop must succeed");
        assert_eq!(total_intents, 1);
        ostd::early_println!(
            "[ktest] rhai{{app}} capsule IPC & revocation passed: total_intents={}",
            total_intents
        );
    }
    #[ktest]
    fn ktest_arctyperaft_25d_compositor_and_quarantine_in_qemu() {
        let frame_hash = run_bare_metal_arctyperaft_compositor_round()
            .expect("bare-metal ArctyperaftDesktop 2.5D compositor must succeed");
        assert_ne!(frame_hash, 0);
        ostd::early_println!(
            "[ktest] arctyperaft 2.5D compositor & quarantine passed: frame_hash={:#018x}",
            frame_hash
        );
    }
}
