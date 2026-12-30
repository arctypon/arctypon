// SPDX-License-Identifier: MIT OR Apache-2.0
//! Arctypon Kernel
//!
//! The `no_std` actor kernel built on Asterinas OSTD/OSDK.

#![no_std]
#![deny(unsafe_code)]

extern crate alloc;

// 全局导入 POD 宏支持
extern crate ostd_pod;

use alloc::alloc::Global;
use arctypon_core::Mailbox;
use osdk_frame_allocator::FrameAllocator;
use ostd::global_frame_allocator;
use ostd::prelude::*;

mod abi_task;
mod diag_shell;
pub mod evolve_service;
pub mod hud_task;
pub mod hw_broker;
pub mod pulse_lance;
mod sim_task;
pub mod user_sandbox;
mod vm_task;

// 使用屬性宏註冊全局幀分配器
#[global_frame_allocator]
static ALLOCATOR: FrameAllocator = FrameAllocator;

#[ostd::main]
fn kernel_main() {
    let mut serial_sink = diag_shell::OstdSerialSink;
    let boot_shell = diag_shell::DiagShell::new(arctypon_abi::CapabilityMask::empty());
    boot_shell.print_prompt(&mut serial_sink);

    // 基礎 Mailbox 測試
    let mut mb: Mailbox<u32, Global> = Mailbox::new_in(8, Global);
    mb.try_send(42).ok();
    println!(
        "arctypon: hello from the actor kernel! recv = {:?}",
        mb.try_recv()
    );

    // 測試 alloc
    let v: alloc::vec::Vec<u8> = alloc::vec![1, 2, 3];
    println!("arctypon: hello from the actor kernel! vec = {:?}", v);

    println!("Arctypon kernel booting on Asterinas OSTD...");
    // SimState 整合測試
    sim_task::run_sim_integration_test();

    // ABI 整合測試
    abi_task::run_abi_integration_test();

    // VM 整合測試
    vm_task::run_vm_and_save_integration_test();

    // 初始化裸機 UEFI GOP 圖形 HUD（只呼叫一次，避免重複 acquire 同一段 IoMem 區間）
    let hud = hud_task::KernelHud::try_init();
    if hud.is_some() {
        println!("arctypon: UEFI GOP HUD initialized!");
    } else {
        println!("arctypon: no UEFI GOP framebuffer detected (headless mode)");
    }

    // Enter interactive dual-mode UART shell & telemetry loop (never returns unless `quit`)
    diag_shell::run_interactive_uart_loop(hud);
}
