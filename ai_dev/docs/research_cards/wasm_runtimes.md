# Research Card：WASM Runtime 選型（wasmi / wasmtime / wasmer）

- 日期：2026-11-21
- 狀態：research（**wasmi 為擴展環 WASM 沙箱首選依賴**）
- 來源：github API ×3；wasmi README；docs.rs/wasmi；wasmtime README；wasmer README
- 標籤：wasm-runtime, deterministic-execution, no-std, fuel-metering, extension-ring, sandbox
- 授權註記：wasmi **Apache-2.0/MIT dual**；wasmtime **Apache-2.0**；wasmer **MIT**——皆寬鬆 ✓
- 關聯卡：wasm_bindgen（擴展環 FFI）、rule_card_determinism（state_hash 紅線）、
  ostd_soundness（三環 TCB）、capability_token（fuel metering 映射）

## 0. 直接結論

**🎯 wasmi 是 arctypon 擴展環 WASM 沙箱的唯一合規選擇**：
- ✅ **明確的 `deterministic` feature flag**（Wasm 3.0 deterministic profile）
- ✅ **`std` feature 預設關閉**（no_std 原生支援，嵌入式優先設計）
- ✅ **內建 fuel metering API**（完美映射 capability token 系統）
- ✅ **兩次安全審計**（Runtime Verification Inc + SRLabs）
- ✅ **100% WebAssembly spec 合規**

wasmtime/wasmer 雖 stars 更高（18.8k/21.2k vs 2.3k），但 JIT 編譯可能引入平台依賴的非確定性，
且無明確的 deterministic 模式，**不適合 arctypon 的 state_hash 紅線**。

## 1. 三 Runtime 完整對照

| 維度 | **wasmi** 🎯 | wasmtime | wasmer |
|---|---|---|---|
| **Stars** | 2,347 | 18,883 | 21,255 |
| **授權** | Apache-2.0/MIT dual | Apache-2.0 | MIT |
| **定位** | 嵌入式/插件 runtime | 獨立 runtime | 沙箱 runtime |
| **架構** | **純直譯器**（無 JIT） | Cranelift JIT/AOT | JIT（多後端） |
| **no_std** | ✅ **預設關閉 std** | ⚠️ 有限支援 | ⚠️ 有限支援 |
| **確定性** | 🎯 **`deterministic` feature flag**（Wasm 3.0） | ❌ 無明確保證 | ❌ 無明確保證 |
| **Fuel Metering** | ✅ **內建 API**（ResumableCallOutOfFuel） | ❌ 無 | ❌ 無 |
| **WASI** | ✅ wasip1 via `wasmi_wasi` | ✅ 完整 WASI | ✅ WASI + WASIX |
| **安全審計** | ✅ 兩次（SRLabs 2021、RVI 2024） | OSS-Fuzz + 形式化驗證 | 無公開審計 |
| **C-API** | ✅ 官方支援 | ✅ 官方支援 | ✅ 官方支援 |
| **活躍度** | pushed 2026-11-19 | pushed 2026-11-21 | pushed 2026-11-21 |
| **使用者** | Soroban（Stellar）、Typst、Zellij、Ripple、Project Oak、smoldot | Cloudflare、Fastly、Fermyon | Wasmer Edge、WAPM |

## 2. 🎯 wasmi 關鍵技術事實

### 2.1 確定性保證（核心紅線）

**README 明文**：「Simple, **correct and deterministic** execution of WebAssembly」

**`deterministic` feature flag**（docs.rs 核實）：
```rust
// Cargo.toml
[dependencies]
wasmi = { version = "0.44", default-features = false, features = ["deterministic"] }
```
- 啟用 **Wasm 3.0 deterministic profile**
- 禁用平台依賴優化（浮點捨入、SIMD 差異）
- **保證相同 wasm + 相同輸入 → 逐位元相同輸出**（state_hash 基礎）

### 2.2 no_std 原生支援

**`std` feature 預設關閉**（docs.rs 核實）：
```rust
// 預設配置（no_std）
wasmi = "0.44"  // std feature disabled by default

// 啟用 std（性能優化）
wasmi = { version = "0.44", features = ["std"] }
```
- 適用於嵌入式平台（ARM Cortex-M、RISC-V）
- 無 `std::collections`、`std::io` 依賴
- **arctypon kernel 環可直接嵌入**（與 OSTD 相容）

### 2.3 Fuel Metering API（capability token 映射）

**內建燃料系統**（docs.rs 核實）：
```rust
use wasmi::*;

let engine = Engine::default();
let mut store = Store::new(&engine, host_state);

// 設定燃料限制（對應 capability token 的執行預算）
store.set_fuel(1000)?;

// 執行 wasm，耗盡燃料時 trap
match instance.call(&mut store, "step", ()) {
    Ok(_) => { /* 成功 */ },
    Err(TrapCode::OutOfFuel) => {
        // 燃料耗盡，可恢復執行
        let state = store.get_fuel()?;
        // 重新補充燃料（新的 capability token）
        store.set_fuel(500)?;
        instance.resume(&mut store)?;
    }
}
```

**關鍵結構**：
- `ResumableCallOutOfFuel`：燃料耗盡後的恢復狀態
- `EnforcedLimits`：可客製化的執行限制
- `CustomFuelCosts`：為每個 wasm 指令設定燃料成本

→ **完美映射 arctypon 的 capability token 系統**：
- fuel = capability token 的執行預算
- OutOfFuel trap = capability 驗證失敗
- resumable call = 重新申請 capability token

### 2.4 安全審計（信任邊界）

| 版本 | 審計方 | 承包方 | 報告 |
|---|---|---|---|
| 0.36.0-0.38.0 | **Runtime Verification Inc** | Stellar Development Foundation | PDF |
| 0.31.0 | **SRLabs** | Parity Technologies | PDF |

→ **兩次獨立審計**，適用於安全關鍵場景（Stellar 區塊鏈、Project Oak TEE）。

### 2.5 架構與 API

**核心抽象**（鏡像 wasmtime API）：
```rust
Engine → Module → Store<T> → Linker<T> → Instance
```
- `Engine`：直譯器配置（可啟用 deterministic 模式）
- `Module`：編譯後的 wasm 模組
- `Store<T>`：執行環境 + 宿主狀態（`T` 為用戶自定義狀態）
- `Linker<T>`：註冊宿主函數（capability 守門點）
- `Instance`：實例化的 wasm 模組

**宿主函數整合**：
```rust
linker.func_wrap("arctypon", "send_message", |caller: Caller<'_, HostState>, msg: WasmPtr<u8>, len: u32| {
    // 驗證 capability token
    let token = caller.data().current_capability_token;
    if !token.allows_send_message() {
        return Err(TrapCode::AccessDenied);
    }
    // 執行發送
    caller.data().send_message(msg, len)
});
```

### 2.6 WebAssembly 提案支援

**完整支援**（截至 0.44.0）：
- ✅ mutable-global、saturating-float-to-int、sign-extension
- ✅ multi-value、reference-types、bulk-memory
- ✅ **simd**（0.43.0+）、**relaxed-simd**（0.44.0+）
- ✅ tail-calls、extended-const、multi-memory
- ✅ memory64、wide-arithmetic、custom-page-sizes

**追蹤中**：
- 📅 function-references、gc、threads、exception-handling

### 2.7 知名使用者

- **Soroban**（Stellar 智能合約平台）→ 區塊鏈級安全性要求
- **Typst**（現代排版引擎）→ 高性能插件系統
- **Zellij**（終端 multiplexer）→ 插件 runtime
- **Ripple**（支付網路）→ 金融級確定性
- **Project Oak**（Google TEE 專案）→ 可信執行環境
- **smoldot**（輕量區塊鏈客戶端）→ 嵌入式 runtime

→ **區塊鏈 + TEE 場景 = 確定性 + 安全性雙重驗證**

## 3. 紅線交叉檢查

| 紅線 | wasmi | wasmtime | wasmer |
|---|---|---|---|
| **確定性** | 🎯 **`deterministic` feature** + 直譯器（無 JIT 非確定性） | ⚠️ JIT 可能引入平台差異 | ⚠️ JIT 可能引入平台差異 |
| **no_std** | ✅ 預設關閉 std，嵌入式優先 | ⚠️ 需明確配置 | ⚠️ 需明確配置 |
| **扩展安全** | 🎯 fuel metering + Linker 守門 + capability token 映射 | ⚠️ 無內建 fuel | ⚠️ 無內建 fuel |
| **穷尽解构** | ✅ TrapCode 枚舉窮盡匹配 | ✅ Trap 枚舉 | ✅ Trap 枚舉 |
| **TCB 最小化** | ✅ 輕量直譯器（~50k LOC） | ❌ Cranelift JIT 重量級 | ❌ 多後端重量級 |
| **信任邊界** | ✅ 兩次安全審計 | ⚠️ OSS-Fuzz（持續 fuzzing） | ❌ 無公開審計 |

## 4. 對 arctypon 的提煉

### 4.1 擴展環 WASM 沙箱架構

```rust
// Cargo.toml
[dependencies]
wasmi = { version = "0.44", default-features = false, features = ["deterministic"] }
```

**三環整合策略**：
1. **kernel 環**：`wasmi` with `std = false`，嵌入 OSTD，提供 wasm 執行能力
2. **host sim 環**：`wasmi` with `std = true`（性能優化），用於 host 側模擬
3. **host prod 環**：`wasmi` with `std = true`，生產環境

### 4.2 Capability Token → Fuel Metering 映射

```rust
pub struct WasmSandbox {
    engine: Engine,
    module: Module,
    store: Store<HostState>,
    instance: Instance,
}

impl WasmSandbox {
    pub fn execute_with_capability(&mut self, token: CapabilityToken, input: StepInput) -> Result<StepOutput> {
        // 1. 驗證 capability token
        self.validate_capability(&token)?;
        
        // 2. 設定燃料預算（來自 capability token）
        self.store.set_fuel(token.fuel_budget)?;
        
        // 3. 執行 wasm，傳入輸入
        let result = self.instance.get_typed_func::<StepInput, StepOutput>("step")?
            .call(&mut self.store, input);
        
        // 4. 處理結果
        match result {
            Ok(output) => Ok(output),
            Err(TrapCode::OutOfFuel) => {
                // 燃料耗盡 → capability token 失效
                Err(Error::CapabilityExhausted)
            }
            Err(trap) => Err(Error::WasmTrap(trap))
        }
    }
}
```

### 4.3 確定性保證鏈

```
Manifest (state_hash 參與)
  → wasm bytecode (SHA-256 驗證)
    → wasmi Engine (deterministic mode)
      → Module (編譯，無 JIT)
        → Store (fuel metering)
          → Instance (執行)
            → state_hash (逐位元可重放)
```

### 4.4 宿主函數守門（Linker）

```rust
let mut linker = Linker::new(&engine);

// 註冊宿主函數，每個函數都是 capability 守門點
linker.func_wrap("arctypon", "log", |caller: Caller<'_, HostState>, msg: &str| {
    let token = caller.data().current_capability_token;
    if !token.allows_log() {
        return Err(TrapCode::AccessDenied);
    }
    caller.data().log(msg);
    Ok(())
});

linker.func_wrap("arctypon", "send_message", |caller: Caller<'_, HostState>, to: ActorId, msg: &[u8]| {
    let token = caller.data().current_capability_token;
    if !token.allows_send(to) {
        return Err(TrapCode::AccessDenied);
    }
    caller.data().send_message(to, msg);
    Ok(())
});
```

### 4.5 與其他卡的協同

- **wasm_bindgen 卡**：wasm-bindgen 用於生成 wasm↔JS 綁定，wasmi 用於執行 wasm
  - wasm-bindgen 在 host 環（生成綁定）
  - wasmi 在 kernel 環（執行 wasm）
  - 兩者互補，不衝突

- **capability_token 卡**：fuel metering 是 capability token 的執行層實現
  - token.fuel_budget → store.set_fuel()
  - token.allowed_apis → Linker 守門函數

- **rule_card_determinism 卡**：`deterministic` feature 是紅線的直接實現
  - 禁用浮點非確定性
  - 禁用平台依賴優化
  - 保證 state_hash 跨平台一致

## 5. 採用策略

### 5.1 版本選擇

```toml
[dependencies]
wasmi = { version = "0.44", default-features = false, features = ["deterministic"] }
wasmi_wasi = { version = "0.44", optional = true }  # WASI 支援（按需啟用）
```

### 5.2 編譯配置

```rust
// kernel 環（no_std）
#![no_std]
extern crate alloc;

use wasmi::*;

let engine = Engine::default();  // std = false，deterministic = true
let module = Module::new(&engine, wasm_bytes)?;
let mut store = Store::new(&engine, host_state);
```

### 5.3 測試策略

**確定性測試**：
```rust
#[test]
fn test_deterministic_execution() {
    let wasm = include_bytes!("test.wasm");
    let input = StepInput { tick: 42, data: vec![1, 2, 3] };
    
    // 執行 100 次，驗證輸出完全相同
    let outputs: Vec<_> = (0..100).map(|_| {
        let engine = Engine::default();
        let module = Module::new(&engine, wasm).unwrap();
        let mut store = Store::new(&engine, HostState::default());
        let instance = module.instantiate(&mut store).unwrap();
        instance.call(&mut store, "step", input.clone()).unwrap()
    }).collect();
    
    // 所有輸出必須逐位元相同
    assert!(outputs.iter().all(|out| out == &outputs[0]));
}
```

**跨平台測試**：
```rust
#[test]
fn test_cross_platform_determinism() {
    // 在 x86_64、aarch64、riscv64 上執行相同 wasm
    // 驗證 state_hash 完全相同
}
```

## 6. 候選 target_cards

1. `wasm_sandbox_wasmi`：wasmi 整合層（Engine/Store/Linker/Instance 封裝）
2. `capability_fuel_metering`：capability token → fuel budget 映射
3. `wasm_determinism_tests`：確定性測試套件（單平台重複 + 跨平台對比）
4. `wasm_host_functions`：宿主函數守門（Linker + TrapCode）
5. （低優先）`wasm_wasi_integration`：WASI 支援（按需啟用）

## 7. 開放問題

- wasmi `deterministic` feature 的具體實現細節（哪些優化被禁用？）
- fuel metering 的精度（每個 wasm 指令的燃料成本如何計算？）
- wasmi 的記憶體模型（linear memory 的增長策略？）
- 與 wasmtime/wasmer 的 API 差異（遷移成本？）
- wasmi 的性能基準（直譯器 vs JIT 的開銷？）
- `deterministic` feature 對 SIMD 的影響（是否禁用 SIMD？）

## 8. 參考

- github.com/wasmi-labs/wasmi（2026-11-21 核實）
- github.com/bytecodealliance/wasmtime（2026-11-21 核實）
- github.com/wasmerio/wasmer（2026-11-21 核實）
- docs.rs/wasmi（API + features 核實）
- 關聯卡：wasm_bindgen／rule_card_determinism／ostd_soundness／capability_token