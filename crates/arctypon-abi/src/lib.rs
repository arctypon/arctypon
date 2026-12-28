// SPDX-License-Identifier: MIT OR Apache-2.0
//! Arctypon ABI: Host-Kernel shared memory layout and KAL capability contract.
//!
//! alloc: no — pure `repr(C)` data structures and zero-cost capability primitives.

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

#[macro_use]
extern crate ostd_pod;

pub mod capability;
pub mod intent;
pub mod telemetry;

pub use capability::{Cap, CapabilityMask, PermEmitMsg, PermReadDatapack, PermissionMarker};
pub use intent::{AbiIntent, KernelCapability};
pub use telemetry::{
    HostCommand, KernelTelemetry, decode_host_command, decode_kernel_telemetry,
    encode_host_command, encode_kernel_telemetry,
};

use static_assertions::const_assert_eq;

/// Page size assumed by the kernel and host.
pub const PAGE_SIZE: usize = 4096;

/// Maximum payload size for a single actor message (matches postcard buffer).
pub const MAX_PAYLOAD_SIZE: usize = 256;

/// Metadata for a shared memory region between host and kernel.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Pod)]
pub struct SharedRegion {
    /// Physical address of the region base (returned by FrameAllocOptions).
    pub base_paddr: u64,
    /// Kernel virtual address of the region.
    pub vaddr: usize,
    /// Size in bytes; must be a multiple of PAGE_SIZE.
    pub size: usize,
    /// Write cursor for the ring buffer.
    pub ring_head: u64,
    /// Read cursor for the ring buffer.
    pub ring_tail: u64,
}

const_assert_eq!(core::mem::size_of::<SharedRegion>(), 40);
const_assert_eq!(core::mem::align_of::<SharedRegion>(), 8);

/// Fixed-size message packet for actor communication.
#[repr(C)]
#[padding_struct]
#[derive(Pod, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActorMessage {
    /// Target actor ID.
    pub actor_id: u64,
    /// Security capability token (`CapabilityMask` bitflags).
    pub capability_token: u64,
    /// Message kind (discriminant for payload interpretation).
    pub kind: u16,
    /// Length of valid payload in bytes.
    pub payload_len: u16,
    /// Fixed-size payload buffer (zero-padded).
    pub payload: [u8; MAX_PAYLOAD_SIZE],
}

const_assert_eq!(core::mem::size_of::<ActorMessage>(), 280);
const_assert_eq!(core::mem::align_of::<ActorMessage>(), 8);

impl ActorMessage {
    /// Decode `capability_token` into a validated [`CapabilityMask`] (truncating unknown bits).
    #[inline]
    pub const fn capabilities(&self) -> CapabilityMask {
        CapabilityMask::from_bits_truncate(self.capability_token)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn shared_region_layout_locked() {
        assert_eq!(core::mem::size_of::<SharedRegion>(), 40);
    }

    #[test]
    fn actor_message_layout_locked() {
        assert_eq!(core::mem::size_of::<ActorMessage>(), 280);
    }

    #[test]
    fn capability_minting_enforced() {
        let read_only = CapabilityMask::READ_TICK | CapabilityMask::READ_WORLD;
        assert!(Cap::<PermEmitMsg>::try_mint(read_only).is_err());

        let emitter = read_only | CapabilityMask::EMIT_MSG;
        assert!(Cap::<PermEmitMsg>::try_mint(emitter).is_ok());
    }
}
