//! Finds the builder for a plant that is not grown as a tree, and gives what it makes a skeleton and textures.

use crate::bark_mesh::compute_rmf_frames;
use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::TAU;
use sylva_core::{GeneratedAsset, GrowthSolver, MeshData, PlantGraph, PrototypeMesh, Season, SpeciesRecipe};

pub fn is_specialized(solver: GrowthSolver) -> bool {
    !matches!(
        solver,
        GrowthSolver::PalubickiSelfOrg | GrowthSolver::ConiferWhorled | GrowthSolver::Excurrent | GrowthSolver::Decurrent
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
        _ if recipe.nodes.is_some() => crate::nodes::build(recipe, seed, age, season, draft),
        _ if recipe.forb.is_some() => crate::forb::build(recipe, seed, age, season, draft),
        _ if recipe.assembly.is_some() => crate::assembly::build(recipe, seed, age, season, draft),
        _ if recipe.herb.is_some() => crate::herb::build(recipe, seed, age, season, draft),
        (GrowthSolver::Vine, _) => crate::vines::build(recipe, seed, age, season, draft),
        (GrowthSolver::Shrub, _) => crate::shrub::build(recipe, seed, age, season, draft),
        (GrowthSolver::Fern, _) if recipe.fern.is_some() => crate::fronds::build(recipe, seed, age, season, draft),
        (GrowthSolver::Fungi, Some("cushion")) => crate::cushion::build(recipe, seed, age, season, draft),
        (GrowthSolver::Fungi, Some("funnel")) => crate::funnel::build(recipe, seed, age, season, draft),
        (GrowthSolver::Grass, Some("cane")) => crate::cane::build(recipe, seed, age, season, draft),
        (GrowthSolver::Grass, Some("tussock")) => crate::tussock::build(recipe, seed, age, season, draft),
        _ if recipe.rosette.is_some() => crate::rosette::build(recipe, seed, age, season, draft),
        (GrowthSolver::Palm, _) => crate::palm::build(recipe, seed, age, season, draft),
        (GrowthSolver::Fern, Some("rosette")) => crate::fern::build(recipe, seed, age, season, draft),
        (GrowthSolver::Succulent, Some("saguaro")) => crate::cactus::build(recipe, seed, age, season, draft),
        (GrowthSolver::Fungi, Some("amanita")) => crate::mushroom::build(recipe, seed, age, draft),
        (GrowthSolver::Grass, Some("meadow")) => crate::grass::build(recipe, seed, age, season, draft),
        // `SpeciesRecipe::from_toml` refuses such recipes.
        _ => panic!("{}: {}", recipe.id, recipe.unbuildable().unwrap_or_default()),
    }
}

// ============================================================================
// Geometry Primitives
// ============================================================================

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
    let around = |ri: usize, si: usize| {
        let (a, (_, rv, sv)) = (si as f32 / sides as f32 * TAU, frames[ri]);
        (rv * a.cos() + sv * a.sin()).normalize_or(Vec3::X)
    };
    let mut loops: Vec<Vec3> = (0..pts.len() * sides).map(|j| pts[j / sides] + around(j / sides, j % sides) * rads[j / sides]).collect();
    crate::parts::uncross(&mut loops, pts);
    let mut acc_v = 0.0f32;
    for ri in 0..pts.len() {
        let r = rads[ri];
        if ri > 0 {
            let ds = (pts[ri] - pts[ri - 1]).length();
            acc_v += ds / (TAU * r).max(0.24);
        }
        let t = ri as f32 / (pts.len() - 1).max(1) as f32;
        let col = c0.lerp(c1, t);
        let v_uv = acc_v.max(t * 0.6);
        for si in 0..=sides {
            m.positions.push(loops[ri * sides + si % sides]);
            m.normals.push(around(ri, si));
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

pub fn build_specialized_asset(
    recipe: &SpeciesRecipe,
    seed: u64,
    season: Season,
    draft: bool,
    texture_res: u32,
) -> GeneratedAsset {
    let t0 = std::time::Instant::now();
    let (mut graph, mut skeleton_mesh, mut prototypes) = build_specialized(recipe, seed, recipe.age, season, draft);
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
    crate::state::strip(&mut graph, &mut prototypes, recipe);
    let wind = crate::carry::table(&graph, &mut prototypes);
    crate::carry::body(&mut skeleton_mesh, &wind, &mut graph);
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
    let mut textures = crate::textures::bake_textures(recipe, season, seed, tex_res);
    crate::nodes::textures(recipe, seed, season, tex_res, &mut textures, &mut skeleton_mesh);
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
        wind,
    }
}
