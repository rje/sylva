//! The pictures of bark, leaves and accents: colour, slopes, occlusion with roughness, height, and how much light a leaf lets through.
//! The recipe's graph paints them.

use crate::nodes::Sort;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};
use sylva_core::{Season, SpeciesRecipe, TextureSet};

fn tex_cache() -> &'static Mutex<HashMap<u64, TextureSet>> {
    static CACHE: OnceLock<Mutex<HashMap<u64, TextureSet>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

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
    if let Ok(guard) = tex_cache().lock()
        && let Some(hit) = guard.get(&key) {
            return hit.clone();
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
    if let Ok(mut guard) = tex_cache().lock() {
        guard.insert(key, set.clone());
    }
    set
}
