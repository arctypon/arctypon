// SPDX-License-Identifier: MIT OR Apache-2.0
//! Arctypon deterministic simulation
//!
//! alloc: yes — BTreeMap is used for deterministic ordering of grid cells.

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

extern crate alloc;

pub mod abi_bridge;
pub mod datapack_mount;
pub mod hybrid_ai;
pub mod state;
pub mod telemetry_link;

pub use abi_bridge::SimKernelHost;
pub use datapack_mount::DatapackRegistry;
pub use hybrid_ai::GridHarvesterBrain;
pub use state::{SimState, StepInput};
