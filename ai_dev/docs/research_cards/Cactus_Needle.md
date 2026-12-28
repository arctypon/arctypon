# Research Card: Cactus Needle 架構模式（Actor 系統轉移靈感）

- **日期**：2026-11-22
- **類型**：research_card（架構模式深度研究；專注可轉移至 actor 系統的設計）
- **來源**：cactuscompute.com/blog 完整 13 篇（intelligence-ladders、hadamard-mlp、engram、attention-value-width、cact-format、structured-extraction、needle-confidence、finetuning-needle、designing-tools、needle-python-docs、porting-needle、needle-supported-devices）、raspberrypi.com 官方報導（Eben Upton 推薦）
- **標籤**：intelligence-ladders、conditional-memory、confidence-routing、grammar-constraints、edge-llm、capability-tiers
- **關聯卡**：actor_identity_types（已引用 Needle grammar constraints）、zk_ecosystem、arctypon_nonos_kernel_design

## 0. 核心發現（TL;DR）

Cactus Needle 是 14–29MB 的邊緣 tool-calling LLM 家族，但它的**架構模式**對 arctypon 的 actor 模型有四個高度轉移價值的設計哲學：

1. **🎯 Intelligence Ladders（智能階梯）**：一次訓練，任意深度部署（2–20 層）。→ **Actor 複雜度分級：同一 actor 定義，按資源預算自動選擇子網路。**
2. **🎯 Engram（條件式記憶體）**：hashed n-gram 表 + 門控機制 = 無乘法讀取。→ **Actor 狀態機用條件式查詢取代字典查找，容量與查詢成本解耦。**
3. **🎯 Confidence Routing（置信度路由）**：min(calibrated_head, decode_prob) 三帶路由（act / confirm / refuse）。→ **Actor 訊息處理品質分級：capability 邊緣時升級、確定時執行、失敗時拒收。**
4. **🎯 Grammar Constraints（文法約束）**：schema 編譯進解碼文法，非法值「不可表示」。→ **Manifest schema = 約束能力的 LLM 可讀格式，與 capability token 互補。**

**真實驗證**：Pi 5 CPU-only 上 78ms tool call、14MB 模型（Needle 2）、Eben Upton 公開推薦「rather excellent」。社群反應兩極：「beyond useful」vs「solution looking for a problem」——後者恰恰證明 arctypon 的 actor 模型比 tool-calling 更廣泛，需吸收架構而非照搬。

## 1. Intelligence Ladders（智能階梯）— Actor 複雜度分級

### 1.1 概念
一個 20-layer 模型，**任意深度 2–20 都是可用模型**。透過 bisection ordering 選擇子網路：

```
順序：0, 19, 9, 14, 4, 6, 11, 16, 2, 7, 12, 17, 1, 3, 5, 8, 10, 13, 15, 18
深度 d = 取前 d 個 block
S_d ⊂ S_{d+1} ⊂ ... ⊂ S_20（嵌套結構）
```

**關鍵機制**：
- **Self-distillation**：20% 步驟訓練隨機深度子網路，loss = `CE(p_d) + KL(sg[p_L] || p_d)`，全模型作為 teacher 無需額外 forward pass。
- **Engram sites 跟隨 block**：block 被跳過，其 engram site 也被跳過。
- **一次 LoRA，切片多深度**：`θ_d = slice(θ + BA, S_d)`，同一 adapter 適用於所有深度。

### 1.2 訓練成本
- 20% 步驟僅部分模型更新，但 self-distillation 恢復性能。
- **Ladder 改善全模型**：18-layer ladder 比 control 少 3.9% loss（1.958 vs 2.037 nats）。
- **必須從訓練開始啟用**：晚啟用會差 1.1%。

### 1.3 部署成本
- **推理零成本**：子網路 = 真正的 d-layer 模型（ops / cache / file size 都是 d 的線性函數）。
- **Fine-tune 一次，切片多次**：DroidCall 上，2-layer fine-tuned 從 20.5 → 56.5 準確率。

### 1.4 對 arctypon 的轉移

**Actor 複雜度階梯設計**：

```rust
// 一個 actor 定義，多個複雜度版本
#[actor(ladder = "compute_budget")]
struct DecisionActor {
    #[tier(0)]  // 最小：快速響應，低精度
    fn fast_logic(&mut self, input: Input) -> Output;
    
    #[tier(1)]  // 中等：平衡速度與精度
    fn balanced_logic(&mut self, input: Input) -> Output;
    
    #[tier(2)]  // 最大：完整推理，高精度
    fn full_logic(&mut self, input: Input) -> Output;
}

// Spawn 時根據資源預算選擇 tier
let actor = Actor::spawn(manifest, ComputeBudget::from_available_resources());
```

**實作策略**：
- 訓練時 self-distill：複雜 tier 作為 teacher，簡單 tier 學習其輸出分佈。
- Bisection ordering 確保淺 tier 包含關鍵邏輯（首尾 + 中點）。
- Manifest 宣告 `compute_budget` tier，Manifest 驗證期檢查 tier 是否在 ladder 內。

**紅線對應**：
- `rule_card_extension_safety`：tier 選擇在 Manifest 驗證期固化（route-fixed）。
- `rule_card_determinism`：same (manifest, budget) → same tier 選擇。

## 2. Engram（條件式記憶體）— Actor 狀態機優化

### 2.1 概念
取代 feed-forward layer，用 **hashed n-gram tables** 存知識：

```
每 token 查詢：
1. FNV hash(last 2 tokens) → row i_1 (order 2, 3 heads × different seeds)
2. FNV hash(last 3 tokens) → row i_2 (order 3, 3 heads × different seeds)
3. 拼接 6 rows × 128 dim = 768 dim 向量 e
4. 投影到 key k, value v
5. Gate: α = sigmoid(x̂ · k̂ / √d)
6. 更新：x ← x + α · v
```

**關鍵數字**：
- 5 sites × 18,432 rows × 128 dim = **70.8M 參數**（佔 121M 模型的 58%）。
- 每 token 讀取 30 rows × 128 dim = 3,840 numbers（**零乘法，純 gather**）。
- 對比 dense FFN：94M 參數、94M MACs/token。

### 2.2 門控機制（Gate）
- **碰撞容忍**：不同 n-gram 可能 hash 到同一 row，但 key 與 residual stream 不符時 gate 關閉（α 小）。
- **多 head seeds**：3 heads × 不同 seeds，碰撞在一個 head 幾乎不在其他 heads。
- **學習式 rows**：常見 n-grams 贏得 row 內容，罕見 n-grams 共享但 gate 過濾。

### 2.3 對 arctypon 的轉移

**Actor 條件式記憶體設計**：

```rust
// Actor 狀態機用 engram-style 查詢取代字典
struct ActorEngram {
    tables: Vec<HashTable>,  // 多個 hash 函數，不同 seeds
}

impl ActorEngram {
    fn query(&self, context: &MessageContext) -> Option<Memory> {
        // 1. Hash context → 多個 row indices
        let indices: Vec<usize> = self.tables.iter()
            .map(|t| t.hash(context))
            .collect();
        
        // 2. Gather rows
        let rows: Vec<&Row> = indices.iter()
            .map(|&i| self.tables[i.table].get(i.row))
            .collect();
        
        // 3. Gate：context 與 row 的相似度決定是否使用
        let alpha: f64 = rows.iter()
            .map(|r| self.similarity(context, r))
            .max()
            .unwrap_or(0.0);
        
        if alpha > 0.5 {
            Some(self.merge(rows))
        } else {
            None  // Gate 關閉，不使用記憶體
        }
    }
}
```

**應用場景**：
- **Actor 歷史查詢**：hash(last N messages) → 相似情境的過往決策。
- **Capability 快取**：hash(capability_token) → 過往授權結果。
- **Message routing**：hash(message_type, sender) → 過往路由決策。

**優勢**：
- **容量與查詢成本解耦**：表可以無限大，查詢成本不變。
- **碰撞自動過濾**：gate 機制讓錯誤 row 不被使用。
- **零乘法**：純 gather，適合確定性計算。

**紅線對應**：
- `rule_card_determinism`：hash 函數必須確定性（FNV、SipHash 等）。
- `rule_card_exhaustive_destructuring`：gate 關閉時明確返回 `None`，無 `_ =>` 兜底。

## 3. Confidence Routing（置信度路由）— Actor 決策品質

### 3.1 概念
`confidence = min(calibrated_head_score, decode_probability)`，三帶路由：

| 帶 | 閾值 | 行為 |
|---|---|---|
| **Act** | ≥ 0.7 | 執行 tool call |
| **Confirm** | 0.1–0.7 | 顯示 call + reasoning，要求用戶確認 |
| **Refuse** | < 0.1 or withheld | 拒收（`function_calls = []` 或 `suppressed_calls`） |

**關鍵機制**：
- **Calibrated head**：訓練時用真實標籤校準，score 與實際準確率一致。
- **Decode probability**：token 級機率，捕捉模型不確定性。
- **Withholding**：contradiction gates（否定、引用、無證據值）直接拒收，不進入 confidence 計算。

### 3.2 實作細節
```python
r = agent.complete(user_text)
if calls and r["confidence"] >= 0.7:
    execute(calls)                           # 確定：執行
elif calls or held:
    confirm(calls or held, r["reasoning"])   # 不確定：顯示，要求確認
else:
    refuse("I can't do that")                # 拒收
```

**Reasoning line**：模型顯示 `'living room' -> room; 'dim' -> on true`，讓用戶理解參數來源。

### 3.3 對 arctypon 的轉移

**Actor 訊息處理品質分級**：

```rust
enum ActorDecision {
    Execute(ActorMessage),      // 確定：執行
    Escalate(ActorMessage, Reasoning),  // 不確定：升級到 supervisor
    Refuse(RefusalReason),      // 拒收
}

fn process_message(msg: ActorMessage) -> ActorDecision {
    // 1. Capability check（binary）
    if !check_capability(&msg.capability_token, &msg) {
        return ActorDecision::Refuse(RefusalReason::NoCapability);
    }
    
    // 2. Confidence score（continuous）
    let confidence = compute_confidence(&msg);
    
    // 3. 三帶路由
    if confidence >= 0.7 {
        ActorDecision::Execute(msg)
    } else if confidence >= 0.1 {
        ActorDecision::Escalate(msg, Reasoning::MarginalCapability)
    } else {
        ActorDecision::Refuse(RefusalReason::LowConfidence)
    }
}
```

**應用場景**：
- **Capability 邊緣**：token 即將過期、權限不足 → 升級到 supervisor actor。
- **Message 歧義**：多個 actor 可能處理 → 升級到 router actor。
- **狀態不確定**：actor 狀態機處於邊界條件 → 升級到 human operator。

**紅線對應**：
- `rule_card_extension_safety`：Escalate 路徑明確，無 `_ =>` 兜底。
- `rule_card_determinism`：confidence 計算純函數，same (msg, state) → same confidence。

## 4. Grammar Constraints（文法約束）— Manifest Schema 設計

### 4.1 概念
**Schema 編譯進解碼文法**，非法值「不可表示」：

```json
{
  "type": "object",
  "properties": {
    "amount": {"type": "number", "minimum": 0, "maximum": 100000},
    "category": {"type": "string", "enum": ["food", "transport", "rent"]}
  }
}
```

**關鍵機制**：
- **Bounded number**：不能超過 maximum。
- **Enum**：不能離開 set。
- **Pattern**：不能破壞 regex。
- **Length**：不能超過 max_length。

**結果**：LLM 無法產生非法值，conformance 是**保證**而非**請求**。

### 4.2 對 arctypon 的轉移

**Manifest Schema 作為 Capability 約束**：

```json
{
  "actor_id": {"type": "string", "pattern": "^[a-z0-9_]{1,64}$"},
  "capability_token": {"type": "integer", "minimum": 0, "maximum": 18446744073709551615},
  "compute_budget": {
    "type": "string",
    "enum": ["minimal", "balanced", "full"]
  },
  "memory_limit_mb": {"type": "integer", "minimum": 1, "maximum": 1024}
}
```

**實作策略**：
- **Manifest 驗證期**：schema 編譯成 validator，非法值直接拒收。
- **LLM 生成 Manifest**：grammar-constrained decoding 確保生成合法 Manifest。
- **Capability token 與 schema 互補**：token 是運行時檢查，schema 是定義時約束。

**紅線對應**：
- `rule_card_exhaustive_destructuring`：schema 明確列出所有合法值，無 `_ =>`。
- `rule_card_extension_safety`：schema 約束在 Manifest 驗證期固化，運行時不變。

## 5. 真實部署數據（驗證可行性）

### 5.1 Raspberry Pi 5 測試（Needle 2, 14MB）

| Prompt | Tool | Prefill (tok/s) | Decode (tok/s) | Latency (ms) |
|---|---|---|---|---|
| "Turn the LED on" | `set_led` | 488 | 296 | **78** |
| "How hot is this Pi?" | `get_temperature` | 487 | 303 | 149 |
| "Blink LED 2 times" | `blink_led` | 475 | 314 | 83 |
| "Take a photo" | `take_photo` | 461 | 248 | 76 |
| "Save note..." | `save_note` | 475 | 305 | 107 |
| "Capital of France?" | _(none)_ | 470 | 297 | 92 |

**關鍵數字**：
- **模型大小**：14MB（Needle 2）→ 29MB（Needle 3 全深度）。
- **Process 峰值**：43–46MB（含 Python interpreter）。
- **CPU-only**：無 NPU、無 GPU。
- **社群反應**：Eben Upton「rather excellent」，但「solution looking for a problem」批評存在。

### 5.2 Fine-tuning 效果（DroidCall）
- **Base model**：2-layer = 20.5% 準確率（不可用）。
- **Fine-tuned**：2-layer = 56.5%，4-layer = 62.5%，超越 DeepSeek V4 Flash。
- **Ladder 效果**：16-layer ladder 比 control 少 3.9% loss。

## 6. 與 arctypon 既有設計的關係

### 6.1 與 actor_identity_types.md 的關係
- **Identity L1 (NamespacedId)**：grammar constraints 確保 id 合法。
- **Identity L2 (ContentHash)**：Engram 的 hash-based 查詢。
- **Identity L3 (Fake IP)**：Confidence routing 的「確定 / 不確定」分級。
- **Identity L4 (STARK proof)**：Manifest schema 約束與 STARK attestation 互補。

### 6.2 與 arctypon_nonos_kernel_design.md 的關係
- **Capability token**：grammar constraints 在 Manifest 驗證期固化 token 合法範圍。
- **Grant Envelope**：Engram 的 gate 機制與 grant envelope 的「邊界過濾」哲學一致。
- **STARK attestation**：Intelligence ladders 的 self-distillation 可作為 STARK 訓練的參考。

### 6.3 與 zk_ecosystem.md 的關係
- **STARK 電路**：Engram 的 hash + gather 模式適合 STARK 電路（零乘法）。
- **Merkle tree**：Engram 的 rows 可用 Merkle tree 索引，支持 succinct proofs。

## 7. 推薦 target_cards（按優先級）

### 7.1 高優先級（直接轉移）
1. **`actor_complexity_tiers`**：Intelligence ladders 的 actor 版本，Manifest 宣告 tier，spawn 時選擇。
2. **`actor_conditional_memory`**：Engram 的 actor 版本，hash-based 查詢取代字典。
3. **`actor_confidence_routing`**：三帶路由（Execute / Escalate / Refuse）。

### 7.2 中優先級（間接轉移）
4. **`manifest_grammar_constraints`**：Schema 編譯進 Manifest 驗證器。
5. **`actor_self_distillation`**：複雜 tier 作為 teacher 訓練簡單 tier。

### 7.3 低優先級（長期研究）
6. **`actor_hadamard_mixer`**：Kronecker-factored 混合器取代 dense 矩陣（需神經網路 actor）。
7. **`actor_cactus_quants`**：2-bit 量化 actor 權重（需神經網路 actor）。

## 8. 開放問題

1. **Self-distillation 的 KL loss**：如何為 actor 設計 teacher-student loss？
2. **Engram 的 hash 函數**：FNV vs SipHash vs BLAKE3？確定性與碰撞率的 trade-off。
3. **Confidence 校準**：如何為 actor 訓練 calibrated head？需要大量 labeled data。
4. **Grammar constraints 的 LLM 整合**：arctypon 是否使用 LLM 生成 Manifest？如果是，grammar-constrained decoding 是必須的。
5. **社群批評的回應**：「solution looking for a problem」——arctypon 的 actor 模型比 tool-calling 更廣泛，需明確說明適用場景。

## 9. 關鍵參考

- **Intelligence Ladders**：cactuscompute.com/blog/intelligence-ladders（2026-09-17, Henry Ndubuaku）。
- **Engram**：cactuscompute.com/blog/engram（2026-09-19, Henry Ndubuaku）。
- **Confidence Routing**：cactuscompute.com/blog/needle-confidence（2026-09-18, Karen Mosoyan）。
- **Grammar Constraints**：cactuscompute.com/blog/structured-extraction（2026-09-18, Noah Cylich）。
- **Raspberry Pi 驗證**：raspberrypi.com/news/turn-text-input-into-actions-with-needle（2026-09-23, Eben Upton 推薦）。
- **Fine-tuning**：cactuscompute.com/blog/finetuning-needle（2026-09-18, Jakub Mroz & Roman Shemet）。

---

## 一鍵落盤

```bash
cd /home/luna/文件/arctypon
f=docs/research_cards/cactus_needle_patterns.md
mkdir -p docs/research_cards docs/bak
[ -f "$f" ] && cp "$f" "docs/bak/cactus_needle_patterns.md.$(date +%Y%m%d_%H%M%S).bak"
cat > "$f" <<'EOF'
# （貼上上方卡片全文）
EOF
```

**後續（依 SOP）**：
1. 純文檔新增，暫無須 `./gate.sh`；`docs/log_cards/` 記一筆（**特別記錄「LLM 架構模式轉移至 actor 系統」**——這是首次將 LLM 研究系統性地映射到 actor 模型）。
2. 蒸餾優先序：**`actor_complexity_tiers` 最高**（Intelligence ladders 是四個模式中最直接轉移的，且與 Manifest 驗證期完美契合）→ `actor_conditional_memory` → `actor_confidence_routing`。
3. **與既有卡片的關係**：本卡是 `actor_identity_types.md`（已引用 Needle grammar constraints）的延伸，專注於**架構模式**而非身份設計。與 `arctypon_nonos_kernel_design.md` 互補：NØNOS 提供 kernel 架構，Needle 提供 actor 模式。

**戰略洞察**：
1. **Intelligence Ladders 是最有價值的模式**——「一次訓練，任意深度部署」的哲學與 arctypon 的 Manifest 驗證期完美契合。同一 actor 定義，根據 `compute_budget` 自動選擇子網路，spawn 時固化。這解決了「actor 複雜度過高導致資源浪費」的問題。
2. **Engram 的「無乘法記憶體」是 actor 狀態機的潛在優化**——當前 actor 用字典存狀態（O(1) 查找但乘法成本高），Engram 用 hash + gather（O(1) 查找且零乘法）。對於確定性計算（STARK 電路），這是巨大的優勢。
3. **Confidence Routing 是 capability token 的補充**——當前 capability check 是 binary（有 / 無），Confidence Routing 是 continuous（確定 / 不確定 / 拒收）。這解決了「capability 邊緣情況」的問題：token 即將過期、權限不足時，升級到 supervisor 而非直接拒收。
4. **Grammar Constraints 是 Manifest 設計的最後一塊拼圖**——當前 Manifest 用 JSON Schema 約束，但 LLM 生成時可能產生非法值。Grammar-constrained decoding 確保 LLM 只能產生合法 Manifest，conformance 是**保證**而非**請求**。