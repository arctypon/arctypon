# 完成卡片：Arctypon VM 沙盒、確定性快照與全鏈路門禁（gate.sh v4）

* **任務狀態**：已完成（Completed & Verified）
* **完成日期**：2026-12-23
* **關聯架構文件**：`docs/dev_cards/arctypon_rhai_vm_spec.md`

---

## 1. 交付成果摘要

1. **零配置資源與封包基礎（`arctypon-types`）**：
   * 新增 `SimTick` / `SimDuration`（飽和運算防溢位）、`ResourceId`（`const fn` 編譯期解析 `namespace:path` 與 FNV-1a 雜湊，採緊湊 `&str` 序列化避開 `serde` 陣列長度限制）與 `DatapackView<'a>`（零拷貝 `.apack` 封包解析與 `O(log N)` 二分搜尋）。
2. **KAL 能力邊界與 Sans-IO 匯流排（`arctypon-abi`）**：
   * 引入 `bitflags` 定義 `CapabilityMask`（對齊 `ActorMessage::capability_token`）。
   * 實作編譯期不可偽造的 ZST 能力憑證 `Cap<P>`（`PermEmitMsg`、`PermReadDatapack`）與 `AbiIntent` / `KernelCapability` 契約。
3. **燃料計量 Rhai 虛擬機沙盒（`arctypon-runtime`）**：
   * 基於 `Rhai v1.27`（`no_std`、`only_i64`、`no_float`、`compact_str`），實作 `ArctyponVm` 與 `ScriptContext`。
   * 強制設定 `max_operations`、`max_call_levels`、`max_expr_depths` 與 `max_intents_per_step`，腳本僅能透過 `ctx.tick()`、`ctx.emit()` 與 `ctx.checkpoint()` 產生 `AbiIntent`，無任何環境權限。
4. **確定性快照與雙環境貫通（`arctypon-save`、`arctypon-sim`、`kernel`）**：
   * 實作 `arctypon-save`（`ARCTSAVE` 檔頭 ＋ FNV-1a 校驗碼 ＋ `postcard` 編解碼），驗證斷點還原後繼續推進模擬仍保持位元級 `state_hash()` 一致。
   * 完成 `SimKernelHost`（`arctypon-sim`）與 `kernel/src/vm_task.rs`（`#[ktest]`），在 QEMU 裸機 UEFI 環境中跑通完整閉環。
5. **自動化安全閘門升級（`gate.sh` v4）**：
   * 修正根目錄 `Cargo.toml` 成員路徑拼寫（`arctypon-save`）。
   * 鎖定 `kernel/rust-toolchain.toml` 為 `nightly-2026-11-16`，並整合 `RAPx v0.8.81`（`audit` / `check` / `deslopify`）全數零警告通過。

---

## 2. 關鍵避坑紀錄（供後續開發與 AI 助手參考）

* **Rhai `no_std` + `serde` 衝突**：`rhai v1.27.0` 在開啟 `no_std` 與 `serde` 時會因單執行緒 `Rc<RefCell<Dynamic>>` 缺少 `.read()` 方法而編譯失敗；本專案統一由 `arctypon-types` 純資料結構對接 `postcard`，故 `arctypon-runtime` 嚴禁開啟 `rhai/serde` feature。
* **Rhai `no_ast` 裁剪邊界**：開啟 `rhai/no_ast` 會連同 `rhai::AST` 型別一併移除；因此保留 `AST` 型別以載入預編譯位元組碼，改由 `arctypon-runtime` 自身的 `compiler` feature 隔離 `compile_source` 方法。
* **OSDK 與 RAPx 工具鏈隔離**：`cargo-osdk` 直接透過 `PATH` 尋找實體 `cargo` 執行檔（不讀 `rust-toolchain.toml`），`gate.sh` 需顯式注入 `nightly-2026-11-16` 的 `bin` 路徑；而執行 `cargo rapx` 時需加上 `--exclude arctypon` 排除依賴裸機目標的 `kernel`。
