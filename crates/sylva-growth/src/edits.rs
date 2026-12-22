//! Deterministic declarative `[[edits]]` execution over `PlantGraph`:
//! - `PrunePlane`: gardener scissor cut severing downstream branches + optional regrowth buds
//! - `GuideSpline`: deforms matching role branches smoothly toward Bezier control points
//! - `ForceVolume`: `repel_box`, `attract_sphere`, or `topiary_sdf` spatial constraint

use glam::Vec3;
use sylva_core::{BranchId, BranchRole, EditOp, PlantGraph, SpeciesRecipe};

pub fn apply_edits(graph: &mut PlantGraph, recipe: &SpeciesRecipe) {
    if recipe.edits.is_empty() || graph.branches.is_empty() {
        return;
    }
    graph.recompute_bounds();

    for edit in &recipe.edits {
        match edit {
            EditOp::PrunePlane { t, plane_normal, spawn_regrowth, .. } => {
                let n = Vec3::from_array(*plane_normal).normalize_or(Vec3::Y);
                let cut_h = graph.bounds_min.y + graph.height() * t.clamp(0.08, 0.95);
                let cut_origin = Vec3::new(0.0, cut_h, 0.0);
                let mut severed = vec![false; graph.branches.len()];

                // Geometrically clip branches crossing the cut plane (ZERO twigs poking above red line!)
                // The trunk too: in a spreading tree it is the limb that reaches the top.
                for i in 0..graph.branches.len() {
                    if graph.branches.role[i] == BranchRole::Root {
                        continue;
                    }
                    let range = graph.branches.point_range[i].clone();
                    let start = range.start as usize;
                    let end = range.end as usize;
                    if end <= start {
                        continue;
                    }
                    let base_side = (graph.branches.pos[start] - cut_origin).dot(n);
                    if base_side > 0.02 {
                        severed[i] = true;
                        graph.branches.dead[i] = true;
                        graph.branches.severed[i] = true;
                        continue;
                    }
                    // Walk polyline & clamp first segment crossing above plane exactly onto cut plane!
                    let mut clipped = false;
                    let mut clip_pt = graph.branches.pos[start];
                    for pi in (start + 1)..end {
                        let p = graph.branches.pos[pi];
                        let d = (p - cut_origin).dot(n);
                        if !clipped && d > 0.0 {
                            let prev = graph.branches.pos[pi - 1];
                            let d_prev = (prev - cut_origin).dot(n);
                            let frac = (-d_prev / (d - d_prev).max(1e-5)).clamp(0.0, 1.0);
                            clip_pt = prev.lerp(p, frac);
                            graph.branches.pos[pi] = clip_pt;
                            graph.branches.radius[pi] = graph.branches.radius[pi].min(0.014);
                            clipped = true;
                        } else if clipped {
                            graph.branches.pos[pi] = clip_pt;
                            graph.branches.radius[pi] = 0.004;
                        }
                    }
                }
                // Propagate severance ONLY if parent is severed OR attachment point sits above cut plane
                for i in 1..graph.branches.len() {
                    if graph.branches.role[i] == BranchRole::Root {
                        continue;
                    }
                    if let Some(p) = graph.branches.parent[i] {
                        let pu = p.0 as usize;
                        if severed.get(pu).copied().unwrap_or(false) {
                            severed[i] = true;
                            graph.branches.dead[i] = true;
                            graph.branches.severed[i] = true;
                        } else if pu < graph.branches.len() {
                            let (ap, _, _) = graph.branches.sample(p, graph.branches.parent_t[i]);
                            if (ap - cut_origin).dot(n) > 0.04 {
                                severed[i] = true;
                                graph.branches.dead[i] = true;
                                graph.branches.severed[i] = true;
                            }
                        }
                    }
                }
                // Keep all lush foliage below/at cut plane while shearing everything cleanly above!
                let mut keep = Vec::with_capacity(graph.organs.len());
                for oi in 0..graph.organs.len() {
                    let hb = graph.organs.host_branch[oi].0 as usize;
                    let above = (graph.organs.position[oi] - cut_origin).dot(n) > 0.05;
                    if !severed.get(hb).copied().unwrap_or(false) && !above {
                        keep.push(oi);
                    }
                }
                if keep.len() < graph.organs.len() {
                    compact_organs(graph, &keep);
                }
                // Optional dormant lateral regrowth shoots (+ fresh foliage organs!) near cut boundary
                if *spawn_regrowth {
                    let new_regrowth: Vec<(BranchId, Vec3, Vec3)> = (1..graph.branches.len())
                        .filter(|&i| {
                            !severed[i]
                                && graph.branches.role[i] != BranchRole::Root
                                && graph
                                    .branches
                                    .points(BranchId(i as u32))
                                    .last()
                                    .map(|&p| (p - cut_origin).dot(n).abs() < 0.75)
                                    .unwrap_or(false)
                        })
                        .take(10)
                        .map(|i| {
                            let bid = BranchId(i as u32);
                            let (p, tan, _) = graph.branches.sample(bid, 0.85);
                            let out = (Vec3::new(tan.x, 0.0, tan.z).normalize_or(Vec3::X) * 0.82 + Vec3::Y * 0.25).normalize();
                            (bid, p, out)
                        })
                        .collect();
                    let pcnt = graph.prototypes.len();
                    for (idx, (parent, p0, dir)) in new_regrowth.into_iter().enumerate() {
                        let lin = graph.branches.lineage[parent.0 as usize].child(idx as u32 + 900, 0x9E60);
                        let p1 = p0 + dir * 0.42;
                        let p2 = p1 + (dir + Vec3::Y * 0.12).normalize() * 0.44;
                        let rbid = graph.branches.push_branch(
                            lin,
                            Some(parent),
                            0.85,
                            3,
                            BranchRole::Twig,
                            0.35,
                            0.9,
                            0.9,
                            &[p0, p1, p2],
                            &[0.016, 0.010, 0.004],
                            &[Vec3::Y; 3],
                        );
                        if pcnt > 0 {
                            let pid = sylva_core::ProtoId((idx % pcnt) as u16);
                            let rot = glam::Quat::from_rotation_arc(Vec3::Y, dir);
                            graph.organs.push(
                                lin.child(1, 0x9E61),
                                pid,
                                rbid,
                                0.9,
                                p2,
                                rot,
                                Vec3::splat(0.75),
                                0.4,
                                0.85,
                                idx as f32 * 0.7,
                                0.92,
                                sylva_core::BoneId::INVALID,
                            );
                        }
                    }
                }
            }
            EditOp::GuideSpline { target_role, points, strength } => {
                if points.len() < 2 {
                    continue;
                }
                let s = strength.clamp(0.0, 1.0);
                let guide: Vec<Vec3> = points.iter().map(|&p| Vec3::from_array(p)).collect();
                for i in 0..graph.branches.len() {
                    let match_role = match target_role.as_str() {
                        "trunk" => graph.branches.role[i] == BranchRole::Trunk,
                        "bough" => graph.branches.role[i] == BranchRole::Bough,
                        _ => graph.branches.role[i] == BranchRole::Trunk,
                    };
                    if !match_role {
                        continue;
                    }
                    let range = graph.branches.point_range[i].clone();
                    let len = (range.end - range.start).max(2) as usize;
                    for (k, pi) in (range.start as usize..range.end as usize).enumerate() {
                        let t = k as f32 / (len - 1) as f32;
                        let gpos = sample_guide(&guide, t);
                        graph.branches.pos[pi] = graph.branches.pos[pi].lerp(gpos, s);
                    }
                }
            }
            EditOp::ForceVolume { kind, center, half_extents } => {
                let c = Vec3::from_array(*center);
                let he = Vec3::from_array(*half_extents).max(Vec3::splat(0.1));
                for i in 0..graph.branches.len() {
                    if graph.branches.role[i] == BranchRole::Trunk
                        || graph.branches.role[i] == BranchRole::Root
                    {
                        continue;
                    }
                    let range = graph.branches.point_range[i].clone();
                    for pos in &mut graph.branches.pos[range.start as usize..range.end as usize] {
                        let p = *pos;
                        match kind {
                            sylva_core::ForceVolumeKind::TopiarySdf => {
                                *pos = Vec3::new(
                                    p.x.clamp(c.x - he.x, c.x + he.x),
                                    p.y.clamp(c.y - he.y, c.y + he.y),
                                    p.z.clamp(c.z - he.z, c.z + he.z),
                                );
                            }
                            sylva_core::ForceVolumeKind::AttractSphere => {
                                let d = c - p;
                                let dist = d.length();
                                if dist > 0.05 && dist < he.max_element() * 2.0 {
                                    *pos = p + d * 0.14;
                                }
                            }
                            sylva_core::ForceVolumeKind::RepelBox => {
                                let rel = p - c;
                                if rel.x.abs() < he.x && rel.y.abs() < he.y && rel.z.abs() < he.z {
                                    let dx = he.x - rel.x.abs();
                                    let dz = he.z - rel.z.abs();
                                    if dx < dz {
                                        pos.x = c.x + rel.x.signum() * he.x;
                                    } else {
                                        pos.z = c.z + rel.z.signum() * he.z;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    graph.recompute_bounds();
}

fn sample_guide(pts: &[Vec3], t: f32) -> Vec3 {
    let u = t.clamp(0.0, 1.0) * (pts.len() - 1) as f32;
    let i = (u.floor() as usize).min(pts.len() - 2);
    pts[i].lerp(pts[i + 1], u - i as f32)
}

fn compact_organs(graph: &mut PlantGraph, keep: &[usize]) {
    let o = &mut graph.organs;
    macro_rules! filt {
        ($field:ident) => {
            o.$field = keep.iter().map(|&i| o.$field[i]).collect();
        };
    }
    filt!(lineage);
    filt!(proto_id);
    filt!(host_branch);
    filt!(host_t);
    filt!(position);
    filt!(orientation);
    filt!(scale);
    filt!(age);
    filt!(seasonal_tint);
    filt!(wind_phase);
    filt!(occlusion_rank);
    filt!(bone_id);
}
