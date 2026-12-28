# 🚧 Task: Kernel 側 ABI 佈局驗證
## 目標
在 Kernel 中使用 `FrameAllocOptions` 分配 `SharedRegion` 記憶體，驗證 ABI 佈局在實際系統中可用。
## 驗收標準
- [ ] 引入 `arctypon-abi` 依賴。
- [ ] 新增 `abi_task.rs` 模組。
- [ ] `cargo osdk test` 成功打印出分配的物理地址。
- [x] Kernel 成功使用 FrameAllocOptions 分配並映射 SharedRegion。
