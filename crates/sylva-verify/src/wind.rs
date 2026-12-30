//! Gate 15: moves the meshes as an engine would and measures what tears. No picture is drawn. See `docs/plans/wind.md`, section 7.

use crate::bvh::{Bvh, Tri};
use crate::geometry::weld;
use crate::{Status, generate_as};
use glam::{Mat3, Mat4, Quat, Vec3, Vec4};
use rayon::prelude::*;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::time::Instant;
use sylva_core::wind::{Address, Placed, Point, Pose, STEM, TRUNK, Wind, WindTable, move_far, move_point};
use sylva_core::{BranchId, BranchRole, GeneratedAsset, LOD_SCREEN_SIZES, LodSet, MeshData, PlantGraph, PrototypeMesh, SpeciesRecipe};
use sylva_mesh::MeshOptions;

/// Metres per second: the middles of Beaufort 2, 5 and 8. Five seconds of each, at 60 frames.
const SPEEDS: [f32; 3] = [2.5, 9.0, 19.0];
const FRAMES: u32 = 300;
const RATE: f32 = 60.0;
/// Every tenth frame is looked at, and then every frame around the worst.
const STEP: u32 = 10;
/// Each has its own direction, stretch of time and phases.
const WINDS: [u32; 2] = [1, 2];
/// Directions in which every row is put at its limit, because five seconds can miss the worst moment.
const WAYS: u32 = 8;
const LINES: f32 = 1080.0;
/// Shorter edges count by how much they change, as if they were this long: 5% of it is 0.05 mm.
const SHORT: f64 = 1e-3;
/// Surfaces this close hold on to each other.
const TOUCH: f32 = 2e-3;
/// Triangles of the assembled plant. Of a larger one only some twigs are looked at whole, but the foot of each.
const ASSEMBLE_LIMIT: usize = 400_000;

/// Share of the plant's height within which two levels show the same twig. A flat card over an arched frond is this far off it.
const NEAR: f32 = 0.15;
/// Share of a limb's length within which a level draws it at a card's foot.
const DRAWN: f32 = 0.05;

const ROOTS: usize = 0;
const STRETCH: usize = 1;
const JOINTS: usize = 2;
/// Most pixels a metre counts for at a joint, so that a gap under a millimetre passes on the smallest plant too.
const FINEST: f32 = 2000.0;
const LEVELS: usize = 3;
const IMPOSTOR: usize = 4;
const NAMES: [&str; 5] = ["roots", "stretch", "joints", "levels", "impostor"];

#[derive(Clone, Debug, Deserialize)]
pub struct WindLimits {
    /// Individuals per species.
    pub seeds: u64,
    pub roots_max_m: f32,
    pub stretch_max: f32,
    pub joints_max_px: f32,
    pub levels_max_px: f32,
    pub impostor_max_px: f32,
    pub moves_min_px: f32,
    /// Species that may stand still. Any other plant that does not move fails.
    pub still: Vec<String>,
}

impl WindLimits {
    fn most(&self) -> [f32; 5] {
        [self.roots_max_m, self.stretch_max, self.joints_max_px, self.levels_max_px, self.impostor_max_px]
    }
}

/// What the mesh builders have to hand over. Each list has one entry per vertex, in the order of its mesh.
#[derive(Clone, Debug, Default)]
pub struct Addresses {
    pub skeleton: Vec<Address>,
    /// Wood, foliage and accent of each prototype, in its own space: what [`Placed::vertex`] takes.
    pub prototypes: Vec<[Vec<Address>; 3]>,
    pub levels: Vec<Vec<Address>>,
    /// For levels made of cards: where each card is held at rest, and its vertex that stays there. A card for several twigs
    /// is held on their limb at the card's own `g`.
    pub feet: Vec<Vec<(Vec3, u32)>>,
}

/// The table and addresses that the builders gave a plant.
fn given(a: &GeneratedAsset) -> (WindTable, Addresses) {
    let by = |m: &MeshData| {
        assert_eq!(m.wind.len(), m.positions.len(), "{}: a mesh without wind addresses", a.species_id);
        m.wind.clone()
    };
    let levels = a.lods.as_ref().map_or(&[][..], |l| &l.levels[..]);
    // A card has no vertex of its own at its foot, so the corner that turns least stands in: it is asked to carry the point of
    // the limb that its address names. That a card names the right point is for the comparison of levels to find out.
    let feet = |m: &MeshData| {
        let cards = m.indices.as_chunks::<6>().0.iter().filter(|t| m.mat_ids[t[0] as usize] == 1);
        let foot = |t: &[u32; 6]| {
            let v = *t.iter().min_by(|a, b| m.wind[**a as usize].twig.total_cmp(&m.wind[**b as usize].twig))?;
            let held = m.wind[v as usize];
            // The card of a frond or a shoot is the stem itself and hangs on nothing; its foot is checked with the roots.
            a.wind.rows.get(held.row as usize).filter(|r| r.parent != STEM).map(|r| (r.at(held.g), v))
        };
        cards.filter_map(foot).collect()
    };
    let addresses = Addresses {
        skeleton: by(&a.skeleton_mesh),
        prototypes: a.prototypes.iter().map(|p| [&p.wood, &p.foliage, &p.accent].map(by)).collect(),
        levels: levels.iter().map(|l| by(&l.mesh)).collect(),
        feet: levels.iter().map(|l| feet(&l.mesh)).collect(),
    };
    (a.wind.clone(), addresses)
}

/// What moves a vertex.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Carrier {
    By(Address),
    /// A strip of the impostor at this share of the plant's height.
    Far(f32),
    /// The single number of before, moved as MAGE does.
    Weight {
        weight: f32,
        leaf: bool,
    },
}

impl std::fmt::Display for Carrier {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Carrier::By(a) => write!(f, "row {} g {:.3} twig {:.3} leaf {:.3}", a.row, a.g, a.twig, a.stroke),
            other => write!(f, "{other:?}"),
        }
    }
}

impl Carrier {
    /// Where `p` goes if it is held as this vertex is.
    fn carry(self, p: Point, pose: &Pose) -> Vec3 {
        match self {
            Carrier::By(a) => move_point(p, a.attributes(), pose).pos,
            Carrier::Far(share) => move_far(p.pos, share, pose),
            Carrier::Weight { weight, leaf } => weighted(p.pos, weight, leaf, &pose.wind),
        }
    }
}

/// MAGE's bend (`primitives.wgsl`), as measured in section 2 of the plan. Its full strength is our strongest wind.
fn weighted(mut p: Vec3, weight: f32, leaf: bool, w: &Wind) -> Vec3 {
    let (z, t) = ((w.speed / SPEEDS[2]).min(1.0), w.time);
    let k = if weight > 1e-4 { weight } else { (p.y / 14.0).clamp(0.0, 1.0) };
    let gust = (t * (0.95 + 0.75 * z)).sin() + 0.45 * (t * 0.43).sin();
    p += Vec3::new(gust, 0.0, 0.65 * (t * (0.78 + 0.55 * z)).cos()) * (k * k * (0.09 + 0.24 * z));
    if leaf {
        let (far, turn) = (k * (0.018 + 0.045 * z), t * (3.2 + 1.8 * z) + p.dot(Vec3::new(1.7, 2.3, 1.5)));
        p += Vec3::new(turn.sin(), 0.5 * (turn * 1.17).cos(), 0.0) * far;
    }
    p
}

/// A place on a triangle: its corners and their shares.
type Hold = ([u32; 3], [f32; 3]);

/// Three places inside a triangle. A card's corners are empty air.
const INSIDE: [[f32; 3]; 3] = [[2.0 / 3.0, 1.0 / 6.0, 1.0 / 6.0], [1.0 / 6.0, 2.0 / 3.0, 1.0 / 6.0], [1.0 / 6.0, 1.0 / 6.0, 2.0 / 3.0]];

fn blend(points: &[Vec3], (corners, shares): Hold) -> Vec3 {
    (0..3).map(|k| points[corners[k] as usize] * shares[k]).sum()
}

/// The shares of a triangle's corners at `q`, a point on it.
fn shares(q: Vec3, t: &Tri) -> [f32; 3] {
    let (u, v, w) = ((t[1] - t[0]).as_dvec3(), (t[2] - t[0]).as_dvec3(), (q - t[0]).as_dvec3());
    let (uu, uv, vv, wu, wv) = (u.dot(u), u.dot(v), v.dot(v), w.dot(u), w.dot(v));
    let det = uu * vv - uv * uv;
    if det <= 1e-12 * uu * vv {
        let near = (0..3).fold(0, |a, b| if t[b].distance(q) < t[a].distance(q) { b } else { a });
        return std::array::from_fn(|i| if i == near { 1.0 } else { 0.0 });
    }
    let b = ((vv * wu - uv * wv) / det).clamp(0.0, 1.0);
    let c = ((uu * wv - uv * wu) / det).clamp(0.0, 1.0 - b);
    [1.0 - b - c, b, c].map(|v| v as f32)
}

/// One part of the plant held by another at the point `at`.
#[derive(Clone, Copy, Debug)]
pub struct Joint {
    pub kind: &'static str,
    pub at: Vec3,
    part: Hold,
    on: Hold,
}

/// A mesh in the plant's space, with what moves it.
#[derive(Clone, Debug, Default)]
pub struct Drawn {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub mats: Vec<u8>,
    pub tris: Vec<[u32; 3]>,
    pub by: Vec<Carrier>,
    /// Vertices that may not move.
    pub still: Vec<u32>,
    pub joints: Vec<Joint>,
    /// Vertices at one place.
    seams: Vec<[u32; 2]>,
    edges: Vec<[u32; 2]>,
}

struct Surface {
    tris: Vec<Tri>,
    tree: Bvh,
}

impl Surface {
    fn of(d: &Drawn) -> Self {
        let tris: Vec<Tri> = d.tris.iter().map(|t| t.map(|i| d.positions[i as usize])).collect();
        Self { tree: Bvh::new(&tris), tris }
    }

    /// The place nearest to `p` on the triangles that `keep` accepts, and its distance.
    fn near(&self, d: &Drawn, p: Vec3, keep: impl Fn(usize) -> bool) -> Option<(Hold, f32)> {
        self.near_by(d, p, |i| keep(i).then_some(0.0))
    }

    /// The same, but only up to a distance of `reach`.
    fn near_within(&self, d: &Drawn, p: Vec3, reach: f32, keep: impl Fn(usize) -> bool) -> Option<(Hold, f32)> {
        let (i, q, _) = self.tree.nearest_by(&self.tris, p, reach, |i| keep(i).then_some(0.0))?;
        Some(((d.tris[i], shares(q, &self.tris[i])), q.distance(p))).filter(|n| n.1 <= reach)
    }

    fn near_by(&self, d: &Drawn, p: Vec3, extra: impl Fn(usize) -> Option<f32>) -> Option<(Hold, f32)> {
        let (i, q, _) = self.tree.nearest_by(&self.tris, p, f32::INFINITY, extra)?;
        Some(((d.tris[i], shares(q, &self.tris[i])), q.distance(p)))
    }
}

fn root(up: &mut [u32], mut i: u32) -> u32 {
    while up[i as usize] != i {
        up[i as usize] = up[up[i as usize] as usize];
        i = up[i as usize];
    }
    i
}

/// The point nearest to `p`, if one is within `reach`.
fn nearest(points: &[Vec3], p: Vec3, reach: f32) -> Option<usize> {
    let near = points.iter().map(|q| q.distance(p)).enumerate().min_by(|a, b| a.1.total_cmp(&b.1))?;
    (near.1 <= reach).then_some(near.0)
}

impl Drawn {
    /// Without addresses it moves by the weights of before.
    pub fn new(m: &MeshData, given: Option<&[Address]>) -> Self {
        let leaf = |i: usize| m.mat_ids.get(i) == Some(&1);
        let by: Vec<Carrier> = match given {
            Some(a) => a.iter().map(|a| Carrier::By(*a)).collect(),
            None => m.wind_weights.iter().enumerate().map(|(i, w)| Carrier::Weight { weight: *w, leaf: leaf(i) }).collect(),
        };
        assert_eq!(by.len(), m.positions.len(), "every vertex needs something that carries it");
        Self {
            positions: m.positions.clone(),
            normals: m.normals.clone(),
            mats: m.mat_ids.clone(),
            tris: m.indices.as_chunks::<3>().0.to_vec(),
            by,
            ..Default::default()
        }
    }

    fn append(&mut self, o: &Drawn) {
        let base = self.positions.len() as u32;
        let hold = |(c, s): Hold| (c.map(|i| i + base), s);
        self.positions.extend_from_slice(&o.positions);
        self.normals.extend_from_slice(&o.normals);
        self.mats.extend_from_slice(&o.mats);
        self.by.extend_from_slice(&o.by);
        self.tris.extend(o.tris.iter().map(|t| t.map(|i| i + base)));
        self.joints.extend(o.joints.iter().map(|j| Joint { part: hold(j.part), on: hold(j.on), ..*j }));
    }

    fn placed(mut self, at: Mat4, how: &Placed) -> Self {
        let turn = Mat3::from_mat4(at).inverse().transpose();
        self.positions.iter_mut().for_each(|p| *p = at.transform_point3(*p));
        self.normals.iter_mut().for_each(|n| *n = (turn * *n).normalize_or(Vec3::Y));
        self.joints.iter_mut().for_each(|j| j.at = at.transform_point3(j.at));
        for c in &mut self.by {
            if let Carrier::By(a) = c {
                *a = how.vertex(*a);
            }
        }
        self
    }

    /// Nothing but the triangle of a place on it.
    fn only(&self, (corners, _): Hold) -> Self {
        let c = corners.map(|i| i as usize);
        Self {
            positions: c.map(|i| self.positions[i]).to_vec(),
            normals: c.map(|i| self.normals[i]).to_vec(),
            mats: c.map(|i| self.mats[i]).to_vec(),
            by: c.map(|i| self.by[i]).to_vec(),
            tris: vec![[0, 1, 2]],
            ..Default::default()
        }
    }

    fn mat(&self, tri: usize) -> u8 {
        self.mats[self.tris[tri][0] as usize]
    }

    /// The connected piece that each triangle belongs to.
    fn pieces(&self) -> Vec<u32> {
        let mut up = weld(&self.positions);
        for t in &self.tris {
            let a = root(&mut up, t[0]);
            for &v in &t[1..] {
                let b = root(&mut up, v);
                up[b as usize] = a;
            }
        }
        self.tris.iter().map(|t| root(&mut up, t[0])).collect()
    }

    /// Where branches leave their parents, at four points around each foot. Bark that is one piece with its parent's has no joint:
    /// there a wrong address shows as stretch or as an open seam.
    fn join_branches(&mut self, g: &PlantGraph, all: &Surface) {
        let (b, d, piece) = (&g.branches, &*self, self.pieces());
        let look = |i: usize| -> Option<Vec<Joint>> {
            let (id, parent) = (BranchId(i as u32), b.parent[i]?);
            if b.severed[i] {
                return None;
            }
            // The piece that is this branch's bark, if this mesh draws it.
            let bark = |id: BranchId| {
                let on = |t: f32| {
                    let (p, _, r) = b.sample(id, t);
                    all.tree.nearest_of(&all.tris, p, |k| d.mat(k) == 0).filter(|n| n.2 <= 1.5 * r + 0.005).map(|n| piece[n.0])
                };
                let near: Vec<u32> = [0.3, 0.45, 0.6, 0.75, 0.9].into_iter().filter_map(on).collect();
                let votes = |g: u32| near.iter().filter(|n| **n == g).count();
                near.iter().copied().max_by_key(|g| votes(*g)).filter(|g| votes(*g) >= 3)
            };
            let own = bark(id)?;
            // Another limb may cross right at the foot, so not simply the nearest one.
            let host = bark(parent).filter(|h| *h != own)?;
            let (foot, axis, thick) = b.sample(parent, b.parent_t[i]);
            let out = |t: f32| (b.sample(id, t).0 - foot).reject_from_normalized(axis).length() >= thick;
            let past = (0..=40).map(|k| k as f32 / 40.0).find(|t| out(*t))?;
            let (mut lo, mut hi) = ((past - 1.0 / 40.0).max(0.0), past);
            for _ in 0..12 {
                let mid = 0.5 * (lo + hi);
                if out(mid) { hi = mid } else { lo = mid }
            }
            let (at, dir, r) = b.sample(id, hi);
            let side = dir.any_orthonormal_vector() * r;
            let one = |k: u32| {
                let at = at + Quat::from_axis_angle(dir, k as f32 * TAU / 4.0) * side;
                let (part, _) = all.near(d, at, |i| d.mat(i) == 0 && piece[i] == own)?;
                let (on, _) = all.near_within(d, at, r + TOUCH, |i| d.mat(i) == 0 && piece[i] == host)?;
                Some(Joint { kind: "branch", at, part, on })
            };
            Some((0..4).filter_map(one).collect())
        };
        let found: Vec<Joint> = (0..b.len()).into_par_iter().filter_map(look).flatten_iter().collect();
        self.joints.extend(found);
    }

    /// Leaves, flowers and fruit: each loose piece is held where it comes nearest to wood, or to another piece if no wood is there.
    /// Straws of a tuft pass each other closer than a leaf sits on its own, so what it touches on its own row comes first. A leaf on
    /// the wrong row touches nothing of that row, and is compared with whatever is there.
    fn join_leaves(&mut self) {
        let (d, all, piece) = (&*self, Surface::of(self), self.pieces());
        let mut loose: BTreeMap<u32, Option<Vec<u32>>> = BTreeMap::new();
        for (i, t) in d.tris.iter().enumerate() {
            let corners = loose.entry(piece[i]).or_insert_with(|| Some(Vec::new()));
            if d.mat(i) == 0 {
                *corners = None;
            } else if let Some(c) = corners {
                c.extend(t);
            }
        }
        let look = |(own, corners): (&u32, &Option<Vec<u32>>)| -> Option<Joint> {
            let corners = corners.as_ref()?;
            let row = |v: u32| if let Carrier::By(a) = d.by[v as usize] { Some(a.row) } else { None };
            let home = row(*corners.first()?);
            let foot = |wood: bool, at_home: bool, reach: f32| {
                let keep = |i: usize| piece[i] != *own && (!wood || d.mat(i) == 0) && (!at_home || d.tris[i].iter().any(|v| row(*v) == home));
                let near = corners.iter().filter_map(|&v| all.near_within(d, d.positions[v as usize], reach, keep).map(|(on, gap)| (v, on, gap)));
                near.min_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)))
            };
            let touches = |wood, at_home| foot(wood, at_home, TOUCH);
            let (v, on, _) = touches(true, true).or_else(|| touches(false, true)).or_else(|| touches(true, false)).or_else(|| foot(false, false, f32::INFINITY))?;
            Some(Joint { kind: "leaf", at: d.positions[v as usize], part: ([v; 3], [1.0, 0.0, 0.0]), on })
        };
        let found: Vec<Joint> = loose.par_iter().filter_map(look).collect();
        self.joints.extend(found);
    }

    /// Bark that belongs to roots or to the stretch of a trunk that the table keeps still. Found by place, not by address.
    fn hold_bark(&mut self, g: &PlantGraph, t: &WindTable) {
        type Rod = [(Vec3, f32); 2];
        // The table speaks of the limbs that the plant was built with. `branches` is only an axis then.
        let b = g.limbs.as_ref().map_or(&g.branches, |l| &l.branches);
        let (mut still, mut moving): (Vec<Rod>, Vec<Rod>) = (Vec::new(), Vec::new());
        for i in (0..b.len()).filter(|&i| !b.severed[i]) {
            let id = BranchId(i as u32);
            let n = 4 * b.points(id).len().saturating_sub(1);
            for k in 0..n {
                let [from, to] = [k, k + 1].map(|k| k as f32 / n as f32);
                let a = t.wood(id, to);
                let rests = a.g == 0.0 && a.twig == 0.0 && t.rows.get(a.row as usize).is_none_or(|r| r.parent < 0);
                let rod = [from, to].map(|t| b.sample(id, t)).map(|(p, _, r)| (p, r));
                if rests || b.role[i] == BranchRole::Root { still.push(rod) } else { moving.push(rod) }
            }
        }
        let top = still.iter().flatten().map(|(p, r)| p.y + r).fold(f32::NEG_INFINITY, f32::max);
        moving.retain(|rod| rod.iter().any(|(p, r)| p.y - r <= top));
        let gap = |p: Vec3, rods: &[Rod]| {
            let one = |[(a, ra), (b, rb)]: &Rod| {
                let f = ((p - *a).dot(*b - *a) / a.distance_squared(*b).max(1e-12)).clamp(0.0, 1.0);
                p.distance(a.lerp(*b, f)) - (ra + (rb - ra) * f)
            };
            rods.iter().map(one).fold(f32::INFINITY, f32::min)
        };
        let held = |i: &u32| {
            let p = self.positions[*i as usize];
            self.mats[*i as usize] == 0 && p.y <= top && gap(p, &still) < gap(p, &moving)
        };
        let found: Vec<u32> = (0..self.positions.len() as u32).into_par_iter().filter(held).collect();
        self.still.extend(found);
    }

    /// The foot of every stem that stands in the ground by itself.
    fn hold_stems(&mut self, t: &WindTable) {
        let rows: Vec<_> = (0u32..).zip(&t.rows).filter(|(_, r)| r.parent == STEM).collect();
        let stems = rows.into_par_iter();
        // Its own foot: in a tuft another stem's leaf may be closer to it.
        let own = |i: &usize, row: u32| match self.by[*i] {
            Carrier::By(a) => a.row == row,
            _ => true,
        };
        let foot = |(k, r): (u32, &sylva_core::wind::Row)| {
            let near = (0..self.by.len()).filter(|i| own(i, k)).map(|i| (i, self.positions[i].distance(r.foot))).min_by(|a, b| a.1.total_cmp(&b.1))?;
            (near.1 <= 0.02 * r.length).then_some(near.0 as u32)
        };
        let found: Vec<u32> = stems.filter_map(foot).collect();
        self.still.extend(found);
        if t.is_still() {
            // Nothing of it may move.
            self.still = (0..self.positions.len() as u32).collect();
        }
    }

    /// Lists edges and seams. Call it last.
    fn finish(mut self) -> Self {
        let sides = |&[a, b, c]: &[u32; 3]| [[a, b], [b, c], [c, a]].map(|[a, b]| [a.min(b), a.max(b)]);
        self.edges = self.tris.iter().flat_map(sides).collect();
        self.edges.par_sort_unstable();
        self.edges.dedup();
        self.seams = weld(&self.positions).into_iter().enumerate().map(|(i, j)| [j, i as u32]).filter(|[a, b]| a != b).collect();
        self
    }

    /// The row a triangle belongs to at this size. Where a limb starts, some corners are still on what carries it, whose row comes first.
    fn row(&self, tri: usize, table: &WindTable, size: f32) -> u32 {
        let of = |v: u32| if let Carrier::By(a) = self.by[v as usize] { table.holder(a.row, a.g, size).0 } else { 0 };
        self.tris[tri].map(of).into_iter().max().unwrap_or(0)
    }

    /// The same, with a row apart for what stands still. Its address is the foot of the first row, but it is no part of that limb.
    fn row_or_none(&self, tri: usize, table: &WindTable, size: f32) -> u32 {
        let still = |v: u32| matches!(self.by[v as usize], Carrier::By(a) if a == Address::STILL);
        if self.tris[tri].into_iter().all(still) { u32::MAX } else { self.row(tri, table, size) }
    }

    /// Where on its row a card is held that moves as one.
    fn held(&self, tri: usize, table: &WindTable, size: f32) -> Option<f32> {
        let [a, b, c] = self.tris[tri].map(|v| if let Carrier::By(a) = self.by[v as usize] { Some(table.holder(a.row, a.g, size)) } else { None });
        a.filter(|_| a == b && b == c).map(|a| a.1)
    }

    fn carry(&self, vertex: u32, at: Vec3, pose: &Pose) -> Vec3 {
        let i = vertex as usize;
        self.by[i].carry(Point { pos: at, nrm: self.normals[i], tan: Vec3::X }, pose)
    }

    pub fn moved(&self, pose: &Pose) -> Vec<Vec3> {
        (0..self.positions.len()).map(|i| self.carry(i as u32, self.positions[i], pose)).collect()
    }

    fn shift(&self, now: &[Vec3], at: Hold) -> Vec3 {
        blend(now, at) - blend(&self.positions, at)
    }

    /// How much farther than the point `on` a point `at` beside it goes, held the same way.
    fn beside(&self, on: Hold, at: Vec3, pose: &Pose) -> Vec3 {
        let from = blend(&self.positions, on);
        (0..3).map(|k| (self.carry(on.0[k], at, pose) - self.carry(on.0[k], from, pose) - (at - from)) * on.1[k]).sum()
    }

    /// How far apart one point gets when both sides of the joint carry it. At least as much as the growth of their distance, and it
    /// also sees a foot that slides along its parent or sits deep inside it.
    fn gap(&self, j: &Joint, pose: &Pose) -> f32 {
        let side = |(corners, shares): Hold| -> Vec3 { (0..3).map(|k| self.carry(corners[k], j.at, pose) * shares[k]).sum() };
        side(j.part).distance(side(j.on))
    }

    /// Roots, stretch and joints of this mesh, whose vertices are at `now`.
    fn strain(&self, now: &[Vec3], pose: &Pose) -> [Worst; 5] {
        let mut out = [Worst::default(); 5];
        let rest = &self.positions;
        for &i in &self.still {
            out[ROOTS].add(now[i as usize].distance(rest[i as usize]), rest[i as usize]);
        }
        for &[a, b] in &self.edges {
            let long = |p: &[Vec3]| p[a as usize].as_dvec3().distance(p[b as usize].as_dvec3());
            let was = long(rest);
            let sides = Some(([self.by[a as usize], self.by[b as usize]], was as f32));
            let value = ((long(now) - was).abs() / was.max(SHORT)) as f32;
            out[STRETCH] = out[STRETCH].max(Worst { value, at: rest[a as usize], sides, ..Default::default() });
        }
        for j in &self.joints {
            let sides = Some(([self.by[j.part.0[0] as usize], self.by[j.on.0[0] as usize]], j.at.distance(blend(rest, j.on))));
            out[JOINTS] = out[JOINTS].max(Worst { value: self.gap(j, pose), at: j.at, sides, ..Default::default() });
        }
        for &[a, b] in &self.seams {
            let open = |p: &[Vec3]| p[a as usize] - p[b as usize];
            let sides = Some(([self.by[a as usize], self.by[b as usize]], open(rest).length()));
            out[JOINTS] = out[JOINTS].max(Worst { value: open(now).distance(open(rest)), at: rest[a as usize], sides, ..Default::default() });
        }
        out
    }
}

/// A moment of the check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum When {
    /// Index into `SPEEDS`, wind and frame.
    At(usize, u32, u32),
    /// Every row at its limit, in one of `WAYS` directions.
    Limit(u32),
}

impl std::fmt::Display for When {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            When::At(speed, wind, frame) => write!(f, "{} m/s, wind {wind}, frame {frame}", SPEEDS[*speed]),
            When::Limit(way) => write!(f, "at the limit, way {way}"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Worst {
    pub value: f32,
    pub at: Vec3,
    pub when: Option<When>,
    /// 0 for the whole plant, then the levels from 1.
    pub mesh: usize,
    /// What moves the two sides, and how far apart they are at rest.
    pub sides: Option<([Carrier; 2], f32)>,
}

impl Worst {
    /// Not a number is the worst there is, so it cannot pass.
    fn max(self, o: Self) -> Self {
        if o.value > self.value || o.value.is_nan() { o } else { self }
    }

    fn add(&mut self, value: f32, at: Vec3) {
        *self = self.max(Self { value, at, ..Default::default() });
    }
}

fn worse(a: [Worst; 5], b: [Worst; 5]) -> [Worst; 5] {
    std::array::from_fn(|i| a[i].max(b[i]))
}

/// The worst of each measure: every tenth frame, then each frame around the worst ones, then the limit.
fn scan(look: impl Fn(When) -> [Worst; 5] + Sync) -> [Worst; 5] {
    let all = |list: &[When]| list.par_iter().map(|&w| look(w).map(|v| Worst { when: Some(w), ..v })).reduce(Default::default, worse);
    let coarse = all(&steps(0..SPEEDS.len()));
    let around = |w: When| -> Vec<When> {
        let When::At(speed, wind, frame) = w else { return Vec::new() };
        (frame.saturating_sub(STEP - 1)..(frame + STEP).min(FRAMES)).map(|f| When::At(speed, wind, f)).collect()
    };
    let mut near: Vec<When> = coarse.iter().filter_map(|w| w.when).flat_map(around).collect();
    near.sort_unstable();
    near.dedup();
    let limit: Vec<When> = (0..WAYS).map(When::Limit).collect();
    worse(worse(coarse, all(&near)), all(&limit))
}

fn steps(speeds: std::ops::Range<usize>) -> Vec<When> {
    let of = |s: usize| WINDS.into_iter().flat_map(move |w| (0..FRAMES).step_by(STEP as usize).map(move |f| When::At(s, w, f)));
    speeds.flat_map(of).collect()
}

/// The parts of a [`GeneratedAsset`] that the check needs.
#[derive(Clone, Copy)]
pub struct Meshes<'a> {
    pub graph: &'a PlantGraph,
    pub skeleton: &'a MeshData,
    pub prototypes: &'a [PrototypeMesh],
    pub lods: Option<&'a LodSet>,
}

/// A place on the coarser level and the nearest one on the finer.
#[derive(Clone, Copy, Debug)]
struct Pair {
    coarse: Hold,
    fine: Hold,
}

/// A plant ready to be moved.
#[derive(Clone, Debug)]
pub struct Plant {
    pub table: WindTable,
    block: Vec<Vec4>,
    /// Full detail. The vertices of the bark come first.
    pub whole: Drawn,
    bark: usize,
    pub levels: Vec<Drawn>,
    pairs: Vec<Vec<Pair>>,
    /// Heights at which the impostor bends, from the lowest.
    pub strips: Vec<(f32, Carrier)>,
}

/// One prototype with its leaves joined on, and the place where it is held.
struct Twig {
    mesh: Drawn,
    foot: Option<Hold>,
}

fn twig(p: &PrototypeMesh, given: Option<&[Vec<Address>; 3]>) -> Twig {
    let mut mesh = Drawn::default();
    for (mat, m) in [&p.wood, &p.foliage, &p.accent].into_iter().enumerate() {
        let mut part = Drawn::new(m, given.map(|g| &g[mat][..]));
        part.mats = vec![mat as u8; m.positions.len()];
        mesh.append(&part);
    }
    mesh.join_leaves();
    let all = Surface::of(&mesh);
    let foot = all.near(&mesh, Vec3::ZERO, |i| mesh.mat(i) == 0).or_else(|| all.near(&mesh, Vec3::ZERO, |_| true));
    Twig { foot: foot.map(|f| f.0), mesh }
}

impl Plant {
    pub fn of(a: &GeneratedAsset) -> Self {
        let m = Meshes { graph: &a.graph, skeleton: &a.skeleton_mesh, prototypes: &a.prototypes, lods: a.lods.as_ref() };
        let (table, addresses) = given(a);
        Self::new(m, table, Some(&addresses))
    }

    pub fn new(m: Meshes, table: WindTable, given: Option<&Addresses>) -> Self {
        let trunk = table.rows.iter().any(|r| r.parent == TRUNK);
        let build = |(k, l): (usize, &sylva_core::LodLevel)| {
            let mut d = Drawn::new(&l.mesh, given.map(|g| &g.levels[k][..]));
            let all = Surface::of(&d);
            d.join_branches(m.graph, &all);
            if m.lods.is_some_and(|l| l.uses_alpha_cards) {
                for &(at, v) in given.and_then(|g| g.feet.get(k)).into_iter().flatten() {
                    // Far levels leave thin limbs out. A card whose limb is not drawn has nothing to come loose from.
                    let row = if let Carrier::By(a) = d.by[v as usize] { a.row } else { 0 };
                    let on = all.near(&d, at, |i| d.mat(i) == 0 && d.row(i, &table, 1.0) == row);
                    if let Some((on, _)) = on.filter(|n| n.1 <= DRAWN * table.rows[row as usize].length) {
                        d.joints.push(Joint { kind: "card", at, part: ([v; 3], [1.0, 0.0, 0.0]), on });
                    }
                }
            } else {
                d.join_leaves();
            }
            if trunk {
                d.hold_bark(m.graph, &table);
            }
            d.hold_stems(&table);
            d.finish()
        };
        let levels: Vec<Drawn> = m.lods.map_or(&[][..], |l| &l.levels[..]).par_iter().enumerate().map(build).collect();
        let strips = m.lods.map_or(Vec::new(), |l| strips(&l.impostor_mesh, table.height, given.is_some()));
        let mut plant = Self {
            block: table.block(),
            whole: assemble(m, &table, given),
            bark: m.skeleton.positions.len(),
            levels,
            pairs: Vec::new(),
            strips,
            table,
        };
        plant.pair();
        plant
    }

    /// Finds for places all over each level the nearest one of the same material on the finer level.
    fn pair(&mut self) {
        let high = self.table.height;
        let pairs = |(k, w): (usize, &[Drawn])| {
            let (fine, coarse, size) = (&w[0], &w[1], LOD_SCREEN_SIZES[k + 1]);
            let all = Surface::of(fine);
            let fine_rows: Vec<u32> = (0..fine.tris.len()).map(|k| fine.row_or_none(k, &self.table, size)).collect();
            let one = |i: usize| {
                let of = INSIDE.map(|s| (coarse.tris[i], s));
                let (row, held) = (coarse.row_or_none(i, &self.table, size), coarse.held(i, &self.table, size));
                let long = self.table.rows.get(row as usize).map_or(0.0, |r| r.length);
                let near = |at: Hold| {
                    let p = blend(&coarse.positions, at);
                    // In a tuft the nearest surface may be another frond, which sways its own way. A coarse triangle on the wrong
                    // row finds nothing near on that row, and is then compared with whatever is there.
                    let alike = |k: usize| fine.mat(k) == coarse.mat(i);
                    // Two branches that leave a limb far apart can cross. So the way along the limb between their holds counts as well.
                    let apart = |k: usize| held.zip(fine.held(k, &self.table, size)).map_or(0.0, |(a, b)| (a - b).abs() * long);
                    let own = all.near_by(fine, p, |k| (alike(k) && fine_rows[k] == row).then(|| apart(k))).filter(|n| n.1 <= NEAR * high);
                    let same = own.or_else(|| all.near(fine, p, alike));
                    same.or_else(|| all.near(fine, p, |_| true)).map(|(on, _)| Pair { coarse: at, fine: on })
                };
                of.into_iter().filter_map(near).collect::<Vec<_>>()
            };
            (0..coarse.tris.len()).into_par_iter().flat_map_iter(one).collect::<Vec<_>>()
        };
        self.pairs = self.levels.windows(2).enumerate().map(pairs).collect();
    }

    /// The plant at one moment, drawn at `size`, its height as a share of the screen's.
    fn pose(&self, when: When, size: f32) -> Pose<'_> {
        let dir = |a: f32| Quat::from_rotation_y(a) * Vec3::X;
        match when {
            When::At(speed, seed, frame) => {
                let time = seed as f32 * 20.0 + frame as f32 / RATE;
                Pose::new(&self.block, Wind { dir: dir(seed as f32 * 2.4), speed: SPEEDS[speed], time, size, seed, ..Default::default() })
            }
            When::Limit(way) => {
                let (time, dir) = (way as f32, dir(way as f32 * TAU / WAYS as f32));
                Pose::at_limit(&self.block, Wind { dir, speed: SPEEDS[2], time, size, seed: way, ..Default::default() })
            }
        }
    }

    /// Where the impostor's picture at `x` goes. Between two strips it is stretched.
    fn far(&self, x: Vec3, pose: &Pose) -> Vec3 {
        let k = self.strips.partition_point(|s| s.0 < x.y).clamp(1, self.strips.len() - 1);
        let go = |(y, by): (f32, Carrier)| {
            let p = x.with_y(y);
            by.carry(Point { pos: p, nrm: Vec3::Y, tan: Vec3::X }, pose) - p
        };
        let (a, b) = (self.strips[k - 1], self.strips[k]);
        go(a).lerp(go(b), ((x.y - a.0) / (b.0 - a.0)).clamp(0.0, 1.0))
    }

    /// Every measure at one moment. `pose` gives that moment for a size on screen.
    fn look<'a>(&'a self, pose: impl Fn(f32) -> Pose<'a>) -> [Worst; 5] {
        let near = pose(1.0);
        let pixels = |size: f32| size * LINES / self.table.height;
        // Joints are measured in metres and judged by what shows of them where a level is used.
        let shown = |mut found: [Worst; 5], size: f32| {
            found[JOINTS].value *= pixels(size).min(FINEST);
            found
        };
        let mut out = shown(self.whole.strain(&self.whole.moved(&near), &near), 1.0);
        for (k, level) in self.levels.iter().enumerate() {
            // A level is drawn from this size down, and changes places with the finer one here.
            let size = LOD_SCREEN_SIZES[k];
            let p = pose(size);
            let now = level.moved(&p);
            out = worse(out, shown(level.strain(&now, &p), size).map(|w| Worst { mesh: k + 1, ..w }));
            if k > 0 {
                let (fine, px) = (&self.levels[k - 1], pixels(size));
                let before = fine.moved(&p);
                for pair in &self.pairs[k - 1] {
                    // The same point on either level, as drawn: flat between its corners. That the levels differ in shape is for gate 6.
                    let at = blend(&level.positions, pair.coarse);
                    let off = level.shift(&now, pair.coarse).distance(fine.shift(&before, pair.fine) + fine.beside(pair.fine, at, &p));
                    let sides = [level.by[pair.coarse.0[0] as usize], fine.by[pair.fine.0[0] as usize]];
                    let apart = at.distance(blend(&fine.positions, pair.fine));
                    out[LEVELS] = out[LEVELS].max(Worst { value: off * px, at, when: None, mesh: k + 1, sides: Some((sides, apart)) });
                }
            }
        }
        if let Some(last) = self.levels.last().filter(|_| self.strips.len() > 1) {
            let size = LOD_SCREEN_SIZES[4];
            let p = pose(size);
            let now = last.moved(&p);
            for at in last.tris.iter().flat_map(|t| INSIDE.map(|s| (*t, s))) {
                let x = blend(&last.positions, at);
                out[IMPOSTOR].add(last.shift(&now, at).distance(self.far(x, &p)) * pixels(size), x);
            }
        }
        out
    }

    /// How far the tip of the trunk travels in a fresh wind, or that of the stem that moves most, in pixels at full size. Twigs and
    /// leaves at the tip do not count.
    fn travel(&self) -> f32 {
        let far = |(row, r): (u32, &sylva_core::wind::Row)| -> Option<f32> {
            let trunk = r.parent == TRUNK;
            if !trunk && r.parent != STEM {
                return None;
            }
            let among = &self.whole.positions[..if trunk { self.bark } else { self.whole.positions.len() }];
            // What rocks about its foot has no line to follow, so its farthest point counts.
            let i = if r.q == [Vec3::ZERO; 3] {
                let own = |i: &usize| matches!(self.whole.by[*i], Carrier::By(a) if a.row == row);
                (0..among.len()).filter(own).max_by(|a, b| among[*a].distance(r.foot).total_cmp(&among[*b].distance(r.foot)))?
            } else {
                nearest(among, r.at(1.0), 0.1 * r.length)?
            };
            let by = match self.whole.by[i] {
                Carrier::By(a) => Carrier::By(Address { twig: 0.0, stroke: 0.0, ..a }),
                Carrier::Weight { weight, .. } => Carrier::Weight { weight, leaf: false },
                other => other,
            };
            let at = Point { pos: self.whole.positions[i], nrm: Vec3::Y, tan: Vec3::X };
            let path = |w: u32| -> Vec<Vec3> {
                (0..FRAMES).step_by(STEP as usize).map(|f| by.carry(at, &self.pose(When::At(1, w, f), 1.0))).collect()
            };
            let long = |p: Vec<Vec3>| p.iter().flat_map(|a| p.iter().map(move |b| a.distance(*b))).fold(0.0, f32::max);
            Some(WINDS.map(|w| long(path(w))).into_iter().fold(0.0, f32::max))
        };
        self.table.rows.par_iter().enumerate().map(|(k, r)| (k as u32, r)).filter_map(far).reduce(|| 0.0, f32::max) * LINES / self.table.height
    }

    pub fn check(&self) -> Report {
        let start = Instant::now();
        let worst = scan(|w| self.look(|size| self.pose(w, size)));
        let turn =
            steps(2..3).par_iter().map(|w| self.pose(*w, 1.0).tips.iter().map(|t| t.length()).fold(0.0, f32::max)).reduce(|| 0.0, f32::max);
        let meshes = || std::iter::once(&self.whole).chain(&self.levels);
        Report {
            worst,
            travel: self.travel(),
            counts: [
                meshes().map(|d| d.still.len()).sum(),
                meshes().map(|d| d.edges.len()).sum(),
                meshes().map(|d| d.joints.len() + d.seams.len()).sum(),
                self.pairs.iter().map(Vec::len).sum(),
                if self.strips.len() > 1 { self.levels.last().map_or(0, |l| 3 * l.tris.len()) } else { 0 },
            ],
            turn,
            rows: self.table.rows.len(),
            trunk: self.table.rows.iter().find(|r| r.parent == TRUNK).map(|r| r.frequency),
            table_bytes: self.block.len() * 16,
            seconds: start.elapsed().as_secs_f32(),
        }
    }
}

/// The whole plant in one mesh. Of a large one only an even sample of the twigs, the ones that turn most among them, and of each
/// other twig the triangle at its foot.
fn assemble(m: Meshes, table: &WindTable, given: Option<&Addresses>) -> Drawn {
    let o = &m.graph.organs;
    let mut out = Drawn::new(m.skeleton, given.map(|g| &g.skeleton[..]));
    let bark = Surface::of(&out);
    out.join_branches(m.graph, &bark);
    out.hold_bark(m.graph, table);
    let twigs: Vec<Twig> = m.prototypes.par_iter().enumerate().map(|(i, p)| twig(p, given.map(|g| &g.prototypes[i]))).collect();
    let of = |k: usize| twigs.get(o.proto_id[k].0 as usize);
    let size = |k: usize| of(k).map_or(0, |t| t.mesh.tris.len());
    let mut order: Vec<usize> = (0..o.len()).filter(|&k| size(k) > 0).collect();
    let turns = |k: usize| table.organ(k).foot + table.organ(k).gain;
    order.sort_by(|&a, &b| turns(b).total_cmp(&turns(a)).then(a.cmp(&b)));
    let every = order.iter().map(|&k| size(k)).sum::<usize>().div_ceil(ASSEMBLE_LIMIT).max(1);
    for (n, &k) in order.iter().enumerate() {
        let Some(t) = of(k) else { continue };
        let full = n % every == 0;
        let (part, foot) = match t.foot {
            Some(f) if !full => (t.mesh.only(f), Some(([0, 1, 2], f.1))),
            None if !full => continue,
            foot => (t.mesh.clone(), foot),
        };
        let (base, at) = (out.positions.len() as u32, o.position[k]);
        let on = bark.near(&out, at, |_| true);
        out.append(&part.placed(o.matrix(k), &table.organ(k)));
        if let (Some((corners, shares)), Some((on, _))) = (foot, on) {
            out.joints.push(Joint { kind: "twig", at, part: (corners.map(|i| i + base), shares), on });
        }
    }
    out.hold_stems(table);
    out.finish()
}

/// The heights at which the upright cards of an impostor have vertices.
fn strips(m: &MeshData, height: f32, addressed: bool) -> Vec<(f32, Carrier)> {
    let by = |i: usize| {
        if addressed {
            Carrier::Far(m.positions[i].y / height)
        } else {
            Carrier::Weight { weight: m.wind_weights[i], leaf: true }
        }
    };
    let upright = (0..m.positions.len()).filter(|&i| m.normals[i].y.abs() < 0.5);
    let mut out: Vec<(f32, Carrier)> = upright.map(|i| (m.positions[i].y, by(i))).collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.dedup_by(|a, b| a.0 - b.0 < 1e-3);
    out
}

#[derive(Clone, Debug)]
pub struct Report {
    pub worst: [Worst; 5],
    /// Pixels that the trunk's or a stem's tip travels at 9 m/s.
    pub travel: f32,
    /// How many places each measure looked at.
    pub counts: [usize; 5],
    /// Reported without a limit: largest turn of a tip, rows, the trunk's frequency, size of the table.
    pub turn: f32,
    pub rows: usize,
    pub trunk: Option<f32>,
    pub table_bytes: usize,
    pub seconds: f32,
}

impl Report {
    pub fn faults(&self, lim: &WindLimits, id: &str) -> Vec<String> {
        let mut out = Vec::new();
        for (i, (w, most)) in self.worst.iter().zip(lim.most()).enumerate() {
            // A plant may have no joints, but it has a foot, edges and levels.
            if self.counts[i] == 0 && i != JOINTS {
                out.push(format!("{}: nothing to measure", NAMES[i]));
            } else if w.value > most || w.value.is_nan() {
                let when = w.when.map_or(String::new(), |w| w.to_string());
                let sides = w.sides.map_or(String::new(), |([a, b], far)| format!("; {a}, {b}, {:.1} mm apart", far * 1000.0));
                out.push(format!("{} {} {} near ({:.2}, {:.2}, {:.2}), {when}{sides}", NAMES[i], show(i, w.value), if w.mesh == 0 { "full plant".into() } else { format!("LOD{}", w.mesh - 1) }, w.at.x, w.at.y, w.at.z));
            }
        }
        let moves = self.travel >= lim.moves_min_px;
        if !moves && !lim.still.iter().any(|s| s == id) {
            out.push(format!("stands still: its tip travels {:.2} px", self.travel));
        }
        out
    }
}

fn show(measure: usize, v: f32) -> String {
    match measure {
        STRETCH => format!("{:.2}%", v * 100.0),
        JOINTS | LEVELS | IMPOSTOR => format!("{v:.2} px"),
        _ => format!("{:.2} mm", v * 1000.0),
    }
}

pub fn run(due: &[SpeciesRecipe], lim: &WindLimits) -> (Status, String, Vec<String>) {
    let mut details = vec![format!(
        "{:<22}{:>8}{:>11}{:>10}{:>11}{:>10}{:>10}{:>10}  reported",
        "species", "faulty", "roots", "stretch", "joints", "levels", "impostor", "travels"
    )];
    let (mut clean, mut seconds) = (0, 0.0);
    for r in due {
        let seeds: Vec<u64> = (0..lim.seeds).map(|k| r.default_seed + k * 7919).collect();
        let mut all: Vec<Report> = Vec::new();
        // A few plants at a time: each check already uses every core.
        for some in seeds.chunks(4) {
            all.par_extend(some.par_iter().map(|&s| Plant::of(&generate_as(r, s, r.season, MeshOptions::hero_with_tex(128))).check()));
        }
        let faults: Vec<Vec<String>> = all.iter().map(|p| p.faults(lim, &r.id)).collect();
        let faulty = faults.iter().filter(|f| !f.is_empty()).count();
        clean += usize::from(faulty == 0 && !all.is_empty());
        seconds += all.iter().map(|p| p.seconds).sum::<f32>();
        let worst = all.iter().map(|p| p.worst).fold(Default::default(), worse);
        let most = |f: fn(&Report) -> f32| all.iter().map(f).fold(0.0, f32::max);
        let [roots, stretch, joints, levels, impostor]: [String; 5] = std::array::from_fn(|i| show(i, worst[i].value));
        details.push(format!(
            "{:<22}{:>8}{roots:>11}{stretch:>10}{joints:>11}{levels:>10}{impostor:>10}{:>10}  levels at 2160 lines {:.2} px, turn {:.3} rad, {} rows, {:.1} KB{}",
            r.id,
            format!("{faulty}/{}", all.len()),
            format!("{:.1} px", all.iter().map(|p| p.travel).fold(f32::INFINITY, f32::min)),
            worst[LEVELS].value * 2.0,
            most(|p| p.turn),
            most(|p| p.rows as f32),
            most(|p| p.table_bytes as f32) / 1024.0,
            all.iter().find_map(|p| p.trunk).map_or(String::new(), |f| format!(", trunk {f:.2} Hz")),
        ));
        if let Some(k) = faults.iter().position(|f| !f.is_empty()) {
            details.extend(faults[k].iter().map(|f| format!("    seed {}: {f}", seeds[k])));
        }
    }
    let measured = format!("{clean} of {} species clean, {seconds:.0} s of checking", due.len());
    (if clean < due.len() { Status::Fail } else { Status::Pass }, measured, details)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sylva_core::wind::Part;
    use sylva_core::{BoneId, LineageId, LodLevel, ProtoId};

    /// The limits of docs/GOAL.md, gate 15.
    fn limits() -> WindLimits {
        WindLimits {
            seeds: 1,
            roots_max_m: 0.001,
            stretch_max: 0.05,
            joints_max_px: 2.0,
            levels_max_px: 1.0,
            impostor_max_px: 1.0,
            moves_min_px: 1.0,
            still: vec!["stone".into()],
        }
    }

    /// Everything a builder would hand over for a small tree.
    struct Small {
        graph: PlantGraph,
        skeleton: MeshData,
        prototypes: Vec<PrototypeMesh>,
        lods: LodSet,
        table: WindTable,
        given: Addresses,
    }

    impl Small {
        fn plant(&self, addressed: bool) -> Plant {
            let m = Meshes { graph: &self.graph, skeleton: &self.skeleton, prototypes: &self.prototypes, lods: Some(&self.lods) };
            Plant::new(m, self.table.clone(), addressed.then_some(&self.given))
        }
    }

    type Mesh = (MeshData, Vec<Address>);

    fn vertex(m: &mut Mesh, p: Vec3, n: Vec3, mat: u8, weight: f32, a: Address) {
        m.0.positions.push(p);
        m.0.normals.push(n);
        m.0.mat_ids.push(mat);
        m.0.wind_weights.push(weight);
        m.1.push(a);
    }

    /// Rings of `sides` corners with a texture seam. `at` gives middle, direction, radius, weight and address at a share of the length.
    fn tube(m: &mut Mesh, sides: u32, rings: u32, at: impl Fn(f32) -> (Vec3, Vec3, f32, f32, Address)) {
        let base = m.0.positions.len() as u32;
        for i in 0..rings {
            let (p, d, r, weight, a) = at(i as f32 / (rings - 1) as f32);
            let u = d.cross(Vec3::new(0.3, 0.2, 0.9)).normalize();
            for k in 0..=sides {
                let n = Quat::from_axis_angle(d, k as f32 * TAU / sides as f32) * u;
                vertex(m, p + n * r, n, 0, weight, a);
            }
        }
        for i in 0..rings - 1 {
            for k in 0..sides {
                let a = base + i * (sides + 1) + k;
                let b = a + sides + 1;
                m.0.indices.extend([a, a + 1, b + 1, a, b + 1, b]);
            }
        }
    }

    /// The bark of every branch, with weights as `bark_mesh.rs` and `collar_sdf.rs` give them. Limbs widen into a collar at their foot.
    fn bark(g: &PlantGraph, t: &WindTable, sides: u32, rings: u32) -> Mesh {
        let mut m = Mesh::default();
        for i in 0..g.branches.len() {
            let (id, order) = (BranchId(i as u32), f32::from(g.branches.order[i]));
            let limb = g.branches.role[i] == BranchRole::Bough;
            tube(&mut m, sides, rings, |s| {
                let (p, d, r) = g.branches.sample(id, s);
                let collar = if limb { (1.0 - s / 0.15).max(0.0) } else { 0.0 };
                let weight = 0.55 * p.y.max(0.0) / g.height() + if collar > 0.0 { 0.0 } else { 0.18 * order };
                (p, d, r * (1.0 + 0.4 * collar), weight, t.wood(id, s))
            });
        }
        m
    }

    /// Trunk, two limbs with collars, a root, and on each limb three twigs with two leaves.
    fn small() -> Small {
        let mut g = PlantGraph::default();
        let mut grow = |on: Option<(BranchId, f32)>, role, from: Vec3, to: Vec3, r: [f32; 2]| {
            let pts: Vec<Vec3> = (0..=8).map(|i| from.lerp(to, i as f32 / 8.0)).collect();
            let rad: Vec<f32> = (0..=8).map(|i| r[0] + (r[1] - r[0]) * i as f32 / 8.0).collect();
            let order = u8::from(on.is_some());
            g.branches.push_branch(
                LineageId(0),
                on.map(|o| o.0),
                on.map_or(0.0, |o| o.1),
                order,
                role,
                1.0,
                1.0,
                1.0,
                &pts,
                &rad,
                &[Vec3::Y; 9],
            )
        };
        let trunk = grow(None, BranchRole::Trunk, Vec3::ZERO, Vec3::Y * 8.0, [0.22, 0.08]);
        let limbs = [
            grow(Some((trunk, 0.5)), BranchRole::Bough, Vec3::Y * 4.0, Vec3::new(1.6, 4.6, 0.2), [0.11, 0.03]),
            grow(Some((trunk, 0.7)), BranchRole::Bough, Vec3::Y * 5.6, Vec3::new(-1.0, 6.2, 1.2), [0.09, 0.03]),
        ];
        grow(Some((trunk, 0.05)), BranchRole::Root, Vec3::new(0.1, 0.4, 0.0), Vec3::new(0.9, -0.3, 0.0), [0.1, 0.04]);
        for limb in limbs {
            for (k, t) in [0.5, 0.75, 0.875].into_iter().enumerate() {
                let (p, d, r) = g.branches.sample(limb, t);
                let out = Quat::from_axis_angle(d, k as f32 * 2.0) * d.any_orthonormal_vector();
                let turn = Quat::from_rotation_arc(Vec3::Y, out);
                g.organs.push(LineageId(0), ProtoId(0), limb, t, p + out * r, turn, Vec3::ONE, 1.0, 0.5, 0.0, 1.0, BoneId::INVALID);
            }
        }
        g.recompute_bounds();
        // Far more leaves than are drawn, so that thick test limbs bend.
        let part = Part { leaves: 40.0, mass: 10.0, reach: 0.5, leaf: 0.1, middle: Vec3::Y * 0.2, ..Default::default() };
        let table = WindTable::new(&g, &[part]);

        let own = |y: f32| Address::new(0, 0.0, y / 0.5);
        let (mut wood, mut leaves) = (Mesh::default(), Mesh::default());
        tube(&mut wood, 4, 9, |s| (Vec3::Y * 0.45 * s, Vec3::Y, 0.006, 0.55 + 0.2 * s, own(0.45 * s)));
        for (k, y) in [0.2f32, 0.4].into_iter().enumerate() {
            // The foot lies on an edge of the stick, between two rings: on a vertex it would be one piece with the stick.
            let (u, base) = (Vec3::Y.cross(Vec3::new(0.3, 0.2, 0.9)).normalize(), leaves.0.positions.len() as u32);
            let (out, side) = (if k == 0 { u } else { -u }, u.cross(Vec3::Y));
            let foot = Vec3::Y * y + out * 0.006;
            let along = (out + Vec3::Y * 0.5).normalize();
            for (far, wide) in [(0.0, 0.0), (0.05, 0.025), (0.1, 0.0), (0.05, -0.025)] {
                let p = foot + along * far + side * wide;
                let a = own(y).with_leaf(along.cross(side), table.stroke_share(0.1 * far));
                vertex(&mut leaves, p, along.cross(side), 1, 0.55 + 0.35 * p.length(), a);
            }
            leaves.0.indices.extend([0, 1, 2, 0, 2, 3].map(|i| i + base));
        }

        let mut given = Addresses { prototypes: vec![[wood.1.clone(), leaves.1.clone(), Vec::new()]], ..Default::default() };
        let mut lods = LodSet { uses_alpha_cards: true, ..Default::default() };
        for (k, (sides, rings)) in [(8, 49), (6, 33), (4, 25), (3, 25)].into_iter().enumerate() {
            let (mut m, mut feet) = (bark(&g, &table, sides, rings), Vec::new());
            for i in 0..g.organs.len() {
                let (xf, how) = (g.organs.matrix(i), table.organ(i));
                feet.push((g.organs.position[i], m.0.positions.len() as u32));
                if k < 2 {
                    for part in [&wood, &leaves] {
                        let base = m.0.positions.len() as u32;
                        for (v, a) in part.1.iter().enumerate() {
                            let (p, n) = (part.0.positions[v], part.0.normals[v]);
                            let (p, n) = (xf.transform_point3(p), xf.transform_vector3(n));
                            vertex(&mut m, p, n, 1, part.0.wind_weights[v], how.vertex(*a));
                        }
                        m.0.indices.extend(part.0.indices.iter().map(|i| i + base));
                    }
                } else {
                    let base = m.0.positions.len() as u32;
                    for (x, y) in [(-0.06, 0.0), (0.06, 0.0), (0.06, 0.5), (-0.06, 0.5)] {
                        let p = Vec3::new(x, y, 0.0);
                        let weight = 0.55 + 0.35 * p.length();
                        vertex(&mut m, xf.transform_point3(p), xf.transform_vector3(Vec3::Z), 1, weight, how.vertex(Address::STILL));
                    }
                    m.0.indices.extend([0, 1, 2, 0, 2, 3].map(|i| i + base));
                }
            }
            lods.levels.push(LodLevel { name: format!("LOD{k}"), target_tris: 0, occ_threshold: 0.0, mesh: m.0 });
            given.levels.push(m.1);
            given.feet.push(feet);
        }
        let mut far = Mesh::default();
        for i in 0..=8 {
            let y = g.bounds_min.y + g.height() * i as f32 / 8.0;
            for x in [-1.5, 1.5] {
                vertex(&mut far, Vec3::new(x, y, 0.0), Vec3::Z, 1, 0.6 * i as f32 / 8.0, Address::STILL);
            }
        }
        lods.impostor_mesh = far.0;
        let skeleton = bark(&g, &table, 8, 49);
        given.skeleton = skeleton.1;
        let prototypes = vec![PrototypeMesh { name: "twig".into(), wood: wood.0, foliage: leaves.0, accent: MeshData::default(), stem: None }];
        Small { graph: g, skeleton: skeleton.0, prototypes, lods, table, given }
    }

    fn swung(mut p: Pose<'_>, k: f32) -> Pose<'_> {
        p.tips.iter_mut().for_each(|t| *t *= k);
        p
    }

    /// Damages a plant by an amount, and returns by how much every turn is multiplied. None if it has nothing to damage.
    type Damage = fn(&mut Plant, f32) -> Option<f32>;
    /// The size of the damage itself, worked out without the check.
    type Truth = for<'a> fn(&'a Plant, &dyn Fn(f32) -> Pose<'a>) -> f32;

    struct Fault {
        name: &'static str,
        measure: usize,
        most: f32,
        damage: Damage,
        truth: Truth,
    }

    const FAULTS: [Fault; 10] = [
        Fault { name: "root vertex with g above 0", measure: ROOTS, most: 0.5, damage: loose_root, truth: root_shift },
        Fault { name: "g flipped", measure: ROOTS, most: 1.0, damage: flip, truth: root_shift },
        Fault { name: "limits scaled up", measure: STRETCH, most: 8.0, damage: |_, x| Some(x), truth: longest },
        Fault { name: "ring with the next row's number", measure: STRETCH, most: 1.0, damage: wrong_ring, truth: longest },
        Fault { name: "twig with another g", measure: JOINTS, most: 0.5, damage: slid_twig, truth: widest },
        Fault { name: "twig share above 0 at the foot", measure: JOINTS, most: 40.0, damage: turned_foot, truth: widest },
        Fault { name: "collar with its limb's address", measure: JOINTS, most: 0.5, damage: loose_collar, truth: widest },
        Fault { name: "rows of level 2 in another order", measure: LEVELS, most: 1.0, damage: other_order, truth: level_shift },
        Fault { name: "card that follows one twig of its group", measure: LEVELS, most: 0.5, damage: lone_card, truth: level_shift },
        Fault { name: "straight impostor", measure: IMPOSTOR, most: 1.0, damage: straight, truth: far_shift },
    ];

    fn address(d: &mut Drawn, vertex: u32, f: impl Fn(&mut Address)) {
        if let Carrier::By(a) = &mut d.by[vertex as usize] {
            f(a);
        }
    }

    fn held(d: &Drawn, vertex: u32) -> Address {
        match d.by[vertex as usize] {
            Carrier::By(a) => a,
            _ => Address::STILL,
        }
    }

    /// Moves `g` by `x`, away from the nearer end.
    fn slide(a: &mut Address, x: f32) {
        a.g += if a.g < 0.5 { x } else { -x };
    }

    fn loose_root(p: &mut Plant, x: f32) -> Option<f32> {
        let v = *p.whole.still.last()?;
        address(&mut p.whole, v, |a| a.g = x);
        Some(1.0)
    }

    fn flip(p: &mut Plant, x: f32) -> Option<f32> {
        (0..p.whole.by.len() as u32).for_each(|v| address(&mut p.whole, v, |a| a.g = 1.0 - a.g));
        Some(x)
    }

    fn root_shift<'a>(p: &'a Plant, pose: &dyn Fn(f32) -> Pose<'a>) -> f32 {
        let pose = pose(1.0);
        let one = |v: &u32| {
            let (x, a) = (p.whole.positions[*v as usize], held(&p.whole, *v));
            move_point(Point { pos: x, nrm: Vec3::Y, tan: Vec3::X }, a.attributes(), &pose).pos.distance(x)
        };
        p.whole.still.iter().map(one).fold(0.0, f32::max)
    }

    fn longest<'a>(p: &'a Plant, pose: &dyn Fn(f32) -> Pose<'a>) -> f32 {
        let now = p.whole.moved(&pose(1.0));
        let one = |a: u32, b: u32| {
            let far = |p: &[Vec3]| f64::from(p[a as usize].distance(p[b as usize]));
            let (was, is) = (far(&p.whole.positions), far(&now));
            if was < 0.001 { (is - was).abs() / 0.001 } else { (is / was - 1.0).abs() }
        };
        p.whole.tris.iter().flat_map(|t| [one(t[0], t[1]), one(t[1], t[2]), one(t[2], t[0])]).fold(0.0, f64::max) as f32
    }

    fn wrong_ring(p: &mut Plant, x: f32) -> Option<f32> {
        let rows = &p.table.rows;
        let row = rows.iter().position(|r| r.parent >= 0).unwrap_or(0) as u32;
        let on = |v: &u32| {
            let a = held(&p.whole, *v);
            a.row == row && a.twig == 0.0
        };
        // Bark if the row has any, otherwise the stem itself.
        let bark: Vec<u32> = (0..p.bark as u32).filter(on).collect();
        let all = if bark.is_empty() { (0..p.whole.by.len() as u32).filter(on).collect() } else { bark };
        let g = all.iter().map(|v| held(&p.whole, *v).g).min_by(|a, b| (a - 0.5).abs().total_cmp(&(b - 0.5).abs()))?;
        let next = (row as usize + 1 < rows.len()).then_some(row + 1)?;
        for v in all.into_iter().filter(|v| held(&p.whole, *v).g == g).collect::<Vec<_>>() {
            address(&mut p.whole, v, |a| a.row = next);
        }
        Some(x)
    }

    /// The twig held farthest from the line about which its limb turns: only there does a turn at the foot show.
    fn a_twig(p: &Plant) -> Option<Joint> {
        let off = |j: &Joint| {
            let a = held(&p.whole, j.on.0[0]);
            p.table.rows.get(a.row as usize).map_or(0.0, |r| r.at(a.g).distance(j.at))
        };
        p.whole.joints.iter().filter(|j| j.kind == "twig").max_by(|a, b| off(a).total_cmp(&off(b))).copied()
    }

    /// The corners of a joint's own side, and the vertices that share their places, so that no seam opens.
    fn foot(p: &Plant, j: &Joint) -> Vec<u32> {
        let all = &p.whole.positions;
        let at = j.part.0.map(|v| all[v as usize]);
        (0..all.len() as u32).filter(|v| at.iter().any(|q| q.distance(all[*v as usize]) < 1e-5)).collect()
    }

    fn slid_twig(p: &mut Plant, x: f32) -> Option<f32> {
        foot(p, &a_twig(p)?).into_iter().for_each(|v| address(&mut p.whole, v, |a| slide(a, x)));
        Some(1.0)
    }

    fn turned_foot(p: &mut Plant, x: f32) -> Option<f32> {
        // Turning about its own foot hardly opens a gap, so the wind is what grows with `x`.
        foot(p, &a_twig(p)?).into_iter().for_each(|v| address(&mut p.whole, v, |a| a.twig = 1.0));
        Some(x)
    }

    /// The widest gap: each joint's place, moved by the addresses on either side.
    fn widest<'a>(p: &'a Plant, pose: &dyn Fn(f32) -> Pose<'a>) -> f32 {
        let pose = pose(1.0);
        let side = |at: Vec3, (corners, shares): Hold| {
            let mut sum = Vec3::ZERO;
            for (v, share) in corners.into_iter().zip(shares) {
                let point = Point { pos: at, nrm: p.whole.normals[v as usize], tan: Vec3::X };
                sum += move_point(point, held(&p.whole, v).attributes(), &pose).pos * share;
            }
            sum
        };
        p.whole.joints.iter().map(|j| side(j.at, j.part).distance(side(j.at, j.on))).fold(0.0, f32::max) * (LINES / p.table.height).min(FINEST)
    }

    /// The branch that starts nearest to the foot of its row, and that row.
    fn a_collar(p: &Plant) -> Option<(Joint, u32)> {
        let rows = || p.table.rows.iter().enumerate().filter(|(_, r)| r.parent >= 0);
        let near = |j: &Joint| rows().map(|(i, r)| (r.foot.distance(j.at), i as u32)).min_by(|a, b| a.0.total_cmp(&b.0));
        let all = p.whole.joints.iter().filter(|j| j.kind == "branch").filter_map(|j| near(j).map(|n| (j, n)));
        all.min_by(|a, b| a.1.0.total_cmp(&b.1.0)).map(|(j, n)| (*j, n.1))
    }

    fn loose_collar(p: &mut Plant, x: f32) -> Option<f32> {
        let (j, row) = a_collar(p)?;
        foot(p, &j).into_iter().for_each(|v| address(&mut p.whole, v, |a| *a = Address::new(row, x, 0.0)));
        Some(1.0)
    }

    /// Both level faults compare level 2 with an unharmed copy of itself, so that only the fault differs.
    fn copy_level(p: &mut Plant) -> Option<()> {
        p.levels[1] = p.levels.get(2)?.clone();
        p.pair();
        Some(())
    }

    fn other_order(p: &mut Plant, x: f32) -> Option<f32> {
        copy_level(p)?;
        let limbs: Vec<u32> = (0..p.table.rows.len() as u32).filter(|r| p.table.rows[*r as usize].parent != TRUNK).collect();
        if limbs.len() < 2 {
            return None;
        }
        let next = |row: u32| limbs.iter().position(|r| *r == row).map_or(row, |i| limbs[(i + 1) % limbs.len()]);
        (0..p.levels[2].by.len() as u32).for_each(|v| address(&mut p.levels[2], v, |a| a.row = next(a.row)));
        Some(x)
    }

    fn lone_card(p: &mut Plant, x: f32) -> Option<f32> {
        copy_level(p)?;
        let card = (0..p.levels[2].tris.len()).find(|&i| p.levels[2].mat(i) == 1)?;
        p.levels[2].tris[card].into_iter().for_each(|v| address(&mut p.levels[2], v, |a| slide(a, x)));
        Some(1.0)
    }

    fn level_shift<'a>(p: &'a Plant, pose: &dyn Fn(f32) -> Pose<'a>) -> f32 {
        let pose = pose(0.25);
        let [good, bad] = [1, 2].map(|k| p.levels[k].moved(&pose));
        let places = p.levels[2].tris.iter().flat_map(|t| INSIDE.map(|s| (*t, s)));
        places.map(|at| blend(&good, at).distance(blend(&bad, at))).fold(0.0, f32::max) * 270.0 / p.table.height
    }

    fn straight(p: &mut Plant, x: f32) -> Option<f32> {
        p.strips.iter_mut().for_each(|s| s.1 = Carrier::Far(0.0));
        Some(x)
    }

    fn far_shift<'a>(p: &'a Plant, pose: &dyn Fn(f32) -> Pose<'a>) -> f32 {
        let last = p.levels.last().unwrap();
        let now = last.moved(&pose(0.06));
        let places = last.tris.iter().flat_map(|t| INSIDE.map(|s| (*t, s)));
        places.map(|at| last.shift(&now, at).length()).fold(0.0, f32::max) * 64.8 / p.table.height
    }

    /// The least `x` up to `most` at which `f` reaches `target`.
    fn solve(target: f32, most: f32, f: impl Fn(f32) -> f32) -> Option<f32> {
        if f(most) < target {
            return None;
        }
        let (mut lo, mut hi) = (0.0, most);
        for _ in 0..18 {
            let mid = 0.5 * (lo + hi);
            if f(mid) < target { lo = mid } else { hi = mid }
        }
        Some(hi)
    }

    /// Plants every fault just past its limit and just inside. Returns what was judged wrongly, and what could not be planted.
    fn plant_faults(p: &Plant) -> (Vec<String>, Vec<&'static str>) {
        let most = limits().most();
        let (mut wrong, mut absent) = (Vec::new(), Vec::new());
        for f in &FAULTS {
            let damaged = |x: f32| {
                let mut q = p.clone();
                (f.damage)(&mut q, x).map(|k| (q, k))
            };
            let truth = |x: f32| {
                let Some((q, k)) = damaged(x) else { return 0.0 };
                (0..WAYS).map(|w| (f.truth)(&q, &|size| swung(q.pose(When::Limit(w), size), k))).fold(0.0, f32::max)
            };
            for (bad, share) in [(true, 1.1), (false, 0.9)] {
                let Some(x) = solve(most[f.measure] * share, f.most, truth) else {
                    absent.push(f.name);
                    break;
                };
                let (q, k) = damaged(x).unwrap();
                let seen = (0..WAYS).map(|w| q.look(|size| swung(q.pose(When::Limit(w), size), k))).fold(Default::default(), worse);
                let seen = seen[f.measure].value;
                if (seen > most[f.measure]) != bad {
                    wrong.push(format!("{}, size {x}, bad = {bad}: measured {}", f.name, show(f.measure, seen)));
                }
            }
        }
        (wrong, absent)
    }

    /// A trunk too stiff to be seen moving, just past the limit and just inside.
    fn plant_stiffness(p: &Plant) -> Vec<String> {
        let softened = |x: f32| {
            let mut q = p.clone();
            (0..q.table.rows.len()).for_each(|r| q.block[3 + 4 * r].w *= x);
            q
        };
        let truth = |x: f32| {
            let q = softened(x);
            let mut most = 0.0f32;
            for (i, r) in q.table.rows.iter().enumerate().filter(|(_, r)| r.parent < 0) {
                let tip = Point { pos: r.at(1.0), nrm: Vec3::Y, tan: Vec3::X };
                let at = |w, f| move_point(tip, Address::new(i as u32, 1.0, 0.0).attributes(), &q.pose(When::At(1, w, f), 1.0)).pos;
                for w in WINDS {
                    let path: Vec<Vec3> = (0..FRAMES).step_by(STEP as usize).map(|f| at(w, f)).collect();
                    most = path.iter().flat_map(|a| path.iter().map(move |b| a.distance(*b))).fold(most, f32::max);
                }
            }
            most * LINES / q.table.height
        };
        let mut wrong = Vec::new();
        for (bad, target) in [(true, 0.9), (false, 1.1)] {
            match solve(target, 1.0, truth) {
                Some(x) if (softened(x).travel() < limits().moves_min_px) == bad => {}
                Some(x) => wrong.push(format!("compliance x {x}, bad = {bad}: travels {} px", softened(x).travel())),
                None => wrong.push(format!("does not travel {target} px as it is")),
            }
        }
        wrong
    }

    #[test]
    fn a_sound_plant_passes_and_todays_weights_fail() {
        let s = small();
        assert!(s.table.rows.len() == 3 && s.table.rows[0].parent == TRUNK && s.table.rows[1].parent == 0);
        let p = s.plant(true);
        let kinds = |k: &str| p.whole.joints.iter().filter(|j| j.kind == k).count();
        // Two limbs and a root, at four points each.
        assert_eq!((kinds("branch"), kinds("twig"), kinds("leaf")), (12, 6, 12));
        assert_eq!(p.levels.iter().map(|l| l.joints.iter().filter(|j| j.kind == "card").count()).collect::<Vec<_>>(), [6; 4]);
        let r = p.check();
        println!("addresses: {:?}, travels {:.2} px, {:?} places, {:.2} s", r.worst.map(|w| w.value), r.travel, r.counts, r.seconds);
        assert_eq!(r.faults(&limits(), "oak"), Vec::<String>::new());

        let r = s.plant(false).check();
        println!("weights: {:?}", r.worst.map(|w| w.value));
        let faults = r.faults(&limits(), "oak");
        for m in [STRETCH, JOINTS, LEVELS] {
            assert!(faults.iter().any(|f| f.starts_with(NAMES[m])), "{} passed: {faults:?}", NAMES[m]);
        }
    }

    #[test]
    fn planted_wind_faults_are_caught() {
        let p = small().plant(true);
        assert_eq!(plant_faults(&p), (Vec::new(), Vec::new()));
        assert_eq!(plant_stiffness(&p), Vec::<String>::new());
    }

    #[test]
    fn only_listed_species_may_stand_still() {
        let mut p = small().plant(true);
        (0..p.table.rows.len()).for_each(|r| p.block[3 + 4 * r].w = 0.0);
        let r = p.check();
        assert_eq!(r.faults(&limits(), "stone"), Vec::<String>::new());
        assert!(matches!(&r.faults(&limits(), "oak")[..], [f] if f.starts_with("stands still")));
        // Nothing measured is not a pass, and neither is a number that is none.
        let empty = Report { counts: [0; 5], ..r.clone() };
        assert_eq!(empty.faults(&limits(), "stone").len(), 4);
        let mut broken = r;
        broken.worst[ROOTS].add(f32::NAN, Vec3::ZERO);
        broken.worst[ROOTS].add(0.0, Vec3::ZERO);
        assert_eq!(broken.faults(&limits(), "stone").len(), 1);
    }

    #[test]
    fn the_frames_around_the_worst_are_looked_at() {
        let peak = |w: When| {
            let value = match w {
                When::At(2, 1, f) => 1.0 - (f as f32 - 137.0).abs() / 50.0,
                _ => 0.0,
            };
            [Worst { value, ..Default::default() }; 5]
        };
        let worst = scan(peak);
        assert!(worst.iter().all(|w| w.value == 1.0 && w.when == Some(When::At(2, 1, 137))));
    }

    fn real(id: &str) -> Plant {
        let r = sylva_species::load_builtin(id).unwrap();
        Plant::of(&crate::generate(&r, MeshOptions::hero_with_tex(128)))
    }

    const REAL: [&str; 4] = ["english_oak", "norway_spruce", "sword_fern", "meadow_grass"];

    #[test]
    #[ignore = "known flaw: the oak, see quality/KNOWN_FLAWS.md"]
    fn wind_faults_planted_in_real_plants_are_caught() {
        for id in REAL {
            let p = real(id);
            assert!(p.whole.by.iter().all(|c| matches!(c, Carrier::By(_))), "{id} has no addresses yet");
            assert_eq!(p.check().faults(&limits(), id), Vec::<String>::new(), "{id}");
            let (wrong, absent) = plant_faults(&p);
            println!("{id}: could not plant {absent:?}");
            assert_eq!((wrong, plant_stiffness(&p)), (Vec::new(), Vec::new()), "{id}");
            // Stems without a trunk have no collars, and at the impostor's size they rest.
            let bare = p.table.rows.iter().all(|r| r.parent == STEM);
            assert!(
                absent.iter().all(|f| bare && (f.contains("collar") || f.contains("twig") || f.contains("impostor"))),
                "{id}: {absent:?}"
            );
        }
    }
}
