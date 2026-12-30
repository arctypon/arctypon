# Arctypon Target Card (`TARGET-014`)

## 1. 核心架構公理（不可動搖紅線）
- **膠囊一級抽象**：`膠囊 = rhai{app}` — 任何應用、服務或使用者態驅動一律封裝為「零殘留 Rhai Grain 位元組碼（`.rgrn`，強制 `residual_count == 0`）＋ 最小權限包絡（`CapabilityMask` 只減不增）＋ 密碼學／FIPS 204 ML-DSA-65 後量子密封（`.acaps`）」。
- **Sans-IO 確定性**：沙盒與 VM 內部嚴禁直接執行 I/O；所有外部副作用一律轉化為純資料 `AbiIntent`（如 `EmitActorEvent`、`RequestCheckpoint`），交由外層仲裁閘門處理。
- **零未安全碼與全門禁**：所有新建與現有 crate 嚴格維持 `#![no_std]`（可選 `alloc`）、`#![forbid(unsafe_code)]`，並通過 `cargo xtask gate`（含 `clippy -D warnings`、雙次構建位元級雜湊比對、與 QEMU `cargo osdk test`）。

## 2. 本階段目標清單（`TARGET-014`）
1. **建立 `crates/arctypon-app`（`膠囊 = rhai{app}` 統一應用膠囊庫）**
   - 定義標準化 `RhaiAppManifest`、`RhaiAppCapsule`、`AppLifecycleState` 與 `AppSandboxRunner`。
   - 提供單一應用從「`.rgrn` 載入 → `CapabilityMask` 包絡驗證 → 確定性單步執行 → `AbiIntent` 輸出」的標準生命週期介面。
2. **新增 `cargo xtask app` 單鍵工作流**
   - 支援將任意 `<app>.rhai` 一步編譯為零殘留 `.rgrn`、綁定最小權限包絡、簽署後量子 `.acaps` 並執行離線預檢。
3. **跨膠囊確定性排程閉環（Ring 3 `UserSandbox` + `CdbusController` + `evolve_service`）**
   - 讓多個 `rhai{app}` 膠囊在獨立頁表沙盒與 Pulse/Lance 看門狗監管下透過確定性 IPC 協同運作。

## 3. 驗收門禁
- `cargo fmt --all --check`
- `cargo clippy --workspace --exclude arctypon --all-targets -- -D warnings`
- `cargo xtask gate`（全工作區測試 + 雙次構建位元級雜湊比對 + QEMU `cargo osdk test` 全綠通過）
