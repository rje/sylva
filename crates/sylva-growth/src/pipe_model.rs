//! Pipe Model Theory & Da Vinci cross-sectional area conservation
//! (`r_parent^n = sum(r_child^n) + r_offset^n`) computed in a single
//! reverse-topological pass over the flat SoA `BranchTable`.

use sylva_core::{BranchId, BranchRole, PlantGraph, SpeciesRecipe};

pub fn apply_pipe_model(graph: &mut PlantGraph, recipe: &SpeciesRecipe) {
    let n = graph.branches.len();
    if n == 0 {
        return;
    }

    let exp = recipe.growth.pipe_exponent.clamp(1.8, 3.0);
    let inv_exp = 1.0 / exp;
    let tip_r_min = match recipe.solver {
        sylva_core::GrowthSolver::ConiferWhorled => 0.008,
        _ => 0.009,
    };

    // Build children adjacency lists (parents always have smaller index than children
    // in our growth solvers, so iterating n-1..0 is strictly topological).
    let mut children: Vec<Vec<BranchId>> = vec![Vec::new(); n];
    for i in 0..n {
        if let Some(p) = graph.branches.parent[i] {
            if (p.0 as usize) < n && graph.branches.role[i] != BranchRole::Root {
                children[p.0 as usize].push(BranchId(i as u32));
            }
        }
    }

    let mut base_r = vec![tip_r_min; n];

    for i in (0..n).rev() {
        let role = graph.branches.role[i];
        if role == BranchRole::Root {
            // Preserve exposed root sculpted radius
            let rads = graph.branches.radii(BranchId(i as u32));
            base_r[i] = rads.first().copied().unwrap_or(0.06);
            continue;
        }
        if role == BranchRole::Whip {
            let rads = graph.branches.radii_mut(BranchId(i as u32));
            let len = rads.len().max(1);
            for (k, r) in rads.iter_mut().enumerate() {
                let t = k as f32 / (len - 1).max(1) as f32;
                *r = (0.011 * (1.0 - t * 0.65)).max(0.003);
            }
            base_r[i] = 0.011;
            continue;
        }

        let bid = BranchId(i as u32);
        let orig_base = graph.branches.radii(bid).first().copied().unwrap_or(tip_r_min);
        let child_ids = &children[i];

        if child_ids.is_empty() {
            let tip_r = if graph.branches.dead[i] {
                orig_base.max(0.015)
            } else {
                tip_r_min.max(orig_base * 0.45).min(0.028)
            };
            let rads = graph.branches.radii_mut(bid);
            let len = rads.len().max(1);
            for (k, r) in rads.iter_mut().enumerate() {
                let t = k as f32 / (len - 1).max(1) as f32;
                *r = (tip_r * (1.0 - 0.58 * t)).max(0.004);
            }
            base_r[i] = tip_r;
        } else {
            // Sort children by attachment t and accumulate Pipe Model area from tip to base.
            let pts_len = graph.branches.points(bid).len();
            if pts_len == 0 {
                continue;
            }
            let mut acc_area = tip_r_min.powf(exp);
            let mut per_pt = vec![acc_area; pts_len];

            let mut sorted_children: Vec<(f32, f32)> = child_ids
                .iter()
                .map(|c| {
                    let t = graph.branches.parent_t[c.0 as usize].clamp(0.0, 1.0);
                    let cr = base_r[c.0 as usize];
                    let weight = if graph.branches.role[c.0 as usize] == BranchRole::Whip {
                        0.32
                    } else if graph.branches.dead[c.0 as usize] {
                        0.45
                    } else {
                        1.0
                    };
                    (t, cr.powf(exp) * weight)
                })
                .collect();
            sorted_children.sort_by(|a, b| b.0.total_cmp(&a.0));

            let mut ci = 0;
            for k in (0..pts_len).rev() {
                let t = k as f32 / (pts_len - 1).max(1) as f32;
                while ci < sorted_children.len() && sorted_children[ci].0 >= t - 0.001 {
                    acc_area += sorted_children[ci].1 * 1.06;
                    ci += 1;
                }
                per_pt[k] = acc_area;
                // Gentle structural taper between junctions
                acc_area *= 1.018;
            }
            while ci < sorted_children.len() {
                acc_area += sorted_children[ci].1 * 1.06;
                ci += 1;
            }
            per_pt[0] = acc_area.max(per_pt[0]);

            // Smooth discrete Pipe Model jumps across forks & enforce reverse monotonicity
            if pts_len >= 3 {
                for _ in 0..2 {
                    let prev = per_pt.clone();
                    for k in 1..(pts_len - 1) {
                        per_pt[k] = 0.25 * prev[k - 1] + 0.50 * prev[k] + 0.25 * prev[k + 1];
                    }
                }
                for k in (0..pts_len - 1).rev() {
                    per_pt[k] = per_pt[k].max(per_pt[k + 1]);
                }
            }

            // Blend pipe-model radius with species target trunk radius for order 0
            let is_trunk = role == BranchRole::Trunk;
            let target_base = recipe.growth.trunk_radius * (0.45 + 0.55 * recipe.age.clamp(0.2, 1.5));
            let computed_base = per_pt[0].powf(inv_exp);
            let scale_mult = if is_trunk && computed_base > 1e-4 {
                (target_base / computed_base).clamp(0.65, 1.65)
            } else {
                1.0
            };

            let rads = graph.branches.radii_mut(bid);
            for (k, r) in rads.iter_mut().enumerate() {
                let mut v = per_pt[k].powf(inv_exp) * scale_mult;
                if is_trunk {
                    let t = k as f32 / (pts_len - 1).max(1) as f32;
                    // Smooth base root flare along bottom 18% of trunk
                    let flare = (-t * 12.5).exp() * recipe.growth.root_flare * 0.45;
                    v *= 1.0 + flare;
                }
                *r = v.max(0.005);
            }
            base_r[i] = rads[0];

            // Ensure smooth trunk->bough visual continuity (no skinny peg junctions!)
            for &c in child_ids {
                let ct = graph.branches.parent_t[c.0 as usize].clamp(0.0, 1.0);
                let (_, _, pr) = graph.branches.sample(bid, ct);
                let max_cr = pr * 0.84;
                let min_cr = if is_trunk && graph.branches.role[c.0 as usize] == BranchRole::Bough {
                    pr * 0.46
                } else {
                    0.0
                };
                let c_rads = graph.branches.radii_mut(c);
                if let Some(&first) = c_rads.first() {
                    let target_first = first.clamp(min_cr, max_cr);
                    if first > 1e-4 && (target_first - first).abs() > 1e-4 {
                        let s = target_first / first;
                        for r in c_rads.iter_mut() {
                            *r = (*r * s).max(0.004);
                        }
                        base_r[c.0 as usize] = c_rads[0];
                    }
                }
            }
        }
    }
}
