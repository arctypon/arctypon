# Research Card：hashbrown（std HashMap 底層實作 + 紅線解法）

- 日期：2026-11-21
- 狀態：research（**直接命中 rule_card_determinism 紅線**；含解法策略）
- 來源：github.com/rust-lang/hashbrown（API + README）；crates.io API（0.17.1）
- 標籤：hashmap, swisstable, determinism, hashdos, rule-card, core-dependency
- 授權註記：**MIT OR Apache-2.0** dual ✓
- 關聯卡：rule_card_determinism（禁 HashMap 紅線）、hash_crates（rapidhash v3 解法）、
  ostd_soundness（core 環選型）、actor_archive_typed_path（Manifest BTreeMap）

## 0. 直接結論

**🎯 hashbrown 是 Rust 生態的基礎設施**（std HashMap 底層、3.2B 下載、官方維護），
但**預設配置違反確定性紅線**（runtime 隨機 seed hasher）。

**紅線「禁 HashMap」的真正含義**：
- ❌ 禁 `std::collections::HashMap`（預設 SipHash runtime-rng）
- ❌ 禁 `hashbrown::HashMap`（預設 foldhash runtime-rng）
- ✅ 允許 `hashbrown::HashMap<K, V, FixedSeedHasher>`（顯式固定 seed）
- ✅ 允許 `BTreeMap`（完全確定，無 hash）

**採用政策**：
- **core 環**：BTreeMap（Manifest / state_hash 參與）或 hashbrown + rapidhash v3 fixed seed（高頻查找）
- **擴展環**：可用 std HashMap（不參與 state_hash）
- **gate.sh**：lint 規則檢查 `HashMap::new()`（應改用 `with_hasher` 或 BTreeMap）

## 1. 關鍵技術事實

### 1.1 基本資訊
- **版本**：0.17.1（2026-05-09）；56 個歷史版本
- **下載量**：**3,195,826,243**（32 億！Rust 生態最核心 crate）
- **Stars**：3,014（rust-lang org 官方維護）
- **MSRV**：1.85（0.17.x）/ 1.65（0.16.x）
- **授權**：MIT OR Apache-2.0 dual ✓
- **定位**：Google SwissTable 的 Rust 移植，**Rust 1.36+ 的 std::collections::HashMap 底層實作**

### 1.2 SwissTable 演算法
- **SIMD 平行查找**：用 control byte 陣列 + SIMD 指令一次比對 16 個 slot
- **記憶體效率**：每 entry 僅 1 byte overhead（std HashMap 為 8 bytes）
- **空 map 零分配**：`HashMap::new()` 不分配記憶體
- **效能**：比舊 std HashMap 2x 快

### 1.3 no_std 支援
- **需 alloc**：`#![no_std]` + `extern crate alloc;`（不是真 no_std）
- **kernel 環相容**：OSTD 提供 allocator 即可使用

### 1.4 Features
```toml
[dependencies]
hashbrown = { version = "0.17", default-features = false, features = [
    "default-hasher",  # foldhash（預設，runtime-rng）
    "inline-more",     # 內聯優化
    "allocator-api2",  # allocator-api2 支援
    "equivalent",      # Equivalent trait
    "raw-entry",       # RawEntry API（底層控制）
] }
```

### 1.5 API 表面
```rust
// 高階 API（drop-in replacement）
use hashbrown::HashMap;
let mut map = HashMap::new();  // ⚠️ 預設 hasher = foldhash（runtime-rng）
map.insert(1, "one");

// 底層 API（RawEntry，可指定 hasher）
use hashbrown::raw::RawTable;
let mut table: RawTable<(K, V)> = RawTable::new();
```

## 2. ⚠️ 確定性陷阱（紅線核心）

### 2.1 預設 Hasher = foldhash（runtime 隨機 seed）

**README 明文**：
> Uses **foldhash** as the default hasher, which is much faster than SipHash.
> However, foldhash **does *not* provide the same level of HashDoS resistance** as SipHash,
> so if that is important to you, you might want to consider using a different hasher.

**但 foldhash 仍是 runtime 隨機 seed**（HashDoS 防護）→ **跨建置不一致**。

### 2.2 歷史演進（hasher 變更）
| 版本 | 預設 Hasher | 確定性 |
|---|---|---|
| 0.1-0.5 | ahash（runtime-rng） | ❌ |
| 0.6-0.14 | ahash（runtime-rng） | ❌ |
| 0.15+ | **foldhash**（runtime-rng） | ❌ |

→ **預設配置永遠違反確定性紅線**（除非顯式指定 fixed seed）

### 2.3 紅線解法

**解法 1：BTreeMap（完全確定，無 hash）**
```rust
use alloc::collections::BTreeMap;
let mut map = BTreeMap::new();
map.insert(1, "one");
// 跨建置完全一致 ✓
```
→ 用於 Manifest / state_hash 參與的資料

**解法 2：hashbrown + 固定 seed hasher**
```rust
use hashbrown::HashMap;
use rapidhash::v3::{RapidSecrets, rapidhash_v3_seeded};

// 固定 seed（Manifest 中記錄）
const SECRETS: RapidSecrets = RapidSecrets::seed(0x123456);

pub struct FixedSeedHasher { /* ... */ }
impl Hasher for FixedSeedHasher { /* 使用 rapidhash v3 + SECRETS */ }

let mut map = HashMap::with_hasher(FixedSeedHasher::new());
map.insert(1, "one");
// 跨建置完全一致 ✓
```
→ 用於高頻查找場景（接 hash_crates 卡的 rapidhash v3 portable）

## 3. 紅線交叉檢查

| 紅線 | hashbrown |
|---|---|
| 確定性 | ⚠️ **預設違反**（runtime-rng hasher）；✅ 解法：BTreeMap 或 hashbrown + fixed seed hasher |
| no_std | ✅ 需 alloc（kernel 環相容） |
| 穷尽解构 | ✅ RawEntry API 可穷尽控制（底層） |
| 擴展安全 | ✅ 固定 seed = 無 HashDoS 防護（但 Manifest 派生 key 可接受）；插件供給 key → BTreeMap |
| 授權 | ✓ MIT OR Apache-2.0 dual |

## 4. 對 arctypon 的提煉

### 4.1 紅線「禁 HashMap」的精確語義

```rust
// ❌ 禁止（預設 hasher = runtime-rng）
use std::collections::HashMap;
let map = HashMap::new();

use hashbrown::HashMap;
let map = HashMap::new();  // 預設 foldhash runtime-rng

// ✅ 允許（BTreeMap，完全確定）
use alloc::collections::BTreeMap;
let map = BTreeMap::new();

// ✅ 允許（hashbrown + fixed seed hasher）
use hashbrown::HashMap;
let map = HashMap::with_hasher(FixedSeedHasher::new());
```

### 4.2 三環選型策略

| 環 | 資料結構 | 理由 |
|---|---|---|
| **core（kernel + sim）** | BTreeMap（Manifest / state_hash 參與）<br>hashbrown + rapidhash v3 fixed seed（高頻查找） | 完全確定 or 顯式 fixed seed |
| **host sim** | hashbrown + rapidhash v3 fixed seed | 同 core 環 |
| **host prod** | std HashMap（不參與 state_hash） | 效能優先，HashDoS 防護 |
| **擴展環（WASM guest）** | std HashMap（不參與 state_hash） | capability_token 守門，不影響確定性 |

### 4.3 Manifest 序列化

```rust
#[derive(Serialize, Deserialize)]
pub struct SystemManifest {
    pub actors: BTreeMap<ActorId, ActorManifest>,  // ← BTreeMap（序列化確定）
    pub resources: BTreeMap<ResourcePath, ResourceRef>,
}
```

### 4.4 gate.sh lint 規則

```bash
# 檢查 HashMap::new()（應改用 with_hasher 或 BTreeMap）
cargo clippy -- -W clippy::new_without_default_derive
# 自訂 lint：禁止 HashMap::new() in core ring
```

## 5. 候選 target_cards
1. `hashmap_determinism_policy`：紅線精確語義（禁 runtime-rng hasher，允許 fixed seed）
2. `fixed_seed_hasher_integration`：hashbrown + rapidhash v3 fixed seed 整合
3. `btreemap_manifest_policy`：Manifest 強制 BTreeMap（序列化確定）
4. `gate_hashmap_lint`：gate.sh 檢查 HashMap::new() 誤用

## 6. 開放問題
- hashbrown RawEntry API 的穩定性（0.15+ deprecated？需查文檔）
- foldhash vs ahash 的效能差異（0.15+ 切換原因）
- allocator-api2 feature 與 OSTD allocator 的整合
- BTreeMap vs hashbrown+fixed-seed 的效能差異（何時選哪個）
- gate.sh lint 規則的實作方式（clippy custom lint vs grep）

## 7. 參考
- github.com/rust-lang/hashbrown（API + README，2026-11-21 核實）
- crates.io hashbrown 0.17.1（3.2B 下載，rust-lang org）
- 關聯卡：rule_card_determinism／hash_crates（rapidhash v3）／ostd_soundness／actor_archive_typed_path
- 原論文：Abseil SwissTable（Google，2018）