// SPDX-License-Identifier: MIT OR Apache-2.0
//! Bare-metal QEMU kernel integration task for `.apack` datapack mounting,
//! capability enforcement, Rhai Grain bytecode execution, and `arctypon-save`.

use crate::pulse_lance::{DeterministicIpcBus, PulseLanceCoordinator, ScheduledCapsule};
use arctypon_abi::{Cap, CapabilityMask, KernelCapability, PermReadDatapack};
use arctypon_runtime::{ArctyponVm, VmConfig};
use arctypon_save::{decode_snapshot, encode_snapshot_vec};
use arctypon_sim::{SimKernelHost, SimState, StepInput};
use arctypon_types::datapack::{PACK_FORMAT_VERSION, PACK_MAGIC};
use arctypon_types::{ActorId, ArctyponError, CellId, EntryKind, Fixed, ResourceId, Seed, SimTick};
use arctypon_ui_gate::{InputRouter, SurfaceRegistry};
use ostd::prelude::*;

/// 實時多膠囊確定性單步推進管線（供主迴圈與子系統呼叫）：
/// 1. 推進 `arctypulse` 心跳租約檢查與 `InputRouter` 焦點超時回收。
/// 2. 依確定性槽位順序對所有 `Healthy` 膠囊執行 `.rgrn` 步進，並將訊息注入 `DeterministicIpcBus`。
/// 3. 回傳 `(timed_out_capsules, stepped_capsules)`。
pub fn step_scheduled_capsules(
    vm: &ArctyponVm,
    now: SimTick,
    coord: &mut PulseLanceCoordinator,
    capsules: &[ScheduledCapsule<'_>],
    ipc_bus: &mut DeterministicIpcBus,
    surface_registry: &mut SurfaceRegistry,
    input_router: &mut InputRouter,
) -> (usize, usize) {
    let timed_out = coord.advance_tick(now, input_router);
    let stepped =
        coord.step_capsule_with_guard(vm, now, capsules, ipc_bus, surface_registry, input_router);
    (timed_out, stepped)
}

/// Pack a single resource entry into a stack-allocated `.apack` byte buffer.
fn build_single_entry_apack(
    id: ResourceId,
    kind: EntryKind,
    required_caps: CapabilityMask,
    payload: &[u8],
    out_buf: &mut [u8],
) -> usize {
    // 56 (header) + 112 (1 entry) = 168 bytes (8-byte aligned)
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

/// Run the full `.apack` mount + Grain bytecode + Simulation + Snapshot test in the kernel.
pub fn run_vm_and_save_integration_test() {
    let script = r#"
        let t = ctx.tick();
        if t == 1 {
            ctx.emit(1, "arctypon:sim/move_forward", 0);
            ctx.emit(0, "arctypon:sim/energy_delta", 2);
            ctx.checkpoint();
        }
    "#;

    let vm = ArctyponVm::new(VmConfig::default());
    let grain_bytes = vm
        .compile_grain_bytes(script)
        .expect("Failed to transpile script into Grain bytecode");

    let policy_id = ResourceId::parse("arctypon:policy/step").expect("Valid policy ResourceId");
    let required_caps = CapabilityMask::EXEC_GRAIN
        | CapabilityMask::READ_TICK
        | CapabilityMask::EMIT_MSG
        | CapabilityMask::SAVE_SNAPSHOT;

    let mut apack_buf = [0u8; 1024];
    let apack_len = build_single_entry_apack(
        policy_id,
        EntryKind::GrainScript,
        required_caps,
        &grain_bytes,
        &mut apack_buf,
    );
    let apack_slice = &apack_buf[..apack_len];

    let mut host = SimKernelHost::new(SimState::new(4, Seed(2026)));
    host.state.step(&[StepInput::Spawn {
        id: ActorId(1),
        pos: CellId(0),
    }]);

    // 1. Verify capability enforcement: missing EMIT_MSG must be rejected on mount
    let restricted_caps = CapabilityMask::READ_DATAPACK | CapabilityMask::EXEC_GRAIN;
    assert_eq!(
        host.mount_datapack(apack_slice, restricted_caps),
        Err(ArctyponError::PermissionDenied)
    );

    // 2. Mount with full authorized capability mask and read zero-copy bytecode via Cap token
    let full_caps = required_caps | CapabilityMask::READ_DATAPACK;
    let slot = host
        .mount_datapack(apack_slice, full_caps)
        .expect("Authorized datapack mount failed");
    assert_eq!(slot, 0);

    let read_cap =
        Cap::<PermReadDatapack>::try_mint(full_caps).expect("Failed to mint PermReadDatapack");
    let (entry_kind, loaded_bytecode) = host
        .read_datapack(read_cap, &policy_id)
        .expect("Failed to resolve Grain bytecode from mounted datapack");
    assert_eq!(entry_kind, EntryKind::GrainScript);

    // 3. Execute dense binary Grain bytecode directly (no AST required)
    let bytecode_len = loaded_bytecode.len();
    let intents = vm
        .step_grain_bytes(loaded_bytecode, ActorId(1), host.current_tick(), full_caps)
        .expect("Rhai Grain bytecode execution failed in kernel");
    let checkpoint_requested = host.apply_vm_intents(&intents);
    assert!(checkpoint_requested);

    let actor = host
        .state
        .actors
        .get(&ActorId(1))
        .expect("Actor 1 missing after Grain VM step");
    assert_eq!(actor.pos, CellId(1));

    let cell2_energy = host
        .state
        .cells
        .get(&CellId(2))
        .copied()
        .expect("Cell 2 missing");
    assert_eq!(cell2_energy, Fixed::from_num(10));

    // 4. Deterministic snapshot encoding and checksum verification
    let tick = SimTick::new(host.state.tick);
    let snapshot_bytes =
        encode_snapshot_vec(&host.state, tick).expect("Failed to encode snapshot in kernel");
    let (header, restored_state) =
        decode_snapshot::<SimState>(&snapshot_bytes).expect("Failed to decode snapshot in kernel");

    assert_eq!(header.saved_tick, tick);
    assert_eq!(restored_state.state_hash(), host.state.state_hash());

    println!(
        "arctypon: vm_task success! grain_bytes = {}B, state_hash = {:#x}, snapshot = {}B",
        bytecode_len,
        restored_state.state_hash(),
        snapshot_bytes.len()
    );
}

#[cfg(ktest)]
mod tests {
    use super::*;
    #[ktest]
    fn ktest_hybrid_ai_and_grain_script_override() {
        // Script emits an explicit action at tick == 1, but stays silent (only checkpoints) at tick == 2.
        let script = r#"
        let t = ctx.tick();
        if t == 1 {
            ctx.emit(1, "arctypon:sim/move_forward", 0);
            ctx.emit(0, "arctypon:sim/energy_delta", 2);
        } else {
            ctx.checkpoint();
        }
    "#;

        let vm = ArctyponVm::new(VmConfig::default());
        let grain_bytes = vm
            .compile_grain_bytes(script)
            .expect("Failed to compile hybrid Grain bytecode");

        let caps = CapabilityMask::EXEC_GRAIN
            | CapabilityMask::READ_TICK
            | CapabilityMask::EMIT_MSG
            | CapabilityMask::SAVE_SNAPSHOT;

        let mut host = SimKernelHost::new(SimState::new(4, Seed(888)));
        host.state.step(&[StepInput::Spawn {
            id: ActorId(1),
            pos: CellId(0),
        }]);
        // Place high energy at Cell 3 so UtilityBrain prefers Cell 3 when autonomous
        host.set_cell_energy(CellId(3), 80);

        let brain = arctypon_sim::GridHarvesterBrain::default();

        // --- Tick 1: Grain script emits action -> overrides UtilityBrain baseline ---
        let intents_t1 = vm
            .step_grain_bytes(&grain_bytes, ActorId(1), host.current_tick(), caps)
            .expect("Tick 1 Grain execution failed");
        let (score_t1, cp_t1) = host.step_hybrid_actor(ActorId(1), &brain, &intents_t1);
        assert!(score_t1.is_some());
        assert!(!cp_t1);
        // Actor moved forward to Cell 1, and Cell 2 received +10 from script override (Cell 3 untouched at 80)
        assert_eq!(
            host.state.actors.get(&ActorId(1)).expect("actor").pos,
            CellId(1)
        );
        assert_eq!(
            *host.state.cells.get(&CellId(2)).expect("cell 2"),
            Fixed::from_num(10)
        );
        assert_eq!(
            *host.state.cells.get(&CellId(3)).expect("cell 3"),
            Fixed::from_num(80)
        );

        // --- Tick 2: Grain script emits NO action -> UtilityBrain takes over autonomously ---
        let intents_t2 = vm
            .step_grain_bytes(&grain_bytes, ActorId(1), host.current_tick(), caps)
            .expect("Tick 2 Grain execution failed");
        let (score_t2, cp_t2) = host.step_hybrid_actor(ActorId(1), &brain, &intents_t2);
        assert!(score_t2.is_some());
        assert!(cp_t2);
        // UtilityBrain automatically selected highest-utility Cell 3 and harvested +10 (80 -> 90)
        assert_eq!(
            *host.state.cells.get(&CellId(3)).expect("cell 3"),
            Fixed::from_num(90)
        );

        println!(
            "arctypon: hybrid AI + Grain override success! tick={}, final_hash={:#x}",
            host.state.tick,
            host.state.state_hash()
        );
    }

    #[ktest]
    fn ktest_hot_reload_ai_formula_from_apack() {
        let formula_id =
            ResourceId::parse("arctypon:ai/harvester_formula").expect("valid formula ResourceId");
        // Custom formula prioritizing distant high-energy cells (+ distance * 100)
        let formula_expr = b"distance > 8 ? 0 : energy * 5 + distance * 100";

        let required_caps = CapabilityMask::READ_DATAPACK | CapabilityMask::READ_WORLD;
        let mut apack_buf = [0u8; 512];
        let apack_len = build_single_entry_apack(
            formula_id,
            EntryKind::UtilityTable,
            required_caps,
            formula_expr,
            &mut apack_buf,
        );

        let mut host = SimKernelHost::new(SimState::new(4, Seed(999)));
        host.state.step(&[StepInput::Spawn {
            id: ActorId(1),
            pos: CellId(0),
        }]);
        // Cell 1 (distance 1): energy 60 -> 60*5 + 1*100 = 400
        // Cell 3 (distance 3): energy 60 -> 60*5 + 3*100 = 600 (WINNER under hot-reloaded formula)
        host.set_cell_energy(CellId(1), 60);
        host.set_cell_energy(CellId(3), 60);

        host.mount_datapack(&apack_buf[..apack_len], required_caps)
            .expect("Failed to mount AI formula .apack");
        let read_cap =
            Cap::<PermReadDatapack>::try_mint(required_caps).expect("Failed to mint read cap");

        let hot_brain = arctypon_sim::GridHarvesterBrain::from_datapack(&host, read_cap)
            .expect("Failed to compile hot-reloaded utility formula");

        let (score, _) = host.step_hybrid_actor(ActorId(1), &hot_brain, &[]);
        assert_eq!(score.map(|s| s.as_u16()), Some(600));
        assert_eq!(
            *host.state.cells.get(&CellId(3)).expect("cell 3"),
            Fixed::from_num(70)
        );

        println!(
            "arctypon: hot-reloaded AI formula from .apack ok! score=600, cell3=70, hash={:#x}",
            host.state.state_hash()
        );
    }

    #[ktest]
    fn ktest_sans_io_telemetry_hot_push_apack() {
        use arctypon_abi::{
            HostCommand, KernelTelemetry, decode_kernel_telemetry, encode_host_command,
        };

        let formula_id =
            ResourceId::parse("arctypon:ai/harvester_formula").expect("valid formula ResourceId");
        let formula_expr = b"distance > 8 ? 0 : energy * 5 + distance * 100";
        let session_caps = CapabilityMask::READ_DATAPACK | CapabilityMask::READ_WORLD;

        let mut apack_buf = [0u8; 512];
        let apack_len = build_single_entry_apack(
            formula_id,
            EntryKind::UtilityTable,
            session_caps,
            formula_expr,
            &mut apack_buf,
        );

        // 1. Host encodes a structured PushDatapack binary frame
        let mut tx_frame_buf = [0u8; 768];
        let push_cmd = HostCommand::PushDatapack {
            session_caps,
            pack_bytes: &apack_buf[..apack_len],
        };
        let encoded_push =
            encode_host_command(&push_cmd, &mut tx_frame_buf).expect("encode PushDatapack frame");

        // 2. Kernel receives frame via Sans-IO endpoint and mounts .apack zero-copy
        let mut host = SimKernelHost::new(SimState::new(4, Seed(2027)));
        host.state.step(&[StepInput::Spawn {
            id: ActorId(1),
            pos: CellId(0),
        }]);
        host.set_cell_energy(CellId(1), 60);
        host.set_cell_energy(CellId(3), 60);

        let mut rx_frame_buf = [0u8; 128];
        let resp_bytes = host
            .handle_telemetry_frame(encoded_push, &mut rx_frame_buf)
            .expect("handle PushDatapack frame");
        let resp = decode_kernel_telemetry(resp_bytes).expect("decode DatapackMounted telemetry");
        assert_eq!(
            resp,
            KernelTelemetry::DatapackMounted {
                slot: 0,
                total_packs: 1,
                state_hash: host.state.state_hash(),
            }
        );

        // 3. Hot-reload AI brain from the newly pushed datapack and step
        let read_cap =
            Cap::<PermReadDatapack>::try_mint(session_caps).expect("mint PermReadDatapack");
        let brain = arctypon_sim::GridHarvesterBrain::from_datapack(&host, read_cap)
            .expect("load hot-pushed formula");
        let _ = host.step_hybrid_actor(ActorId(1), &brain, &[]);

        // 4. Query remote telemetry via QueryTelemetry frame
        let mut query_buf = [0u8; 32];
        let encoded_query = encode_host_command(&HostCommand::QueryTelemetry, &mut query_buf)
            .expect("encode QueryTelemetry");
        let status_bytes = host
            .handle_telemetry_frame(encoded_query, &mut rx_frame_buf)
            .expect("handle QueryTelemetry");
        let status = decode_kernel_telemetry(status_bytes).expect("decode StateReport");

        assert_eq!(
            status,
            KernelTelemetry::StateReport {
                tick: SimTick::new(2),
                state_hash: host.state.state_hash(),
                mounted_packs: 1,
                actor_count: 1,
            }
        );

        println!(
            "arctypon: Sans-IO telemetry hot-push ok! frame_in={}B, tick=2, hash={:#x}",
            encoded_push.len(),
            host.state.state_hash()
        );
    }

    #[ktest]
    fn ktest_mount_offline_xtask_apack() {
        // Directly embed the binary .apack produced offline by `cargo xtask pack`
        static OFFLINE_APACK: &[u8] = include_bytes!("../../target/arctypon_base.apack");

        let session_caps = CapabilityMask::READ_DATAPACK
            | CapabilityMask::EXEC_GRAIN
            | CapabilityMask::READ_TICK
            | CapabilityMask::EMIT_MSG
            | CapabilityMask::READ_WORLD;

        let mut host = SimKernelHost::new(SimState::new(4, Seed(4040)));
        host.state.step(&[StepInput::Spawn {
            id: ActorId(1),
            pos: CellId(0),
        }]);
        host.set_cell_energy(CellId(1), 60);
        host.set_cell_energy(CellId(3), 60);

        // 1. Mount the offline-compiled .apack zero-copy
        let slot = host
            .mount_datapack(OFFLINE_APACK, session_caps)
            .expect("Failed to mount offline xtask .apack");
        assert_eq!(slot, 0);

        let read_cap =
            Cap::<PermReadDatapack>::try_mint(session_caps).expect("Failed to mint read cap");

        // 2. Load hot-reloaded AI formula from the same .apack
        let brain = arctypon_sim::GridHarvesterBrain::from_datapack(&host, read_cap)
            .expect("Failed to load harvester_formula from offline .apack");

        // 3. Load precompiled Grain bytecode from the same .apack
        let policy_id = ResourceId::parse("arctypon:policy/step").expect("valid policy ResourceId");

        let vm = ArctyponVm::new(VmConfig::default());
        // Tick 1: step.rhai emits move_forward (overrides AI baseline)
        // Tick 1: step.rhai emits move_forward (overrides AI baseline)
        let intents_t1 = {
            let (kind, grain_bytes) = host
                .read_datapack(read_cap, &policy_id)
                .expect("Failed to read policy/step from offline .apack");
            assert_eq!(kind, EntryKind::GrainScript);
            vm.step_grain_bytes(grain_bytes, ActorId(1), host.current_tick(), session_caps)
                .expect("Tick 1 offline Grain execution failed")
        };
        let _ = host.step_hybrid_actor(ActorId(1), &brain, &intents_t1);
        assert_eq!(
            host.state.actors.get(&ActorId(1)).expect("actor").pos,
            CellId(1)
        );

        // Tick 2: step.rhai stays silent -> offline UtilityTable formula selects Cell 3 (60 -> 70)
        let intents_t2 = {
            let (_, grain_bytes) = host
                .read_datapack(read_cap, &policy_id)
                .expect("Failed to re-read policy/step from offline .apack");
            vm.step_grain_bytes(grain_bytes, ActorId(1), host.current_tick(), session_caps)
                .expect("Tick 2 offline Grain execution failed")
        };
        let _ = host.step_hybrid_actor(ActorId(1), &brain, &intents_t2);

        println!(
            "arctypon: offline xtask .apack verified in QEMU! size={}B, final_hash={:#x}",
            OFFLINE_APACK.len(),
            host.state.state_hash()
        );
    }

    #[ktest]
    fn ktest_xtask_pushed_telemetry_frame_in_qemu() {
        use arctypon_abi::{
            HostCommand, KernelTelemetry, decode_kernel_telemetry, encode_host_command,
        };

        // Embed the exact binary frame generated offline by `cargo xtask push`
        static PUSH_FRAME: &[u8] = include_bytes!("../../target/push_base.frame");

        let mut host = SimKernelHost::new(SimState::new(4, Seed(5150)));
        host.state.step(&[StepInput::Spawn {
            id: ActorId(1),
            pos: CellId(0),
        }]);
        host.set_cell_energy(CellId(1), 60);
        host.set_cell_energy(CellId(3), 60);

        // 1. Feed the real xtask-generated PushDatapack frame directly into the kernel telemetry endpoint
        let mut tx_buf = [0u8; 128];
        let mount_resp_bytes = host
            .handle_telemetry_frame(PUSH_FRAME, &mut tx_buf)
            .expect("Failed to process xtask push frame in kernel");
        let mount_resp = decode_kernel_telemetry(mount_resp_bytes)
            .expect("Failed to decode DatapackMounted frame");

        assert_eq!(
            mount_resp,
            KernelTelemetry::DatapackMounted {
                slot: 0,
                total_packs: 1,
                state_hash: host.state.state_hash(),
            }
        );

        // 2. Mint read capability matching the pushed pack's required_caps (0x1f) and run hybrid loop
        let session_caps = CapabilityMask::READ_DATAPACK
            | CapabilityMask::EXEC_GRAIN
            | CapabilityMask::READ_TICK
            | CapabilityMask::EMIT_MSG
            | CapabilityMask::READ_WORLD;
        let read_cap = Cap::<PermReadDatapack>::try_mint(session_caps)
            .expect("Failed to mint PermReadDatapack");

        let brain = arctypon_sim::GridHarvesterBrain::from_datapack(&host, read_cap)
            .expect("Failed to load hot-pushed AI formula");
        let policy_id = ResourceId::parse("arctypon:policy/step").expect("valid policy ResourceId");
        let vm = ArctyponVm::new(VmConfig::default());

        // Tick 1: Grain script from pushed frame overrides AI baseline (moves actor to Cell 1)
        let intents_t1 = {
            let (kind, grain_bytes) = host
                .read_datapack(read_cap, &policy_id)
                .expect("Failed to read pushed GrainScript");
            assert_eq!(kind, EntryKind::GrainScript);
            vm.step_grain_bytes(grain_bytes, ActorId(1), host.current_tick(), session_caps)
                .expect("Tick 1 pushed Grain execution failed")
        };
        let _ = host.step_hybrid_actor(ActorId(1), &brain, &intents_t1);
        assert_eq!(
            host.state.actors.get(&ActorId(1)).expect("actor").pos,
            CellId(1)
        );

        // Tick 2: Grain script silent -> hot-pushed AI formula selects Cell 3 (60 -> 70)
        let intents_t2 = {
            let (_, grain_bytes) = host
                .read_datapack(read_cap, &policy_id)
                .expect("Failed to re-read pushed GrainScript");
            vm.step_grain_bytes(grain_bytes, ActorId(1), host.current_tick(), session_caps)
                .expect("Tick 2 pushed Grain execution failed")
        };
        let _ = host.step_hybrid_actor(ActorId(1), &brain, &intents_t2);
        assert_eq!(
            *host.state.cells.get(&CellId(3)).expect("cell 3"),
            Fixed::from_num(70)
        );

        // 3. Query remote telemetry frame to verify final kernel state
        let mut query_buf = [0u8; 32];
        let query_frame = encode_host_command(&HostCommand::QueryTelemetry, &mut query_buf)
            .expect("Failed to encode QueryTelemetry");
        let report_bytes = host
            .handle_telemetry_frame(query_frame, &mut tx_buf)
            .expect("Failed to handle QueryTelemetry");
        let report = decode_kernel_telemetry(report_bytes).expect("Failed to decode StateReport");

        assert_eq!(
            report,
            KernelTelemetry::StateReport {
                tick: SimTick::new(3),
                state_hash: host.state.state_hash(),
                mounted_packs: 1,
                actor_count: 1,
            }
        );

        println!(
            "arctypon: xtask push_base.frame verified in QEMU! frame_size={}B, tick=3, final_hash={:#x}",
            PUSH_FRAME.len(),
            host.state.state_hash()
        );
    }
}
