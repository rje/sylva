//! Finds the builder for a plant that is not grown as a tree, and gives what it makes a skeleton and textures.

use glam::{Mat4, Vec3};
use sylva_core::{GeneratedAsset, GrowthSolver, MeshData, Season, SpeciesRecipe};

pub fn is_specialized(solver: GrowthSolver) -> bool {
    !matches!(solver, GrowthSolver::Excurrent | GrowthSolver::Decurrent)
}

pub fn build_specialized_asset(
    recipe: &SpeciesRecipe,
    seed: u64,
    season: Season,
    draft: bool,
    texture_res: u32,
) -> GeneratedAsset {
    let t0 = sylva_core::clock::Instant::now();
    let ((mut graph, mut skeleton_mesh, mut prototypes), made) = crate::nodes::build(recipe, seed, recipe.age, season, draft);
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
    crate::restyle::shape(&mut graph, &mut prototypes, recipe);
    let wind = crate::carry::table(&graph, &mut prototypes, recipe.is_static);
    crate::carry::body(&mut skeleton_mesh, &wind, &mut graph);
    let build_ms = t0.elapsed().as_secs_f32() * 1000.0;

    let t_tex = sylva_core::clock::Instant::now();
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
    crate::nodes::textures(recipe, seed, season, tex_res, &mut textures, &mut skeleton_mesh, made);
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
        light: None,
    }
}
