// SPDX-License-Identifier: MIT OR Apache-2.0
//! Arctypon Runtime: Deterministic Actor scheduler and Rhai Grain VM sandbox.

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

pub mod dispatch;
pub mod grain_vm;

pub use dispatch::{Dispatcher, MemoryDispatcher, Placement, RuntimeError};
pub use grain_vm::{ArctyponVm, VmConfig};
