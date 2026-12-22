//! Dedicated, botanically authentic 3D opaque generators for all 9 non-tree families:
//! Palms & Cycads, Ferns, Shrubs/Hedges, Vines/Ivies, Grasses/Reeds/Bamboo,
//! Wildflowers/Crops, Succulents/Cacti, Fungi/Moss, and Deadwood/Debris.
//! Zero reskinned tree code — every family uses its own morphological math & 100% opaque 3D geometry.

use crate::bark_mesh::compute_rmf_frames;
use crate::leaf_mesh::{build_opaque_leaf, transform_mesh};
use glam::{Mat4, Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use sylva_core::{
    BoneId, BranchId, BranchRole, GeneratedAsset, GrowthSolver, LeafShape, LineageId, LineageRng,
    MeshData, PlantGraph, ProtoId, PrototypeMesh, PrototypeSpec, Season, SpeciesRecipe,
};

pub fn is_specialized(solver: GrowthSolver) -> bool {
    !matches!(
        solver,
        GrowthSolver::PalubickiSelfOrg | GrowthSolver::ConiferWhorled | GrowthSolver::WeberPenn
    )
}

pub fn build_specialized(
    recipe: &SpeciesRecipe,
    seed: u64,
    age: f32,
    season: Season,
    draft: bool,
) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let t_rng = LineageId::root(seed);
    let mut rng = t_rng.rng(0xF411);
    let mut wood = MeshData::default();
    let mut fol = MeshData::default();
    let mut acc = MeshData::default();
    let mut graph = PlantGraph {
        species_id: recipe.id.clone(),
        species_seed: seed,
        ..Default::default()
    };

    let variant = recipe.variant.as_deref().unwrap_or("");
    let bark_col = Vec3::from_array(recipe.bark.base_color);
    let upper_col = Vec3::from_array(recipe.bark.upper_color);
    let leaf_col = recipe.foliage.color_for_season(season);
    let acc_col = recipe
        .accent_color
        .map(Vec3::from_array)
        .unwrap_or(Vec3::new(0.85, 0.62, 0.14));

    match recipe.solver {
        GrowthSolver::Palm => {
            build_palm(recipe, variant, age, bark_col, upper_col, leaf_col, acc_col, &mut rng, draft, &mut wood, &mut fol, &mut acc);
        }
        GrowthSolver::Fern => {
            build_fern(recipe, variant, age, bark_col, leaf_col, &mut rng, draft, &mut wood, &mut fol);
        }
        GrowthSolver::Shrub => {
            build_shrub(recipe, variant, age, bark_col, leaf_col, acc_col, &mut rng, draft, &mut wood, &mut fol, &mut acc);
        }
        GrowthSolver::Vine => {
            build_vine(recipe, variant, age, bark_col, leaf_col, acc_col, &mut rng, draft, &mut wood, &mut fol, &mut acc);
        }
        GrowthSolver::Grass => {
            build_grass(recipe, variant, age, bark_col, leaf_col, acc_col, &mut rng, draft, &mut wood, &mut fol, &mut acc);
        }
        GrowthSolver::Herbaceous => {
            build_herbaceous(recipe, variant, age, bark_col, leaf_col, acc_col, &mut rng, draft, &mut wood, &mut fol, &mut acc);
        }
        GrowthSolver::Succulent => {
            build_succulent(recipe, variant, age, bark_col, leaf_col, acc_col, &mut rng, draft, &mut wood, &mut fol, &mut acc);
        }
        GrowthSolver::Fungi => {
            build_fungi(recipe, variant, age, bark_col, leaf_col, acc_col, &mut rng, draft, &mut wood, &mut fol, &mut acc);
        }
        GrowthSolver::Deadwood => {
            build_deadwood(recipe, variant, age, bark_col, upper_col, leaf_col, &mut rng, draft, &mut wood, &mut fol, &mut acc);
        }
        _ => {}
    }

    // Populate representative trunk bounds branch so camera/mannequin/USD tools know exact height
    let (mut bmin, mut bmax) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for m in [&wood, &fol, &acc] {
        for &p in &m.positions {
            if p.is_finite() {
                bmin = bmin.min(p);
                bmax = bmax.max(p);
            }
        }
    }
    if !bmin.is_finite() {
        bmin = Vec3::new(-0.5, 0.0, -0.5);
        bmax = Vec3::new(0.5, 1.0, 0.5);
    }
    let trunk_h = (bmax.y - bmin.y).max(0.2);
    let r0 = recipe.growth.trunk_radius.max(0.02);
    graph.branches.push_branch(
        t_rng.child(0, 1),
        None,
        0.0,
        0,
        BranchRole::Trunk,
        age,
        1.0,
        1.0,
        &[Vec3::ZERO, Vec3::new(0.0, trunk_h * 0.5, 0.0), Vec3::new(0.0, trunk_h, 0.0)],
        &[r0, r0 * 0.6, r0 * 0.3],
        &[Vec3::Z; 3],
    );
    graph.bounds_min = bmin;
    graph.bounds_max = bmax;

    // Specialized prototype instancing for Boxwood Hedge (PROTOS: 8, < 6 ms!) & Coconut Palm (PROTOS: 6!)
    if recipe.solver == GrowthSolver::Shrub && variant == "hedge" && !draft {
        let mut pspecs = Vec::new();
        let mut pmeshes = Vec::new();
        let prng_root = t_rng.child(55, 0xB041);
        for pi in 0..8u16 {
            let mut prng = prng_root.child(pi as u32, 0xB042).rng(1);
            let mut pw = MeshData::default();
            let mut pf = MeshData::default();
            // Compact dense clipped Buxus shoot cluster (~18cm radius) with tiny rounded oval leaves
            for ti in 0..5 {
                let a = ti as f32 * 2.399 + prng.range(-0.2, 0.2);
                let d = Vec3::new(a.cos() * 0.72, prng.range(0.32, 0.95), a.sin() * 0.72).normalize();
                let tl = prng.range(0.11, 0.17);
                let p0 = Vec3::ZERO;
                let p1 = d * tl;
                add_tube(&mut pw, &[p0, p1], &[0.0040, 0.0018], bark_col * 0.48, leaf_col * 0.36, 4, 0, false);
                for li in 0..10 {
                    let u = 0.25 + 0.75 * (li as f32 / 9.0);
                    let lp = p0.lerp(p1, u);
                    let yaw = a + li as f32 * 2.399;
                    let mut lf = build_opaque_leaf(
                        LeafShape::BuxusOval,
                        recipe.foliage.leaf_length * prng.range(0.72, 0.96),
                        recipe.foliage.leaf_width * prng.range(0.86, 1.12),
                        0.12,
                        0.20,
                        leaf_col * prng.range(0.72, 1.24),
                        false,
                    );
                    let rot = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(prng.range(-0.48, 0.48));
                    transform_mesh(&mut lf, Mat4::from_rotation_translation(rot, lp));
                    pf.append(&lf);
                }
            }
            pspecs.push(PrototypeSpec {
                id: ProtoId(pi),
                name: format!("BuxusShoot_{pi:02}"),
                light_exposure: pi as f32 / 7.0,
                vigor: 1.0,
                droop: 0.1,
                seed: seed + pi as u64,
            });
            pmeshes.push(PrototypeMesh { name: format!("BuxusShoot_{pi:02}"), wood: pw, foliage: pf, accent: MeshData::default() });
        }
        graph.prototypes = pspecs;
        let h_val = recipe.growth.height * (0.55 + 0.45 * age);
        let hx = recipe.growth.crown_radius * 0.96;
        let hz = recipe.growth.crown_radius * 0.36 * 0.94;
        // Scatter ~640 organically jittered Buxus shoots across all SDF faces (ZERO horizontal shelf bands!)
        let mut irng = t_rng.child(77, 0xB043).rng(3);
        let mut idx = 0u32;
        // Check if an active PrunePlane edit shears the hedge top
        let mut cut_t: Option<f32> = None;
        let mut do_regrowth = false;
        let mut do_debris = false;
        for op in &recipe.edits {
            if let sylva_core::EditOp::PrunePlane { t, spawn_regrowth, emit_debris, .. } = op {
                cut_t = Some(cut_t.map_or(*t, |cur: f32| cur.min(*t)));
                do_regrowth |= *spawn_regrowth;
                do_debris |= *emit_debris;
            }
        }
        let y_max_cut = cut_t.map(|ct| (h_val * ct).max(0.25)).unwrap_or(h_val * 0.96);
            for s in 0..1300u32 {
            let face = s % 7;
            let raw_pos = match face {
                0 => Vec3::new(irng.range(-hx * 0.94, hx * 0.94), irng.range(h_val * 0.68, h_val * 0.94), irng.range(-hz * 0.90, hz * 0.90)),
                1 => Vec3::new(irng.range(-hx * 0.94, hx * 0.94), irng.range(0.02, h_val * 0.92), irng.range(hz * 0.54, hz * 0.92)),
                2 => Vec3::new(irng.range(-hx * 0.94, hx * 0.94), irng.range(0.02, h_val * 0.92), irng.range(-hz * 0.92, -hz * 0.54)),
                3 => Vec3::new(irng.range(hx * 0.64, hx * 0.94), irng.range(0.02, h_val * 0.92), irng.range(-hz * 0.90, hz * 0.90)),
                4 => Vec3::new(irng.range(-hx * 0.94, -hx * 0.64), irng.range(0.02, h_val * 0.92), irng.range(-hz * 0.90, hz * 0.90)),
                // Dense central spine fill so ZERO vertical see-through split exists!
                5 => Vec3::new(irng.range(-0.26, 0.26), irng.range(0.02, h_val * 0.90), irng.range(-hz * 0.88, hz * 0.88)),
                _ => Vec3::new(irng.range(-hx * 0.90, hx * 0.90), irng.range(0.02, h_val * 0.86), irng.range(-hz * 0.78, hz * 0.78)),
            };
            let is_clipped = raw_pos.y > y_max_cut;
            let (pos, sc, tin) = if is_clipped {
                if do_debris && (s % 4 == 0) {
                    (
                        Vec3::new(raw_pos.x * 1.05, 0.03, if s % 8 == 0 { hz + irng.range(0.12, 0.45) } else { -hz - irng.range(0.12, 0.45) }),
                        irng.range(0.55, 0.78),
                        0.42,
                    )
                } else if do_regrowth {
                    (
                        Vec3::new(raw_pos.x, y_max_cut - irng.range(0.01, 0.06), raw_pos.z),
                        irng.range(0.95, 1.24),
                        0.96,
                    )
                } else {
                    continue;
                }
            } else {
                (raw_pos, irng.range(1.06, 1.44), irng.range(0.2, 0.8))
            };
            let fy = (pos.y / h_val.max(0.1)).clamp(0.05, 0.98);
            let q = Quat::from_rotation_y(irng.range(0.0, TAU)) * Quat::from_rotation_x(irng.range(-0.65, 0.65)) * Quat::from_rotation_z(irng.range(-0.45, 0.45));
            graph.organs.push(
                t_rng.child(idx + 10, 0xB044),
                ProtoId((idx % 8) as u16),
                BranchId(0),
                fy,
                pos,
                q,
                Vec3::splat(sc),
                age,
                tin,
                irng.range(0.0, TAU),
                (0.32 + 0.66 * fy).clamp(0.1, 0.98),
                BoneId(1),
            );
            idx += 1;
        }
        return (graph, wood, pmeshes);
    }

    // Coconut/Date/Fan Palm: 6 distinct prototypes (Proto 0 = CrownFruit cluster, Protos 1..=5 = varied arching fronds!)
    if recipe.solver == GrowthSolver::Palm && !draft {
        let h_val = recipe.growth.height * (0.45 + 0.55 * age);
        let lean = Vec3::from_array(recipe.growth.trunk_lean);
        let curve = (0.92f32 * PI).sin();
        let top = Vec3::new(lean.x * h_val * 0.35 * (1.0 + curve * 0.3), h_val, lean.z * h_val * 0.35);
        let is_fan = variant == "fan";
        let is_date = variant == "date";
        let mut pspecs = Vec::with_capacity(6);
        let mut pmeshes = Vec::with_capacity(6);

        let has_fruit_cluster = !acc.is_empty();
        let frond_base_pid: u16 = if has_fruit_cluster { 1 } else { 0 };
        if has_fruit_cluster {
            pspecs.push(PrototypeSpec {
                id: ProtoId(0),
                name: "PalmFruitCluster_00".into(),
                light_exposure: 0.4,
                vigor: 1.0,
                droop: 0.3,
                seed,
            });
            pmeshes.push(PrototypeMesh {
                name: "PalmFruitCluster_00".into(),
                wood: MeshData::default(),
                foliage: MeshData::default(),
                accent: acc,
            });
            graph.organs.push(
                t_rng.child(1, 0xCA00),
                ProtoId(0),
                BranchId(0),
                0.95,
                Vec3::ZERO,
                Quat::IDENTITY,
                Vec3::ONE,
                age,
                0.5,
                0.0,
                0.65,
                BoneId(3),
            );
        }

        let prng_root = t_rng.child(22, 0xCA10);
        for pi in 0..5u16 {
            let mut prng = prng_root.child(pi as u32, 0xCA11).rng(3);
            let mut pf = MeshData::default();
            let flen = recipe.growth.crown_radius * (if is_date || is_fan { 0.86 } else { 1.02 } + pi as f32 * 0.065);
            let arch_drop = if is_date || is_fan { 0.28 } else { 0.34 } + pi as f32 * 0.085;
            let r_steps = 22usize;
            let twist_amp = prng.signed() * 0.14;
            let mut rpts = Vec::with_capacity(r_steps);
            let mut rrads = Vec::with_capacity(r_steps);
            for s in 0..r_steps {
                let t = s as f32 / (r_steps - 1) as f32;
                let y = 0.42 * flen * t - arch_drop * flen * t * t;
                let twist_x = (t * PI).sin() * twist_amp;
                rpts.push(Vec3::new(twist_x, y, flen * t));
                rrads.push((0.046 * (1.0 - t * 0.85)).max(0.008));
            }
            add_tube(&mut pf, &rpts, &rrads, leaf_col * 0.68, leaf_col * 0.86, 5, 1, false);
            if is_fan {
                let tip = *rpts.last().unwrap();
                let fan_dir = (*rpts.last().unwrap() - rpts[rpts.len() - 2]).normalize_or(Vec3::Z);
                let fan_r = flen * 0.48;
                let rays = 19usize;
                for ri in 0..rays {
                    let u = ri as f32 / (rays - 1) as f32;
                    let a = (u - 0.5) * PI * 1.42;
                    let d = (fan_dir * a.cos() + Vec3::X * a.sin() - Vec3::Y * 0.14).normalize();
                    let pleat = if ri % 2 == 0 { 0.095 } else { -0.075 };
                    let p1 = tip + d * (fan_r * 0.34) + Vec3::Y * (pleat * 0.85);
                    let p2 = tip + d * (fan_r * 0.68) + Vec3::Y * (pleat * 0.60 - 0.04);
                    let p3 = tip + d * (fan_r * 0.90) - Vec3::Y * (fan_r * 0.14);
                    let p4 = tip + d * (fan_r * 1.04) - Vec3::Y * (fan_r * 0.30);
                    let col_r = leaf_col * prng.range(0.80, 1.18) * (if ri % 2 == 0 { 1.05 } else { 0.88 });
                    add_blade_strip(&mut pf, &[tip, p1, p2, p3, p4], 0.115, 0.008, col_r, 1);
                    // Hanging dry marginal filament curls between pleated segments
                    if ri % 2 == 1 {
                        let fp0 = p2 + Vec3::X * prng.range(-0.02, 0.02);
                        let fp1 = fp0 - Vec3::Y * 0.18 + d * 0.04;
                        let fp2 = fp1 - Vec3::Y * 0.22 + Vec3::X * prng.range(-0.05, 0.05);
                        add_blade_strip(&mut pf, &[fp0, fp1, fp2], 0.010, 0.002, Vec3::new(0.46, 0.38, 0.20), 1);
                    }
                }
            } else {
                let pairs = if is_date { 38usize } else { 42usize };
                for lpi in 1..=pairs {
                    let t = 0.10 + 0.88 * (lpi as f32 / pairs as f32);
                    let (pos, tan) = sample_pts(&rpts, t);
                    let env = (t * PI).sin().powf(0.48);
                    let llen = flen * (if is_date { 0.30 } else { 0.34 }) * env * prng.range(0.84, 1.18);
                    for sgn in [-1.0f32, 1.0f32] {
                        let droop_j = prng.range(0.22, 0.56);
                        let ldir = (Vec3::X * sgn * prng.range(0.72, 0.90) + tan * prng.range(0.32, 0.54) - Vec3::Y * droop_j).normalize();
                        let p1 = pos + ldir * (llen * 0.48) + Vec3::Y * prng.range(0.02, 0.08);
                        let p2 = pos + ldir * llen - Vec3::Y * (llen * prng.range(0.38, 0.62));
                        let tint = leaf_col * prng.range(0.74, 1.24);
                        add_blade_strip(&mut pf, &[pos, p1, p2], 0.076 * env.max(0.45), 0.028, tint, 1);
                    }
                }
            }
            pspecs.push(PrototypeSpec {
                id: ProtoId(frond_base_pid + pi),
                name: format!("PalmFrond_{pi:02}"),
                light_exposure: (pi + 1) as f32 / 5.0,
                vigor: 0.86 + pi as f32 * 0.04,
                droop: arch_drop,
                seed: seed + 100 + pi as u64,
            });
            pmeshes.push(PrototypeMesh {
                name: format!("PalmFrond_{pi:02}"),
                wood: MeshData::default(),
                foliage: pf,
                accent: MeshData::default(),
            });
        }
        // Build an articulated 48–64+ bone wind rig: 8-bone trunk spine + 2-bone chain per frond
        let trunk_bones = 8usize;
        let frond_count = if is_date { 22 } else if is_fan { 38 } else { 20 };
        let mut skel = sylva_core::SkeletonRig::default();
        for bi in 0..trunk_bones {
            let t0 = bi as f32 / trunk_bones as f32;
            let t1 = (bi + 1) as f32 / trunk_bones as f32;
            let seg_len = h_val / trunk_bones as f32;
            let p_world = Vec3::new(lean.x * h_val * 0.35 * t0 * (1.0 + (t0 * PI).sin() * 0.25), h_val * t0, lean.z * h_val * 0.35 * t0);
            let p_local = if bi == 0 { p_world } else { Vec3::new(0.0, seg_len, 0.0) };
            skel.names.push(format!("palm_trunk_{bi:02}"));
            skel.parents.push(if bi == 0 { -1 } else { (bi - 1) as i32 });
            skel.rest_local.push(Mat4::from_translation(p_local));
            skel.bind_world.push(Mat4::from_translation(p_world));
            let r_seg = (recipe.growth.trunk_radius * (1.0 - 0.35 * t0)).max(0.12);
            let vol = std::f32::consts::PI * r_seg * r_seg * seg_len;
            skel.mass_kg.push((vol * 650.0).max(20.0));
            skel.center_of_mass.push(p_world + Vec3::Y * (seg_len * 0.5));
            skel.wind_area_m2.push(0.45 * (1.0 - 0.25 * t1));
            skel.stiffness.push(0.95 - 0.38 * t0);
            skel.branch_order.push(0);
        }
        graph.prototypes = pspecs;
        let golden = 2.399_963_2_f32;
        let mut irng = t_rng.child(33, 0xCA20).rng(7);
        for fi in 0..frond_count {
            let tier = fi as f32 / frond_count as f32;
            let az = fi as f32 * golden + irng.range(-0.14, 0.14);
            let pitch = if is_fan && fi >= 28 {
                irng.range(0.58, 1.18)
            } else {
                -0.34 + tier * 0.92
            };
            let q = Quat::from_rotation_y(az) * Quat::from_rotation_x(-pitch) * Quat::from_rotation_z(irng.range(-0.12, 0.12));
            let sc = irng.range(0.88, 1.12) * (1.06 - 0.28 * tier);
            let proto_id = frond_base_pid + ((fi as u16) % 5);
            let anchor = top - Vec3::Y * ((1.0 - tier) * 0.24);
            let base_bone = skel.names.len() as i32;
            let f_dir = q * Vec3::Z;
            let seg_a = f_dir * (1.1 * sc);
            let seg_b = f_dir * (1.4 * sc) - Vec3::Y * (0.45 * sc);
            skel.names.push(format!("palm_frond_{fi:02}_base"));
            skel.parents.push((trunk_bones - 1) as i32);
            skel.rest_local.push(Mat4::from_rotation_translation(q, Vec3::ZERO));
            skel.bind_world.push(Mat4::from_rotation_translation(q, anchor));
            skel.mass_kg.push(4.5 * sc);
            skel.center_of_mass.push(anchor + seg_a * 0.5);
            skel.wind_area_m2.push(1.35 * sc);
            skel.stiffness.push(0.42);
            skel.branch_order.push(1);
            skel.names.push(format!("palm_frond_{fi:02}_tip"));
            skel.parents.push(base_bone);
            skel.rest_local.push(Mat4::from_translation(Vec3::Z * (1.1 * sc)));
            skel.bind_world.push(Mat4::from_rotation_translation(q, anchor + seg_a));
            skel.mass_kg.push(2.1 * sc);
            skel.center_of_mass.push(anchor + seg_a + seg_b * 0.5);
            skel.wind_area_m2.push(1.85 * sc);
            skel.stiffness.push(0.20);
            skel.branch_order.push(2);
            graph.organs.push(
                t_rng.child(fi + 10, 0xCA30),
                ProtoId(proto_id),
                BranchId(0),
                0.98,
                anchor,
                q,
                Vec3::splat(sc),
                age,
                irng.range(0.15, 0.85),
                irng.range(0.0, TAU),
                (0.45 + 0.55 * tier).clamp(0.1, 1.0),
                BoneId(base_bone as u16),
            );
        }
        skel.recompute_rest_from_bind();
        graph.skeleton = skel;
        // Skin palm trunk (`wood`) smoothly along the 8-bone spine (0..trunk_bones) so trunk sways WITH fronds!
        let nw = wood.positions.len();
        wood.bone_ids.clear();
        wood.bone_ids2.clear();
        wood.bone_weights2.clear();
        wood.bone_ids.reserve(nw);
        wood.bone_ids2.reserve(nw);
        wood.bone_weights2.reserve(nw);
        for &wp in &wood.positions {
            let f = ((wp.y / h_val.max(0.5)).clamp(0.0, 1.0)) * (trunk_bones - 1) as f32;
            let lo = (f.floor() as usize).min(trunk_bones - 1);
            let hi = (lo + 1).min(trunk_bones - 1);
            let fr = f - f.floor();
            if fr <= 0.5 {
                wood.bone_ids.push(lo as u16);
                wood.bone_ids2.push(hi as u16);
                wood.bone_weights2.push(1.0 - fr);
            } else {
                wood.bone_ids.push(hi as u16);
                wood.bone_ids2.push(lo as u16);
                wood.bone_weights2.push(fr);
            }
        }
        // Expand graph bounds to cover instantiated palm frond prototype AABBs (camera, mannequin & LODs)
        let proto_aabbs: Vec<(Vec3, Vec3)> = pmeshes
            .iter()
            .map(|pm| {
                let (mut mn, mut mx) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
                for m in [&pm.wood, &pm.foliage, &pm.accent] {
                    for &p in &m.positions {
                        if p.is_finite() {
                            mn = mn.min(p);
                            mx = mx.max(p);
                        }
                    }
                }
                if !mn.is_finite() { (Vec3::ZERO, Vec3::ZERO) } else { (mn, mx) }
            })
            .collect();
        for oi in 0..graph.organs.len() {
            let pid = graph.organs.proto_id[oi].0 as usize;
            let (mn, mx) = proto_aabbs[pid];
            let xf = Mat4::from_scale_rotation_translation(
                graph.organs.scale[oi],
                graph.organs.orientation[oi],
                graph.organs.position[oi],
            );
            for cx in [mn.x, mx.x] {
                for cy in [mn.y, mx.y] {
                    for cz in [mn.z, mx.z] {
                        let wp = xf.transform_point3(Vec3::new(cx, cy, cz));
                        graph.bounds_min = graph.bounds_min.min(wp);
                        graph.bounds_max = graph.bounds_max.max(wp);
                    }
                }
            }
        }
        return (graph, wood, pmeshes);
    }

    // Emit prototype 0 only when foliage/accent is non-empty (omit empty HeroModule_00 on weathered_snag!)
    let has_proto_geo = !fol.is_empty() || !acc.is_empty();
    let protos = if has_proto_geo {
        graph.prototypes.push(PrototypeSpec {
            id: ProtoId(0),
            name: "HeroModule_00".into(),
            light_exposure: 1.0,
            vigor: 1.0,
            droop: 0.2,
            seed,
        });
        graph.organs.push(
            t_rng.child(1, 2),
            ProtoId(0),
            BranchId(0),
            1.0,
            Vec3::ZERO,
            Quat::IDENTITY,
            Vec3::ONE,
            age,
            0.5,
            0.0,
            1.0,
            BoneId::INVALID,
        );
        vec![PrototypeMesh {
            name: "HeroModule_00".into(),
            wood: MeshData::default(),
            foliage: fol,
            accent: acc,
        }]
    } else {
        Vec::new()
    };

    (graph, wood, protos)
}

// ============================================================================
// 1. Palms & Cycads (Ringed scar trunk + arching pinnate/palmate fronds + fruit)
// ============================================================================
#[allow(clippy::too_many_arguments)]
fn build_palm(
    recipe: &SpeciesRecipe,
    variant: &str,
    age: f32,
    bark: Vec3,
    upper: Vec3,
    leaf_col: Vec3,
    acc_col: Vec3,
    rng: &mut LineageRng,
    draft: bool,
    wood: &mut MeshData,
    fol: &mut MeshData,
    acc: &mut MeshData,
) {
    let h = recipe.growth.height * (0.45 + 0.55 * age);
    let r0 = recipe.growth.trunk_radius;
    let is_fan = variant == "fan";
    let is_date = variant == "date";
    let lean = Vec3::from_array(recipe.growth.trunk_lean);

    // Sweeping ringed trunk with swollen fibrous root bole, ground embed & continuous sculpted diamond-boss relief on Date Palm!
    let steps = if draft { 14 } else if is_date { 76 } else { 48 };
    let mut pts = Vec::with_capacity(steps);
    let mut rads = Vec::with_capacity(steps);
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let curve = (t * PI * 0.92).sin();
        let p = Vec3::new(lean.x * h * 0.35 * (t + curve * 0.3), t * h - 0.06 * (1.0 - t) - 0.015, lean.z * h * 0.35 * t);
        let saw = (t * 22.0).fract();
        let ring = if is_date {
            1.0
        } else {
            1.0 + 0.13 * (if saw < 0.22 { saw / 0.22 } else { 1.0 - (saw - 0.22) / 0.78 * 0.88 })
        };
        let flare = 1.0 + (-t * 5.6).exp() * 1.42;
        pts.push(p);
        rads.push((r0 * (1.0 - t * 0.30) * ring * flare).max(0.09));
    }
    if is_date {
        // Continuous sculpted diamond petiole-boot relief DIRECTLY on trunk mesh (ZERO separate cards / ZERO hatching / ZERO z-fighting!)
        let sides = if draft { 16 } else { 42 };
        let frames = compute_rmf_frames(&pts, Vec3::Z);
        let base_v = wood.positions.len();
        let stride = sides + 1;
        let mut v_acc = 0.0f32;
        for (ri, &p) in pts.iter().enumerate() {
            if ri > 0 {
                v_acc += (p - pts[ri - 1]).length();
            }
            let t = ri as f32 / (steps - 1).max(1) as f32;
            let r_base = rads[ri];
            let (_, rv, sv) = frames[ri];
            let ao_base = if p.y < 0.18 { 0.62 + 0.38 * (p.y / 0.18).clamp(0.0, 1.0) } else { 1.0 };
            for si in 0..=sides {
                let u = si as f32 / sides as f32;
                let a = u * TAU;
                let n_cyl = (rv * a.cos() + sv * a.sin()).normalize_or(Vec3::X);
                // Staggered imbricated diamond petiole boots (12 around × ~3.2 per meter vertically)
                let gx = u * 12.0;
                let gy = v_acc * 3.1;
                let row = gy.floor();
                let lx = (gx + row * 0.5).fract() - 0.5;
                let ly = gy.fract() - 0.5;
                let d_diam = (lx.abs() * 1.9 + ly.abs() * 1.85).min(1.0);
                let boss = (1.0 - d_diam).powf(0.65);
                // Overhanging lip near upper half of each diamond boot
                let lip = (0.5 + ly).clamp(0.0, 1.0).powf(0.8);
                let r_eff = r_base * (1.0 + 0.19 * boss * (0.44 + 0.56 * lip));
                let pos = p + n_cyl * r_eff;
                // Deeper criss-cross diamond leaf-base shadow recesses
                let recess_ao = 0.34 + 0.66 * (1.0 - d_diam).powf(0.45);
                let shade = (0.42 + 0.58 * boss * (0.58 + 0.42 * lip)) * recess_ao * ao_base;
                let col = bark.lerp(upper, t * 0.65) * shade;
                wood.positions.push(pos);
                wood.normals.push(n_cyl);
                wood.uvs.push(Vec2::new(u * 2.0, (v_acc / (TAU * r0).max(0.5)).max(0.0)));
                wood.colors.push(col);
                wood.wind_weights.push((t * 0.35).clamp(0.0, 0.5));
                wood.mat_ids.push(0);
            }
        }
        for ri in 0..(steps - 1) {
            for si in 0..sides {
                let a = (base_v + ri * stride + si) as u32;
                let b = a + 1;
                let c = a + stride as u32;
                let d = c + 1;
                wood.indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
        wood.recompute_normals();
    } else {
        add_tube(wood, &pts, &rads, bark * 0.64, upper * 0.92, 24, 0, true);
    }
    let top = *pts.last().unwrap();

    // Rounded fibrous crownshaft cap dome on Fan Palm top (zero flat truncated cylinder!)
    if is_fan {
        let cs_r = rads.last().copied().unwrap_or(0.18);
        add_uv_sphere(wood, top - Vec3::Y * 0.06, cs_r * 0.98, bark * 0.68, 7, 14, 0);
    }

    // Overlapping fibrous brown-to-green petiole crownshaft boots (zero flat lime cylinder!)
    if !is_fan {
        let cs_r = rads.last().copied().unwrap_or(0.14);
        let cs_pts = vec![top - Vec3::Y * 0.72, top - Vec3::Y * 0.24, top + Vec3::Y * 0.18];
        add_tube(wood, &cs_pts, &[cs_r * 1.24, cs_r * 1.12, cs_r * 0.86], bark * 0.72, leaf_col * 0.44, 14, 0, true);
        for bi in 0..10 {
            let az = bi as f32 * (TAU / 10.0) + rng.range(-0.15, 0.15);
            let rad = Vec3::new(az.cos(), 0.0, az.sin());
            let bp = top + rad * (cs_r * 0.94) - Vec3::Y * 0.34;
            add_blade_strip(wood, &[bp, bp + rad * 0.20 + Vec3::Y * 0.24, bp + rad * 0.30 - Vec3::Y * 0.18], 0.16, 0.06, bark * 0.84, 0);
        }
    }

    // Flared adventitious root-bole swelling + dark earthy basal rootlets diving to y = -0.06
    // (eliminates flat-cut cylinder bases on coconut, date & fan palms!)
    {
        let root_base = pts[0];
        let n_roots = if is_date { 18 } else if is_fan { 14 } else { 16 };
        let bole_col = bark * 0.42;
        add_tube(
            wood,
            &[
                root_base + Vec3::new(0.0, -0.02, 0.0),
                root_base + Vec3::new(0.0, 0.12, 0.0),
                root_base + Vec3::new(0.0, 0.34, 0.0),
            ],
            &[r0 * 1.62, r0 * 1.38, r0 * 1.10],
            bole_col * 0.72,
            bark * 0.64,
            18,
            0,
            true,
        );
        for ri in 0..n_roots {
            let az = ri as f32 * (TAU / n_roots as f32) + rng.range(-0.18, 0.18);
            let dir = Vec3::new(az.cos(), 0.0, az.sin());
            let side = Vec3::new(-dir.z, 0.0, dir.x);
            let p_top = Vec3::new(dir.x * r0 * 1.04, rng.range(0.14, 0.32), dir.z * r0 * 1.04);
            let p_mid = Vec3::new(dir.x * r0 * rng.range(1.42, 1.72), rng.range(0.03, 0.09), dir.z * r0 * rng.range(1.42, 1.72)) + side * rng.signed() * 0.05;
            let p_bot = Vec3::new(dir.x * r0 * rng.range(1.70, 2.08), -0.06, dir.z * r0 * rng.range(1.70, 2.08)) + side * rng.signed() * 0.08;
            add_tube(
                wood,
                &[p_top, p_mid, p_bot],
                &[r0 * rng.range(0.13, 0.19), r0 * 0.10, r0 * 0.045],
                bole_col,
                bole_col * 0.52,
                6,
                0,
                true,
            );
        }
    }

    // Lush shaggy hanging skirt of aged dry golden-brown fronds on Fan Palm (Washingtonia!)
    if is_fan {
        let skirt_count = 72;
        for i in 0..skirt_count {
            let az = i as f32 * (TAU / skirt_count as f32) + rng.range(-0.12, 0.12);
            let dir = Vec3::new(az.cos(), -1.42, az.sin()).normalize();
            let base = top - Vec3::Y * rng.range(-0.04, 3.65);
            let sp = vec![base, base + dir * 0.62, base + dir * 1.32 - Vec3::Y * 0.54, base + dir * 2.05 - Vec3::Y * 1.15];
            let skirt_col = Vec3::new(0.48, 0.36, 0.18).lerp(Vec3::new(0.32, 0.24, 0.12), rng.next_f32()) * rng.range(0.76, 1.18);
            add_strip_frond(wood, &sp, 0.44, skirt_col, 0);
        }
    }

    // 1. Fruit clusters (prominent ovoid coconuts nestled beneath fibrous crownshaft boots or amber date stalks)
    let cluster_cnt = if is_fan { 0 } else if is_date { 6 } else { 8 };
    for ci in 0..cluster_cnt {
        let az = ci as f32 * (TAU / cluster_cnt as f32) + rng.range(-0.3, 0.3);
        let base = top + Vec3::new(az.cos() * r0 * if is_date { 1.48 } else { 1.45 }, if is_date { -0.58 } else { -0.36 }, az.sin() * r0 * if is_date { 1.48 } else { 1.45 });
        let n_fruit = if is_date { 22 } else { 8 };
        for fi in 0..n_fruit {
            let off = rng.unit_vec3() * if is_date { 0.28 } else { 0.26 };
            let r_f = if is_date { 0.068 } else { 0.22 };
            if is_date {
                add_uv_sphere(acc, base + off - Vec3::Y * (fi as f32 * 0.036), r_f, Vec3::new(0.78, 0.40, 0.06) * rng.range(0.84, 1.18), 8, 8, 2);
            } else {
                let mut nut = MeshData::default();
                add_uv_sphere(&mut nut, Vec3::ZERO, r_f, acc_col * rng.range(0.82, 1.12), 8, 8, 2);
                transform_mesh(
                    &mut nut,
                    Mat4::from_scale_rotation_translation(
                        Vec3::new(0.95, 1.28, 0.95),
                        Quat::from_rotation_x(rng.range(-0.35, 0.35)),
                        base + off - Vec3::Y * (fi as f32 * 0.03),
                    ),
                );
                acc.append(&nut);
            }
        }
    }

    // When building full hero (`!draft`), fronds are emitted as 5 reusable PalmFrond prototypes in `build_specialized`.
    if !draft {
        return;
    }

    // Lush mature crown of arching pinnate (feather) or palmate (pleated fan) fronds
    let frond_count = if is_date { 22 } else if is_fan { 18 } else { 19 };
    let golden = 2.399_963_2_f32;
    for fi in 0..frond_count {
        let tier = fi as f32 / frond_count as f32; // 0 = lowest older, 1 = central young upright
        let az = fi as f32 * golden + rng.range(-0.14, 0.14);
        let rad = Vec3::new(az.cos(), 0.0, az.sin());
        let side = Vec3::new(-rad.z, 0.0, rad.x);
        let elev = -0.18 + tier * 1.15;
        let flen = recipe.growth.crown_radius * rng.range(0.86, 1.14) * (1.08 - 0.32 * tier);

        let r_steps = 22usize;
        let mut rpts = Vec::with_capacity(r_steps);
        let mut rrads = Vec::with_capacity(r_steps);
        for s in 0..r_steps {
            let t = s as f32 / (r_steps - 1) as f32;
            let arch = elev * flen * t - (0.48 - 0.28 * tier) * flen * t * t;
            rpts.push(top + rad * (flen * t) + Vec3::Y * arch);
            rrads.push((0.045 * (1.0 - t * 0.85)).max(0.008));
        }
        add_tube(fol, &rpts, &rrads, leaf_col * 0.72, leaf_col * 0.85, 5, 1, false);

        if is_fan {
            // Pleated palmate circular fan at tip of petiole
            let tip = *rpts.last().unwrap();
            let fan_dir = (*rpts.last().unwrap() - rpts[rpts.len() - 2]).normalize_or(rad);
            let fan_r = flen * 0.44;
            let rays = 15usize;
            for ri in 0..rays {
                let u = ri as f32 / (rays - 1) as f32;
                let a = (u - 0.5) * PI * 1.35;
                let d = (fan_dir * a.cos() + side * a.sin() - Vec3::Y * 0.18).normalize();
                let bend = if ri % 2 == 0 { 0.08 } else { -0.08 };
                let p1 = tip + d * (fan_r * 0.55) + Vec3::Y * bend;
                let p2 = tip + d * fan_r - Vec3::Y * (fan_r * 0.22);
                add_blade_strip(fol, &[tip, p1, p2], 0.14, 0.02, leaf_col * rng.range(0.84, 1.16), 1);
            }
        } else {
            // Dense arching pinnate feather leaflets along both sides of rachis
            let pairs = if draft { 14 } else { 34 };
            for pi in 1..=pairs {
                let t = 0.12 + 0.86 * (pi as f32 / pairs as f32);
                let (pos, tan) = sample_pts(&rpts, t);
                let env = (t * PI).sin().powf(0.52);
                let llen = flen * 0.27 * env * rng.range(0.88, 1.14);
                for sgn in [-1.0f32, 1.0f32] {
                    let ldir = (side * sgn * 0.82 + tan * 0.45 - Vec3::Y * 0.28).normalize();
                    let p1 = pos + ldir * (llen * 0.52) + Vec3::Y * 0.06;
                    let p2 = pos + ldir * llen - Vec3::Y * (llen * 0.38);
                    let tint = leaf_col * rng.range(0.76, 1.24);
                    add_blade_strip(fol, &[pos, p1, p2], 0.078 * env.max(0.45), 0.028, tint, 1);
                }
            }
        }
    }
}

// ============================================================================
// 2. Ferns & Frond Plants (Bipinnate fronds + circinate fiddlehead spirals!)
// ============================================================================
#[allow(clippy::too_many_arguments)]
fn build_fern(
    recipe: &SpeciesRecipe,
    variant: &str,
    age: f32,
    bark: Vec3,
    leaf_col: Vec3,
    rng: &mut LineageRng,
    draft: bool,
    wood: &mut MeshData,
    fol: &mut MeshData,
) {
    let is_tree_fern = variant == "tree_fern";
    let is_bracken = variant == "bracken";
    let base_y = if is_tree_fern {
        let h = recipe.growth.height * 0.68 * age;
        let pts = vec![Vec3::new(0.0, -0.05, 0.0), Vec3::new(0.08, h * 0.5, 0.04), Vec3::new(0.14, h, 0.05)];
        let rads = vec![recipe.growth.trunk_radius * 1.18, recipe.growth.trunk_radius * 1.02, recipe.growth.trunk_radius * 0.90];
        add_tube(wood, &pts, &rads, bark * 0.44, bark * 0.68, 16, 0, true);
        // Smooth tapered dark-brown fibrous root-ball collar + adventitious rootlets diving to y=-0.06
        add_tube(
            wood,
            &[Vec3::new(0.0, -0.06, 0.0), Vec3::new(0.015, 0.08, 0.008), Vec3::new(0.03, 0.26, 0.015)],
            &[recipe.growth.trunk_radius * 1.56, recipe.growth.trunk_radius * 1.30, recipe.growth.trunk_radius * 1.08],
            bark * 0.24,
            bark * 0.42,
            16,
            0,
            true,
        );
        for ri in 0..12 {
            let az = ri as f32 * (TAU / 12.0) + rng.range(-0.18, 0.18);
            let rd = Vec3::new(az.cos(), 0.0, az.sin());
            let r_tr = recipe.growth.trunk_radius;
            add_tube(
                wood,
                &[
                    rd * (r_tr * 1.02) + Vec3::Y * rng.range(0.14, 0.28),
                    rd * (r_tr * 1.48) + Vec3::Y * 0.04,
                    rd * (r_tr * rng.range(1.78, 2.15)) - Vec3::Y * 0.06,
                ],
                &[r_tr * 0.16, r_tr * 0.11, r_tr * 0.04],
                bark * 0.26,
                bark * 0.16,
                5,
                0,
                true,
            );
        }
        for fi in 0..160 {
            let u = 0.14 + 0.81 * (fi as f32 / 159.0);
            let (fp, _) = sample_pts(&pts, u);
            let a = fi as f32 * 2.399;
            let d = Vec3::new(a.cos() * 0.24, -0.95, a.sin() * 0.24).normalize();
            let p0 = fp + Vec3::new(a.cos(), 0.0, a.sin()) * (recipe.growth.trunk_radius * (1.10 - 0.18 * u));
            add_blade_strip(wood, &[p0, p0 + d * 0.09, p0 + d * 0.15 - Vec3::Y * 0.04], 0.040, 0.009, bark * rng.range(0.22, 0.44), 0);
        }
        h
    } else {
        0.0
    };
    let origin = if is_tree_fern { Vec3::new(0.14, base_y, 0.05) } else { Vec3::ZERO };
    if is_tree_fern {
        // Fibrous dark-brown scaly crown apex nest (`ramenta` tufts hiding bare sphere!)
        add_uv_sphere(wood, origin - Vec3::Y * 0.025, recipe.growth.trunk_radius * 0.88, bark * 0.20, 6, 10, 0);
        for ri in 0..42 {
            let az = ri as f32 * 2.399 + rng.range(-0.15, 0.15);
            let rad_d = Vec3::new(az.cos(), 0.0, az.sin());
            let r_off = recipe.growth.trunk_radius * rng.range(0.18, 0.86);
            let p0 = origin + rad_d * r_off - Vec3::Y * 0.01;
            let p1 = p0 + rad_d * 0.06 + Vec3::Y * rng.range(0.05, 0.11);
            let p2 = p1 + rad_d * 0.07 + Vec3::Y * rng.range(0.01, 0.05);
            add_blade_strip(wood, &[p0, p1, p2], 0.032, 0.008, bark * rng.range(0.18, 0.36), 0);
        }
    }

    let frond_count = if is_tree_fern { 16 } else if is_bracken { 11 } else { 15 };
    let golden = 2.399_963_2_f32;
    let flen_base = recipe.growth.crown_radius * (0.65 + 0.35 * age);

    // 3 coiled circinate fiddleheads rising near the base of bracken fern
    if is_bracken {
        let fhead_n = 3usize;
        for fi in 0..fhead_n {
            let az = fi as f32 * (TAU / fhead_n as f32) + 0.4;
            let rad = Vec3::new(az.cos(), 0.0, az.sin());
            let fh_h = flen_base * rng.range(0.36, 0.54);
            let mut fpts = Vec::new();
            let mut frads = Vec::new();
            for s in 0..36 {
                let u = s as f32 / 35.0;
                if u < 0.55 {
                    let v = u / 0.55;
                    fpts.push(origin + rad * (0.08 + v * 0.05) + Vec3::Y * (v * fh_h));
                    frads.push((0.011 * (1.0 - 0.25 * v)).max(0.004));
                } else {
                    let v = (u - 0.55) / 0.45;
                    let ang = v * TAU * 1.35;
                    let cr = 0.058 * (1.0 - 0.68 * v);
                    let cc = origin + rad * (0.13 + cr) + Vec3::Y * fh_h;
                    fpts.push(cc - rad * (cr * ang.cos()) + Vec3::Y * (cr * ang.sin()));
                    frads.push((0.009 * (1.0 - 0.55 * v)).max(0.003));
                }
            }
            add_tube(fol, &fpts, &frads, bark * 0.55, leaf_col * 1.12, 5, 1, false);
        }
    }
    // Subsurface creeping rhizome crown (sunk beneath soil so bracken rises naturally from 5 spaced stipes!)
    if !is_tree_fern {
        add_uv_sphere(wood, Vec3::new(0.0, -0.04, 0.0), 0.055, bark * 0.45, 6, 8, 0);
    }

    // Mature arching pinnate (or tall-stiped triangular tripinnate bracken!) fronds
    for fi in 0..frond_count {
        let az = fi as f32 * golden + rng.range(-0.18, 0.18);
        let rad = Vec3::new(az.cos(), 0.0, az.sin());
        let side = Vec3::new(-rad.z, 0.0, rad.x);
        let flen = flen_base * rng.range(0.78, 1.18);
        let tier = fi as f32 / frond_count as f32;
        let pitch = if is_bracken { 1.18 + 0.32 * tier } else { 0.55 + 0.55 * tier };
        // Bracken spreads upright stipes along a 0.32m creeping rhizome footprint instead of a single central funnel!
        let f_origin = if is_bracken {
            let rz = (fi % 5) as f32 * (TAU / 5.0) + rng.range(-0.22, 0.22);
            let rd = rng.range(0.08, 0.28);
            Vec3::new(rz.cos() * rd, -0.03, rz.sin() * rd)
        } else {
            origin
        };

        let steps = if draft { 8 } else { 16 };
        let mut rpts = Vec::with_capacity(steps);
        let mut rrads = Vec::with_capacity(steps);
        let droop_var = rng.range(0.46, 0.72);
        for s in 0..steps {
            let t = s as f32 / (steps - 1) as f32;
            let (out_r, y) = if is_bracken {
                // Graceful upright stipe flaring naturally into varied arching triangular blade (zero martini-glass funnel!)
                let s_t = t * t * (3.0 - 2.0 * t);
                let out_v = flen * (0.06 * t + 0.94 * t * s_t);
                let y_v = flen * (1.16 * t - droop_var * t * t * (1.0 + 0.16 * (1.0 - s_t)));
                (out_v, y_v)
            } else {
                (flen * t, pitch * flen * t - 0.58 * flen * t * t)
            };
            rpts.push(f_origin + rad * out_r + Vec3::Y * y);
            rrads.push((0.012 * flen.max(0.5) * (1.0 - t * 0.85)).max(0.002));
        }
        add_tube(fol, &rpts, &rrads, if is_bracken { bark * 0.58 } else { leaf_col * 0.55 }, leaf_col * 0.78, 4, 1, false);

        let pairs = if draft { 8 } else if is_bracken { 12 } else { 16 };
        for pi in 1..=pairs {
            let t = if is_bracken {
                0.36 + 0.62 * (pi as f32 / pairs as f32)
            } else {
                0.12 + 0.86 * (pi as f32 / pairs as f32)
            };
            let (pos, tan) = sample_pts(&rpts, t);
            let env = if is_bracken {
                // Broad triangular deltoid bracken outline tapering sharply to apex!
                let u = ((t - 0.36) / 0.64).clamp(0.0, 1.0);
                (1.0 - u * 0.88).powf(0.82)
            } else {
                (t * PI).sin().powf(0.62)
            };
            let plen = flen * if is_bracken { 0.42 } else { 0.21 } * env;
            for sgn in [-1.0f32, 1.0f32] {
                let pdir = (side * sgn * 0.90 + tan * 0.28 + Vec3::Y * if is_bracken { 0.04 } else { 0.12 }).normalize();
                let p1 = pos + pdir * (plen * 0.55) + Vec3::Y * (plen * 0.08);
                let p2 = pos + pdir * plen - Vec3::Y * (plen * 0.10);
                if is_bracken {
                    // Tripinnate secondary pinnule sub-leaflets branching off primary pinna
                    add_tube(fol, &[pos, p1, p2], &[0.004, 0.0025, 0.0012], leaf_col * 0.60, leaf_col * 0.78, 3, 1, false);
                    let sub_n = if draft { 3 } else { 6 };
                    for si in 1..=sub_n {
                        let su = si as f32 / (sub_n + 1) as f32;
                        let sp = if su < 0.5 { pos.lerp(p1, su * 2.0) } else { p1.lerp(p2, (su - 0.5) * 2.0) };
                        let slen = plen * 0.28 * (1.0 - su * 0.55);
                        for ss in [-1.0f32, 1.0f32] {
                            let sdir = (tan * ss * 0.85 + pdir * 0.35 - Vec3::Y * 0.10).normalize();
                            add_blade_strip(fol, &[sp, sp + sdir * (slen * 0.55), sp + sdir * slen], slen * 0.30, slen * 0.06, leaf_col * rng.range(0.76, 1.22), 1);
                        }
                    }
                } else if is_tree_fern {
                    // Lacy bipinnate Cyathea tree-fern fronds with secondary pinnules!
                    add_tube(fol, &[pos, p1, p2], &[0.0038, 0.0022, 0.0012], leaf_col * 0.54, leaf_col * 0.76, 3, 1, false);
                    let sub_n = if draft { 4 } else { 8 };
                    for si in 1..=sub_n {
                        let su = si as f32 / (sub_n + 1) as f32;
                        let sp = if su < 0.5 { pos.lerp(p1, su * 2.0) } else { p1.lerp(p2, (su - 0.5) * 2.0) };
                        let slen = plen * 0.22 * (1.0 - su * 0.50);
                        for ss in [-1.0f32, 1.0f32] {
                            let sdir = (tan * ss * 0.88 + pdir * 0.30 - Vec3::Y * 0.08).normalize();
                            add_blade_strip(fol, &[sp, sp + sdir * (slen * 0.55), sp + sdir * slen], slen * 0.32, slen * 0.07, leaf_col * rng.range(0.74, 1.22), 1);
                        }
                    }
                } else {
                    add_blade_strip(fol, &[pos, p1, p2], plen * 0.24, plen * 0.04, leaf_col * rng.range(0.80, 1.24), 1);
                }
            }
        }
    }

    // Signature smooth circinate fiddlehead spirals in center (smaller, velvety olive-brown grading to fresh young green!)
    for ci in 0..4 {
        let az = ci as f32 * (TAU / 4.0) + rng.range(-0.25, 0.25);
        let rad = Vec3::new(az.cos(), 0.0, az.sin());
        let h_f = flen_base * rng.range(0.26, 0.38);
        let mut spts = Vec::with_capacity(32);
        let mut srads = Vec::with_capacity(32);
        for s in 0..32 {
            let t = s as f32 / 31.0;
            if t < 0.38 {
                let u = t / 0.38;
                spts.push(origin + rad * (0.03 * u) + Vec3::Y * (h_f * u));
            } else {
                let u = (t - 0.38) / 0.62;
                let ang = u * TAU * 1.45;
                let sr = h_f * 0.14 * (1.0 - u * 0.78);
                let center = origin + rad * (0.03 + h_f * 0.14) + Vec3::Y * h_f;
                spts.push(center - rad * (ang.cos() * sr) + Vec3::Y * (ang.sin() * sr));
            }
            srads.push((0.010 * flen_base.max(0.5) * (1.0 - t * 0.66)).max(0.0018));
        }
        add_tube(fol, &spts, &srads, Vec3::new(0.28, 0.24, 0.12), leaf_col * 0.88, 7, 1, true);
    }
}

// ============================================================================
// 3. Shrubs, Bushes & Hedges (Multi-stem basal + SDF topiary clipping + blooms)
// ============================================================================
#[allow(clippy::too_many_arguments)]
fn build_shrub(
    recipe: &SpeciesRecipe,
    variant: &str,
    age: f32,
    bark: Vec3,
    leaf_col: Vec3,
    acc_col: Vec3,
    rng: &mut LineageRng,
    draft: bool,
    wood: &mut MeshData,
    fol: &mut MeshData,
    acc: &mut MeshData,
) {
    // Formal crisp SDF-clipped Boxwood Topiary Hedge vs natural mound shrub
    let h = recipe.growth.height * (0.55 + 0.45 * age);
    let r = recipe.growth.crown_radius;
    let is_hedge = variant == "hedge";
    let is_bloom = variant == "rhododendron";
    let is_sage = variant == "sagebrush" || recipe.id == "sagebrush";
    let half_x = r;
    let half_z = r * 0.36;
    let clamp_hedge = |mut p: Vec3| -> Vec3 {
        if is_hedge {
            p.x = p.x.clamp(-half_x * 0.96, half_x * 0.96);
            p.z = p.z.clamp(-half_z * 0.94, half_z * 0.94);
            p.y = p.y.clamp(0.02, h * 0.96);
        } else {
            p.y = p.y.max(0.06);
        }
        p
    };

    let mut leaf_sockets: Vec<(Vec3, Vec3)> = Vec::new();
    let mut bloom_sockets: Vec<Vec3> = Vec::new();
    let stems = if is_hedge { 14 } else { 13 };

    for si in 0..stems {
        let ox = if is_hedge {
            ((si as f32 / (stems - 1).max(1) as f32) - 0.5) * half_x * 1.72 + rng.range(-0.04, 0.04)
        } else {
            rng.range(-0.14, 0.14)
        };
        let oz = if is_hedge { rng.range(-half_z * 0.45, half_z * 0.45) } else { rng.range(-0.14, 0.14) };
        let p0 = Vec3::new(ox, -0.06, oz);
        let az = rng.range(0.0, TAU);
        let spread = if is_hedge { 0.26 } else { rng.range(0.45, 0.88) };
        let dir = Vec3::new(az.cos() * spread, 1.0, az.sin() * spread).normalize();
        let slen = h * rng.range(0.70, 0.90);
        let mut pts = Vec::with_capacity(5);
        let mut rads = Vec::with_capacity(5);
        let mut p = p0;
        let mut d = dir;
        for s in 0..5 {
            let t = s as f32 / 4.0;
            pts.push(if s == 0 { p0 } else { clamp_hedge(p) });
            rads.push((0.020 * (1.0 - t * 0.88)).max(if is_sage { 0.0018 } else { 0.004 }));
            let gnarl_amt = if is_sage { 0.42 } else { 0.24 };
            d = (d + rng.unit_vec3() * gnarl_amt + if is_sage { Vec3::new((t * 7.0).sin() * 0.18, 0.0, (t * 5.0).cos() * 0.18) } else { Vec3::ZERO }).normalize();
            p += d * (slen / 4.0);
        }
        add_tube(wood, &pts, &rads, bark * 0.70, bark, 5, 0, true);
        if is_bloom
            && let Some(&stem_tip) = pts.last() {
                bloom_sockets.push(stem_tip);
            }

        let sub_twigs = if is_hedge { 6 } else { 7 };
        for ti in 0..sub_twigs {
            let t_parent = if is_hedge {
                0.24 + 0.70 * (ti as f32 / sub_twigs.max(1) as f32)
            } else if is_sage {
                // Keep sagebrush foliage along upper 65% so gnarled woody pale stems show cleanly!
                0.35 + 0.60 * (ti as f32 / sub_twigs.max(1) as f32)
            } else {
                0.08 + 0.86 * (ti as f32 / sub_twigs.max(1) as f32)
            };
            let (tp, _) = sample_pts(&pts, t_parent);
            let taz = az + ti as f32 * 2.399 + rng.range(-0.3, 0.3);
            let tdir = Vec3::new(taz.cos() * 0.92, rng.range(if is_hedge { 0.08 } else { -0.12 }, 0.50), taz.sin() * 0.92).normalize();
            let tlen = if is_hedge { rng.range(0.16, 0.28) } else { rng.range(0.24, 0.50) };
            let t1 = clamp_hedge(tp + tdir * (tlen * 0.5));
            let t2 = clamp_hedge(tp + tdir * tlen + Vec3::Y * rng.range(-0.02, 0.05));
            add_tube(wood, &[tp, t1, t2], &[0.006, 0.0038, 0.0016], bark * 0.58, bark * 0.72, 4, 0, true);
            leaf_sockets.push((tp.lerp(t1, 0.5), tdir));
            leaf_sockets.push((t1, tdir));
            leaf_sockets.push((t2, tdir));
            bloom_sockets.push(t2);
        }
        if is_sage
            && let Some(&stem_tip) = pts.last() {
                leaf_sockets.push((stem_tip, Vec3::Y));
            }
    }

    // For Boxwood Hedge, `build_specialized` attaches 8 reusable dense BuxusOval shoot prototypes!
    if is_hedge && !draft {
        return;
    }

    // Attach 100% of leaves onto real twigs (sagebrush distributes narrow trident leaves along distal 14cm!)
    let leaves_per_socket = if draft { 2 } else if is_sage { 12 } else { 6 };
    for (sock, sdir) in &leaf_sockets {
        for li in 0..leaves_per_socket {
            let yaw = if is_sage {
                li as f32 * 2.399 + rng.range(-0.22, 0.22)
            } else {
                li as f32 * 2.399 + rng.range(-0.35, 0.35)
            };
            let lp = if is_sage {
                let back_d = (li as f32 / leaves_per_socket.max(1) as f32) * 0.14;
                let node_off = Vec3::new(yaw.cos(), 0.25, yaw.sin()).normalize() * 0.006;
                clamp_hedge(*sock - *sdir * back_d + node_off)
            } else {
                clamp_hedge(*sock + *sdir * rng.range(-0.006, 0.012) + rng.unit_vec3() * 0.010)
            };
            let scale_m = rng.range(1.05, 1.45);
            let mut leaf = if is_sage {
                // Iconic tiny narrow silvery 3-toothed wedge sagebrush leaf (Artemisia tridentata)!
                let mut m = MeshData::default();
                let l_len = 0.038 * scale_m;
                let col = leaf_col * rng.range(0.84, 1.18);
                let b_base = m.positions.len() as u32;
                let pts = [
                    Vec3::new(-0.0028, 0.0, 0.0),
                    Vec3::new( 0.0028, 0.0, 0.0),
                    Vec3::new(-0.0095, 0.002, l_len * 0.72),
                    Vec3::new( 0.0000, 0.003, l_len * 0.72),
                    Vec3::new( 0.0095, 0.002, l_len * 0.72),
                    Vec3::new(-0.0085, 0.001, l_len * 0.96),
                    Vec3::new(-0.0038, 0.002, l_len * 0.78),
                    Vec3::new( 0.0000, 0.001, l_len * 1.02),
                    Vec3::new( 0.0038, 0.002, l_len * 0.78),
                    Vec3::new( 0.0085, 0.001, l_len * 0.96),
                ];
                for (pi, &pt) in pts.iter().enumerate() {
                    m.positions.push(pt);
                    m.normals.push(Vec3::Y);
                    m.uvs.push(Vec2::new((pt.x / 0.02 + 0.5).clamp(0.0, 1.0), (pt.z / l_len).clamp(0.0, 1.0)));
                    m.colors.push(col * (0.86 + 0.18 * (pi as f32 / 9.0)));
                    m.wind_weights.push(0.55);
                    m.mat_ids.push(1);
                }
                m.indices.extend_from_slice(&[
                    b_base, b_base + 2, b_base + 3,
                    b_base, b_base + 3, b_base + 1,
                    b_base + 1, b_base + 3, b_base + 4,
                    b_base + 2, b_base + 5, b_base + 6,
                    b_base + 2, b_base + 6, b_base + 3,
                    b_base + 3, b_base + 6, b_base + 7,
                    b_base + 3, b_base + 7, b_base + 8,
                    b_base + 3, b_base + 8, b_base + 4,
                    b_base + 4, b_base + 8, b_base + 9,
                ]);
                m
            } else {
                build_opaque_leaf(
                    recipe.foliage.leaf_shape,
                    recipe.foliage.leaf_length * scale_m,
                    recipe.foliage.leaf_width * scale_m,
                    rng.range(0.08, 0.24),
                    rng.range(0.18, 0.42),
                    leaf_col * rng.range(0.68, 1.24),
                    true,
                )
            };
            let rot = if is_sage {
                Quat::from_rotation_arc(Vec3::Z, (*sdir * 0.80 + Vec3::new(yaw.cos() * 0.42, 0.34, yaw.sin() * 0.42)).normalize())
            } else {
                Quat::from_rotation_y(yaw) * Quat::from_rotation_x(rng.range(-0.62, 0.62))
            };
            transform_mesh(&mut leaf, Mat4::from_rotation_translation(rot, lp));
            fol.append(&leaf);
        }
    }

    // Rounded domed terminal rhododendron flower trusses on sunlit tips (ZERO bare protruding sticks!)
    if is_bloom {
        // Fill upper central crown organically with low curved nested foliage rosettes (NO bare vertical umbrella poles!)
        let top_h = recipe.growth.height * (0.60 + 0.40 * age) * 0.56;
        for ci in 0..3 {
            let ca = ci as f32 * (TAU / 3.0) + rng.range(-0.25, 0.25);
            let c_off = Vec3::new(ca.cos() * 0.20, top_h + 0.06 * ci as f32, ca.sin() * 0.20);
            let c_mid = Vec3::new(ca.cos() * 0.08, top_h * 0.62, ca.sin() * 0.08);
            add_tube(wood, &[Vec3::new(0.0, top_h * 0.30, 0.0), c_mid, c_off], &[0.014, 0.010, 0.007], bark * 0.62, leaf_col * 0.52, 5, 0, true);
            for ri in 0..2 {
                let r_pos = if ri == 0 { c_mid } else { c_off };
                let cnt = if ri == 0 { 6 } else { 8 };
                for wi in 0..cnt {
                    let mut wl = build_opaque_leaf(
                        LeafShape::RhododendronOblong,
                        recipe.foliage.leaf_length * (1.16 + 0.14 * ri as f32),
                        recipe.foliage.leaf_width * (1.16 + 0.12 * ri as f32),
                        0.16,
                        0.26,
                        leaf_col * rng.range(0.68, 1.16),
                        true,
                    );
                    let wrot = Quat::from_rotation_y(wi as f32 * (TAU / cnt as f32) + ri as f32 * 0.5) * Quat::from_rotation_x(0.32);
                    transform_mesh(&mut wl, Mat4::from_rotation_translation(wrot, r_pos));
                    fol.append(&wl);
                }
            }
        }
        for (ti, &p) in bloom_sockets.iter().enumerate() {
            // Every tip ends inside a lush 6-leaf whorl (ZERO bare protruding skewer twigs!)
            for wi in 0..6 {
                let mut wl = build_opaque_leaf(
                    LeafShape::RhododendronOblong,
                    recipe.foliage.leaf_length * 1.18,
                    recipe.foliage.leaf_width * 1.18,
                    0.18,
                    0.26,
                    leaf_col * rng.range(0.76, 1.18),
                    true,
                );
                let wrot = Quat::from_rotation_y(wi as f32 * (TAU / 6.0)) * Quat::from_rotation_x(0.35);
                transform_mesh(&mut wl, Mat4::from_rotation_translation(wrot, p));
                fol.append(&wl);
            }
            if ti % 2 == 0 {
                // Spherical umbel truss of 7 radially splayed 3D flared 5-petal bell/trumpet florets + stamen tips!
                for fi in 0..7 {
                    let (f_dir, f_off) = if fi == 0 {
                        (Vec3::Y, Vec3::Y * 0.052)
                    } else {
                        let fa = (fi - 1) as f32 * (TAU / 6.0) + rng.range(-0.18, 0.18);
                        let d = Vec3::new(fa.cos() * 0.78, 0.62, fa.sin() * 0.78).normalize();
                        (d, d * 0.058)
                    };
                    let fc = p + f_off;
                    let frot = Quat::from_rotation_arc(Vec3::Y, f_dir);
                    // Pedicel stalk
                    add_tube(fol, &[p, fc], &[0.0032, 0.0024], leaf_col * 0.56, leaf_col * 0.78, 4, 1, false);
                    // 5 smoothly subdivided cupped flared trumpet bell petals forming a true 3D bell floret
                    for pi in 0..5 {
                        let pa = pi as f32 * (TAU / 5.0);
                        let p_dir = frot * Vec3::new(pa.cos() * 0.68, 0.73, pa.sin() * 0.68).normalize();
                        let p_side = frot * Vec3::new(-pa.sin(), 0.0, pa.cos());
                        let p_out = frot * Vec3::new(pa.cos(), -0.18, pa.sin()).normalize();
                        let p_len = 0.052 * rng.range(0.92, 1.12);
                        let p_hw = 0.021;
                        let p_col = acc_col.lerp(Vec3::new(0.96, 0.78, 0.90), 0.25) * rng.range(0.86, 1.16);
                        let p_r1 = fc + p_dir * (p_len * 0.36);
                        let p_r2 = fc + p_dir * (p_len * 0.74) + p_out * 0.008;
                        let p_tip = fc + p_dir * p_len + p_out * 0.022;
                        let base_idx = acc.positions.len() as u32;
                        let v_pts = [
                            fc + p_side * (-p_hw * 0.22),
                            fc + p_side * (p_hw * 0.22),
                            p_r1 + p_side * (-p_hw * 0.56),
                            p_r1 + p_side * (p_hw * 0.56),
                            p_r2 + p_side * (-p_hw * 0.92),
                            p_r2 + p_side * (p_hw * 0.92),
                            p_tip,
                        ];
                        let pn = (p_dir.cross(p_side)).normalize_or(f_dir);
                        for (vi, vp) in v_pts.iter().enumerate() {
                            acc.positions.push(*vp);
                            acc.normals.push(pn);
                            acc.uvs.push(Vec2::new(if vi % 2 == 0 { 0.2 } else { 0.8 }, vi as f32 / 6.0));
                            acc.colors.push(if vi == 6 { p_col * 1.16 } else if vi < 2 { acc_col * 0.72 } else { p_col });
                            acc.wind_weights.push(0.20);
                            acc.mat_ids.push(2);
                        }
                        acc.indices.extend_from_slice(&[
                            base_idx, base_idx + 1, base_idx + 3,
                            base_idx, base_idx + 3, base_idx + 2,
                            base_idx + 2, base_idx + 3, base_idx + 5,
                            base_idx + 2, base_idx + 5, base_idx + 4,
                            base_idx + 4, base_idx + 5, base_idx + 6,
                        ]);
                    }
                    // Thin curved stamen filaments + tiny cream anthers inside each flared bell
                    for st in 0..4 {
                        let sa = st as f32 * (TAU / 4.0);
                        let s_mid = fc + frot * Vec3::new(sa.cos() * 0.006, 0.022, sa.sin() * 0.006);
                        let s_tip = fc + frot * Vec3::new(sa.cos() * 0.013, 0.044, sa.sin() * 0.013);
                        add_tube(acc, &[fc, s_mid, s_tip], &[0.0014, 0.0010, 0.0008], Vec3::new(0.88, 0.68, 0.74), Vec3::new(0.95, 0.88, 0.62), 3, 2, false);
                        add_uv_sphere(acc, s_tip, 0.0026, Vec3::new(0.95, 0.88, 0.62), 3, 4, 2);
                    }
                }
            }
        }
    }
}

// ============================================================================
// 4. Vines, Ivies & Creepers (Weathered stone host wall + climbing stems + catenary drapes)
// ============================================================================
#[allow(clippy::too_many_arguments)]
fn build_vine(
    recipe: &SpeciesRecipe,
    variant: &str,
    age: f32,
    bark: Vec3,
    leaf_col: Vec3,
    acc_col: Vec3,
    rng: &mut LineageRng,
    draft: bool,
    wood: &mut MeshData,
    fol: &mut MeshData,
    acc: &mut MeshData,
) {
    let wall_h = recipe.growth.height * (0.65 + 0.35 * age);
    let wall_w = recipe.growth.crown_radius * 1.45;
    let is_wisteria = variant == "wisteria";

    // Build weathered ashlar stone masonry wall host in `wood` with crisp vertex-colored courses
    // (individual beveled stone blocks separated by recessed mortar seams — zero bark marbling!)
    let courses = 8usize;
    let cols = 6usize;
    let block_h = wall_h / courses as f32;
    let block_w = wall_w / cols as f32;
    // Mortar backing core (in `acc` so it uses clean untextured stone shading, ZERO bark marbling!)
    add_box(acc, Vec3::new(0.0, wall_h * 0.5, -0.22), Vec3::new(wall_w * 0.5, wall_h * 0.5, 0.20), Vec3::new(0.22, 0.21, 0.19));
    for row in 0..courses {
        let stagger = if row % 2 == 1 { block_w * 0.5 } else { 0.0 };
        let yc = (row as f32 + 0.5) * block_h;
        for col in 0..=cols {
            let x0 = (col as f32 * block_w - wall_w * 0.5 - stagger).max(-wall_w * 0.5);
            let x1 = ((col + 1) as f32 * block_w - wall_w * 0.5 - stagger).min(wall_w * 0.5);
            if x1 - x0 < 0.08 {
                continue;
            }
            let xc = 0.5 * (x0 + x1);
            let tone = rng.range(0.30, 0.44);
            let warm = rng.range(-0.02, 0.03);
            let stone_col = Vec3::new(tone + warm, tone, tone - warm * 0.8);
            let protrude = rng.range(0.005, 0.022);
            add_box(
                acc,
                Vec3::new(xc, yc, -0.02 + protrude * 0.5),
                Vec3::new((x1 - x0) * 0.48, block_h * 0.46, 0.02 + protrude),
                stone_col,
            );
        }
    }
    // Stone coping cap along top edge
    add_box(acc, Vec3::new(0.0, wall_h + 0.06, -0.20), Vec3::new(wall_w * 0.5 + 0.06, 0.07, 0.27), Vec3::new(0.42, 0.40, 0.37));

    // Distinct wall morphologies:
    // - Wisteria: 2 thick gnarled woody trunks -> horizontal top cordon -> lush pedicel-attached racemes!
    // - English Ivy: dense lateral creeping wall mat + clinging dark aerial rootlets!
    let x_lim = wall_w * 0.44;
    if is_wisteria {
        // Asymmetric gnarled woody primary trunk on left + sinuous secondary vine lower across right
        let mut tpts = Vec::new();
        let mut trads = Vec::new();
        for s in 0..20 {
            let t = s as f32 / 19.0;
            let y = t * wall_h;
            let x = -wall_w * 0.36 + (t * 6.5).sin() * 0.19 + (t * 13.0).cos() * 0.05;
            tpts.push(Vec3::new(x.clamp(-x_lim, x_lim), y, 0.08 + (t * 4.5).cos() * 0.018));
            trads.push((0.078 * (1.0 - t * 0.48)).max(0.030));
        }
        add_tube(wood, &tpts, &trads, bark * 0.62, bark * 0.86, 12, 0, true);

        // Secondary asymmetric vine hugging wall diagonally from lower-right up toward mid cordon
        let mut s_vpts = Vec::new();
        let mut s_vrads = Vec::new();
        for s in 0..18 {
            let t = s as f32 / 17.0;
            let y = t * wall_h * 0.96;
            let x = wall_w * 0.32 - t * wall_w * 0.18 + (t * 9.0 + 1.2).sin() * 0.22;
            s_vpts.push(Vec3::new(x.clamp(-x_lim, x_lim), y, 0.07 + (t * 6.0).sin() * 0.014));
            s_vrads.push((0.044 * (1.0 - t * 0.54)).max(0.018));
        }
        add_tube(wood, &s_vpts, &s_vrads, bark * 0.66, bark * 0.88, 10, 0, true);

        // Horizontal twisted top cordon beam connecting trunks across wall coping
        let mut cpts = Vec::new();
        let mut crads = Vec::new();
        for s in 0..18 {
            let u = s as f32 / 17.0;
            let x = -wall_w * 0.45 + u * wall_w * 0.90;
            cpts.push(Vec3::new(x, wall_h - 0.06 + (u * 5.8 + 0.4).sin() * 0.07, 0.098 + (u * 9.0).cos() * 0.02));
            crads.push((0.040 - u * 0.020).max(0.015));
        }
        add_tube(wood, &cpts, &crads, bark * 0.70, bark * 0.90, 9, 0, true);

        // Lush compound pinnate foliage sprays along rising woody stems AND behind upper purple raceme curtain!
        for si in 0..46 {
            let u = si as f32 / 45.0;
            let is_lower = si >= 30;
            let base = if is_lower {
                let li = si - 30;
                if li < 10 {
                    let frac = 0.20 + (li % 5) as f32 * 0.16;
                    let (tp, _) = if li < 5 { sample_pts(&tpts, frac) } else { sample_pts(&s_vpts, frac) };
                    tp + Vec3::new(0.0, 0.0, 0.024)
                } else {
                    // Dense foliage backdrop behind upper purple raceme curtain
                    let bu = (li - 10) as f32 / 5.0;
                    Vec3::new((-0.38 + bu * 0.76) * wall_w, wall_h - rng.range(0.32, 0.62), 0.11)
                }
            } else {
                Vec3::new((-0.44 + u * 0.88) * wall_w, wall_h - rng.range(-0.14, 0.22), 0.11)
            };
            let drop = if is_lower { rng.range(0.18, 0.34) } else { rng.range(0.16, 0.44) };
            let dx = rng.signed() * if is_lower { 0.28 } else { 0.44 };
            let mut spts = Vec::new();
            let mut srads = Vec::new();
            for k in 0..7 {
                let f = k as f32 / 6.0;
                let out_z = if is_lower { 0.04 + f * 0.10 } else { 0.06 + (f * PI * 0.7).sin() * 0.22 + f * 0.16 };
                spts.push(base + Vec3::new(dx * f + (f * 4.0).sin() * 0.04, -drop * f + if is_lower { 0.0 } else { (f * PI).sin() * 0.08 }, out_z));
                srads.push((0.0085 * (1.0 - f * 0.85)).max(0.001));
            }
            add_tube(wood, &spts, &srads, bark * 0.78, leaf_col * 0.72, 5, 0, true);
            let pair_cnt = if draft { 3 } else { 5 };
            for pi in 0..pair_cnt {
                let t = 0.14 + 0.72 * (pi as f32 / (pair_cnt - 1).max(1) as f32);
                let (lp, ltan) = sample_pts(&spts, t);
                let side_v = Vec3::new(1.0, 0.0, 0.18).normalize();
                for side in [-1.0f32, 1.0f32] {
                    let mut lf = build_opaque_leaf(
                        LeafShape::WillowLanceolate,
                        recipe.foliage.leaf_length * rng.range(0.92, 1.22),
                        recipe.foliage.leaf_width * rng.range(1.00, 1.32),
                        0.14,
                        0.22,
                        leaf_col * rng.range(0.74, 1.22),
                        true,
                    );
                    let rot = Quat::from_rotation_arc(Vec3::Z, (side_v * side * 0.85 + ltan * 0.35 + Vec3::Z * 0.25).normalize());
                    transform_mesh(&mut lf, Mat4::from_rotation_translation(rot, lp + side_v * (side * 0.012)));
                    fol.append(&lf);
                }
            }
            // Terminal leaflet at rachis tip
            let (tip_p, tip_tan) = sample_pts(&spts, 1.0);
            let mut tlf = build_opaque_leaf(
                LeafShape::WillowLanceolate,
                recipe.foliage.leaf_length * 1.08,
                recipe.foliage.leaf_width * 1.16,
                0.14,
                0.22,
                leaf_col * 1.08,
                true,
            );
            let trot = Quat::from_rotation_arc(Vec3::Z, (tip_tan * 0.85 + Vec3::Z * 0.35).normalize());
            transform_mesh(&mut tlf, Mat4::from_rotation_translation(trot, tip_p));
            fol.append(&tlf);
        }

        // 4 arching leafy pergola shoots along the top coping (above racemes, never slicing through blossoms!)
        for ci in 0..4 {
            let cx = (-0.34 + 0.225 * ci as f32) * wall_w + rng.signed() * 0.06;
            let base = Vec3::new(cx, wall_h + 0.06, 0.11);
            let drop = rng.range(0.20, 0.38);
            let mut c_pts = Vec::new();
            let mut c_rads = Vec::new();
            for k in 0..9 {
                let f = k as f32 / 8.0;
                let sway_x = (f * 3.8 + ci as f32).sin() * 0.22 + (if ci % 2 == 0 { 1.0 } else { -1.0 }) * 0.18 * f;
                let arch_z = 0.08 + (f * PI * 0.85).sin() * 0.26 + f * 0.14;
                c_pts.push(base + Vec3::new(sway_x, -drop * f + (f * PI).sin() * 0.10, arch_z));
                c_rads.push((0.0075 * (1.0 - f * 0.80)).max(0.0014));
            }
            add_tube(wood, &c_pts, &c_rads, bark * 0.72, leaf_col * 0.65, 5, 0, true);
            for pi in 0..6 {
                let t = 0.12 + 0.82 * (pi as f32 / 5.0);
                let (lp, ltan) = sample_pts(&c_pts, t);
                let side_v = Vec3::new(1.0, 0.0, 0.15).normalize();
                for side in [-1.0f32, 1.0f32] {
                    let mut lf = build_opaque_leaf(
                        LeafShape::WillowLanceolate,
                        recipe.foliage.leaf_length * rng.range(0.90, 1.20),
                        recipe.foliage.leaf_width * rng.range(1.00, 1.30),
                        0.15,
                        0.24,
                        leaf_col * rng.range(0.74, 1.22),
                        true,
                    );
                    let rot = Quat::from_rotation_arc(Vec3::Z, (side_v * side * 0.80 + ltan * 0.35 + Vec3::Z * 0.30).normalize());
                    transform_mesh(&mut lf, Mat4::from_rotation_translation(rot, lp + side_v * (side * 0.012)));
                    fol.append(&lf);
                }
            }
        }

        // Lush clustered gently curved conical deep violet-amethyst racemes hanging cleanly below the leafy canopy!
        for ri in 0..42 {
            let cluster_u = (ri as f32 / 41.0) * 0.88 - 0.44 + (ri as f32 * 1.9).sin() * 0.06;
            let rx = cluster_u * wall_w + rng.signed() * 0.07;
            let start_y = wall_h - rng.range(0.14, 0.52);
            let bp = Vec3::new(rx.clamp(-x_lim, x_lim), start_y, rng.range(0.18, 0.34));
            let rlen = rng.range(0.55, 1.48);
            let sway_x = rng.signed() * 0.145;
            let sway_z = rng.range(0.02, 0.085);
            let s1 = bp - Vec3::Y * (rlen * 0.34) + Vec3::new(sway_x * 0.85, 0.0, sway_z * 0.95);
            let s2 = bp - Vec3::Y * (rlen * 0.68) + Vec3::new(-sway_x * 0.32, 0.0, sway_z * 0.55);
            let tip_r = bp - Vec3::Y * rlen + Vec3::new(sway_x * 0.18, 0.0, sway_z * 0.28);
            let r_pts = [bp + Vec3::Y * 0.06, bp, s1, s2, tip_r];
            add_tube(fol, &r_pts, &[0.010, 0.007, 0.0045, 0.0020], leaf_col * 0.56, leaf_col * 0.76, 6, 1, true);
            for pi in 0..38 {
                let u = pi as f32 / 37.0;
                let a = pi as f32 * 2.399;
                let (stem_p, _) = sample_pts(&r_pts, 0.12 + 0.88 * u);
                let cone = 1.0 - u * 0.72;
                let rad_b = cone * 0.032;
                let pp = stem_p + Vec3::new(a.cos() * rad_b, -0.004, a.sin() * rad_b);
                add_tube(fol, &[stem_p, pp], &[0.0018, 0.0012], leaf_col * 0.58, acc_col * 0.72, 4, 1, false);
                let fcol = (acc_col * Vec3::new(0.82, 0.62, 1.12)).lerp(Vec3::new(0.76, 0.64, 0.94), u * 0.45) * (0.76 + 0.34 * (1.0 - u));
                // Plump rounded overlapping 3D pea-blossom buds tapering along curved raceme stem
                let mut banner = build_opaque_leaf(LeafShape::BuxusOval, 0.068 * (0.68 + 0.42 * cone), 0.062 * (0.68 + 0.42 * cone), 0.34, 0.38, fcol * 1.14, true);
                let brot = Quat::from_rotation_y(a) * Quat::from_rotation_x(-0.48);
                transform_mesh(&mut banner, Mat4::from_rotation_translation(brot, pp));
                acc.append(&banner);
                let mut keel = build_opaque_leaf(LeafShape::BuxusOval, 0.048 * (0.65 + 0.45 * cone), 0.032 * (0.65 + 0.45 * cone), 0.20, 0.36, fcol * 0.78, true);
                let krot = Quat::from_rotation_y(a) * Quat::from_rotation_x(0.82);
                transform_mesh(&mut keel, Mat4::from_rotation_translation(krot, pp - Vec3::Y * 0.006));
                acc.append(&keel);
            }
        }
    } else {
        // Organic asymmetric dendritic English Ivy colonization (non-uniform heights & creeping runners!)
        let basal_trunks = 7usize;
        for bi in 0..basal_trunks {
            let bx = (-0.42 + 0.84 * rng.next_f32()) * wall_w;
            let mut branches_to_draw: Vec<Vec<Vec3>> = Vec::new();
            let mut main_pts = Vec::new();
            let mut main_rads = Vec::new();
            let mut cx = bx.clamp(-x_lim, x_lim);
            let mut cy = 0.0f32;
            let mut ang = rng.range(-0.42, 0.42);
            let top_target = wall_h * match bi % 3 {
                0 => rng.range(0.76, 1.00),
                1 => rng.range(0.42, 0.72),
                _ => rng.range(0.28, 0.62),
            };
            let wave_phase = rng.range(0.0, TAU);
            for s in 0..16 {
                let t = s as f32 / 15.0;
                main_pts.push(Vec3::new(cx, cy, 0.056 + rng.range(0.0, 0.008)));
                main_rads.push((0.017 * (1.0 - t * 0.72)).max(0.003));
                ang = (ang + rng.signed() * 0.36 + (t * 5.2 + wave_phase).sin() * 0.22).clamp(-0.78, 0.78);
                let step_y = top_target / 15.0;
                cy = (cy + step_y).min(wall_h + 0.06);
                cx = (cx + ang * step_y * 0.82).clamp(-x_lim, x_lim);
            }
            add_tube(wood, &main_pts, &main_rads, bark * 0.62, bark * 0.84, 6, 0, true);
            for _sub in 0..4 {
                let spawn_t = rng.range(0.10, 0.82);
                let (sp, _) = sample_pts(&main_pts, spawn_t);
                let side_sign = if rng.chance(0.5) { 1.0 } else { -1.0 };
                let mut sx = sp.x;
                let mut sy = sp.y;
                let mut sang = side_sign * rng.range(0.28, 1.08);
                let mut spts = Vec::new();
                let mut srads = Vec::new();
                for k in 0..10 {
                    let kt = k as f32 / 9.0;
                    spts.push(Vec3::new(sx, sy, 0.060 + rng.range(0.0, 0.006)));
                    srads.push((0.009 * (1.0 - kt * 0.76)).max(0.002));
                    sang = (sang + rng.signed() * 0.38 + (kt * 4.2 + wave_phase).cos() * 0.22).clamp(-1.18, 1.18);
                    let dl = rng.range(0.12, 0.24);
                    sx = (sx + sang.sin() * dl).clamp(-x_lim, x_lim);
                    sy = (sy + sang.cos() * dl * 0.72).clamp(0.08, wall_h + 0.06);
                }
                add_tube(wood, &spts, &srads, bark * 0.66, leaf_col * 0.62, 5, 0, true);
                branches_to_draw.push(spts);
            }
            let tip_pt = main_pts.last().copied().unwrap_or(Vec3::ZERO);
            branches_to_draw.push(main_pts);

            for pts in &branches_to_draw {
                for &pt in pts.iter().take(pts.len().saturating_sub(1)).skip(1) {
                    if pt.y < wall_h {
                        add_tube(wood, &[pt, Vec3::new(pt.x, pt.y, 0.015)], &[0.0024, 0.0010], bark * 0.40, bark * 0.30, 3, 0, false);
                    }
                }
                // Realistic scaled ivy leaves (0.55x smaller, +65% denser coverage!)
                let lcnt = if draft { 22 } else { 46 };
                for li in 0..lcnt {
                    let t = (0.04 + 0.94 * (li as f32 / (lcnt - 1).max(1) as f32) + rng.range(-0.02, 0.02)).clamp(0.02, 0.98);
                    let (p, _) = sample_pts(pts, t);
                    let lat_off = Vec3::new(rng.signed() * 0.055, rng.signed() * 0.045, rng.range(0.006, 0.022));
                    let mut leaf = build_opaque_leaf(
                        recipe.foliage.leaf_shape,
                        recipe.foliage.leaf_length * rng.range(0.76, 1.02),
                        recipe.foliage.leaf_width * rng.range(0.76, 1.02),
                        rng.range(0.06, 0.16),
                        rng.range(0.14, 0.24),
                        leaf_col * rng.range(0.50, 1.06),
                        true,
                    );
                    let rot = Quat::from_rotation_x(rng.range(0.72, 1.32)) * Quat::from_rotation_z(rng.range(-1.55, 1.55));
                    transform_mesh(&mut leaf, Mat4::from_rotation_translation(rot, p + lat_off));
                    fol.append(&leaf);
                }
            }
            // Spawn organic catenary overhang shoots along coping AND flanks (natural trailing ivy curtains!)
            let tip_y = tip_pt.y;
            let tip_x = tip_pt.x;
            if tip_y >= wall_h * 0.82 || bi % 2 == 0 {
                let drop = rng.range(0.32, 0.72);
                let ox = if tip_y >= wall_h * 0.82 { tip_x } else { (bi as f32 / 5.0 - 0.5) * wall_w * 0.86 };
                let oy = if tip_y >= wall_h * 0.82 { tip_y } else { wall_h * rng.range(0.55, 0.90) };
                let mut opts = Vec::new();
                let mut orads = Vec::new();
                for s in 0..7 {
                    let f = s as f32 / 6.0;
                    opts.push(Vec3::new(ox + (f * 3.4 + bi as f32).sin() * 0.06, oy - f * drop, 0.072 + (f * 1.5).sin() * 0.115));
                    orads.push((0.008 * (1.0 - f * 0.72)).max(0.002));
                }
                add_tube(wood, &opts, &orads, bark * 0.68, leaf_col * 0.65, 4, 0, true);
                for li in 0..12 {
                    let t = 0.10 + 0.88 * (li as f32 / 11.0);
                    let (lp, _) = sample_pts(&opts, t);
                    let mut leaf = build_opaque_leaf(
                        recipe.foliage.leaf_shape,
                        recipe.foliage.leaf_length * rng.range(0.85, 1.25),
                        recipe.foliage.leaf_width * rng.range(0.85, 1.25),
                        0.12,
                        0.22,
                        leaf_col * rng.range(0.76, 1.24),
                        true,
                    );
                    let rot = Quat::from_rotation_x(rng.range(0.95, 1.45)) * Quat::from_rotation_z(rng.range(-0.6, 0.6));
                    transform_mesh(&mut leaf, Mat4::from_rotation_translation(rot, lp));
                    fol.append(&leaf);
                }
            }
        }
    }
}

// ============================================================================
// 5. Grasses, Reeds & Bamboo (100% opaque 3D V-creased blades + jointed culms!)
// ============================================================================
#[allow(clippy::too_many_arguments)]
fn build_grass(
    recipe: &SpeciesRecipe,
    variant: &str,
    age: f32,
    bark: Vec3,
    leaf_col: Vec3,
    _acc_col: Vec3,
    rng: &mut LineageRng,
    draft: bool,
    wood: &mut MeshData,
    fol: &mut MeshData,
    acc: &mut MeshData,
) {
    let h = recipe.growth.height * (0.65 + 0.35 * age);
    let r = recipe.growth.crown_radius;

    // Grounded dry golden-tan fallen bamboo culm sheaths (strictly flat & clustered near base!)
    if variant == "bamboo" {
        // Only scatter flat fallen bamboo sheaths inside culm footprint (no loose ground-clipping shards)
        for _ in 0..24 {
            let az = rng.range(0.0, TAU);
            let d0 = rng.range(0.06, r * 0.36);
            let yaw = rng.range(0.0, TAU);
            let bp = Vec3::new(az.cos() * d0, 0.008, az.sin() * d0);
            let f = Vec3::new(yaw.cos(), 0.0, yaw.sin());
            let l = rng.range(0.10, 0.16);
            let mid = bp + f * (l * 0.5) + Vec3::Y * 0.003;
            let tip = bp + f * l + Vec3::Y * 0.002;
            let dry_col = Vec3::new(0.42, 0.32, 0.14).lerp(Vec3::new(0.30, 0.22, 0.10), rng.next_f32());
            add_blade_strip(fol, &[bp, mid, tip], 0.015, 0.003, dry_col * rng.range(0.78, 1.14), 1);
        }
        let culms = 10usize;
        for ci in 0..culms {
            let az = ci as f32 * 2.399 + rng.range(-0.22, 0.22);
            let dist = rng.range(0.14, r * 0.62);
            let p0 = Vec3::new(az.cos() * dist, -0.08, az.sin() * dist);
            let ch = h * rng.range(0.74, 1.12);
            let lean = Vec3::new(az.cos() * rng.range(0.08, 0.24), 0.0, az.sin() * rng.range(0.08, 0.24));
            let segs = 22usize;
            let mut pts = Vec::with_capacity(segs);
            let mut rads = Vec::with_capacity(segs);
            let base_col = bark.lerp(Vec3::new(0.28, 0.34, 0.12), rng.range(0.0, 0.45));
            for s in 0..segs {
                let t = s as f32 / (segs - 1) as f32;
                let p = p0 + lean * (t * t * ch) + Vec3::Y * (t * ch);
                let tip_taper = if t > 0.86 { 1.0 - ((t - 0.86) / 0.14) * 0.72 } else { 1.0 };
                let root_swell = if t < 0.08 { 1.0 + (1.0 - t / 0.08).powi(2) * 0.24 } else { 1.0 };
                let base_r = (recipe.growth.trunk_radius * (1.0 - t * 0.56) * root_swell * (1.0 + (-t * 10.0).exp() * 0.18) * tip_taper).max(0.004);
                pts.push(p);
                rads.push(base_r);
            }
            add_tube(wood, &pts, &rads, base_col * 0.72, base_col * 1.08, 18, 0, true);
            // Flared grounded basal rhizome collar embedding bamboo culm cleanly into soil
            let rp0 = p0 - Vec3::Y * 0.025;
            let rp1 = p0 + Vec3::Y * 0.11;
            add_tube(wood, &[rp0, rp1], &[rads[0] * 1.34, rads[0] * 0.99], Vec3::new(0.18, 0.16, 0.08), base_col * 0.76, 18, 0, false);

            // Crisp double-ridge bamboo nodes + thin tightly hugging tapered papery sheaths (ZERO overlapping collar clipping!)
            for s in 1..(segs - 1) {
                let p = pts[s];
                let nr = rads[s] * 1.13;
                let np0 = p - Vec3::Y * 0.020;
                let np1 = p - Vec3::Y * 0.006;
                let np2 = p + Vec3::Y * 0.006;
                let np3 = p + Vec3::Y * 0.020;
                add_tube(
                    wood,
                    &[np0, np1, np2, np3],
                    &[rads[s] * 0.98, nr, nr * 0.92, rads[s] * 1.05],
                    Vec3::new(0.14, 0.17, 0.06),
                    Vec3::new(0.36, 0.40, 0.22),
                    12,
                    0,
                    false,
                );
                if s <= 2 && rng.chance(0.45) {
                    let sh_h = rng.range(0.06, 0.09);
                    // Orient papery sheath strictly along actual leaning culm tangent (ZERO tan clipping patch!)
                    let tan = (pts[s + 1] - p).normalize_or(Vec3::Y);
                    let sr0 = rads[s] * 1.045;
                    let sr1 = rads[s] * 1.030;
                    let sr2 = rads[s] * 1.015;
                    add_tube(
                        wood,
                        &[p + tan * 0.022, p + tan * (0.022 + sh_h * 0.45), p + tan * (0.022 + sh_h)],
                        &[sr0, sr1, sr2],
                        Vec3::new(0.24, 0.24, 0.12),
                        Vec3::new(0.32, 0.30, 0.16),
                        12,
                        0,
                        false,
                    );
                }

                // Lush feathery lateral bamboo branchlets & broader drooping leaf sprays on upper 60%!
                if s as f32 >= segs as f32 * 0.36 {
                    let branch_cnt = if s > segs / 2 { 4 } else { 2 };
                    for bi in 0..branch_cnt {
                        let twig_az = (s + bi * 2) as f32 * 2.399 + rng.range(-0.3, 0.3);
                        let dir = Vec3::new(twig_az.cos(), rng.range(0.14, 0.44), twig_az.sin()).normalize();
                        let twig_len = rng.range(0.42, 0.82);
                        let tp = p + dir * twig_len - Vec3::Y * 0.10;
                        add_tube(wood, &[p, p.lerp(tp, 0.5), tp], &[0.006, 0.004, 0.002], base_col * 0.8, leaf_col * 0.7, 4, 0, false);
                        for li in 0..8 {
                            let u = 0.22 + 0.78 * (li as f32 / 7.0);
                            let lp = p.lerp(tp, u);
                            let laz = twig_az + (li as f32 - 3.5) * 0.40;
                            let ldir = Vec3::new(laz.cos(), rng.range(-0.20, 0.22), laz.sin()).normalize();
                            let l = rng.range(0.24, 0.38);
                            add_blade_strip(
                                fol,
                                &[lp, lp + ldir * (l * 0.55), lp + ldir * l - Vec3::Y * 0.12],
                                0.052,
                                0.011,
                                leaf_col * rng.range(0.76, 1.24),
                                1,
                            );
                        }
                    }
                }
            }
        }
        return;
    }

    // Dense golden-brown basal dried thatch collar grounding pampas / ornamental grass clump
    let thatch_cnt = if variant == "pampas" { 130 } else { 65 };
    for _ in 0..thatch_cnt {
        let az = rng.range(0.0, TAU);
        let d0 = rng.range(0.0, r * 0.56);
        let bp = Vec3::new(az.cos() * d0, -0.01, az.sin() * d0);
        let out = Vec3::new(az.cos(), 0.0, az.sin());
        let tip = bp + out * rng.range(0.12, 0.30) + Vec3::Y * rng.range(0.08, 0.28);
        add_blade_strip(fol, &[bp, tip], 0.022, 0.004, Vec3::new(0.42, 0.33, 0.16) * rng.range(0.76, 1.18), 1);
    }

    // Clump of 100% opaque 3D smooth parabolic tapered blades (fine arching meadow blades!)
    let blades = if draft { 80 } else if variant == "pampas" { 160 } else { 240 };
    for _ in 0..blades {
        let az = rng.range(0.0, TAU);
        let d0 = rng.range(0.0, r * 0.55);
        let base = Vec3::new(az.cos() * d0, 0.0, az.sin() * d0);
        let out_a = az + rng.range(-0.42, 0.42);
        let rad = Vec3::new(out_a.cos(), 0.0, out_a.sin());
        let bh = h * rng.range(0.52, 1.12);
        let arch = rng.range(0.32, 0.90) * r;
        let droop_end = rng.range(0.54, 0.90);
        let segs = if draft { 5 } else { 10 };
        let mut pts = Vec::with_capacity(segs);
        for si in 0..segs {
            let t = si as f32 / (segs - 1) as f32;
            let reach = arch * t.powf(0.92);
            let y_up = bh * ((t * PI * 0.62).sin() * (1.0 - (1.0 - droop_end) * t * t)).max(0.0);
            pts.push(base + rad * reach + Vec3::Y * y_up);
        }
        let (bw, tip_w) = if variant == "pampas" { (0.024, 0.005) } else { (0.013, 0.002) };
        let tint = leaf_col * rng.range(0.74, 1.24);
        add_blade_strip(fol, &pts, bw, tip_w, tint, 1);
    }

    // Lush silky arching warm-cream Pampas panicle plumes (soft curved fronds, zero stiff chevron herringbone!)
    if variant == "pampas" {
        for pi in 0..7 {
            let az = pi as f32 * (TAU / 7.0) + rng.range(-0.2, 0.2);
            let rad = Vec3::new(az.cos(), 0.0, az.sin());
            let sh = h * rng.range(1.06, 1.38);
            let segs = 10usize;
            let mut sp = Vec::with_capacity(segs);
            let mut sr = Vec::with_capacity(segs);
            for si in 0..segs {
                let t = si as f32 / (segs - 1) as f32;
                sp.push(rad * (0.04 + 0.30 * t * t) + Vec3::Y * (-0.015 * (1.0 - t) + sh * (t * 0.98 - 0.06 * t * t * t)));
                sr.push(0.011 * (1.0 - t * 0.72));
            }
            add_tube(wood, &sp, &sr, bark * 0.72, bark * 1.15, 6, 0, false);
            let p_base = sp[segs / 2];
            let p_tip = sp[segs - 1];
            let stem_dir = (p_tip - p_base).normalize_or(Vec3::Y);
            let ivory_plume = Vec3::new(0.86, 0.80, 0.68);
            // Finer, softer, gracefully arching cream-ivory silk panicle filaments (zero stiff bottlebrush!)
            for fi in 0..320 {
                let u = fi as f32 / 319.0;
                let a = fi as f32 * 2.399 + rng.range(-0.28, 0.28);
                let env = ((u * PI).sin().powf(0.56) * (1.0 - u * 0.28)).max(0.08);
                let plume_r = env * 0.255 * rng.range(0.72, 1.28);
                let center = p_base.lerp(p_tip, u);
                let radial_d = Vec3::new(a.cos(), 0.0, a.sin());
                let out = (radial_d * 0.90 + stem_dir * 0.42 + Vec3::Y * rng.range(-0.04, 0.24)).normalize();
                let mid = center + out * (plume_r * 0.54) + Vec3::Y * (0.018 * env);
                let tip = center + out * plume_r - Vec3::Y * (0.088 * env + 0.042 * (1.0 - u));
                let col = ivory_plume * rng.range(0.86, 1.08);
                add_blade_strip(acc, &[center, mid, tip], 0.0062 * env.max(0.30), 0.0008, col, 2);
            }
        }
    }
}

// ============================================================================
// 6. Herbaceous, Wildflowers & Crops (Sunflower Vogel disc, Lavender, Wheat)
// ============================================================================
#[allow(clippy::too_many_arguments)]
fn build_herbaceous(
    recipe: &SpeciesRecipe,
    variant: &str,
    age: f32,
    bark: Vec3,
    leaf_col: Vec3,
    acc_col: Vec3,
    rng: &mut LineageRng,
    draft: bool,
    wood: &mut MeshData,
    fol: &mut MeshData,
    acc: &mut MeshData,
) {
    let h = recipe.growth.height * (0.65 + 0.35 * age);
    match variant {
        "sunflower" => {
            for si in 0..3 {
                let off = if si == 0 { Vec3::ZERO } else { Vec3::new(if si == 1 { -0.34 } else { 0.34 }, 0.0, rng.signed() * 0.24) };
                let sh = h * if si == 0 { 1.0 } else { rng.range(0.72, 0.90) };
                let lean_x = if si == 1 { -0.14 } else if si == 2 { 0.15 } else { 0.04 };
                let lean_z = if si == 1 { 0.09 } else if si == 2 { -0.07 } else { 0.02 };
                let pts = vec![
                    off - Vec3::Y * 0.02,
                    off + Vec3::new(lean_x * 0.45, sh * 0.46, lean_z * 0.45 - 0.02),
                    off + Vec3::new(lean_x * 0.90, sh * 0.90, lean_z * 0.90 - 0.05),
                    off + Vec3::new(lean_x, sh, lean_z + 0.02),
                ];
                add_tube(fol, &pts, &[0.030, 0.024, 0.019, 0.014], leaf_col * 0.58, leaf_col * 0.80, 10, 1, true);

                // Broad heart-shaped leaves strictly below t=0.56 (ZERO leaf-through-flower clipping!)
                for li in 0..6 {
                    let t = 0.14 + 0.42 * (li as f32 / 5.0);
                    let (p, _) = sample_pts(&pts, t);
                    let az = li as f32 * 2.399 + rng.range(-0.2, 0.2);
                    let rad = Vec3::new(az.cos(), 0.0, az.sin());
                    let pet_tip = p + rad * 0.09 + Vec3::Y * 0.04;
                    add_tube(fol, &[p, pet_tip], &[0.008, 0.005], leaf_col * 0.62, leaf_col * 0.78, 5, 1, false);
                    let mut lf = build_opaque_leaf(LeafShape::BirchSerrate, 0.36, 0.30, 0.18, 0.18, leaf_col * rng.range(0.60, 0.92), false);
                    let lrot = Quat::from_rotation_y(rad.x.atan2(rad.z)) * Quat::from_rotation_x(0.38);
                    let blade_base = pet_tip - (lrot * Vec3::Z) * (0.36 * 0.28);
                    transform_mesh(&mut lf, Mat4::from_rotation_translation(lrot, blade_base));
                    fol.append(&lf);
                }

                // Flower head: varied yaw/pitch per stem + green calyx cup + flat-domed dark disc + 200 Vogel seed florets!
                let head = *pts.last().unwrap() + Vec3::new(0.0, 0.0, 0.06);
                let pitch_var = if si == 0 { -0.14 } else if si == 1 { -0.06 } else { -0.18 };
                let yaw_var = if si == 0 { 0.28 } else if si == 1 { -0.22 } else { 0.46 };
                let face = Quat::from_rotation_y(yaw_var) * Quat::from_rotation_x(pitch_var);
                let h_xform = Mat4::from_rotation_translation(face, head);
                let calyx_p = h_xform.transform_point3(Vec3::new(0.0, 0.0, -0.075));
                add_uv_sphere(fol, calyx_p, 0.082, leaf_col * 0.54, 7, 10, 1);
                let disc_r = 0.128f32;
                let disc_verts = acc.positions.len() as u32;
                let d_rings = 18usize;
                acc.positions.push(h_xform.transform_point3(Vec3::new(0.0, 0.0, 0.022)));
                acc.normals.push(face * Vec3::Z);
                acc.uvs.push(Vec2::new(0.5, 0.5));
                acc.colors.push(Vec3::new(0.06, 0.032, 0.01));
                acc.wind_weights.push(0.1);
                acc.mat_ids.push(2);
                for k in 0..=d_rings {
                    let a = k as f32 / d_rings as f32 * TAU;
                    acc.positions.push(h_xform.transform_point3(Vec3::new(a.cos() * disc_r, a.sin() * disc_r, 0.005)));
                    acc.normals.push((face * Vec3::new(a.cos() * 0.3, a.sin() * 0.3, 0.95)).normalize());
                    acc.uvs.push(Vec2::new(a.cos() * 0.5 + 0.5, a.sin() * 0.5 + 0.5));
                    acc.colors.push(Vec3::new(0.10, 0.055, 0.015));
                    acc.wind_weights.push(0.1);
                    acc.mat_ids.push(2);
                }
                for k in 0..d_rings as u32 {
                    acc.indices.extend_from_slice(&[disc_verts, disc_verts + 1 + k, disc_verts + 2 + k]);
                }
                let florets = if draft { 80 } else { 260 };
                for fi in 0..florets {
                    let u = (fi as f32 + 0.5) / florets as f32;
                    let fr = u.sqrt() * disc_r * 0.98;
                    let fa = fi as f32 * 2.399_963_2;
                    let fz = 0.028 * (1.0 - u * 0.78);
                    let fp = h_xform.transform_point3(Vec3::new(fa.cos() * fr, fa.sin() * fr, fz));
                    // Tight protruding dark-brown -> golden pollen tubular disc florets!
                    let fcol = Vec3::new(0.035, 0.018, 0.006).lerp(Vec3::new(0.52, 0.30, 0.025), u.powf(1.25));
                    add_blade_strip(acc, &[fp - face * (Vec3::Z * 0.004), fp + face * (Vec3::Z * 0.016)], 0.009, 0.005, fcol, 2);
                }
                // Continuous ring of 24 overlapping pointed green phyllary/calyx bracts strictly BEHIND disc & petals!
                for bi in 0..24 {
                    let ba = bi as f32 * (TAU / 24.0);
                    // Seat shorter calyx bracts well INSIDE receptacle rim so zero dark spikes peek between petals!
                    let mut bract = build_opaque_leaf(
                        LeafShape::WillowLanceolate,
                        0.068,
                        0.038,
                        0.08,
                        0.12,
                        leaf_col * if bi % 2 == 0 { 0.56 } else { 0.68 },
                        true,
                    );
                    let local = Mat4::from_rotation_z(ba)
                        * Mat4::from_rotation_x(-PI * 0.5)
                        * Mat4::from_translation(Vec3::new(0.0, 0.068, disc_r * 0.56))
                        * Mat4::from_rotation_x(-0.28);
                    transform_mesh(&mut bract, h_xform * local);
                    fol.append(&bract);
                }
                let petal_gold = Vec3::new(1.0, 0.78, 0.06);
                let petal_amber = Vec3::new(0.88, 0.44, 0.03);
                for ring in 0..2 {
                    let petals = 18usize;
                    let phase = ring as f32 * (TAU / (petals as f32 * 2.0));
                    for pi in 0..petals {
                        let a = pi as f32 * (TAU / petals as f32) + phase;
                        let mut pet = build_opaque_leaf(
                            LeafShape::RhododendronOblong,
                            0.245 * rng.range(0.94, 1.06),
                            0.092,
                            0.18,
                            0.30,
                            petal_gold * if ring == 0 { rng.range(0.96, 1.12) } else { rng.range(0.86, 1.00) },
                            true,
                        );
                        // Rich curved reflexed ray petal with center rib & warm golden-orange base-to-canary gradient!
                        for vi in 0..pet.positions.len() {
                            let u = (pet.positions[vi].z / 0.245).clamp(0.0, 1.0);
                            let x_n = (pet.positions[vi].x / 0.046).abs().clamp(0.0, 1.0);
                            pet.positions[vi].y += (u * PI).sin() * 0.026 - u * u * 0.034 - x_n * 0.008;
                            let bt = (1.0 - u).powf(1.65);
                            pet.colors[vi] = pet.colors[vi].lerp(petal_amber, bt * 0.85);
                        }
                        // Place ring 1 cleanly BEHIND ring 0 (+8mm Y -> -Z_face) to avoid shadow slits!
                        let local = Mat4::from_rotation_z(a)
                            * Mat4::from_rotation_x(-PI * 0.5)
                            * Mat4::from_translation(Vec3::new(0.0, 0.008 * (ring as f32), disc_r * 0.74))
                            * Mat4::from_rotation_x(if ring == 0 { 0.03 } else { -0.02 });
                        transform_mesh(&mut pet, h_xform * local);
                        let face_n = face * Vec3::Z;
                        for n in &mut pet.normals {
                            *n = (*n * 0.35 + face_n * 0.65).normalize_or(face_n);
                        }
                        acc.append(&pet);
                    }
                }
            }
        }
        "lavender" => {
            let stalks = if draft { 24 } else { 42 };
            for si in 0..stalks {
                let az = si as f32 * 2.399 + rng.range(-0.2, 0.2);
                let rad = Vec3::new(az.cos(), 0.0, az.sin());
                let d0 = rng.range(0.0, 0.16);
                let sh = h * rng.range(0.75, 1.12);
                let splay = rng.range(0.18, 0.48);
                let pts = vec![rad * d0, rad * (d0 + splay * 0.22) + Vec3::Y * (sh * 0.55), rad * (d0 + splay * 0.35) + Vec3::Y * sh];
                add_tube(fol, &pts, &[0.006, 0.004, 0.003], leaf_col * 0.7, leaf_col, 4, 1, false);
                // Dense narrow silvery base leaves
                for _ in 0..3 {
                    let lp = rad * d0 + Vec3::Y * rng.range(0.04, 0.20);
                    add_blade_strip(fol, &[lp, lp + rad * 0.08 + Vec3::Y * 0.08, lp + rad * 0.16 + Vec3::Y * 0.05], 0.015, 0.004, leaf_col * rng.range(0.85, 1.15), 1);
                }
                // Matte multi-lobed tubular bilabiate micro-floret clusters (kills glossy bubble-gum spheres!)
                let sp0 = pts[1].lerp(pts[2], 0.22);
                let sp1 = pts[2];
                for wi in 0..10 {
                    let u = wi as f32 / 9.0;
                    let c = sp0.lerp(sp1, u);
                    let f_sc = 1.0 - u * 0.30;
                    let cal_col = leaf_col.lerp(Vec3::new(0.24, 0.22, 0.28), 0.55);
                    let indigo = Vec3::new(0.24, 0.14, 0.48);
                    let violet = Vec3::new(0.38, 0.22, 0.64);
                    let grad_col = indigo.lerp(violet, u * 0.72 + (si % 3) as f32 * 0.10);
                    for fl in 0..4 {
                        let fa = fl as f32 * (TAU / 4.0) + wi as f32 * 0.78;
                        let rad_v = Vec3::new(fa.cos(), 0.0, fa.sin());
                        let f_dir = (rad_v * 0.78 + Vec3::Y * 0.62).normalize();
                        let b0 = c + rad_v * (0.004 * f_sc);
                        let b1 = b0 + f_dir * (0.012 * f_sc);
                        let b2 = b1 + f_dir * (0.011 * f_sc);
                        // Tubular calyx + corolla tube
                        add_tube(acc, &[b0, b1, b2], &[0.0028 * f_sc, 0.0042 * f_sc, 0.0026 * f_sc], cal_col, grad_col * rng.range(0.84, 1.14), 5, 2, true);
                        // Two matte bilabiate petals opening from tube tip
                        let side_v = Vec3::new(-rad_v.z, 0.0, rad_v.x);
                        add_blade_strip(acc, &[b1, b2 + Vec3::Y * (0.006 * f_sc)], 0.0062 * f_sc, 0.0024 * f_sc, grad_col * rng.range(0.92, 1.16), 2);
                        add_blade_strip(acc, &[b1, b2 + side_v * (0.005 * f_sc) - Vec3::Y * (0.003 * f_sc)], 0.0048 * f_sc, 0.0018 * f_sc, grad_col * rng.range(0.82, 1.06), 2);
                    }
                }
            }
        }
        _ => {
            // Basal dry straw thatch collar grounding wheat clump
            for _ in 0..24 {
                let az = rng.range(0.0, TAU);
                let bp = Vec3::new(az.cos() * rng.range(0.02, 0.16), -0.01, az.sin() * rng.range(0.02, 0.16));
                let tp = bp + Vec3::new(az.cos() * 0.12, rng.range(0.05, 0.14), az.sin() * 0.12);
                add_blade_strip(fol, &[bp, tp], 0.012, 0.003, Vec3::new(0.42, 0.34, 0.16) * rng.range(0.8, 1.15), 1);
            }
            // Golden Wheat Clump with overlapping distichous oval spikelet hulls & curved fine awns!
            let culms = if draft { 22 } else { 40 };
            for ci in 0..culms {
                let az = ci as f32 * 2.399 + rng.range(-0.2, 0.2);
                let rad = Vec3::new(az.cos(), 0.0, az.sin());
                let side = Vec3::new(-rad.z, 0.0, rad.x);
                let d0 = rng.range(0.02, 0.16);
                let sh = h * rng.range(0.82, 1.10);
                let arch = rng.range(0.14, 0.36);
                let pts = vec![
                    rad * d0,
                    rad * (d0 + arch * 0.25) + Vec3::Y * (sh * 0.48),
                    rad * (d0 + arch * 0.62) + Vec3::Y * (sh * 0.76),
                    rad * (d0 + arch * 1.12) + Vec3::Y * (sh * 0.99),
                ];
                add_tube(wood, &pts, &[0.0065, 0.0052, 0.0042, 0.0030], bark * 0.85, acc_col, 4, 0, false);
                // 2–3 smoothly arching narrow wheat flag leaves along culm (10 segments, zero mitered kinks!)
                let flag_cnt = if ci % 2 == 0 { 3 } else { 2 };
                for fli in 0..flag_cnt {
                    let ft = 0.26 + 0.22 * fli as f32;
                    let (fp, _) = sample_pts(&pts, ft);
                    let faz = az + fli as f32 * 2.1 + rng.range(-0.3, 0.3);
                    let frad = Vec3::new(faz.cos(), 0.0, faz.sin());
                    let flen = sh * rng.range(0.24, 0.36);
                    let fpts: Vec<Vec3> = (0..10)
                        .map(|k| {
                            let u = k as f32 / 9.0;
                            fp + frad * (flen * u) + Vec3::Y * (flen * (0.58 * u - 0.56 * u * u))
                        })
                        .collect();
                    add_blade_strip(fol, &fpts, 0.012, 0.004, leaf_col * rng.range(0.84, 1.14), 1);
                }
                // Plump overlapping 3D ovoid wheat grain spikelet kernels + bearded awns
                for gi in 0..11 {
                    let u = gi as f32 / 10.0;
                    let c = pts[2].lerp(pts[3], u);
                    let env = (u * PI).sin().powf(0.45).max(0.50);
                    for sgn in [-1.0f32, 1.0f32] {
                        let out_d = (side * sgn * 0.42 + Vec3::Y * 0.88 + rad * 0.20).normalize();
                        let kc = c + out_d * (0.014 * env) + side * (sgn * 0.005);
                        let mut kernel = MeshData::default();
                        add_uv_sphere(&mut kernel, Vec3::ZERO, 0.010 * env, acc_col * rng.range(0.84, 1.14), 4, 5, 2);
                        let kq = Quat::from_rotation_arc(Vec3::Y, out_d);
                        transform_mesh(&mut kernel, Mat4::from_scale_rotation_translation(Vec3::new(0.85, 1.75, 0.72), kq, kc));
                        acc.append(&kernel);
                        let ktip = kc + out_d * (0.018 * env);
                        let awn_mid = ktip + Vec3::Y * 0.048 + rad * 0.016 + side * (sgn * 0.007);
                        let awn_tip = awn_mid + Vec3::Y * 0.044 + rad * 0.030 + side * (sgn * 0.012);
                        add_blade_strip(acc, &[ktip, awn_mid, awn_tip], 0.0020, 0.001, acc_col * 1.16, 2);
                    }
                }
            }
        }
    }
}

// ============================================================================
// 7. Succulents & Cacti (Vogel golden-angle fleshy rosettes & fluted Saguaro!)
// ============================================================================
#[allow(clippy::too_many_arguments)]
fn build_succulent(
    recipe: &SpeciesRecipe,
    variant: &str,
    age: f32,
    _bark: Vec3,
    leaf_col: Vec3,
    acc_col: Vec3,
    rng: &mut LineageRng,
    draft: bool,
    wood: &mut MeshData,
    fol: &mut MeshData,
    _acc: &mut MeshData,
) {
    if variant == "saguaro" {
        let h = recipe.growth.height * (0.55 + 0.45 * age);
        let r = recipe.growth.trunk_radius;
        // Smooth feathered basal corking collar tapering cleanly into green ribs (zero sawtooth boundary!)
        let cork_h = (h * 0.18).max(0.58);
        {
            let c_rings = 14usize;
            let c_slices = 48usize;
            let cb = wood.positions.len() as u32;
            let bark_dark = Vec3::new(0.16, 0.11, 0.07);
            let bark_crust = Vec3::new(0.36, 0.29, 0.20);
            for ri in 0..=c_rings {
                let v = ri as f32 / c_rings as f32;
                let y = -0.06 + v * (cork_h + 0.06);
                let top_fade = ((v - 0.58) / 0.42).clamp(0.0, 1.0);
                let top_smooth = top_fade * top_fade * (3.0 - 2.0 * top_fade);
                let taper = 1.0 - top_smooth * 0.16;
                for si in 0..=c_slices {
                    let u = si as f32 / c_slices as f32;
                    let a = u * TAU;
                    let rib = (a * 16.0).cos() * 0.055;
                    let crack_n = ((a * 9.0 + v * 4.5).sin() * (a * 19.0 - v * 9.0).cos()).abs();
                    let crust_amp = (1.0 - top_smooth) * crack_n * 0.044;
                    let crust_r = r * (1.06 + (1.0 - v) * 0.10 + rib + crust_amp) * taper;
                    let cork_col = bark_dark.lerp(bark_crust, crack_n.powf(0.65) * 0.85 + 0.12 * (1.0 - v));
                    let col = cork_col.lerp(leaf_col * 0.88, top_smooth * 0.92);
                    wood.positions.push(Vec3::new(a.cos() * crust_r, y, a.sin() * crust_r));
                    wood.normals.push(Vec3::new(a.cos(), 0.08 * (1.0 - v), a.sin()).normalize());
                    wood.uvs.push(Vec2::new(u * 2.0, v * 1.4));
                    wood.colors.push(col);
                    wood.wind_weights.push(0.0);
                    wood.mat_ids.push(0);
                }
            }
            let c_str = c_slices + 1;
            for ri in 0..c_rings {
                for si in 0..c_slices {
                    let a = cb + (ri * c_str + si) as u32;
                    let b = a + 1;
                    let c = a + c_str as u32;
                    let d = c + 1;
                    wood.indices.extend_from_slice(&[a, b, d, a, d, c]);
                }
            }
        }
        add_ribbed_cactus(fol, Vec3::ZERO, Vec3::Y, h, r, 16, leaf_col, acc_col, draft);
        // 3 iconic curved upward arms with flared bark collars, constricted neck creases & rounded domes!
        let arm_specs: [(f32, f32, f32); 3] = [(0.38, 0.4, 0.46), (0.50, 2.5, 0.36), (0.44, 4.3, 0.28)];
        for (hf, az, af) in arm_specs {
            let rad = Vec3::new(az.cos(), 0.0, az.sin());
            let base = Vec3::new(0.0, h * hf, 0.0) + rad * (r * 0.48);
            let collar_p = Vec3::new(0.0, h * hf, 0.0) + rad * (r * 0.88);
            add_ribbed_tube(
                wood,
                &[base, collar_p, collar_p + rad * (r * 0.22)],
                &[r * 0.72, r * 0.56, r * 0.48],
                12,
                Vec3::new(0.30, 0.24, 0.17),
                Vec3::new(0.36, 0.30, 0.22),
            );
            // Grounded fibrous base collar (zero smooth rubber gap into soil) + smoother beveled elbow joins
            let elbow = base + rad * (r * 2.65) + Vec3::Y * (r * 0.62);
            let tip = elbow + Vec3::Y * (h * af);
            let mut pts = Vec::new();
            let mut rads = Vec::new();
            // Body curve (16 segments) + smooth 6-ring hemispherical dome tip!
            for s in 0..16 {
                let t = (s as f32 / 15.0) * 0.92;
                let p = (1.0 - t).powi(2) * base + 2.0 * (1.0 - t) * t * elbow + t * t * tip;
                let crease = if t < 0.08 {
                    0.66 + 0.14 * (t / 0.08)
                } else if t < 0.24 {
                    0.80 + 0.20 * ((t - 0.08) / 0.16)
                } else {
                    1.0
                };
                pts.push(p);
                rads.push(r * 0.62 * crease);
            }
            let d_base = *pts.last().unwrap();
            let d_r = *rads.last().unwrap();
            let d_tan = (d_base - pts[pts.len() - 2]).normalize_or(Vec3::Y);
            for k in 1..=6 {
                let phi = (k as f32 / 6.0) * (PI * 0.48);
                pts.push(d_base + d_tan * (d_r * phi.sin()));
                rads.push((d_r * phi.cos()).max(0.015));
            }
            add_ribbed_tube(fol, &pts, &rads, 14, leaf_col * 0.94, acc_col);
        }
        return;
    }

    // Vogel Golden-Angle Rosette (`echeveria` or `agave`)
    let is_agave = variant == "agave";
    let count = if is_agave { 36 } else { 52 };
    let golden = 2.399_963_2_f32;
    let scale = recipe.growth.crown_radius * (0.65 + 0.35 * age);

    for i in 0..count {
        let u = (i as f32 + 0.5) / count as f32; // 0 = tight inner bud, 1 = broad outer rosette
        let az = i as f32 * golden;
        let tilt = 0.22 + u * if is_agave { 1.05 } else { 1.28 };
        let llen = scale * (0.35 + 0.65 * u.powf(0.75));
        let lwid = if is_agave { llen * 0.22 } else { llen * 0.44 };
        let thick = if is_agave { 0.045 * scale } else { 0.14 * scale };
        let base_r = u.sqrt() * scale * if is_agave { 0.12 } else { 0.145 };
        let rot = Quat::from_rotation_y(az) * Quat::from_rotation_x(-PI * 0.5 + tilt);
        let pos = Vec3::new(
            az.cos() * base_r,
            (1.0 - u) * scale * if is_agave { 0.24 } else { 0.13 } + if !is_agave && u > 0.75 { 0.01 } else { 0.0 },
            az.sin() * base_r,
        );
        let rich_tint = if is_agave {
            leaf_col * rng.range(0.88, 1.12)
        } else {
            // Glaucous dusty blue-green interior -> rose-blushed outer tips (zero blown-out white!)
            Vec3::new(0.16, 0.34, 0.30)
                .lerp(Vec3::new(0.56, 0.24, 0.34), u.powf(1.4) * 0.52)
                * (0.68 + 0.36 * u)
                * rng.range(0.90, 1.10)
        };
        let mut lf = build_fleshy_leaf(llen, lwid, thick, rich_tint, is_agave);
        transform_mesh(&mut lf, Mat4::from_rotation_translation(rot, pos));
        fol.append(&lf);
        if is_agave {
            // Tangential dark terminal spine aligned cleanly along the leaf tip keel (no crooked sideways bend!)
            let tip_pos = pos + rot * Vec3::new(0.0, 0.0, llen * 0.96);
            let spine_mid = pos + rot * Vec3::new(0.0, 0.001 * scale, llen + 0.034 * scale);
            let spine_tip = pos + rot * Vec3::new(0.0, 0.003 * scale, llen + 0.068 * scale);
            add_tube(wood, &[tip_pos, spine_mid, spine_tip], &[0.006 * scale, 0.0028 * scale, 0.0008 * scale], Vec3::new(0.18, 0.11, 0.06), Vec3::new(0.08, 0.04, 0.02), 5, 0, true);
            for ti in 1..=5 {
                let ut = ti as f32 / 6.0;
                let env_w = (1.0 - ut.powf(1.25)).max(0.03) * lwid * 0.48;
                let cup = (ut * PI).sin() * llen * 0.08;
                for sgn in [-1.0f32, 1.0f32] {
                    let tb = pos + rot * Vec3::new(sgn * env_w, cup, ut * llen);
                    let tt = pos + rot * Vec3::new(sgn * (env_w + 0.014 * scale), cup + 0.006 * scale, ut * llen + 0.010 * scale);
                    add_tube(wood, &[tb, tt], &[0.0038 * scale, 0.0008 * scale], Vec3::new(0.20, 0.12, 0.07), Vec3::new(0.10, 0.06, 0.03), 3, 0, true);
                }
            }
        }
    }
}

// ============================================================================
// 8. Fungi, Moss & Epiphytes (3D radial gill fins, spotted caps, velvety moss)
// ============================================================================
#[allow(clippy::too_many_arguments)]
fn build_fungi(
    recipe: &SpeciesRecipe,
    variant: &str,
    age: f32,
    bark: Vec3,
    leaf_col: Vec3,
    acc_col: Vec3,
    rng: &mut LineageRng,
    _draft: bool,
    _wood: &mut MeshData,
    fol: &mut MeshData,
    acc: &mut MeshData,
) {
    let h = recipe.growth.height * (0.65 + 0.35 * age);
    if variant == "moss" {
        // Low organically 4-lobed velvety moss pillow mound (H ~ 0.09m, carpeted down to y=0.002!)
        let r = recipe.growth.crown_radius;
        let mound_h = (h * 0.55).clamp(0.065, 0.105);
        let mound_y = |t: f32| -> f32 {
            let rim = ((t - 0.74).max(0.0) / 0.26).powi(2) * 0.072;
            mound_h * (1.0 - t * t).max(0.0).powf(1.22) - t.powi(3) * 0.024 - rim
        };
        let stacks = 12usize;
        let slices = 48usize;
        // Put velvety moss mound on `acc` (mat_id=2, untextured vertex-colored organic shading — ZERO bark streaks!)
        let base_v = acc.positions.len() as u32;
        for st in 0..=stacks {
            let t = st as f32 / stacks as f32;
            let rad_r = r * 0.85 * t;
            // Tuck outer rim firmly below ground plane so ZERO jagged carpet edges hover!
            let y = mound_y(t);
            for sl in 0..=slices {
                let a = sl as f32 / slices as f32 * TAU;
                let lobe = 1.0 + (a * 4.0).sin() * 0.14 * t + (a * 7.0 + 0.8).cos() * 0.06 * t;
                let x = a.cos() * rad_r * lobe;
                let z = a.sin() * rad_r * lobe;
                let n = Vec3::new(a.cos() * t * 0.45, (1.0 - t * 0.35).max(0.45), a.sin() * t * 0.45).normalize();
                let mottle = 1.0 + (x * 11.0 + z * 7.0).sin() * 0.12 + (x * 19.0 - z * 13.0).cos() * 0.08;
                // Darken outer contact rim directly on the 4-lobed mound itself (NO circular hula-hoop tube!)
                let rim_dark = ((t - 0.76) / 0.24).clamp(0.0, 1.0);
                let m_col = (bark * 0.45).lerp(leaf_col * 0.56, 1.0 - t * 0.28) * mottle;
                let m_col = m_col.lerp(Vec3::new(0.09, 0.065, 0.038), rim_dark * rim_dark * 0.85);
                acc.positions.push(Vec3::new(x, y, z));
                acc.normals.push(n);
                acc.uvs.push(Vec2::new(x * 2.2 + 0.5, z * 2.2 + 0.5));
                acc.colors.push(m_col);
                acc.wind_weights.push(0.0);
                acc.mat_ids.push(2);
            }
        }
        let str_m = slices + 1;
        for st in 0..stacks {
            for sl in 0..slices {
                let a = base_v + (st * str_m + sl) as u32;
                let b = a + 1;
                let c = a + str_m as u32;
                let d = c + 1;
                acc.indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
        // Velvety moss cushion tufts covering visible mound edge-to-edge (zero floating apron outside rim!)
        let tuft_n = 6800usize;
        for ti in 0..tuft_n {
            let az = ti as f32 * 2.399_963 + rng.range(-0.18, 0.18);
            let u_r = (ti as f32 + 0.5) / tuft_n as f32;
            let rr_n = (u_r.powf(0.46) * 0.85).min(0.85);
            let y = mound_y(rr_n);
            if y < 0.001 { continue; }
            let is_rim = rr_n > 0.72;
            let rim_t = ((rr_n - 0.72) / 0.13).clamp(0.0, 1.0);
            let lobe = 1.0 + (az * 4.0).sin() * 0.14 * rr_n + (az * 7.0 + 0.8).cos() * 0.06 * rr_n;
            let rr = rr_n * r * 0.84 * lobe;
            let x = az.cos() * rr;
            let z = az.sin() * rr;
            let base = Vec3::new(x, y, z);
            let up = Vec3::new(x * 0.35, 1.0, z * 0.35).normalize_or(Vec3::Y);
            let inward = Vec3::new(-az.cos(), 0.0, -az.sin());
            let rand_az = rng.range(0.0, TAU);
            let tilt = rng.range(0.18, 0.52);
            let d_raw = up + Vec3::new(rand_az.cos() * tilt, 0.0, rand_az.sin() * tilt);
            let d = if is_rim {
                (d_raw * (1.0 - rim_t * 0.65) + inward * (rim_t * 0.85)).normalize()
            } else {
                d_raw.normalize()
            };
            let curl_az = rand_az + rng.range(-1.0, 1.0);
            let d2 = (d + Vec3::new(curl_az.cos() * 0.30, -0.10, curl_az.sin() * 0.30)).normalize();
            let tuft_h = if is_rim {
                (0.004 + (1.0 - rim_t) * 0.007).max(0.003)
            } else {
                rng.range(0.009, 0.017) * (1.0 - rr_n * 0.18).max(0.55)
            };
            let mottle = (az * 3.0 + rr_n * 8.0).sin() * 0.18 + (az * 7.0 - rr_n * 5.0).cos() * 0.12;
            let col = Vec3::new(0.035, 0.072, 0.014).lerp(leaf_col * (rng.range(0.58, 1.28) + mottle), (1.0 - rr_n * 0.22).clamp(0.36, 1.0));
            add_blade_strip(fol, &[base, base + d * (tuft_h * 0.55), base + d * (tuft_h * 0.55) + d2 * (tuft_h * 0.50)], 0.0044, 0.0014, col, 1);
            if ti % 2 == 0 {
                let c_az = rand_az + 1.57 + rng.range(-0.4, 0.4);
                let cd = (up + Vec3::new(c_az.cos() * tilt * 0.80, 0.0, c_az.sin() * tilt * 0.80)).normalize();
                add_blade_strip(fol, &[base, base + cd * (tuft_h * 0.85)], 0.0038, 0.0012, col * rng.range(0.80, 1.15), 1);
            }
            if ti % 260 == 0 && rr_n < 0.64 {
                // Smooth gentle upright arch (eliminates kinked wire loops!)
                let s_off = Vec3::new(rng.signed() * 0.016, rng.range(0.048, 0.072), rng.signed() * 0.016);
                let s_mid = base + Vec3::new(s_off.x * 0.4, s_off.y * 0.62, s_off.z * 0.4);
                let s_tip = base + s_off;
                let s_nod = s_tip + Vec3::new(s_off.x * 0.25, -0.006, s_off.z * 0.25);
                add_tube(acc, &[base, s_mid, s_tip, s_nod], &[0.0014, 0.0011, 0.0009, 0.0007], Vec3::new(0.24, 0.16, 0.06), Vec3::new(0.36, 0.25, 0.09), 4, 2, false);
                add_uv_sphere(acc, s_nod, 0.0038, Vec3::new(0.42, 0.28, 0.09), 4, 6, 2);
            }
        }
        return;
    }

    let is_chanterelle = variant == "chanterelle";
    let count = if is_chanterelle { 7 } else { 5 };
    let mut placed_caps: Vec<(Vec3, f32)> = Vec::new();
    for mi in 0..count {
        let mh = h * if mi == 0 {
            1.02
        } else if is_chanterelle {
            rng.range(0.52, 0.90)
        } else {
            rng.range(0.62, 0.96)
        };
        let cap_r = mh * if is_chanterelle { rng.range(0.38, 0.48) } else { 0.46 };
        let off = if mi == 0 {
            Vec3::ZERO
        } else if is_chanterelle {
            // Leaning fused pairs/triads clustered naturally around earthy humus contact base!
            let pair_idx = (mi - 1) / 2;
            let side_s = if mi % 2 == 0 { 1.0 } else { -1.0 };
            let a = pair_idx as f32 * 2.094 + side_s * 0.42;
            let d = rng.range(0.06, 0.14) + pair_idx as f32 * 0.04;
            Vec3::new(a.cos() * d, 0.0, a.sin() * d)
        } else {
            let mut best = Vec3::new(0.26, 0.0, 0.0);
            for attempt in 0..32 {
                let a = mi as f32 * 2.399 + attempt as f32 * 0.37;
                let d = rng.range(0.13, 0.30) + (attempt as f32 * 0.007);
                let cand = Vec3::new(a.cos() * d, 0.0, a.sin() * d);
                if placed_caps.iter().all(|&(pc, pr)| {
                    (cand - pc).length() >= (pr + cap_r) * 1.06 + 0.018
                }) {
                    best = cand;
                    break;
                }
                best = cand * 1.38;
            }
            best
        };
        placed_caps.push((off, cap_r));
        // Smooth 9-segment gently curved mushroom stipe embedded -0.012m into soil (zero floating stems!)
        let lean_x = rng.signed() * 0.022;
        let lean_z = rng.signed() * 0.022;
        let pts: Vec<Vec3> = (0..9)
            .map(|s| {
                let u = s as f32 / 8.0;
                off + Vec3::new(
                    lean_x * (u * PI).sin(),
                    -0.012 * (1.0 - u) + u * mh * 0.96,
                    lean_z * (u * PI).sin() + lean_z * 0.35 * u,
                )
            })
            .collect();
        let stipe_col = if is_chanterelle { acc_col * 0.86 } else { Vec3::new(0.74, 0.69, 0.58) };
        let stipe_rads: Vec<f32> = (0..9)
            .map(|s| {
                let u = s as f32 / 8.0;
                let bulb = if !is_chanterelle && u < 0.28 {
                    (1.0 - u / 0.28).powi(2) * 0.52
                } else {
                    0.0
                };
                cap_r * (0.19 - 0.02 * (u * PI).sin() + bulb * 0.24)
            })
            .collect();
        // Put mushroom stipe, skirt, gills & warts on `acc` (mat_id=2)
        // Chanterelle uses ONE continuous smooth flared solid trumpet/vase mesh (ZERO T-junction!)
        if !is_chanterelle {
            let stipe_v0 = acc.colors.len();
            add_tube(acc, &pts, &stipe_rads, stipe_col * 0.88, stipe_col * 0.96, 14, 2, true);
            // Vertical fibrous beige/cream striation breakup (eliminates smooth white clay stipe!)
            for vi in stipe_v0..acc.colors.len() {
                let p = acc.positions[vi];
                let ang = (p.z - off.z).atan2(p.x - off.x);
                let stria = (ang * 11.0 + p.y * 14.0).sin() * 0.5 + 0.5;
                let floc = ((p.y * 42.0 + ang * 3.0).sin() * 0.5 + 0.5).powf(2.0);
                let tint_m = 0.80 + 0.24 * stria - 0.10 * floc;
                acc.colors[vi] *= Vec3::new(tint_m, tint_m * 0.96, tint_m * 0.88);
            }
        }
        let top = *pts.last().unwrap();

        // Smoothly draped pleated annulus skirt + fibrous earthy basal volva (Amanita only)
        if !is_chanterelle {
            let (ring_p, _) = sample_pts(&pts, 0.58);
            let s_slices = 48usize;
            let s_stacks = 10usize;
            let sb = acc.positions.len() as u32;
            for st in 0..=s_stacks {
                let u = st as f32 / s_stacks as f32;
                let sr = cap_r * (0.17 + u.powf(0.95) * 0.085);
                let sy = mh * (0.020 - u * 0.145);
                for sl in 0..=s_slices {
                    let a = sl as f32 / s_slices as f32 * TAU;
                    // Wavy organic pleated skirt rim (zero rigid smooth paper collar!)
                    let drape = 1.0
                        + (a * 7.0 + mi as f32).sin() * 0.085 * u
                        + (a * 13.0 - 0.6).cos() * 0.042 * u;
                    let pr = sr * drape;
                    let p = ring_p + Vec3::new(a.cos() * pr, sy + (a * 7.0 + mi as f32).cos() * 0.0045 * u, a.sin() * pr);
                    acc.positions.push(p);
                    acc.normals.push(Vec3::new(a.cos() * 0.88, 0.32, a.sin() * 0.88).normalize());
                    acc.uvs.push(Vec2::new(sl as f32 / s_slices as f32, u));
                    let pleat_sh = 0.86 + 0.16 * (a * 7.0 + mi as f32).sin() * u;
                    acc.colors.push(stipe_col * (0.94 - u * 0.18) * pleat_sh);
                    acc.wind_weights.push(0.06);
                    acc.mat_ids.push(2);
                }
            }
            let st_str = s_slices + 1;
            for st in 0..s_stacks {
                for sl in 0..s_slices {
                    let a = sb + (st * st_str + sl) as u32;
                    let b = a + 1;
                    let c = a + st_str as u32;
                    let d = c + 1;
                    acc.indices.extend_from_slice(&[a, b, d, a, d, c]);
                }
            }
            // Smooth 24-sided rounded earthy volva cup seated in dark soil
            let v_pts = [
                off - Vec3::Y * 0.008,
                off + Vec3::Y * (mh * 0.038),
                off + Vec3::Y * (mh * 0.088),
                off + Vec3::Y * (mh * 0.145),
            ];
            let earthy_volva = Vec3::new(0.42, 0.36, 0.26);
            add_tube(
                acc,
                &v_pts,
                &[cap_r * 0.24, cap_r * 0.34, cap_r * 0.28, cap_r * 0.19],
                Vec3::new(0.18, 0.14, 0.09).lerp(earthy_volva, 0.45),
                stipe_col * 0.86,
                24,
                2,
                false,
            );
        }

        // Natural deep earthy crimson-vermilion Amanita OR rich mottled golden-apricot Chanterelle!
        let is_button = !is_chanterelle && mi == count - 1;
        let cap_dome_h = if is_button {
            cap_r * 0.72
        } else if !is_chanterelle && mi == 0 {
            cap_r * 0.34
        } else {
            cap_r * rng.range(0.40, 0.56)
        };
        let stacks = 14usize;
        let slices = if is_chanterelle { 96usize } else { 48usize };
        let cap_base_col = if is_chanterelle { Vec3::new(0.68, 0.28, 0.025) } else { acc_col * 0.85 };
        let cap_rim_col = if is_chanterelle { Vec3::new(0.88, 0.49, 0.06) } else { acc_col * 1.1 + Vec3::new(0.03, 0.02, 0.0) };
        if is_chanterelle {
            // Single continuous smooth solid vase/trumpet w/ warm golden-apricot base (ZERO sawtooth seam!)
            let mut ch = MeshData::default();
            let t_rings = 40usize;
            for ri in 0..=t_rings {
                let u = ri as f32 / t_rings as f32;
                let (rad_u, y_u, col_u) = if u <= 0.66 {
                    let s = u / 0.66;
                    let flare = s.powf(2.05);
                    let rr = cap_r * (0.24 + 0.76 * flare);
                    let yy = -0.018 * (1.0 - s) + mh * (0.0 + 0.96 * s);
                    let cream_base = Vec3::new(0.68, 0.44, 0.14);
                    let humus = Vec3::new(0.18, 0.10, 0.035);
                    let dirt = (1.0 - (s / 0.16).clamp(0.0, 1.0)).powf(1.8);
                    let cc = cream_base
                        .lerp(cap_rim_col, s.powf(0.80))
                        .lerp(cap_base_col, s.powf(1.6) * 0.42)
                        .lerp(humus, dirt * 0.58);
                    (rr, yy, cc)
                } else {
                    let s = (u - 0.66) / 0.34;
                    let rr = cap_r * (1.0 - s);
                    let yy = mh * (0.96 - 0.22 * (s * PI * 0.5).sin());
                    let cc = cap_rim_col.lerp(cap_base_col, 0.45 + s * 0.35);
                    (rr.max(0.002), yy, cc)
                };
                for sl in 0..=slices {
                    let a = sl as f32 / slices as f32 * TAU;
                    let wave_amt = if u <= 0.66 { (u / 0.66).powf(2.4) } else { 1.0 - (u - 0.66) / 0.34 };
                    // Deep undulating organic ruffled funnel margin + bold forked decurrent false-gill ribs!
                    let wave = 1.0
                        + ((a * 3.0 + mi as f32 * 1.7).sin() * 0.22
                            + (a * 5.0 - 0.9 + mi as f32).cos() * 0.14
                            + (a * 8.0 + 0.4).sin() * 0.06)
                            * wave_amt;
                    let g_t = ((u - 0.05) / 0.61).clamp(0.0, 1.0);
                    let gill_mask = g_t * g_t * (3.0 - 2.0 * g_t) * (1.0 - ((u - 0.66) / 0.34).clamp(0.0, 1.0));
                    let fork_t = ((u - 0.26) / 0.26).clamp(0.0, 1.0);
                    let fork_mask = fork_t * fork_t * (3.0 - 2.0 * fork_t);
                    let g_prim = (a * 17.0 + (u * 4.5 + mi as f32).sin() * 0.52).sin() * 0.5 + 0.5;
                    let g_fork = ((a * 34.0 + 0.65 - u * 1.8).sin() * 0.5 + 0.5) * fork_mask * 0.58;
                    let gill_fold = (g_prim * 0.58 + g_fork * 0.42) * 0.14 * gill_mask;
                    let rr_w = rad_u * wave * (1.0 + gill_fold);
                    let tilt_y = (a.cos() * lean_x + a.sin() * lean_z) * 0.85 * wave_amt;
                    let yy_w = y_u
                        + ((a * 3.0 + mi as f32).cos() * 0.11 + (a * 6.0 + 1.2).sin() * 0.06) * cap_r * wave_amt
                        + tilt_y;
                    let mottle = 1.0 + (a * 7.0 + u * 11.0 + mi as f32).sin() * 0.10;
                    let p = off + Vec3::new(lean_x * (u.min(0.66)) * 1.6 + a.cos() * rr_w, yy_w, lean_z * (u.min(0.66)) * 1.6 + a.sin() * rr_w);
                    ch.positions.push(p);
                    ch.normals.push(Vec3::Y);
                    ch.uvs.push(Vec2::new(sl as f32 / slices as f32, u));
                    // Darken inner funnel depression slightly (kills blown-out flat yellow cup!)
                    let cup_ao = if u > 0.66 {
                        1.0 - ((u - 0.66) / 0.34).powf(0.85) * 0.34
                    } else {
                        1.0
                    };
                    let ridge_shade = (0.82 + (gill_fold * 1.9 - gill_mask * 0.12)) * cup_ao * mottle;
                    ch.colors.push(col_u * ridge_shade);
                    ch.wind_weights.push(0.05);
                    ch.mat_ids.push(2);
                }
            }
            let stride = slices + 1;
            for ri in 0..t_rings {
                for sl in 0..slices {
                    let a = (ri * stride + sl) as u32;
                    let b = a + 1;
                    let c = a + stride as u32;
                    let d = c + 1;
                    ch.indices.extend_from_slice(&[a, b, d, a, d, c]);
                }
            }
            ch.recompute_normals();
            acc.append(&ch);
        } else {
            let base_v = acc.positions.len() as u32;
            for st in 0..=stacks {
                let t = st as f32 / stacks as f32;
                for sl in 0..=slices {
                    let a = sl as f32 / slices as f32 * TAU;
                    let wave = 1.0 + (a * 7.0 + mi as f32).sin() * 0.020 * t + (a * 16.0).sin() * 0.008 * t * t;
                    let roll = if t > 0.90 {
                        let rt = (t - 0.90) / 0.10;
                        1.0 - rt * rt * 0.035
                    } else {
                        1.0
                    };
                    let cr = cap_r * t * wave * roll;
                    let striation = if t > 0.70 {
                        (a * 48.0).sin() * cap_r * 0.008 * ((t - 0.70) / 0.30)
                    } else {
                        0.0
                    };
                    let cy = if t > 0.90 {
                        let rt = (t - 0.90) / 0.10;
                        cap_dome_h * (1.0 - 0.90 * 0.90_f32).sqrt() * (1.0 - rt * 1.18) + striation
                    } else {
                        cap_dome_h * (1.0 - t * t).max(0.0).sqrt() + striation
                    };
                    let mottle = ((a * 5.0 + t * 9.0 + mi as f32).sin() * (a * 11.0 - t * 6.0).cos()) * 0.08;
                    let c_blend = (t.powf(1.35) + mottle).clamp(0.0, 1.0);
                    acc.positions.push(top + Vec3::new(a.cos() * cr, cy, a.sin() * cr));
                    acc.normals.push(Vec3::new(a.cos() * t, (1.0 - t * 0.95).max(0.08), a.sin() * t).normalize());
                    acc.uvs.push(Vec2::new(sl as f32 / slices as f32, t));
                    acc.colors.push(cap_base_col.lerp(cap_rim_col, c_blend));
                    acc.wind_weights.push(0.05);
                    acc.mat_ids.push(2);
                }
            }
            let stride = slices + 1;
            for st in 0..stacks {
                for sl in 0..slices {
                    let a = base_v + (st * stride + sl) as u32;
                    let b = a + 1;
                    let c = a + stride as u32;
                    let d = c + 1;
                    acc.indices.extend_from_slice(&[a, b, d, a, d, c]);
                }
            }
        }
        // 120 finely spaced thin vertical hanging radial 3D gill lamellae recessed strictly inside r_out=0.78!
        if !is_chanterelle {
            let gill_col = Vec3::new(0.90, 0.86, 0.76);
            let gill_edge = Vec3::new(0.36, 0.31, 0.24);
            for gi in 0..120usize {
                let a = gi as f32 * (TAU / 120.0);
                let dir = Vec3::new(a.cos(), 0.0, a.sin());
                let side = Vec3::new(-a.sin(), 0.0, a.cos());
                let r_in = cap_r * 0.20;
                let r_out = cap_r * 0.78;
                let p_top_in = top + dir * r_in + Vec3::Y * 0.002;
                let p_top_out = top + dir * r_out + Vec3::Y * 0.002;
                let fin_d = (cap_r * 0.16).clamp(0.013, 0.030);
                let p_bot_in = p_top_in - Vec3::Y * (fin_d * 0.78);
                let p_bot_mid = top + dir * (r_in * 0.35 + r_out * 0.65) - Vec3::Y * fin_d;
                let p_bot_out = p_top_out - Vec3::Y * (fin_d * 0.42);
                let gb = acc.positions.len() as u32;
                let verts = [p_top_in, p_top_out, p_bot_out, p_bot_mid, p_bot_in];
                for (vi, &vp) in verts.iter().enumerate() {
                    acc.positions.push(vp);
                    acc.normals.push(side);
                    acc.uvs.push(Vec2::new(if vi == 0 || vi == 4 { 0.0 } else { 1.0 }, if vi < 2 { 1.0 } else { 0.0 }));
                    acc.colors.push(if vi < 2 { gill_edge } else { gill_col });
                    acc.wind_weights.push(0.05);
                    acc.mat_ids.push(2);
                }
                acc.indices.extend_from_slice(&[
                    gb, gb + 1, gb + 2,
                    gb, gb + 2, gb + 3,
                    gb, gb + 3, gb + 4,
                    // Back face so thin vertical gill fins catch crisp bounce light from both sides
                    gb, gb + 2, gb + 1,
                    gb, gb + 3, gb + 2,
                    gb, gb + 4, gb + 3,
                ]);
            }
        }
        // 48 varied raised 3D creamy velum warts conformed flush across full Amanita dome!
        if !is_chanterelle {
            for wi in 0..48 {
                let t = (0.06 + 0.84 * ((wi as f32 + 0.5) / 48.0).sqrt()).min(0.90);
                let a = wi as f32 * 2.399 + rng.range(-0.28, 0.28);
                let cr = cap_r * t;
                let cy = cap_dome_h * (1.0 - t * t).max(0.0).sqrt();
                let n = Vec3::new(a.cos() * t * 0.82, (1.0 - t * t).max(0.18).sqrt(), a.sin() * t * 0.82).normalize();
                let wr = cap_r * rng.range(0.032, 0.072) * (1.05 - t * 0.32);
                let wp = top + Vec3::new(a.cos() * cr, cy, a.sin() * cr) - n * (wr * 0.14);
                let q = Quat::from_rotation_arc(Vec3::Y, n) * Quat::from_rotation_y(rng.range(0.0, TAU));
                let mut flake = MeshData::default();
                let h_w = wr * 0.44;
                let base_n = 7usize;
                let fb = flake.positions.len() as u32;
                for k in 0..base_n {
                    let fa = k as f32 * (TAU / base_n as f32);
                    let jitter = 0.72 + 0.56 * ((k as f32 * 2.7 + wi as f32).sin() * 0.5 + 0.5);
                    flake.positions.push(Vec3::new(fa.cos() * wr * jitter, 0.0, fa.sin() * wr * jitter));
                    flake.normals.push(Vec3::new(fa.cos() * 0.45, 0.89, fa.sin() * 0.45).normalize());
                    flake.uvs.push(Vec2::new(fa.cos() * 0.5 + 0.5, fa.sin() * 0.5 + 0.5));
                    flake.colors.push(Vec3::new(0.82, 0.76, 0.64));
                    flake.wind_weights.push(0.05);
                    flake.mat_ids.push(2);
                }
                for k in 0..base_n {
                    let fa = k as f32 * (TAU / base_n as f32);
                    let jitter = 0.72 + 0.56 * ((k as f32 * 2.7 + wi as f32).sin() * 0.5 + 0.5);
                    flake.positions.push(Vec3::new(fa.cos() * wr * 0.62 * jitter, h_w, fa.sin() * wr * 0.62 * jitter));
                    flake.normals.push(Vec3::new(fa.cos() * 0.18, 0.98, fa.sin() * 0.18).normalize());
                    flake.uvs.push(Vec2::new(fa.cos() * 0.3 + 0.5, fa.sin() * 0.3 + 0.5));
                    flake.colors.push(Vec3::new(0.94, 0.90, 0.82));
                    flake.wind_weights.push(0.05);
                    flake.mat_ids.push(2);
                }
                flake.positions.push(Vec3::new(0.0, h_w * 1.12, 0.0));
                flake.normals.push(Vec3::Y);
                flake.uvs.push(Vec2::new(0.5, 0.5));
                flake.colors.push(Vec3::new(0.96, 0.93, 0.85));
                flake.wind_weights.push(0.05);
                flake.mat_ids.push(2);
                let top_ring = fb + base_n as u32;
                let center = top_ring + base_n as u32;
                for k in 0..base_n as u32 {
                    let k1 = (k + 1) % base_n as u32;
                    // Outward CCW beveled skirt + flat rounded top cap
                    flake.indices.extend_from_slice(&[fb + k1, fb + k, top_ring + k]);
                    flake.indices.extend_from_slice(&[fb + k1, top_ring + k, top_ring + k1]);
                    flake.indices.extend_from_slice(&[top_ring + k1, top_ring + k, center]);
                }
                let sx = rng.range(0.84, 1.28);
                let sz = rng.range(0.78, 1.22);
                transform_mesh(&mut flake, Mat4::from_scale_rotation_translation(Vec3::new(sx, 1.0, sz), q, wp));
                acc.append(&flake);
            }
        }
    }
}

// ============================================================================
// 9. Deadwood, Exposed Roots & Debris (Splintered snags & curled leaf litter!)
// ============================================================================
#[allow(clippy::too_many_arguments)]
fn build_deadwood(
    recipe: &SpeciesRecipe,
    variant: &str,
    age: f32,
    bark: Vec3,
    upper: Vec3,
    leaf_col: Vec3,
    rng: &mut LineageRng,
    _draft: bool,
    wood: &mut MeshData,
    fol: &mut MeshData,
    acc: &mut MeshData,
) {
    if variant == "fallen_log" {
        let half_len = (recipe.growth.crown_radius * 0.98).clamp(1.2, 2.6);
        let r_start = (recipe.growth.trunk_radius * 1.22).clamp(0.24, 0.44) * (0.75 + 0.25 * age);
        let r_end = r_start * 0.72;
        let segs = 32usize;
        let sides = 32usize;
        let mut lpts = Vec::with_capacity(segs);
        let mut lrads = Vec::with_capacity(segs);
        for si in 0..segs {
            let t = si as f32 / (segs - 1) as f32;
            let x = -half_len + t * (half_len * 2.0);
            let rr = r_start + (r_end - r_start) * t;
            // Embed underside cleanly into soil (y_center = rr * 0.78 -> zero floating gap!)
            let sag = (t * PI).sin() * 0.022;
            let y = rr * 0.78 + sag;
            let z = (t * PI * 1.35 + 0.4).sin() * 0.14 + (t * PI * 2.7).cos() * 0.035;
            lpts.push(Vec3::new(x, y, z));
            lrads.push(rr);
        }
        let lframes = compute_rmf_frames(&lpts, Vec3::Y);
        let base_v = wood.positions.len();
        let stride = sides + 1;
        let moss_tint = leaf_col;
        for (ri, &p) in lpts.iter().enumerate() {
            let t = ri as f32 / (segs - 1) as f32;
            let (_, rv, sv) = lframes[ri];
            // Flared buttress decay swell near thick root end (t -> 0)
            let butt_flare = (-t * 7.5).exp();
            for si in 0..=sides {
                let u = si as f32 / sides as f32;
                let a = u * TAU;
                let flute = ((a * 5.0 + 0.6).cos() * 0.5 + 0.5).powf(1.25);
                let disp = crate::noise::bark_cyl_displacement(
                    a,
                    t * 5.2,
                    11.0,
                    sylva_core::BarkStyle::FurrowedOak,
                    9927,
                );
                // Fade bark displacement cleanly to 0 over the final 12% so hollow-end rim joins seamlessly!
                let disp_fade = if t > 0.88 {
                    1.0 - ((t - 0.88) / 0.12).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let rr = (lrads[ri] * (1.0 + butt_flare * (0.12 + 0.42 * flute)) + disp * 0.024 * disp_fade).max(0.06);
                let n = (rv * a.cos() + sv * a.sin()).normalize_or(Vec3::Y);
                // Finer fibrous break profile on far end (t == 1) — zero flat paper origami star!
                let end_splinter = if ri == segs - 1 {
                    let s1 = ((a * 11.0 + 0.5).sin() * 0.5 + 0.5).powf(2.0) * 0.065;
                    let s2 = ((a * 19.0 - 1.2).cos() * 0.5 + 0.5).powf(2.5) * 0.040;
                    lframes[ri].0 * (s1 + s2)
                } else {
                    Vec3::ZERO
                };
                let mut vpos = p + n * rr + end_splinter;
                if ri == segs - 1 {
                    vpos.y = vpos.y.max(0.0);
                }
                // Rich olive-moss blend along dorsal upward-facing bark (n.y > 0.35)
                let moss_w = ((n.y - 0.32) / 0.58).clamp(0.0, 1.0)
                    * (0.45 + 0.55 * (t * 9.0 + a * 2.0).sin().max(0.0))
                    * 0.58;
                let bark_c = bark.lerp(upper, t * 0.55) * (0.66 + 0.42 * (disp * 0.5 + 0.5));
                let col = bark_c.lerp(moss_tint, moss_w);
                wood.positions.push(vpos);
                wood.normals.push(n);
                wood.uvs.push(Vec2::new(((u + 0.5).rem_euclid(1.0)) * 3.0, t * 4.5));
                wood.colors.push(col);
                wood.wind_weights.push(0.0);
                wood.mat_ids.push(0);
            }
        }
        for ri in 0..(segs - 1) {
            for si in 0..sides {
                let a = (base_v + ri * stride + si) as u32;
                let b = a + 1;
                let c = a + stride as u32;
                let d = c + 1;
                wood.indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
        // Watertight root-plate cap at thick end (t = 0)
        {
            let (tan0, _, _) = lframes[0];
            let bc = wood.positions.len() as u32;
            wood.positions.push(lpts[0] - tan0 * 0.04);
            wood.normals.push(-tan0);
            wood.uvs.push(Vec2::new(0.5, 0.5));
            wood.colors.push(bark * 0.58);
            wood.wind_weights.push(0.0);
            wood.mat_ids.push(0);
            for si in 0..sides as u32 {
                let a = base_v as u32 + si;
                let b = a + 1;
                wood.indices.extend_from_slice(&[bc, b, a]);
            }
        }
        // 4 gnarled broken root prongs radiating solidly from thick butt into soil (y <= -0.02!)
        let (tan0, rv0, sv0) = lframes[0];
        for (ri, &ang_off) in [-0.72f32, -0.18, 0.42, 0.98].iter().enumerate() {
            let side_dir = (rv0 * ang_off.cos() + sv0 * ang_off.sin()).normalize_or(Vec3::Z);
            let r_dir = (-tan0 * 0.85 + side_dir * 0.55 - Vec3::Y * 0.25).normalize();
            let p0 = lpts[0] + side_dir * (r_start * 0.58) + tan0 * 0.14;
            let len = rng.range(0.55, 0.92);
            let p1 = p0 + r_dir * (len * 0.36) + Vec3::Y * (if ri % 2 == 0 { 0.05 } else { -0.02 });
            let p2 = Vec3::new(p0.x + r_dir.x * len * 0.72, (p0.y * 0.32).max(0.02), p0.z + r_dir.z * len * 0.72);
            let p3 = Vec3::new(p0.x + r_dir.x * len, -0.04, p0.z + r_dir.z * len);
            add_tube(
                wood,
                &[p0, p1, p2, p3],
                &[r_start * 0.40, r_start * 0.30, r_start * 0.18, r_start * 0.08],
                bark * 0.72,
                bark * 0.50,
                10,
                0,
                true,
            );
        }
        // Splintered recessed hollow rot cavity at far end (t = 1) built on textured `wood` (mat_id = 0)
        // with 36 longitudinal fibrous wood splinters surrounding a deep dark rot cavity (ZERO cupcake-liner star ring!)
        {
            let p_end = lpts[segs - 1];
            let (tan_e, rv_e, sv_e) = lframes[segs - 1];
            let r_out = lrads[segs - 1];
            let r_in = r_out * 0.58;
            let p_deep = p_end - tan_e * 0.48;
            let rim_b = wood.positions.len() as u32;
            for si in 0..=sides {
                let a = si as f32 / sides as f32 * TAU;
                let n = (rv_e * a.cos() + sv_e * a.sin()).normalize_or(Vec3::Y);
                let jagged = ((a * 7.0 + 0.4).sin() * 0.5 + 0.5) * 0.032 + ((a * 17.0 - 0.9).cos() * 0.5 + 0.5) * 0.022;
                let rot_n = (1.0 + 0.22 * (a * 3.0).sin() + 0.14 * (a * 5.0 + 1.1).cos()).clamp(0.62, 1.32);
                let r_in_loc = (r_in * rot_n).min(r_out * 0.84);
                let grain = 0.72 + 0.28 * (a * 19.0).sin();
                let sp = tan_e * jagged;
                let mut p_rim_out = p_end + n * r_out + sp;
                p_rim_out.y = p_rim_out.y.max(0.0);
                wood.positions.push(p_rim_out);
                wood.normals.push((tan_e * 0.7 + n * 0.3).normalize());
                wood.uvs.push(Vec2::new(a / TAU * 2.0, 2.85));
                wood.colors.push(bark * 0.85 * grain);
                wood.wind_weights.push(0.0);
                wood.mat_ids.push(0);
                wood.positions.push(p_end + n * r_in_loc + sp * 0.35);
                wood.normals.push((tan_e * 0.85 - n * 0.15).normalize());
                wood.uvs.push(Vec2::new(a / TAU * 2.0, 3.0));
                wood.colors.push(bark * 0.38 * grain);
                wood.wind_weights.push(0.0);
                wood.mat_ids.push(0);
            }
            for si in 0..sides as u32 {
                let a = rim_b + si * 2;
                wood.indices.extend_from_slice(&[a, a + 3, a + 1, a, a + 2, a + 3]);
            }
            let eb = wood.positions.len() as u32;
            for si in 0..=sides {
                let a = si as f32 / sides as f32 * TAU;
                let n = (rv_e * a.cos() + sv_e * a.sin()).normalize_or(Vec3::Y);
                let rot_n = (1.0 + 0.22 * (a * 3.0).sin() + 0.14 * (a * 5.0 + 1.1).cos()).clamp(0.62, 1.32);
                let r_in_loc = (r_in * rot_n).min(r_out * 0.84);
                let jagged = ((a * 7.0 + 0.4).sin() * 0.5 + 0.5) * 0.032;
                let sp = tan_e * (jagged * 0.35);
                wood.positions.push(p_end + n * r_in_loc + sp);
                wood.normals.push(-n);
                wood.uvs.push(Vec2::new(a / TAU * 2.0, 3.0));
                wood.colors.push(Vec3::new(0.07, 0.045, 0.025));
                wood.wind_weights.push(0.0);
                wood.mat_ids.push(0);
                wood.positions.push(p_deep + n * (r_in * 0.72));
                wood.normals.push(-n);
                wood.uvs.push(Vec2::new(a / TAU * 2.0, 3.4));
                wood.colors.push(Vec3::new(0.02, 0.014, 0.008));
                wood.wind_weights.push(0.0);
                wood.mat_ids.push(0);
            }
            for si in 0..sides as u32 {
                let a = eb + si * 2;
                wood.indices.extend_from_slice(&[a, a + 3, a + 1, a, a + 2, a + 3]);
            }
            let dc = wood.positions.len() as u32;
            wood.positions.push(p_deep);
            wood.normals.push(tan_e);
            wood.uvs.push(Vec2::new(0.5, 0.5));
            wood.colors.push(Vec3::new(0.012, 0.009, 0.006));
            wood.wind_weights.push(0.0);
            wood.mat_ids.push(0);
            for si in 0..sides as u32 {
                let b0 = eb + si * 2 + 1;
                wood.indices.extend_from_slice(&[dc, b0, b0 + 2]);
            }
            // 28 compact bark-blended fractured wood splinters tucked tightly along the broken rim
            for si in 0..28usize {
                let a = si as f32 * (TAU / 28.0) + rng.range(-0.10, 0.10);
                let n = (rv_e * a.cos() + sv_e * a.sin()).normalize_or(Vec3::Y);
                let rr = r_in + (r_out - r_in) * rng.range(0.15, 0.78);
                let s_base = p_end + n * rr - tan_e * rng.range(0.03, 0.08);
                if s_base.y < 0.05 {
                    continue;
                }
                let s_len = rng.range(0.05, 0.14);
                let s_dir = (tan_e * rng.range(0.95, 1.0) + n * rng.range(-0.08, 0.08)).normalize();
                let s_mid = s_base + s_dir * (s_len * 0.5);
                let s_tip = s_base + s_dir * s_len;
                let s_col = bark.lerp(Vec3::new(0.22, 0.15, 0.09), 0.5) * rng.range(0.65, 1.12);
                add_blade_strip(wood, &[s_base, s_mid, s_tip], rng.range(0.016, 0.032), 0.004, s_col, 0);
            }
        }
        // 5 organic dense tufted 3D bryophyte moss carpets hugging dorsal bark (NO flat lime blob ribbons!)
        let pad_specs: [(f32, f32, f32, f32); 5] = [
            (0.16,  0.12, 0.115, 0.88),
            (0.35, -0.22, 0.135, 0.98),
            (0.55,  0.24, 0.125, 0.92),
            (0.72, -0.08, 0.105, 0.86),
            (0.86,  0.16, 0.085, 0.76),
        ];
        let moss_dark = Vec3::new(0.045, 0.115, 0.022);
        let moss_tip = Vec3::new(0.135, 0.265, 0.056);
        for (pi, &(pt, lat_bias, span_t, span_ang)) in pad_specs.iter().enumerate() {
            let phase = pi as f32 * 2.17;
            // Pure feathery 3D bryophyte moss micro-tufts directly on bark (eliminates rectangular base-quad UV seam!)
            for ti in 0..420usize {
                let u_f = ((ti as f32 * 0.754_877_7).fract()) * 2.0 - 1.0;
                let v_f = ((ti as f32 * 0.569_840_3).fract()) * 2.0 - 1.0;
                let edge_w = 1.0 + 0.28 * (u_f * 6.3 + phase).sin() + 0.22 * (v_f * 5.7 - phase).cos();
                let r_oval = (u_f * u_f + v_f * v_f).sqrt() / edge_w.max(0.60);
                if r_oval > 1.02 {
                    continue;
                }
                let t_s = (pt + u_f * span_t).clamp(0.03, 0.95);
                let (pc, _) = sample_pts(&lpts, t_s);
                let idx_s = ((t_s * (segs - 1) as f32).round() as usize).min(segs - 1);
                let pr = lrads[idx_s];
                let (_, rv, _) = lframes[idx_s];
                let ang_n = (lat_bias + v_f * span_ang).clamp(-1.18, 1.18);
                let radial = (rv * ang_n.sin() + Vec3::Y * ang_n.cos()).normalize_or(Vec3::Y);
                let env = (1.0 - r_oval * r_oval).max(0.05).powf(0.55);
                let base = pc + radial * (pr * 0.985 + env * 0.008);
                let len = rng.range(0.022, 0.048) * (0.45 + 0.55 * env);
                let lean = (radial + rng.unit_vec3() * 0.48).normalize();
                let tip = base + lean * len - Vec3::Y * (len * 0.14);
                let c_tuft = moss_dark.lerp(moss_tip, rng.range(0.25, 1.0) * env);
                add_blade_strip(fol, &[base, base.lerp(tip, 0.55), tip], 0.012 * (0.6 + 0.4 * env), 0.002, c_tuft, 1);
            }
        }
        // Two organic tiered clusters of thick shelf bracket fungi (Trametes / Ganoderma) in `acc` (mat_id = 2)
        // Rich dark chestnut/umber concentric ruffled bands + warm ochre undersides (zero blown-out white tops!)
        let fungi_base = Vec3::new(0.20, 0.10, 0.042);
        let fungi_dark = Vec3::new(0.08, 0.040, 0.016);
        let cream_rim = Vec3::new(0.46, 0.36, 0.24);
        for &(ft, side_s, count) in &[(0.34f32, 1.0f32, 5usize), (0.64f32, 1.0f32, 4usize)] {
            let idx = ((ft * (segs - 1) as f32).round() as usize).min(segs - 1);
            let lc = lpts[idx];
            let lr = lrads[idx];
            let (tan_f, _, _) = lframes[idx];
            for fi in 0..count {
                let f_off = (fi as f32 - (count as f32 - 1.0) * 0.5) * 0.090;
                let y_off = ((fi % 3) as f32 - 1.0) * 0.068;
                let out_d = Vec3::new(0.0, 0.16 + y_off * 0.65, side_s).normalize();
                // Anchor shelf stem 2cm inside bark so zero gap is visible!
                let anchor = lc + tan_f * f_off + out_d * (lr * 0.88);
                let fan_r = rng.range(0.078, 0.145);
                let thick = rng.range(0.022, 0.036);
                let arc_segs = 14usize;
                let rad_rings = 6usize;
                let fb = acc.positions.len() as u32;
                let right = tan_f.normalize_or(Vec3::X);
                let fwd = Vec3::new(0.0, 0.0, side_s);
                for ri in 0..=rad_rings {
                    let rf = ri as f32 / rad_rings as f32;
                    let band = (rf * 14.0).sin() * 0.5 + 0.5;
                    let rim_col = if rf > 0.82 {
                        fungi_base.lerp(cream_rim, ((rf - 0.82) / 0.18) * 0.78)
                    } else {
                        fungi_dark.lerp(fungi_base, band * 0.85 + 0.15)
                    };
                    let y_top = thick * (1.0 - rf * 0.72) + (rf * PI).sin() * 0.010;
                    let y_bot = -thick * 0.34 * (1.0 - rf * 0.55);
                    for ai in 0..=arc_segs {
                        let ang = -1.28 + (ai as f32 / arc_segs as f32) * 2.56;
                        let wave = 1.0 + (ang * 6.0).sin() * 0.10 * rf;
                        let ruffle_y = (ang * 8.0 + fi as f32).sin() * 0.010 * rf * rf;
                        let p_h = anchor + (right * ang.sin() + fwd * ang.cos()) * (fan_r * rf * wave);
                        acc.positions.push(p_h + Vec3::Y * (y_top + ruffle_y));
                        acc.normals.push((Vec3::Y + fwd * 0.18).normalize());
                        acc.uvs.push(Vec2::new(ai as f32 / arc_segs as f32, rf));
                        acc.colors.push(rim_col);
                        acc.wind_weights.push(0.0);
                        acc.mat_ids.push(2);
                        acc.positions.push(p_h + Vec3::Y * (y_bot + ruffle_y));
                        acc.normals.push((-Vec3::Y + fwd * 0.12).normalize());
                        acc.uvs.push(Vec2::new(ai as f32 / arc_segs as f32, rf));
                        acc.colors.push(cream_rim * 0.68);
                        acc.wind_weights.push(0.0);
                        acc.mat_ids.push(2);
                    }
                }
                let st = (arc_segs + 1) * 2;
                for ri in 0..rad_rings {
                    for ai in 0..arc_segs {
                        let t0 = fb + (ri * st + ai * 2) as u32;
                        let t1 = t0 + 2;
                        let t2 = t0 + st as u32;
                        let t3 = t2 + 2;
                        acc.indices.extend_from_slice(&[t0, t2, t3, t0, t3, t1]);
                        let b0 = t0 + 1;
                        let b1 = t1 + 1;
                        let b2 = t2 + 1;
                        let b3 = t3 + 1;
                        acc.indices.extend_from_slice(&[b0, b3, b2, b0, b1, b3]);
                    }
                }
                // Close outer rim lip between top & bottom fan shells
                for ai in 0..arc_segs {
                    let t0 = fb + (rad_rings * st + ai * 2) as u32;
                    let b0 = t0 + 1;
                    let t1 = t0 + 2;
                    let b1 = b0 + 2;
                    acc.indices.extend_from_slice(&[t0, b0, b1, t0, b1, t1]);
                }
            }
        }
        return;
    }

    if variant == "debris" {
        let r = recipe.growth.crown_radius;
        // Gnarled mossy split root-limb (replaces mini duplicate log!)
        let segs = 14usize;
        let sides = 18usize;
        let mut lpts = Vec::with_capacity(segs);
        let mut lrads = Vec::with_capacity(segs);
        for si in 0..segs {
            let t = si as f32 / (segs - 1) as f32;
            let x = 0.14 + t * r * 0.80;
            let y = 0.068 + (t * PI * 1.1).sin() * 0.028 - t * 0.026;
            let z = -0.18 + (t * PI * 2.1).sin() * 0.22;
            lpts.push(Vec3::new(x, y, z));
            lrads.push((0.068 * (1.0 - t * 0.62) + (t * 9.0).sin() * 0.008).max(0.020));
        }
        // Loose curled weathered bark slabs resting beside the root-limb
        for sb in 0..3 {
            let bx = 0.22 + sb as f32 * 0.26;
            let bz = 0.14 + (sb as f32 * 1.9).sin() * 0.18;
            let yaw = sb as f32 * 1.1 + 0.4;
            let fd = Vec3::new(yaw.cos(), 0.0, yaw.sin());
            let sl = rng.range(0.18, 0.28);
            add_blade_strip(
                wood,
                &[
                    Vec3::new(bx, 0.004, bz),
                    Vec3::new(bx + fd.x * sl * 0.5, 0.020, bz + fd.z * sl * 0.5),
                    Vec3::new(bx + fd.x * sl, 0.006, bz + fd.z * sl),
                ],
                rng.range(0.048, 0.072),
                rng.range(0.028, 0.044),
                bark * rng.range(0.54, 0.78),
                0,
            );
        }
        let lframes = compute_rmf_frames(&lpts, Vec3::Y);
        let base_v = wood.positions.len();
        let stride = sides + 1;
        for (ri, &p) in lpts.iter().enumerate() {
            let t = ri as f32 / (segs - 1) as f32;
            let (_, rv, sv) = lframes[ri];
            for si in 0..=sides {
                let u = si as f32 / sides as f32;
                let a = u * TAU;
                let disp = crate::noise::bark_cyl_displacement(a, t * 5.0, 10.0, sylva_core::BarkStyle::FurrowedOak, 313);
                let rr = (lrads[ri] + disp * 0.022).max(0.05);
                let n = (rv * a.cos() + sv * a.sin()).normalize_or(Vec3::Y);
                wood.positions.push(p + n * rr);
                wood.normals.push(n);
                wood.uvs.push(Vec2::new(((u + 0.5).rem_euclid(1.0)) * 3.0, t * 4.5));
                wood.colors.push(bark.lerp(upper, t) * (0.62 + 0.44 * (disp * 0.5 + 0.5)));
                wood.wind_weights.push(0.0);
                wood.mat_ids.push(0);
            }
        }
        for ri in 0..(segs - 1) {
            for si in 0..sides {
                let a = (base_v + ri * stride + si) as u32;
                let b = a + 1;
                let c = a + stride as u32;
                let d = c + 1;
                wood.indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
        // Recessed hollow rot cavity at BOTH ends (double-walled rim + recessed dark interior ring!)
        for &(end_idx, dir_sign) in &[(0usize, 1.0f32), (segs - 1, -1.0f32)] {
            let p_end = lpts[end_idx];
            let (tan, rv, sv) = lframes[end_idx];
            let r_out = lrads[end_idx];
            let r_in = r_out * 0.52;
            let p_deep = p_end + tan * (dir_sign * 0.24);
            // Solid cut-wood rim ring connecting outer bark edge (r_out) to inner rot wall (r_in)
            let rim_b = wood.positions.len() as u32;
            for si in 0..=sides {
                let a = si as f32 / sides as f32 * TAU;
                let n = (rv * a.cos() + sv * a.sin()).normalize_or(Vec3::Y);
                let rot_n = (1.0 + 0.22 * (a * 3.0).sin() + 0.14 * (a * 5.0 + 1.1).cos()).clamp(0.62, 1.32);
                let r_in_loc = (r_in * rot_n).min(r_out * 0.84);
                let jag = ((a * 7.0).sin() * 0.012).max(-0.008);
                wood.positions.push(p_end + n * r_out + tan * (-dir_sign * jag));
                wood.normals.push(-tan * dir_sign);
                wood.uvs.push(Vec2::new(a / TAU, 0.0));
                wood.colors.push(Vec3::new(0.32, 0.22, 0.13));
                wood.wind_weights.push(0.0);
                wood.mat_ids.push(0);
                wood.positions.push(p_end + n * r_in_loc + tan * (-dir_sign * jag * 0.5));
                wood.normals.push(-tan * dir_sign);
                wood.uvs.push(Vec2::new(a / TAU, 0.3));
                wood.colors.push(Vec3::new(0.18, 0.11, 0.06));
                wood.wind_weights.push(0.0);
                wood.mat_ids.push(0);
            }
            for si in 0..sides as u32 {
                let a = rim_b + si * 2;
                let b = a + 1;
                let c = a + 2;
                let d = a + 3;
                if dir_sign > 0.0 {
                    wood.indices.extend_from_slice(&[a, b, d, a, d, c]);
                } else {
                    wood.indices.extend_from_slice(&[a, d, b, a, c, d]);
                }
            }
            let eb = wood.positions.len() as u32;
            for si in 0..=sides {
                let a = si as f32 / sides as f32 * TAU;
                let n = (rv * a.cos() + sv * a.sin()).normalize_or(Vec3::Y);
                let jag = ((a * 7.0).sin() * 0.012).max(-0.008);
                wood.positions.push(p_end + n * r_in + tan * (-dir_sign * jag * 0.5));
                wood.normals.push(-n);
                wood.uvs.push(Vec2::new(a / TAU, 0.3));
                wood.colors.push(Vec3::new(0.14, 0.08, 0.04));
                wood.wind_weights.push(0.0);
                wood.mat_ids.push(0);
                wood.positions.push(p_deep + n * (r_in * 0.85));
                wood.normals.push(-n);
                wood.uvs.push(Vec2::new(a / TAU, 0.6));
                wood.colors.push(Vec3::new(0.04, 0.025, 0.018));
                wood.wind_weights.push(0.0);
                wood.mat_ids.push(0);
            }
            for si in 0..sides as u32 {
                let a = eb + si * 2;
                let b = a + 1;
                let c = a + 2;
                let d = a + 3;
                if dir_sign > 0.0 {
                    wood.indices.extend_from_slice(&[a, b, d, a, d, c]);
                } else {
                    wood.indices.extend_from_slice(&[a, d, b, a, c, d]);
                }
            }
            let dc = wood.positions.len() as u32;
            wood.positions.push(p_deep);
            wood.normals.push(-tan * dir_sign);
            wood.uvs.push(Vec2::new(0.5, 0.5));
            wood.colors.push(Vec3::new(0.02, 0.015, 0.010));
            wood.wind_weights.push(0.0);
            wood.mat_ids.push(0);
            for si in 0..sides as u32 {
                let b0 = eb + si * 2 + 1;
                let b1 = b0 + 2;
                if dir_sign > 0.0 {
                    wood.indices.extend_from_slice(&[dc, b1, b0]);
                } else {
                    wood.indices.extend_from_slice(&[dc, b0, b1]);
                }
            }
        }
        // Lush dense cushioned moss patches along upper log surface (zero sparse spikes!)
        for mi in 0..7 {
            let u = 0.14 + 0.72 * (mi as f32 / 6.0);
            let (mp, _) = sample_pts(&lpts, u);
            let patch_c = mp + Vec3::new(rng.signed() * 0.04, lrads[(u * (segs - 1) as f32) as usize] * 0.94, rng.signed() * 0.05);
            for _ in 0..100 {
                let off = Vec3::new(rng.signed() * 0.12, -0.006, rng.signed() * 0.075);
                add_blade_strip(fol, &[patch_c + off, patch_c + off + Vec3::new(rng.signed() * 0.018, 0.028, rng.signed() * 0.018)], 0.011, 0.003, Vec3::new(0.11, 0.30, 0.065) * rng.range(0.75, 1.32), 1);
            }
        }
        // Crooked 5-point ground-seated twigs clamped strictly inside frame (zero right-edge clipping!)
        let mut twig_segs: Vec<(Vec3, Vec3)> = Vec::new();
        for _ in 0..14 {
            let p0 = Vec3::new(rng.range(-r * 0.72, r * 0.72), 0.008, rng.range(-r * 0.72, r * 0.72));
            if (p0.z).abs() < 0.30 && (p0.x).abs() < r * 0.72 {
                continue;
            }
            let a = rng.range(0.0, TAU);
            let len = rng.range(0.24, 0.54);
            let d = Vec3::new(a.cos(), 0.0, a.sin());
            let side = Vec3::new(-d.z, 0.0, d.x);
            let pts_tw: Vec<Vec3> = vec![
                p0,
                p0 + d * (len * 0.25) + side * rng.range(-0.04, 0.04) + Vec3::Y * 0.006,
                p0 + d * (len * 0.52) + side * rng.range(-0.06, 0.06) + Vec3::Y * 0.010,
                p0 + d * (len * 0.78) + side * rng.range(-0.05, 0.05) + Vec3::Y * 0.006,
                p0 + d * len + side * rng.range(-0.03, 0.03),
            ].into_iter().map(|v| Vec3::new(v.x.clamp(-r * 0.85, r * 0.85), v.y, v.z.clamp(-r * 0.85, r * 0.85))).collect();
            add_tube(wood, &pts_tw, &[0.013, 0.011, 0.009, 0.007, 0.003], bark * 0.72, upper * 0.80, 6, 0, true);
            twig_segs.push((p0, pts_tw[4]));
        }
        // Hero weathered mossy root-stump tilted 10° toward camera (+Z) with high-contrast growth rings & radial cracks
        let stump_c = Vec3::new(-r * 0.36, 0.0, 0.12);
        let tilt_q = Quat::from_rotation_x(10.0f32.to_radians());
        let stump_top = stump_c + tilt_q * Vec3::new(0.0, 0.42, 0.0);
        add_tube(
            wood,
            &[stump_c - Vec3::Y * 0.05, stump_c + tilt_q * Vec3::Y * 0.16, stump_top],
            &[0.34, 0.27, 0.24],
            bark * 0.66,
            bark * 0.52,
            24,
            0,
            false,
        );
        // High-contrast pale sapwood vs dark-umber concentric growth rings + radial checking cracks
        {
            let ring_n = (tilt_q * Vec3::Y).normalize();
            let ring_slices = 32usize;
            let ring_radii: [(f32, f32, Vec3); 6] = [
                (0.240, 0.000, Vec3::new(0.18, 0.12, 0.07)), // dark outer cambium rim
                (0.205, 0.003, Vec3::new(0.68, 0.54, 0.34)), // bright pale sapwood band
                (0.160, 0.004, Vec3::new(0.26, 0.17, 0.09)), // dark-umber latewood ring
                (0.118, 0.003, Vec3::new(0.56, 0.42, 0.24)), // pale inner sapwood ring
                (0.074, -0.006, Vec3::new(0.16, 0.10, 0.05)), // dark heartwood ring
                (0.036, -0.030, Vec3::new(0.04, 0.025, 0.015)), // deep rot pocket
            ];
            let rb = acc.positions.len() as u32;
            for &(rr, dy, rcol) in &ring_radii {
                for si in 0..=ring_slices {
                    let a = si as f32 / ring_slices as f32 * TAU;
                    let jag = 1.0 + (a * 5.0).sin() * 0.04;
                    let radial_crack = if ((a - 0.5).sin().abs() < 0.06 || (a - 2.3).sin().abs() < 0.05 || (a - 4.1).sin().abs() < 0.05 || (a - 5.4).sin().abs() < 0.045) && rr > 0.04 {
                        -0.022
                    } else {
                        0.0
                    };
                    let loc = Vec3::new(a.cos() * rr * jag, dy + radial_crack, a.sin() * rr * jag);
                    let c_fin = if radial_crack < 0.0 { Vec3::new(0.04, 0.024, 0.014) } else { rcol };
                    acc.positions.push(stump_top + tilt_q * loc);
                    acc.normals.push(ring_n);
                    acc.uvs.push(Vec2::new(a.cos() * rr * 2.0 + 0.5, a.sin() * rr * 2.0 + 0.5));
                    acc.colors.push(c_fin);
                    acc.wind_weights.push(0.0);
                    acc.mat_ids.push(2);
                }
            }
            let r_str = ring_slices + 1;
            for ri in 0..5usize {
                for si in 0..ring_slices {
                    let a = rb + (ri * r_str + si) as u32;
                    let b = a + 1;
                    let c = a + r_str as u32;
                    let d = c + 1;
                    // Outward +Y CCW winding so growth rings & cracks face upward cleanly!
                    acc.indices.extend_from_slice(&[a, d, b, a, c, d]);
                }
            }
            let center_idx = acc.positions.len() as u32;
            acc.positions.push(stump_top + tilt_q * Vec3::new(0.0, -0.044, 0.0));
            acc.normals.push(ring_n);
            acc.uvs.push(Vec2::new(0.5, 0.5));
            acc.colors.push(Vec3::new(0.022, 0.014, 0.008));
            acc.wind_weights.push(0.0);
            acc.mat_ids.push(2);
            let inner_row = rb + (5 * r_str) as u32;
            for si in 0..ring_slices as u32 {
                acc.indices.extend_from_slice(&[center_idx, inner_row + si, inner_row + si + 1]);
            }
        }
        for ri in 0..4 {
            let ra = ri as f32 * (TAU / 4.0) + 0.35;
            let rd = Vec3::new(ra.cos(), 0.0, ra.sin());
            add_tube(
                wood,
                &[stump_c + rd * 0.12 + Vec3::Y * 0.14, stump_c + rd * 0.32 + Vec3::Y * 0.03, stump_c + rd * 0.44 - Vec3::Y * 0.03],
                &[0.08, 0.05, 0.022],
                bark * 0.62,
                bark * 0.45,
                7,
                0,
                true,
            );
        }
        // Ground-seated scaled pinecones + authentic oak acorns with scaly cupule caps!
        for ci in 0..4 {
            let ca = ci as f32 * 1.65 + 0.4;
            let cp = Vec3::new(ca.cos() * r * 0.56, 0.026, ca.sin() * 0.46 + 0.28);
            let mut cone = crate::leaf_mesh::build_cone(0.095, 0.026, Vec3::new(0.24, 0.13, 0.06), false);
            transform_mesh(&mut cone, Mat4::from_rotation_translation(Quat::from_rotation_z(1.42) * Quat::from_rotation_y(ca), cp));
            acc.append(&cone);
        }
        // Authentic scaled oak acorns (0.55× realistic proportion!) with scaly cupule caps
        for ai in 0..6 {
            let aa = ai as f32 * 1.05 + 0.8;
            let ap = Vec3::new(aa.cos() * r * 0.46 + 0.12, 0.009, aa.sin() * 0.34 + 0.24);
            let arot = Quat::from_rotation_y(aa) * Quat::from_rotation_z(1.18 + rng.range(-0.18, 0.18));
            let mut nut = MeshData::default();
            add_uv_sphere(&mut nut, Vec3::ZERO, 0.0077, Vec3::new(0.32, 0.18, 0.07) * rng.range(0.88, 1.15), 7, 9, 2);
            transform_mesh(&mut nut, Mat4::from_scale_rotation_translation(Vec3::new(0.92, 1.38, 0.92), arot, ap));
            acc.append(&nut);
            // Textured scaly dark-umber acorn cupule cap wrapping the nut base
            let cap_off = arot * Vec3::new(0.0, 0.0066, 0.0);
            let mut cup = MeshData::default();
            add_uv_sphere(&mut cup, Vec3::ZERO, 0.0091, Vec3::new(0.14, 0.09, 0.05), 6, 10, 0);
            for si in 0..cup.positions.len() {
                if cup.positions[si].y < -0.002 {
                    cup.positions[si].y = -0.002;
                } else {
                    let bump = 1.0 + 0.12 * ((cup.positions[si].x * 240.0).sin() * (cup.positions[si].z * 240.0).cos());
                    cup.positions[si].x *= bump;
                    cup.positions[si].z *= bump;
                }
            }
            cup.recompute_normals();
            transform_mesh(&mut cup, Mat4::from_rotation_translation(arot, ap + cap_off));
            wood.append(&cup);
        }
        // 5 organic clumped decay-leaf drifts (varied browns, ochres, olives — zero spaced neon confetti!)
        let litter_palette = [
            Vec3::new(0.26, 0.13, 0.04),
            Vec3::new(0.18, 0.10, 0.035),
            Vec3::new(0.38, 0.20, 0.05),
            Vec3::new(0.22, 0.15, 0.05),
            Vec3::new(0.30, 0.11, 0.045),
        ];
        let drifts = [
            Vec3::new(-r * 0.62, 0.0, 0.42),
            Vec3::new(-r * 0.22, 0.0, -0.45),
            Vec3::new(r * 0.28, 0.0, 0.36),
            Vec3::new(r * 0.66, 0.0, -0.34),
            Vec3::new(0.0, 0.0, 0.52),
        ];
        for li in 0..155 {
            let dc = drifts[li % drifts.len()];
            let px = dc.x + rng.range(-0.34, 0.34);
            let pz = dc.z + rng.range(-0.28, 0.28);
            if pz.abs() < 0.26 && px.abs() < r * 0.78 {
                continue;
            }
            let cand = Vec3::new(px, 0.0, pz);
            if twig_segs.iter().any(|&(a, b)| {
                let ab = b - a;
                let t = ((cand - a).dot(ab) / ab.length_squared().max(1e-4)).clamp(0.0, 1.0);
                (cand - (a + ab * t)).length() < 0.08
            }) {
                continue;
            }
            let tint = litter_palette[li % litter_palette.len()] * rng.range(0.62, 0.96);
            let mut lf = build_opaque_leaf(LeafShape::OakLobed, rng.range(0.085, 0.120), rng.range(0.056, 0.080), rng.range(0.022, 0.055), rng.range(0.04, 0.09), tint, false);
            transform_mesh(&mut lf, Mat4::from_rotation_translation(Quat::from_rotation_y(rng.range(0.0, TAU)) * Quat::from_rotation_x(rng.range(-0.04, 0.04)), Vec3::new(px, 0.0, pz)));
            let min_y = lf.positions.iter().map(|v| v.y).fold(f32::INFINITY, f32::min);
            // Seat lowest leaf vertex firmly onto soil plane (zero floating shadow gaps!)
            let lift = -0.0015 - min_y;
            for v in &mut lf.positions { v.y += lift; }
            fol.append(&lf);
        }
        return;
    }

    // Weathered splintered standing snag with continuous fluted root buttresses,
    // cylindrical bark displacement & irregular jagged heartwood crown break!
    let h = recipe.growth.height * (0.65 + 0.35 * age);
    let r0 = recipe.growth.trunk_radius;
    let steps = 40usize;
    let sides = 72usize;
    let base_v = wood.positions.len();
    let stride = sides + 1;
    let mut pts = Vec::with_capacity(steps);
    let mut rads = Vec::with_capacity(steps);
    for s in 0..steps {
        let t = s as f32 / (steps - 1) as f32;
        pts.push(Vec3::new((t * 3.0).sin() * 0.28, t * h - 0.05 * (1.0 - t), (t * 2.1).cos() * 0.20));
        rads.push((r0 * (1.0 - t * 0.42)).max(0.11));
    }
    let frames = compute_rmf_frames(&pts, Vec3::Z);
    let mut acc_v = 0.0f32;
    let mut rim_outer: Vec<Vec3> = Vec::with_capacity(sides + 1);
    let mut rim_inner: Vec<Vec3> = Vec::with_capacity(sides + 1);
    let mut rim_u: Vec<f32> = Vec::with_capacity(sides + 1);
    for (ri, &p) in pts.iter().enumerate() {
        let t = ri as f32 / (steps - 1) as f32;
        let r_base = rads[ri];
        if ri > 0 {
            acc_v += (p - pts[ri - 1]).length() / (TAU * r_base).max(0.24);
        }
        let (_, rv, sv) = frames[ri];
        let flare_decay = (-t * 7.5).exp();
        for si in 0..=sides {
            let u = si as f32 / sides as f32;
            let a = u * TAU;
            // Softened harmonic root buttress flutes fused SEAMLESSLY into trunk base!
            let flute = ((a * 5.0 + 0.3).cos() * 0.5 + 0.5).powf(0.95);
            let flute2 = (a * 9.0 - 1.0).cos() * 0.5 + 0.5;
            let r_flute = r_base * (1.0 + flare_decay * (0.24 + 0.58 * flute + 0.12 * flute2));
            let disp = crate::noise::bark_cyl_displacement(
                a,
                acc_v * 3.2,
                9.0,
                sylva_core::BarkStyle::WeatheredGrey,
                777,
            );
            let local_r = (r_flute + disp * 0.044).max(0.04);
            // Asymmetric jagged irregular crown splinters (varying heights/widths, dark hollow center!)
            let rim_h = if ri == steps - 1 {
                let slant = (a - 0.8).cos() * 0.36 + 0.36;
                let s1 = ((a * 5.0 + 0.4).sin() * 0.5 + 0.5).powf(3.2) * 0.48;
                let s2 = ((a * 11.0 - 1.7).cos() * 0.5 + 0.5).powf(3.8) * 0.34;
                let s3 = ((a * 23.0 + 2.4).sin() * 0.5 + 0.5).powf(2.6) * 0.22;
                slant * 0.55 + s1 + s2 + s3
            } else if ri == steps - 2 {
                (((a - 0.8).cos() * 0.5 + 0.5) * 0.18).max(0.0)
            } else {
                0.0
            };
            let n = (rv * a.cos() + sv * a.sin()).normalize_or(Vec3::X);
            let vpos = p + n * local_r + Vec3::Y * rim_h;
            let true_v = (vpos.y / (TAU * r0).max(0.6)).max(0.0);
            let col = bark.lerp(upper, t) * (0.68 + 0.36 * (disp * 0.5 + 0.5));
            wood.positions.push(vpos);
            wood.normals.push(n);
            wood.uvs.push(Vec2::new(u * 3.0, true_v * 2.4));
            wood.colors.push(col);
            wood.wind_weights.push(t * 0.12);
            wood.mat_ids.push(0);
            if ri == steps - 1 {
                rim_outer.push(vpos);
                rim_inner.push(p + n * (local_r * 0.58) + Vec3::Y * (rim_h * 0.86));
                rim_u.push(u * 3.0);
            }
        }
    }
    for ri in 0..(steps - 1) {
        for si in 0..sides {
            let a = (base_v + ri * stride + si) as u32;
            let b = a + 1;
            let c = a + stride as u32;
            let d = c + 1;
            wood.indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    // Watertight base cap on weathered snag (eliminates open boundary edges!)
    {
        let bc_idx = wood.positions.len() as u32;
        wood.positions.push(pts[0]);
        wood.normals.push(-Vec3::Y);
        wood.uvs.push(Vec2::new(0.5, 0.0));
        wood.colors.push(bark * 0.5);
        wood.wind_weights.push(0.0);
        wood.mat_ids.push(0);
        for si in 0..sides as u32 {
            let a = base_v as u32 + si;
            let b = a + 1;
            wood.indices.extend_from_slice(&[bc_idx, b, a]);
        }
    }
    // Solid double-walled splinter rim + weathered dark-grey fibrous heartwood (no shiny tan specular!)
    let heartwood = Vec3::new(0.24, 0.21, 0.17);
    let hollow_dark = Vec3::new(0.05, 0.04, 0.03);
    let top_v_base = wood.positions.len() as u32;
    for si in 0..=sides {
        let po = rim_outer[si];
        let pi = rim_inner[si];
        let u = rim_u[si];
        wood.positions.push(po);
        wood.normals.push(Vec3::Y);
        wood.uvs.push(Vec2::new(u, (po.y / (TAU * r0).max(0.6)) * 1.4));
        wood.colors.push(heartwood);
        wood.wind_weights.push(0.12);
        wood.mat_ids.push(0);
        wood.positions.push(pi);
        wood.normals.push((Vec3::Y * 0.5 - (po - pi).normalize_or(Vec3::X) * 0.85).normalize_or(Vec3::Y));
        wood.uvs.push(Vec2::new(u, (pi.y / (TAU * r0).max(0.6)) * 1.4));
        wood.colors.push(heartwood * 0.82);
        wood.wind_weights.push(0.10);
        wood.mat_ids.push(0);
    }
    for si in 0..sides as u32 {
        let o0 = top_v_base + si * 2;
        let i0 = o0 + 1;
        let o1 = o0 + 2;
        let i1 = o0 + 3;
        // Outward +Y CCW winding!
        wood.indices.extend_from_slice(&[o0, o1, i1, o0, i1, i0]);
    }
    let inner_base = wood.positions.len() as u32;
    let floor_y = pts.last().unwrap().y - 0.52;
    let floor_center = Vec3::new(pts.last().unwrap().x, floor_y, pts.last().unwrap().z);
    for si in 0..=sides {
        let pi = rim_inner[si];
        let u = rim_u[si];
        wood.positions.push(pi);
        wood.normals.push(-Vec3::new(pi.x, 0.0, pi.z).normalize_or(Vec3::X));
        wood.uvs.push(Vec2::new(u, 0.0));
        wood.colors.push(heartwood * 0.62);
        wood.wind_weights.push(0.08);
        wood.mat_ids.push(0);
        wood.positions.push(Vec3::new(pi.x * 0.82, floor_y, pi.z * 0.82));
        wood.normals.push(Vec3::Y);
        wood.uvs.push(Vec2::new(u, 0.6));
        wood.colors.push(hollow_dark);
        wood.wind_weights.push(0.06);
        wood.mat_ids.push(0);
    }
    let floor_c_idx = wood.positions.len() as u32;
    wood.positions.push(floor_center);
    wood.normals.push(Vec3::Y);
    wood.uvs.push(Vec2::new(0.5, 0.5));
    wood.colors.push(hollow_dark * 0.6);
    wood.wind_weights.push(0.06);
    wood.mat_ids.push(0);
    for si in 0..sides as u32 {
        let a = inner_base + si * 2;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        // Inward-facing hollow cylinder wall + upward-facing floor cap!
        wood.indices.extend_from_slice(&[a, c, d, a, d, b]);
        wood.indices.extend_from_slice(&[b, d, floor_c_idx]);
    }
    wood.recompute_normals();
    for ri in 0..steps {
        let i0 = base_v + ri * stride;
        let i1 = i0 + sides;
        let avg = (wood.normals[i0] + wood.normals[i1]).normalize_or(Vec3::X);
        wood.normals[i0] = avg;
        wood.normals[i1] = avg;
    }

    // Thick 3D volumetric broken crown splinters (outer bark wall + rough dark inner heartwood wall,
    // zero razor-thin cardboard triangles!)
    let crown_c = *pts.last().unwrap();
    let crown_r = *rads.last().unwrap();
    for pi in 0..18 {
        if pi == 4 || pi == 10 || pi == 15 { continue; }
        let pa = pi as f32 * (TAU / 18.0) + rng.range(-0.14, 0.14);
        let dir = Vec3::new(pa.cos(), 0.0, pa.sin());
        let side = Vec3::new(-dir.z, 0.0, dir.x);
        let tier = if (pi as f32 * 1.7).sin() > 0.35 { 1.32 } else if (pi as f32 * 2.9).cos() > 0.15 { 0.84 } else { 0.46 };
        let ring_fac = if pi % 2 == 0 { 0.86 } else { 0.68 };
        let pl_h = rng.range(0.16, 0.48) * tier;
        let pl_w = rng.range(0.045, 0.095);
        let wall_t = rng.range(0.042, 0.072);
        let pl_base = crown_c + dir * (crown_r * ring_fac) - Vec3::Y * 0.06;
        let out_b = pl_base + dir * (wall_t * 0.55);
        let in_b = pl_base - dir * (wall_t * 0.85);
        let lean_tip = -dir * rng.range(0.01, 0.07) + side * rng.signed() * 0.03;
        let top_c = pl_base + Vec3::Y * pl_h + lean_tip;
        let out_t = top_c + dir * (wall_t * 0.28);
        let in_t = top_c - dir * (wall_t * 0.46);
        let tip_w = pl_w * rng.range(0.32, 0.62);
        let vb = wood.positions.len() as u32;
        let inner_dark = heartwood * 0.52;
        let v_pts = [
            // Base ring (0..4): outer-L, outer-R, inner-R, inner-L
            out_b - side * pl_w,
            out_b + side * pl_w,
            in_b + side * (pl_w * 0.90),
            in_b - side * (pl_w * 0.90),
            // Blunt fractured top ring (4..8): outer-L, outer-R, inner-R, inner-L
            out_t - side * tip_w,
            out_t + side * tip_w,
            in_t + side * (tip_w * 0.82),
            in_t - side * (tip_w * 0.82),
        ];
        let v_cols = [
            bark * 0.82, bark * 0.82, inner_dark, inner_dark,
            bark * 0.90, bark * 0.90, heartwood * 0.92, heartwood * 0.88,
        ];
        let v_nrms = [dir, dir, -dir, -dir, dir, dir, -dir, -dir];
        for k in 0..8 {
            wood.positions.push(v_pts[k]);
            wood.normals.push(v_nrms[k]);
            wood.uvs.push(Vec2::new((k % 4) as f32 * 0.25, if k >= 4 { 0.8 } else { 0.0 }));
            wood.colors.push(v_cols[k]);
            wood.wind_weights.push(if k >= 4 { 0.14 } else { 0.08 });
            wood.mat_ids.push(0);
        }
        // 4 vertical walls + fractured top cap (outward CCW)
        wood.indices.extend_from_slice(&[
            vb, vb + 1, vb + 5, vb, vb + 5, vb + 4, // outer bark face
            vb + 1, vb + 2, vb + 6, vb + 1, vb + 6, vb + 5, // right broken wall
            vb + 2, vb + 3, vb + 7, vb + 2, vb + 7, vb + 6, // inner heartwood face
            vb + 3, vb, vb + 4, vb + 3, vb + 4, vb + 7, // left broken wall
            vb + 4, vb + 5, vb + 6, vb + 4, vb + 6, vb + 7, // blunt splintered top cap
        ]);
    }

    // 5 weathered arching surface roots radiating from trunk base
    for ri in 0..5 {
        let ra = ri as f32 * (TAU / 5.0) + rng.range(-0.24, 0.24);
        let rdir = Vec3::new(ra.cos(), 0.0, ra.sin());
        let rlen = rng.range(0.95, 1.85);
        let rpts: Vec<Vec3> = (0..8)
            .map(|k| {
                let u = k as f32 / 7.0;
                let ry = (1.0 - u).powf(2.0) * (r0 * 1.15) - 0.12 * u;
                let sway = (u * 5.0 + ri as f32).sin() * 0.08 * u;
                let side = Vec3::new(-rdir.z, 0.0, rdir.x);
                rdir * (r0 * 0.55 + rlen * u) + side * sway + Vec3::Y * ry
            })
            .collect();
        let rrads: Vec<f32> = (0..8).map(|k| r0 * 0.34 * (1.0 - (k as f32 / 7.0) * 0.82)).collect();
        add_tube(wood, &rpts, &rrads, bark * 0.68, bark * 0.52, 8, 0, true);
    }

    // Deeper dark recessed hollow rot cavity near lower bole + layered semicircular polypore bracket shelf fungi
    add_uv_sphere(wood, Vec3::new(r0 * 0.82, h * 0.18, r0 * 0.34), r0 * 0.30, Vec3::new(0.02, 0.015, 0.012), 7, 10, 0);
    for (fy, fa, fr) in [(h * 0.28, 0.35f32, 0.26f32), (h * 0.31, 0.66, 0.20), (h * 0.22, -1.15, 0.23), (h * 0.35, 0.18, 0.16)] {
        let (sp, _) = sample_pts(&pts, fy / h);
        let dir = Vec3::new(fa.cos(), 0.0, fa.sin());
        let bp = sp + dir * (r0 * 0.88);
        let mut shelf = MeshData::default();
        let rings = 6usize;
        let segs = 14usize;
        for rr in 0..=rings {
            let u = rr as f32 / rings as f32;
            let rad_s = fr * (0.15 + 0.85 * u);
            let band = if rr % 2 == 0 { 0.82 } else { 1.06 };
            let scol = Vec3::new(0.46, 0.34, 0.22).lerp(Vec3::new(0.72, 0.60, 0.42), u) * band;
            for sg in 0..=segs {
                let a = (sg as f32 / segs as f32 - 0.5) * PI * 1.12;
                let scallop = 1.0 + (a * 6.0).cos() * 0.06 * u;
                let x = a.sin() * rad_s * scallop;
                let z = a.cos() * rad_s * scallop;
                let y = (1.0 - u) * 0.068;
                shelf.positions.push(Vec3::new(x, y, z));
                shelf.normals.push(Vec3::Y);
                shelf.uvs.push(Vec2::new(sg as f32 / segs as f32, u));
                shelf.colors.push(scol);
                shelf.wind_weights.push(0.02);
                shelf.mat_ids.push(0);
            }
        }
        let str_s = segs + 1;
        for rr in 0..rings {
            for sg in 0..segs {
                let a = (rr * str_s + sg) as u32;
                let b = a + 1;
                let c = a + str_s as u32;
                let d = c + 1;
                shelf.indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
        // Solid terraced polypore underside so bracket shelves read with real 3D thickness!
        let u_base = shelf.positions.len() as u32;
        for rr in 0..=rings {
            let u = rr as f32 / rings as f32;
            let rad_s = fr * (0.15 + 0.85 * u);
            for sg in 0..=segs {
                let a = (sg as f32 / segs as f32 - 0.5) * PI * 1.12;
                let scallop = 1.0 + (a * 6.0).cos() * 0.06 * u;
                let x = a.sin() * rad_s * scallop;
                let z = a.cos() * rad_s * scallop;
                let y = -(1.0 - u) * 0.058;
                shelf.positions.push(Vec3::new(x, y, z));
                shelf.normals.push(-Vec3::Y);
                shelf.uvs.push(Vec2::new(sg as f32 / segs as f32, u));
                shelf.colors.push(Vec3::new(0.76, 0.70, 0.56));
                shelf.wind_weights.push(0.02);
                shelf.mat_ids.push(0);
            }
        }
        for rr in 0..rings {
            for sg in 0..segs {
                let a = u_base + (rr * str_s + sg) as u32;
                let b = a + 1;
                let c = a + str_s as u32;
                let d = c + 1;
                shelf.indices.extend_from_slice(&[a, d, b, a, c, d]);
            }
        }
        let srot = Quat::from_rotation_y(fa);
        transform_mesh(&mut shelf, Mat4::from_rotation_translation(srot, bp));
        wood.append(&shelf);
    }

    // Flared crooked forked splintered stubs (embedded cleanly with flared collar!)
    for li in 0..5 {
        let t = rng.range(0.32, 0.80);
        let (p0, _) = sample_pts(&pts, t);
        let a = li as f32 * 2.399 + rng.range(-0.3, 0.3);
        let rad = Vec3::new(a.cos(), rng.range(0.18, 0.48), a.sin()).normalize();
        let side = Vec3::new(-rad.z, 0.25, rad.x).normalize();
        let len = rng.range(1.2, 2.7);
        let lpts = vec![
            p0 - rad * 0.14,
            p0 + rad * (len * 0.18) + side * 0.06,
            p0 + rad * (len * 0.56) + Vec3::Y * 0.18 - side * 0.06,
            p0 + rad * len - Vec3::Y * 0.08,
        ];
        add_tube(wood, &lpts, &[r0 * 0.58, r0 * 0.36, r0 * 0.18, 0.036], bark * 0.72, heartwood * 0.90, 12, 0, true);
        let fp0 = lpts[1];
        let fdir = (rad * 0.45 + side * 0.85 + Vec3::Y * 0.35).normalize();
        let flen = len * 0.42;
        add_tube(
            wood,
            &[fp0, fp0 + fdir * (flen * 0.55), fp0 + fdir * flen],
            &[r0 * 0.16, r0 * 0.08, 0.018],
            bark * 0.80,
            heartwood,
            8,
            0,
            true,
        );
    }
    // Strip any degenerate zero-area or sub-mm^2 triangles before Nanite/USD export!
    let mut clean_idx = Vec::with_capacity(wood.indices.len());
    for tri in wood.indices.as_chunks::<3>().0 {
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        if a == b || b == c || c == a { continue; }
        let pa = wood.positions[a as usize];
        let pb = wood.positions[b as usize];
        let pc = wood.positions[c as usize];
        let area2 = (pb - pa).cross(pc - pa).length();
        if area2.is_finite() && area2 > 2.0e-6 {
            clean_idx.extend_from_slice(&[a, b, c]);
        }
    }
    wood.indices = clean_idx;
}

// ============================================================================
// Geometry Primitives
// ============================================================================

fn sample_pts(pts: &[Vec3], t: f32) -> (Vec3, Vec3) {
    if pts.len() < 2 {
        return (pts.first().copied().unwrap_or(Vec3::ZERO), Vec3::Y);
    }
    let u = t.clamp(0.0, 1.0) * (pts.len() - 1) as f32;
    let i = (u.floor() as usize).min(pts.len() - 2);
    let f = u - i as f32;
    (pts[i].lerp(pts[i + 1], f), (pts[i + 1] - pts[i]).normalize_or(Vec3::Y))
}

#[allow(clippy::too_many_arguments)]
fn add_tube(m: &mut MeshData, pts: &[Vec3], rads: &[f32], c0: Vec3, c1: Vec3, sides: usize, mat_id: u8, cap: bool) {
    if pts.len() < 2 {
        return;
    }
    // Filter consecutive duplicate/near-zero points to avoid zero-area degenerate triangles
    let mut clean_pts = Vec::with_capacity(pts.len());
    let mut clean_rads = Vec::with_capacity(pts.len());
    clean_pts.push(pts[0]);
    clean_rads.push(rads.first().copied().unwrap_or(0.01));
    for (i, &p) in pts.iter().enumerate().skip(1) {
        let r = rads.get(i).copied().unwrap_or(0.01);
        if (p - *clean_pts.last().unwrap()).length() >= 1e-4 {
            clean_pts.push(p);
            clean_rads.push(r);
        }
    }
    if clean_pts.len() < 2 {
        return;
    }
    let pts = &clean_pts[..];
    let rads = &clean_rads[..];
    let frames = compute_rmf_frames(pts, Vec3::Z);
    let base = m.positions.len();
    let stride = sides + 1;
    let mut acc_s = 0.0f32;
    let mut acc_v = 0.0f32;
    for (ri, &p) in pts.iter().enumerate() {
        let r = rads.get(ri).copied().unwrap_or(0.01);
        if ri > 0 {
            let ds = (p - pts[ri - 1]).length();
            acc_s += ds;
            acc_v += ds / (TAU * r).max(0.24);
        }
        let t = ri as f32 / (pts.len() - 1).max(1) as f32;
        let (_, rv, sv) = frames[ri];
        let col = c0.lerp(c1, t);
        let v_uv = acc_v.max(t * 0.6);
        let _ = acc_s;
        for si in 0..=sides {
            let a = si as f32 / sides as f32 * TAU;
            let n = (rv * a.cos() + sv * a.sin()).normalize_or(Vec3::X);
            m.positions.push(p + n * r);
            m.normals.push(n);
            m.uvs.push(Vec2::new(si as f32 / sides as f32, v_uv));
            m.colors.push(col);
            m.wind_weights.push(t * 0.45);
            m.mat_ids.push(mat_id);
        }
    }
    for ri in 0..(pts.len() - 1) {
        for si in 0..sides {
            let a = (base + ri * stride + si) as u32;
            let b = a + 1;
            let c = a + stride as u32;
            let d = c + 1;
            m.indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    if cap {
        let r_start = rads.first().copied().unwrap_or(0.01);
        if r_start > 1e-4 {
            let bot_idx = m.positions.len() as u32;
            m.positions.push(pts[0]);
            m.normals.push(-frames[0].0);
            m.uvs.push(Vec2::new(0.5, 0.0));
            m.colors.push(c0);
            m.wind_weights.push(0.0);
            m.mat_ids.push(mat_id);
            for si in 0..sides {
                let a = (base + si) as u32;
                m.indices.extend_from_slice(&[a + 1, a, bot_idx]);
            }
        }
        let r_end = rads.last().copied().unwrap_or(0.01);
        if r_end > 1e-4 {
            let last_start = base + (pts.len() - 1) * stride;
            let tip_idx = m.positions.len() as u32;
            m.positions.push(*pts.last().unwrap());
            m.normals.push(frames.last().unwrap().0);
            m.uvs.push(Vec2::new(0.5, 1.0));
            m.colors.push(c1);
            m.wind_weights.push(0.45);
            m.mat_ids.push(mat_id);
            for si in 0..sides {
                let a = (last_start + si) as u32;
                m.indices.extend_from_slice(&[a, a + 1, tip_idx]);
            }
        }
    }
}

/// Tapered 3D V-folded opaque blade strip (zero alpha cards!).
fn add_blade_strip(m: &mut MeshData, pts: &[Vec3], half_w: f32, crease_h: f32, color: Vec3, mat_id: u8) {
    if pts.len() < 2 {
        return;
    }
    let base = m.positions.len() as u32;
    for (i, &p) in pts.iter().enumerate() {
        let t = i as f32 / (pts.len() - 1) as f32;
        let tan = if i + 1 < pts.len() { pts[i + 1] - p } else { p - pts[i - 1] }.normalize_or(Vec3::Y);
        let side = tan.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = side.cross(tan).normalize_or(Vec3::Z);
        let w = half_w * (1.0 - t * 0.992);
        let c = color * (0.76 + 0.36 * t);
        m.positions.push(p - side * w + up * crease_h * (1.0 - t * 0.6));
        m.positions.push(p);
        m.positions.push(p + side * w + up * crease_h * (1.0 - t * 0.6));
        for k in 0..3 {
            m.normals.push(up);
            m.uvs.push(Vec2::new(k as f32 * 0.5, t));
            m.colors.push(c);
            m.wind_weights.push(t);
            m.mat_ids.push(mat_id);
        }
    }
    for i in 0..(pts.len() - 1) {
        let r0 = base + (i * 3) as u32;
        let r1 = r0 + 3;
        m.indices.extend_from_slice(&[r0, r1, r0 + 1, r0 + 1, r1, r1 + 1]);
        m.indices.extend_from_slice(&[r0 + 1, r1 + 1, r0 + 2, r0 + 2, r1 + 1, r1 + 2]);
    }
}

fn add_strip_frond(m: &mut MeshData, pts: &[Vec3], half_w: f32, color: Vec3, mat_id: u8) {
    add_blade_strip(m, pts, half_w, 0.04, color, mat_id);
}

fn add_uv_sphere(m: &mut MeshData, center: Vec3, r: f32, color: Vec3, stacks: usize, slices: usize, mat_id: u8) {
    let base = m.positions.len() as u32;
    for st in 0..=stacks {
        let phi = st as f32 / stacks as f32 * PI;
        for sl in 0..=slices {
            let theta = sl as f32 / slices as f32 * TAU;
            let n = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
            m.positions.push(center + n * r);
            m.normals.push(n);
            m.uvs.push(Vec2::new(sl as f32 / slices as f32, st as f32 / stacks as f32));
            m.colors.push(color * (0.85 + 0.15 * n.y));
            m.wind_weights.push(0.05);
            m.mat_ids.push(mat_id);
        }
    }
    let stride = slices + 1;
    for st in 0..stacks {
        for sl in 0..slices {
            let a = base + (st * stride + sl) as u32;
            let b = a + 1;
            let c = a + stride as u32;
            let d = c + 1;
            m.indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
}

fn add_box(m: &mut MeshData, center: Vec3, half: Vec3, color: Vec3) {
    let base = m.positions.len() as u32;
    let corners = [
        center + Vec3::new(-half.x, -half.y, -half.z),
        center + Vec3::new(half.x, -half.y, -half.z),
        center + Vec3::new(half.x, half.y, -half.z),
        center + Vec3::new(-half.x, half.y, -half.z),
        center + Vec3::new(-half.x, -half.y, half.z),
        center + Vec3::new(half.x, -half.y, half.z),
        center + Vec3::new(half.x, half.y, half.z),
        center + Vec3::new(-half.x, half.y, half.z),
    ];
    let faces = [
        (4, 5, 6, 7, Vec3::Z),
        (1, 0, 3, 2, -Vec3::Z),
        (5, 1, 2, 6, Vec3::X),
        (0, 4, 7, 3, -Vec3::X),
        (7, 6, 2, 3, Vec3::Y),
        (0, 1, 5, 4, -Vec3::Y),
    ];
    for (k, &(a, b, c, d, n)) in faces.iter().enumerate() {
        let vb = base + (k * 4) as u32;
        for &vi in &[a, b, c, d] {
            m.positions.push(corners[vi]);
            m.normals.push(n);
            m.uvs.push(Vec2::new(corners[vi].x * 0.5, corners[vi].y * 0.5));
            m.colors.push(color);
            m.wind_weights.push(0.0);
            m.mat_ids.push(0);
        }
        m.indices.extend_from_slice(&[vb, vb + 1, vb + 2, vb, vb + 2, vb + 3]);
    }
}

/// Thick plump smoothly-beveled fleshy succulent leaf for Echeveria & Agave rosettes.
fn build_fleshy_leaf(len: f32, wid: f32, thick: f32, color: Vec3, sharp: bool) -> MeshData {
    let mut m = MeshData::default();
    let segs_l = 16usize;
    let ring = 18usize;
    let base = 0u32;
    for i in 0..=segs_l {
        let t = i as f32 / segs_l as f32;
        let z = t * len;
        let env = if sharp {
            (1.0 - t.powf(1.25)).max(0.03)
        } else {
            (t * PI).sin().max(0.0).powf(0.55) * (0.65 + 0.55 * t)
        };
        let hw = wid * 0.5 * env;
        let ht = thick * 0.5 * (1.0 - t * 0.72).max(0.15);
        let cup = (t * PI).sin() * len * 0.08;
        let tip_blush = if !sharp && t > 0.86 {
            ((t - 0.86) / 0.14).powf(1.2) * 0.72
        } else {
            0.0
        };
        let vc = color.lerp(Vec3::new(0.86, 0.34, 0.42), tip_blush) * (0.85 + 0.25 * t);
        for k in 0..=ring {
            let a = k as f32 / ring as f32 * TAU;
            let x = a.cos() * hw;
            let y = a.sin() * ht + cup;
            let n = Vec3::new(a.cos() * 0.35, a.sin(), -0.1).normalize();
            m.positions.push(Vec3::new(x, y, z));
            m.normals.push(n);
            m.uvs.push(Vec2::new(k as f32 / ring as f32, t));
            m.colors.push(vc);
            m.wind_weights.push(0.02);
            m.mat_ids.push(1);
        }
    }
    let stride = ring + 1;
    for i in 0..segs_l {
        for k in 0..ring {
            let a = base + (i * stride + k) as u32;
            let b = a + 1;
            let c = a + stride as u32;
            let d = c + 1;
            m.indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    m.recompute_normals();
    for i in 0..=segs_l {
        let i0 = i * stride;
        let i1 = i0 + ring;
        let avg = (m.normals[i0] + m.normals[i1]).normalize_or(Vec3::X);
        m.normals[i0] = avg;
        m.normals[i1] = avg;
    }
    m
}

/// Fluted/ribbed columnar Saguaro cactus with 3D spine areole tufts.
#[allow(clippy::too_many_arguments)]
fn add_ribbed_cactus(
    m: &mut MeshData,
    base: Vec3,
    _up: Vec3,
    h: f32,
    r: f32,
    ribs: usize,
    col: Vec3,
    spine_col: Vec3,
    _draft: bool,
) {
    let steps = 26usize;
    let mut pts = Vec::with_capacity(steps + 6);
    let mut rads = Vec::with_capacity(steps + 6);
    let body_h = h - r * 1.05;
    for s in 0..steps {
        let t = s as f32 / (steps - 1) as f32;
        let base_swell = 1.0 + (-t * 9.0).exp() * 0.36;
        pts.push(base + Vec3::Y * (t * body_h - 0.08 * (1.0 - t)));
        rads.push(r * (0.92 + 0.12 * (t * PI).sin()) * base_swell);
    }
    let dome_base = *pts.last().unwrap();
    let dome_r = *rads.last().unwrap();
    for k in 1..=6 {
        let phi = (k as f32 / 6.0) * (PI * 0.48);
        pts.push(dome_base + Vec3::Y * (dome_r * phi.sin()));
        rads.push((dome_r * phi.cos()).max(0.018));
    }
    add_ribbed_tube(m, &pts, &rads, ribs, col, spine_col);
}

fn add_ribbed_tube(m: &mut MeshData, pts: &[Vec3], rads: &[f32], ribs: usize, col: Vec3, spine_col: Vec3) {
    let frames = compute_rmf_frames(pts, Vec3::Z);
    let sides = ribs * 4;
    let base = m.positions.len();
    let stride = sides + 1;
    let mut spines = Vec::new();
    let mut areoles = Vec::new();
    for (ri, &p) in pts.iter().enumerate() {
        let t = ri as f32 / (pts.len() - 1).max(1) as f32;
        let r = rads[ri];
        let (tan, rv, sv) = frames[ri];
        // Rough woody-brown basal corking on lower 16% + subtle dusty waxy glaucous patina
        let waxy = col.lerp(Vec3::new(0.28, 0.38, 0.32), 0.22);
        let bark_tint = if t < 0.16 {
            waxy.lerp(Vec3::new(0.32, 0.24, 0.16), (0.16 - t) / 0.16 * 0.88)
        } else {
            waxy
        };
        for si in 0..=sides {
            let a = si as f32 / sides as f32 * TAU;
            // Softer rounded sinusoidal ribs + rough basal cork bumpiness
            let rib_wave = (a * ribs as f32).cos() * 0.5 + 0.5;
            let cork_bump = if t < 0.16 { (a * 11.0 + t * 28.0).sin() * 0.028 * (0.16 - t) / 0.16 } else { 0.0 };
            let rib_mult = 0.84 + 0.24 * rib_wave.powf(0.90) + cork_bump;
            let n = (rv * a.cos() + sv * a.sin()).normalize_or(Vec3::X);
            m.positions.push(p + n * (r * rib_mult));
            m.normals.push(n);
            m.uvs.push(Vec2::new(si as f32 / sides as f32, t));
            m.colors.push(bark_tint * (0.72 + 0.38 * rib_wave));
            m.wind_weights.push(0.02);
            m.mat_ids.push(1);

            // Continuous vertical areole spine rows strictly along EVERY rib crest (si % 4 == 0 -> cos(a*ribs)==1)!
            if ri > 1 && ri < pts.len() - 1 && si % 4 == 0 && si < sides {
                let sp = p + n * (r * rib_mult + 0.004);
                areoles.push(sp);
                let side_t = tan.cross(n).normalize_or(Vec3::X);
                spines.push((sp, sp + (n + tan * 0.34).normalize() * 0.055));
                spines.push((sp, sp + (n - tan * 0.34).normalize() * 0.052));
                spines.push((sp, sp + (n + side_t * 0.28).normalize() * 0.048));
                spines.push((sp, sp + (n - side_t * 0.28).normalize() * 0.048));
            }
        }
    }
    for ri in 0..(pts.len() - 1) {
        for si in 0..sides {
            let a = (base + ri * stride + si) as u32;
            let b = a + 1;
            let c = a + stride as u32;
            let d = c + 1;
            m.indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    for ap in areoles {
        add_uv_sphere(m, ap, 0.008, Vec3::new(0.44, 0.44, 0.35), 3, 4, 1);
    }
    for (a, b) in spines {
        // Muted desert tan spine color prevents harsh far-view dark-dot moiré speckle!
        let _ = spine_col;
        add_blade_strip(m, &[a, b], 0.004, 0.0015, Vec3::new(0.46, 0.44, 0.36), 1);
    }
}

pub fn build_specialized_asset(
    recipe: &SpeciesRecipe,
    seed: u64,
    season: Season,
    draft: bool,
    texture_res: u32,
) -> GeneratedAsset {
    let t0 = std::time::Instant::now();
    let (mut graph, skeleton_mesh, prototypes) = build_specialized(recipe, seed, recipe.age, season, draft);
    // Preserve specialized articulated rigs (e.g., 48–52 bone palm skeletons!) when already built.
    if graph.skeleton.is_empty() {
        let mut rig = sylva_core::SkeletonRig::default();
        let h = graph.height().max(0.15);
        let bmin_y = graph.bounds_min.y.max(-0.05);
        let mut prev_w = Mat4::IDENTITY;
        for (i, &nm) in ["Root", "Stem_0", "Stem_1", "Crown"].iter().enumerate() {
            let t = i as f32 / 3.0;
            let y = bmin_y + h * t;
            let w = Mat4::from_translation(Vec3::new(0.0, y, 0.0));
            let l = if i == 0 { w } else { prev_w.inverse() * w };
            prev_w = w;
            rig.names.push(nm.to_string());
            rig.parents.push(if i == 0 { -1 } else { i as i32 - 1 });
            rig.rest_local.push(l);
            rig.bind_world.push(w);
            let r_est = recipe.growth.trunk_radius.max(0.03);
            let is_solid_wood = matches!(
                recipe.id.as_str(),
                "fallen_log" | "weathered_snag" | "forest_floor_debris"
            ) || recipe.growth.trunk_radius >= 0.08;
            let seg_len = (h / 3.0).max(0.10);
            let cyl_mass = std::f32::consts::PI * r_est * r_est * seg_len * 650.0 * (1.0 - t * 0.45);
            let mass = if is_solid_wood {
                cyl_mass.max(8.0)
            } else {
                (cyl_mass.max(h * 1.4 * (1.0 - t * 0.45))).max(0.25)
            };
            rig.mass_kg.push(mass);
            rig.center_of_mass.push(Vec3::new(0.0, y + h * 0.1, 0.0));
            rig.wind_area_m2.push((h * recipe.growth.crown_radius * 0.4 * (1.0 - t * 0.3)).max(0.05));
            rig.stiffness.push((1.0 - t * 0.72).clamp(0.12, 1.0));
            rig.branch_order.push(i as u8);
        }
        graph.skeleton = rig;
    }
    let build_ms = t0.elapsed().as_secs_f32() * 1000.0;

    let t_tex = std::time::Instant::now();
    // Respect explicit high-res `--tex-res` exports; keep interactive/bench cached & fast!
    let tex_res = if draft {
        128
    } else if texture_res >= 512 {
        texture_res
    } else if matches!(recipe.solver, GrowthSolver::Grass | GrowthSolver::Herbaceous | GrowthSolver::Succulent | GrowthSolver::Fungi | GrowthSolver::Fern) {
        128
    } else {
        256
    };
    let textures = crate::textures::bake_textures(recipe, season, seed, tex_res);
    let tex_ms = t_tex.elapsed().as_secs_f32() * 1000.0;

    let proxy_mesh = crate::bark_mesh::build_proxy_mesh(&graph, recipe);
    let total = t0.elapsed().as_secs_f32() * 1000.0;

    GeneratedAsset {
        species_id: recipe.id.clone(),
        display_name: recipe.display_name.clone(),
        seed,
        season,
        graph,
        skeleton_mesh,
        proxy_mesh,
        prototypes,
        textures,
        bark_tint: Vec3::from_array(recipe.bark.base_color),
        bark_upper_tint: Vec3::from_array(recipe.bark.upper_color),
        leaf_tint: recipe.foliage.color_for_season(season),
        leaf_sss_tint: Vec3::from_array(recipe.foliage.sss_color),
        bark_roughness: recipe.bark.roughness,
        leaf_roughness: recipe.foliage.roughness,
        timings: sylva_core::BuildTimingsMs {
            lods: 0.0,
            growth: build_ms * 0.4,
            pipe_model: 0.0,
            bark_mesh: build_ms * 0.6,
            prototypes: 0.0,
            textures: tex_ms,
            total,
        },
        debris_mesh: MeshData::default(),
        lods: None,
    }
}
