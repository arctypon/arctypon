# 📏 Rule Card: RAPx 深度驗證門禁

## 定位
`cargo clippy` 之後的**可選深度驗證層**。**禁止**作為 `Cargo.toml` 依賴引入任何 crate。

## 工具鏈
- 使用 `nightly-2026-07-21`（與 kernel 釘版一致）。

## 門禁命令
```bash
./gate.sh --rapx


arctypon-sim 與 arctypon-core 的 UAF + MLeak。
