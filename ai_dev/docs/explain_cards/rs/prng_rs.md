# 📄 File: `crates/arctypon-types/src/prng.rs`
## 職責
提供確定性偽亂數產生。
## 邏輯流
- 維護 `u64` 狀態。
- `next_u64()` 使用 Xorshift64* 演算法。
- 若 Seed 為 0，自動替換為黃金比例常數，避免死鎖。
## 注意事項
絕對禁止引入外部 `rand` crate。
