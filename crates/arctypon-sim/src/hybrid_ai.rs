// SPDX-License-Identifier: MIT OR Apache-2.0
//! Hybrid decision loop combining zero-heap fixed-point [`UtilityBrain`]
//! (with hot-reloadable `.apack` formulas) and Rhai Grain bytecode script overrides.

use crate::abi_bridge::{EVENT_ENERGY_DELTA, SimKernelHost};
use crate::state::SimState;
use alloc::vec::Vec;
use arctypon_abi::{AbiIntent, Cap, KernelCapability, PermReadDatapack};
use arctypon_core::{FormulaProgram, UtilityBrain, UtilityScore, evaluate_brain};
use arctypon_types::{ActorId, ArctyponError, CellId, EntryKind, Fixed, ResourceId};

/// Maximum candidate cells scanned on the stack per AI evaluation (zero heap).
pub const MAX_AI_CANDIDATES: usize = 16;

/// Standard resource identifier for hot-reloadable harvester utility formula.
pub const FORMULA_HARVESTER_ID: ResourceId =
    match ResourceId::parse("arctypon:ai/harvester_formula") {
        Ok(id) => id,
        Err(_) => panic!("valid constant ResourceId"),
    };

/// Stack-allocated candidate context extracted from [`SimState`] for a single cell.
#[derive(Debug, Clone, Copy, Default)]
pub struct GridCellCandidate {
    /// Target grid cell identifier.
    pub cell_id: u64,
    /// Integer energy level of the cell.
    pub energy: i64,
    /// Manhattan-style 1D grid distance from the evaluating actor.
    pub distance: i64,
}

/// Zero-allocation fixed-point Utility AI brain for autonomous grid harvesting.
#[derive(Debug, Clone, Copy)]
pub struct GridHarvesterBrain {
    /// Maximum grid distance the actor can perceive.
    pub max_range: i64,
    /// Reference energy scale (`100` = `1000` permille score).
    pub energy_scale: i64,
    /// Optional hot-reloaded integer formula loaded from `.apack` (`EntryKind::UtilityTable`).
    pub custom_formula: Option<FormulaProgram>,
}

impl Default for GridHarvesterBrain {
    fn default() -> Self {
        Self {
            max_range: 8,
            energy_scale: 100,
            custom_formula: None,
        }
    }
}

impl GridHarvesterBrain {
    /// Load a hot-reloadable utility formula from mounted `.apack` datapacks using [`Cap<PermReadDatapack>`].
    pub fn from_datapack<K: KernelCapability>(
        kal: &K,
        read_cap: Cap<PermReadDatapack>,
    ) -> Result<Self, ArctyponError> {
        let (kind, payload) = kal.read_datapack(read_cap, &FORMULA_HARVESTER_ID)?;
        if kind != EntryKind::UtilityTable {
            return Err(ArctyponError::InvalidPayload);
        }
        let expr_str = core::str::from_utf8(payload).map_err(|_| ArctyponError::InvalidPayload)?;
        let program = FormulaProgram::compile(expr_str)?;
        Ok(Self {
            custom_formula: Some(program),
            ..Self::default()
        })
    }
}

impl UtilityBrain<SimState, GridCellCandidate> for GridHarvesterBrain {
    fn fetch_contexts(&self, world: &SimState, out_buf: &mut [GridCellCandidate]) -> usize {
        // Locate the evaluating actor's current cell (defaults to 0 if not spawned yet)
        let origin_pos = world
            .actors
            .values()
            .next()
            .map_or(0u64, |actor| actor.pos.0);

        let mut written = 0usize;
        for (&cell_id, &energy) in &world.cells {
            if written >= out_buf.len() {
                break;
            }
            let raw_energy: i64 = energy.to_num();
            if raw_energy <= 0 {
                continue;
            }
            let dist = cell_id.0.abs_diff(origin_pos);
            let Ok(distance) = i64::try_from(dist) else {
                continue;
            };
            out_buf[written] = GridCellCandidate {
                cell_id: cell_id.0,
                energy: raw_energy,
                distance,
            };
            written += 1;
        }
        written
    }

    fn score_candidate(
        &self,
        _world: &SimState,
        candidate: &GridCellCandidate,
    ) -> Option<UtilityScore> {
        if let Some(formula) = self.custom_formula {
            return formula.evaluate(candidate.energy, candidate.distance);
        }
        if candidate.distance > self.max_range {
            return None;
        }
        let energy_score = UtilityScore::linear_curve(candidate.energy, 0, self.energy_scale);
        let proximity_score =
            UtilityScore::inverse_linear_curve(candidate.distance, 0, self.max_range);
        Some(energy_score.combine_mul(proximity_score))
    }

    fn build_intent(&self, self_actor: ActorId, candidate: &GridCellCandidate) -> AbiIntent {
        let Ok(arg) = i64::try_from(candidate.cell_id) else {
            return AbiIntent::EmitActorEvent {
                source: self_actor,
                target: ActorId(0),
                event_id: EVENT_ENERGY_DELTA,
                arg: 0,
            };
        };
        AbiIntent::EmitActorEvent {
            source: self_actor,
            target: ActorId(0),
            event_id: EVENT_ENERGY_DELTA,
            arg,
        }
    }
}

impl SimKernelHost<'_> {
    /// Execute one hybrid actor step:
    /// 1. Evaluate the zero-heap [`UtilityBrain`] to produce an autonomous baseline intent.
    /// 2. Merge with `script_intents` emitted by Rhai Grain VM: if the script emits any
    ///    action intent (`EmitActorEvent`), it overrides the baseline AI intent; otherwise
    ///    the autonomous AI intent is preserved alongside any script `RequestCheckpoint`.
    /// 3. Advance [`SimState`] deterministically and return `(ai_score, checkpoint_requested)`.
    pub fn step_hybrid_actor<B: UtilityBrain<SimState, GridCellCandidate>>(
        &mut self,
        actor: ActorId,
        brain: &B,
        script_intents: &[AbiIntent],
    ) -> (Option<UtilityScore>, bool) {
        let mut scratch = [GridCellCandidate::default(); MAX_AI_CANDIDATES];
        let ai_decision = evaluate_brain(brain, &self.state, actor, &mut scratch);

        let script_has_action = script_intents.iter().any(|intent| match *intent {
            AbiIntent::EmitActorEvent { .. } => true,
            AbiIntent::RequestCheckpoint { .. } => false,
        });

        let mut merged = Vec::with_capacity(script_intents.len() + 1);
        let ai_score = match ai_decision {
            Some((score, ai_intent)) => {
                if !script_has_action {
                    merged.push(ai_intent);
                }
                Some(score)
            }
            None => None,
        };

        merged.extend_from_slice(script_intents);
        let checkpoint = self.apply_vm_intents(&merged);
        (ai_score, checkpoint)
    }

    /// Seed initial energy on a grid cell (helper for simulation setup).
    pub fn set_cell_energy(&mut self, cell: CellId, amount: i32) {
        if let Some(entry) = self.state.cells.get_mut(&cell) {
            *entry = Fixed::from_num(amount);
        }
    }
}
