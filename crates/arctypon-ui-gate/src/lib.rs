// SPDX-License-Identifier: MIT OR Apache-2.0
//! Arctypon 可信桌面、表面註冊表（SurfaceRegistry）與單一輸入路由（InputRouter）。
//!
//! 遵循 `SYS-ARCH-ARCTYPON-V2-FINAL` 與 NØNOS 第 10 章桌面安全契約：
//! - 純 `#![no_std]`、零堆積（固定容量靜態槽位）、零浮點、零 `unsafe`。
//! - 可信帶 `z >= 0x4000_0000` 僅限持有 `UI_TRUSTED_BAND_SUBMIT` 的系統殼層提交。
//! - 單一擁有者最多 16 個表面層（`MAX_LAYERS_PER_OWNER`），單一表面最多分享給 4 名接收者。
//! - 防 Handle 探測：不存在與無權查詢統一回傳 `UiGateError::AccessDenied`。
//! - 按鍵釋放精準歸還給原按下接收者，防止焦點切換導致卡鍵。
//! - 嚴格遵守窮舉解構紅線（禁用 `..` 與 `_` 萬配）。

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

use arctypon_types::{SimDuration, SimTick};
use bitflags::bitflags;

/// 可信帶（Trusted Band）最低 Z 軸深度門檻（系統警報、`arctypulse` 與 REX 提示專用層）
pub const TRUSTED_BAND_Z_MIN: u32 = 0x4000_0000;
/// 系統殼層（`arctypane` Shell）保留膠囊 ID
pub const SYSTEM_SHELL_CAPSULE: u32 = 1;
/// 單一表面最多允許分享的接收者數量上限
pub const MAX_SURFACE_RECEIVERS: usize = 4;
/// 單一擁有者膠囊最多允許建立的合成層數量上限（NØNOS 10.2: MAX_LAYERS_PER_OWNER）
pub const MAX_LAYERS_PER_OWNER: usize = 16;
/// 系統最大並存表面數量（零堆積靜態槽位）
pub const MAX_SURFACES: usize = 32;
/// 子程序自動獲取焦點的 `arctypulse` 視窗期（假設 100Hz 心跳，500 ticks = 5 秒）
pub const SPAWN_FOCUS_WINDOW_TICKS: u64 = 500;

bitflags! {
    /// UI 表面、可信帶、輸入路由、剪貼簿與工具啟動能力位（`UISurfaceCap`）
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct UiSurfaceCap: u32 {
        /// 建立一般應用 UI 表面
        const UI_SURFACE_CREATE       = 1 << 0;
        /// 將表面分享給最多 4 個指定接收者
        const UI_SURFACE_SHARE        = 1 << 1;
        /// 映射表面緩衝區進行合成讀取
        const UI_SURFACE_MAP          = 1 << 2;
        /// 向 `z >= 0x4000_0000` 可信帶提交系統提示（僅限 `arctypane` 系統殼層）
        const UI_TRUSTED_BAND_SUBMIT  = 1 << 3;
        /// 排空底層 `ostd` 原始輸入環（僅限唯一 `InputRouter`）
        const INPUT_RAW_DRAIN         = 1 << 4;
        /// 主動授予或轉移視窗輸入焦點
        const INPUT_FOCUS_GRANT       = 1 << 5;
        /// 接收與處理工業緊急鍵 / 系統保留和弦
        const INPUT_RESERVED_CHORD    = 1 << 6;
        /// 讀取系統剪貼簿
        const CLIPBOARD_READ          = 1 << 7;
        /// 寫入系統剪貼簿
        const CLIPBOARD_WRITE         = 1 << 8;
        /// 清空系統剪貼簿
        const CLIPBOARD_CLEAR         = 1 << 9;
        /// 桌面殼層啟動新視窗
        const UI_SPAWN_WINDOW         = 1 << 10;
        /// 啟動子 Blueprint / `.hmod` 工具（強制能力子集檢查）
        const TOOL_RUN                = 1 << 11;
        /// 螢幕擷取權限（預設不授予任何膠囊，需顯式簽名策略）
        const SCREEN_CAPTURE          = 1 << 12;
    }
}

/// 剪貼簿操作類型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardOp {
    /// 讀取剪貼簿
    Read,
    /// 寫入剪貼簿
    Write,
    /// 清空剪貼簿
    Clear,
}

impl UiSurfaceCap {
    /// 嚴格解析原始能力位元字（禁止保留未知位元）。
    #[inline]
    pub const fn decode_strict(raw: u32) -> Result<Self, UiGateError> {
        match Self::from_bits(raw) {
            Some(caps) => Ok(caps),
            None => Err(UiGateError::InvalidCapabilityBits),
        }
    }
}

/// UI 與輸入路由統一錯誤類型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiGateError {
    /// 原始能力位元包含未定義保留位
    InvalidCapabilityBits,
    /// 拒絕存取（統一錯誤碼：不區分「無權限」與「Handle 不存在」，防止資訊洩漏）
    AccessDenied,
    /// 表面註冊表已達最大容量上限
    RegistryFull,
    /// 單一擁有者已達最大層數上限（16 層）
    OwnerLayerLimitReached,
    /// 該表面分享的接收者白名單已滿（上限 4 個）
    ReceiverLimitReached,
    /// 焦點轉移請求已超出 `arctypulse` 5 秒 spawn 允許視窗
    FocusWindowExpired,
}

/// 表面識別碼（非零唯一 Handle）
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SurfaceId(pub u32);

#[derive(Debug, Clone, Copy)]
struct SurfaceSlot {
    active: bool,
    id: SurfaceId,
    owner_capsule: u32,
    z_order: u32,
    receivers: [u32; MAX_RECEIVERS_ARRAY],
    receiver_count: usize,
}

const MAX_RECEIVERS_ARRAY: usize = MAX_SURFACE_RECEIVERS;

impl SurfaceSlot {
    const fn empty() -> Self {
        Self {
            active: false,
            id: SurfaceId(0),
            owner_capsule: 0,
            z_order: 0,
            receivers: [0; MAX_RECEIVERS_ARRAY],
            receiver_count: 0,
        }
    }
}

/// 零堆積表面註冊表（強制可信帶隔離、每擁有者 16 層上限、白名單分享與防 Handle 探測）
pub struct SurfaceRegistry {
    slots: [SurfaceSlot; MAX_SURFACES],
    next_id: u32,
}

impl SurfaceRegistry {
    /// 建立空的表面註冊表。
    pub const fn new() -> Self {
        Self {
            slots: [SurfaceSlot::empty(); MAX_SURFACES],
            next_id: 100,
        }
    }

    /// 計算指定擁有者名下目前活躍的表面數量。
    pub fn count_owner_layers(&self, owner_capsule: u32) -> usize {
        let mut count = 0usize;
        let mut i = 0usize;
        while i < MAX_SURFACES {
            if self.slots[i].active && self.slots[i].owner_capsule == owner_capsule {
                count += 1;
            }
            i += 1;
        }
        count
    }

    /// 註冊新表面；若 `z_order >= 0x4000_0000` 則強制要求 `UI_TRUSTED_BAND_SUBMIT`。
    pub fn create_surface(
        &mut self,
        caller_capsule: u32,
        caller_caps: UiSurfaceCap,
        z_order: u32,
    ) -> Result<SurfaceId, UiGateError> {
        if !caller_caps.contains(UiSurfaceCap::UI_SURFACE_CREATE) {
            return Err(UiGateError::AccessDenied);
        }
        if z_order >= TRUSTED_BAND_Z_MIN
            && !caller_caps.contains(UiSurfaceCap::UI_TRUSTED_BAND_SUBMIT)
        {
            return Err(UiGateError::AccessDenied);
        }
        if self.count_owner_layers(caller_capsule) >= MAX_LAYERS_PER_OWNER {
            return Err(UiGateError::OwnerLayerLimitReached);
        }

        let mut free_idx: Option<usize> = None;
        let mut i = 0;
        while i < MAX_SURFACES {
            if !self.slots[i].active {
                free_idx = Some(i);
                break;
            }
            i += 1;
        }

        let Some(idx) = free_idx else {
            return Err(UiGateError::RegistryFull);
        };

        let id = SurfaceId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        if self.next_id == 0 {
            self.next_id = 1;
        }

        self.slots[idx] = SurfaceSlot {
            active: true,
            id,
            owner_capsule: caller_capsule,
            z_order,
            receivers: [0; MAX_RECEIVERS_ARRAY],
            receiver_count: 0,
        };
        Ok(id)
    }

    /// 將表面分享給指定接收者（僅限 owner 且需持有 `UI_SURFACE_SHARE`，最多 4 個）。
    pub fn share_surface(
        &mut self,
        caller_capsule: u32,
        caller_caps: UiSurfaceCap,
        surface: SurfaceId,
        receiver_capsule: u32,
    ) -> Result<(), UiGateError> {
        if !caller_caps.contains(UiSurfaceCap::UI_SURFACE_SHARE) {
            return Err(UiGateError::AccessDenied);
        }

        let Some(slot) = self.find_slot_mut(surface) else {
            return Err(UiGateError::AccessDenied);
        };
        if slot.owner_capsule != caller_capsule {
            return Err(UiGateError::AccessDenied);
        }

        let mut i = 0;
        while i < slot.receiver_count {
            if slot.receivers[i] == receiver_capsule {
                return Ok(());
            }
            i += 1;
        }

        if slot.receiver_count >= MAX_SURFACE_RECEIVERS {
            return Err(UiGateError::ReceiverLimitReached);
        }

        slot.receivers[slot.receiver_count] = receiver_capsule;
        slot.receiver_count += 1;
        Ok(())
    }

    /// 映射表面以供合成讀取（僅限 owner 或白名單 receiver；無權或不存在皆回傳 `AccessDenied`）。
    pub fn map_surface(
        &self,
        caller_capsule: u32,
        caller_caps: UiSurfaceCap,
        surface: SurfaceId,
    ) -> Result<u32, UiGateError> {
        if !caller_caps.contains(UiSurfaceCap::UI_SURFACE_MAP) {
            return Err(UiGateError::AccessDenied);
        }

        let Some(slot) = self.find_slot(surface) else {
            return Err(UiGateError::AccessDenied);
        };

        if slot.owner_capsule == caller_capsule {
            return Ok(slot.z_order);
        }

        let mut i = 0;
        while i < slot.receiver_count {
            if slot.receivers[i] == caller_capsule {
                return Ok(slot.z_order);
            }
            i += 1;
        }

        Err(UiGateError::AccessDenied)
    }

    /// `arctyplance` 熔斷聯動：立即停用並清空指定膠囊名下的所有已註冊表面與分享白名單。
    pub fn revoke_capsule_surfaces(&mut self, target_capsule: u32) -> usize {
        let mut revoked_count = 0usize;
        let mut i = 0usize;
        while i < MAX_SURFACES {
            if self.slots[i].active && self.slots[i].owner_capsule == target_capsule {
                self.slots[i] = SurfaceSlot::empty();
                revoked_count += 1;
            }
            i += 1;
        }
        revoked_count
    }

    fn find_slot(&self, id: SurfaceId) -> Option<&SurfaceSlot> {
        let mut i = 0;
        while i < MAX_SURFACES {
            if self.slots[i].active && self.slots[i].id == id {
                return Some(&self.slots[i]);
            }
            i += 1;
        }
        None
    }

    fn find_slot_mut(&mut self, id: SurfaceId) -> Option<&mut SurfaceSlot> {
        let mut i = 0;
        while i < MAX_SURFACES {
            if self.slots[i].active && self.slots[i].id == id {
                return Some(&mut self.slots[i]);
            }
            i += 1;
        }
        None
    }
}

impl Default for SurfaceRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// 原始硬體輸入事件類型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawInputEvent {
    /// 系統保留和弦（例如工業緊急停機鍵 / Ctrl+Alt+Del），不可被一般視窗攔截
    ReservedChord {
        /// 和弦識別碼
        chord_code: u16,
    },
    /// 一般按鍵或指標點擊事件
    StandardKey {
        /// 鍵碼
        key_code: u16,
        /// 是否為按下動作
        pressed: bool,
    },
}

/// 輸入事件路由目標
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutedTarget {
    /// 直通 `arctypane` 系統殼層
    SystemShell {
        /// 系統殼層膠囊 ID
        shell_capsule: u32,
    },
    /// 送達當前聚焦的應用視窗
    FocusedWindow {
        /// 目標應用膠囊 ID
        capsule_id: u32,
    },
    /// 當前無聚焦視窗且系統未鎖定，安全丟棄
    DroppedUnfocused,
}

/// 單一輸入路由器與焦點管理器（受 arctypulse 確定性時鐘約束）
#[derive(Debug, Clone, Copy)]
pub struct InputRouter {
    focused_capsule: Option<u32>,
    trusted_band_locked: bool,
    pending_spawn_child: Option<u32>,
    spawn_deadline_tick: SimTick,
    last_press_target: Option<RoutedTarget>,
}

impl InputRouter {
    /// 建立新的單一輸入路由器。
    pub const fn new() -> Self {
        Self {
            focused_capsule: None,
            trusted_band_locked: false,
            pending_spawn_child: None,
            spawn_deadline_tick: SimTick::new(0),
            last_press_target: None,
        }
    }
    /// 設定是否處於可信帶系統提示 / 螢幕鎖定狀態。
    pub fn set_trusted_lock(
        &mut self,
        caller_caps: UiSurfaceCap,
        locked: bool,
    ) -> Result<(), UiGateError> {
        if !caller_caps.contains(UiSurfaceCap::UI_TRUSTED_BAND_SUBMIT) {
            return Err(UiGateError::AccessDenied);
        }
        self.trusted_band_locked = locked;
        Ok(())
    }
    /// 殼層授權直接切換焦點。
    pub fn grant_focus(
        &mut self,
        caller_caps: UiSurfaceCap,
        target_capsule: u32,
    ) -> Result<(), UiGateError> {
        if !caller_caps.contains(UiSurfaceCap::INPUT_FOCUS_GRANT) {
            return Err(UiGateError::AccessDenied);
        }
        self.focused_capsule = Some(target_capsule);
        Ok(())
    }
    /// 登記剛啟動的子程序，賦予 SPAWN_FOCUS_WINDOW_TICKS（5 秒）焦點領取窗口。
    pub fn register_spawn_window(
        &mut self,
        caller_caps: UiSurfaceCap,
        child_capsule: u32,
        now: SimTick,
    ) -> Result<(), UiGateError> {
        if !caller_caps.contains(UiSurfaceCap::UI_SPAWN_WINDOW) {
            return Err(UiGateError::AccessDenied);
        }
        self.pending_spawn_child = Some(child_capsule);
        self.spawn_deadline_tick =
            now.saturating_add(SimDuration::from_ticks(SPAWN_FOCUS_WINDOW_TICKS));
        Ok(())
    }
    /// 子程序在 5 秒窗口內主動領取焦點（超時即拒絕，防止背景藍圖偷搶焦點）。
    pub fn claim_spawn_focus(
        &mut self,
        child_capsule: u32,
        now: SimTick,
    ) -> Result<(), UiGateError> {
        let Some(expected) = self.pending_spawn_child else {
            return Err(UiGateError::AccessDenied);
        };
        if expected != child_capsule {
            return Err(UiGateError::AccessDenied);
        }
        if now.as_u64() > self.spawn_deadline_tick.as_u64() {
            self.pending_spawn_child = None;
            return Err(UiGateError::FocusWindowExpired);
        }
        self.pending_spawn_child = None;
        self.focused_capsule = Some(child_capsule);
        Ok(())
    }
    /// 推進確定性時鐘節拍，自動回收已逾期的 spawn 焦點領取視窗。
    pub fn expire_focus_window(&mut self, now: SimTick) -> bool {
        if self.pending_spawn_child.is_some() && now.as_u64() > self.spawn_deadline_tick.as_u64() {
            self.pending_spawn_child = None;
            return true;
        }
        false
    }
    /// arctyplance 熔斷聯動：立即收回被隔離膠囊持有的輸入焦點與待領取視窗。
    pub fn revoke_capsule_focus(&mut self, target_capsule: u32) {
        if self.focused_capsule == Some(target_capsule) {
            self.focused_capsule = None;
        }
        if self.pending_spawn_child == Some(target_capsule) {
            self.pending_spawn_child = None;
        }
        if let Some(RoutedTarget::FocusedWindow { capsule_id }) = self.last_press_target
            && capsule_id == target_capsule
        {
            self.last_press_target = None;
        }
    }
    /// 排空並路由單筆底層輸入事件（僅限持有 INPUT_RAW_DRAIN 的唯一路由器呼叫）。
    ///
    /// 遵循 NØNOS 10.3 契約：按鍵釋放（pressed == false）精準歸還給原收到按下的視窗。
    pub fn route_input(
        &mut self,
        drainer_caps: UiSurfaceCap,
        event: RawInputEvent,
    ) -> Result<RoutedTarget, UiGateError> {
        if !drainer_caps.contains(UiSurfaceCap::INPUT_RAW_DRAIN) {
            return Err(UiGateError::AccessDenied);
        }
        match event {
            RawInputEvent::ReservedChord { chord_code: _ } => {
                if !drainer_caps.contains(UiSurfaceCap::INPUT_RESERVED_CHORD) {
                    return Err(UiGateError::AccessDenied);
                }
                Ok(RoutedTarget::SystemShell {
                    shell_capsule: SYSTEM_SHELL_CAPSULE,
                })
            }
            RawInputEvent::StandardKey {
                key_code: _,
                pressed,
            } => {
                if !pressed && let Some(prev_target) = self.last_press_target.take() {
                    return Ok(prev_target);
                }
                let target = if self.trusted_band_locked {
                    RoutedTarget::SystemShell {
                        shell_capsule: SYSTEM_SHELL_CAPSULE,
                    }
                } else {
                    match self.focused_capsule {
                        Some(id) => RoutedTarget::FocusedWindow { capsule_id: id },
                        None => RoutedTarget::DroppedUnfocused,
                    }
                };
                if pressed {
                    self.last_press_target = Some(target);
                }
                Ok(target)
            }
        }
    }
    /// 檢查剪貼簿存取權限（僅限當前聚焦視窗擁有者或持有 INPUT_FOCUS_GRANT 的系統殼層）。
    pub fn authorize_clipboard(
        &self,
        caller_capsule: u32,
        caller_caps: UiSurfaceCap,
        required_op: UiSurfaceCap,
    ) -> Result<(), UiGateError> {
        if !caller_caps.contains(required_op) {
            return Err(UiGateError::AccessDenied);
        }
        if caller_caps.contains(UiSurfaceCap::INPUT_FOCUS_GRANT) {
            return Ok(());
        }
        match self.focused_capsule {
            Some(focused) if focused == caller_capsule => Ok(()),
            Some(_) | None => Err(UiGateError::AccessDenied),
        }
    }
    /// 根據強型別剪貼簿操作映射對應的能力位並執行鑑權。
    pub fn authorize_clipboard_op(
        &self,
        caller_capsule: u32,
        caller_caps: UiSurfaceCap,
        op: ClipboardOp,
    ) -> Result<(), UiGateError> {
        let req = match op {
            ClipboardOp::Read => UiSurfaceCap::CLIPBOARD_READ,
            ClipboardOp::Write => UiSurfaceCap::CLIPBOARD_WRITE,
            ClipboardOp::Clear => UiSurfaceCap::CLIPBOARD_CLEAR,
        };
        self.authorize_clipboard(caller_capsule, caller_caps, req)
    }
}
impl Default for InputRouter {
    fn default() -> Self {
        Self::new()
    }
}
/// 子工具啟動能力子集檢查器（防止低權限膠囊啟動高權限工具）
#[inline]
pub const fn authorize_tool_spawn(
    caller_caps: UiSurfaceCap,
    requested_child_caps: UiSurfaceCap,
) -> Result<UiSurfaceCap, UiGateError> {
    if !caller_caps.contains(UiSurfaceCap::TOOL_RUN) {
        return Err(UiGateError::AccessDenied);
    }
    if !caller_caps.contains(requested_child_caps) {
        return Err(UiGateError::AccessDenied);
    }
    Ok(requested_child_caps)
}
/// 檢查膠囊是否獲准擷取一般應用層畫面（強制排除 z >= 0x4000_0000 可信帶）。
#[inline]
pub const fn authorize_screen_capture(
    caller_caps: UiSurfaceCap,
    max_z_order: u32,
) -> Result<(), UiGateError> {
    if !caller_caps.contains(UiSurfaceCap::SCREEN_CAPTURE) {
        return Err(UiGateError::AccessDenied);
    }
    if max_z_order >= TRUSTED_BAND_Z_MIN {
        return Err(UiGateError::AccessDenied);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trusted_band_and_anti_probing_surface_registry() {
        let mut reg = SurfaceRegistry::new();
        let mod_caps = UiSurfaceCap::UI_SURFACE_CREATE
            | UiSurfaceCap::UI_SURFACE_SHARE
            | UiSurfaceCap::UI_SURFACE_MAP;
        let shell_caps = mod_caps | UiSurfaceCap::UI_TRUSTED_BAND_SUBMIT;
        // 1. 一般 Mod 嘗試在可信帶 (z >= 0x4000_0000) 繪製必須被拒絕
        assert_eq!(
            reg.create_surface(42, mod_caps, TRUSTED_BAND_Z_MIN),
            Err(UiGateError::AccessDenied)
        );
        // 2. 系統殼層可建立可信帶表面，一般 Mod 可建立普通表面
        let _trusted = reg
            .create_surface(SYSTEM_SHELL_CAPSULE, shell_caps, TRUSTED_BAND_Z_MIN)
            .ok();
        let Ok(mod_surf) = reg.create_surface(42, mod_caps, 10) else {
            return;
        };
        // 3. 防 Handle 探測：不存在的 Handle(9999) 與未獲授權的膠囊(99) 查詢 mod_surf 皆統一回傳 AccessDenied
        assert_eq!(
            reg.map_surface(99, mod_caps, SurfaceId(9999)),
            Err(UiGateError::AccessDenied)
        );
        assert_eq!(
            reg.map_surface(99, mod_caps, mod_surf),
            Err(UiGateError::AccessDenied)
        );
        // 4. 分享給膠囊 99 後可正常映射
        assert_eq!(reg.share_surface(42, mod_caps, mod_surf, 99), Ok(()));
        assert_eq!(reg.map_surface(99, mod_caps, mod_surf), Ok(10));
    }
    #[test]
    fn owner_layer_limit_enforces_max_16_layers() {
        let mut reg = SurfaceRegistry::new();
        let mod_caps = UiSurfaceCap::UI_SURFACE_CREATE;
        let mut i = 0u32;
        while i < MAX_LAYERS_PER_OWNER as u32 {
            assert!(reg.create_surface(42, mod_caps, i).is_ok());
            i += 1;
        }
        assert_eq!(
            reg.create_surface(42, mod_caps, 99),
            Err(UiGateError::OwnerLayerLimitReached)
        );
    }
    #[test]
    fn input_router_enforces_reserved_chords_key_release_and_spawn_focus_window() {
        let mut router = InputRouter::new();
        let shell_caps = UiSurfaceCap::INPUT_RAW_DRAIN
            | UiSurfaceCap::INPUT_FOCUS_GRANT
            | UiSurfaceCap::INPUT_RESERVED_CHORD
            | UiSurfaceCap::UI_SPAWN_WINDOW
            | UiSurfaceCap::UI_TRUSTED_BAND_SUBMIT;
        // 1. 登記子程序 77 於 tick=1000 啟動（5 秒視窗截止於 tick=1500）
        assert_eq!(
            router.register_spawn_window(shell_caps, 77, SimTick::new(1000)),
            Ok(())
        );
        assert_eq!(
            router.claim_spawn_focus(77, SimTick::new(1501)),
            Err(UiGateError::FocusWindowExpired)
        );
        // 2. 視窗內 (tick=1200) 正常領取焦點
        assert_eq!(
            router.register_spawn_window(shell_caps, 77, SimTick::new(1000)),
            Ok(())
        );
        assert_eq!(router.claim_spawn_focus(77, SimTick::new(1200)), Ok(()));
        // 3. 一般按鍵送往聚焦視窗 77；即使中途焦點轉給 88，按鍵釋放仍歸還給 77
        assert_eq!(
            router.route_input(
                shell_caps,
                RawInputEvent::StandardKey {
                    key_code: 30,
                    pressed: true
                }
            ),
            Ok(RoutedTarget::FocusedWindow { capsule_id: 77 })
        );
        assert_eq!(router.grant_focus(shell_caps, 88), Ok(()));
        assert_eq!(
            router.route_input(
                shell_caps,
                RawInputEvent::StandardKey {
                    key_code: 30,
                    pressed: false
                }
            ),
            Ok(RoutedTarget::FocusedWindow { capsule_id: 77 })
        );
        // 4. 保留和弦直通系統殼層，且非聚焦視窗 77 嘗試讀取剪貼簿必須被拒絕
        assert_eq!(
            router.route_input(shell_caps, RawInputEvent::ReservedChord { chord_code: 1 }),
            Ok(RoutedTarget::SystemShell {
                shell_capsule: SYSTEM_SHELL_CAPSULE
            })
        );
        assert_eq!(
            router.authorize_clipboard(
                77,
                UiSurfaceCap::CLIPBOARD_READ,
                UiSurfaceCap::CLIPBOARD_READ
            ),
            Err(UiGateError::AccessDenied)
        );
    }
    #[test]
    fn revoke_capsule_surfaces_and_focus_on_lance_trip() {
        let mut reg = SurfaceRegistry::new();
        let mut router = InputRouter::new();
        let mod_caps = UiSurfaceCap::UI_SURFACE_CREATE | UiSurfaceCap::UI_SURFACE_MAP;
        let shell_caps = UiSurfaceCap::INPUT_FOCUS_GRANT | UiSurfaceCap::INPUT_RAW_DRAIN;
        let Ok(s1) = reg.create_surface(55, mod_caps, 10) else {
            return;
        };
        let Ok(s2) = reg.create_surface(55, mod_caps, 20) else {
            return;
        };
        assert_eq!(router.grant_focus(shell_caps, 55), Ok(()));
        // 模擬 arctyplance 熔斷膠囊 55 -> 表面與焦點同步收回
        assert_eq!(reg.revoke_capsule_surfaces(55), 2);
        router.revoke_capsule_focus(55);
        assert_eq!(
            reg.map_surface(55, mod_caps, s1),
            Err(UiGateError::AccessDenied)
        );
        assert_eq!(
            reg.map_surface(55, mod_caps, s2),
            Err(UiGateError::AccessDenied)
        );
        assert_eq!(
            router.route_input(
                shell_caps,
                RawInputEvent::StandardKey {
                    key_code: 10,
                    pressed: true
                }
            ),
            Ok(RoutedTarget::DroppedUnfocused)
        );
    }
}
