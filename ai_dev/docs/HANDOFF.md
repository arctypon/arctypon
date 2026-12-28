# 📜 Arctypon OS 协作合約 v3（全局憲章與索引）
> 取代 v2。本檔只保留跨組件的全局約束；各組件的局部決策與進度，請見 `docs/log_cards/arctypon_handoff_card_*.md`。

## 0. 核心憲章與雙軌哲學
- **雙軌邊界**：`host/`（std）與 `crates/`+`kernel/`（no_std）嚴格分離。重型生態僅宿主層。
- **alloc 政策**：no_std 強制；alloc 與否**逐 crate 顯式聲明**於 crate 頂層 doc：
  `//! alloc: yes|no — <理由>`。現狀：core=yes（Mailbox）；kernel=yes；types/sim/abi=no。
- **AI 首席架構師**：用戶做宏觀決策；AI 負責實作、測試推演、依賴搜尋。
- **極度模組化**：每次交付 ≤2 檔、單檔 ≤200 行。一功能一 crate；超過 ~3 檔或需獨立 MSRV/授權時才升格。
- **零複製貼上**：交付一律 `cat << 'EOF' > path` heredoc＋一鍵命令＋結尾驗證。
- **執行前查庫**：`cargo metadata --no-deps --format-version 1 | jq -r '.packages[].name'`。

## 1. 環境與工具鏈
- Host：stable 1.100.0 / x86_64-unknown-linux-gnu (Ubuntu)。
- Kernel：nightly-2026-07-21（OSDK 0.19.0 釘版於 kernel/rust-toolchain.toml）。
- **依賴鎖定**：crates.io 優先；git 依賴必 `rev = "<hash>"`，禁 `branch`。
- **授權白名單**：MIT / Apache-2.0 / BSD-2/3 / ISC / Zlib；MPL-2.0 僅限未修改依賴；GPL/AGPL/SSPL 禁用。
- **供應鏈**：`.cargo/config.toml` 之 `global-min-publish-age = "7 days"` 常駐。

## 2. 架構約束與紅線
- **目錄樹**：
  ```text
  arctypon/                          # workspace
  ├── kernel/                        # OSDK kernel (package: arctypon)
  ├── crates/
  │   ├── arctypon-core/             # ✅ Actor trait + Mailbox (alloc: yes)
  │   ├── arctypon-types/            # ✅ ID、Fixed、Error (alloc: no)
  │   ├── arctypon-sim/              # ⏳ 確定性網格狀態機 (alloc: no)
  │   ├── arctypon-abi/              # ⏳ repr(C) + 靜態 assert (alloc: no)
  │   └── arctypon-runtime/          # ⏳ 排程器、plugin 沙箱
  ├── host/                          # ⏳ std 層
  └── docs/                          # HANDOFF.md + cards/
  ```
- **新 crate 建立檢查單**：加入 workspace members；填 keywords+categories；複製 LICENSE-MIT/LICENSE-APACHE。
- **安全鐵律**：自有程式碼**全部** `#![forbid(unsafe_code)]`；例外需批准並寫 `// SAFETY:`。
- **確定性約束**（sim 及狀態機）：禁 f32/f64、`std::time`、`HashMap`、`rand`；強制 `(seed, inputs) -> state hash` 逐位元相同。

## 3. 測試、驗收與修復閉環
- 硬性門禁：`cargo fmt --check`、`cargo clippy -p <白名單> --all-targets -- -D warnings`、`cargo test -p <白名單>`、`cargo osdk test`（僅 kernel）。
- clippy 增補：`unwrap_used` / `expect_used` / `panic` / `todo` / `unimplemented` / `unreachable` = `"deny"`；測試模組 allow 豁免。
- **AI 自主修復上限 3 次**；超限停機輸出 🔴 報告。

## 4. 模塊卡片索引（Module Cards）

### 全局規則卡 (Rule Cards)
- [什麼是 arctypon-sim](docs/rule_cards/what_is_arctypon_sim.md)

- [為何需要極度模組化](docs/rule_cards/why_arctypon_need_extremely_modular.md)

- [穷尽解构](docs/rule_cards/rule_card_exhaustive_destructuring.md)
- [确定性约束](docs/rule_cards/rule_card_determinism.md)

| 卡片名稱 | 對應組件 | 狀態 |
|---|---|---|
| [card_core](log_cards/arctypon_handoff_card_core.md) | `arctypon-core` | ✅ Phase 0 |
| [card_types](log_cards/arctypon_handoff_card_types.md) | `arctypon-types` | ✅ Phase 1 |
| [card_kernel](log_cards/arctypon_handoff_card_kernel.md) | `kernel/` | ✅ Phase 0 |
| [card_sim](log_cards/arctypon_handoff_sim.md) | `sim` | ✅ Phase 1 |

## 5. 全局狀態快照
- **最新 commit**：`(待填寫)`
- **Q8 (types 發佈)**：等 `sim` 依賴後一起發佈 `0.0.1`。
- **下一步**：完成 `arctypon-sim` 的 `state.rs` 實作與重放測試。

## 附錄 A：合約勘誤
- **G1 (2026-11-17)**：原 `panicking_macros` 非有效 lint；已改為 `clippy::{panic, todo, unimplemented, unreachable}`。
- **E1 (2026-11-17)**：host 門禁採 `-p` 白名單（core, types），全掃 `--workspace` 僅限 fmt。


## Architecture & Security Model

Arctypon implements a **Dual-Ring Deterministic Microkernel** (`Rust + Rhai = 100%`) built on [Asterinas OSTD/OSDK](https://github.com), enforcing `#![no_std]` and `#![forbid(unsafe_code)]` across all kernel and protocol crates:

* **Ring 0 Deterministic TCB (`kernel/`, `arctypon-runtime`, `arctypon-sim`)**:
  * Executes precompiled, zero-AST Rhai Grain bytecodes (`.rgrn`, `residual_count == 0`) with strict fuel metering (`max_operations`), integer-only arithmetic (`no_float` + `only_i64`), and Sans-IO intent collection.
  * Renders an **Arctic Borealis UEFI GOP HUD** (`800×600×32`) via safe OSTD `IoMem` with incremental dirty-rectangle flushing (`arctypon-hud`), synchronized bit-for-bit with the dual-mode `COM2` UART console (`127.0.0.1:4444`).
* **Ring 3 Hardware Sandbox & ZK Proof Gate (`user_sandbox.rs`, `arctypon-proof`)**:
  * Uses `ostd::user::UserMode` and isolated `VmSpace` page tables to execute untrusted user-mode payloads in Ring 3, gating every `syscall` with monotonic `CapabilityMask` attenuation and trapping page faults safely.
  * Binds SP1 RISC-V verifying key hashes (`vkey_hash`), `.rgrn` FNV-1a digests, and capability ceilings inside `ProofBundleHeader` (`ARCTPRF1`) to prevent cross-ring script substitution.
* **Offline Toolchain & App Projections (`xtask`, `arctyperaft-client`, `arctypon-bridge`)**:
  * `cargo xtask grain / pack / push / replay` compiles `.rhai` scripts into verified `.rgrn` capsules and `.apack` bundles with bit-exact host/QEMU replay verification.
  * Supports live 3D/voxel projection clients via Bevy (`crates/arctyperaft-client`) and Horizon (`arctypon-bridge`).

### Quick Start

```bash
# Run full verification gate (format, clippy, host tests, QEMU bare-metal ktests, and RAPx audit)
./gate.sh --rapx

# Compile and preflight-verify a standalone .rgrn capsule
cargo run -p xtask -- grain --input assets/arctypon/policy/step.rhai --output target/step_capsule.rgrn --verify

# Boot Arctypon in QEMU with UEFI GOP graphical HUD + COM2 TCP :4444
./run-gui.sh
```
