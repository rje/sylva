//! Light inside a plant, worked out once for everything that asks: how much of the sky and of the sun reaches each place.
//!
//! The plant's surfaces are sorted into a coarse grid, as so much area per volume that faces along each axis, and light is swept through it
//! from every direction. A crown is soft: what single leaves do to each other averages out over the few centimetres of a cell.

use glam::{Mat4, Vec3, Vec3A, Vec4};
use rayon::prelude::*;
use sylva_core::{GeneratedAsset, MeshData};

/// Cells along the longest side, without the empty ones around.
const CELLS: f32 = 56.0;
/// Empty cells around the plant.
const RIM: f32 = 2.0;
/// Leaves of a twig cover each other, so they stop less light than as many spread evenly.
const LOOSE: f32 = 0.6;
/// Pieces along each side that a part is sorted into before it is placed.
const PIECES: usize = 6;

pub(crate) struct CrownLight {
    lo: Vec3,
    cell: f32,
    n: [usize; 3],
    /// Share of the sky's light on a surface facing `n`: `w + xyz · n`.
    sky: Vec<Vec4>,
    /// Share of the sun that arrives from a direction: `w + xyz · direction`.
    sun: Vec<Vec4>,
}

/// Area that light along each axis meets, gathered in one place.
type Piece = (Vec3, Vec3);

/// The surfaces of a mesh, sorted into a few pieces. Of a closed shape light meets only one of two sides.
fn pieces(m: &MeshData, across: f32, out: &mut Vec<Piece>) {
    if m.is_empty() {
        return;
    }
    let (lo, hi) = m.bounds();
    let side = ((hi - lo).max_element() / PIECES as f32).max(across).max(1e-5);
    let mut sums: std::collections::BTreeMap<[i32; 3], (Vec3, Vec3, Vec3, f32)> = std::collections::BTreeMap::new();
    for t in m.indices.as_chunks::<3>().0 {
        let q = t.map(|i| m.positions[i as usize]);
        let (mid, face) = ((q[0] + q[1] + q[2]) / 3.0, (q[1] - q[0]).cross(q[2] - q[0]) * 0.5);
        let s = sums.entry(((mid - lo) / side).as_ivec3().to_array()).or_default();
        let area = face.length();
        *s = (s.0 + mid * area, s.1 + face.abs(), s.2 + face, s.3 + area);
    }
    out.extend(sums.values().filter(|s| s.3 > 0.0).map(|(mid, all, one_way, area)| (*mid / *area, (*all * 0.5).max(one_way.abs()))));
}

impl CrownLight {
    /// `leaves`: with leaves, flowers and fruit, or bare. `sky` lists directions and how bright the sky is there, `suns` other directions.
    pub fn new(asset: &GeneratedAsset, leaves: bool, sky: &[(Vec3, f32)], suns: &[Vec3]) -> Self {
        let (lo, hi) = asset.drawn_bounds();
        let cell = (hi - lo).max_element().max(1e-3) / CELLS;
        let lo = lo - cell * RIM;
        let n = ((hi - lo) / cell + RIM).ceil().max(Vec3::ONE).to_array().map(|v| v as usize);
        let mut g = Self { lo, cell, n, sky: Vec::new(), sun: Vec::new() };
        let mut thick = vec![Vec3A::ZERO; n[0] * n[1] * n[2]];
        let org = &asset.graph.organs;
        let mut body = Vec::new();
        // Nothing shines through a trunk, though the grid sees only its two walls. A bare crown is mostly thin branches with light between them.
        let firm = if leaves { 4.0 } else { 1.0 };
        for t in asset.skeleton_mesh.indices.as_chunks::<3>().0 {
            let q = t.map(|i| asset.skeleton_mesh.positions[i as usize]);
            body.push(((q[0] + q[1] + q[2]) / 3.0, ((q[1] - q[0]).cross(q[2] - q[0]) * (0.25 * firm)).abs()));
        }
        body.iter().for_each(|p| g.put(&mut thick, p));
        let parts: Vec<Vec<Piece>> = asset
            .prototypes
            .par_iter()
            .map(|p| {
                let mut out = Vec::new();
                [&p.wood, &p.foliage, &p.accent][..if leaves { 3 } else { 1 }].iter().for_each(|m| pieces(m, 0.0, &mut out));
                out
            })
            .collect();
        for i in 0..org.len() {
            let Some(p) = parts.get(org.proto_id[i].0 as usize) else { continue };
            let xf: Mat4 = org.matrix(i);
            let (x, y, z) = (xf.x_axis.truncate(), xf.y_axis.truncate(), xf.z_axis.truncate());
            // What faces along an axis of the part faces along the cross product of the other two in the plant.
            let (ax, ay, az) = (y.cross(z).abs(), z.cross(x).abs(), x.cross(y).abs());
            for (at, a) in p {
                // Turned pieces face several ways at once; the root keeps their area.
                let area = (ax * ax * a.x * a.x + ay * ay * a.y * a.y + az * az * a.z * a.z).map(f32::sqrt);
                g.put(&mut thick, &(xf.transform_point3(*at), area));
            }
        }
        let k = LOOSE / (cell * cell);
        thick.iter_mut().for_each(|t| *t *= k);

        // How much gets through to the middle of each cell, for every direction.
        let through: Vec<Vec<f32>> = sky.iter().map(|s| s.0).chain(suns.iter().copied()).collect::<Vec<_>>().par_iter().map(|d| g.sweep(&thick, *d)).collect();
        let (from_sky, from_suns) = through.split_at(sky.len());
        let side = |d: Vec3, k: usize| (d[k / 2] * [1.0, -1.0][k % 2]).max(0.0);
        let all: [f32; 6] = std::array::from_fn(|k| sky.iter().map(|(d, l)| l * side(*d, k)).sum());
        g.sky = (0..thick.len())
            .into_par_iter()
            .map(|c| {
                let mut r = [0.0f32; 6];
                for ((d, l), t) in sky.iter().zip(from_sky) {
                    (0..6).for_each(|k| r[k] += l * side(*d, k) * t[c]);
                }
                (0..6).for_each(|k| r[k] /= all[k].max(1e-9));
                Vec4::new((r[0] - r[1]) * 0.5, (r[2] - r[3]) * 0.5, (r[4] - r[5]) * 0.5, r.iter().sum::<f32>() / 6.0)
            })
            .collect();
        // The straight line nearest to what the suns say.
        let mut a = Mat4::from_diagonal(Vec4::new(0.03, 0.03, 0.03, 1e-4) * suns.len() as f32);
        for s in suns {
            let b = s.extend(1.0);
            a += Mat4::from_cols(b * b.x, b * b.y, b * b.z, b * b.w);
        }
        let solve = a.inverse();
        g.sun = (0..if suns.is_empty() { 0 } else { thick.len() })
            .into_par_iter()
            .map(|c| solve * suns.iter().zip(from_suns).map(|(s, t)| s.extend(1.0) * t[c]).sum::<Vec4>())
            .collect();
        g
    }

    /// Shares a piece among the eight cells around it.
    fn put(&self, thick: &mut [Vec3A], (p, area): &Piece) {
        self.around(*p, |c, w| thick[c] += Vec3A::from(*area) * w);
    }

    fn around(&self, p: Vec3, mut each: impl FnMut(usize, f32)) {
        let q = (p - self.lo) / self.cell - 0.5;
        let f = q - q.floor();
        let at: [[usize; 2]; 3] = std::array::from_fn(|a| [0.0, 1.0].map(|on| (q[a].floor() + on).clamp(0.0, self.n[a] as f32 - 1.0) as usize));
        for c in 0..8usize {
            let on = [c & 1, c >> 1 & 1, c >> 2];
            let w = (0..3).map(|a| if on[a] == 1 { f[a] } else { 1.0 - f[a] }).product();
            each((at[2][on[2]] * self.n[1] + at[1][on[1]]) * self.n[0] + at[0][on[0]], w);
        }
    }

    /// Share of the light coming from `dir` that reaches the middle of each cell. Goes layer by layer, away from the light.
    fn sweep(&self, thick: &[Vec3A], dir: Vec3) -> Vec<f32> {
        let n = self.n;
        let main = dir.abs().max_position();
        let (u, v) = ((main + 1) % 3, (main + 2) % 3);
        let stride = [1, n[0], n[0] * n[1]];
        // From one layer to the next the light moves this far sideways, and passes this length.
        let (du, dv, long) = (dir[u] / dir[main].abs(), dir[v] / dir[main].abs(), 1.0 / dir[main].abs());
        let toward = Vec3A::from(dir * dir);
        let meets = |c: usize| (thick[c] * thick[c]).dot(toward).sqrt() * long;
        let mut depth = vec![0.0f32; thick.len()];
        for step in 1..n[main] {
            let (here, before) = if dir[main] > 0.0 { (n[main] - 1 - step, n[main] - step) } else { (step, step - 1) };
            for j in 0..n[v] {
                let y = j as f32 + dv;
                let (y0, fy) = (y.floor(), y - y.floor());
                for i in 0..n[u] {
                    let x = i as f32 + du;
                    let (x0, fx) = (x.floor(), x - x.floor());
                    let mut sum = 0.0;
                    for (yy, wy) in [(y0, 1.0 - fy), (y0 + 1.0, fy)] {
                        for (xx, wx) in [(x0, 1.0 - fx), (x0 + 1.0, fx)] {
                            // Beyond the grid is open sky.
                            if xx >= 0.0 && yy >= 0.0 && xx < n[u] as f32 && yy < n[v] as f32 {
                                let c = before * stride[main] + yy as usize * stride[v] + xx as usize * stride[u];
                                sum += wx * wy * (depth[c] + 0.5 * meets(c));
                            }
                        }
                    }
                    let c = here * stride[main] + j * stride[v] + i * stride[u];
                    depth[c] = sum + 0.5 * meets(c);
                }
            }
        }
        depth.iter().map(|d| (-d).exp()).collect()
    }

    fn read(&self, of: &[Vec4], p: Vec3) -> Vec4 {
        let mut sum = Vec4::ZERO;
        self.around(p, |c, w| sum += of[c] * w);
        sum
    }

    /// The sky's light around a place inside the crown: `w + xyz · n`.
    pub fn sky(&self, p: Vec3) -> Vec4 {
        self.read(&self.sky, p)
    }

    /// The share of the sky's light on a surface at `p` that faces `n`. Looked up in front of it, so that it does not shade itself.
    pub fn on_surface(&self, p: Vec3, n: Vec3) -> f32 {
        sylva_core::open_to_sky(self.sky(p + n * (1.5 * self.cell)), n).min(1.0)
    }

    /// The share of the sun's light that reaches a surface at `p`: `w + xyz · direction to the sun`. `n` is its normal, shorter where it stands
    /// for surfaces that face many ways.
    pub fn sun_line(&self, p: Vec3, n: Vec3) -> Vec4 {
        self.read(&self.sun, p + n * self.cell)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slab of so many layers of level leaves, one above the other, each two metres wide.
    fn slab(leaves: usize) -> GeneratedAsset {
        let recipe = sylva_core::SpeciesRecipe::from_toml(include_str!("../../../recipes/amanita_mushroom.toml")).unwrap();
        let graph = sylva_growth::grow_plant(&recipe, 1, recipe.age, recipe.season);
        let mut a = crate::mesh_plant(graph, &recipe, recipe.season, crate::MeshOptions::DRAFT, 0.0);
        (a.skeleton_mesh, a.prototypes, a.graph.organs) = Default::default();
        for i in 0..leaves {
            for k in 0..400 {
                let (left, back) = ((k % 20) as f32 * 0.1 - 1.0, (k / 20) as f32 * 0.1 - 1.0);
                let first = a.skeleton_mesh.positions.len() as u32;
                for (x, z) in [(0.0, 0.0), (0.1, 0.0), (0.1, 0.1), (0.0, 0.1)] {
                    a.skeleton_mesh.positions.push(Vec3::new(left + x, i as f32 / leaves as f32, back + z));
                    a.skeleton_mesh.normals.push(Vec3::Y);
                }
                a.skeleton_mesh.indices.extend([0, 2, 1, 0, 3, 2].map(|k| k + first));
            }
        }
        a
    }

    #[test]
    fn light_fades_on_its_way_down_and_not_beside_the_plant() {
        let up = [(Vec3::Y, 1.0), (Vec3::X, 1.0), (Vec3::NEG_X, 1.0), (Vec3::Z, 1.0), (Vec3::NEG_Z, 1.0), (Vec3::NEG_Y, 1.0)];
        let g = CrownLight::new(&slab(12), true, &up, &[]);
        let at = |y: f32| sylva_core::open_to_sky(g.sky(Vec3::new(0.1, y, 0.1)), Vec3::Y);
        assert!(at(1.0) > at(0.7) && at(0.7) > at(0.2), "{} {} {}", at(1.0), at(0.7), at(0.2));
        assert!(sylva_core::open_to_sky(g.sky(Vec3::new(0.0, 1.2, 0.0)), Vec3::Y) > 0.95);
    }
}
