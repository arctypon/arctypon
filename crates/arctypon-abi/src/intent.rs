// SPDX-License-Identifier: MIT OR Apache-2.0
//! Sans-IO intent definitions and KAL (`KernelCapability`) interface contract.

use crate::capability::{Cap, CapabilityMask, PermEmitMsg, PermReadDatapack};
use arctypon_types::{ActorId, ArctyponError, EntryKind, ResourceId, SimTick};

/// Pure data intent emitted by `arctypon-runtime` or `arctypon-core` (Sans-IO).
///
/// Side effects are never executed directly inside the VM; instead, intents are
/// polled by the outer driver (`kernel` or `arctypon-sim`) and arbitrated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbiIntent {
    /// Send a numeric command/event code to another Actor.
    EmitActorEvent {
        /// Originating Actor ID.
        source: ActorId,
        /// Destination Actor ID.
        target: ActorId,
        /// Namespaced event identifier (e.g. `arctypon:actor/notify`).
        event_id: ResourceId,
        /// Deterministic integer argument payload.
        arg: i64,
    },
    /// Request a deterministic state snapshot checkpoint.
    RequestCheckpoint {
        /// Originating Actor ID.
        source: ActorId,
        /// Logical tick at which the snapshot was requested.
        tick: SimTick,
    },
}

/// Kernel Abstraction Layer (KAL) implemented by both `kernel` (`OSTD`) and `arctypon-sim`.
pub trait KernelCapability: Send + Sync {
    /// Return the current deterministic logical tick injected by the host/kernel loop.
    fn current_tick(&self) -> SimTick;

    /// Dispatch a validated actor message using an unforgeable [`Cap<PermEmitMsg>`] token.
    fn send_actor_event(
        &self,
        cap: Cap<PermEmitMsg>,
        target: ActorId,
        event_id: ResourceId,
        arg: i64,
    ) -> Result<(), ArctyponError>;

    /// Read a zero-copy resource payload from mounted datapacks using [`Cap<PermReadDatapack>`].
    fn read_datapack(
        &self,
        cap: Cap<PermReadDatapack>,
        resource: &ResourceId,
    ) -> Result<(EntryKind, &[u8]), ArctyponError>;

    /// Query the capability bitmask granted to a specific Actor.
    fn actor_capabilities(&self, actor: ActorId) -> Result<CapabilityMask, ArctyponError>;
}
