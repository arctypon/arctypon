# arctypon

[![crates.io](https://shields.io)](https://crates.io)
[![docs.rs](https://docs.rs)](https://docs.rs)
[![license](https://shields.io)](LICENSE-MIT)

**Dual-Ring Deterministic Actor Microkernel & Sandboxed Rhai Grain Runtime in `no_std` Rust — built on [Asterinas OSTD/OSDK](https://github.com).**

> **Core Axiom (`SYS-ARCH-ARCTYPON-V2-FINAL`)**: Ring 0 is strictly `ostd + rhai.nostd`. `ostd` provides physical mechanisms (paging, scheduling, interrupts, IPC, `ostd::user`, `HardwareBroker`). `rhai.nostd` uses the `ostd` interface to expose deterministic, capability-bounded services to Ring 3. All drivers, UI compositors, services, policy governance, and the optional self-evolution service execute in Ring 3 as capability-bounded `Rhai Engine` capsules (compiled offline to pure `.rgrn` bytecode) invoking mediated, zero-ambient-authority Rust primitives (`Rust + Rhai = 100%`, `#![forbid(unsafe_code)]`).

## Architecture & Workspace Crates

| Crate / Path | Layer | Purpose | Status |
|---|---|---|---|
| `kernel/` (`arctypon`) | Ring 0 TCB | `ostd` bare-metal microkernel mechanisms + `rhai.nostd` service layer (`no_ast`, `only_i64`, `no_float`, `residual_count == 0`, fuel metering) providing deterministic services to Ring 3. No `std`, no Linux-ABI, no `rustix`, no `.acaps` management. | ✅ Verified (14/14 QEMU `#[ktest]`) |
| `crates/arctypon-capsule` | Ring 3 / Gate | Pure `.rgrn` sealed capsule format (`.acaps`), NØNOS-style monotonic capability envelope (`Allow`/`DenyEperm`/`TerminateSigsys`), and **FIPS 204 `ML-DSA-65`** post-quantum signatures. **Only exists in Ring 3.** | ✅ Verified |
| `crates/arctypon-proof` | Ring 3 / Gate | `ProofBundleHeader` (`ARCTPRF1`) + `CapsulePublicValues` (`48B`) binding with **`sp1-verifier v6.10.0`** (`no_std` fixed-shape Groth16 / Plonk BN254 verifier). Proof generation and verification are Ring 3 responsibilities. | ✅ Verified |
| `crates/arctypon-cdbus` | Ring 3 Driver | Zero-alloc, deterministic `sansio` CDBUS frame codec (MODBUS CRC-16, `≤ 253B` payload) and 256B shadow-page controller for Ring 3 `.rgrn` driver capsules. | ✅ Verified |
| `crates/arctypon-ui-gate` | Ring 3 UI | Anti-probing `SurfaceRegistry`, trusted band (`z >= 0x4000_0000`), and deterministic `InputRouter`. | ✅ Verified |
| `crates/arctypon-bindgen` | Ring 3 / ABI | `SaveAddress(u16)` (`4+4+8` partitioning), monotonic `CapabilityToken`, `EngineSpec`, and `.hmod` spawn gate. | ✅ Verified |
| `crates/arctypon-abi` | Shared ABI | Zero-copy `#[repr(C)]` IPC layouts & strict `CapabilityMask` (`bitflags`). | ✅ Verified |
| `crates/arctypon-runtime` | Ring 0 / Host | Sandboxed `rhai v1.28.0` Grain VM (`no_ast`, `no_float`, `only_i64`, `residual_count == 0`, fuel metering, Sans-IO intent collection). Used in Ring 0 as `rhai.nostd` and in Ring 3 for `.rgrn` execution. | ✅ Verified |
| `crates/arctypon-sim` | Ring 3 / Simulation | Deterministic fixed-point simulation state & hybrid AI + Grain execution. | ✅ Verified |
| `crates/arctypon-hud` | Ring 3 / Graphics | `#![no_std]` Arctic Borealis software renderer with dirty-rectangle tracking. | ✅ Verified |
| `crates/arctypon-save` | Ring 3 / Persistence | Deterministic `ARCTSAVE` state serialization with 64-bit FNV-1a integrity verification. FNV-1a is a fast-path check only; tamper resistance is provided by `.acaps` seals and proof bundles. | ✅ Verified |
| `crates/arctypon-core` | Ring 3 / Core | Zero-heap actor mailboxes, backpressure dispatch, and fixed-point utility AI. | ✅ Verified |
| `crates/arctypon-types` | Shared Primitives | Deterministic `SimTick`, `ResourceId`, fixed-point math, PRNG, and zero-copy `.apack` reader. | ✅ Verified |
| `xtask/` | Toolchain | 100% pure-Rust & layered Rhai declarative build/gate runner (`pack`, `inspect`, `push`, `replay`, `grain`, `capsule`, `prove`, `bindgen`, `release`, `script`, `capability-audit`, `gate`). | ✅ Verified |

## Design Principles

- **`Rust + Rhai = 100%` (`#![no_std]` & `#![forbid(unsafe_code)]`)**: Zero shell business scripts, zero Python, and zero C/C++. Every kernel module and workspace crate outside the OSTD framework boundary forbids `unsafe`, `unwrap`, `expect`, and `panic`.
- **Ring 0 = `ostd + rhai.nostd`**: Ring 0 contains only the physical mechanisms (`ostd`) and the deterministic service layer (`rhai.nostd`). `rhai.nostd` uses `ostd` interfaces to provide capability-bounded services to Ring 3. Ring 0 never parses `.rhai` source, never accepts dynamic `.acaps`, and never links `std`.
- **Capability-Bounded `Rhai Engine` over Rust Primitives**: Drivers, UI logic, governance policies, and the optional self-evolution service run inside fuel-metered `Rhai Grain` capsules (`only_i64`, `no_float`, zero residual AST). Scripts have zero ambient authority and can only invoke explicitly mediated Rust functions authorized by `CapabilityMask`.
- **Post-Quantum & Zero-Knowledge Attestation**: Sealed `.acaps` bundles and deterministic release manifests (`bin/SHA256SUMS`, `bin/BLAKE3SUMS`, `attestation/build-receipt.json`) are backed by **NIST FIPS 204 `ML-DSA-65`** signatures (`ml-dsa v0.1.3`) and **`sp1-verifier v6.10.0`** Groth16/Plonk proofs. Sealing, signing, and proof generation are Ring 3 operations.
- **Mediated Hardware & Trusted UI**: Hardware access is mediated via `HardwareBroker` (enforcing No-IOMMU DMA denial and revocable 4 KiB shadow MMIO pages), while UI surfaces and raw inputs are isolated via `arctypon-ui-gate`.
- **100% Enforced Capabilities & Reproducible Builds**: `cargo xtask gate` statically verifies that every declared capability bit (`25/25`) is enforced and enforces bit-exact dual-build hash matching across `.acaps` artifacts.
- **Optional Linux-ABI Bridge (Ring 3 only)**: When an app requires Linux-ABI semantics, it must be packaged as a dedicated Ring 3 app capsule (e.g. `[rustix.rgrn].acaps`). `rustix` is used only inside this Ring 3 capsule as a mediated POSIX bridge; it never enters Ring 0 TCB. Every POSIX call is mapped to an explicit capability bit and checked by `typed-path` and `CapabilityMask`.
- **Self-Evolution Belongs to Ring 3**: Self-evolution is an optional Ring 3 policy-kernel service Actor. It may generate candidates, compile `.rgrn`, request sealing, and propose promotions. It never modifies `ostd`, `CapabilityMask` envelopes, or `arctypane` trusted-band rules. Reference promotion requires governance approval (`EVOLVE_PROMOTE` / `REFERENCE_SWAP`); Ring 0 only executes sealed `.rgrn` and reports deterministic measurements.

## Building & Verification

Kernel development uses Asterinas OSDK (`cargo-osdk`, `nightly-2026-11-16`, `x86_64` Ubuntu + QEMU):

```bash
# 1. Run full pure-Rust verification gate (capability audit, clippy, 47 unit tests, dual-build bit-exact check, PQC release sums, 14 QEMU ktests, and RAPx audit)
cargo run -p xtask -- gate --rapx

# 2. Run layered Rhai declarative build & verification recipe with AST hot-patch override (fast iteration skipping QEMU)
cargo run -p xtask -- script xtask/xtask_gate.rhai --patch xtask/xtask_fast.rhai

# 3. Compile a standalone .rgrn capsule, seal into a post-quantum .acaps bundle, and emit deterministic release sums
cargo run -p xtask -- grain   --input assets/arctypon/policy/step.rhai --output target/step_capsule.rgrn --verify
cargo run -p xtask -- capsule --rgrn target/step_capsule.rgrn --output target/step_capsule.acaps
cargo run -p xtask -- release --dist-dir target/release-dist --verify

# 4. Run standalone cryptographic test suites (FIPS 204 ML-DSA-65 & SP1 Groth16/Plonk BN254)
cargo test -p arctypon-capsule --features pqc-mldsa
cargo test -p arctypon-proof --features zk-sp1
```

See the [Asterinas OSDK guide](https://github.io) for environment prerequisites.

## License

Licensed under either of

 * Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
   <http://apache.org>)
 * MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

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