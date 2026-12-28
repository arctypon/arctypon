# 🚧 Task: arctypon-abi 初始骨架
## 目標
建立 `arctypon-abi` crate，定義 `SharedRegion` 與 `ActorMessage` 的 `repr(C)` 佈局，並加入 `static_assertions` 驗證。
## 依據
- OSTD 禁止直接使用 `GlobalFrameAllocator`，應透過 `FrameAllocOptions` 與 VMO。
- 共享內存需對齊 `PAGE_SIZE`（通常為 4 KiB）。
## 驗收標準
- [ ] `cargo test -p arctypon-abi` 通過
- [ ] `static_assertions` 驗證結構體大小與對齊
- [x] 完成 SharedRegion 與 ActorMessage 佈局及靜態斷言。
