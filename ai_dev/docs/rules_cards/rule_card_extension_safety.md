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
