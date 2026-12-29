# TARGET-006：獨立 `arctypon-capsule` 雙環封裝與純 `.rgrn` 密碼學准入契約

* **狀態**：`READY`（V2 演進首張目標卡）
* **靈感來源**：NØNOS (`NON-OS/microkernel`) 能力微內核保證（Manifest 權限上限、Trailer 密碼學量測、跨環邊界能力字檢查、子派生權限不逾越母體包絡）
* **目標路徑**：`crates/arctypon-capsule`（純 `#![no_std]` + `#![forbid(unsafe_code)]`）
* **前置依賴**：`TARGET-001` ～ `TARGET-005`（已歸檔）

---

## 一、 核心設計目標（Only `.rgrn` Iron Law）

將分散在 `kernel/src/user_sandbox.rs` 與 `crates/arctypon-proof` 的膠囊生命週期邏輯抽離並收斂為獨立契約庫 `crates/arctypon-capsule`，確立以下鐵律：

1. **純 `.rgrn` 負載零源碼（Only `.rgrn`）**：
   * `CapsuleImage` 僅接受經過 `arctypon-bindgen` 與 `ArctyponVm` 預編譯的 `.rgrn` 位元組碼負載（強制驗證 `residual_ast_count == 0` 與 `no_float`），嚴禁在結構定義或執行路徑中出現任何 `.rhai` 原始碼字串或 AST 節點。
2. **三層簽章量測與權限交集准入（借鉴 NØNOS `install_caps` 與 `verify_measured`）**：
   * 膠囊啟動時必須通過 `CapsuleManifest`（宣告需求與可選能力字）與 `CapsuleTrailer`（綁定 `.rgrn` FNV-1a 雜湊、策略紀元 `policy_epoch` 與密碼學證明摘要）的雙重驗證。
   * 實際授予的 `GrantedCapWord` 嚴格計算為：`requested_caps & manifest_envelope & trailer_signed_caps & boot_profile_ceiling`；任何越界請求直接拒绝啟動（Refuse Spawn）。
3. **子膠囊與派生令牌包絡鎖定（借鉴 NØNOS `within_envelope`）**：
   * 任何由父膠囊派生或熱重載（Hot-Reload）的新膠囊實例，其能力字必須嚴格位於父膠囊 `manifest_envelope` 之內，且不可透過重複請求重新取得已撤銷（`revoke`）的硬體或 UI 權限。
4. **跨環系統呼叫契約攔截（借鉴 NØNOS `contract::dispatch`）**：
   * 定義無堆積（Zero-Alloc）的 `CapsuleSyscallGate`，在 Ring 3 膠囊發出跨環呼叫時檢查目標能力位：未持有授權回傳 `EPERM` 拒絕；若呼叫超出 `CapsuleManifest` 宣告範圍（未宣告能力），立即觸發 `arctyplance` 熔斷並終止該膠囊。

---

## 二、 工程交付與驗收標準（Acceptance Criteria）

1. **新增 Crate 與 Workspace 接入**：
   * 建立 `crates/arctypon-capsule/Cargo.toml` 與 `src/lib.rs`，宣告 `#![no_std]` 與 `#![forbid(unsafe_code)]`，並加入根目錄 `Cargo.toml` 的 `members`。
2. **離線工具鏈與門禁同步**：
   * 在 `xtask` 新增 `capsule` 封裝／驗證子命令（產出包含 Manifest + `.rgrn` + Trailer 的完整密封膠囊包），並納入 `cargo xtask gate` 的離線預檢與「雙次構建雜湊比對」。
   * `cargo xtask capability-audit` 維持 `declared == consulted` 零幽靈能力位。
3. **跨環境測試全綠**：
   * Host 單元測試覆蓋「竄改 `.rgrn` 1 位元組拦截」、「逾越 Manifest 上限拒絶啟動」、「跨環呼叫未宣告能力位觸發熔斷」。
   * QEMU 裸機 `#[ktest]` 驗證 `kernel/` 透過 `arctypon-capsule` 載入並執行純 `.rgrn` 膠囊。
   * `cargo run -p xtask -- gate --rapx` 全量綠燈。
