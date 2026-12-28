# Research Card：Weight-Space Programming（MIT 研究 + ruv-FANN）

- 日期：2026-11-21
- 狀態：research（含比較表修正；非依賴候選，模式借鑑）
- 來源：bnext.com.tw/article/93114（MIT CSAIL〈Sparks of Weight-Space Programming〉報導，2026-11-19）；
  github.com/ruvnet/ruv-FANN（API + README 全文核實）；使用者提供之三 repo 比較表（部分修正）
- 標籤：weight-space-programming, model-editing, fixed-point, hash-bound-rollback, build-provenance, float-ban
- 授權註記：ruv-FANN **MIT** ✓（可借鑑；credits FANN 社群）。effl-lab/ctrimm 兩 repo 未獨立核實（表來源）。
- 關聯卡：rule_card_determinism（禁浮點）、bak_first（hash-bound rollback）、sansio_webrtc_rs（收束）、
  no_std_actor_primitives（no_std 判準）、ostd_soundness（POD）、envfs（內容定址）。

## 0. ⚠️ 比較表修正（重要）
| Repo | 表稱 no_std | 核實結果 |
|---|---|---|
| ruvnet/ruv-FANN | Yes（marker/core subset） | **marker only**：README 明文 core 仍 std、非支援 bare-metal build。**真 bare-metal = ESP32-C5 定點整數範例**（Q10、零 heap、riscv32imac-unknown-none-elf） |
| effl-lab/Weight-Space-Programming | No（Python/重 CPU-GPU） | 未獨立核實（表來源）；MIT 論文實驗 harness |
| ctrimm/weight-space-programming | No（symbolic eval） | 未獨立核實（表來源）；symbolic WSP 評估 |
→ **ruv-FANN 非 no_std 依賴候選**；可借者為「定點整數推理模式」與「hash-bound 回滾模式」。

## 1. MIT WSP 研究（報導核實）
- 論文：〈Sparks of Weight-Space Programming: LLMs can natively read & write neural network weights〉（MIT CSAIL）。
- (1) **讀**：LLM 不執行模型即可從原始權重推測功能（辨識 4 個遊戲網路；僅中間層權重辨識訓練語言；定位重複模式注意力頭）。
- (2) **改**：零梯度直接編輯——RL 小車改 ~3.5% 權重 → 1024/1024 爬坡成功；Qwen3.5-0.8B 改 ~0.016% →
  MATH-500 7.9→48.1%、GSM8K 13.8→67.1%、IFEval 21→62.3%。
- (3) **寫**：從規則+源碼+架構從零輸出整套權重（無訓練資料/損失/梯度/試玩）；Breakout ~517 分 > PPO 1 億步 ~25；
  Seaquest/Asterix 未全面勝 5 億步。
- (4) 限制自承：規模、分析效率、修改後穩定性與泛化；非訓練替代品。
- 哲學：權重 = 可讀、可寫、可宣告編輯的**工件**（≈ archetype/ectype：baseline checkpoint = 原型，patch = 拓印）。

## 2. ruv-FANN 機制事實（README 核實）
- 定位：Rust/JS/TS/WASM 神經網路 + WSP；inspect activations、edit weights、evaluate candidates、
  train small models、**explicitly promote or roll back revisions**。MIT；399★；pushed 2026-11-20；Rust 99%。
- monorepo：ruv-fann（Rust core 0.2.3，f32/f64 泛型）／ruv-fann-wsp（npm 0.2.0）／core npm 0.3.0／
  wasm 0.1.2／12 toolkit 包 0.1.0／ruv-swarm／neuro-divergent（forecast）／cuda-wasm／opencv-rust／candle+napi 整合。
- **WSP 流程**：Inspect（維度+checkpoint fingerprint+逐層 activation）→ Experiment（ablation patch、
  central-finite-difference sensitivity，非 autograd）→ Propose（**bounded patch 綁定 baseline checkpoint**）→
  Evaluate（baseline/candidate errors vs 自供 cases+thresholds）→ Version（workspace：proposal/promotion/rollback，
  revision 遞增）。**「edit is a proposal until evaluated」**。
- **ruv-fann-wsp-tensor**（Rust lib+CLI）：bounded **F32/F16/BF16** safetensors 編輯；stream private copy；
  **核對精確 baseline hash**；**≤128 replacements**；**hash-bound rollback receipt 恢復 byte-identical 原始**；
  **existing files never overwritten**。
- toolkit：bounded search／holdout gates／**finite-domain invariants**／worker proposals／AgentDB authority／
  Hub+Cloudflare adapters；loop 不呼叫 LLM、不執行生成碼、不發布；worker 非安全沙箱（明言）。
- **ESP32-C5 範例（🎯 arctypon 相容路徑）**：checkpoint → **native fixed-point evidence scorer**；
  輸入 0..1024（1024=1，Q10）；**整數算術、零 heap**；target riscv32imac-unknown-none-elf；
  boot self-test；**host 對跑 1089 cases 差分**（`ruvfann-c5 PASS cases=1089`）；支援權重編輯（model.json 替換）。
- 訓練：backprop/RPROP/Quickprop/Adam/AdamW；AutogradNetwork<f32/f64> + tape；prepare() → immutable snapshot
  （reject non-finite params；hot calls 零配置；workspace per caller）。
- **確定性自覺**：prepared path「preserving each neuron's exact arithmetic order」；SIMD batch 不打亂單樣本加權和；
  「old/new calibration JSON byte-identical」。→ 浮點非確定性之對抗佐證（仍浮點 → 禁入 state_hash）。
- **Rune 凍結建置重放**：釘 source revision+lockfile → freeze plan → **replay** → fresh target 重建；
  digest-bound executable；reject stale source/changed plan/corrupted artifact；Cargo offline。= build provenance。
- MetaHarness：bounded batch-size 搜尋，每 candidate 須重現所有 reference outputs；paired 複測；**不自動套用**。
- 測量紀律：記錄 commit/compiler/CPU/GPU/target/batch/threads/warm-up/tolerance。
- MSRV：core 1.81；swarm 1.89；opencv/napi 1.88；candle adapter  tested 1.99.1。
- features：io/simd/parallel/gpu(WGPU)/webgpu/wasm/**no_std(marker only)**。

## 3. 紅線交叉檢查
| 紅線 | 發現 |
|---|---|
| 確定性 | ⚠️ core f32/f64 → 浮點禁入確定性核心（NN 僅擴展環或定點整數）。✓ ESP32 Q10 整數+零 heap+host/裝置 1089-case 差分 = Fixed<16,16>+重放模式實例。✓ Rune/MetaHarness/calibration byte-identical = 確定性自覺。 |
| 穷尽解构 | —（非 Rust 型別層面）；WSP invariants（finite-domain output constraints）≈ 輸出域窮盡檢查概念。 |
| 擴展安全 | 🎯 **bounded edit（≤128）+ baseline hash + holdout gate + explicit promote/rollback + never overwrite** = 動態擴展（權重 patch）受窄介面+評估門禁約束——與 capability token/Manifest/gate 同構。「edit = proposal until evaluated」。 |
| bak_first | 🎯 hash-bound rollback receipt + byte-identical restore + private copy stream = bak_first 的工件級實例。 |
| no_std | ⚠️ marker only（修正表）；真 bare-metal = 定點範例。非依賴候選。 |
| 授權 | ✓ MIT。 |

## 4. 對 arctypon 的提煉
1. **fixed_point_nn_pattern**：借 ESP32-C5——Q 格式整數推理 actor（零 heap、bare-metal 相容）、
   host/kernel 差分測試（1089-case 模式）；未來擴展環 on-device ML 的唯一合規形態。
2. **hash_bound_artifact_rollback**： generalize wsp-tensor receipt 模式至 arctypon 工件
   （Manifest/state/weight patch）：baseline hash 核對、bounded edits、byte-identical rollback receipt、never overwrite。
3. **proposal_until_evaluated 規則延伸**：AI/agent 對權重或配置的修改 = 提案；評估門禁（獨立 cases+thresholds）
   通過才 promote；rollback 產生新 revision（非覆寫）——接 bak_first + gate.sh 哲學。
4. **build_provenance（Rune 模式）**：釘 revision+lockfile、freeze plan、replay、digest-bound artifact
   → 強化 toolchain 釘版卡（rustup/ostd_api_tour）之重放證據層。
5. **浮點對抗佐證**：ruv-FANN 自保「exact arithmetic order」仍不免浮點風險 → 支持禁浮點紅線；
   NN 輸出若須入 state_hash → 先量化為 Fixed/整數。

## 5. 候選 target_cards
1. `fixed_point_nn_inference`（Q 格式整數推理 + host/kernel 差分；擴展環 ML 合規路徑）。
2. `hash_bound_artifact_rollback`（baseline hash + bounded edit + byte-identical receipt；Manifest/state 通用）。
3. （低優先）`rune_build_provenance`（凍結建置重放證據層）。

## 6. 開放問題
- effl-lab/ctrimm 兩 repo 授權與可複現性（未核實；表來源）。
- ruv-FANN no_std 路線圖（marker → 真 bare-metal？或僅定點範例）。
- Q10（ESP32）vs Fixed<16,16>（arctypon）精度/飽和/捨入對齊。
- safetensors vs arctypon canonical bytes（state_hash 序列化格式取捨）。
- WASM/SIMD 推斷跨 host/kernel 的算術序保證（prepared path 保序，但浮點仍排除於 hash）。
- Rune 可否直接用於 arctypon workspace（Rust-specific；釘 rev+lockfile 重放）。

## 7. 參考
- bnext 93114（MIT CSAIL WSP 報導）；ruvnet/ruv-FANN（API+README，2026-11-21 核實）；
  使用者比較表（已修正 no_std 列）。
- 關聯卡：rule_card_determinism／bak_first／sansio_webrtc_rs／no_std_actor_primitives／ostd_soundness／envfs。
- 原論文：〈Sparks of Weight-Space Programming: LLMs can natively read & write neural network weights〉（MIT CSAIL）。