# 🃏 Card: arctypon-sim
> 隸屬於 Arctypon OS 全局合約 v3。

## 狀態
- **版本**：`0.0.0`（在庫未發佈）
- **特性**：`alloc: yes`（使用 BTreeMap 與 postcard 序列化）
- **測試**：3 tests passed（重放、碰撞、哈希）
- **里程碑**：完成確定性 Actor 移動與碰撞系統，並實作狀態哈希。

## 模組結構（極度模組化）
- `state/mod.rs`：定義 `SimState` 與 `StepInput`。
- `state/actor.rs`：定義 `ActorEntity` 與 `Direction`。
- `state/new.rs`：初始化狀態機與 PRNG。
- `state/step.rs`：處理 `Spawn`、`Move`（含碰撞）、`EnergyDelta`。
- `state/hash.rs`：使用 `postcard` 與 FNV-1a 計算狀態哈希。
- `state/tests.rs`：單元測試。

## 設計決策與踩坑
- **窮盡解構**：`step.rs` 中對 `StepInput` 的 `match` 嚴格遵循 `rule_card_exhaustive_destructuring`，不使用 `_ =>`。
- **借用衝突**：Actor 碰撞檢測需先 `get` 再 `get_mut`，避免同時存在可變與不可變借用（已使用 collapsible_if 修正）。
- **狀態哈希**：整合 `serde` 與 `postcard`，確保 `Xorshift64Star` 與 `Fixed` 皆可被序列化。

## 下一步
1. 將 `SimState` 接入 `arctypon-core` 的 Actor 訊息流。
2. 為 `core` 引入 `postcard` 零分配序列化。
