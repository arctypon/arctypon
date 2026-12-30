// SPDX-License-Identifier: MIT OR Apache-2.0
//! Rhai Grain VM usability and strict boundary probe.

use crate::engine::init_deterministic_hashing;
use alloc::format;
use alloc::string::{String, ToString};
use arctypon_abi::CapabilityMask;
use arctypon_runtime::{ArctyponVm, RuntimeError, VmConfig};
use arctypon_types::{ActorId, SimTick};

/// Diagnostic report returned by `GrainVmProbe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrainProbeReport {
    /// Compiled `.rgrn` byte length.
    pub bytecode_len: usize,
    /// Number of `AbiIntent` emitted during deterministic sandbox execution.
    pub emitted_intents: usize,
    /// Verified `true` when `eval(...)` (residual AST) was rejected at compile time.
    pub rejected_residual_ast: bool,
    /// Verified `true` when floating-point literals were rejected (`no_float`).
    pub rejected_float_literal: bool,
    /// Verified `true` when infinite loops were trapped by `max_operations`.
    pub trapped_infinite_loop: bool,
}

/// Self-contained probe verifying Rhai Grain VM usability and strict boundary enforcement.
pub struct GrainVmProbe;

impl GrainVmProbe {
    /// Run a full positive + negative verification suite against `ArctyponVm`.
    pub fn run_full_probe() -> Result<GrainProbeReport, String> {
        init_deterministic_hashing();
        let vm = ArctyponVm::new(VmConfig::default());
        let caps =
            CapabilityMask::EXEC_GRAIN | CapabilityMask::READ_TICK | CapabilityMask::EMIT_MSG;

        let valid_script = r#"
            let t = ctx.tick();
            if t > 0 {
                ctx.emit(1, "arctypon:probe/ok", t + 10);
            }
        "#;
        let bytecode = vm
            .compile_grain_bytes(valid_script)
            .map_err(|e| format!("valid Grain compile failed: {e:?}"))?;
        let intents = vm
            .step_grain_bytes(&bytecode, ActorId(1), SimTick::new(5), caps)
            .map_err(|e| format!("valid Grain step failed: {e:?}"))?;

        let residual_script = r#"let x = eval("1 + 2");"#;
        let rejected_residual_ast = vm.compile_grain_bytes(residual_script).is_err();
        if !rejected_residual_ast {
            return Err("Grain VM failed to reject residual AST (`eval`)".to_string());
        }

        let float_script = "let f = 3.14;";
        let rejected_float_literal = vm.compile_grain_bytes(float_script).is_err();
        if !rejected_float_literal {
            return Err("Grain VM failed to reject float literal (`no_float`)".to_string());
        }

        let loop_script = "loop { let a = 1; }";
        let loop_bytes = vm
            .compile_grain_bytes(loop_script)
            .map_err(|e| format!("loop script compile failed: {e:?}"))?;
        let trapped_infinite_loop = matches!(
            vm.step_grain_bytes(&loop_bytes, ActorId(1), SimTick::new(1), caps),
            Err(RuntimeError::ScriptTrap)
        );
        if !trapped_infinite_loop {
            return Err("Grain VM failed to trap infinite loop".to_string());
        }

        Ok(GrainProbeReport {
            bytecode_len: bytecode.len(),
            emitted_intents: intents.len(),
            rejected_residual_ast,
            rejected_float_literal,
            trapped_infinite_loop,
        })
    }
}
