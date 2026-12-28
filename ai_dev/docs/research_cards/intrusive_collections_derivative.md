# Research Card：intrusive-collections + derivative（侵入式集合 + derive macro）

- 日期：2026-11-22
- 狀態：research（批量收錄；分 2 類：intrusive-data-structures / derive-macro）
- 來源：crates.io API + GitHub API（2 個 crate）
- 標籤：intrusive-collections, linked-list, rbtree, derive-macro, zero-allocation, no-std
- 授權註記：intrusive-collections ✓（Apache-2.0/MIT）；derivative ✓（MIT/Apache-2.0）
- 關聯卡：rule_card_determinism、ostd_soundness、linkme_firmware_controller（靜態註冊表）

## 0. 總覽矩陣

| Crate | 定位 | 下載量 | Stars | no_std | 確定性 | 採用建議 |
|---|---|---|---|---|---|---|
| **intrusive-collections** | 侵入式 linked list + RB-tree | 7.8M | 566 | ✅ | ✅ | ✅ core 環候選（零分配集合） |
| **derivative** | 替代 derive 屬性 | **213M** | 466 | ✅ | ✅ | ⚠️ 被 std 吸收，僅 host 環 |

## 1. intrusive-collections（Amanieu）——侵入式集合

### 1.1 關鍵技術事實
- **版本**：0.9.0（2023-07-22）；41 個歷史版本
- **下載量**：7,857,635（780 萬）
- **Stars**：566（Amanieu，65 forks）
- **MSRV**：1.65
- **授權**：Apache-2.0 OR MIT ✓
- **Created**：2016-02-22（10 年歷史，穩定）
- **Last push**：**2026-08-04**（近期活躍）
- **LOC**：~4,200 lines Rust
- **維護者**：**Amanieu**（parking_lot/hashbrown 作者，Rust 標準庫貢獻者）
- **Categories**：data-structures, no-std
- **Keywords**：list, no_std, intrusive, rbtree

### 1.2 核心概念：Intrusive Collections

**設計哲學**：
> "Intrusive collections" — 節點本身包含 link pointers，無需額外分配 wrapper node

**對比 std collections**：
| 維度 | std::collections::LinkedList | intrusive_collections::LinkedList |
|---|---|---|
| **分配開銷** | 每個節點 heap allocation | 零額外分配（node 自身包含 link） |
| **Cache locality** | 差（分散 heap blocks） | 好（node 可 stack 或 static） |
| **刪除成本** | O(n)（需搜尋） | O(1)（直接 unlink） |
| **多集合成員** | ❌ 一個 node 僅屬一個集合 | ✅ 一個 node 可同時屬多個集合 |
| **no_std** | ⚠️ 需 alloc | ✅ 完全 no_std |

### 1.3 API 表面

```rust
use intrusive_collections::{LinkedList, LinkedListLink, intrusive_adapter};

// 1. 定義節點結構（包含 link）
struct ActorNode {
    actor_id: u64,
    link: LinkedListLink,  // 侵入式 link
    data: ActorData,
}

// 2. 定義 adapter（告訴 collection 如何存取 link）
intrusive_adapter!(ActorAdapter = Box<ActorNode>: ActorNode { link: LinkedListLink });

// 3. 使用集合
let mut list = LinkedList::new(ActorAdapter::NEW);

// 插入（零分配，如果 node 已分配）
let node = Box::new(ActorNode { actor_id: 42, link: LinkedListLink::new(), data: ... });
list.push_front(node);

// O(1) 刪除（直接從 link 取 node）
let node_ref = list.front().get().unwrap();
unsafe { list.cursor_mut_from_ptr(node_ref as *const _).remove(); }

// 遍歷
for node in list.iter() {
    println!("Actor {}", node.actor_id);
}

1.4 進階特性
RBTree：紅黑樹（O(log n) 搜尋/插入/刪除）
Cursor API：安全遊標（避免 iterator invalidation）
Multi-collection membership：一個 node 可同時屬多個集合（多個 link fields）
UnsafeAdapter：自訂 adapter（進階用法）
Const generics：支援 [T; N] 靜態陣列
1.5 紅線交叉檢查
紅線
intrusive-collections
確定性
✅ 完全確定：指標操作 + 確定性演算法（RB-tree balanced）
no_std
✅ 完全 no_std（alloc feature 可選）
穷尽解构
✅ 強型別 adapter，編譯期驗證 link field
擴展安全
⚠️ 部分 unsafe（cursor operations），但提供 safe wrappers
授權
✓ Apache-2.0 OR MIT
TCB 大小
✅ 極小（4.2k lines），Amanieu 維護（高可信度）
1.6 對 arctypon 的提煉
用例 1：Actor 註冊表（零分配）

use intrusive_collections::{LinkedList, LinkedListLink, intrusive_adapter};

struct ActorRegistryEntry {
    actor_type: &'static str,
    factory: ActorFactory,
    link: LinkedListLink,
}

intrusive_adapter!(RegistryAdapter = Box<ActorRegistryEntry>: ActorRegistryEntry { link: LinkedListLink });

// core 環靜態註冊表（無 heap allocation）
static ACTOR_REGISTRY: LinkedList<RegistryAdapter> = LinkedList::new(RegistryAdapter::NEW);

用例 2：Timer wheel（高效排程）
struct TimerEntry {
    deadline: u64,
    callback: Box<dyn FnOnce()>,
    link: LinkedListLink,
}

// RB-tree 按 deadline 排序（O(log n) 插入/刪除）
let mut timer_wheel: RBTree<TimerAdapter> = RBTree::new(TimerAdapter::NEW);

用例 3：Capability token 鏈表
struct CapabilityGrant {
    actor_id: u64,
    capability: Capability,
    link: LinkedListLink,
}

// 一個 actor 可持有多个 capability（multi-collection membership）

1.7 採用政策
✅ core 環首選：零分配 + no_std + 完全確定 + Amanieu 維護
✅ host sim/prod 環可用：全環通用
注意：部分 API 需 unsafe（cursor operations），但提供 safe wrappers
2. derivative（mcarton）——替代 derive 屬性
2.1 關鍵技術事實
版本：2.2.0（2021-01-23）；20 個歷史版本
下載量：213,942,644（2.13 億！Rust 生態基礎設施）
Stars：466（mcarton，48 forks）
授權：MIT OR Apache-2.0 ✓
Created：2016-10-07（10 年歷史）
Last push：2025-09-27（相對近期）
Last crates.io publish：2021-01-23（⚠️ 4 年前）
LOC：~2,400 lines Rust
Categories：rust-patterns
Keywords：macro, plugin, derive, macro1-1
2.2 核心特性
自訂 derive 屬性：
#[derivative(Default)]：自訂欄位預設值
#[derivative(Debug)]：忽略某些欄位
#[derivative(PartialEq)]：自訂比較邏輯
#[derivative(Clone)]：自訂 clone 行為
#[derivative(Hash)]：忽略某些欄位
#[derivative(PartialOrd)]：自訂排序

use derivative::Derivative;

#[derive(Derivative)]
#[derivative(Debug, PartialEq, Default)]
struct ActorConfig {
    #[derivative(Debug = "ignore")]
    password: String,  // Debug 時不顯示
    
    #[derivative(Default = "100")]
    tick_rate_ms: u32,  // 預設 100 而非 0
    
    #[derivative(PartialEq = "ignore")]
    created_at: u64,  // PartialEq 時忽略
}

2.3 no_std 支援
use_core feature：使用 core:: 而非 std::（no_std 環境）

[dependencies]
derivative = { version = "2.2", default-features = false, features = ["use_core"] }

2.4 歷史演進與現代替代方案
時期
選擇
2016-2020
derivative（主流自訂 derive）
2020-2022
derivative + 部分 std 改進
2023+
std 吸收大部分功能（#[derive(Default)] 支援 field attributes）

Rust 1.62+（2022）std 原生支援：
#[derive(Default)]
struct ActorConfig {
    tick_rate_ms: u32,
    #[default]
    max_messages: usize = 100,  // std 原生支援
}

2.5 紅線交叉檢查
紅線
derivative
確定性
✅ 完全確定：proc macro 生成確定性代碼
no_std
✅ use_core feature
穷尽解构
✅ 生成 exhaustive trait implementations
擴展安全
✅ proc macro，無運行期開銷
授權
✓ MIT OR Apache-2.0
現代性
⚠️ 已被 std 部分吸收（Rust 1.62+）
2.6 採用政策
⚠️ host sim/prod 環可用（若需進階 derive 功能）
❌ core 環不推薦：std 原生 #[derive(Default)] 已足夠
替代方案：
#[derive(Default)] + #[default] attribute（Rust 1.62+）
手動實作 trait（若僅少數欄位需自訂）
derive_more crate（更現代，活躍維護）
3. 採用策略總結
3.1 三環選型矩陣
環
intrusive-collections
derivative
core（kernel）
✅
❌（用 std 原生）
host sim
✅
⚠️（若需進階功能）
host prod
✅
⚠️（若需進階功能）
WASM guest
✅
⚠️（若需進階功能）
3.2 優先級排序
Tier 1（強烈推薦）：
intrusive-collections：core 環零分配集合（actor registry / timer wheel / capability 鏈表）
Tier 2（可選/過時）：
2. derivative：僅需進階 derive 功能時考慮，否則用 std 原生
3.3 與其他卡的協同
linkme_firmware_controller：intrusive-collections 可與 linkme 互補（linkme 做靜態 slice，intrusive-collections 做動態鏈表）
ostd_soundness：intrusive-collections 零分配 + no_std，TCB 極小
rule_card_determinism：兩者皆完全確定
binrw：intrusive-collections 可用於解析 binary format 時的 in-memory 結構
4. 候選 target_cards
intrusive_actor_registry：intrusive-collections 實現零分配 actor 註冊表
intrusive_timer_wheel：intrusive-collections 實現高效 timer wheel
derivative_migration_guide：derivative → std 原生 derive 遷移指南
5. 開放問題
intrusive-collections 的 RBTree 是否支援 concurrent access（multi-threaded）？
derivative 的長期維護計畫（last crates.io publish 2021）？
intrusive-collections 的 cursor API 是否影響確定性（unsafe operations）？
是否有 intrusive-collections 的 formal verification（Coq/TLA+）？
6. 參考
crates.io API（2 個 crate，2026-11-22 核實）
GitHub API（intrusive-rs 566★、rust-derivative 466★）
關聯卡：linkme_firmware_controller／rule_card_determinism／ostd_soundness
原專案：Amanieu（parking_lot/hashbrown/intrusive-rs）；mcarton（rust-derivative）