//! Which limb carries each vertex of a placed part, worked out from the finished shapes. Bark gets its addresses as it is built.

use crate::cards::eigen_sym;
use glam::{IVec3, Mat3, Vec3};
use rayon::prelude::*;
use sylva_core::quick::HashMap;
use sylva_core::wind::{Address, LEAF_STROKE, LIMB_LIMIT, Part, Stem, WindTable, ArcShare, arc_span};
use sylva_core::{BranchId, Hold, MeshData, PlantGraph, PrototypeMesh};

/// Works out what holds what: the table of limbs, and the address of every vertex of the prototypes. In a `still` plant nothing moves.
pub(crate) fn table(graph: &PlantGraph, prototypes: &mut [PrototypeMesh], still: bool) -> WindTable {
    let held: Vec<[Vec<Held>; 3]> = prototypes.par_iter().map(hold).collect();
    let longest = |h: &[Vec<Held>; 3]| h[1].iter().fold(0.0f32, |l, v| l.max(v.stroke)) / LEAF_STROKE;
    let parts: Vec<Part> = prototypes.par_iter().zip(&held).map(|(p, h)| Part::of(p, longest(h))).collect();
    let mut table = WindTable::new(graph, &parts);
    if still {
        table = table.stilled();
    }
    let limb = |p: usize| {
        let organs = &graph.limbs.as_ref()?.organs;
        let k = graph.organs.proto_id.iter().position(|id| id.0 as usize == p).filter(|&k| organs[k].2 == Hold::Limb)?;
        // The table is in the plant's space, the part in its own.
        let back = graph.organs.matrix(k).inverse();
        Some(table.line(organs[k].0?)?.into_iter().map(|p| back.transform_point3(p)).collect())
    };
    for (i, (p, held)) in prototypes.iter_mut().zip(held).enumerate() {
        // A limb with a skin of its own. It is one piece with its row, so it counts from where that starts.
        let held = limb(i).map_or(held, |line| {
            p.stem = Some(Stem { line, ..Default::default() });
            hold(p)
        });
        for (m, held) in [&mut p.wood, &mut p.foliage, &mut p.accent].into_iter().zip(held) {
            let one = |h: Held| if table.is_still() { Address::STILL } else { h.at.with_leaf(h.at.across, table.stroke_share(h.stroke)) };
            m.wind = held.into_iter().map(one).collect();
        }
    }
    table
}

/// For a plant whose body was built in one piece, or limb by limb.
pub(crate) fn body(m: &mut MeshData, table: &WindTable, graph: &mut PlantGraph) {
    if let Some(l) = &mut graph.limbs {
        m.wind = std::mem::take(&mut l.body).into_iter().map(|on| on.map_or(Address::STILL, |(limb, t)| table.wood(limb, t))).collect();
        assert_eq!(m.wind.len(), m.positions.len(), "{}: every vertex of the body has its place on a limb", graph.species_id);
        return;
    }
    m.wind = m.positions.iter().map(|p| table.body(BranchId(0), *p)).collect();
}

/// How the points of a placed part are held, in the part's own space.
pub(crate) struct Way<'a> {
    stem: Option<&'a Stem>,
    arc: ArcShare,
    reach: f32,
}

/// Largest strain that flutter may cause, less what rounding adds: a stored direction is off by up to `TILT`, the sine of 16°.
const STRAIN: f32 = 0.038;
const TILT: f32 = 0.28;

impl<'a> Way<'a> {
    pub fn of(p: &'a PrototypeMesh) -> Self {
        let reach = [&p.wood, &p.foliage, &p.accent].iter().flat_map(|m| &m.positions).fold(1e-6f32, |r, v| r.max(v.length()));
        Self { stem: p.stem.as_ref(), arc: ArcShare::of(p.stem.as_ref().map_or(&[], |s| &s.line)), reach }
    }

    /// The longest share of the stem that a straight strip may stand for and stay within `metres` of it in the wind.
    pub fn span(&self, metres: f32) -> f32 {
        self.stem.map_or(1.0, |s| {
            let long: f32 = s.line.windows(2).map(|w| w[0].distance(w[1])).sum();
            // Turn and distance from the foot both grow along a fan, over a `g` of only 0.2: ten times the error for the same share.
            arc_span(LIMB_LIMIT * long * if s.fan { 10.0 } else { 1.0 }, metres)
        })
    }

    /// Whether a part bends along a line.
    pub fn bends(&self) -> bool {
        self.stem.is_some_and(|s| !s.fan)
    }

    /// Whether a part bends along a line, and a card that reaches along `long` runs beside it.
    pub fn beside(&self, long: Vec3) -> bool {
        self.stem.filter(|s| !s.fan).is_some_and(|s| (s.line[s.line.len() - 1] - s.line[0]).normalize_or_zero().dot(long.normalize_or_zero()).abs() > 0.7)
    }

    /// The nearest point of the stem that is level with `p` on the way `along`, and its place on the stem. A stalk that rises
    /// steeply under a level blade is level with it twice.
    pub fn level(&self, p: Vec3, along: Vec3) -> (Vec3, Address) {
        let line = self.stem.map_or(&[][..], |s| &s.line);
        let mut best = (f32::INFINITY, p, 0.0, f32::INFINITY);
        for (i, w) in line.windows(2).enumerate() {
            let [a, b] = [w[0], w[1]].map(|q| (q - p).dot(along));
            let t = if a == b { 0.0 } else { (a / (a - b)).clamp(0.0, 1.0) };
            let off = (a + (b - a) * t).abs();
            let on = w[0].lerp(w[1], t);
            let far = on.distance(p);
            if off < best.0 - 1e-5 || off < best.0 + 1e-5 && far < best.3 {
                best = (off, on, i as f32 + t, far);
            }
        }
        (best.1, Address::new(0, self.arc.at(best.2 / (line.len().max(2) - 1) as f32), 0.0))
    }

    /// The point of the stem at this share of its length.
    pub fn on(&self, g: f32) -> Vec3 {
        let line = self.stem.map_or(&[][..], |s| &s.line);
        let last = line.len().max(2) - 1;
        let share = |k: usize| self.arc.at(k as f32 / last as f32);
        let k = (1..last).find(|&k| share(k) >= g).unwrap_or(last);
        let (from, to) = (share(k - 1), share(k));
        line.get(k - 1).zip(line.get(k)).map_or(Vec3::ZERO, |(a, b)| a.lerp(*b, ((g - from) / (to - from).max(1e-6)).clamp(0.0, 1.0)))
    }

    /// Along a stem: the place on its line. Otherwise the way from the foot, as a share of the longest.
    pub fn at(&self, p: Vec3) -> Address {
        match self.stem {
            Some(s) if s.fan => Address::new(0, s.rocks(p), 0.0),
            Some(s) => Address::new(0, self.arc.at(nearest(&s.line, p)), 0.0),
            None => Address::new(0, 0.0, (p.length() / self.reach).min(1.0)),
        }
    }
}

/// How a vertex is held, with the metres it flutters in place of the share.
#[derive(Clone, Copy, Default)]
struct Held {
    at: Address,
    stroke: f32,
}

/// Points in cells, each with what holds it, to find the nearest one.
struct Near<'a> {
    way: &'a Way<'a>,
    cell: f32,
    /// The first and last point of each cell.
    cells: HashMap<IVec3, [u32; 2]>,
    /// Which of them hold something, by blocks of `BLOCK` cells a side.
    blocks: HashMap<IVec3, Vec<IVec3>>,
    /// Each with what holds it, unless that is its place on the way, and the next in its cell.
    points: Vec<(Vec3, Option<Held>, u32)>,
    /// The cell of the last one: the next is mostly in it as well.
    last: (IVec3, u32),
    lo: IVec3,
    hi: IVec3,
}

const END: u32 = u32::MAX;
const BLOCK: i32 = 8;

impl<'a> Near<'a> {
    fn new(way: &'a Way<'a>, cell: f32) -> Self {
        Self { way, cell, cells: HashMap::default(), blocks: HashMap::default(), points: Vec::new(), last: (IVec3::MIN, END), lo: IVec3::MAX, hi: IVec3::MIN }
    }

    fn at(&self, p: Vec3) -> IVec3 {
        (p / self.cell).floor().as_ivec3()
    }

    fn add(&mut self, p: Vec3, held: Option<Held>) {
        let (c, new) = (self.at(p), self.points.len() as u32);
        self.points.push((p, held, END));
        if c == self.last.0 && self.last.1 != END {
            self.points[self.last.1 as usize].2 = new;
            self.last.1 = new;
            return;
        }
        // Where the cell that was left ends now.
        if self.last.1 != END {
            self.cells.get_mut(&self.last.0).unwrap()[1] = self.last.1;
        }
        (self.lo, self.hi) = (self.lo.min(c), self.hi.max(c));
        let here = self.cells.entry(c).or_insert([new, END]);
        if here[1] != END {
            self.points[here[1] as usize].2 = new;
        } else if here[0] == new {
            self.blocks.entry(c.div_euclid(IVec3::splat(BLOCK))).or_default().push(c);
        }
        here[1] = new;
        self.last = (c, new);
    }

    /// The points of a cell, in the order they came.
    fn of(&self, first: u32) -> impl Iterator<Item = &(Vec3, Option<Held>, u32)> {
        let get = |k: u32| self.points.get(k as usize);
        std::iter::successors(get(first), move |p| get(p.2))
    }

    /// Adds a mesh, with points along its longer edges.
    fn add_mesh(&mut self, m: &MeshData, step: f32) {
        m.positions.iter().for_each(|p| self.add(*p, None));
        for t in m.indices.as_chunks::<3>().0 {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])].into_iter().filter(|(a, b)| a < b) {
                let [a, b] = [a, b].map(|i| m.positions[i as usize]);
                let n = (a.distance(b) / step) as usize;
                for p in (1..=n).map(|i| a.lerp(b, i as f32 / (n + 1) as f32)) {
                    self.add(p, None);
                }
            }
        }
    }

    /// The nearest point closer than `best`, and what holds it.
    fn nearest(&self, p: Vec3, mut best: f32) -> Option<(f32, Held)> {
        let c = self.at(p);
        let mut found = None;
        // How near the walls of its own cell are. Whatever lies `r` rings out is that and `r - 1` cells away.
        let inside = p / self.cell - c.as_vec3();
        let wall = inside.min(1.0 - inside).min_element().max(0.0) * self.cell * 0.9999;
        let last = if self.cells.is_empty() { -1 } else { (c - self.lo).abs().max((self.hi - c).abs()).max_element() };
        for r in 0..=last {
            if r > 0 && best <= wall + (r - 1) as f32 * self.cell {
                break;
            }
            if r > 1 {
                // From here on most cells are empty: only those that hold something. Of equals the one that the rings find first.
                let gap = |lo: IVec3, side: i32| {
                    let off = (lo - c).as_vec3();
                    (off - inside).max(inside - off - side as f32).max(Vec3::ZERO).length() * self.cell * 0.9999
                };
                let far = (best / self.cell).min(last as f32).ceil() as i32 + 1;
                let [from, to] = [c - far, c + far].map(|c| c.div_euclid(IVec3::splat(BLOCK)));
                let around = (to - from + 1).as_vec3().element_product();
                let mut blocks: Vec<(f32, &Vec<IVec3>)> = Vec::new();
                let mut look = |b: IVec3, cells| {
                    let off = gap(b * BLOCK, BLOCK);
                    if off < best {
                        blocks.push((off, cells));
                    }
                };
                if around < self.blocks.len() as f32 {
                    for x in from.x..=to.x {
                        for y in from.y..=to.y {
                            for z in from.z..=to.z {
                                let b = IVec3::new(x, y, z);
                                self.blocks.get(&b).into_iter().for_each(|cells| look(b, cells));
                            }
                        }
                    }
                } else {
                    self.blocks.iter().for_each(|(b, cells)| look(*b, cells));
                }
                blocks.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                let mut first = (0, IVec3::ZERO);
                for (off, cells) in blocks {
                    if off > best {
                        break;
                    }
                    for at in cells {
                        let off = *at - c;
                        let ring = off.abs().max_element();
                        if ring < r || gap(*at, 1) > best {
                            continue;
                        }
                        for (q, held, _) in self.of(self.cells[at][0]) {
                            let (d, turn) = (q.distance(p), (ring, off));
                            let sooner = found.is_some() && first.0 > 0 && d == best && (turn.0, turn.1.to_array()) < (first.0, first.1.to_array());
                            if d < best || sooner {
                                (best, first, found) = (d, turn, Some((d, *q, *held)));
                            }
                        }
                    }
                }
                break;
            }
            for x in -r..=r {
                for y in -r..=r {
                    let edge = x.abs() == r || y.abs() == r;
                    for z in (-r..=r).step_by(if edge || r == 0 { 1 } else { 2 * r as usize }) {
                        let off = IVec3::new(x, y, z);
                        // How far that cell itself is.
                        let gap = (off.as_vec3() - inside).max(inside - off.as_vec3() - 1.0).max(Vec3::ZERO) * self.cell * 0.9999;
                        if gap.length_squared() >= best * best {
                            continue;
                        }
                        let Some([start, _]) = self.cells.get(&(c + off)) else { continue };
                        for (q, held, _) in self.of(*start) {
                            let d = q.distance_squared(p);
                            if d < best * best && d.sqrt() < best {
                                best = d.sqrt();
                                found = Some((best, *q, *held));
                            }
                        }
                    }
                }
            }
        }
        found.map(|(d, q, held)| (d, held.unwrap_or_else(|| Held { at: self.way.at(q), stroke: 0.0 })))
    }
}

/// A leaf, flower or fruit.
struct Piece {
    /// 1 = foliage, 2 = accent.
    mesh: usize,
    corners: Vec<u32>,
    tris: Vec<[u32; 3]>,
}

impl Piece {
    /// How steeply the leaf's surface rises toward `thin` on its way along `long`, 0 when flat and at most a half. An edge there
    /// changes its length when the leaf flutters.
    fn steep(&self, m: &MeshData, long: Vec3, thin: Vec3) -> f32 {
        let edge = |a: u32, b: u32| {
            let d = m.positions[a as usize] - m.positions[b as usize];
            (d.dot(long) * d.dot(thin)).abs() / (d.length() * d.length().max(1e-3)).max(1e-12)
        };
        self.tris.iter().flat_map(|&[a, b, c]| [edge(a, b), edge(b, c), edge(c, a)]).fold(0.0, f32::max)
    }
}

/// The leaf or fruit each vertex belongs to: what triangles or a shared place join. Numbered in order of first vertex.
pub(crate) fn pieces(m: &MeshData) -> Vec<u32> {
    fn root(up: &mut [u32], mut i: u32) -> u32 {
        while up[i as usize] != i {
            up[i as usize] = up[up[i as usize] as usize];
            i = up[i as usize];
        }
        i
    }
    let mut up: Vec<u32> = (0..m.positions.len() as u32).collect();
    let mut join = |a: u32, b: u32| {
        let (a, b) = (root(&mut up, a), root(&mut up, b));
        up[a.max(b) as usize] = a.min(b);
    };
    let mut seen = HashMap::default();
    for (i, p) in m.positions.iter().enumerate() {
        join(i as u32, *seen.entry((*p * 1e5).round().as_ivec3()).or_insert(i as u32));
    }
    for t in m.indices.as_chunks::<3>().0 {
        join(t[0], t[1]);
        join(t[0], t[2]);
    }
    (0..up.len() as u32).map(|i| root(&mut up, i)).collect()
}

/// What holds every vertex of a placed part, in the part's own space. Wood is held along its way. A loose piece moves as one with the
/// place it touches: on wood, or on a piece that hangs on wood in turn.
fn hold(p: &PrototypeMesh) -> [Vec<Held>; 3] {
    let (way, meshes) = (Way::of(p), [&p.wood, &p.foliage, &p.accent]);
    let mut out = meshes.map(|m| m.positions.iter().map(|&v| Held { at: way.at(v), stroke: 0.0 }).collect::<Vec<_>>());
    if p.stem.as_ref().is_some_and(|s| s.fan) {
        return out;
    }
    if p.foliage.positions.is_empty() && p.accent.positions.is_empty() {
        return out;
    }
    let cell = (way.reach / 80.0).max(1e-3);
    let mut near = Near::new(&way, cell);
    near.add_mesh(&p.wood, (way.reach / 500.0).max(5e-4));
    let mut loose: Vec<Piece> = Vec::new();
    for mesh in [1, 2] {
        let mut slot: HashMap<u32, usize> = HashMap::default();
        let own = pieces(meshes[mesh]);
        for (i, k) in own.iter().enumerate() {
            let at = *slot.entry(*k).or_insert_with(|| {
                loose.push(Piece { mesh, corners: Vec::new(), tris: Vec::new() });
                loose.len() - 1
            });
            loose[at].corners.push(i as u32);
        }
        for t in meshes[mesh].indices.as_chunks::<3>().0 {
            loose[slot[&own[t[0] as usize]]].tris.push(*t);
        }
    }
    if p.wood.is_empty() {
        near.add(Vec3::ZERO, None);
    }
    if p.wood.is_empty() && p.stem.is_some() {
        // Without wood, what starts at its foot or runs along it is what bends: a stalk, and the blade that goes on from it.
        loose.retain(|piece| {
            let g = piece.corners.iter().map(|&i| out[piece.mesh][i as usize].at.g);
            let (lo, hi) = g.fold((1.0f32, 0.0f32), |(l, h), g| (l.min(g), h.max(g)));
            let along = lo < 0.01 || hi - lo > 0.25;
            if along {
                for &i in &piece.corners {
                    near.add(meshes[piece.mesh].positions[i as usize], Some(out[piece.mesh][i as usize]));
                }
            }
            !along
        });
    }
    let mut reach = (way.reach * 0.002).max(5e-4);
    // What came in last. A piece that nothing else was near enough for can only touch that, until it may reach further.
    let mut fresh: Option<Near> = None;
    while !loose.is_empty() {
        let foot = |piece: &Piece| {
            let look = |best: Option<(f32, Held, Vec3)>, i: &u32| {
                let v = meshes[piece.mesh].positions[*i as usize];
                fresh.as_ref().unwrap_or(&near).nearest(v, best.map_or(reach, |b| b.0)).map(|(d, h)| (d, h, v)).or(best)
            };
            piece.corners.iter().fold(None, look)
        };
        let feet: Vec<_> = loose.par_iter().map(foot).collect();
        if feet.iter().all(Option::is_none) {
            // Nothing else touches: let the closest ones reach further.
            reach *= 2.0;
            fresh = None;
            continue;
        }
        let mut last = Near::new(&way, cell);
        let mut rest = Vec::new();
        for (piece, foot) in loose.into_iter().zip(feet) {
            let Some((_, on, foot)) = foot else {
                rest.push(piece);
                continue;
            };
            let m = meshes[piece.mesh];
            // What hangs on a leaf goes along with it and does not flutter by itself.
            let flutters = piece.mesh == 1 && on.stroke == 0.0;
            let (long, thin) = axes(m, &piece.corners, foot);
            let rate = if flutters { LEAF_STROKE.min(STRAIN / (piece.steep(m, long, thin) + TILT)) } else { 0.0 };
            let leaf = if flutters { on.at.with_leaf(thin, 0.0) } else { on.at };
            for &i in &piece.corners {
                let v = m.positions[i as usize];
                // Growing along the leaf only: a folded leaf would be pulled wide if it grew across as well.
                let stroke = if flutters { rate * (v - foot).dot(long).max(0.0) } else { on.stroke };
                let held = Held { at: leaf, stroke };
                out[piece.mesh][i as usize] = held;
                near.add(v, Some(held));
                last.add(v, Some(held));
            }
        }
        loose = rest;
        fresh = Some(last);
    }
    out
}

/// The way from a leaf's foot to its middle, and the way it is thinnest at a right angle to that.
fn axes(m: &MeshData, corners: &[u32], foot: Vec3) -> (Vec3, Vec3) {
    let points = || corners.iter().map(|&i| m.positions[i as usize] - foot);
    let long = points().sum::<Vec3>().normalize_or(Vec3::X);
    let spread = points().map(|p| p - long * p.dot(long)).fold(Mat3::ZERO, |s, p| s + Mat3::from_cols(p * p.x, p * p.y, p * p.z));
    // Of the three, one is `long` itself, along which nothing is left.
    let axes = eigen_sym(spread * (1.0 / spread.to_cols_array().iter().fold(1e-12f32, |a, v| a.max(v.abs()))));
    let thin = axes.into_iter().find(|a| a.dot(long).abs() < 0.7).unwrap_or(Vec3::Y);
    (long, thin.reject_from_normalized(long).normalize_or(long.any_orthonormal_vector()))
}

/// The place on `line` nearest to `p`, counted in points.
fn nearest(line: &[Vec3], p: Vec3) -> f32 {
    let mut best = (f32::INFINITY, 0.0);
    for (i, s) in line.windows(2).enumerate() {
        let way = s[1] - s[0];
        let t = ((p - s[0]).dot(way) / way.length_squared().max(1e-12)).clamp(0.0, 1.0);
        let d = p.distance_squared(s[0] + way * t);
        if d < best.0 {
            best = (d, i as f32 + t);
        }
    }
    best.1 / (line.len().max(2) - 1) as f32
}
