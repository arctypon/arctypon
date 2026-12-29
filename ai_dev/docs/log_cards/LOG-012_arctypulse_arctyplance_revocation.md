# LOG-012：`arctypulse` 確定性心跳與 `arctyplance` 熔斷聯動撤銷

* **關聯任務**：`TARGET-012` / `PLAN-012`
* **關鍵決策與經驗**：
  1. 擴充 `arctypon-ui-gate` 新增 `SurfaceRegistry::revoke_capsule_surfaces` 與 `InputRouter::revoke_capsule_focus` / `expire_focus_window`，遵循零 `unwrap` / 零 `panic` 規範。
  2. 在 `kernel/src/pulse_lance.rs` 建立零堆積協調器，於 QEMU 裸機實測驗證心跳超時與 `TerminateSigsys` 同步撤銷 MMIO 硬體授權與 UI 表面。
