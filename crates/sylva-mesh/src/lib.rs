pub mod bark_mesh;
pub mod boughs;
pub mod cards;
mod assembly;
mod carry;
pub mod collar_sdf;
mod cactus;
mod fern;
mod grass;
mod mushroom;
mod parts;
mod vines;
mod herb;
mod forb;
mod shrub;
mod fronds;
mod cushion;
mod funnel;
mod cane;
mod tussock;
mod rosette;
mod palm;
mod nodes;
pub mod families;
pub mod impostor;
pub mod leaf_mesh;
mod leaf_compound;
mod leaf_outline;
pub mod lod;
pub mod noise;
pub mod prototypes;
pub mod light;
pub mod raster;
mod simplify;
mod skin;
#[cfg(test)]
mod rays;
mod regions;
mod crown;
pub mod visible;
mod shadow;
mod sky;
mod state;
pub mod surfaces;
pub mod textures;
mod twigs;
mod patch;
mod peel;
mod knees;
mod wrap;

use rayon::prelude::*;
use std::time::Instant;
use sylva_core::{
    BuildTimingsMs, GeneratedAsset, PlantGraph, Season, SpeciesRecipe,
};

/// Build options distinguishing fast interactive Draft builds from full Nanite Hero builds.
#[derive(Clone, Copy, Debug)]
pub struct MeshOptions {
    /// Draft mode reduces bark ring segments, skips heavy displacement, and uses smaller textures.
    pub draft: bool,
    /// Texture resolution for procedural bark & leaf PBR maps.
    pub texture_res: u32,
    /// Bake the LOD chain, card atlas and impostor. Costs seconds, so previews leave it off.
    pub lods: bool,
    /// Whether the LOD chain comes with an impostor; `None` leaves it to the recipe and the plant's height. It takes a third of the time.
    pub impostor: Option<bool>,
}

impl MeshOptions {
    pub const HERO: Self = Self {
        draft: false,
        texture_res: 512,
        lods: true,
        impostor: Some(true),
    };
    pub const DRAFT: Self = Self {
        draft: true,
        texture_res: 128,
        lods: false,
        impostor: Some(true),
    };

    pub fn hero_with_tex(texture_res: u32) -> Self {
        Self {
            draft: false,
            texture_res: texture_res.clamp(128, 8192),
            lods: true,
            impostor: Some(true),
        }
    }

    /// Same geometry and textures without the LOD / impostor bake.
    pub fn without_lods(self) -> Self {
        Self { lods: false, ..self }
    }
}

/// Drop out-of-bounds, duplicate-index, or zero-area degenerate triangles (`area < 5e-9 m²`).
pub fn morton_sort_triangles(mesh: &mut sylva_core::MeshData) {
    let tri_n = mesh.indices.len() / 3;
    if tri_n < 2 || mesh.positions.is_empty() {
        return;
    }
    let (mut bmin, mut bmax) = (glam::Vec3::splat(f32::INFINITY), glam::Vec3::splat(f32::NEG_INFINITY));
    for &p in &mesh.positions {
        if p.is_finite() {
            bmin = bmin.min(p);
            bmax = bmax.max(p);
        }
    }
    let inv = 1.0 / (bmax - bmin).max(glam::Vec3::splat(1e-4));
    let spread = |mut v: u32| -> u32 {
        v = (v.min(1023)) & 0x03ff;
        v = (v | (v << 16)) & 0x0300_00ff;
        v = (v | (v << 8)) & 0x0300_f00f;
        v = (v | (v << 4)) & 0x030c_30c3;
        v = (v | (v << 2)) & 0x0924_9249;
        v
    };
    let mut order: Vec<(u32, u32)> = Vec::with_capacity(tri_n);
    for ti in 0..tri_n {
        let i0 = mesh.indices[ti * 3] as usize;
        let i1 = mesh.indices[ti * 3 + 1] as usize;
        let i2 = mesh.indices[ti * 3 + 2] as usize;
        let c = (mesh.positions[i0] + mesh.positions[i1] + mesh.positions[i2]) * (1.0 / 3.0);
        let n = ((c - bmin) * inv * 1023.0).clamp(glam::Vec3::ZERO, glam::Vec3::splat(1023.0));
        let code = spread(n.x as u32) | (spread(n.y as u32) << 1) | (spread(n.z as u32) << 2);
        order.push((code, ti as u32));
    }
    order.sort_unstable();
    let old_idx = std::mem::take(&mut mesh.indices);
    let mut new_idx = Vec::with_capacity(old_idx.len());
    for (_, ti) in order {
        let b = ti as usize * 3;
        new_idx.push(old_idx[b]);
        new_idx.push(old_idx[b + 1]);
        new_idx.push(old_idx[b + 2]);
    }
    mesh.indices = new_idx;
}

/// Drops broken triangles and turns the rest so that their winding agrees with their normals: engines cull
/// and light two-sided leaves by winding.
fn sanitize_tris(mesh: &mut sylva_core::MeshData) {
    drop_broken_tris(mesh, true);
}

/// Whether every edge has a triangle on each side that agree about the outside. Points at one place count as one.
fn is_closed(mesh: &sylva_core::MeshData) -> bool {
    let at = |i: u32| (mesh.positions[i as usize] * 2e4).round().as_i64vec3();
    let mut open: std::collections::HashMap<(glam::I64Vec3, glam::I64Vec3), i32> = std::collections::HashMap::new();
    for t in mesh.indices.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (at(t[k]), at(t[(k + 1) % 3]));
            if a != b {
                let forward = (a.x, a.y, a.z) < (b.x, b.y, b.z);
                *open.entry(if forward { (a, b) } else { (b, a) }).or_default() += if forward { 1 } else { -1 };
            }
        }
    }
    open.values().all(|n| *n == 0)
}

/// With `turn` off, winding stays as built: closed bark knows its outside, while its normals are blended at forks.
fn drop_broken_tris(mesh: &mut sylva_core::MeshData, turn: bool) {
    if mesh.indices.is_empty() {
        return;
    }
    let n_pos = mesh.positions.len();
    let mut clean = Vec::with_capacity(mesh.indices.len());
    for tri in mesh.indices.as_chunks::<3>().0 {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= n_pos || b >= n_pos || c >= n_pos || a == b || b == c || a == c {
            continue;
        }
        let p0 = mesh.positions[a];
        let p1 = mesh.positions[b];
        let p2 = mesh.positions[c];
        let face = (p1 - p0).cross(p2 - p0);
        // A sliver this thin has no direction worth lighting. Closed skins keep theirs, or they would leak, and so they do the
        // well-shaped faces of a very small end.
        let long = p0.distance_squared(p1).max(p1.distance_squared(p2)).max(p2.distance_squared(p0));
        let (sliver, tiny) = (face.length() < long * 1.2e-4, face.length_squared() < 1e-16);
        if (turn && (sliver || tiny)) || (sliver && tiny) || face.length_squared() < 1e-24 {
            continue;
        }
        // Normals around a thin end cap cancel out and say nothing about its winding, so that stays as built.
        let flip = turn && face.normalize().dot(mesh.normals[a] + mesh.normals[b] + mesh.normals[c]) < -1e-3;
        clean.extend_from_slice(&if flip { [tri[0], tri[2], tri[1]] } else { [tri[0], tri[1], tri[2]] });
    }
    mesh.indices = clean;
}

/// Complete meshing pass converting a `PlantGraph` into a `GeneratedAsset`.
pub fn mesh_plant(
    graph: PlantGraph,
    recipe: &SpeciesRecipe,
    season: Season,
    opts: MeshOptions,
    growth_ms: f32,
) -> GeneratedAsset {
    let season = recipe.state.season(season);
    let withered = state::recipe(recipe);
    let recipe = withered.as_ref().unwrap_or(recipe);
    // A sapling's shoots are shorter than its species' usual ones, with the same leaves.
    let young = (graph.youth > 0.0).then(|| {
        let mut r = recipe.clone();
        r.foliage.twig_length *= 1.0 - graph.youth;
        // Leaves counted per twig, not per metre, go down with its length.
        if recipe.solver == sylva_core::GrowthSolver::Decurrent && recipe.broadleaf.twig.is_none() {
            r.foliage.leaves_per_prototype = (recipe.foliage.leaves_per_prototype as f32 * (1.0 - graph.youth).powf(1.7)).ceil() as u32;
        }
        r
    });
    let recipe = young.as_ref().unwrap_or(recipe);
    let mut asset = if let Some(p) = &recipe.patch {
        patch::build(recipe, p, graph.species_seed, season, opts)
    } else if families::is_specialized(recipe.solver) {
        families::build_specialized_asset(recipe, graph.species_seed, season, opts.draft, opts.texture_res)
    } else {
        build_tree_asset(graph, recipe, season, opts, growth_ms)
    };
    if recipe.patch.is_none() {
        lod::apply_style_profile(&mut asset, recipe.style);
    }
    // Normals smoothed across a steep groove lean away from its walls, so a closed skin keeps the winding it was built with.
    let turn = families::is_specialized(recipe.solver) && !is_closed(&asset.skeleton_mesh);
    drop_broken_tris(&mut asset.skeleton_mesh, turn);
    for p in &mut asset.prototypes {
        for m in [&mut p.wood, &mut p.foliage, &mut p.accent] {
            sanitize_tris(m);
        }
    }
    if recipe.patch.is_none() {
        // They stand on their own, so the saw leaves them.
        let cut = recipe.state.is_cut();
        if !cut {
            knees::add(&mut asset, recipe, opts.draft);
            peel::add(&mut asset, recipe, opts.draft);
        }
        state::apply(&mut asset, recipe);
        if recipe.state == sylva_core::PlantState::Stump {
            knees::add(&mut asset, recipe, opts.draft);
        }
    }
    if opts.lods && !opts.draft {
        let t = std::time::Instant::now();
        let sky = sky::measure(&mut asset);
        let impostor = opts.impostor.unwrap_or_else(|| sylva_core::impostor_recommended(recipe, asset.drawn_height()));
        asset.lods = Some(lod::build_lod_set(&asset, Some(recipe), &sky, impostor));
        asset.timings.lods = t.elapsed().as_secs_f32() * 1000.0;
    }
    if !opts.draft && asset.skeleton_mesh.triangle_count() >= 64 {
        morton_sort_triangles(&mut asset.skeleton_mesh);
    }
    sanitize_tris(&mut asset.proxy_mesh);
    sanitize_tris(&mut asset.debris_mesh);
    if let Some(lods) = &mut asset.lods {
        for lvl in &mut lods.levels {
            sanitize_tris(&mut lvl.mesh);
        }
        sanitize_tris(&mut lods.impostor_mesh);
    }
    asset
}

fn build_tree_asset(
    mut graph: PlantGraph,
    recipe: &SpeciesRecipe,
    season: Season,
    opts: MeshOptions,
    growth_ms: f32,
) -> GeneratedAsset {
    let t_total = Instant::now();

    let t_proto = Instant::now();
    let mut prototypes: Vec<_> = graph
        .prototypes
        .par_iter()
        .map(|spec| match recipe.solver {
            sylva_core::GrowthSolver::Excurrent | sylva_core::GrowthSolver::Decurrent if recipe.foliage.leaf_shape == sylva_core::LeafShape::PineNeedleFascicle => {
                twigs::conifers::tufted(spec, recipe, season, opts.draft)
            }
            sylva_core::GrowthSolver::Excurrent | sylva_core::GrowthSolver::Decurrent if recipe.foliage.leaf_shape == sylva_core::LeafShape::CypressScale => {
                twigs::conifers::scaled(spec, recipe, season, opts.draft)
            }
            sylva_core::GrowthSolver::Excurrent => twigs::needled(spec, recipe, season, opts.draft),
            sylva_core::GrowthSolver::Decurrent if recipe.foliage.leaf_shape == sylva_core::LeafShape::SpruceNeedleSpray => {
                twigs::needled(spec, recipe, season, opts.draft)
            }
            sylva_core::GrowthSolver::Decurrent => match &recipe.broadleaf.twig {
                _ if let sylva_core::TwigKind::Pendant(kind) = spec.kind => twigs::along::pendant(kind as usize, spec, recipe, season, opts.draft),
                Some(form) => twigs::along::leafy(form, spec, recipe, season, opts.draft),
                None => twigs::leafy(spec, recipe, season, opts.draft),
            },
            _ => prototypes::build_twig_prototype(spec, recipe, season, opts.draft),
        })
        .collect();
    state::strip(&mut graph, &mut prototypes, recipe);
    // How far a limb bends depends on the leaves it carries.
    let wind = carry::table(&graph, &mut prototypes);
    let proto_ms = t_proto.elapsed().as_secs_f32() * 1000.0;

    let t_bark = Instant::now();
    let skeleton_mesh = bark_mesh::build_skeleton_mesh(&graph, recipe, &wind, opts.draft);
    let proxy_mesh = bark_mesh::build_proxy_mesh(&graph, recipe);
    let bark_ms = t_bark.elapsed().as_secs_f32() * 1000.0;

    let t_tex = Instant::now();
    let textures = textures::bake_textures(recipe, season, graph.species_seed, opts.texture_res);
    let tex_ms = t_tex.elapsed().as_secs_f32() * 1000.0;

    let bark_tint = glam::Vec3::from_array(recipe.bark.base_color);
    let bark_upper_tint = glam::Vec3::from_array(recipe.bark.upper_color);
    let leaf_tint = recipe.foliage.color_for_season(season);
    let leaf_sss_tint = match season {
        Season::Autumn if recipe.foliage.deciduous => {
            if leaf_tint.x > leaf_tint.y * 2.0 {
                glam::Vec3::from_array(recipe.foliage.sss_color)
            } else {
                glam::Vec3::new(0.95, 0.45, 0.12)
            }
        }
        Season::Spring if recipe.foliage.deciduous => glam::Vec3::new(0.62, 0.88, 0.25),
        _ => glam::Vec3::from_array(recipe.foliage.sss_color),
    };

    let total = growth_ms + t_total.elapsed().as_secs_f32() * 1000.0;

    // Populate fallen severed twig debris when PrunePlane has `emit_debris = true` (even in Draft!)
    let emit_debris = recipe.edits.iter().any(|e| matches!(e, sylva_core::EditOp::PrunePlane { emit_debris: true, .. }));
    let debris_mesh = if emit_debris {
        build_tree_pruning_debris(&graph, recipe)
    } else {
        sylva_core::MeshData::default()
    };

    GeneratedAsset {
        species_id: recipe.id.clone(),
        display_name: recipe.display_name.clone(),
        seed: graph.species_seed,
        season,
        graph,
        skeleton_mesh,
        proxy_mesh,
        prototypes,
        textures,
        bark_tint,
        bark_upper_tint,
        leaf_tint,
        leaf_sss_tint,
        bark_roughness: recipe.bark.roughness,
        leaf_roughness: recipe.foliage.roughness,
        timings: BuildTimingsMs {
            lods: 0.0,
            growth: growth_ms,
            pipe_model: 0.0,
            bark_mesh: bark_ms,
            prototypes: proto_ms,
            textures: tex_ms,
            total,
        },
        debris_mesh,
        lods: None,
        wind,
    }
}

fn build_tree_pruning_debris(graph: &PlantGraph, recipe: &SpeciesRecipe) -> sylva_core::MeshData {
    use glam::{Vec2, Vec3};
    let mut m = sylva_core::MeshData::default();
    let mut rng = sylva_core::LineageRng::new(graph.species_seed ^ 0xDEB1_5123);
    let drip_r = (recipe.growth.crown_radius * 0.72).max(1.2);
    let col = Vec3::from_array(recipe.bark.upper_color) * 0.85;
    for i in 0..14 {
        let a = i as f32 * 2.399 + rng.range(-0.2, 0.2);
        let d = rng.range(drip_r * 0.45, drip_r * 1.05);
        let p0 = Vec3::new(a.cos() * d, rng.range(0.02, 0.04), a.sin() * d);
        let yaw = rng.range(0.0, std::f32::consts::TAU);
        let dir = Vec3::new(yaw.cos(), rng.range(0.0, 0.05), yaw.sin()).normalize();
        let len = rng.range(0.35, 0.85);
        let p1 = p0 + dir * len;
        let side = Vec3::new(-dir.z, 0.0, dir.x);
        let r = rng.range(0.010, 0.022);
        let b = m.positions.len() as u32;
        for (pt, rr) in [(p0, r), (p1, r * 0.55)] {
            for k in 0..4 {
                let ang = k as f32 * (std::f32::consts::TAU / 4.0);
                let n = (side * ang.cos() + Vec3::Y * ang.sin()).normalize();
                m.positions.push(pt + n * rr);
                m.normals.push(n);
                m.uvs.push(Vec2::new(k as f32 / 4.0, if pt == p0 { 0.0 } else { 1.0 }));
                m.colors.push(col);
                m.wind_weights.push(0.0);
                m.mat_ids.push(0);
            }
        }
        for k in 0..4u32 {
            let kn = (k + 1) % 4;
            m.indices.extend_from_slice(&[b + k, b + kn, b + 4 + kn, b + k, b + 4 + kn, b + 4 + k]);
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    /// The end of a very thin twig has well-shaped faces a tenth of a millimetre across.
    #[test]
    fn a_closed_skin_keeps_its_smallest_faces() {
        let mut m = sylva_core::MeshData::default();
        let r = 0.00008;
        let ends = [glam::Vec3::ZERO, glam::Vec3::Y * 0.0101];
        let point = |i: usize, k: usize| glam::Vec3::new((k as f32 * 1.2566).cos() * r, i as f32 * 0.01, (k as f32 * 1.2566).sin() * r);
        crate::parts::shell(&mut m, 2, 5, ends, 0, point, |_, _| glam::Vec3::ONE, |_, _| glam::Vec2::ZERO, |_| 0.0);
        assert!(is_closed(&m));
        drop_broken_tris(&mut m, false);
        assert!(is_closed(&m));
    }

    #[test]
    fn rmf_frames_are_orthonormal() {
        let pts = vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.3, 1.0, 0.1),
            Vec3::new(-0.2, 2.0, 0.4),
            Vec3::new(0.1, 3.0, -0.2),
        ];
        let frames = bark_mesh::compute_rmf_frames(&pts, Vec3::Z);
        assert_eq!(frames.len(), pts.len());
        for (t, r, s) in frames {
            assert!((t.length() - 1.0).abs() < 1e-4);
            assert!((r.length() - 1.0).abs() < 1e-4);
            assert!((s.length() - 1.0).abs() < 1e-4);
            assert!(t.dot(r).abs() < 1e-4);
            assert!(t.dot(s).abs() < 1e-4);
            assert!(r.dot(s).abs() < 1e-4);
        }
    }

    #[test]
    fn all_leaf_shapes_have_zero_degenerate_triangles() {
        use sylva_core::LeafShape;
        let shapes = [
            LeafShape::OakLobed,
            LeafShape::BirchSerrate,
            LeafShape::WillowLanceolate,
            LeafShape::PineNeedleFascicle,
            LeafShape::SpruceNeedleSpray,
            LeafShape::MaplePalmate,
            LeafShape::OliveNarrow,
            LeafShape::CypressScale,
            LeafShape::IvyLobed,
            LeafShape::RhododendronOblong,
            LeafShape::BuxusOval,
        ];
        for draft in [false, true] {
            for shape in shapes {
                let m = leaf_mesh::build_opaque_leaf(shape, 0.14, 0.09, 0.16, 0.28, Vec3::ONE, draft);
                let mut degen = 0usize;
                for tri in m.indices.as_chunks::<3>().0 {
                    let p0 = m.positions[tri[0] as usize];
                    let p1 = m.positions[tri[1] as usize];
                    let p2 = m.positions[tri[2] as usize];
                    if (p1 - p0).cross(p2 - p0).length_squared() <= 1e-12 {
                        degen += 1;
                    }
                }
                assert_eq!(degen, 0, "LeafShape::{shape:?} (draft={draft}) emitted {degen} degenerate triangles");
            }
        }
    }

    #[test]
    fn opaque_leaves_have_valid_normals() {
        for shape in [
            sylva_core::LeafShape::OakLobed,
            sylva_core::LeafShape::BirchSerrate,
            sylva_core::LeafShape::WillowLanceolate,
            sylva_core::LeafShape::PineNeedleFascicle,
            sylva_core::LeafShape::SpruceNeedleSpray,
        ] {
            let m = leaf_mesh::build_opaque_leaf(shape, 0.14, 0.08, 0.15, 0.3, Vec3::ONE, false);
            assert!(!m.is_empty());
            for n in &m.normals {
                assert!(n.is_finite());
            }
            for &id in &m.mat_ids {
                assert_eq!(id, 1);
            }
        }
    }

    #[test]
    fn lod_solver_converges_monotonically() {
        let mut graph = PlantGraph {
            bounds_min: Vec3::new(-3.0, 0.0, -3.0),
            bounds_max: Vec3::new(3.0, 8.0, 3.0),
            ..Default::default()
        };
        let tri = leaf_mesh::build_opaque_leaf(
            sylva_core::LeafShape::OakLobed, 0.14, 0.09, 0.15, 0.3, Vec3::ONE, false,
        );
        let mut skel = tri.clone();
        for _ in 0..8 {
            skel.append(&tri);
        }
        graph.prototypes.push(sylva_core::PrototypeSpec {
            kind: Default::default(),
            id: sylva_core::ProtoId(0),
            name: "Twig_00".into(),
            light_exposure: 1.0,
            vigor: 1.0,
            droop: 0.1,
            seed: 7,
        });
        for i in 0..80u32 {
            let t = i as f32 / 79.0;
            graph.organs.push(
                sylva_core::LineageId::root(i as u64 + 1),
                sylva_core::ProtoId(0),
                sylva_core::BranchId(0),
                t,
                Vec3::new((i as f32).cos(), 2.0 + t * 5.0, (i as f32).sin()),
                glam::Quat::IDENTITY,
                Vec3::ONE,
                1.0,
                0.5,
                0.0,
                t,
                sylva_core::BoneId::INVALID,
            );
        }
        let img = sylva_core::ImageBuf::new(2, 2);
        let mut asset = GeneratedAsset {
            species_id: "lod_test".into(),
            display_name: "LOD Test".into(),
            seed: 1,
            season: Season::Summer,
            graph,
            skeleton_mesh: skel.clone(),
            proxy_mesh: tri.clone(),
            prototypes: vec![sylva_core::PrototypeMesh {
                name: "Twig_00".into(),
                wood: sylva_core::MeshData::default(),
                foliage: skel,
                accent: sylva_core::MeshData::default(),
                stem: None,
            }],
            textures: sylva_core::TextureSet {
                bark_albedo: img.clone(),
                bark_normal: img.clone(),
                bark_orm: img.clone(),
                bark_height: img.clone(),
                leaf_albedo: img.clone(),
                leaf_normal: img.clone(),
                leaf_orm: img.clone(),
                leaf_sss: img.clone(),
                accent_albedo: img.clone(),
                accent_normal: img.clone(),
                accent_orm: img,
            },
            bark_tint: Vec3::ONE,
            bark_upper_tint: Vec3::ONE,
            leaf_tint: Vec3::ONE,
            leaf_sss_tint: Vec3::ONE,
            bark_roughness: 0.9,
            leaf_roughness: 0.45,
            timings: Default::default(),
            debris_mesh: sylva_core::MeshData::default(),
            lods: None,
            wind: Default::default(),
        };
        let sky = sky::measure(&mut asset);
        let lods = lod::build_lod_set(&asset, None, &sky, true);
        assert_eq!(lods.levels.len(), 4);
        assert!(!lods.impostor_mesh.is_empty());
        assert!(lods.impostor_atlas.is_some());
        for lvl in &lods.levels {
            assert!(
                lvl.mesh.triangle_count() <= lvl.target_tris,
                "{} exceeded budget: {} > {}",
                lvl.name,
                lvl.mesh.triangle_count(),
                lvl.target_tris
            );
        }
        for w in lods.levels.windows(2) {
            assert!(w[0].mesh.triangle_count() >= w[1].mesh.triangle_count());
        }
    }

    #[test]
    fn skeleton_rest_matches_bind_on_curved_rig() {
        use glam::{Mat4, Quat, Vec3};
        let mut skel = sylva_core::SkeletonRig::default();
        // Curved leaning palm trunk + offset frond base (mirrors fan_palm geometry!)
        for bi in 0..8usize {
            let t = bi as f32 / 7.0;
            let p_world = Vec3::new(1.1 * t * t, bi as f32 * 1.6, -0.45 * t);
            skel.names.push(format!("palm_trunk_{bi:02}"));
            skel.parents.push(if bi == 0 { -1 } else { (bi - 1) as i32 });
            skel.rest_local.push(Mat4::from_translation(Vec3::Y * 1.6)); // intentionally stale!
            skel.bind_world.push(Mat4::from_translation(p_world));
        }
        let q = Quat::from_rotation_y(1.1) * Quat::from_rotation_x(-0.4);
        skel.names.push("palm_frond_00_base".into());
        skel.parents.push(7);
        skel.rest_local.push(Mat4::from_rotation_translation(q, Vec3::ZERO)); // intentionally stale!
        skel.bind_world.push(Mat4::from_rotation_translation(q, Vec3::new(1.22, 12.8, -0.52)));
        skel.recompute_rest_from_bind();
        let mut accum = vec![Mat4::IDENTITY; skel.len()];
        for i in 0..skel.len() {
            let p = skel.parents[i];
            accum[i] = if p < 0 {
                skel.rest_local[i]
            } else {
                accum[p as usize] * skel.rest_local[i]
            };
            let diff = (accum[i].w_axis - skel.bind_world[i].w_axis).length();
            assert!(diff < 1e-4, "bone {i} rest-vs-bind mismatch: {diff}");
        }
    }

    /// The light formula for averaged normals against brute force: a cap of directions, from one to all of them.
    #[test]
    fn averaged_normals_catch_the_right_sunlight() {
        for cap in [1.0f32, 0.6, 0.0, -0.5, -1.0] {
            for tilt in [0.0f32, 0.7, 1.4, 2.1, 3.1] {
                let sun = Vec3::new(tilt.sin(), tilt.cos(), 0.0);
                let n = 20_000;
                let (mut mean, mut light) = (Vec3::ZERO, 0.0f32);
                for i in 0..n {
                    let y = cap + (1.0 - cap) * (i as f32 + 0.5) / n as f32;
                    let (s, c) = (i as f32 * 2.399_963).sin_cos();
                    let d = Vec3::new(c * (1.0 - y * y).max(0.0).sqrt(), y, s * (1.0 - y * y).max(0.0).sqrt());
                    mean += d / n as f32;
                    light += d.dot(sun).max(0.0) / n as f32;
                }
                let got = light::mean_sun(mean, sun);
                assert!((got - light).abs() < 0.07, "cap {cap}, sun {tilt}: {got} instead of {light}");
            }
        }
    }

    #[test]
    fn impostor_normal_os_preserves_minus_z_hemisphere() {
        use glam::{Vec2, Vec3};
        let graph = PlantGraph {
            bounds_min: Vec3::new(-2.0, 0.0, -2.0),
            bounds_max: Vec3::new(2.0, 8.0, 2.0),
            ..Default::default()
        };
        let mut skel = sylva_core::MeshData::default();
        // Build a closed-box/octahedron-like multi-facing geometry with strong -Z faces!
        let faces: [(Vec3, Vec3, Vec3); 4] = [
            (Vec3::new(-1.0, 2.0, -1.5), Vec3::new(1.0, 2.0, -1.5), Vec3::new(0.0, 6.0, -1.5)), // -Z facing
            (Vec3::new(1.0, 2.0, 1.5), Vec3::new(-1.0, 2.0, 1.5), Vec3::new(0.0, 6.0, 1.5)),   // +Z facing
            (Vec3::new(-1.5, 2.0, 1.0), Vec3::new(-1.5, 2.0, -1.0), Vec3::new(-1.5, 6.0, 0.0)), // -X facing
            (Vec3::new(1.5, 2.0, -1.0), Vec3::new(1.5, 2.0, 1.0), Vec3::new(1.5, 6.0, 0.0)),   // +X facing
        ];
        for (a, b, c) in faces {
            let base = skel.positions.len() as u32;
            let n = (b - a).cross(c - a).normalize();
            for p in [a, b, c] {
                skel.positions.push(p);
                skel.normals.push(n);
                skel.uvs.push(Vec2::ZERO);
                skel.colors.push(Vec3::new(0.3, 0.25, 0.2));
                skel.wind_weights.push(0.2);
                skel.mat_ids.push(0);
            }
            skel.indices.extend_from_slice(&[base, base + 1, base + 2]);
        }
        let img = sylva_core::ImageBuf::new(2, 2);
        let mut asset = GeneratedAsset {
            species_id: "os_normal_test".into(),
            display_name: "OS Normal Test".into(),
            seed: 1,
            season: Season::Summer,
            graph,
            skeleton_mesh: skel,
            proxy_mesh: sylva_core::MeshData::default(),
            prototypes: Vec::new(),
            textures: sylva_core::TextureSet {
                bark_albedo: img.clone(),
                bark_normal: img.clone(),
                bark_orm: img.clone(),
                bark_height: img.clone(),
                leaf_albedo: img.clone(),
                leaf_normal: img.clone(),
                leaf_orm: img.clone(),
                leaf_sss: img.clone(),
                accent_albedo: img.clone(),
                accent_normal: img.clone(),
                accent_orm: img,
            },
            bark_tint: Vec3::ONE,
            bark_upper_tint: Vec3::ONE,
            leaf_tint: Vec3::ONE,
            leaf_sss_tint: Vec3::ONE,
            bark_roughness: 0.9,
            leaf_roughness: 0.45,
            timings: Default::default(),
            debris_mesh: sylva_core::MeshData::default(),
            lods: None,
            wind: Default::default(),
        };
        let sky = sky::measure(&mut asset);
        let lods = lod::build_lod_set(&asset, None, &sky, true);
        let nos = lods.impostor_normal_os.expect("impostor_normal_os baked");
        let mut min_z = 1.0f32;
        let mut full = 0;
        for px in nos.data.as_chunks::<4>().0 {
            let nx = px[0] as f32 / 127.5 - 1.0;
            let ny = px[1] as f32 / 127.5 - 1.0;
            let nz = px[2] as f32 / 127.5 - 1.0;
            min_z = min_z.min(nz);
            let len = (nx * nx + ny * ny + nz * nz).sqrt();
            // An average of directions: shorter where they disagree, never longer than one of them.
            assert!(len <= 1.02, "object-space normal longer than a direction: {len}");
            full += usize::from(len > 0.96);
        }
        assert!(full * 2 > nos.data.len() / 4, "only {full} texels hold a full direction on a smooth trunk");
        assert!(
            min_z < -0.5,
            "impostor_normal_os lost -Z hemisphere: min_z={min_z}"
        );
    }
}
