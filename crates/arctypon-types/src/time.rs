// SPDX-License-Identifier: MIT OR Apache-2.0
//! Deterministic monotonic logical clock (`SimTick` and `SimDuration`).
//!
//! Replaces ambient hardware clock queries so `Sans-IO` state machines and
//! `arctypon-sim` replay loops remain bit-for-bit deterministic.

use core::fmt;
use serde::{Deserialize, Serialize};

/// Monotonic logical tick counter injected externally into state machines.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct SimTick(pub u64);

/// Logical tick duration for timeouts and scheduling intervals.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct SimDuration(pub u64);

impl SimTick {
    /// Origin tick (`0`).
    pub const ZERO: Self = Self(0);

    /// Maximum representable tick.
    pub const MAX: Self = Self(u64::MAX);

    /// Construct a logical tick from raw `u64`.
    #[inline]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Return the underlying raw `u64` counter.
    #[inline]
    pub const fn as_u64(self) -> u64 {
        self.0
    }

    /// Advance this tick by `duration`, saturating at `SimTick::MAX`.
    #[inline]
    pub const fn saturating_add(self, duration: SimDuration) -> Self {
        Self(self.0.saturating_add(duration.0))
    }

    /// Compute elapsed duration since `earlier`, saturating at `SimDuration::ZERO`.
    #[inline]
    pub const fn saturating_duration_since(self, earlier: Self) -> SimDuration {
        SimDuration(self.0.saturating_sub(earlier.0))
    }
}

impl SimDuration {
    /// Zero-length duration.
    pub const ZERO: Self = Self(0);

    /// Maximum representable duration.
    pub const MAX: Self = Self(u64::MAX);

    /// Construct a duration from raw tick count.
    #[inline]
    pub const fn from_ticks(ticks: u64) -> Self {
        Self(ticks)
    }

    /// Return the underlying raw tick count.
    #[inline]
    pub const fn as_u64(self) -> u64 {
        self.0
    }

    /// Add two durations with saturation.
    #[inline]
    pub const fn saturating_add(self, rhs: Self) -> Self {
        Self(self.0.saturating_add(rhs.0))
    }

    /// Subtract two durations with saturation.
    #[inline]
    pub const fn saturating_sub(self, rhs: Self) -> Self {
        Self(self.0.saturating_sub(rhs.0))
    }
}

impl fmt::Display for SimTick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Tick({})", self.0)
    }
}

impl fmt::Display for SimDuration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Duration({}t)", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{SimDuration, SimTick};

    #[test]
    fn tick_saturating_math() {
        let t0 = SimTick::new(100);
        let d = SimDuration::from_ticks(25);
        let t1 = t0.saturating_add(d);
        assert_eq!(t1, SimTick::new(125));
        assert_eq!(t1.saturating_duration_since(t0), d);
        assert_eq!(t0.saturating_duration_since(t1), SimDuration::ZERO);
        assert_eq!(SimTick::MAX.saturating_add(d), SimTick::MAX);
    }

    #[test]
    fn duration_saturating_math() {
        let a = SimDuration::from_ticks(10);
        let b = SimDuration::from_ticks(30);
        assert_eq!(a.saturating_sub(b), SimDuration::ZERO);
        assert_eq!(SimDuration::MAX.saturating_add(a), SimDuration::MAX);
    }
}
