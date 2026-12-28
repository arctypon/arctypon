# Research Card：NØNOS Ring Separation（arctypon OSTD 設計參考）

- 日期：2026-11-22
- 狀態：research（**arctypon OSTD 設計的 ring 分離參考**）
- 來源：NON-OS/microkernel（kernel/userland/drivers/security 四份文檔）
- 標籤：ring-separation, microkernel, capability-system, hardware-broker, driver-model,
  arctypon-reference
- 授權註記：⚠️ **AGPL-3.0-or-later**（僅參考設計，不複製代碼）
- 關聯卡：nonos_microkernel（總覽卡）、rule_card_extension_safety、ostd_soundness

## 0. 直接結論

**🎯 NØNOS 的 ring0/ring3 分離是 arctypon OSTD 的「工業級 reference」**

| Ring | NØNOS 職責 | arctypon 對應 |
|---|---|---|
| **Ring 0（Kernel）** | 物理記憶體、page tables、排程、capsule 驗證、capability checks、IPC 路由、hardware broker、IOMMU | **arctypon kernel**（OSTD core） |
| **Ring 3（Capsules）** | 驅動、服務、應用、Linux personality | **arctypon actors / host 環** |

**採用政策**：
- ✅ **設計哲學全面借鑒**：ring 0 最小化、capability token、hardware broker
- ✅ **對應 rule_card_extension_safety**：capability token 是 NØNOS 的核心安全機制
- ✅ **對應 ostd_soundness**：ring 0 只做「必須在 ring 0 做的事」
- ⚠️ **AGPL-3.0 限制代碼複製**，但設計理念可自由參考

## 1. Ring 0（Kernel）職責詳解

### 1.1 Ring 0 必須做的事（8 項）
NØNOS Ring 0 職責 │ arctypon 對應
─────────────────────────────────┼──────────────────────
接管 bootloader │ boot handoff
_start assembly │
kernel_entry │
│
擁有物理記憶體 │ frame allocator
page tables │ page tables
每個 process 的 address space │ address spaces
│
排程 processes 和 threads │ scheduler
所有 CPU │ SMP
│
驗證 capsule 並建立 process │ capsule spawn
STARK attestation │ state_hash
capability word 安裝 │ capability_token
│
路由 IPC 訊息 │ IPC router
檢查誰可以 send 給誰 │ capability checks
│
檢查每個 syscall 的 capability │ syscall gate
capability token 驗證 │ rule_card_extension_safety
│
Hardware broker │ hardware abstraction
將設備交給 driver capsules │ device grants
MMIO, DMA, IRQ, PIO │ IOMMU confinement
│
平台代碼 │ platform code
ACPI 讀取 │
PCI 掃描 │
IOMMU 啟動 │
時間、log、fatal error │

### 1.2 Ring 0 不做的事（關鍵設計決策）
NØNOS Ring 0 不做 │ 為什麼
─────────────────────────────────┼──────────────────────
❌ 設備驅動 │ 全部在 ring 3 capsules
disks, network cards │ 減少 TCB（Trusted Code Base）
Wi-Fi, USB, input, audio │ driver bug 不會 crash kernel
GPU │
│
❌ 服務 │ 全部在 ring 3 capsules
network stack │ 服務可以被替換/升級
file system service │
crypto │
keyring │
│
❌ Linux syscall ABI │ 由 Linux personality capsule 處理
只有 NONOS syscall 在 ring 0 │ 保持 kernel 純淨
Linux calls 由 capsule 回答 │
unknown numbers 回 ENOSYS │


### 1.3 Kernel 程式碼結構（src/ 27 folders）

| Folder | Files | Lines | 職責 |
|---|---:|---:|---|
| `src/arch` | 1,567 | 77,576 | 架構代碼（x86_64, aarch64 preview, riscv64） |
| `src/boot` | 61 | 3,235 | Boot handoff, early init, panic |
| `src/bus` | 19 | 1,153 | PCI scan, BAR assignment |
| `src/capabilities` | 72 | 3,754 | Capability list, bit helpers, token |
| `src/crypto` | 318 | 23,569 | Hashes, ciphers, signatures, RNG |
| `src/drivers` | 118 | 8,833 | PCI scan, VMD, virtio-rng probe |
| `src/elf` | 289 | 11,424 | ELF parsing, loading, ASLR |
| `src/fs` | 309 | 20,237 | Ramfs, VFS, block fs, procfs |
| `src/hardware` | 464 | 21,127 | **Hardware broker**, driver kernel-side |
| `src/interrupts` | 112 | 5,325 | IDT, APIC, PIC, timer interrupt |
| `src/ipc` | 26 | 2,132 | Inboxes, message envelope, router |
| `src/kernel_core` | 125 | 5,972 | Boot sequence, capsule spawn, surface registry |
| `src/memory` | 642 | 29,095 | Physical/virtual memory, paging, DMA, IOMMU |
| `src/process` | 259 | 16,535 | Process table, address spaces, scheduler |
| `src/security` | 419 | 23,531 | Capsule attestation, manifest checks, TPM |
| `src/syscall` | 286 | 14,644 | Syscall ABI, capability contract, dispatch |
| `src/userspace` | 364 | 16,457 | Kernel-side of capsules（only spawn logic） |

**關鍵洞察**：`src/userspace` 的規則是「no protocol logic lives in the kernel, only what spawning a capsule needs」——這確保 ring 0 不包含應用邏輯。

## 2. Ring 3（Capsules）模型詳解

### 2.1 Capsule 定義

Capsule = ELF + 3 個驗證檔案
│
├── ELF binary
│ └── static, position independent
│ └── target: x86_64-nonos-user
│ └── linker: -nostdlib -pie
│
├── NONOS ID certificate
│ └── publisher 的兩個 public keys
│ └── namespaces 該 publisher 可以簽名
│ └── capability ceiling（上限）
│
├── Manifest
│ └── ELF 的 BLAKE3 hash
│ └── namespace
│ └── IPC endpoints
│ └── 請求的 capabilities
│ └── publisher 簽名
│
└── Attestation trailer
└── STARK enrollment 的整個 capsule set
└── Poseidon hash, no trusted setup

### 2.2 Capsule Spawn 流程
Capsule Spawn 流程（6 步驟）
│
├── 1. Build
│ └── Capsule.mk → cargo build
│
├── 2. Sign
│ └── capsule-sign 產生 certificate + manifest
│
├── 3. Enroll
│ └── STARK enrollment 產生 attestation trailer
│
├── 4. Pack
│ └── 打包到 kernel image 或 file store
│
├── 5. Spawn gate
│ └── spawn_verified_as 驗證：
│ ├── boot profile
│ ├── certificate
│ ├── manifest + signatures
│ ├── ELF hash
│ ├── target
│ ├── endpoints
│ ├── capability grant
│ └── attestation trailer
│
└── 6. Admit
└── Kernel 從 verified manifest 計算 capability word
└── 建立 process with capability token


### 2.3 Capsule 分類（152 capsules）

| Service name | Count | 範例 |
|---|---|---|
| `app.*` | 29 | terminal, settings, browser, linux |
| `driver.*` | 18 | nvme0, rtl8821ce0, hda0 |
| `net.*` | 12 | core, sockets, nym, anon |
| `tool.*` | 11 | ripgrep, grex, model-fetch |
| 其他 | 27 | vfs_pool, keyring, policy, compositor, wm |

### 2.4 Runtimes

- **大多數 capsules**：`no_std` on `nonos_libc`（userland side of kernel ABI）
- **17 個 capsules**：使用 `std` through NONOS platform layer（`toolchain/nonos-std/`）

## 3. Driver Model（Hardware Broker）

### 3.1 Driver 作為 Capsule
Driver Capsule 生命週期（5 步驟）
│
├── 1. List devices
│ └── MkDeviceList：查詢 broker table
│
├── 2. Claim device
│ └── MkDeviceClaim：claim 一個設備
│
├── 3. Take grants
│ └── MMIO grant：記憶體映射 I/O
│ └── DMA grant：直接記憶體存取
│ └── IRQ grant：中斷
│ └── PIO grant：port I/O
│
├── 4. Serve device
│ └── IPC service endpoint
│ └── 為 clients 提供服務
│
└── 5. Release
└── 停止或 exit 時釋放所有 grants


### 3.2 Hardware Broker 設計

**核心原則**：
- Driver capsule **永遠不直接 map 物理記憶體**
- Driver capsule **永遠不執行 `in` 或 `out` 指令**
- 所有硬體存取都透過 broker 請求 grants
- Broker **記錄每個 grant**，可以撤銷

**Broker Table 結構**：

```rust
// 每個設備記錄（176 bytes）
struct DeviceRecord {
    device_id: u64,        // PCI function 或 platform ID
    device_type: DeviceType,
    pci_address: Option<PciAddress>,
    mmio_regions: Vec<MmioRegion>,
    dma_regions: Vec<DmaRegion>,
    irq: Option<u8>,
    pio_ports: Vec<PioPort>,
    claimed_by: Option<Pid>,
    // ... 其他欄位
}

3.3 Who May Talk to a Driver（Held Endpoints）
Endpoint
Who may send
driver.virtio_net0, driver.e1000_0
net.core, net.l2
driver.iwlwifi0, driver.rtl8821ce0
net.core, app.settings
driver.ps2_kbd0, driver.usb_hid0
no capsule（only kernel's own sends）
driver.xhci0
driver.usb_hid0, driver.usb_msc0
driver.virtio_gpu0
compositor
driver.hda0
audio.server
關鍵設計：某些 driver endpoints 是 held endpoints，只對特定服務開放，防止未經授權的存取。
3.4 Drivers Inside the Kernel（3 個例外）
只有 3 個 driver modules 留在 ring 0：
PCI enumeration：初始硬體掃描
DMA validators（validate_dma_buffer）：安全檢查
virtio-rng entropy driver（init_virtio_rng）：boot-time entropy
Static check 確保：src/drivers/ 下不能有其他 driver 代碼（unexpected_drivers test）。

4. Security Model（Capability System）
4.1 Syscall Gate
Syscall 流程
│
├── 1. Trap handler
│   └── syscall::entry::handle_syscall
│
├── 2. ABI registry check
│   └── 拒絕未知的 syscall number
│
├── 3. Contract dispatch
│   └── contract::dispatch 執行 resolver：
│       ├── token signature
│       ├── token expiry
│       ├── token revocation
│       ├── boot session
│       ├── ASID binding
│       ├── revocation epoch
│       └── **allowlist bit for the call**
│
└── 4. Handler execution
    └── handle_syscall_dispatch 到達 handler

4.2 Capability Token 結構
struct CapabilityToken {
    subject_pid: Pid,           // 持有者
    epoch: u64,                  // revocation epoch
    permissions: u64,            // capability word（44 bits used）
    allowlist: Bitmap,           // 允許的 syscalls
    signature: Signature,        // MAC
    expiry: Option<Timestamp>,   // 可選過期時間
}

每個 syscall 檢查：
Token 是 caller 自己的
Token 是 current（未被 revoked）
Token 的 allowlist 允許該 syscall number

4.3 IPC Security
IPC Send 檢查
│
├── 1. Caller capability check
│   └── 必須持有 IPC capability
│
├── 2. Receiver existence check
│   └── receiver pid 必須存在
│
├── 3. Held endpoint check
│   └── 如果 receiver endpoint 是 held，
│       caller 必須在 allowed senders 列表中
│
└── 4. Message size check
    └── 不超過 IPC message limit

5. 對 arctypon 的深度啟示
5.1 Ring 分離策略
arctypon Ring 分離（參考 NØNOS）
│
├── Ring 0（arctypon kernel / OSTD core）
│   ├── 物理記憶體管理（frame allocator）
│   ├── Page tables 和 address spaces
│   ├── Scheduler（actor 排程）
│   ├── Actor manifest 驗證（state_hash）
│   ├── Capability token 檢查（rule_card_extension_safety）
│   ├── IPC 路由（actor messages）
│   ├── Hardware abstraction（device grants）
│   └── Platform code（boot, ACPI, IOMMU）
│
└── Ring 3（arctypon actors / host 環）
    ├── Actor 邏輯（application logic）
    ├── Service actors（network, storage, crypto）
    ├── Driver actors（hardware drivers）
    └── Host services（非確定性 I/O）

5.2 Capability Token 設計（對應 rule_card_extension_safety）
// arctypon capability token（參考 NØNOS）
#[derive(Debug, Clone, Copy)]
pub struct CapabilityToken {
    /// 持有者 actor ID
    pub holder: ActorId,
    
    /// 允許的 message types（bitmask）
    pub allowed_messages: u64,
    
    /// 允許的 target actors（bitmask 或 list）
    pub allowed_targets: u64,
    
    /// 過期 tick（可選）
    pub expiry_tick: Option<u64>,
    
    /// 簽名（HMAC 或 signature）
    pub signature: [u8; 32],
}

// Actor message 必須攜帶 token
pub struct ActorMessage {
    pub from: ActorId,
    pub to: ActorId,
    pub msg_type: MessageType,
    pub payload: Vec<u8>,
    pub capability_token: CapabilityToken,  // ← 關鍵
}

// Kernel 檢查 token
fn check_capability(token: &CapabilityToken, msg: &ActorMessage) -> Result<()> {
    // 1. 檢查 holder 是否匹配 from
    if token.holder != msg.from { return Err(CapabilityError::InvalidHolder); }
    
    // 2. 檢查 msg_type 是否在 allowed_messages 中
    if !token.allowed_messages.contains(msg.msg_type.bit()) {
        return Err(CapabilityError::MessageTypeNotAllowed);
    }
    
    // 3. 檢查 to 是否在 allowed_targets 中
    if !token.allowed_targets.contains(msg.to.bit()) {
        return Err(CapabilityError::TargetNotAllowed);
    }
    
    // 4. 檢查 expiry
    if let Some(expiry) = token.expiry_tick {
        if current_tick() > expiry {
            return Err(CapabilityError::TokenExpired);
        }
    }
    
    // 5. 驗證 signature
    if !verify_signature(token, msg) {
        return Err(CapabilityError::InvalidSignature);
    }
    
    Ok(())
}

5.3 Hardware Broker 模式（對應 ostd_soundness）
// arctypon hardware broker（參考 NØNOS）
pub struct HardwareBroker {
    devices: BTreeMap<DeviceId, DeviceRecord>,
    grants: BTreeMap<GrantId, Grant>,
}

impl HardwareBroker {
    /// Driver actor 請求 MMIO grant
    pub fn request_mmio(
        &mut self,
        requester: ActorId,
        device_id: DeviceId,
        region: MmioRegion,
    ) -> Result<GrantId> {
        // 1. 檢查 requester 是否持有 Driver capability
        if !requester.has_capability(Capability::Driver) {
            return Err(BrokerError::NoDriverCapability);
        }
        
        // 2. 檢查 device 是否未被 claim
        let device = self.devices.get(&device_id).ok_or(BrokerError::DeviceNotFound)?;
        if device.claimed_by.is_some() {
            return Err(BrokerError::DeviceAlreadyClaimed);
        }
        
        // 3. 檢查 region 是否在 device 的 MMIO 範圍內
        if !device.mmio_regions.contains(&region) {
            return Err(BrokerError::InvalidMmioRegion);
        }
        
        // 4. 建立 grant
        let grant_id = GrantId::new();
        let grant = Grant {
            grant_id,
            grantee: requester,
            device_id,
            grant_type: GrantType::Mmio(region),
        };
        
        // 5. 記錄 grant
        self.grants.insert(grant_id, grant);
        
        // 6. 標記 device 為 claimed
        self.devices.get_mut(&device_id).unwrap().claimed_by = Some(requester);
        
        Ok(grant_id)
    }
    
    /// 撤銷 grant
    pub fn revoke_grant(&mut self, grant_id: GrantId) -> Result<()> {
        let grant = self.grants.remove(&grant_id).ok_or(BrokerError::GrantNotFound)?;
        
        // 釋放 device
        if let GrantType::Mmio(_) | GrantType::Dma(_) = grant.grant_type {
            let device = self.devices.get_mut(&grant.device_id).unwrap();
            device.claimed_by = None;
        }
        
        Ok(())
    }
}

5.4 Held Endpoints 模式（限制 IPC 通訊）
// arctypon held endpoints（參考 NØNOS）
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

5.5 三環選型矩陣
環
NØNOS 啟示
arctypon 實作
core（kernel）
Ring 0：capability checks, IPC routing, hardware broker
OSTD core：actor manifest 驗證, capability token 檢查, IPC 路由
host sim
Ring 3 capsules（deterministic）
Actor logic（deterministic）
host prod
Ring 3 capsules（含 non-deterministic I/O）
Actor logic + host services（non-deterministic）
WASM guest
N/A（NØNOS 不支援 WASM）
Actor logic（sandboxed）
6. 與其他卡的協同
nonos_microkernel：本卡是其深化（專注 ring 分離）
rule_card_extension_safety：capability token 是其工業級實作
ostd_soundness：ring 0 最小化是其完美實踐
zk_ecosystem：STARK attestation 對應 actor manifest hash
zk_vm_miden_risc0：zkVM 可作為 capsule 的驗證機制
7. 候選 target_cards
arctypon_capability_token_impl：實現 capability token 系統
arctypon_hardware_broker：實現 hardware broker 模式
arctypon_ipc_router_with_held_endpoints：實現 IPC router with held endpoints
arctypon_actor_manifest_attestation：用 STARK 證明驗證 actor manifest
8. 開放問題
arctypon 的 capability token 應該是多少 bits？（NØNOS 用 44，建議 64）
Hardware broker 是否適用於 actor model（vs capsule model）？
Held endpoints 是否適用於 actor IPC（vs capsule IPC）？
arctypon 是否需要 IOMMU confinement（x86_64 target）？
如何在 WASM guest 環實作 capability token（WASM 沒有 ring 分離）？
9. 具體 Next Steps
短期（1-2 週）
撰寫本卡（docs/research_cards/nonos_ring_separation.md）
設計 arctypon capability token 結構（64 bits）
撰寫 arctypon_capability_token_impl 卡
中期（1-3 月）
實現 capability token 系統（core 環）
實現 hardware broker（core 環，x86_64 target）
實現 IPC router with held endpoints（core 環）
長期（6-12 月）
整合 STARK attestation（與 zk_ecosystem 卡整合）
形式化驗證 capability 系統（Lean 4）
10. 參考
NON-OS/microkernel（kernel/userland/drivers/security 四份文檔，2026-11-22 抓取）
關鍵程式碼參考：src/hardware/broker/、src/syscall/、src/ipc/、
src/capabilities/、src/kernel_core/process_spawn/
關聯卡：nonos_microkernel／rule_card_extension_safety／ostd_soundness／
zk_ecosystem／zk_vm_miden_risc0
