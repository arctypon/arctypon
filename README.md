# arctypon

   [![crates.io](https://shields.io)](https://crates.io)
   [![core](https://shields.io)](https://crates.io)
   [![docs](https://docs.rs)](https://docs.rs)
   [![license](https://shields.io)](LICENSE-MIT)

**Dual-Ring Deterministic Actor Microkernel & Sandboxed Rhai Grain Runtime in `no_std` Rust — built on
[Asterinas OSTD/OSDK](https://github.com).**

> **Core Axiom (`SYS-ARCH-ARCTYPON-V1-FINAL`)**: Ring 0 retains only minimal microkernel mechanisms (`ostd` + `Rhai Grain`); all drivers, UI compositors, services, and policy governance execute as capability-bounded Ring 3 capsules (`Rust + Rhai = 100%`, `#![forbid(unsafe_code)]`).

## Architecture & Workspace Crates

| Crate / Path | Layer | Purpose | Status |
|---|---|---|---|
| `kernel/` (`arctypon`) | Ring 0 TCB | OSTD bare-metal kernel (`UserSandbox`, `DualRingCapsule`, `HardwareBroker`, UEFI GOP `KernelHud`, dual-mode `DiagShell`) | ✅ Verified (12/12 QEMU `#[ktest]`) |
| `crates/arctypon-abi` | Shared ABI | Zero-copy `#[repr(C)]` IPC layouts & strict `CapabilityMask` (`bitflags`) | ✅ Verified |
| `crates/arctypon-bindgen` | Ring 3 / ABI | `SaveAddress(u16)` (`4+4+8` partitioning), monotonic `CapabilityToken`, `EngineSpec`, and `.hmod` spawn gate | ✅ Verified |
| `crates/arctypon-proof` | Ring 3 / Gate | `ProofBundleHeader` (`ARCTPRF1`) + `CapsulePublicValues` (`48B`) binding with `Sp1NoStdVerifier` abstraction | ✅ Verified |
| `crates/arctypon-ui-gate` | Ring 3 UI | Anti-probing `SurfaceRegistry`, trusted band (`z >= 0x4000_0000`), and deterministic `InputRouter` | ✅ Verified |
| `crates/arctypon-runtime` | Ring 0 / Host | Sandboxed Rhai Grain VM (`no_ast`, `residual_count == 0`, fuel metering, Sans-IO intent collection) | ✅ Verified |
| `crates/arctypon-sim` | Simulation | Deterministic fixed-point simulation state & hybrid AI + Grain execution | ✅ Verified |
| `crates/arctypon-hud` | Graphics | `#![no_std]` Arctic Borealis software renderer with dirty-rectangle tracking | ✅ Verified |
| `crates/arctypon-save` | Persistence | Deterministic `ARCTSAVE` state serialization with 64-bit FNV-1a integrity verification | ✅ Verified |
| `crates/arctypon-core` | Core | Zero-heap actor mailboxes, backpressure dispatch, and fixed-point utility AI | ✅ Verified |
| `crates/arctypon-types` | Primitives | Deterministic `SimTick`, `ResourceId`, fixed-point math, PRNG, and zero-copy `.apack` reader | ✅ Verified |
| `xtask/` | Toolchain | Pure-Rust offline compiler & gate runner (`pack`, `inspect`, `push`, `replay`, `grain`, `prove`, `bindgen`, `capability-audit`, `gate`) | ✅ Verified |

## Design Principles

- **`#![no_std]` & `#![forbid(unsafe_code)]`**: Every kernel module and workspace crate outside the OSTD framework boundary forbids `unsafe`, `unwrap`, `expect`, and `panic`.
- **Dual-Ring Rhai Capsules**: Policy governance, AST compilation, and ZK proof attestation stay in Ring 3; Ring 0 executes only precompiled, zero-AST `.rgrn` bytecodes under monotonic `CapabilityMask` attenuation.
- **Mediated Hardware & Trusted UI**: Hardware access is mediated via `HardwareBroker` (enforcing No-IOMMU DMA denial and revocable shadow MMIO pages), while UI surfaces and raw inputs are isolated via `arctypon-ui-gate`.
- **100% Enforced Capabilities**: `cargo xtask capability-audit` statically verifies that every declared capability bit (`25/25`) has active host enforcement checks.

## Building & Verification

Kernel development uses Asterinas OSDK (`cargo-osdk`, `nightly-2026-11-16`, `x86_64` Ubuntu + QEMU):

```bash
# Run full pure-Rust verification gate (capability audit, clippy, 40 unit tests, .rgrn/.proof/.hmod packaging, 12 QEMU ktests, and RAPx audit)
cargo run -p xtask -- gate --rapx

# Compile & preflight-verify a standalone .rgrn capsule, wrap into a proof bundle, and generate an .hmod package
cargo run -p xtask -- grain   --input assets/arctypon/policy/step.rhai --output target/step_capsule.rgrn --verify
cargo run -p xtask -- prove   --rgrn target/step_capsule.rgrn --output target/step_capsule.proof
cargo run -p xtask -- bindgen --rgrn target/step_capsule.rgrn --output target/arctyperaft.hmod

# Boot Arctypon in QEMU with UEFI GOP graphical HUD + COM2 TCP :4444
./run-gui.sh
```

See the [OSDK guide](https://github.io) for prerequisites.

## License

Licensed under either of

 * Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
   <http://apache.org>)
 * MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.

### Third-party components

arctypon is built on Asterinas OSTD and OSDK (MPL-2.0). Using them as
dependencies does not affect the licensing of arctypon's own source files;
files copied or modified from MPL-2.0 code remain under MPL-2.0, with source
available at <https://github.com>.

## Trademarks

"arctypon"™ and the arctypon logo are trademarks of 靈月夜 (Luna-night).
The code licenses grant no trademark rights. Forks must be renamed and
clearly marked as unofficial.

arctypon is an independent project and is not affiliated with or endorsed
by the Asterinas project.
