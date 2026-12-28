// SPDX-License-Identifier: MIT OR Apache-2.0
//! Deterministic fixed-point math (replaces f32/f64 per contract §2.3).

use fixed::types::extra::U16;

/// 32-bit signed fixed-point with 16 fractional bits (Fixed<16,16>).
pub type Fixed = fixed::FixedI32<U16>;

/// π in Fixed<16,16>: round(π × 2^16) = round(205887.4161) = 205887 (≈ 3.1415863).
pub const PI: Fixed = Fixed::from_bits(205_887);

/// e in Fixed<16,16>: round(e × 2^16) = round(178145.1331) = 178145 (≈ 2.7182770).
pub const E: Fixed = Fixed::from_bits(178_145);

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::{E, Fixed, PI};

    #[test]
    fn pi_bits_locked() {
        assert_eq!(PI.to_bits(), 205_887);
    }

    #[test]
    fn e_bits_locked() {
        assert_eq!(E.to_bits(), 178_145);
    }

    #[test]
    fn pi_between_three_and_four() {
        let three = Fixed::from_bits(3 << 16);
        let four = Fixed::from_bits(4 << 16);
        assert!(PI > three);
        assert!(PI < four);
    }

    #[test]
    fn e_between_two_and_three() {
        let two = Fixed::from_bits(2 << 16);
        let three = Fixed::from_bits(3 << 16);
        assert!(E > two);
        assert!(E < three);
    }
}
