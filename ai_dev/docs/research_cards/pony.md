# Research Card：Pony / ponyc（actor-model × capabilities-secure × systematic-testing）

- 日期：2026-11-21
- 狀態：research（尚未蒸餾為 target_card）
- 來源：github.com/ponylang/ponyc（README + 近期 commit 全文核實）；ponylang.io；
  github.com/ponylang（org）；SYSTEMATIC_TESTING.md / CONTRIBUTING.md / AGENTS.md（commit 內文）
- 標籤：actor-model, reference-capabilities, capability-security, systematic-testing,
  mutation-testing, agent-tooling, bsd
- 授權註記：**BSD-2-Clause**（完全寬鬆，可自由借鑑代碼與設計）——本系列卡中最寬鬆。
  對比：MoonBit 編譯器 relaxed SSPL／envfs 無授權／OSTD MPL-2.0／typed-path MIT-Apache。
- 關聯卡：ostd_soundness（三環）、moonbit（agent 工具/WASM 對比）、envfs（ambient authority/Nix）、
  rust_1_100、rule cards（determinism/exhaustive/extension）。

## 1. TL;DR
Pony = 與 arctypon 架構最血緣相近的工業語言：actor-model + capabilities-secure +
編譯期數據競爭自由 + 無鎖無原子。**非語言候選**（原生 AOT via LLVM、需 hosted OS、
無 WASM backend）——而是**設計金礦**：systematic testing 是 arctypon-sim 的現成先例；
refcaps 是型別層 capability；Env root capability 驗證 envfs 教訓；exhaustive match +
mutation testing 是 gate.sh 層；agent-server + AGENTS.md 驗證範式；known-couplings
移除是卡片系統元教訓。哲學「Correctness > Performance > Simplicity」、
「compiles should never crash」「nothing implementation-dependent」「no trust-me escape hatch」
——與本專案紅線精神同源。

## 2. 機制事實

### 2.1 語言與型別系統
- actor（`be` behavior = 异步訊息 handler）+ class（同步）；actor 單執行緒處理 mailbox。
- **Reference capabilities**：iso（隔離，可轉移）/trn（過渡）/ref（可變別名）/
  val（不可變，可共享）/box（唯讀）/tag（身份，可傳 actor 引用）。
  編譯期保證無 data race；**無鎖、無原子操作**（「They can't deadlock because they don't exist」）。
- 無 null；無 runtime exception（partial function `?`，錯誤必被捕獲、語義全定義）；
  union/intersection types；trait（結構）+ interface（名義）；**exhaustive match 編譯器強制**。
- 型別安全有數學證明；記憶體安全（無 dangling/overrun）。

### 2.2 Capability security（無 ambient authority）
- stdlib 能力安全：`Env` root capability 由 Main 顯式傳入 actor（Party 範例：
  `new create(env: Env)`）；無 Env 則無 IO。
- net 套件重構為 actor-delegation：user actor 實作 TCPConnectionActor 等 trait，
  持有 connection class 驅動 IO（capability 經 actor 委託傳遞）。

### 2.3 Systematic testing（🎯 確定性先例）
- 「replays one scheduler interleaving from a seed → deterministic and reproducible」。
- **ASIO thread 於 systematic testing 下不啟動**；註冊任何 I/O 事件
  （socket/stdin/process/signal/timer）→ **abort with clear message**
  （外部 I/O 時序無法被 seed 控制）。
- round-robin scheduler；seed 控制交錯。

### 2.4 Mutation testing（gate.sh層候選）
- `--mutate` 儀器化；`--mutate-operators`/`--mutate-scope` 縮範圍；
  `PONY_MUTANT_ID` 運行期激活單點；`.mutants.json` 列所有點（位置/類別/替換）。
- 9 類：aor/bor/ror/sor/uoi/cr/rvr/vcr/amr；`pony-mutate` 自動跑全部 mutant 回報存活；
  Stryker JSON 輸出；source annotation 可選類別（type 設限、method 縮窄、explicit opt-in）。
- **實證**：浮點除法/餘數 8 個 mutant 全存活（NaN/inf/零除，兩種 codegen mode）；
  整數對照組 5 個全被殺 → amr 限整數運算子。
- **exhaustive match 強制實證**：新增 MutantSpawnError 變體，編譯器保證每個 result site 處理。

### 2.5 Runtime / 記憶體
- C runtime（libponyrt）；**pool-arena allocator**（新）：per-thread arena 8MiB，
  shared 256MiB region 以單 CAS carve；**region 永不 unmap**（lock-free walk 安全）；
  實體頁歸還 OS、位址空間保留；per-size-class thread cache；
  **cross-thread free 以 run 批次送入 owner inbox（atomic head pointer）**；
  suspend-and-drain：idle thread timed tick（10ms 倍增至 500ms cap）drain inbox；
  `--ponymemoryprofile` 十級 cache/retention；舊 pool 保留（use=pool_classic）。
- GC：per-actor heap + 跨 actor 延遲分散式引用計數（ORCA；文獻知識，本次未直接核實，見 §6）。

### 2.6 編譯 / 平台 / 版本
- 原生 AOT via vendored LLVM；CMake build；per-package codegen + LTO
  （--fat-lto/--thin-lto，lld，libponylto ThinLTO plugin，HeapToStack 移至 link-time）；
  peak memory ∝ 最大 package（非整程式）→ 32-bit RPi4 可編譯。
- 平台：Linux（amd64/arm64 released；i386/riscv64 tested；arm32 best-effort；**kernel≥5.3**
  pidfd_open）、macOS、Windows（**≥11/2022 build 20348** readiness API）、BSDs tested。
- **無 WASM backend**（官方未列；native-only 定位）→ 非 no_std、非 kernel/插件候選。
- 語言組成：Pony 53.6% / C 24.3%（runtime）/ C++ 14%；自舉程度待查。
- **pre-1.0：0.78.2（2026-11-12）**，169 releases，10006 commits，209 contributors，
  6.2k★；semi-regular breaking changes；宣稱生產環境使用中。
- Nix flake（nix build .#ponyc / nix develop；CI 用 host Nix 非 Docker 避 AppArmor）；
  process test fixture 改運行期解析工具路徑（NixOS 無 /bin/sleep、/bin/pwd）→ **envfs 交叉點**。

### 2.7 Agent 工具鏈（範式驗證）
- **pony-agent-server**：AI coding agent 的型別查詢伺服器，JSON-per-line stdin/stdout：
  inspect/scope/exports/type_api（at a capability）/check（subtype）/implementors/errors/reload/status。
- `.agents/skills` + `.claude/skills` 共享 Codex（「without separate client copies」）。
- **AGENTS.md canonical，CLAUDE.md 用 @AGENTS.md import**（跨工具標準）。
- rationale-heavy commit messages（與 MoonBit core、本專案同構）。

## 3. 紅線交叉檢查
| 紅線 | 發現 |
|---|---|
| 確定性 | 🎯 **systematic testing = (seed)→reproducible interleaving 現成先例**；ambient I/O 於 replay 模式 abort → arctypon-sim 應鏡像（禁 std::time/真實 IO，違者 abort with clear message）。浮點 mutation 全存活 → 整數-only 核心更易驗證。 |
| 穷尽解构 | ✓ **編譯器強制 exhaustive match**（MutantSpawnError 實證）；無 trust-me escape hatch → 比 Rust（允許 `_`）更強，與 MoonBit 同級。 |
| 擴展安全 | ✓ **Env root capability + 無 ambient authority** = envfs 教訓的語言級正解；refcaps = 型別層 capability（iso 轉移/val 共享/tag 身份）→ arctypon 安全環 typestate 提取。 |
| RAPx / gate | mutation testing（pony-mutate/Stryker）= RAPx UAF/MLeak 之外的**第三驗證層**候選；exhaustive match 強制 = 編譯期紅線工具化。 |
| bak_first | pre-1.0 breaking changes（terminology package→module/module→file 實例）→ 釘版；升級=原子多檔事件。 |

## 4. 對 arctypon 的提煉
1. **systematic_testing_sim**：arctypon-sim 採 seed-replayed scheduler interleaving；
   replay 模式下 ambient I/O 註冊即 abort（Pony ASIO 模式）。直接對齊確定性紅線。
2. **typestate_capability**：安全環用 Rust typestate/sealed trait 編譯期化 capability
    grant（借鏡 iso/val/box/tag），補強運行期 capability_token；Dispatcher 查表仍驗 token（縱深）。
3. **mutation_gate_layer**：gate.sh 加 mutation testing（整數運算子優先；浮點等價 mutant 問題）；
   Stryker JSON 機器可讀輸出（對齊 agent_tooling）。
4. **agent_type_server**：arctypon 版 pony-agent-server——JSON-per-line 查詢
   Manifest/capability/型別資訊供 coding agent；skills 包跨工具共享（AGENTS.md canonical）。
5. **🧠 card_system_refinement（元教訓）**：Pony known-couplings 目錄因熵增被移除
   （「a directory that accepts files gets files」）→ **不變量/耦合文檔寫在程式碼現場註釋，
   卡片只留 workflow/規則/知識**。精煉 AGENTS.md：explain_cards 記模塊知識，
   但「改 A 壞 B」的耦合應在 A/B 程式碼註釋互指，非獨立耦合卡目錄。
6. **allocator_inbox_pattern**：cross-thread free 以 run 批次送 owner inbox + suspend-and-drain
   → actor-runtime 記憶體回收的訊息化模式（arctypon kernel allocator 借鏡；region 永不 unmap
   保 lock-free walk 安全 ≈ OSTD typed frame 哲學）。

## 5. 候選 target_cards
1. `systematic_testing_sim`（最高優先，直接對齊確定性紅線，有工業先例）。
2. `typestate_capability`（安全環編譯期 capability）。
3. `mutation_gate_layer`（gate.sh 第三驗證層）。
4. `agent_type_server` + `card_system_refinement`（工具鏈 + 範式精煉）。
5. （低優先）`allocator_inbox_pattern`。

## 6. 開放問題
- ORCA GC 細節（per-actor cycle detection、跨 actor 延遲 refcount）本次未直接核實 → 查 tutorial/literature。
- 編譯器自舉程度（Pony 53.6% 中編譯器 vs stdlib 佔比；src/ 殘留 C reach.c/codegen.c 角色）。
- refcaps → Rust typestate 的可表達性邊界（Rust 無 iso/trn 原生語義，需 phantom type + sealed trait 編碼；哪些能力可編譯期化、哪些須留運行期）。
- systematic testing seed 機制細節（scheduler 交錯如何枚舉/重放；與 arctypon-sim tick 模型對接）。
- mutation testing 整合成本（Rust 側等價工具：mutants.rs？cargo-mutants？與 gate.sh/RAPx 互補）。
- Pony 無 WASM 確認（是否有實驗性 backend）；若無則設計靈感定位不變。
- pool-arena allocator 的 region-never-unmap 在 no_std kernel 的適用性（位址空間有限）。

## 7. 參考
- github.com/ponylang/ponyc（README/commit/SYSTEMATIC_TESTING.md/CONTRIBUTING.md/AGENTS.md）；
  ponylang.io；github.com/ponylang（org，2026-11-21 核實）。
- 關聯卡：ostd_soundness／moonbit／envfs／rust_1_100／rule cards。
- ORCA 文獻（待核實）：Clebsch et al., "ORCA: GC for a Message Passing Language"。