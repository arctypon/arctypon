# Research Card：regorus + Rhai（策略引擎與嵌入式腳本）

- 日期：2026-11-21
- 狀態：research（**擴展環腳本層候選**；core 環禁用）
- 來源：github.com/microsoft/regorus（API + README）；crates.io regorus 0.15.0；
  github.com/rhaiscript/rhai（API + README）；crates.io rhai 1.27.0
- 標籤：policy-engine, rego, opa, scripting-language, embedded, no-std, determinism
- 授權註記：regorus **MIT AND Apache-2.0 AND BSD-3-Clause**；rhai **MIT OR Apache-2.0** ✓
- 關聯卡：zen_engine（決策引擎）、capability_token（腳本守門）、rule_card_determinism、
  wasm_runtimes（擴展環沙箱）、ostd_soundness（三環 TCB）

## 0. 直接結論

**🎯 regorus + Rhai = arctypon 擴展環「actor 行為腳本化」的雙軌解法**：

| 引擎 | 定位 | 適用場景 |
|---|---|---|
| **regorus** | Policy engine（Rego/OPA） | 宣告式策略決策（access control/compliance） |
| **Rhai** | Embedded scripting language | 命令式行為腳本（actor logic/data transformation） |

**採用政策**：
- ✅ 允許：擴展環（actor 行為層，capability_token 授權腳本）
- ❌ 禁止：core 環（kernel + sim，違反確定性 + no_std 紅線）
- ⚠️ 約束：腳本入 Manifest（內容定址 + state_hash 參與）；禁用非確定性 builtins

## 1. regorus（Microsoft）

### 1.1 關鍵技術事實
- **版本**：0.15.0（crates.io）；7.99M 總下載 / 6.06M 近期
- **Stars**：374（microsoft org，83 forks）
- **授權**：MIT AND Apache-2.0 AND BSD-3-Clause ✓
- **語言**：Rust
- **定位**：**Rego（OPA policy language）interpreter**
- **no_std**：✅ 支援（`opa-no-std` feature）
- **維護者**：Microsoft（Confidential Computing 團隊）
- **Pushed**：2026-11-21（活躍）

### 1.2 核心特性
- **Rego 語言**：OPA（Open Policy Agent）的宣告式策略語言
- **OPA v1.2.0 兼容**：通過 OPA test-suite（少數 builtins 未支援）
- **Confidential Computing 設計**：README 明文「designed with Confidential Computing in mind」
- **Feature flags 控制**：可精確控制啟用哪些 builtins（減少 attack surface）
- **跨平台**：Rust/Node.js/Python/Go/Java/JS/C/C++/C#/Ruby
- **效能**：1.35-2.15x faster than Cedar（authorization benchmarks）

### 1.3 Features（crates.io 核實）
```toml
[dependencies]
regorus = { version = "0.15", default-features = false, features = [
    "opa-no-std",  # no_std + 大部分 builtins
    # "full-opa",  # std + 所有 builtins（含 http/time/yaml/uuid/regex/jsonschema）
] }