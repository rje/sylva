//! Double-reflection Bishop (Rotation-Minimizing Frame) generalized-cylinder sweeper
//! with harmonic root buttress flaring, branch-collar junction swelling, seamless
//! longitudinal bark UVs, procedural macro bark displacement, and parallel `rayon` assembly.

use crate::wrap::{BranchWrap, Wrapped};
use crate::noise::{bark_cyl_displacement, corky_base, corky_color, flaking, plate_color, plate_depth, streaked, thick_plates};
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use std::f32::consts::TAU;
use sylva_core::wind::WindTable;
use sylva_core::{BarkStyle, BranchId, BranchRole, MeshData, PlantGraph, SpeciesRecipe};

/// Compute twist-free Rotation-Minimizing Frames along a polyline using the
/// double-reflection method of Wang et al. (2008).
pub fn compute_rmf_frames(points: &[Vec3], up_hint: Vec3) -> Vec<(Vec3, Vec3, Vec3)> {
    let n = points.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        let t = Vec3::Y;
        let r = up_hint.cross(t).normalize_or(Vec3::X);
        let s = t.cross(r).normalize_or(Vec3::Z);
        return vec![(t, r, s)];
    }

    let mut tangents = Vec::with_capacity(n);
    for i in 0..n {
        let t = if i == 0 {
            points[1] - points[0]
        } else if i == n - 1 {
            points[n - 1] - points[n - 2]
        } else {
            points[i + 1] - points[i - 1]
        };
        tangents.push(t.normalize_or(Vec3::Y));
    }

    let mut frames = Vec::with_capacity(n);
    let t0 = tangents[0];
    let mut ref_u = up_hint;
    if ref_u.dot(t0).abs() > 0.92 {
        ref_u = if t0.x.abs() < 0.8 { Vec3::X } else { Vec3::Z };
    }
    let r0 = (ref_u - t0 * ref_u.dot(t0)).normalize_or(Vec3::X);
    let s0 = t0.cross(r0).normalize_or(Vec3::Z);
    frames.push((t0, r0, s0));

    for i in 0..(n - 1) {
        let (ti, ri, _) = frames[i];
        let v1 = points[i + 1] - points[i];
        let c1 = v1.length_squared();
        let (rl, tl) = if c1 > 1e-8 {
            (
                ri - v1 * (2.0 / c1 * v1.dot(ri)),
                ti - v1 * (2.0 / c1 * v1.dot(ti)),
            )
        } else {
            (ri, ti)
        };
        let t_next = tangents[i + 1];
        let v2 = t_next - tl;
        let c2 = v2.length_squared();
        let r_next = if c2 > 1e-8 {
            (rl - v2 * (2.0 / c2 * v2.dot(rl))).normalize_or(rl)
        } else {
            rl.normalize_or(ri)
        };
        let s_next = t_next.cross(r_next).normalize_or(Vec3::Z);
        frames.push((t_next, r_next, s_next));
    }
    frames
}

/// Resample a branch's path along the smooth curve of `curve_at`.
pub(crate) fn resample_curve(pts: &[Vec3], rads: &[f32], subdiv: usize) -> (Vec<Vec3>, Vec<f32>, Vec<f32>) {
    let (mut out_p, mut out_r, mut out_s) = (Vec::new(), Vec::new(), Vec::new());
    let mut push = |p: Vec3, r: f32| {
        let s = out_p.last().map_or(0.0, |&q: &Vec3| p.distance(q)) + out_s.last().copied().unwrap_or(0.0);
        out_p.push(p);
        out_r.push(r.max(0.002));
        out_s.push(s);
    };
    for i in 0..pts.len().saturating_sub(1) {
        let at = |t: f32| sylva_core::ir::curve_at(pts, i, t).0;
        // Enough steps that the straight pieces stay well inside the branch, however thin it is.
        let bow = [0.25, 0.5, 0.75].map(|t| at(t).distance(pts[i].lerp(pts[i + 1], t))).into_iter().fold(0.0, f32::max);
        let steps = subdiv.max((bow / (rads[i + 1].max(0.002) * 0.3)).sqrt().ceil() as usize).max(1);
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            push(at(t), rads[i] + (rads[i + 1] - rads[i]) * t);
        }
    }
    if let (Some(&p), Some(&r)) = (pts.last(), rads.last()) {
        push(p, r);
    }
    (out_p, out_r, out_s)
}

/// Where a branch has room for the feet of others: its middle, and how far from there its bark is sure to reach.
struct Core {
    pts: Vec<Vec3>,
    room: Vec<f32>,
    /// Distance along the branch.
    along: Vec<f32>,
}

impl Core {
    /// Worked out from the plan alone, for the parts that are sculpted with the trunk. `furrow` is the depth of its bark.
    fn planned(graph: &PlantGraph, id: BranchId, furrow: f32) -> Self {
        let (mut pts, rads, along) = resample_curve(graph.branches.points(id), graph.branches.radii(id), 4);
        ease_kinks(&mut pts, &rads);
        let room = rads.iter().map(|&r| (r * 0.76 - furrow * ((r - 0.04) / 0.04).clamp(0.0, 1.0)).max(r * 0.35)).collect();
        Self { pts, room, along }
    }

    /// Measured on finished rings of bark, `stride` points each, which lie at `along` on the branch.
    fn drawn(rings: &[Vec3], stride: usize, along: Vec<f32>) -> Self {
        let sides = stride - 1;
        let mut out = Self { pts: Vec::new(), room: Vec::new(), along };
        for ring in rings.chunks_exact(stride) {
            let middle = ring[..sides].iter().sum::<Vec3>() / sides as f32;
            let flat = |k: usize| {
                let d = ring[k + 1] - ring[k];
                let u = ((middle - ring[k]).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
                middle.distance(ring[k] + d * u)
            };
            out.room.push((0..sides).map(flat).fold(f32::MAX, f32::min) * 0.85);
            out.pts.push(middle);
        }
        out
    }

    /// How far along the branch the point nearest to `pos` lies.
    fn place(&self, pos: Vec3) -> f32 {
        let mut best = (f32::MAX, 0.0);
        for k in 0..self.pts.len() - 1 {
            let (a, d) = (self.pts[k], self.pts[k + 1] - self.pts[k]);
            let u = ((pos - a).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
            let gap = pos.distance_squared(a + d * u);
            if gap < best.0 {
                best = (gap, self.along[k] + (self.along[k + 1] - self.along[k]) * u);
            }
        }
        best.1
    }

    fn covers(&self, s: f32) -> bool {
        self.along.first().is_some_and(|&a| a <= s) && self.along.last().is_some_and(|&b| s <= b)
    }

    /// Nearest point to `pos` no further than `reach` from `s` along the branch: middle, direction and room.
    fn near(&self, s: f32, reach: f32, pos: Vec3) -> (Vec3, Vec3, f32) {
        let mut best = (f32::MAX, self.pts[0], Vec3::Y, self.room[0]);
        for k in 0..self.pts.len() - 1 {
            if self.along[k + 1] < s - reach || self.along[k] > s + reach {
                continue;
            }
            let (a, d) = (self.pts[k], self.pts[k + 1] - self.pts[k]);
            let u = ((pos - a).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
            let gap = pos.distance_squared(a + d * u);
            if gap < best.0 {
                best = (gap, a + d * u, d.normalize_or(Vec3::Y), self.room[k] + (self.room[k + 1] - self.room[k]) * u);
            }
        }
        (best.1, best.2, best.3)
    }
}

/// Whether a point of a branch's foot is where it may be: past the parent's middle it has to stay inside the parent's bark, and
/// in front of that the foot widens no faster than the parent's side falls away. Where the parent bends, its middle is taken
/// at the joint (`foot`, and the way the branch leaves there) as well as beside the point.
fn seated(parent: &Core, s: f32, reach: f32, out: Vec3, (foot, away): (Vec3, Vec3), pos: Vec3) -> bool {
    let (axis, tan, room) = parent.near(s, reach, pos);
    let flat = pos - axis - tan * (pos - axis).dot(tan);
    let ahead = (out - tan * out.dot(tan)).normalize_or(out);
    let x = flat.dot(ahead).min((pos - foot).dot(away)).max(0.0);
    (flat - ahead * x).length() <= room + 0.5 * x
}

/// The share of its size at which a ring of bark round `middle` is seated in the parent. Whole rings shrink, so none can fold.
fn fit(ring: &[Vec3], middle: Vec3, ok: impl Fn(Vec3) -> bool) -> f32 {
    let mut k = 1.0f32;
    for &p in ring {
        if ok(middle + (p - middle) * k) {
            continue;
        }
        let (mut lo, mut hi) = (0.0, k);
        for _ in 0..8 {
            let mid = 0.5 * (lo + hi);
            if ok(middle + (p - middle) * mid) { lo = mid } else { hi = mid }
        }
        k = lo;
    }
    k.max(0.12)
}

/// Rounds corners that are sharper than the branch is thick, whose rings would cross on the inner side.
/// Points stay within the bark that was there, so whatever grows on it keeps its hold.
fn ease_kinks(pts: &mut [Vec3], rads: &[f32]) {
    let was = pts.to_vec();
    for _ in 0..6 {
        let tangent = |p: &[Vec3], k: usize| (p[(k + 1).min(p.len() - 1)] - p[k.saturating_sub(1)]).normalize_or(Vec3::Y);
        let tight: Vec<usize> = (1..pts.len() - 1)
            .filter(|&k| [k - 1, k].iter().any(|&j| tangent(pts, j).distance(tangent(pts, j + 1)) * rads[k] * 1.6 > pts[j].distance(pts[j + 1])))
            .collect();
        if tight.is_empty() {
            break;
        }
        let now = pts.to_vec();
        for k in tight {
            let eased = now[k].lerp((now[k - 1] + now[k + 1]) * 0.5, 0.6);
            pts[k] = was[k] + (eased - was[k]).clamp_length_max(rads[k] * 0.6);
        }
    }
}

/// Where a limb bends more tightly than it is thick, its rings cross on the inside of the bend and the bark there
/// turns inside out. Moves such rings toward their neighbours until none do. Updates the normals.
fn ease_crossed_rings(m: &mut MeshData, base: usize, stride: usize, rings: usize) {
    let folded = |m: &MeshData| -> Vec<[u32; 3]> {
        let own = |t: &&[u32; 3]| t.iter().all(|&v| (base..base + rings * stride).contains(&(v as usize)));
        let back = |t: &&[u32; 3]| {
            let [a, b, c] = t.map(|v| m.positions[v as usize]);
            (b - a).cross(c - a).dot(t.iter().map(|&v| m.normals[v as usize]).sum()) < 0.0
        };
        m.indices.as_chunks::<3>().0.iter().filter(own).filter(back).copied().collect()
    };
    m.recompute_normals();
    for _ in 0..24 {
        let mut crossed: Vec<usize> = folded(m)
            .iter()
            .flat_map(|t| t.map(|v| (v as usize - base) / stride))
            .filter(|&r| r > 0 && r + 1 < rings)
            .collect();
        crossed.sort_unstable();
        crossed.dedup();
        if crossed.is_empty() {
            return;
        }
        for r in crossed {
            for v in base + r * stride..base + (r + 1) * stride {
                let mean = (m.positions[v - stride] + m.positions[v + stride]) * 0.5;
                m.positions[v] = m.positions[v].lerp(mean, 0.5);
            }
        }
        m.recompute_normals();
    }
    // What is left folds however often it is smoothed: it becomes a crease, if that helps. Across a very thick limb it may not.
    let (before, as_smoothed) = (folded(m).len(), (m.positions.clone(), m.normals.clone()));
    let sides = stride - 1;
    let mut loops: Vec<Vec3> = (0..rings * sides).map(|j| m.positions[base + j / sides * stride + j % sides]).collect();
    let middle: Vec<Vec3> = loops.chunks_exact(sides).map(|l| l.iter().sum::<Vec3>() / sides as f32).collect();
    crate::parts::uncross(&mut loops, &middle);
    let core: Vec<Vec3> = loops.iter().enumerate().map(|(j, p)| middle[j / sides].lerp(*p, 0.04)).collect();
    crate::parts::unfold(&mut loops, &core, sides, [middle[0], middle[rings - 1]], [0.85, 0.3]);
    for r in 0..rings {
        for k in 0..stride {
            m.positions[base + r * stride + k] = loops[r * sides + k % sides];
        }
    }
    m.recompute_normals();
    if folded(m).len() >= before {
        (m.positions, m.normals) = as_smoothed;
    }
}

pub fn build_skeleton_mesh(graph: &PlantGraph, recipe: &SpeciesRecipe, wind: &WindTable, draft: bool) -> MeshData {
    let bcount = graph.branches.len();
    if bcount == 0 {
        return MeshData::default();
    }

    // Collect attachment points + exit directions on parent branches for localized directional fork collar swelling
    // + collect root azimuths of trunk 0 so buttress flutes phase-lock seamlessly into every root!
    let mut fork_bumps: Vec<Vec<(f32, f32, Vec3)>> = vec![Vec::new(); bcount];
    let mut root_azimuths: Vec<f32> = Vec::new();
    for i in 0..bcount {
        if let Some(p) = graph.branches.parent[i] {
            let role = graph.branches.role[i];
            if role == BranchRole::Bough || role == BranchRole::Branch {
                let cpts = graph.branches.points(BranchId(i as u32));
                let cr = graph.branches.radii(BranchId(i as u32)).first().copied().unwrap_or(0.02);
                let exit_dir = if cpts.len() >= 2 {
                    (cpts[1] - cpts[0]).normalize_or(Vec3::X)
                } else {
                    Vec3::X
                };
                fork_bumps[p.0 as usize].push((graph.branches.parent_t[i], cr, exit_dir));
            } else if role == BranchRole::Root && p.0 == 0 {
                let cpts = graph.branches.points(BranchId(i as u32));
                if let Some(far) = cpts.get(cpts.len().saturating_sub(1).min(4)) {
                    root_azimuths.push(far.z.atan2(far.x));
                }
            }
        }
    }

    let seed = (graph.species_seed & 0xFFFF_FFFF) as u32;
    let total_h = graph.height().max(1.0);
    let spine_n = graph
        .skeleton
        .names
        .iter()
        .filter(|nm| nm.as_str() == "Root" || nm.starts_with("Trunk_"))
        .count()
        .max(1);

    let wraps: Vec<BranchWrap> = (0..bcount).into_par_iter().map(|i| BranchWrap::new(graph, BranchId(i as u32), recipe.bark.tile)).collect();
    let sdf_union = if !draft {
        crate::collar_sdf::build_hero_collar_sdf(graph, recipe, &wraps, wind)
    } else {
        None
    };

    let mut is_parent = vec![false; bcount];
    graph.branches.parent.iter().flatten().for_each(|p| is_parent[p.0 as usize] = true);
    // Each branch's middle: first as planned, then, once it is built, as drawn.
    let mut cores: Vec<Vec<Core>> = (0..bcount)
        .into_par_iter()
        .map(|i| {
            let id = BranchId(i as u32);
            let furrow = recipe.bark.displacement_amp * 2.15;
            if is_parent[i] && graph.branches.points(id).len() > 1 { vec![Core::planned(graph, id, furrow)] } else { Vec::new() }
        })
        .collect();
    let mut depth = vec![0usize; bcount];
    for i in 0..bcount {
        depth[i] = graph.branches.parent[i].map_or(0, |p| depth[p.0 as usize] + 1);
    }

    let build = |i: usize, cores: &[Vec<Core>]| -> (MeshData, Vec<Core>) {
            if graph.branches.severed.get(i).copied().unwrap_or(false) {
                return (MeshData::default(), Vec::new());
            }
            let bid = BranchId(i as u32);
            let raw_pts = graph.branches.points(bid);
            let raw_rads = graph.branches.radii(bid);
            if raw_pts.len() < 2 {
                return (MeshData::default(), Vec::new());
            }
            let role = graph.branches.role[i];
            let order = graph.branches.order[i];
            let is_trunk = role == BranchRole::Trunk;
            let is_root = role == BranchRole::Root;
            let is_whip = role == BranchRole::Whip;

            // Roots are seamlessly sculpted into the local SDF Surface Nets union when active!
            if sdf_union.is_some() && is_root {
                return (MeshData::default(), Vec::new());
            }
            // Trim trunk 0 and primary boughs to start cleanly recessed inside the SDF union sleeve(s)!
            let slice_y = |pts_in: &[Vec3], rads_in: &[f32], y_lo: f32, y_hi: f32| -> (Vec<Vec3>, Vec<f32>) {
                let mut sp: Vec<Vec3> = Vec::with_capacity(pts_in.len());
                let mut sr: Vec<f32> = Vec::with_capacity(rads_in.len());
                for s in 0..(pts_in.len() - 1) {
                    let p0 = pts_in[s];
                    let p1 = pts_in[s + 1];
                    if p1.y < y_lo || p0.y > y_hi {
                        continue;
                    }
                    let dy = (p1.y - p0.y).max(1e-4);
                    let t0 = ((y_lo - p0.y) / dy).clamp(0.0, 1.0);
                    let t1 = ((y_hi - p0.y) / dy).clamp(0.0, 1.0);
                    if t1 <= t0 + 1e-4 {
                        continue;
                    }
                    let pa = p0.lerp(p1, t0);
                    let ra = rads_in[s] + (rads_in[s + 1] - rads_in[s]) * t0;
                    if sp.is_empty() || (*sp.last().unwrap() - pa).length() > 1e-4 {
                        sp.push(pa);
                        sr.push(ra);
                    }
                    let pb = p0.lerp(p1, t1);
                    let rb = rads_in[s] + (rads_in[s + 1] - rads_in[s]) * t1;
                    if (*sp.last().unwrap() - pb).length() > 1e-4 {
                        sp.push(pb);
                        sr.push(rb);
                    }
                }
                (sp, sr)
            };

            let mut sdf_trimmed = false;
            let mut spans: Vec<(Vec<Vec3>, Vec<f32>)> = Vec::with_capacity(2);
            if let Some(ref sdf) = sdf_union {
                if is_trunk {
                    let cut_y = (sdf.trunk_cut_y - 0.08).max(raw_pts[0].y);
                    // At the top a trunk can bend over and carry on downwards as a limb, so its end is not its highest point.
                    let top_y = raw_pts.iter().fold(f32::MIN, |top, p| top.max(p.y)) + 1.0;
                    if let Some((fy0, fy1)) = sdf.fork_y_range {
                        let (p_lo, r_lo) = slice_y(raw_pts, raw_rads, cut_y, fy0 + 0.08);
                        if p_lo.len() >= 2 {
                            spans.push((p_lo, r_lo));
                        }
                        let (p_hi, r_hi) = slice_y(raw_pts, raw_rads, fy1 - 0.08, top_y);
                        if p_hi.len() >= 2 {
                            spans.push((p_hi, r_hi));
                        }
                    } else {
                        let (p_hi, r_hi) = slice_y(raw_pts, raw_rads, cut_y, top_y);
                        if p_hi.len() >= 2 {
                            spans.push((p_hi, r_hi));
                        }
                    }
                    if spans.is_empty() {
                        return (MeshData::default(), Vec::new());
                    }
                    sdf_trimmed = true;
                } else if let Some(&stub_s) = sdf.unioned_bough_stubs.get(&i) {
                    let cut_s = (stub_s - 0.08).max(0.0);
                    let mut tp = Vec::with_capacity(raw_pts.len());
                    let mut tr = Vec::with_capacity(raw_rads.len());
                    let mut acc = 0.0f32;
                    let mut started = false;
                    for s in 0..(raw_pts.len() - 1) {
                        let p0 = raw_pts[s];
                        let p1 = raw_pts[s + 1];
                        let seg = (p1 - p0).length();
                        if !started && acc + seg >= cut_s {
                            let tt = ((cut_s - acc) / seg.max(1e-4)).clamp(0.0, 1.0);
                            tp.push(p0.lerp(p1, tt));
                            tr.push(raw_rads[s] + (raw_rads[s + 1] - raw_rads[s]) * tt);
                            started = true;
                        }
                        acc += seg;
                        if started {
                            tp.push(p1);
                            tr.push(raw_rads[s + 1]);
                        }
                    }
                    if tp.len() >= 2 {
                        sdf_trimmed = true;
                        spans.push((tp, tr));
                    } else {
                        return (MeshData::default(), Vec::new());
                    }
                } else {
                    spans.push((raw_pts.to_vec(), raw_rads.to_vec()));
                }
            } else {
                spans.push((raw_pts.to_vec(), raw_rads.to_vec()));
            }

            let mut out_branch = MeshData::default();
            let mut drawn: Vec<Core> = Vec::new();
            for (span_pts_v, span_rads_v) in &spans {
            let (pts, rads): (&[Vec3], &[f32]) = (span_pts_v.as_slice(), span_rads_v.as_slice());

            let (mut subdiv, sides) = if draft {
                match role {
                    BranchRole::Trunk => (2, 12),
                    BranchRole::Bough => (1, 8),
                    BranchRole::Whip => (1, 4),
                    _ => (1, 5),
                }
            } else {
                let r_max = raw_rads.first().copied().unwrap_or(0.02);
                let order_i = graph.branches.order.get(i).copied().unwrap_or(1);
                match role {
                    // Thick plates need a few sides each; the thin top of the trunk has none.
                    BranchRole::Trunk if recipe.bark.style == BarkStyle::ScotsPinePlated && rads[0] > r_max * 0.6 => (3, 56),
                    BranchRole::Trunk => (3, 24),
                    BranchRole::Bough => (4, 14),
                    BranchRole::Root => (3, 12),
                    BranchRole::Branch if order_i >= 3 || r_max < 0.035 => (1, 5),
                    BranchRole::Branch => (2, 7),
                    BranchRole::Whip => (2, 4),
                    BranchRole::Deadwood => (2, 9),
                    _ => (1, 5),
                }
            };
            // Circumference-matched axial subdivision across Trunk, Bough, Branch & Root (balanced Nanite density!)
            if !draft && !is_whip && pts.len() >= 2 && !(role == BranchRole::Branch && raw_rads.first().copied().unwrap_or(0.02) < 0.035) {
                let seg_len = (pts[1] - pts[0]).length();
                let avg_r = (rads[0] + rads[rads.len() - 1]) * 0.5;
                let mult = if is_trunk { 0.90 } else { 1.85 };
                let max_sub = if is_trunk { 64 } else { 8 };
                let target_edge = (TAU * avg_r / sides as f32 * mult).clamp(0.04, 0.16);
                subdiv = subdiv.max(((seg_len / target_edge).ceil() as usize).clamp(2, max_sub));
            }

            let host = graph.branches.parent[i].filter(|_| !sdf_trimmed && !is_trunk && !is_root).and_then(|p| {
                let (t, known) = (graph.branches.parent_t[i], &cores[p.0 as usize]);
                let (foot, axis, thick) = graph.branches.sample(p, t);
                let at = known.first()?.place(foot);
                let core = known[1..].iter().find(|c| c.covers(at)).unwrap_or(&known[0]);
                // Which side it leaves on shows best where it comes clear of its parent.
                let clear = pts.iter().find(|q| core.near(at, thick * 4.0, **q).0.distance(**q) > thick).unwrap_or(&pts[pts.len() - 1]);
                let out = (*clear - pts[0]).normalize_or(Vec3::X);
                let away = (out - axis * out.dot(axis)).normalize_or(out);
                Some((core, at, out, thick * 4.0, (foot, away)))
            });
            // Smooth single-point recessed collar root inside parent (eliminates artificial p_neck S-bend kink!)
            let mut hidden_root: Option<(Vec3, f32)> = None;
            let mut fillet_applied = false;
            let mut parent_tan_opt: Option<Vec3> = None;
            let mut parent_out_n_opt: Option<Vec3> = None;
            let mut collar_len = 0.0f32;
            // Where the branch comes out of its parent's bark: the collar swells from there, not from the pith.
            let mut collar_from = 0.0f32;
            if !sdf_trimmed
                && !is_trunk
                && !is_root
                && !is_whip
                && !graph.branches.dead[i]
                && pts.len() >= 2
                && let Some(pid) = graph.branches.parent[i]
                && (pid.0 as usize) < bcount
            {
                let (pith, ptan, prad) =
                    graph.branches.sample(pid, graph.branches.parent_t[i]);
                let r0 = rads[0].max(0.004);
                // The bark that is there to hide in can be thinner than planned, most of all near a tip.
                let deep = host.map_or(prad, |(core, at, _, near, _)| prad.min(core.near(at, near, pts[0]).2 * 1.3));
                let out_dir = (pts[1] - pts[0]).normalize_or(Vec3::X);
                let p_out_n = (out_dir - ptan * out_dir.dot(ptan)).normalize_or(out_dir);
                parent_tan_opt = Some(ptan);
                parent_out_n_opt = Some(p_out_n);
                let is_acute = out_dir.dot(ptan).abs() > 0.72 || recipe.collar.acute;
                collar_len = (r0 * if is_acute { 2.0 } else { 4.5 }).min(prad * 2.6).max(0.06);
                let p_root = pts[0]
                    - out_dir * (deep * if is_acute { 0.30 } else { 0.55 }).min(r0 * 1.65)
                    - ptan * (deep * if is_acute { 0.14 } else { 0.28 }).min(r0 * 0.90);
                // Where the parent is pinched, a foot of full length would come out on its other side.
                let p_root = host.map_or(p_root, |(core, at, out, near, foot)| {
                    let back = |k: f32| pts[0].lerp(p_root, k);
                    [1.0, 0.75, 0.55, 0.4].into_iter().map(back).find(|&p| seated(core, at, near, out, foot, p)).unwrap_or(back(0.3))
                });
                let r_root = if is_acute {
                    (r0 * 1.12).min(prad * 0.94).max(r0 * 1.04)
                } else {
                    (r0 * 1.82).min(prad * 0.98).max(r0 * 1.38)
                };
                hidden_root = Some((p_root, r_root));
                fillet_applied = true;
                if graph.branches.role[pid.0 as usize] == BranchRole::Trunk && !is_acute {
                    let off = |p: Vec3| ((p - pith) - ptan * (p - pith).dot(ptan)).length();
                    let mut s = p_root.distance(pts[0]);
                    let mut k = 0;
                    while k + 1 < pts.len() && off(pts[k + 1]) < prad {
                        s += pts[k].distance(pts[k + 1]);
                        k += 1;
                    }
                    if k + 1 < pts.len() {
                        let (a, b) = (off(pts[k]), off(pts[k + 1]));
                        collar_from = s + pts[k].distance(pts[k + 1]) * ((prad - a) / (b - a).max(1e-4)).clamp(0.0, 1.0);
                        collar_len = collar_from + (r0 * 3.5).max(0.05);
                    }
                }
            }
            // 1 at the parent's bark, 0 where the collar ends.
            let in_collar = move |s: f32| 1.0 - ((s - collar_from) / (collar_len - collar_from).max(1e-4)).clamp(0.0, 1.0);
            // The bark keeps its parent's look for longer than the swelling lasts: 1 at the parent, 0 where it is all its own.
            let of_parent = move |s: f32| {
                let own = if fillet_applied { ((s - collar_from) / ((collar_len - collar_from) * 2.5).max(1e-4)).clamp(0.0, 1.0) } else { 1.0 };
                1.0 - own * own * (3.0 - 2.0 * own)
            };

            let (mut raw_rp, mut raw_rr, mut raw_rs) = resample_curve(pts, rads, subdiv);
            if let Some((p, r)) = hidden_root {
                // A straight lead-in, so that the part inside the parent does not bend the visible branch.
                let len = p.distance(pts[0]);
                let lead = |k: usize| k as f32 / subdiv as f32;
                raw_rs.iter_mut().for_each(|s| *s += len);
                raw_rp.splice(0..0, (0..subdiv).map(|k| p.lerp(pts[0], lead(k))));
                raw_rr.splice(0..0, (0..subdiv).map(|k| r + (rads[0] - r) * lead(k)));
                raw_rs.splice(0..0, (0..subdiv).map(|k| len * lead(k)));
            }
            // Collapse pinch rings closer than min_step so zero 0.0004m sliver triangles enter Nanite clustering!
            let mut r_pts: Vec<Vec3> = Vec::with_capacity(raw_rp.len());
            let mut r_rads: Vec<f32> = Vec::with_capacity(raw_rr.len());
            let mut r_s: Vec<f32> = Vec::with_capacity(raw_rs.len());
            if !raw_rp.is_empty() {
                r_pts.push(raw_rp[0]);
                r_rads.push(raw_rr[0]);
                r_s.push(raw_rs[0]);
                for k in 1..(raw_rp.len() - 1) {
                    let min_step = (raw_rr[k] * 0.30).clamp(0.012, 0.09);
                    let last = *r_pts.last().unwrap();
                    // Leaving a point out must not cut a corner, or what grows there loses its hold.
                    let ahead = raw_rp[k + 1] - last;
                    let along = ((raw_rp[k] - last).dot(ahead) / ahead.length_squared().max(1e-12)).clamp(0.0, 1.0);
                    let bend = raw_rp[k].distance(last + ahead * along);
                    let apart = (raw_rp[k] - last).length();
                    if apart >= min_step || (bend > raw_rr[k] * 0.25 && apart > 0.002) {
                        r_pts.push(raw_rp[k]);
                        r_rads.push(raw_rr[k]);
                        r_s.push(raw_rs[k]);
                    }
                }
                if raw_rp.len() > 1 {
                    let last_p = *raw_rp.last().unwrap();
                    if r_pts.len() == 1 || (last_p - *r_pts.last().unwrap()).length() >= 0.004 {
                        r_pts.push(last_p);
                        r_rads.push(*raw_rr.last().unwrap());
                        r_s.push(*raw_rs.last().unwrap());
                    }
                }
            }
            if r_pts.len() < 2 {
                continue;
            }
            if !is_trunk {
                ease_kinks(&mut r_pts, &r_rads);
            }
            let up_hint = if is_trunk {
                Vec3::X
            } else {
                graph.branches.up_hints(bid).first().copied().unwrap_or(Vec3::Z)
            };
            // Tangents come from the rings; which way round the bark starts comes from the branch's wrap.
            let wrap = &wraps[i];
            let placed: Vec<(Vec3, Vec3, Wrapped)> = compute_rmf_frames(&r_pts, up_hint).iter().zip(&r_pts).map(|(f, p)| wrap.ring(*p, f.0)).collect();
            let frames: Vec<(Vec3, Vec3, Vec3)> = placed.iter().map(|(r, s, _)| (r.cross(*s), *r, *s)).collect();
            let total_s = r_s.last().copied().unwrap_or(1.0).max(0.01);
            // Where others leave it, as distances along the branch: counted in points, or in height, a bend would shift them.
            let bumps: Vec<(f32, f32, Vec3)> = fork_bumps[i].iter().map(|&(t, r, out)| (wrap.along_at(graph.branches.sample(bid, t).0), r, out)).collect();
            let mut m = MeshData::default();
            // Taper continuing RMF bough entry gently inside SDF collar sleeve (eliminates triangular crotch flap!)
            let is_bough_sdf_trim = sdf_trimmed && !is_trunk;
            let ring_stride = sides + 1;
            let base_v = m.positions.len();

            let bark_base = Vec3::from_array(recipe.bark.base_color);
            let bark_crev = Vec3::from_array(recipe.bark.crevice_color);
            let bark_upper = Vec3::from_array(recipe.bark.upper_color);
            let upper_t = recipe.bark.upper_transition_t;
    let trunk_r0 = graph.branches.radii(BranchId(0)).first().copied().unwrap_or(0.05).max(0.05);
            let disp_amp = if draft {
                0.0
            } else {
                recipe.bark.displacement_amp * match role {
                    BranchRole::Trunk => 1.0,
                    BranchRole::Bough | BranchRole::Root => 0.72,
                    BranchRole::Branch => 0.42,
                    _ => 0.0,
                }
            };

            let trunk_top_y = raw_pts.last().copied().unwrap_or(Vec3::Y).y.max(0.5);
            let path = |p: &[Vec3]| p.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>().max(1e-3);
            let own_length = path(raw_pts);
            // Whether it has come clear of its parent, and its share of its own thickness there.
            let (mut clear, mut seat) = (false, 1.0f32);
            let mut seated_rings = 0;
            for (ri, &p) in r_pts.iter().enumerate() {
                let t = ri as f32 / (r_pts.len() - 1).max(1) as f32;
                let (_tan, r_vec, s_vec) = frames[ri];
                let mut rad = r_rads[ri];
                // The tube starts well inside the sculpted sleeve and widens while the sleeve narrows, so that they cross at
                // a shallow angle and the tube's open end stays hidden.
                if (is_bough_sdf_trim || (sdf_trimmed && is_trunk)) && r_s[ri] < 0.16 {
                    let tf = (r_s[ri] / 0.16).clamp(0.0, 1.0);
                    rad *= 0.84 + 0.16 * tf * (2.0 - tf);
                }
                // Smooth elliptical branch collar flare nestling child organically inside parent (zero deadwood bloat!)
                if !fillet_applied && !sdf_trimmed && !is_trunk && !is_root && !is_whip && !graph.branches.dead[i] && t < 0.44 {
                    let cf = (1.0 - t / 0.44).powf(2.2);
                    rad *= 1.0 + 0.42 * cf;
                }
                // Smooth tapered tips on ALL non-trunk/non-root branches (zero bright flat-chopped end-caps!)
                if !is_trunk && !is_root && t > 0.90 {
                    let tf = (t - 0.90) / 0.10;
                    rad *= (1.0 - tf * 0.76).max(0.24);
                }
                // Extra rounded taper on deadwood/stub tips
                if graph.branches.dead[i] && t > 0.72 {
                    let tf = (t - 0.72) / 0.28;
                    rad *= (1.0 - tf * 0.78).max(0.18);
                }

                // Localized directional collar swelling happens inside the radial loop (zero 360° clay donut ring!)

                // Gradual embedding of child origin inside parent across rings 0..4 (minimal embed for deadwood!)
                let origin_shift = if !fillet_applied && !sdf_trimmed && !is_trunk && !is_root && t < 0.34 {
                    let embed_f = (1.0 - t / 0.34).powf(2.2);
                    let e_mul = if graph.branches.dead[i] { 0.45 } else { 1.85 };
                    -frames[0].0 * (r_rads[0] * e_mul * embed_f)
                } else if is_trunk && !sdf_trimmed && ri == 0 {
                    Vec3::new(0.0, -0.06, 0.0)
                } else {
                    Vec3::ZERO
                };

                let place = placed[ri].2;
                let h_frac = (p.y / total_h).clamp(0.0, 1.0);
                let wind_w = ((h_frac * 0.55) + (order as f32 * 0.18) + (if is_whip { 0.45 + 0.45 * t } else { 0.0 }))
                    .clamp(0.0, 1.0)
                    * if is_root { 0.0 } else { 1.0 };
                let held = wind.body(bid, p);

                for si in 0..=sides {
                    let u_coord = si as f32 / sides as f32;
                    // The last point of a ring is its first one again, to the last bit: high up in a big tree a rounding error is a gap.
                    let ang = (si % sides) as f32 / sides as f32 * TAU;
                    let radial = r_vec * ang.cos() + s_vec * ang.sin();

                    let mut local_r = rad;

                    // Localized directional parent collar swell ONLY on child's exit side!
                    let mut fork_scar_w = 0.0f32;
                    let seamless = if is_trunk && sdf_trimmed { recipe.collar.seamless } else { 0.0 };
                    let set_in = if seamless > 0.0 { sylva_core::formula::smooth((r_s[ri] - 0.1) / seamless) } else { 1.0 };
                    // Where many leave together they share one swelling. Added up, they would make a rim.
                    let (mut most, mut sum) = (0.0f32, 0.0f32);
                    for &(from, cr, exit_dir) in &bumps {
                        let d = (place.along - from).abs() / own_length;
                        // A limb swells its parent for a few of its own widths, not for a share of the whole tree.
                        let span = (cr * 6.0 / own_length).min(0.115);
                        if d < span {
                            let side_w = radial.dot(exit_dir).max(0.0).powi(2);
                            if side_w > 0.001 {
                                let w = (1.0 - d / span).powi(2) * side_w;
                                let swell = cr * 0.92 * w * set_in;
                                most = most.max(swell);
                                sum += swell;
                                fork_scar_w = fork_scar_w.max(w);
                            }
                        }
                    }
                    local_r += most * most / sum.max(1e-6);

                    // Sculpted organic trumpet-bell collar flare + raised upper crotch bark ridge (kills pipe-into-pipe look!)
                    let mut collar_sw = 0.0f32;
                    if fillet_applied && collar_len > 0.0 && r_s[ri] < collar_len {
                        let sw = in_collar(r_s[ri]).powf(1.70);
                        collar_sw = sw;
                        let is_acute_f = recipe.collar.acute
                            || parent_tan_opt.is_some_and(|ptan| frames[0].0.dot(ptan).abs() > 0.72);
                        if is_acute_f {
                            local_r *= 1.0 + 0.12 * sw;
                        } else if let Some(ptan) = parent_tan_opt {
                            let p_dot = radial.dot(ptan);
                            let apron = if p_dot < 0.0 { 1.78 } else { 1.36 };
                            let ridge_lip = if p_dot > 0.18 { (p_dot - 0.18) * 0.46 * sw } else { 0.0 };
                            local_r *= 1.0 + (0.58 * sw * (0.28 + 0.72 * p_dot.abs()) * apron) + ridge_lip;
                        } else {
                            local_r *= 1.0 + 0.48 * sw;
                        }
                    }

                    // Elliptical buttress rib profile on exposed roots (tall ridge near trunk -> flat soil-hugging tip!)
                    if is_root {
                        let vy = radial.y.abs();
                        let h_scale = 1.30 - 0.62 * t;
                        let w_scale = 0.88 + 0.34 * t;
                        local_r *= w_scale * (1.0 - vy) + h_scale * vy;
                    }

                    // Phase-locked buttress flutes flowing directly into each exposed root azimuth!
                    if is_trunk && !sdf_trimmed && t < 0.34 && recipe.growth.root_flare > 0.01 {
                        let decay = (-t * 8.2).exp();
                        if !root_azimuths.is_empty() {
                            let world_ang = (p.z + radial.z).atan2(p.x + radial.x);
                            let mut flute_sum = 0.0f32;
                            for &ra in &root_azimuths {
                                let mut da = (world_ang - ra).abs() % TAU;
                                if da > std::f32::consts::PI {
                                    da = TAU - da;
                                }
                                flute_sum += (-da * da / (2.0 * 0.34 * 0.34)).exp();
                            }
                            local_r *= 1.0 + recipe.growth.root_flare * decay * (0.16 + 0.72 * flute_sum.min(1.25));
                        } else {
                            let lobes = recipe.growth.flare_lobes.max(3) as f32;
                            let flute = (ang * lobes + 0.4).cos() * 0.5 + 0.5;
                            let flute2 = (ang * (lobes * 2.0 - 1.0) - 1.1).cos() * 0.5 + 0.5;
                            local_r *= 1.0 + recipe.growth.root_flare * decay * (0.24 + 0.58 * flute.powf(1.2) + 0.18 * flute2);
                        }
                    } else if is_trunk && sdf_trimmed {
                        // Match the exact smooth scalar bole flare used in `collar_sdf.rs` (zero mid-trunk lip!)
                        let f_world = (p.y / trunk_top_y).clamp(0.0, 1.0);
                        local_r *= if seamless > 0.0 {
                            1.0 + recipe.collar.flare.unwrap_or(recipe.growth.root_flare * 0.22) * (-f_world * recipe.collar.flare_decay).exp()
                        } else {
                            1.0 + recipe.growth.root_flare * 0.22 * (-f_world * 9.0).exp()
                        };
                    }
                    // Palm leaf-scar ring banding
                    if is_trunk && recipe.bark.style == BarkStyle::PalmRinged {
                        let ring = ((r_s[ri] * 14.0).sin() * 0.5 + 0.5).powf(2.2);
                        local_r *= 1.0 + 0.12 * ring;
                    }
                    // Bamboo culm node ridges
                    if recipe.bark.style == BarkStyle::GreenCulm {
                        let node = (r_s[ri] * 6.5).sin().abs().powf(14.0);
                        local_r *= 1.0 + 0.18 * node;
                    }

                    // Seamless centerline-relative bark macro-displacement (ZERO horizontal UV or groove seam across SDF splice!)
                    let world_ang = radial.z.atan2(radial.x);
                    // A thinner stem has the same number of ridges, each narrower, so they stand out less. Where a tube
                    // carries on from a sculpted fork it starts with the fork's own relief.
                    let girth = (r_rads[ri] / trunk_r0).min(1.0);
                    let own = disp_amp * 2.15;
                    let eff_disp_amp = girth
                        * match &sdf_union {
                            Some(sdf) if sdf_trimmed && !draft => {
                                let t = ((r_s[ri] - 0.10) / 0.60).clamp(0.0, 1.0);
                                sdf.relief + (own - sdf.relief) * t * t * (3.0 - 2.0 * t)
                            }
                            _ => own,
                        };
                    let disp = if eff_disp_amp > 0.0 && rad >= 0.04 {
                        bark_cyl_displacement(
                            ang,
                            place.along * 1.35,
                            recipe.bark.displacement_freq,
                            recipe.bark.style,
                            if sdf_trimmed { seed } else { seed.wrapping_add(i as u32 * 13) },
                        ) * ((rad - 0.04) / 0.04).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let plate = thick_plates(recipe.bark.style, world_ang, p.y, trunk_r0).filter(|_| is_trunk);
                    // A draft has too few sides for single plates, so it takes the average of plate and crack.
                    let plate = if draft { plate.map(|_| (0.75, 0.5)) } else { plate };
                    let orange = flaking(recipe.bark.style, world_ang, p.y, h_frac, upper_t);
                    let plate_relief = match (plate, orange) {
                        (Some((ridge, _)), Some(orange)) if !draft => (1.0 - orange) * (ridge - 0.5) * plate_depth(rad),
                        _ => 0.0,
                    };
                    local_r = (local_r + disp * eff_disp_amp + plate_relief).max(0.002);

                    let pos = p + origin_shift + radial * local_r;
                    m.positions.push(pos);
                    // Blend collar base normals smoothly toward parent surface normal (eliminates harsh pipe-into-pipe crease!)
                    let mut n_vert = radial.normalize_or(Vec3::Y);
                    if collar_sw > 0.01
                        && let Some(p_out_n) = parent_out_n_opt {
                            n_vert = n_vert.lerp(p_out_n, (collar_sw * 0.88).clamp(0.0, 0.90)).normalize_or(n_vert);
                        }
                    m.normals.push(n_vert);
                    m.uvs.push(wrap.ring_uv(place, u_coord, pos));

                    // Wide S-curve multi-frequency upper bark transition (ZERO sharp horizontal band on Scots Pine!)
                    let noise_t = (world_ang * 3.0 + p.y * 1.1).sin() * 0.10
                        + (world_ang * 7.0 - p.y * 2.3).cos() * 0.055
                        + (world_ang * 13.0 + p.y * 0.7).sin() * 0.03;
                    let u_raw = (((h_frac + noise_t) - (upper_t - 0.14)) / 0.56).clamp(0.0, 1.0);
                    let upper_blend = u_raw * u_raw * (3.0 - 2.0 * u_raw);
                    let upper_blend = orange.unwrap_or(upper_blend);
                    // Per-vertex species bark coloration (dark crevices, white/copper upper, basal moss)
                    let lower = plate.map_or(bark_base, |(ridge, id)| plate_color(bark_base, bark_crev, ridge, id));
                    let mut col = lower.lerp(bark_upper, upper_blend);
                    // Smooth collar bark blend into parent stem at non-SDF junctions (eliminates sharp color cut!)
                    let shared = of_parent(r_s[ri]);
                    if shared > 0.0 {
                        let cb_w = shared * 0.92;
                        let p_h_frac = (pts[0].y / total_h).clamp(0.0, 1.0);
                        let p_noise_t = (world_ang * 3.0 + pts[0].y * 1.1).sin() * 0.10
                            + (world_ang * 7.0 - pts[0].y * 2.3).cos() * 0.055
                            + (world_ang * 13.0 + pts[0].y * 0.7).sin() * 0.03;
                        let pu_raw = (((p_h_frac + p_noise_t) - (upper_t - 0.14)) / 0.56).clamp(0.0, 1.0);
                        let p_upper_b = pu_raw * pu_raw * (3.0 - 2.0 * pu_raw);
                        let p_upper_b = flaking(recipe.bark.style, world_ang, pts[0].y, p_h_frac, upper_t).unwrap_or(p_upper_b);
                        let mut p_col = bark_base.lerp(bark_upper, p_upper_b);
                        if let Some((share, ridge)) = corky_base(recipe.bark.style, world_ang, pts[0].y, trunk_r0) {
                            p_col = p_col.lerp(corky_color(ridge), share * 0.96);
                        }
                        col = col.lerp(p_col, cb_w);
                    }
                    // Deep dark-grey diamond-fissured corky bark on Birch base + dark charcoal collar eyebrow scars + reddish-brown twigs!
                    // (Applied AFTER cb_w so parent-white blending NEVER erases the iconic dark birch fork collar!)
                    if recipe.bark.style == BarkStyle::BirchLenticel {
                        if let Some((share, ridge)) = corky_base(recipe.bark.style, world_ang, p.y, trunk_r0) {
                            col = col.lerp(corky_color(ridge), share * 0.96);
                        }
                        if fork_scar_w > 0.04 {
                            // Classic dark birch knot-scar chevron below/around primary bough junctions
                            col = col.lerp(Vec3::new(0.048, 0.043, 0.038), (fork_scar_w * 0.82).clamp(0.0, 0.78));
                        }
                        if collar_sw > 0.05 {
                            col = col.lerp(Vec3::new(0.15, 0.14, 0.13), (collar_sw * 0.24).clamp(0.0, 0.20));
                        }
                        // Radius-based seamless papery white -> dark reddish-brown twig transition (zero seam!)
                        if !is_trunk && !is_root {
                            let twig_f = ((0.036 - rad) / 0.022).clamp(0.0, 1.0);
                            let smooth = twig_f * twig_f * (3.0 - 2.0 * twig_f);
                            col = col.lerp(Vec3::new(0.14, 0.08, 0.06), smooth);
                        }
                    }
                    // Subtle cavity darkening from displacement (relaxed near collar root to avoid dark fork ring!)
                    let cav = (disp * 0.5 + 0.5).clamp(0.0, 1.0);
                    let cav_blend = (0.35 + 0.65 * cav).max(collar_sw * 0.92);
                    col = bark_crev.lerp(col, cav_blend);
                    col = streaked(&recipe.bark, world_ang, p.y, col);
                    // Subtle moss tint on lower upward-facing bark & roots
                    if (h_frac < 0.20 || is_root) && recipe.bark.base_moss > 0.01 {
                        let moss_h = (1.0 - (h_frac / 0.20).min(1.0)).powf(1.4);
                        let moss_up = (radial.y * 0.5 + 0.5).powf(1.5);
                        // At its foot a limb carries as much as the stem it comes from.
                        let moss_up = moss_up + (0.354 - moss_up) * shared;
                        let moss_amt = recipe.bark.base_moss * moss_h * (0.35 + 0.65 * moss_up);
                        col = col.lerp(Vec3::new(0.14, 0.22, 0.08), moss_amt.clamp(0.0, 0.55));
                    }
                    // Subtle inner-crown darkening
                    if order >= 2 {
                        col *= 0.88;
                    }
                    // Smooth 2-influence `UsdSkel` skinning (`w0 >= 0.5`, `w1 = 1 - w0`) preventing wind collar tearing!
                    let (v_b0, v_b1, v_w0) = if is_trunk {
                        let f = t * spine_n.saturating_sub(1) as f32;
                        let lo = (f.floor() as usize).min(spine_n.saturating_sub(1));
                        let hi = (lo + 1).min(spine_n.saturating_sub(1));
                        let fr = f - f.floor();
                        if fr <= 0.5 {
                            (lo as u16, hi as u16, 1.0 - fr)
                        } else {
                            (hi as u16, lo as u16, fr)
                        }
                    } else {
                        let cb = graph.branches.bone_id.get(i).copied().unwrap_or(sylva_core::BoneId(0));
                        let c_idx = if cb.is_valid() { cb.0 } else { 0 };
                        let p_idx = if !is_root {
                            if let Some(pid) = graph.branches.parent[i] {
                                let pi = pid.0 as usize;
                                let pt_att = graph.branches.parent_t[i].clamp(0.0, 1.0);
                                graph
                                    .skeleton
                                    .branch_bone_chains
                                    .get(pi)
                                    .filter(|ch| !ch.is_empty())
                                    .and_then(|ch| {
                                        ch.iter()
                                            .rev()
                                            .find(|(ct, _)| *ct <= pt_att + 0.05)
                                            .or_else(|| ch.first())
                                            .map(|x| x.1.0)
                                    })
                                    .or_else(|| {
                                        graph
                                            .branches
                                            .bone_id
                                            .get(pi)
                                            .copied()
                                            .filter(|pb| pb.is_valid())
                                            .map(|pb| pb.0)
                                    })
                                    .unwrap_or(0)
                            } else {
                                0
                            }
                        } else {
                            c_idx
                        };
                        let chain_opt = graph.skeleton.branch_bone_chains.get(i).filter(|ch| ch.len() >= 2);
                        if !is_root {
                            if let Some(chain) = chain_opt {
                                // Multi-bone primary bough: smoothly 2-bone interpolate across ALL chain bones!
                                let last_idx = chain.len() - 1;
                                let mut seg = 0usize;
                                while seg + 1 < last_idx && t > chain[seg + 1].0 {
                                    seg += 1;
                                }
                                let (t0, b0) = chain[seg];
                                let (t1, b1) = chain[(seg + 1).min(last_idx)];
                                if seg == 0 && t < 0.22 && p_idx != b0.0 {
                                    let w_parent = (1.0 - t / 0.22) * 0.45;
                                    (b0.0, p_idx, 1.0 - w_parent)
                                } else if b0 != b1 {
                                    let span = (t1 - t0).max(0.05);
                                    let fr = ((t - t0) / span).clamp(0.0, 1.0);
                                    if fr <= 0.5 {
                                        (b0.0, b1.0, (1.0 - fr).max(0.5))
                                    } else {
                                        (b1.0, b0.0, fr.max(0.5))
                                    }
                                } else {
                                    (b0.0, b0.0, 1.0)
                                }
                            } else if t < 0.45 && p_idx != c_idx {
                                let w_parent = (1.0 - t / 0.45) * 0.45;
                                (c_idx, p_idx, 1.0 - w_parent)
                            } else {
                                (c_idx, c_idx, 1.0)
                            }
                        } else {
                            (c_idx, c_idx, 1.0)
                        }
                    };
                    m.colors.push(col);
                    m.wind_weights.push(wind_w);
                    m.wind.push(held);
                    m.mat_ids.push(0);
                    m.bone_ids.push(v_b0);
                    m.bone_ids2.push(v_b1);
                    m.bone_weights2.push(v_w0);
                }
                if let Some((parent, at, out, near, foot)) = host
                    && r_s[ri] < near
                {
                    let (middle, from) = (p + origin_shift, m.positions.len() - ring_stride);
                    // Once clear of its parent a branch may go where it likes, even sideways along it.
                    let (axis, _, room) = parent.near(at, near, middle);
                    clear |= middle.distance(axis) > room * 1.3 + rad;
                    let gain = if ri > 0 { (r_s[ri] - r_s[ri - 1]) / rad.max(1e-3) * 0.5 } else { 1.0 };
                    if !clear {
                        seated_rings = ri + 1;
                    }
                    let k = if clear { 1.0 } else { fit(&m.positions[from..], middle, |q| seated(parent, at, near, out, foot, q)) };
                    // It wins back its thickness by and by, and so does one that runs along its parent for good.
                    let past = sylva_core::formula::smooth(r_s[ri] / near * 2.0 - 1.0);
                    seat = if clear { (seat + gain).min(1.0) } else { k + (1.0 - k) * past };
                    m.positions[from..].iter_mut().for_each(|q| *q = middle + (*q - middle) * seat);
                }
            }

            // Connect rings with CCW quads
            for ri in 0..(r_pts.len() - 1) {
                for si in 0..sides {
                    let a = (base_v + ri * ring_stride + si) as u32;
                    let b = (base_v + ri * ring_stride + si + 1) as u32;
                    let c = (base_v + (ri + 1) * ring_stride + si) as u32;
                    let d = (base_v + (ri + 1) * ring_stride + si + 1) as u32;
                    m.indices.extend_from_slice(&[a, b, d, a, d, c]);
                }
            }

            // Recompute smooth body normals + stitch seam + blend child collar normals smoothly into parent!
            ease_crossed_rings(&mut m, base_v, ring_stride, r_pts.len());
            // That may have moved the foot out of its parent again.
            if let Some((parent, at, out, near, foot)) = host {
                let mut moved = false;
                for ri in (0..seated_rings).filter(|&ri| r_s[ri] < near * 0.5) {
                    let ring = &mut m.positions[base_v + ri * ring_stride..][..ring_stride];
                    let middle = ring[..sides].iter().sum::<Vec3>() / sides as f32;
                    let k = fit(ring, middle, |q| seated(parent, at, near, out, foot, q));
                    if k < 1.0 {
                        ring.iter_mut().for_each(|q| *q = middle + (*q - middle) * k);
                        moved = true;
                    }
                }
                if moved {
                    m.recompute_normals();
                }
            }
            if let Some(plan) = cores[i].first() {
                // Rings are counted from the start of the branch, not from its hidden root or from where the sculpted part ends.
                let start = if sdf_trimmed {
                    plan.place(pts[0])
                } else {
                    -hidden_root.map_or(0.0, |(p, _)| p.distance(pts[0]))
                };
                let along = r_s.iter().map(|s| s + start).collect();
                drawn.push(Core::drawn(&m.positions[base_v..base_v + r_pts.len() * ring_stride], ring_stride, along));
            }
            for ri in 0..r_pts.len() {
                let i0 = base_v + ri * ring_stride;
                let i1 = i0 + sides;
                let avg = (m.normals[i0] + m.normals[i1]).normalize_or(Vec3::X);
                m.normals[i0] = avg;
                m.normals[i1] = avg;
            }
            let own_normals = m.normals.clone();
            for (ri, &along) in r_s.iter().enumerate().take(r_pts.len()) {
                if fillet_applied && collar_len > 0.0 && along < collar_len
                    && let Some(p_out_n) = parent_out_n_opt {
                        let w = in_collar(along).powf(1.6) * 0.65;
                        for si in 0..=sides {
                            let vi = base_v + ri * ring_stride + si;
                            let n = m.normals[vi];
                            // The side facing the parent keeps its own normal, or it would be lit as if inside out.
                            let w = w * (1.0 + 2.0 * n.dot(p_out_n)).clamp(0.0, 1.0);
                            m.normals[vi] = (n * (1.0 - w) + p_out_n * w).normalize_or(n);
                        }
                    }
            }
            // Where the bark turns sharply that may still light a face from behind; its corners go back to their own normals.
            for t in m.indices.as_chunks::<3>().0 {
                let [a, b, c] = t.map(|v| m.positions[v as usize]);
                let lit = t.iter().map(|&v| m.normals[v as usize]).sum::<Vec3>();
                if (b - a).cross(c - a).normalize_or_zero().dot(lit) < -0.3 {
                    t.iter().for_each(|&v| m.normals[v as usize] = own_normals[v as usize]);
                }
            }

            // Watertight base cap with local planar disk UVs (ZERO stretched UV distortion!)
            {
                let base_n = -frames[0].0;
                let base_p = if is_trunk && !sdf_trimmed {
                    r_pts[0] + Vec3::new(0.0, -0.06, 0.0)
                } else {
                    m.positions[base_v..base_v + sides].iter().sum::<Vec3>() / sides as f32
                };
                let b_col = m.colors.get(base_v).copied().unwrap_or(bark_crev);
                let b_b0 = m.bone_ids.get(base_v).copied().unwrap_or(0);
                let b_b1 = m.bone_ids2.get(base_v).copied().unwrap_or(b_b0);
                let b_w0 = m.bone_weights2.get(base_v).copied().unwrap_or(1.0);
                let v_base_uv = m.uvs.get(base_v).map(|uv| uv.y).unwrap_or(0.0);
                let cap_uv_r = (r_rads[0] * 0.35).clamp(0.01, 0.08);
                let cap_start = m.positions.len() as u32;
                m.positions.push(base_p);
                m.normals.push(base_n);
                m.uvs.push(Vec2::new(0.5, v_base_uv));
                m.colors.push(b_col);
                m.wind_weights.push(m.wind_weights.get(base_v).copied().unwrap_or(0.0));
                m.wind.push(m.wind[base_v]);
                m.mat_ids.push(0);
                m.bone_ids.push(b_b0);
                m.bone_ids2.push(b_b1);
                m.bone_weights2.push(b_w0);
                for si in 0..=sides {
                    let vi = base_v + si;
                    let ang = si as f32 / sides as f32 * TAU;
                    m.positions.push(m.positions[vi]);
                    m.normals.push(base_n);
                    m.uvs.push(Vec2::new(0.5 + ang.cos() * cap_uv_r, (v_base_uv + ang.sin() * cap_uv_r).max(0.0)));
                    m.colors.push(b_col);
                    m.wind_weights.push(m.wind_weights.get(vi).copied().unwrap_or(0.0));
                    m.wind.push(m.wind[vi]);
                    m.mat_ids.push(0);
                    m.bone_ids.push(b_b0);
                    m.bone_ids2.push(b_b1);
                    m.bone_weights2.push(b_w0);
                }
                for si in 0..sides as u32 {
                    m.indices.extend_from_slice(&[cap_start + 1 + si + 1, cap_start + 1 + si, cap_start]);
                }
            }

            // Watertight branch tip cap with local planar disk UVs (fixes 1.25M× UV explosion!)
            let last_ring_start = base_v + (r_pts.len() - 1) * ring_stride;
            let tip_p = *r_pts.last().unwrap();
            let tip_n = frames.last().unwrap().0;
            let tip_col = m.colors.get(last_ring_start).copied().unwrap_or(bark_base) * 0.72;
            let tip_b0 = m.bone_ids.get(last_ring_start).copied().unwrap_or(0);
            let tip_b1 = m.bone_ids2.get(last_ring_start).copied().unwrap_or(tip_b0);
            let tip_w0 = m.bone_weights2.get(last_ring_start).copied().unwrap_or(1.0);
            let v_tip_uv = m.uvs.get(last_ring_start).map(|uv| uv.y).unwrap_or(0.0);
            let tip_uv_r = (r_rads.last().copied().unwrap_or(0.01) * 0.35).clamp(0.004, 0.05);
            let tip_cap_start = m.positions.len() as u32;
            m.positions.push(tip_p + tip_n * (r_rads.last().copied().unwrap_or(0.005) * 0.4));
            m.normals.push(tip_n);
            m.uvs.push(Vec2::new(0.5, v_tip_uv));
            m.colors.push(tip_col);
            m.wind_weights.push(m.wind_weights[last_ring_start]);
            m.wind.push(m.wind[last_ring_start]);
            m.mat_ids.push(0);
            m.bone_ids.push(tip_b0);
            m.bone_ids2.push(tip_b1);
            m.bone_weights2.push(tip_w0);
            for si in 0..=sides {
                let vi = last_ring_start + si;
                let ang = si as f32 / sides as f32 * TAU;
                m.positions.push(m.positions[vi]);
                m.normals.push(tip_n);
                m.uvs.push(Vec2::new(0.5 + ang.cos() * tip_uv_r, (v_tip_uv + ang.sin() * tip_uv_r).max(0.0)));
                m.colors.push(tip_col);
                m.wind_weights.push(m.wind_weights[vi]);
                m.wind.push(m.wind[vi]);
                m.mat_ids.push(0);
                m.bone_ids.push(tip_b0);
                m.bone_ids2.push(tip_b1);
                m.bone_weights2.push(tip_w0);
            }
            for si in 0..sides as u32 {
                m.indices.extend_from_slice(&[tip_cap_start + 1 + si, tip_cap_start + 1 + si + 1, tip_cap_start]);
            }
            let _ = total_s;
            out_branch.append(&m);
            }
            (out_branch, drawn)
    };
    // Parents before their children.
    let mut meshes = vec![MeshData::default(); bcount];
    for level in 0..=depth.iter().copied().max().unwrap_or(0) {
        let of_level: Vec<usize> = (0..bcount).filter(|&i| depth[i] == level).collect();
        let built: Vec<(MeshData, Vec<Core>)> = of_level.par_iter().map(|&i| build(i, &cores)).collect();
        for (i, (mesh, drawn)) in of_level.into_iter().zip(built) {
            meshes[i] = mesh;
            cores[i].extend(drawn);
        }
    }

    let mut combined = MeshData::default();
    if let Some(sdf) = sdf_union {
        combined.append(&sdf.mesh);
    }
    for m in meshes {
        combined.append(&m);
    }
    combined
}

/// Clean manifold per-branch LOD bark builder (zero grid-welding stalagmites or inter-branch webbing!).
pub fn build_lod_bark_mesh(
    graph: &PlantGraph,
    recipe: &SpeciesRecipe,
    wind: &WindTable,
    max_order: u8,
    [trunk_sides, bough_sides, branch_sides]: [usize; 3],
    min_radius: f32,
    axial_step: usize,
) -> (MeshData, Vec<bool>) {
    let total_h = graph.height().max(1.0);
    let spine_n = graph.skeleton.names.iter().filter(|n| n.starts_with("Trunk_")).count().max(1);
    let bark_base = Vec3::from_array(recipe.bark.base_color);
    let bark_upper = Vec3::from_array(recipe.bark.upper_color);
    let upper_t = recipe.bark.upper_transition_t;
    let trunk_r0 = graph.branches.radii(BranchId(0)).first().copied().unwrap_or(0.05).max(0.05);

    let mut kept = vec![false; graph.branches.len()];
    let mut out = MeshData::default();
    #[allow(clippy::needless_range_loop)] // several lists share the index
    for i in 0..graph.branches.len() {
        let bid = BranchId(i as u32);
        let order = graph.branches.order[i];
        let role = graph.branches.role[i];
        if graph.branches.severed.get(i).copied().unwrap_or(false)
            || (graph.branches.dead[i] && role == BranchRole::Deadwood)
        {
            continue;
        }
        if role == BranchRole::Whip || (role != BranchRole::Root && order > max_order) {
            continue;
        }
        // Branches thinner than a level can resolve are dropped, whatever their order. A wall is thin at its crest alone.
        let wall = role == BranchRole::Root && recipe.collar.planks.is_some();
        if role != BranchRole::Trunk && !wall && graph.branches.radii(bid).first().is_some_and(|&r| r < min_radius) {
            continue;
        }
        let is_trunk = role == BranchRole::Trunk;
        let is_root = role == BranchRole::Root;
        let pts = graph.branches.points(bid);
        let rads = graph.branches.radii(bid);
        if pts.len() < 2 {
            continue;
        }
        kept[i] = true;
        let sides = if is_trunk {
            trunk_sides.max(5)
        } else if order == 1 || is_root {
            bough_sides.max(3)
        } else {
            branch_sides.max(3)
        };
        // Subsample long polylines for ultra-clean LOD budgets while keeping ALL order<=1 boughs!
        let step = if is_trunk {
            axial_step.max(1)
        } else if max_order <= 1 {
            (pts.len() / 4).max(axial_step.max(1))
        } else {
            (pts.len() / 6).max(axial_step.max(1))
        };
        let last = pts.len() - 1;
        let (mut at, mut s_pts, mut s_rads) = (Vec::new(), Vec::new(), Vec::new());
        for idx in (0..last).step_by(step).chain([last]) {
            let t = idx as f32 / last as f32;
            if let Some(&from) = at.last().filter(|_| !wind.is_still()) {
                let more = if is_trunk {
                    // Twigs and limbs hang all along it, so between rings it may not stray from its real bend by more than what gate
                    // 15 allows a joint, 1 mm.
                    let (a, b) = (wind.wood(bid, from), wind.wood(bid, t));
                    ((b.g - a.g) / wind.span(b.row, 0.0009)).ceil().max(1.0) as usize
                } else {
                    // Where a limb is crooked, a straight piece gets longer or shorter as the limb bends.
                    let [a, mid, b] = [from, 0.5 * (from + t), t].map(|t| graph.branches.sample(bid, t).0);
                    let arch = mid.distance(0.5 * (a + b)) / a.distance(b).max(1e-6);
                    (sylva_core::wind::LIMB_LIMIT * arch * 0.67 / 0.035).sqrt().ceil().clamp(1.0, 4.0) as usize
                };
                for t in (1..more).map(|k| from + (t - from) * k as f32 / more as f32) {
                    let (p, _, r) = graph.branches.sample(bid, t);
                    at.push(t);
                    s_pts.push(p);
                    s_rads.push(r);
                }
            }
            at.push(t);
            s_pts.push(pts[idx]);
            s_rads.push(rads[idx]);
        }
        let up_hint = graph.branches.up_hints(bid).first().copied().unwrap_or(Vec3::Z);
        let wrap = BranchWrap::new(graph, bid, recipe.bark.tile);
        let placed: Vec<(Vec3, Vec3, Wrapped)> = compute_rmf_frames(&s_pts, up_hint).iter().zip(&s_pts).map(|(f, p)| wrap.ring(*p, f.0)).collect();
        let frames: Vec<(Vec3, Vec3, Vec3)> = placed.iter().map(|(r, s, _)| (r.cross(*s), *r, *s)).collect();
        let base_v = out.positions.len();
        let stride = sides + 1;
        for (ri, &p) in s_pts.iter().enumerate() {
            let t = at[ri];
            let rad = s_rads[ri].max(0.004);
            let p_pos = if is_trunk && ri == 0 {
                Vec3::new(p.x, p.y.max(-0.08), p.z)
            } else {
                p
            };
            let h_frac = (p_pos.y / total_h).clamp(0.0, 1.0);
            let wind_w = (h_frac * 0.55 + order as f32 * 0.18).clamp(0.0, 1.0) * if is_root { 0.0 } else { 1.0 };
            let (v_b0, v_b1, v_w0) = if is_trunk {
                let f = t * spine_n.saturating_sub(1) as f32;
                let lo = (f.floor() as usize).min(spine_n.saturating_sub(1));
                let hi = (lo + 1).min(spine_n.saturating_sub(1));
                let fr = f - f.floor();
                if fr <= 0.5 { (lo as u16, hi as u16, 1.0 - fr) } else { (hi as u16, lo as u16, fr) }
            } else {
                let cb = graph.branches.bone_id.get(i).copied().unwrap_or(sylva_core::BoneId(0));
                let c_idx = if cb.is_valid() { cb.0 } else { 0 };
                (c_idx, c_idx, 1.0)
            };
            let (_, rv, sv) = frames[ri];
            let held = wind.body(bid, p);
            for si in 0..=sides {
                let u = si as f32 / sides as f32;
                let ang = u * TAU;
                let n = (rv * ang.cos() + sv * ang.sin()).normalize_or(Vec3::X);
                let world_ang = (p_pos.z + n.z).atan2(p_pos.x + n.x);
                let noise_t = (world_ang * 3.0 + p_pos.y * 1.1).sin() * 0.10
                    + (world_ang * 7.0 - p_pos.y * 2.3).cos() * 0.055
                    + (world_ang * 13.0 + p_pos.y * 0.7).sin() * 0.03;
                let u_raw = (((h_frac + noise_t) - (upper_t - 0.14)) / 0.56).clamp(0.0, 1.0);
                let upper_blend = u_raw * u_raw * (3.0 - 2.0 * u_raw);
                let upper_blend = flaking(recipe.bark.style, world_ang, p_pos.y, h_frac, upper_t).unwrap_or(upper_blend);
                // These rings are too far apart for single plates or ridges, so they take the average of top and crack.
                let plate = thick_plates(recipe.bark.style, world_ang, p_pos.y, trunk_r0).filter(|_| is_trunk);
                let lower = plate.map_or(bark_base, |_| plate_color(bark_base, Vec3::from_array(recipe.bark.crevice_color), 0.75, 0.5));
                let mut col = lower.lerp(bark_upper, upper_blend);
                if let Some((share, _)) = corky_base(recipe.bark.style, world_ang, p_pos.y, trunk_r0) {
                    col = col.lerp(corky_color(0.68), share * 0.96);
                }
                col = streaked(&recipe.bark, world_ang, p_pos.y, col);
                if (h_frac < 0.20 || is_root) && recipe.bark.base_moss > 0.01 {
                    let moss_h = (1.0 - (h_frac / 0.20).min(1.0)).powf(1.4);
                    let moss_up = (n.y * 0.5 + 0.5).powf(1.5);
                    let moss_amt = recipe.bark.base_moss * moss_h * (0.35 + 0.65 * moss_up);
                    col = col.lerp(Vec3::new(0.14, 0.22, 0.08), moss_amt.clamp(0.0, 0.55));
                }
                let bark_crev = Vec3::from_array(recipe.bark.crevice_color);
                col = bark_crev.lerp(col, 0.68);
                if order >= 2 {
                    col *= 0.88;
                }
                let mut vp = p_pos + n * rad;
                if is_root && recipe.collar.planks.is_some() && n.y < -0.05 {
                    // The foot of a wall is in the soil, whatever the height of its crest.
                    vp.y = vp.y.min(-0.08);
                }
                if is_trunk && ri == 0 {
                    vp.y = vp.y.max(-0.08);
                }
                out.positions.push(vp);
                out.normals.push(n);
                out.uvs.push(wrap.ring_uv(placed[ri].2, u, vp));
                out.colors.push(col);
                out.wind_weights.push(wind_w);
                out.wind.push(held);
                out.mat_ids.push(0);
                out.bone_ids.push(v_b0);
                out.bone_ids2.push(v_b1);
                out.bone_weights2.push(v_w0);
            }
        }
        for ri in 0..(s_pts.len() - 1) {
            for si in 0..sides {
                let a = (base_v + ri * stride + si) as u32;
                let b = a + 1;
                let c = a + stride as u32;
                let d = c + 1;
                out.indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
        // Base cap (watertight LOD bark!)
        let b_idx = out.positions.len() as u32;
        out.positions.push(s_pts[0]);
        out.normals.push(-frames[0].0);
        out.uvs.push(Vec2::new(0.5, 0.0));
        out.colors.push(out.colors[base_v]);
        out.wind_weights.push(out.wind_weights[base_v]);
        out.wind.push(out.wind[base_v]);
        out.mat_ids.push(0);
        out.bone_ids.push(out.bone_ids[base_v]);
        out.bone_ids2.push(out.bone_ids2[base_v]);
        out.bone_weights2.push(out.bone_weights2[base_v]);
        for si in 0..sides as u32 {
            out.indices.extend_from_slice(&[base_v as u32 + si + 1, base_v as u32 + si, b_idx]);
        }
        // Tip cap
        let last_ring = base_v + (s_pts.len() - 1) * stride;
        let tip_idx = out.positions.len() as u32;
        out.positions.push(*s_pts.last().unwrap());
        out.normals.push(frames.last().unwrap().0);
        out.uvs.push(Vec2::new(0.5, placed.last().unwrap().2.v));
        out.colors.push(out.colors[last_ring] * 0.72);
        out.wind_weights.push(out.wind_weights[last_ring]);
        out.wind.push(out.wind[last_ring]);
        out.mat_ids.push(0);
        out.bone_ids.push(out.bone_ids[last_ring]);
        out.bone_ids2.push(out.bone_ids2[last_ring]);
        out.bone_weights2.push(out.bone_weights2[last_ring]);
        for si in 0..sides as u32 {
            out.indices.extend_from_slice(&[last_ring as u32 + si, last_ring as u32 + si + 1, tip_idx]);
        }
    }
    (out, kept)
}

/// Ultra-lightweight geodesic icosphere proxy mesh for `purpose = "proxy"` (0 degenerate/zero-area tris, true crown height!).
pub fn build_proxy_mesh(graph: &PlantGraph, _recipe: &SpeciesRecipe) -> MeshData {
    let mut m = MeshData::default();
    let y0 = graph.bounds_min.y.max(0.0);
    let y1 = graph.bounds_max.y.max(y0 + 0.5);
    let h = (y1 - y0).max(0.5);
    let r_crown = ((graph.bounds_max.x - graph.bounds_min.x)
        .max(graph.bounds_max.z - graph.bounds_min.z)
        * 0.45)
        .max(0.5);
    let ry = (h * 0.48).max(0.3);
    let c = Vec3::new(0.0, 0.5 * (y0 + y1), 0.0);

    let phi = (1.0 + 5.0_f32.sqrt()) * 0.5;
    let raw_v: [[f32; 3]; 12] = [
        [-1.0, phi, 0.0], [1.0, phi, 0.0], [-1.0, -phi, 0.0], [1.0, -phi, 0.0],
        [0.0, -1.0, phi], [0.0, 1.0, phi], [0.0, -1.0, -phi], [0.0, 1.0, -phi],
        [phi, 0.0, -1.0], [phi, 0.0, 1.0], [-phi, 0.0, -1.0], [-phi, 0.0, 1.0],
    ];
    let mut verts: Vec<Vec3> = raw_v.iter().map(|&v| Vec3::from_array(v).normalize()).collect();
    let mut tris: Vec<[u32; 3]> = vec![
        [0,11,5],[0,5,1],[0,1,7],[0,7,10],[0,10,11],
        [1,5,9],[5,11,4],[11,10,2],[10,7,6],[7,1,8],
        [3,9,4],[3,4,2],[3,2,6],[3,6,8],[3,8,9],
        [4,9,5],[2,4,11],[6,2,10],[8,6,7],[9,8,1],
    ];
    // 1 geodesic subdivision (80 crisp isotropic triangles, 0 pole degeneracy!)
    let mut mid_cache: std::collections::HashMap<(u32, u32), u32> = std::collections::HashMap::new();
    let mut next_tris = Vec::with_capacity(tris.len() * 4);
    let mut midpoint = |a: u32, b: u32, verts: &mut Vec<Vec3>| -> u32 {
        let key = if a < b { (a, b) } else { (b, a) };
        if let Some(&idx) = mid_cache.get(&key) { return idx; }
        let idx = verts.len() as u32;
        verts.push((verts[a as usize] + verts[b as usize]).normalize());
        mid_cache.insert(key, idx);
        idx
    };
    for [a, b, cc] in tris.drain(..) {
        let ab = midpoint(a, b, &mut verts);
        let bc = midpoint(b, cc, &mut verts);
        let ca = midpoint(cc, a, &mut verts);
        next_tris.push([a, ab, ca]);
        next_tris.push([b, bc, ab]);
        next_tris.push([cc, ca, bc]);
        next_tris.push([ab, bc, ca]);
    }
    for n in verts {
        let p = c + Vec3::new(n.x * r_crown, n.y * ry, n.z * r_crown);
        let u = (n.z.atan2(n.x) / TAU + 0.5).clamp(0.0, 1.0);
        let v = (n.y * 0.5 + 0.5).clamp(0.0, 1.0);
        m.positions.push(p);
        m.normals.push(n);
        m.uvs.push(Vec2::new(u, v));
        m.colors.push(Vec3::new(0.25, 0.42, 0.22));
        m.wind_weights.push(0.0);
        m.mat_ids.push(1);
    }
    for [a, b, cc] in next_tris {
        m.indices.extend_from_slice(&[a, b, cc]);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The top of this birch bends over and hangs well below its highest point. All of it has bark.
    /// Bark that folds over itself in a tight bend, or takes too much of its shading from its parent, looks turned inside out.
    #[test]
    fn bark_of_trees_faces_outward() {
        let toml = |id: &str| std::fs::read_to_string(format!("{}/../../recipes/{id}.toml", env!("CARGO_MANIFEST_DIR"))).unwrap();
        // The last one's 9 m thick trunk has 4 slivers left; creasing its folds once made that 90.
        let clean = [("sycamore_maple", 1), ("swiss_stone_pine", 1), ("european_spindle", 0), ("twisted_hollow_tree", 0), ("world_tree", 1), ("world_tree", 2)];
        for ((id, k), most) in clean.map(|plant| (plant, 0)).into_iter().chain([(("world_tree", 5), 4)]) {
            let recipe = SpeciesRecipe::from_toml(&toml(id)).unwrap();
            let seed = recipe.default_seed + k * 7919;
            let recipe = recipe.individual(seed);
            let graph = sylva_growth::grow_plant(&recipe, seed, recipe.age, recipe.season);
            let m = build_skeleton_mesh(&graph, &recipe, &WindTable::new(&graph, &[]), false);
            let wrong = m.indices.as_chunks::<3>().0.iter().filter(|t| {
                let [a, b, c] = t.map(|v| m.positions[v as usize]);
                let lit = t.iter().map(|&v| m.normals[v as usize]).sum::<Vec3>() / 3.0;
                (b - a).cross(c - a).normalize_or_zero().dot(lit) < -0.2
            });
            let wrong = wrong.count();
            assert!(wrong <= most, "{id} {k}: {wrong}");
            // Every edge has a face on both sides, with corners that agree to the last bit.
            let mut edges = std::collections::HashMap::new();
            for t in m.indices.as_chunks::<3>().0 {
                let c = t.map(|v| m.positions[v as usize].to_array().map(|x| (x + 0.0).to_bits()));
                for (a, b) in [(c[0], c[1]), (c[1], c[2]), (c[2], c[0])] {
                    *edges.entry((a.min(b), a.max(b))).or_insert(0) += usize::from(a != b);
                }
            }
            assert_eq!(edges.values().filter(|&&n| n == 1).count(), 0, "gaps in {id} {k}");
        }
    }

    fn hollow_tree(k: u64) -> (PlantGraph, Vec<Vec3>) {
        let recipe = SpeciesRecipe::from_toml(include_str!("../../../recipes/twisted_hollow_tree.toml")).unwrap();
        let seed = recipe.default_seed + k * 7919;
        let recipe = recipe.individual(seed);
        let graph = sylva_growth::grow_plant(&recipe, seed, recipe.age, recipe.season);
        let bark = build_skeleton_mesh(&graph, &recipe, &WindTable::new(&graph, &[]), false).positions;
        (graph, bark)
    }

    #[test]
    fn a_limb_that_turns_beside_its_parent_is_not_pinched() {
        let (graph, bark) = hollow_tree(2);
        let mut seen = 0;
        for i in (1..graph.branches.len()).filter(|&i| graph.branches.order[i] == 1) {
            let id = BranchId(i as u32);
            let (pts, rads) = (graph.branches.points(id), graph.branches.radii(id));
            // Limbs, not the legs, once they are well out of the trunk.
            if pts[pts.len() - 1].y < pts[0].y || rads[0] < 0.05 {
                continue;
            }
            for step in 0..100 {
                let (at, along, thick) = graph.branches.sample(id, step as f32 / 200.0);
                if at.distance(pts[0]) < 0.55 {
                    continue;
                }
                // Rings of bark are at most 5 cm apart on these limbs.
                let far = bark.iter().map(|q| *q - at).filter(|d| d.dot(along).abs() < 0.04).map(|d| d.length() / thick);
                let round = far.filter(|d| (0.6..1.7).contains(d)).count();
                assert!(round >= 10, "limb {i} has {round} points of bark at {at:.2}, where it is {thick:.3} thick");
                seen += 1;
            }
        }
        assert!(seen > 20, "{seen}");
    }

    #[test]
    fn a_trunk_swells_only_where_limbs_leave_it() {
        // The trunk is the first of the legs here, and bends over into a limb: its height says little about how far along it one is.
        let (graph, bark) = hollow_tree(0);
        let (pts, rads) = (graph.branches.points(BranchId(0)), graph.branches.radii(BranchId(0)));
        for k in (3..pts.len()).filter(|&k| (2.6..3.6).contains(&pts[k].y) && rads[k] < 0.2) {
            let out = (pts[k] * Vec3::new(1.0, 0.0, 1.0)).normalize();
            let reach = bark.iter().map(|q| *q - pts[k]).filter(|d| d.y.abs() < 0.04 && d.length() < 0.5).map(|d| d.dot(out)).fold(0.0, f32::max);
            assert!(reach < 0.25, "the leg reaches {reach:.3} outward at {:.2}, and is {:.3} thick", pts[k], rads[k]);
        }
    }

    #[test]
    fn a_trunk_that_bends_over_is_drawn_whole() {
        let recipe = SpeciesRecipe::from_toml(include_str!("../../../recipes/silver_birch.toml")).unwrap();
        let seed = recipe.default_seed + 3 * 7919;
        let recipe = recipe.individual(seed);
        let graph = sylva_growth::grow_plant(&recipe, seed, recipe.age, recipe.season);
        let (pts, rads) = (graph.branches.points(BranchId(0)), graph.branches.radii(BranchId(0)));
        let highest = pts.iter().fold(0.0f32, |top, p| top.max(p.y));
        assert!(highest > pts.last().unwrap().y + 1.0, "this birch no longer bends over");
        let wind = WindTable::new(&graph, &[]);
        let bark = build_skeleton_mesh(&graph, &recipe, &wind, false);
        for (p, r) in pts.iter().zip(rads).filter(|(p, _)| p.y > highest * 0.6) {
            // A trunk's own bark goes all the way round it, where a twig that starts there leaves to one side.
            let near: Vec<Vec3> = bark.positions.iter().map(|q| *q - *p).filter(|d| d.length() < r * 3.0 + 0.08).collect();
            let round = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z].iter().all(|d| near.iter().any(|q| q.dot(*d) > r * 0.4));
            assert!(near.len() > 40 && round, "no bark round the trunk at {p}: {} points", near.len());
        }
    }
}
