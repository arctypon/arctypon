# 📦 Crate: arctypon-types
## 職責邊界
系統的「度量衡」與「字典」。提供純數據結構，不涉及任何業務邏輯。
## 核心 API
- `ActorId`, `CellId` (強型別 ID)
- `Fixed` (定點數 Fixed<16,16>)
- `Seed`, `Xorshift64Star` (確定性 PRNG)
- `ArctyponError` (統一錯誤碼)
## 關鍵決策
- `alloc: no`，純棧上分配。
- 禁止 f32/f64、std::time、rand。
