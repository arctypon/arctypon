# 研究卡片：Cranium Utility AI 與無 Bevy 定點數改寫方案

* **評估對象**：[scrdest/Cranium](https://github.com)（經典遊戲 AI / 無限軸效用系統 IAUS 函式庫）
* **授權條款**：MPL-2.0（注意：與本專案 `MIT / Apache-2.0` 雙授權不同，修改原始碼檔案需開源）
* **決策結論**：**不直接引入 Crate 依賴**，但**全面借鏡其「Native / AI Server 雙驅動模式」與「四階段決策管線」**，在 `arctypon-core` 與 `arctypon-runtime` 中以零堆積配置（`no_alloc`）、純整數定點數（Fixed-point）重新實作。

---

## 1. 為何不直接引入 `Cranium`？

1. **深度綁定 `bevy_ecs` 與 `alloc` 衝突**：
   * 雖然 `Cranium` 標榜 `no_std-friendly`，但必須依賴 `alloc`（動態配置 `Vec` 與 `ReflectMap` 型別擦除容器）並運行在 `bevy_ecs::World` 之上，違反本專案 `no_alloc` 核心純淨度與極致模組化原則（`why_arctypon_need_extremely_modular.md`）。
2. **依賴硬體浮點數（`f32`）**：
   * 其 `Considerations` 評分與響應曲線（Curves）採用 `f32` 運算，會強制核心態（`kernel`）開啟 FPU/SSE 暫存器上下文切換，且跨平台浮點舍入差異會破壞 `arctypon-sim` 的位元級確定性（`rule_card_determinism.md`）。
3. **授權條款邊界**：
   * `MPL-2.0` 具檔案級 Copyleft 要求，不宜直接混入核心基礎設施。

---

## 2. 核心架構借鏡：Native vs. AI Server 雙驅動模式

`Cranium` 區分了直接讀取 ECS 資料的 **Native 模式**，以及由外部主迴圈手動同步並驅動的 **AI Server（獨立 AI 世界）模式**。結合本專案的 **`Sans-IO` 推拉範式**與 **`arctypon-abi`**，可用同一套無狀態決策核心同時支援兩種部署形態：

| 部署形態 | 對應 Cranium 模式 | 在 `arctypon` 中的落地架構 | 適用場景 |
| :--- | :--- | :--- | :--- |
| **核心內嵌確定性決策** | **Native 模式** | 決策管線直接放入 `arctypon-core`，由 `kernel` 或 `arctypon-sim` 主迴圈傳入唯讀世界視圖（`&WorldView`）。 | 高頻率、微秒級回應的 Actor 內部排程與資源配額判定。 |
| **獨立沙盒／跨邊界決策** | **AI Server 模式** | 隔離在 `subrust` 可暫停沙盒或外部服務中，透過 `arctypon-abi`（搭配 `micropb` / `postcard`）同步狀態並拉回動作意圖。 | 複雜行為、支持熱更新或不可信的第三方擴充邏輯（`rule_card_extension_safety.md`）。 |

---

## 3. `arctypon` 無 Bevy / 無浮點改寫方案（四階段管線）

為嚴格遵守 `no_std`、`no_alloc`、`unsafe_code = "deny"` 及禁止浮點數規範，將 `Cranium` 的四個核心組件轉化如下：

### ① `ContextFetcher`（唯讀候選篩選器）
* **原始設計**：執行 Bevy `Query` 並動態回傳 `Vec<ReflectMap>`。
* **`arctypon` 改寫**：設計為接收 `&WorldView` 的純函數，將篩選出的候選目標（如 `ActorId` 與預先計算的整數距離）寫入呼叫端傳入的**固定容量切片緩衝區（`&mut [CandidateContext]`）**，實現零堆積配置與確定性遍歷順序。

### ② `Consideration`（定點數評分器）
* **原始設計**：從字串鍵值 `ReflectMap` 取值並計算 `f32` 效用分數。
* **`arctypon` 改寫**：
  * 以靜態泛型結構體 `C: Copy` 取代字串鍵值字典，享受編譯期欄位檢查且無雜湊開銷。
  * 採用 **`0..=1000` 整數定點數**或 **Q24.8 定點數**（參考 `mirui`）計算分數與響應曲線；若需動態調整公式，直接交由 **`nanoexpr`（純整數模式）** 求值。

### ③ `ActionHandler`（Sans-IO 意圖輸出橋接）
* **原始設計**：透過 `mut Commands` 觸發 Bevy 內部事件。
* **`arctypon` 改寫**：對齊 `Sans-IO` 模式，決策選出最高分動作後**絕不直接修改核心狀態**，而是產生純資料 `AbiIntent` 並存入固定容量輸出佇列，由外部驅動器透過 `poll_event()` 拉出，再經 `arctypon-abi`（`bitflags` 權限檢查）分派執行。

### ④ `Actions`（實際執行邏輯）
* 維持「決策」與「執行」徹底解耦，具體動作交由 `arctypon-core` 的既有 Actor 狀態機或 `subrust` 腳本處理。

---

## 4. 介面設計示意（`no_std` + `no_alloc`）

```rust
#![no_std]
#![forbid(unsafe_code)]

/// 固定精度效用分數（0..=1000，完全避免硬體浮點數）
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct UtilityScore(pub u16);

/// 決策器核心 Trait（純計算、無副作用、外部驅動）
pub trait UtilityBrain<WorldView, Candidate: Copy, ActionIntent: Copy> {
    /// 1. ContextFetcher：從唯讀世界篩選候選目標寫入固定緩衝區，回傳寫入數量
    fn fetch_contexts(&self, world: &WorldView, out_buf: &mut [Candidate]) -> usize;

    /// 2. Consideration：對單一候選目標進行定點數綜合評分（None 代表不符資格）
    fn score_candidate(&self, world: &WorldView, candidate: &Candidate) -> Option<UtilityScore>;

    /// 3. ActionHandler：將勝出的候選目標轉為純資料動作意圖（Sans-IO 輸出）
    fn build_intent(&self, candidate: &Candidate) -> ActionIntent;
}
```
