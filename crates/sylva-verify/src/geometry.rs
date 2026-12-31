//! Gate 4: defects in the meshes themselves, measured without rendering anything.

use crate::bvh::{Bvh, Tri, touch};
use glam::{Mat4, Vec3};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use sylva_core::{GeneratedAsset, MeshData};

/// Vertices closer than this are one vertex. Meshes repeat vertices along texture seams.
const WELD: f32 = 1e-5;
/// Plants up to this size are checked fully assembled. Larger ones are checked twig by twig, plus the
/// place where each twig meets the branch.
const ASSEMBLE_LIMIT: usize = 400_000;

#[derive(Clone, Debug, Default, Serialize)]
pub struct GeometryReport {
    pub triangles: usize,
    /// Triangles facing away from their own vertex normals, plus bark edges whose two sides face opposite ways.
    pub inverted: usize,
    /// Triangles with no area, or so thin that their normal is meaningless.
    pub degenerate: usize,
    /// Bark edges shared by more than two triangles.
    pub non_manifold: usize,
    /// Bark edges with a triangle on one side only: a hole or a loose rim.
    pub open_edges: usize,
    /// Groups of connected triangles that reach neither the ground nor the rest of the plant.
    pub floating: usize,
    /// Branches whose foot shows on the far side of the branch it grows from.
    pub exposed_feet: usize,
    /// Places where wood bends tighter than it is thick, so that the bark on the inside runs into itself.
    pub kinks: usize,
    /// Where the floating parts are, worst first.
    pub notes: Vec<String>,
}

#[derive(Clone, Copy, Debug)]
pub struct GeometryLimits {
    /// Largest gap, in metres, that still counts as touching.
    pub contact_gap_m: f32,
    /// Smallest height of a triangle relative to its longest edge.
    pub min_triangle_aspect: f32,
}

pub fn inverted(m: &MeshData) -> usize {
    inverted_at(m).count()
}

/// The middle of every triangle whose winding disagrees with its normals.
fn inverted_at(m: &MeshData) -> impl Iterator<Item = Vec3> + '_ {
    tris(m)
        .zip(m.indices.as_chunks::<3>().0)
        .filter(|(t, ix)| {
            // Not normalised: around an end cap the normals point outward in the cap's own plane and cancel,
            // which leaves nothing to compare with.
            let n: Vec3 = ix.iter().map(|&i| m.normals[i as usize]).sum::<Vec3>() / 3.0;
            (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero().dot(n) < -0.2
        })
        .map(|(t, _)| (t[0] + t[1] + t[2]) / 3.0)
}

pub fn degenerate(m: &MeshData, min_aspect: f32) -> usize {
    tris(m)
        .filter(|t| {
            let long = (t[1] - t[0]).length().max((t[2] - t[1]).length()).max((t[0] - t[2]).length());
            let height = (t[1] - t[0]).cross(t[2] - t[0]).length() / long.max(1e-12);
            long < 1e-7 || height < long * min_aspect
        })
        .count()
}

fn tris(m: &MeshData) -> impl Iterator<Item = Tri> + '_ {
    m.indices.as_chunks::<3>().0.iter().map(|t| [0, 1, 2].map(|k| m.positions[t[k] as usize]))
}

/// Gives every vertex the index of the first vertex at the same place.
pub fn weld(points: &[Vec3]) -> Vec<u32> {
    let cell = WELD * 4.0;
    let key = |p: Vec3| (p / cell).floor().as_i64vec3();
    let mut grid: HashMap<glam::I64Vec3, Vec<u32>> = HashMap::with_capacity(points.len());
    let mut out = Vec::with_capacity(points.len());
    for (i, &p) in points.iter().enumerate() {
        let (lo, hi) = (key(p - WELD), key(p + WELD));
        let mut found = None;
        'search: for x in lo.x..=hi.x {
            for y in lo.y..=hi.y {
                for z in lo.z..=hi.z {
                    let here = grid.get(&glam::I64Vec3::new(x, y, z)).into_iter().flatten();
                    if let Some(&j) = here.into_iter().find(|&&j| points[j as usize].distance(p) <= WELD) {
                        found = Some(j);
                        break 'search;
                    }
                }
            }
        }
        out.push(found.unwrap_or_else(|| {
            grid.entry(key(p)).or_default().push(i as u32);
            i as u32
        }));
    }
    out
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EdgeDefects {
    /// Three or more triangles.
    pub crowded: usize,
    /// One triangle only.
    pub open: usize,
    /// Two triangles that disagree about which side is the outside.
    pub reversed: usize,
}

pub fn edge_defects(m: &MeshData) -> EdgeDefects {
    let id = weld(&m.positions);
    // Uses of each edge, and how many of them run from the lower to the higher vertex.
    let mut edges: HashMap<(u32, u32), (u32, u32)> = HashMap::with_capacity(m.indices.len());
    for t in m.indices.as_chunks::<3>().0 {
        let v = [0, 1, 2].map(|k| id[t[k] as usize]);
        if v[0] == v[1] || v[1] == v[2] || v[2] == v[0] {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (v[k], v[(k + 1) % 3]);
            let e = edges.entry((a.min(b), a.max(b))).or_default();
            e.0 += 1;
            e.1 += u32::from(a < b);
        }
    }
    let count = |f: fn(&(u32, u32)) -> bool| edges.values().filter(|e| f(e)).count();
    EdgeDefects { crowded: count(|e| e.0 > 2), open: count(|e| e.0 == 1), reversed: count(|e| e.0 == 2 && e.1 != 1) }
}

fn find(parent: &mut [u32], mut i: u32) -> u32 {
    while parent[i as usize] != i {
        parent[i as usize] = parent[parent[i as usize] as usize];
        i = parent[i as usize];
    }
    i
}

/// The connected piece each triangle belongs to, named by one of its vertices.
fn pieces(m: &MeshData) -> Vec<u32> {
    let id = weld(&m.positions);
    let mut parent: Vec<u32> = (0..m.positions.len() as u32).collect();
    let tris = m.indices.as_chunks::<3>().0;
    for t in tris {
        let a = find(&mut parent, id[t[0] as usize]);
        for k in 1..3 {
            let b = find(&mut parent, id[t[k] as usize]);
            parent[b as usize] = a;
        }
    }
    tris.iter().map(|t| find(&mut parent, id[t[0] as usize])).collect()
}

/// Branches whose foot shows behind the branch it grows from, with how far it sticks out. A foot reaches into its parent to
/// hold on; whatever of it lies past the parent's middle must be hidden in there.
pub fn exposed_feet(asset: &GeneratedAsset, tol: f32) -> Vec<(Vec3, f32)> {
    let (b, bark) = (&asset.graph.branches, &asset.skeleton_mesh);
    let all: Vec<Tri> = tris(bark).collect();
    let (piece, bvh) = (pieces(bark), Bvh::new(&all));
    let mut out: Vec<(Vec3, f32)> = (0..b.len())
        .into_par_iter()
        .filter_map(|i| {
            let id = sylva_core::BranchId(i as u32);
            let (parent, t) = (b.parent[i]?, b.parent_t[i]);
            // A branch that carries on from the end of another has nothing behind it to hide in.
            if b.severed.get(i).copied().unwrap_or(false) || t > 0.97 || b.role[i] == sylva_core::BranchRole::Root {
                return None;
            }
            let (foot, axis, thick) = b.sample(parent, t);
            // It leaves on the side where it first comes clear of its parent; further on it may swing round.
            let flat = |p: Vec3| p - foot - axis * (p - foot).dot(axis);
            let ahead = (1..=40).map(|k| b.sample(id, k as f32 / 40.0).0).find(|&p| flat(p).length() > thick)? - foot;
            let ahead = (ahead - axis * ahead.dot(axis)).try_normalize()?;
            // Which piece of bark is this branch? Neighbours may touch it, so several places along it have a say.
            let pieces_at = |p: &[Vec3]| p.iter().filter_map(|&p| bvh.nearest(&all, p)).map(|n| piece[n.0]).collect::<Vec<u32>>();
            let votes = |near: &[u32], g: u32| near.iter().filter(|&&n| n == g).count();
            let near = pieces_at(&[0.3, 0.45, 0.6, 0.75, 0.9].map(|t| b.sample(id, t).0));
            let own = near.iter().copied().max_by_key(|&g| votes(&near, g))?;
            if votes(&near, own) < 3 {
                return None;
            }
            // One that is of a piece with its parent, or lies along it, has no foot that could be told from the parent's bark. What
            // the parent's bark is shows to either side of the joint, further off than a foot reaches.
            let step = (thick + b.radii(id)[0] * 2.0) / b.points(parent).windows(2).map(|w| w[0].distance(w[1])).sum::<f32>().max(1e-3);
            let bark = pieces_at(&[-3.0, -2.5, -2.0, 2.0, 2.5, 3.0].map(|k| b.sample(parent, (t + k * step).clamp(0.0, 1.0))).map(|(p, _, r)| p - ahead * r));
            if votes(&bark, own) > 2 {
                return None;
            }
            let reach = Vec3::splat(thick * 2.5);
            // Further out a crooked branch may well grow back across its parent; only its first stretch is its foot.
            let (pts, first) = (b.points(id), b.radii(id)[0]);
            let is_foot = |p: Vec3| {
                let (mut near, mut at, mut along) = (f32::MAX, 0.0, 0.0);
                for w in pts.windows(2) {
                    let (d, len) = (w[1] - w[0], w[0].distance(w[1]).max(1e-6));
                    let u = ((p - w[0]).dot(d) / (len * len)).clamp(0.0, 1.0);
                    let gap = p.distance_squared(w[0] + d * u);
                    if gap < near {
                        (near, at) = (gap, along + len * u);
                    }
                    along += len;
                }
                at < thick + first
            };
            let mut worst: Option<(Vec3, f32)> = None;
            bvh.any(foot - reach, foot + reach, |k| {
                if piece[k] == own {
                    for p in all[k].into_iter().filter(|p| (*p - foot).dot(ahead) < 0.0 && (*p - foot).length() < reach.x && is_foot(*p)) {
                        let gap = bvh.nearest_of(&all, p, |j| piece[j] != own).map_or(f32::MAX, |n| n.2);
                        if gap > tol.max(worst.map_or(0.0, |w| w.1)) && !bvh.inside(&all, p, |j| piece[j] != own) {
                            worst = Some((p, gap));
                        }
                    }
                }
                false
            });
            worst
        })
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

/// Places where a limb turns so sharply that its bark folds: its curve is tighter than its own radius. Returns each place
/// and the radius of the curve there as a share of the limb's, tightest first.
pub fn kinks(asset: &GeneratedAsset) -> Vec<(Vec3, f32)> {
    const PER_SEGMENT: usize = 12;
    let b = &asset.graph.branches;
    let mut out = Vec::new();
    for i in (0..b.len()).filter(|&i| !b.severed.get(i).copied().unwrap_or(false)) {
        let id = sylva_core::BranchId(i as u32);
        let n = (b.points(id).len().max(2) - 1) * PER_SEGMENT;
        let along: Vec<(Vec3, Vec3, f32)> = (0..=n).map(|k| b.sample(id, k as f32 / n as f32)).collect();
        // The first stretch lies inside the branch it grows from.
        let hidden = b.parent[i].map_or(0.0, |p| b.sample(p, b.parent_t[i]).2);
        let mut walked = vec![0.0f32];
        along.windows(2).for_each(|w| walked.push(walked[walked.len() - 1] + w[0].0.distance(w[1].0)));
        let mut worst: Option<(Vec3, f32)> = None;
        let mut to = 0;
        for from in 0..=n {
            let (_, d, r) = along[from];
            // Direction is compared over a stretch as long as the limb is thick across.
            while to < n && walked[to] - walked[from] < 2.0 * r {
                to += 1;
            }
            let run = walked[to] - walked[from];
            if walked[from] < hidden || run < 2.0 * r {
                continue;
            }
            let turn: f32 = (from..to).map(|k| along[k].1.angle_between(along[k + 1].1)).sum::<f32>().min(d.angle_between(along[to].1) * 1.05);
            let tight = run / turn.max(1e-6) / r;
            if tight < worst.map_or(1.0, |w| w.1) {
                worst = Some((along[(from + to) / 2].0, tight));
            }
        }
        out.extend(worst);
    }
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    out
}

/// Groups of triangles that touch neither each other's group nor anything for which `anchored` holds.
/// Returns the size and centre of each, largest first.
pub fn floating(m: &MeshData, tol: f32, anchored: impl Fn(&Tri) -> bool) -> Vec<(usize, Vec3)> {
    if m.is_empty() {
        return Vec::new();
    }
    let all: Vec<Tri> = tris(m).collect();
    let id = weld(&m.positions);
    let mut parent: Vec<u32> = (0..m.positions.len() as u32).collect();
    for t in m.indices.as_chunks::<3>().0 {
        let a = find(&mut parent, id[t[0] as usize]);
        for k in 1..3 {
            let b = find(&mut parent, id[t[k] as usize]);
            parent[b as usize] = a;
        }
    }
    let first: Vec<u32> = m.indices.as_chunks::<3>().0.iter().map(|t| id[t[0] as usize]).collect();
    let mut safe: HashMap<u32, bool> = HashMap::new();
    for (t, &v) in all.iter().zip(&first) {
        let g = find(&mut parent, v);
        *safe.entry(g).or_default() |= anchored(t);
    }
    let bvh = Bvh::new(&all);
    // Join each loose group to one it touches, until nothing more joins.
    loop {
        let root: Vec<u32> = first.iter().map(|&v| find(&mut parent, v)).collect();
        let mut groups: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (i, r) in root.iter().enumerate() {
            if !safe[r] {
                groups.entry(*r).or_default().push(i);
            }
        }
        let loose: Vec<(u32, Vec<usize>)> = groups.into_iter().collect();
        let joins: Vec<(u32, u32)> = loose
            .par_iter()
            .filter_map(|(g, members)| {
                let mut hit = None;
                members.iter().any(|&i| {
                    let t = &all[i];
                    let (lo, hi) = (t[0].min(t[1]).min(t[2]) - tol, t[0].max(t[1]).max(t[2]) + tol);
                    bvh.any(lo, hi, |j| {
                        let found = root[j] != *g && touch(t, &all[j], tol);
                        if found {
                            hit = Some((*g, root[j]));
                        }
                        found
                    })
                });
                // Buried in something else: hidden, so not floating.
                if hit.is_none() {
                    let outside = |j: usize| root[j] != *g;
                    let p = all[members[0]][0];
                    if bvh.inside(&all, p, outside) {
                        let (near, _, _) = bvh.nearest_of(&all, p, outside)?;
                        hit = Some((*g, root[near]));
                    }
                }
                hit
            })
            .collect();
        if joins.is_empty() {
            let mut out: Vec<(usize, Vec3)> = loose
                .iter()
                .map(|(_, ix)| {
                    let mid: Vec3 = ix.iter().map(|&i| (all[i][0] + all[i][1] + all[i][2]) / 3.0).sum();
                    (ix.len(), mid / ix.len() as f32)
                })
                .collect();
            out.sort_by_key(|o| std::cmp::Reverse(o.0));
            return out;
        }
        for (a, b) in joins {
            let (a, b) = (find(&mut parent, a), find(&mut parent, b));
            if a != b {
                parent[a as usize] = b;
                *safe.get_mut(&b).unwrap() |= safe[&a];
            }
        }
    }
}

pub fn placed(m: &MeshData, at: Mat4) -> MeshData {
    let mut out = m.clone();
    for p in &mut out.positions {
        *p = at.transform_point3(*p);
    }
    out
}

pub fn whole_prototype(p: &sylva_core::PrototypeMesh) -> MeshData {
    let mut m = p.wood.clone();
    m.append(&p.foliage);
    m.append(&p.accent);
    m
}

pub fn on_ground(tol: f32) -> impl Fn(&Tri) -> bool {
    move |t| t.iter().any(|p| p.y <= tol)
}

/// Whether a triangle is at the foot of its part. A part that is sunk into what carries it has its foot inside, so there the nearest counts.
pub fn at_origin(m: &MeshData, tol: f32) -> impl Fn(&Tri) -> bool + use<> {
    let all: Vec<Tri> = tris(m).collect();
    let bvh = Bvh::new(&all);
    let sunk = !all.is_empty() && bvh.inside(&all, Vec3::ZERO, |_| true);
    let near = bvh.nearest(&all, Vec3::ZERO).filter(|_| sunk).map_or(tol, |n| tol.max(n.2 * 1.001));
    move |t| crate::bvh::closest_on_triangle(Vec3::ZERO, t).length() <= near
}

/// The parts that stand by themselves, each a model of its own: the stems of a vine, a side shoot. They join on to each other, so what
/// holds them is looked for in the plant and not at their own foot. Beyond so many triangles they are left with the shared ones.
pub(crate) fn own_parts(asset: &GeneratedAsset) -> Vec<bool> {
    let mut uses = vec![0usize; asset.prototypes.len()];
    let kinds = || asset.graph.organs.proto_id.iter().map(|k| k.0 as usize);
    kinds().filter(|k| *k < uses.len()).collect::<Vec<_>>().into_iter().for_each(|k| uses[k] += 1);
    let size: usize = asset.prototypes.iter().zip(&uses).filter(|(_, n)| **n == 1).map(|(p, _)| whole_prototype(p).triangle_count()).sum();
    kinds().map(|k| size <= ASSEMBLE_LIMIT && uses.get(k) == Some(&1)).collect()
}

/// The bark with those parts in place.
fn bearer(asset: &GeneratedAsset, own: &[bool]) -> MeshData {
    let organs = &asset.graph.organs;
    let mut all = asset.skeleton_mesh.clone();
    for i in (0..organs.len()).filter(|i| own[*i]) {
        all.append(&placed(&whole_prototype(&asset.prototypes[organs.proto_id[i].0 as usize]), organs.matrix(i)));
    }
    all
}

/// Twigs whose base is neither on nor inside the bark, nor on the ground: a shoot of a reed or a nettle stands by itself. In a plant
/// without branches a pod may also hang on a stalk that is a part itself, as long as that stalk is held. A twig that a branch carries has
/// to be on it: in a dense crown one that came off would nearly always touch another.
pub fn detached_organs(asset: &GeneratedAsset, tol: f32) -> Vec<(Vec3, f32)> {
    let own = own_parts(asset);
    let bark: Vec<Tri> = tris(&bearer(asset, &own)).collect();
    let bvh = Bvh::new(&bark);
    let organs = &asset.graph.organs;
    let mut loose: Vec<(usize, Vec3, f32)> = organs
        .position
        .par_iter()
        .enumerate()
        .filter(|(i, p)| p.y > tol && !own[*i])
        .filter_map(|(i, &p)| {
            let (_, _, d) = bvh.nearest(&bark, p)?;
            (d > tol && !bvh.inside(&bark, p, |_| true)).then_some((i, p, d))
        })
        .collect();
    if !loose.is_empty() {
        let models: Vec<(Vec<Tri>, f32)> = asset
            .prototypes
            .iter()
            .map(|p| {
                let m = whole_prototype(p);
                (tris(&m).collect(), m.positions.iter().map(|p| p.length()).fold(0.0, f32::max))
            })
            .collect();
        let trees: Vec<Option<Bvh>> = models.par_iter().map(|(t, _)| (!t.is_empty()).then(|| Bvh::new(t))).collect();
        // A plant built from parts has one branch that stands in for its axis, and lists every part at the foot of it.
        let stand_in = asset.graph.branches.len() == 1 && organs.host_t.iter().all(|t| *t == 0.0);
        let grown = asset.graph.limbs.is_none() && !stand_in;
        let on_branch = |i: usize| grown && organs.host_branch.get(i).is_some_and(|b| (b.0 as usize) < asset.graph.branches.len());
        // Parts by the place they stand at. The few that reach further than a cell is wide are tried everywhere.
        let reach = |j: usize| models.get(organs.proto_id[j].0 as usize).map_or(0.0, |m| m.1 * organs.scale[j].abs().max_element()) + tol;
        let mut far: Vec<f32> = (0..organs.len()).map(reach).collect();
        far.sort_by(f32::total_cmp);
        let cell = far[far.len() * 9 / 10].max(1e-3);
        let key = |p: Vec3| (p / cell).floor().as_ivec3();
        let (mut near, mut wide) = (HashMap::<glam::IVec3, Vec<usize>>::new(), Vec::new());
        for j in 0..organs.len() {
            if reach(j) > cell { wide.push(j) } else { near.entry(key(organs.position[j])).or_default().push(j) }
        }
        let around = |p: Vec3| {
            let k = key(p);
            let cells = (0..27).map(move |n| k + glam::IVec3::new(n % 3 - 1, n / 3 % 3 - 1, n / 9 - 1));
            cells.filter_map(|c| near.get(&c)).flatten().chain(&wide).copied()
        };
        // Pods may hang on the twig that a branch carries. They are a kind of part of which most are off the bark; a twig that came off is not.
        let name = |i: usize| asset.prototypes.get(organs.proto_id[i].0 as usize).map_or("", |p| p.name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_'));
        let mut kinds: HashMap<&str, [usize; 2]> = HashMap::new();
        (0..organs.len()).for_each(|i| kinds.entry(name(i)).or_default()[0] += 1);
        loose.iter().for_each(|l| kinds.entry(name(l.0)).or_default()[1] += 1);
        let hangs = |i: usize, j: usize| name(i) != name(j) && kinds.get(name(i)).is_some_and(|k| 2 * k[1] > k[0]);
        let mut held = vec![true; organs.len()];
        // What lies on the ground touches it somewhere, seldom with its foot.
        let lies = |i: usize| models.get(organs.proto_id[i].0 as usize).is_some_and(|m| m.0.iter().flatten().any(|v| organs.matrix(i).transform_point3(*v).y <= tol));
        loose.retain(|l| on_branch(l.0) || !lies(l.0));
        loose.iter().for_each(|l| held[l.0] = false);
        loop {
            let found: Vec<bool> = loose
                .par_iter()
                .map(|&(i, p, _)| {
                    around(p).filter(|&j| j != i && held[j] && (!on_branch(i) || hangs(i, j))).any(|j| {
                        let Some(((t, reach), Some(tree))) = models.get(organs.proto_id[j].0 as usize).zip(trees.get(organs.proto_id[j].0 as usize)).map(|(m, t)| (m, t.as_ref())) else { return false };
                        let size = organs.scale[j].abs().max_element();
                        if size <= 0.0 || p.distance(organs.position[j]) > reach * size + tol {
                            return false;
                        }
                        let q = organs.matrix(j).inverse().transform_point3(p);
                        tree.nearest(t, q).is_some_and(|(_, _, d)| d * size <= tol) || tree.inside(t, q, |_| true)
                    })
                })
                .collect();
            if !found.contains(&true) {
                break;
            }
            loose.iter().zip(&found).filter(|f| *f.1).for_each(|(l, _)| held[l.0] = true);
            let mut keep = found.iter().map(|f| !f);
            loose.retain(|_| keep.next().unwrap());
        }
    }
    let mut out: Vec<(Vec3, f32)> = loose.into_iter().map(|(_, p, d)| (p, d)).collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

pub fn check(asset: &GeneratedAsset, lim: GeometryLimits) -> GeometryReport {
    let mut r = GeometryReport { triangles: asset.unique_triangles(), ..Default::default() };
    let parts = asset.prototypes.iter().flat_map(|p| [&p.wood, &p.foliage, &p.accent]);
    for m in std::iter::once(&asset.skeleton_mesh).chain(parts).filter(|m| !m.is_empty()) {
        let n = inverted(m);
        if let Some(at) = inverted_at(m).next() {
            r.notes.push(format!("{n} inverted in a part of {} triangles, first near ({:.4}, {:.4}, {:.4})", m.indices.len() / 3, at.x, at.y, at.z));
        }
        r.inverted += n;
        r.degenerate += degenerate(m, lim.min_triangle_aspect);
    }
    let bark = asset.skeleton_mesh.split_by_material(0);
    let edges = edge_defects(&bark);
    (r.non_manifold, r.open_edges) = (edges.crowded, edges.open);
    r.inverted += edges.reversed;

    let tol = lim.contact_gap_m;
    let feet = exposed_feet(asset, tol);
    r.exposed_feet = feet.len();
    if let Some((p, d)) = feet.first() {
        r.notes.push(format!("{} branch feet show, worst by {:.1} mm near ({:.2}, {:.2}, {:.2})", feet.len(), d * 1000.0, p.x, p.y, p.z));
    }
    let bends = kinks(asset);
    r.kinks = bends.len();
    if let Some((p, k)) = bends.first() {
        r.notes.push(format!("{} limbs bend tighter than they are thick, tightest {k:.2} of their radius near ({:.2}, {:.2}, {:.2})", bends.len(), p.x, p.y, p.z));
    }
    let organs = &asset.graph.organs;
    let mut note = |what: String, parts: &[(usize, Vec3)]| {
        r.floating += parts.len();
        if let Some((n, at)) = parts.first() {
            r.notes.push(format!(
                "{what}: {} loose, largest {n} triangles near ({:.3}, {:.3}, {:.3})",
                parts.len(), at.x, at.y, at.z
            ));
        }
    };
    if asset.effective_triangles() <= ASSEMBLE_LIMIT {
        let mut all = asset.skeleton_mesh.clone();
        for i in 0..organs.len() {
            if let Some(p) = asset.prototypes.get(organs.proto_id[i].0 as usize) {
                all.append(&placed(&whole_prototype(p), organs.matrix(i)));
            }
        }
        note("whole plant".into(), &floating(&all, tol, on_ground(tol)));
        return r;
    }
    let own = own_parts(asset);
    note("bark".into(), &floating(&bearer(asset, &own), tol, on_ground(tol)));
    // Those have been looked at in place.
    let alone: std::collections::HashSet<usize> = (0..organs.len()).filter(|i| own[*i]).map(|i| organs.proto_id[i].0 as usize).collect();
    let twigs: Vec<_> = asset
        .prototypes
        .par_iter()
        .enumerate()
        .map(|(k, p)| if alone.contains(&k) { Vec::new() } else { let m = whole_prototype(p); floating(&m, tol, at_origin(&m, tol)) })
        .collect();
    for (p, f) in asset.prototypes.iter().zip(&twigs) {
        note(p.name.clone(), f);
    }
    let off = detached_organs(asset, tol);
    if let Some((p, d)) = off.first() {
        r.floating += off.len();
        r.notes.push(format!(
            "{} of {} twigs off the bark, worst by {:.1} mm near ({:.2}, {:.2}, {:.2})",
            off.len(), organs.len(), d * 1000.0, p.x, p.y, p.z
        ));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A side vine grows on a vine that is no bark, and flowers hang on stalks that are parts themselves.
    #[test]
    fn a_part_may_rest_on_a_part_that_is_held() {
        let recipe = sylva_core::SpeciesRecipe::from_toml(include_str!("../../../recipes/cucumber_vine.toml")).unwrap();
        let lim = crate::Limits::load(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../quality/gates.toml"))).unwrap().geometry;
        let mut a = crate::generate(&recipe, sylva_mesh::MeshOptions::hero_with_tex(128).without_lods());
        assert_eq!(check(&a, lim.measures(a.graph.height())).floating, 0, "{:?}", check(&a, lim.measures(a.graph.height())).notes);
        let high = a.graph.height();
        let organs = &mut a.graph.organs;
        let side = (0..organs.len()).find(|i| a.prototypes[organs.proto_id[*i].0 as usize].name.starts_with("SideVine")).unwrap();
        organs.position[side].y += 0.25;
        let moved = check(&a, lim.measures(high));
        assert!(moved.floating > 0, "a side vine in mid-air was not noticed");
    }
}
