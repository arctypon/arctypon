# Explain Card: `kernel/src/diag_shell.rs`

* **模組層級**：Ring 0 TCB（`#![no_std]`，零動態堆積配置）
* **更新基準**：`TARGET-013`（2026-12-29）

## 核心職責與設計邊界

1. **單流雙模 UART 多工器（`UartMux`）**：
   * 在單一 COM2 序列埠位元組流上自動分流二進位 `Sans-IO` 遙測幀（以 `FRAME_MAGIC = [0xAE, 0x01]` 開頭）與互動式 ASCII 診斷殼層（`DiagShell`）。
2. **`arctypulse` 與 `arctyplance` 實時控制整合**：
   * `DiagShell` 內建 `PulseLanceCoordinator`、`DeterministicIpcBus`、`SurfaceRegistry` 與 `InputRouter`。
   * 執行 `sim/step` 時，同步透過 `vm_task::step_scheduled_capsules` 推進 `arctypulse` 心跳租約與多膠囊確定性步進管線。
   * 提供三條純 ASCII 確定性管理指令（均受 `CapabilityMask::READ_TICK` 能力門禁約束）：
     * `pulse/status`：輸出 `healthy` 膠囊數、`quarantined` 膠囊數、累計熔斷次數 `total_trips` 與 IPC 總線佇列深度 `bus_depth`。
     * `pulse/hb <actor_id>`：為指定膠囊發送確定性心跳續約（已被隔離者確定性拒絕）。
     * `pulse/trip <actor_id>`：手動觸發 `arctyplance` 熔斷並立即撤銷目標膠囊的 UI 表面與輸入焦點。
3. **零警告與零堆積紅線**：
   * 全部指令解析（含 `parse_ascii_u32`）與輸出格式化（`StackFmtBuf`）皆使用固定長度堆疊緩衝區，無任何 `dead_code` 警告。
