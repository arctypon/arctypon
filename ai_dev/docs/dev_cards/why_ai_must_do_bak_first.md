# 🧠 為什麼 AI 必須先備份 (Bak First)？

在 AI 驅動的開發流中，「備份優先」不是建議，而是**生存法則**。

## 1. 避免 AI 導致的 Git 災難 (Avoid git fail/forget)
AI 經常會一次性覆蓋大段程式碼，或因上下文過載而忘記 `git commit`。如果沒有手動備份（`.bak`），一旦 AI 寫錯並執行了 `git checkout .`，人類的進度將瞬間歸零。

## 2. 減少爆炸半徑 (Reduce Blast Radius)
AI 在重構時可能會不小心刪除依賴函數或破壞不相關的邏輯。預先備份能確保即使 AI 把某個 `mod.rs` 改爛了，我們也能在 1 秒內還原，而不需要痛苦地從 Git 歷史中撈取。

## 3. 提供參考對象 (Reference Object)
AI 需要知道「修改前」和「修改後」的差異。將舊檔案留在 `docs/bak/` 可以作為 Few-shot 範例，人類也可以利用 `diff` 工具快速審查 AI 到底改了什麼，確保沒有夾帶惡意或無關的代碼。

## 4. 狀態機的靈魂
備份是「狀態轉移」的物理體現。`bak` -> `in_progress` -> `finish` -> `archive`，這條路徑讓 AI 的每一次行動都有跡可循。
