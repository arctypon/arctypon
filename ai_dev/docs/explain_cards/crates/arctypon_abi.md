# 📦 Crate: arctypon-abi
## 職責邊界
Host 與 Kernel 共享的物理記憶體佈局契約。
## 核心 API
- `SharedRegion` (共享記憶體元數據)
- `ActorMessage` (定長訊息包，含 capability_token)
## 關鍵決策
- `alloc: no`，使用 `#[repr(C)]` 與 `Pod` 派生。
- 嚴格使用 `static_assertions` 鎖定記憶體大小與對齊，確保跨平台逐位元一致。
