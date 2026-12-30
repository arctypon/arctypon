# Arctypon Handoff v8 — `TARGET-018` 結案與下一階段接續指引

## 1. `TARGET-018` 已完成並通過全門禁的里程碑
- **雙模式串口診斷殼（`kernel/src/diag_shell.rs`）與 `ArctyperaftDesktop` 深度整合**：
  - 在保持零堆積常數建構（`DiagShell::new`）的前提下，新增 `attach_default_desktop()`，將預封裝的 `.acaps` 系統殼層與 3D 投射視窗膠囊掛載至互動式串口控制台。
  - 新增兩條受 `CapabilityMask` 權限門禁保護的階層式診斷指令：
    - **`ui/frame`**（需 `READ_WORLD`）：驅動 `ArctyperaftDesktop` 執行確定性 `Q24.8` 定點數 2.5D 體素切片投射合成，即時輸出渲染幀數與 64-bit FNV-1a 像素指紋（`frame_hash=0xb0a777e17d0e6d66`）。
    - **`ui/quarantine <capsule_id>`**（需 `READ_TICK`）：對目標視窗膠囊執行 `Revoke-Before-Free` 聯動隔離，同步收回 `SurfaceRegistry` 表面、`InputRouter` 輸入焦點並停用 `RhaiAppCapsule`。
- **全門禁驗證數據（`cargo run -p xtask -- gate`）**：
  - `Cargo.lock` 禁用詞掃描（零 `"unchecked"`）與 `capability-audit`（25 declared, 25 consulted, 0 unenforced）通過。
  - `cargo fmt --all --check`、`cargo clippy --workspace --exclude arctypon --all-targets -- -D warnings` 零警告通過。
  - 雙次構建位元級雜湊比對（`fnv1a=0x31114d72f33a2a10`）＋ FIPS 204 `ML-DSA-65` 後量子簽章驗證通過（`pubkey_blake3=434828b86a0d64e8`）。
  - QEMU `cargo osdk test` 裸機測試 **19/19 全綠通過**。

## 2. 下一階段建議方向（`TARGET-019` 候選）
1. **深度靜態安全審計（`cargo run -p xtask -- gate --rapx`）與文檔卡片補齊**：
   - 執行全工作區 RAPx 深度靜態審計，並依照 `docs/AGENTS.md` 為新增的 `arctypon-app`、`arctypon-rhai-xtask` 與 `arctyperaft` 補齊 `docs/explain_cards/crates/` 模組知識卡。
2. **離線編譯隔離純化（移除 `kernel/Cargo.toml` 中 `arctypon-runtime` 的 `compiler` 特徵依賴）**：
   - 將 `kernel/Cargo.toml` 中的 `arctypon-runtime` 改為 `default-features = false`（確保 Ring 0 TCB 連編譯器碼都完全剝離，只保留零 AST `.rgrn` Bytecode VM），並驗證 `cargo run -p xtask -- gate` 全綠通過。
