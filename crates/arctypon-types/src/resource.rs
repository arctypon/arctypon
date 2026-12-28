// SPDX-License-Identifier: MIT OR Apache-2.0
//! Zero-allocation, `Copy` namespaced resource identifiers (`namespace:path`).
//!
//! Designed after Minecraft's `ResourceLocation` with compile-time `const fn`
//! validation and deterministic FNV-1a 64-bit hashing.

use core::fmt;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// Maximum byte length for a resource namespace.
pub const MAX_NAMESPACE_LEN: usize = 32;

/// Maximum byte length for a resource path.
pub const MAX_PATH_LEN: usize = 64;

/// Validation errors returned when parsing or deserializing a [`ResourceId`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceIdError {
    /// Either the namespace or the path segment is empty.
    EmptySegment,
    /// Namespace exceeds [`MAX_NAMESPACE_LEN`] bytes.
    NamespaceTooLong,
    /// Path exceeds [`MAX_PATH_LEN`] bytes.
    PathTooLong,
    /// Encountered a byte outside the allowed ASCII whitelist.
    InvalidCharacter,
    /// Detected `..` sequence which could lead to path traversal.
    PathTraversalDetected,
    /// Input contained more than one `:` separator.
    MultipleColons,
    /// Underlying buffer was not valid UTF-8.
    InvalidUtf8,
}

impl fmt::Display for ResourceIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            Self::EmptySegment => "empty namespace or path segment",
            Self::NamespaceTooLong => "namespace exceeds 32 bytes",
            Self::PathTooLong => "path exceeds 64 bytes",
            Self::InvalidCharacter => "invalid character in resource identifier",
            Self::PathTraversalDetected => "path traversal ('..') is forbidden",
            Self::MultipleColons => "multiple ':' separators in resource identifier",
            Self::InvalidUtf8 => "invalid UTF-8 bytes in resource identifier",
        };
        f.write_str(msg)
    }
}

/// Zero-allocation, `Copy` namespaced resource identifier (`namespace:path`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResourceId {
    ns_buf: [u8; MAX_NAMESPACE_LEN],
    ns_len: u8,
    path_buf: [u8; MAX_PATH_LEN],
    path_len: u8,
    hash: u64,
}

impl ResourceId {
    /// Default namespace applied when the `:` separator is omitted.
    pub const DEFAULT_NAMESPACE: &'static str = "arctypon";

    /// Parse and validate a `namespace:path` string at compile time or runtime.
    ///
    /// If `:` is omitted, [`Self::DEFAULT_NAMESPACE`] (`"arctypon"`) is prepended.
    pub const fn parse(raw: &str) -> Result<Self, ResourceIdError> {
        let bytes = raw.as_bytes();
        let mut colon_idx: Option<usize> = None;
        let mut i = 0;

        while i < bytes.len() {
            if bytes[i] == b':' {
                if colon_idx.is_some() {
                    return Err(ResourceIdError::MultipleColons);
                }
                colon_idx = Some(i);
            }
            i += 1;
        }

        let (ns_bytes, path_bytes) = match colon_idx {
            Some(idx) => {
                let (ns, rest) = bytes.split_at(idx);
                let (_, path) = rest.split_at(1);
                (ns, path)
            }
            None => (Self::DEFAULT_NAMESPACE.as_bytes(), bytes),
        };

        Self::from_raw_parts(ns_bytes, path_bytes)
    }

    /// Construct a [`ResourceId`] from explicit namespace and path byte slices.
    pub const fn from_raw_parts(ns: &[u8], path: &[u8]) -> Result<Self, ResourceIdError> {
        if ns.is_empty() || path.is_empty() {
            return Err(ResourceIdError::EmptySegment);
        }
        if ns.len() > MAX_NAMESPACE_LEN {
            return Err(ResourceIdError::NamespaceTooLong);
        }
        if path.len() > MAX_PATH_LEN {
            return Err(ResourceIdError::PathTooLong);
        }

        let mut ns_buf = [0u8; MAX_NAMESPACE_LEN];
        let mut i = 0;
        while i < ns.len() {
            let b = ns[i];
            if !is_valid_ns_byte(b) {
                return Err(ResourceIdError::InvalidCharacter);
            }
            ns_buf[i] = b;
            i += 1;
        }

        let mut path_buf = [0u8; MAX_PATH_LEN];
        let mut j = 0;
        while j < path.len() {
            let b = path[j];
            if !is_valid_path_byte(b) {
                return Err(ResourceIdError::InvalidCharacter);
            }
            if b == b'.' && j > 0 && path[j - 1] == b'.' {
                return Err(ResourceIdError::PathTraversalDetected);
            }
            path_buf[j] = b;
            j += 1;
        }

        let hash = compute_fnv1a(ns, path);

        Ok(Self {
            ns_buf,
            ns_len: ns.len() as u8,
            path_buf,
            path_len: path.len() as u8,
            hash,
        })
    }

    /// Return the namespace segment as a string slice.
    #[inline]
    pub fn namespace(&self) -> &str {
        let len = usize::from(self.ns_len);
        // All bytes are validated ASCII (`a-z`, `0-9`, `_`, `-`), which is always valid UTF-8.
        match core::str::from_utf8(&self.ns_buf[..len]) {
            Ok(s) => s,
            Err(_) => Self::DEFAULT_NAMESPACE,
        }
    }

    /// Return the path segment as a string slice.
    #[inline]
    pub fn path(&self) -> &str {
        let len = usize::from(self.path_len);
        core::str::from_utf8(&self.path_buf[..len]).unwrap_or_default()
    }

    /// Return the precomputed deterministic FNV-1a 64-bit hash.
    #[inline]
    pub const fn fast_hash(&self) -> u64 {
        self.hash
    }
}

impl fmt::Debug for ResourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ResourceId(\"{}:{}\" @ {:#018x})",
            self.namespace(),
            self.path(),
            self.hash
        )
    }
}

impl fmt::Display for ResourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.namespace(), self.path())
    }
}

impl Serialize for ResourceId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // 組合為 STACK 上的緊湊 "namespace:path" 字串切片，零堆積配置
        let mut buf = [0u8; MAX_NAMESPACE_LEN + 1 + MAX_PATH_LEN];
        let ns_len = usize::from(self.ns_len);
        let path_len = usize::from(self.path_len);

        if ns_len > MAX_NAMESPACE_LEN || path_len > MAX_PATH_LEN {
            return Err(serde::ser::Error::custom(
                "resource id segment out of bounds",
            ));
        }

        buf[..ns_len].copy_from_slice(&self.ns_buf[..ns_len]);
        buf[ns_len] = b':';
        buf[ns_len + 1..ns_len + 1 + path_len].copy_from_slice(&self.path_buf[..path_len]);

        let total_len = ns_len + 1 + path_len;
        let text = core::str::from_utf8(&buf[..total_len])
            .map_err(|_| serde::ser::Error::custom("invalid UTF-8 in resource id"))?;
        serializer.serialize_str(text)
    }
}

impl<'de> Deserialize<'de> for ResourceId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = <&str>::deserialize(deserializer)?;
        Self::parse(raw).map_err(|_| de::Error::custom("invalid resource id in archive"))
    }
}

const fn is_valid_ns_byte(b: u8) -> bool {
    matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-')
}

const fn is_valid_path_byte(b: u8) -> bool {
    is_valid_ns_byte(b) || b == b'/' || b == b'.'
}

/// Deterministic FNV-1a 64-bit hash (no random seed; identical across replays).
const fn compute_fnv1a(ns: &[u8], path: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < ns.len() {
        h ^= ns[i] as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    h ^= b':' as u64;
    h = h.wrapping_mul(0x0100_0000_01b3);
    let mut j = 0;
    while j < path.len() {
        h ^= path[j] as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
        j += 1;
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPILE_TIME_ID: ResourceId = match ResourceId::parse("sys:actor/tick") {
        Ok(id) => id,
        Err(_) => panic!("valid constant ResourceId"),
    };

    #[test]
    fn parse_explicit_and_default_namespace() {
        assert_eq!(COMPILE_TIME_ID.namespace(), "sys");
        assert_eq!(COMPILE_TIME_ID.path(), "actor/tick");

        let implicit = ResourceId::parse("policy/quota");
        assert!(implicit.is_ok());
        if let Ok(id) = implicit {
            assert_eq!(id.namespace(), "arctypon");
            assert_eq!(id.path(), "policy/quota");
        }
    }

    #[test]
    fn reject_traversal_and_invalid_chars() {
        assert_eq!(
            ResourceId::parse("sys:../secret"),
            Err(ResourceIdError::PathTraversalDetected)
        );
        assert_eq!(
            ResourceId::parse("Sys:UpperCase"),
            Err(ResourceIdError::InvalidCharacter)
        );
        assert_eq!(
            ResourceId::parse("a:b:c"),
            Err(ResourceIdError::MultipleColons)
        );
        assert_eq!(
            ResourceId::parse(":empty_ns"),
            Err(ResourceIdError::EmptySegment)
        );
    }
}
