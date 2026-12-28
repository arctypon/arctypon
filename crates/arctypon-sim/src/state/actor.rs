//! Actor physical entity representation in the simulation.

use arctypon_types::{ActorId, CellId, Fixed};
use serde::{Deserialize, Serialize};

/// 在網格中具有實體的 Actor
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActorEntity {
    /// Actor 的 ID
    pub id: ActorId,
    /// 當前所在 Cell
    pub pos: CellId,
    /// 當前能量（暫存）
    pub energy: Fixed,
}

/// 移動方向（一維線性網格）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    /// 前進 (pos + 1)
    Forward,
    /// 後退 (pos - 1)
    Backward,
}
