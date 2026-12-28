// SPDX-License-Identifier: MIT OR Apache-2.0
//! Deterministic seeded PRNG (Xorshift64*).
//!
//! Replaces `rand` crate per contract §2.3. Guarantees identical sequences
//! across host and kernel given the same `Seed`.

use core::fmt;
use serde::{Deserialize, Serialize};

/// Strongly-typed seed to prevent accidental mixing with other u64 values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seed(pub u64);

impl Seed {
    /// Create a new seed from a raw u64.
    pub const fn new(val: u64) -> Self {
        Self(val)
    }
}

impl fmt::Display for Seed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Seed({})", self.0)
    }
}

/// Xorshift64* PRNG.
///
/// Extremely fast, requires only 64 bits of state, and is fully deterministic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Xorshift64Star {
    state: u64,
}

impl Xorshift64Star {
    /// Initialize the PRNG with a given seed.
    ///
    /// If the seed is `0`, it is replaced with the golden ratio constant
    /// (`0x9E3779B97F4A7C15`) to prevent the trivial zero-state lockup.
    pub const fn new(seed: Seed) -> Self {
        let state = if seed.0 == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed.0
        };
        Self { state }
    }

    /// Generate the next pseudo-random `u64`.
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn deterministic_sequence() {
        let mut rng_a = Xorshift64Star::new(Seed(42));
        let mut rng_b = Xorshift64Star::new(Seed(42));

        for _ in 0..100 {
            assert_eq!(rng_a.next_u64(), rng_b.next_u64());
        }
    }

    #[test]
    fn different_seeds_differ() {
        let mut rng_a = Xorshift64Star::new(Seed(42));
        let mut rng_b = Xorshift64Star::new(Seed(43));
        assert_ne!(rng_a.next_u64(), rng_b.next_u64());
    }

    #[test]
    fn zero_seed_lockup_prevented() {
        let mut rng = Xorshift64Star::new(Seed(0));
        let first = rng.next_u64();
        let second = rng.next_u64();
        assert_ne!(first, 0);
        assert_ne!(first, second);
    }
}
