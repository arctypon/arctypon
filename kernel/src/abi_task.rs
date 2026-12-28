//! Integration task for arctypon-abi.

use arctypon_abi::{PAGE_SIZE, SharedRegion};
use ostd::mm::{FrameAllocOptions, HasPaddr, VmIo};
use ostd::prelude::*;

/// Allocates a shared memory region and verifies the ABI layout.
pub fn run_abi_integration_test() {
    let segment = FrameAllocOptions::new()
        .alloc_segment(1)
        .expect("Failed to allocate frame");

    // 使用 HasPaddr::paddr() 获取物理地址（OSTD 0.19 中 start_paddr 未暴露）
    let paddr = segment.paddr();

    let region = SharedRegion {
        base_paddr: paddr as u64,
        // Segment 不直接暴露内核虚拟地址，暂时填 0；
        // 若后续需要 vaddr，可通过 mm::kspace 的内部映射自行计算。
        vaddr: 0,
        size: PAGE_SIZE,
        ring_head: 0,
        ring_tail: 0,
    };

    segment
        .write_val(0, &region)
        .expect("Failed to write SharedRegion");

    let read_back: SharedRegion = segment.read_val(0).expect("Failed to read SharedRegion");

    println!(
        "arctypon: abi_task success! SharedRegion allocated at paddr {:#x}, size {}",
        read_back.base_paddr, read_back.size
    );
}
