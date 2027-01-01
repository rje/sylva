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
    let s = Solid::fill_near_skin(low, high, cell, |at| {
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
    let mut s = Solid::empty(low - band, high + band, cell)?;
    // Near the skin the distance is exact.
    let [nx, ny, nz] = s.size;
    let mut near = vec![band; nx * ny * nz];
    let tris: Vec<([Vec3; 3], Vec3)> = m.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| m.positions[i as usize])).map(|t| (t, (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero())).collect();
    let from = s.low;
    let mut layers = vec![Vec::new(); nz];
    for (k, ([a, b, c], _)) in tris.iter().enumerate() {
        let [z0, z1] = [a.z.min(b.z).min(c.z) - band, a.z.max(b.z).max(c.z) + band].map(|z| (z - from.z) / cell);
        for layer in &mut layers[(z0.floor().max(0.0) as usize).min(nz - 1)..=(z1.ceil().max(0.0) as usize).min(nz - 1)] {
            layer.push(k as u32);
        }
    }
    near.par_chunks_mut(nx * ny).zip(layers).enumerate().for_each(|(z, (layer, tried))| {
        let pz = from.z + z as f32 * cell;
        for ([a, b, c], n) in tried.iter().map(|k| &tris[*k as usize]) {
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
                    // Never nearer than the plane it lies in.
                    if (p - *a).dot(*n).abs() < *d {
                        *d = d.min(off(p, *a, *b, *c));
                    }
                }
            }
        }
    });
    // Between two spots next to each other that are both far from the skin there is no skin, so they are on the same side.
    s.deep = vec![0.0; near.len()];
    s.deep.par_chunks_mut(nx).zip(near.par_chunks(nx)).enumerate().for_each(|(k, (row, near))| {
        let mut side = None;
        for (x, (d, n)) in row.iter_mut().zip(near).enumerate() {
            let far = *n >= band;
            let inside = side.filter(|_| far).unwrap_or_else(|| round.count(from + Vec3::new(x as f32, (k % ny) as f32, (k / ny) as f32) * cell) > 0);
            side = far.then_some(inside);
            *d = if inside { *n } else { -*n };
        }
    });
    s.close();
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
    /// A box of cells that are still to be filled.
    fn empty(low: Vec3, high: Vec3, cell: f32) -> Res<Self> {
        let size = ((high - low) / cell).ceil().max(Vec3::ONE).to_array().map(|n| n as usize + 3);
        if size.iter().product::<usize>() > MOST {
            return Err(format!("{} by {} by {} cells are too many; make `cell` larger or the thing smaller", size[0], size[1], size[2]));
        }
        Ok(Self { low: low - cell, cell, size, deep: vec![] })
    }

    /// A box of cells. Outside of it there is nothing, so that the solid closes.
    fn fill(low: Vec3, high: Vec3, cell: f32, deep: impl Fn(&[Vec3]) -> Vec<f32> + Sync) -> Res<Self> {
        let empty = Self::empty(low, high, cell)?;
        let mut s = Self { deep: vec![0.0; empty.size.iter().product()], ..empty };
        let empty = Self { deep: vec![], ..s };
        s.deep.par_chunks_mut(ROW).enumerate().for_each(|(k, out)| {
            let at: Vec<Vec3> = (0..out.len()).map(|j| empty.at(k * ROW + j)).collect();
            out.copy_from_slice(&deep(&at));
        });
        s.close();
        Ok(s)
    }

    /// Nothing at the sides of the box, so that the solid closes.
    fn close(&mut self) {
        let ([nx, ny, nz], least) = (self.size, -0.5 * self.cell);
        self.deep.par_chunks_mut(nx).enumerate().for_each(|(k, row)| {
            let (y, z) = (k % ny, k / ny);
            if y == 0 || y + 1 == ny || z == 0 || z + 1 == nz {
                row.iter_mut().for_each(|v| *v = v.min(least));
            }
            row[0] = row[0].min(least);
            row[nx - 1] = row[nx - 1].min(least);
        });
    }

    /// As `fill`, for a formula that can be slow: every fourth spot first, then all spots of the blocks that the skin can run through.
    /// The other blocks, which are deep inside or far outside, get what lies between their corners.
    fn fill_near_skin(low: Vec3, high: Vec3, cell: f32, deep: impl Fn(&[Vec3]) -> Vec<f32> + Sync) -> Res<Self> {
        const STEP: usize = 4;
        let mut s = Self::empty(low, high, cell)?;
        let size = s.size;
        if size.iter().any(|n| *n < 4 * STEP) {
            return Self::fill(low, high, cell, deep);
        }
        // A few rows beyond the box where its size is no multiple of a block.
        let n = size.map(|n| (n - 1).div_ceil(STEP));
        let m = n.map(|n| n + 1);
        let mut rough = Self { low: s.low, cell: cell * STEP as f32, size: m, deep: vec![] };
        rough.deep = (0..m.iter().product::<usize>().div_ceil(ROW))
            .into_par_iter()
            .flat_map_iter(|k| {
                let at: Vec<Vec3> = (k * ROW..((k + 1) * ROW).min(m.iter().product())).map(|i| rough.at(i)).collect();
                deep(&at)
            })
            .collect();
        let v = |x: usize, y: usize, z: usize| rough.deep[(z * m[1] + y) * m[0] + x];
        // Whether the skin can run through a block: near enough, for how fast the depth changes round about. Where it hardly changes it is no
        // distance, and tells nothing.
        let may = |b: [usize; 3]| {
            let (from, to) = (b.map(|k| k.saturating_sub(1)), [0, 1, 2].map(|k| (b[k] + 2).min(n[k])));
            let (mut fast, mut least, mut most) = (0f32, f32::INFINITY, f32::NEG_INFINITY);
            for z in from[2]..=to[2] {
                for y in from[1]..=to[1] {
                    for x in from[0]..=to[0] {
                        let d = v(x, y, z);
                        for (x2, y2, z2) in [(x + 1, y, z), (x, y + 1, z), (x, y, z + 1)] {
                            if x2 <= to[0] && y2 <= to[1] && z2 <= to[2] {
                                fast = fast.max((v(x2, y2, z2) - d).abs());
                            }
                        }
                        if (b[0]..b[0] + 2).contains(&x) && (b[1]..b[1] + 2).contains(&y) && (b[2]..b[2] + 2).contains(&z) {
                            (least, most) = (least.min(d), most.max(d));
                        }
                    }
                }
            }
            let clear = (1.5 * fast).max(1.5 * rough.cell);
            fast < 0.1 * rough.cell || !(least > clear || most < -clear)
        };
        let blocks: Vec<bool> = (0..n.iter().product::<usize>()).into_par_iter().map(|i| may([i % n[0], i / n[0] % n[1], i / n[0] / n[1]])).collect();
        let (nx, ny) = (size[0], size[1]);
        s.deep = vec![0.0; size.iter().product()];
        let empty = Self { low: s.low, cell, size, deep: vec![] };
        s.deep.par_chunks_mut(nx * ny).enumerate().for_each(|(z, layer)| {
            let (mut spots, mut at) = (Vec::with_capacity(ROW), Vec::with_capacity(ROW));
            let work = |spots: &mut Vec<usize>, at: &mut Vec<Vec3>, layer: &mut [f32]| {
                if !at.is_empty() {
                    spots.iter().zip(deep(at)).for_each(|(i, d)| layer[*i] = d);
                    spots.clear();
                    at.clear();
                }
            };
            for y in 0..ny {
                for x in 0..nx {
                    // A spot on the border of two blocks is worked out if either of them needs it.
                    let near = |p: usize, k: usize| (p.saturating_sub(1) / STEP).min(n[k] - 1)..=(p / STEP).min(n[k] - 1);
                    let wanted = near(z, 2).any(|c| near(y, 1).any(|b| near(x, 0).any(|a| blocks[(c * n[1] + b) * n[0] + a])));
                    let i = y * nx + x;
                    let p = empty.at(z * nx * ny + i);
                    if wanted {
                        spots.push(i);
                        at.push(p);
                        if at.len() == ROW {
                            work(&mut spots, &mut at, layer);
                        }
                    } else {
                        layer[i] = rough.deep_at(p);
                    }
                }
            }
            work(&mut spots, &mut at, layer);
        });
        s.close();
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
    fn touching(&self, level: f32) -> Vec<bool> {
        let [nx, ny, nz] = self.size;
        let step = [1, nx, nx * ny];
        let mut filled = Vec::new();
        // A filled spot may touch the next one.
        for _ in 0..6 {
            let inside = |i: usize| self.deep[i] > level || filled.get(i) == Some(&true);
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
            filled.resize(self.deep.len(), false);
            more.into_iter().for_each(|i| filled[i] = true);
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
            if filled.get(i) == Some(&true) { least } else if v > 0.0 { v.max(least) } else { v.min(-least) }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Leaving out what is far from the skin must not show in it, also for a formula that is steep here and flat there.
    #[test]
    fn a_solid_filled_near_its_skin_has_the_same_skin() {
        let lumps = |p: Vec3| 1.0 - p.length() + 0.25 * (9.0 * p.x).sin() * (7.0 * p.y).cos() + 0.1 * (23.0 * p.z).sin();
        let plates = |p: Vec3| (0.06 - ((p.y * 2.5).fract().abs() - 0.5).abs() * 0.4).min(1.2 - p.x.abs()).min(1.1 - p.z.abs()) * if p.x > 0.0 { 4.0 } else { 1.0 };
        let shapes: [&(dyn Fn(Vec3) -> f32 + Sync); 2] = [&lumps, &plates];
        for (k, f) in shapes.into_iter().enumerate() {
            let asked = std::sync::atomic::AtomicUsize::new(0);
            let count = |p: Vec3| {
                asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                f(p)
            };
            let (low, high) = (Vec3::splat(-1.5), Vec3::new(1.5, 1.6, 1.47));
            let (all, some) = (Solid::fill(low, high, 0.03, each(f)).unwrap(), Solid::fill_near_skin(low, high, 0.03, each(count)).unwrap());
            assert_eq!(all.size, some.size);
            assert!(all.deep.iter().zip(&some.deep).all(|(a, b)| (*a > 0.0) == (*b > 0.0)), "shape {k}: a spot is on the other side");
            let (a, b) = (all.skin(0.0).m, some.skin(0.0).m);
            assert_eq!(a.indices.len(), b.indices.len());
            assert!(a.positions.iter().zip(&b.positions).all(|(a, b)| a.distance(*b) < 1e-4), "shape {k}: the skin moved");
            let share = asked.into_inner() as f32 / all.deep.len() as f32;
            assert!(k > 0 || share < 0.8, "{share} of all spots were worked out");
        }
    }
}
