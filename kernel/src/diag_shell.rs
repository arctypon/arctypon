// SPDX-License-Identifier: MIT OR Apache-2.0
//! Zero-heap hierarchical diagnostic shell and dual-mode UART multiplexer (`UartMux`).
//!
//! Automatically demultiplexes a single serial byte stream between:
//! 1. Binary `Sans-IO` telemetry frames starting with `FRAME_MAGIC` (`[0xAE, 0x01]`).
//! 2. Interactive human ASCII diagnostic commands (`help`, `system/status`, `sim/step`, `save/dump`).
// 在 kernel/src/diag_shell.rs 頂部補上匯入：
use ostd::arch::device::io_port::{ReadOnlyAccess, ReadWriteAccess};
use ostd::io::IoPort;
use ostd::power::{ExitCode, poweroff};

use ostd::sync::SpinLock;

use arctypon_abi::CapabilityMask;
use arctypon_abi::telemetry::FRAME_MAGIC;
use arctypon_save::{encode_snapshot_to_slice, inspect_snapshot};
use arctypon_sim::{SimKernelHost, SimState, StepInput};
use arctypon_types::{ActorId, CellId, Seed, SimTick};
use core::fmt::{self, Write};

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
            // Binary telemetry frame: print byte-by-byte via ASCII fallback if non-UTF8
            for &b in bytes {
                let ch = [b];
                // SAFETY/NOTE: early_print accepts raw format_args; emit hex/char safely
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
    summary: &'static str,
    required_cap: CapabilityMask,
}

/// Compile-time hierarchical command table (`system/`, `sim/`, `save/`).
const COMMAND_TABLE: &[CommandSpec] = &[
    CommandSpec {
        path: "help",
        summary: "List all hierarchical kernel diagnostic commands",
        required_cap: CapabilityMask::empty(),
    },
    CommandSpec {
        path: "system/status",
        summary: "Show current tick, mounted datapacks, actor count, and state_hash",
        required_cap: CapabilityMask::READ_WORLD,
    },
    CommandSpec {
        path: "sim/step",
        summary: "Advance deterministic simulation by 1 tick",
        required_cap: CapabilityMask::READ_WORLD,
    },
    CommandSpec {
        path: "sim/hash",
        summary: "Print deterministic 64-bit FNV-1a state_hash",
        required_cap: CapabilityMask::READ_WORLD,
    },
    CommandSpec {
        path: "save/dump",
        summary: "Encode zero-heap ARCTSAVE snapshot and verify checksum",
        required_cap: CapabilityMask::SAVE_SNAPSHOT,
    },
    CommandSpec {
        path: "quit",
        summary: "Power off QEMU cleanly via OSTD poweroff",
        required_cap: CapabilityMask::empty(),
    },
];

/// Zero-heap hierarchical UART command-line processor.
pub struct DiagShell {
    line_buf: [u8; MAX_CMD_LINE_LEN],
    cursor: usize,
    session_caps: CapabilityMask,
}

impl DiagShell {
    /// Create a new diagnostic shell bound to the given session capability mask.
    pub const fn new(session_caps: CapabilityMask) -> Self {
        Self {
            line_buf: [0u8; MAX_CMD_LINE_LEN],
            cursor: 0,
            session_caps,
        }
    }

    /// 檢查目前會話是否獲准輸出診斷日誌（`CapabilityMask::EMIT_LOG`）。
    #[inline]
    pub const fn can_emit_diagnostic_log(&self) -> bool {
        self.session_caps
            .contains(arctypon_abi::CapabilityMask::EMIT_LOG)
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

    fn dispatch_line(&self, len: usize, host: &mut SimKernelHost<'_>, io: &mut impl DiagIo) {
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
            if spec.path == raw_line {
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

        match raw_line {
            "help" => {
                for entry in COMMAND_TABLE {
                    io.write_str("  ");
                    io.write_str(entry.path);
                    io.write_str(" - ");
                    io.write_str(entry.summary);
                    io.write_str("\n");
                }
            }
            "system/status" => {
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
            }
            "sim/step" => {
                host.state.step(&[]);
                let mut fmt_buf = StackFmtBuf::new();
                let _ = writeln!(
                    fmt_buf,
                    "stepped -> tick={} state_hash={:#018x}",
                    host.state.tick,
                    host.state.state_hash()
                );
                io.write_str(fmt_buf.as_str());
            }
            "sim/hash" => {
                let mut fmt_buf = StackFmtBuf::new();
                let _ = writeln!(fmt_buf, "state_hash={:#018x}", host.state.state_hash());
                io.write_str(fmt_buf.as_str());
            }
            "save/dump" => {
                let tick = SimTick::new(host.state.tick);
                let mut scratch = [0u8; SNAPSHOT_SCRATCH_BYTES];
                match encode_snapshot_to_slice(&host.state, tick, &mut scratch) {
                    Ok(written) => match inspect_snapshot(&scratch[..written]) {
                        Ok((header, _)) => {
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
            }

            "quit" => {
                io.write_str("Powering off Arctypon kernel...\n");
                poweroff(ExitCode::Success);
            }
            _ => io.write_str("ERR: command not implemented\n"),
        }
    }
}
/// Active state of the dual-mode UART multiplexer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MuxState {
    /// Waiting for first byte (`0xAE` triggers binary telemetry; ASCII routes to `DiagShell`).
    Idle,
    /// Accumulating a binary `HostCommand` telemetry frame starting with `FRAME_MAGIC`.
    BinaryFrame,
}

/// Zero-heap dual-mode UART demultiplexer routing binary telemetry frames (`[0xAE, 0x01]`)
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
    ///
    /// When a complete binary frame arrives, `commit_slot` copies the assembled frame
    /// into a persistent `'a` backing buffer and returns its `&'a [u8]` slice so
    /// `SimKernelHost<'a>` can mount it zero-copy without borrowing `self`.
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

/// Fixed-size zero-heap ring buffer for IRQ-safe UART RX byte capture.
struct UartRxRing {
    buf: [u8; 512],
    head: usize,
    tail: usize,
}

impl UartRxRing {
    const fn new() -> Self {
        Self {
            buf: [0u8; 512],
            head: 0,
            tail: 0,
        }
    }

    fn push(&mut self, byte: u8) {
        let next = (self.head + 1) % self.buf.len();
        if next != self.tail {
            self.buf[self.head] = byte;
            self.head = next;
        }
    }

    fn pop(&mut self) -> Option<u8> {
        if self.tail == self.head {
            return None;
        }
        let b = self.buf[self.tail];
        self.tail = (self.tail + 1) % self.buf.len();
        Some(b)
    }
}

static UART_RX_RING: SpinLock<UartRxRing> = SpinLock::new(UartRxRing::new());

/// 雙向序列埠輸出：同時將回應寫入 COM1（系統日誌）與 COM2（TCP 127.0.0.1:4444 客戶端）。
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

/// Start the interactive dual-mode UART diagnostic & telemetry loop in `kernel_main()`.
pub fn run_interactive_uart_loop(mut hud: Option<crate::hud_task::KernelHud>) -> ! {
    let mut host = SimKernelHost::new(SimState::new(4, Seed(4040)));
    host.state.step(&[StepInput::Spawn {
        id: ActorId(1),
        pos: CellId(0),
    }]);
    host.set_cell_energy(CellId(1), 60);
    host.set_cell_energy(CellId(3), 60);

    // 繪製初始模擬世界畫面至 UEFI GOP Framebuffer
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
    let mut boot_serial = OstdSerialSink;

    // 單次獨佔取得 COM2 Data Register (0x2F8, ReadWriteAccess) 與 LSR (0x2FD)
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

            // 僅當模擬狀態確實發生變化時，透過局部髒矩形刷新 HUD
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

/// Attempt to parse `2 (magic) + varint_len + payload_len` from a partial frame header.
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

/// Fixed 128-byte stack formatting buffer to avoid heap allocation during `write!`.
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

/// Fixed-capacity capture sink supporting both ASCII text and binary frames in `#[ktest]`.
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

    fn clear(&mut self) {
        self.len = 0;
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

        let full_caps = CapabilityMask::READ_WORLD | CapabilityMask::SAVE_SNAPSHOT;
        let mut admin_shell = DiagShell::new(full_caps);
        let mut out = TestCaptureSink::new();

        admin_shell.feed_bytes(b"system/status\nsim/step\nsave/dump\n", &mut host, &mut out);
        let text = out.as_str();

        assert!(text.contains("tick=1 actors=1 datapacks=0"));
        assert!(text.contains("stepped -> tick=2"));
        assert!(text.contains("snapshot ok: bytes="));
        assert_eq!(host.state.tick, 2);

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
        // Feed a single combined UART stream containing:
        // 1. Binary PushDatapack frame (starts with 0xAE 0x01)
        // 2. Immediately followed by human ASCII command "system/status\n"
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

        // Split output into binary telemetry response frame + echoed ASCII shell text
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
