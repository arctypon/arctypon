// SPDX-License-Identifier: MIT OR Apache-2.0
// Declarative build and verification recipe for Arctypon (Host-side Rhai orchestration).

fn build_config() {
    #{
        kernel_toolchain: "nightly-2026-11-16",
        dist_dir: "target/release-dist",
        capsules: [
            #{
                name: "step_capsule",
                src: "assets/arctypon/policy/step.rhai",
                caps: "EXEC_GRAIN,READ_TICK,EMIT_MSG,READ_WORLD",
                epoch: 1
            },
            #{
                name: "cdbus_driver",
                src: "assets/arctypon/drivers/cdbus_poll.rhai",
                caps: "DRIVER_CLAIM,MMIO_MAP,EXEC_GRAIN,READ_TICK,EMIT_MSG",
                epoch: 1
            }
        ]
    }
}

fn run_preflight_and_repro(cfg) {
    log("=== 📦 [Rhai-Xtask] 執行多膠囊離線編譯與雙次構建位元級雜湊比對 ===");
    for item in cfg.capsules {
        let rgrn_a = `target/${item.name}.rgrn`;
        let acaps_a = `target/${item.name}.acaps`;
        let rgrn_b = `target/${item.name}_repro.rgrn`;
        let acaps_b = `target/${item.name}_repro.acaps`;

        grain_compile(item.src, rgrn_a, item.caps);
        capsule_seal(rgrn_a, acaps_a, item.caps, item.epoch);

        // 雙次構建位元級可復現比對
        grain_compile(item.src, rgrn_b, item.caps);
        capsule_seal(rgrn_b, acaps_b, item.caps, item.epoch);
        assert_bit_exact(acaps_a, acaps_b);
    }

    prove_bundle("target/step_capsule.rgrn", "target/step_capsule.proof");
    bindgen_hmod("target/step_capsule.rgrn", "target/arctyperaft.hmod");
    release_pack(cfg.dist_dir, true);
}

fn run_kernel_tests(cfg) {
    log("=== ⚙️ [Rhai-Xtask] 執行 QEMU 裸機 Kernel 測試 (cargo osdk test) ===");
    cargo_toolchain(cfg.kernel_toolchain, "osdk test", "kernel");
}

fn main() {
    let cfg = build_config();
    run_preflight_and_repro(cfg);
    run_kernel_tests(cfg);
    log("=== ✅ [Rhai-Xtask] 配方執行全數通過 ===");
}
