// SPDX-License-Identifier: MIT OR Apache-2.0
//! Zero-allocation integer utility formula compiler and evaluator (`no_std`, `no_alloc`).
//!
//! Compiles human-readable formulas from `.apack` `EntryKind::UtilityTable` payloads
//! (e.g., `"distance > 8 ? 0 : energy * 10 - distance * 50"`) into a fixed-size stack
//! instruction buffer (`[FormulaOp; MAX_FORMULA_OPS]`) for deterministic `0..=1000` scoring.

use crate::utility_ai::UtilityScore;
use arctypon_types::ArctyponError;

/// Maximum compiled instructions per utility formula (zero heap).
pub const MAX_FORMULA_OPS: usize = 24;

/// Maximum operand stack depth during formula evaluation.
const MAX_EVAL_STACK: usize = 16;

/// Single bytecode instruction for the zero-heap formula evaluator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormulaOp {
    /// Push an immediate 64-bit signed integer constant.
    PushConst(i64),
    /// Push candidate's `energy` variable.
    LoadEnergy,
    /// Push candidate's `distance` variable.
    LoadDistance,
    /// Saturating addition (`a + b`).
    Add,
    /// Saturating subtraction (`a - b`).
    Sub,
    /// Saturating multiplication (`a * b`).
    Mul,
    /// Checked integer division (`a / b`, yields `0` on division by zero).
    Div,
    /// Greater-than comparison (`a > b ? 1 : 0`).
    Gt,
    /// Less-than comparison (`a < b ? 1 : 0`).
    Lt,
    /// Ternary selection (`cond != 0 ? then_val : else_val`).
    Select,
}

/// Precompiled, `Copy`, zero-allocation utility scoring formula.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormulaProgram {
    ops: [FormulaOp; MAX_FORMULA_OPS],
    len: usize,
}

impl FormulaProgram {
    /// Compile a formula string (e.g. `"distance > 8 ? 0 : energy * 10 - distance * 50"`)
    /// into a fixed stack buffer without heap allocations.
    pub fn compile(source: &str) -> Result<Self, ArctyponError> {
        let trimmed = source.trim();
        if trimmed.is_empty() {
            return Err(ArctyponError::InvalidPayload);
        }

        let mut prog = Self {
            ops: [FormulaOp::PushConst(0); MAX_FORMULA_OPS],
            len: 0,
        };

        // Support optional top-level ternary: `<cond> ? <true_expr> : <false_expr>`
        if let Some((cond_str, rest)) = trimmed.split_once('?') {
            let (true_str, false_str) =
                rest.split_once(':').ok_or(ArctyponError::InvalidPayload)?;
            prog.compile_comparison(cond_str)?;
            prog.compile_add_sub(true_str)?;
            prog.compile_add_sub(false_str)?;
            prog.emit(FormulaOp::Select)?;
        } else {
            prog.compile_add_sub(trimmed)?;
        }

        Ok(prog)
    }

    /// Evaluate the compiled formula against `(energy, distance)` and clamp to [`UtilityScore`].
    ///
    /// Returns `None` if the evaluated raw score is `<= 0` (disqualified).
    pub fn evaluate(&self, energy: i64, distance: i64) -> Option<UtilityScore> {
        let mut stack = [0i64; MAX_EVAL_STACK];
        let mut sp = 0usize;

        let mut ip = 0usize;
        while ip < self.len {
            match self.ops[ip] {
                FormulaOp::PushConst(v) => {
                    if sp >= MAX_EVAL_STACK {
                        return None;
                    }
                    stack[sp] = v;
                    sp += 1;
                }
                FormulaOp::LoadEnergy => {
                    if sp >= MAX_EVAL_STACK {
                        return None;
                    }
                    stack[sp] = energy;
                    sp += 1;
                }
                FormulaOp::LoadDistance => {
                    if sp >= MAX_EVAL_STACK {
                        return None;
                    }
                    stack[sp] = distance;
                    sp += 1;
                }
                FormulaOp::Add => {
                    if sp < 2 {
                        return None;
                    }
                    sp -= 1;
                    stack[sp - 1] = stack[sp - 1].saturating_add(stack[sp]);
                }
                FormulaOp::Sub => {
                    if sp < 2 {
                        return None;
                    }
                    sp -= 1;
                    stack[sp - 1] = stack[sp - 1].saturating_sub(stack[sp]);
                }
                FormulaOp::Mul => {
                    if sp < 2 {
                        return None;
                    }
                    sp -= 1;
                    stack[sp - 1] = stack[sp - 1].saturating_mul(stack[sp]);
                }
                FormulaOp::Div => {
                    if sp < 2 {
                        return None;
                    }
                    sp -= 1;
                    let rhs = stack[sp];
                    stack[sp - 1] = if rhs == 0 {
                        0
                    } else {
                        stack[sp - 1].saturating_div(rhs)
                    };
                }
                FormulaOp::Gt => {
                    if sp < 2 {
                        return None;
                    }
                    sp -= 1;
                    stack[sp - 1] = i64::from(stack[sp - 1] > stack[sp]);
                }
                FormulaOp::Lt => {
                    if sp < 2 {
                        return None;
                    }
                    sp -= 1;
                    stack[sp - 1] = i64::from(stack[sp - 1] < stack[sp]);
                }
                FormulaOp::Select => {
                    if sp < 3 {
                        return None;
                    }
                    let else_val = stack[sp - 1];
                    let then_val = stack[sp - 2];
                    let cond = stack[sp - 3];
                    sp -= 2;
                    stack[sp - 1] = if cond != 0 { then_val } else { else_val };
                }
            }
            ip += 1;
        }

        if sp != 1 || stack[0] <= 0 {
            return None;
        }

        let clamped = u16::try_from(stack[0].min(1000)).unwrap_or(1000);
        Some(UtilityScore::new(clamped))
    }

    fn emit(&mut self, op: FormulaOp) -> Result<(), ArctyponError> {
        if self.len >= MAX_FORMULA_OPS {
            return Err(ArctyponError::InvalidPayload);
        }
        self.ops[self.len] = op;
        self.len += 1;
        Ok(())
    }

    fn compile_comparison(&mut self, expr: &str) -> Result<(), ArctyponError> {
        let s = expr.trim();
        if let Some((lhs, rhs)) = s.split_once('>') {
            self.compile_add_sub(lhs)?;
            self.compile_add_sub(rhs)?;
            self.emit(FormulaOp::Gt)
        } else if let Some((lhs, rhs)) = s.split_once('<') {
            self.compile_add_sub(lhs)?;
            self.compile_add_sub(rhs)?;
            self.emit(FormulaOp::Lt)
        } else {
            self.compile_add_sub(s)
        }
    }

    fn compile_add_sub(&mut self, expr: &str) -> Result<(), ArctyponError> {
        let bytes = expr.as_bytes();
        let mut split_pos: Option<(usize, FormulaOp)> = None;
        let mut i = bytes.len();
        while i > 0 {
            i -= 1;
            if bytes[i] == b'+' {
                split_pos = Some((i, FormulaOp::Add));
                break;
            }
            if bytes[i] == b'-' && i > 0 {
                // Ensure '-' is binary subtraction rather than a unary negative sign
                let prev = expr[..i].trim_end();
                if !prev.is_empty()
                    && !prev.ends_with('*')
                    && !prev.ends_with('/')
                    && !prev.ends_with('+')
                    && !prev.ends_with('-')
                {
                    split_pos = Some((i, FormulaOp::Sub));
                    break;
                }
            }
        }

        match split_pos {
            Some((idx, op)) => {
                self.compile_add_sub(&expr[..idx])?;
                self.compile_mul_div(&expr[idx + 1..])?;
                self.emit(op)
            }
            None => self.compile_mul_div(expr),
        }
    }

    fn compile_mul_div(&mut self, expr: &str) -> Result<(), ArctyponError> {
        let bytes = expr.as_bytes();
        let mut split_pos: Option<(usize, FormulaOp)> = None;
        let mut i = bytes.len();
        while i > 0 {
            i -= 1;
            if bytes[i] == b'*' {
                split_pos = Some((i, FormulaOp::Mul));
                break;
            }
            if bytes[i] == b'/' {
                split_pos = Some((i, FormulaOp::Div));
                break;
            }
        }

        match split_pos {
            Some((idx, op)) => {
                self.compile_mul_div(&expr[..idx])?;
                self.compile_atom(&expr[idx + 1..])?;
                self.emit(op)
            }
            None => self.compile_atom(expr),
        }
    }

    fn compile_atom(&mut self, token: &str) -> Result<(), ArctyponError> {
        let t = token.trim();
        if t == "energy" {
            self.emit(FormulaOp::LoadEnergy)
        } else if t == "distance" {
            self.emit(FormulaOp::LoadDistance)
        } else {
            let val = t
                .parse::<i64>()
                .map_err(|_| ArctyponError::InvalidPayload)?;
            self.emit(FormulaOp::PushConst(val))
        }
    }
}
