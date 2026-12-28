//! Constructor for SimState.

use super::SimState;
use alloc::collections::BTreeMap;
use arctypon_types::{CellId, Fixed, Seed, Xorshift64Star};

impl SimState {
    /// 使用給定的 Seed 初始化狀態機
    pub fn new(initial_cells: usize, seed: Seed) -> Self {
        let mut cells = BTreeMap::new();
        for i in 0..initial_cells as u64 {
            cells.insert(CellId(i), Fixed::from_num(0));
        }
        Self {
            tick: 0,
            rng: Xorshift64Star::new(seed),
            cells,
            actors: BTreeMap::new(),
        }
    }
}
