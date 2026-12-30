# Arctypon Handoff v4 — `TARGET-014` 結案與下一階段接續指引

## 1. `TARGET-014` 已完成並通過全門禁的里程碑
- **工作區現況（15 個 Crate + `xtask` + `kernel`）**：
  - 新增純 `#![no_std]` + `#![forbid(unsafe_code)]` 的 **`crates/arctypon-app`**（實現 **`膠囊 = rhai{app}`** 一級抽象）。
- **核心交付項目**：
  1. **`crates/arctypon-app`**：
     - 定義 `RhaiAppManifest`、`AppLifecycleState`（`Admitted` / `Running` / `Revoked`）、`AppCapsuleError` 與 `RhaiAppCapsule`。
     - 強制執行「能力只減不增」單調交集運算（`attenuate_caps`）、政策紀元（`policy_epoch`）防降級檢查、Sans-IO 單步執行（`step` 输出純資料 `AbiIntent`），以及執行期違規自動觸發不可逆熔斷（`Revoke-Before-Free`）。
  2. **`cargo xtask app` 單鍵工作流**：
     - 整合進 `xtask/src/main.rs`，支援將任意 `<app>.rhai` 一步編譯為零殘留 `.rgrn`（`residual_count == 0`）、綁定最小權限包絡、封裝為密碼學 `.acaps` 密封膠囊並執行 `SimTick(1)` 確定性探針。
  3. **Ring 0 跨膠囊確定性排程閉環（`kernel/src/evolve_service.rs`）**：
     - 裸機核心以純 `no_std`（`default-features = false`）透過 `RhaiAppCapsule::from_sealed_capsule` 載入預封裝 `.acaps` 與 `.rgrn`，並在 QEMU UEFI 環境實機通過 **`18/18`** 項核心測試（新增 `ktest_rhai_app_capsule_deterministic_ipc_and_revocation`）。
- **全門禁驗證數據（`cargo run -p xtask -- gate`）**：
  - `Cargo.lock` 禁用詞掃描（零 `"unchecked"`）與 `capability-audit`（25 declared, 25 consulted, 0 unenforced）通過。
  - `cargo fmt --all --check`、`cargo clippy --workspace --exclude arctypon --all-targets -- -D warnings` 零警告通過。
  - 雙次構建位元級雜湊比對通過（`fnv1a=0x31114d72f33a2a10`）＋ FIPS 204 `ML-DSA-65` 後量子簽章驗證通過（`pubkey_blake3=434828b86a0d64e8`）。
  - QEMU `cargo osdk test` 裸機測試 **18/18 全綠通過**。

## 2. 關鍵 API 契約速查（`arctypon-app`）
- `RhaiAppCapsule::from_sealed_capsule(manifest, acaps_bytes, grain_bytecode, boot_ceiling, min_policy_epoch)`（純 `no_std` 裸機可用）
- `RhaiAppCapsule::compile_from_source(&vm, manifest, rhai_source, boot_ceiling, min_policy_epoch)`（需 `features = ["compiler"]`）
- `capsule.step(&vm, SimTick)` -> `Result<Vec<AbiIntent>, AppCapsuleError>`（執行期越權自動呼叫 `capsule.revoke()`）
- `capsule.revoke()`（不可逆清除能力遮罩並鎖定為 `AppLifecycleState::Revoked`）

## 3. 下一階段建議方向（`TARGET-015` 候選）
1. **3D 投射與控制台 App 域（`app/arctyperaft`）膠囊化**：
   - 將使用者態 3D 投射與控制台邏輯改寫為受限 `rhai{app}` 膠囊（經 `cargo xtask app` 打包），透過 `arctypon-ui-gate` 可信帶（`z >= 0x4000_0000`）與 `SurfaceRegistry` 渲染受控畫面。
2. **多膠囊與 `CdbusController` 硬體總線聯動**：
   - 讓 `cdbus_driver.acaps` 驅動膠囊與上層 `step_app.acaps` 業務膠囊透過 `PulseLanceCoordinator` 進行跨膠囊 `AbiIntent` 路由與超時聯動熔斷（MMIO + UI 同步回收）。
