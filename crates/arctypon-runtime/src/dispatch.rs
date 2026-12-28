// SPDX-License-Identifier: MIT OR Apache-2.0
//! Deterministic Actor dispatcher and placement definitions.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use arctypon_abi::CapabilityMask;
use arctypon_types::ActorId;

/// Where the actor physically runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// Deterministic simulation on the host.
    Sim,
    /// Native kernel execution.
    Kernel,
    /// Sandboxed Rhai Grain bytecode VM (`no_std`, fuel-metered).
    GrainVm,
}

/// Errors specific to the runtime layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeError {
    /// Actor not found in the routing table.
    ActorNotFound,
    /// Message queue is full (backpressure).
    Backpressure,
    /// Placement mismatch or invalid routing.
    InvalidPlacement,
    /// Capability token rejected.
    Unauthorized,
    /// Sandboxed script trapped (fuel exhausted, runtime error, or invalid call).
    ScriptTrap,
}

/// The core abstraction for routing messages to actors.
pub trait Dispatcher {
    /// Enqueue a raw byte payload for a target actor with a capability bitmask.
    fn enqueue(
        &mut self,
        target: ActorId,
        capability: u64,
        payload: &[u8],
    ) -> Result<(), RuntimeError>;

    /// Query where a specific actor is placed.
    fn placement(&self, id: ActorId) -> Option<Placement>;
}

/// A concrete in-memory implementation of the Dispatcher.
/// Uses `BTreeMap` for deterministic routing and message ordering.
pub struct MemoryDispatcher {
    /// Routing table: `ActorId` -> `Placement`.
    routes: BTreeMap<ActorId, Placement>,
    /// Granted capability masks per registered Actor.
    capabilities: BTreeMap<ActorId, CapabilityMask>,
    /// Queues: `ActorId` -> List of serialized messages.
    queues: BTreeMap<ActorId, Vec<Vec<u8>>>,
}

impl MemoryDispatcher {
    /// Create a new empty dispatcher.
    pub fn new() -> Self {
        Self {
            routes: BTreeMap::new(),
            capabilities: BTreeMap::new(),
            queues: BTreeMap::new(),
        }
    }

    /// Register an actor with its placement and granted capability mask.
    pub fn register_actor(
        &mut self,
        id: ActorId,
        placement: Placement,
        granted_caps: CapabilityMask,
    ) {
        self.routes.insert(id, placement);
        self.capabilities.insert(id, granted_caps);
        self.queues.entry(id).or_default();
    }

    /// Query the capability mask granted to a registered actor.
    pub fn capabilities(&self, id: ActorId) -> Option<CapabilityMask> {
        self.capabilities.get(&id).copied()
    }
}

impl Default for MemoryDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl Dispatcher for MemoryDispatcher {
    fn enqueue(
        &mut self,
        target: ActorId,
        capability: u64,
        payload: &[u8],
    ) -> Result<(), RuntimeError> {
        if !self.routes.contains_key(&target) {
            return Err(RuntimeError::ActorNotFound);
        }

        let mask = CapabilityMask::from_bits_truncate(capability);
        if !mask.contains(CapabilityMask::EMIT_MSG) {
            return Err(RuntimeError::Unauthorized);
        }

        if let Some(queue) = self.queues.get_mut(&target) {
            if queue.len() >= 16 {
                return Err(RuntimeError::Backpressure);
            }
            queue.push(payload.to_vec());
            Ok(())
        } else {
            Err(RuntimeError::ActorNotFound)
        }
    }

    fn placement(&self, id: ActorId) -> Option<Placement> {
        self.routes.get(&id).copied()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn memory_dispatcher_routing_and_capability_check() {
        let mut dispatch = MemoryDispatcher::new();
        let actor = ActorId(1);
        let emit_cap = CapabilityMask::EMIT_MSG.bits();

        dispatch.register_actor(actor, Placement::Sim, CapabilityMask::EMIT_MSG);
        assert_eq!(dispatch.placement(actor), Some(Placement::Sim));

        let payload = [1u8, 2, 3];
        // Without EMIT_MSG bit -> Unauthorized
        assert_eq!(
            dispatch.enqueue(actor, 0, &payload),
            Err(RuntimeError::Unauthorized)
        );
        // With EMIT_MSG bit -> Ok
        assert_eq!(dispatch.enqueue(actor, emit_cap, &payload), Ok(()));
        // Unknown actor
        assert_eq!(
            dispatch.enqueue(ActorId(99), emit_cap, &payload),
            Err(RuntimeError::ActorNotFound)
        );
    }

    #[test]
    fn backpressure_triggers() {
        let mut dispatch = MemoryDispatcher::new();
        let actor = ActorId(1);
        let emit_cap = CapabilityMask::EMIT_MSG.bits();
        dispatch.register_actor(actor, Placement::GrainVm, CapabilityMask::EMIT_MSG);

        let payload = [0u8; 4];
        for _ in 0..16 {
            dispatch.enqueue(actor, emit_cap, &payload).unwrap();
        }

        assert_eq!(
            dispatch.enqueue(actor, emit_cap, &payload),
            Err(RuntimeError::Backpressure)
        );
    }
}
