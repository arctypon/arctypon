# Research Card：Sans-I/O（webrtc-rs/sansio + webrtc-rs org）——確定性架構的工業命名

- 日期：2026-11-21
- 狀態：research（收束卡；含實用跨環依賴候選 sansio）
- 來源：webrtc-rs/sansio README + **src/lib.rs 完整源碼核實**；webrtc-rs org 頁面；
  api.github.com/repos/webrtc-rs/{sansio,rtc,webrtc,sfu,signaling,apprtc}；使用者 monorepo 截圖
- 標籤：sans-io, protocol-trait, no_std, zero-dep, deterministic, tick-time, push-pull, caller-owns-io, submodule-workflow
- 授權註記：**MIT/Apache-2.0 dual**（org 明文；sansio README dual badge）→ 寬鬆，可依賴/vendor。
- 關聯卡：**全部前卡收斂於此**——stage（同步 receive）、atomr（FR-13 重放）、pony（systematic testing）、
  ostd_soundness（mechanism/policy）、no_std_actor_primitives（bytes/heapless）、ractor（穷尽 macro）、rule cards。

## 0. 核心結論（收束）
**Sans-I/O 是 arctypon 整個確定性架構的命名模式**：協議/actor 核心 = 純狀態機（無 socket/thread/clock），
caller（Dispatcher）擁有全部 I/O 與時間。webrtc-rs org 明文此哲學 buys「deterministic tests without a network」。
`sansio::Protocol` trait（no_std、零依賴、type Time=u64、push-pull）= **arctypon actor step 介面的直接模板**，
且是繼 bytes 後第二個**實用跨環依賴候選**。前面所有設計參考在此統一為一個命名模式 + 一個具体 trait。

## 1. 🎯 webrtc-rs org 哲學（org 頁面原文核實）
> "Our cores are **Sans-I/O**: pure state machines with **no sockets, no threads, and no clock of their own**.
> **The caller owns all I/O.** That buys **deterministic tests without a network**, an async layer that
> isn't welded to one runtime, and — a media server built from the very same trait."
- 全生態 dual MIT/Apache-2.0；全部獨立發布 crates.io。
- 專案層級：**sansio**（Protocol trait 地基）→ **rtc**（Sans-I/O WebRTC core，15 rtc-* crates）→
  **webrtc**（async runtime-agnostic PeerConnection，5189★）/ **sfu**（Sans-I/O SFU，84★）/
  **signaling**（Sans-I/O signaling）→ **apprtc**（P2P/SFU server，appr.tc，自動 P2P↔SFU 升降級）。
- **同一 sans-I/O core 驅動 async client（webrtc）與 media server（sfu）** → arctypon 同一 actor core 驅動 sim/kernel/WASM。
- 商業贊助：Recall.ai（gold）/ Stream / ChannelTalk（silver）→ 成熟可信。
- 活躍：rtc pushed 2026-11-11、webrtc 2026-11-07；sansio 2026-07-14（44★，2025-11 建立）。

## 2. 🎯 sansio::Protocol trait（src/lib.rs 源碼核實）
```rust
#![no_std]
extern crate alloc;            // Box blanket impl 用；trait 本身可不依賴 alloc
// 零依賴（"No dependencies, minimal footprint"）

pub trait Protocol<Rin, Win, Ein> {
    type Rout; type Wout; type Eout; type Error;
    type Time;   // 🎯 完全泛型：u64 ticks / i64 ms / Instant / ()（無 timeout）

    // Push API（caller 餵輸入）
    fn handle_read(&mut self, msg: Rin) -> Result<(), Self::Error>;
    fn handle_write(&mut self, msg: Win) -> Result<(), Self::Error>;
    fn handle_event(&mut self, evt: Ein) -> Result<(), Self::Error> { Ok(()) }       // default no-op
    fn handle_timeout(&mut self, now: Self::Time) -> Result<(), Self::Error> { Ok(()) } // default no-op

    // Pull API（caller 取輸出）
    fn poll_read(&mut self) -> Option<Self::Rout>;
    fn poll_write(&mut self) -> Option<Self::Wout>;
    fn poll_event(&mut self) -> Option<Self::Eout> { None }        // default
    fn poll_timeout(&mut self) -> Option<Self::Time> { None }      // 🎯 回報下次 deadline

    fn close(&mut self) -> Result<(), Self::Error> { Ok(()) }      // default
}
// blanket impl：&mut P、Box<P>（dyn 動態 dispatch）；可組合（LoggingWrapper<P> 範例，繼承 Time）
```
- **`type Time = u64`（embedded tick）= arctypon `tick: u64`**；caller 提供 `now`，protocol 從不讀 ambient clock。
- **`handle_timeout(now)` + `poll_timeout()` = 確定性 tick 排程介面**：
  SimDispatcher：`poll_timeout` 取 deadline → 推進 tick 到 deadline → `handle_timeout(now)`。無 wall clock。
- **push-pull 純狀態機**：輸入 handle_* → 輸出 poll_*，無 I/O side effect → (seed,inputs)→state_hash 重放。
- **no_std by default + 零依賴** → kernel/embedded/WASM/sync/async 皆可（README 明文 portability）。
- **測試 trivial**：push inputs → assert pulled outputs，無需 mock socket/runtime（= arctypon 重放測試）。
- **組合**：wrapper protocol 委派 inner、繼承 Time → 協議層堆疊（arctypon capability-check wrapper → behavior core）。
- sansio = "1"（crates.io 1.x）；44★；MIT/Apache-2.0。

## 3. monorepo + Git submodule 工作流（截圖 + org 核實）
- 每專案獨立 crate/app 開發發布；依賴未發布變更的專案用 **Git submodule**（不等 crates.io）。
- `apprtc ⊃ [signaling(signaling-proto), sfu]`；`webrtc ⊃ [rtc ⊃ 15 rtc-*]`
  （crypto/datachannel/dtls/ice/interceptor/mdns/media/rtcp/rtp/sctp/sdp/shared/srtp/stun/turn）。
- 對在開發中的 crate 建置測試，同時保留獨立 repo/versioning/release/crates.io；
  已發布消費者用 crates.io 版本；submodule = 跨 repo 變更 + 整合測試的開發工作流。
- → **arctypon crates/ 佈局參考**：arctypon-abi/core/sim 跨 crate 開發用 submodule/path dep，
  獨立版本發布；bak_first + 原子 bump（接 atomr xtask bump / ractor_actors dep-tracker）。
- rtc 15-crate = **有原則的協議分層**（每層一 crate），非 atomr 25-crate 廣度追逐（minimality 判準：按層分，非按功能堆）。

## 4. 紅線交叉檢查（最強對齊）
| 紅線 | 發現 |
|---|---|
| 確定性 | 🎯🎯🎯 **trait 形狀強制**：no_std + 無 I/O + type Time=u64（caller 給 now）+ push-pull 純狀態機 + org 明文「deterministic tests without a network」。紅線不再是規約，是 trait contract。 |
| 穷尽解构 | ⚠️ handle_event/timeout/close **default no-op** → arctypon 應把關鍵 handler 設 **required**（禁靜默 no-op，強制實作）；poll_* Option 顯式；Error 關聯型別顯式；message match 加 ractor 式穷尽 macro。 |
| 擴展安全 | 🎯 **core 依 trait 形狀無 I/O 存取 → 結構上不可能 ambient authority**（envfs /proc 偵探教訓被根治）；capability 驗證在 shell（Dispatcher 餵輸入前驗 token）。 |
| no_std / minimality | 🎯 no_std by default + **零依賴 + 單一 trait**（OSTD minimality 共鳴）；alloc 僅 Box blanket（可不用）。 |
| 授權 | ✓ MIT/Apache-2.0 dual；可依賴或 vendor 極小 trait。 |
| 跨環重放 | 🎯 「same code in sync/async/embedded/WASM」= sim/kernel/WASM 同一 core；type Time=u64 兩環一致。 |

## 5. 對 arctypon 的提煉（收束合成）
1. **actor step 介面 = sansio::Protocol 变體**：handle_read=receive StepInput；poll_write=outgoing ActorMessage；
   handle_event=capability/supervision 事件；handle_timeout(now:u64)=tick step；poll_timeout=next deadline。
   arctypon 可統一 read/write 為 message 導向（handle_message/poll_message），保留 push-pull + Time 抽象。
2. **Dispatcher = I/O shell（caller owns I/O + time）**：SimDispatcher（確定 tick：poll_timeout→advance→handle_timeout）/
   KernelDispatcher（OSTD task）/ WasmDispatcher；同一 actor core 跨環重放（接 atomr FR-13 + Pony systematic testing）。
3. **確定性紅線 = trait contract**：actor core no_std + 無 ambient I/O/time（type Time=u64 caller 給）→ 紅線由形狀強制。
4. **capability 邊界在 shell**：core 無 I/O 存取（結構性無 ambient authority）；Dispatcher 驗 capability_token 後餵輸入。
5. **實用依賴候選 #2**：sansio（no_std+零依賴+MIT/Apache+1.x）跨環；或 vendor 極小 trait（自訂 required handlers + message 導向）。
6. **穷尽 macro 疊加**：sansio default no-op → arctypon 關鍵 handler required + ractor 式穷尽 dispatch macro。
7. **crates/ 工作流**：submodule/path-dep 跨 crate 開發 + 獨立 versioning/crates.io 發布 + bak_first 原子 bump。
8. **協議分層模組化**：rtc 15-crate 按層分（principled）；arctypon 按 abi/core/sim/registry 分，非廣度堆疊。

## 6. 與前卡的收束對照
| 前卡 | 在 Sans-I/O 下的統一 |
|---|---|
| stage「actors orthogonal to async」| sans-I/O core 同步 push-pull，async 在 shell |
| atomr FR-13 SeededRng/ReplayHarness | sans-I/O「deterministic tests without network」+ caller owns scheduling |
| Pony systematic testing（seed interleaving）| caller（Dispatcher）owns scheduling，core 純狀態機 |
| OSTD mechanism/policy 分離 | sans-I/O core（mechanism）/ I/O shell（policy）分離 |
| no_std_actor_primitives（bytes/heapless）| sansio core + bytes payload + heapless mailbox = 完整 no_std 堆疊 |
| ractor 穷尽 macro | 疊於 sansio handle_message（required + exhaustive）|
| arctypon tick:u64 / (seed,inputs)→state_hash | sansio type Time=u64 / push-pull 重放 |

## 7. 候選 target_cards
1. `sansio_actor_trait`：arctypon actor step 介面（sansio::Protocol 变體，message 導向，required handlers，type Time=u64）（最高優先，收束全部前卡）。
2. `dispatcher_io_shell`：Sim/Kernel/Wasm Dispatcher（caller owns I/O+time，poll_timeout→advance tick→handle_timeout，capability 驗證）。
3. `sansio_dependency_eval`：直接依賴 sansio vs vendor 极小 trait（no_std 跨環；required-handler 客製）。
4. `crates_submodule_workflow`：crates/ 跨 crate submodule/path-dep 開發 + 獨立發布 + bak_first bump。
5. （低優先）`protocol_layer_modularity`：rtc 式按層分 crate 原則。

## 8. 開放問題
- sansio 直接依賴 vs vendor：trait 極小（~100 行），vendor 可客製 required handlers/message 導向；依賴则跟上游演進。
- read/write/event/timeout 四分裂 vs arctypon message 導向統一：映射取捨（actor 非協議，可能簡化為 handle_message/poll_message + handle_timeout）。
- sansio default no-op handlers vs 穷尽紅線：哪些 required（message/timeout）、哪些可 default（close）。
- type Time=u64 的 deadline 算術（overflow/wrap）→ 確定性 tick 邊界（接 Fixed/整數紅線）。
- sansio Box blanket impl 的 alloc 依賴在 no_alloc kernel 早期啟動的回避（只用 &mut P，不用 Box）。
- rtc 15-crate 哪些協議層可借鑑分層原則（arctypon 非 WebRTC，但 abi/core/sim/registry 分層同構）。
- sansio 1.x 穩定度/MSRV vs kernel nightly-2026-07-21 / crates stable 1.100。

## 9. 參考
- webrtc-rs/sansio README + src/lib.rs（Protocol trait 源碼，2026-11-21 核實）；webrtc-rs org 頁面（哲學原文）；
  api.github.com/repos/webrtc-rs/*；使用者 monorepo 截圖。
- 關聯卡：stage／atomr／pony／ostd_soundness／no_std_actor_primitives／ractor／rule cards（全部收斂）。
- Sans-I/O 模式淵源：Nathaniel J. Smith（trio）/ hyper http / h2 / quinn-proto（sans-I/O 先例）。