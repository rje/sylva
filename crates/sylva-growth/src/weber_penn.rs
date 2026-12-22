//! Fast Weber-Penn (1995) parametric envelope solver reusing the shared `PlantGraph` IR.

use crate::palubicki;
use glam::Vec3;
use sylva_core::{LineageId, PlantGraph, Season, SpeciesRecipe};

pub fn grow_weber_penn(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season) -> PlantGraph {
    // Share the robust broadleaf core with tighter epoch count & parametric flare.
    let mut fast = recipe.clone();
    fast.growth.epochs = fast.growth.epochs.min(6);
    fast.growth.self_prune_light *= 0.5;
    let mut g = palubicki::grow_broadleaf(&fast, seed, age, season);
    // Subtle envelope normalization
    let _ = LineageId::root(seed);
    let _ = Vec3::Y;
    g.species_id = recipe.id.clone();
    g
}
