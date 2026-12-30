//! The pictures of bark, leaves and accents: colour, slopes, occlusion with roughness, height, and how much light a leaf lets through.
//! The recipe's graph paints them.

use crate::nodes::Sort;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;
use sylva_core::{Season, SpeciesRecipe, TextureSet};

/// The last few sets, the latest at the end. One can take a quarter of a gigabyte, and every change to a recipe makes another.
static LATEST: Mutex<Vec<(u64, TextureSet)>> = Mutex::new(Vec::new());
const KEPT: usize = 4;

fn cache_key(recipe: &SpeciesRecipe, season: Season, seed: u64, res: u32) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // What a graph paints may depend on anything in the recipe.
    format!("{recipe:?}").hash(&mut h);
    (season as u8, res, seed).hash(&mut h);
    h.finish()
}

pub fn bake_textures(recipe: &SpeciesRecipe, season: Season, seed: u64, res: u32) -> TextureSet {
    let res = res.clamp(128, 8192);
    let key = cache_key(recipe, season, seed, res);
    if let Ok(mut sets) = LATEST.lock()
        && let Some(k) = sets.iter().position(|s| s.0 == key) {
            sets[k..].rotate_left(1);
            return sets[sets.len() - 1].1.clone();
        }

    let tile = |sort, res| crate::nodes::tile(recipe, sort, seed, season, res);
    let [bark_albedo, bark_normal, bark_orm, bark_height, _] = tile(Sort::Wood, res);
    // The picture of one leaf needs no more, even when bark has 4 or 8 thousand pixels.
    let [leaf_albedo, leaf_normal, leaf_orm, _, leaf_sss] = tile(Sort::Leaf, res.min(2048));
    let [accent_albedo, accent_normal, accent_orm, ..] = tile(Sort::Flesh, res.min(1024));

    let set = TextureSet {
        bark_albedo,
        bark_normal,
        bark_orm,
        bark_height,
        leaf_albedo,
        leaf_normal,
        leaf_orm,
        leaf_sss,
        accent_albedo,
        accent_normal,
        accent_orm,
    };
    if let Ok(mut sets) = LATEST.lock() {
        if sets.len() >= KEPT {
            sets.remove(0);
        }
        sets.push((key, set.clone()));
    }
    set
}

#[cfg(test)]
mod tests {
    /// Studio makes a set for every change of a recipe.
    #[test]
    fn only_the_last_sets_are_kept() {
        let recipe = sylva_core::SpeciesRecipe::from_toml(include_str!("../../../recipes/amanita_mushroom.toml")).unwrap();
        for seed in 0..super::KEPT as u64 + 3 {
            super::bake_textures(&recipe, sylva_core::Season::Summer, seed, 128);
        }
        assert!(super::LATEST.lock().unwrap().len() <= super::KEPT);
    }
}
