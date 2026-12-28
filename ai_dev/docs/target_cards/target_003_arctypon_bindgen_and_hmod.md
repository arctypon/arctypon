# TARGET-003: arctypon-bindgen 三層契約與 arctyperaft.hmod 封裝標準

- **狀態**: Target (宏觀目標)
- **對應架構規範**: `SYS-ARCH-ARCTYPON-V1-FINAL` 第三章、第四章
- **核心公理**: 讓遊戲、劇情與服務攜帶一個受 REX 治理的真實作業系統分區，且 App、審計工具與 Ring 0 共用單一真相來源 `create_scripting_engine()`。

## 一、 目標定義
1. **緊湊位元定址（`SaveAddress(u16)`）**：實作 `4-bit 分區 + 4-bit 目錄 + 8-bit 檔案` 的零拷貝尋址結構，將每個 `.hmod` 限制在授權的 `arctyparchy` 分區遮罩內。
2. **三層綁定生成器（`crates/arctypon-bindgen` + `xtask bindgen`）**：
   - **ABI bindgen**：生成帶有 `CapabilityMask` 與 `typed-path` 檢查的宿主函數表。
   - **Blueprint bindgen**：生成統一的 `create_scripting_engine()` 配置（同步 `max_operations`、`set_max_*` 與禁用 `unchecked`）。
   - **hmod bindgen**：輸出標準 `arctyperaft.hmod/` 目錄結構（`mod.toml`、`bindgen.json`、`capabilities.bitflags`、`blueprints/boot.rgrn`、`os/partition.bitflags`）。

## 二、 驗收標準
- `crates/arctypon-bindgen` 通過 `#![no_std]` 純淨度檢查與完整單元測試。
- `xtask` 可一鍵生成並驗證標準 `.hmod` 封包。
