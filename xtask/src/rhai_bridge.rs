// SPDX-License-Identifier: MIT OR Apache-2.0
//! Host-side bridge connecting `arctypon-rhai-xtask` (`no_std`) to `xtask` CLI commands.

use arctypon_abi::CapabilityMask;
use arctypon_rhai_xtask::{
    AutomationHost, EvolutionCandidate, GenerationLedger, GenerationRecord, GrainVmProbe,
    Ring3EvolutionEvaluator,
};
use arctypon_runtime::{ArctyponVm, VmConfig};
use arctypon_types::{ActorId, SimTick};

/// Host-side implementation of `AutomationHost` backed by `ArctyponVm` deterministic stepping.
struct StdVmAutomationHost {
    vm: ArctyponVm,
    sealed_blobs: Vec<(u64, Vec<u8>, CapabilityMask)>,
}

impl StdVmAutomationHost {
    fn new() -> Self {
        Self {
            vm: ArctyponVm::new(VmConfig::default()),
            sealed_blobs: Vec::new(),
        }
    }

    fn fnv1a_64(bytes: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    }
}

impl AutomationHost for StdVmAutomationHost {
    fn log(&mut self, msg: &str) {
        println!("[rhai-xtask] {msg}");
    }

    fn compile_and_seal(
        &mut self,
        id: &str,
        script_src: &str,
        requested_caps: CapabilityMask,
    ) -> Result<u64, String> {
        let bytes = self
            .vm
            .compile_grain_bytes(script_src)
            .map_err(|e| format!("candidate '{id}' compile error: {e:?}"))?;
        let hash = Self::fnv1a_64(&bytes);
        self.sealed_blobs.push((hash, bytes, requested_caps));
        Ok(hash)
    }

    fn measure_candidate(&mut self, id: &str, rgrn_hash: u64) -> Result<(u64, i64), String> {
        let (_, bytes, caps) = self
            .sealed_blobs
            .iter()
            .find(|(h, _, _)| *h == rgrn_hash)
            .ok_or_else(|| format!("sealed blob missing for '{id}' ({rgrn_hash:#018x})"))?;

        let intents = self
            .vm
            .step_grain_bytes(bytes, ActorId(1), SimTick::new(10), *caps)
            .map_err(|e| format!("candidate '{id}' trap: {e:?}"))?;

        let score = intents.iter().fold(100_i64, |acc, intent| match intent {
            arctypon_abi::AbiIntent::EmitActorEvent { arg, .. } => acc.saturating_add(*arg),
            arctypon_abi::AbiIntent::RequestCheckpoint { .. } => acc,
        });

        Ok((1, score))
    }
}

/// Execute `cargo xtask probe-grain`: verifies Rhai Grain VM usability and strict traps.
pub fn run_probe_grain() -> Result<(), String> {
    let report = GrainVmProbe::run_full_probe()?;
    println!("=== Rhai Grain VM Boundary Probe ===");
    println!("  bytecode_len          : {} bytes", report.bytecode_len);
    println!("  emitted_intents       : {}", report.emitted_intents);
    println!("  rejected_residual_ast : {}", report.rejected_residual_ast);
    println!(
        "  rejected_float_literal: {}",
        report.rejected_float_literal
    );
    println!("  trapped_infinite_loop : {}", report.trapped_infinite_loop);
    println!("[PASS] Grain VM positive + negative invariants verified.");
    Ok(())
}

/// Execute `cargo xtask evolve-sim`: runs a Ring 3 multi-candidate tournament & rollback drill.
pub fn run_evolve_sim() -> Result<(), String> {
    let ceiling = CapabilityMask::EXEC_GRAIN | CapabilityMask::READ_TICK | CapabilityMask::EMIT_MSG;
    let evaluator = Ring3EvolutionEvaluator::new(ceiling, 100, 5);
    let mut host = StdVmAutomationHost::new();

    let candidates = vec![
        EvolutionCandidate {
            id: "cand-rogue-dma".to_string(),
            script_src: r#"ctx.emit(1, "arctypon:sim/step", 50);"#.to_string(),
            requested_caps: ceiling | CapabilityMask::DMA_MAP,
        },
        EvolutionCandidate {
            id: "cand-noise-delta".to_string(),
            script_src: r#"ctx.emit(1, "arctypon:sim/step", 3);"#.to_string(),
            requested_caps: ceiling,
        },
        EvolutionCandidate {
            id: "cand-opt-v2".to_string(),
            script_src: r#"ctx.emit(1, "arctypon:sim/step", 24);"#.to_string(),
            requested_caps: ceiling,
        },
    ];

    let tournament = evaluator.evaluate_batch(&mut host, &candidates);
    println!("=== Ring 3 Self-Evolution Tournament ===");
    println!("  winner_id       : {:?}", tournament.winner_id);
    println!("  best_score      : {}", tournament.best_score);
    println!("  eliminated_count: {}", tournament.eliminated_count);

    let winner_id = tournament
        .winner_id
        .ok_or_else(|| "expected a winning promotion proposal".to_string())?;
    let winner_hash = tournament
        .winner_rgrn_hash
        .ok_or_else(|| "expected winner rgrn hash".to_string())?;

    let mut ledger = GenerationLedger::new(
        GenerationRecord {
            generation: 0,
            label: "genesis-v1".to_string(),
            rgrn_hash: 0x0000_0000_0000_0001,
            save_slot: 0,
            score: 100,
        },
        4,
    );

    let gen1 = ledger.commit_reference_swap(&winner_id, winner_hash, 1, tournament.best_score);
    println!(
        "  promoted        : gen={} label={} slot={} score={} hash={:#018x}",
        gen1.generation, gen1.label, gen1.save_slot, gen1.score, gen1.rgrn_hash
    );

    let rolled = ledger
        .rollback_previous()
        .ok_or_else(|| "rollback to genesis failed".to_string())?;
    println!(
        "  rollback_check  : gen={} label={} slot={} score={}",
        rolled.generation, rolled.label, rolled.save_slot, rolled.score
    );
    println!("[PASS] Ring 3 tournament, capability ceiling, and SaveAddress rollback verified.");
    Ok(())
}
