//! Solids: how deep inside, on a grid. They may have holes and overhangs, and join and wear without any care for faces.

use super::*;
use glam::IVec3;
use rayon::prelude::*;
use sylva_core::formula::ROW;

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
    let s = Solid::fill(low, high, cell, |at| {
        let places: Vec<Place> = at.iter().map(|p| Place { cell, ..Default::default() }.at(*p)).collect();
        inside.row::<1>(&places).into_iter().map(|[v]| v.x).collect()
    })?;
    Ok(Thing { solid: Some(Arc::new(s)), ..Default::default() })
}

/// Joins solids or closed surfaces into one solid, takes others out of it, and keeps what lies within a third kind.
pub(super) fn blend(b: &Block) -> Res<Thing> {
    let all = |input: &str| -> Res<Vec<Arc<Thing>>> { if b.has(input) { b.names(input)?.into_iter().map(|n| b.scope.thing(n)).collect() } else { Ok(vec![]) } };
    let (of, cut, within) = (all("of")?, all("cut")?, all("within")?);
    let soft = b.number("soft", 0.0)?.max(0.0);
    let boxes: Vec<(Vec3, Vec3)> = of.iter().filter_map(|t| reach(t)).collect();
    let Some((low, high)) = boxes.into_iter().reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) else { return Err("of: there is nothing to join".into()) };
    let cell = cell_for(b, low, high)?;
    // Parts further apart than the seam is wide do not know of each other.
    let band = (1.5 * soft).max(3.0 * cell);
    let solids = |all: &[Arc<Thing>]| all.iter().map(|t| of_thing(t, cell, band)).collect::<Res<Vec<_>>>();
    let (of, cut, within) = (solids(&of)?, solids(&cut)?, solids(&within)?);
    let more = |a: f32, b: f32| more(a, b, soft.max(1.5 * cell));
    let s = Solid::fill(low - 0.25 * soft, high + 0.25 * soft, cell, each(|p| {
        let mut d = of.iter().map(|s| s.deep_at(p)).reduce(more).unwrap_or(-band);
        d = cut.iter().fold(d, |d, s| -more(-d, s.deep_at(p)));
        within.iter().fold(d, |d, s| -more(-d, -s.deep_at(p)))
    }))?;
    Ok(Thing { solid: Some(Arc::new(s)), ..Default::default() })
}

/// The larger of two depths, with a seam `soft` wide where they are alike. An edge sharper than the grid would come out ragged.
fn more(a: f32, b: f32, soft: f32) -> f32 {
    let near = (soft - (a - b).abs()).max(0.0) / soft;
    a.max(b) + near * near * soft * 0.25
}

/// Breaks a solid or closed surface into pieces with flat faces between them. Each is a copy of its own.
pub(super) fn fracture(b: &Block) -> Res<Thing> {
    let what = b.thing("what")?;
    let Some((low, high)) = reach(&what) else { return Err("what: there is nothing to break".into()) };
    let cell = cell_for(b, low, high)?;
    let whole = of_thing(&what, cell, 3.0 * cell)?;
    let gap = b.number("gap", 0.0)?.max(0.0);
    let mids: Vec<Vec3> = if b.has("at") {
        b.thing("at")?.points.iter().map(|p| p.at).collect()
    } else {
        // One to each box of a grid, anywhere in it.
        let size = b.vector("size", Vec3::splat((high - low).max_element() / 4.0))?.max(Vec3::splat(2.0 * cell));
        let n = ((high - low) / size).ceil().max(Vec3::ONE);
        let step = (high - low) / n;
        let n = n.as_uvec3();
        if n.element_product() > 4000 {
            return Err(format!("{} pieces are too many; make `size` larger", n.element_product()));
        }
        let mut rng = sylva_core::LineageRng::new(b.seed);
        (0..n.element_product()).map(|i| {
            let c = Vec3::new((i % n.x) as f32, (i / n.x % n.y) as f32, (i / n.x / n.y) as f32);
            low + (c + Vec3::new(rng.next_f32(), rng.next_f32(), rng.next_f32())) * step
        }).collect()
    };
    let less = |a: f32, b: f32| -more(-a, -b, 2.0 * cell);
    // How deep inside the room of one piece a place is.
    let room = |k: usize, p: Vec3| mids.iter().enumerate().filter(|(j, m)| *j != k && **m != mids[k]).map(|(_, m)| ((*m + mids[k]) * 0.5 - p).dot((*m - mids[k]).normalize())).fold(1e3, less) - 0.5 * gap;
    let owner: Vec<u32> = (0..whole.deep.len()).into_par_iter().map(|i| {
        if whole.deep[i] <= -2.0 * cell {
            return u32::MAX;
        }
        let p = whole.at(i);
        (0..mids.len()).min_by(|a, b| mids[*a].distance_squared(p).total_cmp(&mids[*b].distance_squared(p))).map_or(u32::MAX, |k| k as u32)
    }).collect();
    let mut boxes = vec![(Vec3::INFINITY, Vec3::NEG_INFINITY); mids.len()];
    for (i, k) in owner.iter().enumerate().filter(|(_, k)| **k != u32::MAX) {
        let (p, b) = (whole.at(i), &mut boxes[*k as usize]);
        *b = (b.0.min(p), b.1.max(p));
    }
    let pieces: Vec<Option<(Vec3, f32, Solid)>> = boxes.into_par_iter().enumerate().map(|(k, (lo, hi))| {
        if lo.x > hi.x {
            return Ok(None);
        }
        let mut s = Solid::fill(lo, hi, cell, each(|p| less(whole.deep_at(p), room(k, p))))?;
        let (sum, n) = (0..s.deep.len()).filter(|i| s.deep[*i] > 0.0).fold((Vec3::ZERO, 0u32), |(sum, n), i| (sum + s.at(i), n + 1));
        // Crumbs of a few cells have no shape.
        if n < 8 {
            return Ok(None);
        }
        let mid = sum / n as f32;
        s.low -= mid;
        Ok(Some((mid, (n as f32).cbrt() * cell, s)))
    }).collect::<Res<_>>()?;
    let mut out = Thing::default();
    let n = pieces.iter().flatten().count() as f32;
    for (i, (mid, wide, s)) in pieces.into_iter().flatten().enumerate() {
        let place = Place { element: splitmix64(b.seed ^ i as u64), ..Default::default() }.with(sylva_core::formula::I, i as f32).with(sylva_core::formula::N, n).with(sylva_core::formula::R, wide).at(mid);
        out.points.push(Point { at: mid, out: Vec3::Y, up: Vec3::Z, place, outline: None, seat: None, under: None, bark: false });
        let piece = Arc::new(Thing { solid: Some(Arc::new(s)), ..Default::default() });
        out.copies.push(Copied { piece, name: "Piece".into(), at: mid, turn: Quat::IDENTITY, size: Vec3::ONE, tint: 0.0, still: what.still, plumb: false, seat: None, room: None });
    }
    Ok(out)
}

/// `cell`, or as fine as shows a thing of this size well.
fn cell_for(b: &Block, low: Vec3, high: Vec3) -> Res<f32> {
    Ok(b.number("cell", (high - low).max_element() / 80.0)?.max(1e-4) * if b.scope.world.draft { 2.5 } else { 1.0 })
}

/// The box round a thing and what it carries.
fn reach(t: &Thing) -> Option<(Vec3, Vec3)> {
    if let Some(s) = &t.solid && t.skin.m.positions.is_empty() && t.copies.is_empty() {
        return Some((s.low, s.low + Vec3::from_array(s.size.map(|n| (n - 1) as f32)) * s.cell));
    }
    let skin = t.whole();
    skin.m.positions.iter().map(|p| (*p, *p)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// A thing as a solid: its own, or what its closed surfaces enclose, with those of the copies it carries. Further than `band` from its skin only the side is known.
fn of_thing(t: &Thing, cell: f32, band: f32) -> Res<Solid> {
    if let Some(s) = &t.solid && t.skin.m.positions.is_empty() && t.copies.is_empty() {
        return Ok(Solid { low: s.low, cell: s.cell, size: s.size, deep: s.deep.clone() });
    }
    let skin = t.whole();
    let m = &skin.m;
    let Some((low, high)) = reach(t) else { return Err("a thing without a surface has no inside".into()) };
    let round = super::probe::Inside::new(t);
    let mut s = Solid::fill(low - band, high + band, cell, each(|p| if round.count(p) > 0 { band } else { -band }))?;
    // Near the skin the distance is exact.
    let [nx, ny, nz] = s.size;
    let mut near = vec![band; s.deep.len()];
    let tris: Vec<[Vec3; 3]> = m.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| m.positions[i as usize])).collect();
    let from = s.low;
    near.par_chunks_mut(nx * ny).enumerate().for_each(|(z, layer)| {
        let pz = from.z + z as f32 * cell;
        for [a, b, c] in &tris {
            let (lo, hi) = (a.min(*b).min(*c) - band, a.max(*b).max(*c) + band);
            if pz < lo.z || pz > hi.z {
                continue;
            }
            let [x0, y0] = [(lo.x - from.x) / cell, (lo.y - from.y) / cell].map(|v| v.ceil().max(0.0) as usize);
            let [x1, y1] = [(hi.x - from.x) / cell, (hi.y - from.y) / cell].map(|v| v.floor().max(0.0) as usize);
            for y in y0..=y1.min(ny - 1) {
                for x in x0..=x1.min(nx - 1) {
                    let p = from + Vec3::new(x as f32, y as f32, z as f32) * cell;
                    let d = &mut layer[y * nx + x];
                    *d = d.min(off(p, *a, *b, *c));
                }
            }
        }
    });
    debug_assert_eq!(near.len(), nx * ny * nz);
    s.deep.iter_mut().zip(near).for_each(|(d, n)| *d = n.copysign(*d));
    Ok(s)
}

/// How far a place is from a triangle.
fn off(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let n = (b - a).cross(c - a);
    let beside = |a: Vec3, b: Vec3| {
        let ab = b - a;
        p.distance(a + ab * ((p - a).dot(ab) / ab.length_squared().max(1e-20)).clamp(0.0, 1.0))
    };
    let within = [(a, b), (b, c), (c, a)].iter().all(|(a, b)| n.cross(*b - *a).dot(p - *a) >= 0.0);
    if within && n != Vec3::ZERO { (p - a).dot(n.normalize()).abs() } else { beside(a, b).min(beside(b, c)).min(beside(c, a)) }
}

/// What stands out is lost first: each step moves the skin toward the middle of what is around it.
pub(super) fn wear(b: &Block) -> Res<Thing> {
    let mut out = b.own("what")?;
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

/// For what is worked out one spot after the other.
fn each(deep: impl Fn(Vec3) -> f32 + Sync) -> impl Fn(&[Vec3]) -> Vec<f32> + Sync {
    move |at| at.iter().map(|p| deep(*p)).collect()
}

impl Solid {
    /// A box of cells. Outside of it there is nothing, so that the solid closes.
    fn fill(low: Vec3, high: Vec3, cell: f32, deep: impl Fn(&[Vec3]) -> Vec<f32> + Sync) -> Res<Self> {
        let size = ((high - low) / cell).ceil().max(Vec3::ONE).to_array().map(|n| n as usize + 3);
        if size.iter().product::<usize>() > MOST {
            return Err(format!("{} by {} by {} cells are too many; make `cell` larger or the thing smaller", size[0], size[1], size[2]));
        }
        let mut s = Self { low: low - cell, cell, size, deep: vec![] };
        s.deep = vec![0.0; size.iter().product()];
        let empty = Self { low: s.low, cell, size, deep: vec![] };
        s.deep.par_chunks_mut(ROW).enumerate().for_each(|(k, out)| {
            let at: Vec<Vec3> = (0..out.len()).map(|j| empty.at(k * ROW + j)).collect();
            out.copy_from_slice(&deep(&at));
            for (j, v) in out.iter_mut().enumerate() {
                let i = k * ROW + j;
                let p = [i % size[0], i / size[0] % size[1], i / size[0] / size[1]];
                if (0..3).any(|k| p[k] == 0 || p[k] + 1 == size[k]) {
                    *v = v.min(-0.5 * cell);
                }
            }
        });
        Ok(s)
    }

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
            // Right on a corner of the grid the surface would have faces without an area there, which are left out.
            let (v, least) = (self.deep[i] - level, 0.01 * self.cell);
            if !filled.is_empty() && filled.contains(&i) { least } else if v > 0.0 { v.max(least) } else { v.min(-least) }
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
