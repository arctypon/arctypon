# ⏳ Future Task: arctypon-abi 初始佈局
## 目標
建立 `arctypon-abi` crate，定義 Host 與 Kernel 共享的 `repr(C)` 結構（如 `ActorHeader`、`MessagePacket`），並使用 `static_assertions` 驗證記憶體佈局。
## 前置條件
- [ ] Phase 1 閉環完成 (Done)
- [ ] 鎖定 `static_assertions` 版本
