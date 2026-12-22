//! Fixed-grid 3D voxel shadow propagation field inspired by Pałubicki et al. (2009).
//!
//! Instead of expensive ray tracing, each foliage bud deposits a pyramidal shadow cone
//! downward through the flat cache-aligned grid in a single linear top-down sweep.

use glam::Vec3;

pub struct VoxelLightGrid {
    pub dims: usize,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    inv_size: Vec3,
    /// Accumulated shadow opacity `S`. Light exposure is `exp(-S)` / `pow(b, S)`.
    shadow: Vec<f32>,
}

impl VoxelLightGrid {
    pub fn new(dims: usize, bounds_min: Vec3, bounds_max: Vec3) -> Self {
        let size = (bounds_max - bounds_min).max(Vec3::splat(0.5));
        Self {
            dims,
            bounds_min,
            bounds_max: bounds_min + size,
            inv_size: (dims as f32) / size,
            shadow: vec![0.0; dims * dims * dims],
        }
    }

    pub fn clear(&mut self) {
        self.shadow.fill(0.0);
    }

    #[inline]
    fn idx(&self, x: usize, y: usize, z: usize) -> usize {
        (y * self.dims + z) * self.dims + x
    }

    #[inline]
    fn world_to_cell(&self, p: Vec3) -> Option<(usize, usize, usize)> {
        let rel = (p - self.bounds_min) * self.inv_size;
        if rel.x < 0.0 || rel.y < 0.0 || rel.z < 0.0 {
            return None;
        }
        let x = rel.x as usize;
        let y = rel.y as usize;
        let z = rel.z as usize;
        if x >= self.dims || y >= self.dims || z >= self.dims {
            return None;
        }
        Some((x, y, z))
    }

    /// Deposit a bud/foliage cluster casting a soft pyramidal shadow downward.
    pub fn deposit_shadow(&mut self, pos: Vec3, weight: f32) {
        let Some((cx, cy, cz)) = self.world_to_cell(pos) else {
            return;
        };
        let d = self.dims as isize;
        let mut atten = weight;
        // Propagate up to 6 layers down with widening footprint
        for dy in 0..=6isize {
            let y = cy as isize - dy;
            if y < 0 {
                break;
            }
            let r = (dy / 2).min(2);
            let w = atten / ((2 * r + 1) as f32 * 0.65);
            for dz in -r..=r {
                let z = cz as isize + dz;
                if z < 0 || z >= d {
                    continue;
                }
                for dx in -r..=r {
                    let x = cx as isize + dx;
                    if x < 0 || x >= d {
                        continue;
                    }
                    let fall = if dx == 0 && dz == 0 { 1.0 } else { 0.45 };
                    let i = self.idx(x as usize, y as usize, z as usize);
                    self.shadow[i] += w * fall;
                }
            }
            atten *= 0.68;
        }
    }

    /// Query normalized light exposure `Q` in `[0, 1]`.
    #[inline]
    pub fn light_at(&self, pos: Vec3) -> f32 {
        let Some((x, y, z)) = self.world_to_cell(pos) else {
            return 1.0;
        };
        let s = self.shadow[self.idx(x, y, z)];
        (-s * 0.62).exp().clamp(0.02, 1.0)
    }

    /// Sample normalized gradient pointing toward brighter sky/free space.
    pub fn light_gradient(&self, pos: Vec3) -> Vec3 {
        let step = (self.bounds_max.x - self.bounds_min.x) / self.dims as f32;
        let dx = self.light_at(pos + Vec3::X * step) - self.light_at(pos - Vec3::X * step);
        let dy = self.light_at(pos + Vec3::Y * step) - self.light_at(pos - Vec3::Y * step);
        let dz = self.light_at(pos + Vec3::Z * step) - self.light_at(pos - Vec3::Z * step);
        Vec3::new(dx, dy + 0.15, dz).normalize_or(Vec3::Y)
    }
}
