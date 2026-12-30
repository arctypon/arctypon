# Arctypon 專案開發交接與架構白皮書（HANDOFF2.md）

**更新時間**：2026-12-28  
**基準規範**：`SYS-ARCH-ARCTYPON-V1-FINAL`（Rust + Rhai = 100% 雙環微內核架構）  
**門禁狀態**：✅ `cargo run -p xtask -- gate --rapx` 全量綠燈（能力位覆蓋率 `25/25` 零幽靈位元、Host 單元測試 `40/40` 通過、QEMU 裸機 `#[ktest]` `12/12` 通過、`RAPx v0.8.81` 零 `unsafe` / 零 UAF / 零 Memory Leak）  
**目標進度**：✅ `TARGET-001` 至 `TARGET-005` 全系列宏觀目標卡已 100% 交付歸檔至 `ai_dev/docs/finish_cards/`

---

## 一、 核心架構總覽：雙環 Rhai 生命體（Arctypon Capsule）

Arctypon v1 嚴格遵循 **「Ring 0 只保留微內核機制；所有驅動、服務、應用皆以 Ring 3 膠囊運行，且權限只減不增」** 公理，將系統劃分為三層正交邊界，全程遵守 `#![no_std]`（核心與契約庫）、`#![forbid(unsafe_code)]` 與能力單調遞減（Capability Monotonicity）原則：

```text
[App 投影層]  Bevy 3D 客戶端 (arctyperaft-client) / Horizon 體素模組 (arctypon-bridge)
      │  TCP 127.0.0.1:4444 (ASCII DiagShell + [0xAE, 0x01] 二進位遙測幀)
      ▼
[Ring 3 治理與硬體隔離沙盒]
  ├── arctypon-proof (no_std): ProofBundleHeader (ARCTPRF1) + CapsulePublicValues (48B) 雙重承諾
  ├── arctypon-ui-gate (no_std): SurfaceRegistry (z >= 0x4000_0000 可信帶) + InputRouter (單一輸入路由)
  ├── arctypon-bindgen (no_std): SaveAddress(u16) 4+4+8 分區尋址 + CapabilityToken 單調派生
  └── UserSandbox (ostd::user): 獨立 VmSpace 頁表隔離 + REX syscall 閘門 + Page Fault 攔截
      │  VerifiedCapsuleGrant (單調降權交集: requested & signed & boot_ceiling)
      ▼
[Ring 0 物理與確定性 TCB]
  ├── HardwareBroker (hw_broker.rs): Mediated MMIO 隔離影子頁 + 無 IOMMU 拒絕 Bus-Master DMA 鐵律
  ├── DualRingCapsule + ArctyponVm: 純 Grain VM (no_ast, residual_count == 0) 執行 .rgrn
  ├── KernelHud (ostd::io::IoMem): UEFI GOP 800x600x32 寒極光影 HUD + 增量髒矩形刷寫
  └── DualUartSink (COM1 + COM2 0x2F8): 單流雙模 UartMux 確定性狀態機
```

---

## 二、 已交付的核心模組與工程里程碑（`TARGET-001` ～ `TARGET-005`）

### 1. 硬體仲介者與 Ring 3 驅動膠囊隔離（`TARGET-001` — `kernel/src/hw_broker.rs`）
* **能力位擴充（`crates/arctypon-abi/src/capability.rs`）**：新增 `DRIVER_CLAIM`、`MMIO_MAP`、`PIO_GRANT`、`DMA_MAP`、`IRQ_BIND`（全 `CapabilityMask` 共 12 位），外部原始能力字一律透過 `CapabilityMask::from_bits` 嚴格解析，拒絕未定義保留位元。
* **無 IOMMU 拒絕鐵律**：`HardwareBroker::authorize_dma_claim` 在 `IommuPosture::Absent` 與 `ReleaseStrict` 模式下硬性拒絕所有 Bus-Master `DMA_MAP`。
* **Mediated MMIO 隔離與熔斷回收**：`MmioGrant` 獨佔持有 OSTD `IoMem`（透過 `mediated_write_u32` 提供邊界與憑證受檢寫入），並將隔離的 `UFrame` 影子暫存器頁映射進 Ring 3 `VmSpace`；`revoke` 時清零影子頁並主動 `unmap`。
* **QEMU 裸機實證**：通過 `ktest_hw_broker_enforces_strict_caps_and_no_iommu_dma_deny` 與 `ktest_hw_broker_mmio_grant_and_revocation_in_qemu`。

### 2. 可信桌面、表面註冊表與單一輸入路由（`TARGET-002` — `crates/arctypon-ui-gate`）
* **13 項 UI 與輸入能力位（`UiSurfaceCap`）**：涵蓋 `UI_SURFACE_CREATE/SHARE/MAP`、`UI_TRUSTED_BAND_SUBMIT`、`INPUT_RAW_DRAIN/FOCUS_GRANT/RESERVED_CHORD`、`CLIPBOARD_READ/WRITE/CLEAR`、`UI_SPAWN_WINDOW`、`TOOL_RUN`、`SCREEN_CAPTURE`。
* **防欺騙與防探測契約**：
  * `SurfaceRegistry`（零堆積 32 槽位）：`z >= 0x4000_0000` 可信帶僅限持有 `UI_TRUSTED_BAND_SUBMIT` 的系統殼層提交；無權限與不存在的 Handle 查詢統一回傳 `UiGateError::AccessDenied`，不洩漏 Handle 存在性。
  * `InputRouter`：保留和弦無條件直通系統殼層；焦點轉移受 `arctypulse` 確定性時鐘 `SPAWN_FOCUS_WINDOW_TICKS`（500 ticks = 5 秒）約束；剪貼簿僅限當前聚焦視窗或殼層存取；螢幕擷取預設拒絕並排除可信帶。

### 3. `arctypon-bindgen` 三層契約與 `.hmod` 封裝（`TARGET-003` — `crates/arctypon-bindgen`）
* **`SaveAddress(u16)`**：實作 `4-bit 分區 + 4-bit 目錄 + 8-bit 檔案` 緊湊位元定址與 `16-bit` 分區遮罩邊界驗證。
* **`CapabilityToken` 與 `EngineSpec`**：實作嚴格單調遞減派生（`attenuate` 禁止擴權）、`CrossRingCallFrame`（`#[repr(C)]` 跨環呼叫標頭）與 `HmodGrainHeader`（`verify_hmod_spawn_gate` 強制 `residual_ast_count == 0` 與 `no_float`）。

### 4. SP1 RISC-V zkVM 零知識證明驗證介面（`TARGET-004` — `crates/arctypon-proof`）
* **雙重承諾結構綁定**：`ProofBundleHeader`（64 bytes，`ARCTPRF1`）搭配 `CapsulePublicValues`（48 bytes），同時鎖定 `vkey_hash`、`.rgrn` 的 64-bit FNV-1a 雜湊、授權能力上限與模擬前後狀態雜湊，並預留 `Sp1NoStdVerifier`（`zk-sp1` feature）對接 `sp1-verifier` Groth16 / Plonk 後端。
* **雙環密封膠囊（`kernel/src/user_sandbox.rs` — `DualRingCapsule`）**：通過 QEMU 裸機 `ktest_dual_ring_capsule_end_to_end_in_qemu`，驗證「Ring 3 證明門禁 → Ring 0 確定性 `.rgrn` 執行 → 竄改 1 位元組防替換攔截」。

### 5. 純 Rust 門禁執行器與離線工具鏈（`TARGET-005` — `xtask`）
* **`cargo xtask capability-audit`**：靜態掃描全工作區 25 個宣告能力位（`CapabilityMask` 12 位 + `UiSurfaceCap` 13 位），強制 `declared == consulted`（`25 declared, 25 consulted, 0 unenforced`），徹底消除幽靈能力位。
* **`cargo xtask gate [--rapx]`**：純 Rust 自動化門禁器，串聯 `Cargo.lock` 禁用詞掃描 → 能力覆蓋率自檢 → `fmt` / `clippy` / 全工作區 40 項單元測試 → `grain` / `prove` / `bindgen` 離線封裝預檢 → `nightly-2026-11-16` QEMU 裸機 12 項 `#[ktest]` → `nightly` 獨立 `target/rapx` 深度安全審計。

---

## 三、 常用建置、測試與啟動指令速查

```bash
# 1. 純 Rust 全量門禁（能力自檢 + 單元測試 + 封裝預檢 + QEMU 裸機 12 項 #[ktest] + RAPx 審計）
cargo run -p xtask -- gate --rapx

# 2. 離線工具鏈單步指令
cargo run -p xtask -- capability-audit
cargo run -p xtask -- grain   --input assets/arctypon/policy/step.rhai --output target/step_capsule.rgrn --verify
cargo run -p xtask -- prove   --rgrn target/step_capsule.rgrn --output target/step_capsule.proof
cargo run -p xtask -- bindgen --rgrn target/step_capsule.rgrn --output target/arctyperaft.hmod
cargo run -p xtask -- pack    --input assets --output target/arctypon_base.apack

# 3. 啟動 QEMU 裸機 UEFI GOP 圖形介面 + COM2 TCP 4444 雙模控制台
./run-gui.sh

# 4. 連線裸機 COM2 控制台（另開終端機）
nc 127.0.0.1 4444
```

---

## 四、 下一階段演進路線（Next Steps）

1. **接線真實 `sp1-verifier` 密碼學庫（`zk-sp1` feature）**：在 `crates/arctypon-proof` 中引入 `sp1-verifier`（`default-features = false`），並於 `xtask prove` 支援匯入 `cargo prove` 產出的真實 Groth16 / Plonk 證明檔案。
2. **`arctypulse` 確定性時鐘與 `arctyplance` 熔斷閉環整合**：將 `arctypon-ui-gate` 的 `InputRouter` 5 秒焦點狀態機與 `HardwareBroker::revoke` 接入核心主迴圈的 `arctypulse` 心跳中。
3. **代碼警告清零**：清理 `crates/arctypon-abi/src/lib.rs` 註解中的 `ẕ` 字元提示與 `kernel/src/diag_shell.rs` 的未使用輔助結構，達成零警告編譯。
