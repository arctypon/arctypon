# Research Card：Protobuf + prost + micropb（序列化協定與 Rust 實作）

- 日期：2026-11-22
- 狀態：research（**序列化協定研究**；與 arctypon actor message format 設計直接相關）
- 來源：protobuf.dev（官方文檔）、crates.io API（prost, micropb）、GitHub API
- 標籤：protobuf, serialization, wire-format, varint, prost, micropb, no-std, determinism
- 授權註記：prost ✓（Apache-2.0）；micropb ✓（MIT OR Apache-2.0）
- 關聯卡：rule_card_determinism（**Protobuf 預設非確定性是紅線衝突**）、
  actor_archive_typed_path、zk_ecosystem

## 0. 直接結論

**🎯 Protobuf wire format 優雅（varints + TLV），但預設序列化非確定性——arctypon 必須選擇確定性實作或自訂格式**

| Crate | 下載量 | Stars | no_std | 確定性 | 採用建議 |
|---|---|---|---|---|---|
| **Protobuf**（協定） | - | - | - | ❌ **預設非確定性** | ⚠️ 需確保確定性實作 |
| **prost**（tokio-rs） | **732M** | 4,815 | ⚠️（需 std） | ⚠️ 需配置 | ✅ host 環候選 |
| **micropb**（YuhanLiin） | 405K | 145 | ✅ no_std + no_alloc | ⚠️ 需驗證 | ✅ core 環候選 |

**採用政策**：
- ✅ **Protobuf wire format 設計可借鑒**：varints、field numbers、TLV 結構
- ⚠️ **Protobuf 預設非確定性是紅線衝突**：必須選擇確定性實作或自訂格式
- ✅ **prost 用於 host sim/prod 環**：Rust 生態標準，但需 std
- ✅ **micropb 用於 core 環**：no_std + no_alloc，但需驗證確定性
- ✅ **自訂 actor message format**：結合 Protobuf 優點 + 確定性保證

## 1. Protobuf 協定詳解

### 1.1 核心設計哲學

**Google 官方定義**：
> "Protobuf is a language-neutral, platform-neutral extensible mechanism for serializing structured data – think XML, but smaller, faster, and simpler."

**關鍵特性**：
- **語言中立**：支援 10+ 語言（C++, Java, Python, Go, Rust, etc.）
- **平台中立**：跨平台（x86, ARM, RISC-V, WASM）
- **可擴展**：forward/backward compatibility（新增欄位不破壞舊代碼）
- **高效**：比 XML 小 3-10 倍，快 20-100 倍

### 1.2 Wire Format（線格式）

**核心結構：Tag-Length-Value (TLV)**
message := (tag value)*
tag := (field_number << 3) | wire_type
encoded as varint
value := varint for wire_type == VARINT (0)
| i32 for wire_type == I32 (5)
| i64 for wire_type == I64 (1)
| len-prefix for wire_type == LEN (2)
| <empty> for wire_type == SGROUP (3) or EGROUP (4)

**6 種 Wire Types**：

| ID | Name | Used For |
|---|---|---|
| 0 | VARINT | int32, int64, uint32, uint64, sint32, sint64, bool, enum |
| 1 | I64 | fixed64, sfixed64, double |
| 2 | LEN | string, bytes, embedded messages, packed repeated fields |
| 3 | SGROUP | group start（deprecated） |
| 4 | EGROUP | group end（deprecated） |
| 5 | I32 | fixed32, sfixed32, float |

**Varint 編碼**（變長整數）：
- 每個 byte 7 bits payload + 1 bit continuation
- 小數字用更少 bytes（1-127 = 1 byte）
- 最大 10 bytes（64-bit integer）

150 = 0x96 = 10010110 00000001
^ msb ^ msb


**Field Numbers**（欄位編號）：
- 範圍：1 到 536,870,911（29 bits）
- 1-15：1 byte 編碼（高頻欄位優先）
- 16-2047：2 bytes 編碼
- **一旦使用不可更改**（wire format 識別符）

### 1.3 關鍵設計模式

**Packed Repeated Fields**（預設啟用，Edition 2023+）：
```proto
repeated int32 samples = 4 [packed = true];

多個值合併為單一 LEN record
減少 tag 開銷（ amortized cost）

Message Nesting（訊息巢狀）：
message Outer {
  message Inner {
    int32 value = 1;
  }
  Inner inner = 1;
}

Oneof（互斥欄位）：
message Test {
  oneof test_oneof {
    string name = 1;
    int32 id = 2;
  }
}

1.4 ⚠️ 確定性問題（紅線衝突）
protobuf.dev 官方警告：
"By default, repeated invocations of serialization methods on the same Protobuf message instance may not produce the same byte output. That is, the default serialization is not deterministic."
非確定性來源：
Field order：欄位序列化順序不保證（implementation detail）
Map order：map<K, V> 的 key 順序不保證
Unknown fields：未知欄位的保留順序不保證
Repeated fields：packed vs unpacked 的選擇
後果：
// ❌ 這些檢查可能失敗
foo.SerializeAsString() == foo.SerializeAsString()
Hash(foo.SerializeAsString()) == Hash(foo.SerializeAsString())
CRC(foo.SerializeAsString()) == CRC(foo.SerializeAsString())

對 arctypon 的影響：
❌ 違反 rule_card_determinism：same seed → same state_hash 要求逐位元確定性
❌ 無法用於 state_hash 計算：state_hash = hash(canonical_bytes) 需要確定性序列化
✅ 可借鑒 wire format 設計：varints、field numbers、TLV 結構本身是確定的
解決方案：
使用確定性序列化模式（部分實作支援）
自訂 canonical 序列化（強制 field order、map sort）
設計 arctypon 自有格式（結合 Protobuf 優點 + 確定性保證）
2. prost（tokio-rs）——Rust 生態標準
2.1 關鍵技術事實
版本：0.14.6（2026-11-12）；48 個歷史版本
下載量：732,261,007（7.32 億！Rust 生態頂級）
Stars：4,815（tokio-rs org，659 forks）
MSRV：1.85
授權：Apache-2.0 ✓
Created：2017-06-25（9 年歷史，穩定）
Last push：2026-11-12（極活躍）
LOC：~2,330 lines Rust
維護者：LucioFranco（tokio-rs 核心成員）
Keywords：protobuf, serialization
Categories：encoding
2.2 核心特性
設計哲學：
Rust-native：generated code 是純 Rust struct + trait
Zero-copy parsing（部分支援）
Derive macros：#[derive(Message)] 自動生成 encode/decode
prost-build：build script 自動編譯 .proto 檔案

use prost::Message;

#[derive(Clone, PartialEq, Message)]
pub struct Person {
    #[prost(string, tag = "1")]
    pub name: String,
    
    #[prost(int32, tag = "2")]
    pub id: i32,
    
    #[prost(string, tag = "3")]
    pub email: String,
}

// 序列化
let person = Person { name: "Alice".into(), id: 42, email: "alice@example.com".into() };
let bytes = person.encode_to_vec();

// 反序列化
let decoded = Person::decode(bytes.as_slice())?;

2.3 Features 系統
[dependencies]
prost = { version = "0.14", features = ["derive", "std"] }
Feature
說明
default
["derive", "std"]
derive
啟用 #[derive(Message)] macro
std
使用 std 庫（預設啟用）
no-recursion-limit
移除巢狀訊息的遞歸限制
no_std 支援：
❌ prost 本身需要 std（依賴 std::io::Read/Write）
⚠️ 可嘗試 default-features = false，但功能受限
2.4 紅線交叉檢查
紅線
prost
確定性
⚠️ 預設非確定性（同 Protobuf），需配置 canonical 模式
no_std
❌ 需要 std（std::io 依賴）
穷尽解构
✅ generated code 是 exhaustive match
擴展安全
✅ proc macro，無運行期開銷
授權
✓ Apache-2.0

2.5 對 arctypon 的提煉
用例 1：Host Sim/Prod 環 Actor Messages
// arctypon-host/src/actor_message.rs
use prost::Message;

#[derive(Clone, PartialEq, Message)]
pub struct ActorMessage {
    #[prost(uint64, tag = "1")]
    pub from_actor: u64,
    
    #[prost(uint64, tag = "2")]
    pub to_actor: u64,
    
    #[prost(bytes, tag = "3")]
    pub payload: Vec<u8>,
    
    #[prost(uint64, tag = "4")]
    pub capability_token: u64,
}

用例 2：確定性序列化配置
// 需要自訂 canonical 序列化（prost 不內建）
fn canonical_encode<T: Message>(msg: &T) -> Vec<u8> {
    // 強制 field order（按 tag number）
    // 強制 map sort（按 key）
    // 強制 packed repeated
    // ... 自訂邏輯
}

採用政策：
✅ host sim/prod 環可用：Rust 生態標準，下載量證明穩定性
❌ core 環禁用：需要 std
⚠️ 必須配置確定性：自訂 canonical 序列化
3. micropb（YuhanLiin）——no_std + no_alloc 嵌入式選項
3.1 關鍵技術事實
版本：0.7.0（2026-10-24）；11 個歷史版本
下載量：405,794（40 萬，嵌入式領域活躍）
Stars：145（YuhanLiin，10 forks）
MSRV：1.88.0（極新，需最新 stable Rust）
授權：MIT OR Apache-2.0 ✓
Created：2024-07-14（2 年歷史，新興專案）
Last push：2026-10-24（活躍）
LOC：~2,401 lines Rust
維護者：YuhanLiin（個人開發者）
Keywords：embedded, no_std, protobuf, serialization
Categories：no-std::no-alloc, encoding, embedded
3.2 核心特性
設計哲學：
no_std + no_alloc：不需要 allocator（適合嵌入式）
Static allocation：使用 arrayvec / heapless 容器
Zero-copy（部分支援）
Proc macros：#[derive(Protobuf)] 自動生成

use micropb::{Protobuf, PbEncoder, PbDecoder};

#[derive(Protobuf)]
pub struct SensorData {
    #[pb_field(tag = 1, ty = "uint32")]
    pub temperature: u32,
    
    #[pb_field(tag = 2, ty = "uint32")]
    pub humidity: u32,
    
    #[pb_field(tag = 3, ty = "string", max_len = 32)]
    pub location: ArrayString<32>,  // 靜態分配
}

// 序列化到 static buffer
let mut buffer = [0u8; 64];
let mut encoder = PbEncoder::new(&mut buffer);
sensor_data.encode(&mut encoder)?;

// 反序列化
let decoded = SensorData::decode(&mut PbDecoder::new(&buffer))?;

3.3 Features 系統
[dependencies]
micropb = { version = "0.7", default-features = false, features = ["encode", "decode", "enable-64bit", "nesting-limit"] }

Feature
說明
default
["encode", "decode", "enable-64bit", "nesting-limit"]
encode
啟用序列化
decode
啟用反序列化
enable-64bit
支援 64-bit integers
nesting-limit
限制巢狀訊息深度（防 stack overflow）
alloc
啟用 alloc 庫（可選）
std
啟用 std 庫（可選）
container-arrayvec-0-7
使用 arrayvec 0.7
container-heapless-0-8
使用 heapless 0.8
container-heapless-0-9
使用 heapless 0.9

no_std + no_alloc 配置：
[dependencies]
micropb = { version = "0.7", default-features = false, features = ["encode", "decode", "enable-64bit", "nesting-limit", "container-heapless-0-9"] }

3.4 紅線交叉檢查
紅線
micropb
確定性
⚠️ 預設非確定性（同 Protobuf），需驗證 canonical 模式
no_std
✅ 完全支援（no_std + no_alloc）
穷尽解构
✅ generated code 是 exhaustive match
擴展安全
✅ proc macro，無運行期開銷
授權
✓ MIT OR Apache-2.0
MSRV
⚠️ 1.88.0（極新，需關注穩定性）

3.5 對 arctypon 的提煉
用例 1：Core 環 Actor Messages（no_std）
// arctypon-core/src/actor_message.rs
use micropb::{Protobuf, PbEncoder, PbDecoder};
use heapless::Vec;

#[derive(Protobuf)]
pub struct ActorMessage {
    #[pb_field(tag = 1, ty = "uint64")]
    pub from_actor: u64,
    
    #[pb_field(tag = 2, ty = "uint64")]
    pub to_actor: u64,
    
    #[pb_field(tag = 3, ty = "bytes", max_len = 256)]
    pub payload: Vec<u8, 256>,  // 靜態分配
    
    #[pb_field(tag = 4, ty = "uint64")]
    pub capability_token: u64,
}

// Core 環序列化（no_std）
fn encode_message(msg: &ActorMessage) -> Result<Vec<u8, 512>, Error> {
    let mut buffer = Vec::new();
    let mut encoder = PbEncoder::new(&mut buffer);
    msg.encode(&mut encoder)?;
    Ok(buffer)
}

用例 2：確定性序列化驗證
// 需要驗證 micropb 的確定性
#[cfg(test)]
mod determinism_tests {
    use super::*;
    
    #[test]
    fn test_canonical_encoding() {
        let msg = ActorMessage { /* ... */ };
        
        // 序列化 100 次，檢查是否逐位元相同
        let first = encode_message(&msg).unwrap();
        for _ in 0..100 {
            let encoded = encode_message(&msg).unwrap();
            assert_eq!(first.as_slice(), encoded.as_slice());
        }
    }
}

採用政策：
✅ core 環候選：no_std + no_alloc，符合 core 環紅線
⚠️ 需驗證確定性：micropb 預設是否確定性？需實測
✅ MSRV 1.88.0 可接受：arctypon 可使用最新 stable Rust
4. Protobuf vs arctypon 自訂格式
4.1 設計選項對比
維度
Protobuf（prost/micropb）
arctypon 自訂格式
確定性
⚠️ 需配置 canonical
✅ 內建確定性
no_std
⚠️ micropb 支援
✅ 原生支援
生態系統
✅ 10+ 語言
❌ 僅 arctypon
工具鏈
✅ protoc + plugins
❌ 需自研
向前相容
✅ field numbers
⚠️ 需自訂版本機制
開發效率
✅ .proto IDL
❌ 需手寫 encode/decode

4.2 arctypon 自訂格式設計（結合 Protobuf 優點）
// arctypon-abi/src/message_format.rs

/// arctypon actor message format（借鑒 Protobuf，但確定性）
pub struct ActorMessage {
    /// Message version（向前相容）
    pub version: u8,
    
    /// From actor ID
    pub from_actor: u64,
    
    /// To actor ID
    pub to_actor: u64,
    
    /// Message type（varint 編碼）
    pub msg_type: MessageType,
    
    /// Payload（bytes）
    pub payload: Vec<u8>,
    
    /// Capability token
    pub capability_token: u64,
    
    /// Timestamp（tick-based，確定性）
    pub timestamp: u64,
}

/// 確定性序列化（強制 field order）
impl ActorMessage {
    pub fn encode(&self) -> Vec<u8> {
        let mut buffer = Vec::new();
        
        // 強制 field order（按欄位名稱字母順序）
        buffer.push(self.version);
        buffer.extend_from_slice(&self.from_actor.to_le_bytes());
        buffer.extend_from_slice(&self.to_actor.to_le_bytes());
        buffer.extend_from_slice(&self.msg_type.encode_varint());
        buffer.extend_from_slice(&(self.payload.len() as u32).to_le_bytes());
        buffer.extend_from_slice(&self.payload);
        buffer.extend_from_slice(&self.capability_token.to_le_bytes());
        buffer.extend_from_slice(&self.timestamp.to_le_bytes());
        
        buffer
    }
    
    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        // 確定性反序列化（按相同 order）
        // ...
    }
}

4.3 三環選型矩陣
環
序列化選擇
理由
core
micropb（驗證確定性後）或自訂格式
no_std + no_alloc
host sim
prost（配置 canonical）或自訂格式
需要 std，但生態成熟
host prod
prost（配置 canonical）或自訂格式
同上
WASM guest
micropb 或自訂格式
WASM 是 no_std 環境
5. 與其他卡的協同
rule_card_determinism：Protobuf 預設非確定性是直接衝突，必須解決
actor_archive_typed_path：actor messages 的序列化格式影響 archive 結構
zk_ecosystem：STARK 證明需要確定性序列化（state_hash 計算）
nonos_microkernel：NØNOS 的 IPC messages 可參考 Protobuf wire format
6. 候選 target_cards
protobuf_determinism_analysis：詳細分析 prost/micropb 的確定性配置
arctypon_actor_message_format：設計 arctypon 自有 actor message 格式
micropb_core_ring_integration：micropb 整合到 core 環（驗證確定性）
prost_host_ring_integration：prost 整合到 host 環（配置 canonical）
protobuf_wire_format_inspiration：從 Protobuf 提取設計模式（varints, TLV）
7. 開放問題
micropb 的預設序列化是否確定性？（需實測驗證）
prost 是否有 canonical 序列化模式？（查閱文檔）
arctypon 自訂格式是否需要 .proto IDL 工具鏈？
Protobuf 的 varint 編碼是否可借鑒到 capability token？
是否需要支援 Protobuf 的 oneof / map 特性？
8. 參考
protobuf.dev（官方文檔，2026-11-22 抓取）
crates.io API（prost, micropb，2026-11-22 核實）
GitHub API（tokio-rs/prost, YuhanLiin/micropb，2026-11-22 核實）
關聯卡：rule_card_determinism／actor_archive_typed_path／zk_ecosystem
原專案：Google（Protobuf）、tokio-rs（prost）、YuhanLiin（micropb）

