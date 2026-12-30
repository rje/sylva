//! Hash maps for keys that are whole numbers, such as cells of a grid or edges of a mesh. Several times faster than those of
//! the standard library, which are made to withstand keys chosen by an attacker.

use std::hash::{BuildHasherDefault, Hasher};

pub type HashMap<K, V> = std::collections::HashMap<K, V, BuildHasherDefault<Quick>>;

#[derive(Clone, Copy, Default)]
pub struct Quick(u64);

impl Quick {
    #[inline]
    fn add(&mut self, v: u64) {
        self.0 = (self.0 ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(26);
    }
}

impl Hasher for Quick {
    #[inline]
    fn finish(&self) -> u64 {
        // The map takes its place from the low bits and a tag from the highest.
        let h = self.0.wrapping_mul(0xD6E8_FEB8_6659_FD93);
        h ^ h >> 32
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes.chunks(8) {
            let mut all = [0; 8];
            all[..b.len()].copy_from_slice(b);
            self.add(u64::from_le_bytes(all));
        }
    }

    #[inline]
    fn write_u8(&mut self, v: u8) { self.add(v.into()); }
    #[inline]
    fn write_u32(&mut self, v: u32) { self.add(v.into()); }
    #[inline]
    fn write_i32(&mut self, v: i32) { self.add(u64::from(v as u32)); }
    #[inline]
    fn write_u64(&mut self, v: u64) { self.add(v); }
    #[inline]
    fn write_i64(&mut self, v: i64) { self.add(v as u64); }
    #[inline]
    fn write_usize(&mut self, v: usize) { self.add(v as u64); }
}
