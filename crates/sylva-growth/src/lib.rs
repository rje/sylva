//! What every tree gets once its graph has grown it: the recipe's edits, bounds and bones.

pub mod edits;
pub mod skeleton;

use sylva_core::{PlantGraph, SpeciesRecipe};

/// The steps every tree shares once it has branches and twigs.
pub fn finish(mut graph: PlantGraph, recipe: &SpeciesRecipe) -> PlantGraph {
    // Compute bounds BEFORE declarative `[[edits]]` so PrunePlane / ForceVolume cut at true tree height!
    graph.recompute_bounds();
    graph.unpruned_height = graph.height();
    edits::apply_edits(&mut graph, recipe);

    // Recompute final bounds after edits, then build `UsdSkel` rig
    graph.recompute_bounds();
    // Normalize organ `occlusion_rank` smoothly across [0.05, 0.98] by crown radius & light exposure
    // so inner shaded foliage is pruned FIRST during LOD solving and diagnostic light slices show rich contrast!
    if !graph.organs.is_empty() {
        let bmin = graph.bounds_min;
        let bmax = graph.bounds_max;
        let center = (bmin + bmax) * 0.5;
        let half = ((bmax - bmin) * 0.5).max(glam::Vec3::splat(0.25));
        for i in 0..graph.organs.len() {
            let p = graph.organs.position[i];
            let norm_r = ((p - center) / half).length().clamp(0.0, 1.25) / 1.25;
            let prev = graph.organs.occlusion_rank[i].clamp(0.0, 1.0);
            graph.organs.occlusion_rank[i] = (norm_r * 0.65 + prev * 0.35).clamp(0.05, 0.98);
        }
    }
    skeleton::build_skeleton_rig(&mut graph, recipe);
    graph
}
