# SPEC: Rhai Grain VM 與 Rhai 值語意工程規範（`RHAI_GRAIN_SPEC.md`）

* **適用範圍**：`crates/arctypon-runtime`、`xtask`（`grain` / `capsule` / `script`）、`assets/arctypon/policy/*.rhai`
* **基準版本**：`SYS-ARCH-ARCTYPON-V2-FINAL`（`rhai v1.28.0`）
* **整理時間**：2026-12-29

---

## 一、 Rhai Grain VM 核心架構與編譯期紅線

Rhai Grain 將動態腳本的 `AST` 轉譯為扁平、緊湊的二進位指令串流（`.rgrn`），使 Ring 0 微內核無需包含詞法解析器（Parser）與 `AST` 樹結構（啟用 `no_ast`），徹底落實「零源碼、零 AST 進 Ring 0」公理。

### 1. 零殘留 AST 鐵律（`residual_count() == 0`）
* **轉譯與序列化門禁**：`Compiler::compile(&ast)` 產出 `Program` 後，必須驗證 `program.residual_count() == 0`。
* **拒絕機制**：`Program::write()` 僅在 `residual_count() == 0` 時才會成功序列化為 `.rgrn` 位元組碼；若腳本包含不支援的語法（會留下殘留 AST 碎片），`write()` 會直接拒絕。
* **Arctypon 嚴禁在膠囊腳本中使用的語法**：
  * `eval(...)` 動態求值
  * 修改外部 `Scope` 的自訂語法（Custom Syntax）
  * 包含會影響外層迴圈的 `return`、`continue` 或 `break` 的自訂語法
  * 在 `OptimizationLevel::Full` 下將自訂 Rust 型別註冊為常數（Custom type constants）

### 2. ABI 指紋與雙重指令驗證（`Program::read`）
`.rgrn` 位元組碼內嵌小型 ABI 指紋，載入時執行兩道硬性安全檢查：
1. **第一道（標頭指紋比對）**：檢查數值寬度（Arctypon 強制鎖定 `only_i64` 與 `no_float`，若混入 `i32` 或 `f32`/`f64` 則直接拒絕載入）及語言能力旗標（Capabilities，如是否使用陣列、物件映射、閉包等）。
2. **第二道（逐指令驗證器）**：解碼後逐條掃描所有位元組碼指令，確認每條指令所需的能力皆未超出主機 `Engine` 支援的範圍，否則在執行前即刻拒絕。

### 3. 執行路徑與回呼隔離（`Vm::eval_with_scope` vs `Vm::eval_with_callbacks`）
* **標準 Sans-IO 執行路徑（預設）**：Arctypon 的策略膠囊與驅動膠囊採用純 `Vm::eval_with_scope`，透過注入的 `ctx` 物件呼叫平直的 Rust 原語（`ctx.tick()`、`ctx.emit()`、`ctx.checkpoint()`），零閉包跨界開銷、執行最快且最可預測。
* **回呼包裝路徑（僅限必要時）**：僅當腳本需要建立閉包或函數指標並傳遞給原生 Rust 回呼（例如 `values.map(|x| x * 2)`）時，才需要 `Vm::eval_with_callbacks`（或 `eval_with_lazy_callbacks`）註冊原生包裝器。Ring 0 膠囊應避免將閉包傳入原生函數，維持標準 `eval_with_scope` 路徑。
* **剝離診斷與 Sidecar**：生產環境可使用 `Program::write_stripped()` 剝離除錯行號以縮小 `.rgrn` 體積，並將 `Sidecar` 保留在 Host 端；若在 Ring 0 發生 `Vm::fault_trace()`，可將指令偏移傳回 Host 透過 `Sidecar::resolve()` 還原原始碼位置。

---

## 二、 Rhai 語言與 JavaScript 關鍵差異（AI 撰寫／審查 `.rhai` 必讀）

在編寫 `assets/arctypon/policy/*.rhai` 或 `xtask/*.rhai` 時，嚴禁套用 JavaScript 直覺，必須遵守以下規範：

| 常見誤區（JS 習慣） | Rhai 實際規範（Arctypon 準則） |
|---|---|
| `{ a: 1 }` 物件字面量 | 必須寫為 `#{ a: 1 }`（Object Map）；無 key 時讀取回傳 `()` |
| `if (x)` 真值隱式轉型 | `if c { ... }` 大括號必填、無小括號，且條件 `c` **必須為嚴格 `bool`** |
| `===` 嚴格相等與型別強制轉換 | 僅支援 `==`，無隱式轉型；Arctypon 禁用浮點數，所有數值皆為 `i64` |
| 物件／陣列為參考傳遞（Reference） | **Rhai 沒有任何參考型別**：賦值與函數傳參一律 Clone（詳見第三節） |
| `fn f() {}` 可讀取外層區域變數 | `fn` 僅能定義於全域層級且**無法捕獲外層變數**；需捕獲共用變數請用閉包 `\|x\| ...` |
| `x = a ? b : c` 三元運算子 | 必須寫為 `x = if a { b } else { c }` |
| `'a'` 為單字元字串 | `'a'` 是 `char` 型別；字串必須使用雙引號 `"..."` 或反引號插值 `` `...${x}...` `` |
| 必須寫 `return` 才會回傳值 | 任何區塊（含函數、`if`、`switch`、迴圈 `break val`）的最後一條陳述式即為區塊回傳值 |

---

## 三、 值語意（Value Semantics）與原地修改準則

1. **無參考型別（No References）**：
   * 腳本無法持有、傳遞或回傳指向某個值的參考。
   * `let b = a;` 或呼叫 `fn f(x)` 皆會複製（Clone）一份獨立資料，修改 `b` 或 `x` 絕對不會影響原始的 `a`。
2. **合法的原地修改（In-Place Mutation）方式**：
   * **透過根變數路徑修改**：僅限內建的 Array、Object Map 與 BLOB，例如 `arr[0] = 7;` 或 `state.energy += 10;`。
   * **透過 `this` 接收者方法修改**：定義 `fn update_energy(delta) { this.energy += delta; }` 並以 `state.update_energy(10)` 呼叫。
   * **間接參照模式**：若需在集合中指向特定元素，應傳遞整數索引（Index）、鍵值（Key）或 `ActorId` / `CellId`，並在實際需要修改的變數根路徑上進行查詢與賦值。
3. **偏好內建基礎型別與扁平結構**：
   * 腳本內部狀態優先使用 `i64`、Array、Map 與 BLOB，僅在跨越 Sans-IO 邊界（呼叫 `ctx.*` 原語）時與 Rust 型別交換資料。
   * 函數呼叫與模組查找在 Rhai 中不會自動內聯（Inlined），效能敏感的策略膠囊應避免過深的模組階層與無意義的薄包裝函數，將簡單邏輯直接內聯撰寫。

---

## 四、 安全性與資源配額護欄（`ArctyponVm` 強制設定）

Rhai Grain 的能力指紋僅負責「指令集相容性」，**不能替代執行期資源配額**。全工作區嚴禁啟用 `unchecked` feature（啟用 `unchecked` 會繞過所有邊界、配額與進度檢查），且所有在 Ring 0 運行的 `ArctyponVm` 必須維持以下硬性護欄：

### 1. 不可變沙盒與單向控制層模式
* `Engine` 在註冊完 `ScriptContext` 原語後即轉為**不可變實例（Immutable `Engine`）**，腳本無法讀取或突變自身 `Scope` 以外的任何主機資料。
* 所有外部狀態變更一律採用 **Control Layer / Sans-IO Intent Queue** 模式（`Rc<RefCell<Vec<AbiIntent>>>`），腳本僅能排入意圖，由 Ring 0 在驗證能力後仲裁執行。

### 2. `max_operations` 在 Grain VM 中的語意差異（極重要）
* 在傳統 AST 直譯器中，每個表達式節點都會遞增操作計數；但在 **Rhai Grain VM 中，為保持位元組碼高速精簡，Operation 計數器（`Ticks`）僅在迴圈（`while`、`for`、`loop`）入口或向後跳轉（Backward Jump）時遞增**。
* 因此 `max_operations`（預設 `10_000`）專責防禦單步死循環燃料耗盡，真實的多 tick 生命週期與超時熔斷由 `arctypulse` 心跳租約與 `arctyplance` 聯動撤銷負責。
* 外部強制中斷可透過 `Engine::on_progress(|ops| -> Option<Dynamic>)` 回傳 `Some(token)` 立即終止腳本（產生 `EvalAltResult::ErrorTerminated`）。

### 3. 堆疊深度與表達式巢狀公式（防棧溢位）
* 即使單層函數呼叫深度未超限，若在深層表達式鏈中進行遞迴呼叫，仍可能耗盡核心堆疊。配置配額時必須確保以下層級總和不超過核心堆疊上限：
  $$\text{Total Stack Depth} \le C \times (5 + F) + S$$
  * $C$：`max_call_levels`（Arctypon 設定為 `16`）
  * $F$：函數體內 `max_expr_depth`（Arctypon 設定為 `16`）
  * $S$：全域層級 `max_expr_depth`（Arctypon 設定為 `16`）

### 4. 記憶體膨脹與模組／函數防禦（`0` 值語意陷阱）
設定 `Engine` 配額時，務必區分以下兩類截然不同的 `0` 值語意：
* **`0` 代表無限制（必須設為正整數上限，嚴禁設為 `0`）**：
  * **字串長度上限（`max_string_size = 4096`）**：需注意字串串連（`s1 + s2`）在檢查前可能產生接近兩倍上限的暫時字串，設定上限應保留安全餘量。
  * **容器遞迴彙總上限（`max_array_size = 256`、`max_map_size`）**：Rhai 會遞迴彙總嵌套物件地圖（Object Map）、陣列與 BLOB 內包含的所有子項目總數，防止指數級自我嵌套（如 `small_array.push(small_array)` 或 `map.y = map`）耗盡記憶體。
  * **操作步數上限（`max_operations = 10_000`）**：防禦單步死循環。
* **`0` 代表完全禁止（Zero Allowed，可用於硬性封鎖功能）**：
  * **模組載入上限（`set_max_modules(0)`）**：設為 `0` 會完全禁止腳本執行 `import` 載入任何模組，同時從根源杜絕模組循環匯入（Import-Loops）攻擊。Ring 0 `ArctyponVm` 應一律設為 `0`。
  * **函數定義上限（`set_max_functions`）**：設為 `0` 會完全禁止腳本定義任何 `fn`（純表達式／平直指令膠囊可設為 `0` 或受限小值）。
  * **變數定義上限（`set_max_variables`）**：設為 `0` 會完全禁止定義變數；每個函數呼叫擁有獨立 `Scope`（參數計入變數額度），重複賦值給既有變數名（`let x = 1; let x = 2;`）會重用槽位、不重複計數。
* **零恐慌保證（Don't Panic）**：任何腳本越界、除以零、燃料耗盡或能力缺失皆會轉化為確定性的 `RuntimeError::ScriptTrap` / `Unauthorized`，由 `PulseLanceCoordinator::step_capsule_with_guard` 捕捉並觸發 `arctyplance` 隔離，絕不引發 Ring 0 Panic。

---

## 五、 確定性靜態雜湊（Static Hashing & 位元級復現）

為確保離線編譯出的 `.rgrn` 位元組碼在雙次構建（Reproducible Build）與跨環執行時產生 100% 位元級一致的雜湊與指令序列，必須鎖定 Rhai 底層 `ahash` 雜湊種子：

1. **為何需要靜態種子**：
   * 由於 Cargo feature 具有累加性（Additive），工作區中任何依賴 `hashbrown` 或 `ahash` 的套件都可能開啟 `runtime-rng`，導致每次執行時 `ahash` 隨機生成不同種子，進而影響函數簽章雜湊與序列化位元組流。
2. **執行期與編譯期鎖定方式**：
   * **執行期單次鎖定**（優先）：在建立任何 `Engine` 或執行任何 Rhai 操作**之前**，全域呼叫一次：
     ```rust
     let _ = rhai::config::hashing::set_ahash_seed(Some([
         0x4152_4354_5950_4f4e,
         0x5632_5f47_5241_494e,
         0x5345_4544_5f30_3031,
         0x4445_5445_524d_494e,
     ]));
     ```
     *(注意：`set_ahash_seed` 全行程僅可呼叫一次，重複呼叫會回傳 `Err`。)*
   * **編譯期環境變數鎖定**：亦可透過 `RHAI_AHASH_SEED="[...]"` 環境變數在編譯期固定種子（不得全為 `0`）。
3. **安全邊界配合**：
   * 固定種子會放大外部不可信鍵值進行 Hash-DoS 碰撞的攻擊面，因此必須同時搭配 `set_max_map_size` 與 `set_max_variables` 嚴格上限，並禁止未受控的外部字串動態建立物件地圖鍵值。

---

## 六、 套件精簡、懶加載（Lazy-Loading）與 Rust 端呼叫準則

### 1. 最小化引擎與懶加載（降低 10–20x 記憶體佔用）
* **禁止直接呼叫 `Engine::new()`**：`Engine::new()` 會急切（Eagerly）註冊完整 `StandardPackage`，在受限環境中產生不必要的記憶體與啟動開銷。
* **Arctypon 標準建構模式**：一律使用 `Engine::new_raw()` 搭配精簡套件（如 `CorePackage`）或自訂 `def_package!`；若需註冊大量工具函數，應使用 `#[export_module(manifest)]` 與 `Package::new_lazy()`（同時相容於 Rhai Grain VM），將函數解析延遲至首次呼叫時，可節省約 16 倍堆積記憶體並提升 8 倍建置速度。
* **多實例共用套件**：自訂套件（`Package`）本身是可共用的，只需建立一次即可註冊至多個 `raw Engine` 實例。

### 2. 插件函數屬性紅線（`pure`、`volatile`、`return_raw`）
* **`#[rhai_fn(pure)]`**：凡接受 `&mut T` 作為第一個參數但實際為唯讀查詢的函數／Getter，必須標記 `pure`，否則傳入常數（`const`）時會觸發執行期錯誤。
* **`#[rhai_fn(volatile)]`**：凡依賴外部環境或每次呼叫結果可能不同的原語（如 `ctx.tick()`），必須標記 `volatile`，防止在 `OptimizationLevel::Full` 編譯期被誤判為純函數而提前常數摺疊。
* **`#[rhai_fn(return_raw)]`**：凡回傳 `Result<T, Box<EvalAltResult>>` 的可失敗原語，必須標記 `return_raw` 以將錯誤安全轉化為 `RuntimeError::ScriptTrap`。

### 3. 從 Rust 呼叫腳本函數（`CallFnOptions`）
* **單參數元組語法**：呼叫單參數 Rhai 函數時，Rust 端參數必須寫為單元素元組 `(arg,)`（不可省略逗號）。
* **作用域倒帶（Scope Rewind）**：使用 `Engine::call_fn_with_options` 時保持 `rewind_scope(true)`（預設），確保每次呼叫結束後自動清除函數內新增的區域變數，防止 `Scope` 隨呼叫次數無限膨脹。
