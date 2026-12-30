// SPDX-License-Identifier: MIT OR Apache-2.0
//! Portable `#![no_std]` + `alloc` Rhai Automation Engine, Plugin-Module Tester,
//! Rhai Grain VM Boundary Probe, and Ring 3 Self-Evolution Orchestrator.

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

extern crate alloc;

pub mod engine;
pub mod evolve;
pub mod grain_probe;

pub use engine::{
    ArctyponAutomationPackage, DETERMINISTIC_RHAI_SEED, RhaiAutomationEngine,
    init_deterministic_hashing,
};
pub use evolve::{
    AutomationHost, BatchTournamentResult, EvolutionCandidate, EvolutionVerdict, GenerationLedger,
    GenerationRecord, Ring3EvolutionEvaluator,
};
pub use grain_probe::{GrainProbeReport, GrainVmProbe};

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use alloc::format;
    use alloc::string::{String, ToString};
    use alloc::vec;
    use arctypon_abi::CapabilityMask;
    use arctypon_runtime::{ArctyponVm, VmConfig};

    #[test]
    fn custom_package_and_layered_ast_patching_work_no_std() {
        let engine = RhaiAutomationEngine::new();
        let base = r#"
            fn compute_tag() {
                fnv1a_str("arctypon-v2")
            }
            fn check_caps() {
                caps_subset_of(0x03, 0x07)
            }
            fn main() {
                if check_caps() { compute_tag() } else { 0 }
            }
        "#;
        let patch = r#"
            fn compute_tag() {
                fnv1a_str("arctypon-v2-patched")
            }
        "#;

        let ast_base = engine.compile_layered_ast(base, &[]).expect("base ast");
        let ast_patched = engine
            .compile_layered_ast(base, &[patch])
            .expect("patched ast");

        let v1 = engine
            .run_recipe_fn(&ast_base, "main")
            .expect("run base")
            .as_int()
            .expect("i64");
        let v2 = engine
            .run_recipe_fn(&ast_patched, "main")
            .expect("run patched")
            .as_int()
            .expect("i64");

        assert_ne!(v1, 0);
        assert_ne!(v1, v2);
    }

    #[test]
    fn grain_vm_probe_verifies_positive_and_negative_boundaries() {
        let report = GrainVmProbe::run_full_probe().expect("grain probe must pass");
        assert!(report.bytecode_len > 0);
        assert_eq!(report.emitted_intents, 1);
        assert!(report.rejected_residual_ast);
        assert!(report.rejected_float_literal);
        assert!(report.trapped_infinite_loop);
    }

    struct MockBatchHost {
        vm: ArctyponVm,
    }

    impl AutomationHost for MockBatchHost {
        fn log(&mut self, _msg: &str) {}

        fn compile_and_seal(
            &mut self,
            _id: &str,
            script_src: &str,
            _requested_caps: CapabilityMask,
        ) -> Result<u64, String> {
            let bytes = self
                .vm
                .compile_grain_bytes(script_src)
                .map_err(|e| format!("compile failed: {e:?}"))?;
            let mut h: u64 = 0xcbf2_9ce4_8422_2325;
            for &b in &bytes {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
            Ok(h)
        }

        fn measure_candidate(&mut self, id: &str, _rgrn_hash: u64) -> Result<(u64, i64), String> {
            let score = match id {
                "cand-noisy" => 103,
                "cand-good" => 115,
                "cand-best" => 128,
                _ => 90,
            };
            Ok((2, score))
        }
    }

    #[test]
    fn batch_tournament_and_generation_rollback_ledger_work() {
        let ceiling =
            CapabilityMask::EXEC_GRAIN | CapabilityMask::READ_TICK | CapabilityMask::EMIT_MSG;
        let evaluator = Ring3EvolutionEvaluator::new(ceiling, 100, 5);
        let mut host = MockBatchHost {
            vm: ArctyponVm::new(VmConfig::default()),
        };

        let candidates = vec![
            EvolutionCandidate {
                id: "cand-rogue".to_string(),
                script_src: r#"ctx.emit(1, "arctypon:sim/move_forward", 0);"#.to_string(),
                requested_caps: ceiling | CapabilityMask::DMA_MAP,
            },
            EvolutionCandidate {
                id: "cand-noisy".to_string(),
                script_src: r#"ctx.emit(1, "arctypon:sim/move_forward", 0);"#.to_string(),
                requested_caps: ceiling,
            },
            EvolutionCandidate {
                id: "cand-good".to_string(),
                script_src: r#"ctx.emit(1, "arctypon:sim/move_forward", 1);"#.to_string(),
                requested_caps: ceiling,
            },
            EvolutionCandidate {
                id: "cand-best".to_string(),
                script_src: r#"ctx.emit(1, "arctypon:sim/move_forward", 2);"#.to_string(),
                requested_caps: ceiling,
            },
        ];

        let outcome = evaluator.evaluate_batch(&mut host, &candidates);
        assert_eq!(outcome.winner_id.as_deref(), Some("cand-best"));
        assert_eq!(outcome.best_score, 128);
        assert_eq!(outcome.eliminated_count, 1);

        let mut ledger = GenerationLedger::new(
            GenerationRecord {
                generation: 0,
                label: "genesis-v1".to_string(),
                rgrn_hash: 0x1111,
                save_slot: 0,
                score: 100,
            },
            4,
        );

        let winner_hash = outcome.winner_rgrn_hash.expect("winner hash");
        let gen1 = ledger.commit_reference_swap("cand-best", winner_hash, 1, outcome.best_score);
        assert_eq!(gen1.generation, 1);
        assert_eq!(ledger.active().map(|r| r.score), Some(128));

        let rolled = ledger.rollback_previous().expect("rollback to genesis");
        assert_eq!(rolled.generation, 0);
        assert_eq!(rolled.score, 100);
    }
}
