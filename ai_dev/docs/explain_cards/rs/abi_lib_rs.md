# 📄 File: `crates/arctypon-abi/src/lib.rs`
## 職責
定義共享記憶體佈局。
## 邏輯流
- 定義 `SharedRegion` 與 `ActorMessage`。
- 使用 `#[padding_struct]` 消除隱式 padding，確保 `Pod` 派生成功。
## 注意事項
任何欄位的新增都會觸發 `static_assertions` 報錯，必須手動更新大小斷言。
