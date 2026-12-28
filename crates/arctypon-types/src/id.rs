// SPDX-License-Identifier: MIT OR Apache-2.0
//! Strongly-typed identifiers.
//!
//! Prevents mixing up Actor IDs and Cell IDs at compile time (zero-cost).

use core::fmt;
use serde::{Deserialize, Serialize};

/// Unique identifier for an Actor in the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ActorId(pub u64);

/// Unique identifier for a Grid Cell in the simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CellId(pub u64);

impl fmt::Display for ActorId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Actor({})", self.0)
    }
}

impl fmt::Display for CellId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Cell({})", self.0)
    }
}
