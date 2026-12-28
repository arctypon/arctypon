# 📏 Rule Card: What is `arctypon-sim`?

在 Arctypon OS 的架構中，`arctypon-sim` 是**確定性模擬與狀態推演引擎**。

它的核心使命是：**在 Host (PC) 與 Kernel (QEMU/裸機) 之間，提供一個逐位元一致的沙盒環境**。任何在 `sim` 中推演出的結果，都必須能在真實的 Kernel 中完美重現。

---

### 📦 `arctypon-sim` 的核心職責

#### 1. 確定性狀態推進 (Deterministic State Transition)
- **內容**：定義 `SimState` 與 `StepInput`。
- **作用**：接收外部輸入，並以嚴格的時間流（`tick: u64`）推進狀態。禁止依賴任何真實世界的時間或系統調度。

#### 2. 可重現的虛擬亂數與數學 (Deterministic Math & PRNG)
- **內容**：使用 `arctypon_types::Fixed` 與 `Xorshift64Star`。
- **作用**：確保即使演算法中包含了「隨機事件」（如 Actor 的隨機移動、突發自然災害），只要初始 Seed 相同，執行 1000 次和執行 1 次得到的狀態完全一致。

#### 3. 狀態哈希與重放 (State Hash & Replay)
- **內容**：將記憶體中的 `SimState` 序列化，並計算雜湊值。
- **作用**：提供類似 Git commit hash 的狀態校驗。重放測試的標準流程是：`(Seed, Inputs) -> State Hash`，用以保證 Host 端與 Kernel 端的位元級相等。

#### 4. 極度模組化 (Extreme Modularity)
- **內容**：一檔案一函數（`new.rs`, `step.rs`, `hash.rs`）。
- **作用**：因為本專案由 AI 開發，必須將每個狀態轉移函數的程式碼行數壓到最低（20 行以內），以保證 AI 生成代碼的準確率與人類審查的便利性。

---

### 🚫 合約硬性紅線

在開發 `arctypon-sim` 時，絕對禁止以下行為：

1. **禁 f32/f64**：必須使用 `Fixed<16,16>`（`arctypon_types::Fixed`）。
2. **禁真實時間**：不得引入 `std::time`，時間只能由 `tick: u64` 傳遞。
3. **禁無序集合**：不得使用 `HashMap`/`HashSet`，必須使用 `BTreeMap`（保證遍歷順序一致）。
4. **禁外部亂數**：不得引入 `rand` crate，必須使用 `arctypon_types::Xorshift64Star`。
5. **禁巨無霸檔案**：單一邏輯檔案不得超過 200 行，超過即須拆解為 submodule。

---

### 🎯 為什麼需要獨立成一個 Crate？

*   **雙軌驗證**：`arctypon` (Kernel) 無法在一般 PC 上直接執行業務邏輯測試。`sim` 提供了一個 `no_std` 但可在 host 運行的環境，讓 Host 測試與 Kernel 測試共享同一套邏輯。
*   **為 ABI 鋪路**：未來的 `arctypon-abi` 將直接基於 `SimState` 的記憶體佈局進行跨進程通訊。`sim` 是所有實體 Actor 的「數位分身」。
