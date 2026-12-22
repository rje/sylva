//! Structural `UsdSkel` hierarchy & physical wind-rigging attribute baker.
//!
//! Produces 32–96 clean structural bones for hero trees (4–12 for smaller plants)
//! with `rest_local`, `bind_world`, Pipe-Model `mass_kg`, `center_of_mass`,
//! accumulated downstream canopy `wind_area_m2`, and bending `stiffness`.
//! Also assigns every branch and `OrganInstanceTable` entry to its host `BoneId`.

use glam::{Mat4, Quat, Vec3};
use sylva_core::{BoneId, BranchId, BranchRole, PlantGraph, SkeletonRig, SpeciesRecipe};

const MAX_TREE_BONES: usize = 96;
const WOOD_DENSITY_KG_M3: f32 = 720.0;

pub fn build_skeleton_rig(graph: &mut PlantGraph, recipe: &SpeciesRecipe) {
    let bcount = graph.branches.len();
    let mut rig = SkeletonRig::default();

    // Small/specialized plants without deep branching trees get a crisp 4-bone articulated sway rig.
    if bcount <= 2 {
        let h = graph.height().max(0.15);
        let bmin_y = graph.bounds_min.y.max(-0.05);
        let names = ["Root", "Stem_0", "Stem_1", "Crown"];
        let mass_base = (h * recipe.growth.trunk_radius.max(0.03).powi(2) * 180.0).max(0.35);
        let area_base = ((graph.bounds_max.x - graph.bounds_min.x) * h * 0.45).max(0.08);
        let mut prev_world = Mat4::IDENTITY;

        for (i, &name) in names.iter().enumerate() {
            let t = i as f32 / (names.len() - 1) as f32;
            let y = bmin_y + h * t;
            let world = Mat4::from_translation(Vec3::new(0.0, y, 0.0));
            let parent = if i == 0 { -1 } else { (i - 1) as i32 };
            let local = if i == 0 {
                world
            } else {
                prev_world.inverse() * world
            };
            prev_world = world;

            rig.names.push(name.to_string());
            rig.parents.push(parent);
            rig.rest_local.push(local);
            rig.bind_world.push(world);
            rig.mass_kg.push((mass_base * (1.0 - t * 0.55)).max(0.1));
            rig.center_of_mass.push(Vec3::new(0.0, y + h * 0.12, 0.0));
            rig.wind_area_m2.push((area_base * (1.0 - t * 0.35)).max(0.05));
            rig.stiffness.push((1.0 - t * 0.72).clamp(0.12, 1.0));
            rig.branch_order.push(i.min(3) as u8);
        }
        for bid in 0..bcount {
            graph.branches.bone_id[bid] = BoneId(1);
        }
        for oi in 0..graph.organs.len() {
            let yf = ((graph.organs.position[oi].y - bmin_y) / h).clamp(0.0, 1.0);
            let bi = ((yf * 3.0).round() as u16).min(3);
            graph.organs.bone_id[oi] = BoneId(bi);
        }
        graph.skeleton = rig;
        return;
    }

    // Hero tree structural skeleton:
    // 1. Subdivide trunk (BranchId(0)) into 10 spine bones for conifers (6 for broadleafs)
    let mut branch_to_bone: Vec<BoneId> = vec![BoneId::INVALID; bcount];
    let mut branch_bone_chain: Vec<Vec<(f32, BoneId)>> = vec![Vec::new(); bcount];
    let trunk_len = graph.branches.points(BranchId(0)).len();
    let desired_trunk = if recipe.solver == sylva_core::GrowthSolver::ConiferWhorled { 10usize } else { 6usize };
    let trunk_segs = desired_trunk.min(trunk_len.max(2) - 1);
    let mut trunk_bone_ids = Vec::with_capacity(trunk_segs);

    let mut parent_bone = -1i32;
    let mut prev_pos = Vec3::ZERO;
    for s in 0..trunk_segs {
        let t0 = s as f32 / trunk_segs as f32;
        let t1 = (s + 1) as f32 / trunk_segs as f32;
        let (p0, dir, r0) = graph.branches.sample(BranchId(0), t0);
        let (p1, _, r1) = graph.branches.sample(BranchId(0), t1);
        let seg_len = (p1 - p0).length().max(0.05);
        let r_avg = 0.5 * (r0 + r1);
        let mass = (std::f32::consts::PI * r_avg * r_avg * seg_len * WOOD_DENSITY_KG_M3).max(1.0);
        let stiffness = (1.0 - t0 * 0.42).clamp(0.55, 1.0);

        let rot = Quat::from_rotation_arc(Vec3::Y, dir.normalize_or(Vec3::Y));
        let world = Mat4::from_rotation_translation(rot, p0);
        let local = if parent_bone < 0 {
            world
        } else {
            rig.bind_world[parent_bone as usize].inverse() * world
        };
        let bone_idx = rig.names.len() as u16;
        let name = if s == 0 {
            "Root".to_string()
        } else {
            format!("Trunk_{s:02}")
        };
        let _ = prev_pos;
        prev_pos = p0;

        rig.names.push(name);
        rig.parents.push(parent_bone);
        rig.rest_local.push(local);
        rig.bind_world.push(world);
        rig.mass_kg.push(mass);
        rig.center_of_mass.push(0.5 * (p0 + p1));
        rig.wind_area_m2.push(0.0);
        rig.stiffness.push(stiffness);
        rig.branch_order.push(0);

        trunk_bone_ids.push((t0, BoneId(bone_idx)));
        branch_bone_chain[0].push((t0, BoneId(bone_idx)));
        parent_bone = bone_idx as i32;
    }
    branch_to_bone[0] = trunk_bone_ids.first().map(|x| x.1).unwrap_or(BoneId(0));

    // Score primary boughs (order 1) with stratified vertical-band bonus so conifers
    // (like Norway Spruce) get bones spanning the ENTIRE trunk height (0..100%), not just bottom 30%!
    let mut candidates: Vec<(f32, usize)> = Vec::new();
    for i in 1..bcount {
        let role = graph.branches.role[i];
        let ord = graph.branches.order[i];
        if role == BranchRole::Root || role == BranchRole::Whip || graph.branches.dead[i] {
            continue;
        }
        if ord > 3 {
            continue;
        }
        let bid = BranchId(i as u32);
        let r0 = graph.branches.radii(bid).first().copied().unwrap_or(0.01);
        let len = graph.branches.arc_lens(bid).last().copied().unwrap_or(0.1);
        let height_bonus = if ord == 1 && graph.branches.parent[i] == Some(BranchId(0)) {
            let pt = graph.branches.parent_t[i].clamp(0.0, 1.0);
            1.0 + pt * 1.4
        } else {
            1.0
        };
        let score = r0 * r0 * len * height_bonus * match ord { 1 => 6.0, 2 => 2.5, _ => 1.2 };
        candidates.push((score, i));
    }
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    // Sort selected branches by order/index so parents always precede children
    let budget = MAX_TREE_BONES.saturating_sub(rig.names.len());
    let mut selected: Vec<usize> = Vec::with_capacity(budget);
    // Guarantee stratified height-band primary boughs across the FULL actual conifer crown height [min_t..max_t]!
    if recipe.solver == sylva_core::GrowthSolver::ConiferWhorled {
        let mut t_lo = 1.0f32;
        let mut t_hi = 0.0f32;
        for &(_, i) in &candidates {
            if graph.branches.order[i] == 1 && graph.branches.parent[i] == Some(BranchId(0)) {
                let pt = graph.branches.parent_t[i].clamp(0.0, 1.0);
                t_lo = t_lo.min(pt);
                t_hi = t_hi.max(pt);
            }
        }
        let span = (t_hi - t_lo).max(0.1);
        for band in 0..10 {
            let lo = t_lo + span * (band as f32 / 10.0);
            let hi = t_lo + span * ((band + 1) as f32 / 10.0);
            let mut band_cands: Vec<usize> = candidates
                .iter()
                .map(|x| x.1)
                .filter(|&i| {
                    graph.branches.order[i] == 1
                        && graph.branches.parent[i] == Some(BranchId(0))
                        && graph.branches.parent_t[i] >= lo - 0.001
                        && graph.branches.parent_t[i] <= hi + 0.001
                })
                .take(4)
                .collect();
            for c in band_cands.drain(..) {
                if !selected.contains(&c) && selected.len() < budget {
                    selected.push(c);
                }
            }
        }
        // Explicitly keep upper whorls (`pt >= 0.55`) represented so upper spruce crown never moves rigidly with spine!
        for &(_, i) in &candidates {
            if selected.len() >= budget { break; }
            if graph.branches.order[i] == 1
                && graph.branches.parent[i] == Some(BranchId(0))
                && graph.branches.parent_t[i] >= 0.55
                && !selected.contains(&i)
            {
                selected.push(i);
            }
        }
    } else {
        // Reserve ~55 distal order 2/3 bones on broadleaf trees (fixes uniform outer 1.0 WIND ring!)
        let max_ord1 = 22usize;
        let mut ord1_n = 0usize;
        for &(_, idx) in &candidates {
            if selected.len() >= budget { break; }
            if graph.branches.order[idx] == 1 && ord1_n < max_ord1 {
                selected.push(idx);
                ord1_n += 1;
            }
        }
        for &(_, idx) in &candidates {
            if selected.len() >= budget { break; }
            if graph.branches.order[idx] >= 2 && !selected.contains(&idx) {
                selected.push(idx);
            }
        }
    }
    for (_, idx) in candidates {
        if selected.len() >= budget {
            break;
        }
        if !selected.contains(&idx) {
            selected.push(idx);
        }
    }
    selected.sort_unstable();

    for i in selected {
        if rig.names.len() >= MAX_TREE_BONES {
            break;
        }
        let bid = BranchId(i as u32);
        let ord = graph.branches.order[i];
        let (mut p0, dir, r0) = graph.branches.sample(bid, 0.0);
        let (p1, _, r1) = graph.branches.sample(bid, 1.0);
        let len = graph.branches.arc_lens(bid).last().copied().unwrap_or(0.2).max(0.05);
        let r_avg = 0.5 * (r0 + r1);
        let mass = (std::f32::consts::PI * r_avg * r_avg * len * WOOD_DENSITY_KG_M3).max(0.25);
        let raw_stiff = ((r_avg / 0.24).powf(1.25) / (1.0 + len * 0.14)).clamp(0.025, 0.92);

        // Find nearest parent bone along parent branch's bone chain (kills 5.7-7.0m chord skips!)
        let p_idx = graph.branches.parent[i].map(|p| p.0 as usize).unwrap_or(0);
        let pt_attach = graph.branches.parent_t[i].clamp(0.0, 1.0);
        let p_bone = if p_idx == 0 {
            trunk_bone_ids
                .iter()
                .rev()
                .find(|(t, _)| *t <= pt_attach + 0.02)
                .map(|x| x.1)
                .unwrap_or(BoneId(0))
        } else {
            let mut cur = p_idx;
            let mut cur_t = pt_attach;
            let mut found = BoneId::INVALID;
            let mut guard = 0;
            while guard < 16 {
                if !branch_bone_chain[cur].is_empty() {
                    found = branch_bone_chain[cur]
                        .iter()
                        .rev()
                        .find(|(t, _)| *t <= cur_t + 0.06)
                        .or_else(|| branch_bone_chain[cur].first())
                        .map(|x| x.1)
                        .unwrap_or(BoneId::INVALID);
                    if found.is_valid() {
                        break;
                    }
                }
                let next = graph.branches.parent[cur].map(|p| p.0 as usize).unwrap_or(0);
                cur_t = graph.branches.parent_t[cur].clamp(0.0, 1.0);
                if next == 0 {
                    found = trunk_bone_ids
                        .iter()
                        .rev()
                        .find(|(t, _)| *t <= cur_t + 0.02)
                        .map(|x| x.1)
                        .unwrap_or(BoneId(0));
                    break;
                }
                cur = next;
                guard += 1;
            }
            if found.is_valid() { found } else { BoneId(0) }
        };

        // Guard against chord-skipping child branches (>3.2m straight jump across air) & zero-length joints (<0.06m)!
        let parent_world_pos = rig.bind_world[p_bone.0 as usize].w_axis.truncate();
        let p_dist = (p0 - parent_world_pos).length();
        if ord >= 2 && p_dist > 3.2 {
            continue;
        }
        if p_dist < 0.06 {
            p0 += dir.normalize_or(Vec3::Y) * 0.08f32.min(len * 0.5);
        }

        let stiffness = raw_stiff
            .min(rig.stiffness[p_bone.0 as usize] * 0.96)
            .clamp(0.025, 0.92);
        let rot = Quat::from_rotation_arc(Vec3::Y, dir.normalize_or(Vec3::Y));
        let world = Mat4::from_rotation_translation(rot, p0);
        let local = rig.bind_world[p_bone.0 as usize].inverse() * world;
        let bone_idx = rig.names.len() as u16;
        let prefix = if ord == 1 { "Bough" } else { "Branch" };
        let name = format!("{prefix}_{bone_idx:02}");

        rig.names.push(name);
        rig.parents.push(p_bone.0 as i32);
        rig.rest_local.push(local);
        rig.bind_world.push(world);
        rig.mass_kg.push(mass);
        rig.center_of_mass.push(0.5 * (p0 + p1));
        rig.wind_area_m2.push(0.0);
        rig.stiffness.push(stiffness);
        rig.branch_order.push(ord);

        branch_to_bone[i] = BoneId(bone_idx);
        branch_bone_chain[i].push((0.0, BoneId(bone_idx)));

        // Insert mid-bough spine bone(s) on long primary boughs so secondary child branches attach nearby!
        if ord == 1 && len > 2.2 && rig.names.len() < MAX_TREE_BONES {
            let mid_ts: &[f32] = if len > 4.8 && rig.names.len() + 2 <= MAX_TREE_BONES {
                &[0.38, 0.72]
            } else {
                &[0.50]
            };
            let mut prev_b = BoneId(bone_idx);
            let mut prev_stiff = stiffness;
            for &mt in mid_ts {
                if rig.names.len() >= MAX_TREE_BONES {
                    break;
                }
                let (mp, mdir, _) = graph.branches.sample(bid, mt);
                let mp_prev = rig.bind_world[prev_b.0 as usize].w_axis.truncate();
                if (mp - mp_prev).length() < 0.12 {
                    continue;
                }
                let mrot = Quat::from_rotation_arc(Vec3::Y, mdir.normalize_or(Vec3::Y));
                let mworld = Mat4::from_rotation_translation(mrot, mp);
                let mlocal = rig.bind_world[prev_b.0 as usize].inverse() * mworld;
                let mb_idx = rig.names.len() as u16;
                let mstiff = (prev_stiff * 0.90).clamp(0.025, 0.92);
                rig.names.push(format!("Bough_{mb_idx:02}"));
                rig.parents.push(prev_b.0 as i32);
                rig.rest_local.push(mlocal);
                rig.bind_world.push(mworld);
                rig.mass_kg.push((mass * 0.35).max(0.15));
                rig.center_of_mass.push(mp);
                rig.wind_area_m2.push(0.0);
                rig.stiffness.push(mstiff);
                rig.branch_order.push(1);
                branch_bone_chain[i].push((mt, BoneId(mb_idx)));
                prev_b = BoneId(mb_idx);
                prev_stiff = mstiff;
            }
        }
    }

    // Enforce strict monotonic parent-to-child stiffness decay across the whole bone tree
    for bi in 1..rig.names.len() {
        let p = rig.parents[bi];
        if p >= 0 && (p as usize) < rig.names.len() {
            let max_allowed = (rig.stiffness[p as usize] * 0.96).max(0.02);
            if rig.stiffness[bi] > max_allowed {
                rig.stiffness[bi] = max_allowed;
            }
        }
    }

    // 3. Assign every branch to its nearest ancestor bone
    for i in 0..bcount {
        if branch_to_bone[i].is_valid() {
            graph.branches.bone_id[i] = branch_to_bone[i];
            continue;
        }
        let mut cur = i;
        let mut found = BoneId(0);
        let mut guard = 0;
        while guard < 24 {
            let Some(p) = graph.branches.parent[cur] else { break };
            let pi = p.0 as usize;
            if pi == 0 {
                let pt = graph.branches.parent_t[cur].clamp(0.0, 1.0);
                found = trunk_bone_ids
                    .iter()
                    .rev()
                    .find(|(t, _)| *t <= pt + 0.01)
                    .map(|x| x.1)
                    .unwrap_or(BoneId(0));
                break;
            }
            if branch_to_bone[pi].is_valid() {
                found = branch_to_bone[pi];
                break;
            }
            cur = pi;
            guard += 1;
        }
        graph.branches.bone_id[i] = found;
    }

    // 4. Bind every organ instance & accumulate realistic porous projected wind-catching area & mass
    // (~0.018 porosity/overlap projection factor -> ~60-110 m^2 total wind area for a mature oak)
    let leaf_area_est = (recipe.foliage.twig_length * 0.65).powi(2).max(0.12) * 0.018;
    for oi in 0..graph.organs.len() {
        let hb = graph.organs.host_branch[oi].0 as usize;
        let mut bone = if hb < bcount {
            graph.branches.bone_id[hb]
        } else {
            BoneId(0)
        };
        // Project organ onto multi-bone branch chain so distal bough bones receive real bound instances!
        if hb < bcount && branch_bone_chain[hb].len() >= 2 {
            let bpts = graph.branches.points(BranchId(hb as u32));
            if bpts.len() >= 2 {
                let p0 = bpts[0];
                let p1 = *bpts.last().unwrap();
                let ab = p1 - p0;
                let len2 = ab.length_squared().max(1e-6);
                let t_org = ((graph.organs.position[oi] - p0).dot(ab) / len2).clamp(0.0, 1.0);
                bone = branch_bone_chain[hb]
                    .iter()
                    .rev()
                    .find(|(t, _)| *t <= t_org + 0.05)
                    .or_else(|| branch_bone_chain[hb].first())
                    .map(|x| x.1)
                    .unwrap_or(bone);
            }
        }
        let b_idx = if bone.is_valid() { bone.0 as usize } else { 0 };
        graph.organs.bone_id[oi] = BoneId(b_idx as u16);
        let sc = graph.organs.scale[oi].max_element();
        if b_idx < rig.wind_area_m2.len() {
            rig.wind_area_m2[b_idx] += leaf_area_est * sc * sc;
            rig.mass_kg[b_idx] += 0.14 * sc;
        }
    }

    // 5. Reverse-topological propagation of CONSERVED projected wind area (parent >= sum(children)!), mass & COM
    for bi in 0..rig.names.len() {
        let ord = rig.branch_order.get(bi).copied().unwrap_or(0) as f32;
        let self_bark = (rig.mass_kg[bi] * 0.004).clamp(0.02, 0.65) * (1.0 - ord * 0.12).max(0.4);
        rig.wind_area_m2[bi] += self_bark;
    }
    for bi in (1..rig.names.len()).rev() {
        let p = rig.parents[bi];
        if p >= 0 && (p as usize) < rig.names.len() {
            let pu = p as usize;
            let m_child = rig.mass_kg[bi];
            let m_tot = rig.mass_kg[pu] + m_child;
            if m_tot > 0.01 {
                rig.center_of_mass[pu] =
                    (rig.center_of_mass[pu] * rig.mass_kg[pu] + rig.center_of_mass[bi] * m_child)
                        / m_tot;
            }
            rig.wind_area_m2[pu] += rig.wind_area_m2[bi];
            rig.mass_kg[pu] = m_tot;
        }
    }

    rig.branch_bone_chains = branch_bone_chain;
    graph.skeleton = rig;
}
