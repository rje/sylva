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

pub fn at_origin(tol: f32) -> impl Fn(&Tri) -> bool {
    move |t| crate::bvh::closest_on_triangle(Vec3::ZERO, t).length() <= tol
}

/// Twigs whose base is neither on nor inside the bark.
pub fn detached_organs(asset: &GeneratedAsset, tol: f32) -> Vec<(Vec3, f32)> {
    let bark: Vec<Tri> = tris(&asset.skeleton_mesh).collect();
    let bvh = Bvh::new(&bark);
    let mut out: Vec<(Vec3, f32)> = asset
        .graph
        .organs
        .position
        .par_iter()
        .filter_map(|&p| {
            let (_, _, d) = bvh.nearest(&bark, p)?;
            (d > tol && !bvh.inside(&bark, p, |_| true)).then_some((p, d))
        })
        .collect();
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
    note("bark".into(), &floating(&asset.skeleton_mesh, tol, on_ground(tol)));
    let twigs: Vec<_> = asset.prototypes.par_iter().map(|p| floating(&whole_prototype(p), tol, at_origin(tol))).collect();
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
