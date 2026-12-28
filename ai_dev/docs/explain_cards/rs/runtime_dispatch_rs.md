# 📄 File: `crates/arctypon-runtime/src/dispatch.rs`
## 職責
實作靜態路由與反壓機制。
## 邏輯流
- `MemoryDispatcher` 使用 `BTreeMap` 維護 `ActorId` 到 `Placement` 的映射。
- `enqueue` 檢查 Actor 是否存在，佇列是否已滿（限制 16）。
## 注意事項
目前 `capability_token` 尚未驗證，待後續接入權限系統。
