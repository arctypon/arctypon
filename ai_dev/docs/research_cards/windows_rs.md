# Research Card：windows-rs（Microsoft 官方 Windows API Rust Bindings）

- 日期：2026-11-22
- 狀態：research（**參考用**；arctypon core 走 POSIX/Linux 路線，Windows 僅為 host prod 邊緣支援）
- 來源：github.com/microsoft/windows-rs（API）；crates.io windows / windows-sys / windows-core
- 標籤：windows-api, win32, com, winrt, ffi, msrv-1.95, microsoft-official
- 授權註記：GitHub Apache-2.0；crates.io **MIT OR Apache-2.0** ✓
- 關聯卡：rustix（POSIX 姊妹卡）、ostd_soundness（三環隔離）、utility_crates_bundle

## 0. 直接結論

**🎯 windows-rs = 微軟官方 Windows API 綁定，與 rustix 形成「POSIX vs Windows」對位**

| Crate | 下載量 | 定位 | 用途 |
|---|---|---|---|
| **windows-core** | **563M** | Core types（COM / HRESULT / BSTR / IUnknown） | 基礎型別 |
| **windows-sys** | 527M | Raw FFI（extern "system" 直譯 winmd） | 底層 syscall |
| **windows** | 345M | Safe idiomatic wrappers（features-gated） | 高階 API |

**採用政策**：
- ❌ **core 環禁用**：Windows-only，違反跨平台紅線
- ⚠️ **host prod 環**：僅 Windows 部署目標時使用（features-gated）
- ❌ **host sim / WASM guest**：禁用（Windows-only）
- ✅ **替代方案**：跨平台需求 → rustix（POSIX）+ libc（fallback）

## 1. 關鍵技術事實

### 1.1 基礎資訊
- **Stars**：**12,942**（microsoft org，698 forks）
- **Created**：2019-09-12（7 年歷史）
- **Pushed**：2026-11-21（活躍）
- **維護者**：Kenny Kerr（kennykerr，微軟 Rust for Windows 負責人）
- **授權**：Apache-2.0（GitHub）；MIT OR Apache-2.0（crates.io）✓
- **Repo size**：1.48GB（極大，因生成大量 Windows API bindings）
- **Languages**：Rust

### 1.2 Crates.io 下載量（Rust 生態頂級）

| Crate | 總下載 | 近期下載 | 最新版 | MSRV |
|---|---|---|---|---|
| **windows-core** | **563,624,490** | 175M | 0.100.0 | 1.95 |
| **windows-sys** | 527,575,848 | - | 0.52+ | 1.70+ |
| **windows** | 345,340,234 | - | 0.59.0 | 1.74 |

**洞察**：三者合計**超過 14 億次下載**，證明 windows-rs 是 Rust 生態事實上的 Windows API 標準。

### 1.3 架構設計
windows-rs 生態（3 層）
├── windows-core（基礎型別）
│ ├── COM / IUnknown / IInspectable
│ ├── HRESULT / BSTR / HSTRING
│ ├── GUID / PCWSTR
│ └── no_std 支援（std feature 可選）
│
├── windows-sys（raw FFI，零抽象）
│ ├── extern "system" bindings
│ ├── 直接對應 winmd metadata
│ ├── 無 safe wrappers
│ └── 極小 runtime 開銷
│
└── windows（safe idiomatic API）
├── Features-gated 按需編譯
├── Builder pattern / Result<T> / Option<T>
├── 強型別 wrapper
└── 自動 ref-counting（COM）


### 1.4 Features 系統（按需編譯）

`windows` crate 有**超過 3000 個 features**，每個對應一個 Windows API namespace：

```toml
[dependencies]
windows = { version = "0.59", features = [
    "Win32_Foundation",
    "Win32_System_Threading",
    "Win32_Security_Cryptography",
    "Win32_Networking_WinSock",
    "Win32_Graphics_Direct3D12",
    "Win32_UI_WindowsAndMessaging",
] }

關鍵設計：
Minimize compile time：只編譯需要的 API
Minimize binary size：未使用的 API 不進 final binary
No runtime reflection：全部靜態綁定
1.5 與 winapi / raw 的對比
Crate
維護狀態
類型
使用偏好
windows-rs（本卡）
✅ 活躍（Microsoft）
winmd 生成
首選（官方）
windows-sys
✅ 活躍（Microsoft）
Raw FFI
效能敏感場景
winapi
⚠️ 低維護
Raw FFI
舊專案
raw-window-handle
✅ 活躍
Window handle traits
GUI 中介層
2. 紅線交叉檢查
紅線
windows-rs
確定性
⚠️ 部分違反：Windows API 行為由 Microsoft 定義，部分 API 非確定（如 GetTickCount / thread scheduler）；safe wrappers 本身確定
no_std
✅ windows-core 支援 no_std；windows / windows-sys 依賴 std
穷尽解构
✅ winmd metadata 生成 exhaustive bindings
擴展安全
✅ proc macro / code-gen，無動態載入
授權
✓ MIT OR Apache-2.0（crates.io）
跨平台
❌ Windows-only（僅 *-pc-windows-msvc / *-pc-windows-gnu targets）

3. 對 arctypon 的提煉
3.1 與 rustix 的對位關係
arctypon 作業系統抽象策略
├── core 環：純 Rust + no_std
│   ├── POSIX-like 抽象自訂（不依賴 libc / rustix）
│   └── 零外部依賴
│
├── host 環（Linux/macOS）：rustix
│   └── 見 rustix_ostd_integration 卡
│
└── host 環（Windows）：windows-rs 或 windows-sys
    ├── windows-sys：效能敏感（actor scheduler, I/O）
    └── windows：功能複雜（Registry, COM, Cryptography）

3.2 用例：Windows host prod 部署
// arctypon-host-windows/src/registry.rs
#[cfg(windows)]
use windows::{
    core::HSTRING,
    Win32::System::Registry::{
        RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
    },
};

#[cfg(windows)]
pub fn read_registry_value(path: &str, value: &str) -> Result<Vec<u8>> {
    let hkey: HKEY = unsafe {
        let mut key = HKEY::default();
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(path),
            0,
            KEY_READ,
            &mut key,
        )?;
        key
    };
    // ... query value
    Ok(buffer)
}

3.3 用例：Windows Named Pipe（host prod IPC）1111
#[cfg(windows)]
use windows::Win32::System::Pipes::{
    CreateNamedPipeW, ConnectNamedPipe, PIPE_ACCESS_DUPLEX,
    PIPE_TYPE_BYTE, PIPE_READMODE_BYTE,
};

// arctypon host prod 的 actor IPC 管道

3.4 三環選型矩陣
環
windows-rs
理由
core（kernel）
❌ 禁用
Windows-only，違反跨平台 + no_std 紅線
host sim
❌ 禁用
模擬器優先跑 Linux
host prod（Linux）
❌ 禁用
用 rustix
host prod（Windows）
✅ 可用
features-gated，按需編譯
WASM guest
❌ 禁用
Windows-only
4. 與其他卡的協同
rustix：POSIX vs Windows 對位（rustix::fs::open vs windows::Win32::Storage::FileSystem::CreateFileW）
ostd_soundness：Windows TCB 大於 POSIX TCB（Microsoft 非確定性 API 更多）
utility_crates_bundle：blocking crate（smol-rs）內部用 windows-rs 作 Windows backend
rule_card_determinism：Windows API 部分非確定（GetTickCount64、QueryPerformanceCounter、thread scheduler），需隔離在 host prod 環
5. 候選 target_cards
windows_host_prod_integration：Windows host prod 環的 windows-rs 整合層
windows_vs_rustix_port：POSIX/Windows 雙目標移植指南
windows_named_pipe_ipc：Windows Named Pipe 作為 host prod IPC 層
6. 開放問題
windows-sys 與 windows 在 Windows host prod 環的選擇準則（效能 vs 易用性）？
windows-rs 的 Win32_Security_Cryptography 是否可替代 RustCrypto 作為 host prod 的密碼後端？
windows-rs 在 *-pc-windows-gnu（MinGW）的支援完整度？
是否需要自訂 winmd 生成 arctypon 專用的 Windows API 子集（減少編譯時間）？
7. 參考
github.com/microsoft/windows-rs（GitHub API，2026-11-22 核實）
crates.io windows / windows-sys / windows-core（API，2026-11-22 核實）
關聯卡：rustix（POSIX 姊妹卡）／ostd_soundness／utility_crates_bundle
原專案：Microsoft + Kenny Kerr（windows-rs 負責人）