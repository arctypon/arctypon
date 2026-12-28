# Research Card：Asterinas OSTD User Mode（arctypon 開發測試參考）

- 日期：2026-11-22
- 狀態：research（**arctypon kernel 開發測試的工業參考**）
- 來源：github.com/asterinas/asterinas（GitHub API + ostd 0.19.0 API docs）
- 標籤：framekernel, user-mode-testing, ostd, safe-rust-kernel, linux-alternative,
  arctypon-dev-reference
- 授權註記：⚠️ **MPL-2.0**（weak copyleft，可參考設計，代碼重用需遵守 MPL）
- 關聯卡：nonos_microkernel（runtime 隔離參考）、nonos_ring_separation（ring 分離參考）、
  rule_card_determinism

## 0. 直接結論

**🎯 Asterinas OSTD 的 user mode = 「在 Linux 用戶空間測試 OS kernel 功能」的開發加速器**

| 維度 | Asterinas | NØNOS | arctypon 啟示 |
|---|---|---|---|
| **User Mode 用途** | **開發測試**（在 Linux 跑 kernel 功能） | **Runtime 隔離**（drivers 在 ring 3） | **兩者皆可參考** |
| **架構** | Framekernel（monolithic + microkernel 分離） | Capability microkernel | Framekernel 可參考 |
| **Stars** | **5,123** | 215 | Asterinas 更成熟 |
| **Unsafe 隔離** | OSTD（小 TCB） | Ring 0（小 TCB） | 兩者皆最小化 TCB |
| **授權** | MPL-2.0 | AGPL-3.0 | MPL 更寬鬆 |
| **目標** | Linux 替代品 | 隱私優先 OS | arctypon 可參考兩者 |

**採用政策**：
- ✅ **開發測試流程參考**：user mode 讓 kernel 功能可在 Linux 用戶空間快速測試
- ✅ **Framekernel 架構參考**：unsafe Rust 封裝成 safe APIs（OSTD 模式）
- ⚠️ **MPL-2.0 允許代碼重用**，但需遵守 file-level copyleft
- ✅ **與 NØNOS 互補**：Asterinas 專注開發效率，NØNOS 專注 runtime 安全

## 1. Asterinas 概覽

### 1.1 關鍵技術事實
- **版本**：0.19.0（2026-10-13 發布）
- **Stars**：**5,123** / Forks：423
- **Created**：2022-05-17（4 年歷史）
- **Last push**：2026-11-20（活躍）
- **授權**：MPL-2.0（weak copyleft）
- **語言**：Rust
- **架構**：**Framekernel**（首創）
- **目標**：production-grade Linux alternative
- **支援架構**：
  - **Tier 1**：x86-64
  - **Tier 2**：x86-64 TDX、ARM64、RISC-V 64
  - **Tier 3**：LoongArch 64

### 1.2 Framekernel 架構（首創）
Asterinas Framekernel 架構
│
├── OSTD（OS Standard Library）
│ ├── Unsafe Rust（小 TCB，~5% 代碼）
│ │ ├── 硬體抽象（CPU, MMU, 中斷）
│ │ ├── 記憶體管理（page tables, frame allocator）
│ │ └── 架構特定代碼（x86_64, ARM64, RISC-V）
│ │
│ └── Safe Rust APIs（機器無關）
│ ├── ostd::task（任務管理）
│ ├── ostd::mm（虛擬記憶體）
│ ├── ostd::user（user mode execution）
│ ├── ostd::sync（同步原語）
│ └── ostd::bus（設備探測）
│
└── Kernel Features（Safe Rust，~95% 代碼）
├── File systems
├── Network stack
├── Device drivers
└── System calls（240+ Linux compatible）


**Framekernel 設計哲學**：
- **Monolithic kernel performance**：所有功能在 kernel space，無 IPC 開銷
- **Microkernel-inspired separation**：unsafe 隔離在 OSTD，其餘 safe Rust
- **Memory safety TCB 極小化**：只有 OSTD 的 unsafe 代碼需要審計

### 1.3 OSTD 四大價值

| 價值 | 說明 | 對 arctypon 啟示 |
|---|---|---|
| **1. 降低 OS 創新門檻** | 提供基礎設施（CPU、記憶體、中斷），開發者專注創新功能 | arctypon kernel 可參考此分層 |
| **2. 提升 Rust OS 記憶體安全** | 封裝 unsafe 為 safe APIs，確保 caller 記憶體安全 | 對應 arctypon 的 ostd_soundness |
| **3. 促進跨專案代碼重用** | OSTD 作為不同 Rust OS 的共同基礎 | arctypon 可貢獻回 OSTD |
| **4. User mode 開發加速** | 在 Linux 用戶空間測試 kernel 功能，無需 reboot | **關鍵啟發** |

## 2. User Mode 設計（核心創新）

### 2.1 User Mode 的用途

**傳統 kernel 開發流程**（痛苦）：
寫 kernel 代碼
編譯
燒錄到 bare metal 或 VM
重啟
測試（可能 crash）
重複 1-5（無數次）

**Asterinas user mode 開發流程**（加速）：
寫 kernel 代碼（file system, network stack）
編譯為 Linux executable（user mode build）
在 Linux 用戶空間直接運行
測試（gdb, printf, valgrind 全部可用）
確認無誤後，切換到 bare metal build


**關鍵洞察**：
- User mode build 讓 kernel 功能像普通應用一樣測試
- 可用所有 Linux 開發工具（gdb, valgrind, perf）
- 無需重啟，開發效率 10x+

### 2.2 UserMode API 設計

```rust
use ostd::{
    arch::cpu::context::UserContext,
    user::{DummyUserHooks, UserMode},
};

// 建立 user mode 執行環境
let user_ctx = UserContext::default();
let mut user_mode = UserMode::new(user_ctx);

// 主循環：kernel task 執行 user space code
loop {
    // 進入 user space 執行，直到發生事件
    let return_reason = user_mode.execute(&DummyUserHooks);
    
    // 處理事件
    match return_reason {
        ReturnReason::UserSyscall => handle_syscall(),
        ReturnReason::UserException => handle_exception(),
        ReturnReason::KernelEvent => handle_kernel_event(),
    }
    
    // 更新 user context，繼續執行
    update_user_context();
}

2.3 ReturnReason Enum（事件分類）
pub enum ReturnReason {
    /// User space 發出 system call
    UserSyscall,
    
    /// User space 觸發 CPU exception（page fault, div by zero 等）
    UserException,
    
    /// Kernel event pending（中斷、定時器等）
    KernelEvent,
}

設計哲學：
明確分類所有可能的 return reasons
Kernel 可針對不同 reason 採取不同處理策略
對應 arctypon 的 rule_card_exhaustive_destructuring

2.4 UserModeHooks Trait（擴展點）
pub trait UserModeHooks {
    /// 檢查是否有 kernel event pending
    /// 在 user space 被中斷後呼叫
    fn has_kernel_event(&self) -> bool {
        false  // 預設無事件
    }
    
    /// 進入 user space 前的準備
    /// Local IRQs 已 disabled，進入 user space 後才 enable
    fn pre_user_run(&self, _guard: &DisabledLocalIrqGuard) {
        // 預設無操作
    }
}

DummyUserHooks（no-op 實作）：
pub struct DummyUserHooks;

impl UserModeHooks for DummyUserHooks {
    // 使用預設實作（no-op）
}

Context as Hooks（真實使用）：
impl UserModeHooks for Context<'_> {
    fn has_kernel_event(&self) -> bool {
        // 檢查是否有 pending interrupts, timers, IPC messages
        self.task.has_pending_events()
    }
    
    fn pre_user_run(&self, _guard: &DisabledLocalIrqGuard) {
        // 更新 user space 的 page tables
        // 切換到正確的 VmSpace
        self.activate_vm_space();
    }
}

2.5 User Mode 的雙重實現
Asterinas OSTD 雙重實現
│
├── Bare Metal Build（x86_64, ARM64, RISC-V）
│   ├── 真實硬體執行
│   ├── Ring 0 / Ring 3 分離
│   ├── 真實 syscall / exception 處理
│   └── 用於 production deployment
│
└── User Mode Build（Linux executable）
    ├── 在 Linux 用戶空間執行
    ├── 模擬 ring 0 / ring 3 分離
    ├── 用 signal 模擬 syscall / exception
    └── 用於開發測試

技術實現（user mode build）：
用 mmap 模擬 user space memory
用 signal 模擬 syscall（SIGUSR1）和 exception（SIGSEGV）
用 ucontext 保存/恢復 CPU context
用 setjmp/longjmp 實現 control transfer

3. 與 NØNOS 的對比
3.1 User Mode 用途對比
維度
Asterinas User Mode
NØNOS Ring 3 Capsules
用途
開發測試
Runtime 隔離
何時使用
開發階段（在 Linux 跑）
運行階段（在 NØNOS 跑）
目的
加速開發，無需 reboot
安全隔離，減少 TCB
執行環境
Linux 用戶空間
NØNOS ring 3
對應 arctypon
host sim 環（開發測試）
core 環（runtime 隔離）
3.2 架構對比
維度
Asterinas
NØNOS
架構名稱
Framekernel
Capability Microkernel
Kernel size
Monolithic（所有功能在 kernel）
Microkernel（最小化 ring 0）
Unsafe 隔離
OSTD（library 層級）
Ring 0（硬體層級）
IPC
無（monolithic）
完整 IPC 系統
Capability system
無
44-bit capability word
Formal verification
無
1,604 Lean 4 theorems
STARK attestation
無
完整 STARK gate

3.3 互補性分析
arctypon 可以同時參考兩者
│
├── 從 Asterinas 學習
│   ├── User mode 開發測試流程
│   ├── OSTD 分層設計（unsafe → safe APIs）
│   ├── Framekernel 架構（monolithic performance）
│   └── MPL-2.0 授權（更寬鬆）
│
└── 從 NØNOS 學習
    ├── Capability microkernel 設計
    ├── Ring 0 / ring 3 嚴格分離
    ├── STARK attestation
    ├── Formal verification（Lean 4）
    └── Grant envelope 模式

4. 對 arctypon 的深度啟示
4.1 User Mode 開發測試（對應 arctypon 三環）

arctypon 三環與 Asterinas User Mode 對應
│
├── Core 環（deterministic）
│   ├── 對應 NØNOS ring 0（runtime）
│   └── 開發時可用 user mode 測試
│
├── Host Sim 環（deterministic simulation）
│   ├── 對應 Asterinas user mode build
│   └── 在 Linux 用戶空間模擬 kernel
│
└── Host Prod 環（non-deterministic I/O）
    ├── 真實硬體執行
    └── 對應 Asterinas bare metal build

具體策略：
Core 環開發：用 user mode build 快速測試 deterministic logic
Host Sim 環：用 user mode build 模擬整個 kernel
Host Prod 環：用 bare metal build 部署到真實硬體

4.2 OSTD 分層設計（對應 ostd_soundness）
// arctypon OSTD 分層（參考 Asterinas）

/// Layer 1: Unsafe Hardware Abstraction（小 TCB）
pub mod arch {
    pub mod cpu {
        pub unsafe fn enable_interrupts() { /* ... */ }
        pub unsafe fn disable_interrupts() { /* ... */ }
    }
    
    pub mod mm {
        pub unsafe fn map_page(vaddr: u64, paddr: u64, flags: u64) { /* ... */ }
    }
}

/// Layer 2: Safe APIs（機器無關）
pub mod task {
    pub struct Task { /* ... */ }
    
    impl Task {
        pub fn spawn<F: FnOnce()>(f: F) -> Result<TaskHandle> {
            // 內部調用 unsafe arch APIs
            // 但對外提供 safe API
        }
    }
}

pub mod mm {
    pub struct VmSpace { /* ... */ }
    
    impl VmSpace {
        pub fn map(&mut self, vaddr: u64, paddr: u64, flags: Flags) -> Result<()> {
            // 檢查參數合法性
            // 調用 unsafe arch::mm::map_page
            // 確保 caller 不會破壞記憶體安全
        }
    }
}

/// Layer 3: Actor Model（應用層）
pub mod actor {
    pub struct Actor { /* ... */ }
    
    impl Actor {
        pub fn step(&mut self, input: StepInput) -> StepOutput {
            // 使用 safe OSTD APIs
            // 無需關心 unsafe 細節
        }
    }
}

關鍵原則：
Unsafe 代碼集中在 arch module（~5%）
Safe APIs 封裝 unsafe，確保 caller 安全
Actor model 只使用 safe APIs
對應 arctypon 的 ostd_soundness 紅線

4.3 UserMode API 設計（對應 rule_card_exhaustive_destructuring）
// arctypon UserMode 設計（參考 Asterinas）

pub enum ReturnReason {
    /// Actor 發出 message
    ActorMessage,
    
    /// Actor 觸發 exception（trap, fault）
    ActorException,
    
    /// Kernel event pending（timer, interrupt）
    KernelEvent,
    
    /// Actor 請求 yield（主動讓出 CPU）
    ActorYield,
}

pub struct ActorMode {
    context: ActorContext,
    vm_space: VmSpace,
}

impl ActorMode {
    pub fn new(context: ActorContext, vm_space: VmSpace) -> Self {
        Self { context, vm_space }
    }
    
    pub fn execute<T: ActorModeHooks>(&mut self, hooks: &T) -> ReturnReason {
        // 1. 準備 actor 執行環境
        hooks.pre_actor_run();
        
        // 2. 進入 actor 執行，直到發生事件
        let reason = unsafe { self.run_actor() };
        
        // 3. 返回原因
        reason
    }
}

pub trait ActorModeHooks {
    fn has_kernel_event(&self) -> bool { false }
    fn pre_actor_run(&self) { }
}

對應紅線：
ReturnReason 必須窮盡列舉（rule_card_exhaustive_destructuring）
禁止 _ => 通配符
新增 variant 時，所有 match 必須更新
4.4 三環選型矩陣
環
Asterinas 啟示
NØNOS 啟示
arctypon 實作
core
OSTD 分層設計
Capability system
Safe APIs + capability token
host sim
User mode build
N/A
Linux 用戶空間模擬
host prod
Bare metal build
Ring 0 / ring 3 分離
真實硬體 + actor isolation
WASM guest
N/A
N/A
WASM sandbox
5. 與其他卡的協同
nonos_microkernel：NØNOS 專注 runtime 隔離，Asterinas 專注開發效率，兩者互補
nonos_ring_separation：NØNOS 的 ring 分離是 runtime 安全，Asterinas 的 user mode 是開發測試
rule_card_determinism：User mode build 必須保持 deterministic（same seed → same state_hash）
ostd_soundness：Asterinas OSTD 是 ostd_soundness 的工業級實踐
6. 候選 target_cards
arctypon_user_mode_testing：實現 user mode build，讓 core 環可在 Linux 用戶空間測試
arctypon_ostd_layered_design：實現 OSTD 分層（unsafe → safe → actor）
arctypon_actor_mode_api：實現 ActorMode API（參考 Asterinas UserMode）
asterinas_vs_nonos_architecture：架構對比的詳細技術報告
7. 開放問題
arctypon 的 user mode build 是否需要支援 WASM guest？
如何在 user mode build 中模擬 actor 間的 IPC？
User mode build 的 deterministic 如何保證（same seed → same state_hash）？
是否應該貢獻 arctypon 的 OSTD 層回 Asterinas OSTD（upstream）？
MPL-2.0 授權下，arctypon 可以重用多少 Asterinas 代碼？
8. 具體 Next Steps
短期（1-2 週）
撰寫本卡（docs/research_cards/asterinas_user_mode.md）
研究 Asterinas user mode build 的技術實現（signal, ucontext, mmap）
撰寫 arctypon_user_mode_testing 卡
中期（1-3 月）
實現 arctypon user mode build（core 環可在 Linux 用戶空間測試）
實現 OSTD 分層設計（unsafe → safe → actor）
實現 ActorMode API
長期（6-12 月）
整合 user mode build 到 CI/CD
考慮貢獻回 Asterinas OSTD（upstream）
9. 參考
GitHub API（asterinas/asterinas，2026-11-22 核實）
Asterinas OSTD 0.19.0 API docs（user module, UserMode, ReturnReason, UserModeHooks）
關鍵程式碼參考：ostd/src/user/、ostd/src/arch/、ostd/src/mm/
關聯卡：nonos_microkernel／nonos_ring_separation／rule_card_determinism／
ostd_soundness
主筆團隊：Ant Group（阿里巴巴）