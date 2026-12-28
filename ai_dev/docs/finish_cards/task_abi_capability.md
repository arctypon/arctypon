# 🚧 Task: 為 ABI 加入能力令牌
## 目標
更新 `ActorMessage` 結構，加入 `capability_token: u64` 欄位，並同步更新 `static_assertions` 大小與對齊斷言。
## 驗收標準
- [ ] `cargo test -p arctypon-abi` 通過
- [ ] `ActorMessage` 大小更新為 280 bytes (276 + 8 - 4 padding)
- [x] ActorMessage 加入 capability_token，並透過 padding_struct 鎖定為 280 bytes 零 padding 佈局。
