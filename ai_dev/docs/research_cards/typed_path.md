# Research Card：typed-path（型別化路徑庫）

- 日期：2026-11-20
- 狀態：research（尚未蒸餾為 target_card）
- 來源：
  - https://crates.io/crates/typed-path
  - https://docs.rs/typed-path/latest/typed_path/（0.13.0）
  - https://lib.rs/crates/typed-path
  - 仓库：github.com/chipsenkbeil/typed-path（作者 chipsenkbeil）
- 標籤：path, no_std, encoding, determinism, capability-boundary, manifest
- 授權註記：MIT OR Apache-2.0（寬鬆雙授權，與本專案開源發布相容；
  若引入依賴或 vendoring，須保留其 LICENSE 聲明）。
- 關聯卡：`research_cards/minecraft_namespaced_id.md`（命名政策層 ↔ 本卡機制層）

## 1. TL;DR
typed-path 把「路徑方言」（Unix / Windows）從**編譯平台**提升為**型別參數**：
`Path<UnixEncoding>` 在任何平台上解析結果逐位元相同，修正 `std::path::Path`
「同一字串在 Windows / Unix 解析不同」的問題。附帶 checked join（防路徑穿越）、
純詞法 normalize、跨方言轉換。no_std+alloc、零必備依賴。
對 arctypon 的價值：**host↔kernel 決定論重放的路徑一致性** + **capability 邊界的現成錯誤分類**。

## 2. 機制事實（據官方文檔）

### 2.1 核心設計：Encoding 作為型別參數
- 通用 `Path<T>`／`PathBuf<T>`：底層 `[u8]`／`Vec<u8>`（非 OsStr）；
  `Utf8Path<T>`／`Utf8PathBuf<T>`：底層 `str`／`String`。
- `UnixEncoding`／`WindowsEncoding` 決定解析方言 → 跨平台結果一致。
- 別名：`UnixPath`、`WindowsPath`、`Utf8UnixPath`、`Utf8WindowsPath`；
  `NativePath`（隨編譯平台）＝受控地重現 std 行為。
- 運行期開關：`TypedPath`／`Utf8TypedPath` enum + `derive()` 啟發式判斷方言。
- Component 枚舉：`UnixComponent`／`WindowsComponent`／`TypedComponent`；
  Windows 前綴（`C:`、UNC `server\share`）完整建模（`WindowsPrefix`）。

### 2.2 Checked API（安全邊界，本卡重點）
- `join_checked`／`push_checked` → `Result<_, CheckedPathError>`：
  - 絕對路徑注入 → `UnexpectedRoot`
  - `..` 逃逸出基準路徑 → `PathTraversalAttack`
  - 方言非法字元（如 Unix→Windows 的 `|`）→ `InvalidFilename`
- 界內穿越允許且**保留字面**：`push_checked("abc/../def")` OK，不自動正規化。
- 失敗時原路徑不變（錯誤即拒絕，無部分寫入）。

### 2.3 正規化與轉換
- `normalize()`：純詞法解析 `.`／`..`／重複分隔符，**不需檔案存在、不查檔案系統**
  → 不處理 symlink（詞法 ≠ canonicalization，安全含義見 §5）。
- `absolutize()`：需 `std`（取 cwd）；kernel 內不可用。
- `with_unix_encoding()`／`with_windows_encoding()`（+`_checked`）：
  跨方言轉換；Windows→Unix **丟棄前綴**（`C:` 消失）——有損，須顯式決策。
- `utils::{current_dir, current_exe, temp_dir}`：僅 `std` feature。

### 2.4 工程 facts
| 項目 | 值 |
|---|---|
| 最新版 | 0.13.0（2026-10-20）；README 示例仍寫 0.12；0.x、26 個版本 |
| no_std | 0.7 起支援，但**依賴 alloc**（`default-features = false`）；非 core-only |
| 必備依賴 | 零；`serde_core ^1` 為 optional、`serde_json` 僅 dev |
| MSRV | 1.65.0（CI 全測試）→ 與本專案釘版 nightly-2026-07-21 相容 |
| 生態 | ~2,680 萬次/月下載；6,265 個 crate 使用（70 直接）|
| 授權 | MIT OR Apache-2.0 |

## 3. 紅線交叉檢查（對照 docs/rules_cards/）
| 紅線 | 檢查結果 |
|---|---|
| 確定性 | ✅ 核心解析純字串運算、跨平台一致、無 time/rand/HashMap；⚠️ `derive()` 是啟發式——Manifest 路徑**必須顯式聲明方言，禁用 derive**；⚠️ `absolutize`/`utils` 綁 std，kernel 禁用 |
| 穷尽解构 | ⚠️ `TypedPath`/`CheckedPathError` 為外部枚舉：match 須逐 variant 列出；若上游標 `#[non_exhaustive]`，通配臂必須映射到明確 Error，禁靜默忽略（待查證，見 §7） |
| 擴展安全 | ✅ checked API 正好作為 ABI 狹窄介面的路徑驗證層；❗詞法 normalize 不解 symlink，不能單獨當 capability 邊界（見 §5） |
| RAPx | 外部 crate 不進本專案 rapx 門禁範圍；驗證責任在「引入前的 explain_card 審查」|

## 4. 對 arctypon 的提煉
| typed-path 機制 | arctypon 對應 |
|---|---|
| 方言=型別參數，跨平台解析一致 | Manifest 在 host（含 Windows 開發機）建構、kernel 解析，逐位元相同 → 服務 `(seed, inputs) → state_hash` 重放紅線 |
| `UnixEncoding` 編譯期定死 | 系統路徑方言啟動時固化，Dispatcher 不動態決策（路由固化同款哲學） |
| `join_checked` 錯誤分類 | WASM 插件／Actor 傳入相對路徑 → `UnexpectedRoot`/`PathTraversalAttack` 映射為 `arctypon-abi` 明確錯誤變體 |
| 界內 `..` 保留字面 | 政策抉擇：ID 路徑建議**全面禁 `..`**（比上游更嚴），或邊界一次性 normalize 後凍結 |
| `starts_with`/`strip_prefix`/components | `acme:drv/*` 前綴式 capability 授權的現成原語（接續 Minecraft 卡開放問題） |
| `Utf8Path` 借用視圖 | 在 heapless 固定緩衝上做零拷貝 components 迭代（不用其 Vec 型 PathBuf） |
| 零必備依賴 + optional serde | 依賴面乾淨；但 Manifest canonical 字節參與 state_hash，序列化宜自持，不依賴 serde_json |

### 與 Minecraft 命名空間ID卡的接合點
1. 分層：`namespace:path` 的 **charset 政策**（`[a-z0-9._-]`+`/`、拒大寫）由我們的
   NameId 層負責；typed-path 只做**語法操作層**——它接受任意 UTF-8（含大寫、Unicode），
   不能替代 charset 驗證。
2. ⚠️ 分隔符衝突：Unix 路徑中 `:` 是合法字元 → 必須**先按首個 `:` 切出 namespace，
   再把餘段交給路徑層**，順序不可顛倒。
3. ID 路徑無根：`namespace:` 後恆為相對路徑，`UnexpectedRoot` 檢查天然契合。

## 5. 安全警告（不可照單全收）
- `normalize()` 是**詞法**：`a/../b` 在 `a` 為 symlink 時與 `b` 不同。
  若未來 VFS 有 symlink，capability 檢查必須在解析後的路徑上做，或全面禁 `..`+symlink。
- `push_checked("abc/../def")` 合法且保留字面 → 與「ID 恆為 canonical 形」的目標衝突，
  需自行加 normalize-或-拒絕 政策。
- Windows→Unix 轉換丟前綴為有損操作：kernel 側只收 Unix 方言，轉換隻允許發生在 host 工具。

## 6. 採用選項（待蒸餾決策）
- A. `arctypon-sim`／OSDK host 工具直接依賴（std 可用，收益最大、風險最低）。
- B. kernel 內仅用借用視圖 `Utf8UnixPath`（零拷貝）；需查證 no-alloc 建置可行性（官方立場是 no_std+alloc）。
- C. 不引入，借鑑設計自研 heapless `NamePath`（Encoding 型別參數 + checked 錯誤分類 + 更嚴 charset）。
- 傾向：A 先行 + C 為 kernel 層；B 視查證結果。

## 7. 開放問題
- 借用 API（`Path`/`Utf8Path`）能否 core-only（無 alloc）編譯？官方僅承諾 no_std+alloc。
- `CheckedPathError`、`TypedPath` 是否 `#[non_exhaustive]`？（決定 match 寫法與紅線合規）
- 0.x 語義化版本 churn：引入時釘 `=0.13.0`？升級走 bak_first + explain_card 重審。
- 對照組待研究：`camino`（UTF-8 包裝 std，平台相依）、`relative-path`（平台無關，no_std 支援待查證）。
- OSDK host 工具是否需支援 Windows 開發機？決定 WindowsEncoding 的價值。

## 8. 候選 target_cards
1. `namepath_layer`：NameId 的 path 段型別——heapless、charset 政策、禁 `..`/絕對路徑、
   前綴匹配原語（依賴 Minecraft 卡的 `namespaced_id_type`）。
2. `manifest_path_policy`：SystemManifest 路徑規約——顯式 UnixEncoding、禁 derive、
   啟動時正規化並凍結為靜態表、錯誤映射至 abi 變體。
3. （低優先）`typed_path_adoption_sim`：sim/host 引入評估——Cargo.toml 變更走 bak_first，
   先撰寫 `docs/explain_cards/crates/typed_path.md` 再動手。

## 9. 參考
- crates.io / docs.rs / lib.rs（見頁首）；README 引 Josh Triplett 對跨平台路徑需求的論述。
- 本專案規則卡：rule_card_determinism、rule_card_exhaustive_destructuring、rule_card_extension_safety。