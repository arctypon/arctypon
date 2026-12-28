# Research Card: craft-anything (storytold/craft-anything)

- **日期**: 2026-11-21
- **來源**: github.com/storytold/craft-anything
- **狀態**: 研究完成，**非依賴候選**
- **授權**: MIT/Apache-2.0 dual
- **活躍度**: 極高（38.8k★，1,624 commits/3 weeks，pushed 2026-11-20）
- **語言**: 99% Rust

## TL;DR

craft-anything 是一個 **逆向工程 + AI 重建工具**：輸入目標軟體（網站/應用/遊戲），它用真實檢測工具研究原軟體，然後讓 coding agent 用指定的語言/框架重建，並驗證重建結果與原軟體的一致性。

核心工作流：**Study → Build → Check → Ready**（研究 → 重建 → 驗證 → 就緒）。

與 arctypon 關係：**非依賴候選，但可借鑒其 MCP 整合模式與證據記錄模式**。craft-anything 的 Clean room 模式（只觀察外部行為，不讀取內部狀態）與 arctypon 的「全透明、全重放」哲學衝突。

## 關鍵特性

### 1. 逆向工程引擎

320 個工具（300 個引擎工具 + 20 個 AI/setup 工具），支援：
- 原生二進制（x86/ARM/RISC-V）
- 管理代碼（.NET, Java, Android）
- Apple 生態（Objective-C, Swift）
- Web（Electron, JavaScript, HTML/CSS）
- 固件、網路封包、資料庫、遊戲文件
- 自帶反彙編器、反編譯器（無需外部程式）
- Ghidra 整合（Deep 模式）

### 2. 驗證驅動重建

**"Checked, not guessed"**：
- 網頁：三個螢幕寬度對比
- 遊戲：自帶 self-test
- 應用：實際執行對比
- 證據記錄：每次操作記錄 confidence/coverage/limitations

### 3. Clean room vs Deep 模式

- **Clean room**（預設）：只觀察外部行為（截圖、可見文字、佈局、顏色、字型、選單），**不讀取原始碼/二進制內部**
- **Deep**：使用所有工具（讀取代碼、文件、Ghidra 反編譯）

⚠️ **Clean room 模式與 arctypon 紅線衝突**：arctypon 要求全透明、全重放，不允許「只觀察外部行為」的近似。

### 4. MCP 整合

每個工具同時是：
- CLI 子命令：`craft-anything-cli rebuild https://example.com "Recreate this website"`
- MCP tool：可被任何 MCP client 呼叫

```sh
craft-anything-cli commands    # 列出所有工具
craft-anything-cli mcp         # 啟動 MCP server
```

### 5. AI 整合

- **Claude Code**（預設）：直接呼叫本地 `claude` 程式
- **GitHub Copilot**：透過 ACP（Agent Communication Protocol）
- **Grok Build**：透過 ACP
- 其他 ACP 相容 agent：Gemini CLI, Qwen Code, opencode, goose, Hermes, Maki, Devin

### 6. 多平台打包

- Windows: MSI（x64/ARM64/x86）
- macOS: DMG（universal，signed + notarized）
- Linux: AppImage/Flatpak/deb/rpm/tarball
- FreeBSD: tarball
- Web: WASM browser viewer（RISC-V 僅 tarball）

## 紅線檢查

### ⚠️ 衝突紅線

| 紅線 | 衝突原因 |
|------|---------|
| **全透明、全重放** | Clean room 模式故意忽略內部狀態，只觀察外部行為 → 與 arctypon 的位元級確定性重放衝突 |
| **非 AI 驅動** | arctypon 是手寫 Rust 微內核，不是 AI 重建的近似物 |
| **非逆向工程** | arctypon 從源碼編譯，有完整型別資訊，不是反編譯二進制 |

### ✅ 可借鑒模式

| 模式 | 應用到 arctypon |
|------|----------------|
| **MCP 整合** | 每個 arctypon 工具（gate.sh、sim、RAPx 整合）同時是 CLI 命令 + MCP tool |
| **證據記錄** | 每個操作記錄 confidence/coverage/limitations（如 sim replay 記錄 coverage %） |
| **多平台打包** | arctypon 可學習 craft-anything 的 MSI/DMG/AppImage/Flatpak 打包流程 |
| **工具組織** | Craft App Suite（PhotoCraft/VectorCraft/...）模式可借鑒 |

## 與 arctypon 的關係

### 定位對比

| 維度 | craft-anything | arctypon |
|------|----------------|----------|
| **目的** | 逆向工程 + AI 重建 | 微內核 OS + actor 框架 + 確定性重放 |
| **輸入** | 目標軟體（網站/應用/遊戲） | Rust 源碼 + Manifest |
| **輸出** | AI 重建的近似版本 | 位元級確定的重放 |
| **驗證** | 外部行為對比（截圖/執行） | 位元級 state_hash 對比 |
| **透明度** | Clean room（預設）或 Deep | 全透明（強制） |
| **AI 角色** | 核心（AI 重建） | 輔助（AI 幫助開發） |

### 結論

**craft-anything 不是 arctypon 的依賴候選**，原因：
1. 目的不同（逆向重建 vs 微內核 OS）
2. 哲學衝突（Clean room vs 全透明）
3. 方法不同（AI 近似 vs 位元級確定）

**可借鑒**：
1. MCP 整合模式（每個工具同時是 CLI + MCP）
2. 證據記錄模式（記錄 confidence/coverage/limitations）
3. 多平台打包流程

## 建議

### 立即可做（低成本）

1. **MCP 整合**：為 `gate.sh`、`arctypon-sim`、`arctypon-host` 添加 MCP server 模式，讓每個工具可被 MCP client 呼叫
2. **證據記錄**：每個 sim replay 記錄 coverage %（執行了多少 % 的 actor behavior）

### 中期可考慮

1. **多平台打包**：學習 craft-anything 的 MSI/DMG/AppImage 打包流程（如果需要）
2. **工具組織**：參考 Craft App Suite 模式組織 arctypon 工具鏈

### 不建議

1. **引入 craft-anything**：非依賴候選（目的不同 + 紅線衝突）
2. **Clean room 模式**：與 arctypon 哲學衝突，不採用

## 相關研究卡

- **MCP 整合**：待建立 `mcp_integration_pattern.md`
- **證據記錄**：待建立 `evidence_recording_pattern.md`
- **多平台打包**：待建立 `multi_platform_packaging.md`

## 參考

- github.com/storytold/craft-anything（2026-11-21 核實）
- 1,624 commits in 3 weeks（極高活躍度）
- 38.8k stars（大型 Rust 專案）
- MIT/Apache-2.0 dual license