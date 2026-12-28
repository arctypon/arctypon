//! 核心 UEFI GOP Framebuffer 安全 MMIO 映射與 HUD 更新任務（零 `unsafe`、零堆積）。

#![forbid(unsafe_code)]

use arctypon_hud::{DirtyTracker, HudRenderer, HudSnapshot, SoftwareCanvas};
use arctypon_sim::SimKernelHost;
use ostd::{boot::boot_info, io::IoMem, mm::VmIo, sync::SpinLock};

/// 預設支援的最大離線合成緩衝解析度（800x600x4B ≈ 1.83 MB，位於 BSS 零堆積）。
pub const MAX_HUD_WIDTH: usize = 800;
/// 預設支援的最大離線合成緩衝高度。
pub const MAX_HUD_HEIGHT: usize = 600;

/// 靜態 BSS 合成畫布（使用 OSTD `SpinLock` 保護，全程 0 行 `unsafe`）。
static SHADOW_FB: SpinLock<[u32; MAX_HUD_WIDTH * MAX_HUD_HEIGHT]> =
    SpinLock::new([0; MAX_HUD_WIDTH * MAX_HUD_HEIGHT]);

/// 核心圖形 HUD 控制器，持有 OSTD 安全 `IoMem` 映射與無狀態渲染器。
pub struct KernelHud {
    fb_iomem: IoMem,
    width: u32,
    height: u32,
    gop_stride_pixels: u32,
    bytes_per_pixel: u32,
    renderer: HudRenderer,
    dirty: DirtyTracker,
}

impl KernelHud {
    /// 從 `ostd::boot::boot_info()` 初始化 UEFI GOP Linear Framebuffer。
    pub fn try_init() -> Option<Self> {
        let fb = boot_info().framebuffer_arg?;
        ostd::prelude::println!(
            "arctypon: GOP framebuffer_arg = addr={:#x}, {}x{}, bpp={}",
            fb.address,
            fb.width,
            fb.height,
            fb.bpp
        );
        if fb.address == 0 || fb.width == 0 || fb.height == 0 {
            return None;
        }

        let bpp = (fb.bpp as u32).div_ceil(8);
        if bpp != 4 {
            return None;
        }

        let raw_width = fb.width as u32;
        let raw_height = fb.height as u32;
        let width = raw_width.min(MAX_HUD_WIDTH as u32);
        let height = raw_height.min(MAX_HUD_HEIGHT as u32);

        let line_bytes = (raw_width as usize).checked_mul(bpp as usize)?;
        let total_bytes = line_bytes.checked_mul(height as usize)?;
        let paddr_end = fb.address.checked_add(total_bytes)?;

        let fb_iomem = IoMem::acquire(fb.address..paddr_end).ok()?;

        Some(Self {
            fb_iomem,
            width,
            height,
            gop_stride_pixels: raw_width,
            bytes_per_pixel: bpp,
            renderer: HudRenderer::new(),
            dirty: DirtyTracker::new(),
        })
    }

    /// 根據最新模擬快照更新畫面，僅將變更的髒矩形寫入 MMIO `IoMem`。
    pub fn update(&mut self, snapshot: &HudSnapshot) {
        if let Some(mut buf) = SHADOW_FB.try_lock() {
            self.present(snapshot, &mut *buf);
        }
    }

    /// 內部合成並刷寫髒矩形至 GOP MMIO。
    fn present(&mut self, snapshot: &HudSnapshot, shadow_buf: &mut [u32]) {
        let Some(mut canvas) = SoftwareCanvas::new(shadow_buf, self.width, self.height, self.width)
        else {
            return;
        };

        self.renderer.render(&mut canvas, snapshot, &mut self.dirty);

        for rect in self.dirty.as_slice() {
            for y in rect.y..rect.bottom() {
                let row_byte_offset = (y as usize)
                    * (self.gop_stride_pixels as usize)
                    * (self.bytes_per_pixel as usize);
                for x in rect.x..rect.right() {
                    if let Some(px) = canvas.pixel_at(x, y) {
                        let offset = row_byte_offset + (x as usize) * 4;
                        let _ = self.fb_iomem.write_val(offset, &px);
                    }
                }
            }
        }
    }
}

/// 從 `SimKernelHost` 唯讀狀態建立確定性 `HudSnapshot`（零配置、純整數運算）。
pub fn snapshot_from_host(host: &SimKernelHost<'_>) -> HudSnapshot {
    let actor_count = host.state.actors.len() as u32;
    let (focus_actor_x, focus_actor_y) =
        if let Some(first_actor) = host.state.actors.values().next() {
            let cell = first_actor.pos.0 as u32;
            ((cell & 0x0F) as u8, ((cell >> 4) & 0x07) as u8)
        } else {
            (0, 0)
        };

    HudSnapshot {
        tick: host.state.tick,
        actor_count,
        datapack_count: host.datapacks.len() as u32,
        state_hash: host.state.state_hash(),
        focus_actor_x,
        focus_actor_y,
    }
}
