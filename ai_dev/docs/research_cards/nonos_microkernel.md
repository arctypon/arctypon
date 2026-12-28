# Research Card：NØNOS Microkernel（arctypon kernel 實際參考）

- 日期：2026-11-22
- 狀態：research（**arctypon kernel 設計的實際工業參考**）
- 來源：github.com/NON-OS/microkernel（GitHub API + 9 份 overview 文檔全文）
- 標籤：capability-microkernel, stark-attestation, lean4-verification, ring3-everything,
  amnesic-os, arctypon-reference
- 授權註記：⚠️ **AGPL-3.0-or-later**（copyleft，arctypon 無法直接複製代碼）
- 關聯卡：rule_card_extension_safety（capability 模型直接對應）、
  rule_card_determinism（STARK 確定性）、zk_ecosystem（STARK backend）、
  zk_vm_miden_risc0（ZK VM 對位）

## 0. 直接結論

**🎯 NØNOS = arctypon kernel 的「工業級 reference implementation」**

| 維度 | NØNOS 0.9.3 | 對 arctypon 的意義 |
|---|---|---|
| **Stars / Forks** | 215 / 16 | 新興專案（2025-08 啟動），極活躍（2026-11-22 pushed） |
| **架構** | Capability microkernel + ring 3 everything | **arctypon kernel 的直接參考** |
| **程式碼量** | ~390K LOC Rust + 152 capsules | 工業級規模（5 年計畫） |
| **Formal proof** | 1,604 Lean 4 定理 | 發現 3 個真實漏洞，證明形式化驗證的價值 |
| **STARK** | Poseidon hash，no trusted setup | 與 arctypon state_hash 路線契合 |
| **授權** | AGPL-3.0（copyleft） | ⚠️ 只能參考設計，不能複製代碼 |

**採用政策**：
- ✅ **設計哲學全面借鑒**：capability word、grant envelope、surface registry、amnesic boot
- ⚠️ **代碼不能複製**：AGPL-3.0 與 arctypon 可能的 MIT/Apache-2.0 衝突
- ✅ **形式化驗證路線圖參考**：Charon + Aeneas extraction pipeline、Lean 4 formal model
- ✅ **STARK attestation 整合模式參考**：capsule admission 流程

## 1. NØNOS 概覽

### 1.1 一句話描述
> "An operating system where every program runs in a box. The box is a short list in the program's signed listing, and every call the program makes is checked against it."

### 1.2 核心技術事實
- **版本**：0.9.3（release）
- **Created**：2025-08-23（15 個月歷史）
- **Last push**：**2026-11-22**（今天！極活躍）
- **Repo size**：1.09 GB（含 userland 和 evidence）
- **語言**：Rust 100%
- **授權**：AGPL-3.0-or-later
- **維護者**：NON-OS org（eKisNonos 主筆）
- **Lean 版本**：4.15.0（pinned）
- **Build**：Nix flakes + reproducible builds

### 1.3 系統規模（0.9.3）

| 項目 | 數量 | 說明 |
|---|---|---|
| **Kernel Rust files** | 7,579 | src/ 下 |
| **Userland Rust files** | 31,674 | userland/ 下 |
| **Capsules** | 152 | signed programs |
| **Driver capsules** | 67 | 18 類驅動 → 67 個 driver capsules |
| **Capability bits** | 44 | 定義在 abi/caps.toml |
| **Syscalls** | 190 | ABI registry 解析 |
| **Proof crates** | 223 | *_proofs 目錄 |
| **Lean 4 theorems** | 1,604 | verification/lean/ |
| **Extracted functions** | 1,176 | Charon + Aeneas |
| **Kani harnesses** | 115 | userland/ 下 |
| **Evidence dirs** | 57 | docs/release-evidence/0.9.3/ |

## 2. 核心設計原則（對 arctypon 最有價值）

### 2.1 Capability Microkernel（對應 rule_card_extension_safety）

**NØNOS 的 7 大原則**：
NØNOS 設計原則 │ arctypon 對應紅線
────────────────────────────────┼───────────────────────────
Least privilege by capability│ rule_card_extension_safety
word（44 bits） │ （capability_token）
│
Drivers run in ring 3 │ ostd_soundness
│ （最小化 TCB）
│
Everything that runs is │ rule_card_determinism
signed and measured（STARK） │ （state_hash）
│
Amnesic by default │ 隱私設計哲學
│ （manifest atomicity）
│
Refuse rather than fall back │ 窮盡解構精神
│ （明確失敗）
│
Small files, mod.rs only │ 模組化哲學
declares │ （explain_cards 精神）
│
Proofs live next to the code │ formal verification
（Lean 4 in tree） │ （未來路線）


### 2.2 Capability Word 設計

**44 bits 分佈**（定義在 `abi/caps.toml`）：

```rust
// NØNOS capability bits（示意）
pub struct CapabilityWord(u64);  // 只使用低 44 bits

// 關鍵 bits（部分）
const ADMIN: u64           = 1 << 0;   // 已被拆分（見 bugs found）
const NETWORK: u64         = 1 << 1;   // 網路存取
const MEMORY: u64          = 1 << 2;   // mmap/munmap
const IPC: u64             = 1 << 3;   // IPC send
const CORE_EXEC: u64       = 1 << 4;   // spawn capsule
const GRAPHICS_SURFACE: u64= 1 << 5;   // surface registry
const ACPI_OWNER: u64      = 1 << 6;   // 取代原 Admin
const POLICY_PUSH: u64     = 1 << 7;   // 取代原 Admin
const POWER_CONTROL: u64   = 1 << 8;   // 取代原 Admin
// ... 其他 35 bits

Grant Envelope 模式（關鍵創新）：
// 每個 capsule spawn 時記錄 grant envelope
struct GrantEnvelope {
    manifest_required: u64,  // manifest 宣告的 required bits
    manifest_optional: u64,  // manifest 宣告的 optional bits
    image_ceiling: u64,       // image 的 ceiling
    boot_profile_trim: u64,   // boot profile 的 trim
    installed_word: u64,      // 實際安裝的 word
}

// grant syscall 時檢查
fn grant_decision(caller: &Capsule, target: &Capsule, bits: u64) -> Result<()> {
    // 1. caller 必須持有 Admin 和要 grant 的 bits
    if !caller.has(ADMIN | bits) { return Err(...); }
    
    // 2. 要 grant 的 bits 必須在 target 的 envelope 內
    if !target.envelope.contains(bits) { return Err(...); }
    
    // 3. 通過才能 grant
    Ok(())
}

對 arctypon 的啟示：
capability_token 應定義為固定 bits（如 64 bits）
引入 grant envelope 概念：capability delegation 不能超過 manifest 宣告
Admin capability 應拆分為更細粒度（避免單一 holder 擁有過大權力）

2.3 Surface Registry（capsule 間共享 memory）
Surface Registry 設計
│
├── Slot（surface 的 slot）
│   ├── owner: Pid
│   ├── receivers: Vec<Pid>（project 命名的寫入者）
│   ├── views: Vec<Process>（持有 view 的 processes）
│   └── released: bool
│
├── Share 操作
│   ├── register（owner 建立 surface）
│   ├── share（owner 命名 receivers）
│   ├── attach（receiver 取得 view）
│   └── release（owner 釋放）
│
└── Isolation 保證
    ├── 兩個 capsule 共享 frame → 必須是同一 surface 的 views
    ├── 每個 view 必須是 owner 或 named receiver
    └── private frame → 只能映射到一個 address space

對 arctypon 的啟示：
actor 間共享 memory 應走 surface registry，而非 direct pointer
每個 shared region 必須有明確的 owner 和 receivers
teardown 必須 drop 所有 rights

3. STARK Attestation Gate
3.1 Attestation 流程
Capsule Admission 流程
│
├── 1. Loader 驗證
│   ├── kernel signature（Ed25519 + ML-DSA-65）
│   └── kernel STARK trailer
│
├── 2. Kernel 驗證 loader
│   └── check_bootloader（雙向驗證）
│
├── 3. Capsule spawn 驗證
│   ├── Certificate check（Ed25519 + ML-DSA-65）
│   ├── Manifest check（capability word 在 ceiling 內）
│   ├── STARK proof check（measurement 在 policy root 下）
│   └── Attestation binding（proof 綁定到當前 image）
│
└── 4. Capability installation
    └── 只安裝 manifest 宣告的 capabilities

3.2 STARK 技術細節
Hash：Poseidon（arithmetization-friendly）
Protocol：lifted STARK（來自 Plonky3 組件）
No trusted setup：hash-based，無 pairing
Fiat-Shamir transcript：標準轉換
Verifier size：極小（kernel 內）
Prover：只在 enrolling host 運行（nonos-stark-enroll）
對 arctypon 的啟示：
actor manifest 可用 STARK 證明（見 zk_ecosystem 卡）
驗證在 core 環（small verifier），證明生成在 host 環
使用 Poseidon 而非 BLAKE3（對 ZK 友好）
4. Formal Verification（Lean 4）
4.1 五大 Headline Properties
Property
保證
發現的 bug
Capability monotonicity
capsule 持有的 capability 不超過 manifest 宣告
Admin grant bug（已修復為 grant envelope）
Admission soundness
每個 live capsule 都通過了 preflight checks
-
Syscall-gate completeness
handler 只在 token allowlist 允許時運行
-
W^X preservation
沒有 page 同時 writable 和 executable
AddressSpace::map_page 無檢查（已修復）
Isolation preservation
capsules 只能通過 surface registry 共享 memory
-
4.2 形式化驗證的價值：真實漏洞發現
Admin grant bug（關鍵案例）：
// 舊的 grant rule（漏洞）
fn sys_cap_grant(caller, target, bits) {
    if caller.has(ADMIN) {
        target.word |= bits;  // 任意 grant！
    }
}

// 漏洞後果：
// capsule_acpi 持有 Admin + Driver + Irq，並解析 firmware AML
// 若 AML parser 有漏洞，可將 Driver + Irq + Admin grant 給任意 process

修復：Grant Envelope
// 新的 grant rule
fn sys_cap_grant(caller, target, bits) {
    // 1. caller 必須持有 Admin 和要 grant 的 bits
    if !caller.has(ADMIN | bits) { return Err(...); }
    
    // 2. 要 grant 的 bits 必須在 target 的 envelope 內
    if !target.envelope.contains(bits) { return Err(...); }
    
    // 3. 通過才能 grant
    target.word |= bits;
}

Lean 證明了修復的有效性：
AdminGrant.old_rule_grant_exceeds_admitted：構造反例，證明舊規則違反 monotonicity
AdminGrant.fixed_rule_refuses_the_old_witness：證明新規則拒絕該反例
capability_monotonicity：證明修復後整個系統滿足 monotonicity
對 arctypon 的啟示：
形式化驗證能發現真實漏洞（不是理論練習）
引入 Lean 4 + Charon + Aeneas extraction pipeline（Rust → Lean）
優先驗證 capability 系統（最容易出錯的部分）

4.3 Extraction Pipeline
Rust kernel code
    │
    ├─→ Charon（rustc MIR 提取）
    │
    ├─→ Aeneas（MIR → Lean）
    │
    └─→ Lean 4 formal model
         │
         └─→ 1,604 theorems（驗證 extracted code）

統計：
393 extraction crates
1,176 extracted functions
190 of 190 syscalls 的 capability check 被 proved equal to model
5. 與 arctypon 的深度對應
5.1 概念映射
NØNOS 概念
arctypon 對應
說明
Capsule
Actor
signed program with capability word
Capability word
capability_token
44 bits / 64 bits
Manifest
actor manifest
宣告 capsule/actor 的 capabilities
Surface Registry
shared memory region
actor 間共享 memory 的安全機制
Grant Envelope
capability delegation bound
限制 delegation 不超過 manifest
Image ceiling
OSTD policy ceiling
core 環的 capability 上限
Boot profile trim
環配置
sim/prod/wasm 環的能力 trim
STARK attestation
state_hash + manifest hash
驗證 actor 行為符合宣告
IOMMU confinement
DMA isolation
設備 DMA 限制（future）
Amnesic boot
無狀態 core 環
core 環不寫盤
5.2 紅線對應
arctypon 紅線
NØNOS 對應機制
rule_card_determinism
STARK proof（same capsule → same measurement）
rule_card_exhaustive_destructuring
Lean 4 窮盡證明（1,604 theorems）
rule_card_extension_safety
Capability word + grant envelope
ostd_soundness
Ring 0 最小化 + ring 3 everything
5.3 可借鑒的設計模式
優先級排序：
Grant Envelope 模式（最高優先）
解決 capability delegation 的安全性問題
直接對應 rule_card_extension_safety
防止 Admin-like 漏洞
Surface Registry（高優先）
actor 間共享 memory 的安全機制
取代 direct pointer sharing
明確的 owner/receiver 模型
Capability word 拆分（高優先）
避免單一 Admin capability
細粒度 capability bits
manifest 宣告 + envelope 限制
STARK attestation gate（中優先）
actor manifest 用 STARK 證明
Poseidon hash（ZK-friendly）
與 zk_ecosystem 卡整合
Lean 4 formal model（長期路線）
Charon + Aeneas extraction
優先驗證 capability 系統
與 exhaustive_destructuring 紅線互補
6. 與 arctypon 的差異（需要調整）
維度
NØNOS
arctypon 調整
授權
AGPL-3.0（copyleft）
不能複製代碼，只能參考設計
Scope
完整 OS（drivers/desktop/browser）
專注 microkernel core，不含完整 userland
Target
x86_64 only（aarch64 preview）
多 target（x86_64/wasm/embedded）
Anonymity
Nym + Anyone（強隱私）
可選，不內建
Linux personality
完整 Linux syscalls
不需要，專注 actor model
Wallet
內建 BIP39/HD keys
不需要，专注 computation
7. 候選 target_cards
arctypon_capability_word_design：定義 arctypon 的 capability token bits（參考 NØNOS 44 bits）
grant_envelope_pattern：實現 grant envelope 模式，限制 capability delegation
surface_registry_for_actors：actor 間共享 memory 的 surface registry 機制
stark_attestation_for_actor_manifest：用 STARK 證明驗證 actor manifest
lean4_verification_roadmap：arctypon 的 Lean 4 形式化驗證路線圖
arctypon_vs_nonos_architecture：架構對比的詳細技術報告
8. 開放問題
arctypon 的 capability token 應該是多少 bits？（NØNOS 用 44，建議 64 對齊 u64）
Grant envelope 的具體結構應該如何設計？
Surface registry 是否適用於 actor model（vs capsule model）？
Lean 4 + Charon + Aeneas pipeline 是否支援 no_std embedded targets？
AGPL-3.0 授權下，arctypon 可以參考多少 NØNOS 的設計？（應該可以，因為 idea 不受版權保護）
arctypon 是否需要 IOMMU confinement（x86_64 target）？
9. 具體 Next Steps
短期（1-2 週）
撰寫本卡（docs/research_cards/nonos_microkernel.md）
抓取 NØNOS 的 abi/caps.toml（44 capability bits 定義）
抓取 src/syscall/microkernel/capability/grant_rule.rs（grant envelope 實作）
抓取 src/kernel_core/surface_registry/（surface registry 實作）
中期（1-3 月）
設計 arctypon 的 capability word（64 bits）
實現 grant envelope 模式（core 環）
實現 surface registry（core 環）
撰寫 arctypon_capability_word_design 卡
長期（6-12 月）
引入 Lean 4 + Charon + Aeneas extraction pipeline
形式化驗證 capability 系統
整合 STARK attestation（與 zk_ecosystem 卡整合）
10. 參考
GitHub API（NON-OS/microkernel，2026-11-22 核實）
9 份 overview 文檔全文：README、overview/README、mission、architecture、
design-principles、threat-model、glossary、faq、proving-the-kernel
關鍵程式碼參考：src/security/capsule_manifest/verify/、
src/syscall/microkernel/capability/grant_rule.rs、
src/kernel_core/surface_registry/、
verification/lean/、formal/
關聯卡：rule_card_extension_safety／rule_card_determinism／
rule_card_exhaustive_destructuring／ostd_soundness／zk_ecosystem／
zk_vm_miden_risc0
主筆者：eKisNonos（Lean 4 proof work，2026-11-02 撰寫 proving-the-kernel）