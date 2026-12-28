// SPDX-License-Identifier: MIT OR Apache-2.0
//! Arctypon Save: Deterministic snapshot serialization and integrity verification.
//!
//! `no_std` compatible; supports both zero-allocation slice encoding and `alloc` `Vec` encoding.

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

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use arctypon_types::{ArctyponError, SimTick};
use serde::{Serialize, de::DeserializeOwned};

/// Magic bytes identifying an Arctypon deterministic save snapshot.
pub const SAVE_MAGIC: [u8; 8] = *b"ARCTSAVE";

/// Current supported binary save envelope version.
pub const SAVE_FORMAT_VERSION: u16 = 1;

/// Fixed byte length of [`SaveHeader`].
pub const SAVE_HEADER_SIZE: usize = 32;

/// Metadata header prepended to every serialized snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveHeader {
    /// Binary format version.
    pub version: u16,
    /// Logical simulation tick when the snapshot was captured.
    pub saved_tick: SimTick,
    /// Byte length of the following `postcard` payload.
    pub payload_len: u32,
    /// Deterministic FNV-1a 64-bit checksum of the `postcard` payload.
    pub payload_fnv1a: u64,
}

/// Encode a serializable state snapshot into a caller-provided fixed byte buffer (zero heap).
///
/// Returns the total number of bytes written (`SAVE_HEADER_SIZE + payload_len`).
pub fn encode_snapshot_to_slice<T: Serialize>(
    state: &T,
    tick: SimTick,
    out_buf: &mut [u8],
) -> Result<usize, ArctyponError> {
    if out_buf.len() < SAVE_HEADER_SIZE {
        return Err(ArctyponError::InvalidPayload);
    }

    let payload_area = &mut out_buf[SAVE_HEADER_SIZE..];
    let used_slice =
        postcard::to_slice(state, payload_area).map_err(|_| ArctyponError::InvalidPayload)?;
    let payload_len = used_slice.len();
    let payload_len_u32 = u32::try_from(payload_len).map_err(|_| ArctyponError::MathOverflow)?;
    let checksum = fnv1a_64(used_slice);

    write_header(
        &mut out_buf[..SAVE_HEADER_SIZE],
        tick,
        payload_len_u32,
        checksum,
    );

    SAVE_HEADER_SIZE
        .checked_add(payload_len)
        .ok_or(ArctyponError::MathOverflow)
}

/// Encode a serializable state snapshot into a newly allocated `Vec<u8>`.
#[cfg(feature = "alloc")]
pub fn encode_snapshot_vec<T: Serialize>(
    state: &T,
    tick: SimTick,
) -> Result<Vec<u8>, ArctyponError> {
    let payload = postcard::to_allocvec(state).map_err(|_| ArctyponError::InvalidPayload)?;
    let payload_len_u32 = u32::try_from(payload.len()).map_err(|_| ArctyponError::MathOverflow)?;
    let checksum = fnv1a_64(&payload);

    let total_len = SAVE_HEADER_SIZE
        .checked_add(payload.len())
        .ok_or(ArctyponError::MathOverflow)?;
    let mut out = Vec::with_capacity(total_len);
    out.resize(SAVE_HEADER_SIZE, 0);

    write_header(
        &mut out[..SAVE_HEADER_SIZE],
        tick,
        payload_len_u32,
        checksum,
    );
    out.extend_from_slice(&payload);

    Ok(out)
}

/// Validate header magic, version, bounds, and FNV-1a checksum without deserializing.
pub fn inspect_snapshot(raw: &[u8]) -> Result<(SaveHeader, &[u8]), ArctyponError> {
    if raw.len() < SAVE_HEADER_SIZE {
        return Err(ArctyponError::InvalidPayload);
    }

    if raw[0..8] != SAVE_MAGIC {
        return Err(ArctyponError::InvalidPayload);
    }

    let version_bytes: [u8; 2] = raw[8..10]
        .try_into()
        .map_err(|_| ArctyponError::InvalidPayload)?;
    let version = u16::from_le_bytes(version_bytes);
    if version != SAVE_FORMAT_VERSION {
        return Err(ArctyponError::InvalidPayload);
    }

    let tick_bytes: [u8; 8] = raw[12..20]
        .try_into()
        .map_err(|_| ArctyponError::InvalidPayload)?;
    let saved_tick = SimTick::new(u64::from_le_bytes(tick_bytes));

    let len_bytes: [u8; 4] = raw[20..24]
        .try_into()
        .map_err(|_| ArctyponError::InvalidPayload)?;
    let payload_len = u32::from_le_bytes(len_bytes);

    let hash_bytes: [u8; 8] = raw[24..32]
        .try_into()
        .map_err(|_| ArctyponError::InvalidPayload)?;
    let expected_hash = u64::from_le_bytes(hash_bytes);

    let payload_len_usize =
        usize::try_from(payload_len).map_err(|_| ArctyponError::InvalidPayload)?;
    let end = SAVE_HEADER_SIZE
        .checked_add(payload_len_usize)
        .ok_or(ArctyponError::MathOverflow)?;

    let payload = raw
        .get(SAVE_HEADER_SIZE..end)
        .ok_or(ArctyponError::InvalidPayload)?;

    if fnv1a_64(payload) != expected_hash {
        return Err(ArctyponError::InvalidPayload);
    }

    Ok((
        SaveHeader {
            version,
            saved_tick,
            payload_len,
            payload_fnv1a: expected_hash,
        },
        payload,
    ))
}

/// Verify integrity and deserialize a state snapshot from a raw byte slice.
pub fn decode_snapshot<T: DeserializeOwned>(raw: &[u8]) -> Result<(SaveHeader, T), ArctyponError> {
    let (header, payload) = inspect_snapshot(raw)?;
    let state = postcard::from_bytes::<T>(payload).map_err(|_| ArctyponError::InvalidPayload)?;
    Ok((header, state))
}

fn write_header(dst: &mut [u8], tick: SimTick, payload_len: u32, checksum: u64) {
    dst[0..8].copy_from_slice(&SAVE_MAGIC);
    dst[8..10].copy_from_slice(&SAVE_FORMAT_VERSION.to_le_bytes());
    dst[10..12].copy_from_slice(&0u16.to_le_bytes());
    dst[12..20].copy_from_slice(&tick.as_u64().to_le_bytes());
    dst[20..24].copy_from_slice(&payload_len.to_le_bytes());
    dst[24..32].copy_from_slice(&checksum.to_le_bytes());
}

/// Deterministic FNV-1a 64-bit checksum (aligned with `SimState::state_hash`).
const fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    hash
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use arctypon_sim::{SimState, StepInput};
    use arctypon_types::{ActorId, CellId, Fixed, Seed};

    #[test]
    fn round_trip_sim_state_and_continue_replay() {
        let mut original = SimState::new(4, Seed(99));
        original.step(&[
            StepInput::Spawn {
                id: ActorId(1),
                pos: CellId(0),
            },
            StepInput::EnergyDelta {
                cell_id: CellId(1),
                delta_energy: Fixed::from_num(50),
            },
        ]);

        let tick = SimTick::new(original.tick);
        let bytes = encode_snapshot_vec(&original, tick).unwrap();

        // Also verify zero-allocation slice encoding produces identical bytes
        let mut fixed_buf = [0u8; 512];
        let written = encode_snapshot_to_slice(&original, tick, &mut fixed_buf).unwrap();
        assert_eq!(&fixed_buf[..written], bytes.as_slice());

        let (header, mut restored) = decode_snapshot::<SimState>(&bytes).unwrap();
        assert_eq!(header.saved_tick, tick);
        assert_eq!(restored, original);
        assert_eq!(restored.state_hash(), original.state_hash());

        // Advance both worlds further and confirm bit-identical divergence-free replay
        let next_step = [StepInput::EnergyDelta {
            cell_id: CellId(2),
            delta_energy: Fixed::from_num(25),
        }];
        original.step(&next_step);
        restored.step(&next_step);
        assert_eq!(restored.state_hash(), original.state_hash());
    }

    #[test]
    fn corrupted_byte_is_rejected_by_checksum() {
        let state = SimState::new(2, Seed(7));
        let mut bytes = encode_snapshot_vec(&state, SimTick::new(0)).unwrap();

        // Flip one bit inside the payload
        let last_idx = bytes.len() - 1;
        bytes[last_idx] ^= 0x01;

        assert_eq!(
            decode_snapshot::<SimState>(&bytes),
            Err(ArctyponError::InvalidPayload)
        );
    }
}
