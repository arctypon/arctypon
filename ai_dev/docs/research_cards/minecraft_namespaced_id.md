# Research Card：Minecraft 命名空間ID（Namespaced identifier / Identifier）

- 日期：2026-11-20
- 狀態：research（尚未蒸餾為 target_card）
- 來源：
  - https://zh.minecraft.wiki/w/命名空間ID?variant=zh-hk
  - https://minecraft.wiki/w/Identifier（英文，交叉核對）
- 標籤：naming, registry, namespace, no_std, actor-addressing, ipc
- 版權註記：本卡為事實摘要與設計提煉，非逐字轉載（wiki 內容採 CC BY-NC-SA，已註明出處）。
  僅借鑑「機制」，不取用 Minecraft 素材，亦不在專案中使用 `minecraft` 命名空間。

## 1. TL;DR
Minecraft 以 `namespace:path` 雙段字串 ID 作為所有可登錄對象（方塊、物品、實體、
函數、維度……）的唯一穩定識別：namespace 隔離提供者（原版／mod／數據包），
path 指名對象；1.13「扁平化」後全面取代數字 ID。這是被「數以萬計第三方擴充
共存不衝突」驗證過的命名方案，可遷移至 arctypon 的 actor／服務／驅動／IPC 通道命名。

## 2. 機制事實（據 wiki）

### 2.1 語法與字符集（Java 版）
- 形式 `namespace:path`；字串至多一個 `:`；`:` 之前不允許 `/`。
- 合法字符（兩段皆是）：`a-z` `0-9` `_` `-` `.`；path 額外允許 `/`（目錄分層）。
- 大寫非法（1.11／16w32a 起）：直接拒絕，不做大小寫折疊。
- `..` 不能作為命名空間（26.1 起）。
- 省略 `:` 時預設補 `minecraft`（`stone` ≡ `minecraft:stone`）；官方建議恆寫全形。
- 慣例：`snake_case`。

### 2.2 命名空間 = 提供者隔離邊界
- 保留命名空間：`minecraft`（原版）、`realms`、`brigadier`（命令參數類型）。
- 第三方應自帶「足夠特定」的命名空間；避免過短縮寫（如 `nc`）與含糊詞。
- 刻意使用他人命名空間 = 顯式覆蓋／追加語義（如覆蓋 `minecraft:zombie` 戰利品表、
  在 `minecraft:load` 函數標籤追加條目）→「同名」由意外變成可聲明的 overlay。
- Bedrock 附加包官方建議 `creatorname_packname`（創作者前綴）。

### 2.3 註冊表與檔案路徑的雙重身份
- 所有註冊表（registry，zh wiki 譯「登錄」）及其條目皆以 ID 為主鍵；
  根註冊表為 `minecraft:root`，註冊表本身也有 ID → 兩級尋址（registry ID → entry ID）。
- 數據包／資源包對象的 ID ↔ 檔案路徑可互相推導：
  `<pack_type>/<namespace>/<object_type>/<name>.<suffix>`
  例：`abc:run_game` ↔ `data/abc/function/run_game.mcfunction`。
- 1.13-pre4 起亦用於 plugin message channel 命名（IPC 命名先例）。
- 標籤（tag）以 `#namespace:tag` 間接引用「一組對象」（詳見關聯條目「標籤」）。
- 補充（本頁以外之通用技術事實）：註冊表內部 raw 數字 ID 於載入時分配、不持久化；
  持久化層一律用字串 ID。

### 2.4 數字 ID → 字串 ID 遷移史（Java 版）
| 版本 | 事件 |
|---|---|
| 1.6.1（13w21a） | 引入 resource location 與 `minecraft` 前綴 |
| 1.7.2 | 命令同時接受數字 ID 與名稱 ID |
| 1.8 | 命令不再接受數字 ID |
| 1.11（16w32a） | 字符限制確立，禁大寫 |
| 1.13（17w47a） | 扁平化：數字 ID 全面退場，命名空間 ID 成唯一形式 |
| 1.13-pre4 | 用於 plugin channel 識別 |
| 1.21.11（25w45a） | 程式碼中 `ResourceLocation` 更名為 `Identifier` |
| 26.1 | `..` 不再為合法命名空間 |

### 2.5 Bedrock 的對照（反面教材）
Bedrock 字符集極寬鬆（除 `/`、`:` 外皆可），且多數場景把 ID 當普通字串處理，
缺乏統一解析與正規化 → 同一機制、寬鬆驗證，生態一致性明显較差。
教訓：命名方案的價值一半在格式，一半在「邊界上的嚴格驗證」。

## 3. 對 arctypon 的提煉

| Minecraft 機制 | arctypon 對應 |
|---|---|
| `namespace:path` 穩定字串 ID | actor／服務／驅動／IPC 通道的持久化、跨重開機名稱 |
| raw 數字 ID 僅運行期有效 | ActorId／handle 僅運行期；config 與 log 一律用字串 ID |
| mod 各自命名空間 | 各 crate／供應商自帶 ns：`arctypon:svc/timer`、`acme:drv/foo` |
| 保留 `minecraft` ns | 保留 `arctypon`／`ostd`／`osdk`；品牌 ns 與商標策略對齊 |
| path 的 `/` 分層 | 註冊表樹、前綴匹配、capability 分組 |
| plugin channel ID | IPC endpoint 命名，如 `acme:ipc/telemetry` |
| `#ns:tag` 群組引用 | capability set／服務群組的間接尋址 |
| 同名覆蓋語義 | 模組 config overlay 須顯式聲明 ns 才覆蓋 |
| ID ↔ 檔案路徑互推 | OSDK 組件／initramfs 資源佈局規約 |
| 受限 ASCII 字符集 | no_std 友好：零 alloc 驗證、const fn 解析、定長容量字串 |
| 拒大寫、不折疊 | 解析邊界 fail-fast，不做隱式修正 |

## 4. 候選 target_cards（下一步蒸餾）
1. `namespaced_id_type`：no_std `NameId` 型別——heapless 定長容量、
   `[a-z0-9._-]`（path 加 `/`）驗證、`FromStr`／`Display`、const 解析、
   可選 intern 為 u32 handle。
2. `actor_naming_scheme`：arctypon 命名規約——保留命名空間、
   `actor/` `svc/` `drv/` `ipc/` `cap/` 型別前綴、registry-of-registries、
   持久化規則（禁止持久化運行期 handle）。
3. （低優先）`tag_group_capability`：`#ns:tag` 式群組引用於 capability set。

## 5. 開放問題
- 長度上限？（Minecraft 協議層字串上限 32767；kernel 建議固定 64–128 bytes）
- intern 表 vs 純 hash 比對？碰撞如何處理？
- `.` 是否保留給未來版本語義（目前僅為合法字符）？
- capability 授權是否允許前綴萬用字元 `acme:drv/*`？安全含義？
- 別名／遷移表：rename 後如何相容舊 config（扁平化的歷史教訓）？

## 6. 參考
- 來源 wiki（見頁首）；Dinnerbone 對命名空間的說明（Minecraft Snapshot 17w43a，
  Minecraft.net，經 wiki 引用）：預設 `minecraft`、隔離衝突。
- Mojang DataFixerUpper `NamespacedStringType.java`（實作層參考，GitHub）。