# 📦 Crate: arctypon-runtime
## 職責邊界
Actor 的調度器與沙箱路由器。
## 核心 API
- `MemoryDispatcher` (基於 BTreeMap 的靜態路由表)
- `Placement` (Sim, Kernel, Wasm 執行環境枚舉)
## 關鍵決策
- `alloc: yes`。
- 路由必須在啟動時固化，運行時僅查表不決策，確保確定性。
