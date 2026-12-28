# Research Card：hash crates 選型與確定性分層（rapidhash / RustCrypto / axhash / blake512）

- 日期：2026-11-21
- 狀態：research（含規則延伸候選；rapidhash portable 層 + RustCrypto 為候選依賴）
- 來源：github API ×4；rapidhash README + crates.io API（4.5.1）；RustCrypto/hashes README；
  axhash README；blake512-hash README；使用者截圖（no_std hash 景觀，標記來源）
- 標籤：hash, determinism, state_hash, const-fn, portable-vs-inmemory, hashdos, no_std
- 授權註記：rapidhash MIT/Apache-2.0；RustCrypto/hashes MIT/Apache-2.0；axhash MIT；blake512-hash MIT——皆寬鬆。
- 關聯卡：rule_card_determinism（state_hash 紅線）、sansio_webrtc_rs、no_std_actor_primitives（bytes）、
  minecraft_namespaced_id（ID intern）、weight_space_programming（hash-bound rollback）。

## 0. 直接結論（三層雜湊政策）
| 層 | 用途 | 選型 | 理由 |
|---|---|---|---|
| **L1 規格固定** | state_hash／Manifest 內容定址／WORM journal | **RustCrypto sha2(SHA-256)/blake2/sha3**（no_std） | 輸出由規格+向量固定，跨平台/跨編譯器逐位元相同；硬體加速不改 digest |
| **L2 可攜 seeded** | 跨建置/持久化的非密碼學雜湊；hashbrown fixed-Seed 之「Seed」 | **rapidhash portable v3 + 固定 RapidSecrets** | 官方保證 v3 輸出跨平台/跨主版本穩定；streaming chunk-無關；no_std |
| **L3 編譯期** | Dispatcher 靜態表／ID intern／capability 查表 | **rapidhash const fn** | const eval 兩環同 rustc → 結構上一致；零運行期成本 |
| **禁用** | — | rapidhash **in-memory 層**（RapidHasher/RandomState）、ahash runtime-rng、fxhash/ritehash | in-memory 層明文跨 compiler version 不穩定 → 靜默破壞重放；runtime-rng 違反紅線；fxhash usize 寬度依賴 |

## 1. rapidhash（hoxxep/rapidhash，MIT/Apache-2.0，4.5.1）
- 291★；67.5M 下載；MSRV 1.71；pushed 2026-07-20；使用者：Fuchsia、Turso、alloy-primitives 等。
- wyhash 官方繼任；**平台獨立**（不依賴向量/密碼硬體）；**完全 const**；no_std（關 std；seeding 退化为 ASLR 弱熵）。
- **🎯 雙層 API（確定性關鍵）**：
  - Portable：`v1/v2/v3`（v3 推薦、唯一可 streaming）；`RapidSecrets::seed(u64)`/`DEFAULT_RAPID_SECRETS`；
    **輸出跨 crate 主版本保證穩定**；C++ 相容；`bulk == stream == read`（chunk 邊界無關）。
  - In-memory：`RapidHasher`/`RandomState`/`GlobalState`/`SeedableState`（含 `fixed()`）/`RapidHashMap`；
    **明文：不保證跨平台/跨 compiler/跨 crate 版本一致**（std Hasher trait 不適可攜雜湊）。
- DoS：keyed、「minimally DoS resistant」；**固定 secrets = 無抗碰撞能力**（seed 可知即可構造碰撞）。
- features：default=std；getrandom_03/04（無 std 之熵源，wasm 需 wasm_js）；**unsafe**（3-4% 提速，跳過邊界檢查）；nightly。
- 建議 release profile：lto=fat + codegen-units=1（與本專案 kernel profile 一致）。
- rapidrand 已_split_（PRNG）——紅線要求自製 xorshift64*/PCG，**不採用**。

## 2. RustCrypto/hashes（MIT/Apache-2.0）
- 純 Rust 密碼學雜湊集合；**全部 no_std**（關 default features）；digest trait 生態。
- README 推薦新應用：**BLAKE3（獨立 crate，BLAKE3 team 維護）/ SHA-2 / SHA-3**。
- sha2 MSRV **1.88**、sha3/blake2 MSRV 1.85 → ≤ 本專案兩環工具鏈（stable 1.100 / nightly≈1.99-dev）✓。
- 2314★/352 forks；pushed 2026-11-20（活躍）；legacy（md5/sha1）標 broken-heart 避免。
- **確定性**：digest 由規格固定 + 公開測試向量 → 跨平台/跨編譯器逐位元相同（安全契約本身）。

## 3. axhash（robby031/axhash，MIT）⚠️ 拒絕待審計
- 自稱「high-performance **deterministic** hashing family」；workspace：axhash／axhash-map（hashbrown）／
  axhash-indexmap；axhash-core = no_std engine；axhash-ffi = C ABI。
- **0★/0 forks；created 2026-05-01、pushed 2026-06-28（停更 ~5 月）**；README 極薄；
  docs/algorithm.md **404** → seed 語義/跨平台保證**未驗證**。
- → 不採用；若未來考慮須先審計演算法文件與 seed 行為。

## 4. blake512-hash（bshuler，MIT）⚠️ 規格確定但維護風險
- 純 Rust **BLAKE-512**（原始 BLAKE，SHA-3 finalist；非 BLAKE2/3）；no unsafe；no_std；digest v0.10；
  13 向量對照 sphlib C 參考；sphlib blake64 移植（MIT, Thomas Pornin）。
- **created=pushed=2026-03-22（單日仓库）、0★** → 無維護。
- 同輸出長度需求 → 選 RustCrypto **blake2**（BLAKE2b-512）；僅 Quark 鏈相容場景才考慮本 crate。

## 5. 截圖景觀（標記來源，未全數核實）
- simsys/fchashmap：固定容量 Robin Hood no_std HashMap、零 heap → no_std 容器候選（L2/L3 搭配）。
- veorq/siphasher：SipHash 規格固定 + 固定 key → Hasher-trait 相容備援（較慢但規格級確定）。
- ritelabs/ritehash（fxhash）：**usize 寬度依賴** → 跨 32/64 架構輸出不同 → 排除（紅線陷阱實例）。

## 6. 紅線交叉檢查
| 紅線 | 發現 |
|---|---|
| 確定性 | 🎯 L1 規格固定 ✓；L2 portable v3 + fixed secrets ✓（官方穩定保證）；**L2 in-memory 層 ✗（跨 compiler 不穩定 → 靜默破壞 host/kernel 重放）**；ahash runtime-rng ✗（Rhai 卡同結論）；fxhash 寬度 ✗。const 層 ✓（同 rustc const eval）。 |
| 穷尽解构 | —（非型別層）；hash 演算法切換須經 Manifest `hash_alg` 欄位穷尽匹配（新演算法 = 新 variant = 編譯錯誤）。 |
| 擴展安全 | 🎯 **HashDoS 分級**：固定 secrets 僅限 Manifest 派生/可信鍵；**插件供給鍵 → BTreeMap 或 L1**（碰撞可構造）。`unsafe` feature（rapidhash）= 依賴層 unsafe → 歸 OSTD 信任邊界審計，kernel 自有碼仍 deny。 |
| bak_first / 版本 | hash 演算法或 seed 變更 = state_hash 格式變更 → **Manifest 記錄 `hash_alg` + `hash_seed` 版本**（flattening 教訓：舊歸檔仍可驗證）；gate.sh 加**跨建置向量測試**（同輸入 → host stable 與 kernel nightly digest 相同）。 |
| no_std | L1 ✓（digest no_std）；L2 ✓（關 std；熵源需 getrandom 或固定 seed）；fchashmap ✓ 零 heap。 |

## 7. 對 arctypon 的提煉
1. **state_hash = L1**：sha2-256（相容性/向量最全）或 blake2b（速度）；Manifest/WORM/內容定址共用；
   `hash_alg`+`hash_seed` 入 Manifest（原子變更、可回滾、舊檔可驗）。
2. **fixed-Seed 之「Seed」= L2 portable v3 + 常數 RapidSecrets**：落實紅線「hashbrown 固定 Seed」的**精確 API**；
   禁 in-memory 層進入任何持久化/跨建置路徑（lint/審查檢查點）。
3. **L3 const 完美雜湊**：Dispatcher route 表／namespaced ID intern／capability ID → const fn 編譯期建表
   （接 minecraft ID + ego-tree registry + route-fixed）。
4. **HashDoS 政策**：鍵來源分級（Manifest 可信 → L2；插件供給 → BTreeMap/L1）寫入 extension_safety 延伸。
5. **gate.sh 延伸**：跨建置 digest 向量測試（host stable 1.100 vs kernel nightly）= 重放門禁的雜湊層實例。

## 8. 候選 target_cards
1. `state_hash_alg_selection`：L1 選型（sha2-256 vs blake2b vs BLAKE3 評估）+ Manifest hash_alg/hash_seed 版本化 + gate 向量測試。
2. `hasher_seed_policy`（規則延伸）：portable-tier-only 政策；禁 in-memory/ahash-runtime-rng 入持久化路徑；HashDoS 鍵分級。
3. `const_perfect_hash_dispatch`：L3 編譯期靜態表（Dispatcher/ID intern）。
4. （低優先）`nostd_hashmap_eval`：fchashmap vs hashbrown+L2-fixed vs BTreeMap（kernel 環容器）。

## 9. 開放問題
- axhash 演算法/seed/跨平台保證（docs 404）→ 審計前禁用。
- BLAKE3 crate（獨立 repo）no_std/SIMD 跨平台輸出保證/授權 → 單獨評估（README 推薦）。
- rapidhash `unsafe` feature 取捨（3-4% 提速 vs 依賴 unsafe 審計邊界）。
- const eval 在 kernel nightly 對 rapidhash const fn 的限制（大輸入/迴圈上限）。
- siphasher 固定 key 作為 Hasher-trait 備援 vs 自包 rapidhash v3 為 Hasher（後者需確保只用 portable 層）。
- fchashmap 授權/活躍度/Robin Hood 刪除成本（未核實）。

## 10. 參考
- github API ×4 + README ×4 + crates.io rapidhash（2026-11-21 核實）；使用者截圖景觀。
- 關聯卡：rule_card_determinism／sansio_webrtc_rs／no_std_actor_primitives／minecraft_namespaced_id／
  weight_space_programming（hash-bound rollback）／Rhai 卡（ahash runtime-rng 前例）。