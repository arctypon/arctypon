# 📏 Rule Card: 備份優先 (Bak First)

## 核心原則
在執行任何 `in_progress` 任務（修改程式碼、重構、刪除檔案）之前，**必須先進行備份**。

## 備份流程
1. **建立備份**：將即將修改的檔案複製一份到 `docs/bak/`，檔名格式：`<原檔名>.<timestamp>.bak`。
2. **開始作業**：在 `in_progress_cards/` 中執行任務。
3. **完成交付**：任務驗收通過並 `push to finish` 後。
4. **清理與歸檔**：確認無誤後，可刪除該 `.bak` 檔，或將其移至 `docs/bak/archive/` 長期保存。

## 備份範圍
- 即將大幅修改的 `*.rs` 檔案。
- 即將重寫的 `*.md` 卡片。
- `Cargo.toml` 等配置檔。

# 📏 Rule Card: 确定性约束
> 適用於 `arctypon-sim` 及任何狀態機。

1. **禁 f32/f64** → 統一使用 `arctypon_types::Fixed` (Fixed<16,16>)。
2. **禁 std::time** → 使用顯式 `tick: u64` 傳參。
3. **禁 HashMap** → 使用 `BTreeMap` 或固定 Seed 的 `hashbrown`。
4. **禁 rand crate** → 自製 xorshift64*/PCG（Seed 顯式）。
5. **重放測試強制**：(seed, inputs) → state hash 必須在 host 與 kernel 建置間逐位元相同。

# 📏 Rule Card: 穷尽解构 (Exhaustive Destructuring)
> 來源：A. Vandecrème, "In praise of exhaustive destructuring" (2026-07-12)[reference:0]

## 核心原则
1. **禁用 `..` 语法糖**：解构项目自有 `struct` 时，必须逐字段列出；未使用的字段显式写 `field: _`[reference:1]。
2. **强制编译器介入**：当结构体新增字段时，所有解构点必须产生 `E0027` 编译错误，以此强制开发者审视新字段的传播与影响[reference:2]。
3. **枚举匹配**：`match` 必须显式列出所有 `variant`，禁止使用 `_ =>` 兜底[reference:3]。

## 允许的例外
- **外部库的 `#[non_exhaustive]` 枚举**：必须使用通配臂，但需映射到明确的 `Error` 变体，严禁静默忽略。
- **内部演进**：`arctypon-abi` 对外的枚举同样标记 `#[non_exhaustive]`，内部处理仍遵循穷尽原则。

## Lint 辅助
- 启用 `clippy::wildcard_enum_match_arm` 与 `clippy::match_wildcard_for_single_variants`（deny 级别）[reference:4]。

# 📏 Rule Card: 擴展安全與能力邊界 (NØNOS / NixOS / Bedrock 啟發)

## 核心原則
所有動態擴展（Actor 行為、WASM 插件）必須通過 ABI 層的狹窄介面與核心互動。

## 1. 能力令牌 (Capability Token)
- `ActorMessage` 必須攜帶 `capability_token: u64`。
- 只有持有正確令牌的發送者，才能將特定類型的 `StepInput` 發送給目標 Actor。

## 2. 聲明式配置 (Declarative Manifest)
- 系統的初始狀態（Cell 數量、Actor 佈局）必須來自可被序列化的 `SystemManifest`。
- 該 Manifest 的字節應參與 `state_hash` 計算，實現配置變更的原子性與可回滾性。

## 3. 路由固化 (Route Fixed)
- Actor 的 `Placement`（SIM / HOST / WASM）在啟動時從 Manifest 解析為靜態表。
- `Dispatcher` 只負責查表，不做動態決策，確保重放確定性。

# 📏 Rule Card: RAPx 深度驗證門禁

## 定位
`cargo clippy` 之後的**可選深度驗證層**。**禁止**作為 `Cargo.toml` 依賴引入任何 crate。

## 工具鏈
- 使用 `nightly-2026-07-21`（與 kernel 釘版一致）。

## 門禁命令
```bash
./gate.sh --rapx


arctypon-sim 與 arctypon-core 的 UAF + MLeak。
