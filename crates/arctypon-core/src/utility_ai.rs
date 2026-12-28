// SPDX-License-Identifier: MIT OR Apache-2.0
//! Zero-allocation, integer fixed-point Utility AI decision pipeline (inspired by `Cranium`).
//!
//! Decouples world observation (`ContextFetcher`), deterministic integer scoring
//! (`Consideration`, `0..=1000`), and Sans-IO intent emission (`ActionHandler`)
//! without heap allocations or hardware floating-point operations.

use arctypon_abi::AbiIntent;
use arctypon_types::ActorId;

/// Deterministic fixed-point utility score bounded to `0..=1000` (permille).
///
/// Avoids hardware FPU/SSE context switches in kernel mode and guarantees
/// bit-exact cross-platform replay determinism.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UtilityScore(u16);

impl UtilityScore {
    /// Minimum possible utility score (`0`).
    pub const ZERO: Self = Self(0);

    /// Maximum possible utility score (`1000`, representing 100.0%).
    pub const MAX: Self = Self(1000);

    /// Construct a bounded [`UtilityScore`], clamping values above `1000`.
    #[inline]
    pub const fn new(raw: u16) -> Self {
        if raw > 1000 { Self::MAX } else { Self(raw) }
    }

    /// Return the underlying permille integer (`0..=1000`).
    #[inline]
    pub const fn as_u16(self) -> u16 {
        self.0
    }

    /// Compute a linear response curve `(value - min) / (max - min)` scaled to `0..=1000`.
    ///
    /// Uses 64-bit intermediate integer math to prevent overflow.
    #[inline]
    pub const fn linear_curve(value: i64, min: i64, max: i64) -> Self {
        if max <= min {
            return if value >= max { Self::MAX } else { Self::ZERO };
        }
        if value <= min {
            return Self::ZERO;
        }
        if value >= max {
            return Self::MAX;
        }
        let num = (value as i128 - min as i128) * 1000;
        let den = max as i128 - min as i128;
        let scaled = (num / den) as u16;
        Self::new(scaled)
    }

    /// Compute an inverse linear response curve (`1000 - linear_curve`), useful for
    /// proximity or scarcity scoring (closer distance / lower energy -> higher score).
    #[inline]
    pub const fn inverse_linear_curve(value: i64, min: i64, max: i64) -> Self {
        let forward = Self::linear_curve(value, min, max).0;
        Self(1000 - forward)
    }

    /// Combine two utility scores via fixed-point multiplication `(a * b) / 1000`.
    #[inline]
    pub const fn combine_mul(self, other: Self) -> Self {
        let prod = (self.0 as u32) * (other.0 as u32);
        Self::new((prod / 1000) as u16)
    }
}

/// Four-stage zero-allocation Utility AI brain (`ContextFetcher -> Consideration -> ActionHandler`).
pub trait UtilityBrain<WorldView, Candidate: Copy> {
    /// Stage 1 (`ContextFetcher`): Filter read-only `world` into caller-provided `out_buf`.
    ///
    /// Returns the number of valid candidate contexts written to `out_buf`.
    fn fetch_contexts(&self, world: &WorldView, out_buf: &mut [Candidate]) -> usize;

    /// Stage 2 (`Consideration`): Evaluate a single candidate and return its deterministic
    /// [`UtilityScore`], or `None` if the candidate is disqualified.
    fn score_candidate(&self, world: &WorldView, candidate: &Candidate) -> Option<UtilityScore>;

    /// Stage 3 (`ActionHandler`): Convert the winning candidate into a pure-data [`AbiIntent`].
    fn build_intent(&self, self_actor: ActorId, candidate: &Candidate) -> AbiIntent;
}

/// Evaluate a [`UtilityBrain`] over a stack-allocated scratch slice (`out_buf`) with zero heap.
///
/// Tie-breaking is strictly deterministic: earlier candidates in `out_buf` win on equal scores.
pub fn evaluate_brain<W, C: Copy, B: UtilityBrain<W, C>>(
    brain: &B,
    world: &W,
    self_actor: ActorId,
    scratch_buf: &mut [C],
) -> Option<(UtilityScore, AbiIntent)> {
    let count = brain
        .fetch_contexts(world, scratch_buf)
        .min(scratch_buf.len());
    let mut best: Option<(UtilityScore, C)> = None;

    let mut idx = 0usize;
    while idx < count {
        let cand = scratch_buf[idx];
        if let Some(score) = brain.score_candidate(world, &cand)
            && score > UtilityScore::ZERO
        {
            match best {
                None => best = Some((score, cand)),
                Some((best_score, _)) if score > best_score => {
                    best = Some((score, cand));
                }
                Some(_) => {}
            }
        }
        idx += 1;
    }

    best.map(|(score, winner)| (score, brain.build_intent(self_actor, &winner)))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use arctypon_types::ResourceId;

    const EVENT_HARVEST: ResourceId = match ResourceId::parse("arctypon:sim/energy_delta") {
        Ok(id) => id,
        Err(_) => panic!("valid constant ResourceId"),
    };

    #[derive(Clone, Copy)]
    struct CellCandidate {
        cell_id: u64,
        energy: i64,
        distance: i64,
    }

    struct MockWorld {
        cells: [CellCandidate; 3],
    }

    struct HarvesterBrain;

    impl UtilityBrain<MockWorld, CellCandidate> for HarvesterBrain {
        fn fetch_contexts(&self, world: &MockWorld, out_buf: &mut [CellCandidate]) -> usize {
            let mut written = 0usize;
            for cell in world.cells {
                if cell.energy > 0 && written < out_buf.len() {
                    out_buf[written] = cell;
                    written += 1;
                }
            }
            written
        }

        fn score_candidate(
            &self,
            _world: &MockWorld,
            candidate: &CellCandidate,
        ) -> Option<UtilityScore> {
            // Disqualify cells too far away
            if candidate.distance > 10 {
                return None;
            }
            let energy_score = UtilityScore::linear_curve(candidate.energy, 0, 100);
            let proximity_score = UtilityScore::inverse_linear_curve(candidate.distance, 0, 10);
            Some(energy_score.combine_mul(proximity_score))
        }

        fn build_intent(&self, self_actor: ActorId, candidate: &CellCandidate) -> AbiIntent {
            AbiIntent::EmitActorEvent {
                source: self_actor,
                target: ActorId(0),
                event_id: EVENT_HARVEST,
                arg: candidate.cell_id as i64,
            }
        }
    }

    #[test]
    fn utility_brain_selects_highest_fixed_point_intent_zero_heap() {
        let world = MockWorld {
            cells: [
                // Cell 0: high energy (90) but far (distance 8 -> proximity 200) => 900 * 200 / 1000 = 180
                CellCandidate {
                    cell_id: 0,
                    energy: 90,
                    distance: 8,
                },
                // Cell 1: moderate energy (70) and very close (distance 2 -> proximity 800) => 700 * 800 / 1000 = 560 (WINNER)
                CellCandidate {
                    cell_id: 1,
                    energy: 70,
                    distance: 2,
                },
                // Cell 2: max energy (100) but out of range (distance 15 -> disqualified)
                CellCandidate {
                    cell_id: 2,
                    energy: 100,
                    distance: 15,
                },
            ],
        };

        let brain = HarvesterBrain;
        let mut scratch = [CellCandidate {
            cell_id: 0,
            energy: 0,
            distance: 0,
        }; 8];

        let decision = evaluate_brain(&brain, &world, ActorId(1), &mut scratch);
        assert_eq!(
            decision,
            Some((
                UtilityScore::new(560),
                AbiIntent::EmitActorEvent {
                    source: ActorId(1),
                    target: ActorId(0),
                    event_id: EVENT_HARVEST,
                    arg: 1,
                }
            ))
        );
    }
}
