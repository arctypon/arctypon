//! State transition logic for SimState.

use super::{
    SimState, StepInput,
    actor::{ActorEntity, Direction},
};
use arctypon_types::{CellId, Fixed};

impl SimState {
    /// 確定性推進一步
    pub fn step(&mut self, inputs: &[StepInput]) {
        self.tick += 1;
        let _random_event = self.rng.next_u64();

        for input in inputs {
            // 窮盡解構：對 enum 逐一匹配，不使用 `_ =>` 萬配
            match *input {
                StepInput::Spawn { id, pos } => {
                    self.actors.insert(
                        id,
                        ActorEntity {
                            id,
                            pos,
                            energy: Fixed::from_num(0),
                        },
                    );
                }
                StepInput::Move { id, dir } => {
                    // 1. 先使用不可變借用來計算與檢查
                    if let Some(actor) = self.actors.get(&id) {
                        let new_pos = match dir {
                            Direction::Forward => CellId(actor.pos.0.saturating_add(1)),
                            Direction::Backward => CellId(actor.pos.0.saturating_sub(1)),
                        };

                        // 檢查新位置是否被其他 actor 佔據
                        let is_occupied = self
                            .actors
                            .values()
                            .any(|other| other.pos == new_pos && other.id != id);

                        // 2. 確認安全後，再取得可變借用進行更新
                        // 合併 if 語句以滿足 clippy::collapsible_if
                        if !is_occupied && let Some(actor_mut) = self.actors.get_mut(&id) {
                            actor_mut.pos = new_pos;
                        }
                    }
                }
                StepInput::EnergyDelta {
                    cell_id,
                    delta_energy,
                } => {
                    if let Some(energy) = self.cells.get_mut(&cell_id) {
                        *energy = energy.saturating_add(delta_energy);
                    }
                }
            }
        }
    }
}
