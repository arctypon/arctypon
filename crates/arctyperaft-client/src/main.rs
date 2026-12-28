use std::{
    io::{Read, Write},
    net::TcpStream,
    sync::{
        mpsc::{self, Receiver, Sender},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

use bevy::{
    camera::ClearColorConfig,
    prelude::*,
    window::PrimaryWindow,
};

/// 從裸機核心 COM2 解析出的最新世界狀態快照
#[derive(Debug, Clone, Default)]
struct BareMetalState {
    connected: bool,
    tick: u64,
    actor_x: u8,
    actor_y: u8,
    state_hash: String,
}

#[derive(Resource)]
struct BridgeChannel {
    state: Arc<Mutex<BareMetalState>>,
    cmd_tx: Sender<BridgeCmd>,
}

enum BridgeCmd {
    StepSim,
    PushBaseFrame,
}

#[derive(Component)]
struct FocusActorMesh;

fn main() {
    let shared_state = Arc::new(Mutex::new(BareMetalState {
        state_hash: "WAITING_CORE".into(),
        ..Default::default()
    }));
    let (cmd_tx, cmd_rx) = mpsc::channel::<BridgeCmd>();

    // 啟動背景執行緒與 QEMU 裸機核心 COM2 (127.0.0.1:4444) 通訊
    let thread_state = Arc::clone(&shared_state);
    thread::spawn(move || tcp_bridge_worker(thread_state, cmd_rx));

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Arctyperaft 3D Client // Connecting 127.0.0.1:4444...".into(),
                resolution: (1024, 680).into(),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(BridgeChannel {
            state: shared_state,
            cmd_tx,
        })
        .add_systems(Startup, setup_arctic_scene)
        .add_systems(Update, (handle_user_input, sync_bare_metal_world))
        .run();
}

/// 建置 Arctic 寒極光影 3D 沙盒舞台（16x8 地脈晶格 + 焦點 Actor 實體）
fn setup_arctic_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // 1. 攝影機（俯視等角視角，極夜深空背景 #0B0F17）
    commands.spawn((
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(Color::srgb_u8(11, 15, 23)),
            ..default()
        },
        Transform::from_xyz(7.5, 11.5, 13.5).looking_at(Vec3::new(7.5, 0.0, 3.5), Vec3::Y),
    ));

    // 2. 北極星冷白主光源
    commands.spawn((
        DirectionalLight {
            color: Color::srgb_u8(200, 230, 255),
            illuminance: 6500.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(6.0, 14.0, 8.0).looking_at(Vec3::new(7.5, 0.0, 3.5), Vec3::Y),
    ));


    // 3. 16x8 arctypelattice 地脈晶格方塊陣列
    let tile_mesh = meshes.add(Cuboid::new(0.88, 0.16, 0.88));
    let tile_mat = materials.add(StandardMaterial {
        base_color: Color::srgb_u8(19, 27, 41),
        perceptual_roughness: 0.45,
        metallic: 0.3,
        ..default()
    });

    for gz in 0..8 {
        for gx in 0..16 {
            commands.spawn((
                Mesh3d(tile_mesh.clone()),
                MeshMaterial3d(tile_mat.clone()),
                Transform::from_xyz(gx as f32, -0.08, gz as f32),
            ));
        }
    }

    // 4. 焦點 Actor 3D 實體（琥珀金 arctypum 核心方塊）
    let actor_mesh = meshes.add(Cuboid::new(0.62, 0.62, 0.62));
    let actor_mat = materials.add(StandardMaterial {
        base_color: Color::srgb_u8(251, 191, 36),
        emissive: LinearRgba::rgb(1.6, 1.1, 0.15),
        ..default()
    });

    commands.spawn((
        Mesh3d(actor_mesh),
        MeshMaterial3d(actor_mat),
        Transform::from_xyz(0.0, 0.35, 0.0),
        FocusActorMesh,
    ));
}

/// 鍵盤互動控制：
/// - [Space]：向裸機核心發送 `sim/step` 推進模擬刻
/// - [P]：向裸機核心零停機熱推送 `target/push_base.frame`
fn handle_user_input(keys: Res<ButtonInput<KeyCode>>, bridge: Res<BridgeChannel>) {
    if keys.just_pressed(KeyCode::Space) {
        let _ = bridge.cmd_tx.send(BridgeCmd::StepSim);
    }
    if keys.just_pressed(KeyCode::KeyP) {
        let _ = bridge.cmd_tx.send(BridgeCmd::PushBaseFrame);
    }
    
    
}

/// 每個 Bevy 幀同步裸機世界狀態至 3D 場景與視窗標題
fn sync_bare_metal_world(
    time: Res<Time>,
    bridge: Res<BridgeChannel>,
    mut actor_q: Query<&mut Transform, With<FocusActorMesh>>,
    mut window_q: Query<&mut Window, With<PrimaryWindow>>,
) {
    let snap = bridge.state.lock().map(|g| g.clone()).unwrap_or_default();

    if let Ok(mut tf) = actor_q.single_mut() {
        let target = Vec3::new(
            (snap.actor_x & 0x0F) as f32,
            0.35 + (time.elapsed_secs() * 2.5).sin() * 0.05,
            (snap.actor_y & 0x07) as f32,
        );
        tf.translation = tf.translation.lerp(target, (time.delta_secs() * 12.0).min(1.0));
        tf.rotate_y(time.delta_secs() * 0.8);
    }

    if let Ok(mut win) = window_q.single_mut() {
        let status = if snap.connected { "ONLINE" } else { "OFFLINE" };
        win.title = format!(
            "Arctyperaft 3D [{}] | TICK: {:06} | HASH: {} | [SPACE]=Step [P]=Push .frame",
            status, snap.tick, snap.state_hash
        );
    }
}

/// 背景 TCP 執行緒：輪詢 `127.0.0.1:4444` 並解析裸機控制台輸出
fn tcp_bridge_worker(state: Arc<Mutex<BareMetalState>>, cmd_rx: Receiver<BridgeCmd>) {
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

        let _ = stream.set_read_timeout(Some(Duration::from_millis(80)));
        if let Ok(mut g) = state.lock() {
            g.connected = true;
        }
        // 初次連線主動查詢狀態
        let _ = stream.write_all(b"system/status\n");

        loop {
            // 處理來自 Bevy 視窗的鍵盤指令
            while let Ok(cmd) = cmd_rx.try_recv() {
                match cmd {
                    BridgeCmd::StepSim => {
                        let _ = stream.write_all(b"sim/step\nsim/hash\n");
                    }
                    BridgeCmd::PushBaseFrame => {
                        if let Ok(frame_bytes) = std::fs::read("target/push_base.frame") {
                            let _ = stream.write_all(&frame_bytes);
                            let _ = stream.write_all(b"\nsystem/status\n");
                        }
                    }
                }
            }

            // 讀取裸機核心 COM2 回應並解析 tick / hash / cell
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

/// 從 `DiagShell` 輸出行中擷取 `tick=`、`hash=`、`cell=`
/// 2. 更新 parse_uart_line 以支援 state_hash= 與 0x 開頭的十六進位雜湊值：
fn parse_uart_line(line: &str, state: &Arc<Mutex<BareMetalState>>) {
    let Ok(mut g) = state.lock() else {
        return;
    };
    for token in line.split(|c: char| c.is_whitespace() || c == ',' || c == ')') {
        if let Some(val) = token.strip_prefix("tick=") {
            if let Ok(t) = val.parse::<u64>() {
                g.tick = t;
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
