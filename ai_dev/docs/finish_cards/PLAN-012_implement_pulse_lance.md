# PLAN-012：實作 `arctypulse` 與 `arctyplance` 聯動熔斷閉環

* **對應目標卡**：`TARGET-012`
* **狀態**：`READY`（修改前請先執行 `bak_first` 並移入 `in_progress_cards/`）

---

## 一、 ⚠️ 強制備份清單（`bak_first`）

動手修改前，先備份以下檔案至 `ai_dev/docs/bak/`：
1. `crates/arctypon-ui-gate/src/lib.rs`
2. `kernel/src/lib.rs`
3. `kernel/src/vm_task.rs`

---

## 二、 分步實作步驟

### Step 1：擴充 `crates/arctypon-ui-gate/src/lib.rs` 支援熔斷聯動回收
* 在 `SurfaceRegistry` 新增 `revoke_actor_surfaces(&mut self, owner: ActorId) -> usize`，清除該 `ActorId` 名下所有已註冊的 UI 表面。
* 在 `InputRouter` 新增 `revoke_actor_focus(&mut self, owner: ActorId)`，若當前焦點或 5 秒 spawn 窗口屬於被熔斷的 `ActorId`，立即將焦點歸還系統可信帶（Trusted Band）。
* 新增 Host 單元測試 `revoke_actor_surfaces_and_focus_on_lance_trip`。

### Step 2：實作 `kernel/src/pulse_lance.rs`（`ArctyPulse` + `ArctyLance` 協調器）
* 定義 `FaultReason`（`HeartbeatTimeout`、`SyscallSigsys`、`GrainTrapOrPageFault`）、`CapsuleWatchEntry`（零堆積固定陣列 `MAX_WATCHED_CAPSULES = 32`）與 `PulseLanceCoordinator`。
* 實作 `register_capsule`、`heartbeat`、`advance_tick` 與 `trip_lance`（聯動呼叫 `MmioGrant::revoke` 與 `SurfaceRegistry::revoke_actor_surfaces`）。

### Step 3：接入 `kernel/src/lib.rs`、`kernel/src/vm_task.rs` 與 QEMU 裸機 `#[ktest]`
* 在 `kernel/src/lib.rs` 宣告 `pub mod pulse_lance;` 並整合進核心步進邏輯。
* 在 `kernel/src/pulse_lance.rs` 撰寫 `#[cfg(ktest)] mod ktests` 裸機測試 `ktest_pulse_timeout_and_sigsys_revoke_mmio_and_ui_in_qemu`。

### Step 4：執行全量門禁與 SOP 歸檔
* 執行 `cargo run -p xtask -- gate` 驗證全量綠燈。
* 建立模塊知識卡 `ai_dev/docs/explain_cards/kernel/pulse_lance.md` 與日誌卡 `LOG-012`，將卡片移入 `finish_cards/` 並清理 `bak/`。
