# Research Card：MoonBit（WASM-first × Agent-native 語言工具鏈）

- 日期：2026-11-21
- 狀態：research（尚未蒸餾為 target_card）
- 來源：moonbitlang.com（首頁/roadmap/news）；github.com/moonbitlang（org/core/moonbit-compiler）；
  docs.moonbitlang.com；GitHub API（授權 NOASSERTION 核實）
- 標籤：wasm, agent-native, language-candidate, determinism-drift, utf16, license, pattern-matching
- 關聯卡：ostd_soundness（三環/POD ABI）、rust_1_100（wasip3/cargo cooldown）、
  envfs（內容定址模組）、minecraft_namespaced_id（命名）、rule cards。

## ⚠️ 授權註記（已核實，IP 敏感）
- **moonbit-compiler：MoonBit Public License = relaxed SSPL**（GitHub API license: NOASSERTION）：
  (1) **編譯器產物 + 用戶源碼可任意授權** → arctypon 插件不受傳染；
  (2) **編譯器修改僅限非商業**。
- 僅 **WASM backend** 開源（OCaml）；moonfmt/moondoc 在 roadmap；宣稱不走 open-core；
  長期營收 = 雲託管 + 硬體 SDK。貢獻需 CLA。
- core / moon / async / openseek：**Apache-2.0**。
- 對照：envfs 無授權（只看勿抄）／OSTD MPL-2.0（檔級 copyleft）／
  typed-path MIT-Apache（自由用）／MoonBit 編譯器 relaxed SSPL（產物自由、改編譯器受限）。
- ⚠️ 待辦：LICENSE.TXT 全文逐條核實「非商業修改」邊界。

## 1. TL;DR
MoonBit = WASM-first、managed-memory（引用計數）語言，四後端（wasm 線性／wasm-gc／js／native）。
2026 定位轉向 **「The Language and Toolchain for Agents at Scale」**——與本專案
AGENTS.md／規則卡範式同構（core repo 內含 AGENTS.md、Claude 共同署名 commit、
moon ide 輸出可套用 patch）。對 arctypon：WASM 環候選語言（ tiny 產物、快編譯、
編譯器強制窮盡匹配），但有三個紅線級發現：跨後端整數除法漂移、UTF-16 字串、
編譯器 relaxed SSPL。

## 2. 機制事實

### 2.1 語言與後端（官方文檔核實）
- 四後端：`wasm`（線性記憶體）／`wasm-gc`／`js`／`native`；**同模組可混後端**
  （native + web 前端共享 domain model 套件）。
- managed memory（引用計數；明確避開 ownership 模型）→ AI 更易生成正確代碼。
- enum + 模式匹配（**窮盡檢查**、struct 缺欄位警告 missing_pattern_field）、trait、
  無 null（Option）、Result + try/catch/noraise、structured concurrency、first-class JSON。
- **String = UTF-16**；Bytes = 字節序列（POD ABI 應走 Bytes）。
- 數值：Int/UInt/Int16/64、Double/Float、BigInt、simd（experimental）。

### 2.2 工具鏈（agent-native）
- moon（**Rust**，Apache-2.0）= build/包管；moonc/moonfmt/mooninfo（OCaml→JS 發行，
  Node --stack-size=4096）；moonrun。
- **moon ide 語義 CLI**：`rename --loc file:line:col` → 輸出可套用 patch（*** Begin Patch）
  → 為 agent 設計的機器介面。
- moon check 結構化診斷（編號 [0056]、missing_pattern_field 等）。
- moon fix + #deprecated/#alias/#label_migration → 工具驅動 API 遷移（顯式、非靜默）。
- mooncakes.io registry；release tarball 內含 **moon_version + core_version → 鎖步釘版**
  （與 ostd/cargo-osdk 同構）。
- **skills repo**：官方 agent skills 包（「用 MoonBit code agents 前先安裝」）。
- SeekMoon：IDE→ADE（Agent Development Environment）；openseek = DeepSeek-backed
  coding agent（Apache-2.0）；openseek-swe-agi 測試套件。
- 兩層驗證：executable specifications + AI analysis（官方宣稱）；
  quickcheck PBT（「mechanized falsification」）。

### 2.3 版本與生態
- Roadmap：2023-08 launch → 2025 mid Beta → 2026-02 0.8.0（200K 用戶/~5K 包）
  → 2026 mid 1.0 目標。**現況：compiler v0.10.19（2026-11-02）→ 1.0 未發布**。
- core：Apache-2.0，5715 commits/113 contributors；builtin→prelude→@pkg 架構；
  mutable + immutable  collections（sorted_map/sorted_set ≈ BTreeMap）。
  README 明示「experimental，API subject to change」（Byte::to_string breaking 實例）。
- 效能宣稱（**社區見證，非官方基准，待實測**）：Hello World 27KB、最小 253B、
  4000 包冷編譯 <7s。

## 3. 紅線交叉檢查
| 紅線 | 發現 |
|---|---|
| 確定性 | ⚠️ **整數除零／MIN/-1／MIN%-1 跨後端不可攜**（native=硬體/C 優化器、js release=0、wasm=trap）——core 官方已改文档稱「program error」，@int 提供 checked-division。**host sim(native) vs kernel(wasm) 重放會分歧** → 插件強制 checked division。⚠️ String UTF-16 → ABI 走 Bytes+顯式編碼。⚠️ @env.rand=ambient entropy（JS crypto）→ 禁；用 seeded @random。⚠️ Double/Float 存在 → state_hash 輸入禁浮點（native libm/FMA 與 wasm IEEE 可能漂移）。⚠️ abort 跨後端語義不同（native 帶 msg 終止；wasm/js bare panic）→ ABI 錯誤映射須顯式。✓ 引用計數=確定性釋放時機（cycle collection 待查）。 |
| 穷尽解构 | ✓ **編譯器強制**：enum match 窮盡 + struct 缺欄位警告 → 比 Rust（允許 `_`）更強；MoonBit 插件天然合規。 |
| 擴展安全 | ✓ WASM 沙箱 + typed FFI = 窄 ABI。✓ **"allow-experimental-packages" scoped opt-in**（moon.pkg）= 聲明式依賴 capability，與 SystemManifest 同構。✓ #deprecated/moon fix = 顯式遷移（路由固化哲學）。⚠️ **RAPx 不適用 MoonBit**（異語言）→ 插件驗證須降至 WASM 層（bytecode 驗證/PBT/重放）。 |
| bak_first | core 0.x churn → 釘 moon_version+core_version；升級=原子多檔事件（同上游 toolchain bump）。 |

## 4. 對 arctypon 的提煉

### 4.1 WASM 環語言候選比較
| 維度 | Rust→wasm32 | MoonBit→wasm |
|---|---|---|
| 產物大小 | 較大 | tiny（253B–27KB 宣稱） |
| 編譯速度 | 慢 | 極快（增量/並行） |
| 記憶體 | no GC/ownership | 引用計數（runtime 在模組內） |
| AI 生成難度 | 高（ownership/生命期） | 低（managed+窮盡匹配+agent 工具鏈） |
| 窮盡性 | 允許 `_`（紅線靠規約） | 編譯器強制 |
| 確定性 | 整數語義穩定（同 rustc） | 跨後端漂移（div-by-zero）→ checked division |
| 工具鏈 | 與 kernel 同一套 | 額外 OCaml/Node 工具鏈 |
| 驗證 | RAPx 可覆盖 | RAPx 不適用 → WASM 層驗證 |
| 授權 | MIT/Apache 生態 | 產物自由；編譯器 relaxed SSPL |
→ 傾向：**MoonBit 供第三方/AI 生成插件**（小、快、agent-friendly）；
**Rust→wasm 供可信/核心插件**（同工具鏈、RAPx 可覆盖）。
待 1.0 + 線性 backend 與內核解釋器相容性驗證後再決。

### 4.2 Agent 工具鏈範式共鳴（最強靈感）
- core repo 有 **AGENTS.md** + .gitignore 忽略 .claude + Claude 共同署名 commit +
  rationale-heavy commit messages → **與本專案文檔驅動範式同構**，且上游已規模化實踐。
- moon ide patch-output CLI → **gate.sh 診斷應機器可讀**（結構化錯誤 + 可套用 patch），
  讓 AI agent 直接消费。
- skills repo（官方 agent skills 包）→ arctypon 可發布自己的 skills
  （規則卡 + gate 用法）供 coding agents。
- 兩層驗證（executable specs + AI analysis）→ gate.sh + RAPx + 重放測試的理論 framing。
- PBT「mechanized falsification」→ sim 層可加 quickcheck 式性質測試（seeded、確定性）。

### 4.3 POD ABI 接合
- MoonBit String UTF-16 ↔ arctypon ASCII-only NameId：邊界走 **Bytes + 顯式 ASCII 驗證**
  （與 OSTD VmReader/VmWriter POD 拷貝紅線同構——永不對外部記憶體建立引用；
  MoonBit 側永不傳 String 引用跨 ABI）。
- abort/panic 跨後端語義不同 → ABI 錯誤變體須在 WASM 邊界顯式映射（穷尽解构）。

## 5. 候選 target_cards
1. `plugin_determinism_policy`：插件級確定性規則——checked division、seeded PRNG、
   Bytes-only ABI、state_hash 輸入禁浮點、abort 顯式映射（核心紅線延伸至 WASM 環）。
2. `wasm_ring_language_eval`：Rust vs MoonBit vs AssemblyScript 比較矩陣 +
   線性 wasm backend 與內核解釋器相容性驗證（前置：確認解釋器不支援 wasm-gc）。
3. `agent_tooling_inspiration`：gate.sh 機器可讀診斷 + patch 輸出；arctypon skills 包；
   commit rationale 規約（log_card 對齊）。
4. （低優先）`experimental_optin_manifest`：scoped allow-list 依賴 capability 模式。

## 6. 開放問題
- 線性 wasm backend runtime 需求：是否需 wasi？引用計數 runtime 大小？
  與內核解釋器（wasm3 類、無 GC proposal）相容？
- 引用計數 cycle collection 機制與確定性（是否引入可觀測時序？）。
- 整數溢位語義（trap vs wrap）跨後端是否一致？（div-by-zero 已證實漂移，溢位待查）。
- 1.0 時程（mid-2026 目標已過，現 0.10.19）→ 釘版策略。
- FFI 細節：import host function 型別簽名、String/Bytes marshaling、memory export。
- mooncakes.io 條款 + 依賴冷卻期等價物（對比 Rust 1.100 cargo cooldown）。
- MoonBit Public License 全文逐條核實（「非商業修改」邊界、雲託管營收模式含義）。
- native backend LLVM 依賴（core CI「llvm check」推斷）→ 產物確定性？
- 效能宣稱實測（253B/27KB/7s 皆社區見證）。

## 7. 參考
- moonbitlang.com；github.com/moonbitlang（org/core/moonbit-compiler）；
  docs.moonbitlang.com；GitHub API（license NOASSERTION，2026-11-21 核實）。
- 關聯卡：ostd_soundness／rust_1_100／envfs／rule cards。