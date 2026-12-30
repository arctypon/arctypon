// SPDX-License-Identifier: MIT OR Apache-2.0
//! Zero-heap hierarchical diagnostic shell and dual-mode UART multiplexer (`UartMux`).
//!
//! Automatically demultiplexes a single serial byte stream between:
//! 1. Binary `Sans-IO` telemetry frames starting with `FRAME_MAGIC` (`[0xAE, 0x01]`).
//! 2. Interactive human ASCII diagnostic commands (`help`, `system/status`, `sim/step`, `pulse/*`).

use crate::pulse_lance::{DeterministicIpcBus, FaultReason, PulseLanceCoordinator};
use alloc::string::ToString;
use arctyperaft::ArctyperaftDesktop;
use arctypon_abi::CapabilityMask;
use arctypon_abi::telemetry::FRAME_MAGIC;
use arctypon_app::{RhaiAppCapsule, RhaiAppManifest};
use arctypon_runtime::{ArctyponVm, VmConfig};
use arctypon_save::{encode_snapshot_to_slice, inspect_snapshot};
use arctypon_sim::{SimKernelHost, SimState, StepInput};
use arctypon_types::ResourceId;
use arctypon_types::{ActorId, CellId, Seed, SimTick};
use arctypon_ui_gate::{InputRouter, SurfaceRegistry};

const SHELL_CAPSULE_RGRN: &[u8] = include_bytes!("../../target/step_capsule.rgrn");
const SHELL_CAPSULE_ACAPS: &[u8] = include_bytes!("../../target/step_capsule.acaps");

use core::fmt::{self, Write};
use ostd::arch::device::io_port::{ReadOnlyAccess, ReadWriteAccess};
use ostd::io::IoPort;
use ostd::power::{ExitCode, poweroff};

/// Maximum byte length of a single diagnostic command line (zero-heap fixed buffer).
pub const MAX_CMD_LINE_LEN: usize = 64;

/// Maximum byte length of a single incoming binary telemetry frame (zero-heap).
pub const MAX_RX_FRAME_LEN: usize = 1024;

/// Fixed scratch buffer size for zero-allocation snapshot export (`save/dump`).
const SNAPSHOT_SCRATCH_BYTES: usize = 256;

/// Character and raw byte output abstraction decoupling protocol logic from UART hardware.
pub trait DiagIo {
    /// Write a UTF-8 string slice to the diagnostic output sink.
    fn write_str(&mut self, s: &str);

    /// Write raw binary bytes (used for framed telemetry responses) to the output sink.
    fn write_bytes(&mut self, bytes: &[u8]) {
        if let Ok(s) = core::str::from_utf8(bytes) {
            self.write_str(s);
        }
    }
}

/// OSTD early serial console sink (`COM1` / QEMU `-nographic`).
pub struct OstdSerialSink;

impl DiagIo for OstdSerialSink {
    fn write_str(&mut self, s: &str) {
        ostd::console::early_print(format_args!("{s}"));
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        if let Ok(s) = core::str::from_utf8(bytes) {
            ostd::console::early_print(format_args!("{s}"));
        } else {
            for &b in bytes {
                let ch = [b];
                if let Ok(part) = core::str::from_utf8(&ch) {
                    ostd::console::early_print(format_args!("{part}"));
                }
            }
        }
    }
}

/// Static metadata describing a hierarchical shell command.
struct CommandSpec {
    path: &'static str,
    prefix_match: bool,
    summary: &'static str,
    required_cap: CapabilityMask,
}

/// Compile-time hierarchical command table (`system/`, `sim/`, `pulse/`, `save/`).
const COMMAND_TABLE: &[CommandSpec] = &[
    CommandSpec {
        path: "help",
        prefix_match: false,
        summary: "List all hierarchical kernel diagnostic commands",
        required_cap: CapabilityMask::empty(),
    },
    CommandSpec {
        path: "system/status",
        prefix_match: false,
        summary: "Show current tick, mounted datapacks, actor count, and state_hash",
        required_cap: CapabilityMask::READ_WORLD,
    },
    CommandSpec {
        path: "sim/step",
        prefix_match: false,
        summary: "Advance deterministic simulation & arctypulse watchdog by 1 tick",
        required_cap: CapabilityMask::READ_WORLD,
    },
    CommandSpec {
        path: "sim/hash",
        prefix_match: false,
        summary: "Print deterministic 64-bit FNV-1a state_hash",
        required_cap: CapabilityMask::READ_WORLD,
    },
    CommandSpec {
        path: "pulse/status",
        prefix_match: false,
        summary: "Show active/quarantined capsules, total_trips, and IPC bus queue depth",
        required_cap: CapabilityMask::READ_TICK,
    },
    CommandSpec {
        path: "pulse/hb ",
        prefix_match: true,
        summary: "pulse/hb <actor_id> - Renew deterministic arctypulse lease for actor",
        required_cap: CapabilityMask::READ_TICK,
    },
    CommandSpec {
        path: "pulse/trip ",
        prefix_match: true,
        summary: "pulse/trip <actor_id> - Trip arctyplance breaker and revoke UI/focus",
        required_cap: CapabilityMask::READ_TICK,
    },
    CommandSpec {
        path: "save/dump",
        prefix_match: false,
        summary: "Encode zero-heap ARCTSAVE snapshot and verify checksum",
        required_cap: CapabilityMask::SAVE_SNAPSHOT,
    },
    CommandSpec {
        path: "ui/frame",
        prefix_match: false,
        summary: "Composite 2.5D desktop viewport from SimState and print frame_hash",
        required_cap: CapabilityMask::READ_WORLD,
    },
    CommandSpec {
        path: "ui/quarantine ",
        prefix_match: true,
        summary: "ui/quarantine <capsule_id> - Revoke window surfaces, focus, and capsule",
        required_cap: CapabilityMask::READ_TICK,
    },
    CommandSpec {
        path: "quit",
        prefix_match: false,
        summary: "Power off QEMU cleanly via OSTD poweroff",
        required_cap: CapabilityMask::empty(),
    },
];

/// Zero-heap hierarchical UART command-line processor with integrated `PulseLanceCoordinator`.
pub struct DiagShell {
    line_buf: [u8; MAX_CMD_LINE_LEN],
    cursor: usize,
    session_caps: CapabilityMask,
    /// `arctypulse` / `arctyplance` 看門狗與熔斷協調器
    pub pulse_coord: PulseLanceCoordinator,
    /// 零堆積跨膠囊 IPC 總線
    pub ipc_bus: DeterministicIpcBus,
    /// 可信視窗表面註冊表
    pub surface_registry: SurfaceRegistry,
    /// 單一確定性輸入路由器
    pub input_router: InputRouter,
    /// 2.5D/3D 隔離桌面合成器（可選掛載）
    pub desktop: Option<ArctyperaftDesktop>,
}

impl DiagShell {
    /// Create a new diagnostic shell bound to the given session capability mask.
    pub const fn new(session_caps: CapabilityMask) -> Self {
        Self {
            line_buf: [0u8; MAX_CMD_LINE_LEN],
            cursor: 0,
            session_caps,
            pulse_coord: PulseLanceCoordinator::new(),
            ipc_bus: DeterministicIpcBus::new(),
            surface_registry: SurfaceRegistry::new(),
            input_router: InputRouter::new(),
            desktop: None,
        }
    }

    /// Return `true` if the shell currently has no partial ASCII command buffered.
    #[inline]
    pub const fn is_line_empty(&self) -> bool {
        self.cursor == 0
    }

    /// Print the interactive shell prompt to `io`.
    pub fn print_prompt(&self, io: &mut impl DiagIo) {
        io.write_str("arctypon> ");
    }

    /// Feed a single ASCII input byte into the interactive command buffer.
    pub fn feed_byte(&mut self, byte: u8, host: &mut SimKernelHost<'_>, io: &mut impl DiagIo) {
        match byte {
            b'\r' | b'\n' => {
                io.write_str("\n");
                if self.cursor > 0 {
                    let len = self.cursor;
                    self.cursor = 0;
                    self.dispatch_line(len, host, io);
                }
                self.print_prompt(io);
            }
            0x08 | 0x7f => {
                if self.cursor > 0 {
                    self.cursor -= 1;
                    io.write_str("\x08 \x08");
                }
            }
            b' '..=b'~' => {
                if self.cursor < MAX_CMD_LINE_LEN {
                    self.line_buf[self.cursor] = byte;
                    self.cursor += 1;
                    let ch = [byte];
                    if let Ok(s) = core::str::from_utf8(&ch) {
                        io.write_str(s);
                    }
                }
            }
            _ => {}
        }
    }

    /// Feed an entire byte slice into the interactive command shell.
    pub fn feed_bytes(&mut self, bytes: &[u8], host: &mut SimKernelHost<'_>, io: &mut impl DiagIo) {
        for &b in bytes {
            self.feed_byte(b, host, io);
        }
    }

    fn dispatch_line(&mut self, len: usize, host: &mut SimKernelHost<'_>, io: &mut impl DiagIo) {
        let raw_line = match core::str::from_utf8(&self.line_buf[..len]) {
            Ok(s) => s.trim(),
            Err(_) => {
                io.write_str("ERR: invalid UTF-8 input\n");
                return;
            }
        };

        if raw_line.is_empty() {
            return;
        }

        let mut matched_spec: Option<&CommandSpec> = None;
        for spec in COMMAND_TABLE {
            let is_match = if spec.prefix_match {
                raw_line.starts_with(spec.path)
            } else {
                spec.path == raw_line
            };
            if is_match {
                matched_spec = Some(spec);
                break;
            }
        }

        let Some(spec) = matched_spec else {
            io.write_str("ERR: unknown command (type 'help')\n");
            return;
        };

        if !self.session_caps.contains(spec.required_cap) {
            io.write_str("ERR: permission denied for command\n");
            return;
        }

        if raw_line == "help" {
            for entry in COMMAND_TABLE {
                io.write_str("  ");
                io.write_str(entry.path);
                io.write_str(" - ");
                io.write_str(entry.summary);
                io.write_str("\n");
            }
        } else if raw_line == "system/status" {
            let mut fmt_buf = StackFmtBuf::new();
            let _ = writeln!(
                fmt_buf,
                "tick={} actors={} datapacks={} state_hash={:#018x}",
                host.state.tick,
                host.state.actors.len(),
                host.datapacks.len(),
                host.state.state_hash()
            );
            io.write_str(fmt_buf.as_str());
        } else if raw_line == "sim/step" {
            host.state.step(&[]);
            let now = SimTick::new(host.state.tick);
            let shell_vm = arctypon_runtime::ArctyponVm::new(arctypon_runtime::VmConfig::default());
            let (tripped, _stepped) = crate::vm_task::step_scheduled_capsules(
                &shell_vm,
                now,
                &mut self.pulse_coord,
                &[],
                &mut self.ipc_bus,
                &mut self.surface_registry,
                &mut self.input_router,
            );
            let mut fmt_buf = StackFmtBuf::new();
            let _ = writeln!(
                fmt_buf,
                "stepped -> tick={} tripped={} state_hash={:#018x}",
                host.state.tick,
                tripped,
                host.state.state_hash()
            );
            io.write_str(fmt_buf.as_str());
        } else if raw_line == "sim/hash" {
            let mut fmt_buf = StackFmtBuf::new();
            let _ = writeln!(fmt_buf, "state_hash={:#018x}", host.state.state_hash());
            io.write_str(fmt_buf.as_str());
        } else if raw_line == "pulse/status" {
            let (healthy, quarantined) = self.pulse_coord.capsule_counts();
            let mut fmt_buf = StackFmtBuf::new();
            let _ = writeln!(
                fmt_buf,
                "healthy={} quarantined={} total_trips={} bus_depth={}",
                healthy,
                quarantined,
                self.pulse_coord.total_trips(),
                self.ipc_bus.len()
            );
            io.write_str(fmt_buf.as_str());
        } else if let Some(arg_str) = raw_line.strip_prefix("pulse/hb ") {
            let Some(actor_u32) = parse_ascii_u32(arg_str.trim()) else {
                io.write_str("ERR: invalid actor_id for pulse/hb\n");
                return;
            };
            let actor = ActorId(u64::from(actor_u32));
            let now = SimTick::new(host.state.tick);
            if self.pulse_coord.record_heartbeat(actor, now) {
                let mut fmt_buf = StackFmtBuf::new();
                let _ = writeln!(
                    fmt_buf,
                    "pulse/hb ok: actor={} tick={}",
                    actor_u32,
                    now.as_u64()
                );
                io.write_str(fmt_buf.as_str());
            } else {
                io.write_str("ERR: actor unknown or already quarantined\n");
            }
        } else if let Some(arg_str) = raw_line.strip_prefix("pulse/trip ") {
            let Some(actor_u32) = parse_ascii_u32(arg_str.trim()) else {
                io.write_str("ERR: invalid actor_id for pulse/trip\n");
                return;
            };
            let actor = ActorId(u64::from(actor_u32));
            if self
                .pulse_coord
                .trip_lance(actor, FaultReason::GrainTrapOrPageFault)
            {
                let _ = self.pulse_coord.enforce_quarantine_revocation(
                    actor,
                    &mut self.surface_registry,
                    &mut self.input_router,
                    None,
                );
                let mut fmt_buf = StackFmtBuf::new();
                let _ = writeln!(
                    fmt_buf,
                    "pulse/trip quarantined: actor={} total_trips={}",
                    actor_u32,
                    self.pulse_coord.total_trips()
                );
                io.write_str(fmt_buf.as_str());
            } else {
                io.write_str("ERR: actor not registered\n");
            }
        } else if raw_line == "save/dump" {
            let tick = SimTick::new(host.state.tick);
            let mut scratch = [0u8; SNAPSHOT_SCRATCH_BYTES];
            match encode_snapshot_to_slice(&host.state, tick, &mut scratch) {
                Ok(written) => match inspect_snapshot(&scratch[..written]) {
                    Ok((header, _payload)) => {
                        let mut fmt_buf = StackFmtBuf::new();
                        let _ = writeln!(
                            fmt_buf,
                            "snapshot ok: bytes={} tick={} fnv1a={:#018x}",
                            written,
                            header.saved_tick.as_u64(),
                            header.payload_fnv1a
                        );
                        io.write_str(fmt_buf.as_str());
                    }
                    Err(_) => io.write_str("ERR: snapshot verification failed\n"),
                },
                Err(_) => io.write_str("ERR: snapshot buffer overflow\n"),
            }
        } else if raw_line == "ui/frame" {
            let Some(ref mut desktop) = self.desktop else {
                io.write_str("ERR: desktop compositor not attached\n");
                return;
            };
            let vm = ArctyponVm::new(VmConfig::default());
            let tick = SimTick::new(host.state.tick);
            match desktop.step_and_composite(&vm, tick, &host.state) {
                Ok(intents) => {
                    let mut fmt_buf = StackFmtBuf::new();
                    let _ = writeln!(
                        fmt_buf,
                        "ui/frame ok: frames={} frame_hash={:#018x} intents={}",
                        desktop.rendered_frames(),
                        desktop.frame_fnv1a(),
                        intents.len()
                    );
                    io.write_str(fmt_buf.as_str());
                }
                Err(_) => io.write_str("ERR: compositor step failed\n"),
            }
        } else if let Some(arg_str) = raw_line.strip_prefix("ui/quarantine ") {
            let Some(cap_id) = parse_ascii_u32(arg_str.trim()) else {
                io.write_str("ERR: invalid capsule_id for ui/quarantine\n");
                return;
            };
            let mut revoked = self.surface_registry.revoke_capsule_surfaces(cap_id);
            self.input_router.revoke_capsule_focus(cap_id);
            if let Some(ref mut desktop) = self.desktop {
                revoked = revoked.saturating_add(desktop.quarantine_window(cap_id));
            }
            let mut fmt_buf = StackFmtBuf::new();
            let _ = writeln!(
                fmt_buf,
                "ui/quarantine ok: capsule={} revoked={}",
                cap_id, revoked
            );
            io.write_str(fmt_buf.as_str());
        } else if raw_line == "quit" {
            io.write_str("Powering off Arctypon kernel...\n");
            poweroff(ExitCode::Success);
        } else {
            io.write_str("ERR: command not implemented\n");
        }
    }
    /// 掛載預封裝的 `ArctyperaftDesktop` 2.5D 合成器實例至診斷殼層。
    pub fn attach_default_desktop(&mut self) -> Result<(), &'static str> {
        let caps = CapabilityMask::EXEC_GRAIN
            | CapabilityMask::READ_TICK
            | CapabilityMask::EMIT_MSG
            | CapabilityMask::READ_WORLD;
        let ceiling = caps | CapabilityMask::SAVE_SNAPSHOT | CapabilityMask::EMIT_LOG;

        let shell_id = ResourceId::parse("arctypon:shell_ui").map_err(|_| "invalid shell id")?;
        let view_id = ResourceId::parse("arctypon:raft_view").map_err(|_| "invalid view id")?;

        let shell = RhaiAppCapsule::from_sealed_capsule(
            RhaiAppManifest {
                app_id: shell_id,
                actor_id: ActorId(1),
                name: "shell-ui".to_string(),
                policy_epoch: 1,
                declared_caps: caps,
            },
            SHELL_CAPSULE_ACAPS,
            SHELL_CAPSULE_RGRN.to_vec(),
            ceiling,
            1,
        )
        .map_err(|_| "shell capsule admission failed")?;

        let view3d = RhaiAppCapsule::from_sealed_capsule(
            RhaiAppManifest {
                app_id: view_id,
                actor_id: ActorId(20),
                name: "raft-view".to_string(),
                policy_epoch: 1,
                declared_caps: caps,
            },
            SHELL_CAPSULE_ACAPS,
            SHELL_CAPSULE_RGRN.to_vec(),
            ceiling,
            1,
        )
        .map_err(|_| "view capsule admission failed")?;

        let mut desktop =
            ArctyperaftDesktop::new(shell, 64, 32).map_err(|_| "desktop init failed")?;
        desktop
            .mount_window(20, 10, view3d, SimTick::new(1))
            .map_err(|_| "mount window failed")?;
        self.desktop = Some(desktop);
        Ok(())
    }
}
/// Active state of the dual-mode UART multiplexer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MuxState {
    /// Waiting for first byte (0xAE triggers binary telemetry; ASCII routes to DiagShell).
    Idle,
    /// Accumulating a binary HostCommand telemetry frame starting with FRAME_MAGIC.
    BinaryFrame,
}
/// Zero-heap dual-mode UART demultiplexer routing binary telemetry frames ([0xAE, 0x01])
/// and interactive ASCII shell commands over a single serial port.
pub struct UartMux {
    shell: DiagShell,
    state: MuxState,
    rx_buf: [u8; MAX_RX_FRAME_LEN],
    rx_len: usize,
    expected_frame_len: Option<usize>,
    next_slot: usize,
}
impl UartMux {
    /// Create a new dual-mode UART multiplexer with the given interactive session capabilities.
    pub const fn new(session_caps: CapabilityMask) -> Self {
        Self {
            shell: DiagShell::new(session_caps),
            state: MuxState::Idle,
            rx_buf: [0u8; MAX_RX_FRAME_LEN],
            rx_len: 0,
            expected_frame_len: None,
            next_slot: 0,
        }
    }
    /// Feed a single incoming UART byte into the multiplexer.
    pub fn feed_byte<'a, F>(
        &mut self,
        byte: u8,
        host: &mut SimKernelHost<'a>,
        io: &mut impl DiagIo,
        mut commit_slot: F,
    ) where
        F: FnMut(usize, &[u8]) -> Option<&'a [u8]>,
    {
        match self.state {
            MuxState::Idle => {
                if byte == FRAME_MAGIC[0] && self.shell.is_line_empty() {
                    self.state = MuxState::BinaryFrame;
                    self.rx_buf[0] = byte;
                    self.rx_len = 1;
                    self.expected_frame_len = None;
                } else {
                    self.shell.feed_byte(byte, host, io);
                }
            }
            MuxState::BinaryFrame => {
                if self.rx_len == 1 && byte != FRAME_MAGIC[1] {
                    self.reset_binary_state();
                    return;
                }
                if self.rx_len >= MAX_RX_FRAME_LEN {
                    self.reset_binary_state();
                    return;
                }
                self.rx_buf[self.rx_len] = byte;
                self.rx_len += 1;
                if self.expected_frame_len.is_none()
                    && let Some(total) = try_parse_frame_total_len(&self.rx_buf[..self.rx_len])
                {
                    if total > MAX_RX_FRAME_LEN {
                        self.reset_binary_state();
                        return;
                    }
                    self.expected_frame_len = Some(total);
                }
                if let Some(expected) = self.expected_frame_len
                    && self.rx_len >= expected
                {
                    if let Some(persistent_slice) =
                        commit_slot(self.next_slot, &self.rx_buf[..expected])
                    {
                        let mut tx_buf = [0u8; 128];
                        if let Ok(resp) = host.handle_telemetry_frame(persistent_slice, &mut tx_buf)
                        {
                            io.write_bytes(resp);
                        }
                        self.next_slot += 1;
                    }
                    self.reset_binary_state();
                }
            }
        }
    }
    /// Feed an entire byte slice into the dual-mode UART multiplexer.
    pub fn feed_bytes<'a, F>(
        &mut self,
        bytes: &[u8],
        host: &mut SimKernelHost<'a>,
        io: &mut impl DiagIo,
        mut commit_slot: F,
    ) where
        F: FnMut(usize, &[u8]) -> Option<&'a [u8]>,
    {
        for &b in bytes {
            self.feed_byte(b, host, io, &mut commit_slot);
        }
    }
    const fn reset_binary_state(&mut self) {
        self.state = MuxState::Idle;
        self.rx_len = 0;
        self.expected_frame_len = None;
    }
}
/// 雙向序列埠輸出：同時將回應寫入 COM1（系統日誌）與 COM2（TCP 127.0.0.1:4444 客戶端）。
struct DualUartSink<'a> {
    com2_data: &'a IoPort<u8, ReadWriteAccess>,
    com2_lsr: &'a IoPort<u8, ReadOnlyAccess>,
}
impl DiagIo for DualUartSink<'_> {
    fn write_str(&mut self, s: &str) {
        ostd::console::early_print(format_args!("{s}"));
        self.write_bytes(s.as_bytes());
    }
    fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            while (self.com2_lsr.read() & 0x20) == 0 {
                core::hint::spin_loop();
            }
            self.com2_data.write(b);
        }
    }
}
/// Start the interactive dual-mode UART diagnostic & telemetry loop in kernel_main().
pub fn run_interactive_uart_loop(mut hud: Option<crate::hud_task::KernelHud>) -> ! {
    let mut host = SimKernelHost::new(SimState::new(4, Seed(4040)));
    host.state.step(&[StepInput::Spawn {
        id: ActorId(1),
        pos: CellId(0),
    }]);
    host.set_cell_energy(CellId(1), 60);
    host.set_cell_energy(CellId(3), 60);
    if let Some(ref mut gop_hud) = hud {
        let snap = crate::hud_task::snapshot_from_host(&host);
        gop_hud.update(&snap);
    }
    let session_caps = CapabilityMask::READ_DATAPACK
        | CapabilityMask::EXEC_GRAIN
        | CapabilityMask::READ_TICK
        | CapabilityMask::EMIT_MSG
        | CapabilityMask::READ_WORLD
        | CapabilityMask::SAVE_SNAPSHOT;
    let mut mux = UartMux::new(session_caps);
    let _ = mux.shell.attach_default_desktop();

    let _ =
        mux.shell
            .pulse_coord
            .register_capsule(ActorId(1), 1, SimTick::new(host.state.tick), 100);
    let mut boot_serial = OstdSerialSink;
    let Ok(com2_data) = IoPort::<u8, ReadWriteAccess>::acquire(0x2F8) else {
        boot_serial.write_str("WARN: COM2 data port (0x2F8) unavailable; halting.\n");
        loop {
            core::hint::spin_loop();
        }
    };
    let Ok(com2_lsr) = IoPort::<u8, ReadOnlyAccess>::acquire(0x2FD) else {
        boot_serial.write_str("WARN: COM2 LSR port (0x2FD) unavailable; halting.\n");
        loop {
            core::hint::spin_loop();
        }
    };
    let mut serial = DualUartSink {
        com2_data: &com2_data,
        com2_lsr: &com2_lsr,
    };
    serial.write_str("\n=== Arctypon Bare-Metal Dual-Mode UART Console ===\n");
    serial.write_str(
        "Type 'help' for commands, 'quit' to exit QEMU, or send [0xAE, 0x01] telemetry frames.\n",
    );
    mux.shell.print_prompt(&mut serial);
    let mut last_tick = host.state.tick;
    let mut last_packs = host.datapacks.len();
    let mut last_hash = host.state.state_hash();
    loop {
        if (com2_lsr.read() & 0x01) != 0 {
            let byte = com2_data.read();
            mux.feed_byte(byte, &mut host, &mut serial, |_slot, raw| {
                let leaked: &'static [u8] = alloc::vec::Vec::from(raw).leak();
                Some(leaked)
            });
            let cur_tick = host.state.tick;
            let cur_packs = host.datapacks.len();
            let cur_hash = host.state.state_hash();
            if cur_tick != last_tick || cur_packs != last_packs || cur_hash != last_hash {
                last_tick = cur_tick;
                last_packs = cur_packs;
                last_hash = cur_hash;
                if let Some(ref mut gop_hud) = hud {
                    let snap = crate::hud_task::snapshot_from_host(&host);
                    gop_hud.update(&snap);
                }
            }
        } else {
            core::hint::spin_loop();
        }
    }
}
/// Zero-heap ASCII decimal parser for u32 actor IDs.
fn parse_ascii_u32(s: &str) -> Option<u32> {
    if s.is_empty() {
        return None;
    }
    let mut acc = 0u32;
    for &b in s.as_bytes() {
        if !b.is_ascii_digit() {
            return None;
        }
        let digit = u32::from(b - b'0');
        acc = acc.checked_mul(10)?.checked_add(digit)?;
    }
    Some(acc)
}
/// Attempt to parse 2 (magic) + varint_len + payload_len from a partial frame header.
fn try_parse_frame_total_len(buf: &[u8]) -> Option<usize> {
    if buf.len() < 3 {
        return None;
    }
    let mut payload_len = 0u64;
    let mut shift = 0u32;
    let mut idx = 2usize;
    while idx < buf.len() {
        if shift >= 64 {
            return None;
        }
        let b = buf[idx];
        payload_len |= u64::from(b & 0x7F) << shift;
        idx += 1;
        if (b & 0x80) == 0 {
            let p_usize = usize::try_from(payload_len).ok()?;
            return idx.checked_add(p_usize);
        }
        shift += 7;
    }
    None
}
/// Fixed 128-byte stack formatting buffer to avoid heap allocation during write!.
struct StackFmtBuf {
    buf: [u8; 128],
    len: usize,
}
impl StackFmtBuf {
    const fn new() -> Self {
        Self {
            buf: [0u8; 128],
            len: 0,
        }
    }
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or_default()
    }
}
impl Write for StackFmtBuf {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let bytes = s.as_bytes();
        let avail = self.buf.len().saturating_sub(self.len);
        let copy_len = bytes.len().min(avail);
        self.buf[self.len..self.len + copy_len].copy_from_slice(&bytes[..copy_len]);
        self.len += copy_len;
        Ok(())
    }
}
/// Fixed-capacity capture sink supporting both ASCII text and binary frames in #[ktest].
struct TestCaptureSink {
    buf: [u8; 1024],
    len: usize,
}
impl TestCaptureSink {
    const fn new() -> Self {
        Self {
            buf: [0u8; 1024],
            len: 0,
        }
    }
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or_default()
    }
    fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}
impl DiagIo for TestCaptureSink {
    fn write_str(&mut self, s: &str) {
        self.write_bytes(s.as_bytes());
    }
    fn write_bytes(&mut self, bytes: &[u8]) {
        let avail = self.buf.len().saturating_sub(self.len);
        let copy_len = bytes.len().min(avail);
        self.buf[self.len..self.len + copy_len].copy_from_slice(&bytes[..copy_len]);
        self.len += copy_len;
    }
}
#[cfg(ktest)]
mod tests {
    use super::*;
    use arctypon_ui_gate::UiSurfaceCap;
    use ostd::prelude::*;
    #[ktest]
    fn ktest_zero_heap_uart_diag_shell() {
        let mut host = SimKernelHost::new(SimState::new(4, Seed(1337)));
        host.state.step(&[StepInput::Spawn {
            id: ActorId(1),
            pos: CellId(0),
        }]);
        let mut restricted_shell = DiagShell::new(CapabilityMask::READ_WORLD);
        let mut sink = TestCaptureSink::new();
        restricted_shell.feed_bytes(b"save/dump\n", &mut host, &mut sink);
        assert!(sink.as_str().contains("ERR: permission denied"));

        let full_caps =
            CapabilityMask::READ_WORLD | CapabilityMask::SAVE_SNAPSHOT | CapabilityMask::READ_TICK;
        let mut admin_shell = DiagShell::new(full_caps);
        admin_shell
            .attach_default_desktop()
            .expect("attach desktop compositor");
        assert!(
            admin_shell
                .pulse_coord
                .register_capsule(ActorId(1), 1, SimTick::new(1), 50)
        );
        let ui_caps = UiSurfaceCap::UI_SURFACE_CREATE | UiSurfaceCap::UI_SURFACE_MAP;
        let surf_id = admin_shell
            .surface_registry
            .create_surface(1, ui_caps, 10)
            .expect("create surface for actor 1");

        let mut out = TestCaptureSink::new();
        admin_shell.feed_bytes(
        b"system/status\nsim/step\npulse/hb 1\npulse/status\npulse/trip 1\npulse/status\nsave/dump\nui/frame\nui/quarantine 20\n",
        &mut host,
        &mut out,
    );
        let text = out.as_str();
        assert!(text.contains("tick=1 actors=1 datapacks=0"));
        assert!(text.contains("stepped -> tick=2"));
        assert!(text.contains("pulse/hb ok: actor=1 tick=2"));
        assert!(text.contains("healthy=1 quarantined=0 total_trips=0 bus_depth=0"));
        assert!(text.contains("pulse/trip quarantined: actor=1 total_trips=1"));
        assert!(text.contains("healthy=0 quarantined=1 total_trips=1 bus_depth=0"));
        assert!(text.contains("snapshot ok: bytes="));
        assert!(text.contains("ui/frame ok: frames=1"));
        assert!(text.contains("ui/quarantine ok: capsule=20 revoked=1"));
        assert_eq!(host.state.tick, 2);
        assert!(
            admin_shell
                .surface_registry
                .map_surface(1, ui_caps, surf_id)
                .is_err()
        );
        println!("arctypon: diag_shell ktest passed! output:\n{}", text);
    }

    #[ktest]
    fn ktest_uart_mux_switches_between_binary_telemetry_and_ascii_shell() {
        use arctypon_abi::{KernelTelemetry, decode_kernel_telemetry};
        static PUSH_FRAME: &[u8] = include_bytes!("../../target/push_base.frame");
        let mut host = SimKernelHost::new(SimState::new(4, Seed(7070)));
        host.state.step(&[StepInput::Spawn {
            id: ActorId(1),
            pos: CellId(0),
        }]);
        let mut mux = UartMux::new(CapabilityMask::READ_WORLD | CapabilityMask::SAVE_SNAPSHOT);
        let mut sink = TestCaptureSink::new();
        let mut combined_stream = [0u8; 600];
        let frame_len = PUSH_FRAME.len();
        let cmd_bytes = b"system/status\n";
        combined_stream[..frame_len].copy_from_slice(PUSH_FRAME);
        combined_stream[frame_len..frame_len + cmd_bytes.len()].copy_from_slice(cmd_bytes);
        mux.feed_bytes(
            &combined_stream[..frame_len + cmd_bytes.len()],
            &mut host,
            &mut sink,
            |_slot, raw| Some(alloc::vec::Vec::from(raw).leak()),
        );
        let out_bytes = sink.as_bytes();
        let ascii_start = out_bytes
            .windows(13)
            .position(|w| w == b"system/status")
            .expect("Expected echoed ASCII system/status command after binary telemetry frame");
        let resp = decode_kernel_telemetry(&out_bytes[..ascii_start])
            .expect("UartMux failed to route binary telemetry frame");
        assert_eq!(
            resp,
            KernelTelemetry::DatapackMounted {
                slot: 0,
                total_packs: 1,
                state_hash: host.state.state_hash(),
            }
        );
        let ascii_out = core::str::from_utf8(&out_bytes[ascii_start..]).unwrap_or_default();
        assert!(ascii_out.contains("tick=1 actors=1 datapacks=1"));
        println!(
            "arctypon: UartMux single-stream dual-mode verified! binary_frame={}B -> status={}",
            frame_len,
            ascii_out.lines().nth(1).unwrap_or_default()
        );
    }
}
