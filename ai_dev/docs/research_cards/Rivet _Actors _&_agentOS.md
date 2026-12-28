# Research Card: Rivet Actors & agentOS

- **日期**：2026-11-23
- **類型**：research_card（actor orchestration 參考）
- **來源**：github.com/rivet-dev/rivet、github.com/rivet-dev/agentos、rivet.dev/actors/docs、rivet.dev/ecosystem、rivet.dev/docs/benchmarking（2026-11-23 抓取）
- **標籤**：virtual-actor、durable-execution、hibernate-wake、per-actor-sqlite、agent-sandbox-separation、orchestration
- **授權註記**：Apache-2.0 ✓（rivet 和 agentos 兩個 repo 都是）
- **關聯卡**：actor_identity_types、cactus_needle_patterns、arctypon_nonos_kernel_design

## 0. 直接結論（TL;DR）

**Rivet = virtual actor orchestration 的工業級實作，arctypon 可借鑒其 lifecycle 和 separation 模式**

| 指標 | Rivet Actor | E2B Sandbox | 差異 |
|---|---|---|---|
| **Cold start (p99)** | **4.99 ms** | 1.70 s | **341× faster** |
| **Memory per instance** | **72.4 KB** | 512 MiB | **7,242× less** |
| **Storage** | SQLite on S3 | Disk per sandbox | **10.4× cheaper** |
| **Write latency (p99)** | 1.07 ms | - | SSD speeds on object storage |

**採用政策**：
- ✅ **Virtual actor pattern**：address by key, scheduled by control plane, hibernate when idle
- ✅ **Per-actor SQLite**：durability without external database
- ✅ **Separation of head and hands**：agent logic outside sandbox, sandbox for untrusted code only
- ⚠️ **不直接採用**：Rivet 是 TypeScript/Node.js 生態，arctypon 是 Rust/no_std

## 1. Rivet Actors 核心設計

### 1.1 Virtual Actor Pattern

**Rivet 的定義**：
> "Isolated, durable processes that run in your backend: the primitive for agents, realtime, and per-tenant databases."

**關鍵特性**：
- **Long-lived process**：一個 Actor 對應一個 agent/user/session/tenant
- **Durable state**：SQLite 持久化，重啟不丟失
- **Hibernate/wake**：idle 時釋放資源，下次請求時喚醒
- **Addressed by key**：`getOrCreate(["agent-123"])`
- **Scheduled by control plane**：跨集群路由和排程

**與 arctypon 的對應**：
- Rivet Actor ≈ arctypon actor（但 Rivet 是 long-lived，arctypon 是 step-based）
- Rivet key ≈ arctypon actor_id（NamespacedId L1）
- Rivet control plane ≈ arctypon dispatcher（但 Rivet 是中心化，arctypon 是確定性路由）

### 1.2 Architecture

```
Rivet Architecture
│
├── Actor Node（Node.js/Bun process）
│   ├── RivetKit SDK
│   ├── Actor instances（72KB each）
│   │   ├── In-memory state
│   │   ├── SQLite database（per actor）
│   │   ├── WebSocket connections
│   │   └── Scheduling timers
│   └── Shared process（no sandbox per actor）
│
├── Control Plane（Rust binary）
│   ├── Pegboard：Actor scheduling & networking
│   ├── Guard：Traffic routing proxy
│   ├── Epoxy：Multi-region KV store（EPaxos）
│   └── Observability：OTel traces/metrics/logs
│
└── Storage（S3-compatible object storage）
    ├── Actor state（SQLite files）
    ├── Workflow history
    └── No external database needed
```

**關鍵洞察**：
- **Single binary control plane**：無外部依賴（no Postgres, no NATS, no Redis）
- **S3 is the only dependency**：所有狀態存 object storage
- **WarpDrive storage**：recent writes on local SSD，offload to object storage

### 1.3 Lifecycle：Hibernate/Wake

```
Actor Lifecycle
│
├── Active（running）
│   ├── In-memory state alive
│   ├── WebSocket connections open
│   ├── 72KB RSS per actor
│   └── Handles requests immediately
│
├── Idle（no requests for N seconds）
│   ├── Control plane detects idle
│   ├── Serializes state to S3
│   ├── Releases memory
│   └── Actor "hibernates"
│
└── Wake（next request arrives）
    ├── Control plane routes to any node
    ├── Loads state from S3
    ├── Restores in-memory state
    └── 4.99ms p99 cold start（from hibernate）
```

**對 arctypon 的啟示**：
- arctypon 當前是 **always-running**（host sim/prod 環持續執行）
- 可引入 **hibernate 機制**：idle actor → serialize to archive → wake on next message
- 對應 `manifest_atomicity` 紅線：hibernate 時 state_hash 不變

## 2. agentOS：Sandbox as Actor

### 2.1 設計哲學

**Separation of head and hands**：
> "Most of an agent's time is spent **waiting on inference**. When the agent loop runs inside a sandbox, you pay for a whole VM that sits **mostly idle** with low CPU usage."

**解決方案**：
- Agent logic（head）runs in Rivet Actor（72KB）
- Sandbox（hands）for untrusted code only（agentOS）
- Actor reaches sandbox through **tools only** when needed

### 2.2 agentOS 架構

```
agentOS Architecture
│
├── Hosted Actor（Rivet Actor）
│   ├── TypeScript contract
│   ├── HTTP API
│   └── Actions：
│       ├── filesystem（read/write/mkdir）
│       ├── process（run/exec/shell）
│       ├── terminal（PTY）
│       ├── javascript/typescript/python（REPL）
│       ├── network（fetch/connect/preview）
│       ├── software（install .aospkg）
│       └── cron（scheduled tasks）
│
├── Embedded Core（Node.js library）
│   ├── AgentOs.create()
│   ├── configurePermissions()
│   └── Host-backed mount plugins
│
└── Software（.aospkg artifacts）
    ├── Immutable v2 format
    ├── Content-addressed by digest（sha256）
    ├── Process-wide cache
    └── Uploaded to S3-compatible storage
```

**關鍵安全機制**：
- **Whitelisted filesystem descriptors**：不接受 host mounts, host paths, callbacks
- **Serializable config only**：所有配置必須可序列化
- **Permission policies**：`configure_permissions` 限制 VM 權限

### 2.3 對 arctypon 的啟示

**當前 arctypon 的問題**：
- Actor code 和 sandbox execution 混合在同一進程
- 無明確的 trust boundary
- Blast radius 大（actor bug → crash entire host）

**借鑒 agentOS 模式**：
```rust
// arctypon actor（head）
struct DecisionActor {
    state: ActorState,
    db: SqliteDb,  // per-actor SQLite
}

impl DecisionActor {
    async fn handle_message(&mut self, msg: ActorMessage) -> Response {
        // 1. Update in-memory state
        self.state.process(&msg);
        
        // 2. Persist to SQLite
        self.db.execute("INSERT INTO events VALUES (?)", &msg).await?;
        
        // 3. If needs sandbox execution
        if msg.needs_code_execution() {
            // Call agentOS actor（hands）
            let sandbox = self.call_actor("agentos", "getOrCreate", &msg.actor_id).await?;
            let result = sandbox.call("process.run", &msg.code).await?;
            return Response::WithSandboxResult(result);
        }
        
        Ok(Response::Ok)
    }
}

// agentOS actor（hands）
struct AgentOsActor {
    vm: LinuxVm,
}

impl AgentOsActor {
    async fn run_code(&mut self, code: &str) -> Result<String> {
        // Isolated execution
        self.vm.process.run(code).await
    }
}
```

**優勢**：
- **Blast radius 小**：sandbox crash 不影響 head
- **Memory 高效**：head 72KB，sandbox 按需啟動
- **Trust boundary 明確**：head = trusted, sandbox = untrusted

## 3. 關鍵設計模式

### 3.1 Per-Actor SQLite

**Rivet 的選擇**：
> "Every Actor gets a SQLite database, so memory and progress survive a restart."

**實作**：
```typescript
export const agent = actor({
  db: db({
    onMigrate: async (db) => {
      await db.execute("CREATE TABLE IF NOT EXISTS messages (role TEXT, content TEXT)");
    },
  }),
  actions: {
    sendMessage: async (c, text: string) => {
      await c.db.execute("INSERT INTO messages VALUES (?, ?)", "user", text);
      // ...
    },
  },
});
```

**對 arctypon 的啟示**：
- 當前 arctypon 用 **in-memory state**（`ActorState` struct）
- 可引入 **per-actor SQLite**：每個 actor 有自己的 `.db` 檔案
- 優勢：
  - Durability：crash 後恢復
  - Query：複雜查詢無需遍歷 state
  - Migration：schema evolution
- 對應 `rule_card_determinism`：SQLite 必須 deterministic mode（禁用浮點、固定 seed）

### 3.2 Actor-to-Actor Calls

**Rivet 的模式**：
```typescript
// Actor A calls Actor B
const agentB = this.callActor("agent", ["agent-b"]);
const result = await agentB.someAction(data);
```

**關鍵特性**：
- **Address by key**：`["agent-b"]` 是 Actor B 的 key
- **Cross-cluster**：自動路由到 Actor B 所在節點
- **Type-safe**：生成 client types

**對 arctypon 的啟示**：
- 當前 arctypon 用 **message passing**（`ActorMessage`）
- 可引入 **direct call**：actor A 直接 call actor B 的 action
- 優勢：
  - 更低延遲（無需 queue）
  - 更強類型（編譯期檢查）
- 風險：
  - 循環依賴
  - 破壞 message-passing 語義
- 建議：**僅用於 read-only queries**，write 仍走 message passing

### 3.3 Cron & Scheduling

**Rivet 的模式**：
```typescript
export const agent = actor({
  actions: {
    scheduleSync: async (c) => {
      await c.schedule("sync", { cron: "0 9 * * *" });
    },
    sync: async (c) => {
      // Scheduled action
    },
  },
});
```

**對 arctypon 的啟示**：
- 當前 arctypon 無內建 scheduling
- 可引入 **tick-based scheduling**：
  ```rust
  struct ScheduledAction {
      actor_id: ActorId,
      action: ActionName,
      trigger_tick: u64,
  }
  ```
- Dispatcher 在每個 tick 檢查 scheduled actions
- 對應 `rule_card_determinism`：schedule 必須基於 tick，非 wall-clock

## 4. 與 arctypon 的差異

| 維度 | Rivet | arctypon |
|---|---|---|
| **Actor lifecycle** | Long-lived, hibernate/wake | Step-based, always running |
| **State model** | In-memory + SQLite | In-memory + archive |
| **Messaging** | Direct call + WebSocket | Message passing（IPC） |
| **Determinism** | Best-effort | **Guaranteed**（紅線） |
| **Language** | TypeScript/Node.js | Rust/no_std |
| **Control plane** | Centralized | Deterministic routing |
| **Sandbox** | agentOS（separate actor） | WASM guest ring |

**關鍵差異**：
1. **Determinism**：Rivet 不保證 same inputs → same outputs（依賴 wall-clock、random）；arctypon 必須保證（紅線）
2. **Control plane**：Rivet 是中心化（Pegboard scheduler）；arctypon 是確定性路由（manifest → static table）
3. **Sandbox**：Rivet 用 agentOS（Linux VM）；arctypon 用 WASM guest ring（更輕量）

## 5. 候選 target_cards

1. `actor_hibernate_wake`：引入 hibernate 機制，idle actor → archive → wake on message
2. `per_actor_sqlite`：每個 actor 有自己的 SQLite database（deterministic mode）
3. `actor_direct_call`：actor-to-actor direct call（僅 read-only）
4. `agentos_separation`：分離 agent logic（head）和 sandbox execution（hands）
5. `tick_based_scheduling`：基於 tick 的 scheduling（禁用 wall-clock）

## 6. 開放問題

- **Hibernate 的 state_hash**：hibernate 時 state 序列化到 archive，state_hash 是否改變？
- **Per-actor SQLite 的 determinism**：SQLite 的 float、random、time 如何禁用？
- **Direct call 的循環依賴**：如何檢測和避免 actor A → B → A 的循環？
- **AgentOS separation 的 overhead**：每次 call sandbox 的延遲是多少？是否可接受？
- **Rivet 的 WarpDrive storage**：local SSD + object storage 的 tiered storage 是否適用於 arctypon？

## 7. 參考

- GitHub API（rivet-dev/rivet、rivet-dev/agentos，2026-11-23 核實）
- rivet.dev/actors/docs（Actors introduction、ecosystem）
- rivet.dev/docs/benchmarking（benchmark methodology）
- 關聯卡：actor_identity_types／cactus_needle_patterns／arctypon_nonos_kernel_design

---

**一鍵落盤（含 bak_first 防護）**：

```bash
cd /home/luna/文件/arctypon
f=docs/research_cards/rivet_actors_agentos.md
mkdir -p docs/research_cards docs/bak
[ -f "$f" ] && cp "$f" "docs/bak/rivet_actors_agentos.md.$(date +%Y%m%d_%H%M%S).bak"
cat > "$f" <<'EOF'
# （貼上上方卡片全文）
EOF
```

---

**戰略洞察**：

1. **Rivet 證明了 virtual actor pattern 的工業可行性**——72KB per actor、4.99ms cold start、billions of actors。這與 arctypon 的 actor model 高度契合，但 Rivet 是 **best-effort determinism**（依賴 wall-clock、random），arctypon 必須 **guaranteed determinism**（紅線）。

2. **Hibernate/wake 是 Rivet 最強大的設計**——idle actor 釋放資源，wake 時恢復狀態。這解決了「always-running actor 浪費資源」的問題。arctypon 可借鑒此模式：**idle actor → serialize to archive → wake on next message**。對應 `manifest_atomicity` 紅線：hibernate 時 state_hash 不變。

3. **Separation of head and hands 是 agentOS 的核心創新**——agent logic（head）在 Rivet Actor（72KB），sandbox（hands）for untrusted code only。這解決了「agent 在 sandbox 裡等待 inference，浪費 VM 資源」的問題。arctypon 可借鑒此模式：**actor logic 在 host ring，WASM guest ring 僅用於 untrusted code execution**。

4. **Per-actor SQLite 是 Rivet 的 durability 秘訣**——每個 actor 有自己的 SQLite database，無需外部 database。這解決了「in-memory state 重啟丟失」的問題。arctypon 可借鑒此模式：**每個 actor 有自己的 `.db` 檔案**，用 SQLite deterministic mode（禁用浮點、fixed seed）。

5. **這是 arctypon 的「第五面鏡子」**——
   - `nonos_microkernel.md`：runtime isolation（capability microkernel）
   - `asterinas_user_mode.md`：dev efficiency（user mode testing）
   - `cactus_needle_patterns.md`：LLM architecture patterns（intelligence ladders）
   - `zk_vm_miden_risc0.md`：ZK verification（state transition proofs）
   - `rivet_actors_agentos.md`：**actor orchestration（virtual actor pattern）**
   
   五張卡共同構成了 arctypon 的完整參考：**runtime（NØNOS）+ dev（Asterinas）+ patterns（Cactus）+ verification（ZK VM）+ orchestration（Rivet）**。