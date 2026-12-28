// SPDX-License-Identifier: MIT OR Apache-2.0
//! Deterministic, fuel-metered, Sans-IO Rhai Grain VM sandbox.
//!
//! Enforces capability checks (`CapabilityMask`), zero ambient authority,
//! strict resource quotas, and integer-only execution (`only_i64` + `no_float`).

use crate::dispatch::RuntimeError;
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::vec::Vec;
use arctypon_abi::{AbiIntent, CapabilityMask};
use arctypon_types::{ActorId, ResourceId, SimTick};
use core::cell::RefCell;
use rhai::grain::{Program, Vm};
use rhai::{AST, Engine, EvalAltResult, Position, Scope};

/// Resource ceiling and fuel budget configuration for an [`ArctyponVm`] instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VmConfig {
    /// Maximum bytecode operations allowed per single `step_grain` invocation.
    pub max_operations: u64,
    /// Maximum nested function call depth.
    pub max_call_levels: usize,
    /// Maximum expression nesting depth (statements and function expressions).
    pub max_expr_depth: usize,
    /// Maximum byte length allowed for any script-allocated string.
    pub max_string_size: usize,
    /// Maximum element count allowed for any script-allocated array.
    pub max_array_size: usize,
    /// Maximum number of [`AbiIntent`] items a single step may emit.
    pub max_intents_per_step: usize,
}

impl Default for VmConfig {
    fn default() -> Self {
        Self {
            max_operations: 10_000,
            max_call_levels: 16,
            max_expr_depth: 16,
            max_string_size: 4096,
            max_array_size: 256,
            max_intents_per_step: 32,
        }
    }
}

/// Capability handle injected into the Rhai `Scope` as `ctx` during a single step.
///
/// Collects [`AbiIntent`] items in a bounded buffer without performing any direct I/O
/// or mutating external kernel/simulation state (Sans-IO).
#[derive(Clone)]
struct ScriptContext {
    source: ActorId,
    tick: SimTick,
    caps: CapabilityMask,
    intents: Rc<RefCell<Vec<AbiIntent>>>,
    max_intents: usize,
}

impl ScriptContext {
    fn new(
        source: ActorId,
        tick: SimTick,
        caps: CapabilityMask,
        intents: Rc<RefCell<Vec<AbiIntent>>>,
        max_intents: usize,
    ) -> Self {
        Self {
            source,
            tick,
            caps,
            intents,
            max_intents,
        }
    }

    /// Return the injected deterministic logical tick (`SimTick`).
    fn get_tick(&mut self) -> Result<i64, Box<EvalAltResult>> {
        if !self.caps.contains(CapabilityMask::READ_TICK) {
            return Err(runtime_err("permission denied: READ_TICK required"));
        }
        i64::try_from(self.tick.as_u64())
            .map_err(|_| runtime_err("logical tick exceeds signed 64-bit range"))
    }

    /// Queue an `AbiIntent::EmitActorEvent` after verifying `EMIT_MSG` and `ResourceId`.
    fn emit_event(
        &mut self,
        target_id: i64,
        event_name: &str,
        arg: i64,
    ) -> Result<(), Box<EvalAltResult>> {
        if !self.caps.contains(CapabilityMask::EMIT_MSG) {
            return Err(runtime_err("permission denied: EMIT_MSG required"));
        }

        let target_raw = u64::try_from(target_id)
            .map_err(|_| runtime_err("target ActorId must be non-negative"))?;
        let event_id = ResourceId::parse(event_name)
            .map_err(|_| runtime_err("invalid namespaced event ResourceId"))?;

        let mut queue = self
            .intents
            .try_borrow_mut()
            .map_err(|_| runtime_err("re-entrant intent queue borrow forbidden"))?;

        if queue.len() >= self.max_intents {
            return Err(runtime_err("intent output quota exceeded for this step"));
        }

        queue.push(AbiIntent::EmitActorEvent {
            source: self.source,
            target: ActorId(target_raw),
            event_id,
            arg,
        });
        Ok(())
    }

    /// Queue an `AbiIntent::RequestCheckpoint` after verifying `SAVE_SNAPSHOT`.
    fn request_checkpoint(&mut self) -> Result<(), Box<EvalAltResult>> {
        if !self.caps.contains(CapabilityMask::SAVE_SNAPSHOT) {
            return Err(runtime_err("permission denied: SAVE_SNAPSHOT required"));
        }

        let mut queue = self
            .intents
            .try_borrow_mut()
            .map_err(|_| runtime_err("re-entrant intent queue borrow forbidden"))?;

        if queue.len() >= self.max_intents {
            return Err(runtime_err("intent output quota exceeded for this step"));
        }

        queue.push(AbiIntent::RequestCheckpoint {
            source: self.source,
            tick: self.tick,
        });
        Ok(())
    }
}

/// Deterministic, sandboxed Rhai Grain bytecode VM (`no_std`).
pub struct ArctyponVm {
    engine: Engine,
    config: VmConfig,
}

impl ArctyponVm {
    /// Construct a new sandboxed VM with zero ambient authority and strict resource caps.
    pub fn new(config: VmConfig) -> Self {
        let mut engine = Engine::new_raw();

        engine.set_max_operations(config.max_operations);
        engine.set_max_call_levels(config.max_call_levels);
        engine.set_max_expr_depths(config.max_expr_depth, config.max_expr_depth);
        engine.set_max_string_size(config.max_string_size);
        engine.set_max_array_size(config.max_array_size);

        engine
            .register_type_with_name::<ScriptContext>("Context")
            .register_fn("tick", ScriptContext::get_tick)
            .register_fn("emit", ScriptContext::emit_event)
            .register_fn("checkpoint", ScriptContext::request_checkpoint);

        Self { engine, config }
    }

    /// Return the active resource configuration of this VM.
    #[inline]
    pub const fn config(&self) -> VmConfig {
        self.config
    }

    /// Execute a precompiled [`AST`] (or Grain bytecode) for one deterministic step.
    ///
    /// Returns all [`AbiIntent`] items emitted by the script so the caller (`kernel`
    /// or `arctypon-sim`) can arbitrate and apply side effects externally.
    pub fn step_grain(
        &self,
        ast: &AST,
        source: ActorId,
        tick: SimTick,
        caps: CapabilityMask,
    ) -> Result<Vec<AbiIntent>, RuntimeError> {
        if !caps.contains(CapabilityMask::EXEC_GRAIN) {
            return Err(RuntimeError::Unauthorized);
        }

        let intents = Rc::new(RefCell::new(Vec::new()));
        let ctx = ScriptContext::new(
            source,
            tick,
            caps,
            Rc::clone(&intents),
            self.config.max_intents_per_step,
        );

        let mut scope = Scope::new();
        scope.push("ctx", ctx);

        self.engine
            .eval_ast_with_scope::<()>(&mut scope, ast)
            .map_err(|_| RuntimeError::ScriptTrap)?;

        // Drop scope first so the Rc refcount returns to 1 cleanly.
        drop(scope);

        let drained = intents
            .try_borrow_mut()
            .map_err(|_| RuntimeError::ScriptTrap)?
            .split_off(0);

        Ok(drained)
    }

    /// Compile Rhai source code into an [`AST`] (available when the `compiler` feature is enabled).
    #[cfg(feature = "compiler")]
    pub fn compile_source(&self, script: &str) -> Result<AST, RuntimeError> {
        self.engine
            .compile(script)
            .map_err(|_| RuntimeError::ScriptTrap)
    }

    /// Execute a precompiled binary Rhai Grain bytecode slice (`Program::read`)
    /// for one deterministic step without requiring `AST` or source code.
    pub fn step_grain_bytes(
        &self,
        bytecode: &[u8],
        source: ActorId,
        tick: SimTick,
        caps: CapabilityMask,
    ) -> Result<Vec<AbiIntent>, RuntimeError> {
        if !caps.contains(CapabilityMask::EXEC_GRAIN) {
            return Err(RuntimeError::Unauthorized);
        }

        let program = Program::read(bytecode).map_err(|_| RuntimeError::ScriptTrap)?;

        let intents = Rc::new(RefCell::new(Vec::new()));
        let ctx = ScriptContext::new(
            source,
            tick,
            caps,
            Rc::clone(&intents),
            self.config.max_intents_per_step,
        );

        let mut scope = Scope::new();
        scope.push("ctx", ctx);

        let mut grain_vm = Vm::new(&self.engine);
        let _ = grain_vm
            .eval_with_scope(&mut scope, &program)
            .map_err(|_| RuntimeError::ScriptTrap)?;

        drop(scope);

        let drained = intents
            .try_borrow_mut()
            .map_err(|_| RuntimeError::ScriptTrap)?
            .split_off(0);

        Ok(drained)
    }

    /// Transpile Rhai source code directly into dense Grain bytecode bytes.
    ///
    /// Enforces `residual_count() == 0` so no uncompiled AST fragments remain.
    #[cfg(feature = "compiler")]
    pub fn compile_grain_bytes(&self, script: &str) -> Result<Vec<u8>, RuntimeError> {
        let ast = self
            .engine
            .compile(script)
            .map_err(|_| RuntimeError::ScriptTrap)?;

        let compiler = rhai::grain::Compiler::new();
        let program = compiler.compile(&ast);
        if program.residual_count() != 0 {
            return Err(RuntimeError::ScriptTrap);
        }

        program.write().map_err(|_| RuntimeError::ScriptTrap)
    }
}

impl Default for ArctyponVm {
    fn default() -> Self {
        Self::new(VmConfig::default())
    }
}

#[inline]
fn runtime_err(msg: &str) -> Box<EvalAltResult> {
    Box::new(EvalAltResult::ErrorRuntime(msg.into(), Position::NONE))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn sans_io_intent_collection_and_determinism() {
        let vm = ArctyponVm::default();
        let script = r#"
            let now = ctx.tick();
            if now >= 100 {
                ctx.emit(42, "arctypon:actor/ping", now + 7);
                ctx.checkpoint();
            }
        "#;

        let ast = vm.engine.compile(script).unwrap();
        let caps = CapabilityMask::EXEC_GRAIN
            | CapabilityMask::READ_TICK
            | CapabilityMask::EMIT_MSG
            | CapabilityMask::SAVE_SNAPSHOT;

        let run_a = vm
            .step_grain(&ast, ActorId(1), SimTick::new(100), caps)
            .unwrap();
        let run_b = vm
            .step_grain(&ast, ActorId(1), SimTick::new(100), caps)
            .unwrap();

        assert_eq!(run_a, run_b);
        assert_eq!(run_a.len(), 2);

        let expected_id = ResourceId::parse("arctypon:actor/ping").unwrap();
        assert_eq!(
            run_a[0],
            AbiIntent::EmitActorEvent {
                source: ActorId(1),
                target: ActorId(42),
                event_id: expected_id,
                arg: 107,
            }
        );
        assert_eq!(
            run_a[1],
            AbiIntent::RequestCheckpoint {
                source: ActorId(1),
                tick: SimTick::new(100),
            }
        );
    }

    #[test]
    fn fuel_limit_traps_infinite_loop() {
        let config = VmConfig {
            max_operations: 500,
            ..VmConfig::default()
        };
        let vm = ArctyponVm::new(config);
        let ast = vm.engine.compile("loop { let x = 1 + 1; }").unwrap();

        let result = vm.step_grain(
            &ast,
            ActorId(1),
            SimTick::new(1),
            CapabilityMask::EXEC_GRAIN,
        );
        assert_eq!(result, Err(RuntimeError::ScriptTrap));
    }

    #[test]
    fn missing_capability_blocks_execution_or_call() {
        let vm = ArctyponVm::default();
        let ast = vm.engine.compile("let t = ctx.tick();").unwrap();

        // Missing EXEC_GRAIN -> Unauthorized before running any instruction
        assert_eq!(
            vm.step_grain(&ast, ActorId(1), SimTick::new(5), CapabilityMask::READ_TICK),
            Err(RuntimeError::Unauthorized)
        );
        // Has EXEC_GRAIN, but missing READ_TICK -> trapped inside script
        assert_eq!(
            vm.step_grain(
                &ast,
                ActorId(1),
                SimTick::new(5),
                CapabilityMask::EXEC_GRAIN
            ),
            Err(RuntimeError::ScriptTrap)
        );
    }
}
