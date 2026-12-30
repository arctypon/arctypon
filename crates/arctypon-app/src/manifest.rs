//! 應用膠囊清單（`RhaiAppManifest`）、狀態機與單調權限包絡定義。

use alloc::string::String;
use arctypon_abi::CapabilityMask;
use arctypon_runtime::RuntimeError;
use arctypon_types::{ActorId, ResourceId};

/// 應用膠囊生命週期狀態機（嚴格無模糊狀態轉換）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppLifecycleState {
    /// 已載入並通過密碼學與能力包絡預檢。
    Admitted,
    /// 正在進行確定性 `SimTick` 單步執行。
    Running,
    /// 因能力越權、脈衝超時或主動熔斷而永久停用（Revoke-Before-Free）。
    Revoked,
}

/// 統一應用膠囊清單（描述 `rhai{app}` 的身分、資源與最小權限包絡）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RhaiAppManifest {
    /// 應用膠囊在系統中的唯一資源識別碼。
    pub app_id: ResourceId,
    /// 膠囊所屬的執行主體識別碼。
    pub actor_id: ActorId,
    /// 膠囊的邏輯名稱。
    pub name: String,
    /// 膠囊綁定的政策紀元版本號。
    pub policy_epoch: u32,
    /// 膠囊宣告所需的最小權限遮罩。
    pub declared_caps: CapabilityMask,
}

/// 應用膠囊載入、驗證與執行期錯誤集合。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppCapsuleError {
    /// 申請權限超出上層授予的天花板（違反單調遞減原則）。
    PrivilegeEscalation,
    /// 膠囊已遭熔斷撤銷，禁止再次執行。
    CapsuleRevoked,
    /// 政策紀元過期。
    StalePolicyEpoch,
    /// 底層 `.acaps` 密碼學驗章或入場失敗。
    AdmissionDenied,
    /// Rhai Grain 編譯或零殘留預檢失敗（`residual_count != 0`）。
    GrainCompileOrResidualFailed,
    /// Rhai Grain VM 執行期錯誤（保留底層診斷資訊）。
    GrainRuntimeFault(RuntimeError),
}

impl RhaiAppManifest {
    /// 驗證並計算實際有效權限（強制執行「能力只減不增」交集運算）。
    pub fn attenuate_caps(
        &self,
        ceiling: CapabilityMask,
        min_policy_epoch: u32,
    ) -> Result<CapabilityMask, AppCapsuleError> {
        if self.policy_epoch < min_policy_epoch {
            return Err(AppCapsuleError::StalePolicyEpoch);
        }
        if !ceiling.contains(self.declared_caps) {
            return Err(AppCapsuleError::PrivilegeEscalation);
        }
        Ok(self.declared_caps & ceiling)
    }
}
