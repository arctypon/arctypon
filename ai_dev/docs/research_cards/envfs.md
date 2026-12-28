# Research Card：envfs（NixOS 動態 /usr/bin — FUSE 名稱解析層）

- 日期：2026-11-20
- 狀態：research（尚未蒸餾為 target_card）
- 來源：
  - https://github.com/Mic92/envfs（README；1.3.0，2026-10-28）
  - Cargo.toml / src/fs.rs（全源碼核實，機制到行級）
  - GitHub license API（授權查證，見 §2.5）
- 標籤：fuse, name-resolution, nixos, content-addressing, capability, bootstrap
- 關聯卡：`minecraft_namespaced_id.md`（政策層）、`typed_path.md`（語法層）
  → 本卡 = 解析層；AGENTS.md 明示 NixOS 為靈感來源，本卡即該系譜。

## ⚠️ 版權註記（已查證，先於一切）
repo 無 LICENSE 檔（raw 404）、GitHub license API 回傳 404、Cargo.toml 無 license 欄位
→ **預設保留一切權利**：禁止複製／改作／再散布其代碼，禁 vendoring、禁代碼級借鑑。
本卡僅提煉「機制與設計模式」（構想不受版權保護）並註明出處。
若未來需代碼級複用 → 先上游請求補授權；在此之前一律「只看不抄」。
（對比：typed-path 為 MIT/Apache-2.0，可作依賴候選。）

## 1. TL;DR
envfs 是「空目錄 + 按需解析」的 FUSE 檔案系統：/usr/bin 平時為空，
進程 exec/open 時按**請求進程自己的 PATH** 搜尋，返回指向
`/nix/store/<hash>-…` 的 symlink，解決 NixOS 上 shebang 硬編碼路徑失效。
對 arctypon 的雙重價值：
(a) 正面——名稱層／實體層分離、per-caller 解析範圍、內容定址實體的活標本；
(b) 反面——POSIX 介面不帶上下文，解析器被迫用 /proc 側通道當偵探
    （讀 environ、syscall、甚至目標進程記憶體）——這正是
    `capability_token` + 顯式 `StepInput` 要消滅的問題。

## 2. 機制事實（README + fs.rs 核實）

### 2.1 外部行為
- 掛載：`sudo envfs /usr/bin`；`-o bind-mount=/bin` → 其餘掛載點用 MS_BIND 共享同一 FUSE。
- readdir 恆空（僅 `.`/`..`）；名稱空間**扁平**（lookup 僅允許 root，無子目錄）。
- 預設 stat 不解析（`ls /usr/bin/env` → ENOENT）；僅特定 syscall 觸發解析。
- 解析結果 = symlink → `/nix/store/<hash>-coreutils-9.1/bin/env`（內容定址實體）。
- caller PATH 無此名 → ENOENT；`ENVFS_RESOLVE_ALWAYS=1` 放寬。
- NixOS 23.05+：`services.envfs.enable = true;`。

### 2.2 解析管線（fs.rs::resolve_target）
1. FUSE `Request` 自帶 caller pid。
2. `read_environment`：讀 `/proc/<pid>/environ`（\0 分割 KEY=VALUE）。
3. `get_syscall_args`：讀 `/proc/<pid>/syscall`——「running」時**自旋重讀**——
   取得 caller 正在執行的 syscall 號與參數。
4. **syscall 白名單**決定是否解析：execve/execveat、open/openat、access 家族、
   readlink 家族（可重定位解釋器以 readlink(argv[0]) 定位 prefix）、
   stat 家族**僅 fish**（`is_fish`：/proc/<pid>/exe 檔名 == "fish"）。
5. execve 特例：新環境尚未生效於 /proc/environ → 直接讀 `/proc/<pid>/mem`，
   seek 到 envp 指標（execve 第3參數／execveat 第4參數），掃描指標陣列至 NULL，
   逐一反參照找出 `PATH=` 字串。
6. `which`：`env::split_paths(PATH)` **有序 first-match** → fallback_paths（恆解析）。
7. lookup 回覆 entry TTL=0（不快取）；readlink 遇不同 pid **重新解析**（per-caller 語義）。

### 2.3 防遞迴（safe_resolve_path + 測試）
- `O_PATH` fd + `openat`/`fstatat(AT_SYMLINK_NOFOLLOW)`/`readlinkat` 逐 component 推進，
  不讓 kernel 做全路徑遍歷（會重入 envfs → 死鎖）。
- 候選路徑落入 envfs 掛載點（前綴檢查）→ 中止。
- 縱深防禦：root 目錄 `st_nlink = ENVFS_MAGIC (0xc7653a76)` 標記自家 inode，
  防掛載點清單過期。
- `MAX_SYMLINK_DEPTH = 40`；symlink 目標拆件入隊，絕對目標重置到根。
- 測試涵蓋：直接／鏈式 symlink 入掛載點（Python venv 死鎖 #196）、symlink 迴圈。
- 歷史坑：commit「fix deadlock because of lookup recursion」（2024-03）。

### 2.4 工程 facts
- Rust 78.3%／Nix 17.6%；376 commits；422 stars；17 contributors；dependabot+merge-queue。
- 依賴：fuser 0.18（無預設 features）、nix 0.31、libc、log、simple-error、concurrent-hashmap。
- 掛載選項：**RO** + DefaultPermissions；SessionACL::All；RLIMIT_NOFILE 調至 1,048,576。
- 升級交接：main.rs「don't unmount a successor daemon's mount」（2026-10）。
- 相容性代價（源碼註釋）：fish 要先 stat 才 exec，故開 stat 例外；但 podman 找 conmon
  會先 stat 再以清洗過的環境 exec——stat 成功反而害它失敗。**client 嗅探補丁互相打架**。

## 3. 紅線交叉檢查（對照 docs/rules_cards/）
| 紅線 | envfs 現狀 | 提煉 |
|---|---|---|
| 確定性 | ✗ std::time（TTL）、HashMap/concurrent-hashmap、自旋讀 /proc、解析依賴 ambient 環境 → 不可重放 | 解析輸入凍結於 Manifest；boot 一次解析；無 ambient 輸入才能 (seed,inputs)→state_hash 逐位元一致 |
| 路由固化 | ✗ 每次 lookup 動態解析（TTL=0）、readlink 跨 pid 重解析 | Dispatcher 只查靜態表；重綁定 = Manifest 變更 → 新 state_hash，原子可回滾 |
| 擴展安全 | ✓ userspace daemon + FUSE 狹介面 + RO 掛載（與窄 ABI 同構）；✗ 需 root 級 /proc/pid/mem 側通道 = 巨大 ambient authority | ActorMessage 顯式帶 capability_token → 解析器**無需偵探 caller**；這是窄 ABI 的設計紅利 |
| 穷尽解构 | ✓ fs.rs 對 Component 全 variant match + `Prefix => unreachable!`（無萬用字元，合我們規則精神）；✗ syscall 白名單是 `\|\|` 布林鏈 | 解析觸發操作 = 顯式 enum match；未知 op → 明確 Error 變體，禁靜默預設 |
| RAPx／依賴 | 非依賴候選（std + FUSE + 無授權）；純設計靈感 | 不動 Cargo.toml，無須 bak_first |

## 4. 對 arctypon 的提煉
| envfs 機制 | arctypon 對應 |
|---|---|
| 空目錄 + 名稱→實體解析 | ns:path 名稱層 ↔ Actor handle／WASM 模組實體層分離 |
| PATH 有序 first-match | Manifest 聲明有序註冊表搜尋清單，boot 凍結 |
| per-caller PATH（請求者決定範圍） | capability-scoped views：不同 token 見不同註冊表子集 |
| symlink → /nix/store/<hash> | WASM 模組內容定址：Manifest 釘 hash，載入驗證 |
| syscall 白名單（窄操作集觸發解析） | 僅 Dispatcher 查表可觸發；其餘路徑 → 明確錯誤 |
| execve 須從 /proc/mem 讀新 envp | 教訓：轉換瞬間的狀態 ≠ 可觀測狀態 → StepInput 顯式傳參，永不觀測 ambient |
| safe_resolve_path + ENVFS_MAGIC | bootstrap 防遞迴：名稱服務不得經自身解析；早期啟動用最小靜態表；自家命名空間哨兵 |
| fish 例外 vs podman 反例 | 行為例外必須聲明式（Manifest 欄位），禁硬編碼 client 嗅探 |
| ENVFS_RESOLVE_ALWAYS 環境開關 | 反面教材：行為開關須來自 Manifest（參與 state_hash），禁環境變數 |
| TTL=0 + 跨 pid 重解析的成本 | 靜態表無此成本 → 路由固化收益的量化論據 |
| 扁平名稱空間（無子目錄） | 對照 typed-path 卡：`型別前綴+扁平名` vs 完整樹狀的取捨點 |

## 5. 三層堆疊定位（與前兩卡接合）
1. `minecraft_namespaced_id` — 命名政策層（charset、ns 隔離、覆蓋語義）
2. `typed_path` — 路徑語法層（跨平台一致解析、checked join）
3. `envfs` — 解析層（名稱→內容定址實體、有序搜尋、per-caller 範圍）
shebang 兩級間接（`#!/usr/bin/env python` = 解釋器名→解釋器→目標）
對應 Manifest `entry = "arctypon:actor/init"` 的兩級解析。
蒸餾依賴鏈：namespaced_id_type → namepath_layer → **boot_time_name_resolution（本卡）**
→ content_addressed_modules。

## 6. 候選 target_cards
1. `boot_time_name_resolution`：boot 時 ns:path → 靜態路由表；有序搜尋清單來自
   Manifest；解析失敗 → 明確 abi Error；解析表內容參與 state_hash。
2. `content_addressed_modules`：WASM/Actor 模組以內容 hash 釘版（Nix store 教訓）；
   載入時驗證，不符 → 拒絕啟動。
3. （低優先）`capability_scoped_views`：token 決定可見註冊表子集。
4. （低優先）`bootstrap_recursion_guard`：名稱服務啟動順序 + 自家命名空間哨兵。

## 7. 開放問題
- 有序搜尋是否允許同名 shadowing？Minecraft 卡的「顯式覆蓋語義」vs PATH first-match：
  傾向**禁 shadowing**，同名衝突 = 啟動錯誤（與穷尽解构精神一致）。
- 內容定址 hash 演算法選型：參與 state_hash → 必須確定性、無隨機 seed。
- FUSE per-lookup 開銷 vs 靜態表的量化對比（路由固化的論證材料）。
- 授權狀態追蹤：上游若補 LICENSE 再評估代碼級复用；現階段只看不抄。

## 8. 參考
- repo／Cargo.toml／src/fs.rs（見頁首，2026-11-20 核實）。
- GitHub license API 404（無授權之證據）。
- NixOS 模組：modules/envfs.nix（services.envfs.enable）。
- 本專案規則卡：determinism／exhaustive_destructuring／extension_safety／bak_first。