# 模組說明卡：`kernel/src/pulse_lance.rs`（`arctypulse` & `arctyplance`）

* **定位**：Ring 0 確定性心跳看門狗與跨子系統熔斷協調器（`#![forbid(unsafe_code)]`、零堆積）。
* **核心機制**：
  * `PulseLanceCoordinator::advance_tick(now)` 僅以 `SimTick` 整數差值偵測租約超時，同步回收 `InputRouter` 逾期的 spawn 焦點窗口。
  * `observe_syscall_verdict` 接收 `SyscallVerdict::TerminateSigsys` 後立即標記 `Quarantined`（不可逆終止）。
  * `enforce_quarantine_revocation` 遵循 Revoke-Before-Free 鐵律，聯動撤銷 `SurfaceRegistry` 表面、`InputRouter` 焦點與 `MmioGrant` 影子頁映射。
