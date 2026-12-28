# 📄 File: `crates/arctypon-sim/src/state/step.rs`
## 職責
處理單一 tick 內的狀態推進。
## 邏輯流
1. `tick += 1`, 消耗一次 RNG。
2. 窮盡 match `StepInput` 處理 Spawn, Move, EnergyDelta。
3. Move 包含借用分離的碰撞檢測（先 `get` 算位置，再 `get_mut` 寫入）。
