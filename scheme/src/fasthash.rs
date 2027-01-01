//! 名前 (短い文字列) を引く表のための, 速いハッシュ (FNV-1a).
//!
//! 変数と手続きの名前は, 評価の 1 歩ごとに引きます. 名前は自分の Lisp のコードから来るので,
//! 標準のハッシュの, わざと衝突させる入力への備えは要りません.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// 名前から引く表.
pub type NameMap<K, V> = HashMap<K, V, BuildHasherDefault<NameHasher>>;

/// FNV-1a のハッシュ.
pub struct NameHasher(u64);

impl Default for NameHasher {
    fn default() -> Self {
        NameHasher(0xcbf2_9ce4_8422_2325)
    }
}

impl Hasher for NameHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}
