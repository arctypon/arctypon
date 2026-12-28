# Research Card：linkme + firmware-controller（鏈接期註冊與嵌入式 actor）

- 日期：2026-11-21
- 狀態：research（**擴展環架構參考**；非直接依賴候選）
- 來源：github.com/dtolnay/linkme（API + README）；crates.io linkme 0.3.38；
  github.com/layerx-world/firmware-controller（API + README）；crates.io firmware-controller 0.5.0
- 標籤：linker-registration, distributed-slice, actor-pattern, embassy, tokio, proc-macro
- 授權註記：linkme **MIT OR Apache-2.0**；firmware-controller **MIT** ✓
- 關聯卡：rule_card_determinism（靜態註冊 = 確定性）、ostd_soundness（三環隔離）、
  sansio_webrtc_rs（actor 模式）、ractor（actor 結構參考）

## 0. 直接結論

**🎯 linkme + firmware-controller = arctypon 擴展環「靜態插件 + actor 行為」的雙軌參考**：

| Crate | 定位 | 適用場景 |
|---|---|---|
| **linkme** | Linker-level distributed slice（鏈接期靜態註冊） | 插件系統、靜態路由表、benchmark 註冊 |
| **firmware-controller** | Actor-style controller macro（proc macro 生成 actor） | 嵌入式 actor、狀態機、client-server 解耦 |

**採用政策**：
- ✅ **linkme**：可用於 core 環（靜態註冊 actor 路由表、capability 表，零運行期開銷）
- ⚠️ **firmware-controller**：僅參考設計模式（proc macro 生成 actor boilerplate），不直接依賴（太新、下載量低）

## 1. linkme（dtolnay）

### 1.1 關鍵技術事實
- **版本**：0.3.38（2026-11-09）；57 個歷史版本
- **下載量**：**42,488,175**（4200 萬！Rust 生態基礎設施）
- **Stars**：917（dtolnay 個人維護，47 forks）
- **MSRV**：1.71
- **授權**：MIT OR Apache-2.0 ✓
- **維護者**：David Tolnay（dtolnay，serde/syn/anyhow 作者）
- **Created**：2019-01-27（7 年歷史）

### 1.2 核心概念：Distributed Slice

**README 定義**：
> A distributed slice is a collection of static elements that are gathered into a
> contiguous section of the binary by the linker. Slice elements may be defined
> individually from anywhere in the dependency graph of the final binary.

**關鍵特性**：
- **Link-time registration**：元素在鏈接期收集到連續區段，**零運行期開銷**
- **No life-before-main**：不涉及運行期初始化（不像 C++ static initializers）
- **Cross-platform**：Linux/macOS/Windows/FreeBSD/OpenBSD/illumos 支援
- **Type-safe**：編譯期檢查元素類型與 slice 類型匹配

### 1.3 API 表面

```rust
use linkme::distributed_slice;

// 宣告 distributed slice
#[distributed_slice]
pub static BENCHMARKS: [fn(&mut Bencher)];

// 註冊元素（可跨 crate）
#[distributed_slice(BENCHMARKS)]
static BENCH_DESERIALIZE: fn(&mut Bencher) = bench_deserialize;

// 或使用函數 shorthand
#[distributed_slice(BENCHMARKS)]
fn bench_serialize(b: &mut Bencher) {
    /* ... */
}

// 使用（ behaves like &'static [T]）
fn main() {
    for bench in BENCHMARKS {
        bench(&mut Bencher::new());
    }
    println!("Total benchmarks: {}", BENCHMARKS.len());
}
```

### 1.4 Features
```toml
[dependencies]
linkme = { version = "0.3", features = ["used_linker"] }
# used_linker: 確保未引用的元素不被 linker GC
```

### 1.5 紅線交叉檢查
| 紅線 | linkme |
|---|---|
| 確定性 | ✅ **完全確定**：鏈接期靜態註冊，無運行期隨機性 |
| no_std | ✅ 支援（categories: no-std, no-std::no-alloc） |
| 穷尽解构 | ✅ 編譯期類型檢查（元素類型 vs slice 類型） |
| 擴展安全 | ✅ 靜態註冊表，無動態載入風險 |
| 授權 | ✓ MIT OR Apache-2.0 |

### 1.6 對 arctypon 的提煉

**用例 1：Actor 路由表（靜態註冊）**
```rust
use linkme::distributed_slice;

#[distributed_slice]
pub static ACTOR_HANDLERS: [ActorHandler];

pub struct ActorHandler {
    pub actor_type: &'static str,
    pub factory: fn() -> Box<dyn Actor>,
}

// 在各個 actor crate 中註冊
#[distributed_slice(ACTOR_HANDLERS)]
static PRICING_ACTOR: ActorHandler = ActorHandler {
    actor_type: "pricing",
    factory: || Box::new(PricingActor::new()),
};
```

**用例 2：Capability 表（靜態授權）**
```rust
#[distributed_slice]
pub static CAPABILITY_DEFINITIONS: [CapabilityDef];

pub struct CapabilityDef {
    pub name: &'static str,
    pub validator: fn(&serde_json::Value) -> Result<(), Error>,
}
```

**用例 3：Plugin 系統（跨 crate 插件）**
```rust
#[distributed_slice]
pub static PLUGINS: [PluginDescriptor];

// 第三方 plugin crate
#[distributed_slice(PLUGINS)]
static MY_PLUGIN: PluginDescriptor = PluginDescriptor { /* ... */ };
```

## 2. firmware-controller（layerx-world）

### 2.1 關鍵技術事實
- **版本**：0.5.0（2026-03-26）；8 個歷史版本
- **下載量**：1,671（極低，早期專案）
- **Stars**：6（layerx-world org，3 forks）
- **授權**：MIT ✓
- **語言**：Rust
- **維護者**：Zeeshan Ali Khan（zeenix）
- **Created**：2024-06-28（1 年歷史）

### 2.2 核心概念：Controller Macro

**README 定義**：
> This crate provides a macro named `controller` that makes it easy to decouple interactions between
> components. It works in both `no_std` (embassy) and `std` (tokio) environments.

**關鍵特性**：
- **Proc macro 生成 actor boilerplate**：`#[controller]` 標記模組，自動生成 client/server 代碼
- **雙後端**：embassy（no_std，default）/ tokio（std）
- **State broadcasting**：`#[controller(publish)]` 欄位自動生成 state change stream
- **Signals**：`#[controller(signal)]` 方法自動生成 event broadcast
- **Poll methods**：`#[controller(poll_seconds = N)]` 自動生成週期任務

### 2.3 API 表面

```rust
use firmware_controller::controller;

#[controller]
mod controller {
    pub struct Controller {
        #[controller(publish)]
        state: State,
    }

    impl Controller {
        #[controller(signal)]
        pub async fn power_error(&self, description: String);

        pub async fn enable_power(&mut self) -> Result<(), Error> {
            self.set_state(State::Enabled).await;
            self.power_error("Error".into()).await;
            Ok(())
        }

        #[controller(poll_seconds = 5)]
        pub async fn read_sensor(&mut self) {
            // 每 5 秒執行
        }
    }
}

// 自動生成：
// - Controller::new(state) -> Option<Self>（singleton）
// - Controller::run()（主循環）
// - ControllerClient::new()（client API）
// - ControllerClient::enable_power()（proxy call）
// - ControllerClient::receive_state_changed() -> Stream<State>
// - ControllerClient::receive_power_error() -> Stream<PowerErrorArgs>
```

### 2.4 Features
```toml
[dependencies]
# embassy backend（no_std，default）
firmware-controller = { version = "0.5", default-features = false }

# tokio backend（std）
firmware-controller = { version = "0.5", default-features = false, features = ["tokio"] }
```

### 2.5 紅線交叉檢查
| 紅線 | firmware-controller |
|---|---|
| 確定性 | ⚠️ **部分違反**：tokio backend 使用 runtime scheduler（非確定）；embassy backend 可確定（single-threaded executor） |
| no_std | ✅ embassy backend 支援 no_std |
| 穷尽解构 | ✅ proc macro 生成類型安全的 client API |
| 擴展安全 | ⚠️ 動態消息傳遞（channels），需驗證消息類型 |
| 授權 | ✓ MIT |

### 2.6 對 arctypon 的提煉（設計參考）

**設計模式參考**：
1. **Proc macro 生成 actor boilerplate**：`#[actor]` 標記模組，自動生成 message handler / client API
2. **State broadcasting**：`#[publish]` 欄位自動生成 state change notifications
3. **Signal pattern**：`#[signal]` 方法自動生成 event broadcast
4. **Poll methods**：`#[poll(seconds = N)]` 自動生成週期任務

**不直接依賴的原因**：
- 下載量極低（1.6k）→ 成熟度不足
- 僅 6 stars → 社群驗證不足
- 1 年歷史 → 穩定性未證實
- 專為 firmware/embedded 設計 → 與 arctypon 的 WebRTC/actor 場景不匹配

## 3. 對 arctypon 的提煉（綜合）

### 3.1 靜態插件系統（linkme）

```rust
// arctypon-core/src/actor_registry.rs
use linkme::distributed_slice;

#[distributed_slice]
pub static ACTOR_FACTORIES: [ActorFactory];

pub struct ActorFactory {
    pub actor_type: &'static str,
    pub create: fn(ActorConfig) -> Box<dyn Actor>,
}

// arctypon-actors/pricing/src/lib.rs
use arctypon_core::actor_registry::{ACTOR_FACTORIES, ActorFactory};

#[distributed_slice(ACTOR_FACTORIES)]
static PRICING_FACTORY: ActorFactory = ActorFactory {
    actor_type: "pricing",
    create: |config| Box::new(PricingActor::new(config)),
};
```

**優勢**：
- 零運行期註冊開銷（鏈接期完成）
- 跨 crate 插件系統（無需 central registry）
- 完全確定（state_hash 參與）

### 3.2 Actor 行為模式（firmware-controller 參考）

```rust
// arctypon-lang/src/actor_macro.rs（自訂 proc macro）
#[proc_macro_attribute]
pub fn actor(attr: TokenStream, item: TokenStream) -> TokenStream {
    // 參考 firmware-controller 設計：
    // 1. 解析 struct 定義（state fields）
    // 2. 解析 impl 定義（message handlers）
    // 3. 生成 message enum（窮盡列舉所有 handler）
    // 4. 生成 client API（proxy calls）
    // 5. 生成 state broadcasting（#[publish] 欄位）
    // 6. 生成 signal broadcasting（#[signal] 方法）
    // 7. 生成 poll tasks（#[poll(seconds = N)]）
    
    // 但適配 arctypon：
    // - 使用 async-channel（非 tokio/embassy）
    // - 強制 Sans-I/O（無 async I/O）
    // - state_hash 參與（確定性）
}
```

### 3.3 三環選型策略

| 環 | linkme | firmware-controller |
|---|---|---|
| **core（kernel + sim）** | ✅ 用於靜態註冊 actor factories / capability tables | ❌ 禁用（tokio scheduler 非確定） |
| **host sim** | ✅ 用於靜態註冊 | ⚠️ 僅參考設計模式（自訂 proc macro） |
| **host prod** | ✅ 用於靜態註冊 | ⚠️ 僅參考設計模式 |
| **擴展環（WASM guest）** | ⚠️ WASM linker 行為需驗證 | ❌ 禁用（WASM 無 tokio/embassy） |

### 3.4 與其他卡的協同

- **ractor**：firmware-controller 的 actor 模式可與 ractor 的 Actor trait 對比（proc macro vs trait-based）
- **ostd_soundness**：linkme 的靜態註冊可用於 OSTD runtime API 表（零開銷）
- **sansio_webrtc_rs**：firmware-controller 的 signal pattern 可參考（但需改為 Sans-I/O）
- **rule_card_determinism**：linkme 完全確定（鏈接期）；firmware-controller 需驗證 embassy backend 確定性

## 4. 候選 target_cards
1. `linkme_actor_registry`：linkme 實現靜態 actor 註冊表（跨 crate 插件系統）
2. `linkme_capability_table`：linkme 實現靜態 capability 定義表
3. `actor_proc_macro_design`：proc macro 生成 actor boilerplate（參考 firmware-controller）
4. `firmware_controller_pattern_analysis`：firmware-controller 設計模式分析（state broadcasting / signals / poll）

## 5. 開放問題
- linkme 在 WASM target 的支援程度（WASM linker 行為？）
- linkme 的 `used_linker` feature 是否影響確定性（linker GC 行為？）
- firmware-controller 的 embassy backend 確定性驗證（single-threaded executor 是否足夠？）
- firmware-controller 的 proc macro 是否可適配 arctypon 的 Sans-I/O 要求？
- linkme 與 Rust 的 `#[used]` attribute 關係（是否需要？）
- firmware-controller 的 tokio backend 是否可用於 host sim 環（async scheduler 非確定性風險？）

## 6. 參考
- github.com/dtolnay/linkme（API + README，2026-11-21 核實）
- crates.io linkme 0.3.38（4200 萬下載，dtolnay）
- github.com/layerx-world/firmware-controller（API + README，2026-11-21 核實）
- crates.io firmware-controller 0.5.0（1.6k 下載，layerx-world）
- 關聯卡：rule_card_determinism／ostd_soundness／sansio_webrtc_rs／ractor
- 原專案：dtolnay 生態（serde/syn/anyhow）；embassy（no_std async runtime）