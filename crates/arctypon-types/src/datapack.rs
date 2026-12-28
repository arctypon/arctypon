// SPDX-License-Identifier: MIT OR Apache-2.0
//! Zero-copy binary datapack reader (`.apack`) for `no_std` + `no_alloc` environments.
//!
//! Layout:
//! - `PackHeader` (56 bytes): magic, format version, entry count, required capability bits, SHA-256.
//! - `EntryTable` (`entry_count * 112` bytes, sorted strictly ascending by `ResourceId::fast_hash`).
//! - `PayloadBlob`: 8-byte aligned raw slices (Rhai Grain bytecode, utility tables, snapshots).

use crate::error::ArctyponError;
use crate::resource::{MAX_NAMESPACE_LEN, MAX_PATH_LEN, ResourceId};

/// Magic header bytes identifying an Arctypon binary datapack.
pub const PACK_MAGIC: [u8; 8] = *b"ARCTPACK";

/// Current supported binary datapack format version.
pub const PACK_FORMAT_VERSION: u16 = 1;

/// Fixed byte size of [`PackHeader`].
pub const PACK_HEADER_SIZE: usize = 56;

/// Fixed byte size of a single serialized directory entry.
pub const PACK_ENTRY_SIZE: usize = 112;

/// Classification of payload bytes stored inside a datapack entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum EntryKind {
    /// Precompiled Rhai Grain bytecode (`.grain`).
    GrainScript = 1,
    /// Fixed-point utility AI scoring table.
    UtilityTable = 2,
    /// Postcard-encoded deterministic state snapshot.
    SaveSnapshot = 3,
    /// Micropb-encoded cross-version metadata or schema payload.
    MicropbPayload = 4,
}

impl EntryKind {
    /// Decode a raw byte discriminant into an [`EntryKind`].
    pub const fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            1 => Some(Self::GrainScript),
            2 => Some(Self::UtilityTable),
            3 => Some(Self::SaveSnapshot),
            4 => Some(Self::MicropbPayload),
            _ => None,
        }
    }
}

/// Validated metadata header of a binary datapack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackHeader {
    /// Format version number.
    pub version: u16,
    /// Number of entries in the sorted directory table.
    pub entry_count: u16,
    /// Capability bitmask (`bitflags`) required by the caller to mount this pack.
    pub required_caps: u64,
    /// SHA-256 digest of the datapack content for integrity verification.
    pub content_sha256: [u8; 32],
}

/// A borrowed, zero-copy view over a validated `.apack` byte slice.
#[derive(Debug, Clone, Copy)]
pub struct DatapackView<'a> {
    raw: &'a [u8],
    header: PackHeader,
}

impl<'a> DatapackView<'a> {
    /// Parse and validate a binary datapack slice without heap allocation.
    ///
    /// Verifies magic bytes, format version, directory bounds, 8-byte payload
    /// alignment, and strict ascending `fast_hash` ordering for binary search.
    pub fn from_bytes(raw: &'a [u8]) -> Result<Self, ArctyponError> {
        if raw.len() < PACK_HEADER_SIZE {
            return Err(ArctyponError::InvalidDatapack);
        }

        if raw[0..8] != PACK_MAGIC {
            return Err(ArctyponError::InvalidDatapack);
        }

        let version = read_u16_le(raw, 8)?;
        if version != PACK_FORMAT_VERSION {
            return Err(ArctyponError::InvalidDatapack);
        }

        let entry_count = read_u16_le(raw, 10)?;
        let required_caps = read_u64_le(raw, 16)?;

        let mut content_sha256 = [0u8; 32];
        content_sha256.copy_from_slice(&raw[24..56]);

        let table_bytes = usize::from(entry_count)
            .checked_mul(PACK_ENTRY_SIZE)
            .ok_or(ArctyponError::MathOverflow)?;
        let data_start = PACK_HEADER_SIZE
            .checked_add(table_bytes)
            .ok_or(ArctyponError::MathOverflow)?;

        if data_start > raw.len() {
            return Err(ArctyponError::InvalidDatapack);
        }

        let mut prev_hash: Option<u64> = None;
        let mut idx = 0usize;
        while idx < usize::from(entry_count) {
            let base = PACK_HEADER_SIZE + idx * PACK_ENTRY_SIZE;
            let (id, kind, offset, length) = parse_entry_at(raw, base)?;

            // Enforce strict ascending hash order so `get()` can safely binary-search.
            if let Some(prev) = prev_hash
                && id.fast_hash() <= prev
            {
                return Err(ArctyponError::InvalidDatapack);
            }
            prev_hash = Some(id.fast_hash());

            // Validate payload slice boundaries and 8-byte alignment.
            let off = usize::try_from(offset).map_err(|_| ArctyponError::InvalidDatapack)?;
            let len = usize::try_from(length).map_err(|_| ArctyponError::InvalidDatapack)?;
            let end = off.checked_add(len).ok_or(ArctyponError::MathOverflow)?;

            if off < data_start || off % 8 != 0 || end > raw.len() {
                return Err(ArctyponError::InvalidDatapack);
            }
            let _ = kind;
            idx += 1;
        }

        Ok(Self {
            raw,
            header: PackHeader {
                version,
                entry_count,
                required_caps,
                content_sha256,
            },
        })
    }

    /// Return the validated header metadata.
    #[inline]
    pub const fn header(&self) -> PackHeader {
        self.header
    }

    /// Look up a resource by [`ResourceId`] in `O(log N)` time with zero allocations.
    pub fn get(&self, target: &ResourceId) -> Result<(EntryKind, &'a [u8]), ArctyponError> {
        let target_hash = target.fast_hash();
        let mut low = 0usize;
        let mut high = usize::from(self.header.entry_count);

        while low < high {
            let mid = low + (high - low) / 2;
            let base = PACK_HEADER_SIZE + mid * PACK_ENTRY_SIZE;
            let (entry_id, kind, offset, length) = parse_entry_at(self.raw, base)?;
            let entry_hash = entry_id.fast_hash();

            if entry_hash < target_hash {
                low = mid + 1;
            } else if entry_hash > target_hash {
                high = mid;
            } else if entry_id == *target {
                let off = usize::try_from(offset).map_err(|_| ArctyponError::InvalidDatapack)?;
                let len = usize::try_from(length).map_err(|_| ArctyponError::InvalidDatapack)?;
                let end = off.checked_add(len).ok_or(ArctyponError::MathOverflow)?;
                return Ok((kind, &self.raw[off..end]));
            } else {
                return Err(ArctyponError::InvalidDatapack);
            }
        }

        Err(ArctyponError::ResourceNotFound)
    }
}

fn parse_entry_at(
    raw: &[u8],
    base: usize,
) -> Result<(ResourceId, EntryKind, u32, u32), ArctyponError> {
    let ns_len = usize::from(raw[base]);
    let path_len = usize::from(raw[base + 1]);
    let kind_raw = raw[base + 2];

    if ns_len > MAX_NAMESPACE_LEN || path_len > MAX_PATH_LEN {
        return Err(ArctyponError::InvalidDatapack);
    }

    let kind = EntryKind::from_raw(kind_raw).ok_or(ArctyponError::InvalidDatapack)?;
    let ns_slice = &raw[base + 4..base + 4 + ns_len];
    let path_slice = &raw[base + 36..base + 36 + path_len];

    let id = ResourceId::from_raw_parts(ns_slice, path_slice)
        .map_err(|_| ArctyponError::InvalidResourceId)?;

    let offset = read_u32_le(raw, base + 104)?;
    let length = read_u32_le(raw, base + 108)?;

    Ok((id, kind, offset, length))
}

fn read_u16_le(buf: &[u8], offset: usize) -> Result<u16, ArctyponError> {
    let end = offset.checked_add(2).ok_or(ArctyponError::MathOverflow)?;
    let slice = buf.get(offset..end).ok_or(ArctyponError::InvalidDatapack)?;
    let bytes: [u8; 2] = slice
        .try_into()
        .map_err(|_| ArctyponError::InvalidDatapack)?;
    Ok(u16::from_le_bytes(bytes))
}

fn read_u32_le(buf: &[u8], offset: usize) -> Result<u32, ArctyponError> {
    let end = offset.checked_add(4).ok_or(ArctyponError::MathOverflow)?;
    let slice = buf.get(offset..end).ok_or(ArctyponError::InvalidDatapack)?;
    let bytes: [u8; 4] = slice
        .try_into()
        .map_err(|_| ArctyponError::InvalidDatapack)?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_u64_le(buf: &[u8], offset: usize) -> Result<u64, ArctyponError> {
    let end = offset.checked_add(8).ok_or(ArctyponError::MathOverflow)?;
    let slice = buf.get(offset..end).ok_or(ArctyponError::InvalidDatapack)?;
    let bytes: [u8; 8] = slice
        .try_into()
        .map_err(|_| ArctyponError::InvalidDatapack)?;
    Ok(u64::from_le_bytes(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_and_query_zero_copy_pack() {
        let id = match ResourceId::parse("arctypon:boot/init") {
            Ok(v) => v,
            Err(_) => return,
        };

        // 56 (header) + 112 (1 entry) = 168 bytes (already 8-byte aligned: 168 % 8 == 0)
        let payload = b"GRAIN_BC";
        let mut pack = [0u8; 176];
        pack[0..8].copy_from_slice(&PACK_MAGIC);
        pack[8..10].copy_from_slice(&PACK_FORMAT_VERSION.to_le_bytes());
        pack[10..12].copy_from_slice(&1u16.to_le_bytes());
        pack[16..24].copy_from_slice(&0b0101u64.to_le_bytes());

        // Entry 0 at offset 56
        let ns = id.namespace().as_bytes();
        let path = id.path().as_bytes();
        pack[56] = ns.len() as u8;
        pack[57] = path.len() as u8;
        pack[58] = EntryKind::GrainScript as u8;
        pack[60..60 + ns.len()].copy_from_slice(ns);
        pack[92..92 + path.len()].copy_from_slice(path);
        pack[160..164].copy_from_slice(&168u32.to_le_bytes());
        pack[164..168].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        pack[168..176].copy_from_slice(payload);

        let view = DatapackView::from_bytes(&pack);
        assert!(view.is_ok());
        if let Ok(v) = view {
            assert_eq!(v.header().required_caps, 0b0101);
            assert_eq!(v.get(&id), Ok((EntryKind::GrainScript, &b"GRAIN_BC"[..])));
        }
    }
}
