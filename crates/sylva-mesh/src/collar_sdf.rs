//! Pure-Rust local SDF **Surface Nets** union builder for hero tree bole,
//! root buttress flares, and primary branch-collar junctions.
//!
//! Replaces overlapping cylinder intersections in the hero closeup zone with a
//! single smooth, watertight, manifold, Taubin-smoothed organic surface.

use crate::noise::bark_cyl_displacement;
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use sylva_core::{BarkStyle, BranchId, BranchRole, MeshData, PlantGraph, SpeciesRecipe};

pub struct SdfUnionResult {
    pub mesh: MeshData,
    pub trunk_cut_y: f32,
    /// Optional secondary fork SDF y-range `(fy0, fy1)` excised from Trunk 0 (e.g. `silver_birch` low bough fork).
    pub fork_y_range: Option<(f32, f32)>,
    /// Maps branch index `i` -> arc length along branch `i` where SDF stub ends.
    pub unioned_bough_stubs: HashMap<usize, f32>,
}

#[derive(Clone, Copy)]
struct Cap {
    a: Vec3,
    b: Vec3,
    ra: f32,
    rb: f32,
    k_blend: f32,
    is_trunk: bool,
    is_root: bool,
    bone0: u16,
    bone1: u16,
    /// Smooth fade on exit end so stub meets continuing RMF tube cleanly.
    fade_b: bool,
    /// Bounding box padded by max(ra, rb) + k_blend for fast rejection.
    bmin: Vec3,
    bmax: Vec3,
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

/// Closest point on any root centreline in plan view: (point, signed lateral offset, distance).
fn nearest_root(lines: &[&[Vec3]], p: Vec3) -> Option<(Vec3, f32, f32)> {
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
    let mut best: Option<(Vec3, f32, f32)> = None;
    for l in lines {
        for s in l.windows(2) {
            let (a, ab) = (flat(s[0]), flat(s[1] - s[0]));
            let t = ((flat(p) - a).dot(ab) / ab.length_squared().max(1e-8)).clamp(0.0, 1.0);
            let q = s[0].lerp(s[1], t);
            let off = flat(p - q);
            let d = off.length();
            if best.is_none_or(|b| d < b.2) {
                let dir = ab.normalize_or(Vec3::X);
                best = Some((q, off.dot(Vec3::new(-dir.z, 0.0, dir.x)), d));
            }
        }
    }
    best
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
        indices,
    };
    m.recompute_normals();

    let bark_base = Vec3::from_array(recipe.bark.base_color);
    let bark_crev = Vec3::from_array(recipe.bark.crevice_color);
    let bark_upper = Vec3::from_array(recipe.bark.upper_color);
    let upper_t = recipe.bark.upper_transition_t;
    let disp_amp = (recipe.bark.displacement_amp * 2.25).min(dx * 0.85);
    // True 1:1 physical meter tiling (1.0m x 1.0m tiles, exact integer wrap around bole — ZERO 2.7x vertical blur!)
    let u_rep = (TAU * trunk_r0).round().max(2.0);
    let v_scale = 1.0f32;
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

    let root_lines: Vec<&[Vec3]> = (0..graph.branches.len())
        .filter(|&i| graph.branches.role[i] == BranchRole::Root)
        .map(|i| graph.branches.points(BranchId(i as u32)))
        .collect();

    // The root search is the expensive part of the loop below, and only matters near the ground.
    let root_hits: Vec<Option<(Vec3, f32, f32)>> = m
        .positions
        .par_iter()
        .map(|&p| (p.y < trunk_r0 * 3.0).then(|| nearest_root(&root_lines, p)).flatten())
        .collect();

    let shade = |vi: usize| -> Shaded {
        let p = m.positions[vi];
        let n = m.normals[vi];
        // Centerline-relative azimuth matching `bark_mesh.rs` even on leaning trunks (ZERO horizontal UV seam!)
        let (tc, _, _) = graph.branches.sample(BranchId(0), (p.y / trunk_top_y_ref).clamp(0.0, 1.0));
        let ang_raw = (p.z - tc.z).atan2(p.x - tc.x);
        let mut a_uv = -ang_raw;
        if a_uv < 0.0 {
            a_uv += TAU;
        }
        let _ = (y_fade_top, y_fade_bot);
        let r_xz = ((p.x - tc.x).powi(2) + (p.z - tc.z).powi(2)).sqrt();
        // Metre-scaled UVs. `v` runs down the trunk and on along each root, so it keeps falling outward;
        // `u` follows the trunk's girth, then each root's own girth.
        let u_trunk = (a_uv / TAU) * u_rep;
        let out = (r_xz - trunk_r0 * 0.95).max(0.0);
        let (mut u, mut v) = (u_trunk, p.y * v_scale - out);
        if r_xz > trunk_r0 && p.y < trunk_r0 * 3.0
            && let Some((q, side, d)) = root_hits[vi] {
                let mut aq = -(q.z - tc.z).atan2(q.x - tc.x);
                // Same branch of the angle as the trunk mapping, so both agree where they meet.
                aq += ((a_uv - aq) / TAU).round() * TAU;
                let w = ((r_xz / trunk_r0 - 1.0) / 0.45).clamp(0.0, 1.0) * (1.0 - (d / (trunk_r0 * 1.6)).clamp(0.0, 1.0).powi(4));
                let w = w * w * (3.0 - 2.0 * w);
                let dy = p.y - q.y;
                let girth = side.atan2(dy.max(-0.2 * side.abs())) * side.hypot(dy);
                let q_out = ((q.x - tc.x).hypot(q.z - tc.z) - trunk_r0 * 0.95).max(0.0);
                u += ((aq / TAU) * u_rep - girth - u_trunk) * w;
                v += (q.y * v_scale - q_out - v) * w;
            }
        // Relief follows the same surface mapping, so it runs along roots instead of ringing them.
        let theta = -u / u_rep * TAU;
        // Add craggy organic root-ridge micro-sculpting so roots never read as smooth Play-Doh cones!
        let root_ridge = if p.y < 1.35 && r_xz > trunk_r0 * 0.80 {
            let crag = (theta * 11.0 + v * 2.5).sin() * 0.55 + (theta * 5.0 - v * 3.5).cos() * 0.45;
            crag * disp_amp * 0.72 * (1.0 - (p.y / 1.35).clamp(0.0, 1.0))
        } else {
            0.0
        };
        let disp = if disp_amp > 0.0 && p.y > 0.01 {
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
        // Rugged diamond-fissured basal relief on Silver Birch (fades smoothly to smooth chalk-white above 1.55m!)
        let birch_basal_mul = if recipe.bark.style == BarkStyle::BirchLenticel {
            if p.y < 1.35 {
                3.0
            } else if p.y < 1.55 {
                3.0 - 2.0 * ((p.y - 1.35) / 0.20)
            } else {
                1.0
            }
        } else {
            1.0
        };
        let birch_diamond = if recipe.bark.style == BarkStyle::BirchLenticel && p.y < 1.55 {
            let fade = (1.0 - ((p.y - 1.25).max(0.0) / 0.30)).clamp(0.0, 1.0);
            let d_pat = (ang_raw * 7.0 + p.y * 6.2).sin() * (ang_raw * 11.0 - p.y * 7.8).cos();
            d_pat * disp_amp * 2.2 * fade
        } else {
            0.0
        };
        // Twisted gnarled axial fluted hollows on lower Olive trunk
        let olive_flute = if recipe.id == "olive_tree" && p.y < 2.8 {
            let fade = (1.0 - (p.y / 2.8).clamp(0.0, 1.0)).powf(0.8);
            (ang_raw * 3.0 + p.y * 1.35).sin() * 0.055 * trunk_r0 * fade
        } else {
            0.0
        };
        let position = p + n * (disp * disp_amp * birch_basal_mul + birch_diamond + olive_flute + root_ridge);
        let uv = Vec2::new(u, v);

        let h_frac = (p.y / total_h).clamp(0.0, 1.0);
        let noise_t = (ang_raw * 3.0 + p.y * 1.1).sin() * 0.10
            + (ang_raw * 7.0 - p.y * 2.3).cos() * 0.055
            + (ang_raw * 13.0 + p.y * 0.7).sin() * 0.03;
        let u_raw = (((h_frac + noise_t) - (upper_t - 0.14)) / 0.56).clamp(0.0, 1.0);
        let upper_blend = u_raw * u_raw * (3.0 - 2.0 * u_raw);
        let mut col = bark_base.lerp(bark_upper, upper_blend);
        if recipe.bark.style == BarkStyle::BirchLenticel {
            if p.y < 1.90 {
                let dark_f = (1.0 - (p.y / 1.90).clamp(0.0, 1.0)).powf(0.50);
                let crack = ((ang_raw * 9.0 + p.y * 5.8).sin() * (ang_raw * 14.0 - p.y * 9.2).cos() * 0.5 + 0.5).powf(1.6);
                let base_dark = Vec3::new(0.022, 0.020, 0.018).lerp(Vec3::new(0.10, 0.088, 0.076), crack * 0.48);
                col = col.lerp(base_dark, dark_f * 0.98);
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
        col = bark_crev.lerp(col, 0.35 + 0.65 * cav);
        if h_frac < 0.20 && recipe.bark.base_moss > 0.01 {
            let moss_h = (1.0 - (h_frac / 0.20).min(1.0)).powf(1.4);
            let moss_up = (n.y * 0.5 + 0.5).powf(1.5);
            let moss_amt = recipe.bark.base_moss * moss_h * (0.35 + 0.65 * moss_up);
            col = col.lerp(Vec3::new(0.14, 0.22, 0.08), moss_amt.clamp(0.0, 0.55));
        }

        let mut best_d = f32::INFINITY;
        let mut best_b0 = 0u16;
        let mut best_b1 = 0u16;
        let mut best_t = 0.0f32;
        let mut best_root = false;
        for c in caps {
            let (dc, tc) = cap_dist(p, c);
            if dc < best_d {
                best_d = dc;
                best_b0 = c.bone0;
                best_b1 = c.bone1;
                best_t = tc;
                best_root = c.is_root;
            }
        }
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
        let wind = if best_root { 0.0 } else { (h_frac * 0.55).clamp(0.0, 0.65) };
        let bones = if best_b0 == best_b1 {
            (best_b0, best_b0, 1.0)
        } else {
            (best_b0, best_b1, (1.0 - best_t * 0.45).clamp(0.55, 1.0))
        };
        Shaded { position, uv, color: col, wind, bones }
    };
    let shaded: Vec<Shaded> = (0..vcount).into_par_iter().map(shade).collect();
    for (vi, v) in shaded.into_iter().enumerate() {
        m.positions[vi] = v.position;
        m.uvs.push(v.uv);
        m.colors.push(v.color);
        m.wind_weights.push(v.wind);
        m.bone_ids.push(v.bones.0);
        m.bone_ids2.push(v.bones.1);
        m.bone_weights2.push(v.bones.2);
    }

    unfold(&mut m, &adj);

    // Fix cylindrical UV wrap seam per triangle (zero smeared back-wrap stripes!)
    let tri_cnt = m.indices.len() / 3;
    for ti in 0..tri_cnt {
        let i0 = m.indices[ti * 3] as usize;
        let i1 = m.indices[ti * 3 + 1] as usize;
        let i2 = m.indices[ti * 3 + 2] as usize;
        let u0 = m.uvs[i0].x;
        let u1 = m.uvs[i1].x;
        let u2 = m.uvs[i2].x;
        let umax = u0.max(u1).max(u2);
        let umin = u0.min(u1).min(u2);
        if umax - umin > u_rep * 0.5 {
            for slot in 0..3 {
                let vi = m.indices[ti * 3 + slot] as usize;
                if m.uvs[vi].x < umax - u_rep * 0.5 {
                    let nv = m.positions.len() as u32;
                    let p = m.positions[vi];
                    let n = m.normals[vi];
                    let uv = Vec2::new(m.uvs[vi].x + u_rep, m.uvs[vi].y);
                    let c = m.colors[vi];
                    let ww = m.wind_weights[vi];
                    let b0 = m.bone_ids[vi];
                    let b1 = m.bone_ids2[vi];
                    let bw = m.bone_weights2[vi];
                    m.positions.push(p);
                    m.normals.push(n);
                    m.uvs.push(uv);
                    m.colors.push(c);
                    m.wind_weights.push(ww);
                    m.mat_ids.push(0);
                    m.bone_ids.push(b0);
                    m.bone_ids2.push(b1);
                    m.bone_weights2.push(bw);
                    m.indices[ti * 3 + slot] = nv;
                }
            }
        }
    }

    Some(m)
}

/// Build a smooth watertight SDF Surface Nets union of the lower trunk, all
/// exposed roots, and primary `order == 1` bough collars attaching below `trunk_cut_y`.
pub fn build_hero_collar_sdf(graph: &PlantGraph, recipe: &SpeciesRecipe) -> Option<SdfUnionResult> {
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
    let trunk_r0 = t_rads[0].max(0.05);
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
    // Include low primary boughs below 3.6m in main base SDF; keep Italian Cypress tight on root flare so zero bulbous neck!
    let include_boughs = recipe.id != "italian_cypress"
        && lowest_bough_y.is_finite()
        && lowest_bough_y <= (trunk_r0 * 11.5).max(3.6);
    let mut max_fork_y = (trunk_r0 * 4.5).max(1.25);
    if recipe.id == "japanese_maple" || recipe.id == "olive_tree" {
        // Cover the entire primary crown bifurcation in ONE unified base SDF (zero mid-fork seam or shard!)
        max_fork_y = if lowest_bough_y.is_finite() {
            (lowest_bough_y + 2.2).max(4.0).min(trunk_top_y * 0.96)
        } else {
            3.8
        };
    } else if recipe.id == "italian_cypress" {
        // Keep Italian Cypress SDF tight strictly around root flare (kills bulbous goblet lower trunk!)
        max_fork_y = (trunk_r0 * 4.2).max(1.1);
    } else if recipe.id == "scots_pine" || recipe.id == "weeping_willow" {
        // Cover primary fork / BL camera top (~3.8m) in ONE single main SDF
        max_fork_y = 3.8;
    } else if recipe.id == "norway_spruce" {
        // Cover lower spruce whorls visible in BL so boughs blend organically into bole via SDF collars!
        max_fork_y = max_fork_y.max(3.6);
    } else if recipe.id == "silver_birch" {
        // Cover primary BL fork + basal charcoal diamond flare in one seamless SDF!
        max_fork_y = if lowest_bough_y.is_finite() {
            (lowest_bough_y + 1.25).clamp(3.6, 5.5)
        } else {
            3.6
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
    let whole_trunk_in_sdf = trunk_top_y <= 6.5 && recipe.id != "italian_cypress";
    let trunk_cut_y = if whole_trunk_in_sdf {
        // Union the ENTIRE decurrent trunk (english_oak, japanese_maple, olive_tree, weeping_willow)
        // so ZERO sawed-off tip cap or un-unioned fork seam ever appears!
        trunk_top_y + 0.50
    } else {
        max_fork_y
            .min(trunk_top_y * 0.92)
            .min(5.2)
            .max((trunk_r0 * 3.8).max(1.1))
    };
    if !whole_trunk_in_sdf && trunk_cut_y >= trunk_top_y - 0.15 {
        return None;
    }

    // Reserve a generous pad so every capsule's zero-crossing + blend zone sits strictly inside `bmin..bmax`
    let cap_extra_pad = (trunk_r0 * 0.9).clamp(0.18, 0.45);
    let mut caps: Vec<Cap> = Vec::with_capacity(64);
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
            a,
            b,
            ra: ra_c,
            rb: rb_c,
            k_blend,
            is_trunk,
            is_root,
            bone0,
            bone1,
            fade_b,
            bmin: a.min(b) - Vec3::splat(pad),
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
        let flare0 = if recipe.id == "silver_birch" {
            1.0 + 0.52 * (-f0 * 7.5).exp()
        } else {
            1.0 + recipe.growth.root_flare * 0.22 * (-f0 * 9.0).exp()
        };
        let flare1 = if recipe.id == "silver_birch" {
            1.0 + 0.52 * (-f1 * 7.5).exp()
        } else {
            1.0 + recipe.growth.root_flare * 0.22 * (-f1 * 9.0).exp()
        };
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
        let r0 = rrads[0].max(0.03);
        let k_root = if recipe.id == "weeping_willow" {
            (r0 * 0.78).clamp(0.08, (trunk_r0 * 0.46).max(0.12))
        } else {
            (r0 * 1.15).clamp(0.10, (trunk_r0 * 0.72).max(0.16))
        };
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

    // 3. Basal collars of primary boughs attaching to trunk 0 below `trunk_cut_y - 0.15` (skip on italian_cypress)
    let mut unioned_bough_stubs: HashMap<usize, f32> = HashMap::new();
    for i in 1..graph.branches.len() {
        if recipe.id == "italian_cypress" {
            break;
        }
        if graph.branches.parent[i] != Some(BranchId(0)) {
            // Also union major rear `order == 2` limbs on olive_tree attaching below `trunk_cut_y` (kills BL rear pipe cuts!)
            let is_olive_sec = recipe.id == "olive_tree"
                && graph.branches.order[i] == 2
                && graph.branches.radii(BranchId(i as u32)).first().copied().unwrap_or(0.0) >= 0.045
                && graph.branches.points(BranchId(i as u32)).first().is_some_and(|p| p.y <= trunk_cut_y - 0.10);
            if !is_olive_sec {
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
        let r0 = brads[0].max(0.015);
        // Extend stub cleanly PAST trunk radius so SDF collar fillet emerges organically (zero buried cylinder cut!)
        let stub_target = (trunk_r0 + r0 * 5.2).clamp(0.65, 1.85);
        let cb = graph
            .skeleton
            .branch_bone_chains
            .get(i)
            .and_then(|ch| ch.first().map(|x| x.1))
            .or_else(|| graph.branches.bone_id.get(i).copied())
            .unwrap_or(sylva_core::BoneId(0));
        let cb_id = if cb.is_valid() { cb.0 } else { 0 };
        let k_bough = if recipe.id == "japanese_maple" {
            // Smooth natural anatomical crotch ridge (avoids pinched dark crease or bloated webbing)
            (r0 * 1.18 + trunk_r0 * 0.11).clamp(0.085, 0.165)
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
    // so hero BL/BR forks on maple, olive, oak, willow, and birch have seamless SDF collars!
    if matches!(
        recipe.id.as_str(),
        "japanese_maple" | "olive_tree" | "english_oak" | "weeping_willow" | "silver_birch"
    ) {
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
            let r0 = brads[0].max(0.014);
            let stub_target_2 = (r0 * 4.0).clamp(0.32, 0.85);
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
    )?;

    // Optional compact secondary local fork SDF for `silver_birch`, `scots_pine`, and `norway_spruce`
    // (Japanese Maple now uses ONE unified base SDF -> zero overlapping seam fold!)
    let mut fork_y_range: Option<(f32, f32)> = None;
    let is_birch_fork = recipe.id == "silver_birch";
    let is_pine_fork = recipe.id == "scots_pine";
    let is_spruce_fork = recipe.id == "norway_spruce";
    if ((is_birch_fork || is_pine_fork) && lowest_bough_y.is_finite()) || is_spruce_fork {
        let (y_lo, y_hi, max_boughs) = if is_spruce_fork {
            (total_h * 0.36, total_h * 0.72, 18usize)
        } else if is_pine_fork {
            (lowest_bough_y - 0.4, lowest_bough_y + 7.5, 18usize)
        } else {
            (lowest_bough_y - 0.55, lowest_bough_y + 4.4, 12usize)
        };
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
                    fcaps.push(Cap { a, b, ra, rb, k_blend, is_trunk, is_root: false, bone0, bone1, fade_b, bmin: a.min(b) - Vec3::splat(pad), bmax: a.max(b) + Vec3::splat(pad) });
                };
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
                    let r0 = brads[0].max(0.025);
                    let stub_target = (r0 * 5.2).clamp(0.55, 1.35);
                    let cb = graph
                        .skeleton
                        .branch_bone_chains
                        .get(bi)
                        .and_then(|ch| ch.first().map(|x| x.1))
                        .or_else(|| graph.branches.bone_id.get(bi).copied())
                        .unwrap_or(sylva_core::BoneId(0));
                    let cb_id = if cb.is_valid() { cb.0 } else { 0 };
                    let k_bough = if is_birch_fork {
                        (r0 * 2.45).clamp(0.14, 0.30)
                    } else if is_pine_fork {
                        (r0 * 2.10).clamp(0.10, 0.26)
                    } else {
                        (r0 * 1.85).clamp(0.11, 0.24)
                    };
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
                let f_dx = if is_pine_fork { 0.036 } else { 0.028 };
                if !f_stubs.is_empty() {
                    // For Scots Pine (and Birch), also union `order == 2` limbs attaching inside `stub_target`
                    // so lower-center orange limbs have seamless SDF collars (fixes AF #2 on scots_pine BR!).
                    if is_pine_fork || is_birch_fork {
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
                            let r0 = brads[0].max(0.015);
                            let stub2 = (r0 * 4.2).clamp(0.32, 0.90);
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
                    if let Some(fmesh) = voxelize_caps(&fcaps, graph, recipe, trunk_r0, total_h, f_dx, Some(fy1), Some(fy0), false) {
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
    })
}
