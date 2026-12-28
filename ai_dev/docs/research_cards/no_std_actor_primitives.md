# Research Card：no_std actor 積木（stage / theta / bytes）

- 日期：2026-11-21
- 狀態：research（含實用依賴候選 bytes）
- 來源：api.github.com/repos/{titanclass/stage, cwahn/theta, tokio-rs/bytes}；
  stage README（master）/ theta README（main）/ bytes README（master）全文核實；
  使用者提供之 no_std actor landscape 截圖（embassy/heapless/ato/prost，標記為截圖來源）
- 標籤：no_std, no_alloc, actor-core, dispatcher-trait, synchronous-receive, buf-bufmut, pod-abi, heapless, embassy
- 授權註記：stage **Apache-2.0**；theta **MIT**；bytes **MIT**（皆寬鬆）。
- 關聯卡：ractor/atomr（hosted 對照）、ostd_soundness（POD/minimality）、pony（確定性）、
  tree_and_behavior_tree_crates（ego-tree registry/watchdog）、arctypon_lang_question、rule cards。

## 0. 直接結論
- **bytes = 實用依賴候選**（no_std+alloc、確定性、MIT、活躍、**橋接 host sim 與 kernel 兩環**）→ ActorMessage POD payload buffer。
- **stage = arctypon kernel actor core 建築模板**（2 traits/2 types、Dispatcher 抽象、同步 receive、外部化關注點）；stale/EXPERIMENTAL → 設計參考非依賴。
- **theta 非 no_std**（tokio+iroh+concurrent-hashmap）→ hosted async actor，澄清分組；僅 macro-Msg/Monitor 模式可借。
- **no_std mailbox = heapless::spsc / embassy-sync::channel**（截圖 landscape，no_alloc bounded 確定性）。

## 1. stage（titanclass/stage，Apache-2.0，no_std actor core）
- "minimal actor model library targeting nostd Rust consisting of just **two traits and two types**,
  designed to run with **any executor**"；**EXPERIMENTAL**；© Titan Class P/L 2020。
- **stale：pushed 2021-05-24（~5 年）**；18★/1 fork；size 113KB；default_branch master；workspace（stage_core + stage_dispatch_*）。
- **2 traits = `Actor` + `Dispatcher`；2 types = `ActorRef` + `ActorContext`**。
- `Actor<Msg>` trait：`fn receive(&mut self, ctx: &mut ActorContext<Msg>, message: &Msg)` — **同步 receive**（非 async）；
  型別系統強制單一 receiver（state 無競爭）。
- **`Dispatcher` trait = executor 抽象**：TokioDispatcher（bounded channel）/ WorkStealingPoolDispatcher（crossbeam）；
  **同一 actor 碼，換 dispatcher 即換 executor** → arctypon SimDispatcher（確定 tick）/KernelDispatcher（OSTD task）的直接模板。
- mailbox：每 actor 自有 queue，`mailbox_fn` factory（bounded/unbounded channel；bounded 100 actor msg / 10 system msg）。
- `ActorContext::new(|| Box::new(Actor), dispatcher, mailbox_fn)`；`actor_ref.tell(msg)`（fire-forget）/
  `ask(|reply_to| Request{reply_to}, timeout)`（request-reply + timeout）。
- **設計哲學（與 arctypon 紅線深度共鳴）**：
  - **async/await within receive 刻意不支援**：「async functions may block indefinitely…no contractual obligation to return」；
    「**actors orthogonal to async/await**…actors make great state machines…stop commands should not be blocked」；
    async 經 `ActorRef.ask` 從外部呼叫 actor。→ **同步 step = 確定性，actor 內無 ambient async**。
  - **supervision 外部化**：「supervisory concerns should be external to Stage」；
    「panicking + process die + OS-level supervision / restart embedded device 優於recover unforeseen events」→ let-it-crash + 外部 watchdog。
  - **naming 外部化**：「naming as external concern e.g. hash map of names to actor refs」→ arctypon 用 ego-tree/BTreeMap（非 hash map，確定性）。
  - **networking 外部化**：custom dispatcher 可跨網路 → location transparency（Placement）。
  - actors 適合 host FSM（event-driven）→ eBPF/BT 共鳴。
- no_std ✓；no_alloc 視 dispatcher/mailbox 選擇（examples 用 Box/String=alloc；heapless::spsc mailbox 可 no_alloc）。

## 2. bytes（tokio-rs/bytes，MIT，no_std byte buffers）🎯 實用候選
- "Utilities for working with bytes"；2284★/458 forks；建立 2015，**pushed 2026-11-17（活躍）**；bytes 1.x。
- **no_std 支援（README 確認）**：`bytes = { version = "1", default-features = false }`；
  **no-CAS targets（thumbv6m）→ `extra-platforms` feature（portable-atomic）**；serde optional（default off）。
- `Bytes`（refcounted 共享 zero-copy byte buffer，Arc-like vtable）/ `BytesMut`（可變 builder）/
  `Buf`/`BufMut`（read/write byte cursor traits）。
- **確定性 ✓**：純字節運算，無 rand/time/HashMap；refcount 時序不影響字節內容（state_hash over bytes）。
- **no_std + alloc**（Bytes/BytesMut 需 alloc；OSTD kernel 有 alloc ✓；no_alloc → heapless）。
- **橋接兩環**：host sim（stable 1.100）與 kernel（no_std+alloc）皆可編譯 → 罕見跨環依賴。
- **Buf/BufMut = POD ABI cursor**（OSTD VmReader/VmWriter 共鳴：讀寫字節、不建立引用）；
  Bytes immutable shared / BytesMut exclusive → aliasing 安全。
- → **ActorMessage payload buffer 直接候選**；prost（protobuf，截圖 landscape）用 bytes 做 codec。

## 3. theta（cwahn/theta，MIT，hosted async actor）⚠️ 非 no_std
- "An async actor framework for Rust"；72★/2 forks；**WIP**（"Not yet recommended for any serious business"）；pushed 2026-04-23。
- **actor = thin wrapper around `tokio::task` + 兩條 MPMC channel；ActorRef = MPMC sender 單指標** → tokio-based，非 no_std。
- built-in remote（**iroh P2P**，ActorRef 可當資料跨網路傳）/ monitor（**Carl Hewitt Actor Model 原版 Monitor**）/
  persistence（snapshot respawn fs/S3）/ WASM-browser（web-chat demo）。
- API：`#[derive(ActorArgs)]` + `#[actor("uuid")]` macro；`impl Actor { type View; const _: () = async |arg| {...}; }`
  → **macro 從 async closure 行為生成單一 Msg enum**（ractor actor-macros 共鳴）；tell/ask；RootContext::init_local/ctx.spawn。
- **確定性 ✗**：concurrent hashmap（Todo 已用）、UUID actor ID（random）、tokio ambient scheduling。
- → 與 ractor/atomr 同類 hosted async actor；**非 kernel 候選**；借 macro-Msg 生成 + Monitor 概念 + ActorRef-as-data。

## 4. 截圖 landscape（no_std actor 積木，截圖來源，部分待核實）
- **heapless::spsc** / **embassy-sync::channel**：no_alloc 靜態 bounded channel → actor mailbox（確定性 FIFO）。
- **embassy-rs/embassy**：完整 embedded async runtime；embassy-sync channel + task 機制常被用來建 no_alloc 靜態 actor 系統；微控制器無需 heap。
- **searoll/ato**：no_std + no_alloc 微型 async task runtime（自建 actor 底層驅動；待核實）。
- **tokio-rs/prost**：protobuf codec（用 bytes）；序列化候選（但 arctypon state_hash canonical bytes 可能自持 POD，见前卡）。
- → stage mailbox_fn 用 heapless/embassy-sync 背書 = 靜態 no_alloc actor 系統。

## 5. 紅線交叉檢查
| 紅線 | stage | bytes | theta |
|---|---|---|---|
| 確定性 | ✓ 同步 receive（無 ambient async）；Dispatcher→Sim 確定 tick；naming 外部 hash map ✗（arctypon 改 BTreeMap/ego-tree） | ✓ 純字節運算 | ✗ concurrent-hashmap/UUID/tokio |
| 穷尽解构 | receive(&Msg) 用戶 match（無 macro 強制）→ arctypon 加 ractor 式穷尽 macro | Buf/BufMut Result | macro 生成 Msg enum |
| 擴展安全 | ✓ 型別強制單 receiver；supervision/naming/network 外部化 | Bytes shared-immutable/BytesMut exclusive（aliasing 安全） | Monitor/iroh（ambient） |
| no_std | ✓（no_alloc 視 mailbox） | ✓ no_std+alloc（extra-platforms for no-CAS） | ✗ tokio |
| 授權 | Apache-2.0 ✓ | MIT ✓ | MIT ✓ |
| 成熟度 | stale 2021 EXPERIMENTAL（設計參考） | **成熟活躍 foundational（依賴候選）** | WIP（設計參考） |

## 6. 對 arctypon 的提煉（合成 no_std actor 堆疊）
1. **actor core traits（stage 模板）**：`Actor<Msg>` 同步 receive + `Dispatcher` trait + `ActorRef`/`ActorContext`；
   arctypon 自實作（stage stale 不直接依賴），加 ractor 式穷尽 macro dispatch。
2. **Dispatcher 抽象 = 重放關鍵**：SimDispatcher（確定 tick scheduler）/ KernelDispatcher（OSTD task）/ WasmDispatcher；
   同一 actor 邏輯跨環重放（接 atomr FR-13 + Pony systematic testing）。
3. **mailbox = heapless::spsc / embassy-sync::channel**（no_alloc bounded 確定性 FIFO）；
   優先通道（ractor Signal>Stop>Supervision>Messages）疊於其上。
4. **payload = bytes Buf/BufMut + Bytes**（no_std+alloc POD，跨環）；ActorMessage 序列化走 Buf/BufMut cursor
   （OSTD VmReader/VmWriter 紅線：字節非引用）；state_hash over canonical bytes。
5. **外部化關注點（stage 哲學）**：supervision → watchdog actor（外部）；naming → ego-tree/BTreeMap registry（外部，確定性）；
   networking/placement → Dispatcher（外部）；actor core 極小（minimality，OSTD 共鳴）。
6. **同步 receive 正交 async**：actor step 確定性（無 actor 內 ambient async）；async 僅外部 ask（host sim 側）。
7. **theta 借鏡**：macro 從行為生成 Msg enum（穷尽）；Carl Hewitt Monitor（peer 監督）；ActorRef-as-data（location transparency）。

## 7. 候選 target_cards
1. `bytes_pod_payload`：评估 bytes（no_std+alloc）作 ActorMessage payload buffer + Buf/BufMut ABI（最高優先，實用依賴、跨環）。
2. `nostd_actor_core`：stage 式 Actor/Dispatcher traits + 同步 receive + 穷尽 macro（自實作，設計模板）。
3. `nostd_mailbox`：heapless::spsc / embassy-sync::channel bounded mailbox + 優先通道。
4. `dispatcher_replay_abstraction`：Sim/Kernel/Wasm Dispatcher 同一 actor 邏輯跨環重放。
5. （低優先）`ato_embassy_eval`：searoll/ato + embassy no_alloc runtime 核實（截圖來源）。

## 8. 開放問題
- bytes no_std+alloc 在 OSTD kernel 的整合（alloc 經 OSTD；Bytes refcount atomic 在 kernel 確定性？content 確定 ✓，時序不影響 state_hash）。
- bytes vs 自持 POD：state_hash canonical 序列化是否需自持（不依賴 bytes serde/prost）？Buf/BufMut trait 可自實作於 heapless。
- stage stage_core 源碼（workspace subcrate）確切 trait 簽名 / no_alloc 可行性（README 已夠，源碼待查）。
- heapless::spsc vs embassy-sync::channel：no_alloc bounded 確定性單核語義；多核/中斷安全。
- searoll/ato 真實性/no_std no_alloc 核實（截圖來源，未獨立驗證）。
- theta macro Msg 生成 vs ractor actor-macros：哪種穷尽 macro 模式更適 arctypon StepInput。
- bytes extra-platforms（portable-atomic）MSRV vs kernel nightly-2026-07-21 / crates stable 1.100。

## 9. 參考
- api.github.com/repos/{titanclass/stage,cwahn/theta,tokio-rs/bytes}；stage/theta/bytes README（2026-11-21 核實）。
- 使用者截圖：no_std actor landscape（stage/embassy/heapless::spsc/embassy-sync/ato/prost）。
- 關聯卡：ractor／atomr／ostd_soundness／pony／tree_and_behavior_tree_crates／arctypon_lang_question／rule cards。
- Carl Hewitt Actor Model（theta Monitor 來源）；Akka（stage 靈感）。