# TARGET-008：純 Rust 發布清單（`SHA256SUMS` / `BLAKE3SUMS`）與確定性建造收據（`build-receipt.json`）

* **狀態**：`READY`
* **靈感來源**：NØNOS Release (`nonos.software/download/`) 發布清單結構（`bin/SHA256SUMS`、`bin/BLAKE3SUMS` 與 `attestation/build-receipt.json`）
* **目標路徑**：`xtask/Cargo.toml`、`xtask/src/main.rs`
* **前置依賴**：`TARGET-006`（`.acaps` 密封膠囊）、`TARGET-007`（`sp1-verifier` 接線）

---

## 一、 核心設計目標（Deterministic Release Attestation）

落實「`Rust + Rhai = 100%`」語言鐵律，不依賴外部 `sha256sum` / `b3sum` Shell 指令，直接在 `xtask` 中實作確定性發布封裝與密碼學雜湊清單生成：

1. **標準發布目錄佈局（`target/release-dist/`）**：
   * **`bin/`**：自動收集並匯出核心與密封產物（`arctypon-osdk-bin.iso`、`step_capsule.acaps`、`step_capsule.rgrn`、`step_capsule.proof`、`arctyperaft.hmod`）。
   * **`bin/SHA256SUMS` 與 `bin/BLAKE3SUMS`**：按檔名字典序（Lexicographical Order）確定性排序，輸出與 GNU `sha256sum` / `b3sum` 100% 位元相容的格式（`<64位小寫十六進位雜湊>  <檔名>\n`）。
   * **`attestation/build-receipt.json`**：手寫無宏確定性 JSON 序列化器（零 `serde_json` 額外依賴或純固定欄位格式），記錄格式版本、目標架構（`x86_64-unknown-none`）、工具鏈版本（`nightly-2026-11-16`）、能力位審計摘要（`25 declared, 25 consulted, 0 unenforced`），以及每個 `bin/` 產物的 `size_bytes`、`sha256`、`blake3` 與 `fnv1a_64`。
2. **自我驗證與防竄改檢查（`xtask release --verify`）**：
   * 讀取 `target/release-dist/bin/SHA256SUMS` 與 `BLAKE3SUMS`，逐一重新計算磁碟上 `bin/` 內每個檔案的雙重密碼學雜湊；任何 1 位元組竄改、遺漏檔案或多余幽靈檔案皆回傳明確錯誤。
3. **納入 `xtask gate` 自動化門禁**：
   * 在 `run_gate` 第 3 階段自動執行 `release` 打包與 `--verify` 校驗，並納入「雙次構建雜湊比對」，確保每次發布的 `SHA256SUMS`、`BLAKE3SUMS` 與 `build-receipt.json` 100% 位元級可復現。

---

## 二、 工程交付與驗收標準（Acceptance Criteria）

1. **零新增外部依賴**：僅直接宣告工作區已鎖定的 `sha2 = "0.10"` 與 `blake3 = "1.8"`（或關閉預設 C 優化），`Cargo.lock` 掃描零新增高風險套件。
2. **確定性輸出驗證**：
   * 產出的 `target/release-dist/bin/SHA256SUMS` 與 `BLAKE3SUMS` 可直接通過系統原生 `sha256sum -c SHA256SUMS` 與 `b3sum -c BLAKE3SUMS` 雙向驗證。
3. **門禁與單元測試全綠**：
   * 新增 Host 單元測試覆蓋「雙雜湊計算一致性」與「竄改 `bin/` 產物 1 位元組被 `--verify` 攔截」。
   * `cargo run -p xtask -- gate` 全量綠燈。
