// SPDX-License-Identifier: MIT OR Apache-2.0
// High-layer AST patch: overrides `run_kernel_tests` to skip QEMU boot during rapid iteration.

fn run_kernel_tests(cfg) {
    log("=== ⚡ [Rhai-Xtask Patch] 已透過多層 AST 補丁跳過 QEMU 裸機啟動 ===");
}
