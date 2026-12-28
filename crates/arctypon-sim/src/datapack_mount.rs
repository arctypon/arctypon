// SPDX-License-Identifier: MIT OR Apache-2.0
//! Zero-copy datapack overlay mounting and capability enforcement.

use arctypon_abi::{Cap, CapabilityMask, PermReadDatapack};
use arctypon_types::{ArctyponError, DatapackView, EntryKind, ResourceId};

/// Maximum number of overlaid datapacks supported simultaneously (zero heap).
pub const MAX_MOUNTED_DATAPACKS: usize = 8;

/// Fixed-capacity overlay registry for zero-copy [`DatapackView`] instances.
///
/// Later-mounted packs override earlier-mounted packs for identical [`ResourceId`] keys,
/// mirroring Minecraft's datapack layering semantics.
#[derive(Debug, Clone, Copy)]
pub struct DatapackRegistry<'a> {
    slots: [Option<DatapackView<'a>>; MAX_MOUNTED_DATAPACKS],
    count: usize,
}

impl<'a> DatapackRegistry<'a> {
    /// Create an empty datapack registry.
    pub const fn new() -> Self {
        Self {
            slots: [None; MAX_MOUNTED_DATAPACKS],
            count: 0,
        }
    }

    /// Return the number of currently mounted datapacks.
    #[inline]
    pub const fn len(&self) -> usize {
        self.count
    }

    /// Return `true` if no datapacks are mounted.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Mount a raw `.apack` byte slice after validating format bounds and `required_caps`.
    ///
    /// Both `CapabilityMask::READ_DATAPACK` and all bits declared in `header.required_caps`
    /// must be present in `caller_caps`.
    pub fn mount(
        &mut self,
        raw_pack: &'a [u8],
        caller_caps: CapabilityMask,
    ) -> Result<usize, ArctyponError> {
        caller_caps.require(CapabilityMask::READ_DATAPACK)?;

        if self.count >= MAX_MOUNTED_DATAPACKS {
            return Err(ArctyponError::MailboxFull);
        }

        let view = DatapackView::from_bytes(raw_pack)?;
        let required = CapabilityMask::from_bits_truncate(view.header().required_caps);
        caller_caps.require(required)?;

        let slot_idx = self.count;
        self.slots[slot_idx] = Some(view);
        self.count += 1;
        Ok(slot_idx)
    }

    /// Look up a resource across all mounted layers from highest priority to lowest.
    pub fn resolve(
        &self,
        _cap: Cap<PermReadDatapack>,
        target: &ResourceId,
    ) -> Result<(EntryKind, &'a [u8]), ArctyponError> {
        let mut idx = self.count;
        while idx > 0 {
            idx -= 1;
            if let Some(view) = self.slots[idx] {
                match view.get(target) {
                    Ok(found) => return Ok(found),
                    Err(ArctyponError::ResourceNotFound) => continue,
                    Err(err) => return Err(err),
                }
            }
        }
        Err(ArctyponError::ResourceNotFound)
    }
}

impl Default for DatapackRegistry<'_> {
    fn default() -> Self {
        Self::new()
    }
}
