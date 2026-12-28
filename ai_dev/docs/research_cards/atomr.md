# Research Card：atomr（rustakka）——Rust 原生 Akka 風格 actor runtime

- 日期：2026-11-21
- 狀態：research（設計參考卡；非依賴候選）
- 來源：api.github.com/repos/rustakka/atomr；README；關鍵 commit 全文（financial-substrate FR-1…FR-13、
  serial-remoting、rename rakka→atomr、audit-gate）
- 標籤：actor-model, akka, supervision, event-sourcing, deterministic-replay, placement, apache-2.0, ai-developed
- 授權註記：**Apache-2.0**（寬鬆，可借鑑代碼/設計；對比 behaviortree NGMC 禁用）。
  ⚠️ 但停更 6 個月 +  largely AI 生成 → 借鑑前須源碼審計；优先設計模式而非整段代碼。
- 關聯卡：pony（systematic testing）、ostd_soundness（minimality/POD）、envfs（內容定址/hash 鏈）、
  arctypon_lang_question（Rhai/Fixed）、tree_and_behavior_tree_crates（supervision/BT）、rule cards。

## 0. 定位與結論
atomr = hosted 分散式 actor runtime（tokio + TCP/cluster + SQL/Redis/Mongo + PyO3 Python + GPU 愿景），
**非 no_std、非 kernel 候選**。對 arctypon 的價值 = **Rust 原生 actor 語義 + 確定性 testkit 的設計參考**：
FR-13 SeededRng/ReplayHarness + virtual time（arctypon-sim 先例）、FR-9 WORM hash-chained journal
（state_hash 鏈先例）、placement transparency（SIM/HOST/WASM route-fixed 先例）。
**借特定模式，不复制 25-crate 廣度**（TCB minimality 紅線）。

## 1. 工程 facts（核實）
- repo rustakka/atomr；Apache-2.0；Rust 87.1%/Python 9.6%/TS 3.2%（dashboard）。
- 建立 2026-04-18（"akka.net initial port"）→ rename rakka→atomr（2026-05-04）→
  "reposition away from akka.net porting framing"（2026-05-05，移除 porting 敘事）；
  GitHub description 仍稱 "A Rust port of Akka"。
- **最後 push 2026-05-30（v0.10.1）→ 停更 ~6 個月**；232 commits/9 releases/5★/3 forks。
- contributors：cognect / **claude** / release-bot；commit Co-Authored-By Claude Opus 4.7/4.8（1M context）。
- crates.io 發布 atomr 0.1+（umbrella）；workspace ~25 crates。
- rust-toolchain.toml 釘版（init commit）；xtask {audit, profile, bump, verify}；ai-skills + .claude-plugin。

## 2. 架構（~25 crates，Akka parity）
- atomr-core：Actors/supervision/dispatch/mailboxes/FSMs/event stream/coordinated shutdown。
- **atomr-testkit：Probes / virtual time / deterministic test scaffolding** 🎯。
- atomr-remote（TCP framed PDU reliable delivery）/cluster（gossip/reachability/SBR）/
  cluster-tools（singleton/pubsub）/cluster-sharding（shard region/rebalance/remember-entities）/cluster-metrics。
- atomr-distributed-data：CRDT（OrMap/LWWMap/PNCounterMap/ORMultiMap）+ Replicator；lmdb 套件實為 redb-backed。
- atomr-persistence：event sourcing（journal/snapshot/recovery/persistent FSM/ALOD）+ query + TCK +
  {sql,redis,mongodb,cassandra,aws,azure} adapters。
- atomr-streams：typed reactive streams（sources/flows/sinks/junctions/hubs/kill switches/conflate/expand/merge_*）。
- atomr-{config(HOCON),macros,serialization-hyperion,coordination(lease),discovery,di,hosting,telemetry,dashboard,profiler}。
- **financial-substrate（Hedgehog FR-1…FR-13）**：
  FR-1 atomr-money（rust_decimal exact-decimal）；FR-2 clock-gated streams（atomr_core::time）；
  FR-3 streams-io（HttpPoll/Ws + token-bucket）；FR-4 SignedSumMap CRDT；FR-5 ClusterKillSwitch quiescence；
  FR-6 graded supervisor directives（Throttle/Suspend/ResumeFrom）；FR-7 role-weighted SBR + singleton fencing；
  FR-8 bitemporal as-of（system_time/valid_time）；**FR-9 WORM hash-chained journal + transactional outbox** 🎯；
  FR-10 trace/baggage via MessageEnvelope metadata；FR-11 OTel span；FR-12 atomr-fix FIX FSM；
  **FR-13 record-and-replay determinism（SeededRng/ReplayHarness）** 🎯。
- Actor API：`#[async_trait] impl Actor { type Msg; async fn handle(&mut self, ctx:&mut Context<Self>, msg) }`；
  ActorSystem::create / actor_of(Props) / tell / terminate；Context{spawn,watch,stash,become,schedule_once,sender}。
- **tokio 基底**（serial-remoting commit："shared tokio runtime…spawn tokio tasks"；修正 README「不依賴 tokio」摘要）。
- Python facade（PyO3，pip install atomr，270 tests）；GIL 策略（pinned/subinterpreter-pool PEP684/nogil PEP703/subprocess）。
- 測試：~545 lib + ~420 integration；CRDT laws + 三節點收斂；persistence TCK 跨所有 backend；multinode OOP harness。

## 3. 紅線交叉檢查
| 紅線 | 發現 |
|---|---|
| 確定性 | 🎯 **FR-13 SeededRng/ReplayHarness + testkit virtual time = Rust 原生重放先例**（補 Pony systematic testing）。⚠️ production runtime：tokio ambient scheduling、TCP/cluster、LWW timestamps、HttpPoll/Ws、std::time → ✗；僅 testkit/ReplayHarness 模式確定。arctypon-sim 應鏡像 testkit（虛擬時間 + seeded RNG + replay harness），**非 tokio**。 |
| 穷尽解构 | ✓ **core 型別 field-additive + #[non_exhaustive]** 演進（= arctypon-abi 模式）；**audit gate 禁 unwrap/expect → checked handling**（= Error 映射）；Box<dyn Any> 僅兩處 structural baseline。 |
| 擴展安全 | ✓ supervision（failure supervised not swallowed）+ retry-budget + graded directives；MessageEnvelope metadata = capability_token 載體；placement transparency = route-fixed。⚠️ cluster/discovery/remoting = ambient authority（envfs 教訓）→ kernel 環 Placement 須 Manifest 凍結，非動態 membership。 |
| no_std / kernel | ✗ tokio/std/PyO3/network → 非 kernel 候選；設計參考。 |
| MLeak/RAPx | async_trait/Box<dyn Any>/tokio task → heap-heavy；RAPx 不直接適用；audit-gate 模式可遷 gate.sh。 |
| 授權/IP | ✓ Apache-2.0；⚠️ 停更 + AI 生成 → 借鑑前審計。 |
| minimality | ⚠️ **25-crate Akka-parity sprawl = OSTD minimality 反面**；借模式不借廣度。 |

## 4. 對 arctypon 的提煉
1. **arctypon-sim determinism harness**：鏡像 atomr-testkit（virtual time）+ FR-13（SeededRng/ReplayHarness）；
   Rust 原生，比 Pony 更易遷移；(seed,inputs)→state_hash 逐位元；ambient I/O 於 replay 模式 abort（Pony/atomr 共识）。
2. **state_hash 鏈 + 回滾**：FR-9 WORM hash-chained journal + event sourcing + transactional outbox
   → Manifest 字節參與 state_hash（既有紅線）+ 雜湊鏈審計日誌（原子回滾）。
3. **Placement transparency**：同一 tell 契約跨 SIM/HOST/WASM（atomr CPU/GPU dispatcher 先例）；
   Dispatcher 只查 Manifest 靜態表（route-fixed），message contract 不變。
4. **capability 載體**：MessageEnvelope metadata（FR-10）→ ActorMessage.capability_token + trace/baggage。
5. **supervision**：SupervisorStrategy retry-budget + graded directives（Throttle/Suspend/ResumeFrom）
   → 故障 WASM/Actor 的監督處置（擴展安全：非靜默崩潰）；retry-budget 防無限重試。
6. **abi 演進 + gate**：#[non_exhaustive] field-additive（arctypon-abi 既有）；audit gate 禁 unwrap/expect → gate.sh 新層。
7. **定點**：FR-1 rust_decimal Money → 確認 Fixed<16,16> 方向正確；**不引入 rust_decimal**（統一定點語義，同 Rhai 卡）。
8. **AI 範式**：Claude 共同署名 + ai-skills + xtask verify ≈ 本專案 AGENTS.md/gate.sh（第五工業驗證）。

## 5. 候選 target_cards
1. `sim_replay_harness`：atomr-testkit/FR-13 式 virtual time + SeededRng + ReplayHarness（最高優先，Rust 原生先例）。
2. `hash_chain_journal`：FR-9 WORM hash-chained journal + event sourcing → state_hash 鏈 + Manifest 回滾。
3. `supervisor_strategy`：retry-budget + graded directives（故障 actor 處置，擴展安全）。
4. `placement_transparency`：tell 契約跨 SIM/HOST/WASM 不變 + route-fixed 表（驗證既有紅線）。
5. （低優先）`audit_gate_unwrap_ban`：gate.sh 禁 unwrap/expect + baseline 追蹤。

## 6. 開放問題
- FR-13 SeededRng/ReplayHarness 源碼細節（commit-level 證據；借鑑前須審計 atomr-testkit/atomr-core）。
- atomr_core::time 抽象（virtual vs real）如何切換 → arctypon tick:u64 注入點。
- 停更 6 個月 + AI 生成代碼品質 → 哪些模式可安全借鑑、哪些須重寫。
- CRDT LWW timestamps 確定性風險（arctypon 單 kernel 不需 CRDT；多節點未來才考慮；ORMap/PNCounter 因果序較安全）。
- WORM hash-chain 的 hash 演算法與 state_hash 一致性（參與重放 → 確定性 hash）。
- atomr 25-crate 廣度 vs arctypon minimality：明确「不借」清單（cluster/remote/persistence-backends/di/dashboard/python）。
- Akka.NET port 起源 → 哪些語義是 Akka 包袱（不適合 kernel）、哪些是通用 actor 模式（可借）。

## 7. 參考
- api.github.com/repos/rustakka/atomr；README；financial-substrate/serial-remoting/rename/audit-gate commits（2026-11-21 核實）。
- 關聯卡：pony／ostd_soundness／envfs／arctypon_lang_question／tree_and_behavior_tree_crates／rule cards。
- Akka / Akka.NET（atomr 上游靈感，Apache-2.0）；BehaviorTree.CPP（MIT，BT 模式）。