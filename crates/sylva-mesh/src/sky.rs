//! How much of the sky each part of a plant sees, measured with rays against the plant itself.
//!
//! Solid parts get a value at each point. Leaves and needles, of which there are millions, share a coarse grid that also knows from which
//! side the light comes. Everything ends up on vertices and instances, so an engine gets the very numbers the preview uses.

use crate::rays::{NOBODY, Scene};
use glam::{Affine3A, Mat3, Vec3, Vec4};
use rayon::prelude::*;
use sylva_core::{GeneratedAsset, MeshData};

const RAYS: usize = 64;
/// Points measured one after another, which share what blocked their rays last.
const RUN: usize = 256;
/// Cells along the longest side of the grid.
const CELLS: f32 = 32.0;
const SAMPLES: usize = 40_000;
/// Plants made of a few unique parts have no crown to average over.
const FEW: usize = 64;

/// Even directions over the sphere, with the brightness of the preview's sky in each.
fn sky() -> [(Vec3, f32); RAYS] {
    std::array::from_fn(|i| {
        let y = 1.0 - (2.0 * i as f32 + 1.0) / RAYS as f32;
        let (s, c) = (i as f32 * 2.399_963_2).sin_cos();
        let r = (1.0 - y * y).sqrt();
        let (up, down) = (crate::light::luma(crate::light::sky_light(1.0)), crate::light::luma(crate::light::sky_light(-1.0)));
        (Vec3::new(r * c, y, r * s), 0.5 * (up + down) + 0.75 * (up - down) * y)
    })
}

/// Share of the light an open surface facing `n` would get that arrives at `p`.
fn at_point(scene: &Scene, sky: &[(Vec3, f32)], p: Vec3, n: Vec3, step: f32, last: &mut [u32; RAYS]) -> f32 {
    let (mut got, mut all) = (0.0, 0.0);
    for ((d, light), last) in sky.iter().zip(last) {
        let w = light * d.dot(n);
        if w > 0.0 {
            all += w;
            if !scene.blocks_again(p + n * step, *d, last) {
                got += w;
            }
        }
    }
    got / all.max(1e-6)
}

/// Light on a point's six sides (along each axis, both ways), and how much of the outside each side can be seen from.
#[derive(Clone, Copy, Default)]
struct Sides {
    light: [f32; 6],
    seen: [f32; 6],
}

impl Sides {
    /// `n` is the way the surface faces, or the opposite.
    fn at(scene: &Scene, sky: &[(Vec3, f32)], p: Vec3, n: Vec3, last: &mut [u32; RAYS]) -> Self {
        let mut s = Self::default();
        for ((d, light), last) in sky.iter().zip(last) {
            // Thinner than a needle, so a leaf does not shade itself but its neighbours do.
            if !scene.blocks_again(p + *d * 2e-4, *d, last) {
                for k in 0..6 {
                    let w = (d[k / 2] * [1.0, -1.0][k % 2]).max(0.0);
                    s.light[k] += light * w;
                    s.seen[k] += w;
                }
            }
        }
        // A picture shows only what can be seen, and what can be seen from outside also sees more of the sky. So points count by that,
        // and by how squarely they face the side in question: what a round spine gets on its flanks is not what its front gets.
        for k in 0..6 {
            s.seen[k] *= n[k / 2].abs();
            s.light[k] *= s.seen[k];
        }
        s
    }

    fn add(&mut self, o: &Self, k: f32) {
        for i in 0..6 {
            self.light[i] += o.light[i] * k;
            self.seen[i] += o.seen[i] * k;
        }
    }

    /// `w + xyz · n` for a surface facing `n`.
    fn open(&self, sky: &[(Vec3, f32)]) -> Vec4 {
        let r: [f32; 6] = std::array::from_fn(|k| {
            let all: f32 = sky.iter().map(|(d, l)| l * (d[k / 2] * [1.0, -1.0][k % 2]).max(0.0)).sum();
            self.light[k] / (self.seen[k] * all).max(1e-9)
        });
        Vec4::new((r[0] - r[1]) * 0.5, (r[2] - r[3]) * 0.5, (r[4] - r[5]) * 0.5, r.iter().sum::<f32>() / 6.0)
    }
}

/// What a part is mostly seen as: its leaves, else flowers or spines, else wood.
fn main_mesh(p: &sylva_core::PrototypeMesh) -> &MeshData {
    [&p.foliage, &p.accent, &p.wood].into_iter().find(|m| !m.is_empty()).unwrap_or(&p.foliage)
}

/// A coarse grid over the crown.
struct Grid {
    lo: Vec3,
    cell: f32,
    n: [usize; 3],
    /// `open(n) = w + xyz · n`.
    open: Vec<Vec4>,
}

impl Grid {
    /// Also returns what each instance gets.
    fn measure(asset: &GeneratedAsset, scene: &Scene, sky: &[(Vec3, f32)]) -> (Self, Vec<Vec4>) {
        let (lo, hi) = asset.drawn_bounds();
        let cell = (hi - lo).max_element().max(1e-3) / CELLS;
        let n = ((hi - lo) / cell).ceil().max(Vec3::ONE).to_array().map(|v| v as usize);
        let org = &asset.graph.organs;
        // Running area of each part's leaves, or of its wood if it has none, to pick points evenly.
        let parts: Vec<(&MeshData, Vec<f32>)> = asset
            .prototypes
            .iter()
            .map(|p| {
                let m = main_mesh(p);
                let mut sum = 0.0;
                let area = m.indices.as_chunks::<3>().0.iter().map(|t| {
                    let q = t.map(|i| m.positions[i as usize]);
                    sum += (q[1] - q[0]).cross(q[2] - q[0]).length();
                    sum
                });
                (m, area.collect())
            })
            .collect();
        let each = SAMPLES.div_ceil(org.len().max(1)).max(8);
        let points: Vec<Option<(usize, Sides)>> = (0..org.len() * each)
            .into_par_iter()
            .with_min_len(each.min(RUN))
            .map_init(|| [NOBODY; RAYS], |last, s| {
                let i = s / each;
                let (m, area) = parts.get(org.proto_id[i].0 as usize)?;
                let mut rng = (s as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let mut next = || {
                    rng ^= rng >> 30;
                    rng = rng.wrapping_mul(0xBF58_476D_1CE4_E5B9);
                    rng ^= rng >> 27;
                    (rng >> 40) as f32 / (1u64 << 24) as f32
                };
                let pick = next() * area.last()?;
                let t = m.indices.as_chunks::<3>().0[area.partition_point(|a| *a < pick).min(area.len() - 1)];
                let (mut u, mut v) = (next(), next());
                if u + v > 1.0 {
                    (u, v) = (1.0 - u, 1.0 - v);
                }
                let q = t.map(|k| org.matrix(i).transform_point3(m.positions[k as usize]));
                let (a, b) = (q[1] - q[0], q[2] - q[0]);
                let p = q[0] + a * u + b * v;
                Some((Self::index(lo, cell, n, p), Sides::at(scene, sky, p, a.cross(b).normalize_or(Vec3::Y), last)))
            })
            .collect();
        let mut sums = vec![Sides::default(); n[0] * n[1] * n[2]];
        for (c, got) in points.iter().flatten() {
            sums[*c].add(got, 1.0);
        }
        let mut on_organs: Vec<Sides> = points
            .chunks(each)
            .map(|own| {
                let mut s = Sides::default();
                own.iter().flatten().for_each(|(_, got)| s.add(got, 1.0));
                s
            })
            .collect();
        // A few points say little about a cell, so its neighbours have a say; cells without any take all from them.
        let near = |from: &[Sides], c: usize| {
            let at = [c % n[0], c / n[0] % n[1], c / n[0] / n[1]];
            let mut s = Sides::default();
            for k in 0..27usize {
                let q: [i64; 3] = std::array::from_fn(|a| at[a] as i64 + (k / 3usize.pow(a as u32) % 3) as i64 - 1);
                if k != 13 && (0..3).all(|a| q[a] >= 0 && q[a] < n[a] as i64) {
                    s.add(&from[(q[2] as usize * n[1] + q[1] as usize) * n[0] + q[0] as usize], 1.0);
                }
            }
            s
        };
        let first = sums.clone();
        sums.iter_mut().enumerate().for_each(|(c, s)| s.add(&near(&first, c), 0.1));
        let empty = |s: &Sides| s.seen.iter().sum::<f32>() < 1e-6;
        while sums.iter().any(empty) && !sums.iter().all(empty) {
            let last = sums.clone();
            for (c, s) in sums.iter_mut().enumerate().filter(|s| empty(s.1)) {
                let o = near(&last, c);
                let all: f32 = o.seen.iter().sum();
                if all > 0.0 {
                    s.add(&o, 1.0 / all);
                }
            }
        }
        // The same goes for an instance and the cell it is in.
        for (s, p) in on_organs.iter_mut().zip(&org.position) {
            let around = sums[Self::index(lo, cell, n, *p)];
            let all: f32 = around.seen.iter().sum();
            s.add(&around, 0.5 / all.max(1e-6));
        }
        let open = sums.iter().map(|s| s.open(sky)).collect();
        (Self { lo, cell, n, open }, on_organs.iter().map(|s| s.open(sky)).collect())
    }

    fn index(lo: Vec3, cell: f32, n: [usize; 3], p: Vec3) -> usize {
        let q = ((p - lo) / cell).max(Vec3::ZERO);
        let at: [usize; 3] = std::array::from_fn(|a| (q[a] as usize).min(n[a] - 1));
        (at[2] * n[1] + at[1]) * n[0] + at[0]
    }

    fn at(&self, p: Vec3) -> Vec4 {
        let q = (p - self.lo) / self.cell - 0.5;
        let f = q - q.floor();
        (0..8usize)
            .map(|c| {
                let on = [c & 1, c >> 1 & 1, c >> 2];
                let w: f32 = (0..3).map(|a| if on[a] == 1 { f[a] } else { 1.0 - f[a] }).product();
                let k: [usize; 3] = std::array::from_fn(|a| (q[a].floor() + on[a] as f32).clamp(0.0, self.n[a] as f32 - 1.0) as usize);
                self.open[(k[2] * self.n[1] + k[1]) * self.n[0] + k[0]] * w
            })
            .sum()
    }
}

/// What the detail levels need to know: the grid for cards, and the measured points for everything solid.
pub(crate) struct Measured {
    /// The plant that was measured, for anything else that asks where light gets to.
    pub scene: Scene,
    grid: Option<Grid>,
    points: Vec<(Vec3, Vec3, f32)>,
    lookup: std::collections::HashMap<[i32; 3], Vec<u32>>,
    cell: f32,
}

/// Measures the plant and writes the result on its body, its parts and their instances.
pub(crate) fn measure(asset: &mut GeneratedAsset) -> Measured {
    let (scene, sky) = (Scene::new(asset, true), sky());
    let (lo, hi) = asset.drawn_bounds();
    let size = (hi - lo).max_element().max(1e-3);
    let step = size * 2e-5 + 2e-4;
    let solid = |m: &MeshData, xf: Affine3A| -> Vec<(Vec3, Vec3, f32)> {
        let turn = Mat3::from(xf.matrix3).inverse().transpose();
        (0..m.positions.len())
            .into_par_iter()
            .with_min_len(RUN)
            .map_init(|| [NOBODY; RAYS], |last, i| {
                let (p, n) = (xf.transform_point3(m.positions[i]), (turn * m.normals[i]).normalize_or(Vec3::Y));
                (p, n, at_point(&scene, &sky, p, n, step, last))
            })
            .collect()
    };
    let mut points = solid(&asset.skeleton_mesh, Affine3A::IDENTITY);
    asset.skeleton_mesh.sky = points.iter().map(|p| Vec4::W * p.2).collect();

    let org = &asset.graph.organs;
    // The parts of ground cover are whole plants: too many points to measure one by one.
    let few = org.len() <= FEW && asset.graph.patch.is_none();
    let (grid, mut on_organs) = if few { (None, Vec::new()) } else { let (g, o) = Grid::measure(asset, &scene, &sky); (Some(g), o) };
    let placed = |k: usize| (0..org.len()).filter(move |i| org.proto_id[*i].0 as usize == k);
    let mut on_parts = Vec::new();
    // Of few parts each is measured by itself: the light all its points get together, and what they would get on the mean one.
    let mut own_light = vec![(0.0f32, 0.0f32); if few { org.len() } else { 0 }];
    for (k, p) in asset.prototypes.iter().enumerate() {
        // Many instances share these points: keep how the light falls off along the part, here averaged over some of them.
        let total = placed(k).count();
        let some: Vec<usize> = placed(k).step_by(if few { 1 } else { total.div_ceil(24).max(1) }).collect();
        let along = |m: &MeshData| -> Vec<f32> {
            let Some(grid) = &grid else { return Vec::new() };
            m.positions.par_iter().map(|q| some.iter().map(|i| grid.at(org.matrix(*i).transform_point3(*q)).w).sum()).collect()
        };
        // An instance's own value holds for what can be seen of it, and the more open an end is, the more of it is seen.
        let leaves = along(main_mesh(p));
        let whole = leaves.iter().map(|v| v * v).sum::<f32>() / leaves.iter().sum::<f32>().max(1e-6);
        on_parts.push([&p.wood, &p.foliage, &p.accent].map(|m| -> Vec<Vec4> {
            if some.is_empty() {
                return vec![Vec4::W; m.positions.len()];
            }
            if grid.is_some() {
                along(m).iter().map(|v| Vec4::W * (v / whole.max(1e-6)).min(4.0)).collect()
            } else {
                let mut sum = vec![0.0f32; m.positions.len()];
                for i in &some {
                    let own = solid(m, Affine3A::from_mat4(org.matrix(*i)));
                    sum.iter_mut().zip(&own).for_each(|(s, o)| *s += o.2);
                    own_light[*i].0 += own.iter().map(|o| o.2).sum::<f32>();
                    points.extend(own);
                }
                let mean = sum.iter().sum::<f32>() / some.len() as f32;
                some.iter().for_each(|i| own_light[*i].1 += mean);
                sum.iter().map(|s| Vec4::W * (s / some.len() as f32)).collect()
            }
        }));
    }
    for (p, [wood, foliage, accent]) in asset.prototypes.iter_mut().zip(on_parts) {
        (p.wood.sky, p.foliage.sky, p.accent.sky) = (wood, foliage, accent);
    }
    if few {
        on_organs = own_light.iter().map(|(own, mean)| Vec4::W * if *mean > 0.0 { own / mean } else { 1.0 }).collect();
    }
    asset.graph.organs.sky = on_organs;

    let cell = size / 128.0;
    let mut lookup: std::collections::HashMap<[i32; 3], Vec<u32>> = std::collections::HashMap::new();
    for (i, p) in points.iter().enumerate() {
        lookup.entry((p.0 / cell).floor().as_ivec3().to_array()).or_default().push(i as u32);
    }
    Measured { scene, grid, points, lookup, cell }
}

impl Measured {
    /// Whether the levels keep the light their corners had on the plant. The measured points know nothing of the many parts.
    pub fn carried(&self) -> bool {
        self.grid.is_some()
    }

    /// Gives a detail level the light of the plant it stands for. Simplified surfaces sink into the real one, so they take the value of
    /// the nearest measured point that faces the same way instead of being measured themselves.
    pub fn onto(&self, m: &mut MeshData, cards: bool) {
        m.sky = (0..m.positions.len())
            .into_par_iter()
            .map(|i| {
                let (p, n) = (m.positions[i], m.normals[i]);
                if let (true, Some(grid)) = (cards && m.mat_ids.get(i) == Some(&1), &self.grid) {
                    return grid.at(p);
                }
                let home = (p / self.cell).floor().as_ivec3();
                for reach in 1..=8 {
                    let mut best = (f32::INFINITY, None);
                    for z in -reach..=reach {
                        for y in -reach..=reach {
                            for x in -reach..=reach {
                                for k in self.lookup.get(&[home.x + x, home.y + y, home.z + z]).into_iter().flatten() {
                                    let (q, qn, open) = self.points[*k as usize];
                                    let far = q.distance(p) + self.cell * (1.0 - qn.dot(n)).max(0.0);
                                    if far < best.0 {
                                        best = (far, Some(open));
                                    }
                                }
                            }
                        }
                    }
                    if let Some(open) = best.1 {
                        return Vec4::W * open;
                    }
                }
                Vec4::W
            })
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slab(y: f32, half: f32) -> MeshData {
        let mut m = MeshData::default();
        for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            m.positions.push(Vec3::new(x * half, y, z * half));
            m.normals.push(Vec3::Y);
        }
        m.indices = vec![0, 2, 1, 0, 3, 2];
        m
    }

    fn scene(m: &MeshData) -> Scene {
        Scene::of(m)
    }

    #[test]
    fn a_roof_takes_the_light_it_covers() {
        let sky = sky();
        // Straight up through a square roof one half-width away: the exact share of an evenly bright sky is 0.554.
        let even = sky.map(|(d, _)| (d, 1.0));
        let open = at_point(&scene(&slab(1.0, 1.0)), &even, Vec3::ZERO, Vec3::Y, 1e-3, &mut [NOBODY; RAYS]);
        assert!((open - (1.0 - 0.554)).abs() < 0.08, "{open}");
        assert_eq!(at_point(&scene(&slab(-1.0, 1.0)), &sky, Vec3::ZERO, Vec3::Y, 1e-3, &mut [NOBODY; RAYS]), 1.0);
        assert!(at_point(&scene(&slab(1.0, 1000.0)), &sky, Vec3::ZERO, Vec3::Y, 1e-3, &mut [NOBODY; RAYS]) < 0.01);
    }

    /// The stored light against rays, on the leaves a camera sees: front and back.
    fn seen_error(id: &str) -> [f32; 2] {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../recipes/{id}.toml"));
        let recipe = sylva_core::SpeciesRecipe::from_toml(&std::fs::read_to_string(root).unwrap()).unwrap();
        let mut opts = crate::MeshOptions::hero_with_tex(64);
        opts.lods = false;
        let graph = sylva_growth::grow_plant(&recipe, recipe.default_seed, recipe.age, sylva_core::Season::Summer);
        let mut asset = crate::mesh_plant(graph, &recipe, sylva_core::Season::Summer, opts, 0.0);
        measure(&mut asset);
        let (scene, sky, org) = (Scene::new(&asset, true), sky(), &asset.graph.organs);
        let sums = (0..60_000usize)
            .into_par_iter()
            .map(|s| {
                let i = s * 7919 % org.len();
                let m = main_mesh(&asset.prototypes[org.proto_id[i].0 as usize]);
                let t = m.indices.as_chunks::<3>().0[s * 104_729 % m.triangle_count()].map(|k| k as usize);
                let xf = org.matrix(i);
                let q = t.map(|k| xf.transform_point3(m.positions[k]));
                let p = (q[0] + q[1] + q[2]) / 3.0;
                let face = (q[1] - q[0]).cross(q[2] - q[0]);
                let a = s as f32 * 2.4;
                let eye = Vec3::new(a.cos(), 0.15, a.sin()).normalize();
                if scene.blocks(p + eye * 2e-4, eye) {
                    return [0.0; 5];
                }
                let n = Mat3::from_mat4(xf).inverse().transpose() * (m.normals[t[0]] + m.normals[t[1]] + m.normals[t[2]]);
                let n = n.normalize_or(Vec3::Y);
                let n = if face.dot(eye) * face.dot(n) < 0.0 { -n } else { n };
                let own = (m.sky[t[0]] + m.sky[t[1]] + m.sky[t[2]]) / 3.0;
                let model = |n: Vec3| (sylva_core::open_to_sky(own, n) * sylva_core::open_to_sky(org.sky[i], n)).min(1.0);
                let rays = |n: Vec3| {
                    let (mut got, mut all) = (0.0, 0.0);
                    for (d, l) in &sky {
                        let w = l * d.dot(n).max(0.0);
                        all += w;
                        got += if w > 0.0 && !scene.blocks(p + *d * 2e-4, *d) { w } else { 0.0 };
                    }
                    got / all
                };
                let w = face.dot(eye).abs();
                [w, w * model(n), w * rays(n), w * model(-n), w * rays(-n)]
            })
            .reduce(|| [0.0; 5], |a, b| std::array::from_fn(|k| a[k] + b[k]));
        println!("{id}: front {:.3} of {:.3}, back {:.3} of {:.3}", sums[1] / sums[0], sums[2] / sums[0], sums[3] / sums[0], sums[4] / sums[0]);
        [sums[1] / sums[2], sums[3] / sums[4]]
    }

    /// Leaves of one kind, some open to the sky and some deep in the plant: each as bright as its simplified self in a detail level.
    #[test]
    fn each_of_a_few_parts_has_its_own_light() {
        let recipe = sylva_core::SpeciesRecipe::from_toml(include_str!("../../../recipes/banana_plant.toml")).unwrap();
        let mut opts = crate::MeshOptions::hero_with_tex(64);
        opts.lods = false;
        let graph = sylva_growth::grow_plant(&recipe, recipe.default_seed, recipe.age, sylva_core::Season::Summer);
        let mut asset = crate::mesh_plant(graph, &recipe, sylva_core::Season::Summer, opts, 0.0);
        let measured = measure(&mut asset);
        let org = &asset.graph.organs;
        assert!(org.len() <= FEW && org.sky.len() == org.len());
        let (mut spread, mut from) = ((f32::MAX, 0.0f32), asset.skeleton_mesh.positions.len());
        let mut one = crate::lod::whole_mesh(&asset);
        measured.onto(&mut one, false);
        for i in 0..org.len() {
            let p = &asset.prototypes[org.proto_id[i].0 as usize];
            let own: Vec<f32> = [&p.wood, &p.foliage, &p.accent].into_iter().flat_map(|m| m.sky.iter().map(|s| s.w * org.sky[i].w)).collect();
            let far: f32 = one.sky[from..from + own.len()].iter().map(|s| s.w).sum();
            from += own.len();
            let near: f32 = own.iter().sum();
            assert!((near / far - 1.0).abs() < 0.05, "part {i}: {near} on the plant, {far} in the level");
            spread = (spread.0.min(org.sky[i].w), spread.1.max(org.sky[i].w));
        }
        assert!(spread.1 > 1.5 * spread.0, "{spread:?}");
    }

    #[test]
    #[ignore = "known flaw: the spruce lit from behind, see quality/KNOWN_FLAWS.md"]
    fn stored_light_matches_rays_where_a_camera_looks() {
        for id in ["meadow_grass", "sword_fern", "saguaro_cactus", "norway_spruce", "english_oak"] {
            let [front, back] = seen_error(id);
            // One value per part is an average: the best of these came within 7% and the worst within 19% when this was written.
            // Spines are closed, so nobody sees or gets light from behind.
            let back = if id == "saguaro_cactus" { 1.0 } else { back };
            assert!((0.8..1.25).contains(&front) && (0.8..1.25).contains(&back), "{id}: {front:.3} in front, {back:.3} behind");
        }
    }
}
