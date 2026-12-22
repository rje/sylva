//! Pałubicki et al. (2009) self-organizing broadleaf solver:
//! - Autonomous buds growing over discrete epochs
//! - Fixed-grid 3D voxel shadow propagation (`VoxelLightGrid`)
//! - Extended Borchert-Honda resource allocation parameterized by apical dominance
//! - Natural self-pruning of shaded interior shoots for authentic sky-holes
//! - Support for cascading pendulous whips (Weeping Willow & pendulous Silver Birch)

use crate::ortho_basis;
use crate::voxel_light::VoxelLightGrid;
use glam::{Quat, Vec3};
use sylva_core::{
    BoneId, BranchId, BranchRole, LineageId, PlantGraph, ProtoId, Season, SpeciesRecipe,
};

struct Bud {
    lineage: LineageId,
    branch_idx: usize,
    pos: Vec3,
    dir: Vec3,
    order: u8,
    age: u32,
    light: f32,
    vigor: f32,
    active: bool,
    #[allow(dead_code)]
    is_apical: bool,
}

struct BranchDraft {
    lineage: LineageId,
    parent: Option<usize>,
    parent_pt_idx: usize,
    order: u8,
    role: BranchRole,
    age: f32,
    vigor: f32,
    light_score: f32,
    dead: bool,
    pts: Vec<Vec3>,
    rads: Vec<f32>,
    ups: Vec<Vec3>,
}

pub fn grow_broadleaf(recipe: &SpeciesRecipe, seed: u64, age: f32, _season: Season) -> PlantGraph {
    let mut graph = PlantGraph {
        species_id: recipe.id.clone(),
        species_seed: seed,
        ..Default::default()
    };

    let root_lin = LineageId::root(seed);
    let mut rng = root_lin.rng(1);

    let g = &recipe.growth;
    let target_h = g.height * (0.42 + 0.58 * age);
    let crown_r = g.crown_radius * (0.40 + 0.60 * age);
    let lean = Vec3::from_array(g.trunk_lean);

    // 1. Grow main trunk from ground up to crown split height (plus subtle upper leader)
    let crown_start_y = target_h * g.crown_base;
    let trunk_top_y = if g.apical_dominance > 0.66 {
        // Excurrent/birch style keeps a taller curving central leader
        target_h * 0.74
    } else {
        // Decurrent oak/willow forks into major boughs lower down
        crown_start_y + target_h * 0.11
    };

    let trunk_segs = 16usize;
    let mut trunk_pts = Vec::with_capacity(trunk_segs);
    let mut trunk_rads = Vec::with_capacity(trunk_segs);
    let mut trunk_ups = Vec::with_capacity(trunk_segs);

    let mut cur = Vec3::ZERO;
    let mut dir = (Vec3::Y + lean * 0.55).normalize();
    let step_len = trunk_top_y / (trunk_segs - 1) as f32;
    for s in 0..trunk_segs {
        let t = s as f32 / (trunk_segs - 1) as f32;
        trunk_pts.push(cur);
        trunk_rads.push(g.trunk_radius * (1.0 - t * 0.68).max(0.28));
        trunk_ups.push(Vec3::Z);

        let wobble = Vec3::new(rng.signed(), 0.0, rng.signed()) * (g.gnarl * 0.22);
        let photo = (Vec3::Y * (0.35 + g.phototropism * 0.55)) + lean * (0.18 * (1.0 - t));
        dir = (dir + wobble + photo * 0.16).normalize();
        dir.y = dir.y.max(0.45);
        dir = dir.normalize();
        cur += dir * step_len;
    }

    let mut drafts: Vec<BranchDraft> = vec![BranchDraft {
        lineage: root_lin.child(0, 100),
        parent: None,
        parent_pt_idx: 0,
        order: 0,
        role: BranchRole::Trunk,
        age,
        vigor: 1.0,
        light_score: 1.0,
        dead: false,
        pts: trunk_pts,
        rads: trunk_rads,
        ups: trunk_ups,
    }];

    // 2. Initialize voxel shadow propagation grid over target crown volume
    let grid_min = Vec3::new(-crown_r * 1.45, 0.0, -crown_r * 1.45);
    let grid_max = Vec3::new(crown_r * 1.45, target_h * 1.25, crown_r * 1.45);
    let mut light_grid = VoxelLightGrid::new(40, grid_min, grid_max);

    // 3. Seed primary scaffold boughs (continuous single-polyline BranchDrafts anchored on trunk vertices!)
    let mut buds: Vec<Bud> = Vec::new();
    let bough_count = if g.apical_dominance > 0.66 {
        rng.range_u32(11, 15) // Airy tiered birch scaffold
    } else if g.pendulous_whips > 0.5 {
        rng.range_u32(6, 9) // Heavy arching weeping willow boughs
    } else {
        rng.range_u32(6, 8) // Classic massive English oak spreading boughs
    };

    let golden = 2.399_963_2_f32;
    let az_offset = rng.range(0.0, std::f32::consts::TAU);
    let spawn_lo = (crown_start_y / trunk_top_y).clamp(0.42, 0.88);
    let trunk_last_idx = drafts[0].pts.len() - 1;
    let add_core_zenith = g.apical_dominance <= 0.66;
    let total_boughs = bough_count + if add_core_zenith { 2 } else { 0 };

    for i in 0..total_boughs {
        let is_zenith_core = add_core_zenith && i >= bough_count;
        let frac = if bough_count > 1 {
            (i.min(bough_count - 1)) as f32 / (bough_count - 1) as f32
        } else {
            0.5
        };
        let parent_t = (spawn_lo + (1.0 - spawn_lo) * frac + rng.range(-0.04, 0.04)).clamp(0.38, 0.99);
        let raw_az = if is_zenith_core {
            az_offset + (i - bough_count) as f32 * std::f32::consts::PI + rng.range(-0.35, 0.35)
        } else {
            az_offset + i as f32 * golden + rng.range(-0.34, 0.34)
        };
        // Break uniform broccoli/lollipop domes with deterministic 3-lobe asymmetric sub-crown clusters & sky bays!
        let lobe_phase = az_offset * 1.7 + 0.6;
        let is_broadleaf_sculpt = g.apical_dominance <= 0.50 && g.pendulous_whips <= 0.2;
        let lobe_wave = if is_broadleaf_sculpt && !is_zenith_core {
            (0.60 + 0.78 * ((raw_az * 3.0 + lobe_phase).sin() * 0.5 + 0.5)) * rng.range(0.84, 1.18)
        } else {
            1.0
        };
        let az = if is_broadleaf_sculpt && !is_zenith_core {
            // Pull limbs slightly into distinct sub-crown arms so wide sky bays open up between clusters
            raw_az + (raw_az * 3.0 + lobe_phase).cos() * 0.26
        } else {
            raw_az
        };
        let radial = Vec3::new(az.cos(), 0.0, az.sin());

        let is_maple_tiered = g.apical_dominance < 0.40 && g.gnarl > 0.58 && g.gravitropism <= 0.02;
        let base_ang = (g.branch_angle_deg + rng.range(-g.branch_angle_var_deg, g.branch_angle_var_deg))
            .clamp(22.0, 84.0)
            .to_radians();
        let angle = if is_zenith_core {
            // Fill the overhead crown zenith (eliminates top-down impostor bald donut hole!)
            rng.range(0.28, 0.52)
        } else if is_maple_tiered {
            // Wide horizontal tiered Acer palmatum cloud pads
            (base_ang * (1.28 - 0.30 * frac)).clamp(0.72, 1.44)
        } else if i + 1 == bough_count && g.apical_dominance <= 0.66 {
            (base_ang * 0.45).min(0.42)
        } else if is_broadleaf_sculpt {
            (base_ang * (1.18 - 0.40 * frac) + rng.range(-0.14, 0.16)).clamp(0.42, 1.42)
        } else {
            base_ang * (1.14 - 0.36 * frac)
        };
        let attach_idx = if is_zenith_core || (i + 1 == bough_count && g.apical_dominance <= 0.66) {
            trunk_last_idx
        } else {
            let base_i = ((parent_t * trunk_last_idx as f32).round() as usize).clamp(1, trunk_last_idx);
            if g.apical_dominance < 0.45 && bough_count >= 5 {
                // Stagger low-forking Japanese maple scaffolds cleanly so limbs never pile onto one node
                ((base_i + (i as usize % 2)).min(trunk_last_idx)).max(1)
            } else {
                base_i
            }
        };
        let p0 = drafts[0].pts[attach_idx];
        let p_tan = (drafts[0].pts[attach_idx] - drafts[0].pts[attach_idx - 1]).normalize_or(Vec3::Y);
        let bdir = (p_tan * angle.cos() + radial * angle.sin()).normalize();

        let b_lin = root_lin.child(i + 1, 200);
        let seg_len = (crown_r * (0.31 - 0.10 * frac) * lobe_wave).clamp(0.65, 2.65);
        let (pts, rads, ups, end_p, end_d) = grow_curved_segment(
            p0,
            bdir,
            seg_len,
            5,
            g.gnarl * 1.15,
            g.gravitropism * (0.45 + 0.55 * frac),
            g.phototropism * 0.4,
            0.14,
            g.pendulous_whips <= 0.5,
            b_lin.rng(11),
        );

        let b_idx = drafts.len();
        drafts.push(BranchDraft {
            lineage: b_lin,
            parent: Some(0),
            parent_pt_idx: attach_idx,
            order: 1,
            role: BranchRole::Bough,
            age,
            vigor: 1.0 - 0.25 * frac,
            light_score: 0.95,
            dead: false,
            pts,
            rads,
            ups,
        });
        light_grid.deposit_shadow(end_p, 0.35);

        buds.push(Bud {
            lineage: b_lin.child(0, 300),
            branch_idx: b_idx,
            pos: end_p,
            dir: end_d,
            order: 1,
            age: 0,
            light: 1.0,
            vigor: 1.0 - 0.15 * frac,
            active: true,
            is_apical: true,
        });
    }

    // Keep trunk leader bud active for birch / tall crowns (extends trunk_idx=0 continuously!)
    if g.apical_dominance > 0.62 {
        let tp = drafts[0].pts[trunk_last_idx];
        let td = (tp - drafts[0].pts[trunk_last_idx - 1]).normalize_or(Vec3::Y);
        buds.push(Bud {
            lineage: root_lin.child(999, 250),
            branch_idx: 0,
            pos: tp,
            dir: td,
            order: 1,
            age: 0,
            light: 1.0,
            vigor: 0.95,
            active: true,
            is_apical: true,
        });
    }

    // 4. Self-organizing growth epochs extending branches IN PLACE (zero chopped end-to-end segments!)
    let epochs = g.epochs.clamp(4, 14);
    let max_branches = g.max_branches.max(48) as usize;
    let max_order = g.max_order.clamp(2, 5);

    let is_whip_species = g.pendulous_whips > 0.5;
    for epoch in 0..epochs {
        if drafts.len() >= max_branches {
            break;
        }
        let efrac = epoch as f32 / epochs as f32;

        light_grid.clear();
        for b in &buds {
            if b.active {
                light_grid.deposit_shadow(b.pos, 0.55);
            }
        }
        for d in &drafts {
            if d.order >= 2 && !d.pts.is_empty() {
                let mid = d.pts[(d.pts.len() * 3) / 4];
                light_grid.deposit_shadow(mid, 0.30);
            }
        }

        let mut new_buds: Vec<Bud> = Vec::new();
        for bud in &mut buds {
            if !bud.active {
                continue;
            }
            let mut q = light_grid.light_at(bud.pos);
            let h_rel = (bud.pos.y - crown_start_y) / (target_h - crown_start_y).max(1.0);
            let r_horiz = Vec3::new(bud.pos.x, 0.0, bud.pos.z).length();
            let env_mult = if g.apical_dominance > 0.66 {
                (1.0 - (h_rel - 0.45).powi(2) * 1.4).max(0.28)
            } else if g.pendulous_whips > 0.5 {
                (1.0 - (h_rel - 0.35).powi(2) * 1.6).max(0.32)
            } else {
                (1.0 - (h_rel - 0.52).powi(2) * 1.15).max(0.35)
            };
            let env_r = crown_r * env_mult;
            if r_horiz > env_r * 1.18 {
                q *= 0.25;
            }
            if bud.pos.y > target_h * 1.12 {
                q *= 0.28;
            }
            bud.light = q;

            if !is_whip_species && bud.order >= 2 && bud.pos.y < crown_start_y * 0.92 {
                bud.active = false;
                continue;
            }
            let prune_thresh = g.self_prune_light * (0.45 + 0.75 * efrac);
            if q < prune_thresh && bud.order >= 2 {
                bud.active = false;
                if epoch > 2 && bud.pos.y < target_h * 0.58 && bud.lineage.rng(91).chance(0.22) {
                    drafts[bud.branch_idx].dead = true;
                }
                continue;
            }

            let mut brng = bud.lineage.rng(epoch as u64 * 31 + 7);
            let shoot_len = (crown_r * (0.23 - 0.11 * efrac) * (0.72 + 0.45 * q))
                .clamp(0.32, 1.45);
            let l_grad = light_grid.light_gradient(bud.pos);
            let out_rad = Vec3::new(bud.pos.x, 0.0, bud.pos.z).normalize_or_zero();
            let pull_in = if r_horiz > env_r {
                -out_rad * if is_whip_species { 0.45 } else { 0.18 }
            } else {
                Vec3::ZERO
            };

            let mut steer = (bud.dir * 0.72
                + l_grad * (g.phototropism * 0.48)
                + Vec3::Y * (g.gravitropism * 0.34)
                + pull_in
                + brng.unit_vec3() * (g.gnarl * 0.32))
                .normalize();
            if !is_whip_species {
                if r_horiz > 0.6 && steer.dot(out_rad) < -0.25 {
                    steer = (steer + out_rad * 0.65 + Vec3::Y * 0.35).normalize();
                }
                steer.y = steer.y.max(-0.18);
                steer = steer.normalize_or(Vec3::Y);
            }

            let next_order = (bud.order + 1).min(max_order);
            let child_lin = bud.lineage.child(epoch * 3 + 1, 501);
            let (pts, rads, ups, end_p, end_d) = grow_curved_segment(
                bud.pos,
                steer,
                shoot_len,
                5,
                g.gnarl * (0.8 + 0.25 * efrac),
                g.gravitropism,
                g.phototropism * 0.5,
                (0.075 * (1.0 - efrac * 0.55)).max(0.012),
                !is_whip_species,
                child_lin.rng(17),
            );

            // EXTEND EXISTING BranchDraft IN PLACE (true continuous polyline — zero mid-bough caps/steps!)
            let host_idx = bud.branch_idx;
            let seg_start_idx = drafts[host_idx].pts.len().saturating_sub(1);
            drafts[host_idx].pts.extend_from_slice(&pts[1..]);
            drafts[host_idx].rads.extend_from_slice(&rads[1..]);
            drafts[host_idx].ups.extend_from_slice(&ups[1..]);
            drafts[host_idx].light_score = q;
            let seg_end_idx = drafts[host_idx].pts.len() - 1;
            bud.active = false;

            // Keep apical continuation on the SAME continuous `host_idx`!
            new_buds.push(Bud {
                lineage: child_lin.child(0, 601),
                branch_idx: host_idx,
                pos: end_p,
                dir: end_d,
                order: bud.order,
                age: bud.age + 1,
                light: q,
                vigor: bud.vigor * (0.72 + 0.28 * g.apical_dominance),
                active: true,
                is_apical: true,
            });

            // Lateral fork buds (spawn genuine NEW BranchDraft anchored at exact interior vertex!)
            let lat_count = if q > 0.56 && epoch < epochs - 1 && drafts[host_idx].order < max_order {
                if brng.chance(0.58) { 2 } else { 1 }
            } else if q > 0.30 && epoch < epochs - 1 && drafts[host_idx].order < max_order {
                1
            } else {
                0
            };

            let (u, v) = ortho_basis(bud.dir);
            let base_az = brng.range(0.0, std::f32::consts::TAU);
            for li in 0..lat_count {
                if drafts.len() >= max_branches {
                    break;
                }
                let az = base_az + li as f32 * (std::f32::consts::PI * brng.range(0.75, 1.25));
                let radial = (u * az.cos() + v * az.sin()).normalize();
                let fang = (g.branch_angle_deg + brng.range(-g.branch_angle_var_deg, g.branch_angle_var_deg))
                    .clamp(18.0, 82.0)
                    .to_radians();
                let mut lat_dir = (bud.dir * fang.cos() + radial * fang.sin()
                    + Vec3::Y * (g.gravitropism * 0.20)
                    + pull_in * 0.5)
                    .normalize();
                if !is_whip_species {
                    if r_horiz > 0.6 && lat_dir.dot(out_rad) < -0.25 {
                        lat_dir = (lat_dir + out_rad * 0.60 + Vec3::Y * 0.35).normalize();
                    }
                    lat_dir.y = lat_dir.y.max(-0.18);
                    lat_dir = lat_dir.normalize_or(Vec3::Y);
                }
                let lat_t = brng.range(0.25, 0.85);
                let attach_idx = (seg_start_idx
                    + ((seg_end_idx - seg_start_idx) as f32 * lat_t).round() as usize)
                    .clamp(1, seg_end_idx);
                let lp = drafts[host_idx].pts[attach_idx];
                let lat_order = (drafts[host_idx].order + 1).min(max_order);
                let lat_lin = bud.lineage.child(epoch * 3 + 2 + li, 701);
                let lat_len = shoot_len * brng.range(0.68, 0.96);
                let (lpts, lrads, lups, lend_p, lend_d) = grow_curved_segment(
                    lp,
                    lat_dir,
                    lat_len,
                    5,
                    g.gnarl * 1.05,
                    g.gravitropism,
                    g.phototropism * 0.45,
                    (0.055 * (1.0 - efrac * 0.55)).max(0.010),
                    !is_whip_species,
                    lat_lin.rng(23),
                );
                let l_idx = drafts.len();
                drafts.push(BranchDraft {
                    lineage: lat_lin,
                    parent: Some(host_idx),
                    parent_pt_idx: attach_idx,
                    order: lat_order,
                    role: if lat_order >= 3 { BranchRole::Twig } else { BranchRole::Branch },
                    age: (1.0 - efrac) * age,
                    vigor: bud.vigor * (1.0 - g.apical_dominance * 0.65),
                    light_score: q,
                    dead: false,
                    pts: lpts,
                    rads: lrads,
                    ups: lups,
                });
                new_buds.push(Bud {
                    lineage: lat_lin.child(0, 801),
                    branch_idx: l_idx,
                    pos: lend_p,
                    dir: lend_d,
                    order: next_order,
                    age: bud.age + 1,
                    light: q,
                    vigor: bud.vigor * 0.80,
                    active: true,
                    is_apical: false,
                });
            }
        }
        buds.extend(new_buds);
        if buds.len() > max_branches {
            let start = buds.len() - max_branches;
            buds.drain(0..start);
        }
    }

    // 5. Gentle Laplacian smoothing on interior vertices + exact parent re-anchoring (0.000m gaps!)
    for d in &mut drafts {
        let len = d.pts.len();
        if len >= 3 {
            let prev = d.pts.clone();
            for k in 1..(len - 1) {
                d.pts[k] = prev[k - 1] * 0.20 + prev[k] * 0.60 + prev[k + 1] * 0.20;
            }
        }
    }
    for i in 1..drafts.len() {
        if let Some(pi) = drafts[i].parent {
            let p_idx = drafts[i].parent_pt_idx.min(drafts[pi].pts.len().saturating_sub(1));
            drafts[i].parent_pt_idx = p_idx;
            let anchor = drafts[pi].pts[p_idx];
            if !drafts[i].pts.is_empty() {
                drafts[i].pts[0] = anchor;
            }
        }
    }
    for d in &drafts {
        let (parent_bid, parent_t) = if let Some(pi) = d.parent {
            let plen = drafts[pi].pts.len();
            let pt = d.parent_pt_idx as f32 / (plen - 1).max(1) as f32;
            (Some(BranchId(pi as u32)), pt.clamp(0.0, 1.0))
        } else {
            (None, 0.0)
        };
        let bid = graph.branches.push_branch(
            d.lineage,
            parent_bid,
            parent_t,
            d.order,
            d.role,
            d.age,
            d.vigor,
            d.light_score,
            &d.pts,
            &d.rads,
            &d.ups,
        );
        graph.branches.dead[bid.0 as usize] = d.dead;
        if !is_whip_species && d.order >= 2 && !d.pts.is_empty() {
            let mid_y = d.pts[d.pts.len() / 2].y;
            let min_y = d.pts.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
            if mid_y < crown_start_y * 0.88 || min_y < crown_start_y * 0.72 {
                if let Some(sv) = graph.branches.severed.get_mut(bid.0 as usize) {
                    *sv = true;
                }
            }
        }
    }

    // Exposed basal root tendrils
    crate::add_exposed_roots(&mut graph, recipe, root_lin, age);

    // 6. Optional pendulous cascading whips (signature of Weeping Willow & delicate Silver Birch tips)
    if g.pendulous_whips > 0.05 {
        let whip_prob = g.pendulous_whips.clamp(0.0, 1.0);
        let base_count = graph.branches.len();
        for i in 0..base_count {
            let bid = BranchId(i as u32);
            let order = graph.branches.order[i];
            if order < 1 || graph.branches.dead[i] || graph.branches.role[i] == BranchRole::Root {
                continue;
            }
            let lin = graph.branches.lineage[i];
            let mut wrng = lin.rng(0xD800);
            let count = if whip_prob > 0.7 {
                wrng.range_u32(2, 5)
            } else if wrng.chance(whip_prob) {
                if order == 1 { 2 } else { 1 }
            } else {
                0
            };
            for wi in 0..count {
                let wt = if order == 1 { wrng.range(0.45, 1.0) } else { wrng.range(0.28, 1.0) };
                let (wp, wtan, _) = graph.branches.sample(bid, wt);
                // Keep pendulous whips cleanly outside the trunk & root flare radius!
                let rad_wp = Vec3::new(wp.x, 0.0, wp.z);
                if rad_wp.length_squared() < 2.1 * 2.1 {
                    continue;
                }
                if wp.y < target_h * 0.30 {
                    continue;
                }
                let max_drop = (wp.y - 0.82).max(0.5);
                // Undulating staggered curtain lengths so gnarled boughs peek through framing bays
                let bay = (wp.z.atan2(wp.x) * 3.0).sin() * 0.28 + 0.85;
                let wlen = (g.whip_length * wrng.range(0.55, 1.12) * bay * (0.55 + 0.45 * age)).min(max_drop);
                let steps = 16usize;
                let mut wpts = Vec::with_capacity(steps);
                let mut wrads = Vec::with_capacity(steps);
                let mut wups = Vec::with_capacity(steps);
                let mut cur_p = wp;
                let rad_out = rad_wp.normalize_or(Vec3::X);
                let out = (rad_out * 0.72 + wtan * 0.28 + Vec3::new(wrng.signed(), 0.0, wrng.signed()) * 0.16).normalize();
                let mut cur_d = (out * 0.56 - Vec3::Y * 0.83).normalize();
                let dl = wlen / (steps - 1) as f32;
                let min_rad_clear = (g.trunk_radius * 3.5 + 1.85).max(2.65);
                for s in 0..steps {
                    let st = s as f32 / (steps - 1) as f32;
                    // Terminate cleanly above ground — ZERO horizontal ground-skimming or soil clipping!
                    if s >= 2 && cur_p.y < 0.78 {
                        break;
                    }
                    let r_xz = (cur_p.x * cur_p.x + cur_p.z * cur_p.z).sqrt();
                    if cur_p.y < 4.0 && r_xz < min_rad_clear && r_xz > 1e-3 {
                        let push = min_rad_clear / r_xz;
                        cur_p.x *= push;
                        cur_p.z *= push;
                    }
                    wpts.push(cur_p);
                    // Keep winter whip tips >= 14mm radius so curtains read as unbroken woody strands!
                    wrads.push((0.020 * (1.0 - st * 0.28)).max(0.014));
                    wups.push(Vec3::X);
                    // Gentle sinuous S-curve sway (kills ruler-straight wire sticks on birch/willow!)
                    let s_phase = wi as f32 * 1.9 + wp.x * 2.1;
                    let sway = Vec3::new(
                        wrng.signed() * 0.05 + (st * 5.2 + s_phase).sin() * 0.09,
                        0.0,
                        wrng.signed() * 0.05 + (st * 4.7 + s_phase).cos() * 0.09,
                    );
                    let target_d = (out * (0.35 * (1.0 - st)) - Vec3::Y * (0.85 + 0.9 * st) + sway).normalize();
                    cur_d = cur_d.lerp(target_d, 0.32).normalize();
                    if s + 1 < steps {
                        cur_p += cur_d * dl;
                    }
                }
                if wpts.len() < 3 {
                    continue;
                }
                graph.branches.push_branch(
                    lin.child(wi + 10, 0xD801),
                    Some(bid),
                    wt,
                    order.saturating_add(1),
                    BranchRole::Whip,
                    age * 0.5,
                    0.8,
                    graph.branches.light_score[i],
                    &wpts,
                    &wrads,
                    &wups,
                );
            }
        }
    }

    graph
}

#[allow(clippy::too_many_arguments)]
fn grow_curved_segment(
    start: Vec3,
    init_dir: Vec3,
    length: f32,
    steps: usize,
    gnarl: f32,
    gravitropism: f32,
    phototropism: f32,
    start_r: f32,
    clamp_downward: bool,
    mut rng: sylva_core::LineageRng,
) -> (Vec<Vec3>, Vec<f32>, Vec<Vec3>, Vec3, Vec3) {
    let steps = steps.max(3);
    let dl = length / (steps - 1) as f32;
    let mut pts = Vec::with_capacity(steps);
    let mut rads = Vec::with_capacity(steps);
    let mut ups = Vec::with_capacity(steps);
    let mut p = start;
    let mut d = init_dir.normalize_or(Vec3::Y);
    let up_hint = if d.y.abs() < 0.9 { Vec3::Y } else { Vec3::Z };

    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        pts.push(p);
        rads.push((start_r * (1.0 - t * 0.35)).max(0.008));
        ups.push(up_hint);
        if i + 1 < steps {
            let jitter = rng.unit_vec3() * (gnarl * 0.24);
            d = (d + jitter + Vec3::Y * (gravitropism * 0.14 + phototropism * 0.10)).normalize();
            if clamp_downward {
                d.y = d.y.max(-0.18);
                d = d.normalize_or(Vec3::Y);
            }
            p += d * dl;
        }
    }
    let end_p = *pts.last().unwrap_or(&start);
    (pts, rads, ups, end_p, d)
}

/// Scatter Synthetic Silviculture twig/leaf prototypes across terminal branches & whips.
pub fn populate_broadleaf_organs(
    graph: &mut PlantGraph,
    recipe: &SpeciesRecipe,
    seed: u64,
    season: Season,
) {
    let b_density = recipe.foliage.effective_density(season);
    if b_density <= 0.01 || graph.prototypes.is_empty() {
        return;
    }
    let season_mult = season.leaf_density_mult().clamp(0.0, 1.0);
    let density = recipe.foliage.canopy_density.max(0.0);
    let proto_count = graph.prototypes.len();
    let _max_order = graph.branches.order.iter().copied().max().unwrap_or(1);
    let twig_scale = recipe.foliage.twig_length.clamp(0.45, 2.5);
    let crown_center = Vec3::new(0.0, recipe.growth.height * 0.62, 0.0);
    let root_lin = LineageId::root(seed);
    let _is_willow = recipe.growth.pendulous_whips > 0.5;

    let branch_count = graph.branches.len();
    for i in 0..branch_count {
        let bid = BranchId(i as u32);
        let order = graph.branches.order[i];
        let role = graph.branches.role[i];
        if graph.branches.dead[i] || role == BranchRole::Trunk || role == BranchRole::Root {
            continue;
        }
        // Continuous polylines: scatter organs on outer bough tips, outer branches, twigs & whips!
        let is_whip = role == BranchRole::Whip;
        if !is_whip && order == 0 {
            continue;
        }

        let lin = graph.branches.lineage[i];
        let mut rng = lin.rng(0xF011);
        let light = graph.branches.light_score[i];

        let (t_lo, slots): (f32, usize) = if is_whip {
            (0.08, ((6.0 * density).round() as usize).clamp(2, 10))
        } else if order == 1 {
            (0.68, ((3.0 * density).round() as usize).clamp(1, 5))
        } else if order == 2 {
            (0.40, ((4.5 * density).round() as usize).clamp(2, 7))
        } else {
            (0.22, ((4.5 * density).round() as usize).clamp(2, 7))
        };

        for s in 0..slots {
            // Honor season.leaf_density_mult() probabilistically so Spring/Autumn visibly thin out!
            if season_mult < 0.999 && !rng.chance(season_mult) {
                continue;
            }
            let t = (t_lo + (1.0 - t_lo) * (s as f32 / slots.max(1) as f32) + rng.range(-0.04, 0.04))
                .clamp(0.05, 1.0);

            let (pos, tan, _rad) = graph.branches.sample(bid, t);
            // Prevent epicormic root-flare, lower-trunk, and inward trunk-wrapping leaf clumps!
            let h_frac_org = pos.y / recipe.growth.height.max(1.0);
            let r_horiz = (pos.x * pos.x + pos.z * pos.z).sqrt();
            let rad_dir = Vec3::new(pos.x, 0.0, pos.z).normalize_or_zero();
            let inward = r_horiz < recipe.growth.trunk_radius * 3.8 && tan.dot(rad_dir) < -0.25;
            if !is_whip
                && (inward
                    || pos.y < recipe.growth.height * recipe.growth.crown_base * 0.92
                    || (h_frac_org < 0.42 && r_horiz < recipe.growth.trunk_radius * 2.2))
            {
                continue;
            }
            let out_from_center = (pos - crown_center).normalize_or(Vec3::Y);

            // Phototropic lift & natural outward tilt
            let aim = if is_whip {
                // Keep willow foliage curtain streaming cleanly downward
                (-Vec3::Y * 0.92 + rng.unit_vec3() * 0.16).normalize()
            } else {
                (tan * 0.58 + out_from_center * 0.30 + Vec3::Y * 0.28 + rng.unit_vec3() * 0.32)
                    .normalize()
            };

            let rot_align = Quat::from_rotation_arc(Vec3::Y, aim);
            let roll = Quat::from_axis_angle(aim, rng.range(0.0, std::f32::consts::TAU));
            let orient = roll * rot_align;

            let sc_base = if is_whip {
                twig_scale * rng.range(0.72, 1.12)
            } else {
                twig_scale * rng.range(0.78, 1.24) * (0.85 + 0.28 * light)
            };
            let scale = Vec3::new(
                sc_base * rng.range(0.90, 1.12),
                sc_base * rng.range(0.90, 1.14),
                sc_base * rng.range(0.90, 1.12),
            );

            // Pick prototype bucket loosely correlated with light exposure + jitter to prevent repetition
            let bucket = ((light * (proto_count - 1) as f32) + rng.range(-3.0, 3.0))
                .round()
                .clamp(0.0, (proto_count - 1) as f32) as u16;

            let dist_norm = ((pos - crown_center).length() / recipe.growth.crown_radius.max(1.0)).clamp(0.0, 1.0);
            let occ_rank = (0.55 * light + 0.45 * dist_norm).clamp(0.0, 1.0);
            let tint = rng.range(0.0, 1.0);
            let phase = root_lin.child(i as u32 * 13 + s as u32, 0xCAFE).rng(1).next_f32()
                * std::f32::consts::TAU;

            graph.organs.push(
                lin.child(s as u32, 0xF022),
                ProtoId(bucket),
                bid,
                t,
                pos,
                orient,
                scale,
                0.75 + 0.25 * rng.next_f32(),
                tint,
                phase,
                occ_rank,
                BoneId::INVALID,
            );
        }
    }
}
