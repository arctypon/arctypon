# 🤖 AGENTS.md - AI 開發首頁 (Single Source of Truth)

歡迎，AI 開發者。本專案採用「極度模組化」與「文檔驅動」範式。請嚴格按照以下順序讀取上下文並執行：

## 🧭 啟動與執行 SOP (狀態機)
1. **理解開發規則**：閱讀 `docs/dev_cards/why_ai_dev_need_many_rules.md` 與 `docs/rules_cards/` 下所有紅線。
2. **獲取當前任務**：
   - *若有 `in_progress_cards/`*：這就是你現在要寫的程式碼。
   - *若無*：從 `docs/future_plan_cards/` 挑選一個，**先執行備份**，再移入 `in_progress_cards/`。
   - *若無* `future_plan_cards/`*：去 `docs/target_cards/` 尋找宏觀目標，轉化為具體的 `future_plan_cards`。
   - *若無* `target_cards/`*：去 `docs/research_cards/` 尋找外部靈感（如 NØNOS, NixOS），提煉後建立新的 `target_cards`。
3. **⚠️ 備份優先 (Bak First)**：在修改任何檔案前，**必須**閱讀 `docs/rules_cards/bak_first.md`，將舊檔案備份至 `docs/bak/`。
4. **查閱模塊知識**：
   - *針對你要動手的模塊，閱讀 `docs/explain_cards/crates/` 與 `docs/explain_cards/rs/`
   - *若無对應的模塊知識* **必須** 撰寫針對你要動手的模塊 `docs/explain_cards/crates/` 與 `docs/explain_cards/rs/`
5. **執行與記錄**：撰寫程式碼 -> 跑過門禁 (`./gate.sh`) -> 在 `docs/log_cards/` 記錄踩坑。
6. **交付驗收**：將 `in_progress_cards/` 移動到 `docs/finish_cards/`，並清理 `.bak` 檔。

## 🚫 絕對紅線
   - **禁止未備份直接改檔** (`bak_first`)。
   - 參見 `docs/rules_cards/rule_card_determinism.md` (禁 f32, 禁 std::time 等)。
   - 參見 `docs/rules_cards/rule_card_exhaustive_destructuring.md` (禁 `..`, 禁 `_` 萬配)。
   - 參見 `docs/rules_cards/rule_card_extension_safety.md` (動態擴展必須受限)。
