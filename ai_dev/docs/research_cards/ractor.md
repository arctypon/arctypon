# Research Card：ractor + ractor_actors（Erlang gen_server 風格 Rust actor 框架）

- 日期：2026-11-21
- 狀態：research（設計參考卡；非依賴候選）
- 來源：api.github.com/repos/slawlor/{ractor,ractor_actors}；兩份 README 全文核實
- 標籤：actor-model, erlang-gen_server, supervision-tree, exhaustive-dispatch, priority-channels, mit, meta-production
- 授權註記：**ractor MIT / ractor_actors MIT**（寬鬆，可借鑑代碼/設計；對比 behaviortree NGMC 禁用）。
  成熟 + Meta 生產使用 → 模式可信度高。
- 關聯卡：atomr（Akka 風格，互補）、pony（systematic testing）、ostd_soundness（minimality）、
  tree_and_behavior_tree_crates（supervision）、arctypon_lang_question、rule_card_exhaustive_destructuring。

## 0. 定位與結論
ractor = **成熟、Meta 生產使用、Erlang gen_server 啟發**的 pure-Rust actor 框架（tokio/async-std）。
**非 no_std、非 kernel 候選**（tokio sync 原語恆依賴）；是 arctypon actor 語義的**可信設計參考**。
**與 atomr 互補**：ractor 給「結構」（窮盡 macro dispatch、優先通道、統一 supervision、無系統 minimality）；
atomr 給「重放」（FR-13 harness、FR-9 hash journal）。ractor 無確定性 harness，atomr 停更 → 各取所長。

## 1. 工程 facts（核實）
- ractor：MIT；2145★/126 forks/18 issues；建立 2023-01-03，**pushed 2026-11-06（活躍）**；
  作者 Sean Lawlor（@slawlor）；companion site slawlor.github.io/ractor。
- **Meta 生產使用**：RustConf'24 演講，"basis for Meta's Rust thrift overload protection scheme"。
- ractor 0.16，MSRV **1.85**；runtime 原 tokio，現支援 async-std，**但 tokio sync 原語恆為依賴**。
- ractor_actors：MIT；38★/9 forks；**WIP**；pushed 2026-07-29（較不活躍）；0.7 targets ractor 0.16，Rust **1.87**+。
- ractor_cluster：companion，**非 production ready**（相對穩定）；NodeServer/NodeSession/RemoteActor。

## 2. 核心設計（ractor）
- **Erlang gen_server 模型**：每個 actor 統一可為 supervisor（zero-cost linkage），無独立 supervisor 型別；let-it-crash。
- **無中央 Runtime/System**：actors 独立運行，無需 spawn 一個 System（對比 atomr ActorSystem::create）→ minimality。
- **Actor trait**：`type Msg / type State / type Arguments`；
  `pre_start(&self, myself, args) -> Result<State, ActorProcessingErr>`（**fallible，capture panic** 返回 spawn caller）；
  `handle(&self, myself, msg, state: &mut State) -> Result<(), ActorProcessingErr>`。
- **State 與 self 分離**：self = read-only（config/startup，理想為空 struct）；State = 独立可變型別，pre_start 初始化。
  設計理由：把創建/實例化放進 fallible pre_start 的安全範圍，而非 &mut self 外部。
- **🎯 actor-macros 窮盡 dispatch**：`#[ractor::actor(message=Enum, state=T)]` +
  `#[ractor::message(Enum::Variant(..))]` / `#[ractor::rpc(Enum::Read(reply))]` / `#[ractor::supervision(..)]`；
  **「generated dispatch is exhaustive → adding an unhandled enum variant is a compile error」**
  = rule_card_exhaustive_destructuring「強制編譯器介入」的生產級實現。可從 handler patterns 生成 enum。
- **4 優先級訊息通道**（依優先序監聽）：
  1. Signals（最高，中斷任何處理含 async work）：Signal::Kill 立即終止。
  2. Stop（graceful，當前 async work 完成，下輪優先；不終止當前 work）。
  3. SupervisionEvent（child→supervisor：startup/death/unhandled panic；panic='abort' 會繞過 supervision）。
  4. Messages（最低，user-defined work channel）。
- **call vs cast**：`cast!`（fire-forget）vs rpc（`RpcReplyPort<T>` 在 message enum variant 內）→ 型別化請求-回覆。
- 模組：rpc / time（timers）/ registry（Erlang named processes）/ pg（process groups）。
- features：cluster（WIP）/ async-std / **monitors**（Erlang process monitors，linkage 替代）/
  **message_span_propogation**（tracing span 跨訊息）/ actor-macros。
- 單執行緒 per-actor 處理（handler 永不並行）；輕量 actor；cargo bench -p ractor。
- docs/runtime-semantics.md：priority channels/supervision/RPC/cluster 語義與保證。

## 3. ractor_cluster（分散式，非 kernel）
- NodeServer（node() host，管 NodeSession + TcpListener）；NodeSession（TCP/auth/remote actor lifecycle/inter-node msg/PG sync）。
- RemoteActor = untyped actor 處理序列化訊息（deserialization 在源系統）。
- **ractor::Message trait**：用 cluster 須為所有 message 型別 derive（RactorMessage local / RactorClusterMessage remote）；
  **BytesConvertable trait**（byte array 序列化）；prost/protobuf 支援（derive_serialization_for_prost_type!）。
- → typed message 序列化 ABI 共鳴（arctypon ActorMessage POD bytes）；但 network/distributed 非 kernel。

## 4. ractor_actors（utility actors，WIP）
- feature-gated：filewatcher（notify）/ net（TCP sessions）/ time（**cron + chrono**）/ streams（loops/multiplexing）/
  **watchdog**（global，終止失活 actor）。
- 「ractor built on tokio → 可與非 actor async workflow 混用」。
- **自動依賴追蹤**：weekly（Mon 10:00 UTC）查 crates.io major updates（ractor/chrono/cron/notify）→ auto PR bump；
  xtask check-deps（--dry-run/--no-push/--ci）；.github/dependency-tracker.yml。
  → eager auto-bump（與 Rust 1.100 cargo cooldown 相反）；arctypon 借 bump pipeline 但须 bak_first + gate 把關。

## 5. 紅線交叉檢查
| 紅線 | 發現 |
|---|---|
| 穷尽解构 | 🎯 **actor-macros generated dispatch exhaustive（unhandled variant = compile error）** = 紅線生產級實現（Meta 使用）；pre_start Result 錯誤傳播；message enum 顯式 match。**最強背書，直接可遷。** |
| 確定性 | ⚠️ tokio/async-std ambient scheduling ✗；time/chrono/cron std::time ✗；通道內 arrival order 非確定 ✗；**但優先通道結構確定 ✓**、單執行緒 per-actor ✓、窮盡 dispatch ✓。**ractor 無重放 harness**（無 FR-13）→ 確定性仍靠 atomr-testkit/Pony。 |
| 擴展安全 | ✓ supervision tree + let-it-crash + Signal::Kill + watchdog + monitors（故障 actor 非靜默）。⚠️ **ractor 無 capability 安全**（任意 ActorRef 可送 = ambient authority）→ **capability_token 是 arctypon 超越 ractor 的 addition**（envfs 教訓）。typed Message = 窄 ABI 部分。 |
| minimality | ✓ **無中央 System + 統一 supervisor linkage** = OSTD/arctypon 最小核心共鳴（對比 atomr 25-crate sprawl）。 |
| no_std / kernel | ✗ tokio sync 恆依賴 + async + std → 非 kernel 候選；設計參考。 |
| 授權/IP | ✓ MIT（both）；成熟 + Meta 使用 → 可安全借鑑模式。 |

## 6. 對 arctypon 的提煉（與 atomr 互補合成）
1. **🎯 窮盡 macro dispatch**：arctypon actor/StepInput dispatch 用 macro 生成窮盡匹配
   （借 ractor::actor 模式），新增 variant → 編譯錯誤（E0027 式強制审视）。直接落地紅線。
2. **優先通道 dispatch**：Dispatcher 採 Signal（capability 撤銷/hard kill）> Stop（graceful shutdown）>
   SupervisionEvent（actor lifecycle）> StepInput（work）優先結構；通道內順序須 seed/record 才能重放。
3. **統一 supervision + 無系統 minimality**：任何 actor 可 supervise children（linkage），無独立 supervisor 型別；
   Dispatcher 靜態表（route-fixed）非動態 System 物件。let-it-crash + retry-budget（借 atomr）。
4. **State/self 分離**：actor 行為 = 純邏輯（WASM/Rhai，read-only config）；State = 独立可序列化（Manifest/state_hash）；
   fallible pre_start → Error 映射（穷尽）。
5. **call/cast via reply port**：StepInput variant 帶 reply port（call）vs fire-forget（cast）→ 窄 ABI。
6. **watchdog actor**：終止失活/卡死 WASM actor（擴展安全；接 Signal::Kill + Rhai progress termination + eBPF fuel）。
7. **Message trait + BytesConvertable**：ActorMessage POD 序列化（OSTD VmReader/VmWriter 紅線，bytes 非引用）。
8. **message_span_propogation**：capability_token + trace 跨訊息載體（atomr FR-10 共鳴）。
9. **確定性互補**：ractor 給結構，**atomr FR-13 SeededRng/ReplayHarness + testkit virtual time 給重放**；
   Pony systematic testing 給方法论。三者合成 arctypon-sim。
10. **不借清單**：tokio/async-std runtime、cluster/remote（network）、time/chrono/cron（ambient time）、
    filewatcher/notify（ambient IO）、自动 eager dep-bump（须 gate 把關）。

## 7. ractor vs atomr（互補對照）
| 維度 | ractor | atomr |
|---|---|---|
| 靈感 | Erlang gen_server | Akka.NET port |
| 成熟度 | **Meta 生產/2145★/活躍** | 停更 6mo/5★/AI 生成 |
| 中央 System | **無（standalone actors）** | ActorSystem 必需 |
| supervision | 統一 linkage（every actor supervisor） | SupervisorStrategy + graded directives |
| 窮盡 dispatch | **🎯 actor-macros compile-error** | #[non_exhaustive] field-additive |
| 確定性 harness | **無** | **🎯 FR-13 SeededRng/ReplayHarness + virtual time** |
| 訊息通道 | 4 優先級（Signal/Stop/Supervision/Messages） | mailbox + envelope metadata |
| State | 独立 State + read-only self | &mut self in handle |
| hash journal | 無 | 🎯 FR-9 WORM hash-chained |
| 授權 | MIT | Apache-2.0 |
| no_std | ✗（tokio） | ✗（tokio） |
→ **借 ractor 結構 + atomr 重放**；两者皆非 kernel 依賴。

## 8. 候選 target_cards
1. `exhaustive_actor_dispatch_macro`：ractor::actor 式 macro 生成窮盡 StepInput dispatch（最高優先，直接落地紅線）。
2. `priority_channel_dispatcher`：Signal>Stop>Supervision>StepInput 優先結構 + route-fixed 表。
3. `uniform_supervision`：統一 linkage supervision + let-it-crash + watchdog（借 atomr retry-budget）。
4. `state_behavior_split`：State 独立可序列化 + read-only 行為 + fallible pre_start。
5. （低優先）`watchdog_actor`、`message_pod_serialization`。

## 9. 開放問題
- actor-macros 窮盡 dispatch 的 macro 實作細節（cargo expand）→ arctypon 遷移成本。
- 優先通道內 arrival order 的 seed/record 機制（接 atomr FR-13）。
- ractor 無 capability 安全 → arctypon capability_token 如何叠加在 typed Message 上（ABI 層）。
- State/self 分離 vs arctypon WASM actor（行為在 WASM、state 在 cell）的對應。
- ractor_actors watchdog 的 inactivity 判定（ambient time ✗）→ arctypon 用 tick:u64 重寫。
- monitors（peer）vs linkage（parent-child）在 arctypon supervision 拓撲的取捨。
- MSRV 1.85/1.87 vs kernel nightly-2026-07-21（設計參考無涉，但記錄）。

## 10. 參考
- api.github.com/repos/slawlor/{ractor,ractor_actors}；兩份 README（2026-11-21 核實）；
  slawlor.github.io/ractor；docs/runtime-semantics.md；RustConf'24（Meta thrift overload protection）。
- 關聯卡：atomr（互補）／pony／ostd_soundness／tree_and_behavior_tree_crates／rule_card_exhaustive_destructuring。
- Erlang gen_server / OTP supervision（ractor 上游靈感）。