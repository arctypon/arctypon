# PLAN-006：實作 `crates/arctypon-capsule` 純 `.rgrn` 封裝與准入契約

* **對應目標卡**：`TARGET-006`
* **前置知識卡**：`ai_dev/docs/explain_cards/crates/arctypon-capsule.md`
* **狀態**：`READY`（執行前請先執行 `bak_first` 並移入 `in_progress_cards/`）

---

## 一、 ⚠️ 強制備份清單（`bak_first`）

在修改任何既有檔案前，必須先將以下檔案備份至 `ai_dev/docs/bak/`（加上時間戳或 `.bak` 後綴）：

1. `Cargo.toml`（根目錄 Workspace 成員清單）
2. `xtask/src/main.rs`（新增 `capsule` 封裝子命令與 `gate` 預檢）
3. `kernel/Cargo.toml` 與 `kernel/src/user_sandbox.rs`（對接 `arctypon-capsule` 准入與系統呼叫判決）

---

## 二、 分步實作計畫（Step-by-Step）

### Step 1：建立 `crates/arctypon-capsule` 骨架
* 建立 `crates/arctypon-capsule/Cargo.toml`：設定 `edition = "2024"`（與工作區一致），依賴 `arctypon-abi`、`arctypon-bindgen`、`arctypon-proof`（`default-features = false`）。
* 在 root `Cargo.toml` 的 `members` 加入 `"crates/arctypon-capsule"`。

### Step 2：實作無堆積二進位解析與准入狀態機（`crates/arctypon-capsule/src/lib.rs`）
* 宣告 `#![no_std]`、`#![forbid(unsafe_code)]` 與全套 `clippy::unwrap_used` / `expect_used` / `panic` 拒絕屬性。
* 實作 `CapsuleManifest`（64B）、`CapsuleTrailer`（112B）、`CapsuleView<'a>`、`AdmissionRequest`、`GrantedCapsule` 與 `SyscallVerdict`。
* 實作完整 Host 單元測試（測試零竄改通過、竄改 `.rgrn` 1 byte 失敗、越界請求拒絕啟動、系統呼叫 `Allow` / `DenyEperm` / `TerminateSigsys` 三態窮舉判決、子膠囊單調降權）。

### Step 3：接入 `xtask` 離線工具鏈與雙次構建雜湊比對
* 在 `xtask/src/main.rs` 新增 `cargo xtask capsule --rgrn <輸入.rgrn> --output <輸出.acaps>` 子命令，自動組裝 `CapsuleManifest` + `.rgrn` + `CapsuleTrailer` 並執行自我准入驗證。
* 更新 `run_gate`：納入 `.acaps` 離線封裝預檢，並加入連續兩次編譯 `.rgrn` / `.acaps` 的 **雙次構建雜湊比對**，達成 `AGENTS.md` 門禁第 5 項要求。

### Step 4：接入 Ring 0 `kernel/src/user_sandbox.rs` 與 QEMU `#[ktest]`
* 備份並更新 `kernel/src/user_sandbox.rs`，讓 `DualRingCapsule` 透過 `CapsuleView::admit` 執行准入檢查，並透過 `GrantedCapsule::check_syscall` 驗證跨環能力字。
* 新增裸機測試 `ktest_sealed_capsule_admission_and_sigsys_in_qemu`，驗證正常執行、竄改攔截與未宣告能力越權熔斷。

---

## 三、 驗收與歸檔步驟（SOP 第 5～6 步）

1. 執行 `cargo run -p xtask -- capability-audit`，確認 `declared == consulted` 零幽靈能力位。
2. 執行 `cargo run -p xtask -- gate --rapx`，確認全量綠燈。
3. 若過程中遇到任何編譯或架構踩坑，記錄於 `ai_dev/docs/log_cards/`。
4. 將本計畫卡移至 `ai_dev/docs/finish_cards/`，並清理 `ai_dev/docs/bak/` 下的暫存備份檔。
