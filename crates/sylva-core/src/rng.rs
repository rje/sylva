//! Deterministic lineage-hashed PRNG.
//!
//! Guarantees bit-identical output regardless of `rayon` thread count and ensures
//! editing or pruning one branch never reshuffles sibling branches.

use glam::Vec3;

/// Stable deterministic identifier derived from lineage hash, NOT allocation order.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct LineageId(pub u64);

impl LineageId {
    #[inline]
    pub const fn root(species_seed: u64) -> Self {
        Self(splitmix64(species_seed ^ 0xA24B_AED4_963E_E407))
    }

    #[inline]
    pub const fn child(self, slot: u32, salt: u64) -> Self {
        Self(splitmix64(
            self.0 ^ ((slot as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)) ^ salt,
        ))
    }

    #[inline]
    pub fn rng(self, stream: u64) -> LineageRng {
        LineageRng::new(splitmix64(self.0 ^ stream.wrapping_mul(0xBF58_476D_1CE4_E5B9)))
    }
}

#[inline]
pub const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[inline]
pub fn hash_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    splitmix64(h)
}

/// Fast deterministic SplitMix64 generator.
#[derive(Clone, Debug)]
pub struct LineageRng {
    state: u64,
}

impl LineageRng {
    #[inline]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        // Upper 24 bits mapped uniformly to [0, 1)
        ((self.next_u64() >> 40) as f32) * (1.0 / ((1u32 << 24) as f32))
    }

    #[inline]
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }

    #[inline]
    pub fn signed(&mut self) -> f32 {
        self.next_f32() * 2.0 - 1.0
    }

    #[inline]
    pub fn chance(&mut self, p: f32) -> bool {
        self.next_f32() < p
    }

    #[inline]
    pub fn range_u32(&mut self, lo: u32, hi_inclusive: u32) -> u32 {
        if hi_inclusive <= lo {
            return lo;
        }
        let span = (hi_inclusive - lo + 1) as u64;
        lo + (self.next_u64() % span) as u32
    }

    /// Roughly Gaussian sample centered at 0 with stddev ~ 1 (sum of 3 uniforms).
    #[inline]
    pub fn normal_approx(&mut self) -> f32 {
        (self.next_f32() + self.next_f32() + self.next_f32() - 1.5) * 2.0
    }

    /// Uniform unit vector on the sphere.
    #[inline]
    pub fn unit_vec3(&mut self) -> Vec3 {
        let z = self.range(-1.0, 1.0);
        let theta = self.range(0.0, std::f32::consts::TAU);
        let r = (1.0 - z * z).max(0.0).sqrt();
        Vec3::new(r * theta.cos(), z, r * theta.sin())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lineage_is_deterministic_and_independent() {
        let r = LineageId::root(42);
        let a1 = r.child(0, 1);
        let a2 = r.child(0, 1);
        let b = r.child(1, 1);
        assert_eq!(a1, a2);
        assert_ne!(a1, b);
    }
}
