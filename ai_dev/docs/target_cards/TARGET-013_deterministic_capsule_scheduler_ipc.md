# TARGET-013：確定性多膠囊 IPC 總線與 `arctypulse` 主迴圈排程器

* **狀態**：`READY`（V3 核心實時排程目標卡）
* **目標路徑**：
  * `kernel/src/pulse_lance.rs`（擴充多膠囊確定性排程槽位 `ScheduledCapsule` 與跨膠囊 `ActorMessage` 總線路由）
  * `kernel/src/diag_shell.rs`（接入 `PulseLanceCoordinator` 實時控制命令：`pulse/status`、`pulse/hb <id>`、`pulse/trip <id>`，並同步清理 5 個 `dead_code` 警告）
  * `kernel/src/vm_task.rs`（接線實時多膠囊單步推進管線 `step_scheduled_capsules` 與 QEMU 裸機 `#[ktest]`）
* **前置依賴**：`TARGET-012`（`PulseLanceCoordinator` 聯動撤銷）、`TARGET-010`（CDBUS `sansio` 驅動膠囊）、`TARGET-006`（`DualRingCapsule`）

---

## 一、 核心設計目標（Deterministic Multi-Capsule Scheduler & IPC Bus）

讓 Ring 0 微內核成為真正可同時調度多個受限 `Rhai Engine` 膠囊（例如策略膠囊 `step_capsule` ＋ 驅動膠囊 `cdbus_driver` ＋ UI 合成器膠囊）的確定性即時執行環境，並具備全自動熔斷隔離能力：

1. **確定性輪詢排程器（Deterministic Round-Robin Capsule Scheduler）**：
   * 在 `PulseLanceCoordinator` 中為每個註冊槽位綁定固定的執行優先級與確定性步進順序（按槽位索引 `0..MAX_WATCHED_CAPSULES` 嚴格順序執行，零隨機、零搶佔競態）。
   * 每次主迴圈推進 `SimTick`（`sim/step` 或自動節拍）時，依序執行：
     1. `advance_tick(now, &mut input_router)`：檢查所有活躍膠囊的 `arctypulse` 心跳租約，逾時者立即標記 `Quarantined(HeartbeatTimeout)` 並觸發聯動撤銷。
     2. 僅對 `CapsuleHealth::Healthy` 的膠囊執行 `.rgrn` 位元組碼單步推進（`ArctyponVm::step_grain_bytes`），將產生的 `GrainIntent::EmitMessage` 注入核心零堆積 `ActorMessage` IPC 總線。
     3. 若某膠囊在步進期間發生燃料耗盡或能力越權（`ScriptTrap` / `TerminateSigsys`），立即呼叫 `trip_lance(actor, FaultReason::GrainTrapOrPageFault)` 隔離並收回其表面與焦點。
2. **零堆積跨膠囊 IPC 總線（Zero-Heap Inter-Capsule IPC Bus）**：
   * 建立固定容量環形緩衝區（`MAX_IPC_BUS_MESSAGES = 64` 個 `ActorMessage`），驗證發送者與接收者皆處於 `Healthy` 狀態且具備 `CapabilityMask::EMIT_MSG`，拒絕向已隔離（`Quarantined`）膠囊投遞訊息（回傳確定性背壓／隔離錯誤）。
3. **UART 診斷殼層實時遙測與順手零警告清理（`diag_shell.rs`）**：
   * 在 `DiagShell` 內建 `PulseLanceCoordinator`、`SurfaceRegistry` 與 `InputRouter` 狀態，新增三條純 ASCII 診斷指令：
     * `pulse/status`：輸出活躍膠囊數、已隔離膠囊數、累計熔斷次數 `total_trips` 與 IPC 總線佇列深度。
     * `pulse/hb <actor_id>`：為指定膠囊發送確定性心跳續約。
     * `pulse/trip <actor_id>`：手動模擬異常觸發 `arctyplance` 熔斷，即時撤銷其 UI 表面與輸入焦點。
   * 同步清理 `kernel/src/diag_shell.rs` 中累積的 5 個 `dead_code` 警告，讓 `cargo osdk test` 達成 **0 warnings**。

---

## 二、 工程交付與驗收標準（Acceptance Criteria）

1. **零警告與零堆積紅線**：
   * `kernel`（`nightly-2026-11-16`）與全工作區（`Clippy -D warnings`）雙雙達成 **0 warnings**。
   * 全程零堆積動態配置（`no_std` 固定陣列）、零 `unsafe`、無 `_` / `..` 萬配解構。
2. **QEMU 裸機端到端實測（`#[ktest]` #16）**：
   * 驗證多膠囊排程器在 QEMU 中同時調度「正常心跳的驅動膠囊」與「停止心跳的異常膠囊」：
     * 異常膠囊在租約到期後自動被 `arctyplance` 隔離，其 UI 表面與焦點被收回，且後續發往該膠囊的 IPC 訊息被總線拒絕；
     * 正常膠囊不受任何干擾，持續接收 `arctypulse` 節拍並通過 `ActorMessage` IPC 總線完成確定性訊息交換。
   * `cargo run -p xtask -- gate` 全量綠燈通過。
