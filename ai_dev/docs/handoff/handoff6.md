# Arctypon Handoff v6 — `TARGET-016` 結案與下一階段接續指引

## 1. `TARGET-016` 已完成並通過全門禁的里程碑
- **工作區現況（16 個 Crate + `app/arctyperaft` + `xtask` + `kernel`）**：
  - 在 **`app/arctyperaft`** 中實作了純定點數（`mirui::types::Fixed`, Q24.8）**2.5D/3D 等距體素切片投射光柵化管線（`project_sim_state_25d`）**，將 `arctypon-sim` 的模擬網格能量柱與場上活動實體確定性投射至離屏 RGBA8888 幀緩衝並產出 64-bit FNV-1a 像素指紋（`frame_fnv1a()`）。
  - 同步更新根目錄 **`README.md`**，完整收錄 `arctypon-app`、`arctypon-rhai-xtask`、`app/arctyperaft` 與 **18/18 QEMU `#[ktest]`** 驗證矩陣。
- **全門禁驗證數據（`cargo run -p xtask -- gate`）**：
  - `Cargo.lock` 禁用詞掃描（零 `"unchecked"`）與 `capability-audit`（25 declared, 25 consulted, 0 unenforced）通過。
  - `cargo fmt --all --check`、`cargo clippy --workspace --exclude arctypon --all-targets -- -D warnings` 零警告通過。
  - 雙次構建位元級雜湊比對（`fnv1a=0x31114d72f33a2a10`）＋ FIPS 204 `ML-DSA-65` 後量子簽章驗證通過（`pubkey_blake3=434828b86a0d64e8`）。
  - QEMU `cargo osdk test` 裸機測試 **18/18 全綠通過**。

## 2. 下一階段建議方向（`TARGET-017` 候選）
1. **QEMU 裸機 `ArctyperaftDesktop` 與 `KernelHud` 幀緩衝合成聯動（`kernel` 第 19 項 `#[ktest]`）**：
   - 將 `arctyperaft`（`default-features = false`）接入 `kernel`，在 Ring 0 UEFI GOP `KernelHud` 與 `UartMux` 遙測幀中實機驗證 `ArctyperaftDesktop` 2.5D 體素投射幀緩衝輸出與 `quarantine_window` 隔離。
2. **深度靜態安全審計（`cargo run -p xtask -- gate --rapx`）與 `docs/explain_cards/` 補齊**：
   - 執行全工作區 RAPx 深度靜態審計，並為 `arctypon-app` 與 `arctyperaft` 補齊 `docs/explain_cards/crates/` 知識卡，維持文件與程式碼 100% 同步。
