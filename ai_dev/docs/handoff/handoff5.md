# Arctypon Handoff v5 — `TARGET-015` 結案與下一階段接續指引

## 1. `TARGET-015` 已完成並通過全門禁的里程碑
- **工作區現況（16 個 Crate + `app/arctyperaft` + `xtask` + `kernel`）**：
  - 升級 **`crates/arctypon-ui-gate`**，全面對齊 NØNOS 第 10 章（`10-userland-and-desktop.md`）桌面安全契約。
  - 建立純 `#![no_std]` + `#![forbid(unsafe_code)]` 的 **`app/arctyperaft`** 隔離桌面合成器與 3D 投射視口，整合 `mirui v0.65`（定點數 `Q24.8` 幾何 + 零 C 依賴 `FramebufSurface`）與 `RhaiAppCapsule`。
- **核心交付項目**：
  1. **`crates/arctypon-ui-gate`（NØNOS 第 10 章安全強化）**：
     - 新增 `MAX_LAYERS_PER_OWNER = 16`（單一擁有者最多 16 層表面，防止槽位耗盡 DoS）。
     - 新增按鍵釋放綁定原按下者（Key Release Affinity，NØNOS 10.3），防止焦點切換瞬間產生幽靈卡鍵。
     - 維持防探測 `AccessDenied`、可信帶 `z >= 0x4000_0000` 隔離、最多 4 名共享接收者、5 秒 `SPAWN_FOCUS_WINDOW_TICKS`、剪貼簿隔離與 `authorize_screen_capture` 排除可信帶。
  2. **`app/arctyperaft`（`mirui v0.65` + `RhaiAppCapsule` 雙引擎合成器）**：
     - 以 `RhaiAppCapsule` 運行 `desktop_shell` 與應用視窗策略膠囊（輸出純資料 `AbiIntent`），並透過 `mirui::surface::framebuf::FramebufSurface` 與 `Fixed`（Q24.8 定點數）合成確定性離屏 RGBA8888 幀緩衝。
     - 支援 `quarantine_window` 聯動隔離（同步撤銷表面、回收焦點並停用 `RhaiAppCapsule`）。
- **全門禁驗證數據（`cargo run -p xtask -- gate`）**：
  - `Cargo.lock` 禁用詞掃描（含 `mirui v0.65` 依賴樹，零 `"unchecked"`）與 `capability-audit`（25 declared, 25 consulted, 0 unenforced）通過。
  - `cargo fmt --all --check`、`cargo clippy --workspace --exclude arctypon --all-targets -- -D warnings` 零警告通過。
  - 雙次構建位元級雜湊比對（`fnv1a=0x31114d72f33a2a10`）＋ FIPS 204 `ML-DSA-65` 後量子簽章驗證通過（`pubkey_blake3=434828b86a0d64e8`）。
  - QEMU `cargo osdk test` 裸機測試 **18/18 全綠通過**。

## 2. 關鍵 API 契約速查（`arctyperaft` & `arctypon-ui-gate`）
- `ArctyperaftDesktop::new(shell_capsule, width, height)`：建立隔離桌面合成器並自動註冊 `z >= 0x4000_0000` 可信帶表面。
- `desktop.mount_window(capsule_id, z_order, app_capsule, now)`：掛載受限視窗膠囊（自動拒絕 `z >= 0x4000_0000`）並配置 5 秒焦點領取視窗。
- `desktop.step_and_composite(&vm, tick)`：步進所有 `rhai{app}` 膠囊並以定點數計算合成幀緩衝。
- `desktop.quarantine_window(target_capsule)`：執行 `Revoke-Before-Free` 聯動回收表面、焦點與膠囊。

## 3. 下一階段建議方向（`TARGET-016` 候選）
1. **2.5D Sprite Stack 體素／幾何投射管線（`app/arctyperaft` 擴充）**：
   - 在 `app/arctyperaft` 中實作純整數／`Fixed`（Q24.8）等距 3D 體素切片投射器，將 `SimState` 的網格實體與能量節點即時渲染進 `FramebufSurface` 像素陣列並計算確定性幀雜湊。
2. **Ring 0 UEFI GOP 與 `ArctyperaftDesktop` 幀緩衝橋接**：
   - 將 `ArctyperaftDesktop` 產出的無可信帶違規幀緩衝與 `kernel/src/hud` / `UartMux` 遙測幀對接，在 QEMU 裸機 `#[ktest]` 中驗證完整桌面合成器閉環。
