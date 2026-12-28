# Research Card：arctypon-lang 之問——需要新語言嗎？

- 日期：2026-11-21
- 狀態：research（決策卡；尚未蒸餾為 target_card）
- 來源：github.com/eunomia-bpf/wasm-bpf；github.com/rhaiscript/rhai（README + Cargo.toml 全 feature 核實）；
  github.com/eunomia-bpf/KEN（= Kgent，eBPF'24 paper）
- 標籤：dsl, rhai, wasm, ebpf, symbolic-execution, determinism, profile-not-compiler
- 授權註記：wasm-bpf MIT；Rhai MIT/Apache-2.0；KEN MIT——全部寬鬆，可自由借鑑/引入。
- 關聯卡：ostd_soundness（三環/POD）、moonbit（WASM 環語言）、pony（systematic testing/typestate）、
  envfs（內容定址）、rust_1_100（wasip1/p3）、rule cards（determinism/exhaustive/extension/Klee）。

## 0. 直接回答
**不需要新語言（新編譯器）。需要的是把 `arctypon-lang` 定義為「profile + ABI 契約」：**
一個 Manifest 聲明、capability 檢查、確定性子集的行為規格，可用受限 Rhai（→Grain bytecode）
或 Rust→WASM 編寫，經符號執行（Kgent 式）+ differential replay（Pony/Rhai-Grain 式）+
fuel/termination（eBPF 式）驗證。**「arctypon-lang」是 configuration/contract，不是 grammar/compiler。**

理由（對齊本專案紅線與前卡）：
1. TCB 最小化（OSTD soundness）：新編譯器 = 新 unsafe TCB，遠超 OSTD 29K 行；Rhai「relatively little unsafe」+ passes Miri。
2. gate 覆蓋（RAPx）：RAPx/clippy 僅 Rust（MIR）；新語言失去 UAF/MLeak 驗證。
3. AI 幻覺抑制（why_ai_dev_need_many_rules）：Rust/Rhai/WASM 有訓練語料；bespoke 語言零語料 → 幻覺最大化。
   Kgent 實證：即使 eBPF（已知語言）也需符號執行才達 80% 正確；新語言更糟。
4. 前車之鑑：Pony 10+ 年/10006 commits/209 contributors 仍 pre-1.0（0.78.2）；
   MoonBit 3 年/全職團隊仍 pre-1.0（0.10.19）。新語言是多年團隊工程，與小型 kernel 專案不相容。
5. Rhai 明文「For those who actually want their own language」→ DSL 限制 + 自訂語法/運算子
   =  bespoke 語言*表面*，無需 bespoke 編譯器。

## 1. 用戶 sketch 的正確解讀：是「層」，不是「單一語言」
| sketch 元素 | 在 arctypon 的角色 | 歸屬層 |
|---|---|---|
| rust | 核心環語言（OSTD safe Rust，deny unsafe） | 核心 |
| actor model（async message passing） | 運行期架構（ActorMessage/Dispatcher），非語言特性 | 核心運行期 |
| ebpf（event-driven） | 架構靈感：hook 附着 + verifier 終止保證 + helper ABI + maps；非運行期依賴（OSTD 非 Linux，無 eBPF VM） | 驗證紀律 |
| wasm（portable binary） | 擴展環邊界（三環模型既有） | 擴展 |
| rhai（embedded scripting） | 微行為 DSL 候選（受限 profile → Grain bytecode） | 擴展/微行為 |
→ arctypon-lang = 綁定這些層的契約，不是把它們熔成新文法。

## 2. 三個來源的機制事實

### 2.1 wasm-bpf（MIT，452★，Rust 43.7%/C++ 26.6%）
- 架構：**userspace control plane 在 Wasm sandbox + kernel data plane 在 Linux eBPF VM**（分離）。
- host runtime：C++ on libbpf + **WAMR**（interpreter，minimal 1.5MB）；Rust（wasm-bpf-rs 0.2.2）on **Wasmtime**（JIT）。
- guest：libbpf-wasm header-only lib；bpftool 產生 skeleton + **C struct 定義供 host/guest 零序列化 shared-memory 傳資**。
- eBPF 以 C/C++/Rust/Go 寫 → compile to wasm；compiled module ~90K；maps 雙向通訊；ring/perf buffer polling；動態 load/attach/detach。
- 已提案 **wasi-bpf**（WASI issue）；Rust examples 改 wasm32-wasip1 + WAMR ref types（2026-03）。
- Nix flake；近期 fix：crates.io 對 curl UA 回 403 → static.crates.io（供應鏈基礎設施_note）。
- **提煉**：control/data plane 分離 + shared-memory POD ABI（= OSTD VmReader/VmWriter 紅線）；
  kernel 內選 **interpreter-class（WAMR）非 JIT**（JIT codegen 變異不利重放確定性 + no_std + 小 TCB）。

### 2.2 Rhai（MIT/Apache-2.0，1.27.0 @ 2026-10-21，5.8k★，used by 3.2K，MSRV 1.66）
- 嵌入式指令碼 + 評估引擎；**all Rust targets incl WASM + no-std**；動態型別，JS+Rust 語法。
- 效能：AST walker 1M iterations/0.14s；**Grain bytecode VM ~1.8-2×**（`grain` feature，已非实验性）。
- 沙箱：**Don't Panic guarantee**（any panic is a bug）；immutable engine 不得_mutate host；
  rugged（防 stack-overflow/oversized/runaway）；**progress tracking + 手動終止**；**passes Miri**。
- DSL 模式：禁 looping、外科式禁關鍵字/運算子、自訂運算子/語法。
- **Cargo.toml feature 核實（確定性關鍵）**：
  - `default = ["std", "ahash/runtime-rng"]` → **運行期隨機 hash seed（紅線 ✗）**。
  - `std` → ahash/compile-time-rng（**每建置 seed 不同 → host/kernel 分歧**）。
  - `no_float` ✓ 禁浮點；`no_time` ✓ 禁時間戳；`no_object` ✓ 移除 object map（HashMap 迭代消失）；
    `no_index` 禁 array/indexing；`only_i64` ✓ 純 i64；`no_module`/`no_closure`/`no_function`/`no_custom_syntax`。
  - **`no_ast`（implies no_optimize）+ `grain` = 純 bytecode VM，無 parser/AST/tokenizer/optimizer**；
    `grain-compile`（script→bytecode transpiler）/`grain-dump`（disassembler）。
  - `no_std = [no-std-compat, num-traits/libm, core-error, libm, hashbrown, no_time]` → **nightly-only**；用 hashbrown（HashMap）。
  - `unchecked` = 禁所有安全檢查（**arctypon 絕不用**——沙箱限制是擴展安全層）。
  - `decimal`（rust_decimal，no_float 下作系統浮點替代）；`f32_float`；`sync`；`compact_str`（取代 unmaintained smartstring）。
  - deps：ahash 0.8.4（compile-time-rng）、num-traits、once_cell（portable-atomic）、bitflags、smartstring、smallvec、thin-vec、rhai_codegen 3.3.0。
  - WASM target dep：**web-time**（std::time::Instant 的 WASM 實作）→ no_time 移除。
  - `[patch.crates-io] rustyline = git schungx/rustyline v15_fake`（供應鏈_note）。
- **Grain differential harness**：VM vs walker 比對 value/error variant/error position/leftover scope + residual census + corpus；
  `grain_allocation_efficiency` test 用 counting global allocator（單執行緒，跨執行緒分配會污染計數）。
- **AGENTS.md + RHAI-CHEATSHEET.md + 「improve Rhai guidance for AI agents」（2026-11-02）+ Claude 共同署名 Grain commit** → agent-native 範式第四驗證。

### 2.3 KEN = Kgent（MIT，43★，eBPF'24 ACM SIGCOMM workshop paper）
- **Natural Language → eBPF** LLM agent；program comprehension + **symbolic execution（z3 specs：helper_spec.json/kprobe_spec.json）** + feedback loops 確保語義等價。
- 80% 正確率（2.67× GPT-4 baseline）；極少 false positive（verifies correct 但語義錯）。
- repo = 評估 code（C 68.9%/SMT 1.5%/LLVM 1.1%）；實用工具 = GPTtrace；近期 dependabot：langchain 0.0.244→0.3.30 清 18 advisories（4 critical）。
- **提煉**：z3 helper specs = **形式化 ABI 契約**；符號執行驗證 LLM 產物 = **AI 幻覺抑制的工業先例**，
  與本專案 rule_card_extension_safety 的 Klee 同源 → arctypon 把 capability ABI/StepInput schema 寫成 SMT 契約，
  符號執行驗證 AI 生成的 Rhai/WASM 行為後才准入。

## 3. 紅線交叉檢查
| 紅線 | 發現 |
|---|---|
| 確定性 | Rhai default runtime-rng ✗；受限组合 `no_float+no_time+no_object+only_i64+grain+no_ast` → 整數-only、無 map 迭代、無時間、無浮點、純 bytecode = **候選確定性 DSL**。⚠️ no_std nightly-only vs crates/ stable 1.100 → 受限子集消除 std/no_std divergence 來源（libm/hashbrown/time），但**須 differential replay 證明 host(std)/kernel(no_std) 等價**。⚠️ ahash 仍用於內部 function dispatch hash → 审计是否有迭代順序依賴（no_object/no_module 後主要用戶可見 HashMap 已消失）。Fixed<16,16> 自訂型別與 no_object 衝突 → 腳本用 i64 scaled integer + 註冊 native Rust fixed-point ops（ABI 邊