# 📏 Rule Card: 确定性约束
> 適用於 `arctypon-sim` 及任何狀態機。

1. **禁 f32/f64** → 統一使用 `arctypon_types::Fixed` (Fixed<16,16>)。
2. **禁 std::time** → 使用顯式 `tick: u64` 傳參。
3. **禁 HashMap** → 使用 `BTreeMap` 或固定 Seed 的 `hashbrown`。
4. **禁 rand crate** → 自製 xorshift64*/PCG（Seed 顯式）。
5. **重放測試強制**：(seed, inputs) → state hash 必須在 host 與 kernel 建置間逐位元相同。
