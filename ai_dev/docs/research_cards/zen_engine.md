# Research Card：zen-engine（Business Rules Engine——宣告式決策引擎）

- 日期：2026-11-21
- 狀態：research（**擴展環決策引擎候選**；core 環禁用）
- 來源：github.com/gorules/zen（API + README + Cargo.toml）；crates.io zen-engine 2.1.8
- 標籤：rules-engine, decision-table, jdm, declarative, cross-platform, determinism, workspace-analysis
- 授權註記：**MIT** ✓
- 關聯卡：rule_card_determinism（確定性紅線）、rule_card_extension_safety（擴展安全）、
  datapack（宣告式擴展）、capability_token（決策守門）

## 0. 直接結論

**🎯 zen-engine = arctypon 決策引擎層的明確候選依賴**：
- ✅ **宣告式規則**：decision table / switch / expression / function（JSON portable）
- ✅ **跨平台確定性**：「evaluate in microseconds, run identically on every platform」
- ✅ **Workspace analysis**：static type checking + exhaustiveness checking + write-conflict detection
- ✅ **Pre-compiled engine**：parse + compile once at load, allocation-light, repeat-safe
- ✅ **Hardened runtime**：overflow/errors 返回錯誤而非 crash
- ✅ **多語言綁定**：Node.js / Python / Go / Java / Kotlin / .NET / Swift / Android
- ⚠️ **非 no_std**：依賴 tokio / reqwest / rquickjs（JavaScript runtime）
- ⚠️ **core 環禁用**：JavaScript runtime + 非確定性依賴（tokio scheduler）違反紅線

**採用政策**：
- ✅ 允許：擴展環（actor 決策層，capability_token 授權決策規則）
- ❌ 禁止：core 環（kernel + sim，違反確定性 + no_std 紅線）
- ⚠️ 約束：規則 JSON 入 Manifest（內容定址 + state_hash 參與）；JavaScript function 節點禁用（非確定性）

## 1. 關鍵技術事實

### 1.1 基本資訊
- **crates.io name**：`zen-engine`（非 `zen`，那是另一個 Kanban TUI crate）
- **版本**：2.1.8（2026-11-20）；115 個歷史版本
- **下載量**：350,778 總 / 102,284 近期
- **Stars**：2,145（gorules org，237 forks）
- **授權**：MIT ✓
- **維護者**：GoRules Team（bot-gorules）
- **Created**：2023-03-13
- **Pushed**：2026-11-21（活躍）

### 1.2 定位
- **Business Rules Engine（BRE）**：business logic humans can read, machines can run
- **One source of truth**：owner reads JSON, every system runs it
- **Cross-platform**：Rust core + bindings for Node.js / Python / Go / Java / Kotlin / .NET / Swift / Android
- **JDM（JSON Decision Model）**：portable JSON format

### 1.3 架構（Workspace）
```
zen/
├── core/
│   ├── engine/          # zen-engine（決策引擎核心）
│   ├── expression/      # zen-expression（表達式語言）
│   ├── expression_repl/ # REPL for expression testing
│   ├── macros/          # proc macros
│   ├── template/        # zen-tmpl（policy document template）
│   └── types/           # zen-types（data model types）
├── bindings/            # FFI bindings（Node.js/Python/Go/Java/.NET）
├── benchmark/           # Performance benchmarks
├── examples/            # Usage examples
└── test-data/           # Test fixtures
```

### 1.4 核心 Features
| Feature | 用途 |
|---|---|
| **Decision Table** | 宣告式條件-動作表（first-match / collect-all） |
| **Switch** | 多路分支（pattern matching） |
| **Expression** | 表達式節點（ZEN Expression Language） |
| **Function** | JavaScript function 節點（⚠️ 非確定性風險） |
| **Sub-decision** | 可重用子決策（modular） |
| **Policy Document** | prose + typed data model + tables（2.0 新增） |

### 1.5 2.0 關鍵改進
- **Policy documents**：model decisions as readable documents（typed data models + expressions + tables + assertions）
- **Workspace analysis**：static type checking across policies and graphs（type flow + exhaustiveness + write-conflict detection）
- **Per-column collect**：decision table output columns can collect across all matching rows（`tags[]`）
- **Pre-compiled engine**：decisions parsed + compiled once at load（allocation-light, repeat-safe）
- **Hardened runtime**：out-of-range numbers / arithmetic overflow / malformed inputs return errors or nulls（不 crash）

### 1.6 依賴分析
```toml
[dependencies]
ahash                  # 快速 hasher（runtime-rng ⚠️）
anyhow                 # error handling
petgraph               # graph data structure（decision graph）
serde_json             # JSON serialization
rquickjs               # JavaScript runtime（QuickJS binding）
tokio                  # async runtime（scheduler 非確定性 ⚠️）
reqwest                # HTTP client（network I/O 非確定性 ⚠️）
jsonschema             # JSON Schema validation
swc_ecma_parser        # TypeScript/JavaScript parser
zip                    # archive format（接 zip_container 卡）
```

**⚠️ 確定性風險**：
- `ahash`：runtime 隨機 seed（接 hashbrown 卡解法）
- `tokio`：async scheduler 非確定性
- `rquickjs`：JavaScript runtime（GC / JIT 非確定性）
- `reqwest`：network I/O 非確定性

### 1.7 跨平台 Support Matrix
| Arch | Rust | Node.js | Python | Go | Java/Kotlin | .NET |
|---|---|---|---|---|---|---|
| linux-x64-gnu | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| linux-arm64-gnu | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| darwin-x64/arm64 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| win32-x64-msvc | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| linux-x64-musl | ✓ | ✓ | ✗ | ✗ | ✗ | ✗ |
| wasm32 (WASI) | ✓ | ✓ | ✗ | ✗ | ✗ | ✗ |

## 2. 紅線交叉檢查

| 紅線 | zen-engine |
|---|---|
| 確定性 | ⚠️ **部分違反**：JavaScript function 節點非確定（GC/JIT）；tokio scheduler 非確定；ahash runtime-rng。✅ 解法：禁用 function 節點；決策規則入 Manifest（內容定址）；state_hash 僅算 JSON rule bytes，不算執行結果。 |
| no_std | ❌ **違反**：依賴 tokio/reqwest/rquickjs（需 std + allocator）。→ **core 環禁用**。 |
| 穷尽解构 | ✅ **Workspace analysis**：exhaustiveness checking + write-conflict detection + type flow（靜態驗證）。 |
| 擴展安全 | 🎯 **capability_token 守門**：actor 須驗 token 授權具體決策規則（JSON rule ID）；禁用 JavaScript function 節點（不可控副作用）。 |
| 授權 | ✓ MIT |

## 3. 對 arctypon 的提煉

### 3.1 決策引擎 = Actor 行為層

```rust
// Actor 行為宣告（JSON）
{
  "nodes": [
    {
      "type": "decisionTable",
      "id": "pricing_logic",
      "rules": [
        { "condition": "customer.tier == 'gold'", "action": "discount = 0.2" },
        { "condition": "customer.tier == 'silver'", "action": "discount = 0.1" },
        { "condition": "true", "action": "discount = 0.0" }
      ]
    }
  ]
}

// Actor 執行（Rust）
use zen_engine::{DecisionEngine, model::DecisionContent};

async fn actor_step(input: ActorInput) -> ActorOutput {
    let engine = DecisionEngine::default();
    let rule_json = load_manifest_rule("pricing_logic");  // Manifest 內容定址
    let decision = engine.create_decision(Arc::new(
        serde_json::from_str(&rule_json).unwrap()
    )).unwrap();
    
    let result = decision.evaluate(json!(input).into()).await;
    ActorOutput::from(result)
}
```

### 3.2 三環選型策略

| 環 | 決策引擎 | 理由 |
|---|---|---|
| **core（kernel + sim）** | ❌ 禁用 zen-engine | 違反 no_std + 確定性紅線；用純 Rust match 表達式 |
| **host sim** | ✅ zen-engine（禁用 function 節點） | 模擬環境可用 std；規則入 Manifest（state_hash 參與） |
| **host prod** | ✅ zen-engine（禁用 function 節點） | 生產環境可用 std；capability_token 守門 |
| **擴展環（WASM guest）** | ✅ zen-engine（WASM build） | WASM32 support；capability_token 守門 |

### 3.3 Manifest 整合

```json
// SystemManifest.json
{
  "version": "1.0.0",
  "actors": {
    "pricing_actor": {
      "wasm_module": "modules/pricing.wasm",
      "decision_rules": "rules/pricing_logic.json"  // ← zen-engine rule JSON
    }
  },
  "capabilities": {
    "pricing_actor": ["decision:pricing_logic"]  // ← capability_token 授權
  }
}
```

### 3.4 Capability Token 守門

```rust
pub enum Capability {
    DecisionRule { rule_id: String },
    // ... other capabilities
}

pub async fn evaluate_decision(
    token: &CapabilityToken,
    rule_id: &str,
    input: serde_json::Value
) -> Result<serde_json::Value> {
    // 1. 驗證 capability
    let allowed = token.capabilities.iter().any(|cap| {
        matches!(cap, Capability::DecisionRule { rule_id: id } if id == rule_id)
    });
    if !allowed {
        return Err(Error::CapabilityDenied);
    }
    
    // 2. 載入規則（Manifest 內容定址）
    let rule_json = load_manifest_rule(rule_id)?;
    
    // 3. 執行決策（禁用 function 節點）
    let engine = DecisionEngine::default();
    let decision = engine.create_decision(Arc::new(
        serde_json::from_str(&rule_json)?
    ))?;
    
    // 4. 驗證無 function 節點
    if decision.has_function_nodes() {
        return Err(Error::FunctionNodeForbidden);
    }
    
    Ok(decision.evaluate(input.into()).await?)
}
```

### 3.5 確定性保證鏈

```
Manifest (state_hash 參與)
  → rule JSON bytes（內容定址）
    → zen-engine parse + compile（deterministic ⚠️）
      → evaluate（disable function nodes）
        → ActorOutput（state_hash 參與）
```

**⚠️ 關鍵假設**：zen-engine parse + compile + evaluate（無 function 節點）= deterministic。
需驗證：same JSON + same input → same output（跨平台、跨建置）。

### 3.6 與其他卡的協同

- **datapack**：zen-engine rule JSON = datapack content（宣告式擴展）
- **capability_token**：授權具體 rule_id（決策守門）
- **actor_archive_typed_path**：rule JSON 路徑 = `rules/<namespace>/<name>.json`
- **zip_container**：rule JSON 可打包入 ZIP（發行鏈）
- **hash_crates**：ahash 需換為 rapidhash v3 fixed seed（確定性紅線）

## 4. 候選 target_cards
1. `zen_engine_integration`：zen-engine 整合層（決策引擎 + capability 守門 + function 節點禁用）
2. `decision_rule_manifest`：Manifest 整合（rule JSON 內容定址 + state_hash 參與）
3. `workspace_analysis_gate`：gate.sh 整合 workspace analysis（exhaustiveness + write-conflict 檢查）
4. `cross_platform_determinism_tests`：跨平台確定性測試（same JSON + same input → same output）

## 5. 開放問題
- zen-engine parse + compile + evaluate（無 function 節點）是否保證跨平台確定性？需實測驗證。
- ahash 替換為 rapidhash v3 fixed seed 的可行性（需 patch zen-engine or fork）
- tokio scheduler 非確定性是否影響決策結果？（single-threaded runtime 可解？）
- rquickjs JavaScript runtime 的確定性保證（GC / JIT 行為）
- GoRules platform（managed cloud）vs self-hosted vs embedded 的取捨
- JDM（JSON Decision Model）標準化程度（是否有 spec？）

## 6. 參考
- github.com/gorules/zen（API + README + Cargo.toml，2026-11-21 核實）
- crates.io zen-engine 2.1.8（350k 下載，GoRules Team）
- 關聯卡：rule_card_determinism／rule_card_extension_safety／datapack／capability_token／
  actor_archive_typed_path／zip_container／hash_crates
- 原專案：GoRules BRMS（commercial platform around zen-engine）