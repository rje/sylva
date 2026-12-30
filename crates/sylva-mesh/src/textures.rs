//! Substance-grade cached procedural PBR bark & botanical leaf texture baking
//! (512px interactive preview up to 4K–8K production source maps).
//!
//! Produces complete game-engine ready texture sets with resolution-independent
//! multi-radius Sobel normals, horizon crevice AO, curvature-driven weathering,
//! per-plate rhytidome height/hue variation, and Runions reticulate leaf venation:
//! - `bark_albedo.png` (sRGB multi-layer weathered bark w/ inner-phloem crevices, sun-bleached crests, moss & lichen)
//! - `bark_normal.png` (linear resolution-independent multi-radius Sobel tangent-space normal)
//! - `bark_orm.png` (linear packed: R = Multi-Radius Crevice AO, G = Roughness, B = Metallic=0)
//! - `bark_height.png` (linear unclipped [4..251] displacement height, mean ≈ 127.5)
//! - `leaf_albedo.png` (sRGB botanical blade w/ translucent veins, domed mesophyll mottling & edge aging)
//! - `leaf_normal.png` (linear resolution-independent venation + mesophyll relief normal)
//! - `leaf_orm.png` (linear packed: R = AO, G = Cuticle Roughness, B = Metallic=0)
//! - `leaf_sss.png` (linear inverse-thickness transmission mask for Two-Sided Foliage SSS)

use crate::noise::{grad_fbm2_tile, grad_ridged2_tile, hash3, upright_cells, worley2_ext_tile};
use rayon::prelude::*;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};
use sylva_core::{BarkStyle, GrowthSolver, ImageBuf, Season, SpeciesRecipe, TextureSet, VeinStyle};

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn tex_cache() -> &'static Mutex<HashMap<u64, TextureSet>> {
    static CACHE: OnceLock<Mutex<HashMap<u64, TextureSet>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn vein_style(recipe: &SpeciesRecipe) -> Option<VeinStyle> {
    recipe.foliage.veins
}

/// Pairs, lean and strength of the side veins.
fn leaf_veins(recipe: &SpeciesRecipe) -> [f32; 3] {
    if let Some(v) = recipe.foliage.side_veins {
        return v;
    }
    recipe.broadleaf.leaf.veins
}

/// Main veins of a lobed leaf: angles from the direction of its tip, the same on both sides.
const VEINS: [f32; 3] = [0.0, 1.147, 1.938];

/// How much vein there is at a place on the picture of a lobed leaf, 0 to 1: main veins fan out from the stalk, side veins
/// leave them toward the bays, and a fine net lies between.
fn fanned_veins(u: f32, v: f32, seed: u32) -> f32 {
    let (wx, wy) = (grad_fbm2_tile(u, v, 5, 5, 3, seed + 3) - 0.5, grad_fbm2_tile(u, v, 5, 5, 3, seed + 4) - 0.5);
    let at = glam::Vec2::new((u - 0.5) / 0.64 + wx * 0.05, (v - 0.29) / 0.68 + wy * 0.05);
    let angle = at.x.atan2(at.y);
    let line = |d: f32, half: f32| (1.3 - d.abs() / half).clamp(0.0, 1.0);
    let (mut nearest, mut off) = (0, std::f32::consts::PI * 2.0);
    for (k, vein) in VEINS.iter().enumerate() {
        let d = angle.abs() - vein;
        if d.abs() < off.abs() {
            (nearest, off) = (k, d);
        }
    }
    let (far, aside) = (at.length() * off.cos(), at.length() * off.sin());
    let main = line(aside, 0.017 * (1.0f32 - 0.8 * far).clamp(0.25, 1.0));
    // Side veins of the two flanks alternate.
    let flank = if aside * angle > 0.0 { 0.5 } else { 0.0 };
    let c = (far - aside.abs() * 0.95) * 6.0 + nearest as f32 * 0.37 + flank + wy * 0.5;
    let fade = ((far - 0.05) * 8.0).clamp(0.0, 1.0) * (1.25f32 - aside.abs() * 2.2).clamp(0.0, 1.0);
    let second = line((c - c.round()) * 0.12, 0.0085) * fade;
    let (f1, f2, _) = worley2_ext_tile(u, v, 15, 15, seed + 5);
    let net = (-(f2 - f1) * 13.0).exp();
    main.max(second * 0.78).max(net * 0.40)
}

fn cache_key(recipe: &SpeciesRecipe, season: Season, seed: u64, res: u32) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (recipe.bark.style as u8, recipe.bark.blocks).hash(&mut h);
    (&recipe.bark.scan, &recipe.foliage.scan).hash(&mut h);
    (recipe.foliage.leaf_shape as u8).hash(&mut h);
    (season as u8).hash(&mut h);
    res.hash(&mut h);
    seed.hash(&mut h);
    for c in recipe.bark.base_color {
        c.to_bits().hash(&mut h);
    }
    for c in recipe.bark.crevice_color {
        c.to_bits().hash(&mut h);
    }
    for c in recipe.foliage.summer_color {
        c.to_bits().hash(&mut h);
    }
    (recipe.solver as u8).hash(&mut h);
    let f = &recipe.foliage;
    for c in recipe.bark.upper_color.iter().chain(&f.spring_color).chain(&f.autumn_color).chain(&f.sss_color) {
        c.to_bits().hash(&mut h);
    }
    recipe.bark.roughness.to_bits().hash(&mut h);
    recipe.foliage.roughness.to_bits().hash(&mut h);
    recipe.bark.base_moss.to_bits().hash(&mut h);
    recipe.accent_roughness.to_bits().hash(&mut h);
    recipe.accent_scan.hash(&mut h);
    for c in leaf_veins(recipe) {
        c.to_bits().hash(&mut h);
    }
    vein_style(recipe).map(|v| v as u8).hash(&mut h);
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
    let (bark_albedo, bark_normal, bark_orm, bark_height) = crate::surfaces::bark(recipe, res).unwrap_or_else(|| bake_bark_set(recipe, s32, res));
    // Single-leaf blade maps cover 1 blade (high texel density at 512–2048px even when bark is 4K–8K).
    let leaf_res = res.min(2048);
    let (leaf_albedo, leaf_normal, leaf_orm, leaf_sss) =
        crate::surfaces::leaves(recipe, recipe.foliage.color_for_season(season), leaf_res)
            .unwrap_or_else(|| bake_leaf_set(recipe, season, s32.wrapping_add(555), leaf_res));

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

struct Flake {
    /// Stack height 0..1 of the topmost flake here.
    height: f32,
    /// 1 on the flake's edge.
    rim: f32,
    id: f32,
}

/// Overlapping bark flakes, tileable: every flake has its own stacking order and a ragged outline, and the
/// topmost one wins. Neighbouring flakes therefore meet in one-sided steps, unlike cell-border patterns.
fn flakes(u: f32, v: f32, nu: i32, nv: i32, seed: u32) -> Flake {
    let (x, y) = (u.rem_euclid(1.0) * nu as f32, v.rem_euclid(1.0) * nv as f32);
    let ragged = grad_fbm2_tile(u.rem_euclid(1.0), v.rem_euclid(1.0), nu * 2, nv * 2, 3, seed + 5) - 0.5;
    let (cx, cy) = (x.floor() as i32, y.floor() as i32);
    let mut best = Flake { height: 0.0, rim: 1.0, id: 0.5 };
    let mut top = -1.0f32;
    for oy in -1..=1 {
        for ox in -1..=1 {
            let (gx, gy) = (cx + ox, cy + oy);
            let (kx, ky) = (gx.rem_euclid(nu), gy.rem_euclid(nv));
            let r = |k: i32| hash3(kx, ky, k, seed);
            let order = r(1);
            if order <= top {
                continue;
            }
            let dx = (x - gx as f32 - 0.5 - (r(2) - 0.5) * 0.6) / (0.58 + 0.30 * r(3));
            let dy = (y - gy as f32 - 0.5 - (r(4) - 0.5) * 0.6) / (0.58 + 0.30 * r(5));
            // Between an ellipse and a box, so flakes have corners without being bricks.
            let d = (dx.abs().powf(2.6) + dy.abs().powf(2.6)).powf(1.0 / 2.6) + ragged * 0.75;
            if d < 1.0 {
                top = order;
                let lift = 0.5 - 0.5 * dy.clamp(-1.0, 1.0);
                best = Flake {
                    height: (0.16 + 0.58 * order + 0.24 * lift) * (1.0 - 0.25 * smoothstep(0.86, 1.0, d)),
                    rim: smoothstep(0.80, 1.0, d),
                    id: r(6),
                };
            }
        }
    }
    best
}

/// 3-pass Substance Designer-style seamless procedural bark synthesis:
/// - Pass 1: Multi-scale domain-warped rhytidome height + `plate_id` + `fissure` + `fiber` + `moss`/`lichen`
/// - Pass 2: Resolution-independent multi-radius Sobel normals + curvature + 8-direction horizon crevice AO
/// - Pass 3: Multi-layer weathering albedo (crevice inner-phloem + per-plate hue + sun-bleached crests + moss/lichen)
fn bake_bark_set(
    recipe: &SpeciesRecipe,
    seed: u32,
    res: u32,
) -> (ImageBuf, ImageBuf, ImageBuf, ImageBuf) {
    let w = res as usize;
    let n_px = w * w;
    let mut height = vec![0.0f32; n_px];
    let mut plate_id = vec![0.5f32; n_px];
    let mut fissure_mask = vec![0.0f32; n_px];
    let mut fiber_buf = vec![0.5f32; n_px];
    let style = recipe.bark.style;

    // Resolution-aware high-frequency detail scales (macro/meso physical scales stay constant in UV space!)
    let freq_hi = (res / 4).clamp(96, 384) as i32;
    let freq_micro = (res / 2).clamp(160, 640) as i32;

    let eval_row = |y: usize,
                    h_row: &mut [f32],
                    pid_row: &mut [f32],
                    fis_row: &mut [f32],
                    fib_row: &mut [f32]| {
        // Textures ship v-up (OpenUSD `st`): the bottom image row is v = 0.
        let v = 1.0 - (y as f32 + 0.5) / w as f32;
        for x in 0..w {
            let u = x as f32 / w as f32;

            // Calm Substance-style growth flow: low-frequency vertical drift in U only (zero isotropic spaghetti warp!)
            // Rough chipped edges are carved in the HEIGHT domain (Slope Blur), never by squiggling coordinates.
            let drift_u = (grad_fbm2_tile(u, v, 3, 1, 2, seed) - 0.5) * 0.016;
            let chip_u = (grad_fbm2_tile(u, v, 16, 8, 2, seed + 31) - 0.5) * 0.0038;
            let chip_v = (grad_fbm2_tile(u, v, 16, 8, 2, seed + 47) - 0.5) * 0.0030;
            let chip_h = grad_fbm2_tile(u, v, 48, 28, 3, seed + 137);
            // Periodic vertical jitter breaks all residual horizontal scanline banding & diagonal weave!
            let v_j = (v + (grad_fbm2_tile(u, v, 5, 3, 2, seed + 307) - 0.5) * 0.16).rem_euclid(1.0);
            let u_j = (u + drift_u * 0.45).rem_euclid(1.0);

            let fiber_r = grad_ridged2_tile(
                u_j,
                v_j,
                (freq_hi / 2).max(64),
                (freq_hi / 10).max(16),
                2,
                seed + 193,
            );
            let fiber_f = grad_fbm2_tile(
                (u + drift_u * 0.35 + (v - 0.5) * 0.04).rem_euclid(1.0),
                v_j,
                (freq_hi / 2).max(64),
                (freq_hi / 12).max(12),
                2,
                seed + 229,
            );
            let fiber = fiber_r * 0.48 + fiber_f * 0.52;
            let micro = grad_fbm2_tile(
                u,
                v_j,
                (freq_micro / 2).max(96),
                (freq_micro / 4).max(48),
                2,
                seed + 251,
            );

            // Dry, sandy grain a few texels wide, as fine as the texture can carry.
            let sand = grad_fbm2_tile(u, v, (res / 4).clamp(64, 900) as i32, (res / 5).clamp(48, 720) as i32, 2, seed + 263);
            let (h, pid, fis, fib) = match style {
                BarkStyle::FurrowedOak => {
                    // Thick ridges between furrows that wander and join, cut across into blocks, crumbling into flakes.
                    let bend = |f: (i32, i32), k: u32, amp: f32| (grad_fbm2_tile(u, v, f.0, f.1, 3, seed + k) - 0.5) * amp;
                    let wu = u + bend((3, 3), 11, 0.05) + bend((40, 24), 13, 0.030);
                    let wv = v + bend((9, 5), 17, 0.10) + bend((30, 30), 19, 0.030);
                    // Tall narrow cells: ridges with pointed ends that slot between one another.
                    let (a1, a2, ida) = worley2_ext_tile(wu, wv, 13, 3, seed + 23);
                    let (b1, b2, idb) = worley2_ext_tile(wu + 0.37, wv + 0.21, 22, 9, seed + 29);
                    // Turned into a true distance, or furrows that run across would be far wider than upright ones.
                    let near = |du: f32, dv: f32| {
                        let (p, q, _) = worley2_ext_tile(wu + du, wv + dv, 13, 3, seed + 23);
                        q - p
                    };
                    // The steeper of both sides, since the slope turns round at the bottom of a furrow.
                    let rise = |du: f32, dv: f32| (near(du, dv) - (a2 - a1)).abs().max((near(-du, -dv) - (a2 - a1)).abs()) / 0.002;
                    let slope = rise(0.002, 0.0).hypot(rise(0.0, 0.002));
                    let gap = (a2 - a1).max(0.0) / slope.max(6.0);
                    let split = (b2 - b1).max(0.0);
                    let furrow = 1.0 - smoothstep(0.0025, 0.0115, gap);
                    // Smaller cracks part a ridge into blocks; some hardly show.
                    let deep = smoothstep(0.30, 0.62, grad_fbm2_tile(u, v, 8, 7, 2, seed + 31));
                    let crack = (1.0 - smoothstep(0.02, 0.17, split)) * (0.25 + 0.65 * deep);
                    let ridge = smoothstep(0.001, 0.026, gap).powf(0.55);
                    let f = flakes(wu, wv, 30, 17, seed + 41);
                    let g = flakes(wu + 0.21, wv + 0.43, 72, 44, seed + 43);
                    let crumb = f.height * 0.50 + g.height * 0.50;
                    let grain = grad_ridged2_tile(wu, wv, 120, 30, 3, seed + 47);
                    let grit = grad_fbm2_tile(u, v, 230, 170, 2, seed + 53);
                    // Cork splits along its fibres: hairline cracks, long and upright, some open and some barely there.
                    let (c1, c2, _) = worley2_ext_tile(wu + bend((90, 30), 59, 0.012), wv + 0.13, 58, 11, seed + 61);
                    let hair = (1.0 - smoothstep(0.012, 0.075, c2 - c1)) * smoothstep(0.34, 0.66, grad_fbm2_tile(u, v, 26, 12, 2, seed + 67));
                    let thread = grad_ridged2_tile(wu, wv, 260, 34, 2, seed + 71);
                    let block = 0.72 + 0.16 * ida + 0.12 * idb;
                    let cut = furrow.max(crack);
                    let h_val = ridge * block * (1.0 - crack * 0.60) * (0.30 + 0.58 * crumb + 0.24 * grain + 0.16 * thread) * (1.0 - 0.46 * hair) + grit * 0.08;
                    let fis = (cut + (f.rim * 0.24 + g.rim * 0.22 + hair * 0.55) * ridge).min(1.0);
                    (h_val + (sand - 0.5) * 0.07, idb * 0.4 + f.id * 0.35 + g.id * 0.25, fis, grain * 0.30 + thread * 0.34 + grit * 0.20 + sand * 0.16)
                }
                BarkStyle::ScotsPinePlated => {
                    // Upright plates with chipped edges between dark cracks, some wide open and some nearly shut.
                    // Each plate is a stack of thin flakes that lap over one another.
                    let fbm = |fx: i32, fy: i32, octaves: u32, k: u32| grad_fbm2_tile(u, v, fx, fy, octaves, seed + k);
                    let x = u + (fbm(5, 4, 2, 11) - 0.5) * 0.07 + (fbm(24, 12, 4, 13) - 0.5) * 0.050;
                    let y = v + (fbm(7, 5, 2, 17) - 0.5) * 0.08 + (fbm(22, 18, 4, 19) - 0.5) * 0.080;
                    let (gap, id) = upright_cells(x * 14.0, y * 6.0, 14, 6, 2.33, seed);
                    let gap = gap / 14.0;
                    let (wu, wv) = (u + (fbm(9, 6, 2, 31) - 0.5) * 0.03, v + (fbm(9, 7, 2, 33) - 0.5) * 0.03);
                    let f = flakes(wu, wv, 26, 11, seed + 71);
                    let g = flakes(wu + 0.13, wv + 0.29, 58, 25, seed + 97);
                    let grain = fbm(150, 60, 3, 101);
                    let open = smoothstep(0.30, 0.66, fbm(9, 6, 3, 107));
                    let edge = 0.006 + 0.011 * open + 0.008 * (fbm(60, 40, 2, 109) - 0.5);
                    let cut = (1.0 - smoothstep(0.001, edge, gap)) * (0.45 + 0.55 * open);
                    let stack = f.height * 0.55 + g.height * 0.45;
                    let h_val = (0.10 + 0.80 * stack + 0.20 * smoothstep(0.0, 0.030, gap) + 0.06 * id) * (1.0 - 0.86 * cut)
                        + (grain - 0.5) * 0.09
                        + (sand - 0.5) * 0.07;
                    let rim = (f.rim * 0.55 + g.rim * 0.45) * (1.0 - cut);
                    (h_val, f.id * 0.45 + g.id * 0.40 + id * 0.15, cut * 0.9 + rim * 0.5, grain * 0.5 + g.id * 0.5)
                }
                BarkStyle::SpruceScaly => {
                    // Thin papery scales lapping over one another, lifted along their lower edge.
                    let wu = u + drift_u + chip_u;
                    let wv = v + chip_v * 1.4;
                    let f = flakes(wu, wv, 24, 17, seed + 19);
                    let g = flakes(wu + 0.37, wv + 0.19, 52, 40, seed + 53);
                    let swell = grad_fbm2_tile(u, v, 7, 3, 2, seed + 71);
                    let stack = f.height * 0.62 + g.height * 0.38;
                    let h_val = stack * 0.72 + swell * 0.16 + micro * 0.12;
                    let fis = (f.rim * 0.42 + g.rim * 0.30).min(1.0);
                    (h_val + (sand - 0.5) * 0.14, f.id * 0.55 + g.id * 0.45, fis, fiber * 0.35 + g.id * 0.30 + sand * 0.35)
                }
                BarkStyle::BirchLenticel => {
                    // A smooth white sheet with scattered short dark lenticels and a few knot eyes.
                    let paper = grad_fbm2_tile(u, v, 6, 28, 3, seed + 7);
                    // Irregular varied-length horizontal dark lenticels (breaks uniform stripe cadence)
                    let lent_warp = (grad_fbm2_tile(u, v, 4, 16, 2, seed + 17) - 0.5) * 0.022;
                    let lent_gate = smoothstep(0.32, 0.68, grad_fbm2_tile(u + 0.19, v, 7, 22, 2, seed + 29));
                    let l1 = grad_fbm2_tile(u, v + lent_warp, 5, 76, 2, seed + 23);
                    let l2 = grad_fbm2_tile(u + 0.37, v - lent_warp, 13, 152, 2, seed + 37);
                    let l3 = grad_fbm2_tile(u + 0.61, v + lent_warp * 0.6, 21, 112, 2, seed + 53);
                    let d1 = smoothstep(0.68, 0.78, l1) * lent_gate;
                    let d2 = smoothstep(0.70, 0.82, l2) * (1.0 - lent_gate);
                    let d3 = smoothstep(0.74, 0.86, l3) * 0.55;
                    let mut eye = 0.0f32;
                    for (ku, kv, kw, kh, kseed) in [
                        (0.22f32, 0.28f32, 0.032f32, 0.011f32, 61u32),
                        (0.71, 0.62, 0.028, 0.010, 73),
                        (0.45, 0.84, 0.024, 0.009, 89),
                    ] {
                        let mut du = (u - ku).abs();
                        if du > 0.5 {
                            du = 1.0 - du;
                        }
                        let mut dv = (v - kv).abs();
                        if dv > 0.5 {
                            dv = 1.0 - dv;
                        }
                        let j = (grad_fbm2_tile(u, v, 14, 14, 2, seed + kseed) - 0.5) * 0.45;
                        let diam = (du / kw) + (dv / kh) + j;
                        if diam < 1.0 {
                            eye = eye.max((1.0 - diam).powf(0.55) * 0.92);
                        }
                    }
                    let dark_marks = (d1 * 0.78 + d2 * 0.52 + d3 * 0.42).min(0.88).max(eye);
                    let h_val = 0.86 + (paper - 0.5) * 0.10 - dark_marks * 0.40 + micro * 0.03;
                    (h_val, paper, dark_marks, paper)
                }
                BarkStyle::WillowRidged => {
                    // Braided intersecting vertical willow bark ridges (continuous V-canyon bottoms, periodic shear!)
                    let v_sh = (v + u).rem_euclid(1.0);
                    let u_a = u + drift_u * 1.15 + chip_u;
                    let v_a = v + chip_v;
                    let u_b = u - drift_u * 0.85 + chip_u * 0.85;
                    let v_b = (v_sh - chip_v * 0.85).rem_euclid(1.0);
                    let r1 = grad_ridged2_tile(u_a, v_a, 22, 4, 4, seed + 19);
                    let r2 = grad_ridged2_tile(u_b + 0.31, v_b + 0.17, 38, 7, 3, seed + 43);
                    let r3 = grad_ridged2_tile(u_a + 0.13, v_a + 0.43, 76, 14, 3, seed + 71);
                    let raw_r = r1 * 0.56 + r2 * 0.30 + r3 * 0.14;
                    let v_bot = (raw_r / 0.20).clamp(0.0, 1.0) * 0.18;
                    let ridge_m = (smoothstep(0.16, 0.72, raw_r) * 0.82 + v_bot).clamp(0.0, 1.0);
                    let plateau = ridge_m.powf(0.72);
                    let slope_band = 4.0 * ridge_m * (1.0 - ridge_m);
                    let edge_chip = slope_band * (1.0 - chip_h) * 0.18;
                    let ridge_var = 0.70 + 0.30 * grad_fbm2_tile(u_a, v_a, 16, 5, 2, seed + 97);
                    let h_val = ((plateau * ridge_var - edge_chip).max(0.0) * 0.70
                        + r3 * 0.12
                        + fiber * 0.12
                        + micro * 0.06)
                        .clamp(0.0, 1.0);
                    let fis_v = (1.0 - smoothstep(0.16, 0.72, raw_r)).clamp(0.0, 1.0);
                    (h_val, ridge_var, fis_v, fiber * 0.6 + r3 * 0.4)
                }
                BarkStyle::SmoothGrey => {
                    // Authentic silky Acer palmatum / beech bark: mottled grey-olive sheen & delicate micro-lenticels
                    // (ZERO dark vertical stripes or furrows!)
                    let mott = grad_fbm2_tile(u, v, 5, 5, 3, seed + 17);
                    let silk = grad_fbm2_tile(u, v, 32, 4, 2, seed + 41);
                    let lent = grad_fbm2_tile(u, v, 8, 56, 2, seed + 59);
                    let lent_mark = smoothstep(0.78, 0.92, lent);
                    let h_val = 0.56 + (mott - 0.5) * 0.08 + (silk - 0.5) * 0.05 - lent_mark * 0.04 + (micro - 0.5) * 0.03;
                    (h_val, mott, lent_mark * 0.06 + (1.0 - mott) * 0.05, silk * 0.65 + mott * 0.35)
                }
                BarkStyle::CypressFibrous => {
                    // Long strips one or two centimetres wide with pointed ends, each split into threads and parted by thin dark gaps.
                    let fbm = |fx: i32, fy: i32, octaves: u32, k: u32| grad_fbm2_tile(u, v, fx, fy, octaves, seed + k);
                    let s = u + (fbm(3, 2, 2, 37) - 0.5) * 0.07 + (fbm(9, 5, 3, 41) - 0.5) * 0.022;
                    // Neighbouring fibres are shifted along each other, or the strips would end in smooth arcs.
                    let w = v + (fbm(130, 4, 2, 67) - 0.5) * 0.34;
                    let (a1, a2, ida) = worley2_ext_tile(s, w, 40, 4, seed + 43);
                    let (b1, b2, idb) = worley2_ext_tile(s + 0.37, w + 0.21, 105, 9, seed + 47);
                    let thread = grad_ridged2_tile(s, v, 230, 10, 2, seed + 53);
                    let hair = grad_fbm2_tile(s, v, 420, 24, 2, seed + 59);
                    let gap = 1.0 - smoothstep(0.04, 0.26, a2 - a1);
                    let part = 1.0 - smoothstep(0.03, 0.32, b2 - b1);
                    let deep = smoothstep(0.42, 0.66, grad_fbm2_tile(s, v, 11, 3, 2, seed + 61));
                    // Here and there a whole bundle of strips has worn thin.
                    let worn = 1.0 - smoothstep(0.10, 0.42, grad_ridged2_tile(s, v, 9, 2, 2, seed + 63));
                    let h_val = (0.34 + 0.30 * ida + 0.22 * idb + 0.24 * thread + 0.20 * (hair - 0.5))
                        * (1.0 - gap * (0.35 + 0.45 * deep))
                        * (1.0 - 0.34 * part)
                        * (1.0 - 0.45 * worn);
                    (h_val, idb, gap * (0.45 + 0.5 * deep) + part * 0.35, thread * 0.55 + hair * 0.45)
                }
                BarkStyle::Ridged => {
                    // Each ridge is a bundle of strings, frayed at its edges. The strings run on through the furrows.
                    let form = &recipe.bark.ridges;
                    let (across, along) = (form.across.clamp(2, 60) as i32, form.along.clamp(1, 24) as i32);
                    let fbm = |fx: i32, fy: i32, octaves: u32, k: u32| grad_fbm2_tile(u, v, fx, fy, octaves, seed + k);
                    let s = u + ((fbm(3, along, 2, 37) - 0.5) * 0.32 + (fbm(8, along * 3, 3, 41) - 0.5) * 0.09) * form.weave + (fbm(40, 9, 2, 43) - 0.5) * 0.008;
                    let w = v + (fbm(across * 6, along * 3, 2, 67) - 0.5) * 0.30 / along as f32;
                    let (a1, a2, ida) = worley2_ext_tile(s, w, across, along, seed + 45);
                    let (b1, b2, idb) = worley2_ext_tile(s + 0.37, w + 0.21, across * 5, along * 5, seed + 47);
                    let thread = grad_ridged2_tile(s, v, across * 14, along * 9, 4, seed + 53);
                    let hair = grad_fbm2_tile(s, v, across * 41, along * 40, 3, seed + 59);
                    let wide = lerp(form.furrow[0], form.furrow[1], fbm(9, 2, 2, 61)).max(0.03);
                    let furrow = 1.0 - smoothstep(0.02, wide, a2 - a1);
                    let round = smoothstep(0.0, 0.62, a2 - a1).powf(0.6);
                    let part = (1.0 - smoothstep(0.03, 0.30, b2 - b1)) * form.fray;
                    let strings = (0.24 * (thread - 0.5) + 0.32 * (hair - 0.5)) * form.fray * 1.4;
                    let h_val = (0.26 + 0.46 * round + 0.10 * ida + 0.12 * idb) * (1.0 - form.depth * furrow) * (1.0 - 0.45 * part) + strings * (1.0 - 0.35 * furrow);
                    (h_val.max(0.0), 0.5 * ida + 0.5 * idb, (furrow * 0.95).max(part * 0.6), thread * 0.6 + hair * 0.4)
                }
                BarkStyle::WeatheredGrey | BarkStyle::FibrousFern => {
                    // Straight interwoven shredded vertical bark strips (100% periodic in U and V -> ZERO horizontal v=1 seam!)
                    let wave_v = (v * std::f32::consts::TAU).sin() * 0.008;
                    let u_p = u + drift_u * 1.05 + chip_u + wave_v;
                    let u_m = u - drift_u * 0.75 + chip_u * 0.85 - wave_v;
                    let (f1a, f2a, id_a) = worley2_ext_tile(u_p, v, 28, 4, seed + 37);
                    let id_s = lerp(0.5, id_a, smoothstep(0.03, 0.28, f2a - f1a));
                    let g1 = grad_ridged2_tile(u_p, v, 32, 4, 4, seed + 41);
                    let g2 = grad_ridged2_tile(u_m, v, 64, 8, 3, seed + 47);
                    let strip = smoothstep(0.12, 0.78, g1 * 0.58 + g2 * 0.42);
                    let h_val = strip * (0.62 + 0.26 * id_s) + fiber * 0.20 + micro * 0.08 + smoothstep(0.0, 0.45, f2a) * 0.04;
                    (h_val, id_s, 1.0 - strip, fiber)
                }
                BarkStyle::PalmRinged => {
                    // Bare palm wood: fine checks and nearly straight upright cracks. The mesh has the rings.
                    // The lowest tenth stays free of cracks: leafstalks wear it.
                    let clear = smoothstep(0.10, 0.17, v) * (1.0 - smoothstep(0.96, 1.0, v));
                    let mut crack = 0.0f32;
                    let column = (u * 14.0).floor() as i32;
                    for i in column - 1..=column + 1 {
                        let own = |k: i32| hash3(i.rem_euclid(14), k, 0, seed + 39);
                        let t = (v - own(1)).rem_euclid(1.0) / (0.10 + 0.32 * own(2));
                        if t < 1.0 {
                            let wander = (grad_fbm2_tile(own(3), v, 5, 11, 3, seed + 67) - 0.5) * 0.030;
                            let middle = (i as f32 + 0.15 + 0.7 * own(4)) / 14.0 + wander;
                            let half = (0.0008 + 0.0020 * own(5)) * (4.0 * t * (1.0 - t)).sqrt();
                            crack = crack.max(1.0 - smoothstep(half * 0.5, half * 1.6 + 0.0005, (u - middle).abs()));
                        }
                    }
                    let crack = crack * clear;
                    let bend = (grad_fbm2_tile(u, v, 7, 9, 3, seed + 15) - 0.5) * 0.05;
                    let (c1, c2, id) = worley2_ext_tile(u + bend, v, 52, 30, seed + 71);
                    let check = (1.0 - smoothstep(0.02, 0.14, c2 - c1)) * clear;
                    let blotch = grad_fbm2_tile(u, v, 5, 4, 3, seed + 73);
                    let h_val = 0.62 + (fiber - 0.5) * 0.22 + (micro - 0.5) * 0.10 + (sand - 0.5) * 0.08 - check * 0.06 - crack * 0.50;
                    (h_val, blotch * 0.7 + id * 0.3 * clear, (crack + check * 0.14).min(1.0), fiber)
                }
                BarkStyle::SucculentSkin => {
                    // Wrinkles run across the stem; scars are round, sunken and ringed.
                    let wrinkle = grad_ridged2_tile(u + chip_u * 2.0, v + chip_v * 3.0, 9, 46, 3, seed + 83);
                    let fine = grad_fbm2_tile(u, v, 90, 120, 2, seed + 97);
                    let (s1, _, sid) = worley2_ext_tile(u + chip_u * 3.0, v + chip_v * 3.0, 11, 13, seed + 101);
                    let size = if sid > 0.72 { (sid - 0.72) * 0.75 } else { 0.0 };
                    let scar = if size > 0.0 { 1.0 - smoothstep(size * 0.72, size, s1) } else { 0.0 };
                    let lip = if size > 0.0 { (1.0 - ((s1 - size * 1.12) / (size * 0.3)).abs()).max(0.0) } else { 0.0 };
                    let (f1, _, fid) = worley2_ext_tile(u, v, 70, 76, seed + 109);
                    let fleck = if fid > 0.72 { 1.0 - smoothstep(0.06, 0.12 + fine * 0.14, f1) } else { 0.0 };
                    let h_val = 0.55 + (wrinkle - 0.5) * 0.045 + (fine - 0.5) * 0.10 - scar * (0.24 + 0.2 * (chip_h - 0.5)) + lip * 0.12 + fleck * 0.05;
                    (h_val, fleck, scar.max(lip * 0.45), chip_h)
                }
                BarkStyle::Mottled => {
                    // Thin plates drop off one by one. Two layers of them, large and small, show bark of three ages.
                    let warp = |k: u32| (grad_fbm2_tile(u, v, 9, 7, 3, seed + k) - 0.5) * 0.10;
                    let (wu, wv) = (u + warp(11), v + warp(13));
                    let (a1, a2, ida) = worley2_ext_tile(wu, wv, 6, 4, seed + 17);
                    let (b1, b2, idb) = worley2_ext_tile(wu + 0.31, wv + 0.17, 13, 8, seed + 19);
                    let fallen = idb > 0.62;
                    let age = if fallen { (idb - 0.62) / 0.38 } else { ida };
                    let gap = if fallen { b2 - b1 } else { a2 - a1 };
                    let rim = 1.0 - smoothstep(0.0, 0.07, gap);
                    let pore = smoothstep(0.76, 0.90, grad_fbm2_tile(u, v, 70, 50, 2, seed + 23));
                    let h_val = 0.45 + 0.22 * age - 0.10 * rim - 0.05 * pore + (micro - 0.5) * 0.05;
                    (h_val, age, rim * 0.35 + pore * 0.25, grad_fbm2_tile(u, v, 24, 12, 3, seed + 29))
                }
                BarkStyle::Ribboned => {
                    // Strips let go one by one, narrow and very long. Each bares bark of its own age, streaked along the trunk.
                    let bend = (grad_fbm2_tile(u, v, 5, 2, 2, seed + 11) - 0.5) * 0.10 + (grad_fbm2_tile(u, v, 30, 6, 2, seed + 13) - 0.5) * 0.022;
                    let (wu, wv) = (u + bend, v + (grad_fbm2_tile(u, v, 12, 3, 2, seed + 15) - 0.5) * 0.30);
                    let (a1, a2, ida) = worley2_ext_tile(wu, wv, 11, 1, seed + 17);
                    let (b1, b2, idb) = worley2_ext_tile(wu + 0.31, wv + 0.17, 25, 2, seed + 19);
                    let fallen = idb > 0.70;
                    let age = if fallen { (idb - 0.70) / 0.30 } else { ida };
                    let gap = if fallen { b2 - b1 } else { a2 - a1 };
                    let rim = 1.0 - smoothstep(0.0, 0.06, gap);
                    let streak = grad_fbm2_tile(u + bend, v, 46, 3, 3, seed + 21);
                    let age = (age * 0.80 + (streak - 0.5) * 0.55 + 0.08).clamp(0.0, 1.0);
                    let h_val = 0.45 + 0.16 * age - 0.08 * rim + (micro - 0.5) * 0.04;
                    (h_val, age, rim * 0.30, streak * 0.6 + grad_fbm2_tile(u, v, 18, 5, 3, seed + 29) * 0.4)
                }
                BarkStyle::Blocky => {
                    // Blocks about as wide as tall, flat on top, with chipped edges and cracks that go deep.
                    let fbm = |fx: i32, fy: i32, octaves: u32, k: u32| grad_fbm2_tile(u, v, fx, fy, octaves, seed + k);
                    let nx = recipe.bark.blocks.clamp(4, 80) as i32;
                    let (ny, fine) = ((nx * 11 / 13).max(3), 13.0 / nx as f32);
                    let x = u + (fbm(6, 6, 2, 11) - 0.5) * 0.05 + (fbm(nx * 5 / 2, nx * 9 / 4, 3, 13) - 0.5) * 0.026 * fine;
                    let y = v + (fbm(6, 6, 2, 17) - 0.5) * 0.05 + (fbm(nx * 9 / 4, nx * 5 / 2, 3, 19) - 0.5) * 0.026 * fine;
                    let (gap, id) = upright_cells(x * nx as f32, y * ny as f32, nx, ny, 1.25, seed);
                    let f = flakes(x, y, nx * 5 / 2, nx * 9 / 4, seed + 71);
                    let open = smoothstep(0.28, 0.66, fbm(9, 9, 3, 107));
                    let cut = 1.0 - smoothstep(0.03, 0.15 + 0.12 * open, gap);
                    let grain = fbm(120, 90, 3, 101);
                    let h_val = (0.52 + 0.22 * smoothstep(0.05, 0.40, gap) + 0.10 * id + 0.18 * f.height) * (1.0 - 0.88 * cut) + (grain - 0.5) * 0.12 + (sand - 0.5) * 0.08;
                    (h_val, id * 0.6 + f.id * 0.4, cut * 0.9 + f.rim * 0.16 * (1.0 - cut), grain)
                }
                BarkStyle::GreenCulm => {
                    let streak = grad_fbm2_tile(u, v, 56, 3, 3, seed + 83);
                    let h_val = 0.60 + streak * 0.26 + micro * 0.10;
                    (h_val, streak, 0.0, streak)
                }
            };
            h_row[x] = h;
            pid_row[x] = pid.clamp(0.0, 1.0);
            fis_row[x] = fis.clamp(0.0, 1.0);
            fib_row[x] = fib.clamp(0.0, 1.0);
        }
    };

    if res <= 128 {
        height
            .chunks_mut(w)
            .zip(plate_id.chunks_mut(w))
            .zip(fissure_mask.chunks_mut(w))
            .zip(fiber_buf.chunks_mut(w))
            .enumerate()
            .for_each(|(y, (((hr, pr), fr), fbr))| eval_row(y, hr, pr, fr, fbr));
    } else {
        height
            .par_chunks_mut(w)
            .zip(plate_id.par_chunks_mut(w))
            .zip(fissure_mask.par_chunks_mut(w))
            .zip(fiber_buf.par_chunks_mut(w))
            .enumerate()
            .for_each(|(y, (((hr, pr), fr), fbr))| eval_row(y, hr, pr, fr, fbr));
    }

    // Unclipped height normalization strictly into [0.015, 0.985] (u8 [4..251]), mean ≈ 0.500, 0.00% clipped!
    let (min_h, max_h) = height
        .par_iter()
        .fold(
            || (f32::INFINITY, f32::NEG_INFINITY),
            |(mn, mx), &v| (mn.min(v), mx.max(v)),
        )
        .reduce(
            || (f32::INFINITY, f32::NEG_INFINITY),
            |(a0, a1), (b0, b1)| (a0.min(b0), a1.max(b1)),
        );
    let span = (max_h - min_h).max(1e-4);
    height.par_iter_mut().for_each(|v| {
        let norm = ((*v - min_h) / span).clamp(0.0, 1.0);
        *v = 0.015 + norm * 0.970;
    });
    let step = (height.len() / 16384).max(1);
    let mut lo = 0.15f32;
    let mut hi = 8.0f32;
    for _ in 0..14 {
        let mid = 0.5 * (lo + hi);
        let mut sum = 0.0f64;
        let mut cnt = 0usize;
        let mut idx = 0usize;
        while idx < height.len() {
            sum += height[idx].powf(mid) as f64;
            cnt += 1;
            idx += step;
        }
        let mean = sum / cnt.max(1) as f64;
        if mean > 0.5 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let gamma = 0.5 * (lo + hi);
    height
        .par_iter_mut()
        .for_each(|v| *v = (0.015 + v.powf(gamma) * 0.970).clamp(0.015, 0.985));

    // Pass 2 & 3: Resolution-independent multi-radius Sobel normals + horizon Crevice AO + Curvature + Weathering Albedo
    let mut albedo = ImageBuf::new(res, res);
    let mut normal = ImageBuf::new(res, res);
    let mut orm = ImageBuf::new(res, res);
    let mut height_img = ImageBuf::new(res, res);

    let res_scale = (res as f32 / 512.0).max(0.25);
    let r_meso = (res_scale * 2.5).round().max(2.0) as usize;
    let r_macro = (res_scale * 4.5).round().max(3.0) as usize;
    let _rough_base = recipe.bark.roughness;
    let moss_amt = recipe.bark.base_moss;
    let normal_str = match style {
        BarkStyle::BirchLenticel => 1.6,
        BarkStyle::FurrowedOak => 9.2,
        BarkStyle::WillowRidged
        | BarkStyle::WeatheredGrey
        | BarkStyle::FibrousFern
        | BarkStyle::CypressFibrous => 6.0,
        BarkStyle::Ridged => 9.0,
        BarkStyle::ScotsPinePlated => 8.6,
        BarkStyle::SpruceScaly => 6.8,
        BarkStyle::PalmRinged => 4.4,
        BarkStyle::GreenCulm => 1.5,
        BarkStyle::SmoothGrey => 1.4,
        BarkStyle::Mottled | BarkStyle::Ribboned => 2.6,
        BarkStyle::Blocky => 8.0,
        BarkStyle::SucculentSkin => 3.2,
    };

    let h_ref = &height;
    let pid_ref = &plate_id;
    let fis_ref = &fissure_mask;
    let fib_ref = &fiber_buf;
    let row_stride = w * 4;
    let bc = recipe.bark.base_color;
    let cc = recipe.bark.crevice_color;

    let pack_row = |y: usize, a_row: &mut [u8], n_row: &mut [u8], o_row: &mut [u8], h_row: &mut [u8]| {
        let vf = 1.0 - (y as f32 + 0.5) / w as f32;
        let ym1 = (y + w - 1) % w;
        let yp1 = (y + 1) % w;
        let ym2 = (y + w - r_meso) % w;
        let yp2 = (y + r_meso) % w;
        let ym3 = (y + w - r_macro) % w;
        let yp3 = (y + r_macro) % w;

        let inv_r2 = 1.0 / r_meso as f32;
        let inv_r3 = 1.0 / r_macro as f32;

        for x in 0..w {
            let uf = x as f32 / w as f32;
            let xm1 = (x + w - 1) % w;
            let xp1 = (x + 1) % w;
            let xm2 = (x + w - r_meso) % w;
            let xp2 = (x + r_meso) % w;
            let xm3 = (x + w - r_macro) % w;
            let xp3 = (x + r_macro) % w;

            let i = y * w + x;
            let px = x * 4;
            let h = h_ref[i];

            // Resolution-independent multi-radius Sobel gradient (identical crisp depth at 512px & 4096px!)
            let dx1 = (h_ref[y * w + xp1] - h_ref[y * w + xm1]) * 0.5
                + (h_ref[yp1 * w + xp1] - h_ref[yp1 * w + xm1]) * 0.25
                + (h_ref[ym1 * w + xp1] - h_ref[ym1 * w + xm1]) * 0.25;
            let dy1 = (h_ref[yp1 * w + x] - h_ref[ym1 * w + x]) * 0.5
                + (h_ref[yp1 * w + xp1] - h_ref[ym1 * w + xp1]) * 0.25
                + (h_ref[yp1 * w + xm1] - h_ref[ym1 * w + xm1]) * 0.25;

            let dx2 = (h_ref[y * w + xp2] - h_ref[y * w + xm2]) * inv_r2;
            let dy2 = (h_ref[yp2 * w + x] - h_ref[ym2 * w + x]) * inv_r2;

            let dx3 = (h_ref[y * w + xp3] - h_ref[y * w + xm3]) * inv_r3;
            let dy3 = (h_ref[yp3 * w + x] - h_ref[ym3 * w + x]) * inv_r3;

            // Crisp 1px-weighted resolution-invariant OpenGL +Y tangent-space normal (sharp ridges & cracks at 4K!)
            let fine_scale = res_scale.powf(0.68);
            let dx = (dx1 * 0.54 * fine_scale + (dx2 * 0.30 + dx3 * 0.16) * res_scale) * normal_str;
            let dy = (dy1 * 0.54 * fine_scale + (dy2 * 0.30 + dy3 * 0.16) * res_scale) * normal_str;
            let inv = 1.0 / (dx * dx + dy * dy + 1.0).sqrt();
            n_row[px] = to_u8((-dx * inv) * 0.5 + 0.5);
            n_row[px + 1] = to_u8((dy * inv) * 0.5 + 0.5);
            n_row[px + 2] = to_u8(inv * 0.5 + 0.5);
            n_row[px + 3] = 255;

            let hu = to_u8(h);
            h_row[px] = hu;
            h_row[px + 1] = hu;
            h_row[px + 2] = hu;
            h_row[px + 3] = 255;

            // Multi-radius Curvature & 8-Direction Horizon Crevice AO
            let ring_meso = [
                h_ref[y * w + xp2],
                h_ref[y * w + xm2],
                h_ref[yp2 * w + x],
                h_ref[ym2 * w + x],
                h_ref[yp2 * w + xp2],
                h_ref[ym2 * w + xm2],
                h_ref[yp2 * w + xm2],
                h_ref[ym2 * w + xp2],
            ];
            let ring_macro = [
                h_ref[y * w + xp3],
                h_ref[y * w + xm3],
                h_ref[yp3 * w + x],
                h_ref[ym3 * w + x],
                h_ref[yp3 * w + xp3],
                h_ref[ym3 * w + xm3],
                h_ref[yp3 * w + xm3],
                h_ref[ym3 * w + xp3],
            ];
            let mut sum_m = 0.0f32;
            let mut occ_m = 0.0f32;
            for k in 0..8 {
                sum_m += ring_meso[k] * 0.45 + ring_macro[k] * 0.55;
                occ_m += (ring_meso[k] - h).max(0.0) * 0.55 + (ring_macro[k] - h).max(0.0) * 0.45;
            }
            let h_avg = sum_m * 0.125;
            let curv = (h - h_avg).clamp(-0.5, 0.5);
            let horizon_occ = (occ_m * 0.125 * 3.2).clamp(0.0, 0.82);

            let pid = pid_ref[i];
            let fis = fis_ref[i];
            let fib = fib_ref[i];

            let ao = match style {
                BarkStyle::BirchLenticel => (0.48 + 0.52 * h - horizon_occ * 0.35).clamp(0.24, 1.0),
                BarkStyle::GreenCulm | BarkStyle::SucculentSkin => (0.80 + 0.20 * h).clamp(0.65, 1.0),
                _ => ((0.24 + 0.76 * h.powf(0.65)) * (1.0 - horizon_occ * 0.58)).clamp(0.14, 1.0),
            };

            // Macro organic grunge & clustered moss/lichen masks (eliminates uniform tiling!)
            let grunge = grad_fbm2_tile(uf, vf, 3, 3, 2, seed + 401);
            let moss_n = grad_fbm2_tile(uf, vf, 9, 9, 3, seed + 317);
            let lichen_n = grad_fbm2_tile(uf, vf, 16, 16, 3, seed + 353);
            let moss = smoothstep(0.68, 0.86, moss_n) * moss_amt * 0.45 * fis;
            let lichen = smoothstep(0.74, 0.87, lichen_n) * (0.35 + 0.65 * moss_amt) * smoothstep(0.35, 0.70, h);

            // Physically variegated matte roughness: dry furrowed bark [0.74..0.98] (kills plastic sheen on oak!)
            let rough = match style {
                BarkStyle::SucculentSkin => (0.54 + fis * 0.36 + (0.5 - h) * 0.16 + (grunge - 0.5) * 0.12).clamp(0.45, 0.96),
                BarkStyle::GreenCulm => (0.24 + (1.0 - h) * 0.16).clamp(0.20, 0.48),
                BarkStyle::BirchLenticel => (0.58 + fis * 0.38 + (0.5 - h) * 0.14).clamp(0.50, 0.96),
                _ => (0.86 + fis * 0.10 - curv.max(0.0) * 0.24 - (h - 0.55).max(0.0) * 0.14 + (grunge - 0.5) * 0.14 + moss * 0.08)
                    .clamp(0.74, 0.98),
            };
            o_row[px] = to_u8(ao);
            o_row[px + 1] = to_u8(rough);
            o_row[px + 2] = 0;
            o_row[px + 3] = 255;

            // Pass 3: Substance-grade multi-layer bark albedo synthesis!
            let plate_val = 0.84 + 0.32 * pid;
            let plate_warm = (pid - 0.5) * 0.12;
            let grain_mod = 0.88 + 0.24 * fib;
            let grunge_mod = 0.88 + 0.24 * grunge;

            let (mut r, mut g, mut b) = match style {
                BarkStyle::BirchLenticel => {
                    if fis > 0.34 {
                        // Crisp dark charcoal lenticels & curled peel under-shadows
                        let dark_t = smoothstep(0.34, 0.78, fis);
                        let inner_tan = [0.22, 0.14, 0.09];
                        let char_c = [0.045, 0.040, 0.036];
                        (
                            lerp(inner_tan[0], char_c[0], dark_t),
                            lerp(inner_tan[1], char_c[1], dark_t),
                            lerp(inner_tan[2], char_c[2], dark_t),
                        )
                    } else {
                        // Chalky papery white periderm w/ subtle warm cream undertones
                        let shade = (0.86 + h * 0.18) * grunge_mod;
                        (bc[0] * shade, bc[1] * shade * 0.99, bc[2] * shade * 0.96)
                    }
                }
                BarkStyle::ScotsPinePlated => {
                    // Old flakes weather grey; where one has dropped, the reddish layer below shows.
                    let fresh = smoothstep(0.52, 0.74, pid + (grunge - 0.5) * 0.5);
                    let tone = (0.50 + 0.75 * h) * (0.58 + 0.84 * fib) * (0.80 + 0.40 * grunge);
                    let (grey, red) = ([1.10, 1.10, 1.12], [1.28, 0.90, 0.74]);
                    let c: [f32; 3] = std::array::from_fn(|k| lerp(bc[k] * lerp(grey[k], red[k], fresh) * tone, cc[k] * 0.75, fis));
                    (c[0], c[1], c[2])
                }
                BarkStyle::CypressFibrous => {
                    // Silvery grey-brown on top, red-brown on a few fresh strips and down in the gaps.
                    let red = if pid < 0.15 { [1.08, 0.90, 0.77] } else { [1.0; 3] };
                    let tone = (0.66 + 0.55 * h) * (0.80 + 0.38 * fib) * (0.84 + 0.32 * grunge);
                    let gap = fis * (1.0 - smoothstep(0.35, 0.80, h));
                    let c: [f32; 3] = std::array::from_fn(|k| lerp(bc[k] * red[k] * tone, cc[k] * 0.8, gap));
                    (c[0], c[1], c[2])
                }
                BarkStyle::Ridged => {
                    // Weathered strings on the ridges, some of them fresh and red; the furrows are deep red-brown.
                    let red = if pid < 0.28 { [1.16, 0.88, 0.74] } else { [1.0; 3] };
                    let tone = (0.52 + 0.86 * h) * (0.72 + 0.56 * fib) * (0.84 + 0.32 * grunge);
                    let c: [f32; 3] = std::array::from_fn(|k| lerp(bc[k] * red[k] * tone, cc[k], fis * (1.0 - 0.5 * h)));
                    (c[0], c[1], c[2])
                }
                BarkStyle::SucculentSkin => {
                    // Dusty wax lies in patches; flecks are pale and scars are grey-brown cork.
                    let shade = (0.84 + h * 0.30) * (0.80 + 0.40 * grunge);
                    let wax = smoothstep(0.48, 0.74, grad_fbm2_tile(uf, vf, 6, 8, 3, seed + 421)) * 0.22;
                    let skin = [bc[0] * shade, bc[1] * shade, bc[2] * shade].map(|c| lerp(c, c * 0.8 + 0.055, wax));
                    let fleck = bc.map(|c| c * 1.35 + 0.015);
                    // Relative to the skin, so that it stays neutral wherever the stem is tinted.
                    let cork = bc.map(|c| c * (0.2 + 0.6 * fib));
                    let mix = |k: usize| lerp(lerp(skin[k], fleck[k], pid * 0.4), cork[k], fis * 0.92);
                    (mix(0), mix(1), mix(2))
                }
                BarkStyle::SpruceScaly => {
                    // Old scales weather grey; where one has dropped, the fresh red-brown shows.
                    let grey = (bc[0] + bc[1] + bc[2]) / 3.0;
                    let old = smoothstep(0.30, 0.72, pid + (grunge - 0.5) * 0.9);
                    let shade = (0.70 + 0.62 * h) * grunge_mod * (0.90 + 0.20 * fib);
                    let c: [f32; 3] = std::array::from_fn(|k| {
                        let scale = lerp(lerp(bc[k], grey, 0.22), grey * [1.10, 1.02, 0.94][k], old * 0.75);
                        lerp(scale * shade, cc[k] * 0.7, fis * 0.75)
                    });
                    (c[0], c[1], c[2])
                }
                BarkStyle::Mottled | BarkStyle::Ribboned => {
                    // Fresh bark is palest, the oldest plates are darkest.
                    let pale = bc.map(|c| c * 1.45 + 0.05);
                    let (young, old) = (smoothstep(0.36, 0.40, pid), smoothstep(0.70, 0.74, pid));
                    let tone = (0.86 + 0.28 * fib) * grunge_mod * (1.0 - 0.45 * fis);
                    let c: [f32; 3] = std::array::from_fn(|k| lerp(lerp(pale[k], bc[k], young), cc[k], old) * tone);
                    (c[0], c[1], c[2])
                }
                BarkStyle::GreenCulm => {
                    let shade = (0.72 + h * 0.42) * grunge_mod;
                    (bc[0] * shade, bc[1] * shade, bc[2] * shade)
                }
                BarkStyle::FurrowedOak => {
                    // Matte grey-brown cork, browner where a flake has come away, near black down in the furrows.
                    let open = smoothstep(0.10, 0.60, h) * (1.0 - fis * 0.62);
                    let algae = smoothstep(0.46, 0.68, grad_fbm2_tile(uf, vf, 4, 3, 4, seed + 431)) * moss_amt;
                    let grey = bc[0] * 0.30 + bc[1] * 0.45 + bc[2] * 0.25;
                    let pale = 0.35 + 0.40 * pid;
                    let tone = plate_val * grunge_mod * (0.42 + 0.72 * fib);
                    let green = [0.82, 1.06, 0.62];
                    let c: [f32; 3] = std::array::from_fn(|k| {
                        let cork = lerp(bc[k], grey, pale) * lerp(1.0, green[k], algae * 0.8);
                        lerp(cc[k] * 0.45, cork * tone, open)
                    });
                    (c[0], c[1], c[2])
                }
                _ => {
                    // Multi-layer oak/willow/spruce/cypress/maple: deep umber+phloem crevices -> variegated plates
                    let t = h.clamp(0.0, 1.0).powf(0.82);
                    let phloem_hint = if matches!(style, BarkStyle::FurrowedOak | BarkStyle::SpruceScaly | BarkStyle::WillowRidged) {
                        fis * 0.28
                    } else {
                        0.0
                    };
                    let deep_c = [
                        lerp(cc[0] * 0.85, 0.12, phloem_hint),
                        lerp(cc[1] * 0.82, 0.065, phloem_hint),
                        lerp(cc[2] * 0.80, 0.032, phloem_hint),
                    ];
                    let plate_c = [
                        bc[0] * 1.18 * plate_val * (1.0 + plate_warm),
                        bc[1] * 1.16 * plate_val,
                        bc[2] * 1.14 * plate_val * (1.0 - plate_warm * 0.6),
                    ];
                    (
                        lerp(deep_c[0], plate_c[0], t) * grain_mod * grunge_mod,
                        lerp(deep_c[1], plate_c[1], t) * grain_mod * grunge_mod,
                        lerp(deep_c[2], plate_c[2], t) * grain_mod * grunge_mod,
                    )
                }
            };

            // Sun-bleached weathered ash-grey / silver-tan highlights strictly on convex ridge crests!
            if !matches!(style, BarkStyle::BirchLenticel | BarkStyle::GreenCulm | BarkStyle::SucculentSkin | BarkStyle::Mottled | BarkStyle::Ribboned) {
                let crest = smoothstep(0.03, 0.22, curv) * (1.0 - fis * 0.7);
                if crest > 0.01 {
                    let luma = r * 0.299 + g * 0.587 + b * 0.114;
                    let bleached_r = lerp(r, luma * 1.36 + 0.045, 0.62);
                    let bleached_g = lerp(g, luma * 1.34 + 0.042, 0.62);
                    let bleached_b = lerp(b, luma * 1.28 + 0.038, 0.62);
                    let amt = (crest * 0.52).clamp(0.0, 0.52);
                    r = lerp(r, bleached_r, amt);
                    g = lerp(g, bleached_g, amt);
                    b = lerp(b, bleached_b, amt);
                }
            }

            // Deepen crevice cavity shadow subtly in albedo (keeps fissures crisp even in ambient shade!)
            let cav_darken = lerp(0.56, 1.0, ao);
            r *= cav_darken;
            g *= cav_darken;
            b *= cav_darken;

            // Clustered velvety crevice moss + pale crustose lichen colonies
            if moss > 0.02 && !matches!(style, BarkStyle::GreenCulm | BarkStyle::SucculentSkin) {
                let m = moss.clamp(0.0, 0.48);
                r = lerp(r, 0.11 * 0.7 + bc[0] * 0.3, m);
                g = lerp(g, 0.19 * 0.75 + bc[1] * 0.25, m);
                b = lerp(b, 0.055 * 0.75 + bc[2] * 0.25, m);
            }
            if lichen > 0.02 && !matches!(style, BarkStyle::GreenCulm | BarkStyle::BirchLenticel | BarkStyle::SucculentSkin) {
                let l = (lichen * 0.38).clamp(0.0, 0.35);
                r = lerp(r, 0.34, l);
                g = lerp(g, 0.38, l);
                b = lerp(b, 0.30, l);
            }

            a_row[px] = to_u8(linear_to_srgb(r));
            a_row[px + 1] = to_u8(linear_to_srgb(g));
            a_row[px + 2] = to_u8(linear_to_srgb(b));
            a_row[px + 3] = 255;
        }
    };

    if res <= 128 {
        albedo
            .data
            .chunks_mut(row_stride)
            .zip(normal.data.chunks_mut(row_stride))
            .zip(orm.data.chunks_mut(row_stride))
            .zip(height_img.data.chunks_mut(row_stride))
            .enumerate()
            .for_each(|(y, (((ar, nr), or), hr))| pack_row(y, ar, nr, or, hr));
    } else {
        albedo
            .data
            .par_chunks_mut(row_stride)
            .zip(normal.data.par_chunks_mut(row_stride))
            .zip(orm.data.par_chunks_mut(row_stride))
            .zip(height_img.data.par_chunks_mut(row_stride))
            .enumerate()
            .for_each(|(y, (((ar, nr), or), hr))| pack_row(y, ar, nr, or, hr));
    }

    (albedo, normal, orm, height_img)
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

/// Botanical leaf PBR synthesizer:
/// - Tapered curved midrib + arched forking pinnate secondary veins
/// - Polygonal reticulate tertiary network + domed puffy mesophyll areole cushions
/// - Resolution-independent multi-radius Sobel normal map
/// - Rich biological RGB albedo (translucent yellow-green veins, chlorophyll mottling, margin aging)
/// - Waxy cuticle vs matte fibrous vein roughness + inverse-thickness SSS map
fn bake_leaf_set(
    recipe: &SpeciesRecipe,
    season: Season,
    seed: u32,
    res: u32,
) -> (ImageBuf, ImageBuf, ImageBuf, ImageBuf) {
    let w = res as usize;
    let mut vein = vec![0.0f32; w * w];
    let mut cell_h = vec![0.0f32; w * w];
    let mut areole_id = vec![0.5f32; w * w];

    let is_conifer = matches!(
        recipe.foliage.leaf_shape,
        sylva_core::LeafShape::PineNeedleFascicle
            | sylva_core::LeafShape::SpruceNeedleSpray
            | sylva_core::LeafShape::CypressScale
    );
    let style = vein_style(recipe);
    let is_fleshy = style.map_or(matches!(recipe.solver, GrowthSolver::Succulent | GrowthSolver::Fungi), |s| s == VeinStyle::Plain);
    let is_monocot = style.map_or(matches!(recipe.solver, GrowthSolver::Grass | GrowthSolver::Palm), |s| s == VeinStyle::Along);
    let ivy = recipe.foliage.leaf_shape == sylva_core::LeafShape::IvyLobed;

    let eval_leaf = |y: usize, v_row: &mut [f32], c_row: &mut [f32], a_row: &mut [f32]| {
        let v = 1.0 - y as f32 / (w - 1).max(1) as f32;
        for x in 0..w {
            let u = x as f32 / (w - 1).max(1) as f32;
            let cx = (u - 0.5) * 2.0;
            if is_fleshy {
                let farina = grad_fbm2_tile(u, v, 10, 10, 2, seed + 29) * 0.06;
                v_row[x] = 0.0;
                c_row[x] = (0.50 + farina).clamp(0.0, 1.0);
                a_row[x] = 0.5 + farina;
                continue;
            }
            if style == Some(VeinStyle::Across) {
                // Fine veins side by side, a few of them stronger, that leave a stout midrib.
                let lines = grad_fbm2_tile(v, u, 90, 2, 2, seed + 31);
                let strong = (1.0 - (2.0 * (v * 34.0).fract() - 1.0).abs()).powi(4);
                let blotch = grad_fbm2_tile(u, v, 5, 7, 3, seed + 79);
                let keel = (-(cx.abs() - 0.02).max(0.0) * 40.0).exp();
                v_row[x] = (lines * 0.22 + strong * 0.20 + keel * 0.7).clamp(0.0, 1.0);
                c_row[x] = (0.25 + lines * 0.16 + strong * 0.14 + keel * 0.2).clamp(0.0, 1.0);
                a_row[x] = 0.3 + 0.4 * blotch;
                continue;
            }
            if is_monocot {
                // Crisp parallel longitudinal monocot veins + fine epidermal ridges
                let rib = grad_ridged2_tile(u, v, 44, 3, 2, seed + 31);
                let fine = grad_fbm2_tile(u, v, 88, 6, 2, seed + 71);
                // Strong ribs that show from a hand's breadth away, a keel along the middle, fine ones between.
                let strong = (1.0 - (2.0 * (u * 11.0).fract() - 1.0).abs()).powi(3);
                let keel = (-cx.abs() * 16.0).exp();
                v_row[x] = (rib * 0.22 + strong * 0.42 + keel * 0.55).clamp(0.0, 1.0);
                c_row[x] = (0.20 + rib * 0.16 + fine * 0.10 + strong * 0.34 + keel * 0.20).clamp(0.0, 1.0);
                a_row[x] = fine;
                continue;
            }
            if is_conifer {
                let stomata = (grad_fbm2_tile(u, v, 36, 4, 2, seed + 17) - 0.5) * 0.36;
                let waxy = grad_fbm2_tile(u, v, 14, 10, 2, seed + 61);
                let ridge = (-cx.abs() * 4.2).exp() * 0.42;
                v_row[x] = (ridge + stomata.max(0.0) * 0.45).clamp(0.0, 1.0);
                c_row[x] = (0.40 + ridge * 0.42 + stomata * 0.5 + waxy * 0.28).clamp(0.0, 1.0);
                a_row[x] = waxy;
                continue;
            }

            if ivy {
                let meso = grad_fbm2_tile(u, v, 9, 9, 3, seed + 79);
                let veins = fanned_veins(u, v, seed);
                v_row[x] = veins;
                c_row[x] = (0.45 + (meso - 0.5) * 0.10 - veins * 0.22).clamp(0.0, 1.0);
                a_row[x] = meso.clamp(0.0, 1.0);
                continue;
            }

            // C¹-continuous asymmetric alternating lateral venation + Worley cellular reticulation
            // (ZERO vertical midrib cliff seam at x = 50%!)
            let is_palmate = recipe.foliage.leaf_shape == sylva_core::LeafShape::MaplePalmate;
            if is_palmate {
                let mut pal_v = 0.0f32;
                let base_pt = (0.5f32, 0.08f32);
                let du0 = u - base_pt.0;
                let dv0 = v - base_pt.1;
                let r_p = (du0 * du0 + dv0 * dv0).sqrt().max(1e-4);
                let ang_p = du0.atan2(dv0);
                for lobe_a in [-1.361f32, -0.681, 0.0, 0.681, 1.361] {
                    let da = (ang_p - lobe_a).abs();
                    let w_rib = (-(da * r_p) * (48.0 + 32.0 * r_p)).exp();
                    pal_v = pal_v.max(w_rib * (1.0 - r_p * 0.14).max(0.0));
                }
                let web = grad_ridged2_tile(u, v, 24, 24, 2, seed + 43) * 0.14;
                let meso = grad_fbm2_tile(u, v, 14, 14, 3, seed + 79);
                let vv = (pal_v * 0.98 + web * 0.30).clamp(0.0, 1.0);
                v_row[x] = vv;
                c_row[x] = (pal_v * 0.68 + web * 0.16 + (meso - 0.5) * 0.14).clamp(0.0, 1.0);
                a_row[x] = meso.clamp(0.0, 1.0);
                continue;
            }
            // Side veins along the leaf: a narrow fern leaflet has many, and they lean less.
            let [pairs, steep, strength] = if recipe.solver == GrowthSolver::Fern { [17.0, 0.34, 1.0] } else { leaf_veins(recipe) };
            let mid_w = 52.0 + 135.0 * v;
            let warp = (grad_fbm2_tile(u, v, 3, 3, 3, seed) - 0.5) * 0.18;
            // Subtle organic S-curve midrib (never a dead-straight laser line!)
            let cx_w = cx + (v * std::f32::consts::PI).sin() * 0.028 + warp * 0.045;
            let ax_s = (cx_w * cx_w + 0.00055).sqrt();
            let midrib = (-(ax_s - 0.0235).max(0.0) * mid_w).exp() * (1.0 - 0.42 * v * v);

            let ax = (cx_w * cx_w + 0.00035).sqrt();
            let warp_lat = (grad_fbm2_tile(u + 0.13, v + 0.27, 4, 4, 3, seed + 17) - 0.5) * 0.24;
            let warp2 = (grad_fbm2_tile(u + 0.19, v + 0.31, 10, 10, 2, seed + 29) - 0.5) * 0.12;
            // Clean alternating per-side offset masked strictly inside midrib width (ZERO L-bend kink!)
            let side_shift = if cx_w >= 0.0 { 0.38 } else { 0.0 };
            let arch = ax.powf(1.52) * 2.95 + (ax * 3.2).sin() * 0.08;
            let sec_sharp = 44.0 + 38.0 * ax;

            let mid_fade = smoothstep(0.008, 0.022, cx_w.abs());
            let sec_c = v * pairs + side_shift - arch * steep + warp_lat * 0.58 + warp2 * 0.28;
            let sec_taper = (1.0 - ax * 0.18).max(0.0) * (v * 3.0).min(1.0);
            let sec = (-(sec_c - sec_c.round()).abs() * sec_sharp).exp() * sec_taper * strength;
            let pillow = (sec_c * std::f32::consts::PI).sin().abs().powf(0.62)
                * mid_fade
                * 0.14
                * (1.0 - ax * 0.28).max(0.0)
                * strength;

            // Omit periodic crossing `fork_c` lines; fine high-frequency capillary web provides organic anastomoses!
            let fork = 0.0f32;

            // Delicate capillary reticulate venation (zero visible stained-glass Voronoi facets!)
            let wu = (u + warp_lat * 0.09 + warp2 * 0.05).rem_euclid(1.0);
            let wv = (v + warp_lat * 0.08 + warp2 * 0.04).rem_euclid(1.0);
            let meso_m1 = grad_fbm2_tile(u, v, 6, 6, 3, seed + 79);
            let meso_m2 = grad_fbm2_tile(u, v, 20, 20, 2, seed + 131);
            let (wf1, wf2, _w_id) = worley2_ext_tile(wu, wv, 44, 52, seed + 43);
            let (qf1, qf2, _q_id) = worley2_ext_tile(wu, wv, 96, 112, seed + 89);
            let edge_tert = (-(wf2 - wf1) * 32.0).exp();
            let edge_quat = (-(qf2 - qf1) * 38.0).exp();
            let web_tert = edge_tert * 0.30 * mid_fade;
            let web_quat = edge_quat * 0.15 * mid_fade;
            let dome = ((wf2 - wf1) * 1.4).clamp(0.0, 1.0).powf(0.65) * 0.008 * mid_fade;

            let meso_mottle = meso_m1 * 0.68 + meso_m2 * 0.32;
            let fine_relief = dome + web_tert * 0.30 + web_quat * 0.16 + pillow;

            let primary_v = midrib.max(sec * 0.78);
            let vv = (primary_v + fork * 0.54 + web_tert * 0.55 + web_quat * 0.30).clamp(0.0, 1.0);
            v_row[x] = vv;
            c_row[x] = (midrib.max(sec * 0.74) * 0.42 + fork * 0.18 + fine_relief + meso_mottle * 0.08)
                .clamp(0.0, 1.0);
            a_row[x] = meso_mottle.clamp(0.0, 1.0);
        }
    };

    if res <= 128 {
        vein.chunks_mut(w)
            .zip(cell_h.chunks_mut(w))
            .zip(areole_id.chunks_mut(w))
            .enumerate()
            .for_each(|(y, ((vr, cr), ar))| eval_leaf(y, vr, cr, ar));
    } else {
        vein.par_chunks_mut(w)
            .zip(cell_h.par_chunks_mut(w))
            .zip(areole_id.par_chunks_mut(w))
            .enumerate()
            .for_each(|(y, ((vr, cr), ar))| eval_leaf(y, vr, cr, ar));
    }

    let mut albedo = ImageBuf::new(res, res);
    let mut normal = ImageBuf::new(res, res);
    let mut orm = ImageBuf::new(res, res);
    let mut sss = ImageBuf::new(res, res);
    let base = recipe.foliage.color_for_season(season);
    let rough_base = recipe.foliage.roughness;
    let res_scale = (res as f32 / 512.0).max(0.25);
    let r2 = (res_scale * 2.0).round().max(1.0) as usize;

    let v_ref = &vein;
    let c_ref = &cell_h;
    let a_ref = &areole_id;
    let row_stride = w * 4;

    let pale = if ivy { recipe.foliage.side_veins.map_or(0.2, |v| v[2]) } else { 0.0 };
    let pack_leaf = |y: usize, a_row: &mut [u8], n_row: &mut [u8], o_row: &mut [u8], s_row: &mut [u8]| {
        let ym1 = y.saturating_sub(1);
        let yp1 = (y + 1).min(w - 1);
        let ym2 = y.saturating_sub(r2);
        let yp2 = (y + r2).min(w - 1);
        let vf = 1.0 - y as f32 / (w - 1).max(1) as f32;
        let inv_r2 = 1.0 / r2 as f32;

        for x in 0..w {
            let xm1 = x.saturating_sub(1);
            let xp1 = (x + 1).min(w - 1);
            let xm2 = x.saturating_sub(r2);
            let xp2 = (x + r2).min(w - 1);
            let uf = x as f32 / (w - 1).max(1) as f32;
            let i = y * w + x;
            let px = x * 4;
            let vh = v_ref[i];
            let am = a_ref[i];

            // Resolution-independent calibrated OpenGL +Y Sobel normal (med Z ≈ 0.90!)
            let l_scale = res_scale.powf(0.45);
            let dx1 = (c_ref[y * w + xp1] - c_ref[y * w + xm1]) * 0.5;
            let dy1 = (c_ref[yp1 * w + x] - c_ref[ym1 * w + x]) * 0.5;
            let dx2 = (c_ref[y * w + xp2] - c_ref[y * w + xm2]) * inv_r2;
            let dy2 = (c_ref[yp2 * w + x] - c_ref[ym2 * w + x]) * inv_r2;
            let dx = (dx1 * 0.55 + dx2 * 0.45) * 4.2 * l_scale;
            let dy = (dy1 * 0.55 + dy2 * 0.45) * 4.2 * l_scale;
            let inv = 1.0 / (dx * dx + dy * dy + 1.0).sqrt();

            n_row[px] = to_u8((-dx * inv) * 0.5 + 0.5);
            n_row[px + 1] = to_u8((dy * inv) * 0.5 + 0.5);
            n_row[px + 2] = to_u8(inv * 0.5 + 0.5);
            n_row[px + 3] = 255;

            let ao = (0.68 + 0.32 * (1.0 - vh * 0.65)).clamp(0.54, 1.0);
            // Authentic matte-waxy oak/broadleaf cuticle: mesophyll [0.42..0.56] vs fibrous veins [0.68..0.82]!
            let r_floor = if is_conifer { 0.36 } else { 0.42 };
            let rough = (rough_base * 0.94 + (am - 0.5) * 0.20 + vh * 0.30).clamp(r_floor, 0.84);
            o_row[px] = to_u8(ao);
            o_row[px + 1] = to_u8(rough);
            o_row[px + 2] = 0;
            o_row[px + 3] = 255;

            // Rich botanical albedo: chlorophyll mottling (std >= 12), darker margin tint, micro-blemishes, crisp Runions veins
            let edge_d = ((uf - 0.5).abs() * 2.0).max(vf * 0.96);
            let edge_smooth = if style.is_some_and(|s| s != VeinStyle::Net) { 0.0 } else { smoothstep(0.58, 0.94, edge_d) };
            let speck = if am < 0.20 { (0.20 - am) * 1.6 * (0.40 + 0.60 * edge_smooth) } else { 0.0 };
            let mottle = (am - 0.5) * 0.55;
            let margin_dark = 1.0 - edge_smooth * 0.22;
            let vein_col = [
                lerp((base.x * 1.55 + 0.035).min(0.86), 0.34, pale),
                lerp((base.y * 1.40 + 0.035).min(0.88), 0.42, pale),
                lerp((base.z * 1.05 + 0.015).min(0.46), 0.22, pale),
            ];
            let lam_r = (base.x * (0.96 + mottle) + edge_smooth * 0.012 + speck * 0.14) * margin_dark;
            let lam_g = (base.y * (0.98 + mottle * 0.92) - speck * 0.05) * margin_dark;
            let lam_b = (base.z * (0.94 + mottle * 0.55) - speck * 0.025) * margin_dark;

            let v_mix = (vh * 0.78).clamp(0.0, 0.86);
            let r = lerp(lam_r, vein_col[0], v_mix);
            let g = lerp(lam_g, vein_col[1], v_mix);
            let b = lerp(lam_b, vein_col[2], v_mix);

            a_row[px] = to_u8(linear_to_srgb(r));
            a_row[px + 1] = to_u8(linear_to_srgb(g));
            a_row[px + 2] = to_u8(linear_to_srgb(b));
            a_row[px + 3] = 255;

            // Warm translucent vascular SSS mask with realistic blade-margin thinning & petiole-base thickening (no black ink veins!)
            let base_thick = (1.0 - smoothstep(0.0, 0.28, vf)) * 0.12;
            let edge_thin = smoothstep(0.45, 0.96, edge_d) * 0.12;
            let trans = (0.82 + (am - 0.5) * 0.12 - vh * 0.14 - base_thick + edge_thin).clamp(0.56, 0.94);
            // Thick leaves pass light only at their thin margins.
            let trans = if style == Some(VeinStyle::Plain) { 0.10 } else { trans };
            let tu8 = to_u8(trans);
            s_row[px] = tu8;
            s_row[px + 1] = tu8;
            s_row[px + 2] = tu8;
            s_row[px + 3] = 255;
        }
    };

    if res <= 128 {
        albedo
            .data
            .chunks_mut(row_stride)
            .zip(normal.data.chunks_mut(row_stride))
            .zip(orm.data.chunks_mut(row_stride))
            .zip(sss.data.chunks_mut(row_stride))
            .enumerate()
            .for_each(|(y, (((ar, nr), or), sr))| pack_leaf(y, ar, nr, or, sr));
    } else {
        albedo
            .data
            .par_chunks_mut(row_stride)
            .zip(normal.data.par_chunks_mut(row_stride))
            .zip(orm.data.par_chunks_mut(row_stride))
            .zip(sss.data.par_chunks_mut(row_stride))
            .enumerate()
            .for_each(|(y, (((ar, nr), or), sr))| pack_leaf(y, ar, nr, or, sr));
    }

    (albedo, normal, orm, sss)
}
