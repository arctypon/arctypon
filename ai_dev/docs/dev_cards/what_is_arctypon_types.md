在 Arctypon OS 的架構中，`arctypon-types` 是**最底層的基礎型別與常數定義庫**。

根據合約的「極度模組化」與「雙軌制」原則，它被設計為一個 **100% `no_std`、`alloc-free`（零分配）、絕對安全（`forbid(unsafe_code)`）** 的純邏輯層。整個系統的各個 Crate（包含 Kernel 層與 Host 層）都會依賴它來確保型別與行為的一致性。

### 📦 `arctypon-types` 的核心職責

它主要負責封裝以下四大類基礎建構塊：

#### 1. 強型別 ID 包裝 (Newtypes)
避免在傳遞參數時將不同的 ID 搞混（例如把 Actor ID 錯傳給 Cell ID）。
*   **內容**：`ActorId(u64)`、`CellId(u64)` 等。
*   **作用**：提供編譯期型別安全，同時不增加任何執行期開銷（Zero-cost abstraction）。

#### 2. 確定性數學與定點數 (Fixed-Point Math)
這是 `arctypon-types` 最關鍵的職責之一，用於解決跨平台與跨架構的**浮點數不確定性**問題。
*   **內容**：包裝 `Fixed<16, 16>`（如 `fixed::FixedI32<U16>`）或自定義的定點數型別。
*   **作用**：確保在 x86_64 與 RISC-V 上，或是 Host 模擬與 Kernel 執行時，數學計算的結果**逐位元完全相同**，這是實現「確定性重放（Deterministic Replay）」的基石。

#### 3. 統一錯誤枚舉 (Error Enums)
在 `no_std` 環境下無法使用標準的 `std::io::Error`，需要一個統一的錯誤處理機制。
*   **內容**：`ArctyponError` 枚舉（如 `MailboxFull`、`InvalidActorId`、`Timeout` 等）。
*   **作用**：讓 Kernel 層與 Core 層的函數能透過 `Result<T, ArctyponError>` 回傳錯誤，**嚴格禁止在生產路徑中使用 `panic!()` 或 `unwrap()`**。

#### 4. 確定性虛擬亂數 (Seeded PRNG)
為了讓狀態機或排程器具備可重現的行為，不能使用作業系統或硬體提供的真亂數。
*   **內容**：`Seed(u64)` 以及基於該 Seed 的偽亂數產生器（如 Xorshift64* 或 PCG32）。
*   **作用**：只要輸入相同的 `Seed` 與事件序列，無論在哪台機器上運行，產出的亂數序列絕對一致。

---

### 🚫 合約硬性紅線（設計約束）

在開發 `arctypon-types` 時，必須嚴格遵守以下紅線，否則會破壞整個系統的確定性與安全性：

1.  **嚴禁浮點數**：絕對不能出現 `f32` 或 `f64`。所有需要小數的計算必須使用定點數（Fixed）。
2.  **嚴禁系統時間**：絕對不能使用 `std::time`。時間的流逝必須由外部以 `tick: u64` 的形式顯式傳入。
3.  **嚴禁預設 Hash 集合**：不能使用標準的 `HashMap` 或 `HashSet`（其預設的 SipHash 帶有隨機 Seed）。若需使用 Hash 結構，必須使用 `BTreeMap` 或帶有固定 Seed 的 `hashbrown`。
4.  **絕對安全**：檔案頭必須聲明 `#![forbid(unsafe_code)]`，不允許任何 `unsafe` 區塊。
5.  **零分配**：預設不依賴 `alloc` crate，所有型別必須是 `Copy` 或具備固定的靜態佈局。

### 🎯 為什麼需要獨立成一個 Crate？

*   **打破循環依賴**：`arctypon-core`（Actor 模型）、`arctypon-sim`（模擬器）、`arctypon-runtime`（排程器）都需要用到 ID、錯誤和定點數。將它們抽離到 `types` 中，可以避免這些上層 Crate 互相依賴。
*   **ABI 共享的基礎**：未來在實作 `arctypon-abi`（Host 與 Kernel/WASM 的共享記憶體佈局）時，兩端必須使用完全相同的型別定義，`types` 就是這個單一事實來源（Single Source of Truth）。

簡而言之，**`arctypon-types` 是 Arctypon OS 的「字典」與「度量衡」**，確保整個系統在無標準庫的嚴苛環境下，依然能維持精確、安全且完全可預測的運作。