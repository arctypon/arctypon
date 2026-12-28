//! Zero-allocation serialization using postcard.
//! Serializes payloads directly into a caller-provided stack buffer.

use arctypon_types::ArctyponError;
use serde::Serialize;

/// Maximum size of a serialized message in bytes.
pub const MAX_PAYLOAD_SIZE: usize = 256;

/// A fixed-size buffer for zero-allocation serialization.
pub type PayloadBuffer = [u8; MAX_PAYLOAD_SIZE];

/// Serialize a value into the provided buffer, returning a slice of the valid bytes.
pub fn try_serialize<'a, T: Serialize>(
    val: &T,
    buf: &'a mut PayloadBuffer,
) -> Result<&'a [u8], ArctyponError> {
    // postcard::to_slice 回傳的是 &mut [u8]，轉型為不可變切片
    postcard::to_slice(val, buf)
        .map(|used| &*used)
        .map_err(|_| ArctyponError::InvalidPayload)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use serde::Serialize;

    #[derive(Serialize)]
    struct DummyMsg {
        id: u32,
        data: u16,
    }

    #[test]
    fn zero_alloc_serialization() {
        let msg = DummyMsg { id: 42, data: 7 };
        let mut buf = [0u8; MAX_PAYLOAD_SIZE];

        let encoded = try_serialize(&msg, &mut buf).unwrap();
        // postcard 使用 varint 編碼：42 佔 1 byte，7 佔 1 byte，總計 2 bytes
        assert_eq!(encoded.len(), 2);
    }

    #[test]
    fn payload_too_large() {
        // 使用 Vec 來測試超限（因為 [u8; 300] 沒有實作 Serialize）
        let large_data = alloc::vec![0u8; 300];
        let mut buf = [0u8; MAX_PAYLOAD_SIZE];

        let result = try_serialize(&large_data, &mut buf);
        assert_eq!(result, Err(ArctyponError::InvalidPayload));
    }
}
