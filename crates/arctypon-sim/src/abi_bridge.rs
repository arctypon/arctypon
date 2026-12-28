// SPDX-License-Identifier: MIT OR Apache-2.0
//! Bridge between `arctypon-abi` (`KernelCapability` / `AbiIntent`) and `SimState`.

use crate::datapack_mount::DatapackRegistry;
use crate::state::{SimState, StepInput, actor::Direction};
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use arctypon_abi::{
    AbiIntent, Cap, CapabilityMask, KernelCapability, PermEmitMsg, PermReadDatapack,
};
use arctypon_types::{ActorId, ArctyponError, CellId, EntryKind, Fixed, ResourceId, SimTick};

/// Built-in namespaced event IDs recognized by the simulation bridge.
pub const EVENT_MOVE_FORWARD: ResourceId = match ResourceId::parse("arctypon:sim/move_forward") {
    Ok(id) => id,
    Err(_) => panic!("valid constant ResourceId"),
};

/// Built-in event ID for moving an actor backward.
pub const EVENT_MOVE_BACKWARD: ResourceId = match ResourceId::parse("arctypon:sim/move_backward") {
    Ok(id) => id,
    Err(_) => panic!("valid constant ResourceId"),
};

/// Built-in event ID for modifying cell energy.
pub const EVENT_ENERGY_DELTA: ResourceId = match ResourceId::parse("arctypon:sim/energy_delta") {
    Ok(id) => id,
    Err(_) => panic!("valid constant ResourceId"),
};

/// Host-side KAL implementation wrapping [`SimState`], capabilities, and mounted datapacks.
pub struct SimKernelHost<'a> {
    /// Deterministic grid simulation state.
    pub state: SimState,
    /// Capability masks assigned to each actor.
    pub actor_caps: BTreeMap<ActorId, CapabilityMask>,
    /// Overlay registry of mounted zero-copy `.apack` datapacks.
    pub datapacks: DatapackRegistry<'a>,
}

impl<'a> SimKernelHost<'a> {
    /// Create a new simulation host wrapper around an initialized [`SimState`].
    pub fn new(state: SimState) -> Self {
        Self {
            state,
            actor_caps: BTreeMap::new(),
            datapacks: DatapackRegistry::new(),
        }
    }

    /// Mount a raw `.apack` byte slice after enforcing `READ_DATAPACK` and `required_caps`.
    pub fn mount_datapack(
        &mut self,
        raw_pack: &'a [u8],
        caller_caps: CapabilityMask,
    ) -> Result<usize, ArctyponError> {
        self.datapacks.mount(raw_pack, caller_caps)
    }

    /// Translate Sans-IO [`AbiIntent`] items emitted by [`arctypon_runtime::ArctyponVm`]
    /// into deterministic [`StepInput`] commands and advance [`SimState`] by one tick.
    pub fn apply_vm_intents(&mut self, intents: &[AbiIntent]) -> bool {
        let mut step_inputs = Vec::with_capacity(intents.len());
        let mut checkpoint_requested = false;

        for intent in intents {
            match *intent {
                AbiIntent::EmitActorEvent {
                    source: _,
                    target,
                    event_id,
                    arg,
                } => {
                    if event_id == EVENT_MOVE_FORWARD {
                        step_inputs.push(StepInput::Move {
                            id: target,
                            dir: Direction::Forward,
                        });
                    } else if event_id == EVENT_MOVE_BACKWARD {
                        step_inputs.push(StepInput::Move {
                            id: target,
                            dir: Direction::Backward,
                        });
                    } else if event_id == EVENT_ENERGY_DELTA
                        && let Ok(cell_raw) = u64::try_from(arg)
                    {
                        step_inputs.push(StepInput::EnergyDelta {
                            cell_id: CellId(cell_raw),
                            delta_energy: Fixed::from_num(10),
                        });
                    }
                }
                AbiIntent::RequestCheckpoint { source: _, tick: _ } => {
                    checkpoint_requested = true;
                }
            }
        }

        self.state.step(&step_inputs);
        checkpoint_requested
    }
}

impl KernelCapability for SimKernelHost<'_> {
    fn current_tick(&self) -> SimTick {
        SimTick::new(self.state.tick)
    }

    fn send_actor_event(
        &self,
        _cap: Cap<PermEmitMsg>,
        target: ActorId,
        event_id: ResourceId,
        arg: i64,
    ) -> Result<(), ArctyponError> {
        if !self.state.actors.contains_key(&target) {
            return Err(ArctyponError::InvalidActorId);
        }
        let _ = (event_id, arg);
        Ok(())
    }

    fn actor_capabilities(&self, actor: ActorId) -> Result<CapabilityMask, ArctyponError> {
        self.actor_caps
            .get(&actor)
            .copied()
            .ok_or(ArctyponError::InvalidActorId)
    }

    fn read_datapack(
        &self,
        cap: Cap<PermReadDatapack>,
        resource: &ResourceId,
    ) -> Result<(EntryKind, &[u8]), ArctyponError> {
        self.datapacks.resolve(cap, resource)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use arctypon_runtime::{ArctyponVm, VmConfig};
    use arctypon_types::Seed;
    use arctypon_types::datapack::{PACK_FORMAT_VERSION, PACK_MAGIC};

    /// Helper to pack a single entry into a stack-allocated `.apack` buffer for testing.
    fn build_single_entry_pack(
        id: ResourceId,
        kind: EntryKind,
        required_caps: CapabilityMask,
        payload: &[u8],
        out_buf: &mut [u8],
    ) -> usize {
        // 56 (header) + 112 (1 entry) = 168 (already 8-byte aligned)
        let data_offset = 168usize;
        let total_len = data_offset + payload.len();

        out_buf[0..8].copy_from_slice(&PACK_MAGIC);
        out_buf[8..10].copy_from_slice(&PACK_FORMAT_VERSION.to_le_bytes());
        out_buf[10..12].copy_from_slice(&1u16.to_le_bytes());
        out_buf[16..24].copy_from_slice(&required_caps.bits().to_le_bytes());

        let ns = id.namespace().as_bytes();
        let path = id.path().as_bytes();
        out_buf[56] = ns.len() as u8;
        out_buf[57] = path.len() as u8;
        out_buf[58] = kind as u8;
        out_buf[60..60 + ns.len()].copy_from_slice(ns);
        out_buf[92..92 + path.len()].copy_from_slice(path);
        out_buf[160..164].copy_from_slice(&(data_offset as u32).to_le_bytes());
        out_buf[164..168].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        out_buf[data_offset..total_len].copy_from_slice(payload);

        total_len
    }

    #[test]
    fn datapack_mount_enforces_required_caps_and_overlay_priority() {
        let policy_id = ResourceId::parse("arctypon:policy/step").unwrap();
        let required = CapabilityMask::EXEC_GRAIN | CapabilityMask::EMIT_MSG;

        let base_script = b"ctx.emit(1, \"arctypon:sim/move_forward\", 0);";
        let override_script = b"ctx.emit(1, \"arctypon:sim/move_backward\", 0);";

        let mut base_buf = [0u8; 256];
        let base_len = build_single_entry_pack(
            policy_id,
            EntryKind::GrainScript,
            required,
            base_script,
            &mut base_buf,
        );

        let mut override_buf = [0u8; 256];
        let override_len = build_single_entry_pack(
            policy_id,
            EntryKind::GrainScript,
            required,
            override_script,
            &mut override_buf,
        );

        let mut host = SimKernelHost::new(SimState::new(4, Seed(42)));

        // 1. Caller lacks EMIT_MSG declared in header.required_caps -> PermissionDenied
        let insufficient_caps = CapabilityMask::READ_DATAPACK | CapabilityMask::EXEC_GRAIN;
        assert_eq!(
            host.mount_datapack(&base_buf[..base_len], insufficient_caps),
            Err(ArctyponError::PermissionDenied)
        );

        // 2. Mount base pack and override pack with full required capabilities
        let full_caps = insufficient_caps | CapabilityMask::EMIT_MSG;
        assert_eq!(host.mount_datapack(&base_buf[..base_len], full_caps), Ok(0));
        assert_eq!(
            host.mount_datapack(&override_buf[..override_len], full_caps),
            Ok(1)
        );

        // 3. Resolve via KernelCapability token -> later pack overrides earlier pack
        let read_cap = Cap::<PermReadDatapack>::try_mint(full_caps).unwrap();
        let (kind, resolved_bytes) = host.read_datapack(read_cap, &policy_id).unwrap();
        assert_eq!(kind, EntryKind::GrainScript);
        assert_eq!(resolved_bytes, override_script);
    }

    #[test]
    fn end_to_end_rhai_vm_drives_sim_deterministically() {
        let script = r#"
            let t = ctx.tick();
            if t == 1 {
                ctx.emit(1, "arctypon:sim/move_forward", 0);
                ctx.emit(0, "arctypon:sim/energy_delta", 2);
                ctx.checkpoint();
            }
        "#;

        let vm = ArctyponVm::new(VmConfig::default());
        let ast = vm.compile_source(script).unwrap();
        let caps = CapabilityMask::EXEC_GRAIN
            | CapabilityMask::READ_TICK
            | CapabilityMask::EMIT_MSG
            | CapabilityMask::SAVE_SNAPSHOT;

        let run_world = || -> (u64, CellId, Fixed, bool) {
            let mut host = SimKernelHost::new(SimState::new(4, Seed(777)));
            host.state.step(&[StepInput::Spawn {
                id: ActorId(1),
                pos: CellId(0),
            }]);

            let intents = vm
                .step_grain(&ast, ActorId(1), host.current_tick(), caps)
                .unwrap();
            let saved = host.apply_vm_intents(&intents);

            let actor_pos = host.state.actors.get(&ActorId(1)).unwrap().pos;
            let cell2_energy = *host.state.cells.get(&CellId(2)).unwrap();
            (host.state.state_hash(), actor_pos, cell2_energy, saved)
        };

        let (hash_a, pos_a, energy_a, saved_a) = run_world();
        let (hash_b, pos_b, energy_b, saved_b) = run_world();

        assert_eq!(pos_a, CellId(1));
        assert_eq!(energy_a, Fixed::from_num(10));
        assert!(saved_a);
        assert_eq!(hash_a, hash_b);
        assert_eq!(pos_a, pos_b);
        assert_eq!(energy_a, energy_b);
        assert_eq!(saved_a, saved_b);
    }
}
