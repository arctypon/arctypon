# 📦 Crate: arctypon-core
## 職責邊界
Actor 模型與通訊機制的核心抽象層。
## 核心 API
- `Mailbox` (泛型分配器的環形緩衝區)
- `try_serialize` (基於 postcard 的零分配序列化)
- `Dispatcher` trait
## 關鍵決策
- `alloc: yes` (Mailbox 需要堆記憶體)。
- 使用 `postcard` 進行二進制序列化，限制 `MAX_PAYLOAD_SIZE = 256`。
