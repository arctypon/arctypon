# Research Card：wasm-bindgen 組織（Rust↔JS 事實標準）

- 日期：2026-11-21
- 狀態：research（擴展環核心依賴候選；含信任邊界警告）
- 來源：api.github.com/orgs/wasm-bindgen/repos（全數 8 個）；crates.io wasm-bindgen 0.2.130；
  README（main）；guide/src/SUMMARY.md；org 頁面；使用者清單
- 標籤：wasm, ffi-gate, js-bindings, web-sys, js-sys, extension-ring, trust-boundary, capability
- 授權註記：全部 **MIT OR Apache-2.0** dual（標準 Rust 授權）✓
- 關聯卡：ostd_soundness（三環 TCB）、rule_card_determinism（state_hash 紅線）、
  hash_crates（窄 ABI）、sansio_webrtc_rs（caller-owns-IO）、capability_token。

## 0. 直接結論
wasm-bindgen 是 **Rust↔JS 事實標準**（679M 總下載／188M 近期／9234★／MSRV 1.81 ✓），
是 arctypon **擴展環 WASM 沙箱的核心依賴**，但同時構成**確定性紅線的最大信任邊界**。

**採用政策**：
- ✅ 允許：擴展環 WASM guest 內（capability_token 驗證後進入）
- ❌ 禁止：core 環（kernel+sim）直接依賴
- ⚠️ 約束：WASM guest 內狀態不參與 state_hash；確定性紅線只覆蓋 core 環+host sim

## 1. 組織倉庫全覽（按 stars）
| 倉庫 | ★ | 語言 | 授權 | 定位 | pushed |
|---|---|---|---|---|---|
| **wasm-bindgen** | **9234** | Rust | Apache-2.0/MIT | 主項目：#[wasm_bindgen] macro、JsValue、externref | 2026-11-20 |
| **wasm-pack** | 7310 | Rust | Apache-2.0 | CLI：rust→wasm 工作流 | 2026-11-11 |
| **walrus** | 534 | Rust | Apache-2.0 | wasm 轉換庫（靜態分析器） | 2026-11-20 |
| **weedle** | 55 | WebIDL | MIT | WebIDL 解析器（web-sys 源） | 2026-10-29 |
| ts-gen | 21 | Rust | — | TypeScript Bindgen（2026-03 新） | 2026-11-21 |
| js-bindgen | 15 | Rust | Apache-2.0 | JS 綁定生成 | 2026-10-16 |
| wasm-bindgen-bot | 0 | JS | — | 自動化 PR review | 2026-11-13 |
| rust-externref-rfc | 0 | — | — | Rust externref RFC | 2026-10-13 |

## 2. wasm-bindgen 主倉事實（crates.io 0.2.130）
- **版本**：0.2.130（2026-10-30）；**130 個歷史版本**；679,240,857 總下載。
- **MSRV**：**lib 1.81 / CLI 1.86**（2 年策略）→ ≤ stable 1.100 ✓ / nightly ≈ 1.99-dev ✓
- **features**：default=[std] / enable-interning / gg-alloc / msrv / rustversion /
  serde-serialize（serde+serde_json+std）/ spans / std / strict-macro /
  xxx_debug_only_print_generated_code（debug）
- **子 crate（同 workspace）**：
  - `js-sys`：ES 標準 JS 類型（Array/Object/Map/Set/Promise/...）
  - `web-sys`：Web API 綁定（DOM/Canvas/WebRTC/WebAudio/WebSockets/fetch/...）
  - `wasm-bindgen-futures`：Rust Future ↔ JS Promise 橋
  - `wasm-bindgen-macro`：proc-macro backend
  - `wasm-bindgen-test`：headless browser testing
- **設計哲學**：
  - "Only pay for what you use"（按需生成綁定，不引入未使用的 Web API）
  - 對齊 **Web IDL Bindings 提案**（未來零 JS shim 直通 DOM 方法）
  - 相容 **WebAssembly-ES Modules integration**
- **ABI**：`#[wasm_bindgen]` macro → 生成 Rust 側函數 + JS 側 shim；JsValue 是 untyped JS 句柄。
- **externref / reference types**：WASM reference types 提案的 Rust 實現路徑（org 內 rust-externref-rfc）。
- **TrustPub**：v0.2.111+ 標記 `trustpub_only: true`（經 GitHub Actions 發布）→ 供應鏈信任邊界明確。
- 活躍度：pushed 2026-11-20；9234★/1267 forks。

## 3. 紅線交叉檢查
| 紅線 | 評估 |
|---|---|
| 確定性 | ⚠️ **最大衝突**：web-sys 開啓即引入 DOM/網路/時鐘/console → 全部 ambient I/O；JS 引擎浮點/Unicode/時區行為跨環境不一致 → **禁止進入 core 環**。解法：WASM guest 內狀態不參與 state_hash；確定性紅線只覆蓋 core 環+host sim。 |
| 穷尽解构 | ✓ `#[wasm_bindgen]` macro 生成窮盡 match（未列出的 JS type = 編譯錯誤）；`strict-macro` feature 強化錯誤檢查。 |
| 擴展安全 | 🎯 **雙向 ABI 守門人**：capability_token 驗證發生在 wasm-bindgen 入口前；窄 ABI 由 macro 自動生成。⚠️ 任何 wasm-bindgen 調用都能觸發任意 JS 副作用（DOM 改動/網路/時鐘）→ 必須由 capability_token 授權具體可呼叫的 JS 方法集合。 |
| no_std / minimality | ⚠️ 本身有 `std` feature（default on），關閉後仍可用但功能受限；web-sys/js-sys 依賴 std。⚠️ 引入 web-sys 會拉大量 Web API 綁定（minimality 影響），但「pay for what you use」減輕。 |
| 授權 | ✓ MIT OR Apache-2.0 dual（全部倉庫）。 |
| 跨環重放 | ⚠️ **WASM guest 不能參與位元級重放**（JS 引擎差異）；只有 core 環與 host sim 共享 state_hash。 |
| 信任邊界 | ⚠️ TrustPub 發布（GitHub Actions）→ 供應鏈信任取決 GitHub；`strict-macro` + pin 版本 + 審計 wasm-bindgen 版本。 |

## 4. 對 arctypon 的提煉
1. **擴展環隔離策略**：wasm-bindgen **只存在於 WASM guest 內**，不進 core 環（kernel+sim）；
   guest 內狀態（含 JS 句柄）**不參與 state_hash**；確定性紅線只覆蓋 core 環 + host sim。
2. **capability_token 守門**：Dispatcher 在餵 WASM actor 輸入前驗 capability_token，授權具體可呼叫的
   JS 方法集合（DOM API 白名單/網路白名單/時鐘讀取權限）；未授權的 web-sys 方法呼叫 = runtime 拒絕。
3. **host sim 確定性隔離**：host sim 環（stable 1.100 編譯）**不使用** web-sys/js-sys；
   模擬環境用 Rust native stub（sans-I/O actor，接 sansio_webrtc_rs 模式）；
   只有 WASM 生產環使用 wasm-bindgen。
4. **子 crate 選擇性採用**：
   - 必要：`wasm-bindgen`（core macro）+ `wasm-bindgen-futures`（async 橋）
   - 按需：`js-sys`（ES 標準類型）/ `web-sys`（特定 Web API feature-gated）
   - 排除：`wasm-bindgen-test`（測試環用 native Rust test）
5. **窄 ABI 生成**：`#[wasm_bindgen]` 生成的 shim 即 capability 窄 ABI；
   與 Manifest 中聲明的 capability 集合對照（編譯期窮盡匹配）。
6. **walrus 作為靜態分析器**：用於 Manifest 生成期 wasm 靜態分析（檢查導入的 JS 方法白名單）。
7. **weedle 作為綁定源**：生成 web-sys 綁定的 WebIDL 解析器，可作為自訂 Web API 綁定生成的參考。
8. **TrustPub + 版本 pin**：Cargo.lock pin wasm-bindgen 版本；gate.sh 加 `cargo audit`；
   MSRV bump 時走 bak_first + gate 流程。

## 5. 替代候選比較
| 候選 | 比較 |
|---|---|
| **wasmtime / wasmer** | 獨立 wasm runtime，更重；適合獨立沙箱而非語言綁定 |
| **Wasm Component Model（wasm-tools）** | 新興標準（語言中立 ABI）；尚未成熟；未來可能替代 wasm-bindgen |
| **emscripten** | C/C++ 取向，不適合 Rust |
| **quickjs-rs** | JS 引擎嵌入 Rust，反向集成；非標準 JS 引擎 |
| **boajs / boa** | Rust 原生 JS 引擎，但與 web API 集成弱 |
→ wasm-bindgen 是**目前 Rust↔JS 最成熟、最廣泛使用的事實標準**，無真正對等替代品。
  Wasm Component Model 是潛在未來替代，但短期內 wasm-bindgen 仍是首選。

## 6. 候選 target_cards
1. `extension_ring_wasm_isolation`：擴展環 WASM 隔離政策（guest 內狀態不入 state_hash，確定性紅線只覆蓋 core 環）。
2. `capability_ffi_gate`：capability_token 在 wasm-bindgen 入口前驗證（授權具體 JS 方法集合）。
3. `host_sim_native_stub`：host sim 環用 Rust native stub（sans-I/O actor，不依賴 wasm-bindgen/web-sys）。
4. `wasm_static_analysis`：用 walrus 在 Manifest 生成期檢查 wasm 導入的 JS 方法白名單。
5. （低優先）`webidl_custom_bindings`：用 weedle 生成自訂 Web API 綁定（替代部分 web-sys）。

## 7. 開放問題
- WASM guest 內狀態是否完全排除 state_hash（或僅 hash Rust 側 POD 部分，JS 句柄視為 opaque handle）？
- web-sys 大量 Web API 綁定的 minimality 影響如何量化（按 feature 分塊引入）？
- Wasm Component Model 成熟時間表 vs arctypon 開發時間表（是否值得等待）？
- TrustPub 供應鏈信任邊界評估（GitHub Actions 發布的審計成本）？
- externref/reference types 在 kernel 環境下的支援情況（wasm-bindgen 實現路徑）？
- `wasm-bindgen-futures` 的 async bridge 在 host sim 環的替代方案（tokio 獨立 runtime）？
- MSRV 1.81 與 kernel nightly-2026-07-21 的相容性驗證（已確認 ≤）。

## 8. 參考
- api.github.com/orgs/wasm-bindgen/repos（8 個 public 倉庫，2026-11-21 核實）；
- crates.io wasm-bindgen 0.2.130（crates.io API）；wasm-bindgen README（main）；guide/src/SUMMARY.md。
- 關聯卡：ostd_soundness（三環）／rule_card_determinism／hash_crates（窄 ABI）／
  sansio_webrtc_rs（caller-owns-IO）／capability_token。
- Wasm Component Model：wasm-tools（新興標準）。