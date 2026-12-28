// SPDX-License-Identifier: MIT OR Apache-2.0
//! Unified error codes for the arctypon series.

use core::fmt;

/// Core error codes; `repr(u32)` keeps the layout stable for the future ABI layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum ArctyponError {
    /// Mailbox is full; the message was rejected (backpressure).
    MailboxFull = 1,
    /// Target actor does not exist.
    InvalidActorId = 2,
    /// Operation timed out.
    Timeout = 3,
    /// Payload could not be serialized or deserialized.
    InvalidPayload = 4,
    /// Fixed-point arithmetic overflow.
    MathOverflow = 5,
    /// Caller lacks required capability bits.
    PermissionDenied = 6,
    /// Requested namespaced resource does not exist in loaded datapacks.
    ResourceNotFound = 7,
    /// Namespaced resource identifier failed validation.
    InvalidResourceId = 8,
    /// Binary datapack header, alignment, or bounds check failed.
    InvalidDatapack = 9,
}

impl ArctyponError {
    /// Raw discriminant, reserved for the future `arctypon-abi` wire format.
    pub const fn as_raw(self) -> u32 {
        self as u32
    }

    /// Parse a raw code; unknown codes yield `None` (open-enum semantics,
    /// to be layered in `arctypon-abi`).
    pub const fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            1 => Some(Self::MailboxFull),
            2 => Some(Self::InvalidActorId),
            3 => Some(Self::Timeout),
            4 => Some(Self::InvalidPayload),
            5 => Some(Self::MathOverflow),
            6 => Some(Self::PermissionDenied),
            7 => Some(Self::ResourceNotFound),
            8 => Some(Self::InvalidResourceId),
            9 => Some(Self::InvalidDatapack),
            _ => None,
        }
    }
}

impl fmt::Display for ArctyponError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::MailboxFull => "MailboxFull",
            Self::InvalidActorId => "InvalidActorId",
            Self::Timeout => "Timeout",
            Self::InvalidPayload => "InvalidPayload",
            Self::MathOverflow => "MathOverflow",
            Self::PermissionDenied => "PermissionDenied",
            Self::ResourceNotFound => "ResourceNotFound",
            Self::InvalidResourceId => "InvalidResourceId",
            Self::InvalidDatapack => "InvalidDatapack",
        };
        write!(f, "ArctyponError::{}({})", name, self.as_raw())
    }
}
