# 🃏 Card: arctypon (kernel)
> 隸屬於 Arctypon OS 全局合約 v3。

## 狀態
- **版本**：`0.0.0` (crates.io 已發佈)
- **里程碑 1**：M2 首次開機成功（2026-11-17）。
- **里程碑 2**：M3 `osdk_frame_allocator` 整合成功，`alloc` 堆分配啟用（2026-11-17）。

## 環境踩坑與決策
- **工具鏈**：`cargo +nightly` 不外傳子進程。解法：`rustup override set`。
- **路徑**：OSDK 0.19.0 不支援非 ASCII 路徑。
- **OVMF**：QEMU `pflash unit=1` 需可寫 VARS。
- **全局分配器**：
  - 使用 `osdk_frame_allocator`（基於 Buddy System）。
  - **語法修正**：`#[global_frame_allocator]` 是**屬性宏**，不是函數宏 `!`。
  - **導入路徑**：`GlobalFrameAllocator` trait 在 `ostd::mm::frame`，宏在 `ostd` 頂層。
  - 實例化：`static ALLOCATOR: FrameAllocator = FrameAllocator;`。

## 已知無害噪音
- TCG CPUID warnings、GRUB video mode、IOMMU NoIommu、`ermsb` feature warning。
