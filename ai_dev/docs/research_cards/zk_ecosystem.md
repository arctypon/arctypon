# Research Card：ZK 生態全景（STARK / SNARK / Plonk 四大路線）

- 日期：2026-11-22
- 狀態：research（批量收錄；分 4 類：STARK-provers / SNARK-ecosystem / hybrid-ZK / plonk-fri）
- 來源：GitHub API（6 個專案，含 arkworks org 多個 repo）
- 標籤：zk-stark, zk-snark, plonk, fri, circle-stark, zero-knowledge, cryptography
- 授權註記：全部 Apache-2.0 或 MIT ✓
- 關聯卡：rule_card_determinism（ZK 證明是確定性的終極應用）、ostd_soundness、
  actor_archive_typed_path（actor state 可驗證）

## 0. 總覽矩陣

| Project | Stars | 定位 | 路線 | 授權 | 維護者 | 活躍度 |
|---|---|---|---|---|---|---|
| **winterfell** | 909 | STARK prover/verifier | STARK | MIT | Meta | ⚠️ 2025-07 |
| **stwo** | 509 | Circle STARK prover | Circle-STARK | Apache-2.0 | StarkWare | ✅ 2026-11 |
| **plonky3** | 25* | Plonk + FRI prover | Plonk+FRI | Apache-2.0 | Succinct | ⚠️ 2024-12 |
| **lambdaworks** | 739 | SNARK + STARK 雙軌 | 混合 | Apache-2.0 | LambdaClass | ⚠️ 2026-08 |
| **arkworks** | 917★ | 完整 ZK 生態系 | SNARK/R1CS | Apache-2.0 | arkworks-rs org | ✅ 2026-11 |

*註：plonky3 僅 25★ 與預期不符，可能為 archive/mirror；真實專案應為 Plonky3 主倉

## 1. ZK 四大路線比較
ZK 證明系統路線圖（2026 狀態）
│
├── STARK（透明設定，無信任設置）
│ ├── winterfell（Meta，經典 STARK）
│ └── stwo（StarkWare，Circle STARK 新範式）
│
├── SNARK（簡潔證明，需信任設置）
│ └── arkworks（完整生態：algebra + poly-commit + marlin + snark）
│
├── Plonk+FRI（通用 SNARK + FRI 優化）
│ └── plonky3（Succinct，Polygon 背景）
│
└── 混合（SNARK + STARK 元件可選）
└── lambdaworks（LambdaClass，阿根廷 ZK 團隊）


### 1.1 關鍵技術差異

| 維度 | STARK | SNARK (Groth16/Marlin) | Plonk+FRI |
|---|---|---|---|
| **Trusted Setup** | ❌ 不需要 | ✅ 需要 | ⚠️ Universal setup |
| **證明大小** | ~100KB | ~200 bytes | ~500 bytes |
| **驗證時間** | ~10ms | ~1ms | ~2ms |
| **證明時間** | ~1-10s | ~0.5-5s | ~0.5-3s |
| **後量子安全** | ✅ 是 | ❌ 否（依賴 pairing） | ⚠️ 部分 |
| **遞歸友好** | ✅ 高 | ⚠️ 中 | ✅ 高 |
| **代表專案** | winterfell, stwo | arkworks | plonky3 |

## 2. 專案詳情

### 2.1 meta/winterfell（Meta STARK）

- **版本**：0.13.0（crates.io）
- **Stars**：909 / Forks：230
- **Created**：2021-04-23（5 年歷史）
- **Last push**：2025-07-19（⚠️ 近期不活躍）
- **授權**：MIT ✓
- **LOC**：中型 Rust 專案

**設計特點**：
- 通用 STARK prover/verifier（arbitrary computations）
- AIR（Algebraic Intermediate Representation）作為輸入
- 支援 GPU 加速（透過 feature flags）
- 多執行緒 parallelization
- 完整 no_std 支援

```rust
use winterfell::{
    prove, verify, Air, AirContext, Assertion, EvaluationFrame,
    FieldExtension, HashFn, ProofOptions, Trace, TraceTable,
};

// 定義 AIR（計算的代數表示）
struct FibonacciAir { /* ... */ }
impl Air for FibonacciAir { /* transition constraints */ }

// 生成證明
let proof = prove::<FibonacciAir, Blake3_256>(
    trace, pub_inputs, options
)?;

// 驗證證明（~10ms）
verify::<FibonacciAir, Blake3_256>(proof, pub_inputs)?;

對 arctypon 的啟示：
actor state transition 可編譯為 AIR，生成 STARK 證明
證明可作為「actor 行為可驗證」的密碼學保證
適合 core 環的「確定性 + 可審計」紅線
2.2 starkware-libs/stwo（Circle STARK）
Stars：509 / Forks：183
Created：2023-07-16（3 年歷史）
Last push：2026-11-20（極活躍，昨天更新）
授權：Apache-2.0 ✓
LOC：~17,700 lines
設計特點：
Circle STARK：使用圓群（circle group）而非乘法群
更高效的多項式承諾（基於 Mersenne-31 field）
極致 SIMD 優化（AVX512 / NEON）
專為 Starknet 設計
後量子安全

rust
// Circle STARK 的核心優勢：Mersenne-31 field
// p = 2^31 - 1，允許極快的 modular arithmetic
// 圓群結構讓 FRI（Fast Reed-Solomon IOP）更高效

對 arctypon 的啟示：
Circle STARK 是 STARK 的最新範式（2024+）
Mersenne-31 field 算術可借鑒到 state_hash 計算
SIMD 優化策略可參考（確定性 SIMD 是可行方向）
2.3 succinctlabs/plonky3（Plonk+FRI）
Stars：25*（可疑，可能為 archive/mirror）
Created：2023-12-15
Last push：2024-12-21（⚠️ 近期不活躍）
授權：Apache-2.0 ✓
設計特點（基於知識）：
Plonk arithmetization + FRI polynomial commitment
遞歸友好（適合 ZK VM / ZK rollup）
極致 SIMD 優化（Goldilocks field）
被 Polygon、Scroll 等多個 ZK rollup 使用
註：真實專案可能是 Plonky3 org 下的 plonky3，GitHub URL 可能不同
2.4 lambdaclass/lambdaworks（混合 ZK）
Stars：739 / Forks：194
Created：2023-01-16（3 年歷史）
Last push：2026-08-14（活躍）
授權：Apache-2.0 ✓
LOC：~25,700 lines
設計特點：
同時支援 SNARK 和 STARK
模組化設計：可選 math / crypto / proving 組件
支援多 field（BLS12-381, BN254, Stark 252, Goldilocks, Mersenne-31）
多種 polynomial commitment（KZG, IPA, FRI）
多種 proving system（Groth16, Plonk, STARK）

// 可選 field
use lambdaworks_math::field::fields::{
    montgomery_backed_prime_fields::U384PrimeField,
    u64_prime_field::U64PrimeField,
};

// 可選 commitment scheme
use lambdaworks_crypto::commitments::{
    kzg::KZG,
    fri::Fri,
};

對 arctypon 的啟示：
模組化設計可供參考（field / commitment / proving 解耦）
多 field 支援讓同一套程式碼可用於不同 ZK 後端
阿根廷 LambdaClass 的 ZK 研發實力強（Cairo 貢獻者）
2.5 arkworks-rs 生態（SNARK 標準庫）
arkworks 是 Rust ZK 生態的事實標準，由多個獨立 crate 組成：
Crate
Stars
用途
ark-ff (algebra)
895
Finite fields + elliptic curves
ark-snark
917
SNARK trait 抽象
ark-poly-commit
444
Polynomial commitment schemes
ark-marlin
328
Marlin preprocessing zkSNARK
ark-ripp
46
Inner pairing products
ark-relations
-
R1CS relations
ark-groth16
-
Groth16 implementation
ark-ec
-
Elliptic curve arithmetic
設計哲學：
高度泛型化：Field, Group, Pairing traits
支援所有主流 curves：BLS12-381, BN254, BW6, Pasta
學術研究友好：直接對應 IACR papers
完整 Rust 類型系統（no unsafe）

use ark_bls12_381::{Bls12_381, Fr};
use ark_groth16::Groth16;
use ark_snark::SNARK;
use ark_relations::r1cs::{ConstraintSynthesizer, ConstraintSystem};

// 定義 circuit
struct MyCircuit { /* ... */ }
impl ConstraintSynthesizer<Fr> for MyCircuit { /* ... */ }

// 生成 proof（需 trusted setup）
let (pk, vk) = Groth16::<Bls12_381>::circuit_specific_setup(circuit, &mut rng)?;
let proof = Groth16::prove(&pk, circuit, &mut rng)?;

// 驗證（~1ms）
Groth16::verify(&vk, &public_inputs, &proof)?;

3. 紅線交叉檢查
紅線
ZK 生態
確定性
✅ ZK 本身就是確定性的終極表達（same circuit + same witness → same proof）
no_std
✅ winterfell / arkworks / stwo 皆支援 no_std
穷尽解构
✅ 完整 trait 實現（Field/Group 強制實作所有 methods）
擴展安全
✅ 密碼學保證（proof verification 是數學定理）
授權
✓ Apache-2.0 / MIT（全部相容）
4. 對 arctypon 的提煉
4.1 用例：Actor 行為的可驗證證明
Actor Behavior → AIR → STARK Proof → 可公開驗證
                  ↑
         state_hash 作為 public input

實作策略：
core 環：actor state transition 定義為 AIR 約束
host prod 環：用 winterfell/stwo 生成 STARK 證明
驗證層：任何人可驗證 actor 行為是否符合 manifest
4.2 用例：state_hash 的密碼學強化
// 現有：simple hash
let state_hash = blake3::hash(&canonical_bytes);

// 未來：ZK-based state hash
// state_hash = STARK_verify(proof, manifest) ? proof_hash : abort
// 證明「state transition 是合法的」成為 state_hash 的一部分

4.3 用例：actor archive 的可驗證性
actor_archive/<ns>/<name>.wasm
├── actor_module.wasm（WASM 代碼）
├── behavior.proof（STARK 證明：代碼符合 manifest）
└── manifest.json（狀態定義）

4.4 三環選型矩陣
環
ZK 應用
專案選擇
core
AIR 定義 + state_hash
winterfell traits（no_std）
host sim
STARK 證明生成
stwo（Circle STARK 最高效）
host prod
完整證明系統
arkworks（生態完整） / lambdaworks（模組化）
WASM guest
輕量驗證
winterfell verifier（~50KB WASM）
4.5 優先級排序
Tier 1（戰略研究）：
stwo（Circle STARK，最新範式，活躍維護）
arkworks（完整生態，學術標準）
Tier 2（候選依賴）：
3. winterfell（成熟穩定，no_std）
4. lambdaworks（模組化，多 field 支援）
Tier 3（觀望）：
5. plonky3（需確認真實 URL 與活躍度）
5. 與其他卡的協同
rule_card_determinism：ZK 是確定性的密碼學保證（same witness → same proof）
ostd_soundness：actor 行為可驗證 = TCB 的極致縮小（不需要信任 actor 代碼）
actor_archive_typed_path：behavior.proof 作為 archive 的一部分
capability_token：ZK 證明可作為 capability 的密碼學驗證（證明「我有權限」）
state_hash 強化：state_hash 從 hash 升級為 ZK proof
6. 候選 target_cards
zk_air_for_actor_transitions：定義 actor state transition 的 AIR 格式
stwo_stark_prover_integration：stwo 整合為 host sim 環的 prover
arkworks_snark_verifier：arkworks 作為 WASM guest 的輕量 verifier
zk_verified_actor_archive：actor archive 包含 STARK 證明的規範
state_hash_zk_upgrade：state_hash 從 hash 升級為 ZK proof 的技術路徑
7. 開放問題
STARK proof 大小（~100KB）是否可接受作為 actor archive 的一部分？
Circle STARK（stwo）的 Mersenne-31 field 是否可作為 state_hash 的基礎？
arkworks 的 trusted setup 是否違反 arctypon 的「零信任」原則（應選 STARK）？
plonky3 的真實 GitHub URL 與活躍度？（當前 25★ 可疑）
winterfell 的 AIR 編譯是否可以自動從 Rust actor 代碼生成（類似 Cairo）？
ZK prover 的確定性如何保證（same witness → same proof → same bytes）？
8. 參考
GitHub API（6 個專案，2026-11-22 核實）
關聯卡：rule_card_determinism／ostd_soundness／actor_archive_typed_path／
capability_token
原專案：Meta（winterfell）、StarkWare（stwo）、Succinct（plonky3）、
LambdaClass（lambdaworks）、arkworks-rs org（arkworks 生態）

