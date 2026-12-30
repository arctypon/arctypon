// SPDX-License-Identifier: MIT OR Apache-2.0
//! Portable `#![no_std]` + `alloc` Rhai automation engine and custom plugin package.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use rhai::packages::{CorePackage, Package};
use rhai::{AST, CallFnOptions, Dynamic, Engine, EvalAltResult, Scope, def_package};

/// Deterministic static seed locking `ahash` across builds and Ring 3 executions.
pub const DETERMINISTIC_RHAI_SEED: [u64; 4] = [
    0x4152_4354_5950_4f4e,
    0x5632_5f47_5241_494e,
    0x5345_4544_5f30_3031,
    0x4445_5445_524d_494e,
];

/// Lock the global Rhai `ahash` seed once per process to guarantee bit-exact reproducibility.
pub fn init_deterministic_hashing() {
    let _ = rhai::config::hashing::set_hashing_seed(Some(DETERMINISTIC_RHAI_SEED));
}

def_package! {
    /// Custom Rhai package testing plugin-module isolation on top of `CorePackage`.
    pub ArctyponAutomationPackage(module) : CorePackage {
        module.set_native_fn("fnv1a_str", |s: &str| -> Result<i64, Box<EvalAltResult>> {
            let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
            for &b in s.as_bytes() {
                hash ^= u64::from(b);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
            Ok(i64::from_ne_bytes(hash.to_ne_bytes()))
        });

        module.set_native_fn(
            "caps_subset_of",

            |requested: i64, ceiling: i64| -> Result<bool, Box<EvalAltResult>> {
                let req_u64 = u64::from_ne_bytes(requested.to_ne_bytes());
                let ceil_u64 = u64::from_ne_bytes(ceiling.to_ne_bytes());
                Ok((req_u64 & ceil_u64) == req_u64)
            },
        );
    }
}

/// Portable, deterministic Rhai automation engine supporting multi-layered AST hot-patching.
pub struct RhaiAutomationEngine {
    engine: Engine,
}

impl RhaiAutomationEngine {
    /// Build a hardened `Raw Engine` backed by `ArctyponAutomationPackage` with `max_modules = 0`.
    pub fn new() -> Self {
        init_deterministic_hashing();
        let mut engine = Engine::new_raw();
        let pkg = ArctyponAutomationPackage::new();
        pkg.register_into_engine(&mut engine);

        engine.set_max_operations(50_000);
        engine.set_max_call_levels(16);
        engine.set_max_expr_depths(16, 16);
        engine.set_max_string_size(8192);
        engine.set_max_array_size(512);
        engine.set_max_map_size(512);
        engine.set_max_modules(0);

        Self { engine }
    }

    /// Compile a base recipe and apply zero or more layered AST function overrides (`+=`).
    pub fn compile_layered_ast(&self, base_src: &str, patch_srcs: &[&str]) -> Result<AST, String> {
        let mut combined = self
            .engine
            .compile(base_src)
            .map_err(|e| format!("base recipe compile error: {e}"))?;

        for patch in patch_srcs {
            let mut patch_ast = self
                .engine
                .compile(patch)
                .map_err(|e| format!("patch recipe compile error: {e}"))?;
            patch_ast.clear_statements();
            combined += patch_ast;
        }

        Ok(combined)
    }

    /// Execute a compiled recipe function with automatic `Scope` rewind.
    pub fn run_recipe_fn(&self, ast: &AST, fn_name: &str) -> Result<Dynamic, String> {
        let mut scope = Scope::new();
        let opts = CallFnOptions::new().eval_ast(false).rewind_scope(true);
        self.engine
            .call_fn_with_options(opts, &mut scope, ast, fn_name, ())
            .map_err(|e| format!("recipe execution error in '{fn_name}': {e}"))
    }
}

impl Default for RhaiAutomationEngine {
    fn default() -> Self {
        Self::new()
    }
}
