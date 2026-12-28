# Research Card：inventory + mime_guess + redb（typed 插件 / MIME / 嵌入式 KV）

- 日期：2026-11-21
- 狀態：research（批量收錄；分 3 類：typed-plugin-registry / mime-detection / embedded-kv-store）
- 來源：crates.io API（3 個 crate）+ GitHub API（3 個 repo）
- 標籤：plugin-registry, mime-type, embedded-db, dtolnay, kv-store, lmdb
- 授權註記：inventory ✓（MIT/Apache-2.0）；mime_guess ⚠️（MIT only）；redb ✓（MIT/Apache-2.0）
- 關聯卡：linkme_firmware_controller（linker-section 姊妹卡）、rule_card_determinism、
  ostd_soundness、actor_archive_typed_path

## 0. 總覽矩陣

| Crate | 定位 | 下載量 | Stars | no_std | 確定性 | 採用建議 |
|---|---|---|---|---|---|---|
| **inventory** | Typed distributed plugin registration | 26.0M | 1,378 | ✅ | ✅ | ✅ core 環（與 linkme 互補） |
| **mime_guess** | 檔案副檔名 → MIME type | **358M** | 223 | ❌ | ✅ | ⚠️ 僅 host 環（HTTP 響應） |
| **redb** | Pure-Rust embedded KV database（LMDB 級） | 16.9M | **4,956** | ❌ | ⚠️ | ⚠️ 僅 host sim/prod（actor state 持久化） |

## 1. inventory（dtolnay）——typed 插件註冊

### 1.1 關鍵技術事實
- **版本**：0.3.2（2024-10-11）；19 個歷史版本
- **下載量**：26,033,872（2600 萬，Rust 生態基礎設施）
- **Stars**：1,378（dtolnay 個人維護，63 forks）
- **MSRV**：1.62
- **授權**：MIT OR Apache-2.0 ✓
- **分類**：no-std, no-std::no-alloc, procedural-macro-helpers
- **Created**：2018-12-24（8 年歷史）

### 1.2 核心概念：Typed Plugin Registration

**與 linkme 的關係**（姊妹庫，同作者）：
| Crate | 抽象層 | 元素類型 |
|---|---|---|
| **linkme** | Raw distributed slice `[T]` | 任意類型 |
| **inventory** | Typed plugin trait | 實作特定 trait 的 struct |

**設計哲學**：
> "Typed distributed plugin registration" — 讓 plugin 透過 trait 註冊，編譯期驗證 plugin 介面一致性。

### 1.3 API 表面

```rust
use inventory::submit;

// 1. 定義 plugin trait
pub trait Plugin {
    fn name(&self) -> &'static str;
    fn run(&self) -> Result<(), Error>;
}

// 2. 宣告 plugin 集合
inventory::collect!(dyn Plugin);

// 3. 在各個 crate 註冊 plugin（跨 crate 自動收集）
pub struct PricingPlugin;
impl Plugin for PricingPlugin {
    fn name(&self) -> &'static str { "pricing" }
    fn run(&self) -> Result<(), Error> { /* ... */ }
}

submit! {
    &PricingPlugin as &dyn Plugin
}

// 4. 在 main 迭代所有 plugin
fn main() {
    for plugin in inventory::iter::<&dyn Plugin> {
        println!("Running plugin: {}", plugin.name());
        plugin.run()?;
    }
}1.4 與 linkme 的差異
維度
linkme
inventory
抽象
[T] slice
collect! trait object
類型安全
編譯期 slice element type 匹配
編譯期 trait 實作驗證
使用場景
函數 pointer / raw data
struct / trait object
運行期開銷
零（slice 即連續記憶體）
極低（static iter）
典型用例
benchmark 函數表
actor factory 表

1.5 對 arctypon 的提煉

// arctypon-core/src/plugin.rs
use inventory::submit;

pub trait ActorFactory {
    fn actor_type(&self) -> &'static str;
    fn create(&self, config: ActorConfig) -> Box<dyn Actor>;
}

inventory::collect!(dyn ActorFactory);

// arctypon-actors/pricing/src/lib.rs
use arctypon_core::plugin::ActorFactory;

struct PricingFactory;
impl ActorFactory for PricingFactory {
    fn actor_type(&self) -> &'static str { "pricing" }
    fn create(&self, config: ActorConfig) -> Box<dyn Actor> {
        Box::new(PricingActor::new(config))
    }
}

submit! { &PricingFactory as &dyn ActorFactory }

紅線檢查：
✅ 完全確定：靜態註冊，鏈接期完成，零運行期開銷
✅ no_std + no_alloc：core 環可用
✅ 跨 crate 插件系統：無需 central registry
1.6 採用政策
✅ core 環首選：與 linkme 互補（linkme 做 raw slice，inventory 做 typed trait object）
✅ host sim/prod 環可用：全環通用
2. mime_guess（abonander）——MIME 類型推測
2.1 關鍵技術事實
版本：2.0.5（2024-06-29）；33 個歷史版本
下載量：358,112,556（3.5 億！Rust 生態最廣泛 MIME 庫）
Stars：223（abonander 個人維護，73 forks）
授權：MIT only（⚠️ 無 Apache-2.0 dual）
Created：2015-07-04（11 年歷史，穩定）
Last push：2025-09（維護模式）
LOC：~2,000 lines Rust（極小）
2.2 核心特性
檔案副檔名 → MIME type 映射：靜態表（編譯期內嵌）
Zero runtime dependencies：幾乎無依賴
rev-mappings feature：反向查詢（MIME → 副檔名）
mime::Mime type：標準 MIME 型別（mime crate）

use mime_guess::from_path;

let mime = from_path("config.toml").first_or_octet_stream();
assert_eq!(mime, mime::APPLICATION_TOML);

// 從副檔名查詢
let mime = mime_guess::from_ext("json").first_or_octet_stream();
assert_eq!(mime, mime::APPLICATION_JSON);

2.3 紅線交叉檢查
紅線
mime_guess
確定性
✅ 完全確定：靜態副檔名→MIME 映射表（編譯期內嵌）
no_std
⚠️ 部分：需要 std::path::Path（可用 from_ext 繞過）
穷尽解构
✅ 靜態表穷尽所有標準副檔名
擴展安全
✅ 無動態載入、無網路、無 I/O
授權
⚠️ MIT only（與 arctypon MIT/Apache-2.0 相容，但無 dual）

2.4 採用政策
⚠️ host sim/prod 環可用：HTTP server 響應頭、檔案類型判斷
⚠️ core 環謹慎：from_path 需要 std，但 from_ext 可用（若 MIME 查詢是冷路徑）
替代方案：若確定性極度敏感，可自訂靜態副檔名表（幾十行代碼）
3. redb（cberner）——純 Rust 嵌入式 KV 資料庫
3.1 關鍵技術事實
版本：5.0.0（2026-11-18，極活躍）；81 個歷史版本
下載量：16,866,416（1680 萬）
Stars：4,956（cberner，262 forks）
MSRV：1.90（極新，需 stable Rust 1.90+）
授權：MIT OR Apache-2.0 ✓
Created：2018-09-23（8 年歷史）
LOC：34,279 lines（大型專案）
Homepage：www.redb.org
3.2 核心特性
Pure Rust embedded KV database：無 C 依賴（對比 LMDB/RocksDB）
ACID transactions：完整事務支援
mmap-based storage：記憶體映射檔案
Multi-table support：多表隔離
Zero-copy reads：直接讀取 mmap 區
Serializable transactions：最高隔離等級
Single-writer / multi-reader：併發模型

use redb::{Database, TableDefinition};

const TABLE: TableDefinition<&str, u64> = TableDefinition::new("actor_state");

let db = Database::create("state.redb")?;
let write_txn = db.begin_write()?;
{
    let mut table = write_txn.open_table(TABLE)?;
    table.insert("actor_0", &42)?;
}
write_txn.commit()?;

let read_txn = db.begin_read()?;
let table = read_txn.open_table(TABLE)?;
let value = table.get("actor_0")?.unwrap().value();
assert_eq!(value, 42);

3.3 與同類對比
資料庫
語言
依賴
用途
redb
Pure Rust
無 C 依賴
嵌入式 KV，LMDB 替代
sled
Pure Rust
無
嵌入式 KV，已停止維護
lmdb-rkv
C + Rust
liblmdb
LMDB binding
rocksdb
C++ + Rust
librocksdb
RocksDB binding
sqlite
C + Rust
libsqlite3
SQL database

3.4 紅線交叉檢查
紅線
redb
確定性
⚠️ 部分違反：mmap + file I/O + 事務日誌 = 非確定性來源；但查詢本身確定（same key → same value）
no_std
❌ 違反：需要 std + file I/O
穷尽解构
✅ 強型別 TableDefinition<K, V>
擴展安全
✅ ACID transactions 保證狀態一致性
授權
✓ MIT OR Apache-2.0

3.5 對 arctypon 的提煉
用例：Actor state 持久化
use redb::{Database, TableDefinition};

const ACTOR_STATE: TableDefinition<u64, &[u8]> = TableDefinition::new("actor_state");

pub struct StateStore {
    db: Database,
}

impl StateStore {
    pub fn load_actor_state(&self, actor_id: u64) -> Result<Vec<u8>> {
        let txn = self.db.begin_read()?;
        let table = txn.open_table(ACTOR_STATE)?;
        Ok(table.get(&actor_id)?.map(|v| v.value().to_vec()).unwrap_or_default())
    }
    
    pub fn save_actor_state(&self, actor_id: u64, state: &[u8]) -> Result<()> {
        let txn = self.db.begin_write()?;
        {
            let mut table = txn.open_table(ACTOR_STATE)?;
            table.insert(&actor_id, state)?;
        }
        txn.commit()?;
        Ok(())
    }
}

確定性策略：
❌ 不參與 state_hash：file I/O 路徑、mmap 位址、事務日誌位址都非確定
✅ 僅用於 host 環持久化：actor state 跨重啟保留，不影響重放
✅ 與 canonical bytes 分離：core 環用 in-memory BTreeMap，host 環用 redb
3.6 採用政策
⚠️ host sim/prod 環可用：actor state 持久化、manifest cache
❌ core 環禁用：file I/O 違反確定性紅線
替代方案：core 環用 std::collections::BTreeMap（in-memory）

4. 採用策略總結
4.1 三環選型矩陣
環
inventory
mime_guess
redb
core（kernel）
✅
⚠️（from_ext only）
❌
host sim
✅
✅
✅
host prod
✅
✅
✅
WASM guest
❌
❌
❌

4.2 優先級排序
Tier 1（必備）：
inventory：core 環 typed plugin registry（與 linkme 互補，actor factory 註冊）
Tier 2（強烈推薦）：
2. redb：host 環 actor state 持久化（替代 sled/lmdb-rkv）
Tier 3（可選）：
3. mime_guess：host 環 HTTP server MIME 類型（標準用途）
4.3 與其他卡的協同
linkme_firmware_controller：inventory 與 linkme 同屬 dtolnay 的 linker-section 姊妹庫，可聯合使用（linkme 做 raw slice，inventory 做 typed trait object）
actor_archive_typed_path：redb 可用於 region 檔案的 metadata 索引
rule_card_determinism：inventory 完全確定（core 環可用）；redb/mime_guess 不參與 state_hash
ostd_soundness：inventory 零依賴（TCB 極小）；redb 純 Rust（無 C 依賴，TCB 較小）
5. 候選 target_cards
inventory_actor_factory_registry：inventory 實現 typed actor factory 註冊表
redb_actor_state_persistence：redb 用於 host 環 actor state 持久化
mime_guess_http_integration：mime_guess 在 HTTP server 的整合
dtolnay_linker_section_pattern：dtolnay 的 linker-section 姊妹庫設計模式分析
6. 開放問題
inventory 的 submit! macro 是否影響編譯時間（大型 plugin 集合）？
redb 的 mmap + file I/O 在不同平台的確定性差異（Linux vs macOS vs Windows）？
redb 的事務日誌是否可以禁用（減少 I/O 開銷，但犧牲 crash recovery）？
mime_guess 的維護狀態（last push 2025-09，是否將停止維護？）
mime_guess 的 MIT-only 授權是否影響 arctypon 的 MIT/Apache-2.0 dual 策略？
inventory vs linkme 的選擇準則（何時用哪個？）
7. 參考
crates.io API（3 個 crate，2026-11-21 核實）
GitHub API（3 個 repo，2026-11-21 核實）
關聯卡：linkme_firmware_controller／rule_card_determinism／ostd_soundness／
actor_archive_typed_path
原專案：dtolnay 生態（inventory + linkme + serde/syn/anyhow）；abonander 生態（mime_guess + sqlx）；cberner（redb）
