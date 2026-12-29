# Arctypon 專案開發交接手冊（HANDOFFv2.md）

* **更新日期**：2026-12-29
* **遠端倉庫**：`https://github.com`（`main` 分支）
* **語言與架構鐵律**：**`Rust + Rhai = 100%`**（零 Shell 業務腳本、零 Python、零 C/C++）。Ring 0 僅保留極小微內核機制，所有驅動、服務、UI 治理與應用皆以純 `.rgrn` 能力受限膠囊運行，全程維持 `#![no_std]` 與 `#![forbid(unsafe_code)]`。
* **驗證狀態**：純 Rust 門禁全線綠燈（25 項宣告能力位 100% 受檢、46 項 Host 單元測試通過、13 項 QEMU 裸機 `#[ktest]` 通過、雙次構建位元級可復現通過）。

---

## 一、三層隔離與雙環密碼學執行模型

1. **Ring 0 物理與確定性核心（`kernel/`）**：
   * 負責頁表隔離、Mediated MMIO 仲介、離線 `.rgrn` 零殘留 AST 位元組碼執行、UEFI GOP `800×600×32` 局部髒矩形 HUD 繪製、雙模序列埠遙測以及 `.acaps` 密封膠囊准入與三態系統呼叫判決。
2. **Ring 3 治理與密碼學門禁（`crates/`）**：
   * **`arctypon-capsule`**：純 `.rgrn` 密封膠囊（`.acaps`）零堆積解析、單調能力包絡交集（`Manifest` 64B + `.rgrn` + `Trailer` 128B）與 **NIST FIPS 204 `ML-DSA-65`** 後量子數位簽章／驗章（`pqc-mldsa`）。
   * **`arctypon-proof`**：ZK 證明封包雙重承諾驗證，接線 **`sp1-verifier v6.10.0`**（`zk-sp1` 純 Rust `#![no_std]` 固定形狀 Groth16 / Plonk 曲線配對驗證器）。
   * **`arctypon-bindgen` / `arctypon-ui-gate` / `arctypon-abi`**：`4+4+8` 位元 `SaveAddress` 分區尋址、可信桌面 `z >= 0x4000_0000` 隔離、防探測表面白名單與單一輸入路由。
3. **App 數位孿生投影（`arctyperaft-client` / `arctypon-bridge`）**：
   * 透過 `COM2` TCP 介面進行狀態同步與 3D 體素投影。

---

## 二、九大工程里程碑（`TARGET-001` ～ `TARGET-009` 全數歸檔至 `finish_cards/`）

### V1 基礎微內核與隔離治理（`TARGET-001` ～ `TARGET-005`）
* **TARGET-001（硬體仲介者 `hw_broker.rs`）**：實作 5 項硬體能力位、無 IOMMU 拒絕 Bus-Master DMA 鐵律，以及隔離影子頁映射與熔斷撤銷。
* **TARGET-002（可信桌面 `arctypon-ui-gate`）**：實作 13 項 UI/輸入能力位、統一 `AccessDenied` 防 Handle 探測、保留和弦直通系統殼層與 5 秒 spawn 焦點窗口。
* **TARGET-003（三層契約 `arctypon-bindgen`）**：實作 `4+4+8` 位元 `SaveAddress` 分區尋址、單調遞減能力令牌與標準 `.hmod` 封包預檢。
* **TARGET-004（零知識證明門禁 `arctypon-proof`）**：實作 64-byte 標頭與 48-byte 公開輸出承諾綁定，並於 QEMU 實測雙環密封膠囊防替換攔截。
* **TARGET-005（純 Rust 門禁工具 `xtask`）**：實作靜態能力位覆蓋率稽核與自動化全量門禁執行器，隔離不同 nightly 工具鏈快取目錄。

### V2 純 `.rgrn` 密封膠囊與後量子密碼學全棧（`TARGET-006` ～ `TARGET-009`）
* **TARGET-006（純 `.rgrn` 密封膠囊 `crates/arctypon-capsule` & 100% 純 Rust 改造）**：
  * 借鏡 NØNOS 能力包絡模型，實作零堆積 `CapsuleView`、策略紀元（`policy_epoch`）防回滾、三態系統呼叫判決（`Allow` / `DenyEperm` / `TerminateSigsys`）與子膠囊單調降權；同步消除根目錄所有 `.sh` 腳本，並在 `xtask gate` 落地雙次構建位元級雜湊比對。
* **TARGET-007（真實零知識密碼學驗證 `sp1-verifier v6.10.0`）**：
  * 在 `arctypon-proof` 啟用 `zk-sp1` 特性接線 `sp1-verifier v6.10.0`（純 Rust `#![no_std]` 固定形狀 Groth16 / Plonk 路徑，規避動態張量漏洞 GHSA-p7v2-jjv3-8p8f），通過內建 BN254 橢圓曲線配對拒絕偽造證明測試。
* **TARGET-008（確定性發布清單與建造收據 `xtask release`）**：
  * 復用純 Rust `sha2` 與 `blake3`，按字典序自動匯出 `target/release-dist/bin/SHA256SUMS`、`bin/BLAKE3SUMS` 與 `attestation/build-receipt.json`（兼容 GNU `sha256sum -c` 與 `b3sum -c`）。
* **TARGET-009（FIPS 204 後量子數位簽章 `ml-dsa v0.1.3`）**：
  * 遵循 2026 年後量子基線淘汰 256-bit 古典曲線，在 `arctypon-capsule`（`pqc-mldsa` 特性）與 `xtask release` 接入 `ML-DSA-65`（公鑰 1952B、簽章 3309B、確定性 32B 種子派生），為膠囊承諾與發布清單提供抗量子簽章背書。

---

## 三、驗證基線與產物指紋（Deterministic Fingerprints）

* **能力位靜態稽核**：`capabilities: 25 declared, 25 consulted, 0 unenforced`
* **策略位元組碼（`target/step_capsule.rgrn`）**：`181 bytes`, `residual=0`, `fnv1a=0xa5e3ed83a7f6b27c`, `caps=0x17`
* **密封膠囊映像（`target/step_capsule.acaps`）**：`376 bytes`, `epoch=1`, 雙次構建位元級一致 `fnv1a=0x31114d72f33a2a10`
* **標準模組封包（`target/arctyperaft.hmod`）**：`mod=arctyperaft.core`, `partitions=0x0003`
* **QEMU 裸機測試（`cargo osdk test`）**：`13 passed; 0 failed`（含 `ktest_sealed_acaps_capsule_in_qemu`）

---

## 四、常用純 Rust 開發與同步指令

* **執行純 Rust 全量門禁（含雙次構建比對與 QEMU 裸機測試）**：
  ```bash
  cargo run -p xtask -- gate
  ```
* **執行全量門禁並附加 RAPx 深度靜態審計**：
  ```bash
  cargo run -p xtask -- gate --rapx
  ```
* **單獨測試後量子 `ML-DSA-65` 與 `SP1` 密碼學驗證器**：
  ```bash
  cargo test -p arctypon-capsule --features pqc-mldsa
  cargo test -p arctypon-proof --features zk-sp1
  ```
* **封裝獨立 `.rgrn` 與 `.acaps` 密封膠囊並生成發布雜湊清單**：
  ```bash
  cargo run -p xtask -- grain --input assets/arctypon/policy/step.rhai --output target/step_capsule.rgrn --verify
  cargo run -p xtask -- capsule --rgrn target/step_capsule.rgrn --output target/step_capsule.acaps
  cargo run -p xtask -- release --dist-dir target/release-dist --verify
  ```

---

## 五、下一階段演進路線（V3 候選任務）

1. **驅動膠囊與 `sansio` 確定性匯流排（`RESEARCH-001` 落地）**：實作純 Rust `#![no_std]` CDBUS 狀態機（MODBUS CRC-16 與無鎖頁交換），並搭配 Ring 3 純 `.rgrn` 驅動膠囊透過 `HardwareBroker` 進行外設控制驗證。
2. **核心脈衝與熔斷閉環**：將 `arctypulse` 確定性心跳與 `arctyplance` 熔斷機制接入核心主迴圈，聯動焦點超時、硬體授權回收與 `SyscallVerdict::TerminateSigsys` 隔離銷毀。
3. **裸機核心零警告清零**：清理 `kernel/src/diag_shell.rs` 中的 5 個 `dead_code` 警告（如 `UartRxRing` 與 `can_emit_diagnostic_log` 接線或精簡），達成 `cargo osdk test` 完全零警告構建。
