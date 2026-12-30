# Arctypon Handoff v3 — 新對話接續指引

## 1. 目前已完成並通過全門禁的里程碑
- **工作區現況（14 個 Crate + `xtask` + `kernel`）**：
  - `arctypon-types`、`arctypon-abi`、`arctypon-core`、`arctypon-runtime`、`arctypon-save`、`arctypon-sim`、`arctypon-proof`、`arctypon-bindgen`、`arctypon-capsule`、`arctypon-cdbus`、`arctypon-hud`、`arctypon-ui-gate`、`arctypon-rhai-xtask`、`xtask`、`kernel`。
- **最新完成項目**：
  1. 建立 `#![no_std]` + `alloc` 的 `crates/arctypon-rhai-xtask`：包含自訂隔離套件（`ArctyponAutomationPackage` + `max_modules = 0`）、多層 AST 熱補丁、Rhai Grain VM 邊界探針（`GrainVmProbe`），以及 Ring 3 多候選批次競賽與 `SaveAddress` 世代回滾帳本（`Ring3EvolutionEvaluator` + `GenerationLedger`）。
  2. 接入 `xtask` CLI（`cargo xtask probe-grain` 與 `cargo xtask evolve-sim`）並掛入 `cargo xtask gate`（雙次構建位元級雜湊 `0x31114d72f33a2a10` + FIPS 204 ML-DSA-65 簽章驗證通過）。
  3. 接入 `kernel/src/evolve_service.rs` 並在裸機 QEMU `cargo osdk test` 實機通過 `ktest_ring3_self_evolution_tournament_and_rollback`（17/17 項核心測試全綠）。

## 2. 關鍵 API 契約速查（避免重複查檔）
- **`arctypon_abi::CapabilityMask`**（`crates/arctypon-abi/src/capability.rs`）：
  `READ_TICK`, `EMIT_MSG`, `READ_WORLD`, `READ_DATAPACK`, `EXEC_GRAIN`, `EMIT_LOG`, `SAVE_SNAPSHOT`, `DRIVER_CLAIM`, `MMIO_MAP`, `PIO_GRANT`, `DMA_MAP`, `IRQ_BIND`（能力位覆蓋率需維持 `declared == consulted`）。
- **`arctypon_abi::AbiIntent`**（`crates/arctypon-abi/src/intent.rs`）：
  - `AbiIntent::EmitActorEvent { source: ActorId, target: ActorId, event_id: ResourceId, arg: i64 }`
  - `AbiIntent::RequestCheckpoint { source: ActorId, tick: SimTick }`
- **`arctypon_runtime::ArctyponVm`**：
  - `compile_grain_bytes(&self, src: &str)`（僅 `features = ["compiler"]` 時可用，強制 `residual_count == 0`）。
  - `step_grain_bytes(&self, bytecode: &[u8], actor: ActorId, tick: SimTick, caps: CapabilityMask) -> Result<Vec<AbiIntent>, RuntimeError>`（純 `no_std` 裸機可用）。
- **`arctypon_capsule::CapsuleView`**：
  - `CapsuleView::from_bytes(&[u8])` 與 `view.admit(AdmissionRequest { requested_caps, boot_ceiling, min_policy_epoch })`。

## 3. 新對話第一步行動
1. 在新對話貼入 `target_card.md` 與 `handoff3.md`。
2. 立即建立 `crates/arctypon-app`（`Cargo.toml` + `src/lib.rs` 拆分成精簡小文件逐一貼上，避免單次輸出過長中斷），實作 `膠囊 = rhai{app}` 統一應用膠囊介面並跑通 `cargo test -p arctypon-app` 與 `clippy -D warnings`。
3. 接著將 `arctypon-app` 接入 `xtask`（`cargo xtask app`）與 `kernel` 排程閉環。
