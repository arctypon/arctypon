# 📦 Crate: arctypon-sim
## 職責邊界
確定性狀態機與物理推演。不包含 Actor Mailbox 的實際網路/內核收發。
## 核心公開 API
- `SimState` (包含 tick, rng, cells, actors)
- `StepInput` (Spawn, Move, EnergyDelta)
- `SimState::step(&mut self, inputs: &[StepInput])`
- `SimState::state_hash(&self) -> u64`
## 關鍵決策
- 狀態表示：使用 `BTreeMap` 而非 `HashMap`，保證遍歷順序。
- 哈希：使用 `postcard` 序列化後進行 FNV-1a。
