# 🃏 Card: arctypon-core
> 隸屬於 Arctypon OS 全局合約 v3。

## 狀態
- **版本**：`0.0.0` (crates.io 已發佈)
- **特性**：`alloc: yes`（Mailbox 實作需要）
- **測試**：3 tests passed

## 設計與決策
- **Actor Trait**：泛型 mailbox，支援 `no_std` 與 host 環境。
- **Mailbox**：提供 `enqueue` / `dequeue` / `placement`。
- **Dispatch**：`dispatch.rs` 處理傳輸無關的 `tell()` 介面。
