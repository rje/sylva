//! The pictures of bark, leaves and accents: colour, slopes, occlusion with roughness, height, and how much light a leaf lets through.
//! A scan gives them, or the recipe's graph paints them.

use crate::noise::{grad_fbm2_tile, worley2_ext_tile};
use rayon::prelude::*;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};
use sylva_core::{ImageBuf, Season, SpeciesRecipe, TextureSet};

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

    let s32 = (seed & 0xFFFF_FFFF) as u32;
    let (bark_albedo, bark_normal, bark_orm, bark_height) = crate::surfaces::bark(recipe, res).unwrap_or_else(|| {
        let [albedo, normal, orm, height, _] = crate::nodes::tile(recipe, false, seed, season, res);
        (albedo, normal, orm, height)
    });
    // Single-leaf blade maps cover 1 blade (high texel density at 512–2048px even when bark is 4K–8K).
    let leaf_res = res.min(2048);
    let (leaf_albedo, leaf_normal, leaf_orm, leaf_sss) = crate::surfaces::leaves(recipe, recipe.foliage.color_for_season(season), leaf_res).unwrap_or_else(|| {
        let [albedo, normal, orm, _, through] = crate::nodes::tile(recipe, true, seed, season, leaf_res);
        (albedo, normal, orm, through)
    });

    let (accent_albedo, accent_normal, accent_orm) =
        crate::surfaces::accent(recipe, res.min(1024)).unwrap_or_else(|| bake_accent_set(recipe.accent_roughness, s32.wrapping_add(901), res.min(512)));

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

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Grain for petals, fruit, spines and flesh: faint fibres along the part, a cellular surface and soft blotches.
fn bake_accent_set(roughness: f32, seed: u32, res: u32) -> (ImageBuf, ImageBuf, ImageBuf) {
    let w = res as usize;
    let mut height = vec![0.0f32; w * w];
    let mut tone = vec![0.0f32; w * w];
    height.par_chunks_mut(w).zip(tone.par_chunks_mut(w)).enumerate().for_each(|(y, (h, t))| {
        let v = 1.0 - (y as f32 + 0.5) / w as f32;
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let fibre = grad_fbm2_tile(u, v, 48, 5, 3, seed);
            let (c1, c2, _) = worley2_ext_tile(u, v, 40, 40, seed + 7);
            let cells = (c2 - c1).clamp(0.0, 0.6) / 0.6;
            let blotch = grad_fbm2_tile(u, v, 5, 5, 3, seed + 13);
            h[x] = 0.5 + (fibre - 0.5) * 0.55 + (cells - 0.4) * 0.05;
            t[x] = (fibre - 0.5) * 0.30 + (blotch - 0.5) * 0.34 + (cells - 0.4) * 0.07;
        }
    });
    let mean = tone.iter().sum::<f32>() / tone.len() as f32;
    let mut out = [ImageBuf::new(res, res), ImageBuf::new(res, res), ImageBuf::new(res, res)];
    let scale = 2.4 * (res as f32 / 512.0).powf(0.68);
    for y in 0..w {
        for x in 0..w {
            let at = |dx: usize, dy: usize| height[(y + dy) % w * w + (x + dx) % w];
            let (dx, dy) = ((at(1, 0) - at(w - 1, 0)) * scale, (at(0, 1) - at(0, w - 1)) * scale);
            let inv = 1.0 / (dx * dx + dy * dy + 1.0).sqrt();
            let (h, t) = (at(0, 0), tone[y * w + x] - mean);
            let grey = to_u8(linear_to_srgb(sylva_core::ACCENT_REF * (1.0 + t)));
            let (px, py) = (x as u32, y as u32);
            out[0].set_rgba(px, py, grey, grey, grey, 255);
            out[1].set_rgba(px, py, to_u8(-dx * inv * 0.5 + 0.5), to_u8(dy * inv * 0.5 + 0.5), to_u8(inv * 0.5 + 0.5), 255);
            out[2].set_rgba(px, py, to_u8(0.86 + 0.14 * h.clamp(0.0, 1.0)), to_u8((roughness + t * 0.4).clamp(0.2, 0.98)), 0, 255);
        }
    }
    let [albedo, normal, orm] = out;
    (albedo, normal, orm)
}
