# Log Card: `TARGET-001` Hardware Broker 與 OSTD 0.19.0 `IoMem` 實戰紀錄

- **日期**: 2026-12-28
- **关联任務**: `TARGET-001` (`kernel/src/hw_broker.rs`)

## 踩坑與架構決策紀錄
1. **`IoMem` 不可直接映射進用戶態 `VmSpace`**：
   - **現象**：嘗試將 `IoMem` 轉為 `UFrame` 並透過 `VmSpace::cursor_mut().map(...)` 映射進 Ring 3 頁表時，觸發 `Frame<dyn AnyUFrameMeta>: From<IoMem>` 未實作編譯錯誤。
   - **正解**：OSTD 0.19.0 禁止將原始物理 MMIO 位址直接暴露給無特權 Ring 3 頁表。正確模式為 **Mediated Device I/O**：Ring 0 `MmioGrant` 獨佔持有 `IoMem` 並提供受邊界與憑證檢查的 `mediated_write_u32`；同時分配一頁隔離的 `UFrame`（`shadow_frame`）映射進 Ring 3 `VmSpace` 作為影子暫存器頁。
2. **`IoMem::acquire` 為一次性永久佔用**：
   - **現象**：在同一個 QEMU 實例中對同一段物理位址 `0x8100_0000` 釋放 `IoMem` 後再次呼叫 `IoMem::acquire`，會回傳 `Err`。
   - **正解**：OSTD 0.19.0 設計為防止驅動反覆釋放再搶佔同一物理 MMIO 區間，因此同一段物理 MMIO 只能 `acquire` 一次；回收（`revoke`）應清零影子頁、解除 `VmSpace` 映射並標記 Grant 失效，若需再次分配給新驅動應由 Broker 內部池化管理已取得的 `IoMem` 句柄。
