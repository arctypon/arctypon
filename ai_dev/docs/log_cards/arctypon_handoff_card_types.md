# 🃏 Card: arctypon-types
> 隸屬於 Arctypon OS 全局合約 v3。

## 狀態
- **版本**：`0.0.0`（在庫未發佈，待 sim 完成後升 `0.0.1`）
- **特性**：`alloc: no`（純數據結構）
- **測試**：5 tests passed（`error`, `math`）

## 設計與決策
- **ID 型別**：`ActorId(u64)` 與 `CellId(u64)`，零成本封裝，防誤用。
- **錯誤處理**：`ArctyponError` 使用 `repr(u32)`，為未來 ABI 鋪路。
- **Fixed-Point**：`pub type Fixed = FixedI32<U16>`（Fixed<16,16>）。
  - **鎖定**：Cargo.toml 使用 `fixed = "=1.31.0"` 確保跨平台逐位元一致。
  - **常量**：`PI = 205887`，`E = 178145`（`from_bits` 鎖定，附測試）。
- **Lint 勘誤**：`panicking_macros` 非有效 lint，改以 `clippy::{panic, todo, unimplemented, unreachable}` deny 實作。
