// SPDX-License-Identifier: MIT OR Apache-2.0
//! Arctypon OS Core Types (`no_std`, `no_alloc`).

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

pub mod datapack;
pub mod error;
pub mod id;
pub mod math;
pub mod prng;
pub mod resource;
pub mod time;

pub use datapack::{DatapackView, EntryKind};
pub use error::ArctyponError;
pub use id::{ActorId, CellId};
pub use math::Fixed;
pub use prng::{Seed, Xorshift64Star};
pub use resource::ResourceId;
pub use time::{SimDuration, SimTick};
