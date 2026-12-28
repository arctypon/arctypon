# Research Card：Utility Crates Bundle（8 個基礎設施 crate 批量收錄）

- 日期：2026-11-21
- 狀態：research（批量收錄；分 5 類：二進位解析 / builder / async-bridge / WASM 網路 / 配置 / 底層基礎）
- 來源：crates.io API（8 個 crate）+ GitHub API（8 個 repo）
- 標籤：utility, infrastructure, binary-parser, builder, async-bridge, wasm-net, config, low-level
- 授權註記：全部 ✓（MIT OR Apache-2.0 為主）
- 關聯卡：rule_card_determinism、ostd_soundness、sansio_webrtc_rs、wasm_runtimes

## 0. 總覽矩陣

| Crate | 定位 | 下載量 | Stars | no_std | 確定性 | 採用建議 |
|---|---|---|---|---|---|---|
| **binrw** | Binary read/write（proc macro） | 3.4M | 759 | ✅ | ✅ | ✅ core 環候選（解析 canonical bytes） |
| **bon** | Builder macro | 1.4M | 753 | ✅ | ✅ | ✅ 全環可用 |
| **buildstructor** | Builder from function | 541k | 158 | ❌ | ✅ | ⚠️ 僅 host 環 |
| **blocking** | Sync-to-async bridge | 61.6M | 386 | ❌ | ⚠️ | ⚠️ 僅 host prod 環（thread pool 非確定） |
| **gloo-net** | WASM HTTP/WebSocket | 27.7M | 2005 | ❌ | ❌ | ✅ WASM guest 環（capability 守門） |
| **config** | Layered config | 25M | 3228 | ❌ | ⚠️ | ⚠️ 僅 host prod（file I/O 非確定） |
| **generic-array** | Generic-length arrays | **203M** | 438 | ✅ | ✅ | ✅ core 環（密碼/codec 必備） |
| **rustix** | Safe Linux/Unix syscalls | **273M** | 2168 | ✅ | ✅ | ✅ OSTD runtime API（替代 libc） |

## 1. 二進位解析：binrw

### 1.1 關鍵技術事實
- **版本**：0.14.1（2024-10-28）
- **下載量**：3,381,549 / 近期 681k
- **Stars**：759（jam1garner，271 forks）
- **MSRV**：1.77
- **授權**：MIT OR Apache-2.0 ✓
- **Repo**：github.com/jam1garner/binrw
- **分類**：no-std, encoding, procedural-macro-helpers

### 1.2 核心特性
- **Proc macro**：`#[derive(BinRead, BinWrite)]` 自動生成解析/序列化代碼
- **Magic byte validation**：`#[br(magic = b"ARCT")]` 自動驗證魔數
- **Conditional fields**：`#[br(if(condition))]` 條件解析
- **Big/little endian**：`#[br(big)]` / `#[br(little)]` 位元組序
- **Assertions**：`#[br(assert(cond))]` 解析後驗證
- **no_std + no_alloc**：支援嵌入式環境
- **Map attribute**：`#[br(map = |x| x * 2)]` 值轉換

### 1.3 對 arctypon 的提煉
```rust
use binrw::{BinRead, BinWrite, binread};

#[derive(BinRead, BinWrite)]
#[brw(magic = b"ARCT")]  // arctypon package magic
pub struct PackageHeader {
    pub version: u16,
    pub actor_count: u32,
    pub manifest_size: u64,
    #[br(assert(actor_count <= 1000))]
    pub _padding: [u8; 4],
}

用例：
arctypon package 格式解析（替代 hand-written parser）
WASM module metadata 解析
state_hash canonical bytes 解析驗證
actor archive region 檔案解析（接 actor_archive_typed_path 卡）
2. Builder 生成器：bon + buildstructor
2.1 bon（elastio）
版本：3.8.0（2026-10-29）
下載量：1,380,966 / 近期 524k
Stars：753（elastio org，48 forks）
MSRV：1.87
授權：MIT OR Apache-2.0 ✓
分類：no-std::no-alloc, asynchronous, data-structures, rust-patterns
Homepage：elastio.github.io/bon/
核心特性：
#[builder] 標記 struct/function 自動生成 builder
零運行期開銷（proc macro 生成）
Type-state builder（編譯期驗證必填項）
no_std + no_alloc 支援
Generic over lifetime
Optional fields 自動處理

use bon::builder;

#[builder]
pub struct ActorConfig {
    #[builder(default = 100)]
    pub tick_rate_ms: u32,
    #[builder(into)]
    pub name: String,
    pub max_messages: usize,
}

// 使用
let config = ActorConfig::builder()
    .name("pricing_actor")
    .max_messages(1000)
    .build();  // 編譯期驗證必填項

2.2 buildstructor
版本：0.5.4（2024-06-10）
下載量：541,260 / 近期 109k
Stars：158（JamesHarrison，24 forks）
MSRV：1.65
授權：MIT OR Apache-2.0 ✓
核心特性：
#[buildstructor] 標記 function 自動生成 builder
適合 constructor 參數過多時
非 no_std（依賴 std）

use buildstructor::buildstructor;

struct PricingActor { /* ... */ }

#[buildstructor]
impl PricingActor {
    #[builder]
    fn new(
        config: ActorConfig,
        db_pool: Pool,
        cache: Cache,
        metrics: Metrics,
    ) -> Self {
        /* ... */
    }
}

// 自動生成 PricingActor::builder().config(...).db_pool(...).cache(...).metrics(...).build()

2.3 對 arctypon 的提煉
bon 優先：no_std 支援 + 更多功能 + 更高下載量
buildstructor 備用：適合既有 struct 的 constructor refactor
全環可用：bon 支援 no_std，buildstructor 僅 host 環
3. Async Bridge：blocking（smol-rs）
3.1 關鍵技術事實
版本：1.6.5（2026-07-24）
下載量：61,611,648（6100 萬！smol-rs 生態基礎）
Stars：386（smol-rs org，26 forks）
MSRV：1.65
授權：MIT OR Apache-2.0 ✓
分類：concurrency, asynchronous, no-std
維護者：smol-rs（async-std/smol 作者群）
3.2 核心特性
Thread pool for blocking I/O：在 async runtime 中執行 blocking code
unblock() function：將 blocking closure 送入 thread pool
Dynamic pool sizing：根據負載自動調整 worker 數量
No runtime dependency：不綁定特定 async runtime（tokio/async-std/smol 通用）
Cancellation-safe：支援任務取消

use blocking::unblock;

async fn read_file(path: &str) -> std::io::Result<String> {
    // 在 thread pool 中執行 blocking file I/O
    let path = path.to_owned();
    unblock(move || std::fs::read_to_string(path)).await
}

3.3 紅線交叉檢查

紅線
blocking
確定性
⚠️ 違反：thread pool scheduler 非確定（執行順序不可控）
no_std
⚠️ 部分違反：需要 thread support（需 OS）
擴展安全
✅ thread pool isolation 防止 blocking code starve async

3.4 採用政策
❌ core 環禁用（thread pool 非確定）
⚠️ host sim 環謹慎使用（影響重放確定性）
✅ host prod 環可用（生產環境不需重放）
4. WASM 網路：gloo-net（rustwasm）
4.1 關鍵技術事實
版本：0.8.0（2026-11-15）
下載量：27,722,088（2700 萬！WASM 生態標準）
Stars：2,005（ranile，167 forks）
MSRV：1.85
授權：MIT OR Apache-2.0 ✓
分類：api-bindings, wasm, web-programming::http-client
4.2 核心特性
HTTP requests：fetch() API wrapper
WebSocket：WebSocket API wrapper
EventSource：Server-Sent Events
JSON support：serde 整合
Streaming：futures::Stream 整合
WASM-only：僅支援 wasm32-unknown-unknown target

use gloo_net::http::Request;

async fn fetch_config() -> Result<Config, gloo_net::Error> {
    let resp = Request::get("/api/config")
        .send()
        .await?;
    resp.json::<Config>().await
}

4.3 採用政策
✅ WASM guest 環首選（標準 WASM 網路庫）
✅ capability_token 守門：授權具體 HTTP endpoint / WebSocket URL
❌ core/host 環禁用（WASM-only）
5. 配置：config（rust-cli）
5.1 關鍵技術事實
版本：0.15.0（2024-11-25）
下載量：24,994,227（2500 萬！Rust CLI 標準配置庫）
Stars：3,228（rust-cli org，263 forks）
MSRV：1.75
授權：MIT ✓
分類：config, configuration-management
Homepage：docs.rs/config/latest/config/
5.2 核心特性
Layered config：多來源合併（file → env → CLI）
12-factor app：環境變數覆蓋
多格式：YAML / JSON / TOML / INI / RON / JSON5
Nested keys：database.host dot notation
Type-safe：config.get::<T>("key")
Non std：❌ 需要 std（file I/O）

use config::{Config, Environment, File};

let config = Config::builder()
    .add_source(File::with_name("config.toml"))
    .add_source(Environment::with_prefix("ARCT"))
    .build()?;

let db_host: String = config.get("database.host")?;

5.3 紅線交叉檢查

紅線
config
確定性
⚠️ 違反：file I/O + env vars 非確定（需固定來源）
no_std
❌ 違反（需要 std）
擴展安全
⚠️ config 注入攻擊風險（需 validation）

5.4 採用政策
⚠️ host prod 環可用（配置載入不參與 state_hash）
❌ core/sim 環禁用（file I/O 非確定）
替代方案：core 環用 const config + build-time include_str!
6. 底層基礎：generic-array + rustix
6.1 generic-array（fizyk20）
版本：1.3.1（2026-08-15）
下載量：203,679,962（2 億！Rust 生態核心基礎）
Stars：438（fizyk20，88 forks）
MSRV：1.65
授權：MIT ✓
分類：no-std, data-structures
核心特性：
Generic-length arrays：Array<T, N>（N 為 const generic）
no_std：核心密碼/codec crate 依賴（rustcrypto/aes/sha2）
Zero-cost：編譯期展開為 [T; N]

use generic_array::{GenericArray, typenum::U32};

type Block256 = GenericArray<u8, U32>;  // 256-bit block
let block: Block256 = GenericArray::default();

6.2 rustix（bytecodealliance）
版本：1.1.2（2026-07-16）
下載量：273,111,995（2.7 億！最高下載量）
Stars：2,168（bytecodealliance，332 forks）
MSRV：1.65
授權：Apache-2.0 OR MIT OR CC0-1.0 ✓
分類：os, no-std
維護者：Bytecode Alliance（WASM 官方組織）
核心特性：
Safe-ish bindings to raw syscalls：替代 libc（POSIX/Linux）
No libc dependency：直接呼叫 syscalls（減少 TCB）
File descriptors as types：OwnedFd / BorrowedFd（防 use-after-close）
No panics：所有錯誤回傳 Result
no_std：核心 runtime 可用

use rustix::fs::{open, Mode, OFlags};
use rustix::fd::OwnedFd;

let fd: OwnedFd = open("config.toml", OFlags::RDONLY, Mode::empty())?;
// fd 自動 close on drop（type-safe）

6.3 對 arctypon 的提煉
generic-array：core 環必備（密碼/codec/state_hash 固定長度資料）
rustix：OSTD runtime API 首選（替代 libc，減少 TCB，接 ostd_soundness 卡）
兩者皆 no_std + 完全確定 + 零運行期開銷

7. 採用策略總結
7.1 三環選型矩陣
環
binrw
bon
buildstructor
blocking
gloo-net
config
generic-array
rustix
core（kernel）
✅
✅
❌
❌
❌
❌
✅
✅
host sim
✅
✅
⚠️
⚠️
❌
❌
✅
✅
host prod
✅
✅
✅
✅
❌
✅
✅
✅
WASM guest
⚠️
✅
❌
❌
✅
❌
✅
❌

7.2 優先級排序
Tier 1（必備）：
generic-array：core 環密碼/codec 基礎
rustix：OSTD runtime API（替代 libc）
bon：全環 builder 生成（type-state）
Tier 2（強烈推薦）：
4. binrw：core 環 binary parsing（package format / canonical bytes）
5. gloo-net：WASM guest 環網路（capability 守門）
Tier 3（可選）：
6. config：host prod 環配置（file I/O 不參與 state_hash）
7. blocking：host prod 環 async-bridge（thread pool）
8. buildstructor：既有 constructor refactor
7.3 與其他卡的協同
ostd_soundness：rustix 替代 libc（減少 TCB）
sansio_webrtc_rs：blocking 可與 Sans-I/O 共存（但 core 環禁用）
wasm_runtimes：gloo-net 用於 WASM guest 環
actor_archive_typed_path：binrw 解析 region 檔案格式
rule_card_determinism：generic-array/bon/binrw/rustix 全確定；blocking/config/gloo-net 非確定（需隔離）
8. 候選 target_cards
binrw_package_parser：binrw 解析 arctypon package 格式
bon_builder_pattern：bon 全環 builder 使用規範
rustix_ostd_integration：rustix 替代 libc 作為 OSTD runtime API
generic_array_crypto_integration：generic-array 用於 state_hash / 密碼
gloo_net_wasm_capability：gloo-net 在 WASM guest 環的 capability 守門
config_host_only_policy：config 僅 host prod 環使用政策
9. 開放問題
binrw 的 proc macro 是否影響編譯時間（大型 package format）？
rustix 在 Windows 的支援程度（POSIX-only？）
generic-array 的 const generic 限制（N 必須為 typenum？）
gloo-net 的 WebSocket 與 edge-net 的差異（browser vs embedded）
config 的 env var 注入風險（攻擊面）
blocking 的 thread pool sizing 策略（是否影響確定性？）
10. 參考
crates.io API（8 個 crate，2026-11-21 核實）
GitHub API（8 個 repo，2026-11-21 核實）
關聯卡：rule_card_determinism／ostd_soundness／sansio_webrtc_rs／wasm_runtimes／
actor_archive_typed_path
原專案：smol-rs（blocking）；bytecodealliance（rustix）；rustwasm（gloo）；rust-cli（config）