// SPDX-License-Identifier: MIT OR Apache-2.0
//! Sans-IO telemetry endpoint on [`SimKernelHost`] supporting zero-copy `.apack` hot-push.

use crate::abi_bridge::SimKernelHost;
use arctypon_abi::{
    HostCommand, KernelCapability, KernelTelemetry, decode_host_command, encode_kernel_telemetry,
};
use arctypon_types::ArctyponError;

/// Maximum deterministic ticks allowed in a single remote `StepTick` command.
pub const MAX_REMOTE_STEP_BATCH: u32 = 256;

impl<'a> SimKernelHost<'a> {
    /// Process an incoming binary [`HostCommand`] frame and write a framed [`KernelTelemetry`]
    /// response into `out_buf` (zero heap).
    ///
    /// Supports zero-copy hot-mounting of `.apack` datapacks carried inside `frame_bytes`.
    pub fn handle_telemetry_frame<'b>(
        &mut self,
        frame_bytes: &'a [u8],
        out_buf: &'b mut [u8],
    ) -> Result<&'b [u8], ArctyponError> {
        let response = match decode_host_command(frame_bytes) {
            Ok(HostCommand::QueryTelemetry) => self.build_state_report(),
            Ok(HostCommand::StepTick { steps }) => {
                if steps > MAX_REMOTE_STEP_BATCH {
                    KernelTelemetry::Error {
                        code: ArctyponError::InvalidPayload.as_raw(),
                    }
                } else {
                    let mut i = 0u32;
                    while i < steps {
                        self.state.step(&[]);
                        i += 1;
                    }
                    self.build_state_report()
                }
            }
            Ok(HostCommand::PushDatapack {
                session_caps,
                pack_bytes,
            }) => match self.mount_datapack(pack_bytes, session_caps) {
                Ok(slot_usize) => {
                    let slot = u16::try_from(slot_usize).unwrap_or(u16::MAX);
                    let total_packs = u16::try_from(self.datapacks.len()).unwrap_or(u16::MAX);
                    KernelTelemetry::DatapackMounted {
                        slot,
                        total_packs,
                        state_hash: self.state.state_hash(),
                    }
                }
                Err(err) => KernelTelemetry::Error { code: err.as_raw() },
            },
            Err(err) => KernelTelemetry::Error { code: err.as_raw() },
        };

        encode_kernel_telemetry(&response, out_buf)
    }

    fn build_state_report(&self) -> KernelTelemetry {
        let mounted_packs = u16::try_from(self.datapacks.len()).unwrap_or(u16::MAX);
        let actor_count = u16::try_from(self.state.actors.len()).unwrap_or(u16::MAX);
        KernelTelemetry::StateReport {
            tick: self.current_tick(),
            state_hash: self.state.state_hash(),
            mounted_packs,
            actor_count,
        }
    }
}
