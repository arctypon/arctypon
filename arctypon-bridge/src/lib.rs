//! Arctypon Native Mod for Horizon (Minecraft 26.4.1 in Rust)
//! 透過非阻塞 TCP 橋接器連線至 QEMU 裸機核心 COM2 (127.0.0.1:4444)，
//! 將磁石 (`minecraft:lodestone`) 化身為「北極星錨核 (arctyphor)」，並提供 `!arctypon` 聊天指令。

use std::{
    io::{Read, Write},
    net::TcpStream,
    sync::{
        Arc, Mutex, OnceLock,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

use mod_api::{
    self, AnalogOutputEvent, BlockPart, Flow, HasAnalogOutputEvent, Hooks, InteractionResult,
    LevelHost, LogicalSide, PlayerLoggedInEvent, Registrar, RegistrationContext, ServerChatEvent,
    ServerHost, Text, UseWithoutItemEvent,
};

#[derive(Default)]
struct Mod;

/// 北極星錨核零件：附著於 `minecraft:lodestone`（磁石），提供紅石輸出與右鍵步進控制
struct ArctyphorAnchorPart;

#[mod_api::horizon_part]
impl BlockPart for ArctyphorAnchorPart {
    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    /// 紅石比較器輸出強度 (0..=15) 直接映射裸機核心當前 `Tick % 16`
    fn analog_output(&self, _level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        let snap = ArctyponBridge::global().latest_snapshot();
        event.output = (snap.tick % 16) as i32;
    }

        /// 空手右鍵點擊磁石時：觸發裸機模擬推進 1 刻並回報最新狀態
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        if !matches!(event.click.side, mod_api::LogicalSide::Server) {
            return Some(InteractionResult::Success);
        }
        let bridge = ArctyponBridge::global();
        bridge.request_step();
        let snap = bridge.latest_snapshot();
        let msg = format!(
            "[Arctyphor {}] TICK: {:06} | Actor: ({}, {}) | HASH: {}",
            if snap.connected { "ONLINE" } else { "OFFLINE" },
            snap.tick,
            snap.actor_x,
            snap.actor_y,
            snap.state_hash
        );
        if let Some(player) = host.player(event.click.player) {
            let _ = player.tell(host, Text::literal(msg));
        }
        Some(InteractionResult::Success)
    }

}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// 註冊階段：將北極星錨核行為綁定至 `minecraft:lodestone`
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let lodestone = r.block_key("minecraft:lodestone");
        r.block_part(lodestone, ArctyphorAnchorPart);
    }

    /// 玩家登入世界時：啟動背景 COM2 橋接執行緒並歡迎提示
    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        let bridge = ArctyponBridge::global();
        bridge.request_query();
        let snap = bridge.latest_snapshot();

        let status = if snap.connected { "ONLINE" } else { "SYNCING" };
        let line = format!(
            "[Arctypon Core: {}] Welcome, {}! | TICK: {:06} | HASH: {} (Type '!arctypon' for commands)",
            status, event.name, snap.tick, snap.state_hash
        );

        if let Some(player) = host.player(event.player) {
            let _ = player.tell(host, Text::literal(line));
        }
    }

    /// 攔截 `!arctypon` 聊天指令，直接在遊戲內操控裸機核心
    fn server_chat(&self, _host: &mut dyn ServerHost, event: &mut ServerChatEvent<'_>) -> Flow {
        let raw = event.raw_text.trim();
        if !raw.starts_with("!arctypon") {
            return Flow::Continue;
        }

        let bridge = ArctyponBridge::global();
        let arg = raw.strip_prefix("!arctypon").unwrap_or("").trim();

        match arg {
            "step" => {
                bridge.request_step();
                let snap = bridge.latest_snapshot();
                event.replies.push(Text::literal(format!(
                    "[Arctypon] Sent sim/step -> TICK: {:06} | HASH: {}",
                    snap.tick, snap.state_hash
                )));
            }
            "push" => {
                let frame_path = "../target/push_base.frame";
                bridge.request_push_frame(frame_path);
                event.replies.push(Text::literal(format!(
                    "[Arctypon] Hot-pushed '{}' to COM2 :4444",
                    frame_path
                )));
            }
            "" | "status" => {
                bridge.request_query();
                let snap = bridge.latest_snapshot();
                let status = if snap.connected { "ONLINE" } else { "OFFLINE" };
                event.replies.push(Text::literal(format!(
                    "[Arctypon {}] TICK: {:06} | Actors: {} ({}, {}) | Packs: {}/8 | HASH: {}",
                    status,
                    snap.tick,
                    snap.actor_count,
                    snap.actor_x,
                    snap.actor_y,
                    snap.datapack_count,
                    snap.state_hash
                )));
            }
            _ => {
                event.replies.push(Text::literal(
                    "[Arctypon] Usage: !arctypon [status | step | push] (or right-click a Lodestone)",
                ));
            }
        }

        Flow::Cancel
    }
}

/// 從 Arctypon 裸機核心 COM2 (127.0.0.1:4444) 解析出的即時世界狀態快照
#[derive(Debug, Clone, Default)]
pub struct BareMetalSnapshot {
    pub connected: bool,
    pub tick: u64,
    pub actor_count: u32,
    pub datapack_count: u32,
    pub actor_x: u8,
    pub actor_y: u8,
    pub state_hash: String,
}

/// 遊戲主執行緒發往背景 TCP 執行緒的非阻塞指令
#[derive(Debug, Clone)]
pub enum BridgeCommand {
    /// 查詢最新世界狀態 (`system/status`)
    QueryStatus,
    /// 推進裸機模擬刻 1 步 (`sim/step` + `sim/hash`)
    StepSim,
    /// 零停機熱推送離線編譯好的 `.frame` 資產包
    PushFrameFile(String),
}

/// 全局單例橋接器控制器（供 Horizon Server/Client Hook 零等待讀取與下發指令）
pub struct ArctyponBridge {
    snapshot: Arc<Mutex<BareMetalSnapshot>>,
    cmd_tx: Sender<BridgeCommand>,
}

static BRIDGE_INSTANCE: OnceLock<ArctyponBridge> = OnceLock::new();

impl ArctyponBridge {
    /// 取得或初始化全局 TCP 橋接執行緒（冪等呼叫，安全執行多次）
    pub fn global() -> &'static Self {
        BRIDGE_INSTANCE.get_or_init(|| {
            let snapshot = Arc::new(Mutex::new(BareMetalSnapshot {
                state_hash: "WAITING_CORE".to_string(),
                ..Default::default()
            }));
            let (cmd_tx, cmd_rx) = mpsc::channel::<BridgeCommand>();

            let worker_snap = Arc::clone(&snapshot);
            thread::Builder::new()
                .name("arctypon-com2-bridge".into())
                .spawn(move || tcp_bridge_worker(worker_snap, cmd_rx))
                .expect("failed to spawn arctypon TCP bridge thread");

            Self { snapshot, cmd_tx }
        })
    }

    /// 讀取當前最新的裸機世界狀態快照（非阻塞）
    pub fn latest_snapshot(&self) -> BareMetalSnapshot {
        self.snapshot
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    /// 請求查詢最新狀態
    pub fn request_query(&self) {
        let _ = self.cmd_tx.send(BridgeCommand::QueryStatus);
    }

    /// 請求裸機核心推進 1 個確定性模擬刻（Tick）
    pub fn request_step(&self) {
        let _ = self.cmd_tx.send(BridgeCommand::StepSim);
    }

    /// 請求裸機核心零停機熱掛載指定路徑的 `.frame` 資產包
    pub fn request_push_frame(&self, frame_path: impl Into<String>) {
        let _ = self
            .cmd_tx
            .send(BridgeCommand::PushFrameFile(frame_path.into()));
    }
}

/// 背景 TCP 工作執行緒：自動重連 `127.0.0.1:4444` 並與裸機 `UartMux` 雙向通訊
fn tcp_bridge_worker(state: Arc<Mutex<BareMetalSnapshot>>, cmd_rx: Receiver<BridgeCommand>) {
    let mut rx_buf = [0u8; 2048];
    let mut line_acc = String::new();

    loop {
        let Ok(mut stream) = TcpStream::connect("127.0.0.1:4444") else {
            if let Ok(mut g) = state.lock() {
                g.connected = false;
            }
            thread::sleep(Duration::from_millis(500));
            continue;
        };

        let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
        if let Ok(mut g) = state.lock() {
            g.connected = true;
        }
        let _ = stream.write_all(b"system/status\n");

        loop {
            while let Ok(cmd) = cmd_rx.try_recv() {
                match cmd {
                    BridgeCommand::QueryStatus => {
                        let _ = stream.write_all(b"system/status\n");
                    }
                    BridgeCommand::StepSim => {
                        let _ = stream.write_all(b"sim/step\nsim/hash\n");
                    }
                    BridgeCommand::PushFrameFile(path) => {
                        if let Ok(frame_bytes) = std::fs::read(&path) {
                            let _ = stream.write_all(&frame_bytes);
                            let _ = stream.write_all(b"\nsystem/status\n");
                        }
                    }
                }
            }

            match stream.read(&mut rx_buf) {
                Ok(0) => break,
                Ok(n) => {
                    line_acc.push_str(&String::from_utf8_lossy(&rx_buf[..n]));
                    while let Some(pos) = line_acc.find('\n') {
                        let line = line_acc[..pos].trim().to_string();
                        line_acc.drain(..=pos);
                        parse_uart_line(&line, &state);
                    }
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(_) => break,
            }
        }
    }
}

/// 解析裸機 `DiagShell` 輸出的 `tick=`、`actors=`、`datapacks=`、`state_hash=`、`CellId(...)`
fn parse_uart_line(line: &str, state: &Arc<Mutex<BareMetalSnapshot>>) {
    let Ok(mut g) = state.lock() else {
        return;
    };
    for token in line.split(|c: char| c.is_whitespace() || c == ',' || c == ')') {
        if let Some(val) = token.strip_prefix("tick=") {
            if let Ok(t) = val.parse::<u64>() {
                g.tick = t;
            }
        } else if let Some(val) = token.strip_prefix("actors=") {
            if let Ok(a) = val.parse::<u32>() {
                g.actor_count = a;
            }
        } else if let Some(val) = token.strip_prefix("datapacks=") {
            if let Ok(d) = val.parse::<u32>() {
g.datapack_count = d;
}
} else if let Some(val) = token
.strip_prefix("state_hash=")
.or_else(|| token.strip_prefix("hash="))
{
g.state_hash = val.to_string();
} else if (token.starts_with("0x") || token.starts_with("0X")) && token.len() >= 10 {
g.state_hash = token.to_string();
} else if let Some(val) = token.strip_prefix("CellId(") {
if let Ok(cell) = val.parse::<u32>() {
g.actor_x = (cell & 0x0F) as u8;
g.actor_y = ((cell >> 4) & 0x07) as u8;
}
}
}
}