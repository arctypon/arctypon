# Dev Card：為什麼再造一個作業系統（arctypon 的動機陳述）

- 日期：2026-11-23
- 類型：dev_card（動機/定位卡；回答 "why build another OS"）
- 來源：github.com/ErzenXz/GenOS（README "Why build another operating system" 全節，
  2026-11-23 核實）
- 標籤：motivation, design-philosophy, honest-scope, benchmark-ethics, capability-generation
- 授權註記：GenOS ✓ MIT（僅參考哲學，不複製代碼）
- 關聯卡：what_is_arctypon／why_made_arctypon／arctypon_nonos_kernel_design／
  rule_card_determinism／rule_card_extension_safety／why_ai_dev_need_many_rules

## 0. 直接結論

**GenOS 的七原則是「誠實 hobby OS」的共識紀律；arctypon 接受全部七條，並追加三條獨有立場。**

> 主流系統解決的是「相容於模糊現在」的問題；
> arctypon 解決的是「狀態轉換可重現為真」的問題。

## 1. GenOS 事實核實

| 維度 | 值 |
|---|---|
| Stars / Forks | 2 / 0（hobby，實驗階段） |
| 建立 / push | 2026-07-15 / 2026-10-13 |
| 授權 | MIT |
| 架構 | 自有 UEFI bootloader → no_std **monolithic** kernel → Ring 3（INIT/SHELL.ELF） |
| 版本 | 0.56 experimental；單核；Rust 1.97 pinned |
| 自我宣告 | 不適合生產/機密/日驅；「narrow experiment described as narrow experiment」 |

## 2. 七原則 → arctypon 對照

| # | GenOS 原則（原文要旨） | arctypon 對應 | 錨點 |
|---|---|---|---|
| 1 | **Small before clever**：每個子系統必須為複雜度辯護 | core 環 TCB 極小化（~10K LOC 目標） | ostd_soundness |
| 2 | **One coherent product**：kernel/userspace/tools 共同演進 | 三環 + cargo-arctypon + 卡片 SOP 同倉演進 | AGENTS.md |
| 3 | **Explicit authority**：PID/path/port/slot 本身不授予權限 | 每個 ActorMessage 攜帶 capability_token | rule_card_extension_safety |
| 4 | **Transactional failure**：部分建構/修改必須乾淨回滾 | Manifest 原子性（bytes 參與 state_hash，可回滾） | extension_safety §2 |
| 5 | **Measured performance**：「快」需要可重現數字 | tick-based 度量 + 重放逐位元 + bench 倫理（§4） | rule_card_determinism |
| 6 | **Understandable internals**：貢獻者能從 entry 追到 cleanup | explain_cards 界定檔案/crate 邊界 | why_ai_dev_need_many_rules |
| 7 | **Honest scope**：窄實驗就描述為窄實驗 | research/dev 卡標註核實狀態；log_cards 記踩坑 | 本倉 SOP |

**收斂證據**：七條中六條直接命中 arctypon 既有紅線——獨立專案收斂到同一紀律，
證明規則體系非過度工程。

## 3. arctypon 追加的三條「為什麼」（GenOS 沒有）

8. **Determinism as product**：same (seed, inputs) → same state_hash，host 與 kernel
   建置逐位元相同。確定性不是可後裝的特性——Linux/GenOS 把 time/rand/hash-order
   當 ambient，arctypon 把它們當**輸入**（tick/seed/manifest）。
9. **Verifiable state**：state_hash 是密碼學對象；STARK attestation 路線圖讓
   「這次轉換合法」可被第三方驗證，而非僅可重放。
10. **Actor-native**：一等公民是 message-passing actor（typed path + 路由固化），
    不是 process 的別名；Placement 在啟動時解析為靜態表，Dispatcher 只查表。

**一句話立場**：GenOS 競爭「one published metric and one proven contract at a time」；
arctypon 競爭「one replayed state_hash and one attested transition at a time」。

## 4. 可借鑒的三個紀律模式

### 4.1 Generation-safe capabilities（防 stale/ABA）
GenOS：file/dir/endpoint/socket capabilities 帶 generation；
「exact asynchronous request identity and stale-completion rejection」。
→ arctypon capability_token 增加 `generation: u32`：revoke = generation++，
舊 token 出示即拒（對應 NØNOS revocation epoch，雙源驗證同一設計）。

### 4.2 Benchmark ethics policy（直接採納為 bench 門禁政策）
GenOS 比較政策五條：pin 雙方配置／同硬體或同 VM 定義／公開 workload 與 raw samples／
報告 variance 與失敗／聲明影響結果的缺失功能。
→ `gate.sh bench` 產物必須含此五項，否則視為無效數字。

### 4.3 Fail-closed emergency console
GenOS：Ring 0 緊急 console 僅限診斷與電源控制，fail-closed。
→ arctypon core 環診斷路徑：任何驗證失敗 → 只讀診斷 + halt，禁 fallback 執行。

## 5. 與 GenOS 的差異（誠實範圍）

| 維度 | GenOS | arctypon |
|---|---|---|
| Kernel 形態 | monolithic（契約建立期刻意） | core 極小 + host 環服務（microkernel 傾向） |
| 確定性 | 無要求（通用 OS） | **產品本身** |
| 執行單位 | Ring 3 process | actor（三環 + WASM guest） |
| 驗證 | 83 checks on main + ADR | gate.sh + 重放門禁 + 形式化路線圖 |
| 成熟度 | 2 stars、單核、實驗 | 設計期（卡片驅動） |

## 6. 紅線交叉檢查
- 確定性：§3.8 為本卡核心；bench 倫理（§4.2）確保度量本身可重放。
- 穷尽解构：generation 拒收路徑顯式錯誤 enum（StaleGeneration），禁 `_ =>`。
- 擴展安全：§4.1 generation 即 revoke 機制的一部分。
- bak_first：本卡為新增，無舊檔；改寫時先備份。

## 7. 候選 target_cards
1. `capability_generation_counters`：token 加 generation + stale 拒收。
2. `benchmark_ethics_policy`：gate.sh bench 五項產物規範。
3. `fail_closed_diagnostic_console`：core 環診斷路徑設計。
4. `arctypon_why_statement_public`：將 §0+§3 精煉為對外 README 段落。

## 8. 開放問題
- 對外陳述是否點名對照（GenOS 點名 Linux/Windows/macOS/BSD）？傾向：點名「相容型系統」類別而不點名產品。
- generation 寬度與 wraparound 政策（u32 + wrap = 全域 revoke？）。
- 首發公開度量選哪些？候選：replay throughput（ticks/s）、state_hash cost（ns/tick）、cold spawn（tick 數）。

## 9. 參考
- GenOS README（2026-11-23 抓取）：七原則、benchmark 政策、ADR 紀律、83 checks。
- 關聯卡：what_is_arctypon／why_made_arctypon／arctypon_nonos_kernel_design／
  nonos_microkernel（revocation epoch 雙源）／rule_card_determinism。
  