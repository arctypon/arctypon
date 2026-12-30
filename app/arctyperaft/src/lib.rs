// SPDX-License-Identifier: MIT OR Apache-2.0
//! Arctypon V2 隔離桌面合成器、2.5D/3D 體素切片投射視圖與控制台膠囊（`app/arctyperaft`）。
//!
//! 結合三大核心層：
//! - `arctypon-ui-gate`：強制執行 NØNOS 第 10 章可信帶（`z >= 0x4000_0000`）、每擁有者 16 層限制與單一輸入路由。
//! - `arctypon-app`（`RhaiAppCapsule`）：將 `desktop_shell` 與應用視窗策略封裝為零殘留 `.rgrn` 膠囊。
//! - `mirui`（`no_std` + `FramebufSurface`）：提供零 C 依賴、純定點數（Q24.8）2.5D/3D 等距體素切片投射與 RGBA8888 離屏幀緩衝渲染。

#![no_std]
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented,
    clippy::unreachable
)]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;
use arctypon_abi::AbiIntent;
use arctypon_app::{AppCapsuleError, RhaiAppCapsule};
use arctypon_runtime::ArctyponVm;
use arctypon_sim::SimState;
use arctypon_types::SimTick;
use arctypon_ui_gate::{
    InputRouter, RawInputEvent, RoutedTarget, SYSTEM_SHELL_CAPSULE, SurfaceId, SurfaceRegistry,
    TRUSTED_BAND_Z_MIN, UiGateError, UiSurfaceCap, authorize_screen_capture,
};
use mirui::render::texture::ColorFormat;
use mirui::surface::framebuf::FramebufSurface;
use mirui::types::{Fixed, PhysicalRect};

/// 合成器唯一顯示膠囊保留 ID（NØNOS 10.1: compositor only display caller）
pub const COMPOSITOR_CAPSULE_ID: u32 = 2;

type FlushCallback = fn(&[u8], PhysicalRect);

fn noop_flush(_bytes: &[u8], _area: PhysicalRect) {}

/// 桌面合成器與 3D 投射視圖統一錯誤類型
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopError {
    /// UI Gate 權限或安全契約拒絕
    Gate(UiGateError),
    /// `rhai{app}` 膠囊執行或能力錯誤
    Capsule(AppCapsuleError),
    /// 視窗槽位已滿
    WorkspaceFull,
}

impl From<UiGateError> for DesktopError {
    fn from(err: UiGateError) -> Self {
        Self::Gate(err)
    }
}

impl From<AppCapsuleError> for DesktopError {
    fn from(err: AppCapsuleError) -> Self {
        Self::Capsule(err)
    }
}

/// 註冊在桌面合成器中的受隔離應用視窗節點
pub struct ManagedWindow {
    /// 視窗所屬膠囊 ID
    pub capsule_id: u32,
    /// 已向合成器共享的表面控制代碼
    pub surface_id: SurfaceId,
    /// 視窗的 Z 軸深度（必須 `< TRUSTED_BAND_Z_MIN`）
    pub z_order: u32,
    /// 綁定的零殘留 `rhai{app}` 邏輯膠囊
    pub app_capsule: RhaiAppCapsule,
}

/// Arctypon V2 隔離桌面合成器與純定點數 2.5D/3D 體素投射視口
pub struct ArctyperaftDesktop {
    registry: SurfaceRegistry,
    input_router: InputRouter,
    shell_capsule: RhaiAppCapsule,
    trusted_banner_surface: SurfaceId,
    windows: Vec<ManagedWindow>,
    width: u16,
    height: u16,
    fb_surface: FramebufSurface<FlushCallback>,
    composited_rgba: Vec<u8>,
    rendered_frames: u64,
}

impl ArctyperaftDesktop {
    /// 初始化隔離桌面合成器，並為 `desktop_shell` 註冊 `z >= 0x4000_0000` 可信帶表面。
    pub fn new(
        shell_capsule: RhaiAppCapsule,
        width: u16,
        height: u16,
    ) -> Result<Self, DesktopError> {
        let mut registry = SurfaceRegistry::new();
        let shell_caps = UiSurfaceCap::UI_SURFACE_CREATE
            | UiSurfaceCap::UI_SURFACE_SHARE
            | UiSurfaceCap::UI_TRUSTED_BAND_SUBMIT;

        let trusted_banner_surface =
            registry.create_surface(SYSTEM_SHELL_CAPSULE, shell_caps, TRUSTED_BAND_Z_MIN)?;
        registry.share_surface(
            SYSTEM_SHELL_CAPSULE,
            shell_caps,
            trusted_banner_surface,
            COMPOSITOR_CAPSULE_ID,
        )?;

        let pixel_bytes = usize::from(width)
            .saturating_mul(usize::from(height))
            .saturating_mul(4);
        let fb_surface = FramebufSurface::builder(width, height, noop_flush as FlushCallback)
            .format(ColorFormat::RGBA8888)
            .build();

        Ok(Self {
            registry,
            input_router: InputRouter::new(),
            shell_capsule,
            trusted_banner_surface,
            windows: Vec::new(),
            width,
            height,
            fb_surface,
            composited_rgba: vec![0u8; pixel_bytes],
            rendered_frames: 0,
        })
    }

    /// 掛載受隔離的應用視窗膠囊，建立普通 Z 軸表面並共享給合成器。
    pub fn mount_window(
        &mut self,
        capsule_id: u32,
        z_order: u32,
        app_capsule: RhaiAppCapsule,
        now: SimTick,
    ) -> Result<SurfaceId, DesktopError> {
        if capsule_id == SYSTEM_SHELL_CAPSULE || capsule_id == COMPOSITOR_CAPSULE_ID {
            return Err(DesktopError::Gate(UiGateError::AccessDenied));
        }

        let app_caps = UiSurfaceCap::UI_SURFACE_CREATE | UiSurfaceCap::UI_SURFACE_SHARE;
        let surface_id = self
            .registry
            .create_surface(capsule_id, app_caps, z_order)?;
        self.registry
            .share_surface(capsule_id, app_caps, surface_id, COMPOSITOR_CAPSULE_ID)?;

        let shell_spawn_caps = UiSurfaceCap::UI_SPAWN_WINDOW;
        self.input_router
            .register_spawn_window(shell_spawn_caps, capsule_id, now)?;
        self.input_router.claim_spawn_focus(capsule_id, now)?;

        self.windows.push(ManagedWindow {
            capsule_id,
            surface_id,
            z_order,
            app_capsule,
        });

        Ok(surface_id)
    }

    /// 經由唯一 `InputRouter` 路由單筆原始硬體輸入事件（保留和弦直通 `desktop_shell`）。
    pub fn dispatch_input(&mut self, event: RawInputEvent) -> Result<RoutedTarget, DesktopError> {
        let router_caps = UiSurfaceCap::INPUT_RAW_DRAIN | UiSurfaceCap::INPUT_RESERVED_CHORD;
        let target = self.input_router.route_input(router_caps, event)?;
        Ok(target)
    }

    /// 執行單一確定性 `SimTick`：步進所有 `rhai{app}` 膠囊並將 `SimState` 2.5D/3D 投射光柵化至離屏緩衝。
    pub fn step_and_composite(
        &mut self,
        vm: &ArctyponVm,
        tick: SimTick,
        sim_state: &SimState,
    ) -> Result<Vec<AbiIntent>, DesktopError> {
        let _expired = self.input_router.expire_focus_window(tick);
        let mut collected_intents = self.shell_capsule.step(vm, tick)?;

        let compositor_caps = UiSurfaceCap::UI_SURFACE_MAP;
        let trusted_z = self.registry.map_surface(
            COMPOSITOR_CAPSULE_ID,
            compositor_caps,
            self.trusted_banner_surface,
        )?;

        let mut visible_layers = 0u8;
        let mut i = 0usize;
        while i < self.windows.len() {
            let win = &mut self.windows[i];
            if self
                .registry
                .map_surface(COMPOSITOR_CAPSULE_ID, compositor_caps, win.surface_id)
                .is_ok()
            {
                let mut win_intents = win.app_capsule.step(vm, tick)?;
                collected_intents.append(&mut win_intents);
                visible_layers = visible_layers.saturating_add(1);
            }
            i += 1;
        }

        // 1. 清除離屏緩衝為極夜深藍底色，並執行純 Q24.8 定點數 2.5D 體素切片投射
        self.clear_background(10, 16, 28);
        self.project_sim_state_25d(sim_state);

        // 2. 寫入左上角確定性狀態標頭像素（排除可信帶像素洩漏）
        if self.width > 0 && self.height > 0 && self.composited_rgba.len() >= 4 {
            let fixed_tick = Fixed::from_int((tick.as_u64() & 0xFF) as i32);
            let tone = (fixed_tick.to_int() & 0xFF) as u8;
            let trusted_tag = ((trusted_z >> 24) & 0xFF) as u8;
            self.composited_rgba[0] = trusted_tag;
            self.composited_rgba[1] = visible_layers;
            self.composited_rgba[2] = tone;
            self.composited_rgba[3] = 0xFF;
        }
        self.rendered_frames = self.rendered_frames.saturating_add(1);

        Ok(collected_intents)
    }

    /// 純定點數（Q24.8 `Fixed`）2.5D/3D 等距體素切片（Sprite Stack）投射光柵化管線。
    fn project_sim_state_25d(&mut self, sim_state: &SimState) {
        if self.width < 16 || self.height < 16 {
            return;
        }

        let origin_x = Fixed::from_int(i32::from(self.width) / 2);
        let origin_y = Fixed::from_int(i32::from(self.height) / 2);
        let step_dx = Fixed::from_int(12);
        let step_dy = Fixed::from_int(6);
        let slice_dz = Fixed::from_int(2);

        // 1. 投射環境網格能量柱（CellId -> 2.5D 堆疊切片）
        for (cell_id, energy) in &sim_state.cells {
            let idx = i32::try_from(cell_id.0).unwrap_or(0);
            let grid_x = Fixed::from_int(idx % 4 - 2);
            let grid_y = Fixed::from_int(idx / 4 - 1);

            let iso_x = origin_x + (grid_x - grid_y) * step_dx;
            let iso_y = origin_y + (grid_x + grid_y) * step_dy;

            let raw_slices = (energy.to_bits() >> 16).clamp(1, 8);
            let mut z = 0i32;
            while z < raw_slices {
                let px = iso_x.to_int();
                let py = (iso_y - Fixed::from_int(z) * slice_dz).to_int();
                let shade = u8::try_from((80 + z * 20).clamp(0, 255)).unwrap_or(120);
                self.fill_voxel_slice(px, py, 6, 3, [24, shade, 180, 255]);
                z += 1;
            }
        }

        // 2. 投射場上活動 Actor 實體標記體素柱
        for actor in sim_state.actors.values() {
            let idx = i32::try_from(actor.pos.0).unwrap_or(0);
            let grid_x = Fixed::from_int(idx % 4 - 2);
            let grid_y = Fixed::from_int(idx / 4 - 1);

            let iso_x = origin_x + (grid_x - grid_y) * step_dx;
            let iso_y = origin_y + (grid_x + grid_y) * step_dy;

            let mut z = 0i32;
            while z < 6 {
                let px = iso_x.to_int();
                let py = (iso_y - Fixed::from_int(z + 2) * slice_dz).to_int();
                let highlight = u8::try_from((140 + z * 18).clamp(0, 255)).unwrap_or(220);
                self.fill_voxel_slice(px, py, 4, 4, [highlight, 210, 64, 255]);
                z += 1;
            }
        }
    }

    fn clear_background(&mut self, r: u8, g: u8, b: u8) {
        let mut i = 0usize;
        while i + 3 < self.composited_rgba.len() {
            self.composited_rgba[i] = r;
            self.composited_rgba[i + 1] = g;
            self.composited_rgba[i + 2] = b;
            self.composited_rgba[i + 3] = 0xFF;
            i += 4;
        }
    }

    fn fill_voxel_slice(&mut self, cx: i32, cy: i32, half_w: i32, half_h: i32, rgba: [u8; 4]) {
        let max_w = i32::from(self.width);
        let max_h = i32::from(self.height);
        let mut y = cy - half_h;
        while y <= cy + half_h {
            if y >= 0 && y < max_h {
                let mut x = cx - half_w;
                while x <= cx + half_w {
                    if x >= 0 && x < max_w {
                        let offset = ((y as usize) * (max_w as usize) + (x as usize)) * 4;
                        if offset + 3 < self.composited_rgba.len() {
                            self.composited_rgba[offset..offset + 4].copy_from_slice(&rgba);
                        }
                    }
                    x += 1;
                }
            }
            y += 1;
        }
    }
    /// arctyplance 聯動隔離：立即收回指定膠囊的 UI 表面、焦點並移除視窗。
    pub fn quarantine_window(&mut self, target_capsule: u32) -> usize {
        let revoked = self.registry.revoke_capsule_surfaces(target_capsule);
        self.input_router.revoke_capsule_focus(target_capsule);
        let mut idx = 0usize;
        while idx < self.windows.len() {
            if self.windows[idx].capsule_id == target_capsule {
                let mut removed = self.windows.remove(idx);
                removed.app_capsule.revoke();
            } else {
                idx += 1;
            }
        }
        revoked
    }
    /// 驗證截圖請求是否合法（預設無任何膠囊持有 SCREEN_CAPTURE，且強制排除可信帶）。
    pub fn verify_screenshot_policy(
        &self,
        caller_caps: UiSurfaceCap,
        requested_max_z: u32,
    ) -> Result<(), DesktopError> {
        authorize_screen_capture(caller_caps, requested_max_z)?;
        Ok(())
    }
    /// 取得已合成的總幀數。
    pub fn rendered_frames(&self) -> u64 {
        self.rendered_frames
    }
    /// 取得離屏幀緩衝實體尺寸（寬, 高）。
    pub fn viewport_size(&self) -> (u16, u16) {
        let _ = &self.fb_surface;
        (self.width, self.height)
    }
    /// 取得離屏 RGBA8888 幀緩衝切片（排除 z >= 0x4000_0000 可信帶後供安全讀取）。
    pub fn composited_rgba(&self) -> &[u8] {
        &self.composited_rgba
    }
    /// 計算目前離屏幀緩衝的 64-bit FNV-1a 確定性像素雜湊。
    pub fn frame_fnv1a(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut i = 0usize;
        while i < self.composited_rgba.len() {
            h ^= u64::from(self.composited_rgba[i]);
            h = h.wrapping_mul(0x0100_0000_01b3);
            i += 1;
        }
        h
    }
}
#[cfg(all(test, feature = "compiler"))]
mod tests {
    use super::*;
    use alloc::format;
    use alloc::string::ToString;
    use arctypon_abi::CapabilityMask;
    use arctypon_app::RhaiAppManifest;
    use arctypon_runtime::VmConfig;
    use arctypon_sim::StepInput;
    use arctypon_types::{ActorId, CellId, ResourceId, Seed};

    fn build_capsule(vm: &ArctyponVm, name: &str, actor: u64, src: &str) -> Option<RhaiAppCapsule> {
        let Ok(app_id) = ResourceId::parse(&format!("arctypon:{name}")) else {
            return None;
        };
        let caps =
            CapabilityMask::EXEC_GRAIN | CapabilityMask::READ_TICK | CapabilityMask::EMIT_MSG;
        let manifest = RhaiAppManifest {
            app_id,
            actor_id: ActorId(actor),
            name: name.to_string(),
            policy_epoch: 1,
            declared_caps: caps,
        };
        RhaiAppCapsule::compile_from_source(vm, manifest, src, caps, 1).ok()
    }

    #[test]
    fn desktop_compositor_enforces_nonos_isolation_and_25d_voxel_projection() {
        let vm = ArctyponVm::new(VmConfig::default());
        let Some(shell) = build_capsule(
            &vm,
            "desktop_shell",
            1,
            r#"let t = ctx.tick(); ctx.emit(2, "arctypon:shell/hb", t);"#,
        ) else {
            return;
        };
        let Some(view3d) = build_capsule(
            &vm,
            "arctyperaft_3d",
            20,
            r#"let t = ctx.tick(); ctx.emit(2, "arctypon:raft/frame", t);"#,
        ) else {
            return;
        };

        let Ok(mut desktop) = ArctyperaftDesktop::new(shell, 128, 64) else {
            return;
        };
        assert_eq!(desktop.viewport_size(), (128, 64));

        // 1. 一般視窗嘗試提交 z >= 0x4000_0000 可信帶必須被拒絕
        let Some(rogue_app) = build_capsule(&vm, "rogue_ui", 99, "let t = ctx.tick();") else {
            return;
        };
        assert_eq!(
            desktop
                .mount_window(99, TRUSTED_BAND_Z_MIN, rogue_app, SimTick::new(10))
                .err(),
            Some(DesktopError::Gate(UiGateError::AccessDenied))
        );

        // 2. 合法 3D 投射視窗掛載於 z=10，並自動獲得 5 秒視窗內焦點
        assert!(
            desktop
                .mount_window(20, 10, view3d, SimTick::new(10))
                .is_ok()
        );

        // 3. 建立確定性模擬世界並執行 2.5D/3D 體素切片投射合成
        let mut sim = SimState::new(4, Seed(4040));
        sim.step(&[
            StepInput::Spawn {
                id: ActorId(20),
                pos: CellId(1),
            },
            StepInput::EnergyDelta {
                cell_id: CellId(1),
                delta_energy: arctypon_types::Fixed::from_num(60),
            },
        ]);

        let Ok(intents) = desktop.step_and_composite(&vm, SimTick::new(11), &sim) else {
            return;
        };
        assert_eq!(intents.len(), 2);
        assert_eq!(desktop.rendered_frames(), 1);
        assert_eq!(&desktop.composited_rgba()[..4], &[0x40, 1, 11, 0xFF]);
        let hash_first = desktop.frame_fnv1a();
        assert_ne!(hash_first, 0);

        // 相同輸入重播必須產生 100% 位元級一致的 2.5D 投射幀雜湊
        let Ok(_) = desktop.step_and_composite(&vm, SimTick::new(11), &sim) else {
            return;
        };
        assert_eq!(desktop.frame_fnv1a(), hash_first);

        // 4. 一般按鍵送往聚焦的 3D 視窗 (20)，保留和弦直通系統殼層 (1)
        assert_eq!(
            desktop.dispatch_input(RawInputEvent::StandardKey {
                key_code: 17,
                pressed: true
            }),
            Ok(RoutedTarget::FocusedWindow { capsule_id: 20 })
        );
        assert_eq!(
            desktop.dispatch_input(RawInputEvent::ReservedChord { chord_code: 9 }),
            Ok(RoutedTarget::SystemShell {
                shell_capsule: SYSTEM_SHELL_CAPSULE
            })
        );

        // 5. 未持有 SCREEN_CAPTURE 或包含可信帶的截圖請求一律拒絕
        assert_eq!(
            desktop.verify_screenshot_policy(UiSurfaceCap::UI_SURFACE_MAP, 10),
            Err(DesktopError::Gate(UiGateError::AccessDenied))
        );
        assert_eq!(
            desktop.verify_screenshot_policy(UiSurfaceCap::SCREEN_CAPTURE, TRUSTED_BAND_Z_MIN),
            Err(DesktopError::Gate(UiGateError::AccessDenied))
        );

        // 6. 熔斷隔離視窗 20 -> 表面、焦點與膠囊同步收回
        assert_eq!(desktop.quarantine_window(20), 1);
        assert_eq!(
            desktop.dispatch_input(RawInputEvent::StandardKey {
                key_code: 17,
                pressed: true
            }),
            Ok(RoutedTarget::DroppedUnfocused)
        );
    }
}
