# Research Card：ZK VM 雙雄（Miden VM vs RISC Zero）

- 日期：2026-11-22
- 狀態：research（**ZK VM 戰略級研究**；與 `zk_ecosystem.md` 形成「ZK proof system vs ZK VM」對位）
- 來源：GitHub API（2 專案）+ crates.io API（miden-vm, risc0-zkvm）+ README
- 標籤：zk-vm, stark, risc-v, stack-machine, zero-knowledge, miden, risc-zero
- 授權註記：miden-vm ✓（MIT OR Apache-2.0）；risc0 ✓（Apache-2.0）
- 關聯卡：zk_ecosystem（ZK proof systems 姊妹卡）、rule_card_determinism、
  actor_archive_typed_path、ostd_soundness

## 0. 直接結論

**🎯 ZK VM 是 arctypon 的「終極戰略路線」——actor 代碼可直接編譯到 zkVM，生成可驗證的執行證明**

| VM | Stars | Downloads | ISA | ZK Backend | 維護者 | 活躍度 |
|---|---|---|---|---|---|---|
| **Miden VM** | 781 | 33k | **Stack-based** | STARK (lifted, Plonky3) | Polygon Miden | ✅ 2026-11-18 |
| **RISC Zero** | **2213** | 大量 | **RISC-V RV32IM** | STARK + Groth16（3 層遞歸） | RISC Zero Inc | ✅ 2026-11-20 |

**採用政策**：
- ✅ **核心候選**：actor 代碼可編譯到 zkVM，生成 state transition 的 STARK 證明
- ✅ **Miden VM 優先**：stack-based + no_std + WASM target，與 arctypon no_std 路線契合
- ⚠️ **RISC Zero 備選**：RISC-V 通用性強，可用現有 Rust/C 編譯，但依賴 std + 更重型

## 1. Miden VM 詳情（Polygon Miden）

### 1.1 關鍵技術事實
- **版本**：0.36.5（stable）/ 1.0.0-rc.1（next）；**87 個歷史版本**
- **下載量**：33,272（crates.io，相對小但活躍）
- **Stars**：781 / Forks：367
- **MSRV**：**1.96.1**（極新，需最新 stable Rust）
- **授權**：MIT OR Apache-2.0 ✓
- **Created**：2023-02-28（crates.io）/ 2021-09-10（GitHub）
- **Last push**：**2026-11-20**（極活躍）
- **Repo size**：191MB（大型 Rust workspace）
- **語言**：Rust（100%）
- **維護者**：0xMiden org（Polygon Miden 團隊）
- **Categories**：cryptography, emulators, **no-std** ✓

### 1.2 核心架構
Miden VM Stack
├── miden-core # ISA 定義 + 共享類型
├── miden-assembly # Miden Assembly parser
├── miden-processor # 執行 + trace 生成
├── miden-air # AIR 約束定義
├── miden-prover # STARK 證明生成
├── miden-verifier # STARK 驗證
├── miden-core-lib # 標準庫（Miden Assembly）
├── lifted-stark # Lifted STARK 協議
├── lifted-air # AIR traits
├── stark-transcript # Transcript channels
└── precompiles # Keccak, secp256k1, 256-bit int


### 1.3 程式設計模型

**Stack-based ISA**（ZK 友好，對比 RISC-V 的 register-based）：

```miden-assembly
# Fibonacci 範例
proc.fibonacci
    # [n, a, b] -> [fib(n)]
    dup.0 eq.0
    if.true
        drop drop push.0
    else
        dup.0 eq.1
        if.true
            drop push.1
        else
            push.1 movdn.2
            repeat.20
                dup.1 dup.1 add
                movdn.2 drop
            end
        end
    end
end

關鍵特性：
Procedures with isolated memory（call stack + local memory）
Kernel procedures（受控存取 root context）
Native 32-bit integer ops + Poseidon2 hashing
Merkle path verification（內建）
External library support（core-lib）
Advice provider（host 提供 private inputs）
Precompiles：Keccak-256, 256-bit int, secp256k1 ECDSA
Recursive verification：VM 內驗證其他 VM proofs
1.4 Performance Benchmarks（from README）
Single-core（Apple M4 Max, 96-bit security）：
Cycles
Exec time
Proving time
RAM
Proof size
2^14
0.3 ms
885 ms
200 MB
80 KB
2^16
0.7 ms
3.6 sec
750 MB
100 KB
2^18
1.2 ms
14.7 sec
2.9 GB
116 KB
2^20
6 ms
59 sec
11 GB
136 KB
Multi-core（2^20 cycles）：
Machine
Threads
Proving time
Frequency
Apple M4 Max
16
5.9 sec
170 KHz
AMD EPYC 9R45
64
3.7 sec
270 KHz
關鍵洞察：
Proof size 隨 cycles 增長極慢（2^14 → 2^20：80KB → 136KB）
Proving time 約每 doubling cycles 翻倍（線性於 trace size）
Execution time 佔比 < 0.01%（證明生成主導）

1.5 no_std + WASM 支援
[dependencies]
miden-vm = { version = "0.36", default-features = false, features = ["std"] }

支援的 no_std targets：
wasm32-unknown-unknown
wasm32-wasip1
SIMD128 優化（WASM target）：
RUSTFLAGS="-C target-feature=+simd128" cargo build --target wasm32-unknown-unknown

Concurrent proving（Rayon）：
// 啟用 concurrent feature
let prover = Prover::new();
let proof = prover.prove(trace, ProverOptions { concurrent: true })?;

1.6 紅線交叉檢查
紅線
Miden VM
確定性
✅ 完全確定：same program + same inputs → same proof（數學保證）
no_std
✅ 完全支援：wasm32 targets
穷尽解构
✅ Rust 代碼遵循；VM ISA 本身為強型別
擴展安全
✅ Precompiles 註冊機制；advice provider 需驗證
授權
✓ MIT OR Apache-2.0
MSRV
⚠️ 1.96.1（極新，需關注穩定性）
2. RISC Zero 詳情（RISC-V zkVM）
2.1 關鍵技術事實
Stars：2213 / Forks：744（ZK VM 領域最高）
下載量：大量（stable versions yanked，rc versions 活躍）
Created：2022-02-19
Last push：2026-11-12（活躍）
Repo size：223MB
語言：C++ 為主（但 Rust bindings 完整）
授權：Apache-2.0 ✓
維護者：RISC Zero Inc（商業公司）

2.2 核心架構
RISC Zero Stack
├── risc0-zkvm           # 主 library（host API）
├── risc0-zkvm-platform  # Guest platform support
├── risc0-circuit-rv32im # RV32IM circuit（ZK 證明核心）
├── risc0-circuit-recursion # 遞歸證明 circuit
├── risc0-zkp            # 底層 ZK primitives
├── risc0-groth16        # Groth16 backend
├── risc0-binfmt         # ELF binary format
├── risc0-build          # Build system
├── bonsai-sdk           # Bonsai proving service client
└── cargo-risczero       # CLI tool

2.3 Protocol Overview（from README）
RISC Zero 三層證明系統
│
├── Layer 1: zkVM（STARK）
│   ├── Guest: RISC-V RV32IM CPU 模擬
│   ├── Host: 提供 inputs / hints
│   ├── Journal: append-only 輸出日誌
│   └── Receipt: journal + seal（opaque crypto blob）
│
├── Layer 2: 遞歸聚合（STARK）
│   └── 多個 Layer 1 proofs → 單一聚合 proof
│
└── Layer 3: Groth16 wrap
    └── 單一 succinct proof（~200 bytes）

關鍵術語：
Method：RISC-V ELF file（待證明代碼）
Image ID：ELF 的 cryptographic hash（驗證時需要）
Guest：VM 內邏輯 RISC-V CPU
Host：VM 外證明生成器
Journal：公開輸出（append-only）
Receipt：proof = journal + seal

2.4 Guest/Host 模型
// Host side (risc0-zkvm)
use risc0_zkvm::{default_prover, ExecutorEnv};

let env = ExecutorEnv::builder()
    .write(&input_data)?
    .build()?;

let prover = default_prover();
let receipt = prover.prove(env, ELF_BINARY)?;

// 驗證
receipt.verify(IMAGE_ID)?;

// 讀取 journal
let output: Vec<u8> = receipt.journal.decode()?;

// Guest side (risc0-zkvm guest target)
#![no_main]
use risc0_zkvm::guest::env;

risc0_zkvm_guest::entry!(main);

pub fn main() {
    let input: Vec<u8> = env::read();
    // 執行計算
    let result = process(input);
    // 寫入 journal（公開輸出）
    env::commit(&result);
}

2.5 語言支援
Rust：cargo risczero new 建立專案（首選）
C/C++：透過 LLVM 編譯到 RV32IM
任何有 RISC-V toolchain 的語言
2.6 Security Model
三層遞歸證明：zkVM (STARK) → 聚合 (STARK) → Groth16
98-bit conjectured security（default parameters）
Perfect zero-knowledgeness
STARK 論文：Scalable, Transparent Arguments of RISC-V Integrity

2.7 紅線交叉檢查
紅線
RISC Zero
確定性
✅ 完全確定：same ELF + same inputs → same receipt
no_std
⚠️ 部分：Guest 是 no_std（#![no_main]），Host 需 std
穷尽解构
✅ Rust 端遵循；RV32IM ISA 本身確定
擴展安全
✅ Image ID 驗證；Journal append-only
授權
✓ Apache-2.0
Trusted Setup
⚠️ Groth16 layer 需 trusted setup（但可選不用）
TCB 大小
❌ 較大（C++ core + 多層證明系統）
3. Miden vs RISC Zero：戰略比較
3.1 設計哲學對比
維度
Miden VM
RISC Zero
ISA 哲學
Custom stack-based（ZK-native）
RISC-V RV32IM（通用 CPU）
語言生態
Miden Assembly（專屬）
Rust/C/C++（現有語言）
ZK 友好度
✅ 極高（stack machine 易 arithmetize）
⚠️ 中（需模擬 register file）
通用性
⚠️ 中（需學新語言）
✅ 高（現有語言直接編譯）
Proof size
~80-136 KB
~200 bytes（經 Groth16 wrap）
Proving speed
快（270 KHz on EPYC）
中（遞歸聚合開銷）
no_std 支援
✅ 完整（WASM target）
⚠️ 部分（guest 可 no_std）
Trusted setup
❌ 不需要（pure STARK）
⚠️ 可選（Groth16 layer）
維護方
Polygon（web3 巨頭）
RISC Zero Inc（VC-backed）
Stars
781
2213
TCB
✅ 小（pure Rust）
❌ 大（C++ core + 多層）

3.2 對 arctypon 的契合度
Actor 行為可驗證路線圖
│
├── 短期：winterfell / stwo（STARK proof for AIR）
│   └── 見 zk_ecosystem.md 卡
│
├── 中期：Miden VM
│   ├── actor Rust 代碼 → Miden Assembly 編譯器（需開發）
│   ├── VM 內執行 + 生成 STARK 證明
│   └── 驗證者只需 ~1ms 驗證
│
└── 長期：RISC Zero 或自研 zkVM
    ├── actor Rust 代碼 → RV32IM ELF（直接編譯）
    ├── zkVM 執行 + 三層遞歸證明
    └── 最終 Groth16 proof ~200 bytes

3.3 用例：ZK-Verified Actor Execution
arctypon ZK 戰略
│
├── 1. Actor 代碼編譯
│   ├── Rust → Miden Assembly（需自研編譯器）
│   └── Rust → RV32IM ELF（現有 rustc target）
│
├── 2. State Transition Proving
│   ├── Input: (old_state, messages, capability_token)
│   ├── VM 執行 actor code
│   ├── Output: (new_state, responses, STARK proof)
│   └── Journal commits to state_hash
│
├── 3. Verification Layer
│   ├── 驗證者只需 ~1ms + ~100KB proof
│   ├── 無需重新執行 actor
│   └── 可公開審計（transparent）
│
└── 4. Recursive Aggregation
    ├── 多個 actor transitions → 聚合 proof
    ├── 整個 epoch 的 state evolution → 單一 proof
    └── 最終 proof 可上鏈（Ethereum L1）

3.4 三環選型矩陣
環
Miden VM
RISC Zero
理由
core
⚠️ 研究
❌
需先開發 Rust→Miden 編譯器
host sim
✅
✅
兩者皆可，Miden 更輕量
host prod
✅
✅
RISC Zero 更成熟（商業支援）
WASM guest
✅
⚠️
Miden 原生支援 wasm32
4. 與其他卡的協同
zk_ecosystem：本卡是 zk_ecosystem.md 的自然延伸（ZK proof system → ZK VM）
rule_card_determinism：ZK VM 是確定性的終極表達（same witness → same proof）
actor_archive_typed_path：actor archive 可包含 zkVM receipt（.proof 檔案）
capability_token：capability_token 可作為 VM private input（host 提供，guest 驗證）
state_hash：state_hash 升級為「state transition 的 zkVM receipt hash」
5. 候選 target_cards
miden_vm_actor_compiler：Rust → Miden Assembly 編譯器設計（中期戰略）
risc0_actor_execution：RISC Zero zkVM 內執行 actor 的 POC
zkvm_state_transition_protocol：統一 state transition 的 zkVM 協議規範
miden_vs_risc0_benchmark：兩者效能對比（actor workload 為基準）
zkvm_recursive_aggregation：多 actor transitions 聚合為單一 proof
6. 開放問題
Miden VM 的 1.0 何時正式發布（目前 rc.1）？
Rust → Miden Assembly 編譯器是否已有研究（如 Aiken、Cairo 經驗）？
RISC Zero 的 Groth16 trusted setup 是否可被去除（純 STARK 路線）？
Miden VM 的 stack-based ISA 是否對 actor 模型特別友好（vs RISC-V）？
兩者是否可混合使用（Miden 作 inner VM，RISC Zero 作 outer aggregation）？
zkVM proof 大小（~100KB）是否可接受作為 state_hash 的一部分？
7. 參考
GitHub API（miden-vm, risc0，2026-11-22 核實）
crates.io API（miden-vm 0.36.5, risc0-zkvm，2026-11-22 核實）
README（miden-vm：詳細 benchmarks + architecture；risc0：protocol overview）
關聯卡：zk_ecosystem／rule_card_determinism／actor_archive_typed_path
原專案：Polygon Miden（0xMiden org）；RISC Zero Inc（commercial）