# Research Card：LiberNT（free NT OS——arctypon 的反面對照組）

- 日期：2026-11-21
- 狀態：research（**設計哲學對照**；非依賴候選）
- 來源：github.com/LiberNT/LiberNT（API + README ×2）
- 標籤：nt-architecture, full-os, clean-room, ai-development-policy, determinism-tradeoff
- 授權註記：**GPL-3.0**（inherited code GPL 2.0+）→ ⚠️ 與 arctypon MIT/Apache-2.0 不相容，**禁止代碼複用**
- 關聯卡：ostd_soundness（TCB 邊界）、rule_card_determinism（確定性紅線）、
  bak_first（AI 開發政策）、sansio_webrtc_rs（minimal vs full 光譜）

## 0. 直接結論

**🎯 LiberNT = arctypon 的反面對照組**：
- ❌ **非依賴候選**：GPL-3.0 與 MIT/Apache-2.0 不相容；full NT OS 與 minimal TCB 哲學衝突
- ✅ **設計哲學對照**：full-featured OS（LiberNT）vs minimal trusted core（arctypon）
- ✅ **AI 開發政策參考**：LiberNT 明確聲明 AI 輔助 + 人工 review + end-to-end 測試

**核心洞察**：LiberNT 證明了「full-featured OS 的代價」——TCB 大、確定性差、複雜度高，
但功能完整（Windows 11 compatibility）。arctypon 選擇相反路徑：minimal TCB + 確定性紅線 + 功能受限。

## 1. 關鍵技術事實

### 1.1 基本資訊
- **版本**：nt10.0-043-2555（Windows 11 compatible）
- **Stars**：1,781
- **Forks**：54
- **授權**：**GPL-3.0**（inherited code GPL 2.0+）⚠️
- **語言**：C（kernel/HAL/drivers）
- **維護者**：Ahmed Arif, Ostap Brehin, Vivyy（LiberNT contributors）
- **Created**：2026-05-04
- **Pushed**：2026-11-21（活躍）

### 1.2 定位
- **free NT operating system**（Windows NT 架構的開源實作）
- **Windows 11 compatible**（參考實作：Windows 11）
- **64-bit first**：amd64 / arm64 / riscv64（i386 為 legacy）
- **ReactOS fork**：基於 ReactOS master，加入現代硬體支援

### 1.3 架構（full-featured OS）