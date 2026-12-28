# Dev Card：arctypon NØNOS-Like Kernel 設計規格

- 日期：2026-11-22
- 狀態：dev（**設計規格卡**；綜合 6 張 research cards 提煉出 arctypon kernel 的實作藍圖）
- 性質：target / future_plan 的上游設計文檔，用於指導後續的 `future_plan_cards` 拆分
- 來源 research cards：
  - `nonos_microkernel.md`（capability microkernel 總覽）
  - `nonos_ring_separation.md`（ring 0 / ring 3 職責分離）
  - `asterinas_user_mode.md`（user mode 開發測試）
  - `asterinas_osdk.md`（OSDK 工具鏈）
  - `zk_ecosystem.md`（STARK proof system）
  - `zk_vm_miden_risc0.md`（zkVM 路線）
- 標籤：kernel-design, capability-system, grant-envelope, surface-registry, stark-attestation,
  formal-verification, three-ring-kernel, arctypon-blueprint
- 授權註記：設計理念參考 NØNOS（AGPL-3.0），但 arctypon 實作採 MPL-2.0 或 MIT/Apache-2.0
  （不複製 NØNOS 代碼，只參考架構）
- 關聯紅線：rule_card_determinism、rule_card_exhaustive_destructuring、
  rule_card_extension_safety、ostd_soundness、bak_first

## 0. 直接結論（TL;DR）

**🎯 arctypon kernel = 「NØNOS 的 capability microkernel + Asterinas 的 OSTD 分層 + arctypon 三環確定性」**

arctypon Kernel 五大支柱
│
├── 支柱 1：Capability Microkernel（NØNOS）
│ ├── 64-bit capability token（NØNOS 44 bits → 64 bits）
│ ├── Grant Envelope（限制 delegation 不超過 manifest）
│ ├── Surface Registry（actor 間安全共享 memory）
│ └── Held Endpoints（IPC 通訊 ACL）
│
├── 支柱 2：三環確定性（arctypon 獨有）
│ ├── Core 環：no_std + deterministic + capability checks
│ ├── Host Sim 環：user-space deterministic simulation
│ └── Host Prod 環：真實硬體 + QEMU（參考 OSDK）
│
├── 支柱 3：OSTD 分層（Asterinas）
│ ├── Layer 1：unsafe arch（~5% TCB）
│ ├── Layer 2：safe APIs（機器無關）
│ └── Layer 3：actor model（應用層）
│
├── 支柱 4：STARK Attestation（zk_ecosystem）
│ ├── Actor manifest 用 STARK 證明（Poseidon hash）
│ ├── state_hash = manifest_hash + canonical_bytes_hash
│ └── 驗證在 core 環，證明生成在 host 環
│
└── 支柱 5：形式化驗證路線（Lean 4 + Charon + Aeneas）
├── 優先驗證 capability 系統（最容易出錯）
├── 190 syscalls / 64 capability bits 的對應證明
└── 長期：1,600+ theorems 目標

**採用政策**：
- ✅ **設計理念全面借鑒 NØNOS**：capability microkernel 是 arctypon 的終極架構
- ✅ **開發工具借鑒 Asterinas**：user mode testing + OSDK 工具鏈
- ✅ **三環確定性為 arctypon 結構性優勢**：NØNOS 無此特性，是 arctypon 的勝場
- ⚠️ **不複製 NØNOS 代碼**（AGPL-3.0），只參考架構與設計模式

## 1. 設計原則（提煉自 NØNOS 7 大原則）

### 1.1 原則對應表

| # | NØNOS 原則 | arctypon 對應 | 紅線對應 |
|---|---|---|---|
| 1 | Least privilege by capability word | **64-bit capability token**（actor message 必須攜帶） | rule_card_extension_safety |
| 2 | Drivers run in ring 3 | **所有 actor 在 host 環**（core 環只跑 kernel 與 capability checks） | ostd_soundness |
| 3 | Everything signed and measured | **Actor manifest 用 STARK 證明**（Poseidon hash） | rule_card_determinism |
| 4 | Amnesic by default | **Core 環無狀態**（state 來自 manifest + 重放） | manifest_atomicity |
| 5 | Refuse rather than fall back | **窮盡解構**（禁 `..`、禁 `_` 兜底） | rule_card_exhaustive_destructuring |
| 6 | Small files, mod.rs only declares | **模組邊界清晰**（explain_cards 明確界定） | 幻覺抑制 |
| 7 | Proofs live next to the code | **形式化驗證內建**（Lean 4 in tree） | 長期目標 |

### 1.2 arctypon 獨有原則（NØNOS 無）

- **三環確定性**：same (seed, inputs) → same state_hash，逐位元重放
- **Actor 模型原生**：不是 process，而是 message-passing actor
- **WASM guest 環**：NØNOS 無此概念，arctypon 必須支援
- **STARK state_hash**：state_hash 是密碼學對象，非單純 hash

## 2. 架構分層（Ring 0 / Ring 3 → arctypon 三環）

### 2.1 Ring 分離映射
NØNOS │ arctypon
───────────────────────────────┼──────────────────────────────────
Ring 0（Kernel） │ Core 環（arctypon-core）
├── 物理記憶體 │ ├── Frame allocator（no_std）
├── Page tables │ ├── Page tables（x86_64 / WASM）
├── Scheduler │ ├── Actor scheduler（tick-based）
├── Capsule verification │ ├── Actor manifest verification
│ （STARK attestation） │ │ （STARK verifier）
├── Capability checks │ ├── Capability token checks
├── IPC routing │ ├── Actor message routing
├── Hardware broker │ ├── Device grants（future）
└── Platform code │ └── Boot / ACPI / IOMMU（x86_64 only）
│
Ring 3（Capsules） │ Host Sim + Host Prod + WASM 環
├── Driver capsules │ ├── Host Prod driver actors
├── Service capsules │ ├── Service actors（network, storage）
├── App capsules │ ├── App actors
└── Linux personality │ └── WASM guest actors

### 2.2 TCB 最小化策略
arctypon Kernel TCB 組成
│
├── Core 環（must be deterministic + sound）
│ ├── ~5,000 LOC Rust（目標，參考 NØNOS 390K 的 1-2%）
│ ├── 全部 no_std + no_alloc（除非 manifest 允許）
│ ├── 禁用所有非確定性 API（std::time, rand, HashMap）
│ └── 100% exhaustive destructuring
│
├── Capability System（最關鍵，需形式化驗證）
│ ├── capability_token 結構（64 bits）
│ ├── grant envelope 邏輯
│ ├── capability checks（每個 actor message）
│ └── held endpoints（IPC ACL）
│
└── STARK Verifier（small, 在 core 環）
├── Poseidon hash
├── FRI 驗證（~2,000 LOC）
└── Attestation binding（proof 綁定到當前 manifest）


**TCB 大小目標**：
- NØNOS ring 0：~390,000 LOC（含 ACPI / PCI / IOMMU 完整平台代碼）
- arctypon core 環：**~10,000 LOC**（含 capability + STARK verifier，不含 driver）
- 差距原因：arctypon 不需要完整 Linux 相容、不需要 67 個 driver capsules、不需要 desktop/browser

## 3. Capability System（核心安全機制）

### 3.1 Capability Token 結構（64 bits）

```rust
// arctypon-core/src/capability/token.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapabilityToken {
    /// 持有者 actor ID
    pub holder: ActorId,
    
    /// 允許的 message types（bitmask，64 bits 用盡）
    pub allowed_messages: u64,
    
    /// 允許的 target actors（bitmask 或 list）
    pub allowed_targets: u64,
    
    /// 過期 tick（可選，None = 永不過期）
    pub expiry_tick: Option<u64>,
    
    /// HMAC-SHA256 簽名（32 bytes，用 kernel secret）
    pub signature: [u8; 32],
}

64 bits 分配參考（NØNOS 44 bits）：
Bit
Capability
說明
0
ADMIN
拆分：見下
1
NETWORK
網路存取
2
MEMORY
mmap/munmap
3
IPC_SEND
IPC 發送
4
ACTOR_SPAWN
建立新 actor
5
GRAPHICS_SURFACE
surface registry
6
ACPI_OWNER
ACPI 控制（取代 NØNOS ADMIN）
7
POLICY_PUSH
策略推送
8
POWER_CONTROL
電源控制
9-31
Reserved
未來擴展
32-63
User-defined
actor manifest 宣告
ADMIN 拆分（參考 NØNOS 漏洞修復）：
❌ 不設單一 ADMIN capability（避免單一 holder 擁有過大權力）
✅ 拆分為 ACPI_OWNER、POLICY_PUSH、POWER_CONTROL 等細粒度 bits

3.2 Grant Envelope 模式（關鍵創新）
// arctypon-core/src/capability/grant_envelope.rs
#[derive(Debug, Clone)]
pub struct GrantEnvelope {
    /// Manifest 宣告的 required bits
    pub manifest_required: u64,
    
    /// Manifest 宣告的 optional bits
    pub manifest_optional: u64,
    
    /// Image ceiling（core 環的 capability 上限）
    pub image_ceiling: u64,
    
    /// Ring config trim（環配置的 trim）
    pub ring_trim: u64,
    
    /// 實際安裝的 word（manifest_required + manifest_optional，受限於 ceiling 與 trim）
    pub installed_word: u64,
}

impl GrantEnvelope {
    /// 檢查 bits 是否在 envelope 內
    pub fn contains(&self, bits: u64) -> bool {
        (self.installed_word & bits) == bits
    }
}

/// Capability grant 決策（參考 NØNOS 修復）
pub fn grant_decision(
    caller: &Actor,
    target: &Actor,
    bits: u64,
) -> Result<(), CapabilityError> {
    // 1. Caller 必須持有要 grant 的 bits
    if !caller.has_capability(bits) {
        return Err(CapabilityError::CallerLacksBits);
    }
    
    // 2. 要 grant 的 bits 必須在 target 的 envelope 內
    if !target.envelope.contains(bits) {
        return Err(CapabilityError::ExceedsEnvelope);
    }
    
    // 3. 通過才能 grant
    Ok(())
}

對應紅線：
rule_card_extension_safety：capability delegation 受限於 envelope
rule_card_exhaustive_destructuring：所有 bits 顯式定義，無 _ => 兜底

3.3 Held Endpoints（IPC ACL）
// arctypon-core/src/ipc/held_endpoints.rs
pub struct HeldEndpoint {
    pub service_name: ServiceName,
    pub allowed_senders: BTreeSet<ActorId>,
}

impl IpcRouter {
    pub fn send_message(&self, msg: &ActorMessage) -> Result<()> {
        // 1. 檢查 capability token
        check_capability(&msg.capability_token, msg)?;
        
        // 2. 檢查 receiver endpoint 是否為 held
        if let Some(held) = self.held_endpoints.get(&msg.to.service) {
            // 3. 檢查 sender 是否在 allowed_senders 列表中
            if !held.allowed_senders.contains(&msg.from) {
                return Err(IpcError::SenderNotAllowed);
            }
        }
        
        // 4. 路由訊息
        self.route_to_inbox(msg)?;
        
        Ok(())
    }
}

3.4 Surface Registry（Actor 間共享 Memory）
// arctypon-core/src/memory/surface_registry.rs
pub struct Surface {
    pub owner: ActorId,
    pub receivers: BTreeSet<ActorId>,  // project 命名的寫入者
    pub views: BTreeMap<ActorId, SurfaceView>,
    pub released: bool,
}

pub struct SurfaceView {
    pub base_addr: u64,
    pub size: usize,
    pub permissions: Permissions,  // RO / RW（永不 WX）
}

impl SurfaceRegistry {
    /// Owner 建立 surface
    pub fn register(&mut self, owner: ActorId) -> Result<SurfaceId>;
    
    /// Owner 命名 receivers
    pub fn share(&mut self, surface: SurfaceId, receivers: &[ActorId]) -> Result<()>;
    
    /// Receiver 取得 view
    pub fn attach(&mut self, surface: SurfaceId, receiver: ActorId) -> Result<SurfaceView>;
    
    /// Owner 釋放 surface
    pub fn release(&mut self, surface: SurfaceId) -> Result<()>;
}

/// Isolation 保證（Lean 4 證明目標）
/// - 兩個 actor 共享 frame → 必須是同一 surface 的 views
/// - 每個 view 必須是 owner 或 named receiver
/// - private frame → 只能映射到一個 address space
/// - W^X preservation：沒有 page 同時 writable 和 executable

4. STARK Attestation（與 zk_ecosystem 整合）
4.1 Actor Manifest 結構
// arctypon-abi/src/manifest.rs
#[derive(Debug, Clone)]
pub struct ActorManifest {
    /// Actor 名稱（namespace）
    pub name: String,
    
    /// Actor WASM module 的 BLAKE3 hash
    pub wasm_hash: [u8; 32],
    
    /// 請求的 capabilities（64-bit word）
    pub capabilities: u64,
    
    /// IPC endpoints
    pub endpoints: Vec<IpcEndpoint>,
    
    /// Publisher 簽名（Ed25519 + ML-DSA-65）
    pub signature: Signature,
    
    /// STARK attestation trailer（Poseidon hash）
    pub stark_trailer: StarkTrailer,
}

/// Actor spawn 驗證流程（參考 NØNOS）
pub fn spawn_verified_as(manifest: &ActorManifest) -> Result<CapabilityToken> {
    // 1. 驗證 signature（Ed25519 + ML-DSA-65）
    verify_signature(manifest)?;
    
    // 2. 驗證 STARK trailer（measurement 在 policy root 下）
    verify_stark_trailer(&manifest.stark_trailer)?;
    
    // 3. 驗證 capabilities 在 image ceiling 內
    if !image_ceiling().contains(manifest.capabilities) {
        return Err(SpawnError::ExceedsCeiling);
    }
    
    // 4. 建立 capability token
    let token = CapabilityToken {
        holder: manifest.actor_id,
        allowed_messages: manifest.capabilities,
        allowed_targets: derive_allowed_targets(manifest),
        expiry_tick: None,
        signature: sign_token(manifest.actor_id, manifest.capabilities),
    };
    
    Ok(token)
}

4.2 state_hash 密碼學強化
現有 state_hash（simple）：
state_hash = blake3::hash(&canonical_bytes)

未來 state_hash（ZK-enhanced）：
state_hash = STARK_verify(proof, manifest) ? proof_hash : abort

證明內容：
- Actor code 符合 manifest 宣告
- State transition 遵守 capability token
- 沒有 W^X violation
- 沒有 isolation violation

5. 形式化驗證路線圖（Lean 4 + Charon + Aeneas）
5.1 優先驗證目標（參考 NØNOS 5 大 headline properties）
Property
保證
優先級
Capability monotonicity
actor 持有的 capability 不超過 manifest 宣告
最高
Admission soundness
每個 live actor 都通過了所有 preflight checks
最高
Syscall-gate completeness
handler 只在 token allowlist 允許時運行
高
W^X preservation
沒有 page 同時 writable 和 executable
高
Isolation preservation
actors 只能通過 surface registry 共享 memory
高

5.2 Extraction Pipeline
Rust kernel code
    │
    ├─→ Charon（rustc MIR 提取）
    │
    ├─→ Aeneas（MIR → Lean 4）
    │
    └─→ Lean 4 formal model
         │
         └─→ Target: 1,600+ theorems（參考 NØNOS）

里程碑：
M1（6 月）：capability 系統 formality（500 theorems）
M2（12 月）：surface registry + W^X（1,000 theorems）
M3（18 月）：完整 kernel model（1,600 theorems）
5.3 預期發現的漏洞（參考 NØNOS）
NØNOS 形式化驗證發現 3 個真實漏洞，arctypon 應預期：
Admin grant 漏洞：capability delegation 不受限 → 修復為 grant envelope
W^X page-table writer 漏洞：map_page 無檢查 → 修復為拒絕 W^X
Admin revoke 漏洞：revoke 不受限 → 修復為 revoke bound
6. 工具鏈（借鑒 Asterinas OSDK）
6.1 cargo-arctypon 命令矩陣
命令
功能
new --actor <name>
建立 actor crate 脚手架（自動加 #[arctypon::actor]）
build --ring <core|sim|prod>
三環 build（scheme 繼承）
run --ring sim
在 user space 跑確定性模擬
test --ring sim --replay-seeds 0,1,42
重放測試門禁
debug --ring sim
GDB remote 除錯
replay --seed 42 --trace trace.json
重放驗證（逐位元 state_hash）
profile --ring sim
tick-based profiling（非 wall-clock）
verify-formal
跑 Lean 4 形式化驗證

6.2 ARCTYPON.toml Manifest
project_type = "kernel"
supported_archs = ["x86_64", "wasm32"]

[build]
features = ["no_std"]

[scheme."core"]                      # Core 環
[scheme."core".build]
features = ["no_std"]
no_std_assert = true

[scheme."sim"]                       # Host Sim 環
[scheme."sim".test]
replay_seeds = [0, 1, 42, 100, 999]
state_hash_assert = "bitwise"

[scheme."prod"]                      # Host Prod 環
[scheme."prod".run]
qemu_args = "-machine q35 -m 2G"
log_file = "serial.log"
with_daemons = [{ path = "tools/mock_network", args = [] }]

[scheme."wasm"]                      # WASM Guest 環
[scheme."wasm".build]
target = "wasm32-unknown-unknown"

7. 三環選型矩陣（最終決策）
環
職責
參考來源
關鍵紅線
Core
Capability checks + STARK verifier + actor scheduler
NØNOS ring 0
determinism + exhaustive_destructuring
Host Sim
Deterministic actor execution + replay testing
Asterinas user mode
determinism（same seed → same hash）
Host Prod
Real hardware + QEMU（參考 OSDK）
Asterinas OSDK
extension_safety
WASM Guest
Sandboxed actor execution
N/A（arctypon 獨有）
determinism + isolation
8. 候選 target_cards（分解為可執行任務）
8.1 短期（1-3 月）
target_capability_token_64bit：實作 64-bit capability token
target_grant_envelope：實作 grant envelope 模式
target_surface_registry：實作 surface registry
target_held_endpoints：實作 IPC ACL
target_arctypon_toml：ARCTYPON.toml manifest 規範
8.2 中期（3-6 月）
target_stark_manifest_attestation：Actor manifest 用 STARK 證明
target_cargo_arctypon_cli：cargo-arctypon 子命令工具
target_three_ring_build：三環 build 流程
target_replay_testing：重放測試門禁
8.3 長期（6-18 月）
target_lean4_capability_verification：Lean 4 驗證 capability 系統
target_lean4_surface_registry：Lean 4 驗證 surface registry
target_full_kernel_formality：完整 kernel formal model
9. 開放問題（待後續 research 解答）
Capability token 的 64 bits 是否足夠？（NØNOS 44 bits + arctypon user-defined 32 bits）
Grant envelope 的具體結構是否需要版本化？（ABI 演進）
Surface registry 是否適用於 actor model（vs capsule model）？
Lean 4 + Charon + Aeneas pipeline 是否支援 no_std embedded targets？
WASM guest 環如何實作 capability token（WASM 沒有 ring 分離）？
AGPL-3.0 授權下，arctypon 可以參考多少 NØNOS 的設計？（應該可以，因為 idea 不受版權保護）
10. 與其他 dev cards 的關係
why_ai_dev_need_many_rules.md：本卡是「為什麼需要這麼多規則」的具體實踐（capability system + exhaustive destructuring + determinism）
未來 dev cards：arctypon_actor_model_design.md（actor 模型細節）、
arctypon_state_hash_design.md（state_hash 密碼學設計）
11. 參考
6 張 research cards：nonos_microkernel、nonos_ring_separation、
asterinas_user_mode、asterinas_osdk、zk_ecosystem、zk_vm_miden_risc0
NØNOS 關鍵程式碼：src/security/capsule_manifest/verify/、
src/syscall/microkernel/capability/grant_rule.rs、src/kernel_core/surface_registry/
Asterinas OSDK：osdk/src/、book/src/osdk/guide/why.md
Lean 4 formal verification：verification/lean/、formal/

