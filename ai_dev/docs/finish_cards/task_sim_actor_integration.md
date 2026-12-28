# 🚧 Task: SimState 接入 Core Actor 訊息流
## 目標
在 Kernel 中驗證「序列化 StepInput -> Mailbox 傳遞 -> 反序列化 -> SimState 推進」的完整鏈路。
## 驗收標準
- [ ] Kernel 依賴 `arctypon-sim` 與 `postcard`。
- [ ] 新增 `sim_task.rs` 模組，保持 `lib.rs` 乾淨。
- [ ] `cargo osdk test` 通過，驗證狀態機成功接收到訊息並推進了狀態。
- [x] 完成 SimState 與 Actor Mailbox 的完整鏈路整合。
