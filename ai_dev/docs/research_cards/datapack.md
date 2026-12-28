# Research Card：Datapack（資料包）——宣告式擴展的工業範本

- 日期：2026-11-21
- 狀態：research（設計參考；Manifest + modules 的結構範本）
- 來源：zh.minecraft.wiki 資料包條目（Java版，2026-11-21 核實）
- 標籤：datapack, manifest, namespace, tags, declarative-extension, versioning, hot-reload
- 關聯卡：actor_archive_typed_path（歸檔布局）、zip_container（容器）、
  minecraft_namespaced_id（命名空間）、rule_card_extension_safety（擴展安全）、
  rule_card_determinism（確定性邊界）

## 0. 直接結論

**Datapack = arctypon 的 Manifest + modules 完美工業範本**：
- `pack.mcmeta` = SystemManifest（元資料 + 版本相容性 + filter）
- `data/<namespace>/` = 命名空間組織（同 minecraft_namespaced_id 卡）
- `function/` = actor behavior scripts（.mcfunction 宣告式指令序列）
- `tags/` = 宣告式 capability 機制（function tags = 可呼叫 API 集合）
- `loot_table/recipe/predicate` = 宣告式資源（JSON schema）

Datapack 用 13 年迭代（1.13 至今）驗證了「宣告式擴展包」的最佳實踐：
- 命名空間隔離
- 版本化相容性（min_format/max_format）
- 載入分級（熱載 vs 冷載）
- 宣告式 tags（capability 宣告）
- filter/overlays（內容裁剪與多版本支援）

## 1. 目錄結構（26.3 最新版）
