// SPDX-License-Identifier: MIT OR Apache-2.0
//! Ring 3 Self-Evolution Evaluator, Batch Tournament, and Generation Rollback Ledger.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use arctypon_abi::CapabilityMask;

/// Sans-IO host abstraction decoupling automation recipes from OS filesystem/QEMU I/O.
pub trait AutomationHost {
    /// Log a diagnostic message.
    fn log(&mut self, msg: &str);

    /// Compile `.rhai` source text into zero-residual `.rgrn` bytecode and return its FNV-1a hash.
    fn compile_and_seal(
        &mut self,
        id: &str,
        script_src: &str,
        requested_caps: CapabilityMask,
    ) -> Result<u64, String>;

    /// Execute a sealed `.rgrn` candidate and return deterministic `(ticks_used, metric_score)`.
    fn measure_candidate(&mut self, id: &str, rgrn_hash: u64) -> Result<(u64, i64), String>;
}

/// Candidate blueprint proposed by the Ring 3 Self-Evolution Service Actor.
#[derive(Debug, Clone)]
pub struct EvolutionCandidate {
    /// Candidate identifier.
    pub id: String,
    /// Rhai source code to be compiled into `.rgrn` and sealed.
    pub script_src: String,
    /// Requested capability mask (must remain a subset of `envelope_ceiling`).
    pub requested_caps: CapabilityMask,
}

/// Deterministic outcome of evaluating a Ring 3 self-evolution candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvolutionVerdict {
    /// Candidate passed capability gate, sealed cleanly, and beat reference beyond `noise_floor`.
    PromoteProposal {
        /// Deterministic FNV-1a hash of the sealed `.rgrn` candidate.
        rgrn_hash: u64,
        /// Measured benchmark score.
        score: i64,
        /// Improvement delta over current reference score.
        delta: i64,
    },
    /// Candidate is valid but improvement did not exceed `noise_floor`.
    KeepReference {
        /// Measured benchmark score.
        score: i64,
    },
    /// Candidate violated capability monotonicity (`requested_caps` exceeded `envelope_ceiling`).
    RejectedCapabilityEscalation,
    /// Candidate failed compilation or measurement.
    RejectedExecutionFault(String),
}

/// Outcome of evaluating a batch of candidates in a single evolution round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchTournamentResult {
    /// Best candidate ID if a valid promotion proposal emerged.
    pub winner_id: Option<String>,
    /// Sealed `.rgrn` hash of the winning candidate.
    pub winner_rgrn_hash: Option<u64>,
    /// Winning score (or existing reference score if no candidate beat `noise_floor`).
    pub best_score: i64,
    /// Count of candidates rejected due to capability escalation or execution fault.
    pub eliminated_count: usize,
}

/// Immutable archive record for a promoted Ring 3 policy generation (`SaveAddress` slot).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerationRecord {
    /// Monotonically increasing generation index (`0` = genesis reference).
    pub generation: u64,
    /// Candidate or baseline identifier.
    pub label: String,
    /// Sealed `.rgrn` FNV-1a fingerprint.
    pub rgrn_hash: u64,
    /// Logical `SaveAddress` partition slot for deterministic rollback.
    pub save_slot: u16,
    /// Verified benchmark score of this generation.
    pub score: i64,
}

/// Archive-backed generation ledger enforcing `EVOLVE_PROMOTE` / `REFERENCE_SWAP` separation
/// and bounded history retention for instant rollback.
#[derive(Debug, Clone)]
pub struct GenerationLedger {
    records: Vec<GenerationRecord>,
    active_index: usize,
    max_history: usize,
}

impl GenerationLedger {
    /// Initialize ledger with the genesis reference generation (`generation = 0`).
    pub fn new(genesis: GenerationRecord, max_history: usize) -> Self {
        let cap = if max_history < 2 { 2 } else { max_history };
        let mut records = Vec::with_capacity(cap);
        records.push(genesis);
        Self {
            records,
            active_index: 0,
            max_history: cap,
        }
    }

    /// Return the currently active `reference` generation.
    pub fn active(&self) -> Option<&GenerationRecord> {
        self.records.get(self.active_index)
    }

    /// Commit a governance-approved `REFERENCE_SWAP` into the next `SaveAddress` slot.
    pub fn commit_reference_swap(
        &mut self,
        label: &str,
        rgrn_hash: u64,
        save_slot: u16,
        score: i64,
    ) -> GenerationRecord {
        let next_gen = self.active().map_or(1, |r| r.generation.saturating_add(1));
        if self.active_index + 1 < self.records.len() {
            self.records.truncate(self.active_index + 1);
        }
        let rec = GenerationRecord {
            generation: next_gen,
            label: label.to_string(),
            rgrn_hash,
            save_slot,
            score,
        };
        if self.records.len() >= self.max_history {
            self.records.remove(0);
        }
        self.records.push(rec.clone());
        self.active_index = self.records.len() - 1;
        rec
    }

    /// Roll back active `reference` to the immediately preceding archived generation.
    pub fn rollback_previous(&mut self) -> Option<&GenerationRecord> {
        if self.active_index == 0 {
            return None;
        }
        self.active_index -= 1;
        self.active()
    }
}

/// Ring 3 Self-Evolution Evaluator: compiles, checks capability monotonicity, and runs tournaments.
pub struct Ring3EvolutionEvaluator {
    envelope_ceiling: CapabilityMask,
    reference_score: i64,
    noise_floor: i64,
}

impl Ring3EvolutionEvaluator {
    /// Create a new evaluator bounded by `envelope_ceiling` and current `reference_score`.
    pub const fn new(
        envelope_ceiling: CapabilityMask,
        reference_score: i64,
        noise_floor: i64,
    ) -> Self {
        Self {
            envelope_ceiling,
            reference_score,
            noise_floor,
        }
    }

    /// Evaluate a single candidate against the immutable capability ceiling and noise floor.
    pub fn evaluate<H: AutomationHost>(
        &self,
        host: &mut H,
        candidate: &EvolutionCandidate,
    ) -> EvolutionVerdict {
        if !self.envelope_ceiling.contains(candidate.requested_caps) {
            return EvolutionVerdict::RejectedCapabilityEscalation;
        }

        let rgrn_hash = match host.compile_and_seal(
            &candidate.id,
            &candidate.script_src,
            candidate.requested_caps,
        ) {
            Ok(h) => h,
            Err(err) => return EvolutionVerdict::RejectedExecutionFault(err),
        };

        let (_ticks, score) = match host.measure_candidate(&candidate.id, rgrn_hash) {
            Ok(m) => m,
            Err(err) => return EvolutionVerdict::RejectedExecutionFault(err),
        };

        let delta = score.saturating_sub(self.reference_score);
        if delta > self.noise_floor {
            EvolutionVerdict::PromoteProposal {
                rgrn_hash,
                score,
                delta,
            }
        } else {
            EvolutionVerdict::KeepReference { score }
        }
    }

    /// Evaluate a batch of candidates, eliminate invalid ones, and select the highest-scoring
    /// promotion proposal (tie-breaking deterministically by earliest slice order).
    pub fn evaluate_batch<H: AutomationHost>(
        &self,
        host: &mut H,
        candidates: &[EvolutionCandidate],
    ) -> BatchTournamentResult {
        let mut winner_id: Option<String> = None;
        let mut winner_rgrn_hash: Option<u64> = None;
        let mut best_score = self.reference_score;
        let mut eliminated_count = 0usize;

        for cand in candidates {
            match self.evaluate(host, cand) {
                EvolutionVerdict::PromoteProposal {
                    rgrn_hash, score, ..
                } => {
                    if score > best_score {
                        best_score = score;
                        winner_id = Some(cand.id.clone());
                        winner_rgrn_hash = Some(rgrn_hash);
                    }
                }
                EvolutionVerdict::KeepReference { .. } => {}
                EvolutionVerdict::RejectedCapabilityEscalation
                | EvolutionVerdict::RejectedExecutionFault(_) => {
                    eliminated_count = eliminated_count.saturating_add(1);
                }
            }
        }

        BatchTournamentResult {
            winner_id,
            winner_rgrn_hash,
            best_score,
            eliminated_count,
        }
    }
}
