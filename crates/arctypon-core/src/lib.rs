//! Arctypon OS Core
//!
//! Actor model and allocator-generic Mailbox.
//!
//! alloc: yes — Mailbox uses heap allocation for the internal ring buffer.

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

// 讓測試模組可以使用 std (例如 dispatch.rs 中的 Mutex)
#[cfg(test)]
extern crate std;

pub mod dispatch;
pub mod formula;
pub mod mailbox;
pub mod serialize;
pub mod utility_ai;

pub use formula::FormulaProgram;
pub use mailbox::Mailbox;
pub use serialize::{MAX_PAYLOAD_SIZE, try_serialize};
pub use utility_ai::{UtilityBrain, UtilityScore, evaluate_brain};
