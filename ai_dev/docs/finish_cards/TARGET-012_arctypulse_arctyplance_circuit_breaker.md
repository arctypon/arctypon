# TARGET-012：`arctypulse` 確定性心跳與 `arctyplance` 熔斷聯動撤銷機制

* **狀態**：`READY`（V3 核心安全閉環目標卡）
* **目標路徑**：
  * `crates/arctypon-ui-gate/src/lib.rs`（支援按 `ActorId` 批次撤銷表面註冊與焦點窗口超時回收）
  * `kernel/src/pulse_lance.rs`（新增 Ring 0 確定性心跳與熔斷協調器，`#![forbid(unsafe_code)]`）
  * `kernel/src/lib.rs` 與 `kernel/src/vm_task.rs`（接入核心主迴圈 Tick 步進與 QEMU 裸機 `#[ktest]`）
* **前置依賴**：`TARGET-001`（`HardwareBroker`）、`TARGET-002`（`arctypon-ui-gate`）、`TARGET-006`（`SyscallVerdict::TerminateSigsys`）

---

## 一、 核心設計目標（Deterministic Heartbeat + Coordinated Revocation）

將分散在硬體層、UI 層與沙盒層的隔離能力收斂為確定性的 **`ArctyPulse` ＋ `ArctyLance`** 雙模組閉環，嚴格遵守「確定性 Tick 驅動（禁 `std::time` / `Instant`）」與「先停用、再回收（Revoke-Before-Free）」鐵律：

1. **確定性心跳看門狗（`ArctyPulse`）**：
   * 每個註冊進入系統的 Ring 3 膠囊（`ActorId`）在啟動時綁定確定性心跳租約（`lease_ticks: u64`）與最後報到節拍（`last_heartbeat_tick: SimTick`）。
   * 核心主迴圈每次推進 `SimTick` 時執行 `ArctyPulse::advance_tick(now)`：若 `now.as_u64().saturating_sub(last_heartbeat_tick) > lease_ticks`，判定為看門狗超時（`FaultReason::HeartbeatTimeout`），自動產生熔斷指令。
2. **確定性熔斷器（`ArctyLance`）**：
   * 統一接收三類致命異常訊號（完全窮舉，無模糊萬配）：
     * `FaultReason::HeartbeatTimeout`（`arctypulse` 看門狗超時）
     * `FaultReason::SyscallSigsys`（`GrantedCapsule::check_syscall` 回傳 `SyscallVerdict::TerminateSigsys`，企圖越過 Manifest 邊界）
     * `FaultReason::GrainTrapOrPageFault`（`.rgrn` 燃料耗盡、能力違規或 Ring 3 未映射頁錯誤）
   * 觸發熔斷後，立即將該 `ActorId` 標記為不可逆的 `Quarantined`（隔離終止）狀態，拒絕任何後續步進與系統呼叫。
3. **跨子系統聯動撤銷（Hardware + UI Coordinated Revocation）**：
   * **硬體資源回收**：自動呼叫 `MmioGrant::revoke(&vm_space, user_vaddr)`，先清零影子頁、解除 `VmSpace` 頁表映射，再釋放 OSTD `IoMem` 獨佔權。
   * **UI 表面與焦點回收**：擴充 `arctypon-ui-gate` 的 `SurfaceRegistry` 與 `InputRouter`，支援 `revoke_actor_surfaces(actor)` 與 `expire_focus_window(now)`，在熔斷或 5 秒（確定性 Tick 等效）焦點窗口超時後立即收回視窗焦點與表面渲染權限。

---

## 二、 工程交付與驗收標準（Acceptance Criteria）

1. **確定性與無警告紅線**：
   * 全程僅使用 `SimTick` 整數差值計算超時，零牆上時鐘依賴、零 `f32`/`f64`、零 `unsafe`。
   * `cargo run -p xtask -- capability-audit` 維持 `25 declared, 25 consulted, 0 unenforced`。
2. **跨環境測試全綠**：
   * Host 單元測試（`arctypon-ui-gate`）：驗證 `revoke_actor_surfaces` 立即撤銷已註冊表面並收回焦點。
   * QEMU 裸機 `#[ktest]`（`kernel/src/pulse_lance.rs`）：模擬一個同時持有 `HardwareBroker` 受控 MMIO 授權與 `SurfaceRegistry` UI 表面的膠囊，驗證在觸發 `SyscallSigsys` 或 `HeartbeatTimeout` 後，硬體 MMIO 存取與 UI 表面授權同步被徹底撤銷。
   * `cargo run -p xtask -- gate` 全量綠燈。
