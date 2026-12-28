// SPDX-License-Identifier: MIT OR Apache-2.0
//! Sans-IO binary framing and Protobuf-compatible varint telemetry protocol
//! (inspired by `edge-ws` framing + `micropb` wire encoding, `no_std`, `no_alloc`).

use crate::capability::CapabilityMask;
use arctypon_types::{ArctyponError, SimTick};

/// Two-byte framing magic identifying an Arctypon Sans-IO telemetry frame.
pub const FRAME_MAGIC: [u8; 2] = [0xAE, 0x01];

/// Maximum varint bytes for a 64-bit unsigned integer (`ceil(64 / 7) = 10`).
const MAX_VARINT_LEN: usize = 10;

/// Host-to-Kernel structured command decoded zero-copy from a telemetry frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostCommand<'a> {
    /// Request current logical tick, actor count, mounted datapacks, and `state_hash`.
    QueryTelemetry,
    /// Advance deterministic simulation by `steps` ticks (capped per request).
    StepTick {
        /// Number of deterministic ticks to advance.
        steps: u32,
    },
    /// Dynamically push and mount a compiled `.apack` binary datapack zero-copy.
    PushDatapack {
        /// Capability mask presented by the remote host session.
        session_caps: CapabilityMask,
        /// Zero-copy slice of the `.apack` payload inside the incoming frame buffer.
        pack_bytes: &'a [u8],
    },
}

/// Kernel-to-Host structured telemetry response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelTelemetry {
    /// Standard state telemetry report.
    StateReport {
        /// Current deterministic simulation tick.
        tick: SimTick,
        /// Deterministic 64-bit FNV-1a world state hash.
        state_hash: u64,
        /// Number of currently mounted `.apack` layers.
        mounted_packs: u16,
        /// Number of active actors in the world.
        actor_count: u16,
    },
    /// Confirmation that a pushed `.apack` datapack passed validation and was mounted.
    DatapackMounted {
        /// Assigned overlay slot index (`0..MAX_MOUNTED_DATAPACKS`).
        slot: u16,
        /// Total mounted datapack layers after insertion.
        total_packs: u16,
        /// Current deterministic world state hash.
        state_hash: u64,
    },
    /// Structured error response carrying an [`ArctyponError`] raw discriminant.
    Error {
        /// Raw `repr(u32)` error code from [`ArctyponError`].
        code: u32,
    },
}

/// Encode a [`HostCommand`] into a framed binary packet in `out_buf` (zero heap).
pub fn encode_host_command<'b>(
    cmd: &HostCommand<'_>,
    out_buf: &'b mut [u8],
) -> Result<&'b [u8], ArctyponError> {
    let mut scratch_cursor = 0usize;
    // Reserve 2 bytes for FRAME_MAGIC + up to 5 bytes for frame length varint
    const MAX_HEADER: usize = 2 + 5;
    if out_buf.len() <= MAX_HEADER {
        return Err(ArctyponError::InvalidPayload);
    }

    let body = &mut out_buf[MAX_HEADER..];
    match *cmd {
        HostCommand::QueryTelemetry => {
            // Field 1 (tag = (1 << 3) | 0 = 0x08), value = 1
            scratch_cursor += write_varint(0x08, &mut body[scratch_cursor..])?;
            scratch_cursor += write_varint(1, &mut body[scratch_cursor..])?;
        }
        HostCommand::StepTick { steps } => {
            // Field 2 (tag = (2 << 3) | 0 = 0x10), varint steps
            scratch_cursor += write_varint(0x10, &mut body[scratch_cursor..])?;
            scratch_cursor += write_varint(u64::from(steps), &mut body[scratch_cursor..])?;
        }
        HostCommand::PushDatapack {
            session_caps,
            pack_bytes,
        } => {
            // Field 3 (tag = (3 << 3) | 2 = 0x1A, length-delimited submessage)
            let mut sub_len = 0usize;
            let mut cap_tmp = [0u8; MAX_VARINT_LEN];
            // Subfield 1: session_caps (tag 0x08)
            sub_len += 1 + write_varint(session_caps.bits(), &mut cap_tmp)?;
            // Subfield 2: pack_bytes (tag 0x12, length-delimited bytes)
            let mut bytes_len_tmp = [0u8; MAX_VARINT_LEN];
            let pack_len_u64 =
                u64::try_from(pack_bytes.len()).map_err(|_| ArctyponError::MathOverflow)?;
            sub_len += 1 + write_varint(pack_len_u64, &mut bytes_len_tmp)? + pack_bytes.len();

            let sub_len_u64 = u64::try_from(sub_len).map_err(|_| ArctyponError::MathOverflow)?;
            scratch_cursor += write_varint(0x1A, &mut body[scratch_cursor..])?;
            scratch_cursor += write_varint(sub_len_u64, &mut body[scratch_cursor..])?;

            // Write subfield 1
            scratch_cursor += write_varint(0x08, &mut body[scratch_cursor..])?;
            scratch_cursor += write_varint(session_caps.bits(), &mut body[scratch_cursor..])?;

            // Write subfield 2
            scratch_cursor += write_varint(0x12, &mut body[scratch_cursor..])?;
            scratch_cursor += write_varint(pack_len_u64, &mut body[scratch_cursor..])?;
            let end = scratch_cursor
                .checked_add(pack_bytes.len())
                .ok_or(ArctyponError::MathOverflow)?;
            let dst = body
                .get_mut(scratch_cursor..end)
                .ok_or(ArctyponError::InvalidPayload)?;
            dst.copy_from_slice(pack_bytes);
            scratch_cursor = end;
        }
    }

    pack_frame_in_place(out_buf, MAX_HEADER, scratch_cursor)
}

/// Decode a framed binary [`HostCommand`] zero-copy from `frame_bytes`.
pub fn decode_host_command(frame_bytes: &[u8]) -> Result<HostCommand<'_>, ArctyponError> {
    let payload = unwrap_frame(frame_bytes)?;
    let (tag, mut pos) = read_varint(payload, 0)?;

    match tag {
        0x08 => {
            let (val, next) = read_varint(payload, pos)?;
            if val != 1 || next != payload.len() {
                return Err(ArctyponError::InvalidPayload);
            }
            Ok(HostCommand::QueryTelemetry)
        }
        0x10 => {
            let (steps_u64, next) = read_varint(payload, pos)?;
            if next != payload.len() {
                return Err(ArctyponError::InvalidPayload);
            }
            let steps = u32::try_from(steps_u64).map_err(|_| ArctyponError::InvalidPayload)?;
            Ok(HostCommand::StepTick { steps })
        }
        0x1A => {
            let (sub_len_u64, next) = read_varint(payload, pos)?;
            pos = next;
            let sub_len =
                usize::try_from(sub_len_u64).map_err(|_| ArctyponError::InvalidPayload)?;
            let sub_end = pos
                .checked_add(sub_len)
                .ok_or(ArctyponError::MathOverflow)?;
            if sub_end != payload.len() {
                return Err(ArctyponError::InvalidPayload);
            }
            let sub = &payload[pos..sub_end];

            // Parse subfield 1 (session_caps, tag 0x08) and subfield 2 (pack_bytes, tag 0x12)
            let (t1, p1) = read_varint(sub, 0)?;
            if t1 != 0x08 {
                return Err(ArctyponError::InvalidPayload);
            }
            let (caps_raw, p2) = read_varint(sub, p1)?;

            let (t2, p3) = read_varint(sub, p2)?;
            if t2 != 0x12 {
                return Err(ArctyponError::InvalidPayload);
            }
            let (bytes_len_u64, p4) = read_varint(sub, p3)?;
            let bytes_len =
                usize::try_from(bytes_len_u64).map_err(|_| ArctyponError::InvalidPayload)?;
            let bytes_end = p4
                .checked_add(bytes_len)
                .ok_or(ArctyponError::MathOverflow)?;
            if bytes_end != sub.len() {
                return Err(ArctyponError::InvalidPayload);
            }

            Ok(HostCommand::PushDatapack {
                session_caps: CapabilityMask::from_bits_truncate(caps_raw),
                pack_bytes: &sub[p4..bytes_end],
            })
        }
        _ => Err(ArctyponError::InvalidPayload),
    }
}

/// Encode a [`KernelTelemetry`] response into a framed binary packet in `out_buf` (zero heap).
pub fn encode_kernel_telemetry<'b>(
    msg: &KernelTelemetry,
    out_buf: &'b mut [u8],
) -> Result<&'b [u8], ArctyponError> {
    const MAX_HEADER: usize = 2 + 5;
    if out_buf.len() <= MAX_HEADER {
        return Err(ArctyponError::InvalidPayload);
    }

    let body = &mut out_buf[MAX_HEADER..];
    let mut cur = 0usize;

    match *msg {
        KernelTelemetry::StateReport {
            tick,
            state_hash,
            mounted_packs,
            actor_count,
        } => {
            // Tag 0x0A (field 1, length-delimited)
            let mut sub = [0u8; 40];
            let mut sc = 0usize;
            sc += write_varint(0x08, &mut sub[sc..])?;
            sc += write_varint(tick.as_u64(), &mut sub[sc..])?;
            sc += write_varint(0x10, &mut sub[sc..])?;
            sc += write_varint(state_hash, &mut sub[sc..])?;
            sc += write_varint(0x18, &mut sub[sc..])?;
            sc += write_varint(u64::from(mounted_packs), &mut sub[sc..])?;
            sc += write_varint(0x20, &mut sub[sc..])?;
            sc += write_varint(u64::from(actor_count), &mut sub[sc..])?;

            let sc_u64 = u64::try_from(sc).map_err(|_| ArctyponError::MathOverflow)?;
            cur += write_varint(0x0A, &mut body[cur..])?;
            cur += write_varint(sc_u64, &mut body[cur..])?;
            let dst = body
                .get_mut(cur..cur + sc)
                .ok_or(ArctyponError::InvalidPayload)?;
            dst.copy_from_slice(&sub[..sc]);
            cur += sc;
        }
        KernelTelemetry::DatapackMounted {
            slot,
            total_packs,
            state_hash,
        } => {
            // Tag 0x12 (field 2, length-delimited)
            let mut sub = [0u8; 32];
            let mut sc = 0usize;
            sc += write_varint(0x08, &mut sub[sc..])?;
            sc += write_varint(u64::from(slot), &mut sub[sc..])?;
            sc += write_varint(0x10, &mut sub[sc..])?;
            sc += write_varint(u64::from(total_packs), &mut sub[sc..])?;
            sc += write_varint(0x18, &mut sub[sc..])?;
            sc += write_varint(state_hash, &mut sub[sc..])?;
            let sc_u64 = u64::try_from(sc).map_err(|_| ArctyponError::MathOverflow)?;
            cur += write_varint(0x12, &mut body[cur..])?;
            cur += write_varint(sc_u64, &mut body[cur..])?;
            let dst = body
                .get_mut(cur..cur + sc)
                .ok_or(ArctyponError::InvalidPayload)?;
            dst.copy_from_slice(&sub[..sc]);

            cur += sc;
        }
        KernelTelemetry::Error { code } => {
            // Tag 0x18 (field 3, varint)
            cur += write_varint(0x18, &mut body[cur..])?;
            cur += write_varint(u64::from(code), &mut body[cur..])?;
        }
    }
    pack_frame_in_place(out_buf, MAX_HEADER, cur)
}
/// Decode a framed binary [KernelTelemetry] response from frame_bytes.
pub fn decode_kernel_telemetry(frame_bytes: &[u8]) -> Result<KernelTelemetry, ArctyponError> {
    let payload = unwrap_frame(frame_bytes)?;
    let (tag, pos) = read_varint(payload, 0)?;
    match tag {
        0x0A => {
            let (len_u64, p1) = read_varint(payload, pos)?;
            let len = usize::try_from(len_u64).map_err(|_| ArctyponError::InvalidPayload)?;
            let end = p1.checked_add(len).ok_or(ArctyponError::MathOverflow)?;
            if end != payload.len() {
                return Err(ArctyponError::InvalidPayload);
            }
            let sub = &payload[p1..end];
            let (t1, s1) = read_varint(sub, 0)?;
            let (tick_raw, s2) = read_varint(sub, s1)?;
            let (t2, s3) = read_varint(sub, s2)?;
            let (state_hash, s4) = read_varint(sub, s3)?;
            let (t3, s5) = read_varint(sub, s4)?;
            let (packs_raw, s6) = read_varint(sub, s5)?;
            let (t4, s7) = read_varint(sub, s6)?;
            let (actors_raw, s8) = read_varint(sub, s7)?;
            if t1 != 0x08 || t2 != 0x10 || t3 != 0x18 || t4 != 0x20 || s8 != sub.len() {
                return Err(ArctyponError::InvalidPayload);
            }
            let mounted_packs =
                u16::try_from(packs_raw).map_err(|_| ArctyponError::InvalidPayload)?;
            let actor_count =
                u16::try_from(actors_raw).map_err(|_| ArctyponError::InvalidPayload)?;

            Ok(KernelTelemetry::StateReport {
                tick: SimTick::new(tick_raw),
                state_hash,
                mounted_packs,
                actor_count,
            })
        }
        0x12 => {
            let (len_u64, p1) = read_varint(payload, pos)?;
            let len = usize::try_from(len_u64).map_err(|_| ArctyponError::InvalidPayload)?;
            let end = p1.checked_add(len).ok_or(ArctyponError::MathOverflow)?;
            if end != payload.len() {
                return Err(ArctyponError::InvalidPayload);
            }
            let sub = &payload[p1..end];
            let (t1, s1) = read_varint(sub, 0)?;
            let (slot_raw, s2) = read_varint(sub, s1)?;
            let (t2, s3) = read_varint(sub, s2)?;
            let (total_raw, s4) = read_varint(sub, s3)?;
            let (t3, s5) = read_varint(sub, s4)?;
            let (state_hash, s6) = read_varint(sub, s5)?;
            if t1 != 0x08 || t2 != 0x10 || t3 != 0x18 || s6 != sub.len() {
                return Err(ArctyponError::InvalidPayload);
            }
            let slot = u16::try_from(slot_raw).map_err(|_| ArctyponError::InvalidPayload)?;
            let total_packs =
                u16::try_from(total_raw).map_err(|_| ArctyponError::InvalidPayload)?;

            Ok(KernelTelemetry::DatapackMounted {
                slot,
                total_packs,
                state_hash,
            })
        }
        0x18 => {
            let (code_u64, p1) = read_varint(payload, pos)?;
            if p1 != payload.len() {
                return Err(ArctyponError::InvalidPayload);
            }
            let code = u32::try_from(code_u64).map_err(|_| ArctyponError::InvalidPayload)?;
            Ok(KernelTelemetry::Error { code })
        }
        _ => Err(ArctyponError::InvalidPayload),
    }
}
fn pack_frame_in_place(
    out_buf: &mut [u8],
    reserved_header: usize,
    body_len: usize,
) -> Result<&[u8], ArctyponError> {
    let mut len_varint = [0u8; MAX_VARINT_LEN];
    let body_len_u64 = u64::try_from(body_len).map_err(|_| ArctyponError::MathOverflow)?;
    let varint_bytes = write_varint(body_len_u64, &mut len_varint)?;
    let actual_header = 2 + varint_bytes;
    out_buf[0..2].copy_from_slice(&FRAME_MAGIC);
    out_buf[2..actual_header].copy_from_slice(&len_varint[..varint_bytes]);
    // Shift body left to sit immediately after the compact varint header
    out_buf.copy_within(reserved_header..reserved_header + body_len, actual_header);
    Ok(&out_buf[..actual_header + body_len])
}
fn unwrap_frame(frame_bytes: &[u8]) -> Result<&[u8], ArctyponError> {
    if frame_bytes.len() < 3 || frame_bytes[0..2] != FRAME_MAGIC {
        return Err(ArctyponError::InvalidPayload);
    }
    let (len_u64, body_start) = read_varint(frame_bytes, 2)?;
    let len = usize::try_from(len_u64).map_err(|_| ArctyponError::InvalidPayload)?;
    let body_end = body_start
        .checked_add(len)
        .ok_or(ArctyponError::MathOverflow)?;
    if body_end != frame_bytes.len() {
        return Err(ArctyponError::InvalidPayload);
    }
    Ok(&frame_bytes[body_start..body_end])
}
fn write_varint(mut val: u64, dst: &mut [u8]) -> Result<usize, ArctyponError> {
    let mut i = 0usize;
    loop {
        if i >= dst.len() {
            return Err(ArctyponError::InvalidPayload);
        }
        let byte = (val & 0x7F) as u8;
        val >>= 7;
        if val == 0 {
            dst[i] = byte;
            return Ok(i + 1);
        }
        dst[i] = byte | 0x80;
        i += 1;
    }
}
fn read_varint(src: &[u8], start: usize) -> Result<(u64, usize), ArctyponError> {
    let mut result = 0u64;
    let mut shift = 0u32;
    let mut idx = start;
    while idx < src.len() {
        if shift >= 64 {
            return Err(ArctyponError::InvalidPayload);
        }
        let b = src[idx];
        result |= u64::from(b & 0x7F) << shift;
        idx += 1;
        if (b & 0x80) == 0 {
            return Ok((result, idx));
        }
        shift += 7;
    }
    Err(ArctyponError::InvalidPayload)
}
