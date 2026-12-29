//! Solids: how deep inside, on a grid. They may have holes and overhangs, and join and wear without any care for faces.

use super::*;
use glam::IVec3;
use rayon::prelude::*;

pub(crate) struct Solid {
    low: Vec3,
    cell: f32,
    size: [usize; 3],
    /// Metres below the skin, less than nothing outside.
    deep: Vec<f32>,
}

const MOST: usize = 60_000_000;

pub(super) fn solid(b: &Block) -> Res<Thing> {
    let inside = b.formula("inside", 0.0)?;
    let (low, high) = (b.vector("low", Vec3::splat(-1.0))?, b.vector("high", Vec3::ONE)?);
    let cell = b.number("cell", 0.05)?.max(1e-4) * if b.scope.world.draft { 2.5 } else { 1.0 };
    let size = ((high - low) / cell).ceil().max(Vec3::ONE).to_array().map(|n| n as usize + 3);
    if size.iter().product::<usize>() > MOST {
        return Err(format!("{} by {} by {} cells are too many; make `cell` larger or the box smaller", size[0], size[1], size[2]));
    }
    let low = low - cell;
    let at = |i: usize| low + Vec3::new((i % size[0]) as f32, (i / size[0] % size[1]) as f32, (i / size[0] / size[1]) as f32) * cell;
    let rim = |i: usize| {
        let p = [i % size[0], i / size[0] % size[1], i / size[0] / size[1]];
        (0..3).any(|k| p[k] == 0 || p[k] + 1 == size[k])
    };
    // Outside the box there is nothing, so that the solid closes.
    let deep = (0..size.iter().product())
        .into_par_iter()
        .map(|i| {
            let v = inside.num(&Place { cell, ..Default::default() }.at(at(i)));
            if rim(i) { v.min(-0.5 * cell) } else { v }
        })
        .collect();
    Ok(Thing { solid: Some(Arc::new(Solid { low, cell, size, deep })), ..Default::default() })
}

/// What stands out is lost first: each step moves the skin toward the middle of what is around it.
pub(super) fn wear(b: &Block) -> Res<Thing> {
    let mut out = Arc::unwrap_or_clone(b.thing("what")?);
    let Some(s) = out.solid.take() else { return Err("what: only a solid can wear".into()) };
    let steps = b.number("steps", 10.0)?.round().max(0.0) as usize;
    let (soft, hollows) = (b.formula("soft", 1.0)?, b.number("hollows", 0.2)?);
    // A step is one cell wide, so finer grids need more of them for as much wear.
    let mut s = Arc::try_unwrap(s).unwrap_or_else(|s| Solid { low: s.low, cell: s.cell, size: s.size, deep: s.deep.clone() });
    let [nx, ny, nz] = s.size;
    let share: Vec<f32> = if b.has("soft") {
        (0..s.deep.len()).into_par_iter().map(|i| if s.deep[i].abs() < s.cell * 6.0 { soft.num(&Place { cell: s.cell, ..Default::default() }.at(s.at(i))).clamp(0.0, 1.0) } else { 1.0 }).collect()
    } else {
        vec![1.0; s.deep.len()]
    };
    let mut next = s.deep.clone();
    for _ in 0..steps {
        let d = &s.deep;
        next.par_chunks_mut(nx * ny).enumerate().filter(|(z, _)| (1..nz - 1).contains(z)).for_each(|(z, layer)| {
            for y in 1..ny - 1 {
                for x in 1..nx - 1 {
                    let i = (z * ny + y) * nx + x;
                    let mean = (d[i - 1] + d[i + 1] + d[i - nx] + d[i + nx] + d[i - nx * ny] + d[i + nx * ny]) / 6.0;
                    let way = (mean - d[i]) * share[i] * 0.8;
                    layer[y * nx + x] = d[i] + if way > 0.0 { way * hollows } else { way };
                }
            }
        });
        std::mem::swap(&mut s.deep, &mut next);
    }
    out.solid = Some(Arc::new(s));
    Ok(out)
}

impl Solid {
    fn at(&self, i: usize) -> Vec3 {
        let [nx, ny, _] = self.size;
        self.low + Vec3::new((i % nx) as f32, (i / nx % ny) as f32, (i / nx / ny) as f32) * self.cell
    }

    /// How deep inside a place is, read between the corners of the grid; beyond the box, the distance to it counts too.
    pub(super) fn deep_at(&self, p: Vec3) -> f32 {
        let [nx, ny, nz] = self.size;
        let q = (p - self.low) / self.cell;
        let held = q.clamp(Vec3::ZERO, Vec3::new((nx - 1) as f32, (ny - 1) as f32, (nz - 1) as f32) - 1e-3);
        let (i, f) = (held.floor().as_uvec3(), held - held.floor());
        let at = |x: usize, y: usize, z: usize| self.deep[((i.z as usize + z) * ny + i.y as usize + y) * nx + i.x as usize + x];
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let row = |y: usize, z: usize| mix(at(0, y, z), at(1, y, z), f.x);
        mix(mix(row(0, 0), row(1, 0), f.y), mix(row(0, 1), row(1, 1), f.y), f.z) - q.distance(held) * self.cell
    }

    /// Spots to fill where two parts touch along an edge only, or the skin would have four faces at one edge there.
    fn touching(&self, level: f32) -> std::collections::HashSet<usize> {
        let [nx, ny, nz] = self.size;
        let step = [1, nx, nx * ny];
        let mut filled = std::collections::HashSet::new();
        // A filled spot may touch the next one.
        for _ in 0..6 {
            let inside = |i: usize| self.deep[i] > level || filled.contains(&i);
            let more: Vec<usize> = (0..nz - 1)
                .into_par_iter()
                .flat_map_iter(|z| {
                    let mut out = Vec::new();
                    for y in 0..ny - 1 {
                        for x in 0..nx - 1 {
                            let i = (z * ny + y) * nx + x;
                            for (u, v) in [(step[0], step[1]), (step[1], step[2]), (step[2], step[0])] {
                                let [a, b, c, d] = [i, i + u, i + u + v, i + v];
                                let across = inside(a);
                                if across == inside(c) && across != inside(b) && inside(b) == inside(d) {
                                    let [p, q] = if across { [b, d] } else { [a, c] };
                                    out.push(if self.deep[p] > self.deep[q] { p } else { q });
                                }
                            }
                        }
                    }
                    out
                })
                .collect();
            if more.is_empty() {
                break;
            }
            filled.extend(more);
        }
        filled
    }

    /// Its skin: one corner in every cell that the surface runs through, one square for every edge it crosses.
    pub(super) fn skin(&self, level: f32) -> Skin {
        let [nx, ny, nz] = self.size;
        let filled = self.touching(level);
        let d = |p: IVec3| {
            let i = (p.z as usize * ny + p.y as usize) * nx + p.x as usize;
            if !filled.is_empty() && filled.contains(&i) { 1e-3 * self.cell } else { self.deep[i] - level }
        };
        let corner = |k: i32| IVec3::new(k & 1, k >> 1 & 1, k >> 2 & 1);
        let found: Vec<Vec<(usize, Vec3)>> = (0..nz - 1)
            .into_par_iter()
            .map(|z| {
                let mut out = Vec::new();
                for y in 0..ny - 1 {
                    for x in 0..nx - 1 {
                        let c = IVec3::new(x as i32, y as i32, z as i32);
                        let v: [f32; 8] = std::array::from_fn(|k| d(c + corner(k as i32)));
                        let full = v.iter().filter(|v| **v > 0.0).count();
                        if full == 0 || full == 8 {
                            continue;
                        }
                        let (mut sum, mut n) = (Vec3::ZERO, 0.0);
                        for a in 0..8i32 {
                            for way in [1, 2, 4] {
                                let e = a | way;
                                if e != a && (v[a as usize] > 0.0) != (v[e as usize] > 0.0) {
                                    let t = v[a as usize] / (v[a as usize] - v[e as usize]);
                                    sum += corner(a).as_vec3().lerp(corner(e).as_vec3(), t);
                                    n += 1.0;
                                }
                            }
                        }
                        out.push(((z * ny + y) * nx + x, self.low + (c.as_vec3() + sum / n) * self.cell));
                    }
                }
                out
            })
            .collect();
        let mut ids: HashMap<usize, u32> = HashMap::new();
        let mut skin = Skin::default();
        for (cell, p) in found.into_iter().flatten() {
            let id = skin.m.positions.len() as u32;
            skin.corner(p, Vec2::new(p.x + p.z, p.y), 0, Place { element: cell as u64, cell: self.cell, ..Default::default() }, id);
            ids.insert(cell, id);
        }
        let mut cells: Vec<usize> = ids.keys().copied().collect();
        cells.sort_unstable();
        let step = [1, nx, nx * ny];
        for c in cells {
            let p = IVec3::new((c % nx) as i32, (c / nx % ny) as i32, (c / nx / ny) as i32);
            for k in 0..3 {
                let (u, v) = ((k + 1) % 3, (k + 2) % 3);
                if p[u] == 0 || p[v] == 0 {
                    continue;
                }
                let (here, there) = (d(p) > 0.0, d(p + IVec3::AXES[k]) > 0.0);
                if here == there {
                    continue;
                }
                let q = [c - step[u] - step[v], c - step[v], c, c - step[u]].map(|c| ids.get(&c).copied());
                if let [Some(a), Some(b), Some(e), Some(f)] = q {
                    let quad = if here { [a, b, e, f] } else { [a, f, e, b] };
                    // Along the shorter diagonal.
                    let len = |i: u32, j: u32| skin.m.positions[i as usize].distance_squared(skin.m.positions[j as usize]);
                    let r = usize::from(len(quad[0], quad[2]) > len(quad[1], quad[3]));
                    skin.face([quad[r], quad[r + 1], quad[(r + 2) % 4]]);
                    skin.face([quad[r], quad[(r + 2) % 4], quad[(r + 3) % 4]]);
                }
            }
        }
        skin.smooth();
        skin
    }
}
