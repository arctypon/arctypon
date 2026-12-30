# PLAN-013：實作確定性多膠囊 IPC 總線與 `arctypulse` 主迴圈排程器

* **對應目標卡**：`TARGET-013`
* **狀態**：`READY`（動手修改前請先執行 `bak_first` 並移入 `in_progress_cards/`）

---

## 一、 ⚠️ 強制備份清單（`bak_first`）

動手修改前，先備份以下檔案至 `ai_dev/docs/bak/`：
1. `kernel/src/pulse_lance.rs`
2. `kernel/src/diag_shell.rs`
3. `kernel/src/vm_task.rs`

---

## 二、 分步實作步驟

### Step 1：擴充 `kernel/src/pulse_lance.rs`（IPC 總線 ＋ 確定性排程步進）
* 新增 `DeterministicIpcBus`（固定 64 格 `ActorMessage` 環形佇列，支援 `publish` 與 `drain_for_actor`，自動過濾已隔離發送者／接收者）。
* 新增 `step_capsule_with_guard` 方法：結合 `GrantedCapsule` / `ArctyponVm` 執行單步 `.rgrn` 策略，將 `GrainIntent::EmitMessage` 自動轉發至 `DeterministicIpcBus`，若觸發 `ScriptTrap` 則自動呼叫 `trip_lance` 並聯動撤銷 UI 與硬體授權。
* 新增 QEMU 裸機測試 `ktest_multi_capsule_scheduler_and_ipc_isolation_in_qemu`（第 16 項 `#[ktest]`）。

### Step 2：接入 `kernel/src/diag_shell.rs` 並消除 5 個 `dead_code` 警告
* 將 `PulseLanceCoordinator`、`SurfaceRegistry` 與 `InputRouter` 納入 `DiagShell` 狀態，於 `sim/step` 指令推進時同步呼叫 `advance_tick`。
* 實作 `pulse/status`、`pulse/hb <id>`、`pulse/trip <id>` 指令並擴充 `ktest_zero_heap_uart_diag_shell` 覆蓋驗證。
* 清理 `diag_shell.rs` 內未使用的 `can_emit_diagnostic_log`、`UartRxRing`、`UART_RX_RING` 與 `TestCaptureSink::clear`（或正式接入 RX 緩衝測試），使裸機編譯達到 **0 warnings**。

### Step 3：執行全量門禁與 SOP 歸檔
* 執行 `cargo run -p xtask -- gate` 驗證全工作區 + 16 項 QEMU 裸機測試全綠且零警告。
* 建立 `ai_dev/docs/explain_cards/kernel/diag_shell.md` 更新與 `LOG-013`，卡片移入 `finish_cards/` 並清理 `bak/`。
