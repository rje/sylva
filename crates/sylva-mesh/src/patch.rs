//! Ground cover: a square of one species that fits beside itself, and beside the squares of all other seeds of the same recipe.
//!
//! A few whole plants are the placed parts. Those near the edge stand where the recipe puts them, whatever the seed, and keep their distance
//! across it. So no gap and no crowding shows where two squares meet, and what hangs over one edge finds its room on the other side.

use crate::MeshOptions;
use glam::{Quat, Vec2, Vec3};
use rayon::prelude::*;
use sylva_core::wind::Stem;
use sylva_core::{BoneId, BranchId, GeneratedAsset, LineageId, MeshData, PatchParams, PlantGraph, ProtoId, PrototypeMesh, Season, SpeciesRecipe};

/// A plant of the square: its place, and three numbers of chance.
struct Spot {
    at: Vec2,
    chance: [f32; 3],
}

pub(crate) fn build(recipe: &SpeciesRecipe, params: &PatchParams, seed: u64, season: Season, opts: MeshOptions) -> GeneratedAsset {
    let one = SpeciesRecipe { patch: None, ..recipe.clone() };
    let first = recipe.authored_seed.unwrap_or(recipe.default_seed);
    let mut plants: Vec<GeneratedAsset> = (0..params.plants.max(1) as u64)
        .into_par_iter()
        .map(|k| {
            let seed = first + k;
            // Only the first one's textures are used.
            let opts = if k == 0 { opts } else { MeshOptions { texture_res: 128, ..opts } };
            crate::mesh_plant(PlantGraph { species_seed: seed, ..Default::default() }, &one.individual(seed), season, opts.without_lods(), 0.0)
        })
        .collect();
    let wide: Vec<f32> = plants.iter().map(spread).collect();
    let mean = wide.iter().sum::<f32>() / wide.len() as f32;
    let spacing = params.spacing.unwrap_or(0.9 * mean).clamp(params.size / 64.0, params.size);
    let spots = scatter(params.size, spacing, first, seed);

    let mut graph = PlantGraph { species_id: recipe.id.clone(), species_seed: seed, patch: Some(params.size), ..Default::default() };
    for (i, s) in spots.iter().enumerate() {
        let kind = ((s.chance[0] * plants.len() as f32) as usize).min(plants.len() - 1);
        graph.organs.push(
            LineageId::root(seed).child(i as u32, 0),
            ProtoId(kind as u16),
            BranchId(0),
            0.0,
            Vec3::new(s.at.x, 0.0, s.at.y),
            Quat::from_rotation_y(s.chance[1] * std::f32::consts::TAU),
            Vec3::splat(0.86 + 0.28 * s.chance[2]),
            1.0,
            0.5,
            s.chance[1] * std::f32::consts::TAU,
            1.0,
            BoneId::INVALID,
        );
    }
    let mut prototypes: Vec<PrototypeMesh> = plants.iter().enumerate().map(|(k, a)| whole(a, recipe, k)).collect();
    let (lo, hi) = spots.iter().enumerate().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |b, (i, _)| {
        let (p, m) = (&prototypes[graph.organs.proto_id[i].0 as usize], graph.organs.matrix(i));
        [&p.wood, &p.foliage, &p.accent].into_iter().flat_map(|m| &m.positions).map(|q| m.transform_point3(*q)).fold(b, |(l, h), q| (l.min(q), h.max(q)))
    });
    (graph.bounds_min, graph.bounds_max, graph.unpruned_height) = (lo, hi, hi.y - lo.y);
    let wind = crate::carry::table(&graph, &mut prototypes);
    let base = plants.swap_remove(0);
    GeneratedAsset { seed, graph, skeleton_mesh: MeshData::default(), proxy_mesh: MeshData::default(), prototypes, wind, debris_mesh: MeshData::default(), lods: None, ..base }
}

/// How far the lower half of a plant reaches from its foot to the side: nine tenths of its surface points lie nearer. Plumes and flowers
/// above may mingle.
fn spread(a: &GeneratedAsset) -> f32 {
    let points = crate::lod::whole_mesh(a).positions;
    let top = points.iter().map(|p| p.y).fold(0.0, f32::max);
    let mut far: Vec<f32> = points.iter().filter(|p| p.y <= 0.5 * top).map(|p| Vec2::new(p.x, p.z).length()).collect();
    far.sort_by(f32::total_cmp);
    far.get(far.len() * 9 / 10).copied().unwrap_or(0.1).max(0.005)
}

/// The plant in one piece. It bends in the wind as a whole.
fn whole(a: &GeneratedAsset, r: &SpeciesRecipe, k: usize) -> PrototypeMesh {
    let full = crate::lod::whole_mesh(a);
    let [wood, foliage, accent] = [0, 1, 2].map(|mat| {
        let mut m = full.split_by_material(mat);
        (m.wind, m.sky, m.bone_ids, m.bone_ids2, m.bone_weights2) = Default::default();
        m
    });
    let tall = full.positions.iter().map(|p| p.y).fold(0.0, f32::max);
    let stem = (!a.wind.is_still() && tall > 0.02).then(|| {
        const POINTS: usize = 5;
        let radius = r.growth.trunk_radius.clamp(0.0005, 0.02 * tall);
        Stem { line: (0..POINTS).map(|i| Vec3::Y * tall * i as f32 / (POINTS - 1) as f32).collect(), radius: vec![radius; POINTS], leaves: Vec::new(), fan: true }
    });
    PrototypeMesh { name: format!("plant_{k}"), wood, foliage, accent, stem }
}

/// Places at least `spacing` apart, also from those of the squares around. What lies nearer than that to an edge depends on `home` alone.
fn scatter(size: f32, spacing: f32, home: u64, seed: u64) -> Vec<Spot> {
    let mut out: Vec<Spot> = Vec::new();
    // Buckets a spacing wide, so that only the nearest places need a look.
    let cells = ((size / spacing) as usize).max(1);
    let mut grid: Vec<Vec<Vec2>> = vec![Vec::new(); cells * cells];
    let cell = |v: f32| ((v / size + 0.5) * cells as f32) as usize % cells;
    let rim = spacing.min(0.25 * size);
    let near_edge = |at: Vec2| 0.5 * size - at.abs().max_element() < rim;
    for (edge, seed) in [(true, home), (false, seed)] {
        let mut rng = LineageId::root(seed).rng(if edge { 0x7E1 } else { 0x7E2 });
        for _ in 0..40 * cells * cells {
            let at = Vec2::new(rng.next_f32() - 0.5, rng.next_f32() - 0.5) * size;
            let chance = [rng.next_f32(), rng.next_f32(), rng.next_f32()];
            if !edge && near_edge(at) {
                continue;
            }
            let (cx, cy) = (cell(at.x), cell(at.y));
            let near = |d: Vec2| (d - size * (d / size).round()).length() < spacing;
            let taken = (0..9).any(|k| grid[(cx + cells + k % 3 - 1) % cells + (cy + cells + k / 3 - 1) % cells * cells].iter().any(|p| near(*p - at)));
            if !taken {
                grid[cx + cy * cells].push(at);
                out.push(Spot { at, chance });
            }
        }
        if edge {
            // The edge was filled as part of a whole square, or it would be more crowded than the middle. Only the edge of that one stays.
            grid.iter_mut().for_each(|g| g.retain(|p| near_edge(*p)));
            out.retain(|s| near_edge(s.at));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_of_any_seed_fit_together() {
        let (size, spacing) = (2.0, 0.17);
        let [a, b] = [3u64, 4].map(|seed| scatter(size, spacing, 11, seed).iter().map(|s| s.at).collect::<Vec<_>>());
        let edge = |v: &[Vec2]| v.iter().copied().filter(|p| 0.5 * size - p.abs().max_element() < spacing).collect::<Vec<_>>();
        assert_eq!(edge(&a), edge(&b));
        assert_ne!(a, b);
        for (beside, step) in [(&a, Vec2::ZERO), (&b, Vec2::X * size), (&b, Vec2::Y * size), (&a, Vec2::splat(size))] {
            for p in &a {
                for q in beside.iter().map(|q| *q + step).filter(|q| q != p) {
                    assert!(p.distance(q) > spacing * 0.999, "{p} and {q}");
                }
            }
        }
        // As full near the edge as in the middle.
        let share = edge(&a).len() as f32 / a.len() as f32;
        let area = 1.0 - (1.0 - 2.0 * spacing / size).powi(2);
        assert!((share / area - 1.0).abs() < 0.25, "{share} of the plants on {area} of the ground");
        assert!(a.len() as f32 * spacing * spacing / (size * size) > 0.6, "{} plants", a.len());
    }
}
