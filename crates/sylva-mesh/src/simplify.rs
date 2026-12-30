//! Quadric edge-collapse simplification for real meshes (cacti, ferns, flowers, deadwood...).
//!
//! Collapses move a vertex onto an existing neighbour, so every surviving vertex keeps its authored
//! UV, colour and skin weights, and its normal too while that still fits the simpler surface. Open edges, UV seams and materials are preserved, and no closed
//! surface ever gets holes. Small separate pieces (spines, spots, leaflets) can also go as a whole when that is
//! the cheaper error; what is left of their kind grows to cover for them. One pass yields all levels. Deterministic: no hash-map iteration.

use glam::{DVec3, Vec3};
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use sylva_core::quick::HashMap;
use sylva_core::MeshData;

#[derive(Clone, Copy, Default)]
struct Quadric {
    a: [f64; 6],
    b: DVec3,
    c: f64,
}

impl Quadric {
    fn plane(n: DVec3, p: DVec3, w: f64) -> Self {
        let d = -n.dot(p);
        Self {
            a: [n.x * n.x * w, n.x * n.y * w, n.x * n.z * w, n.y * n.y * w, n.y * n.z * w, n.z * n.z * w],
            b: n * (d * w),
            c: d * d * w,
        }
    }
    fn add(&mut self, o: &Self) {
        for i in 0..6 {
            self.a[i] += o.a[i];
        }
        self.b += o.b;
        self.c += o.c;
    }
    fn error(&self, p: DVec3) -> f64 {
        let a = &self.a;
        let ap = DVec3::new(
            a[0] * p.x + a[1] * p.y + a[2] * p.z,
            a[1] * p.x + a[3] * p.y + a[4] * p.z,
            a[2] * p.x + a[4] * p.y + a[5] * p.z,
        );
        (p.dot(ap) + 2.0 * self.b.dot(p) + self.c).max(0.0)
    }
}

/// How colour runs over the triangles around a point: how far a colour is from what they would show at some place, squared.
/// Comparing colours alone is not enough. Without the points where a red edge ends, the red would run on to the midrib.
#[derive(Clone, Copy, Default)]
struct Hues {
    /// The squares of the three channels, as functions of the place.
    own: Quadric,
    /// The three channels themselves: slope and offset.
    slope: [DVec3; 3],
    offset: DVec3,
    area: f64,
}

impl Hues {
    /// As seen: a step between dark colours shows more than the same step between bright ones.
    fn seen(colour: Vec3) -> DVec3 {
        colour.max(Vec3::ZERO).as_dvec3().map(f64::sqrt)
    }
    /// One triangle with a colour at each corner.
    fn of(p: [DVec3; 3], c: [DVec3; 3], weight: f64) -> Self {
        let up = (p[1] - p[0]).cross(p[2] - p[0]);
        let twice = up.length_squared();
        if twice < 1.0e-24 {
            return Self::default();
        }
        // How much each corner's share grows along the triangle.
        let grow = [0, 1, 2].map(|k: usize| up.cross(p[(k + 2) % 3] - p[(k + 1) % 3]) / twice);
        let mut h = Self { area: weight, ..Self::default() };
        for ch in 0..3 {
            let own = c.map(|c| c[ch]);
            let slope: DVec3 = grow.iter().zip(own).map(|(g, c)| *g * c).sum();
            let offset = own[0] - slope.dot(p[0]);
            let q = Quadric {
                a: [slope.x * slope.x, slope.x * slope.y, slope.x * slope.z, slope.y * slope.y, slope.y * slope.z, slope.z * slope.z].map(|v| v * weight),
                b: slope * (offset * weight),
                c: offset * offset * weight,
            };
            h.own.add(&q);
            h.slope[ch] = slope * weight;
            h.offset[ch] = offset * weight;
        }
        h
    }
    fn add(&mut self, o: &Self) {
        self.own.add(&o.own);
        (0..3).for_each(|ch| self.slope[ch] += o.slope[ch]);
        self.offset += o.offset;
        self.area += o.area;
    }
    fn error(&self, p: DVec3, c: DVec3) -> f64 {
        let shown = DVec3::from_array(self.slope.map(|s| s.dot(p))) + self.offset;
        (self.own.error(p) - 2.0 * c.dot(shown) + c.length_squared() * self.area).max(0.0)
    }
}

/// A colour that is off by 1 counts as much as a surface that is off by this share of its piece's size.
const COLOUR: f64 = 0.1;

#[derive(PartialEq)]
struct Collapse {
    cost: f64,
    from: u32,
    to: u32,
    stamp: u32,
}
impl Eq for Collapse {}
impl Ord for Collapse {
    fn cmp(&self, o: &Self) -> Ordering {
        // Cheapest first out of a max-heap; ids break ties so the order never depends on insertion.
        o.cost.total_cmp(&self.cost).then(o.from.cmp(&self.from)).then(o.to.cmp(&self.to)).then(o.stamp.cmp(&self.stamp))
    }
}
impl PartialOrd for Collapse {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// What is left of the loss of a small piece once its neighbours have grown.
const REGROWN: f64 = 0.15;

/// The most a piece may grow, in length, to cover for lost ones of its kind.
const GROWTH: f64 = 1.9;

/// Pieces that can stand in for each other: the same material, about the same size, in the same part of the plant.
struct Kinds {
    of: Vec<u32>,
    had: Vec<f64>,
}

impl Kinds {
    fn new(w: &Work, area: &[f64], removable: &[bool]) -> Self {
        let n = w.pos.len();
        let (mut centre, mut points) = (vec![DVec3::ZERO; n], vec![0u32; n]);
        let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for (p, &piece) in w.pos.iter().zip(&w.piece) {
            centre[piece as usize] += *p;
            points[piece as usize] += 1;
            (lo, hi) = (lo.min(*p), hi.max(*p));
        }
        let cell = ((hi - lo).max_element() / 5.0).max(1e-6);
        let mut ids: HashMap<(u8, i32, [i32; 3]), u32> = HashMap::default();
        let mut out = Self { of: vec![u32::MAX; n], had: Vec::new() };
        // Hidden pieces, such as the gills under a cap, have nothing to cover for and would poke out.
        for p in (0..n).filter(|&p| removable[p] && w.piece_open[p] > 0.25) {
            let at = (centre[p] / points[p] as f64 - lo) / cell;
            let key = (w.piece_mat[p], (area[p].log2() / 4.0).floor() as i32, [at.x as i32, at.y as i32, at.z as i32]);
            let id = *ids.entry(key).or_insert_with(|| {
                out.had.push(0.0);
                out.had.len() as u32 - 1
            });
            out.of[p] = id;
            out.had[id as usize] += area[p];
        }
        out
    }

    /// Area of each kind, given the area of each piece.
    fn sum(&self, area: &[f64]) -> Vec<f64> {
        let mut have = vec![0.0; self.had.len()];
        for (&k, &a) in self.of.iter().zip(area) {
            if k != u32::MAX {
                have[k as usize] += a;
            }
        }
        have
    }
}

/// `Collapse::to` of an entry that removes the whole piece `from`.
const REMOVE: u32 = u32::MAX;

struct Work<'a> {
    mesh: &'a MeshData,
    /// Welded points; several mesh vertices (wedges) can share one.
    pos: Vec<DVec3>,
    quad: Vec<Quadric>,
    stamp: Vec<u32>,
    /// Triangle corners as mesh vertices, and the points they sit on.
    wedge: Vec<[u32; 3]>,
    tri: Vec<[u32; 3]>,
    alive: Vec<bool>,
    faces: Vec<Vec<u32>>,
    /// Connected piece of each point, and live triangles per piece.
    piece: Vec<u32>,
    piece_tris: Vec<u32>,
    piece_mat: Vec<u8>,
    /// Surface of each piece now, and the most it may ever have.
    piece_area: Vec<f64>,
    piece_most: Vec<f64>,
    /// How much of each piece shows from outside, 0..1.
    piece_shows: Vec<f32>,
    /// The same from level and above only. Pieces seen just from below, such as gills, must not grow past what covers them.
    piece_open: Vec<f32>,
    /// The colours each point stands for, and the one it had.
    hues: Vec<Hues>,
    hue: Vec<DVec3>,
}

/// How much of each triangle shows, 0 (never seen) to 1 (in plain view from some side): from all around, and from above the
/// horizon only.
fn visibility(mesh: &MeshData, tris: &[[u32; 3]]) -> Vec<[f32; 2]> {
    use rayon::prelude::*;
    const PX: usize = 512;
    let (lo, hi) = mesh.bounds();
    let (c, r) = ((lo + hi) * 0.5, ((hi - lo).length() * 0.5).max(1e-6));
    // A ring a little below the horizon, one above it, one high up, and straight down.
    let views: Vec<Vec3> = (0..19)
        .map(|k| {
            let (a, y) = (k as f32 * std::f32::consts::FRAC_PI_3 + (k / 6) as f32 * 0.5, [-0.15f32, 0.25, 1.0][(k / 6).min(2)]);
            if k == 18 { Vec3::Y } else { Vec3::new(a.cos(), y, a.sin()).normalize() }
        })
        .collect();
    let best: Vec<Vec<f32>> = views
        .par_iter()
        .map(|&fwd| {
            let (right, up) = crate::cards::basis(fwd);
            let k = PX as f32 * 0.5 / r;
            let at: Vec<Vec3> = mesh.positions.iter().map(|p| *p - c).map(|d| Vec3::new(d.dot(right) * k + PX as f32 * 0.5, d.dot(up) * k + PX as f32 * 0.5, d.dot(fwd))).collect();
            let mut near = vec![f32::NEG_INFINITY; PX * PX];
            // Every pixel each triangle covers, and how near it is there.
            let (mut hit, mut ends) = (Vec::<(u32, f32)>::with_capacity(tris.len() * 4), Vec::with_capacity(tris.len()));
            for t in tris {
                let [a, b, c] = t.map(|i| at[i as usize]);
                let (ab, ac) = ((b - a).truncate(), (c - a).truncate());
                let area = ab.perp_dot(ac);
                let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
                let xs = (lo.x - 0.5).ceil().max(0.0) as usize..((hi.x - 0.5).floor() + 1.0).clamp(0.0, PX as f32) as usize;
                for y in (lo.y - 0.5).ceil().max(0.0) as usize..((hi.y - 0.5).floor() + 1.0).clamp(0.0, PX as f32) as usize {
                    for x in xs.clone() {
                        let q = glam::Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a.truncate();
                        let (wb, wc) = (q.perp_dot(ac) / area, ab.perp_dot(q) / area);
                        if wb >= 0.0 && wc >= 0.0 && wb + wc <= 1.0 {
                            hit.push(((y * PX + x) as u32, a.z + (b.z - a.z) * wb + (c.z - a.z) * wc));
                        }
                    }
                }
                // Triangles between pixel centres are judged by their middle.
                let m = (a + b + c) / 3.0;
                if (0.0..PX as f32).contains(&m.x) && (0.0..PX as f32).contains(&m.y) {
                    hit.push(((m.y as usize * PX + m.x as usize) as u32, m.z));
                }
                ends.push(hit.len());
            }
            hit.iter().for_each(|&(i, z)| near[i as usize] = near[i as usize].max(z));
            let slack = 3.0 / k;
            let mut from = 0;
            ends.into_iter()
                .map(|end| {
                    let own = &hit[from..end];
                    from = end;
                    own.iter().filter(|(i, z)| *z >= near[*i as usize] - slack).count() as f32 / own.len().max(1) as f32
                })
                .collect()
        })
        .collect();
    let most = |t: usize, from: usize| best[from..].iter().map(|v| v[t]).fold(0.0, f32::max);
    // The first six views look up from below the horizon.
    (0..tris.len()).map(|t| [most(t, 0), most(t, 6)]).collect()
}

/// The surface without what is small enough (within `size`) or hidden enough to be baked into its texture.
pub(crate) fn body(mesh: &MeshData, size: f32) -> MeshData {
    let mut w = Work::new(mesh);
    let area = w.piece_areas();
    let total: f64 = area.iter().sum();
    let n = w.pos.len();
    let (mut lo, mut hi) = (vec![DVec3::INFINITY; n], vec![DVec3::NEG_INFINITY; n]);
    for t in &w.tri {
        let p = w.piece[t[0] as usize] as usize;
        for i in t {
            lo[p] = lo[p].min(w.pos[*i as usize]);
            hi[p] = hi[p].max(w.pos[*i as usize]);
        }
    }
    for t in 0..w.tri.len() {
        let p = w.piece[w.tri[t][0] as usize] as usize;
        let small = (hi[p] - lo[p]).length() * 0.5 < size as f64 || w.piece_open[p] < 0.25;
        w.alive[t] &= !(small && area[p] < total * 0.01);
    }
    w.emit(&Kinds { of: vec![u32::MAX; n], had: Vec::new() })
}

fn find(p: &mut [u32], mut x: u32) -> u32 {
    while p[x as usize] != x {
        p[x as usize] = p[p[x as usize] as usize];
        x = p[x as usize];
    }
    x
}

impl<'a> Work<'a> {
    fn new(mesh: &'a MeshData) -> Self {
        let mut ids: HashMap<(i64, i64, i64, u8), u32> = HashMap::with_capacity_and_hasher(mesh.positions.len(), Default::default());
        let mut pos = Vec::new();
        let point: Vec<u32> = mesh
            .positions
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let q = |v: f32| (v as f64 * 1.0e5).round() as i64;
                *ids.entry((q(p.x), q(p.y), q(p.z), mesh.mat_ids.get(i).copied().unwrap_or(0))).or_insert_with(|| {
                    pos.push(p.as_dvec3());
                    pos.len() as u32 - 1
                })
            })
            .collect();
        let n = pos.len();
        let (mut wedge, mut tri, mut faces) = (Vec::<[u32; 3]>::new(), Vec::<[u32; 3]>::new(), vec![Vec::new(); n]);
        let mut parent: Vec<u32> = (0..n as u32).collect();
        for t in mesh.indices.as_chunks::<3>().0 {
            let p = [point[t[0] as usize], point[t[1] as usize], point[t[2] as usize]];
            if p[0] == p[1] || p[1] == p[2] || p[2] == p[0] {
                continue;
            }
            for k in p {
                faces[k as usize].push(tri.len() as u32);
                let (a, b) = (find(&mut parent, p[0]), find(&mut parent, k));
                parent[a.max(b) as usize] = a.min(b);
            }
            tri.push(p);
            wedge.push([t[0], t[1], t[2]]);
        }
        let piece: Vec<u32> = (0..n as u32).map(|i| find(&mut parent, i)).collect();
        let mut piece_tris = vec![0u32; n];
        let mut quad = vec![Quadric::default(); n];
        let shows = visibility(mesh, &wedge);
        let (mut seen, mut open, mut whole) = (vec![0.0f64; n], vec![0.0f64; n], vec![0.0f64; n]);
        let mut piece_mat = vec![0u8; n];
        for (t, w) in tri.iter().zip(&wedge) {
            piece_mat[piece[t[0] as usize] as usize] = mesh.mat_ids.get(w[0] as usize).copied().unwrap_or(0);
        }
        for (t, [shows, above]) in tri.iter().zip(&shows) {
            piece_tris[piece[t[0] as usize] as usize] += 1;
            let [a, b, c] = t.map(|i| pos[i as usize]);
            let cr = (b - a).cross(c - a);
            let area = cr.length() * 0.5;
            // What nobody sees may go first, but never for free: it can still cast shade or close a gap.
            let q = Quadric::plane(cr.normalize_or_zero(), a, area * (0.1 + 0.9 * *shows as f64));
            seen[piece[t[0] as usize] as usize] += area * *shows as f64;
            open[piece[t[0] as usize] as usize] += area * *above as f64;
            whole[piece[t[0] as usize] as usize] += area;
            for k in t {
                quad[*k as usize].add(&q);
            }
        }
        // Markings, such as the bands of a bracket or the red edge of a leaf, are worth as much as the shape.
        let mut hues = vec![Hues::default(); n];
        let mut hue = vec![DVec3::ZERO; n];
        if mesh.colors.len() == mesh.positions.len() {
            let mut area = vec![0.0f64; n];
            for ((t, w), [shows, _]) in tri.iter().zip(&wedge).zip(&shows) {
                let (at, colour) = (t.map(|i| pos[i as usize]), w.map(|v| Hues::seen(mesh.colors[v as usize])));
                let own = (at[1] - at[0]).cross(at[2] - at[0]).length() * 0.5;
                let size = whole[piece[t[0] as usize] as usize] * COLOUR * COLOUR;
                let h = Hues::of(at, colour, own * (0.1 + 0.9 * f64::from(*shows)) * size);
                for (p, c) in t.iter().zip(colour) {
                    hues[*p as usize].add(&h);
                    hue[*p as usize] += c * own;
                    area[*p as usize] += own;
                }
            }
            hue.iter_mut().zip(&area).for_each(|(c, a)| *c /= a.max(1e-300));
        }
        let share = |part: &[f64]| part.iter().zip(&whole).map(|(s, w)| (s / w.max(1e-20)) as f32).collect();
        let (piece_shows, piece_open) = (share(&seen), share(&open));
        let alive = vec![true; tri.len()];
        let mut w = Self { mesh, pos, quad, stamp: vec![0; n], wedge, tri, alive, faces, piece, piece_tris, piece_mat, piece_most: whole.iter().map(|a| a * 1.05).collect(), piece_area: whole, piece_shows, piece_open, hues, hue };
        // Open edges resist moving inwards: a leaf's outline is its silhouette.
        for ti in 0..w.tri.len() {
            for k in 0..3 {
                let (a, b) = (w.tri[ti][k], w.tri[ti][(k + 1) % 3]);
                if w.shared(a, b).count() == 1 {
                    let [p0, p1, p2] = w.tri[ti].map(|i| w.pos[i as usize]);
                    let e = w.pos[b as usize] - w.pos[a as usize];
                    let n = e.cross((p1 - p0).cross(p2 - p0)).normalize_or_zero();
                    let q = Quadric::plane(n, w.pos[a as usize], e.length_squared() * 3.0);
                    w.quad[a as usize].add(&q);
                    w.quad[b as usize].add(&q);
                }
            }
        }
        w
    }

    fn shared(&self, a: u32, b: u32) -> impl Iterator<Item = u32> + '_ {
        self.faces[a as usize].iter().copied().filter(move |&t| self.alive[t as usize] && self.tri[t as usize].contains(&b))
    }

    fn neighbours(&self, a: u32) -> Vec<u32> {
        let mut n: Vec<u32> = self.faces[a as usize]
            .iter()
            .filter(|&&t| self.alive[t as usize])
            .flat_map(|&t| self.tri[t as usize])
            .filter(|&p| p != a)
            .collect();
        n.sort_unstable();
        n.dedup();
        n
    }

    fn on_border(&self, a: u32, neighbours: &[u32]) -> bool {
        neighbours.iter().any(|&b| self.shared(a, b).count() == 1)
    }

    fn cost(&self, from: u32, to: u32) -> f64 {
        let (f, t) = (from as usize, to as usize);
        let mut q = self.quad[f];
        q.add(&self.quad[t]);
        let len2 = self.pos[f].distance_squared(self.pos[t]);
        // The length term spreads collapses evenly over flat areas.
        let mut hues = self.hues[f];
        hues.add(&self.hues[t]);
        q.error(self.pos[t]) + hues.error(self.pos[t], self.hue[t]) + len2 * len2 * 1.0e-3
    }

    fn push(&self, heap: &mut BinaryHeap<Collapse>, a: u32, b: u32) {
        for (from, to) in [(a, b), (b, a)] {
            let stamp = self.stamp[from as usize].wrapping_add(self.stamp[to as usize]);
            heap.push(Collapse { cost: self.cost(from, to), from, to, stamp });
        }
    }

    /// Mesh vertex to use at `to` for each mesh vertex in use at `from`; None if that needs a torn UV seam.
    fn wedge_map(&self, from: u32, to: u32, tear: bool) -> Option<Vec<(u32, u32)>> {
        let corner = |t: u32, p: u32| {
            let k = self.tri[t as usize].iter().position(|&q| q == p).unwrap();
            self.wedge[t as usize][k]
        };
        let mut map: Vec<(u32, u32)> = Vec::new();
        for t in self.shared(from, to) {
            let pair = (corner(t, from), corner(t, to));
            if !map.contains(&pair) {
                map.push(pair);
            }
        }
        let m = self.mesh;
        for &t in &self.faces[from as usize] {
            if !self.alive[t as usize] {
                continue;
            }
            let w = corner(t, from);
            if map.iter().any(|&(a, _)| a == w) {
                continue;
            }
            // Same UV island under another vertex (a hard edge): reuse that mapping, otherwise it is a seam.
            let gap = |a: u32| m.uvs[a as usize].distance_squared(m.uvs[w as usize]);
            let twin = map.iter().min_by(|x, y| gap(x.0).total_cmp(&gap(y.0))).copied()?;
            if gap(twin.0) >= 1.0e-8 && !tear {
                return None;
            }
            map.push((w, twin.1));
        }
        Some(map)
    }

    /// Triangles removed and the surface gained, or None if the collapse would break the surface.
    fn check(&self, from: u32, to: u32) -> Option<(u32, f64)> {
        let gone = self.shared(from, to).count();
        if gone == 0 || gone > 2 {
            return None;
        }
        let (nf, nt) = (self.neighbours(from), self.neighbours(to));
        // Manifold link condition: only the removed triangles' tips may be common neighbours.
        if nf.iter().filter(|p| nt.binary_search(p).is_ok()).count() != gone {
            return None;
        }
        if gone == 2 && self.on_border(from, &nf) {
            return None;
        }
        // With fewer than four triangles a closed body is a sheet with two backs: no thickness and no normals.
        let piece = self.piece[from as usize] as usize;
        if self.piece_tris[piece] < gone as u32 + if gone == 2 { 4 } else { 2 } {
            return None;
        }
        let target = self.pos[to as usize];
        let mut gain = 0.0;
        for &t in &self.faces[from as usize] {
            let c = self.tri[t as usize];
            if !self.alive[t as usize] {
                continue;
            }
            let old = c.map(|i| self.pos[i as usize]);
            if c.contains(&to) {
                gain -= (old[1] - old[0]).cross(old[2] - old[0]).length() * 0.5;
                continue;
            }
            let new = c.map(|i| if i == from { target } else { self.pos[i as usize] });
            let n0 = (old[1] - old[0]).cross(old[2] - old[0]);
            let n1 = (new[1] - new[0]).cross(new[2] - new[0]);
            if n0.length_squared() > 0.0 && n1.dot(n0) <= 0.15 * n1.length() * n0.length() {
                return None;
            }
            gain += (n1.length() - n0.length()) * 0.5;
        }
        // A simpler surface is no larger. One that grows has begun to span the bends of a stem with broad blades.
        if gain > 0.0 && self.piece_area[piece] + gain > self.piece_most[piece] {
            return None;
        }
        Some((gone as u32, gain))
    }

    fn apply(&mut self, from: u32, to: u32, map: &[(u32, u32)]) {
        let faces = std::mem::take(&mut self.faces[from as usize]);
        for t in faces {
            let ti = t as usize;
            if !self.alive[ti] {
                continue;
            }
            if self.tri[ti].contains(&to) {
                self.alive[ti] = false;
                self.piece_tris[self.piece[from as usize] as usize] -= 1;
                continue;
            }
            let k = self.tri[ti].iter().position(|&q| q == from).unwrap();
            self.tri[ti][k] = to;
            let w = self.wedge[ti][k];
            self.wedge[ti][k] = map.iter().find(|&&(a, _)| a == w).map_or(w, |&(_, b)| b);
            self.faces[to as usize].push(t);
        }
        let alive = &self.alive;
        self.faces[to as usize].retain(|&t| alive[t as usize]);
        let q = self.quad[from as usize];
        self.quad[to as usize].add(&q);
        let hues = self.hues[from as usize];
        self.hues[to as usize].add(&hues);
        self.stamp[to as usize] += 1;
        self.stamp[from as usize] += 1;
    }

    /// Area of each piece.
    fn piece_areas(&self) -> Vec<f64> {
        let mut a = vec![0.0f64; self.pos.len()];
        for t in (0..self.tri.len()).filter(|&t| self.alive[t]) {
            let [p, q, r] = self.tri[t].map(|i| self.pos[i as usize]);
            a[self.piece[self.tri[t][0] as usize] as usize] += (q - p).cross(r - p).length() * 0.5;
        }
        a
    }

    /// The current surface. `original` holds the piece areas before simplification.
    fn emit(&self, kinds: &Kinds) -> MeshData {
        let m = self.mesh;
        let live: Vec<usize> = (0..self.tri.len()).filter(|&t| self.alive[t]).collect();
        let n = self.pos.len();
        let now = self.piece_areas();
        let have = kinds.sum(&now);
        let grown = |k: u32| (kinds.had[k as usize] / have[k as usize].max(1e-12)).sqrt().clamp(1.0, GROWTH) as f32;
        let scale: Vec<f32> = kinds.of.iter().map(|&k| if k == u32::MAX { 1.0 } else { grown(k) }).collect();
        let mut centre = vec![Vec3::ZERO; n];
        let mut corners = vec![0u32; n];
        for &t in &live {
            for i in self.tri[t] {
                centre[self.piece[i as usize] as usize] += self.pos[i as usize].as_vec3();
                corners[self.piece[i as usize] as usize] += 1;
            }
        }
        for (c, k) in centre.iter_mut().zip(corners) {
            *c /= k.max(1) as f32;
        }
        let floor = m.positions.iter().fold(f32::INFINITY, |f, p| f.min(p.y));
        let mut out = MeshData::default();
        let mut remap = vec![u32::MAX; m.positions.len()];
        let mut points = Vec::with_capacity(live.len() * 3);
        let n = m.positions.len();
        for t in live {
            let p = self.piece[self.tri[t][0] as usize] as usize;
            points.extend(self.tri[t]);
            for w in self.wedge[t] {
                let i = w as usize;
                if remap[i] == u32::MAX {
                    remap[i] = out.positions.len() as u32;
                    let mut q = m.positions[i];
                    if scale[p] > 1.0 {
                        q = centre[p] + (q - centre[p]) * scale[p];
                        q.y = q.y.max(floor);
                    }
                    out.positions.push(q);
                    out.normals.push(m.normals[i]);
                    out.uvs.push(m.uvs[i]);
                    out.colors.push(m.colors[i]);
                    out.wind_weights.push(m.wind_weights[i]);
                    if m.wind.len() == n {
                        out.wind.push(m.wind[i]);
                    }
                    if m.sky.len() == n {
                        out.sky.push(m.sky[i]);
                    }
                    out.mat_ids.push(m.mat_ids[i]);
                    if m.bone_ids.len() == n {
                        out.bone_ids.push(m.bone_ids[i]);
                    }
                    if m.bone_ids2.len() == n && m.bone_weights2.len() == n {
                        out.bone_ids2.push(m.bone_ids2[i]);
                        out.bone_weights2.push(m.bone_weights2[i]);
                    }
                }
                out.indices.push(remap[i]);
            }
        }
        settle_normals(&mut out, &points);
        out
    }
}

/// Give solid surfaces normals that fit their new shape. Once the ribs of a cactus are gone, a normal taken from the
/// side of a rib would catch the sun on the shaded side of the plant. `points` holds the welded point of each corner.
///
/// Leaves keep theirs: they are often bent on purpose, to light a clump as one.
fn settle_normals(m: &mut MeshData, points: &[u32]) {
    let faces: Vec<Vec3> = m
        .indices
        .as_chunks::<3>().0.iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| m.positions[i as usize]);
            (b - a).cross(c - a)
        })
        .collect();
    let mut around: Vec<Vec<u32>> = vec![Vec::new(); points.iter().max().map_or(0, |p| *p as usize + 1)];
    for (k, &p) in points.iter().enumerate() {
        around[p as usize].push(k as u32 / 3);
    }
    let first = m.positions.len();
    // Vertices already made from each original one, by normal.
    let mut made: Vec<Vec<u32>> = vec![Vec::new(); first];
    for (k, &p) in points.iter().enumerate() {
        let v = m.indices[k] as usize;
        if m.mat_ids[v] == 1 {
            continue;
        }
        let corners = [0, 1, 2].map(|i| m.positions[m.indices[k / 3 * 3 + i] as usize]);
        let longest = (0..3).map(|i| corners[i].distance_squared(corners[(i + 1) % 3])).fold(0.0, f32::max);
        // Three points along one smooth curve make a thin triangle that may stand on edge, so its own direction means
        // nothing: it is lit like the faces around it. A curve turning 30 degrees gives a height of tan(15°) / 2.
        let sliver = faces[k / 3].length() < 0.134 * longest;
        let own = if sliver { around[p as usize].iter().map(|&f| faces[f as usize]).sum::<Vec3>() } else { faces[k / 3] }.normalize_or_zero();
        // Faces that meet at more than 60 degrees form an edge and are lit apart.
        let smooth = around[p as usize].iter().map(|&f| faces[f as usize]).filter(|f| f.normalize_or_zero().dot(own) > 0.5).sum::<Vec3>().normalize_or(own);
        let authored = m.normals[v];
        let off = authored.dot(smooth).clamp(-1.0, 1.0).acos().to_degrees();
        let n = authored.lerp(smooth, ((off - 12.0) / 18.0).clamp(0.0, 1.0)).normalize_or(smooth);
        if let Some(&u) = made[v].iter().find(|&&u| m.normals[u as usize].dot(n) > 0.999) {
            m.indices[k] = u;
        } else {
            let u = m.positions.len() as u32;
            m.positions.push(m.positions[v]);
            m.normals.push(n);
            m.uvs.push(m.uvs[v]);
            m.colors.push(m.colors[v]);
            m.wind_weights.push(m.wind_weights[v]);
            if !m.wind.is_empty() {
                m.wind.push(m.wind[v]);
            }
            m.mat_ids.push(m.mat_ids[v]);
            if !m.sky.is_empty() {
                m.sky.push(m.sky[v]);
            }
            if !m.bone_ids.is_empty() {
                m.bone_ids.push(m.bone_ids[v]);
            }
            if !m.bone_ids2.is_empty() {
                m.bone_ids2.push(m.bone_ids2[v]);
                m.bone_weights2.push(m.bone_weights2[v]);
            }
            made[v].push(u);
            m.indices[k] = u;
        }
    }
    drop_unused(m);
}

fn drop_unused(m: &mut MeshData) {
    let mut used = vec![false; m.positions.len()];
    m.indices.iter().for_each(|&i| used[i as usize] = true);
    let mut next = 0;
    let to: Vec<u32> = used.iter().map(|&u| { next += u32::from(u); next.wrapping_sub(1) }).collect();
    m.indices.iter_mut().for_each(|i| *i = to[*i as usize]);
    fn keep<T>(v: &mut Vec<T>, used: &[bool]) {
        let mut i = 0;
        v.retain(|_| { i += 1; used[i - 1] });
    }
    keep(&mut m.positions, &used);
    keep(&mut m.normals, &used);
    keep(&mut m.uvs, &used);
    keep(&mut m.colors, &used);
    keep(&mut m.sky, &used);
    keep(&mut m.wind_weights, &used);
    keep(&mut m.wind, &used);
    keep(&mut m.mat_ids, &used);
    keep(&mut m.bone_ids, &used);
    keep(&mut m.bone_ids2, &used);
    keep(&mut m.bone_weights2, &used);
}

/// Simplify `mesh` to each triangle budget in turn. `budgets` must be descending.
pub(crate) fn simplify_chain(mesh: &MeshData, budgets: &[usize]) -> Vec<MeshData> {
    let mut w = Work::new(mesh);
    let original = w.piece_areas();
    let total: f64 = original.iter().sum();
    // The plant's main bodies always stay; anything small may go.
    let removable: Vec<bool> = original.iter().map(|&a| a > 0.0 && a < total * 0.01).collect();
    let kinds = Kinds::new(&w, &original, &removable);
    let mut left = kinds.had.clone();
    let mut members: Vec<Vec<u32>> = vec![Vec::new(); w.pos.len()];
    for (t, c) in w.tri.iter().enumerate() {
        members[w.piece[c[0] as usize] as usize].push(t as u32);
    }
    let fill = |w: &Work| {
        let mut heap = BinaryHeap::new();
        for p in (0..w.pos.len()).filter(|&p| removable[p] && w.piece_tris[p] > 0) {
            // Losing a piece is an error of its area times its size squared, like a quadric, less what the rest of its
            // kind makes up for by growing. The jitter spreads losses among equal leaves.
            let u = (sylva_core::splitmix64(p as u64 ^ 0x51_3F1F) >> 40) as f64 / (1u64 << 24) as f64;
            heap.push(Collapse { cost: original[p] * original[p] * (0.3 + 1.4 * u) * REGROWN * (0.1 + 0.9 * w.piece_shows[p] as f64).powi(2), from: p as u32, to: REMOVE, stamp: 0 });
        }
        for a in 0..w.pos.len() as u32 {
            for b in w.neighbours(a) {
                if a < b {
                    w.push(&mut heap, a, b);
                }
            }
        }
        heap
    };
    let mut heap = fill(&w);
    // Only once nothing else is left: at that size, stretched texels beat missing geometry.
    let mut tear = false;
    let mut count = w.tri.len();
    let mut out = Vec::with_capacity(budgets.len());
    let mut room = heap.len() + heap.len() / 4;
    for &budget in budgets {
        while count > budget {
            if heap.len() > room {
                // Most of a full heap is out of date, and slows every step.
                heap.retain(|c| c.to == REMOVE || c.stamp == w.stamp[c.from as usize].wrapping_add(w.stamp[c.to as usize]));
                room = (heap.len() * 3 / 2).max(4096);
            }
            let Some(c) = heap.pop() else {
                if tear {
                    break;
                }
                tear = true;
                heap = fill(&w);
                continue;
            };
            if c.to == REMOVE {
                // Once the rest of its kind cannot grow enough to cover for it, a piece is worth its full size.
                let (p, k) = (c.from as usize, kinds.of[c.from as usize]);
                if k != u32::MAX && c.stamp == 0 && kinds.had[k as usize] > (left[k as usize] - original[p]) * GROWTH * GROWTH {
                    heap.push(Collapse { cost: c.cost / REGROWN, stamp: 1, ..c });
                    continue;
                }
                if k != u32::MAX {
                    left[k as usize] -= original[p];
                }
                count -= w.piece_tris[c.from as usize] as usize;
                w.piece_tris[c.from as usize] = 0;
                for &t in &members[c.from as usize] {
                    w.alive[t as usize] = false;
                }
                continue;
            }
            if c.stamp != w.stamp[c.from as usize].wrapping_add(w.stamp[c.to as usize]) {
                continue;
            }
            let Some((gone, gain)) = w.check(c.from, c.to) else { continue };
            let Some(map) = w.wedge_map(c.from, c.to, tear) else { continue };
            w.apply(c.from, c.to, &map);
            w.piece_area[w.piece[c.from as usize] as usize] += gain;
            count -= gone as usize;
            for n in w.neighbours(c.to) {
                w.push(&mut heap, c.to, n);
            }
        }
        out.push(w.emit(&kinds));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;

    /// Closed UV-less sphere.
    fn sphere(n: u32) -> MeshData {
        let mut m = MeshData::default();
        for y in 0..=n {
            for x in 0..n * 2 {
                let (t, p) = (y as f32 / n as f32 * std::f32::consts::PI, x as f32 / n as f32 * std::f32::consts::PI);
                let d = Vec3::new(t.sin() * p.cos(), t.cos(), t.sin() * p.sin());
                m.positions.push(d);
                m.normals.push(d);
                m.uvs.push(Vec2::ZERO);
                m.colors.push(Vec3::ONE);
                m.wind_weights.push(0.0);
                m.mat_ids.push(0);
            }
        }
        for y in 0..n {
            for x in 0..n * 2 {
                let (a, b) = (y * n * 2 + x, y * n * 2 + (x + 1) % (n * 2));
                m.indices.extend_from_slice(&[a, b, a + n * 2, b, b + n * 2, a + n * 2]);
            }
        }
        m
    }

    #[test]
    fn closed_surfaces_stay_closed_and_keep_their_size() {
        let levels = simplify_chain(&sphere(24), &[800, 200]);
        for (m, budget) in levels.iter().zip([800, 200]) {
            assert!(m.indices.len() / 3 <= budget && m.indices.len() / 3 > budget / 2);
            // Every edge between welded positions is used exactly twice.
            let key = |i: u32| m.positions[i as usize].to_array().map(|v| (v * 1.0e4).round() as i32);
            let mut edges: HashMap<_, u32> = HashMap::default();
            for t in m.indices.as_chunks::<3>().0 {
                for k in 0..3 {
                    let (a, b) = (key(t[k]), key(t[(k + 1) % 3]));
                    *edges.entry(if a < b { (a, b) } else { (b, a) }).or_default() += 1;
                }
            }
            assert!(edges.values().all(|&n| n == 2), "holes in a closed surface");
            let vol: f32 = m
                .indices
                .as_chunks::<3>().0.iter()
                .map(|t| m.positions[t[0] as usize].dot(m.positions[t[1] as usize].cross(m.positions[t[2] as usize])) / 6.0)
                .sum();
            assert!(vol.abs() > 4.18 * 0.90, "shrank to {vol}");
        }
    }

    #[test]
    fn a_bent_stem_never_becomes_a_blade() {
        // A tube 10 m long and 10 cm thick that bends over, as bamboo does.
        let (rings, round) = (60u32, 10u32);
        let mut m = MeshData::default();
        for i in 0..rings {
            let t = i as f32 / (rings - 1) as f32;
            for k in 0..round {
                let a = k as f32 / round as f32 * std::f32::consts::TAU;
                let n = Vec3::new(a.cos(), 0.0, a.sin());
                m.positions.push(Vec3::new(3.0 * t * t, 10.0 * t, 0.0) + n * 0.05);
                m.normals.push(n);
                m.uvs.push(glam::Vec2::ZERO);
                m.colors.push(Vec3::ONE);
                m.wind_weights.push(0.0);
                m.mat_ids.push(0);
            }
        }
        for (i, k) in (0..rings - 1).flat_map(|i| (0..round).map(move |k| (i, k))) {
            let at = |i: u32, k: u32| i * round + k % round;
            m.indices.extend([at(i, k), at(i + 1, k), at(i, k + 1), at(i, k + 1), at(i + 1, k), at(i + 1, k + 1)]);
        }
        let area = |m: &MeshData| m.indices.chunks(3).map(|t| (m.positions[t[1] as usize] - m.positions[t[0] as usize]).cross(m.positions[t[2] as usize] - m.positions[t[0] as usize]).length() * 0.5).sum::<f32>();
        // Even when asked for the impossible.
        for level in simplify_chain(&m, &[60, 2]) {
            assert!(level.triangle_count() >= 4 && area(&level) <= 1.06 * area(&m), "{} triangles, {} of {} m2", level.triangle_count(), area(&level), area(&m));
            assert!(level.normals.iter().all(|n| n.length() > 0.9));
        }
    }

    #[test]
    fn normals_follow_the_simpler_surface() {
        // A ball whose normals lean as if it were deeply ribbed.
        let mut m = sphere(24);
        for (i, n) in m.normals.iter_mut().enumerate() {
            let lean = if i % 2 == 0 { 1.2 } else { -1.2 };
            *n = (*n + n.cross(Vec3::Y).normalize_or_zero() * lean).normalize();
        }
        for level in simplify_chain(&m, &[600, 150]) {
            for (p, n) in level.positions.iter().zip(&level.normals) {
                assert!(p.normalize().dot(*n) > 0.85, "normal {n} does not fit the surface at {p}");
            }
        }
    }
}
