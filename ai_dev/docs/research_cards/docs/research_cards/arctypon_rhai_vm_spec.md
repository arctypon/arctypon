# Arctypon Rhai 虛擬機技術規範白皮書（v1.0）

* **文件定位**：`docs/dev_cards/arctypon_rhai_vm_spec.md`
* **核心底座**：`Rhai v1.27+`（Grain 位元組碼模式、`no_std`、`no_ast`、`compact_str`）
* **架構哲學**：無垃圾回收（GC-free）、100% 位元級確定性、能力沙盒化（Capability-based）且與底層作業系統解耦（Non-OS）的應用程式虛擬機。

---

## 第 1 章：設計目標與與傳統 JVM 的核心差異

Arctypon 虛擬機（以下簡稱 **Arctypon VM**）不追求模擬傳統 POSIX 作業系統，而是為分散式 Actor 與自主策略邏輯提供一個**「一次編譯、確定性跨環境執行」**的托管沙盒。

| 規範維度 | 傳統 Java 虛擬機（JVM） | Arctypon Rhai 虛擬機（Arctypon VM） |
| :--- | :--- | :--- |
| **宿主環境隔離** | 依賴各地作業系統實作龐大的 Java 核心 API（JCL）。 | 僅依賴極簡契約 **`arctypon-abi`**，無縫運行於 **`Asterinas OSTD` 裸機**與 **`arctypon-sim` 模擬器**。 |
| **執行格式與載入** | `.class` 位元組碼，執行期包含類別載入、連結與即時編譯（JIT）。 | 離線編譯為 **Rhai Grain 位元組碼**，核心啟用 `no_ast` 徹底剝離詞法與語法解析器。 |
| **記憶體模型** | 全域共享垃圾回收堆（GC Heap），存在不可預測的 GC 停頓。 | **無 GC（GC-free）**：基於 Actor 私有隔離狀態與受限配置器，零 Stop-the-world 停頓。 |
| **時間與 I/O 模型** | 具備隱式環境權限（可直接呼叫 `System.currentTimeMillis()` 或讀寫檔案）。 | **Sans-IO 推拉架構**：零環境權限，邏輯時脈（`SimTick`）與所有外部事件均由外部顯式注入。 |
| **原生介面安全** | 透過 C 語言 JNI 橋接，易引入記憶體安全漏洞與未定義行為（UB）。 | 100% **`#![forbid(unsafe_code)]`** Safe Rust 能力介面，由編譯期憑證與 `bitflags` 遮罩保護。 |

---

## 第 2 章：系統分層架構（Crate 邊界規範）

Arctypon VM 嚴格遵守 Workspace 模組化隔離規則，禁止任何跨層反向依賴：

請謹慎使用程式碼。
┌─────────────────────────────────────────────────────────────────┐
│  應用與策略層：離線編譯的 Rhai Grain 位元組碼 (.grain)             │
├─────────────────────────────────────────────────────────────────┤
│  虛擬機執行期 (crates/arctypon-runtime)                          │
│  • Rhai Engine (no_std + no_ast + only_i64 + no_float)          │
│  • 燃料計量器 (max_operations) 與資源上界控制器                    │
│  • Sans-IO 意圖輸出佇列與狀態快照介面                              │
├─────────────────────────────────────────────────────────────────┤
│  核心抽象層 / KAL (crates/arctypon-abi & arctypon-types)         │
│  • KernelCapability Trait & bitflags 權限位元遮罩               │
│  • 確定性邏輯時脈 (SimTick) 與純資料型別 (ActorId, AbiIntent)     │
├──────────────────────────────┬──────────────────────────────────┤
│  裸機宿主驅動 (kernel)        │  確定性模擬驅動 (arctypon-sim)    │
│  • 基於 Asterinas OSTD 0.19  │  • 宿主機記憶體迴圈與時間快轉重播  │
└──────────────────────────────┴──────────────────────────────────┘

---

## 第 3 章：安全載入與驗證規範（對標 JVM Class Loader）

為確保不可信或熱更新的策略腳本（`rule_card_extension_safety.md`）無法破壞核心穩定性，位元組碼載入必須遵循三階段驗證流程：

1. **離線編譯（Host Toolchain）**：
   * 開發者在宿主機使用 `grain-compile` 將 `.rhai` 原始碼預先編譯為 Grain 位元組碼，或封裝進帶有版本與校驗資訊的 `micropb` 資源信封中。
2. **純執行期裁剪（`no_ast` 強制要求）**：
   * `arctypon-runtime` 必須關閉 Rhai 預設特性，僅啟用 `no_std`、`no_ast`、`only_i64`、`no_float` 與 `compact_str`（規避已停止維護且具安全公告的 `smartstring`）。
   * 虛擬機核心不包含任何字串解析能力，杜絕執行期動態 `eval()` 注入風險。
3. **延遲模組綁定（Lazy Manifests）**：
   * 系統能力透過 `#[export_module(manifest)]` 與 `Module::from_manifest` 註冊。虛擬機僅在腳本實際呼叫某項能力時才解析該函式並核對當前 Actor 的 `bitflags` 權限，將單實例記憶體占用降至最低。

---

## 第 4 章：確定性執行與資料型別規範（`rule_card_determinism.md`）

為保證同一份 Grain 位元組碼在 `kernel` 與 `arctypon-sim` 中產生位元級一致的執行結果，強制執行以下四項硬性約束：

1. **禁用硬體浮點數（Zero-FPU Policy）**：
   * 啟用 `only_i64` 與 `no_float`，所有數值運算統一使用 64 位元有號整數（`i64`）或上層約定的定點數比例（如 `0..=1000` 或 Q24.8）。核心態無需保存/恢復 FPU/SSE 暫存器，且徹底消除跨平台浮點舍入差異。
2. **確定性容器迭代順序**：
   * 在 `no_std` 環境下，Rhai 物件映射表（`Map`）底層採用紅黑樹（`BTreeMap`）實作，鍵值型別採用 `CompactString`。所有鍵值走訪順序具備完全確定性，無隨機雜湊種子（Random Hash Seed）干擾。
3. **算術與邊界確定性失敗（No Kernel Panic）**：
   * 橋接層（`arctypon-runtime`）嚴禁出現 `.unwrap()`、`.expect()` 或 `panic!()`。任何除零、整數溢位或陣列越界均由 Rhai 虛擬機攔截為 `EvalAltResult` 錯誤並安全中止當前 Actor 步進，絕不引發 Kernel Panic。
4. **燃料預算與資源上界（Deterministic Fuel Metering）**：
   * 每個 VM 實例在啟動前必須強制設定確定性資源天花板：
     * `set_max_operations(N)`：限制單次 Tick 允許執行的最大位元組碼指令步數（防止無窮迴圈獨佔 CPU）。
     * `set_max_call_levels(16)` / `set_max_expr_depths(16, 16)`：防止深層遞迴導致核心堆疊溢位。
     * `set_max_string_size` / `set_max_array_size`：防止腳本配置無界記憶體。

---

## 第 5 章：Sans-IO 執行模型與能力安全（`arctypon-abi` 契約）

Arctypon VM 採用 **Sans-IO 推拉步進模型**，將「腳本計算」與「系統副作用」完全隔離：

1. **無環境權限（Ambient Authority = 0）**：
   * 引擎必須透過 `Engine::new_raw()` 初始化，嚴禁註冊任何直接存取檔案系統、網路或硬體時鐘的預設模組。
2. **能力憑證注入（Capability Handle）**：
   * 每次呼叫 `eval_ast_with_scope` 時，由宿主端注入持有 `bitflags` 權限遮罩的 `ScriptContext` 句柄。
   * 當腳本呼叫註冊的能力函式（例如 `ctx.emit_intent(target, code)`）時，橋接層先驗證權限遮罩，通過後僅將純資料結構 `AbiIntent` 推入輸出緩衝區，**不在 VM 執行期間直接修改外部世界狀態**。
3. **外部驅動步進迴圈**：
   * 單次 Tick 執行完畢後，由 `kernel` 或 `arctypon-sim` 透過 `poll_intent()` 拉出所有產生的意圖，統一交由 `arctypon-core` 仲裁並執行。

---

## 第 6 章：狀態持久化與確定性重播（`arctypon-save`）

1. **狀態與代碼分離**：
   * Grain 位元組碼（`.grain`）視為不可變唯讀資產（Immutable Asset）；Actor 的執行期業務狀態則保存在獨立的純資料狀態結構體中。
2. **快照序列化**：
   * 每次步進結束且 `Scope` 暫存變數清空後，核心狀態透過 `postcard` 序列化為緊湊二進位快照（外層可選擇以 `micropb` 信封包裝版本號）。
   * 重播（Replay）時，只需載入相同快照與相同的輸入事件序列，即可在 `arctypon-sim` 中精準重現任意歷史 Tick 的虛擬機行為。

---

## 第 7 章：合規性檢查清單（Gate 驗收標準）

在 `gate.sh` 與靜態分析（RAPx）階段，所有涉及 `arctypon-runtime` 的變更必須通過以下檢核：

* [ ] `Cargo.toml` 中 `rhai` 已明確設定 `default-features = false`，且包含 `no_std`、`no_ast`、`only_i64`、`no_float`、`compact_str`。
* [ ] 全 Crate 頂部宣告 `#![no_std]` 與 `#![forbid(unsafe_code)]`。
* [ ] 程式碼中無任何 `unwrap()`、`expect()`、`panic!()` 或針對外部列舉的萬用字元匹配（`wildcard_enum_match_arm = "deny"`）。
* [ ] 所有暴露給 Rhai 的能力函式均已設定 `max_operations` 上限，且經過 `bitflags` 權限驗證。
* [ ] 同一段測試位元組碼在 `arctypon-sim` 連續重播 100 次，產生的 `postcard` 狀態快照 SHA-256 雜湊值完全一致。