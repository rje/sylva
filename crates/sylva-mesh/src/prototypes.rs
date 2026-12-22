//! Synthetic Silviculture multi-order opaque 3D twig / shoot / spray prototypes.
//!
//! Each prototype combines a curved woody micro-twig, lateral shootlets, and
//! phyllotactically arranged phototropically leveled 3D opaque leaves or needle sprays.

use crate::bark_mesh::compute_rmf_frames;
use crate::leaf_mesh::{build_cone, build_opaque_leaf, transform_mesh};
use glam::{Mat4, Quat, Vec2, Vec3};
use std::f32::consts::TAU;
use sylva_core::{
    LeafShape, LineageRng, MeshData, PrototypeMesh, PrototypeSpec, Season, SpeciesRecipe,
};

pub fn build_twig_prototype(
    spec: &PrototypeSpec,
    recipe: &SpeciesRecipe,
    season: Season,
    draft: bool,
) -> PrototypeMesh {
    let mut rng = LineageRng::new(spec.seed);
    let f = &recipe.foliage;
    let len = f.twig_length.clamp(0.35, 2.2) * (0.86 + 0.28 * spec.vigor);
    let is_conifer = matches!(
        f.leaf_shape,
        LeafShape::PineNeedleFascicle | LeafShape::SpruceNeedleSpray | LeafShape::CypressScale
    );

    let mut wood = MeshData::default();
    let mut foliage = MeshData::default();
    let mut accent = MeshData::default();

    // Real Silver Birch/Willow/Olive twigs are slender and gracefully tapered!
    let (bark_col, twig_r0, twig_r1) = match f.leaf_shape {
        LeafShape::OakLobed => (Vec3::new(0.18, 0.13, 0.08), 0.0085, 0.0020),
        LeafShape::BirchSerrate => (Vec3::new(0.14, 0.08, 0.06), 0.0048, 0.0020),
        LeafShape::WillowLanceolate => (Vec3::new(0.24, 0.22, 0.09), 0.0048, 0.0020),
        LeafShape::OliveNarrow => (Vec3::from_array(recipe.bark.upper_color) * 0.70, 0.0042, 0.0014),
        LeafShape::PineNeedleFascicle => (Vec3::new(0.26, 0.14, 0.08), 0.0080, 0.0022),
        LeafShape::SpruceNeedleSpray => (Vec3::new(0.14, 0.08, 0.05), 0.0066, 0.0018),
        LeafShape::CypressScale => (Vec3::new(0.16, 0.13, 0.09), 0.0048, 0.0014),
        _ => (Vec3::from_array(recipe.bark.upper_color) * 0.72, 0.0080, 0.0020),
    };
    let leaf_base = f.color_for_season(season);

    // 1. Main curved woody micro-twig growing along +Y (or strongly drooping -Y for weeping willow whips!)
    let is_willow = f.leaf_shape == LeafShape::WillowLanceolate;
    let main_sides = if draft { 3 } else if twig_r0 < 0.01 { 3 } else { 5 };
    let main_dir = if is_willow { Vec3::new(0.0, -0.96, 0.0).normalize() } else { Vec3::Y };
    let main_pts = build_twig_curve(Vec3::ZERO, main_dir, len, if is_willow { spec.droop * 0.12 } else { spec.droop * 0.45 }, if draft { 8 } else { 32 }, &mut rng);
    add_micro_tube(&mut wood, &main_pts, twig_r0, twig_r1, bark_col, main_sides);

    // 2. Side shootlets (multi-order micro-branching for airy natural clusters; parallel curtains on willow!)
    let shoot_count = if is_conifer {
        if draft { 3 } else { 6 }
    } else if is_willow {
        if draft { 2 } else { 4 }
    } else if draft {
        2
    } else {
        rng.range_u32(3, 5)
    };
    let golden = 2.399_963_2_f32;
    let az0 = rng.range(0.0, TAU);

    let mut shoots: Vec<(Vec<Vec3>, f32)> = Vec::with_capacity(shoot_count as usize + 1);
    shoots.push((main_pts.clone(), 1.0));

    for si in 0..shoot_count {
        let frac = 0.24 + 0.62 * (si as f32 / shoot_count.max(1) as f32);
        let p0 = sample_poly(&main_pts, frac);
        let az = az0 + si as f32 * golden + rng.range(-0.35, 0.35);
        let radial = Vec3::new(az.cos(), 0.0, az.sin());
        let s_dir = if is_willow {
            (Vec3::new(0.0, -0.94, 0.0) + radial * rng.range(0.08, 0.18)).normalize()
        } else {
            (Vec3::Y * 0.62 + radial * rng.range(0.58, 0.92)).normalize()
        };
        let s_len = len * (0.42 + 0.26 * (1.0 - frac)) * rng.range(0.78, 1.15);
        let shoot_sides = if draft { 3 } else if twig_r0 * 0.58 < 0.01 { 3 } else { 4 };
        let pts = build_twig_curve(p0, s_dir, s_len, if is_willow { 0.08 } else { spec.droop * 0.35 }, if draft { 6 } else { 16 }, &mut rng);
        add_micro_tube(&mut wood, &pts, twig_r0 * 0.58, (twig_r1 * 0.90).max(0.0024), bark_col, shoot_sides);
        shoots.push((pts, 0.85));
    }

    // 3. Populate 3D opaque leaves / needle fascicles along main twig & shootlets
    let total_leaves = if draft {
        (f.leaves_per_prototype / 2).max(8)
    } else if f.leaf_shape == LeafShape::SpruceNeedleSpray {
        (f.leaves_per_prototype as f32 * 1.65).round() as u32
    } else if is_conifer {
        (f.leaves_per_prototype as f32 * 1.40).round() as u32
    } else {
        f.leaves_per_prototype.max(14)
    };
    let leaves_per_shoot = (total_leaves as f32 / shoots.len() as f32).ceil() as usize;

    for (sh_idx, (pts, lscale)) in shoots.iter().enumerate() {
        let local_az0 = rng.range(0.0, TAU);
        for li in 0..leaves_per_shoot {
            let t = if f.leaf_shape == LeafShape::PineNeedleFascicle {
                // Authentic Scots Pine dense pom-pom fascicle tufts strictly on distal 42% of shoot!
                (0.58 + 0.42 * (li as f32 / leaves_per_shoot.max(1) as f32) + rng.range(-0.012, 0.012))
                    .clamp(0.56, 1.0)
            } else if f.leaf_shape == LeafShape::SpruceNeedleSpray {
                (0.08 + 0.92 * (li as f32 / leaves_per_shoot.max(1) as f32) + rng.range(-0.025, 0.025))
                    .clamp(0.04, 1.0)
            } else if is_conifer {
                (0.18 + 0.82 * (li as f32 / leaves_per_shoot.max(1) as f32) + rng.range(-0.04, 0.04))
                    .clamp(0.08, 1.0)
            } else {
                (0.22 + 0.78 * (li as f32 / leaves_per_shoot.max(1) as f32) + rng.range(-0.05, 0.05))
                    .clamp(0.12, 1.0)
            };
            let pos = sample_poly(pts, t);
            let az = local_az0 + li as f32 * golden + rng.range(-0.30, 0.30);

            // Rich per-leaf hue/value variation (esp. vivid autumn russet/copper/gold/olive senescence!)
            let v_jit = rng.range(0.72, 1.24);
            let tint = if season == Season::Autumn && f.deciduous {
                if leaf_base.x > leaf_base.y * 2.0 {
                    // Rich multi-tone autumn Japanese Maple (deep burgundy, crimson, burnt copper, warm amber, russet-olive!)
                    let s_pick = rng.next_f32();
                    if s_pick < 0.30 {
                        Vec3::new(0.28, 0.035, 0.030) * v_jit
                    } else if s_pick < 0.56 {
                        (leaf_base * 0.88) * v_jit
                    } else if s_pick < 0.78 {
                        Vec3::new(0.52, 0.16, 0.04) * v_jit
                    } else if s_pick < 0.92 {
                        Vec3::new(0.56, 0.28, 0.05) * v_jit
                    } else {
                        Vec3::new(0.22, 0.18, 0.06) * v_jit
                    }
                } else if f.leaf_shape == LeafShape::BirchSerrate {
                    // Luminous golden-yellow Betula pendula autumn canopy (not muddy olive-brown!)
                    let s_pick = rng.next_f32();
                    if s_pick < 0.42 {
                        Vec3::new(0.78, 0.62, 0.06) * v_jit
                    } else if s_pick < 0.80 {
                        Vec3::new(0.88, 0.74, 0.12) * v_jit
                    } else {
                        Vec3::new(0.62, 0.42, 0.05) * v_jit
                    }
                } else {
                    let s_pick = rng.next_f32();
                    if s_pick < 0.22 {
                        // Authentic English Oak russet-amber bronze (less maple-red!)
                        Vec3::new(0.40, 0.18, 0.045) * v_jit
                    } else if s_pick < 0.56 {
                        // Warm golden ochre
                        Vec3::new(0.50, 0.28, 0.055) * v_jit
                    } else if s_pick < 0.80 {
                        // Deep russet brown-bronze
                        Vec3::new(0.36, 0.20, 0.050) * v_jit
                    } else {
                        // Lingering olive-green oak patch
                        Vec3::new(0.16, 0.24, 0.060) * v_jit
                    }
                }
            } else if is_conifer && season == Season::Spring && t > 0.65 {
                // Fresh bright lime-emerald candle flush tips strictly in Spring across conifers!
                let flush = ((t - 0.65) / 0.35).clamp(0.0, 1.0);
                let spring_tip = Vec3::new(0.28, 0.50, 0.10) * v_jit;
                (leaf_base * v_jit).lerp(spring_tip, 0.52 + 0.44 * flush)
            } else if is_conifer && season == Season::Autumn {
                // Keep conifers genuinely evergreen in Autumn (subtle <8% warm tint only on oldest inner needles!)
                let warm_cast = if t < 0.35 { 0.07 } else { 0.0 };
                (leaf_base * v_jit).lerp(Vec3::new(0.24, 0.20, 0.06) * v_jit, warm_cast)
            } else if is_conifer && season == Season::Winter {
                // Authentic cold-season glaucous blue-green bronzing
                (leaf_base * v_jit * Vec3::new(0.78, 0.84, 0.92)).clamp(Vec3::splat(0.02), Vec3::ONE)
            } else {
                let warm_jit = rng.range(-0.05, 0.07);
                Vec3::new(
                    (leaf_base.x * v_jit + warm_jit).clamp(0.02, 1.0),
                    (leaf_base.y * v_jit).clamp(0.02, 1.0),
                    (leaf_base.z * v_jit - warm_jit * 0.4).clamp(0.02, 1.0),
                )
            };

            let leaf_len = f.leaf_length * lscale * rng.range(0.84, 1.18);
            let leaf_wid = f.leaf_width * lscale * rng.range(0.84, 1.18);
            let mut leaf = build_opaque_leaf(
                f.leaf_shape,
                leaf_len,
                leaf_wid,
                rng.range(0.06, 0.24),
                rng.range(0.18, 0.42),
                tint,
                draft,
            );

            // Authentic species phyllotaxis (opposite decussate pairs, alternate cascading willow, outward offset!)
            let (az_eff, pitch, roll, attach_pos) = match f.leaf_shape {
                LeafShape::OliveNarrow | LeafShape::MaplePalmate => {
                    let pair_idx = li / 2;
                    let side = if li % 2 == 0 { -1.0 } else { 1.0 };
                    let a = local_az0 + (pair_idx as f32 * std::f32::consts::FRAC_PI_2) + if side < 0.0 { std::f32::consts::PI } else { 0.0 };
                    let r_twig = if sh_idx == 0 { twig_r0 + (twig_r1 - twig_r0) * t } else { twig_r0 * 0.58 + (twig_r1 * 0.90 - twig_r0 * 0.58) * t };
                    let out_off = Vec3::new(a.sin(), 0.0, a.cos()) * (r_twig * 0.72);
                    (a, rng.range(-0.24, 0.16), rng.range(-0.18, 0.18), pos + out_off)
                }
                LeafShape::WillowLanceolate => {
                    // Strongly parallel gravity-draped Salix whips (zero pickup-sticks tangle!)
                    let side = if li % 2 == 0 { -1.0 } else { 1.0 };
                    let a = side * 0.14 + rng.range(-0.08, 0.08);
                    let r_twig = if sh_idx == 0 { twig_r0 + (twig_r1 - twig_r0) * t } else { twig_r0 * 0.58 + (twig_r1 * 0.90 - twig_r0 * 0.58) * t };
                    let out_off = Vec3::new(a.sin(), 0.0, a.cos()) * (r_twig * 0.72);
                    (a, rng.range(1.12, 1.38), rng.range(-0.06, 0.06), pos + out_off)
                }
                LeafShape::OakLobed | LeafShape::BirchSerrate => {
                    let r_twig = if sh_idx == 0 { twig_r0 + (twig_r1 - twig_r0) * t } else { twig_r0 * 0.58 + (twig_r1 * 0.90 - twig_r0 * 0.58) * t };
                    let out_off = Vec3::new(az.sin(), 0.0, az.cos()) * (r_twig * 0.70);
                    (az, rng.range(-0.32, 0.28), rng.range(-0.26, 0.26), pos + out_off)
                }
                LeafShape::PineNeedleFascicle => (az, rng.range(-0.55, -0.22), rng.range(-0.22, 0.22), pos),
                LeafShape::CypressScale => (az, rng.range(-0.35, -0.05), rng.range(-0.20, 0.20), pos),
                _ if is_conifer => (az, rng.range(-0.55, 0.25), rng.range(-0.35, 0.35), pos),
                _ => (az, rng.range(-0.42, 0.38), rng.range(-0.35, 0.35), pos),
            };
            let rot = Quat::from_rotation_y(az_eff)
                * Quat::from_rotation_x(pitch)
                * Quat::from_rotation_z(roll);
            let mat = Mat4::from_rotation_translation(rot, attach_pos);
            transform_mesh(&mut leaf, mat);
            foliage.append(&leaf);
        }

        // Always cap conifer shoot tips with a terminal needle fascicle pair (ZERO flat-cut orange stubs!)
        if is_conifer {
            let tip_p = *pts.last().unwrap_or(&Vec3::ZERO);
            let tip_base = if season == Season::Spring && f.leaf_shape == LeafShape::SpruceNeedleSpray {
                Vec3::new(0.22, 0.40, 0.09)
            } else {
                leaf_base
            };
            for side_k in 0..2 {
                let mut tleaf = build_opaque_leaf(
                    f.leaf_shape,
                    f.leaf_length * lscale * 0.92,
                    f.leaf_width * lscale * 0.92,
                    0.08,
                    0.18,
                    tip_base * rng.range(0.84, 1.18),
                    draft,
                );
                let trot = Quat::from_rotation_y(local_az0 + side_k as f32 * std::f32::consts::PI)
                    * Quat::from_rotation_x(-0.35);
                transform_mesh(&mut tleaf, Mat4::from_rotation_translation(trot, tip_p));
                foliage.append(&tleaf);
            }
        }

        // Oak acorns & cupules on sunlit outer twigs in Summer/Autumn (subtle botanical authenticity!)
        if f.leaf_shape == LeafShape::OakLobed
            && sh_idx == 0
            && spec.light_exposure > 0.42
            && matches!(season, Season::Summer | Season::Autumn)
            && rng.chance(0.45)
        {
            let anchor = sample_poly(pts, rng.range(0.65, 0.90));
            let nut_col = if season == Season::Autumn {
                Vec3::new(0.36, 0.21, 0.07)
            } else {
                Vec3::new(0.26, 0.30, 0.09)
            };
            let cup_col = Vec3::new(0.20, 0.14, 0.08);
            let ap = anchor - Vec3::Y * 0.022;
            add_micro_tube(&mut wood, &[anchor, ap], 0.0022, 0.0018, bark_col * 0.85, 3);
            let mut acorn = build_cone(0.028, 0.011, nut_col, false);
            let mut cap = build_cone(0.011, 0.0125, cup_col, false);
            transform_mesh(&mut cap, Mat4::from_translation(Vec3::new(0.0, 0.004, 0.0)));
            acorn.append(&cap);
            transform_mesh(&mut acorn, Mat4::from_rotation_translation(Quat::from_rotation_y(rng.range(0.0, TAU)), ap));
            accent.append(&acorn);
        }

        // Species-distinct scaled woody conifer cones hanging cleanly from SUNLIT OUTER twigs w/ peduncle!
        let cone_prob = if f.leaf_shape == LeafShape::SpruceNeedleSpray { f.cone_chance * 0.65 } else { f.cone_chance * 0.62 };
        if is_conifer && sh_idx == 0 && spec.light_exposure > 0.38 && f.cone_chance > 0.0 && rng.chance(cone_prob) {
            let is_spruce = f.leaf_shape == LeafShape::SpruceNeedleSpray;
            let (clen, crad, ccol) = if is_spruce {
                (0.088 * rng.range(0.85, 1.15), 0.017 * rng.range(0.88, 1.10), Vec3::new(0.17, 0.08, 0.04))
            } else {
                (0.062 * rng.range(0.82, 1.15), 0.025 * rng.range(0.85, 1.12), Vec3::new(0.14, 0.09, 0.05))
            };
            let attach_p = sample_poly(pts, rng.range(0.70, 0.92));
            let ped_drop = if is_spruce { 0.015 } else { 0.030 };
            let cp = attach_p - Vec3::Y * ped_drop;
            add_micro_tube(&mut wood, &[attach_p, cp], 0.0036, 0.0024, bark_col * 0.78, 4);
            let mut cone = build_cone(clen, crad, ccol, is_spruce);
            let crot = Quat::from_rotation_y(rng.range(0.0, TAU))
                * Quat::from_rotation_x(if is_spruce { std::f32::consts::PI - 0.12 } else { 2.35 });
            transform_mesh(&mut cone, Mat4::from_rotation_translation(crot, cp));
            accent.append(&cone);
        } else if !is_conifer && sh_idx == 0 {
            if let Some(ac) = recipe.accent_color {
                let fcol = Vec3::from_array(ac);
                let blossom_count = if recipe.solver == sylva_core::GrowthSolver::Vine { 14 } else { 7 };
                let is_raceme = recipe.solver == sylva_core::GrowthSolver::Vine;
                let anchor = sample_poly(pts, rng.range(0.55, 0.95));
                for bi in 0..blossom_count {
                    let bfrac = bi as f32 / blossom_count.max(1) as f32;
                    let bp = if is_raceme {
                        anchor - Vec3::Y * (bfrac * 0.48) + Vec3::new(rng.signed() * 0.05, 0.0, rng.signed() * 0.05)
                    } else {
                        anchor + rng.unit_vec3() * rng.range(0.03, 0.10)
                    };
                    let mut pmesh = build_opaque_leaf(
                        LeafShape::RhododendronOblong,
                        if is_raceme { 0.055 } else { 0.068 },
                        if is_raceme { 0.040 } else { 0.052 },
                        0.28,
                        0.32,
                        fcol * rng.range(0.82, 1.18),
                        draft,
                    );
                    let rot = Quat::from_rotation_y(bi as f32 * 2.399) * Quat::from_rotation_x(if is_raceme { 0.95 } else { -0.45 });
                    transform_mesh(&mut pmesh, Mat4::from_rotation_translation(rot, bp));
                    accent.append(&pmesh);
                }
            }
        }
    }

    PrototypeMesh {
        name: spec.name.clone(),
        wood,
        foliage,
        accent,
    }
}

fn build_twig_curve(start: Vec3, dir: Vec3, len: f32, droop: f32, steps: usize, rng: &mut LineageRng) -> Vec<Vec3> {
    let steps = steps.max(3);
    let dl = len / (steps - 1) as f32;
    let mut pts = Vec::with_capacity(steps);
    let mut p = start;
    let mut d = dir.normalize_or(Vec3::Y);
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        pts.push(p);
        d = (d + rng.unit_vec3() * 0.11 - Vec3::Y * (droop * t * 0.42)).normalize();
        p += d * dl;
    }
    // 2-pass gentle Laplacian smoothing eliminates sharp polyline twig kinks!
    for _ in 0..2 {
        let prev = pts.clone();
        for i in 1..(steps - 1) {
            pts[i] = prev[i - 1] * 0.25 + prev[i] * 0.50 + prev[i + 1] * 0.25;
        }
    }
    pts
}

fn sample_poly(pts: &[Vec3], t: f32) -> Vec3 {
    if pts.len() < 2 {
        return pts.first().copied().unwrap_or(Vec3::ZERO);
    }
    let u = t.clamp(0.0, 1.0) * (pts.len() - 1) as f32;
    let i = (u.floor() as usize).min(pts.len() - 2);
    pts[i].lerp(pts[i + 1], u - i as f32)
}

fn add_micro_tube(m: &mut MeshData, pts: &[Vec3], r0: f32, r1: f32, color: Vec3, sides: usize) {
    if pts.len() < 2 {
        return;
    }
    let sides = if r0 < 0.01 { sides.min(3) } else { sides }.max(3);
    let frames = compute_rmf_frames(pts, Vec3::Z);
    let base = m.positions.len();
    let stride = sides + 1;
    let r_avg = ((r0 + r1) * 0.5).max(0.002);
    let v_scale = 1.0 / (TAU * r_avg).max(0.42);
    let mut acc_len = 0.0f32;
    for (ri, &p) in pts.iter().enumerate() {
        if ri > 0 {
            acc_len += (p - pts[ri - 1]).length();
        }
        let t = ri as f32 / (pts.len() - 1).max(1) as f32;
        let r = r0 + (r1 - r0) * t;
        let (_tan, rv, sv) = frames[ri];
        let v_uv = acc_len * v_scale;
        for si in 0..=sides {
            let a = (si as f32 / sides as f32) * TAU;
            let n = (rv * a.cos() + sv * a.sin()).normalize_or(Vec3::X);
            m.positions.push(p + n * r);
            m.normals.push(n);
            m.uvs.push(Vec2::new(si as f32 / sides as f32, v_uv));
            m.colors.push(color);
            m.wind_weights.push(0.55 + 0.45 * t);
            m.mat_ids.push(0);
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
    // Watertight base & tip center-pole caps (0 open edges on Twig_XX/Wood!)
    let b_center = m.positions.len() as u32;
    let b_n = -frames[0].0;
    m.positions.push(pts[0]);
    m.normals.push(b_n);
    m.uvs.push(Vec2::new(0.5, 0.0));
    m.colors.push(color * 0.8);
    m.wind_weights.push(0.55);
    m.mat_ids.push(0);
    for si in 0..sides {
        let a = (base + si) as u32;
        let b = (base + si + 1) as u32;
        m.indices.extend_from_slice(&[b_center, b, a]);
    }
    let last_ri = pts.len() - 1;
    let t_center = m.positions.len() as u32;
    let t_n = frames[last_ri].0;
    m.positions.push(pts[last_ri]);
    m.normals.push(t_n);
    m.uvs.push(Vec2::new(0.5, 1.0));
    m.colors.push(color * 0.85);
    m.wind_weights.push(1.0);
    m.mat_ids.push(0);
    let top_ring = base + last_ri * stride;
    for si in 0..sides {
        let a = (top_ring + si) as u32;
        let b = (top_ring + si + 1) as u32;
        m.indices.extend_from_slice(&[t_center, a, b]);
    }
}
