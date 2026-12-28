# TARGET-005: 純 Rust 門禁執行器與能力覆蓋率自檢

- **狀態**: Target (宏觀目標)
- **對應架構規範**: `SYS-ARCH-ARCTYPON-V1-FINAL` 第六章、第八章
- **核心公理**: Rust + Rhai = 100%；如果文檔和程式碼不一致，則以程式碼為準。

## 一、 目標定義
1. **消除 Shell 業務邏輯**：將現有 `gate.sh` 與 `run-gui.sh` 的流程遷移至純 Rust `xtask gate` / `xtask gui` 與 Rhai 規則腳本（`mut_rules.rgrn`）。
2. **能力位覆蓋率自檢（Capability Audit）**：在 `xtask` 中實作靜態稽核，掃描所有宣告的 `CapabilityMask` / `UiSurfaceCap` 位元，核對其在 REX 分派器中是否有對應的宿主檢查點，輸出 `capabilities: X declared, Y consulted, Z known unenforced` 報告（禁止出現未受檢的空洞能力位）。
3. **可復現構建雙次雜湊比對**：自動執行兩次建置並比對產物雜湊，確保確定性輸出。

## 二、 驗收標準
- 執行 `cargo run -p xtask -- gate --rapx` 可取代 `gate.sh --rapx` 完成全工作區檢查、QEMU 裸機 `#[ktest]` 與 `RAPx` 審計。
