# Research Card：OSTD API 導覽（100 行 kernel/hypervisor + 工具鏈 facts）

- 日期：2026-11-20
- 狀態：research；為未來 `docs/explain_cards/crates/ostd.md` 的種子（SOP 第 4 步）
- 來源：book/ostd/a-100-line-kernel.html、a-100-line-hypervisor.html；
  crates.io API（ostd/cargo-osdk）；上游 rust-toolchain.toml（main，2026-11-20 核實）
- 標籤：ostd, osdk, api-map, toolchain, nightly-pin, mpl
- 授權註記：範例代碼帶 `SPDX-License-Identifier: MPL-2.0`。抄入 arctypon 檔案
  → 該檔案受 MPL-2.0 檔案級 copyleft 約束（須保留聲明、公開該檔源碼）。
  建議「理解後重寫」而非複製：更乾淨，且符合本專案紅線。
- 關聯卡：`ostd_soundness.md`（姊妹卡，教義/紅線對齊）。

## 1. TL;DR
兩個官方範例證明：`#![no_std]` + `#![deny(unsafe_code)]` 下，~100 行 safe Rust
可做出能跑用戶程式的 kernel，或跑 real-mode guest 的 VMX hypervisor。
本卡是 API 地圖 + 工具鏈 facts，供動手前查閱。

## 2. Boot 與 task 模型
- `#[ostd::main]`：OSTD 管 boot/init（stack/heap/tasks 就緒）後呼叫入口。
- `TaskOptions::new(closure).data(any).build()` → `Arc<Task>`；
  `Task::current().data().downcast_ref::<T>()` 取任務私有資料。
- VMX 生命週期操作需「 interrupts 啟用的 task context」→ 用 `.spawn()`。
- `disable_preempt()` → guard；所有 cursor API 需 `&guard`（CPU 釘選）。

## 3. 100 行 kernel：user 環 API 地圖
| 步驟 | API |
|---|---|
| 分配物理記憶體 | `FrameAllocOptions::new().alloc_segment(n)` → `USegment`（唯一物理存取途徑） |
| 寫入程式 | `segment.write_bytes(0, PROGRAM_BINARY)` |
| 建用戶頁表 | `VmSpace::new()`；`vm_space.cursor_mut(&guard, &(addr..addr+len))` → `CursorMut` |
| 映射 | `cursor.map(frame.into(), PageProperty::new_user(PageFlags::RWX, CachePolicy::Writeback))` |
| 啟用 | `vm_space.activate()` |
| 用戶 CPU 狀態 | `UserContext::default()` + `set_rip(ENTRY_POINT)` |
| 進出用戶空間 | `UserMode::new(ctx)`；`user_mode.execute(&DummyUserHooks)` → `ReturnReason::UserSyscall` |
| 讀用戶記憶體 | `vm_space.reader(buf_addr, buf_len)` → `VmReader<Fallible>`；`read_fallible(&mut VmWriter::from(&mut buf))` |
| 暫存器 | `user_context.rax()/rdi()/rsi()/rdx()`、`set_rax(ret)` |
| 關機 | `poweroff(ExitCode::Success)` |

## 4. 100 行 hypervisor：guest 環 API 地圖（RFC-0003）
- 三抽象：`GuestPhysMemSpace`（EPT：GPA→OSTD 幀）、`GuestContext`
  （`VcpuRegs`/`VcpuSregs::new_real_mode()`/`VcpuMsrs`）、`GuestMode`（執行）。
- `GuestMode::new()` → Result；`NotEnoughResources | AccessDenied` = 無 VMX。
- `guest_mem.cursor_mut(&guard, &(0..PAGE_SIZE))` + `PageProperty::new_guest(...)`。
- `guest_mode.execute(&mut ctx, &mem, &DummyGuestHooks)` →
  `GuestReturnReason::{VmExit(exit), KernelEvent}`。
- exit 解碼：`VmxExitReason::IO_INSTRUCTION`（exit_qualification 解 port 0x3f8）、
  `HLT`；`regs.rip += exit.instruction_len`。
- **架構對稱：UserMode ≈ GuestMode**——user 與 guest 同為「不可信執行環」，
  同一 enter/exit/消毒模式 → arctypon 的 WASM 環應有同構 `WasmMode`
  （execute → ReturnReason → 顯式 dispatch），三環共用一套迴圈骨架。

## 5. 工具鏈與版本 facts（2026-11-20 核實）
| 項目 | 值 |
|---|---|
| ostd | 0.19.0（2026-10-12），MPL-2.0，edition 2024，29,425 行/267 檔 |
| OSDK crate 名 | **cargo-osdk**（`osdk` 不存在！）0.19.0 同日發布，版本鎖步 |
| 安裝 | `cargo install cargo-osdk --version 0.19.0` |
| 上游 nightly | main 釘 **nightly-2026-11-16**；components: rust-src/rustc-dev/llvm-tools-preview；targets: x86_64/riscv64/loongarch64/aarch64 -none |
| ⚠️ 釘版衝突 | 本專案 RAPx 卡釘 nightly-2026-07-21 ≠ 上游 2026-11-16；ostd 0.19.0 用 nightly features，七月釘版大機率不相容 → **蒸餾前必驗證；若需升級釘版 = 規則卡變更 → bak_first + log_card** |
| features | default=["cvm_guest"]（拉 tdx-guest 依賴）；考慮 default-features=false 縮依賴面；另有 pvh_boot、riscv_sv39_mode |
| OSDK 模板 | `cargo osdk new` 自帶 rust-toolchain.toml 模板（與上游釘版同步） |
| API 文檔 | asterinas.github.io/api-docs |

## 6. 上游範例 ≠ 本專案紅線（借鑑時必改）
- `_ => unimplemented!()`（syscall dispatch）→ 明確錯誤變體映射（穷尽解构）。
- `reason => panic!("unsupported guest exit")` → 同上。
- `Err(err) => panic!`（GuestMode::new）→ 外部枚舉通配臂須映射明確 Error，非 panic。
- 四處 `.unwrap()` → 教學性質；本專案 Fallible 路徑顯式傳播。
- 範例 MPL-2.0 → 見頁首授權註記；理解後重寫。

## 7. 下一步（SOP 對齊）
1. 本卡 + 姊妹卡 = `docs/explain_cards/crates/ostd.md` 種子；
   對 OSTD 動手寫碼前必須完成該 explain_card（SOP 第 4 步）。
2. 釘版驗證為蒸餾第一優先：以 nightly-2026-07-21 試編 ostd 0.19.0 最小 kernel；
   失敗則評估升級釘版（規則卡變更走 bak_first）。
3. `cargo osdk new` 模板 vs 本專案 repo 佈局對照（OSDK.toml、target 設定）。

## 8. 參考
- book/ostd/ 兩範例頁；crates.io/api/v1/crates/{ostd,cargo-osdk}；
  github.com/asterinas/asterinas（rust-toolchain.toml，main）。
## 9. 補記（2026-11-20）：上游 toolchain bump commit 12599001——修正 §5 推測

### 9.1 事件
- commit 12599001caff010fd4babfe0e0b821d0517341d1 "Bump toolchain to nightly-2026-11-16"
  作者 zjp-CN（Zhou JiPing）2026-11-16；committer tatetian 2026-11-18；13 檔 +30/−28。
- 經 GitHub API 核實（web UI 當日故障）；釘版歷史經 commits?path=rust-toolchain.toml 核實。

### 9.2 釘版時間線
| 日期 | 事件 |
|---|---|
| 2026-07-14/21 | bc0af686 bump 至 nightly-2026-07-21（Step trait 適配；x86_64/tdx-guest 連帶 bump） |
| 2026-10-12 | ostd 0.19.0 + cargo-osdk 0.19.0 發布——落在七月釘版期內 |
| 2026-11-16/18 | 12599001 bump 至 nightly-2026-11-16（本事件） |

### 9.3 ⚠️ 修正 §5 推測
§5 原稱「ostd 0.19.0 大機率不相容七月釘版」——方向相反。
0.19.0 於七月釘版下發布 → arctypon 現行 nightly-2026-07-21 + ostd 0.19.0
為一致配對，無須立即升級。真正衝突在 upstream main（未來 0.20+）。

### 9.4 變更拆解
- rust-toolchain.toml + OSDK 模板：七月→十一月；新增四項同步 checklist
  （OSDK 模板／klint rev／flake.lock rust-overlay／minicov）。
- minicov =0.3.9：0.3.8 vendored LLVM coverage runtime 與新 instrumentation
  不匹配 → coverage 測試 hang（LLVM 版本耦合）。
- unwinding =0.2.11：0.2.10 呼叫已移除的 core::intrinsics::abort。
- bit_field 0.10.4：PLIC driver set_bit→set_bit_to，避讓即將到來的 stdlib set_bit。
- u8::from_ascii_radix→from_ascii_bytes_radix；const 情境補 const_convert+const_trait_impl。
- atomic_load intrinsic 新增 VOLATILE const 參數（loongarch）。
- cargo-component（comp-sys）：get_attrs_by_path→tool_attrs；
  run_compiler→compiler_entrypoint；測試改用 CARGO_BIN_EXE_cargo-component。
- klint rev d2a4d60→3b092315；flake.lock rust-overlay 更新。

### 9.5 提煉
1. 釘版升級 = 原子多檔事件；上游把同步 checklist 寫進檔頭——與本專案規則卡同構。
   arctypon 的 bump 規則應鏡像：RAPx pin／gate.sh／OSDK 模板／coverage runtime／lint rev。
2. nightly intrinsic churn 會打穿釘版遞移依賴 → 用 nightly intrinsic 的依賴須 `=` 釘版。
3. LLVM coverage runtime 須與工具鏈 LLVM 匹配（minicov 教訓）→ gate.sh 覆蓋率層借鑑。
4. 新發現：kernel/libs/comp-sys/cargo-component = rustc driver 包裝器，
   編譯期 component 屬性白名單 → 與 extension_safety 紅線直接相關，
   下一張 research 卡候選（與 klint 並列）。
5. 升級擋路石不只 ostd：RAPx 對 nightly-2026-11-16 的支援須先驗證。

### 9.6 決策建議
現階段留在 nightly-2026-07-21 + ostd/cargo-osdk 0.19.0（已驗證一致）；
待 0.20 發布（兩者鎖步）或需 main-only 功能時再 bump——
規則卡變更 → bak_first + log_card + 全套 gate 重跑。
