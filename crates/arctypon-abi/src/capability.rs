// SPDX-License-Identifier: MIT OR Apache-2.0
//! Capability bitmasks (`bitflags`) and compile-time unforgeable ZST tokens.

use arctypon_types::ArctyponError;
use bitflags::bitflags;
use core::marker::PhantomData;

bitflags! {
    /// 64-bit capability bitmask aligned with `ActorMessage::capability_token`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct CapabilityMask: u64 {
        /// Read deterministic logical clock (`SimTick`).
        const READ_TICK      = 1 << 0;
        /// Emit asynchronous messages or intents to other Actors.
        const EMIT_MSG       = 1 << 1;
        /// Query read-only world/simulation state views.
        const READ_WORLD     = 1 << 2;
        /// Read entries from mounted binary datapacks (`.apack`).
        const READ_DATAPACK  = 1 << 3;
        /// Execute sandboxed Rhai Grain bytecode inside `arctypon-runtime`.
        const EXEC_GRAIN     = 1 << 4;
        /// Emit diagnostic logs over UART / SSH debug console.
        const EMIT_LOG       = 1 << 5;
        /// Request state snapshot persistence (`arctypon-save`).
        const SAVE_SNAPSHOT  = 1 << 6;
        /// Claim exclusive ownership of a hardware device descriptor in Ring 3.
        const DRIVER_CLAIM   = 1 << 7;
        /// Map an isolated physical MMIO region into a Ring 3 `VmSpace`.
        const MMIO_MAP       = 1 << 8;
        /// Request mediated programmed I/O (PIO) port access via Hardware Broker.
        const PIO_GRANT      = 1 << 9;
        /// Request bus-master DMA buffer mapping (requires active IOMMU in release).
        const DMA_MAP        = 1 << 10;
        /// Bind a hardware interrupt vector to a Ring 3 capsule notification channel.
        const IRQ_BIND       = 1 << 11;

    }
}

impl CapabilityMask {
    /// Verify that `self` contains all capability bits specified in `required`.
    #[inline]
    pub const fn require(self, required: Self) -> Result<(), ArctyponError> {
        if self.contains(required) {
            Ok(())
        } else {
            Err(ArctyponError::PermissionDenied)
        }
    }
}

/// Marker trait for compile-time capability permissions (inspired by `capsec`).
pub trait PermissionMarker: sealed::Sealed {
    /// Corresponding runtime bitmask flag for this permission.
    const MASK: CapabilityMask;
}

mod sealed {
    pub trait Sealed {}
}

/// Compile-time marker for emitting actor messages.
#[derive(Debug, Clone, Copy)]
pub struct PermEmitMsg;
impl sealed::Sealed for PermEmitMsg {}
impl PermissionMarker for PermEmitMsg {
    const MASK: CapabilityMask = CapabilityMask::EMIT_MSG;
}

/// Compile-time marker for mounting or reading datapacks.
#[derive(Debug, Clone, Copy)]
pub struct PermReadDatapack;
impl sealed::Sealed for PermReadDatapack {}
impl PermissionMarker for PermReadDatapack {
    const MASK: CapabilityMask = CapabilityMask::READ_DATAPACK;
}

/// Zero-sized, unforgeable compile-time capability token (`# ![forbid(unsafe_code)]`).
///
/// Can only be minted inside `arctypon-abi` after validating a [`CapabilityMask`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cap<P: PermissionMarker> {
    _marker: PhantomData<P>,
}

impl<P: PermissionMarker> Cap<P> {
    /// Attempt to mint a compile-time capability token from a dynamic bitmask.
    #[inline]
    pub const fn try_mint(mask: CapabilityMask) -> Result<Self, ArctyponError> {
        if mask.contains(P::MASK) {
            Ok(Self {
                _marker: PhantomData,
            })
        } else {
            Err(ArctyponError::PermissionDenied)
        }
    }
}
