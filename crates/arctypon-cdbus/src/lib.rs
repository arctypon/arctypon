// SPDX-License-Identifier: MIT OR Apache-2.0
//! Zero-alloc, deterministic sans-IO CDBUS frame codec and shadow page controller (`#![no_std]`).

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

use arctypon_types::SimTick;

/// Maximum payload length in a single CDBUS frame (`253 bytes`, leaving 3B header + 2B CRC).
pub const CDBUS_MAX_PAYLOAD: usize = 253;
/// Fixed CDBUS header length in bytes (`[src_addr, dst_addr, data_len]`).
pub const CDBUS_HEADER_LEN: usize = 3;
/// Fixed CDBUS trailing MODBUS CRC-16 length in bytes.
pub const CDBUS_CRC_LEN: usize = 2;
/// Maximum total wire length of a complete CDBUS frame (`258 bytes`).
pub const CDBUS_MAX_WIRE_LEN: usize = CDBUS_HEADER_LEN + CDBUS_MAX_PAYLOAD + CDBUS_CRC_LEN;
/// Transparent mode shadow page byte capacity (`256 bytes`, header + payload).
pub const CDBUS_SHADOW_PAGE_LEN: usize = 256;

/// `INT_FLAG` bit 0: RX shadow page contains a validated incoming frame.
pub const INT_FLAG_RX_PAGE_READY: u32 = 1 << 0;
/// `INT_FLAG` bit 4: TX shadow page is free and ready to accept an outgoing frame.
pub const INT_FLAG_TX_PAGE_FREE: u32 = 1 << 4;
/// `INT_FLAG` bit 5: Hardware/bus arbiter has finished transmitting and released the TX page.
pub const INT_FLAG_TX_PAGE_RELEASED: u32 = 1 << 5;

/// `CTRL` bit 0: Driver commits the staged TX shadow page for transmission.
pub const CTRL_TX_COMMIT: u32 = 1 << 0;
/// `CTRL` bit 4: Driver releases the consumed RX shadow page back to hardware.
pub const CTRL_RX_RELEASE: u32 = 1 << 4;

/// Errors returned by the zero-alloc CDBUS codec and controller state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CdbusError {
    /// Input wire slice is shorter than the 5-byte minimum frame overhead.
    FrameTooShort,
    /// Declared `data_len` exceeds [`CDBUS_MAX_PAYLOAD`] (`253 bytes`).
    PayloadTooLarge,
    /// Input wire slice length does not match `3 + data_len + 2`.
    LengthMismatch,
    /// Trailing 16-bit little-endian MODBUS CRC does not match the frame bytes.
    CrcMismatch,
    /// Output buffer is too small to hold the encoded frame.
    BufferTooSmall,
    /// Attempted to stage a TX frame while the TX shadow page is still busy.
    TxPageBusy,
    /// Attempted to read an RX frame when `INT_FLAG_RX_PAGE_READY` is not set.
    RxPageEmpty,
    /// Attempted to transmit before deterministic arbitration slot elapsed.
    ArbiterBackoffActive,
}

/// Computes the standard MODBUS CRC-16 (`poly = 0xA001`, `init = 0xFFFF`) without lookup tables.
pub const fn modbus_crc16(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    let mut i = 0;
    while i < bytes.len() {
        crc ^= bytes[i] as u16;
        let mut bit = 0;
        while bit < 8 {
            if (crc & 0x0001) != 0 {
                crc = (crc >> 1) ^ 0xA001;
            } else {
                crc >>= 1;
            }
            bit += 1;
        }
        i += 1;
    }
    crc
}

/// Zero-copy validated view over a CDBUS frame (`[src, dst, len] + payload + crc16`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CdbusFrameView<'a> {
    /// Source node address (`0x00..=0xFF`).
    pub src_addr: u8,
    /// Destination node address (`0x00..=0xFF`, `0xFF` = broadcast).
    pub dst_addr: u8,
    /// Validated payload slice (`0..=253 bytes`).
    pub payload: &'a [u8],
    /// Verified 16-bit MODBUS CRC.
    pub crc16: u16,
}

impl<'a> CdbusFrameView<'a> {
    /// Parses and verifies a complete CDBUS wire frame without heap allocation.
    pub fn from_wire(wire: &'a [u8]) -> Result<Self, CdbusError> {
        if wire.len() < CDBUS_HEADER_LEN + CDBUS_CRC_LEN {
            return Err(CdbusError::FrameTooShort);
        }
        let src_addr = wire[0];
        let dst_addr = wire[1];
        let data_len = wire[2] as usize;
        if data_len > CDBUS_MAX_PAYLOAD {
            return Err(CdbusError::PayloadTooLarge);
        }
        let expected_wire_len = CDBUS_HEADER_LEN + data_len + CDBUS_CRC_LEN;
        if wire.len() != expected_wire_len {
            return Err(CdbusError::LengthMismatch);
        }
        let body = &wire[0..CDBUS_HEADER_LEN + data_len];
        let crc_offset = CDBUS_HEADER_LEN + data_len;
        let stored_crc = u16::from_le_bytes([wire[crc_offset], wire[crc_offset + 1]]);
        let computed_crc = modbus_crc16(body);
        if stored_crc != computed_crc {
            return Err(CdbusError::CrcMismatch);
        }
        Ok(Self {
            src_addr,
            dst_addr,
            payload: &wire[CDBUS_HEADER_LEN..crc_offset],
            crc16: stored_crc,
        })
    }
}

/// Encodes a CDBUS frame into `out_wire`, returning the exact written wire slice.
pub fn encode_cdbus_wire<'a>(
    src_addr: u8,
    dst_addr: u8,
    payload: &[u8],
    out_wire: &'a mut [u8],
) -> Result<&'a [u8], CdbusError> {
    if payload.len() > CDBUS_MAX_PAYLOAD {
        return Err(CdbusError::PayloadTooLarge);
    }
    let total_len = CDBUS_HEADER_LEN + payload.len() + CDBUS_CRC_LEN;
    if out_wire.len() < total_len {
        return Err(CdbusError::BufferTooSmall);
    }
    out_wire[0] = src_addr;
    out_wire[1] = dst_addr;
    out_wire[2] = payload.len() as u8;
    out_wire[CDBUS_HEADER_LEN..CDBUS_HEADER_LEN + payload.len()].copy_from_slice(payload);

    let crc = modbus_crc16(&out_wire[0..CDBUS_HEADER_LEN + payload.len()]);
    let crc_bytes = crc.to_le_bytes();
    let crc_pos = CDBUS_HEADER_LEN + payload.len();
    out_wire[crc_pos] = crc_bytes[0];
    out_wire[crc_pos + 1] = crc_bytes[1];
    Ok(&out_wire[0..total_len])
}

/// Deterministic CDBUS-BS time-slot arbiter bound strictly to [`SimTick`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CdbusArbiter {
    /// Local node address (`0x00..=0xFE`).
    pub local_addr: u8,
    /// Deterministic tick slot permit offset assigned to this node.
    pub tx_permit_ticks: u64,
    /// Tick when the bus was last observed busy.
    pub last_bus_busy_tick: u64,
}

impl CdbusArbiter {
    /// Creates a new deterministic arbiter for `local_addr` with `tx_permit_ticks` slot delay.
    #[inline]
    pub const fn new(local_addr: u8, tx_permit_ticks: u64) -> Self {
        Self {
            local_addr,
            tx_permit_ticks,
            last_bus_busy_tick: 0,
        }
    }

    /// Checks whether this node holds the deterministic transmit slot at `now`.
    #[inline]
    pub const fn can_transmit(&self, now: SimTick) -> bool {
        now.as_u64().saturating_sub(self.last_bus_busy_tick) >= self.tx_permit_ticks
    }

    /// Records bus activity at `now` to reset the deterministic idle window.
    #[inline]
    pub fn note_bus_activity(&mut self, now: SimTick) {
        self.last_bus_busy_tick = now.as_u64();
    }
}

/// Zero-alloc transparent-mode CDBUS controller state machine (models MMIO shadow registers).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdbusController {
    /// Hardware interrupt/status flags (`INT_FLAG`).
    pub int_flag: u32,
    /// Deterministic bus slot arbiter.
    pub arbiter: CdbusArbiter,
    /// Fixed 256-byte TX shadow page (`[src, dst, len] + payload`).
    tx_page: [u8; CDBUS_SHADOW_PAGE_LEN],
    /// Fixed 256-byte RX shadow page (`[src, dst, len] + payload`).
    rx_page: [u8; CDBUS_SHADOW_PAGE_LEN],
    /// Total frames successfully transmitted.
    pub tx_frames_sent: u64,
    /// Total valid frames received and accepted.
    pub rx_frames_accepted: u64,
}

impl CdbusController {
    /// Initializes a clean CDBUS controller with an empty TX page ready for staging.
    #[inline]
    pub const fn new(local_addr: u8, tx_permit_ticks: u64) -> Self {
        Self {
            int_flag: INT_FLAG_TX_PAGE_FREE,
            arbiter: CdbusArbiter::new(local_addr, tx_permit_ticks),
            tx_page: [0u8; CDBUS_SHADOW_PAGE_LEN],
            rx_page: [0u8; CDBUS_SHADOW_PAGE_LEN],
            tx_frames_sent: 0,
            rx_frames_accepted: 0,
        }
    }

    /// Stages an outgoing frame into the TX shadow page and commits `CTRL_TX_COMMIT`.
    pub fn stage_and_commit_tx(
        &mut self,
        dst_addr: u8,
        payload: &[u8],
        now: SimTick,
    ) -> Result<(), CdbusError> {
        if (self.int_flag & INT_FLAG_TX_PAGE_FREE) == 0 {
            return Err(CdbusError::TxPageBusy);
        }
        if payload.len() > CDBUS_MAX_PAYLOAD {
            return Err(CdbusError::PayloadTooLarge);
        }
        if !self.arbiter.can_transmit(now) {
            return Err(CdbusError::ArbiterBackoffActive);
        }

        self.tx_page[0] = self.arbiter.local_addr;
        self.tx_page[1] = dst_addr;
        self.tx_page[2] = payload.len() as u8;
        self.tx_page[CDBUS_HEADER_LEN..CDBUS_HEADER_LEN + payload.len()].copy_from_slice(payload);

        // Apply CTRL_TX_COMMIT: clear TX_PAGE_FREE until bus flush completes.
        self.int_flag &= !INT_FLAG_TX_PAGE_FREE;
        self.arbiter.note_bus_activity(now);
        Ok(())
    }

    /// Flushes a committed TX shadow page onto `out_wire`, releasing the TX page back to driver.
    pub fn flush_tx_to_wire<'a>(&mut self, out_wire: &'a mut [u8]) -> Result<&'a [u8], CdbusError> {
        if (self.int_flag & INT_FLAG_TX_PAGE_FREE) != 0 {
            return Err(CdbusError::RxPageEmpty);
        }
        let src = self.tx_page[0];
        let dst = self.tx_page[1];
        let len = self.tx_page[2] as usize;
        if len > CDBUS_MAX_PAYLOAD {
            return Err(CdbusError::PayloadTooLarge);
        }
        let encoded = encode_cdbus_wire(
            src,
            dst,
            &self.tx_page[CDBUS_HEADER_LEN..CDBUS_HEADER_LEN + len],
            out_wire,
        )?;
        self.tx_frames_sent = self.tx_frames_sent.saturating_add(1);
        self.int_flag |= INT_FLAG_TX_PAGE_FREE | INT_FLAG_TX_PAGE_RELEASED;
        Ok(encoded)
    }

    /// Delivers a raw wire frame into the RX shadow page if addressed to this node or broadcast.
    pub fn deliver_wire_rx(&mut self, wire: &[u8], now: SimTick) -> Result<bool, CdbusError> {
        let frame = CdbusFrameView::from_wire(wire)?;
        self.arbiter.note_bus_activity(now);
        if frame.dst_addr != self.arbiter.local_addr && frame.dst_addr != 0xFF {
            return Ok(false);
        }
        self.rx_page[0] = frame.src_addr;
        self.rx_page[1] = frame.dst_addr;
        self.rx_page[2] = frame.payload.len() as u8;
        self.rx_page[CDBUS_HEADER_LEN..CDBUS_HEADER_LEN + frame.payload.len()]
            .copy_from_slice(frame.payload);
        self.int_flag |= INT_FLAG_RX_PAGE_READY;
        self.rx_frames_accepted = self.rx_frames_accepted.saturating_add(1);
        Ok(true)
    }
    /// Reads the active RX shadow page and applies CTRL_RX_RELEASE to free the page.
    pub fn consume_and_release_rx<'a>(
        &mut self,
        out_payload: &'a mut [u8],
    ) -> Result<(u8, &'a [u8]), CdbusError> {
        if (self.int_flag & INT_FLAG_RX_PAGE_READY) == 0 {
            return Err(CdbusError::RxPageEmpty);
        }
        let src = self.rx_page[0];
        let len = self.rx_page[2] as usize;
        if len > CDBUS_MAX_PAYLOAD {
            return Err(CdbusError::PayloadTooLarge);
        }
        if out_payload.len() < len {
            return Err(CdbusError::BufferTooSmall);
        }
        out_payload[0..len]
            .copy_from_slice(&self.rx_page[CDBUS_HEADER_LEN..CDBUS_HEADER_LEN + len]);
        // Apply CTRL_RX_RELEASE: clear RX_PAGE_READY.
        self.int_flag &= !INT_FLAG_RX_PAGE_READY;
        Ok((src, &out_payload[0..len]))
    }
    /// Encodes a compact 32-bit status word suitable for mediated MMIO register readback.
    #[inline]
    pub const fn status_register_word(&self) -> u32 {
        (self.int_flag & 0xFFFF)
            | (((self.tx_frames_sent & 0xFF) as u32) << 16)
            | (((self.rx_frames_accepted & 0xFF) as u32) << 24)
    }
}
#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    #[test]
    fn modbus_crc16_and_wire_codec_reject_tamper_and_oversize() {
        // Standard MODBUS vector: "123456789" -> 0x4B37
        assert_eq!(modbus_crc16(b"123456789"), 0x4B37);
        let mut wire = [0u8; CDBUS_MAX_WIRE_LEN];
        let payload = [0x10, 0x20, 0x30, 0x40];
        let encoded = encode_cdbus_wire(0x01, 0x02, &payload, &mut wire).unwrap();
        assert_eq!(encoded.len(), 9);
        let parsed = CdbusFrameView::from_wire(encoded).unwrap();
        assert_eq!(parsed.src_addr, 0x01);
        assert_eq!(parsed.dst_addr, 0x02);
        assert_eq!(parsed.payload, &payload);
        // Flip 1 bit in payload -> CRC mismatch
        let mut tampered = [0u8; 9];
        tampered.copy_from_slice(encoded);
        tampered[4] ^= 0x01;
        assert_eq!(
            CdbusFrameView::from_wire(&tampered),
            Err(CdbusError::CrcMismatch)
        );
        // Oversized data_len = 254 -> rejected
        let mut oversize = [0u8; 259];
        oversize[2] = 254;
        assert_eq!(
            CdbusFrameView::from_wire(&oversize),
            Err(CdbusError::PayloadTooLarge)
        );
    }
    #[test]
    fn controller_zero_alloc_tx_rx_page_handoff_and_arbiter() {
        let mut node_a = CdbusController::new(0x01, 2);
        let mut node_b = CdbusController::new(0x02, 4);
        // Before tick 2, node_a must wait for deterministic slot
        assert_eq!(
            node_a.stage_and_commit_tx(0x02, b"PING", SimTick::new(1)),
            Err(CdbusError::ArbiterBackoffActive)
        );
        // At tick 2, node_a commits TX shadow page
        node_a
            .stage_and_commit_tx(0x02, b"PING", SimTick::new(2))
            .unwrap();
        assert_eq!(
            node_a.stage_and_commit_tx(0x02, b"BUSY", SimTick::new(2)),
            Err(CdbusError::TxPageBusy)
        );
        let mut wire_buf = [0u8; CDBUS_MAX_WIRE_LEN];
        let wire = node_a.flush_tx_to_wire(&mut wire_buf).unwrap();
        assert_ne!(node_a.int_flag & INT_FLAG_TX_PAGE_RELEASED, 0);
        // Node B receives frame and consumes RX shadow page
        assert_eq!(node_b.deliver_wire_rx(wire, SimTick::new(3)), Ok(true));
        let mut rx_out = [0u8; 32];
        let (src, data) = node_b.consume_and_release_rx(&mut rx_out).unwrap();
        assert_eq!(src, 0x01);
        assert_eq!(data, b"PING");
        assert_eq!(
            node_b.consume_and_release_rx(&mut rx_out),
            Err(CdbusError::RxPageEmpty)
        );
    }
}
