# 📄 File: `crates/arctypon-core/src/serialize.rs`
## 職責
零分配的序列化與反序列化。
## 邏輯流
- 使用 `postcard::to_slice` 將資料寫入 `[u8; 256]`。
- 若超出 256 bytes，返回 `ArctyponError::InvalidPayload`。
## 注意事項
調用者需自行提供緩衝區，函數返回 `&[u8]` 切片。
