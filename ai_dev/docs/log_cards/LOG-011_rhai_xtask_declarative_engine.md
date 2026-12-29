# LOG-011：`rhai v1.28.0` 升級與 `rhai-xtask` 多層宣告式建置引擎

* **關聯任務**：`TARGET-011` / `PLAN-011`
* **關鍵決策與經驗**：
  1. 工作區全面對齊升級至 `rhai v1.28.0`（修正 `1.27.0` 別名衝突 UB，強化 Grain `max_operations` 與 `Scope` 隔離）。
  2. 在 `xtask` 實作宿主機宣告式配方引擎，支援 `base_ast += patch_ast`（`clear_statements`）多層覆寫與 `--watch` 熱重載，統一納管 `step_capsule` 與 `cdbus_driver` 雙膠囊管線。
