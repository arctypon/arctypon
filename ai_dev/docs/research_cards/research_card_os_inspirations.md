# 🔬 Research: OS 架構靈感與資料來源
## 目的
為 Arctypon 的 `runtime` 與插件沙箱提供設計參考。

## 1. NØNOS (微內核)
- **來源**: https://nonos.systems/technology/
- **核心數據**: 基於 Rust，無可變磁盤狀態（RAM-resident），每個程式運行在簽名清單（Capabilities）定義的 box 中。
- **可提取價值**: 能力令牌 (Capability Token) 的設計與無狀態啟動模型。

## 2. NixOS (聲明式配置)
- **來源**: https://nixos.wiki/wiki/Overview_of_the_NixOS_Linux_distribution
- **核心數據**: 系統狀態由一組文件聲明，構建是原子的，失敗可回滾。
- **可提取價值**: `SystemManifest` 概念，將系統配置與插件版本納入哈希。

## 3. Bedrock Linux (分層路由)
- **來源**: https://bedrocklinux.org/index.html
- **核心數據**: 透過 strata（層）組織不同發行版的組件，透過 FUSE 劫持路徑將它們縫合。
- **可提取價值**: 執行環境的分層（Placement），但需避免運行時動態查詢，應固化為靜態路由。

## 4. Asterinas eBPF 整合論文
- **來源**: https://dl.acm.org/doi/epdf/10.1145/3837779.3838157
- **核心數據**: 在 framekernel (Asterinas) 中整合 eBPF，權衡了「最小化 TCB」與「JIT 性能」。選擇解釋器以避免擴大 unsafe 邊界。
- **可提取價值**: 驗證擴展代碼（插件）必須被嚴格隔離，且不應引入新的 unsafe 區塊；輸入必須具備確定性。
