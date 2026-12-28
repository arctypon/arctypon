# Research Card：OSTD Soundness 教義（framekernel 信任邊界）

- 日期：2026-11-20
- 狀態：research（尚未蒸餾為 target_card）
- 來源：asterinas.github.io/book/ostd/（overview + soundness 全八頁：index、
  what-soundness-means、sensitivity-classification、safe-memory-management、
  safe-user-kernel-interactions、safe-kernel-peripheral-interactions、
  safe-kernel-logic、safe-policy-injection）
- 標籤：framekernel, soundness, tcb, typed-untyped, capability, policy-injection
- 授權註記：OSTD 為 MPL-2.0（檔案級 copyleft）；作依賴使用不限本專案授權，
  修改其源檔須保持 MPL-2.0。對比 envfs（無授權）：本卡上游可合法复用。
- 關聯卡：`ostd_api_tour.md`（姊妹卡，API/工具鏈）；
  rule_card_extension_safety（NØNOS/NixOS/Bedrock 啟發）——本卡是該紅線的上游強制版。

## 1. TL;DR
OSTD = Asterinas framekernel 中**唯一允許 unsafe 的 crate** = 記憶體安全 TCB。
保證：「任何 safe API 呼叫序列 + 任意用戶程式／外設行為 → 不得觸發 UB」。
soundness ≠ correctness：邏輯 bug 可崩潰／死鎖／餓死，但絕不靜默腐蝕記憶體。
arctypon 建於其上，等於繼承此保證——我們的三環信任模型是 framekernel 再加一環。

## 2. 三層 UB 威脅（OSTD 必須同時防禦）
| 層級 | 內容 | 防線 |
|---|---|---|
| 語言級 | data race、UAF、 dangling、type confusion、aliasing 違規、未初始化讀取 | safe Rust 編譯期防；OSTD unsafe 不得重新引入 |
| 環境級 | stack 越過 guard page、heap 腐蝕、code page 被 DMA 改寫 | guard page、typed frame、IOMMU |
| 架構級 | CR0–CR4/MSR、page table、IDT、IOMMU 誤配置（編譯器不可見） | 敏感資源永不暴露（§4） |
分析以 x86-64 為標的，論證可泛化。

## 3. 信任模型（威脅邊界）
- 信任：rustc/core/alloc、OSTD 自身、bootloader/固件（memory map/ACPI）、
  核心硬體（CPU/記憶體控制器/IOMMU）。
- **不信任**：所有 safe-Rust OS 服務（drivers/FS/網路/IPC）、注入政策
  （scheduler/allocator 可為惡意）、用戶程式（任意指令/syscall）、
  外設（任意 DMA/中斷/MMIO 回應）。
- 特權邊界 = OSTD 的 **public safe API surface**；其餘一律 `#![deny(unsafe_code)]`。

## 4. 敏感度分類（核心設計原則）
> 敏感資源留在框架內（soundness）；不敏感資源移出去（minimality）。
| 資源類 | 敏感（永不暴露） | 不敏感（安全暴露） |
|---|---|---|
| CPU | kernel-mode 暫存器/traps（boot 設定、IDT 內部） | user-mode 暫存器（UserContext+消毒）/traps（callback） |
| 記憶體 | kernel code/stack/heap/PT/metadata → typed frames | user VM（VmSpace）、untyped 頁（UFrame/USegment，僅 POD） |
| 裝置 | APIC/IOMMU/PIC → IoMem<Sensitive> pub(crate) | 外設 MMIO/PIO（acquire）、IRQ（IrqLine）、DMA（限 untyped） |
IoMemAllocator/IoPortAllocator 於 boot **移除敏感範圍**後才開放 acquire；
敏感 port 經 `sensitive_io_port!` 宏放入 `.sensitive_io_ports` linker section。

## 5. 五大機制與關鍵 invariant（摘要）
1. **Typed/untyped 記憶體（基石）**：typed frame 承載 Rust 物件（aliasing 假設成立）；
   untyped 僅經 VmReader/VmWriter **POD 拷貝**（volatile，永不建立 &T/&mut T）
   → 用戶/DMA 的外部修改無法違反 aliasing。編譯期把關：`Frame<M>` 須 `M: AnyUFrameMeta`
   才有 reader()/writer()；`AnyFrameMeta` 是 unsafe trait，client 只能经 safe 宏
   （impl_frame_meta_for!/impl_untyped_frame_meta_for!）→ 無法誤分類敏感度。
   MetaSlot（64B）AtomicU64 refcount 狀態機：UNUSED(MAX)→BUSY(0)→IN_USE(1..N)；
   BUSY 防初始化窗口 data race；`from_unused` CAS = 對惡意 allocator 的第二道防線。
2. **用戶-核心**：UserMode `!Send`；execute() 消毒 RFLAGS（IF/ID 強制開、IOPL 剝離）；
   swapgs→sysret 之間關 IRQ（否則中斷看到 user GS base）；CursorMut 只收
   UFrame/IoMem<Insensitive>（typed 幀進不了 user space）；unmap → RcuDrop+TlbFlusher
   （IPI 全部 ack 前不釋放幀 → 無 stale-TLB UAF）；reader/writer<Fallible> +
   頁表身份檢查 + 位址上限檢查。
3. **核心-外設**：DMA 僅 untyped（DmaCoherent/DmaStream）；IOMMU 預設全拒、按需 map；
   interrupt remapping 防偽造 vector；**無 IOMMU 時威脅模型明確排除惡意裝置**
   （API 層仍防意外）。
4. **核心邏輯**：atomic mode（禁 preempt 或禁 IRQ）**不可睡眠**（context-switch/
   sleep 路徑全檢查，違者 panic）；guard `!Send`；六原語 SpinLock/Mutex/RwLock/
   RwMutex/Rcu/WaitQueue；**先進入 atomic mode 再取鎖**（反序有 IRQ 死鎖窗口）；
   guard 種類（PreemptDisabled/LocalIrqDisabled）宣告期靜態選定；
   Rcu grace period = 觀察 context switch；cpu_local! 需 IRQ guard。
5. **政策注入**：mechanism（TCB 內）vs policy（TCB 外，safe trait 注入）：
   - Scheduler<T>/LocalRunQueue<T>：`switched_to_cpu` CAS **無條件**防同一 task
     雙 CPU 執行（共享 kernel stack = 災難）。
   - GlobalFrameAllocator：from_unused 查 metadata+CAS，雙重分配被拒。
   - GlobalHeapAllocator：Slab/HeapSlot 由 OSTD 控制；nr_allocated>0 時 drop panic；
     AllocDispatch 驗 size/alignment 不符即 abort；HeapSlot::new pub(super) unsafe 不可偽造。
   - 簡單 callback（log/power/sched hooks/page fault/SMP boot/bottom half/timer）
     不回傳需驗證的資訊 + 執行上下文約束（禁睡眠/RefCell 防重入）。
   - **logger 是唯一例外**：任何上下文可呼叫，heapless/non-sleeping 僅 advisory
     → 後果是 liveness（hang/abort）而非 memory safety。

## 6. 對 arctypon 的提煉
### 6.1 三環信任模型
OSTD（unsafe TCB）→ arctypon kernel（safe Rust，deny unsafe_code）→
WASM/Actor（沙箱 + capability_token）。
framekernel 證明「buggy-but-safe 政策不能 UB」；arctypon 須證明
「buggy-but-capability-limited actor 不能違反系統不變量」——同款模式：
**機制獨立於政策正確性強制不變量**。
### 6.2 POD ABI 紅線（本卡最重要提煉）
WASM 線性記憶體 ≈ user memory ≈ untyped frame：可被外部隨時改寫。
→ arctypon ABI **禁止對 WASM/共享緩衝建立任何 Rust 引用**，僅 POD 拷貝
（VmReader/VmWriter 模式）。亦解釋 state_hash 必須對字節計算而非引用。
建議蒸餾為新 rule card（見 §7）。
### 6.3 敏感度分類 → Manifest 資源分級
敏感（Dispatcher 靜態表/capability 註冊表/Manifest 字節）留核心；
不敏感（actor mailbox/payload 緩衝）經窄 ABI 暴露。
與 IoMemAllocator 同構：boot 移除敏感範圍，只開放不敏感 acquire。
### 6.4 紅線交叉檢查
| 紅線 | 對齊 |
|---|---|
| 確定性 | OSTD soundness 與時序無關（對抗性時序下成立）；arctypon 確定性與時序有關 → SMP 交錯必須固定（單 CPU 或確定性調度模型）；switched_to_cpu CAS 自旋、Rcu grace period 皆時序敏感 → sim 須以顯式 tick 建模 |
| 穷尽解构 | ostd::Error/ReturnReason/GuestReturnReason 為外部枚舉 → 逐 variant match；#[non_exhaustive] 通配臂映射明確 Error（上游範例的 panic!/unimplemented!() 不合規，見姊妹卡 §6） |
| 擴展安全 | 三環模型 + POD ABI + capability token = framekernel 哲學延伸到 WASM 環 |
| RAPx | OSTD 承諾無 UAF 但**不承諾無洩漏**；我們的 MLeak 門禁比上游 soundness 更嚴（補 correctness 缺口）；OSTD unsafe 在我們 RAPx 範圍外 → 信任邊界須明示 |

## 7. 候選 target_cards
1. `pod_abi_rule`：新規則卡——禁對外部可改寫記憶體建立 Rust 引用，強制 POD 拷貝介面。
2. `three_ring_trust_model`：arctypon 信任邊界文檔 + Manifest 資源敏感度分級表。
3. `mechanism_policy_defense`：Dispatcher/capability 驗證的機制層獨立防禦
   （政策雖凍結，查表仍驗 token——縱深防禦）。
4. （低優先）`deterministic_smp_model`：sim 的 SMP 交錯確定性模型（或單 CPU 政策抉擇）。

## 8. 開放問題
- TCB 膨脹：book 稱 ~10K 行；crates.io 0.19.0 實測 29,425 行代碼/267 檔
  （0.16.1→0.19.0，13 個月 +42%）→ minimality 承諾是否稀釋？逐版追蹤。
- 目標硬體若無 IOMMU → 威脅模型降級，須在 Manifest 顯式聲明。
- logger 式「advisory 不強制」注入點 → arctypon 所有注入點必須 enforced。
- klint（上游自製 lint，Docker 安裝）→ 下一張 research 卡候選，對比 gate.sh。
- 形式化驗證非上游優先 → 我們的 RAPx + 穷尽解构是補償性控制。

## 9. 參考
- book/ostd/soundness/*（見頁首）；crates.io/api/v1/crates/ostd（0.19.0 facts）。
- 本專案規則卡：determinism／exhaustive_destructuring／extension_safety／bak_first。