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
        GrowthSolver::PalubickiSelfOrg | GrowthSolver::ConiferWhorled | GrowthSolver::WeberPenn | GrowthSolver::Excurrent | GrowthSolver::Decurrent
    )
}

pub fn build_specialized(
    recipe: &SpeciesRecipe,
    seed: u64,
    age: f32,
    season: Season,
    draft: bool,
) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    match (recipe.solver, recipe.variant.as_deref()) {
        _ if recipe.herb.is_some() => return crate::herb::build(recipe, seed, age, season, draft),
        (GrowthSolver::Shrub, _) => return crate::shrub::build(recipe, seed, age, season, draft),
        (GrowthSolver::Fern, _) if recipe.fern.is_some() => return crate::fronds::build(recipe, seed, age, season, draft),
        (GrowthSolver::Fungi, Some("cushion")) => return crate::cushion::build(recipe, seed, age, season, draft),
        (GrowthSolver::Fungi, Some("funnel")) => return crate::funnel::build(recipe, seed, age, season, draft),
        (GrowthSolver::Grass, Some("cane")) => return crate::cane::build(recipe, seed, age, season, draft),
        (GrowthSolver::Grass, Some("tussock")) => return crate::tussock::build(recipe, seed, age, season, draft),
        _ if recipe.rosette.is_some() => return crate::rosette::build(recipe, seed, age, season, draft),
        (GrowthSolver::Palm, _) => return crate::palm::build(recipe, seed, age, season, draft),
        (GrowthSolver::Fern, Some("rosette")) => return crate::fern::build(recipe, seed, age, season, draft),
        (GrowthSolver::Succulent, Some("saguaro")) => return crate::cactus::build(recipe, seed, age, season, draft),
        (GrowthSolver::Fungi, Some("amanita")) => return crate::mushroom::build(recipe, seed, age, draft),
        (GrowthSolver::Grass, Some("meadow")) => return crate::grass::build(recipe, seed, age, season, draft),
        _ => {}
    }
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
        GrowthSolver::Vine => {
            build_vine(recipe, variant, age, bark_col, leaf_col, acc_col, &mut rng, draft, &mut wood, &mut fol, &mut acc);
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

    // Emit prototype 0 only when foliage/accent is non-empty (omit empty HeroModule_00 on weathered_snag!)
    let has_proto_geo = !fol.is_empty() || !acc.is_empty();
    let protos = if has_proto_geo {
        graph.prototypes.push(PrototypeSpec {
            kind: Default::default(),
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
pub(crate) fn add_tube(m: &mut MeshData, pts: &[Vec3], rads: &[f32], c0: Vec3, c1: Vec3, sides: usize, mat_id: u8, cap: bool) {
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
            let is_solid_wood = recipe.growth.trunk_radius >= 0.08;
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
