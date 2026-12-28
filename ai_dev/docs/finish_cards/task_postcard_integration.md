# 🚧 Task: arctypon-core postcard 序列化整合
## 目標
實作 `tell()` 的零分配序列化：使用 `postcard` 將資料序列化至棧上的 `[u8; 256]`。
## 驗收標準
- [ ] 引入 `postcard = "=1.1.3"`
- [ ] 新增 `serialize.rs`，實作 `try_serialize()`
- [ ] 測試驗證序列化成功與超限報錯
- [x] 實作 `try_serialize` 並整合測試完成（修正 varint 長度斷言）。
