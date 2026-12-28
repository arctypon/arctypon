# Research Card：edge-net（no_std 非同步網路協定套件）

- 日期：2026-11-21
- 狀態：research（**擴展環候選依賴**；core 環禁用）
- 來源：crates.io API（edge-net 0.16.0 + edge-nal 0.7.0）；github.com/sysgrok/edge-net（API + README + Cargo.toml）
- 標籤：network, no-std, no-alloc, async, embedded, extension-ring, capability-io, edge-nal
- 授權註記：**MIT OR Apache-2.0** dual ✓
- 關聯卡：rule_card_determinism（core 環禁網路 I/O）、ostd_soundness（三環 TCB）、
  sansio_webrtc_rs（caller-owns-IO）、capability_token（網路存取守門）、
  wasm_runtimes（擴展環沙箱）

## 0. 直接結論

**🎯 edge-net 是 arctypon 擴展環網路能力的明確候選依賴**：
- ✅ **no_std + no-alloc**（嵌入式優先設計，kernel 環相容）
- ✅ **async + embedded_io_async**（非同步 I/O，caller-owns-IO 模式）
- ✅ **模組化 workspace**（edge-nal 抽象層 + 協定實作）
- ✅ **多後端支援**（std / Embassy / OpenThread / 自訂）
- ✅ **豐富協定**（HTTP/WebSocket/DHCP/mDNS/captive portal/raw sockets）
- ⚠️ **core 環禁用**（網路 I/O 本質非確定性，違反 state_hash 紅線）

**採用政策**：
- ✅ 允許：擴展環（WASM guest 或 host sim 具網路 capability 的 actor）
- ❌ 禁止：core 環（kernel + sim 無網路狀態）
- ⚠️ 約束：capability_token 授權具體網路操作（DHCP client / HTTP server / mDNS responder）

## 1. 關鍵技術事實

### 1.1 基本資訊
- **版本**：0.16.0（2026-09-14）；26 個歷史版本
- **下載量**：20,868 總 / 258 近期
- **Stars**：238（sysgrok org，48 forks）
- **MSRV**：**1.88**（≤ stable 1.100 ✓ / nightly ✓）
- **授權**：MIT OR Apache-2.0 dual ✓
- **維護者**：Ivan Markov（ivmarkov，前 drogue-iot / esp-idf-svc 核心貢獻者）

### 1.2 支援協定（完整清單）
| 協定 | 角色 | 用途 |
|---|---|---|
| **HTTP** | client + server | REST API、actor 間通訊 |
| **WebSocket** | send + receive | 雙向串流、即時通知 |
| **DHCP** | client + server | 自動 IP 配置（嵌入式設備） |
| **mDNS** | responder | 服務發現（`_arctypon._tcp.local`） |
| **DNS Captive Portal** | server | WiFi 配置入口（設備首次連線） |
| **Raw IP + UDP** | send + receive | 自訂協定、低層網路操作 |
| **TCP/UDP sockets** | full duplex | 通用網路 I/O |

### 1.3 架構：edge-nal 抽象層

**edge-nal = Network Abstraction Layer**（核心 trait 定義）：
```rust
// TCP socket 抽象
trait TcpSocket: embedded_io_async::Read + embedded_io_async::Write {}

// UDP socket 抽象
trait UdpSocket: UdpReceive + UdpSend {}
trait UdpReceive { async fn recv(&mut self, buf: &mut [u8]) -> Result<(usize, SocketAddr), Error>; }
trait UdpSend { async fn send(&mut self, buf: &[u8], addr: SocketAddr) -> Result<(), Error>; }
```

**後端實作**：
| Crate | 後端 | 用途 |
|---|---|---|
| `edge-nal-std` | Rust std | host sim / host prod 環 |
| `edge-nal-embassy` | Embassy async runtime | 嵌入式設備（STM32/nRF/ESP32） |
| `edge-nal-openthread` | OpenThread | Thread mesh 網路（IoT） |
| `edge-nal-tls` | rustls | HTTPS / WSS 加密 |
| 自訂 | 實作 Read/Write + UdpReceive/UdpSend | arctypon 專屬後端 |

### 1.4 Workspace 結構（模組化）
```
edge-net/
├── edge-nal/           # 核心 trait 定義（935 LOC）
├── edge-http/          # HTTP client/server
├── edge-ws/            # WebSocket
├── edge-dhcp/          # DHCP client/server
├── edge-mdns/          # mDNS responder
├── edge-captive/       # Captive portal
├── edge-raw/           # Raw IP/UDP
├── edge-nal-std/       # std 後端
├── edge-nal-embassy/   # Embassy 後端
├── edge-nal-openthread/# OpenThread 後端
└── edge-nal-tls/       # TLS 後端
```

### 1.5 Features 配置
```toml
[dependencies]
edge-net = { version = "0.16", default-features = false, features = [
    "io",           # 啟用 I/O traits
    "std",          # std 後端（host 環）
    # "embassy",    # Embassy 後端（嵌入式環）
    # "tls",        # HTTPS/WSS
    # "defmt",      # defmt 日誌（嵌入式）
] }
```

## 2. 紅線交叉檢查

| 紅線 | edge-net |
|---|---|
| 確定性 | ⚠️ **網路 I/O 本質非確定性**（封包延遲/丟失/重排）→ **core 環禁用**；擴展環狀態不參與 state_hash |
| no_std | ✅ 明確 no_std + no-alloc 設計；kernel 環可嵌入 |
| 穷尽解构 | ✅ edge-nal trait 強制實作者處理所有錯誤類型（Error enum 穷尽匹配） |
| 擴展安全 | 🎯 **capability_token 守門**：actor 須驗 token 授權具體協定（HTTP client / DHCP server / mDNS responder） |
| 授權 | ✓ MIT OR Apache-2.0 dual |
| 信任邊界 | ⚠️ 網路邊界 = 最大信任漏洞；TLS（edge-nal-tls）用於外部通訊；內部 actor 間可用明文 |

## 3. 對 arctypon 的提煉

### 3.1 三環網路政策

```rust
// kernel 環（core ring）
#![no_std]
// ❌ 禁用 edge-net（網路 I/O 破壞確定性）
// state_hash 僅涵蓋 actor 狀態轉換，不含網路事件

// host sim 環（模擬環境）
// ✅ 使用 edge-net with std feature（網路模擬）
// 但網路事件不參與 state_hash（僅記錄 capability 授權）

// host prod 環（生產環境）
// ✅ 使用 edge-net with std + tls features
// capability_token 授權具體網路操作
```

### 3.2 Capability Token 映射

```rust
#[derive(Serialize, Deserialize)]
pub enum NetworkCapability {
    HttpClient { allowed_hosts: Vec<String> },
    HttpServer { port: u16 },
    DhcpClient,
    DhcpServer { subnet: Ipv4Net },
    MdnsResponder { service_type: String },
    RawSocket { protocol: u8 },
}

pub struct CapabilityToken {
    pub network: Vec<NetworkCapability>,
    // ... other capabilities
}
```

**守門實作**：
```rust
pub async fn http_get(token: &CapabilityToken, url: &str) -> Result<Response> {
    // 1. 驗證 capability
    let allowed = token.network.iter().any(|cap| {
        matches!(cap, NetworkCapability::HttpClient { allowed_hosts } 
            if allowed_hosts.iter().any(|h| url.starts_with(h)))
    });
    if !allowed {
        return Err(Error::CapabilityDenied);
    }
    
    // 2. 執行網路操作（edge-net）
    let client = edge_http::Client::new();
    client.get(url).await
}
```

### 3.3 Actor 網路通訊範例

```rust
// Actor A：HTTP server（接收外部請求）
#[actor]
async fn http_server_actor(mut ctx: ActorContext) {
    let server = edge_http::Server::new(8080);
    loop {
        let (req, res_sender) = server.accept().await;
        // 處理請求，發送回應
        let response = handle_request(req).await;
        res_sender.send(response).await;
    }
}

// Actor B：HTTP client（呼叫外部 API）
#[actor]
async fn http_client_actor(mut ctx: ActorContext) {
    let client = edge_http::Client::new();
    let response = client.get("https://api.example.com/data").await?;
    // 處理回應，更新 actor 狀態
    ctx.update_state(State::from_response(response));
}

// Actor C：mDNS responder（服務發現）
#[actor]
async fn mdns_actor(mut ctx: ActorContext) {
    let responder = edge_mdns::Responder::new("_arctypon._tcp.local");
    responder.register_service("worker-1", 8080).await;
    loop {
        responder.respond_to_queries().await;
    }
}
```

### 3.4 與其他卡的協同

- **wasm_runtimes（wasmi）**：WASM guest 內可使用 edge-net（capability_token 驗 wasm 匯入函數）
- **capability_token**：network capability 授權具體協定（HTTP/DHCP/mDNS）
- **sansio_webrtc_rs**：edge-net 可與 Sans-I/O WebRTC 共存（不同網路層）
- **ostd_soundness**：edge-net 屬於擴展環，不進 core TCB

## 4. 採用策略

### 4.1 依賴配置

```toml
# arctypon-host/Cargo.toml（host sim / host prod 環）
[dependencies]
edge-net = { version = "0.16", default-features = false, features = ["io", "std", "tls"] }

# arctypon-embedded/Cargo.toml（嵌入式環，如 ESP32）
[dependencies]
edge-net = { version = "0.16", default-features = false, features = ["io", "embassy", "defmt"] }

# arctypon-kernel/Cargo.toml（core 環）
# ❌ 不引入 edge-net（網路 I/O 破壞確定性）
```

### 4.2 測試策略

**Capability 守門測試**：
```rust
#[test]
fn test_http_client_capability_denied() {
    let token = CapabilityToken { network: vec![] }; // 無 network capability
    let result = block_on(http_get(&token, "https://example.com"));
    assert!(matches!(result, Err(Error::CapabilityDenied)));
}

#[test]
fn test_http_client_capability_granted() {
    let token = CapabilityToken {
        network: vec![NetworkCapability::HttpClient {
            allowed_hosts: vec!["https://example.com".to_string()]
        }]
    };
    let result = block_on(http_get(&token, "https://example.com/api"));
    assert!(result.is_ok());
}
```

**網路隔離測試**：
```rust
#[test]
fn test_core_ring_no_network() {
    // kernel 環編譯期檢查：無 edge-net 依賴
    let cargo_toml = include_str!("../Cargo.toml");
    assert!(!cargo_toml.contains("edge-net"));
}
```

## 5. 候選 target_cards
1. `network_capability_token`：NetworkCapability enum + 守門邏輯
2. `edge_net_integration`：edge-net 整合層（host sim / host prod / embedded 環）
3. `actor_network_protocols`：actor 網路協定範本（HTTP server/client、mDNS responder）
4. `network_isolation_tests`：core 環無網路、capability 守門測試
5. （低優先）`edge_nal_custom_backend`：arctypon 專屬 edge-nal 後端（如 mock network for testing）

## 6. 開放問題
- edge-net 的 async runtime 依賴（embedded_io_async vs tokio vs async-std）如何與 arctypon actor runtime 整合？
- TLS 證書管理（edge-nal-tls）的 capability 模型（誰有權安裝證書？）
- mDNS 服務名稱衝突處理（多個 actor 註冊 `_arctypon._tcp.local`）
- DHCP client/server 與 host 網路堆疊的衝突（arctypon 是否應該接管 IP 配置？）
- Raw socket 的安全邊界（誰有權發送任意 IP 封包？）
- edge-net 與 sansio_webrtc_rs 的共存策略（不同網路層 or 互補？）

## 7. 參考
- crates.io edge-net 0.16.0 + edge-nal 0.7.0（2026-11-21 核實）
- github.com/sysgrok/edge-net（API + README + Cargo.toml）
- 關聯卡：rule_card_determinism／ostd_soundness／sansio_webrtc_rs／capability_token／wasm_runtimes
- 維護者：Ivan Markov（ivmarkov，前 drogue-iot / esp-idf-svc 核心貢獻者）