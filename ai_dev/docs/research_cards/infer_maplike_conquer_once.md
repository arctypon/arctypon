# Research Card：infer + maplike + conquer-once（magic-number / collection-traits / no_std-OnceCell）

- 日期：2026-11-22
- 狀態：research（批量收錄；4 個候選，1 個不存在 crates.io）
- 來源：crates.io API + GitHub API（3 個 crate）；`macro-template` 不存在於 crates.io
- 標籤：magic-number, filetype, collection-traits, once-cell, lazy-init, no-std
- 授權註記：infer ⚠️（MIT only）；maplike ✓（MIT OR Apache-2.0）；conquer-once ✓（crates.io: MIT/Apache-2.0，GitHub: "Other"）
- 關聯卡：inventory_mime_redb（mime_guess 是 infer 的姊妹庫，副檔名 vs magic bytes）、
  rule_card_determinism、ostd_soundness

## 0. 總覽矩陣

| Crate | 定位 | 下載量 | Stars | no_std | 確定性 | 採用建議 |
|---|---|---|---|---|---|---|
| **macro-template** | ❌ **不存在 crates.io** | - | - | - | - | ❌ 請確認 crate 名稱 |
| **infer** | Magic number → file type | **150.9M** | 416 | ✅ | ✅ | ✅ core 環候選（內容類型驗證） |
| **maplike** | Collection trait 抽象 | 1,744 | - | ✅ | ✅ | ⚠️ 僅觀望（太新、太小） |
| **conquer-once** | no_std OnceCell / Lazy | 3.0M | 35 | ✅ | ✅ | ⚠️ 被 `once_cell` / `std::sync::LazyLock` 取代 |

## 1. macro-template（❌ 不存在）

### 1.1 調查結果
- **crates.io 回應**：`{"errors":[{"detail":"crate `macro-template` does not exist"}]}`
- **替代猜測**：`template-macro` 也不存在
- **可能正確的 crate 名稱**：
  - `macro_rules_attribute`（dtolnay，宏作為屬性）
  - `macrotest`（proc macro 測試框架）
  - `template_macro`（不確定，需重新確認）
  - `proc-macro-template`（不確定）

### 1.2 建議動作
- **請用戶重新確認 crate 名稱**
- 或提供 GitHub URL 以便直接抓取
- **暫不收錄**

## 2. infer（bojand）——magic number 檔案類型推測

### 2.1 關鍵技術事實
- **版本**：0.22.0（2026-07-15）；38 個歷史版本
- **下載量**：**150,876,360**（1.5 億！Rust 生態標準 magic-number 庫）
- **Stars**：416（bojand，54 forks）
- **MSRV**：1.74
- **授權**：**MIT only**（⚠️ 無 Apache-2.0 dual）
- **Created**：2019-02-23（7 年歷史，穩定）
- **Topics**：filetype, magic-number, mime
- **LOC**：~2,100 lines Rust

### 2.2 核心特性
- **Magic number signature matching**：透過檔案頭 bytes 推測檔案類型
- **支援 200+ 檔案類型**：PDF / PNG / JPEG / ZIP / WASM / EXE / MP4 等
- **`no_std` compatible**：`std` feature 可選（cfb 支援）
- **Zero dependencies**：幾乎無外部依賴
- **`cfb` feature**：Compound File Binary 格式（.doc/.xls/.ppt）支援

```rust
use infer::get_from_path;

let kind = get_from_path("data.pdf")?.unwrap();
assert_eq!(kind.mime_type(), "application/pdf");
assert_eq!(kind.extension(), "pdf");

// 從 bytes slice 推測
let kind = infer::get(&[0xFF, 0xD8, 0xFF]).unwrap();
assert_eq!(kind.mime_type(), "image/jpeg");

// WASM 識別
let kind = infer::get(&[0x00, 0x61, 0x73, 0x6D]).unwrap();
assert_eq!(kind.mime_type(), "application/wasm");

2.3 與 mime_guess 的差異（姊妹庫）
維度
infer
mime_guess
輸入
bytes / 檔案內容
檔案副檔名
準確度
高（magic bytes 真實內容）
低（僅憑副檔名）
用途
檔案上傳驗證、內容識別
HTTP 響應 Content-Type
下載量
150M
358M
授權
MIT only
MIT only
no_std
✅
⚠️（需 from_ext）
2.4 紅線交叉檢查
紅線
infer
確定性
✅ 完全確定：靜態 magic number 表，編譯期內嵌
no_std
✅ 預設 no_std，std feature 可選
穷尽解构
✅ 穷尽支援的 200+ 檔案類型
擴展安全
✅ 無動態載入、無網路、無 I/O（僅 byte slice 匹配）
授權
⚠️ MIT only（與 arctypon MIT/Apache-2.0 相容）
2.5 對 arctypon 的提煉
用例 1：Package 內容驗證
use infer::get;

fn validate_actor_module(bytes: &[u8]) -> Result<()> {
    let kind = get(bytes).ok_or(Error::UnknownFileType)?;
    if kind.mime_type() != "application/wasm" {
        return Err(Error::NotWasmModule);
    }
    Ok(())
}

用例 2：Actor archive region 檔案識別
fn identify_region_file(bytes: &[u8]) -> RegionFileType {
    match get(bytes).map(|k| k.mime_type()).as_deref() {
        Some("application/wasm") => RegionFileType::WasmModule,
        Some("application/json") => RegionFileType::Manifest,
        Some("application/zip") => RegionFileType::Archive,
        _ => RegionFileType::Unknown,
    }
}

2.6 採用政策
✅ core 環候選：完全確定 + no_std + 無 I/O
✅ host 環可用：檔案上傳 / 內容識別
注意：MIT-only 授權不影響 arctypon MIT/Apache-2.0 專案
3. maplike（topola）——collection trait 抽象
3.1 關鍵技術事實
版本：0.7.1（2026-01-20）；18 個歷史版本
下載量：1,744（極小）
Stars：-（Codeberg 無 star 數據）
授權：MIT OR Apache-2.0 ✓
Created：2025-12-19（未滿 1 年）
Repository：codeberg.org/topola/maplike
LOC：~370 lines Rust
Keywords：collection, container, no_std, undo, redo
Categories：no-std, data-structures, rust-patterns
3.2 核心特性
Collection traits：統一介面抽象 HashMap / BTreeMap / StableVec / thunderdome::Arena / rstar::RTree
std feature：可選（預設啟用）
Decorator pattern：為現有 collection 加 RTree 索引
Undo/redo support：設計上支援操作歷史

use maplike::MapLike;

fn process<M: MapLike<Key = String, Value = u32>>(map: &mut M) {
    map.insert("counter".to_string(), 42);
}

// 可接受 HashMap, BTreeMap, Arena 等

3.3 紅線交叉檢查
紅線
maplike
確定性
✅ trait 抽象本身確定
no_std
✅ 支援
穷尽解构
⚠️ 小眾 trait 抽象，社群採用度不明
授權
✓ MIT OR Apache-2.0
成熟度
⚠️ 未滿 1 年，1.7k 下載，風險高

3.4 採用政策
⚠️ 僅觀望：太新、太小、社群未驗證
❌ 不直接依賴：風險過高
替代方案：自訂 collection trait（若需要）
4. conquer-once（oliver-giersch）——no_std OnceCell / Lazy
4.1 關鍵技術事實
版本：0.4.0（2023-04-08）；9 個歷史版本
下載量：2,999,450（300 萬，過去廣泛使用）
Stars：35（oliver-giersch，0 forks）
授權：crates.io: MIT/Apache-2.0；GitHub: "Other" ⚠️
Created：2019-08-19（7 年歷史）
Last push：2025-03-29（近期）
Categories：no-std, memory-management, concurrency
4.2 核心特性
OnceCell<T>：no_std 版本的一次性初始化 cell
Lazy<T, F>：no_std 版本的 lazy 初始化
std feature：可選（預設啟用）
Multi-threaded & single-threaded 變體

use conquer_once::spin::OnceCell;  // no_std 使用 spin lock

static CONFIG: OnceCell<Config> = OnceCell::uninit();

fn init_config() {
    CONFIG.init_once(|| Config::load());
}

fn get_config() -> &'static Config {
    CONFIG.get().expect("config not initialized")
}

4.3 歷史演進與替代方案
時期
選擇
2019-2022
conquer-once（主流 no_std OnceCell）
2022-2023
once_cell（crates.io 下載 4.5 億，主流）
2024+
std::cell::OnceCell（Rust 1.80+）/ std::sync::LazyLock（Rust 1.80+）
4.4 紅線交叉檢查
紅線
conquer-once
確定性
✅ 完全確定：一次性初始化，確定性結果
no_std
✅ spin lock variant 完全 no_std
穷尽解构
✅ 強型別 OnceCell<T>
授權
⚠️ crates.io vs GitHub 授權標示不一致
現代性
⚠️ 已被 std 原生取代
4.5 採用政策
⚠️ host 環可用（若 MSRV < 1.80）
❌ 不推薦新專案：Rust 1.80+ 應使用 std::cell::OnceCell 或 std::sync::LazyLock
✅ core 環：若需 no_std OnceCell，改用 once_cell::race::OnceBool 或自訂 spin-based cell
替代方案：
std::cell::OnceCell（Rust 1.80+）
std::sync::OnceLock（Rust 1.70+）
std::sync::LazyLock（Rust 1.80+）
once_cell::unsync::OnceCell / sync::OnceCell
5. 採用策略總結
5.1 三環選型矩陣
環
infer
maplike
conquer-once
core（kernel）
✅（內容驗證）
❌
❌（改用 once_cell 或自訂）
host sim
✅
❌
⚠️（若 MSRV < 1.80）
host prod
✅
❌
⚠️（若 MSRV < 1.80）
WASM guest
✅
❌
❌
5.2 優先級排序
Tier 1（強烈推薦）：
infer：core 環內容類型驗證（package / WASM module / region 檔案）
Tier 2（過時/不推薦）：
2. conquer-once：僅 MSRV < 1.80 時考慮，否則用 std 原生
Tier 3（觀望）：
3. maplike：太新太小，僅觀察
Tier 4（需重新確認）：
4. macro-template：不存在 crates.io，請用戶確認
5.3 與其他卡的協同
inventory_mime_redb：infer 與 mime_guess 互補（magic bytes vs extension）
ostd_soundness：infer 零依賴 + no_std，TCB 極小
binrw：infer 識別檔案類型 → binrw 解析內容（串接使用）
rule_card_determinism：infer 完全確定，適合 core 環
6. 候選 target_cards
infer_content_validation：infer 用於 package / WASM module 內容類型驗證
once_cell_migration_guide：conquer-once → once_cell / std 原生遷移指南
macro_template_verification：用戶重新確認 macro-template crate 名稱
7. 開放問題
macro-template 的真實名稱是什麼？需要用戶重新確認。
maplike 的長期維護計畫（topola 組織的目標？）
conquer-once 的 GitHub "Other" 授權標示是否需要澄清？
infer 的 magic number 表是否覆蓋所有 arctypon 相關檔案類型（.arct / .wasm / .json / .toml）？
8. 參考
crates.io API（3 個 crate + macro-template 錯誤，2026-11-22 核實）
GitHub API（infer 416★、conquer-once 35★）
Codeberg API（maplike 無法抓取，需手動確認）
關聯卡：inventory_mime_redb（mime_guess 姊妹庫）／rule_card_determinism／ostd_soundness
原專案：bojand/infer、oliver-giersch/conquer-once、topola/maplike