# 🎯 Target: NØNOS 啟發的能力邊界
## 來源
NØNOS Microkernel (https://nonos.systems/technology/)
## 核心目標
- 將 Actor 的權限（可發送的消息類型、可訪問的 Cell 範圍）作為簽名清單。
- 實現「無可變磁盤狀態」，所有狀態由 `(seed, inputs)` 完全重現。
## 落地路徑
- 已轉化為 `rule_card_extension_safety.md`，需在 ABI 加入 `capability_token`。
