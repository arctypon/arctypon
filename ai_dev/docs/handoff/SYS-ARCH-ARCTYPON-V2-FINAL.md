# AGENTS.md — Arctypon V2 工程開發最高憲法

**基準版本**：`SYS-ARCH-ARCTYPON-V2-FINAL`（凍結基準）  
**語言與架構公理**：`Rust + Rhai = 100%`（嚴禁 Python、Shell 業務邏輯、C/C++、獨立 `.s`、Java；底層彙編僅限 `core::arch::asm!` 於 `osdk`/`ostd::arch`）。所有裝置驅動程式、UI 合成器、系統服務與策略治理均作為功能受限的 `Rhai Engine` 膠囊（離線編譯為零殘留 AST 的 `.rgrn` 位元組碼），透過能力邊界呼叫受控的零環境權限（Zero-Ambient-Authority）Rust 原語函數。

---

## 一、 雙環三域與可信計算基（TCB）架構模型

1. **Ring 0（`kernel/` — `osdk run/test` Ring 0 `{ rhai (no_ast), ostd }`）**：
   * 唯一可信計算基（TCB），純 `#![no_std]` 且強制 `#![forbid(unsafe_code)]`。
   * 僅保留極簡微內核機制：`ostd` 物理抽象、`UserSandbox` 獨立頁表隔離、`HardwareBroker`（No-IOMMU 強制拒絕 DMA + 可撤銷 4 KiB 影子 MMIO 頁）、`PulseLanceCoordinator`（`arctypulse` 確定性心跳看門狗 + `arctyplance` 跨子系統聯動熔斷）、`SaveAddress(u16)` 分區隔離儲存、`sansio` 通訊幀與 `no_ast` Rhai Grain VM（僅執行預檢通過且 `residual_count == 0` 的 `.rgrn`）。
   * 嚴禁解析 `.rhai` 源碼、嚴禁引入 `std`、壁鐘（Wall-Clock）、浮點運算（`f32`/`f64`）或任何外部重型依賴。
2. **Ring 3（`crates/arctypon-*` — 能力受限策略、驅動與 UI 膠囊層）**：
   * **能力密封與後量子驗證**：`arctypon-capsule` 封裝 `.acaps` 密封膠囊（NØNOS 風格單調能力信封 `Allow`/`DenyEperm`/`TerminateSigsys` + **NIST FIPS 204 `ML-DSA-65`** 後量子簽章）；`arctypon-proof` 透過 **`sp1-verifier v6.10.0`** 執行固定形狀 Groth16 / Plonk BN254 零知識證明與狀態承諾綁定。
   * **受控驅動與可信 UI 守門人**：`arctypon-cdbus` 提供零堆積確定性 `sansio` 工業總線編解碼與 256B 影子頁控制器；`arctypon-ui-gate` 提供防探測 `SurfaceRegistry`、可信帶（`z >= 0x4000_0000`）與受 `arctypulse` 視窗約束的 `InputRouter`；`arctypon-bindgen` 負責 `.hmod` 啟動門禁與單調能力令牌（`CapabilityToken`）。
   * 透過 `ostd::user::UserMode` 與 `#[repr(C)]` 跨環幀與 Ring 0 通訊，嚴格遵守「能力只減不增」單調遞減原則與「先停用、再回收（Revoke-Before-Free）」鐵律。
3. **Host 工具鏈與 App 域（`xtask/` & `app/arctyperaft/`）**：
   * `xtask/` 以 100% 純 Rust + `rhai v1.28.0` 多層 AST 宣告式建置引擎（`script` / `--patch` / `--watch`）統一納管 `.rgrn` 編譯、`.acaps` 密封、雙次構建位元級雜湊比對、FIPS 204 `ML-DSA-65` 發布清單（`SHA256SUMS` + `BLAKE3SUMS` + `build-receipt.json`）與 QEMU 裸機門禁。
   * App 域（3D 投射與控制台）嚴禁直接存取硬體或 Ring 0 記憶體，一律經 Ring 3 能力邊界與受控 IPC 互動。

---

## 二、 八大 V2 邊界紅線（AI 修改強制檢查）

1. **單向依賴**：`app` 與一般 Ring 3 膠囊絕不直接存取 Ring 0 記憶體或物理 MMIO，一律經 `HardwareBroker`、`arctypon-ui-gate` 與受控 `#[repr(C)]` 跨環系統呼叫互動。
2. **零源碼進 Ring 0**：Ring 0 絕不解析 `.rhai` 源碼，只執行經過 ABI 指紋校驗（`only_i64` + `no_float`）與 `residual_count == 0` 的 `.rgrn` 位元組碼。
3. **TCB 純淨度與零牆上時鐘**：外部語言、Cedar、jiff、Bevy、Loro、Python/Java/Wine 絕不進入 `ostd` TCB；所有時鐘、租約超時與重播判定一律基於確定性整數 `SimTick`。
4. **能力單調衰減與窮舉解構**：所有能力位元經 `bitflags` 定義並受 `capability-audit`（25/25 覆蓋率）檢查，越權即拒或觸發 `TerminateSigsys`；所有安全關鍵 `match` 與結構解構嚴禁使用 `_` 或 `..` 模糊萬配。
5. **`.hmod` 與 `.acaps` 強制契約**：所有 `.hmod` 必須具備 `bindgen.json`、`capabilities.bitflags` 與 `os/partition.bitflags`；所有 `.acaps` 必須通過 Manifest 雜湊、政策紀元（`policy_epoch`）與 `ProofBundleHeader` 雙向綁定校驗。
6. **禁用 `unchecked` 與確定性熔斷語意**：全工作區禁止啟用 Rhai `unchecked` feature；`max_operations` 僅作為迴圈入口／回跳的死循環燃料熔斷，真實生命週期由 `arctypulse` 心跳租約與 `arctyplance` 聯動撤銷（MMIO + UI 表面 + 焦點同步回收）把關。
7. **研究項隔離**：Lean 4、Verus、多語言相容與 C 驅動全部留待 `verify/` 與 `ai_dev/docs/research/`，不阻塞主線推進。
8. **AI 開發工作流（`bak_first`）**：修改任何核心檔案前必須先備份至 `ai_dev/docs/bak/`，通過全量 `xtask gate` 門禁並歸檔知識卡／日誌卡後才可清理備份並標記完成。

---

## 三、 每次提交前必過全量門禁（`cargo run -p xtask -- gate`）

1. **依賴與能力覆蓋率審計**：`Cargo.lock` 禁用詞掃描（嚴禁出現 `"unchecked"`）與 `capability-audit`（25 declared, 25 consulted, 0 unenforced）。
2. **格式、靜態分析與全工作區單元測試**：`cargo fmt --all --check`、`cargo clippy --workspace --exclude arctypon --all-targets -- -D warnings` 與全量 Host 單元測試（48 項全綠）。
3. **離線封裝預檢、雙次構建位元級復現與後量子發布清單驗證**：`grain`（`residual=0`）、`capsule`（雙次構建 FNV-1a 位元級一致）、`prove`、`bindgen` 與 `release --verify`（`SHA256SUMS` + `BLAKE3SUMS` + FIPS 204 `ML-DSA-65` 驗章通過）。
4. **QEMU 裸機 Kernel 測試（`cargo osdk test`）**：在真實 `x86_64` UEFI QEMU 環境中通過全部裸機 `#[ktest]`（15/15 通過）及選配 `--rapx` 深度安全靜態分析。
