# Arctypon Handoff v7 — `TARGET-017` 結案與下一階段接續指引

## 1. `TARGET-017` 已完成並通過全門禁的里程碑
- **工作區現況（16 個 Crate + `app/arctyperaft` + `xtask` + `kernel`）**：
  - 將純 `no_std` 版本的 **`app/arctyperaft`**（`default-features = false`）接入 `kernel/src/evolve_service.rs`。
  - 在 QEMU UEFI 裸機環境下實機通過第 19 項核心測試 **`ktest_arctyperaft_25d_compositor_and_quarantine_in_qemu`**（驗證預封裝 `.acaps` 膠囊載入、`z >= 0x4000_0000` 可信帶隔離、`Q24.8` 定點數 2.5D/3D 體素切片投射雙次重播位元級一致雜湊 `frame_hash=0x695b7e1b0abf146b`，以及 `quarantine_window` 聯動回收表面與焦點）。
- **全門禁驗證數據（`cargo run -p xtask -- gate`）**：
  - `Cargo.lock` 禁用詞掃描（零 `"unchecked"`）與 `capability-audit`（25 declared, 25 consulted, 0 unenforced）通過。
  - `cargo fmt --all --check`、`cargo clippy --workspace --exclude arctypon --all-targets -- -D warnings` 零警告通過。
  - 雙次構建位元級雜湊比對（`fnv1a=0x31114d72f33a2a10`）＋ FIPS 204 `ML-DSA-65` 後量子簽章驗證通過（`pubkey_blake3=434828b86a0d64e8`）。
  - QEMU `cargo osdk test` 裸機測試 **19/19 全綠通過**。

## 2. 下一階段建議方向（`TARGET-018` 候選）
1. **深度靜態安全審計（`cargo run -p xtask -- gate --rapx`）與 `docs/explain_cards/` 補齊**：
   - 執行全工作區 RAPx 深度靜態審計，並依照 `docs/AGENTS.md` 為新增的 `arctypon-app`、`arctypon-rhai-xtask` 與 `arctyperaft` 補齊 `docs/explain_cards/crates/` 模組知識卡。
2. **雙模式診斷殼（`DiagShell`）與 `ArctyperaftDesktop` 互動指令整合**：
   - 在 `kernel/src/diag_shell.rs` 中新增 `ui/frame` 與 `ui/quarantine <id>` 零堆積 UART 診斷指令，讓操作員可透過串口即時觸發 2.5D 桌面幀雜湊校驗與異常視窗隔離。
