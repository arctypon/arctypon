# 模塊知識卡：`crates/arctypon-capsule`

* **所屬層級**：Ring 3 治理契約與 Ring 0 TCB 跨環邊界共享庫（`#![no_std]`）
* **安全屬性**：`#![forbid(unsafe_code)]`、零堆積配置（Zero-Alloc 視圖解析）、無 `f32`/`f64`
* **關聯目標**：`TARGET-006`（借鏡 NØNOS `NON-OS/microkernel` 膠囊准入與能力包絡模型）

---

## 一、 模塊定位與設計公理

`arctypon-capsule` 負責定義 Arctypon 系統中唯一合法的執行單元封裝格式——**純 `.rgrn` 密封膠囊（Sealed Capsule）**。它位於 `arctypon-bindgen` 與 `arctypon-proof` 之上，並作為 `kernel/src/user_sandbox.rs` 啟動與攔截 Ring 3 膠囊的唯一結構化契約：

1. **Only `.rgrn` 鐵律**：膠囊只封裝經過 `ArctyponVm` 編譯且通過 `residual_ast_count == 0` 與 `no_float` 驗證的 `.rgrn` 位元組碼。結構體中絕不包含 `.rhai` 文本或 AST 結構。
2. **零堆積切片視圖（Zero-Copy View）**：參考 `DatapackView` 與 `ProofBundleView` 的設計，`CapsuleView<'a>` 直接在借用的 `&'a [u8]` 緩衝區上進行對齊與邊界檢查，不在 Ring 0 觸發任何動態記憶體配置。
3. **三層單調遞減准入（Monotonic Admission）**：借鏡 NØNOS `install_caps` 與 `within_envelope`，膠囊最終獲得的能力字必須同時受限於「請求權限」、「Manifest 宣告上限」、「Trailer 密碼學簽章上限」與「系統啟動天花板」。

---

## 二、 核心資料結構與二進位佈局

一個完整的密封膠囊二進位映像（`.acaps`）由三個連續區塊組成，總長度對齊 8 bytes：

| 區塊 | 大小 | 說明與不變量 |
| :--- | :--- | :--- |
| **`CapsuleManifest`** | 固定 64 bytes | Magic `ARCTCAP1`、格式版本 `v1`、`policy_epoch`（策略紀元）、`required_caps`（必要能力字）、`optional_caps`（可選能力字，兩者聯集構成 `manifest_envelope`）與 `max_operations`（死循環熔斷上限）。 |
| **`GrainPayload` (`.rgrn`)** | 變長（8B 對齊） | 純 Grain 位元組碼。必須通過 `verify_hmod_spawn_gate` 驗證（`residual_ast_count == 0`、`no_float`）。 |
| **`CapsuleTrailer`** | 固定 112 bytes | 借鏡 NØNOS `kernel_verify/trailer.rs`，包含 `rgrn_fnv1a`（位元組碼指紋）、`manifest_fnv1a`（表頭指紋）、`signed_caps_ceiling`（簽章授權上限）以及對接 `arctypon-proof` 的 `ProofBundleHeader`（64B）。 |

---

## 三、 關鍵狀態機與邊界檢查 API

1. **`CapsuleView::from_bytes(buf: &'a [u8]) -> Result<Self, CapsuleError>`**
   * 驗證 Magic、版本、對齊偏移與長度邊界，並即時比對 `manifest_fnv1a` 與 `rgrn_fnv1a`；任何 1 位元組竄改皆回傳 `CapsuleError::IntegrityMismatch`。
2. **`CapsuleView::admit(&self, request: AdmissionRequest) -> Result<GrantedCapsule, CapsuleError>`**
   * **紀元檢查**：`manifest.policy_epoch >= request.min_policy_epoch`，防範舊版策略重放攻擊（Rollback Attack）。
   * **能力越界攔截**：若 `request.requested_caps` 包含任何未在 `manifest.envelope()`（`required_caps | optional_caps`）中宣告的位元，直接回傳 `CapsuleError::ExceedsManifestEnvelope` 拒絕啟動。
   * **單調交集計算**：`granted_caps = request.requested_caps & manifest.envelope() & trailer.signed_caps_ceiling & request.boot_ceiling`。
   * **必要權限滿足檢查**：驗證 `(granted_caps & manifest.required_caps) == manifest.required_caps`，缺一不可。
3. **`GrantedCapsule::check_syscall(&self, required_cap: CapabilityMask) -> SyscallVerdict`**
   * 借鏡 NØNOS `contract::dispatch`：
     * 若 `(self.granted_caps & required_cap) == required_cap` → `SyscallVerdict::Allow`。
     * 若 `required_cap` 位於 `self.manifest_envelope` 內但未被本次實例授予 → `SyscallVerdict::DenyEperm`（拒絕單次呼叫，不終止膠囊）。
     * 若 `required_cap` 超出 `self.manifest_envelope`（企圖呼叫 Manifest 未宣告的越權能力） → `SyscallVerdict::TerminateSigsys`（觸發 `arctyplance` 熔斷並銷毀膠囊）。
4. **`GrantedCapsule::attenuate_child(&self, child_caps: CapabilityMask) -> Result<GrantedCapsule, CapsuleError>`**
   * 借鏡 NØNOS `grant_rule::within_envelope`：確保派生子膠囊或熱重載實例的 `child_caps` 嚴格為父膠囊 `granted_caps` 的子集，嚴禁擴權。

---

## 四、 依賴邊界與紅線禁忌

* **允許依賴**：`arctypon-abi`、`arctypon-bindgen`、`arctypon-proof`（全數關閉 `default-features` 以保持純 `#![no_std]`）。
* **絕對禁止**：
  * 禁止引入 `std`、`alloc`（保持純借用視圖與值類型）、`rhai` AST 類型。
  * 禁止使用 `..` 或 `_` 萬配解構核心能力與判決列舉（遵守 `rule_card_exhaustive_destructuring.md`）。
  * 禁止出現 `f32`/`f64` 與 `unwrap()`/`panic!()`。
