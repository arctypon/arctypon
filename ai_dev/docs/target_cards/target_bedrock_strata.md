# 🎯 Target: Bedrock Linux 啟發的分層路由
## 來源
Bedrock Linux (https://bedrocklinux.org/index.html)
## 核心目標
- 借鑒 Strata 概念，允許 Actor 在不同執行環境（Sim、Host、Wasm）共存。
- 路由必須在啟動時固化為靜態表（`Placement`），運行時不查詢動態文件系統。
## 落地路徑
- 在 `arctypon-runtime` 中實作 `Dispatcher::placement()` 的靜態查表邏輯。
