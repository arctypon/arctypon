// SPDX-License-Identifier: MIT OR Apache-2.0
//! Ring 0 Deterministic Heartbeat Watchdog (`arctypulse`) & Circuit Breaker (`arctyplance`).
//!
//! Enforces deterministic tick-based liveness leases (zero wall-clock / `std::time` dependencies)
//! and coordinated revocation across `HardwareBroker` (`MmioGrant`) and `arctypon-ui-gate`
//! (`SurfaceRegistry` + `InputRouter`) following the Revoke-Before-Free invariant.

#![forbid(unsafe_code)]

use crate::hw_broker::MmioGrant;
use alloc::sync::Arc;
use arctypon_capsule::SyscallVerdict;
use arctypon_types::{ActorId, SimTick};
use arctypon_ui_gate::{InputRouter, SurfaceRegistry};
use ostd::mm::VmSpace;

/// 最大同時監管膠囊槽位數（零堆積靜態陣列）
pub const MAX_WATCHED_CAPSULES: usize = 32;

/// `arctyplance` 觸發隔離熔斷的確定性原因（完全窮舉，無模糊萬配）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultReason {
    /// `arctypulse` 確定性心跳租約超時（超過 `lease_ticks` 未報到）
    HeartbeatTimeout,
    /// `GrantedCapsule::check_syscall` 判定越過 Manifest 邊界（`TerminateSigsys`）
    SyscallSigsys,
    /// Ring 3 `.rgrn` 燃料耗盡、能力違規或未映射頁錯誤（Page Fault）
    GrainTrapOrPageFault,
}

/// 單一受監管膠囊的生命週期狀態
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapsuleHealth {
    /// 正常運行中（心跳租約有效）
    Healthy,
    /// 已被 `arctyplance` 熔斷隔離（不可逆終止，禁止任何後續步進與系統呼叫）
    Quarantined(FaultReason),
}

/// 單一受監管膠囊的靜態看門狗條目
#[derive(Debug, Clone, Copy)]
struct WatchSlot {
    active: bool,
    actor: ActorId,
    capsule_u32: u32,
    lease_ticks: u64,
    last_heartbeat: SimTick,
    health: CapsuleHealth,
}

impl WatchSlot {
    const fn empty() -> Self {
        Self {
            active: false,
            actor: ActorId(0),
            capsule_u32: 0,
            lease_ticks: 0,
            last_heartbeat: SimTick::new(0),
            health: CapsuleHealth::Healthy,
        }
    }
}

/// `arctypulse` 確定性心跳看門狗與 `arctyplance` 熔斷協調器（零堆積）
pub struct PulseLanceCoordinator {
    slots: [WatchSlot; MAX_WATCHED_CAPSULES],
    total_trips: u64,
}

impl PulseLanceCoordinator {
    /// 建立空的協調器實例。
    pub const fn new() -> Self {
        Self {
            slots: [WatchSlot::empty(); MAX_WATCHED_CAPSULES],
            total_trips: 0,
        }
    }

    /// 登記一個新啟動的膠囊與其確定性心跳租約（`lease_ticks`）。
    pub fn register_capsule(
        &mut self,
        actor: ActorId,
        capsule_u32: u32,
        now: SimTick,
        lease_ticks: u64,
    ) -> bool {
        let mut free_idx: Option<usize> = None;
        let mut i = 0;
        while i < MAX_WATCHED_CAPSULES {
            if self.slots[i].active && self.slots[i].actor == actor {
                // 不允許覆寫已被隔離的 ActorId
                if matches!(self.slots[i].health, CapsuleHealth::Quarantined(_)) {
                    return false;
                }
                self.slots[i].capsule_u32 = capsule_u32;
                self.slots[i].lease_ticks = lease_ticks;
                self.slots[i].last_heartbeat = now;
                return true;
            }
            if !self.slots[i].active && free_idx.is_none() {
                free_idx = Some(i);
            }
            i += 1;
        }

        let Some(idx) = free_idx else {
            return false;
        };

        self.slots[idx] = WatchSlot {
            active: true,
            actor,
            capsule_u32,
            lease_ticks,
            last_heartbeat: now,
            health: CapsuleHealth::Healthy,
        };
        true
    }

    /// 膠囊於確定性節拍 `now` 發送心跳續約；若已被隔離則回傳 `false` 拒絕。
    pub fn record_heartbeat(&mut self, actor: ActorId, now: SimTick) -> bool {
        let mut i = 0;
        while i < MAX_WATCHED_CAPSULES {
            if self.slots[i].active && self.slots[i].actor == actor {
                match self.slots[i].health {
                    CapsuleHealth::Healthy => {
                        self.slots[i].last_heartbeat = now;
                        return true;
                    }
                    CapsuleHealth::Quarantined(_) => return false,
                }
            }
            i += 1;
        }
        false
    }

    /// 查詢指定膠囊的當前健康與隔離狀態。
    pub fn health_of(&self, actor: ActorId) -> Option<CapsuleHealth> {
        let mut i = 0;
        while i < MAX_WATCHED_CAPSULES {
            if self.slots[i].active && self.slots[i].actor == actor {
                return Some(self.slots[i].health);
            }
            i += 1;
        }
        None
    }

    /// 取得系統累計觸發 `arctyplance` 熔斷的總次數。
    #[inline]
    pub const fn total_trips(&self) -> u64 {
        self.total_trips
    }

    /// 推進核心主迴圈確定性時鐘 `now`：
    /// 1. 掃描所有存活膠囊，將超過 `lease_ticks` 未報到者標記為 `Quarantined(HeartbeatTimeout)`。
    /// 2. 同步回收 `InputRouter` 中已逾期的 spawn 焦點窗口。
    pub fn advance_tick(&mut self, now: SimTick, input_router: &mut InputRouter) -> usize {
        let _ = input_router.expire_focus_window(now);
        let mut timed_out_count = 0usize;

        let mut i = 0;
        while i < MAX_WATCHED_CAPSULES {
            if self.slots[i].active && self.slots[i].health == CapsuleHealth::Healthy {
                let elapsed = now
                    .as_u64()
                    .saturating_sub(self.slots[i].last_heartbeat.as_u64());
                if elapsed > self.slots[i].lease_ticks {
                    self.slots[i].health =
                        CapsuleHealth::Quarantined(FaultReason::HeartbeatTimeout);
                    self.total_trips = self.total_trips.saturating_add(1);
                    timed_out_count += 1;
                }
            }
            i += 1;
        }
        timed_out_count
    }

    /// 根據跨環系統呼叫判決決定是否觸發 `arctyplance` 熔斷。
    pub fn observe_syscall_verdict(&mut self, actor: ActorId, verdict: SyscallVerdict) -> bool {
        match verdict {
            SyscallVerdict::Allow | SyscallVerdict::DenyEperm => false,
            SyscallVerdict::TerminateSigsys => self.trip_lance(actor, FaultReason::SyscallSigsys),
        }
    }

    /// 立即對目標膠囊觸發 `arctyplance` 隔離標記。
    pub fn trip_lance(&mut self, actor: ActorId, reason: FaultReason) -> bool {
        let mut i = 0;
        while i < MAX_WATCHED_CAPSULES {
            if self.slots[i].active && self.slots[i].actor == actor {
                if self.slots[i].health == CapsuleHealth::Healthy {
                    self.slots[i].health = CapsuleHealth::Quarantined(reason);
                    self.total_trips = self.total_trips.saturating_add(1);
                }
                return true;
            }
            i += 1;
        }
        false
    }

    /// 執行跨子系統聯動撤銷（Revoke-Before-Free）：
    /// 只要該膠囊處於 `Quarantined` 狀態，立即回收其 UI 表面、輸入焦點與受控 MMIO 硬體授權。
    pub fn enforce_quarantine_revocation(
        &self,
        actor: ActorId,
        surface_registry: &mut SurfaceRegistry,
        input_router: &mut InputRouter,
        mmio_grant: Option<(&mut MmioGrant, &Arc<VmSpace>, usize)>,
    ) -> bool {
        let mut target_cap_u32: Option<u32> = None;
        let mut i = 0;
        while i < MAX_WATCHED_CAPSULES {
            if self.slots[i].active && self.slots[i].actor == actor {
                if matches!(self.slots[i].health, CapsuleHealth::Quarantined(_)) {
                    target_cap_u32 = Some(self.slots[i].capsule_u32);
                }
                break;
            }
            i += 1;
        }

        let Some(cap_id) = target_cap_u32 else {
            return false;
        };

        let _ = surface_registry.revoke_capsule_surfaces(cap_id);
        input_router.revoke_capsule_focus(cap_id);

        if let Some((grant, vm_space, user_vaddr)) = mmio_grant {
            let _ = grant.revoke(vm_space, user_vaddr);
        }
        true
    }
}

impl Default for PulseLanceCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(ktest)]
mod ktests {
    use super::*;
    use crate::hw_broker::{BrokerError, BrokerSecurityMode, HardwareBroker, IommuPosture};
    use arctypon_abi::CapabilityMask;
    use arctypon_ui_gate::{RawInputEvent, RoutedTarget, UiSurfaceCap};
    use ostd::prelude::ktest;

    /// 驗證 `arctypulse` 超時與 `TerminateSigsys` 觸發 `arctyplance` 聯動撤銷硬體 MMIO 與 UI 表面
    #[ktest]
    fn ktest_pulse_timeout_and_sigsys_revoke_mmio_and_ui_in_qemu() {
        let mut coord = PulseLanceCoordinator::new();
        let mut surfaces = SurfaceRegistry::new();
        let mut router = InputRouter::new();

        let broker = HardwareBroker::new(IommuPosture::Absent, BrokerSecurityMode::ReleaseStrict);
        const PULSE_MMIO_PADDR: usize = 0x8100_3000;
        const PULSE_USER_VADDR: usize = 0x0080_0000;

        // 1. 登記驅動／UI 複合膠囊 ActorId(10)（capsule_id = 10, 心跳租約 = 50 ticks）
        let actor_a = ActorId(10);
        assert!(coord.register_capsule(actor_a, 10, SimTick::new(100), 50));

        // 授予受控 MMIO 頁與 UI 表面、焦點
        let mmio_caps = CapabilityMask::DRIVER_CLAIM | CapabilityMask::MMIO_MAP;
        let Ok(mut grant_a) = broker.request_mmio_grant(mmio_caps, 20, PULSE_MMIO_PADDR, 4096)
        else {
            panic!("MMIO grant for capsule 10 must succeed");
        };
        let vm_space = Arc::new(VmSpace::new());
        assert_eq!(
            grant_a.map_into_user_space(&vm_space, PULSE_USER_VADDR),
            Ok(())
        );

        let ui_caps = UiSurfaceCap::UI_SURFACE_CREATE | UiSurfaceCap::UI_SURFACE_MAP;
        let shell_caps = UiSurfaceCap::INPUT_FOCUS_GRANT | UiSurfaceCap::INPUT_RAW_DRAIN;
        let Ok(surf_a) = surfaces.create_surface(10, ui_caps, 15) else {
            panic!("surface creation for capsule 10 must succeed");
        };
        assert_eq!(router.grant_focus(shell_caps, 10), Ok(()));

        // 2. 在租約內（tick=130）發送心跳續約 -> 保持 Healthy
        assert!(coord.record_heartbeat(actor_a, SimTick::new(130)));
        assert_eq!(coord.advance_tick(SimTick::new(170), &mut router), 0);
        assert_eq!(coord.health_of(actor_a), Some(CapsuleHealth::Healthy));

        // 3. 超過租約（tick=181，距上次 130 已過 51 > 50）-> arctypulse 自動觸發 HeartbeatTimeout 熔斷
        assert_eq!(coord.advance_tick(SimTick::new(181), &mut router), 1);
        assert_eq!(
            coord.health_of(actor_a),
            Some(CapsuleHealth::Quarantined(FaultReason::HeartbeatTimeout))
        );
        // 已被隔離的膠囊無法再透過心跳復活
        assert!(!coord.record_heartbeat(actor_a, SimTick::new(182)));
        // 4. 執行跨子系統聯動撤銷 -> MMIO Grant、UI 表面與焦點同步失效
        assert!(coord.enforce_quarantine_revocation(
            actor_a,
            &mut surfaces,
            &mut router,
            Some((&mut grant_a, &vm_space, PULSE_USER_VADDR)),
        ));
        assert!(!grant_a.is_active());
        assert_eq!(
            grant_a.mediated_write_u32(0, 0xDEAD),
            Err(BrokerError::GrantRevoked)
        );
        assert!(surfaces.map_surface(10, ui_caps, surf_a).is_err());
        assert_eq!(
            router.route_input(
                shell_caps,
                RawInputEvent::StandardKey {
                    key_code: 30,
                    pressed: true
                }
            ),
            Ok(RoutedTarget::DroppedUnfocused)
        );
        // 5. 驗證跨環呼叫回傳 TerminateSigsys 亦會立即觸發 arctyplance 熔斷
        let actor_b = ActorId(11);
        assert!(coord.register_capsule(actor_b, 11, SimTick::new(200), 100));
        assert!(coord.observe_syscall_verdict(actor_b, SyscallVerdict::TerminateSigsys));
        assert_eq!(
            coord.health_of(actor_b),
            Some(CapsuleHealth::Quarantined(FaultReason::SyscallSigsys))
        );
        assert_eq!(coord.total_trips(), 2);
    }
}
