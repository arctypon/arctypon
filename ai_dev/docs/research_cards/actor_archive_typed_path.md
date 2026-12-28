# Research Card：Actor 歸檔（Minecraft）與型別化路徑（typed-path）

- 日期：2026-11-21
- 狀態：research（**typed-path 為依賴候選**；Minecraft 存檔為設計參考）
- 來源：zh.minecraft.wiki（Java版存檔格式，2026-11-21 核實）；
  github.com/chipsenkbeil/typed-path（API + README + crates.io 0.13.0）
- 標籤：actor-archive, typed-path, deterministic-path, region-snapshot, namespace, path-traversal
- 授權註記：typed-path **MIT OR Apache-2.0** dual ✓
- 關聯卡：rule_card_determinism（跨環 state_hash 一致）、rule_card_extension_safety（capability 安全）、
  ostd_soundness（三環 TCB）、sansio_webrtc_rs（caller-owns-IO）、envfs（內容定址路徑）

## 0. 直接結論
| 項目 | 定位 | 建議 |
|---|---|---|
| **typed-path** | 跨平台確定性路徑庫 | ✅ **依賴候選**（加入 arctypon-abi / Manifest 序列化） |
| **Minecraft 存檔** | actor 歸檔工業範本 | 🎯 設計參考（命名空間 + 區域快照 + DataVersion + session lock） |

## 1. 🎯 typed-path（chipsenkbeil/typed-path，0.13.0）

### 1.1 關鍵技術事實
- **下載量**：81M 總 / 53M 近期（crates.io 2026-10-20）→ **高度採用**（雖僅 69★，但為許多大專案的間接依賴）
- **MSRV**：**1.65.0**（極寬容，≤ stable 1.100 ✓ / nightly ✓）
- **授權**：MIT OR Apache-2.0 dual ✓
- **版本**：0.13.0（2026-10-20）；26 個歷史版本
- **features**：`std`（default）/ `serde` / `nightly-wasip2`
- **no_std**：✅ `default-features = false`（需 alloc）→ kernel 環相容

### 1.2 解決的核心問題
**`std::path::Path` 的平台依賴陷阱**（README 明文）：
```rust
use std::path::Path;
let path = Path::new(r"C:\path\to\file.txt");
for component in path.components() {
    println!("* {:?}", component);
}
// Windows 上：Prefix("C:") + RootDir + Normal("path") + Normal("to") + Normal("file.txt")
// Unix 上：Normal("C:pathtofile.txt")  ← 單一 Normal！完全錯誤！
```

**typed-path 解法**：encoding-generic 型別
```rust
use typed_path::WindowsPath;
let path = WindowsPath::new(r"C:\path\to\file.txt");
// 在所有平台上都產生相同的解析結果 ✓
```

### 1.3 API 表面
| 型別 | 用途 |
|---|---|
| `Path<T>` / `PathBuf<T>` | byte 路徑（`[u8]` / `Vec<u8>`）+ encoding generic |
| `Utf8Path<T>` / `Utf8PathBuf<T>` | UTF-8 強制路徑（`str` / `String`）+ encoding generic |
| `UnixPath` / `WindowsPath` / `NativePath` | 編碼型別別名（compile-time 確定） |
| `Utf8UnixPath` / `Utf8WindowsPath` / `Utf8NativePath` | UTF-8 編碼型別別名 |
| `TypedPath` / `TypedPathBuf` | **runtime 編碼分派 enum**（Unix \| Windows） |
| `Utf8TypedPath` / `Utf8TypedPathBuf` | UTF-8 runtime 編碼分派 |

### 1.4 安全與確定性特性
- **`push_checked` / `join_checked`**：防路徑遍歷攻擊（`..` 超出根目錄 → `Err(PathTraversalAttack)`）
- **`normalize()`**：解析 `.` / `..` **無需檔案系統存取** → 無 std::time / 無 I/O，確定性 ✓
- **`absolutize()`**：絕對化（需 std，相對路徑加 CWD 後 normalize）
- **`with_encoding()`**：編碼轉換（Unix ↔ Windows，drop prefix / 驗證字元）
- **`with_*_encoding_checked()`**：編碼轉換 + 字元驗證（Windows 非法字元 → `Err(InvalidFilename)`）
- **serde feature**：路徑序列化為字串（非 UTF-8 byte path 返回錯誤）

### 1.5 紅線交叉檢查
| 紅線 | typed-path |
|---|---|
| 確定性 | ✅ encoding-generic → 跨平台一致；normalize 無 I/O |
| no_std | ✅ default-features = false（alloc） |
| 穷尽解构 | ✅ TypedPath enum 強制 exhaustive match |
| 擴展安全 | ✅ push_checked / join_checked 防 path traversal |
| 授權 | ✓ MIT OR Apache-2.0 dual |

### 1.6 對 arctypon 的提煉
1. **Manifest 序列化路徑**：用 `Utf8UnixPath` 作 Manifest 內的標準路徑型別（跨環確定）
2. **actor ID 路徑化**：ActorId 可建模為 `Utf8UnixPath`（`/actors/cell_0/worker_1`）
3. **capability 安全**：Dispatcher 餵 actor 輸入前用 `join_checked` 驗證路徑不遍歷
4. **state_hash 路徑正規化**：用 `normalize()` 確保跨環路徑表示一致（無 I/O）
5. **runtime 編碼分派**：`TypedPath` 用於 WASM 環（動態決定路徑編碼）

## 2. 🎯 Minecraft Java 版存檔格式（設計參考）

### 2.1 目錄結構（26.1 最新版）
```
saves/<world_name>/
├── level.dat                  # 基礎狀態 + DataVersion + session lock 引用
├── session.lock               # 單寫者鎖（避免並發寫壞）
├── icon.png                   # 存檔圖示
├── resourcepacks/resources.zip
├── datapacks/<pack_name>/
├── players/                   # 玩家狀態（獨立於 world）
│   ├── data/<UUID>.dat        # 玩家資料（NBT）
│   ├── advancements/<UUID>.json
│   └── stats/<UUID>.json
├── data/                      # 全局資料
│   └── minecraft/
│       ├── maps/last_id.dat
│       ├── maps/<id>.dat
│       ├── command_storage.dat
│       ├── scoreboard.dat
│       ├── game_rules.dat
│       ├── random_sequences.dat
│       ├── weather.dat
│       └── world_clocks.dat
└── dimensions/<namespace>/<id>/  # 維度分離（26.1 新結構）
    ├── data/minecraft/
    │   ├── chunk_tickets.dat
    │   ├── raids.dat
    │   └── world_border.dat
    ├── entities/              # 實體狀態（1.17 起與 chunks 分離）
    │   ├── r.X.Z.mca          # 區域實體（Anvil 格式）
    │   └── c.X.Z.mcc          # chunk 額外資料
    ├── poi/                   # 興趣點
    │   ├── r.X.Z.mca
    │   └── c.X.Z.mcc
    └── region/                # 區塊基礎資料
        ├── r.X.Z.mca          # 區域區塊（Anvil 格式）
        └── c.X.Z.mcc          # chunk 額外資料
```

### 2.2 關鍵設計原則
1. **命名空間組織**：`minecraft:overworld` / `minecraft:the_nether` / `minecraft:the_end`（26.1 統一）
2. **區域快照**：`r.X.Z.mca` = 32×32 區塊的區域檔（非全量 dump，支援增量更新）
3. **狀態分離**：
   - `players/` 獨立於 `dimensions/`（玩家 vs 世界）
   - `entities/` 獨立於 `region/`（1.17 起，實體 vs 方塊）
   - `data/` 獨立於 `dimensions/`（全局 vs 局部）
4. **DataVersion**：`level.dat` 內含版本號，向後兼容修復
5. **Session lock**：`session.lock` 保證單寫者（避免並發寫壞歸檔）
6. **NBT 序列化**：所有 `.dat` 用 NBT 格式（binary tree，schema-less 但可版本化）
7. **Chunk extra**：`c.X.Z.mcc` = chunk 額外資料（分離大資料，避免 region 檔過大）

### 2.3 歷史演進（設計教訓）
| 版本 | 變更 | 教訓 |
|---|---|---|
| 1.17（20w45a） | **entities 與 chunks 分離** | 實體狀態獨立，避免 region 檔過大 |
| 1.13（17w43a） | datapacks 引入 | 資料包獨立，支援模組化 |
| 1.13（17w47a） | structures → generated/minecraft/structures | 命名空間統一 |
| 26.1（snapshot-6） | **所有維度按 namespace 統一** | 消除 DIM-1/DIM1 特殊路徑，全部用 `dimensions/<ns>/<id>` |
| 26.1 | level.dat 拆分（boss_events、game_rules、weather 等獨立） | 大狀態拆分，避免單檔過大 |

### 2.4 對 arctypon 的提煉（設計參考）
1. **SystemManifest = level.dat**：基礎狀態 + DataVersion + session lock
2. **actor 歸檔 = region 快照**：`r.X.Z.mca` 模式 → actor 狀態按 region 分塊歸檔（非全量 dump）
3. **命名空間組織**：`arctypon:cell_0/worker_1` 模式（統一維度 / actor / 資料路徑）
4. **狀態分離**：
   - `players/` 模式 → actor 狀態獨立於 world 狀態
   - `entities/` 模式 → actor 內部狀態獨立於 actor 元資料
5. **DataVersion 版本化**：Manifest 內含版本號，向後兼容修復（接 `flattening` 教訓）
6. **Session lock**：歸檔寫入前驗 lock，避免並發寫壞
7. **Chunk extra**：大資料（如 WASM bytecode）分離成額外檔，避免歸檔檔過大

## 3. 採用策略

### 3.1 typed-path 依賴配置
```toml
# arctypon-abi/Cargo.toml
[dependencies]
typed-path = { version = "0.13", default-features = false, features = ["serde"] }

# arctypon-host/Cargo.toml
[dependencies]
typed-path = { version = "0.13", features = ["std", "serde"] }
```

### 3.2 Manifest 路徑型別
```rust
use typed_path::{Utf8UnixPath, Utf8UnixPathBuf};

#[derive(Serialize, Deserialize)]
pub struct SystemManifest {
    pub version: DataVersion,
    pub actors: BTreeMap<ActorId, ActorManifest>,
    pub resources: BTreeMap<Utf8UnixPathBuf, ResourceRef>,  // ← typed path
}

pub type ActorId = Utf8UnixPathBuf;  // e.g., "/cell_0/worker_1"
```

### 3.3 Capability 安全（path traversal 防護）
```rust
use typed_path::{Utf8UnixPath, CheckedPathError};

pub fn validate_actor_path(base: &Utf8UnixPath, actor_id: &Utf8UnixPath) -> Result<(), CheckedPathError> {
    // 確保 actor_id 不遍歷出 base
    base.join_checked(actor_id)?;
    Ok(())
}
```

### 3.4 state_hash 路徑正規化
```rust
use typed_path::Utf8UnixPath;

pub fn normalize_path_for_hash(path: &Utf8UnixPath) -> Utf8UnixPathBuf {
    // 無需檔案系統存取，確定性 ✓
    path.normalize().to_owned()
}
```

## 4. 候選 target_cards
1. `typed_path_dependency`：typed-path 加入 arctypon-abi（Manifest 路徑型別）
2. `actor_archive_structure`：Minecraft 式區域快照 + 命名空間 + DataVersion
3. `path_traversal_guard`：push_checked / join_checked 作 capability 守門
4. `manifest_data_version`：Manifest 版本化（向後兼容修復）
5. （低優先）`session_lock_mechanism`：歸檔單寫者鎖

## 5. 開放問題
- typed-path 的 `normalize()` 是否保證跨平台一致？（應是，encoding-generic）
- Minecraft NBT 格式 vs arctypon canonical bytes（state_hash 序列化格式取捨）
- DataVersion 遷移策略（向後兼容 vs 強制升級）
- Session lock 實作（file lock vs in-process mutex vs distributed lock）
- region 分塊大小（32×32 chunks = 512×512 blocks，arctypon actor 分塊粒度？）
- typed-path 的 `nightly-wasip2` feature 穩定時間表（wasm32-wasip2 路徑轉換）

## 6. 參考
- zh.minecraft.wiki（Java版存檔格式，2026-11-21 核實）
- github.com/chipsenkbeil/typed-path（API + README，2026-11-21 核實）
- crates.io typed-path 0.13.0（crates.io API）
- 關聯卡：rule_card_determinism／rule_card_extension_safety／ostd_soundness／sansio_webrtc_rs／envfs