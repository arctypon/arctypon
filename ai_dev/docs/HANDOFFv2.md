# Arctypon 專案開發交接手冊（HANDOFFv2.md）

- **日期**：2026-12-28
- **遠端倉庫**：`https://github.com`（`main` 分支已完成首次同步推送）
- **架構準則**：Ring 0 僅保留極小微內核機制，所有驅動、服務、UI 治理與應用皆以能力受限的 Ring 3 膠囊運行，全程維持 `#![no_std]` 與 `#![forbid(unsafe_code)]`。
- **驗證狀態**：純 Rust 門禁全線綠燈（25 項宣告能力位 100% 受檢、40 項 Host 單元測試通過、12 項 QEMU 裸機 `#[ktest]` 通過、`RAPx` 零 `unsafe` 審計通過）。

## 一、三層隔離與雙環執行模型

1. **Ring 0 物理與確定性核心（`kernel/`）**：負責頁表隔離、Mediated MMIO 仲介、離線 `.rgrn` 零殘留 AST 位元組碼執行、UEFI GOP `800×600×32` 局部髒矩形 HUD 繪製與雙模序列埠遙測。
2. **Ring 3 治理與密碼學門禁（`crates/`）**：負責 ZK 證明封包雙重承諾驗證、可信桌面 `z >= 0x4000_0000` 隔離、防探測表面白名單與單一輸入路由。
3. **App 數位孿生投影（`arctyperaft-client` / `arctypon-bridge`）**：透過 `COM2` TCP 介面進行狀態同步與 3D 體素投影。

## 二、五大工程里程碑（已全數歸檔至 `finish_cards/`）

- **TARGET-001（硬體仲介者 `hw_broker.rs`）**：實作 5 項硬體能力位、無 IOMMU 拒絕 Bus-Master DMA 鐵律，以及隔離影子頁映射與熔斷撤銷。
- **TARGET-002（可信桌面 `arctypon-ui-gate`）**：實作 13 項 UI/輸入能力位、統一 `AccessDenied` 防 Handle 探測、保留和弦直通系統殼層與 5 秒 spawn 焦點窗口。
- **TARGET-003（三層契約 `arctypon-bindgen`）**：實作 `4+4+8` 位元 `SaveAddress` 分區尋址、單調遞減能力令牌與標準 `.hmod` 封包預檢。
- **TARGET-004（零知識證明門禁 `arctypon-proof`）**：實作 64-byte 標頭與 48-byte 公開輸出承諾綁定，預留 `sp1-verifier` 驗證橋接器，並於 QEMU 實測雙環密封膠囊防替換攔截。
- **TARGET-005（純 Rust 門禁工具 `xtask`）**：實作靜態能力位覆蓋率稽核與自動化全量門禁執行器，隔離不同 nightly 工具鏈快取目錄。

## 三、常用開發與同步指令

- **執行純 Rust 全量門禁**：`cargo run -p xtask -- gate --rapx`
- **單獨執行能力位稽核**：`cargo run -p xtask -- capability-audit`
- **啟動 QEMU 圖形介面**：`./run-gui.sh`（另開終端機以 `nc 127.0.0.1 4444` 連線）
- **同步推送更新至遠端**：`git add ai_dev/docs/HANDOFFv2.md && git commit -m "docs: add HANDOFFv2.md" && git push`

## 四、後續演進方向

1. 在 `arctypon-proof` 的 `zk-sp1` 特性下接線真實 `sp1-verifier`（`no_std`）並支援匯入 `cargo prove` 證明檔。
2. 將 `arctypulse` 確定性心跳與 `arctyplance` 熔斷機制接入核心主迴圈，聯動焦點超時與硬體授權回收。
3. 清理 `arctypon-abi` 註解中的特殊字元提示與 `diag_shell.rs` 的未使用輔助結構，達成零警告構建。
