# Dev Card：Actor 識別類型栈（四層身份設計）

- 日期：2026-11-22
- 類型：dev_card（設計規格；回答「sole identification type」問題）
- 來源：使用者清單 + 核實：crates.io nojson 0.3.15／github sile-nojson／
  cactus blog（cact-format、designing-tools-for-needle）／cactus README／
  needle-rs GitHub API／starkware.co/stark／Minecraft wiki 截圖（命名空間 ID 規則）
- 標籤：actor-identity, namespaced-id, content-hash, fake-ip, stark-attestation, canonical-json
- 關聯卡：minecraft_namespaced_id、actor_archive_typed_path、zip_container（charset 政策）、
  nonos_microkernel（measurement/STARK gate）、zk_ecosystem、hash_crates、protobuf_prost_micropb（canonical 序列化）

## 0. 直接結論（sole identifier  verdict）

**沒有任何單一識別類型能勝任全部角色**。正確設計 = **ActorIdentity 複合記錄**：

| 層 | 類型 | 角色 | 唯一性範圍 | 安全邊界？ |
|---|---|---|---|---|
| L1 | **NamespacedId** `ns:path` | 人可讀主鍵／Manifest key／registry／log | 命名空間治理下唯一 | ❌ |
| L2 | **ContentHash（measurement）** | **機器端唯一識別**／完整性／state_hash 參與 | 全域唯一（密碼學） | ✅ 完整性 |
| L3 | **ActorAddr（fake IP）** | IPC 路由表把手／除錯 | 單機唯一（Manifest 驗證） | ❌（明確非安全） |
| L4 | **StarkMeasurement** | spawn 准入證明 | policy root 下成員 | ✅ 信任 |

**若強制選一**：L2 measurement = sole cryptographic identity（NØNOS/OCI 先例）；
L1 為其 human alias。Manifest 以 L1 為主鍵、L2 為 canonical 欄位。

## 1. L1 NamespacedId 規範（Minecraft 規則核實）
- 結構：`namespace:path`；省略 namespace 預設 `arctypon:`（對照 minecraft:）。
- charset：`a-z 0-9 _ - . /`（/ 僅路径層）；禁大写、禁首尾分隔符。
- 驗證錯誤 enum（穷尽，禁 `_ =>`）：Empty／InvalidChar(c)／InvalidNamespace／
  PathTraversal／TooLong／Reserved。
- 路径映射（datapack 先例）：`actors/<ns>/<type>/<name>.manifest.json`。
- 轉 filesystem path 必經 typed-path `join_checked`（zip-slip 防護，接 zip_container 卡）。

## 2. L2 ContentHash 規範
- canonical bytes = Manifest canonical JSON（sorted keys、無空白、整數_only、禁浮點/尾逗號）
  或 WASM module bytes。
- hash：BLAKE3（儲存/顯示）；STARK 電路內驗證用 Poseidon（zk 友好）——雙 hash 分工。
- 顯示截斷 12 hex（git 先例），存 32 bytes；**參與 state_hash**（extension_safety 紅線）。

## 3. L3 ActorAddr（fake IP）規範
- 派生：`addr = u32::from_be_bytes(BLAKE3(id.bytes)[0..4])` 映射到保留段（如 127.16/12 風格）。
- **純函數派生 → 確定性 ✓**；衝突政策：**Manifest 驗證期拒收**（DuplicateAddr 錯誤），
  不做運行期 rehash（route-fixed 紅線）。
- 用途：IPC 靜態路由表 key、log、debug tool；**不出 host、不入 capability、不作信任錨**。
- 未來橋接真實網路（edge-net）時經 NAT 表映射，內部 addr 不變。

## 4. L4 StarkMeasurement 規範
- enrollment（host 端）：proof over measurement = H(code_hash, manifest_hash)，
  成員於 policy root（NØNOS STARK gate 模式）；prover 不入 core 環。
- spawn：core 環 verifier 驗 proof + 簽章（Ed25519/ML-DSA）→ 才安裝 capability token。
- 屬性（starkware 核實）：transparent、no trusted setup、quantum-resistant、
  argument of knowledge。
- **定位：准入屬性，非識別符**（KB 級、驗證成本，不適合作 routing key）。

## 5. ActorIdentity 記錄（Rust 草圖）
```rust
pub struct ActorIdentity {
    pub id: NamespacedId,                 // L1 人可讀主鍵
    pub measurement: [u8; 32],            // L2 BLAKE3 canonical bytes
    pub addr: ActorAddr,                  // L3 派生 fake IP（u32）
    pub attestation: Option<AttestationRef>, // L4 spawn 准入（core 環驗證後填）
}
// 派生純函數：measurement = blake3(canonical(manifest)); addr = derive_addr(id)
// spawn 後不可變（route-fixed）
```

## 6. Why .json（撰寫格式決策）
**贊成證據（needle/cactus 核實）**：
- LLM 字面讀取 schema；「constraints in the grammar」→ schema 邊界編譯進解碼文法
  （非法值不可表示）= capability 約束的 LLM 版先例。
- Minecraft datapack 生態：`data/<ns>/<type>/<name>.json`（10+ 年習慣）。
- 工具鏈：jq/編輯器/serde/nojson；人可讀 = 可審計（bak_first/log_cards 友好）。
**反對與緩解**：
- 非 canonical（key 序/空白/數字/尾逗號）→ **canonical JSON profile** + gate 檢查
  （re-serialize byte-compare）；Minecraft 嚴格 JSON 規則先例。
- 浮點陷阱 → 紅線：manifest 數字僅整數或 Fixed 字串。
- 受限裝置解析成本 → **.cact 反例**（binary mmap、196B header、fixed offsets、
  tag-as-contract 0x05E12A84）→ core 環熱路徑/歸檔走 binary（binrw 風格）。
**決策**：JSON = 撰寫 + host 環交換 + LLM tooling；canonical bytes = hash 輸入；
binary = core 環熱路徑。解析器候選：**nojson**（零依賴/零 macro/零 unsafe/optional no_std/
MSRV 1.88/MIT）——需驗確定性與 no-alloc 路徑。

## 7. 紅線交叉檢查
| 紅線 | 評估 |
|---|---|
| 確定性 | ✅ 四層皆純函數/密碼學確定；addr 派生與 canonical JSON 無 ambient 輸入 |
| 穷尽解构 | ✅ ID 驗證錯誤 enum 穷尽；Manifest 衝突（DuplicateAddr）顯式拒收 |
| 擴展安全 | ✅ L4 attestation + capability_token 為邊界；L3 明確非安全（文件化） |
| bak_first | ✅ Manifest（含 identity 欄位）修改前備份 |

## 8. 候選 target_cards
1. `actor_identity_record`：struct + 純函數派生 + 不可變性。
2. `namespaced_id_validator`：charset + 錯誤 enum + 路径映射 + join_checked。
3. `canonical_json_profile`：profile 規範 + gate re-serialize 檢查 + nojson 評估。
4. `fake_ip_derivation`：addr 派生 + DuplicateAddr 拒收 + 路由表整合。
5. `stark_admission_gate`：enrollment + spawn 驗證（接 nonos 卡）。

## 9. 開放問題
- measurement 雙 hash 分工（BLAKE3 儲存 vs Poseidon 電路）的邊界文件化。
- nojson 的 no-alloc 解析路徑與確定性實測。
- NamespacedId 版本化：id@version vs manifest 內 version 欄位（傾向後者，id 不變）。
- LLM tooling 是否直接消費 manifest schema（needle 式 grammar constraints）。
- needle-rs（no_std WASM 推論）授權 "Other" → 僅設計參考，禁代碼。

## 10. 參考
- 核實源：crates.io nojson／sile-nojson GitHub／cactus blog ×2／cactus README／
  needle-rs GitHub／starkware.co/stark／Minecraft wiki 截圖。
- 關聯卡：minecraft_namespaced_id／actor_archive_typed_path／zip_container／
  nonos_microkernel／zk_ecosystem／hash_crates／protobuf_prost_micropb。

  