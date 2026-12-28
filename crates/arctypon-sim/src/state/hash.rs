//! State hashing for replay verification.

use super::SimState;
use alloc::vec::Vec;

impl SimState {
    /// 計算當前狀態的哈希值 (使用 FNV-1a 算法，無需額外依賴)
    pub fn state_hash(&self) -> u64 {
        // 序列化到 heap (因 sim 已宣告 alloc: yes)
        let bytes: Vec<u8> = postcard::to_allocvec(self).unwrap_or_default();

        // FNV-1a 64-bit hash
        let mut hash: u64 = 0xcbf29ce484222325;
        for &byte in &bytes {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash
    }
}
