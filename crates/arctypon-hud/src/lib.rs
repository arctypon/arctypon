//! Arctypon 裸機圖形 HUD 引擎（純 `#![no_std]`、零堆積 `no alloc`、零浮點 Zero-FPU、零 `unsafe`）。

#![no_std]
#![forbid(unsafe_code)]

use core::fmt::Write as _;

/// Q24.8 定點數（24 位元整數部分，8 位元小數部分），完全避免 FPU / XMM 暫存器。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Q24_8(pub i32);

impl Q24_8 {
    /// 定點數 `0.0`。
    pub const ZERO: Self = Self(0);
    /// 定點數 `1.0`。
    pub const ONE: Self = Self(1 << 8);

    /// 從整數建立 Q24.8 定點數。
    #[inline]
    pub const fn from_int(v: i32) -> Self {
        Self(v << 8)
    }

    /// 向下取整轉換回整數。
    #[inline]
    pub const fn to_int_floor(self) -> i32 {
        self.0 >> 8
    }

    /// 定點數乘法（以 `i64` 中間值防止溢位）。
    #[inline]
    pub const fn mul(self, rhs: Self) -> Self {
        let prod = (self.0 as i64) * (rhs.0 as i64);
        Self((prod >> 8) as i32)
    }
}

/// 畫面像素矩形區域（單位：像素）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    /// 左上角 X 座標。
    pub x: u32,
    /// 左上角 Y 座標。
    pub y: u32,
    /// 矩形寬度（像素）。
    pub w: u32,
    /// 矩形高度（像素）。
    pub h: u32,
}

impl Rect {
    /// 空矩形常數。
    pub const EMPTY: Self = Self {
        x: 0,
        y: 0,
        w: 0,
        h: 0,
    };

    /// 建立指定座標與尺寸的矩形。
    #[inline]
    pub const fn new(x: u32, y: u32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }

    /// 檢查矩形面積是否為零。
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    /// 取得右邊界 X 座標（不含）。
    #[inline]
    pub const fn right(&self) -> u32 {
        self.x.saturating_add(self.w)
    }

    /// 取得下邊界 Y 座標（不含）。
    #[inline]
    pub const fn bottom(&self) -> u32 {
        self.y.saturating_add(self.h)
    }

    /// 計算兩個矩形的最小聯集包圍盒。
    #[inline]
    pub const fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let x1 = if self.x < other.x { self.x } else { other.x };
        let y1 = if self.y < other.y { self.y } else { other.y };
        let r1 = self.right();
        let r2 = other.right();
        let b1 = self.bottom();
        let b2 = other.bottom();
        let x2 = if r1 > r2 { r1 } else { r2 };
        let y2 = if b1 > b2 { b1 } else { b2 };
        Self {
            x: x1,
            y: y1,
            w: x2.saturating_sub(x1),
            h: y2.saturating_sub(y1),
        }
    }

    /// 裁切至畫面邊界內。
    #[inline]
    pub const fn clamp_to_bounds(self, max_w: u32, max_h: u32) -> Self {
        if self.x >= max_w || self.y >= max_h || self.is_empty() {
            return Self::EMPTY;
        }
        let w = if self.right() > max_w {
            max_w - self.x
        } else {
            self.w
        };
        let h = if self.bottom() > max_h {
            max_h - self.y
        } else {
            self.h
        };
        Self {
            x: self.x,
            y: self.y,
            w,
            h,
        }
    }
}

/// 髒矩形追蹤器的最大固定容量（零堆積配置）。
pub const MAX_DIRTY_RECTS: usize = 16;

/// 固定容量髒矩形追蹤器，超出容量時自動合併最後一槽。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirtyTracker {
    rects: [Rect; MAX_DIRTY_RECTS],
    count: usize,
}

impl Default for DirtyTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl DirtyTracker {
    /// 建立空的髒矩形追蹤器。
    pub const fn new() -> Self {
        Self {
            rects: [Rect::EMPTY; MAX_DIRTY_RECTS],
            count: 0,
        }
    }

    /// 清空所有髒矩形紀錄。
    pub fn clear(&mut self) {
        self.count = 0;
    }

    /// 新增一個需要重繪的矩形區域。
    pub fn push(&mut self, rect: Rect) {
        if rect.is_empty() {
            return;
        }
        if self.count < MAX_DIRTY_RECTS {
            self.rects[self.count] = rect;
            self.count += 1;
        } else {
            let last = MAX_DIRTY_RECTS - 1;
            self.rects[last] = self.rects[last].union(rect);
        }
    }

    /// 取得目前所有有效髒矩形切片。
    pub fn as_slice(&self) -> &[Rect] {
        &self.rects[..self.count]
    }
}

/// 唯讀模擬世界 HUD 快照（由核心或模擬器填入，與具體執行環境解耦）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HudSnapshot {
    /// 當前模擬刻數（Tick）。
    pub tick: u64,
    /// 當前活躍 Actor 總數。
    pub actor_count: u32,
    /// 已掛載 Datapack 數量。
    pub datapack_count: u32,
    /// 確定性 64-bit FNV-1a 世界狀態雜湊。
    pub state_hash: u64,
    /// 焦點 Actor 的 X 網格座標（範圍 `0..=15`）。
    pub focus_actor_x: u8,
    /// 焦點 Actor 的 Y 網格座標（範圍 `0..=7`）。
    pub focus_actor_y: u8,
}

/// Arctic 寒極光影調色盤常數（XRGB8888 / ARGB8888，符合 UEFI GOP 32-bit 像素格式）。
pub mod palette {
    /// 極夜深空背景色（`#0B0F17`）。
    pub const ARCTIC_ABYSS: u32 = 0xFF0B_0F17;
    /// 準晶玄武面板底色（`#131B29`）。
    pub const QUASI_SLATE: u32 = 0xFF13_1B29;
    /// 稜鏡邊界外框色（`#2A3B55`）。
    pub const PRISM_BORDER: u32 = 0xFF2A_3B55;
    /// 北極星光強調色（`#38BDF8`）。
    pub const ARCTYUNA_CYAN: u32 = 0xFF38_BDF8;
    /// 地脈脈衝安全綠（`#34D399`）。
    pub const LATTICE_MINT: u32 = 0xFF34_D399;
    /// 原礦警示琥珀色（`#FBBF24`）。
    pub const ARCTYPUM_AMBER: u32 = 0xFFFB_BF24;
    /// 霜雪白輝文字色（`#F1F5F9`）。
    pub const FROST_TEXT: u32 = 0xFFF1_F5F9;
    /// 次要標籤灰藍（`#94A3B8`）。
    pub const MUTED_SLATE: u32 = 0xFF94_A3B8;
    /// 小地圖未佔用網格色（`#1E293B`）。
    pub const GRID_CELL_OFF: u32 = 0xFF1E_293B;
}

/// 8×8 點陣字型查詢（純 `const` 位元遮罩，零堆積、零外部依賴）。
fn glyph_8x8(ch: u8) -> [u8; 8] {
    match ch.to_ascii_uppercase() {
        b'0' => [0x3C, 0x66, 0x6E, 0x76, 0x66, 0x66, 0x3C, 0x00],
        b'1' => [0x18, 0x38, 0x18, 0x18, 0x18, 0x18, 0x7E, 0x00],
        b'2' => [0x3C, 0x66, 0x06, 0x1C, 0x30, 0x66, 0x7E, 0x00],
        b'3' => [0x3C, 0x66, 0x06, 0x1C, 0x06, 0x66, 0x3C, 0x00],
        b'4' => [0x0E, 0x1E, 0x36, 0x66, 0x7F, 0x06, 0x0F, 0x00],
        b'5' => [0x7E, 0x60, 0x7C, 0x06, 0x06, 0x66, 0x3C, 0x00],
        b'6' => [0x1C, 0x30, 0x60, 0x7C, 0x66, 0x66, 0x3C, 0x00],
        b'7' => [0x7E, 0x66, 0x0C, 0x18, 0x18, 0x18, 0x18, 0x00],
        b'8' => [0x3C, 0x66, 0x66, 0x3C, 0x66, 0x66, 0x3C, 0x00],
        b'9' => [0x3C, 0x66, 0x66, 0x3E, 0x06, 0x0C, 0x38, 0x00],
        b'A' => [0x18, 0x3C, 0x66, 0x66, 0x7E, 0x66, 0x66, 0x00],
        b'B' => [0x7C, 0x66, 0x66, 0x7C, 0x66, 0x66, 0x7C, 0x00],
        b'C' => [0x3C, 0x66, 0x60, 0x60, 0x60, 0x66, 0x3C, 0x00],
        b'D' => [0x78, 0x6C, 0x66, 0x66, 0x66, 0x6C, 0x78, 0x00],
        b'E' => [0x7E, 0x60, 0x60, 0x7C, 0x60, 0x60, 0x7E, 0x00],
        b'F' => [0x7E, 0x60, 0x60, 0x7C, 0x60, 0x60, 0x60, 0x00],
        b'G' => [0x3C, 0x66, 0x60, 0x6E, 0x66, 0x66, 0x3E, 0x00],
        b'H' => [0x66, 0x66, 0x66, 0x7E, 0x66, 0x66, 0x66, 0x00],
        b'I' => [0x3C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00],
        b'J' => [0x1E, 0x0C, 0x0C, 0x0C, 0x6C, 0x6C, 0x38, 0x00],
        b'K' => [0x66, 0x6C, 0x78, 0x70, 0x78, 0x6C, 0x66, 0x00],
        b'L' => [0x60, 0x60, 0x60, 0x60, 0x60, 0x60, 0x7E, 0x00],
        b'M' => [0x63, 0x77, 0x7F, 0x6B, 0x63, 0x63, 0x63, 0x00],
        b'N' => [0x66, 0x76, 0x7E, 0x7E, 0x6E, 0x66, 0x66, 0x00],
        b'O' => [0x3C, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x00],
        b'P' => [0x7C, 0x66, 0x66, 0x7C, 0x60, 0x60, 0x60, 0x00],
        b'Q' => [0x3C, 0x66, 0x66, 0x66, 0x6E, 0x3C, 0x0E, 0x00],
        b'R' => [0x7C, 0x66, 0x66, 0x7C, 0x6C, 0x66, 0x66, 0x00],
        b'S' => [0x3C, 0x66, 0x60, 0x3C, 0x06, 0x66, 0x3C, 0x00],
        b'T' => [0x7E, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
        b'U' => [0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x00],
        b'V' => [0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x18, 0x00],
        b'W' => [0x63, 0x63, 0x63, 0x6B, 0x7F, 0x77, 0x63, 0x00],
        b'X' => [0x66, 0x66, 0x3C, 0x18, 0x3C, 0x66, 0x66, 0x00],
        b'Y' => [0x66, 0x66, 0x66, 0x3C, 0x18, 0x18, 0x18, 0x00],
        b'Z' => [0x7E, 0x06, 0x0C, 0x18, 0x30, 0x60, 0x7E, 0x00],
        b':' => [0x00, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00, 0x00],
        b'.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00],
        b',' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x30],
        b'-' => [0x00, 0x00, 0x00, 0x7E, 0x00, 0x00, 0x00, 0x00],
        b'=' => [0x00, 0x00, 0x7E, 0x00, 0x7E, 0x00, 0x00, 0x00],
        b'/' => [0x06, 0x0C, 0x18, 0x30, 0x60, 0x40, 0x00, 0x00],
        b'|' => [0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
        b'[' => [0x3C, 0x30, 0x30, 0x30, 0x30, 0x30, 0x3C, 0x00],
        b']' => [0x3C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x3C, 0x00],
        b'(' => [0x0C, 0x18, 0x30, 0x30, 0x30, 0x18, 0x0C, 0x00],
        b')' => [0x30, 0x18, 0x0C, 0x0C, 0x0C, 0x18, 0x30, 0x00],
        b'<' => [0x0C, 0x18, 0x30, 0x60, 0x30, 0x18, 0x0C, 0x00],
        b'>' => [0x30, 0x18, 0x0C, 0x06, 0x0C, 0x18, 0x30, 0x00],
        b'!' => [0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0x18, 0x00],
        b'_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7E, 0x00],
        b' ' => [0x00; 8],
        _ => [0x7E, 0x42, 0x42, 0x42, 0x42, 0x42, 0x7E, 0x00],
    }
}

/// 固定容量堆疊格式化緩衝（零堆積字串格式化）。
struct StackFmt<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> StackFmt<N> {
    const fn new() -> Self {
        Self {
            buf: [0; N],
            len: 0,
        }
    }

    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

impl<const N: usize> core::fmt::Write for StackFmt<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let bytes = s.as_bytes();
        let avail = N.saturating_sub(self.len);
        let n = bytes.len().min(avail);
        self.buf[self.len..self.len + n].copy_from_slice(&bytes[..n]);
        self.len += n;
        Ok(())
    }
}

/// 離線 / GOP 共用軟體畫布（支援 `stride >= width` 的實體線性幀緩衝）。
pub struct SoftwareCanvas<'a> {
    /// 像素緩衝切片。
    pub pixels: &'a mut [u32],
    /// 有效畫面寬度（像素）。
    pub width: u32,
    /// 有效畫面高度（像素）。
    pub height: u32,
    /// 每列像素跨距（以 `u32` 元素數計，GOP 中可能大於 `width`）。
    pub stride: u32,
}

impl<'a> SoftwareCanvas<'a> {
    /// 建立並驗證尺寸與緩衝區長度的軟體畫布。
    pub fn new(pixels: &'a mut [u32], width: u32, height: u32, stride: u32) -> Option<Self> {
        if width == 0 || height == 0 || stride < width {
            return None;
        }
        let needed = (stride as usize).checked_mul(height as usize)?;
        if pixels.len() < needed {
            return None;
        }
        Some(Self {
            pixels,
            width,
            height,
            stride,
        })
    }
    /// 讀取指定 (x, y) 像素值（供核心 MMIO 僅複製髒矩形區域使用）。
    #[inline]
    pub fn pixel_at(&self, x: u32, y: u32) -> Option<u32> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let idx = (y as usize) * (self.stride as usize) + (x as usize);
        self.pixels.get(idx).copied()
    }
    /// 填滿指定實心矩形（自動邊界裁切）。
    #[inline]
    pub fn fill_rect(&mut self, rect: Rect, color: u32) {
        let clipped = rect.clamp_to_bounds(self.width, self.height);
        if clipped.is_empty() {
            return;
        }
        let x_start = clipped.x as usize;
        let x_end = clipped.right() as usize;
        let stride = self.stride as usize;
        for y in clipped.y..clipped.bottom() {
            let row_offset = (y as usize) * stride;
            self.pixels[row_offset + x_start..row_offset + x_end].fill(color);
        }
    }
    /// 繪製指定線寬的矩形外框。
    pub fn stroke_rect(&mut self, rect: Rect, thickness: u32, color: u32) {
        if rect.is_empty() || thickness == 0 {
            return;
        }
        let t = thickness;
        self.fill_rect(Rect::new(rect.x, rect.y, rect.w, t), color);
        if rect.h > t {
            self.fill_rect(
                Rect::new(rect.x, rect.bottom().saturating_sub(t), rect.w, t),
                color,
            );
        }
        self.fill_rect(Rect::new(rect.x, rect.y, t, rect.h), color);
        if rect.w > t {
            self.fill_rect(
                Rect::new(rect.right().saturating_sub(t), rect.y, t, rect.h),
                color,
            );
        }
    }
    /// 使用內建 8×8 點陣字型繪製無堆積 ASCII 文字（scale 為整數縮放倍率）。
    pub fn draw_text(&mut self, x: u32, y: u32, scale: u32, color: u32, text: &str) {
        let s = scale.max(1);
        let advance = 8 * s + s;
        let mut cursor_x = x;
        for &ch in text.as_bytes() {
            if cursor_x >= self.width {
                break;
            }
            let bitmap = glyph_8x8(ch);
            for (row_idx, &bits) in bitmap.iter().enumerate() {
                if bits == 0 {
                    continue;
                }
                for col_idx in 0..8u32 {
                    if (bits & (0x80 >> col_idx)) != 0 {
                        self.fill_rect(
                            Rect::new(cursor_x + col_idx * s, y + (row_idx as u32) * s, s, s),
                            color,
                        );
                    }
                }
            }
            cursor_x = cursor_x.saturating_add(advance);
        }
    }
    /// 繪製 64-bit 數值的 16 格十六進位視覺指紋條。
    pub fn draw_hex_nibble_bar(&mut self, x: u32, y: u32, cell_size: u32, gap: u32, value: u64) {
        for i in 0..16u32 {
            let shift = (15 - i) * 4;
            let nibble = ((value >> shift) & 0x0F) as u32;
            let color = match nibble {
                0x0 => palette::GRID_CELL_OFF,
                0x1..=0x3 => 0xFF02_84C7,
                0x4..=0x7 => palette::LATTICE_MINT,
                0x8..=0xB => palette::ARCTYPUM_AMBER,
                _ => palette::ARCTYUNA_CYAN,
            };
            let cx = x + i * (cell_size + gap);
            self.fill_rect(Rect::new(cx, y, cell_size, cell_size), color);
        }
    }
    /// 計算有效畫面區域的確定性 64-bit FNV-1a 雜湊（忽略 stride 填充區）。
    pub fn framebuffer_hash(&self) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let stride = self.stride as usize;
        let w = self.width as usize;
        for y in 0..(self.height as usize) {
            let row = &self.pixels[y * stride..y * stride + w];
            for &px in row {
                for b in px.to_le_bytes() {
                    hash ^= b as u64;
                    hash = hash.wrapping_mul(0x0100_0000_01b3);
                }
            }
        }
        hash
    }
}
/// Arctypon Arctic 寒極光影增量式 HUD 渲染器，僅重繪變更面板。
#[derive(Debug, Clone, Copy, Default)]
pub struct HudRenderer {
    prev_snapshot: Option<HudSnapshot>,
}

impl HudRenderer {
    /// 建立新的 HUD 渲染器實例。
    pub const fn new() -> Self {
        Self {
            prev_snapshot: None,
        }
    }
    /// 重設前次快照快取，強制下一幀執行全畫面重繪。
    pub fn reset(&mut self) {
        self.prev_snapshot = None;
    }
    /// 將 snapshot 渲染至 canvas，並把本次實際重繪的髒矩形寫入 dirty。
    pub fn render(
        &mut self,
        canvas: &mut SoftwareCanvas<'_>,
        snapshot: &HudSnapshot,
        dirty: &mut DirtyTracker,
    ) {
        dirty.clear();
        let full_redraw = self.prev_snapshot.is_none();
        let prev = self.prev_snapshot.unwrap_or_default();
        let h_q = Q24_8::from_int(canvas.height as i32);
        let header_h = Q24_8(24).mul(h_q).to_int_floor().max(48) as u32;
        if full_redraw {
            let full = Rect::new(0, 0, canvas.width, canvas.height);
            canvas.fill_rect(full, palette::ARCTIC_ABYSS);
            canvas.stroke_rect(full, 2, palette::PRISM_BORDER);
            dirty.push(full);
        }
        // 1. 頂部北極星主核遙測列（系統標題 + TICK 數字 + Datapack 指示燈）
        let header_rect = Rect::new(12, 12, canvas.width.saturating_sub(24), header_h);
        if full_redraw
            || prev.tick != snapshot.tick
            || prev.datapack_count != snapshot.datapack_count
        {
            canvas.fill_rect(header_rect, palette::QUASI_SLATE);
            canvas.stroke_rect(header_rect, 1, palette::PRISM_BORDER);
            canvas.draw_text(
                header_rect.x + 12,
                header_rect.y + 10,
                2,
                palette::ARCTYUNA_CYAN,
                "[ARCTYPON CORE // OSTD]",
            );
            let mut tick_buf = StackFmt::<32>::new();
            let _ = write!(tick_buf, "TICK: {:08}", snapshot.tick);
            canvas.draw_text(
                header_rect.x + 12,
                header_rect.y + 30,
                1,
                palette::LATTICE_MINT,
                tick_buf.as_str(),
            );
            // 右側：已掛載 Datapack 計數與 8 顆地脈指示燈
            let pack_x = header_rect.right().saturating_sub(240);
            let mut pack_buf = StackFmt::<32>::new();
            let _ = write!(pack_buf, "DATAPACKS: {}/8", snapshot.datapack_count);
            canvas.draw_text(
                pack_x,
                header_rect.y + 10,
                1,
                palette::FROST_TEXT,
                pack_buf.as_str(),
            );
            let packs = snapshot.datapack_count.min(8);
            for i in 0..8u32 {
                let c = if i < packs {
                    palette::LATTICE_MINT
                } else {
                    palette::GRID_CELL_OFF
                };
                canvas.fill_rect(Rect::new(pack_x + i * 24, header_rect.y + 26, 18, 12), c);
            }
            if !full_redraw {
                dirty.push(header_rect);
            }
        }
        // 2. 中間記憶稜鏡面板（64-bit State Hash 十六進位字串 + 16 格視覺指紋條）
        let hash_panel = Rect::new(
            12,
            header_rect.bottom() + 10,
            canvas.width.saturating_sub(24),
            56,
        );
        if full_redraw || prev.state_hash != snapshot.state_hash {
            canvas.fill_rect(hash_panel, palette::QUASI_SLATE);
            canvas.stroke_rect(hash_panel, 1, palette::ARCTYUNA_CYAN);
            canvas.draw_text(
                hash_panel.x + 12,
                hash_panel.y + 8,
                1,
                palette::MUTED_SLATE,
                "ARCHIVE MEMORY ROOT // FNV-1A STATE HASH",
            );
            let mut hash_buf = StackFmt::<32>::new();
            let _ = write!(hash_buf, "0x{:016X}", snapshot.state_hash);
            canvas.draw_text(
                hash_panel.x + 12,
                hash_panel.y + 24,
                2,
                palette::FROST_TEXT,
                hash_buf.as_str(),
            );
            let bar_x = hash_panel.right().saturating_sub(332);
            canvas.draw_hex_nibble_bar(bar_x, hash_panel.y + 22, 16, 4, snapshot.state_hash);
            if !full_redraw {
                dirty.push(hash_panel);
            }
        }
        // 3. 下半部雙欄：左側 16x8 arctypelattice 地脈晶格小地圖 + 右側遙測狀態摘要
        let bottom_y = hash_panel.bottom() + 10;
        let bottom_h = canvas.height.saturating_sub(bottom_y + 12);
        let left_w = (canvas.width.saturating_sub(34) * 55) / 100;
        let map_rect = Rect::new(12, bottom_y, left_w, bottom_h);
        let info_rect = Rect::new(
            map_rect.right() + 10,
            bottom_y,
            canvas.width.saturating_sub(map_rect.right() + 22),
            bottom_h,
        );
        if full_redraw
            || prev.actor_count != snapshot.actor_count
            || prev.focus_actor_x != snapshot.focus_actor_x
            || prev.focus_actor_y != snapshot.focus_actor_y
        {
            // 左側：16x8 小地圖
            canvas.fill_rect(map_rect, palette::QUASI_SLATE);
            canvas.stroke_rect(map_rect, 1, palette::PRISM_BORDER);
            canvas.draw_text(
                map_rect.x + 12,
                map_rect.y + 10,
                1,
                palette::ARCTYUNA_CYAN,
                "ARCTYPELATTICE SECTOR (16X8)",
            );
            let cell = 18u32;
            let gap = 5u32;
            let fx = (snapshot.focus_actor_x & 0x0F) as u32;
            let fy = (snapshot.focus_actor_y & 0x07) as u32;
            for gy in 0..8u32 {
                for gx in 0..16u32 {
                    let px = map_rect.x + 14 + gx * (cell + gap);
                    let py = map_rect.y + 30 + gy * (cell + gap);
                    let color = if snapshot.actor_count > 0 && gx == fx && gy == fy {
                        palette::ARCTYPUM_AMBER
                    } else {
                        palette::GRID_CELL_OFF
                    };
                    canvas.fill_rect(Rect::new(px, py, cell, cell), color);
                }
            }
            // 右側：Ectypon 工業遙測與互動指令摘要
            canvas.fill_rect(info_rect, palette::QUASI_SLATE);
            canvas.stroke_rect(info_rect, 1, palette::PRISM_BORDER);
            canvas.draw_text(
                info_rect.x + 12,
                info_rect.y + 10,
                1,
                palette::ARCTYUNA_CYAN,
                "ECTYPON TELEMETRY",
            );
            let mut act_buf = StackFmt::<40>::new();
            let _ = write!(act_buf, "ACTORS : {} ACTIVE", snapshot.actor_count);
            canvas.draw_text(
                info_rect.x + 12,
                info_rect.y + 32,
                1,
                palette::FROST_TEXT,
                act_buf.as_str(),
            );
            let mut pos_buf = StackFmt::<40>::new();
            let _ = write!(
                pos_buf,
                "FOCUS  : ({}, {})",
                snapshot.focus_actor_x, snapshot.focus_actor_y
            );
            canvas.draw_text(
                info_rect.x + 12,
                info_rect.y + 50,
                1,
                palette::ARCTYPUM_AMBER,
                pos_buf.as_str(),
            );
            canvas.draw_text(
                info_rect.x + 12,
                info_rect.y + 72,
                1,
                palette::LATTICE_MINT,
                "GUARD  : ARCTYPEGIS <= 3UT",
            );
            canvas.draw_text(
                info_rect.x + 12,
                info_rect.y + 90,
                1,
                palette::LATTICE_MINT,
                "METRIC : STQC (ETA != 1)",
            );
            canvas.draw_text(
                info_rect.x + 12,
                info_rect.y + 118,
                1,
                palette::MUTED_SLATE,
                "UART COM2 :4444 READY",
            );
            canvas.draw_text(
                info_rect.x + 12,
                info_rect.y + 136,
                1,
                palette::MUTED_SLATE,
                "> SIM/STEP  > SAVE/DUMP",
            );
            if !full_redraw {
                dirty.push(map_rect);
                dirty.push(info_rect);
            }
        }
        self.prev_snapshot = Some(*snapshot);
    }
}
#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    #[test]
    fn dirty_rect_only_updates_changed_panel() {
        const W: usize = 800;
        const H: usize = 600;
        let mut fb = std::vec![0u32; W * H];
        let Some(mut canvas) = SoftwareCanvas::new(&mut fb, W as u32, H as u32, W as u32) else {
            panic!("valid 800x600 canvas");
        };
        let mut renderer = HudRenderer::new();
        let mut dirty = DirtyTracker::new();
        let snap1 = HudSnapshot {
            tick: 1,
            actor_count: 1,
            datapack_count: 1,
            state_hash: 0x0d2a_e4c4_31b6_beae,
            focus_actor_x: 3,
            focus_actor_y: 4,
        };
        renderer.render(&mut canvas, &snap1, &mut dirty);
        assert_eq!(dirty.as_slice().len(), 1);
        assert_eq!(dirty.as_slice()[0], Rect::new(0, 0, W as u32, H as u32));
        let hash_after_frame1 = canvas.framebuffer_hash();
        // 相同快照不應產生任何髒矩形
        renderer.render(&mut canvas, &snap1, &mut dirty);
        assert_eq!(dirty.as_slice().len(), 0);
        assert_eq!(canvas.framebuffer_hash(), hash_after_frame1);
        // 僅改變 state_hash，應該只重繪中間 hash_panel
        let snap2 = HudSnapshot {
            state_hash: 0xf46b_bd5b_2962_8f3c,
            ..snap1
        };
        renderer.render(&mut canvas, &snap2, &mut dirty);
        assert_eq!(dirty.as_slice().len(), 1);
        assert_eq!(dirty.as_slice()[0].h, 56);
        assert_ne!(canvas.framebuffer_hash(), hash_after_frame1);
    }
    #[test]
    fn deterministic_render_across_different_strides() {
        let snap = HudSnapshot {
            tick: 42,
            actor_count: 2,
            datapack_count: 3,
            state_hash: 0xdead_beef_cafe_babe,
            focus_actor_x: 7,
            focus_actor_y: 2,
        };
        let mut fb_tight = std::vec![0u32; 800 * 600];
        let Some(mut c1) = SoftwareCanvas::new(&mut fb_tight, 800, 600, 800) else {
            panic!("valid tight canvas");
        };
        let mut r1 = HudRenderer::new();
        let mut d1 = DirtyTracker::new();
        r1.render(&mut c1, &snap, &mut d1);
        let mut fb_padded = std::vec![0xFFFF_FFFFu32; 832 * 600];
        let Some(mut c2) = SoftwareCanvas::new(&mut fb_padded, 800, 600, 832) else {
            panic!("valid padded canvas");
        };
        let mut r2 = HudRenderer::new();
        let mut d2 = DirtyTracker::new();
        r2.render(&mut c2, &snap, &mut d2);
        assert_eq!(c1.framebuffer_hash(), c2.framebuffer_hash());
    }
}
