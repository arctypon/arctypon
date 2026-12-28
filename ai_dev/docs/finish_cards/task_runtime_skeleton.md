# 🚧 Task: arctypon-runtime 初始骨架
## 目標
建立 `arctypon-runtime` crate，實作 `Dispatcher` trait 的記憶體測試版本，並驗證 `Placement` 路由表。
## 驗收標準
- [ ] 建立 crate 並加入 workspace。
- [ ] 定義 `Placement` 與 `RuntimeError`。
- [ ] 實作 `Dispatcher` trait。
- [x] 完成 MemoryDispatcher 實作，支援靜態路由與 Backpressure。
