// SPDX-License-Identifier: MIT OR Apache-2.0
//! Ring 0 Deterministic Heartbeat Watchdog (`arctypulse`), Circuit Breaker (`arctyplance`),
//! and Zero-Heap Inter-Capsule IPC Bus (`DeterministicIpcBus`).
//!
//! Enforces deterministic tick-based liveness leases (zero wall-clock / `std::time` dependencies)
//! and coordinated revocation across `HardwareBroker` (`MmioGrant`) and `arctypon-ui-gate`
//! (`SurfaceRegistry` + `InputRouter`) following the Revoke-Before-Free invariant.

#![forbid(unsafe_code)]

use crate::hw_broker::MmioGrant;
use alloc::sync::Arc;
use arctypon_abi::{AbiIntent, ActorMessage, CapabilityMask, MAX_PAYLOAD_SIZE};
use arctypon_capsule::SyscallVerdict;
use arctypon_runtime::ArctyponVm;
use arctypon_types::{ActorId, SimTick};
use arctypon_ui_gate::{InputRouter, SurfaceRegistry};
use ostd::mm::VmSpace;

/// 最大同時監管膠囊槽位數（零堆積靜態陣列）
pub const MAX_WATCHED_CAPSULES: usize = 32;

/// 零堆積跨膠囊 IPC 總線最大佇列容量
pub const MAX_IPC_BUS_MESSAGES: usize = 64;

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

/// 零堆積跨膠囊 IPC 總線錯誤型別
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpcBusError {
    /// 發送者或接收者未在 `PulseLanceCoordinator` 註冊
    UnknownEndpoint,
    /// 發送者已被 `arctyplance` 隔離，禁止注入任何跨膠囊訊息
    SenderQuarantined(FaultReason),
    /// 接收者已被 `arctyplance` 隔離，總線拒絕向隔離區投遞訊息
    RecipientQuarantined(FaultReason),
    /// 發送者不具備 `CapabilityMask::EMIT_MSG` 能力
    PermissionDenied,
    /// 固定容量環形緩衝區已滿（確定性背壓）
    BusFull,
}

/// 跨膠囊 IPC 總線上的零拷貝信封（綁定發送者與 `#[repr(C)] ActorMessage`）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusEnvelope {
    /// 發送端膠囊 `ActorId`
    pub from: ActorId,
    /// 目標接收端膠囊 `ActorId`
    pub to: ActorId,
    /// 標準 `#[repr(C)]` 跨環訊息封包
    pub packet: ActorMessage,
}

/// 單一受監管膠囊的靜態看門狗與排程條目
#[derive(Debug, Clone, Copy)]
struct WatchSlot {
    active: bool,
    actor: ActorId,
    capsule_u32: u32,
    lease_ticks: u64,
    last_heartbeat: SimTick,
    health: CapsuleHealth,
    granted_caps: CapabilityMask,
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
            granted_caps: CapabilityMask::empty(),
        }
    }
}

/// 可掛載至確定性輪詢排程器的靜態膠囊執行描述元
#[derive(Clone, Copy)]
pub struct ScheduledCapsule<'a> {
    /// 膠囊所屬的確定性 Actor 識別碼
    pub actor: ActorId,
    /// 離線編譯的零殘留 AST `.rgrn` 位元組碼切片
    pub rgrn_bytes: &'a [u8],
    /// 經過單調交集核發的最終能力遮罩
    pub effective_caps: CapabilityMask,
}

/// 零堆積跨膠囊 IPC 總線（固定 64 格環形緩衝區）
pub struct DeterministicIpcBus {
    ring: [Option<BusEnvelope>; MAX_IPC_BUS_MESSAGES],
    head: usize,
    tail: usize,
    count: usize,
    dropped_quarantined: u64,
}

impl DeterministicIpcBus {
    /// 建立空的零堆積 IPC 總線。
    pub const fn new() -> Self {
        Self {
            ring: [None; MAX_IPC_BUS_MESSAGES],
            head: 0,
            tail: 0,
            count: 0,
            dropped_quarantined: 0,
        }
    }

    /// 取得目前排隊中的訊息數量（佇列深度）。
    #[inline]
    pub const fn len(&self) -> usize {
        self.count
    }

    /// 佇列是否為空。
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// 取得因發送者或接收者處於隔離狀態而被總線攔截丟棄的累計訊息數。
    #[inline]
    pub const fn dropped_quarantined_count(&self) -> u64 {
        self.dropped_quarantined
    }

    /// 發布跨膠囊訊息至 IPC 總線：
    /// 1. 驗證發送者與接收者皆為 `Healthy`（若任一方已被隔離則直接拒絕）。
    /// 2. 驗證發送者具備 `CapabilityMask::EMIT_MSG`。
    pub fn publish(
        &mut self,
        coord: &PulseLanceCoordinator,
        sender_caps: CapabilityMask,
        from: ActorId,
        to: ActorId,
        packet: ActorMessage,
    ) -> Result<(), IpcBusError> {
        if !sender_caps.contains(CapabilityMask::EMIT_MSG)
            || !packet.capabilities().contains(CapabilityMask::EMIT_MSG)
        {
            return Err(IpcBusError::PermissionDenied);
        }

        match coord.health_of(from) {
            None => return Err(IpcBusError::UnknownEndpoint),
            Some(CapsuleHealth::Healthy) => {}
            Some(CapsuleHealth::Quarantined(reason)) => {
                self.dropped_quarantined = self.dropped_quarantined.saturating_add(1);
                return Err(IpcBusError::SenderQuarantined(reason));
            }
        }

        match coord.health_of(to) {
            None => return Err(IpcBusError::UnknownEndpoint),
            Some(CapsuleHealth::Healthy) => {}
            Some(CapsuleHealth::Quarantined(reason)) => {
                self.dropped_quarantined = self.dropped_quarantined.saturating_add(1);
                return Err(IpcBusError::RecipientQuarantined(reason));
            }
        }

        if self.count >= MAX_IPC_BUS_MESSAGES {
            return Err(IpcBusError::BusFull);
        }

        self.ring[self.tail] = Some(BusEnvelope { from, to, packet });
        self.tail = (self.tail + 1) % MAX_IPC_BUS_MESSAGES;
        self.count += 1;
        Ok(())
    }

    /// 為指定目標膠囊取出下一則待處理訊息（若目標或原發送者中途被隔離則自動丟棄並跳過）。
    pub fn pop_for_actor(
        &mut self,
        coord: &PulseLanceCoordinator,
        recipient: ActorId,
    ) -> Option<BusEnvelope> {
        if !matches!(coord.health_of(recipient), Some(CapsuleHealth::Healthy)) {
            return None;
        }

        let mut scanned = 0usize;
        let initial_count = self.count;

        while scanned < initial_count {
            let slot_msg = self.ring[self.head];
            self.ring[self.head] = None;
            self.head = (self.head + 1) % MAX_IPC_BUS_MESSAGES;
            self.count -= 1;
            scanned += 1;

            let Some(env) = slot_msg else {
                continue;
            };

            let sender_ok = matches!(coord.health_of(env.from), Some(CapsuleHealth::Healthy));
            let target_ok = matches!(coord.health_of(env.to), Some(CapsuleHealth::Healthy));
            if !sender_ok || !target_ok {
                self.dropped_quarantined = self.dropped_quarantined.saturating_add(1);
                continue;
            }

            if env.to == recipient {
                return Some(env);
            }

            self.ring[self.tail] = Some(env);
            self.tail = (self.tail + 1) % MAX_IPC_BUS_MESSAGES;
            self.count += 1;
        }

        None
    }
}

impl Default for DeterministicIpcBus {
    fn default() -> Self {
        Self::new()
    }
}

/// 將單個 `AbiIntent::EmitActorEvent` 編碼為固定 280-byte `ActorMessage`（零堆積）。
fn encode_event_packet(
    target: ActorId,
    caps: CapabilityMask,
    ns: &str,
    path: &str,
    arg: i64,
) -> ActorMessage {
    let zero_bytes = [0u8; core::mem::size_of::<ActorMessage>()];
    let mut pkt: ActorMessage = ostd_pod::Pod::from_bytes(&zero_bytes);
    pkt.actor_id = target.0;
    pkt.capability_token = caps.bits();
    pkt.kind = 1;
    pkt.payload[0..8].copy_from_slice(&arg.to_le_bytes());

    let mut cursor = 8usize;
    let ns_bytes = ns.as_bytes();
    let ns_copy = ns_bytes.len().min(MAX_PAYLOAD_SIZE - cursor);
    pkt.payload[cursor..cursor + ns_copy].copy_from_slice(&ns_bytes[..ns_copy]);
    cursor += ns_copy;

    if cursor < MAX_PAYLOAD_SIZE {
        pkt.payload[cursor] = b':';
        cursor += 1;
    }

    let path_bytes = path.as_bytes();
    let path_copy = path_bytes.len().min(MAX_PAYLOAD_SIZE - cursor);
    pkt.payload[cursor..cursor + path_copy].copy_from_slice(&path_bytes[..path_copy]);
    cursor += path_copy;

    pkt.payload_len = u16::try_from(cursor).unwrap_or(256);
    pkt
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
        self.register_capsule_with_caps(
            actor,
            capsule_u32,
            now,
            lease_ticks,
            CapabilityMask::EXEC_GRAIN | CapabilityMask::READ_TICK | CapabilityMask::EMIT_MSG,
        )
    }

    /// 登記一個新啟動的膠囊並綁定其能力遮罩。
    pub fn register_capsule_with_caps(
        &mut self,
        actor: ActorId,
        capsule_u32: u32,
        now: SimTick,
        lease_ticks: u64,
        granted_caps: CapabilityMask,
    ) -> bool {
        let mut free_idx: Option<usize> = None;
        let mut i = 0;
        while i < MAX_WATCHED_CAPSULES {
            if self.slots[i].active && self.slots[i].actor == actor {
                match self.slots[i].health {
                    CapsuleHealth::Quarantined(_) => return false,
                    CapsuleHealth::Healthy => {
                        self.slots[i].capsule_u32 = capsule_u32;
                        self.slots[i].lease_ticks = lease_ticks;
                        self.slots[i].last_heartbeat = now;
                        self.slots[i].granted_caps = granted_caps;
                        return true;
                    }
                }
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
            granted_caps,
        };
        true
    }
    /// 膠囊於確定性節拍 now 發送心跳續約；若已被隔離則回傳 false 拒絕。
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
    /// 統計目前處於 Healthy 與 Quarantined 的膠囊數量 (healthy_count, quarantined_count)。
    pub fn capsule_counts(&self) -> (usize, usize) {
        let mut healthy = 0usize;
        let mut quarantined = 0usize;
        let mut i = 0;
        while i < MAX_WATCHED_CAPSULES {
            if self.slots[i].active {
                match self.slots[i].health {
                    CapsuleHealth::Healthy => healthy += 1,
                    CapsuleHealth::Quarantined(_) => quarantined += 1,
                }
            }
            i += 1;
        }
        (healthy, quarantined)
    }
    /// 取得系統累計觸發 arctyplance 熔斷的總次數。
    #[inline]
    pub const fn total_trips(&self) -> u64 {
        self.total_trips
    }
    /// 推進核心主迴圈確定性時鐘 now：
    /// 1. 掃描所有存活膠囊，將超過 lease_ticks 未報到者標記為 Quarantined(HeartbeatTimeout)。
    /// 2. 同步回收 InputRouter 中已逾期的 spawn 焦點窗口。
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
    /// 確定性輪詢步進受監管膠囊：
    /// 1. 嚴格依照註冊槽位索引 0..MAX_WATCHED_CAPSULES 順序查找對應的 ScheduledCapsule（零隨機、零競態）。
    /// 2. 僅對 CapsuleHealth::Healthy 的膠囊執行 .rgrn 單步推進。
    /// 3. 將產生的 AbiIntent::EmitActorEvent 注入 DeterministicIpcBus；若執行觸發陷阱或能力越權，立即熔斷並聯動撤銷 UI 與輸入焦點。
    pub fn step_capsule_with_guard(
        &mut self,
        vm: &ArctyponVm,
        now: SimTick,
        capsules: &[ScheduledCapsule<'_>],
        ipc_bus: &mut DeterministicIpcBus,
        surface_registry: &mut SurfaceRegistry,
        input_router: &mut InputRouter,
    ) -> usize {
        let mut stepped_count = 0usize;
        let mut slot_idx = 0usize;
        while slot_idx < MAX_WATCHED_CAPSULES {
            let slot = self.slots[slot_idx];
            slot_idx += 1;
            if !slot.active {
                continue;
            }
            if matches!(slot.health, CapsuleHealth::Quarantined(_)) {
                let _ = self.enforce_quarantine_revocation(
                    slot.actor,
                    surface_registry,
                    input_router,
                    None,
                );
                continue;
            }
            let mut target_capsule: Option<ScheduledCapsule<'_>> = None;
            let mut cap_idx = 0usize;
            while cap_idx < capsules.len() {
                if capsules[cap_idx].actor == slot.actor {
                    target_capsule = Some(capsules[cap_idx]);
                    break;
                }
                cap_idx += 1;
            }
            let Some(capsule) = target_capsule else {
                continue;
            };
            let bounded_caps = slot.granted_caps.intersection(capsule.effective_caps);
            match vm.step_grain_bytes(capsule.rgrn_bytes, slot.actor, now, bounded_caps) {
                Ok(intents) => {
                    stepped_count += 1;
                    for intent in intents {
                        match intent {
                            AbiIntent::EmitActorEvent {
                                source,
                                target,
                                event_id,
                                arg,
                            } => {
                                let packet = encode_event_packet(
                                    target,
                                    bounded_caps,
                                    event_id.namespace(),
                                    event_id.path(),
                                    arg,
                                );
                                let _ = ipc_bus.publish(self, bounded_caps, source, target, packet);
                            }
                            AbiIntent::RequestCheckpoint { source: _, tick: _ } => {}
                        }
                    }
                }
                Err(_) => {
                    let _ = self.trip_lance(slot.actor, FaultReason::GrainTrapOrPageFault);
                    let _ = self.enforce_quarantine_revocation(
                        slot.actor,
                        surface_registry,
                        input_router,
                        None,
                    );
                }
            }
        }
        stepped_count
    }
    /// 根據跨環系統呼叫判決決定是否觸發 arctyplance 熔斷。
    pub fn observe_syscall_verdict(&mut self, actor: ActorId, verdict: SyscallVerdict) -> bool {
        match verdict {
            SyscallVerdict::Allow | SyscallVerdict::DenyEperm => false,
            SyscallVerdict::TerminateSigsys => self.trip_lance(actor, FaultReason::SyscallSigsys),
        }
    }
    /// 立即對目標膠囊觸發 arctyplance 隔離標記。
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
    /// 只要該膠囊處於 Quarantined 狀態，立即回收其 UI 表面、輸入焦點與受控 MMIO 硬體授權。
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
                match self.slots[i].health {
                    CapsuleHealth::Quarantined(_) => {
                        target_cap_u32 = Some(self.slots[i].capsule_u32);
                    }
                    CapsuleHealth::Healthy => {}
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
    use arctypon_runtime::VmConfig;
    use arctypon_ui_gate::{RawInputEvent, RoutedTarget, UiSurfaceCap};
    use ostd::prelude::ktest;
    /// 測試 #15：驗證 arctypulse 超時與 TerminateSigsys 觸發 arctyplance 聯動撤銷硬體 MMIO 與 UI 表面
    #[ktest]
    fn ktest_pulse_timeout_and_sigsys_revoke_mmio_and_ui_in_qemu() {
        let mut coord = PulseLanceCoordinator::new();
        let mut surfaces = SurfaceRegistry::new();
        let mut router = InputRouter::new();
        let broker = HardwareBroker::new(IommuPosture::Absent, BrokerSecurityMode::ReleaseStrict);
        const PULSE_MMIO_PADDR: usize = 0x8100_3000;
        const PULSE_USER_VADDR: usize = 0x0080_0000;
        let actor_a = ActorId(10);
        assert!(coord.register_capsule(actor_a, 10, SimTick::new(100), 50));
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
        assert!(coord.record_heartbeat(actor_a, SimTick::new(130)));
        assert_eq!(coord.advance_tick(SimTick::new(170), &mut router), 0);
        assert_eq!(coord.health_of(actor_a), Some(CapsuleHealth::Healthy));
        assert_eq!(coord.advance_tick(SimTick::new(181), &mut router), 1);
        assert_eq!(
            coord.health_of(actor_a),
            Some(CapsuleHealth::Quarantined(FaultReason::HeartbeatTimeout))
        );
        assert!(!coord.record_heartbeat(actor_a, SimTick::new(182)));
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
        let actor_b = ActorId(11);
        assert!(coord.register_capsule(actor_b, 11, SimTick::new(200), 100));
        assert!(coord.observe_syscall_verdict(actor_b, SyscallVerdict::TerminateSigsys));
        assert_eq!(
            coord.health_of(actor_b),
            Some(CapsuleHealth::Quarantined(FaultReason::SyscallSigsys))
        );
        assert_eq!(coord.total_trips(), 2);
    }
    /// 測試 #16：QEMU 裸機驗證多膠囊確定性輪詢排程器與零堆積 IPC 總線隔離
    #[ktest]
    fn ktest_multi_capsule_scheduler_and_ipc_isolation_in_qemu() {
        let vm = ArctyponVm::new(VmConfig::default());
        let driver_script = r#"
ctx.emit(22, "arctypon:bus/driver_ready", 77);
"#;
        let rogue_script = r#"
ctx.emit(22, "arctypon:bus/rogue_ping", 99);
"#;
        let driver_rgrn = vm
            .compile_grain_bytes(driver_script)
            .expect("compile driver .rgrn");
        let rogue_rgrn = vm
            .compile_grain_bytes(rogue_script)
            .expect("compile rogue .rgrn");
        let caps =
            CapabilityMask::EXEC_GRAIN | CapabilityMask::READ_TICK | CapabilityMask::EMIT_MSG;
        let mut coord = PulseLanceCoordinator::new();
        let mut bus = DeterministicIpcBus::new();
        let mut surfaces = SurfaceRegistry::new();
        let mut router = InputRouter::new();
        let driver_actor = ActorId(20);
        let rogue_actor = ActorId(21);
        let ui_actor = ActorId(22);
        assert!(coord.register_capsule_with_caps(driver_actor, 20, SimTick::new(10), 20, caps));
        assert!(coord.register_capsule_with_caps(rogue_actor, 21, SimTick::new(10), 20, caps));
        assert!(coord.register_capsule_with_caps(ui_actor, 22, SimTick::new(10), 20, caps));
        let ui_caps = UiSurfaceCap::UI_SURFACE_CREATE | UiSurfaceCap::UI_SURFACE_MAP;
        let shell_caps = UiSurfaceCap::INPUT_FOCUS_GRANT | UiSurfaceCap::INPUT_RAW_DRAIN;
        let rogue_surf = surfaces
            .create_surface(21, ui_caps, 10)
            .expect("create surface for rogue capsule");
        assert_eq!(router.grant_focus(shell_caps, 21), Ok(()));
        let scheduled = [
            ScheduledCapsule {
                actor: driver_actor,
                rgrn_bytes: &driver_rgrn,
                effective_caps: caps,
            },
            ScheduledCapsule {
                actor: rogue_actor,
                rgrn_bytes: &rogue_rgrn,
                effective_caps: caps,
            },
        ];
        // Tick 25：只有 driver 與 ui 續約心跳，rogue 停止心跳
        assert!(coord.record_heartbeat(driver_actor, SimTick::new(25)));
        assert!(coord.record_heartbeat(ui_actor, SimTick::new(25)));
        // Tick 35：rogue 超過租約（35 - 10 = 25 > 20），被 arctyplance 自動隔離
        let tripped = coord.advance_tick(SimTick::new(35), &mut router);
        assert_eq!(tripped, 1);
        assert_eq!(
            coord.health_of(rogue_actor),
            Some(CapsuleHealth::Quarantined(FaultReason::HeartbeatTimeout))
        );
        // 推進多膠囊確定性排程器：只有 Healthy 的 driver_actor 被步進，rogue_actor 被跳過且撤銷 UI/焦點
        let stepped = coord.step_capsule_with_guard(
            &vm,
            SimTick::new(35),
            &scheduled,
            &mut bus,
            &mut surfaces,
            &mut router,
        );
        assert_eq!(stepped, 1);
        assert!(surfaces.map_surface(21, ui_caps, rogue_surf).is_err());
        assert_eq!(
            router.route_input(
                shell_caps,
                RawInputEvent::StandardKey {
                    key_code: 15,
                    pressed: true
                }
            ),
            Ok(RoutedTarget::DroppedUnfocused)
        );
        // 驗證正常驅動膠囊透過 IPC 總線成功將訊息投遞給 UI 合成器
        let received = bus
            .pop_for_actor(&coord, ui_actor)
            .expect("UI compositor must receive message from healthy driver");
        assert_eq!(received.from, driver_actor);
        assert_eq!(received.to, ui_actor);
        assert_eq!(received.packet.actor_id, ui_actor.0);
        let decoded_arg = i64::from_le_bytes(
            received.packet.payload[0..8]
                .try_into()
                .expect("8-byte arg slice"),
        );
        assert_eq!(decoded_arg, 77);
        assert!(bus.is_empty());
        // 驗證後續試圖向已隔離的 rogue_actor 投遞 IPC 訊息會被總線確定性拒絕
        let blocked_packet = encode_event_packet(rogue_actor, caps, "arctypon", "bus/ping", 1);
        assert_eq!(
            bus.publish(&coord, caps, driver_actor, rogue_actor, blocked_packet),
            Err(IpcBusError::RecipientQuarantined(
                FaultReason::HeartbeatTimeout
            ))
        );
        assert_eq!(bus.dropped_quarantined_count(), 1);
    }
}
