//! Deterministic grid state machine module.

use alloc::collections::BTreeMap;
use arctypon_types::{ActorId, CellId, Fixed, Xorshift64Star};
use serde::{Deserialize, Serialize};

pub mod actor;
mod hash;
mod new;
mod step;

#[cfg(test)]
mod tests;

/// 系統狀態 (tick + 網格狀態 + PRNG + Actors)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimState {
    /// 當前系統推進的 tick 數
    pub tick: u64,
    /// 確定性偽亂數產生器
    pub rng: Xorshift64Star,
    /// 網格狀態：CellId -> 能量值。
    pub cells: BTreeMap<CellId, Fixed>,
    /// 場上的 Actors：ActorId -> ActorEntity。
    pub actors: BTreeMap<ActorId, actor::ActorEntity>,
}

/// 每一步的輸入指令
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepInput {
    /// 生成一個新的 Actor
    Spawn {
        /// Actor ID
        id: ActorId,
        /// 初始位置
        pos: CellId,
    },
    /// 移動 Actor
    Move {
        /// Actor ID
        id: ActorId,
        /// 移動方向
        dir: actor::Direction,
    },
    /// 改變單一網格能量
    EnergyDelta {
        /// 目標網格
        cell_id: CellId,
        /// 能量變化量
        delta_energy: Fixed,
    },
}
