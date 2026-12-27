//! Pure-Rust local SDF **Surface Nets** union builder for hero tree bole,
//! root buttress flares, and primary branch-collar junctions.
//!
//! Replaces overlapping cylinder intersections in the hero closeup zone with a
//! single smooth, watertight, manifold, Taubin-smoothed organic surface.

use crate::noise::{bark_cyl_displacement, corky_base, corky_color, flaking, plate_color, plate_depth, thick_plates};
use crate::wrap::BranchWrap;
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use std::collections::HashMap;
use std::f32::consts::PI;
use sylva_core::wind::WindTable;
use sylva_core::{BarkStyle, BranchId, BranchRole, MeshData, PlantGraph, SpeciesRecipe};

pub struct SdfUnionResult {
    pub mesh: MeshData,
    pub trunk_cut_y: f32,
    /// Optional secondary fork SDF y-range `(fy0, fy1)` excised from Trunk 0 (e.g. `silver_birch` low bough fork).
    pub fork_y_range: Option<(f32, f32)>,
    /// Maps branch index `i` -> arc length along branch `i` where SDF stub ends.
    pub unioned_bough_stubs: HashMap<usize, f32>,
    /// How far the bark's ridges stand out at the foot of the trunk. Thinner stems have them in proportion.
    pub relief: f32,
}

#[derive(Clone, Copy)]
struct Cap {
    /// The trunk, limb or root this is a piece of.
    branch: u32,
    a: Vec3,
    b: Vec3,
    ra: f32,
    rb: f32,
    k_blend: f32,
    is_trunk: bool,
    is_root: bool,
    /// The root this is a piece of, if it is an upright wall that reaches down from here into the soil.
    wall: Option<u32>,
    bone0: u16,
    bone1: u16,
    /// Smooth fade on exit end so stub meets continuing RMF tube cleanly.
    fade_b: bool,
    /// Bounding box padded by max(ra, rb) + k_blend for fast rejection.
    bmin: Vec3,
    bmax: Vec3,
}

/// How far along a limb it is still stout enough for a grid of cells this large. Beyond, it would vanish between them.
fn stout_for(pts: &[Vec3], radii: &[f32], cell: f32) -> f32 {
    let mut run = 0.0;
    for (p, r) in pts.windows(2).zip(radii.windows(2)) {
        let d = p[0].distance(p[1]);
        if r[1] < cell * 0.8 {
            return run + d * ((r[0] - cell * 0.8) / (r[0] - r[1]).max(1e-6)).clamp(0.0, 1.0);
        }
        run += d;
    }
    f32::INFINITY
}

#[inline]
fn smin_poly(d1: f32, d2: f32, k: f32) -> f32 {
    if k <= 1e-5 {
        return d1.min(d2);
    }
    let h = (0.5 + 0.5 * (d2 - d1) / k).clamp(0.0, 1.0);
    d2 * (1.0 - h) + d1 * h - k * h * (1.0 - h)
}

#[inline]
fn cap_dist(p: Vec3, c: &Cap) -> (f32, f32) {
    let ab = c.b - c.a;
    if c.wall.is_some() {
        return wall_dist(p, c);
    }
    let ab_len2 = ab.length_squared().max(1e-8);
    let t = ((p - c.a).dot(ab) / ab_len2).clamp(0.0, 1.0);
    let q = c.a + ab * t;
    let r = c.ra + (c.rb - c.ra) * t;
    let mut dp = p - q;
    if c.is_root {
        // Rounded soil-hugging root buttress profile grounded below y = -0.05 (kills flat shark-fin creases!)
        let y_squash = 1.0 / (0.92 - 0.14 * t);
        dp.y *= y_squash;
    }
    (dp.length() - r, t)
}

/// Distance to a wall between a sloping crest and the soil.
fn wall_dist(p: Vec3, c: &Cap) -> (f32, f32) {
    let (ab, ap) = (c.b - c.a, p - c.a);
    let run = ab.with_y(0.0);
    let long = run.length().max(1e-4);
    let out = run / long;
    // In the wall's own plane: how far out, and how high above the crest's start.
    let (x, y) = (ap.dot(out), ap.y);
    let t = (x / long).clamp(0.0, 1.0);
    let (off, t) = if y <= ab.y * t {
        ((x - t * long).abs(), t)
    } else {
        let t = ((x * long + y * ab.y) / ab.length_squared().max(1e-8)).clamp(0.0, 1.0);
        ((x - t * long).hypot(y - t * ab.y), t)
    };
    (off.hypot(ap.dot(Vec3::new(-out.z, 0.0, out.x))) - (c.ra + (c.rb - c.ra) * t), t)
}

/// Set in a vertex's owner when it lies on the flank of a wall: the root's number and the side follow.
const FLANK: u32 = 1 << 31;

/// Texture coordinates for whatever a vertex belongs to. The trunk's bark carries on over its walls, `u` running outwards along
/// either flank, for round the trunk it would hardly change there.
fn uv_for(graph: &PlantGraph, wraps: &[BranchWrap], owner: u32, p: Vec3) -> Vec2 {
    if owner & FLANK == 0 {
        return uv_of(&wraps[owner as usize], p);
    }
    let (root, right) = (BranchId((owner & !FLANK) >> 1), owner & 1 == 1);
    let line = graph.branches.points(root);
    let out = (line[line.len() - 1] - line[0]).with_y(0.0).normalize_or(Vec3::X);
    let here = uv_of(&wraps[0], p);
    let step = uv_of(&wraps[0], p + Vec3::new(-out.z, 0.0, out.x) * 0.01).x - here.x;
    // Round the trunk one comes to one flank going outwards, and to the other coming back.
    let rising = (step > 0.0) == (step.abs() < wraps[0].around * 0.5);
    let axis = graph.branches.points(BranchId(0));
    let tall = axis[axis.len() - 1].y - axis[0].y;
    let (middle, _, girth) = graph.branches.sample(BranchId(0), ((p.y - axis[0].y) / tall.max(1e-3)).clamp(0.0, 1.0));
    let past = ((p - middle).with_y(0.0).length() - girth).max(0.0) / wraps[0].tile;
    here + Vec2::X * if rising == right { -past } else { past }
}

/// Fills grid corners where two surfaces would pinch together inside one cell.
///
/// Each cell gets one vertex, so where inside and outside corners sit diagonally across a face, or across the
/// whole cell, two sheets would share that vertex and form edges with four triangles. Making one of the outside
/// corners solid joins the sheets into a small web, as bark does in a crotch.
fn fill_pinches(field: &mut [f32], [nx, ny, nz]: [usize; 3], cells: &[[u32; 3]], depth: f32) {
    let index = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let steps = [1, nx, nx * ny];
    // Each fill can only add solid corners, so this ends; cells next to a filled corner are looked at again.
    let mut todo: Vec<usize> = cells.iter().map(|c| index(c[0] as usize, c[1] as usize, c[2] as usize)).collect();
    while let Some(cell) = todo.pop() {
        let corner = |c: usize| cell + (c & 1) * steps[0] + (c >> 1 & 1) * steps[1] + (c >> 2) * steps[2];
        let solid = (0..8).filter(|&c| field[corner(c)] < 0.0).fold(0u8, |m, c| m | 1 << c);
        if solid == 0 || solid == 255 {
            continue;
        }
        let has = |c: usize| solid >> c & 1 == 1;
        let mut open = None;
        for axis in 0..3 {
            let (u, v) = (1 << ((axis + 1) % 3), 1 << ((axis + 2) % 3));
            for side in [0, 1 << axis] {
                let [a, b, c, d] = [side, side | u, side | u | v, side | v];
                if has(a) == has(c) && has(b) == has(d) && has(a) != has(b) {
                    open = open.or(Some(if has(a) { [b, d] } else { [a, c] }));
                }
            }
        }
        for c in 0..4 {
            let pair = 1u8 << c | 1 << (7 - c);
            if solid == pair {
                // Two solid corners across the cell: any neighbour of one starts a path to the other.
                open = open.or(Some([c ^ 1, c ^ 2]));
            } else if solid == !pair {
                open = open.or(Some([c, 7 - c]));
            }
        }
        let Some([a, b]) = open.map(|o| o.map(corner)) else { continue };
        let at = if field[a] <= field[b] { a } else { b };
        let (x, y, z) = (at % nx, at / nx % ny, at / (nx * ny));
        // The border stays empty, or the surface would be cut open there.
        if x == 0 || y == 0 || z == 0 || x + 1 == nx || y + 1 == ny || z + 1 == nz {
            continue;
        }
        field[at] = -depth;
        for dz in 0..2 {
            for dy in 0..2 {
                todo.extend((0..2).map(|dx| index(x - dx, y - dy, z - dz)));
            }
        }
    }
}

/// Whose bark a triangle wears.
fn most(o: [u32; 3]) -> u32 {
    if o[0] == o[1] || o[0] == o[2] {
        o[0]
    } else if o[1] == o[2] {
        o[1]
    } else {
        o[0].min(o[1]).min(o[2])
    }
}

/// Whose bark each triangle wears. One that would stick into another limb's bark as a tooth wears that one's.
fn worn(indices: &[u32], owner: &[u32]) -> Vec<u32> {
    let all = indices.as_chunks::<3>().0;
    let mut whose: Vec<u32> = all.iter().map(|t| most(t.map(|v| owner[v as usize]))).collect();
    let mut first: HashMap<(u32, u32), usize> = HashMap::new();
    let mut beside: Vec<[Option<usize>; 3]> = vec![[None; 3]; all.len()];
    // Only triangles that touch a second limb's bark can matter.
    let mixed: Vec<bool> = {
        let mut edge = vec![false; owner.len()];
        for (t, w) in all.iter().zip(&whose) {
            if t.iter().any(|&v| owner[v as usize] != *w) {
                t.iter().for_each(|&v| edge[v as usize] = true);
            }
        }
        all.iter().map(|t| t.iter().any(|&v| edge[v as usize])).collect()
    };
    let near: Vec<usize> = (0..all.len()).filter(|&i| mixed[i]).collect();
    for &i in &near {
        let t = all[i];
        for (k, (a, b)) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])].into_iter().enumerate() {
            if let Some(j) = first.remove(&(a.min(b), a.max(b))) {
                let l = (0..3).find(|&l| (all[j][l], all[j][(l + 1) % 3]) == (b, a) || (all[j][l], all[j][(l + 1) % 3]) == (a, b));
                (beside[i][k], beside[j][l.expect("a shared edge")]) = (Some(j), Some(i));
            } else {
                first.insert((a.min(b), a.max(b)), i);
            }
        }
    }
    for _ in 0..3 {
        for &i in &near {
            let o = beside[i].map(|j| j.map_or(whose[i], |j| whose[j]));
            let main = most(o);
            if o.iter().filter(|&&w| w == main).count() > 1 {
                whose[i] = main;
            }
        }
    }
    whose
}

/// Bark changes from one limb's to another's along edges of the mesh, which run in a zigzag. Slides their ends over the surface, by
/// `reach` at most, until the line runs straight. Says which vertices have moved.
fn straighten(points: &mut [Vec3], normals: &[Vec3], indices: &[u32], whose: &[u32], reach: f32) -> Vec<bool> {
    let mut sides: HashMap<(u32, u32), u32> = HashMap::new();
    let mut next: Vec<Vec<u32>> = vec![Vec::new(); points.len()];
    for (t, &whose) in indices.as_chunks::<3>().0.iter().zip(whose) {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let edge = (a.min(b), a.max(b));
            match sides.remove(&edge) {
                Some(other) if other != whose => {
                    next[a as usize].push(b);
                    next[b as usize].push(a);
                }
                Some(_) => {}
                None => {
                    sides.insert(edge, whose);
                }
            }
        }
    }
    let line: Vec<usize> = (0..points.len()).filter(|&v| next[v].len() == 2).collect();
    let start: Vec<Vec3> = line.iter().map(|&v| points[v]).collect();
    for _ in 0..16 {
        let eased: Vec<Vec3> = line
            .iter()
            .zip(&start)
            .map(|(&v, &from)| {
                let mean = (points[next[v][0] as usize] + points[next[v][1] as usize]) * 0.5;
                let step = points[v].lerp(mean, 0.5) - from;
                from + (step - normals[v] * step.dot(normals[v])).clamp_length_max(reach)
            })
            .collect();
        line.iter().zip(eased).for_each(|(&v, p)| points[v] = p);
    }
    let mut moved = vec![false; points.len()];
    line.iter().for_each(|&v| moved[v] = true);
    moved
}

/// Relaxes the few places where relief pushed vertices past each other in a tight crease. Updates the normals.
fn unfold(m: &mut MeshData, adj: &[Vec<u32>]) {
    m.recompute_normals();
    let all = m.indices.as_chunks::<3>().0;
    let mut around: Vec<Vec<u32>> = vec![Vec::new(); m.positions.len()];
    for (i, t) in all.iter().enumerate() {
        t.iter().for_each(|&v| around[v as usize].push(i as u32));
    }
    let face = |positions: &[Vec3], i: u32| {
        let p = all[i as usize].map(|v| positions[v as usize]);
        (p[1] - p[0]).cross(p[2] - p[0])
    };
    let mut check: Vec<u32> = (0..all.len() as u32).collect();
    for round in 0..64 {
        let mut folded: Vec<u32> = Vec::new();
        for &i in &check {
            let n = face(&m.positions, i);
            if n.dot(all[i as usize].iter().map(|&v| m.normals[v as usize]).sum()) < 0.0 {
                folded.extend(all[i as usize]);
            }
        }
        if folded.is_empty() {
            return;
        }
        let tidy = |v: &mut Vec<u32>| {
            v.sort_unstable();
            v.dedup();
        };
        if round >= 16 {
            // A stubborn fold needs its surroundings to give way too.
            folded = folded.iter().flat_map(|&v| adj[v as usize].iter().copied().chain([v])).collect();
        }
        tidy(&mut folded);
        let eased: Vec<Vec3> = folded
            .iter()
            .map(|&v| {
                let near = &adj[v as usize];
                let mean = near.iter().map(|&j| m.positions[j as usize]).sum::<Vec3>() / near.len() as f32;
                m.positions[v as usize].lerp(mean, 0.5)
            })
            .collect();
        for (&v, p) in folded.iter().zip(eased) {
            m.positions[v as usize] = p;
        }
        // Only normals next to a moved vertex changed, and only triangles that use those need another look.
        let mut touched: Vec<u32> = folded.iter().flat_map(|&v| adj[v as usize].iter().copied().chain([v])).collect();
        tidy(&mut touched);
        for &v in &touched {
            let sum: Vec3 = around[v as usize].iter().map(|&i| face(&m.positions, i)).sum();
            m.normals[v as usize] = sum.normalize_or(Vec3::Y);
        }
        check = touched.iter().flat_map(|&v| around[v as usize].iter().copied()).collect();
        tidy(&mut check);
    }
}

/// Everything that depends on where a bark vertex lies.
struct Shaded {
    position: Vec3,
    uv: Vec2,
    color: Vec3,
    wind: f32,
    bones: (u16, u16, f32),
    owner: u32,
}

/// Bark relief fades out within this distance of the line where two limbs' bark meets.
const SEAM: f32 = 0.05;

fn uv_of(wrap: &BranchWrap, p: Vec3) -> Vec2 {
    let at = wrap.project(p);
    Vec2::new(at.u, at.v)
}

/// Most grid points in one sleeve: 12 million floats are 48 MB.
const MAX_CELLS: f32 = 12.0e6;

#[allow(clippy::too_many_arguments)]
fn voxelize_caps(
    caps: &[Cap],
    graph: &PlantGraph,
    recipe: &SpeciesRecipe,
    trunk_r0: f32,
    total_h: f32,
    dx_hint: f32,
    y_fade_top: Option<f32>,
    y_fade_bot: Option<f32>,
    clamp_ground: bool,
    wraps: &[BranchWrap],
    wind: &WindTable,
) -> Option<MeshData> {
    if caps.is_empty() {
        return None;
    }
    let mut g_min = Vec3::splat(f32::INFINITY);
    let mut g_max = Vec3::splat(f32::NEG_INFINITY);
    for c in caps {
        g_min = g_min.min(c.bmin);
        g_max = g_max.max(c.bmax);
    }
    if clamp_ground {
        g_min.y = g_min.y.max(-0.18);
    }

    // The box may be large, but only rows near a branch cost anything; the limit guards memory.
    let size = (g_max - g_min).max(Vec3::splat(0.4));
    let dx = dx_hint.max((size.x * size.y * size.z / MAX_CELLS).cbrt());
    let pad = dx * 3.5;
    g_min -= Vec3::splat(pad);
    g_max += Vec3::splat(pad);
    let [nx, ny, nz] = ((g_max - g_min) / dx).to_array().map(|n| (n.ceil() as usize + 1).max(8));
    let stride_y = nx;
    let stride_z = nx * ny;

    let bg_dist = dx * 6.0;
    let mut field = vec![bg_dist; nx * ny * nz];
    field
        .par_chunks_mut(stride_z)
        .enumerate()
        .for_each(|(z, slab)| {
            let pz = g_min.z + z as f32 * dx;
            let on_z_bd = z == 0 || z + 1 == nz;
            if on_z_bd {
                return;
            }
            // Caps near this slab, then near each row, trunk first: blending depends on the order.
            let mut slab_caps: Vec<&Cap> = caps.iter().filter(|c| pz >= c.bmin.z && pz <= c.bmax.z).collect();
            slab_caps.sort_by_key(|c| !c.is_trunk);
            let mut row_caps: Vec<&Cap> = Vec::with_capacity(slab_caps.len());
            for y in 1..ny - 1 {
                let py = g_min.y + y as f32 * dx;
                if clamp_ground && py < -0.10 {
                    continue;
                }
                row_caps.clear();
                row_caps.extend(slab_caps.iter().copied().filter(|c| py >= c.bmin.y && py <= c.bmax.y));
                let (lo, hi) = row_caps.iter().fold((f32::MAX, f32::MIN), |r, c| (r.0.min(c.bmin.x), r.1.max(c.bmax.x)));
                if lo > hi {
                    continue;
                }
                let from = (((lo - g_min.x) / dx).floor().max(1.0)) as usize;
                let to = (((hi - g_min.x) / dx).ceil() as usize + 1).min(nx - 1);
                for x in from..to {
                    let px = g_min.x + x as f32 * dx;
                    let p = Vec3::new(px, py, pz);
                    let mut d_acc = bg_dist;
                    for c in &row_caps {
                        if px < c.bmin.x || px > c.bmax.x {
                            continue;
                        }
                        let (dc, tc) = cap_dist(p, c);
                        if c.is_trunk {
                            d_acc = d_acc.min(dc);
                            continue;
                        }
                        let k = if c.fade_b && tc > 0.50 {
                            c.k_blend * ((1.0 - tc) / 0.50).clamp(0.0, 1.0)
                        } else {
                            c.k_blend
                        };
                        d_acc = smin_poly(d_acc, dc, k);
                    }
                    slab[y * stride_y + x] = if d_acc.is_finite() { d_acc } else { bg_dist };
                }
            }
            // Roots are cut off below ground. Where only one layer is left above the cut, the two sides of the
            // surface would collapse onto each other, so the root ends there.
            if clamp_ground {
                let y = ((-0.10 - g_min.y) / dx).ceil().max(1.0) as usize;
                for x in 0..nx {
                    if slab[y * stride_y + x] < 0.0 && slab[(y + 1) * stride_y + x] >= 0.0 {
                        slab[y * stride_y + x] = bg_dist;
                    }
                }
            }
        });

    // Cells the surface passes through, in grid order.
    let crossed = |field: &[f32]| -> Vec<[u32; 3]> {
        (0..nz - 1)
            .into_par_iter()
            .flat_map_iter(|z| {
                let mut out = Vec::new();
                for y in 0..ny - 1 {
                    let row = |dy: usize, dz: usize| &field[(z + dz) * stride_z + (y + dy) * stride_y..][..nx];
                    let rows = [row(0, 0), row(1, 0), row(0, 1), row(1, 1)];
                    let solid = |x: usize| rows.iter().filter(|r| r[x] < 0.0).count();
                    let mut left = solid(0);
                    for x in 0..nx - 1 {
                        let right = solid(x + 1);
                        if left + right != 0 && left + right != 8 {
                            out.push([x as u32, y as u32, z as u32]);
                        }
                        left = right;
                    }
                }
                out
            })
            .collect()
    };
    let start = crossed(&field);
    fill_pinches(&mut field, [nx, ny, nz], &start, dx * 0.05);
    let cells = crossed(&field);

    let mut cell_to_v = vec![u32::MAX; (nx - 1) * (ny - 1) * (nz - 1)];
    let mut positions: Vec<Vec3> = Vec::new();
    let corners: [(usize, usize, usize); 8] = [
        (0, 0, 0), (1, 0, 0), (0, 1, 0), (1, 1, 0),
        (0, 0, 1), (1, 0, 1), (0, 1, 1), (1, 1, 1),
    ];
    let cube_edges: [(usize, usize); 12] = [
        (0, 1), (2, 3), (4, 5), (6, 7),
        (0, 2), (1, 3), (4, 6), (5, 7),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];
    let c_stride_z = (nx - 1) * (ny - 1);
    let c_stride_y = nx - 1;
    let at = |x: usize, y: usize, z: usize| field[z * stride_z + y * stride_y + x];

    for &[x, y, z] in &cells {
        let [x, y, z] = [x as usize, y as usize, z as usize];
        let mut dv = [0.0f32; 8];
        let mut neg = 0u32;
        for ci in 0..8 {
            let (ox, oy, oz) = corners[ci];
            let v = at(x + ox, y + oy, z + oz);
            dv[ci] = v;
            if v < 0.0 {
                neg += 1;
            }
        }
        if neg == 0 || neg == 8 {
            continue;
        }
        let mut sum = Vec3::ZERO;
        let mut cnt = 0.0f32;
        for &(e0, e1) in &cube_edges {
            let v0 = dv[e0];
            let v1 = dv[e1];
            if (v0 < 0.0) == (v1 < 0.0) {
                continue;
            }
            if !v0.is_finite() || !v1.is_finite() || (v0 - v1).abs() < 1e-8 {
                continue;
            }
            let t = (v0 / (v0 - v1)).clamp(0.0, 1.0);
            let p0 = Vec3::new(corners[e0].0 as f32, corners[e0].1 as f32, corners[e0].2 as f32);
            let p1 = Vec3::new(corners[e1].0 as f32, corners[e1].1 as f32, corners[e1].2 as f32);
            sum += p0.lerp(p1, t);
            cnt += 1.0;
        }
        let avg = if cnt > 0.0 { sum / cnt } else { Vec3::splat(0.5) };
        let wp = Vec3::new(
            g_min.x + (x as f32 + avg.x) * dx,
            g_min.y + (y as f32 + avg.y) * dx,
            g_min.z + (z as f32 + avg.z) * dx,
        );
        if !wp.is_finite() {
            continue;
        }
        let vid = positions.len() as u32;
        positions.push(wp);
        cell_to_v[z * c_stride_z + y * c_stride_y + x] = vid;
    }

    if positions.is_empty() {
        return None;
    }

    let mut indices: Vec<u32> = Vec::with_capacity(positions.len() * 6);
    let cell_v = |x: usize, y: usize, z: usize| cell_to_v[z * c_stride_z + y * c_stride_y + x];
    let emit_quad = |idx: &mut Vec<u32>, a: u32, b: u32, c: u32, d: u32, flip: bool| {
        if a == u32::MAX || b == u32::MAX || c == u32::MAX || d == u32::MAX {
            return;
        }
        if !flip {
            idx.extend_from_slice(&[a, b, c, a, c, d]);
        } else {
            idx.extend_from_slice(&[a, c, b, a, d, c]);
        }
    };

    // Each grid edge the surface crosses gives one quad, found from the cell whose lowest corner starts the edge.
    for &[x, y, z] in &cells {
        let [x, y, z] = [x as usize, y as usize, z as usize];
        let d0 = at(x, y, z);
        let crosses = |d1: f32| (d0 < 0.0) != (d1 < 0.0);
        if y > 0 && z > 0 && crosses(at(x + 1, y, z)) {
            emit_quad(&mut indices, cell_v(x, y - 1, z - 1), cell_v(x, y, z - 1), cell_v(x, y, z), cell_v(x, y - 1, z), d0 >= 0.0);
        }
        if x > 0 && z > 0 && crosses(at(x, y + 1, z)) {
            emit_quad(&mut indices, cell_v(x - 1, y, z - 1), cell_v(x - 1, y, z), cell_v(x, y, z), cell_v(x, y, z - 1), d0 >= 0.0);
        }
        if x > 0 && y > 0 && crosses(at(x, y, z + 1)) {
            emit_quad(&mut indices, cell_v(x - 1, y - 1, z), cell_v(x, y - 1, z), cell_v(x, y, z), cell_v(x - 1, y, z), d0 >= 0.0);
        }
    }

    // 3-pass gentle volume-preserving Taubin smoothing (preserves craggy organic root/collar definition!)
    let mut adj: Vec<Vec<u32>> = vec![Vec::new(); positions.len()];
    for tri in indices.as_chunks::<3>().0 {
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        adj[a as usize].push(b); adj[a as usize].push(c);
        adj[b as usize].push(a); adj[b as usize].push(c);
        adj[c as usize].push(a); adj[c as usize].push(b);
    }
    for _pass in 0..3 {
        for &factor in &[0.38f32, -0.39f32] {
            let prev = positions.clone();
            for vi in 0..positions.len() {
                let nbrs = &adj[vi];
                if nbrs.is_empty() { continue; }
                let mut sum = Vec3::ZERO;
                for &ni in nbrs {
                    sum += prev[ni as usize];
                }
                let avg = sum / nbrs.len() as f32;
                let np = prev[vi] + (avg - prev[vi]) * factor;
                if np.is_finite() {
                    positions[vi] = np;
                }
            }
        }
    }

    let vcount = positions.len();
    let mut m = MeshData {
        positions,
        normals: vec![Vec3::Y; vcount],
        uvs: Vec::with_capacity(vcount),
        colors: Vec::with_capacity(vcount),
        wind_weights: Vec::with_capacity(vcount),
        mat_ids: vec![0; vcount],
        bone_ids: Vec::with_capacity(vcount),
        bone_ids2: Vec::with_capacity(vcount),
        bone_weights2: Vec::with_capacity(vcount),
        sky: Vec::new(),
        wind: Vec::with_capacity(vcount),
        indices,
    };
    m.recompute_normals();

    let bark_base = Vec3::from_array(recipe.bark.base_color);
    let bark_crev = Vec3::from_array(recipe.bark.crevice_color);
    let bark_upper = Vec3::from_array(recipe.bark.upper_color);
    let upper_t = recipe.bark.upper_transition_t;
    let disp_amp = (recipe.bark.displacement_amp * 2.25).min(dx * 0.85);
    let seed = (graph.species_seed & 0xFFFF_FFFF) as u32;
    let t0_pts = graph.branches.points(BranchId(0));
    let trunk_top_y_ref = t0_pts.last().map(|p| p.y).unwrap_or(total_h).max(0.5);
    let mut bough_origins: Vec<(Vec3, f32)> = Vec::new();
    if recipe.bark.style == BarkStyle::BirchLenticel {
        for bi in 1..graph.branches.len() {
            if matches!(graph.branches.role[bi], BranchRole::Bough | BranchRole::Branch)
                && graph.branches.order[bi] <= 2
                && !graph.branches.dead[bi]
                && let Some(&bp0) = graph.branches.points(BranchId(bi as u32)).first() {
                    let br0 = graph.branches.radii(BranchId(bi as u32)).first().copied().unwrap_or(0.05);
                    bough_origins.push((bp0, br0));
                }
        }
    }

    let shade = |vi: usize| -> Shaded {
        let p = m.positions[vi];
        let n = m.normals[vi];
        // Centerline-relative azimuth matching `bark_mesh.rs` even on leaning trunks (ZERO horizontal UV seam!)
        let (tc, _, _) = graph.branches.sample(BranchId(0), (p.y / trunk_top_y_ref).clamp(0.0, 1.0));
        let ang_raw = (p.z - tc.z).atan2(p.x - tc.x);
        let _ = (y_fade_top, y_fade_bot);
        let r_xz = ((p.x - tc.x).powi(2) + (p.z - tc.z).powi(2)).sqrt();

        // The limb this point belongs to, and how far off the next one is.
        let mut own = (f32::INFINITY, 0.0f32, &caps[0]);
        let mut next = f32::INFINITY;
        for c in caps {
            // The box is wider than the limb, so a point outside it is farther from the limb than from the box.
            if (c.bmin - p).max(p - c.bmax).max_element() > next.min(own.0 + SEAM) {
                continue;
            }
            let (dc, tc) = cap_dist(p, c);
            if dc < own.0 {
                if c.branch != own.2.branch {
                    next = own.0;
                }
                own = (dc, tc, c);
            } else if c.branch != own.2.branch {
                next = next.min(dc);
            }
        }
        let place = wraps[own.2.branch as usize].project(p);
        // Relief follows the bark's own wrap, and flattens where two wraps meet.
        let (theta, v) = (place.angle, place.along);
        // A thinner limb has the same number of ridges, each narrower, so they stand out less.
        let girth = own.2.ra + (own.2.rb - own.2.ra) * own.1;
        let calm = ((next - own.0) / SEAM).clamp(0.0, 1.0) * if own.2.is_root { 1.0 } else { (girth / trunk_r0).clamp(0.0, 1.0) };
        // Add craggy organic root-ridge micro-sculpting so roots never read as smooth Play-Doh cones!
        let ridged = !matches!(recipe.bark.style, BarkStyle::ScotsPinePlated | BarkStyle::CypressFibrous | BarkStyle::Ridged);
        let root_ridge = if ridged && p.y < 1.35 && r_xz > trunk_r0 * 0.80 && (own.2.is_root || own.2.is_trunk) {
            let crag = (theta * 11.0 + v * 2.5).sin() * 0.55 + (theta * 5.0 - v * 3.5).cos() * 0.45;
            crag * disp_amp * 0.72 * (1.0 - (p.y / 1.35).clamp(0.0, 1.0))
        } else {
            0.0
        };
        let disp = if disp_amp > 0.0 && (p.y > 0.01 || !ridged) {
            bark_cyl_displacement(
                theta,
                v * 1.35,
                recipe.bark.displacement_freq,
                recipe.bark.style,
                seed,
            )
        } else {
            0.0
        };
        // Ridges of a corky base stand out by up to a twelfth of the trunk's radius, as far as the cells can carry it.
        let corky = corky_base(recipe.bark.style, ang_raw, p.y, trunk_r0);
        let corky_relief = corky.map_or(0.0, |(share, ridge)| share * (ridge - 0.35) * (trunk_r0 * 0.085).min(dx * 0.85));
        // Twisted gnarled axial fluted hollows on the lower trunk
        let flute = if let Some(f) = &recipe.collar.flutes && p.y < f.top {
            let fade = (1.0 - (p.y / f.top).clamp(0.0, 1.0)).powf(f.fade);
            let side = if recipe.collar.seamless > 0.0 { 1.0 - n.y * n.y } else { 1.0 };
            (ang_raw * f.count as f32 + p.y * f.twist).sin() * f.depth * trunk_r0 * fade * side
        } else {
            0.0
        };
        let h_frac = (p.y / total_h).clamp(0.0, 1.0);
        let noise_t = (ang_raw * 3.0 + p.y * 1.1).sin() * 0.10
            + (ang_raw * 7.0 - p.y * 2.3).cos() * 0.055
            + (ang_raw * 13.0 + p.y * 0.7).sin() * 0.03;
        let u_raw = (((h_frac + noise_t) - (upper_t - 0.14)) / 0.56).clamp(0.0, 1.0);
        let upper_blend = u_raw * u_raw * (3.0 - 2.0 * u_raw);
        let upper_blend = flaking(recipe.bark.style, ang_raw, p.y, h_frac, upper_t).unwrap_or(upper_blend);
        // Plates on a root follow the root, on the trunk the trunk.
        let (plate_ang, plate_y, plate_r) = if own.2.is_root { (theta, v, trunk_r0 * 0.4) } else { (ang_raw, p.y, trunk_r0) };
        let plate = thick_plates(recipe.bark.style, plate_ang, plate_y, plate_r);
        let plate_relief = plate.map_or(0.0, |(ridge, _)| (1.0 - upper_blend) * (ridge - 0.5) * plate_depth(plate_r).min(dx * 0.85));
        let position = p + n * ((disp * disp_amp + corky_relief + plate_relief + root_ridge) * calm + flute);
        let owner = own.2.wall.map_or(own.2.branch, |root| {
            let (a, b) = (own.2.a, own.2.b);
            let right = (p - a).dot(Vec3::new(a.z - b.z, 0.0, b.x - a.x)) > 0.0;
            FLANK | root << 1 | u32::from(right)
        });
        let uv = if own.2.wall.is_some() { uv_for(graph, wraps, owner, p) } else { Vec2::new(place.u, place.v) };
        let lower = plate.map_or(bark_base, |(ridge, id)| plate_color(bark_base, bark_crev, ridge, id));
        let mut col = lower.lerp(bark_upper, upper_blend);
        if recipe.bark.style == BarkStyle::BirchLenticel {
            if let Some((share, ridge)) = corky {
                col = col.lerp(corky_color(ridge), share * 0.96);
            }
            // Iconic dark charcoal birch "eyebrow / mustache" collar scarring beneath/flanking every primary/secondary fork!
            for &(bp, br) in &bough_origins {
                let dp = p - bp;
                let dy = dp.y;
                // Downward-shifted V-shaped knot-scar envelope (classic inverted chevron right under fork!)
                let horiz = dp.x.hypot(dp.z);
                let v_shift = dy + horiz * 0.42;
                let dy_eff = if v_shift < 0.0 { v_shift * 0.82 } else { v_shift * 1.45 };
                let d_fork = (horiz * horiz + dy_eff * dy_eff).sqrt();
                let scar_r = (trunk_r0 * 1.25 + br * 3.0 + 0.18).clamp(0.28, 0.62);
                if d_fork < scar_r && (-0.30..=0.14).contains(&dy) {
                    let sw = (1.0 - d_fork / scar_r).powf(1.55);
                    col = col.lerp(Vec3::new(0.042, 0.038, 0.034), (sw * 0.86).clamp(0.0, 0.86));
                }
            }
        }
        // Damp soil-contact AO darkening right at root-to-ground junction (`y < 0.28m`, eliminates pale clay toes!)
        if p.y < 0.28 {
            let ao_g = 0.56 + 0.44 * (p.y / 0.28).clamp(0.0, 1.0);
            col *= ao_g;
        }
        let cav = (disp * 0.5 + 0.5).clamp(0.0, 1.0);
        col = crate::noise::streaked(&recipe.bark, ang_raw, p.y, bark_crev.lerp(col, 0.35 + 0.65 * cav));
        if h_frac < 0.20 && recipe.bark.base_moss > 0.01 {
            let moss_h = (1.0 - (h_frac / 0.20).min(1.0)).powf(1.4);
            let moss_up = (n.y * 0.5 + 0.5).powf(1.5);
            let moss_amt = recipe.bark.base_moss * moss_h * (0.35 + 0.65 * moss_up);
            col = col.lerp(Vec3::new(0.14, 0.22, 0.08), moss_amt.clamp(0.0, 0.55));
        }

        let (_, best_t, best) = own;
        // Dark fissured birch collar scarring right around branch forks (`best_b0 > 0` on fork SDF!)
        if recipe.bark.style == BarkStyle::BirchLenticel && y_fade_bot.is_some() {
            let mut min_bough_d = f32::INFINITY;
            for c in caps {
                if !c.is_trunk && !c.is_root {
                    let (dc, tc) = cap_dist(p, c);
                    if tc < 0.35 {
                        min_bough_d = min_bough_d.min(dc.abs());
                    }
                }
            }
            if min_bough_d < 0.12 {
                let scar = (1.0 - min_bough_d / 0.12).powf(1.6) * 0.72;
                col = col.lerp(Vec3::new(0.06, 0.05, 0.04), scar);
            }
        }
        let wind = if best.is_root { 0.0 } else { (h_frac * 0.55).clamp(0.0, 0.65) };
        let bones = if best.bone0 == best.bone1 {
            (best.bone0, best.bone0, 1.0)
        } else {
            (best.bone0, best.bone1, (1.0 - best_t * 0.45).clamp(0.55, 1.0))
        };
        Shaded { position, uv, color: col, wind, bones, owner }
    };
    let shaded: Vec<Shaded> = (0..vcount).into_par_iter().map(shade).collect();
    // Wraps are measured on the smooth surface, before relief moves it.
    let mut smooth = m.positions.clone();
    // Relief finer than the mesh would stand out as single facets, so each point goes halfway to what those around it do.
    let relief: Vec<f32> = shaded.iter().zip(&smooth).zip(&m.normals).map(|((v, p), n)| (v.position - *p).dot(*n)).collect();
    let even = |v: usize| {
        let near = &adj[v];
        let mean = near.iter().map(|&j| relief[j as usize]).sum::<f32>() / near.len().max(1) as f32;
        0.5 * (relief[v] + if near.is_empty() { relief[v] } else { mean })
    };
    let owner: Vec<u32> = shaded.iter().map(|v| v.owner).collect();
    let whose = worn(&m.indices, &owner);
    let moved = straighten(&mut smooth, &m.normals, &m.indices, &whose, 0.7 * dx);
    for (vi, v) in shaded.into_iter().enumerate() {
        m.positions[vi] = smooth[vi] + m.normals[vi] * even(vi);
        m.uvs.push(if moved[vi] { uv_for(graph, wraps, v.owner, smooth[vi]) } else { v.uv });
        m.colors.push(v.color);
        m.wind_weights.push(v.wind);
        m.wind.push(wind.body(BranchId(if v.owner & FLANK == 0 { v.owner } else { 0 }), smooth[vi]));
        m.bone_ids.push(v.bones.0);
        m.bone_ids2.push(v.bones.1);
        m.bone_weights2.push(v.bones.2);
    }

    unfold(&mut m, &adj);

    // One wrap per triangle: corners that belong to another limb, or to the far side of the seam, get a copy.
    let mut copies: HashMap<(u32, u32, bool), u32> = HashMap::new();
    for (tri, branch) in m.indices.as_chunks_mut::<3>().0.iter_mut().zip(whose) {
        let o = tri.map(|v| owner[v as usize]);
        let wrap = &wraps[if branch & FLANK == 0 { branch as usize } else { 0 }];
        let uv: [Vec2; 3] = std::array::from_fn(|k| {
            let v = tri[k] as usize;
            if o[k] == branch { m.uvs[v] } else { uv_for(graph, wraps, branch, smooth[v]) }
        });
        let widest = uv[0].x.max(uv[1].x).max(uv[2].x);
        for k in 0..3 {
            let far = !wrap.is_root() && widest - uv[k].x > wrap.around * 0.5;
            if o[k] == branch && !far {
                continue;
            }
            let from = tri[k] as usize;
            tri[k] = *copies.entry((tri[k], branch, far)).or_insert_with(|| {
                let id = m.positions.len() as u32;
                m.positions.push(m.positions[from]);
                m.normals.push(m.normals[from]);
                m.uvs.push(uv[k] + Vec2::X * if far { wrap.around } else { 0.0 });
                m.colors.push(m.colors[from]);
                m.wind_weights.push(m.wind_weights[from]);
                m.wind.push(m.wind[from]);
                m.mat_ids.push(0);
                m.bone_ids.push(m.bone_ids[from]);
                m.bone_ids2.push(m.bone_ids2[from]);
                m.bone_weights2.push(m.bone_weights2[from]);
                id
            });
        }
    }

    Some(m)
}

/// Build a smooth watertight SDF Surface Nets union of the lower trunk, all
/// exposed roots, and primary `order == 1` bough collars attaching below `trunk_cut_y`.
pub fn build_hero_collar_sdf(graph: &PlantGraph, recipe: &SpeciesRecipe, wraps: &[BranchWrap], wind: &WindTable) -> Option<SdfUnionResult> {
    if graph.branches.len() < 2 {
        return None;
    }
    if graph.branches.role[0] != BranchRole::Trunk {
        return None;
    }
    let t_pts = graph.branches.points(BranchId(0));
    let t_rads = graph.branches.radii(BranchId(0));
    if t_pts.len() < 2 || t_rads.is_empty() {
        return None;
    }
    // Trunks that part in the ground are as stout as they are where they come out of it.
    let at_ground = t_pts.iter().position(|p| p.y >= 0.0).unwrap_or(0);
    let trunk_r0 = t_rads[at_ground].max(0.05);
    if trunk_r0 < 0.09 {
        return None;
    }
    let total_h = graph.height().max(1.0);
    let trunk_top_y = t_pts.last().copied().unwrap().y;
    let spine_n = graph
        .skeleton
        .names
        .iter()
        .filter(|nm| nm.as_str() == "Root" || nm.starts_with("Trunk_"))
        .count()
        .max(1);

    // Choose `trunk_cut_y` covering root flare + low hero primary bough forks (compact box => crisp dx ~ 0.025-0.045m).
    // For tall conifers whose lowest boughs start high up (e.g. Scots Pine, Italian Cypress), keep the SDF union
    // tight around the root buttress flare so voxel resolution stays razor-sharp instead of stretching over 10m!
    let mut lowest_bough_y = f32::INFINITY;
    for i in 1..graph.branches.len() {
        if graph.branches.parent[i] == Some(BranchId(0))
            && graph.branches.role[i] == BranchRole::Bough
            && !graph.branches.dead[i]
            && !graph.branches.severed.get(i).copied().unwrap_or(false)
        {
            let cpts = graph.branches.points(BranchId(i as u32));
            if let Some(&p0) = cpts.first() {
                lowest_bough_y = lowest_bough_y.min(p0.y);
            }
        }
    }
    // Include low primary boughs below 3.6m in main base SDF; without them the base stays tight on the root flare, with no bulbous neck.
    let include_boughs = recipe.collar.boughs
        && lowest_bough_y.is_finite()
        && lowest_bough_y <= (trunk_r0 * 11.5).max(3.6);
    let mut max_fork_y = (trunk_r0 * 4.5).max(1.25);
    if let Some(top) = recipe.collar.top {
        max_fork_y = match top {
            sylva_core::CollarTop::Fixed { fixed } => fixed,
            sylva_core::CollarTop::Radii { radii, min } => (trunk_r0 * radii).max(min),
            sylva_core::CollarTop::AboveBough { above_bough, min, max, max_share, without_bough } => {
                if lowest_bough_y.is_finite() {
                    let most = max.unwrap_or(f32::INFINITY).min(max_share.map_or(f32::INFINITY, |s| trunk_top_y * s));
                    (lowest_bough_y + above_bough).max(min).min(most)
                } else {
                    without_bough
                }
            }
        };
    } else if include_boughs {
        let bough_ceil = (lowest_bough_y + 1.85).min(4.2).min(total_h * 0.56);
        for i in 1..graph.branches.len() {
            if graph.branches.parent[i] == Some(BranchId(0))
                && graph.branches.role[i] == BranchRole::Bough
                && !graph.branches.dead[i]
                && !graph.branches.severed.get(i).copied().unwrap_or(false)
            {
                let cpts = graph.branches.points(BranchId(i as u32));
                if let Some(&p0) = cpts.first()
                    && p0.y <= bough_ceil {
                        max_fork_y = max_fork_y.max(p0.y + (trunk_r0 * 1.65).max(0.65));
                    }
            }
        }
    }
    let grid = (trunk_r0 * 0.12).clamp(0.020, 0.052);
    // A leader thinner than the grid would vanish from the sculpted part and leave an open sleeve round the stem.
    let whole_trunk_in_sdf = trunk_top_y <= 6.5 && recipe.collar.whole_trunk && t_rads.iter().all(|r| *r > grid);
    let trunk_cut_y = if whole_trunk_in_sdf {
        // Union the ENTIRE trunk of a small decurrent tree
        // so ZERO sawed-off tip cap or un-unioned fork seam ever appears!
        trunk_top_y + 0.50
    } else {
        max_fork_y
            .min(trunk_top_y * 0.92)
            .min(5.2)
            .max((trunk_r0 * 3.8).max(1.1))
    };
    let stout = t_pts.iter().zip(t_rads).take_while(|(_, r)| **r > grid * 3.0).map(|(p, _)| p.y).last().unwrap_or(0.0);
    if !whole_trunk_in_sdf && stout < trunk_r0 * 3.8 {
        return None;
    }
    let trunk_cut_y = if whole_trunk_in_sdf { trunk_cut_y } else { trunk_cut_y.min(stout) };
    if !whole_trunk_in_sdf && trunk_cut_y >= trunk_top_y - 0.15 {
        return None;
    }

    // Reserve a generous pad so every capsule's zero-crossing + blend zone sits strictly inside `bmin..bmax`
    let cap_extra_pad = 0.16;
    let mut caps: Vec<Cap> = Vec::with_capacity(64);
    let branch = std::cell::Cell::new(0u32);
    let wall = std::cell::Cell::new(None);
    let push_cap = |caps: &mut Vec<Cap>,
                    a: Vec3,
                    b: Vec3,
                    ra: f32,
                    rb: f32,
                    k_blend: f32,
                    is_trunk: bool,
                    is_root: bool,
                    bone0: u16,
                    bone1: u16,
                    fade_b: bool| {
        // Gentle voxel/Taubin shrinkage compensation on non-root trunk/bough capsules
        let comp = if is_root { 1.0 } else { 1.015 };
        let ra_c = ra * comp;
        let rb_c = rb * comp;
        let pad = ra_c.max(rb_c) + k_blend + cap_extra_pad;
        caps.push(Cap {
            branch: branch.get(),
            a,
            b,
            ra: ra_c,
            rb: rb_c,
            k_blend,
            is_trunk,
            is_root,
            wall: wall.get(),
            bone0,
            bone1,
            fade_b,
            bmin: if wall.get().is_some() { a.min(b).with_y(-0.2) } else { a.min(b) } - Vec3::splat(pad),
            bmax: a.max(b) + Vec3::splat(pad),
        });
    };
    // Helper: keep SDF trunk/bough at FULL compensated radius for 0.06m past splice line,
    // then taper gently inward (0.82*rb) so the flush continuing RMF tube shows ZERO dark crease ring!
    let push_cap_tapered_end = |caps: &mut Vec<Cap>,
                               a: Vec3,
                               b: Vec3,
                               ra: f32,
                               rb: f32,
                               k_blend: f32,
                               is_trunk: bool,
                               bone0: u16,
                               bone1: u16,
                               fade_b: bool| {
        push_cap(caps, a, b, ra, rb, k_blend, is_trunk, false, bone0, bone1, fade_b);
        let dir = (b - a).normalize_or(Vec3::Y);
        let b_mid = b + dir * 0.06;
        let b_lip = b + dir * 0.14;
        push_cap(caps, b, b_mid, rb, rb, 0.0, is_trunk, false, bone0, bone1, fade_b);
        push_cap(caps, b_mid, b_lip, rb, (rb * 0.82).max(0.010), 0.0, is_trunk, false, bone0, bone1, fade_b);
    };
    let push_cap_tapered_start = |caps: &mut Vec<Cap>,
                                 a: Vec3,
                                 b: Vec3,
                                 ra: f32,
                                 rb: f32,
                                 k_blend: f32,
                                 is_trunk: bool,
                                 bone0: u16,
                                 bone1: u16| {
        let dir = (a - b).normalize_or(-Vec3::Y);
        let a_mid = a + dir * 0.06;
        let a_lip = a + dir * 0.14;
        push_cap(caps, a_lip, a_mid, (ra * 0.82).max(0.010), ra, 0.0, is_trunk, false, bone0, bone1, false);
        push_cap(caps, a_mid, a, ra, ra, 0.0, is_trunk, false, bone0, bone1, false);
        push_cap(caps, a, b, ra, rb, k_blend, is_trunk, false, bone0, bone1, false);
    };

    // 1. Trunk capsules from y = -0.10 up to `trunk_cut_y` (gentle basal flare swelling)
    let trunk_base_p = t_pts[0] - Vec3::Y * 0.10;
    let trunk_b0 = 0u16;
    push_cap(
        &mut caps,
        trunk_base_p,
        t_pts[0],
        trunk_r0 * 1.18,
        trunk_r0 * 1.08,
        0.0,
        true,
        false,
        trunk_b0,
        trunk_b0,
        false,
    );
    // The swelling of the foot bends within one piece of the trunk's line; drawn straight from end to end it would show as rings.
    let fine = |s: usize| {
        let (a, b) = (t_pts[s], t_pts[s + 1]);
        let n = if a.y < trunk_cut_y { (a.distance(b) / (trunk_r0 * 0.35).max(0.12)).ceil().clamp(1.0, 24.0) as usize } else { 1 };
        (0..n).map(move |k| k as f32 / n as f32)
    };
    let last = t_pts.len() - 1;
    let line: Vec<(Vec3, f32)> = (0..last)
        .flat_map(|s| fine(s).map(move |t| (s, t)))
        .map(|(s, t)| (t_pts[s].lerp(t_pts[s + 1], t), t_rads[s] + (t_rads[s + 1] - t_rads[s]) * t))
        .chain([(t_pts[last], t_rads[last])])
        .collect();
    let (t_pts, t_rads): (Vec<Vec3>, Vec<f32>) = line.into_iter().unzip();
    for s in 0..(t_pts.len() - 1) {
        let p0 = t_pts[s];
        let p1 = t_pts[s + 1];
        if p0.y > trunk_cut_y + 0.15 {
            break;
        }
        let r0 = t_rads[s];
        let r1 = t_rads[s + 1];
        let f0 = (p0.y / trunk_top_y.max(0.5)).clamp(0.0, 1.0);
        let f1 = (p1.y / trunk_top_y.max(0.5)).clamp(0.0, 1.0);
        let b0 = ((f0 * spine_n.saturating_sub(1) as f32).round() as usize).min(spine_n.saturating_sub(1)) as u16;
        let b1 = ((f1 * spine_n.saturating_sub(1) as f32).round() as usize).min(spine_n.saturating_sub(1)) as u16;
        let flare = recipe.collar.flare.unwrap_or(recipe.growth.root_flare * 0.22);
        let flare0 = 1.0 + flare * (-f0 * recipe.collar.flare_decay).exp();
        let flare1 = 1.0 + flare * (-f1 * recipe.collar.flare_decay).exp();
        let (end_p, end_r, taper_top) = if p1.y > trunk_cut_y {
            let tt = ((trunk_cut_y - p0.y) / (p1.y - p0.y).max(1e-4)).clamp(0.0, 1.0);
            (
                p0.lerp(p1, tt),
                (r0 + (r1 - r0) * tt) * (flare0 + (flare1 - flare0) * tt),
                true,
            )
        } else {
            (p1, r1 * flare1, p1.y >= trunk_cut_y - 0.02)
        };
        let is_last_seg = s + 2 == t_pts.len();
        let end_r_eff = if whole_trunk_in_sdf && is_last_seg {
            end_r * 0.84
        } else {
            end_r
        };
        if taper_top && !whole_trunk_in_sdf {
            push_cap_tapered_end(&mut caps, p0, end_p, r0 * flare0, end_r_eff, 0.0, true, b0, b1, false);
        } else {
            push_cap(&mut caps, p0, end_p, r0 * flare0, end_r_eff, 0.0, true, false, b0, b1, false);
        }
        if p1.y >= trunk_cut_y {
            break;
        }
    }

    let dx_hint = if whole_trunk_in_sdf {
        (trunk_r0 * 0.10).clamp(0.018, 0.048)
    } else {
        (trunk_r0 * 0.12).clamp(0.020, 0.052)
    };
    // 2. ALL exposed root branches (full length, smooth buttress blend into trunk base!)
    let mut has_roots = false;
    for i in 1..graph.branches.len() {
        if graph.branches.role[i] != BranchRole::Root {
            continue;
        }
        if graph.branches.severed.get(i).copied().unwrap_or(false) {
            continue;
        }
        let rpts = graph.branches.points(BranchId(i as u32));
        let rrads = graph.branches.radii(BranchId(i as u32));
        if rpts.len() < 2 {
            continue;
        }
        has_roots = true;
        // A buttress wears the bole's own bark: a wrap of its own would be cut off jagged where the two meet.
        branch.set(0);
        wall.set(recipe.collar.planks.map(|_| i as u32));
        let r0 = rrads[0].max(0.03);
        let k_root = (r0 * 1.15).clamp(0.05, (trunk_r0 * 0.72).max(0.10));
        for s in 0..(rpts.len() - 1) {
            let t_seg = s as f32 / (rpts.len() - 1).max(1) as f32;
            let k_eff = k_root * (1.0 - t_seg * 0.72).max(0.06);
            push_cap(
                &mut caps,
                rpts[s],
                rpts[s + 1],
                rrads[s].max(0.018),
                rrads[s + 1].max(0.014),
                k_eff,
                false,
                true,
                0,
                0,
                false,
            );
        }
    }
    let _ = has_roots;
    wall.set(None);

    // 3. Basal collars of primary boughs attaching to trunk 0 below `trunk_cut_y - 0.15`
    let mut unioned_bough_stubs: HashMap<usize, f32> = HashMap::new();
    for i in 1..graph.branches.len() {
        if !recipe.collar.boughs {
            break;
        }
        if graph.branches.parent[i] != Some(BranchId(0)) {
            // Also union major rear `order == 2` limbs attaching below `trunk_cut_y` (kills rear pipe cuts!)
            let is_stout_limb = graph.branches.order[i] == 2
                && recipe.collar.limbs_from.is_some_and(|from| {
                    graph.branches.radii(BranchId(i as u32)).first().copied().unwrap_or(0.0) >= from
                })
                && graph.branches.points(BranchId(i as u32)).first().is_some_and(|p| p.y <= trunk_cut_y - 0.10);
            if !is_stout_limb {
                continue;
            }
        }
        if !matches!(graph.branches.role[i], BranchRole::Bough | BranchRole::Branch)
            || graph.branches.dead[i]
            || graph.branches.severed.get(i).copied().unwrap_or(false)
        {
            continue;
        }
        let bpts = graph.branches.points(BranchId(i as u32));
        let brads = graph.branches.radii(BranchId(i as u32));
        if bpts.len() < 2 {
            continue;
        }
        let p0 = bpts[0];
        if p0.y > trunk_cut_y - 0.04 {
            continue;
        }
        // Limbs too thin for the grid stay plain tubes, rooted inside the trunk.
        if brads[0] < dx_hint * 0.8 {
            continue;
        }
        branch.set(i as u32);
        let r0 = brads[0].max(0.015);
        // Extend stub cleanly PAST trunk radius so SDF collar fillet emerges organically (zero buried cylinder cut!)
        let stub_target = (trunk_r0 + r0 * 5.2).clamp(0.65, 1.85).min(stout_for(bpts, brads, dx_hint));
        // One that hardly leaves the trunk stays a plain tube too.
        if stub_target < trunk_r0 + 0.12 {
            continue;
        }
        let cb = graph
            .skeleton
            .branch_bone_chains
            .get(i)
            .and_then(|ch| ch.first().map(|x| x.1))
            .or_else(|| graph.branches.bone_id.get(i).copied())
            .unwrap_or(sylva_core::BoneId(0));
        let cb_id = if cb.is_valid() { cb.0 } else { 0 };
        let k_bough = if let Some([bough, trunk, least, most]) = recipe.collar.blend {
            (r0 * bough + trunk_r0 * trunk).max(least).min(most)
        } else if r0 < 0.08 {
            (r0 * 1.45 + trunk_r0 * 0.12).clamp(0.07, 0.22)
        } else {
            (r0 * 1.65 + trunk_r0 * 0.14).clamp(0.10, 0.24)
        };

        let mut acc_s = 0.0f32;
        for s in 0..(bpts.len() - 1) {
            let seg_len = (bpts[s + 1] - bpts[s]).length();
            if seg_len < 1e-4 {
                continue;
            }
            let remain = stub_target - acc_s;
            let (pb, rb, last) = if remain <= seg_len {
                let tt = (remain / seg_len).clamp(0.0, 1.0);
                (bpts[s].lerp(bpts[s + 1], tt), brads[s] + (brads[s + 1] - brads[s]) * tt, true)
            } else {
                (bpts[s + 1], brads[s + 1], false)
            };
            let k_eff = if acc_s < stub_target * 0.55 {
                k_bough
            } else {
                k_bough * (1.0 - (acc_s - stub_target * 0.55) / (stub_target * 0.45)).clamp(0.0, 1.0)
            };
            if last {
                push_cap_tapered_end(
                    &mut caps,
                    bpts[s],
                    pb,
                    brads[s].max(0.015),
                    rb.max(0.014),
                    k_eff,
                    false,
                    cb_id,
                    0,
                    true,
                );
            } else {
                push_cap(
                    &mut caps,
                    bpts[s],
                    pb,
                    brads[s].max(0.015),
                    rb.max(0.014),
                    k_eff,
                    false,
                    false,
                    cb_id,
                    0,
                    false,
                );
            }
            acc_s += seg_len.min(remain);
            if last || acc_s >= stub_target - 1e-3 {
                break;
            }
        }
        if acc_s > 0.16 {
            unioned_bough_stubs.insert(i, acc_s);
        }
    }

    // 3b. Union low `order == 2` branches attaching onto unioned primary boughs within `stub_target`
    // so forks close to the trunk have seamless SDF collars!
    if recipe.collar.second_order {
        let base_unioned: Vec<(usize, f32)> = unioned_bough_stubs.iter().map(|(&k, &v)| (k, v)).collect();
        for i in 1..graph.branches.len() {
            if graph.branches.order[i] != 2
                || graph.branches.dead[i]
                || graph.branches.severed.get(i).copied().unwrap_or(false)
                || unioned_bough_stubs.contains_key(&i)
            {
                continue;
            }
            let Some(pid) = graph.branches.parent[i] else { continue };
            let Some(&(_, p_stub)) = base_unioned.iter().find(|&&(bi, _)| bi == pid.0 as usize) else {
                continue;
            };
            let p_arc = graph.branches.arc_lens(pid).last().copied().unwrap_or(0.0);
            if graph.branches.parent_t[i] * p_arc > p_stub - 0.06 {
                continue;
            }
            let bpts = graph.branches.points(BranchId(i as u32));
            let brads = graph.branches.radii(BranchId(i as u32));
            if bpts.len() < 2 {
                continue;
            }
            if brads[0] < dx_hint * 0.8 {
                continue;
            }
            branch.set(i as u32);
            let r0 = brads[0].max(0.014);
            let stub_target_2 = (r0 * 4.0).clamp(0.32, 0.85).min(stout_for(bpts, brads, dx_hint));
            if stub_target_2 < 0.2 {
                continue;
            }
            let cb = graph
                .skeleton
                .branch_bone_chains
                .get(i)
                .and_then(|ch| ch.first().map(|x| x.1))
                .or_else(|| graph.branches.bone_id.get(i).copied())
                .unwrap_or(sylva_core::BoneId(0));
            let cb_id = if cb.is_valid() { cb.0 } else { 0 };
            let k_2 = (r0 * 1.55).clamp(0.045, 0.14);
            let mut acc_s = 0.0f32;
            for s in 0..(bpts.len() - 1) {
                let seg_len = (bpts[s + 1] - bpts[s]).length();
                if seg_len < 1e-4 { continue; }
                let remain = stub_target_2 - acc_s;
                let (pb, rb, last) = if remain <= seg_len {
                    let tt = (remain / seg_len).clamp(0.0, 1.0);
                    (bpts[s].lerp(bpts[s + 1], tt), brads[s] + (brads[s + 1] - brads[s]) * tt, true)
                } else {
                    (bpts[s + 1], brads[s + 1], false)
                };
                let k_eff = if acc_s < stub_target_2 * 0.55 {
                    k_2
                } else {
                    k_2 * (1.0 - (acc_s - stub_target_2 * 0.55) / (stub_target_2 * 0.45)).clamp(0.0, 1.0)
                };
                if last {
                    push_cap_tapered_end(&mut caps, bpts[s], pb, brads[s].max(0.014), rb.max(0.012), k_eff, false, cb_id, 0, true);
                } else {
                    push_cap(&mut caps, bpts[s], pb, brads[s].max(0.014), rb.max(0.012), k_eff, false, false, cb_id, 0, false);
                }
                acc_s += seg_len.min(remain);
                if last || acc_s >= stub_target_2 - 1e-3 { break; }
            }
            if acc_s > 0.14 {
                unioned_bough_stubs.insert(i, acc_s);
            }
        }
    }

    if caps.is_empty() {
        return None;
    }

    let mut m = voxelize_caps(
        &caps,
        graph,
        recipe,
        trunk_r0,
        total_h,
        dx_hint,
        Some(trunk_cut_y),
        None,
        true,
        wraps,
        wind,
    )?;

    // Optional compact secondary local fork SDF. A tree whose base already covers its fork must not have one: they would overlap.
    let mut fork_y_range: Option<(f32, f32)> = None;
    if let Some(upper) = &recipe.collar.upper && lowest_bough_y.is_finite() {
        let (y_lo, y_hi, max_boughs) = (lowest_bough_y - upper.below, lowest_bough_y + upper.above, upper.boughs as usize);
        let mut fork_boughs: Vec<(f32, usize)> = Vec::new();
        for i in 1..graph.branches.len() {
            if graph.branches.parent[i] == Some(BranchId(0))
                && graph.branches.role[i] == BranchRole::Bough
                && !graph.branches.dead[i]
                && !graph.branches.severed.get(i).copied().unwrap_or(false)
            {
                let cpts = graph.branches.points(BranchId(i as u32));
                if let Some(&p0) = cpts.first()
                    && p0.y >= y_lo && p0.y <= y_hi {
                        fork_boughs.push((p0.y, i));
                    }
            }
        }
        fork_boughs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        fork_boughs.truncate(max_boughs);
        if !fork_boughs.is_empty() {
            let fy0 = (fork_boughs[0].0 - 0.45).max(trunk_cut_y + 0.25);
            let fy1 = (fork_boughs.last().unwrap().0 + 0.55).min(trunk_top_y - 0.20);
            if fy1 > fy0 + 0.35 {
                let mut fcaps: Vec<Cap> = Vec::new();
                let push_fcap = |fcaps: &mut Vec<Cap>, a: Vec3, b: Vec3, ra: f32, rb: f32, k_blend: f32, is_trunk: bool, bone0: u16, bone1: u16, fade_b: bool| {
                    let pad = ra.max(rb) + k_blend + 0.22;
                    fcaps.push(Cap { branch: branch.get(), a, b, ra, rb, k_blend, is_trunk, is_root: false, wall: None, bone0, bone1, fade_b, bmin: a.min(b) - Vec3::splat(pad), bmax: a.max(b) + Vec3::splat(pad) });
                };
                branch.set(0);
                for s in 0..(t_pts.len() - 1) {
                    let p0 = t_pts[s];
                    let p1 = t_pts[s + 1];
                    if p1.y < fy0 || p0.y > fy1 { continue; }
                    let dy = (p1.y - p0.y).max(1e-4);
                    let t0 = ((fy0 - p0.y) / dy).clamp(0.0, 1.0);
                    let t1 = ((fy1 - p0.y) / dy).clamp(0.0, 1.0);
                    let pa = p0.lerp(p1, t0);
                    let pb = p0.lerp(p1, t1);
                    let ra = t_rads[s] + (t_rads[s + 1] - t_rads[s]) * t0;
                    let rb = t_rads[s] + (t_rads[s + 1] - t_rads[s]) * t1;
                    let f0 = (pa.y / trunk_top_y.max(0.5)).clamp(0.0, 1.0);
                    let f1 = (pb.y / trunk_top_y.max(0.5)).clamp(0.0, 1.0);
                    let b0 = ((f0 * spine_n.saturating_sub(1) as f32).round() as usize).min(spine_n.saturating_sub(1)) as u16;
                    let b1 = ((f1 * spine_n.saturating_sub(1) as f32).round() as usize).min(spine_n.saturating_sub(1)) as u16;
                    let is_first_f = pa.y <= fy0 + 0.02;
                    let is_last_f = pb.y >= fy1 - 0.02;
                    if is_first_f {
                        push_cap_tapered_start(&mut fcaps, pa, pb, ra, rb, 0.0, true, b0, b1);
                    } else if is_last_f {
                        push_cap_tapered_end(&mut fcaps, pa, pb, ra, rb, 0.0, true, b0, b1, false);
                    } else {
                        push_fcap(&mut fcaps, pa, pb, ra, rb, 0.0, true, b0, b1, false);
                    }
                }
                let mut f_stubs: Vec<(usize, f32)> = Vec::new();
                for &(_, bi) in &fork_boughs {
                    let bpts = graph.branches.points(BranchId(bi as u32));
                    let brads = graph.branches.radii(BranchId(bi as u32));
                    if bpts.len() < 2 { continue; }
                    branch.set(bi as u32);
                    let r0 = brads[0].max(0.025);
                    let stub_target = (r0 * 5.2).clamp(0.55, 1.35).min(stout_for(bpts, brads, upper.cell));
                    // One that hardly leaves the trunk stays a plain tube, rooted inside it.
                    if stub_target < trunk_r0 + 0.12 { continue; }
                    let cb = graph
                        .skeleton
                        .branch_bone_chains
                        .get(bi)
                        .and_then(|ch| ch.first().map(|x| x.1))
                        .or_else(|| graph.branches.bone_id.get(bi).copied())
                        .unwrap_or(sylva_core::BoneId(0));
                    let cb_id = if cb.is_valid() { cb.0 } else { 0 };
                    let [bough, least, most] = upper.blend;
                    let k_bough = (r0 * bough).max(least).min(most);
                    let mut acc_s = 0.0f32;
                    for s in 0..(bpts.len() - 1) {
                        let seg_len = (bpts[s + 1] - bpts[s]).length();
                        if seg_len < 1e-4 { continue; }
                        let remain = stub_target - acc_s;
                        let (pb, rb, last) = if remain <= seg_len {
                            let tt = (remain / seg_len).clamp(0.0, 1.0);
                            (bpts[s].lerp(bpts[s + 1], tt), brads[s] + (brads[s + 1] - brads[s]) * tt, true)
                        } else {
                            (bpts[s + 1], brads[s + 1], false)
                        };
                        let k_eff = if acc_s < stub_target * 0.55 { k_bough } else { k_bough * (1.0 - (acc_s - stub_target * 0.55) / (stub_target * 0.45)).clamp(0.0, 1.0) };
                        if last {
                            push_cap_tapered_end(&mut fcaps, bpts[s], pb, brads[s].max(0.015), rb.max(0.014), k_eff, false, cb_id, 0, true);
                        } else {
                            push_fcap(&mut fcaps, bpts[s], pb, brads[s].max(0.015), rb.max(0.014), k_eff, false, cb_id, 0, false);
                        }
                        acc_s += seg_len.min(remain);
                        if last || acc_s >= stub_target - 1e-3 { break; }
                    }
                    if acc_s > 0.16 {
                        f_stubs.push((bi, acc_s));
                    }
                }
                let f_dx = upper.cell;
                if !f_stubs.is_empty() {
                    // Also union `order == 2` limbs attaching inside `stub_target`, so they have seamless SDF collars.
                    {
                        let f_base = f_stubs.clone();
                        for i in 1..graph.branches.len() {
                            if graph.branches.order[i] != 2
                                || graph.branches.dead[i]
                                || graph.branches.severed.get(i).copied().unwrap_or(false)
                                || unioned_bough_stubs.contains_key(&i)
                                || f_base.iter().any(|&(bi, _)| bi == i)
                            {
                                continue;
                            }
                            let Some(pid) = graph.branches.parent[i] else { continue };
                            let Some(&(_, p_stub)) = f_base.iter().find(|&&(bi, _)| bi == pid.0 as usize) else {
                                continue;
                            };
                            let p_arc = graph.branches.arc_lens(pid).last().copied().unwrap_or(0.0);
                            if graph.branches.parent_t[i] * p_arc > p_stub - 0.06 {
                                continue;
                            }
                            let bpts = graph.branches.points(BranchId(i as u32));
                            let brads = graph.branches.radii(BranchId(i as u32));
                            if bpts.len() < 2 { continue; }
                            branch.set(i as u32);
                            let r0 = brads[0].max(0.015);
                            let stub2 = (r0 * 4.2).clamp(0.32, 0.90).min(stout_for(bpts, brads, upper.cell));
                            if stub2 < 0.2 { continue; }
                            let cb = graph
                                .skeleton
                                .branch_bone_chains
                                .get(i)
                                .and_then(|ch| ch.first().map(|x| x.1))
                                .or_else(|| graph.branches.bone_id.get(i).copied())
                                .unwrap_or(sylva_core::BoneId(0));
                            let cb_id = if cb.is_valid() { cb.0 } else { 0 };
                            let k2 = (r0 * 1.65).clamp(0.055, 0.16);
                            let mut acc2 = 0.0f32;
                            for s in 0..(bpts.len() - 1) {
                                let seg_len = (bpts[s + 1] - bpts[s]).length();
                                if seg_len < 1e-4 { continue; }
                                let rem = stub2 - acc2;
                                let (pb, rb, last) = if rem <= seg_len {
                                    let tt = (rem / seg_len).clamp(0.0, 1.0);
                                    (bpts[s].lerp(bpts[s + 1], tt), brads[s] + (brads[s + 1] - brads[s]) * tt, true)
                                } else {
                                    (bpts[s + 1], brads[s + 1], false)
                                };
                                let ke = if acc2 < stub2 * 0.55 { k2 } else { k2 * (1.0 - (acc2 - stub2 * 0.55) / (stub2 * 0.45)).clamp(0.0, 1.0) };
                                if last {
                                    push_cap_tapered_end(&mut fcaps, bpts[s], pb, brads[s].max(0.014), rb.max(0.012), ke, false, cb_id, 0, true);
                                } else {
                                    push_fcap(&mut fcaps, bpts[s], pb, brads[s].max(0.014), rb.max(0.012), ke, false, cb_id, 0, false);
                                }
                                acc2 += seg_len.min(rem);
                                if last || acc2 >= stub2 - 1e-3 { break; }
                            }
                            if acc2 > 0.14 {
                                f_stubs.push((i, acc2));
                            }
                        }
                    }
                    if let Some(fmesh) = voxelize_caps(&fcaps, graph, recipe, trunk_r0, total_h, f_dx, Some(fy1), Some(fy0), false, wraps, wind) {
                        m.append(&fmesh);
                        for (bi, acc_s) in f_stubs {
                            unioned_bough_stubs.insert(bi, acc_s);
                        }
                        fork_y_range = Some((fy0, fy1));
                    }
                }
            }
        }
    }
    let _ = PI;

    Some(SdfUnionResult {
        mesh: m,
        trunk_cut_y,
        fork_y_range,
        unioned_bough_stubs,
        relief: (recipe.bark.displacement_amp * 2.25).min(dx_hint * 0.85),
    })
}
