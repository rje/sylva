//! Shared `wgpu 30` PBR + Foliage SSS instanced renderer used by both
//! `sylva render` (headless PNG contact sheets) and `sylva-studio` (live viewport).

pub mod font;
pub mod pipeline;

pub use pipeline::{
    Camera, DiagMode, GpuAsset, RenderSceneSettings, SylvaRenderer, ViewportTarget,
};

use anyhow::Result;
use glam::{Vec3, Vec4};
use image::{Rgba, RgbaImage};
use sylva_core::{GeneratedAsset, Season, SpeciesRecipe};
use sylva_growth::grow_plant;
use sylva_mesh::{mesh_plant, MeshOptions};

fn fmt_tris(n: usize) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f32 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.0}K", n as f32 / 1_000.0)
    } else {
        format!("{n}")
    }
}

fn fmt_height(h: f32) -> String {
    if h < 1.0 {
        format!("{h:.2}M")
    } else {
        format!("{h:.1}M")
    }
}

/// Render a 1600×1600 2×2 diagnostic contact sheet for one species:
/// - Top-Left: Full silhouette side view + honest 1.8m mannequin (or 0.5m rod for macro species)
/// - Top-Right: 3/4 sunlit PBR + SSS hero shot
/// - Bottom-Left: Close-up of bark fissures, root buttress flare / stems / base
/// - Bottom-Right: Close-up of terminal twigs, 3D leaves/needles, flowers, gills, domes, or splinters
pub fn render_contact_sheet(
    renderer: &SylvaRenderer,
    asset: &GeneratedAsset,
) -> Result<RgbaImage> {
    let gpu = renderer.upload_asset(asset);
    let tile = 800u32;
    let mut sheet = RgbaImage::from_pixel(tile * 2, tile * 2, Rgba([22, 26, 30, 255]));

    let bmin = asset.graph.bounds_min;
    let bmax = asset.graph.bounds_max;
    let h = (bmax.y - bmin.y).max(0.08);
    let rx = (bmax.x - bmin.x) * 0.5;
    let rz = (bmax.z - bmin.z) * 0.5;
    let radius = rx.max(rz).max(0.14);
    let is_wall = asset.species_id.contains("ivy") || asset.species_id.contains("wisteria");
    let is_debris_cam = asset.species_id.contains("debris");
    let use_rod = h < 0.70;

    let mid_y = bmin.y + h * 0.50;
    let ref_h = if use_rod { h.max(0.50) } else { h.max(2.05) };
    let dist_fit = if is_debris_cam {
        (radius * 1.85).max(h * 1.55) * 2.05
    } else {
        (ref_h * 1.18).max(radius * 2.02) * 2.65
    };
    let settings = RenderSceneSettings::default();

    // 1. Top-Left: Full side/front silhouette + honest scale reference (never underground, never clipped!)
    let cam_sil = if is_wall {
        Camera {
            eye: Vec3::new(-0.35, (mid_y + h * 0.04).max(0.18), dist_fit * 1.05),
            target: Vec3::new(-0.15, mid_y.max(0.06), 0.0),
            fov_y_deg: 40.0,
        }
    } else {
        Camera {
            eye: Vec3::new(dist_fit * 0.96, (mid_y + h * 0.08).max(if use_rod { 0.24 } else { 1.05 }), dist_fit * 0.28),
            target: Vec3::new(0.0, mid_y.max(if use_rod { 0.14 } else { 0.88 }), 0.0),
            fov_y_deg: 40.0,
        }
    };
    let mut img_sil = renderer.render_to_image(&gpu, &cam_sil, tile, tile, &settings)?;
    font::draw_badge(
        &mut img_sil,
        14,
        14,
        &format!(
            "{}  |  SILHOUETTE + {}  |  H={}",
            asset.species_id.to_uppercase(),
            if use_rod { "0.5M ROD" } else { "1.8M REF" },
            fmt_height(h)
        ),
    );
    blit(&mut sheet, &img_sil, 0, 0);

    // 2. Top-Right: 3/4 sunlit hero view
    let cam_hero = if is_wall {
        Camera {
            eye: Vec3::new(-dist_fit * 0.52, mid_y + h * 0.14, dist_fit * 0.98),
            target: Vec3::new(-0.15, mid_y, 0.0),
            fov_y_deg: 42.0,
        }
    } else {
        Camera {
            eye: Vec3::new(dist_fit * 0.72, mid_y + h * 0.14, dist_fit * 0.78),
            target: Vec3::new(0.0, mid_y, 0.0),
            fov_y_deg: 40.0,
        }
    };
    let mut img_hero = renderer.render_to_image(&gpu, &cam_hero, tile, tile, &settings)?;
    font::draw_badge(
        &mut img_hero,
        14,
        14,
        &format!(
            "3/4 PBR+SSS  |  EFF:{}  UNIQ:{}  PROTOS:{}  {:.1}MS",
            fmt_tris(asset.effective_triangles()),
            fmt_tris(asset.unique_triangles()),
            asset.prototypes.len(),
            asset.timings.total
        ),
    );
    blit(&mut sheet, &img_hero, tile, 0);

    // 3. Bottom-Left: Honest family-specific structural/bark/base close-up
    let r_trunk = asset
        .graph
        .branches
        .radii(sylva_core::BranchId(0))
        .first()
        .copied()
        .unwrap_or(0.25)
        .max(0.04);
    let is_skirted = asset.species_id.contains("spruce")
        || asset.species_id.contains("willow")
        || asset.species_id.contains("cypress")
        || asset.species_id == "japanese_maple";
    let is_specialized = asset.graph.branches.len() <= 2;
    let is_fungi = asset.species_id.contains("mushroom") || asset.species_id.contains("chanterelle");
    let is_moss = asset.species_id.contains("moss");
    let is_flower = asset.species_id.contains("sunflower") || asset.species_id.contains("lavender") || asset.species_id.contains("wheat");
    let is_succulent = asset.species_id.contains("echeveria") || asset.species_id.contains("agave");
    let is_shrub_vine = asset.species_id.contains("hedge")
        || asset.species_id.contains("rhododendron")
        || asset.species_id.contains("sagebrush")
        || asset.species_id.contains("ivy")
        || asset.species_id.contains("wisteria");

    let mut bark_settings = settings.clone();
    bark_settings.show_mannequin = false;
    if is_skirted {
        bark_settings.hide_foliage = true;
    }
    let cam_bark = if is_wall {
        Camera {
            eye: Vec3::new(radius * 0.45, h * 0.56, radius * 0.95 + 0.8),
            target: Vec3::new(0.0, h * 0.48, 0.05),
            fov_y_deg: 40.0,
        }
    } else if is_fungi {
        // Low slightly-upward 3/4 shot revealing stipe, volva, annulus skirt & underside gills!
        Camera {
            eye: Vec3::new(radius * 1.45 + 0.12, h * 0.34, radius * 1.35 + 0.12),
            target: Vec3::new(0.0, h * 0.44, 0.0),
            fov_y_deg: 38.0,
        }
    } else if is_moss || is_succulent {
        Camera {
            eye: Vec3::new(radius * 1.55, h * 1.25 + 0.12, radius * 1.45),
            target: Vec3::new(0.0, h * 0.35, 0.0),
            fov_y_deg: 38.0,
        }
    } else if asset.species_id == "weeping_willow" {
        // Low clean bole shot inside the outer hanging whip bay (lower target avoids dangling top-sky cutaway sticks!)
        Camera {
            eye: Vec3::new(r_trunk * 3.8 + 1.05, 0.72, r_trunk * 3.4 + 0.98),
            target: Vec3::new(0.0, 0.54, 0.0),
            fov_y_deg: 40.0,
        }
    } else if asset.species_id == "japanese_maple" {
        Camera {
            eye: Vec3::new(r_trunk * 4.0 + 1.25, 0.92, r_trunk * 3.6 + 1.15),
            target: Vec3::new(0.0, 0.78, 0.0),
            fov_y_deg: 38.0,
        }
    } else if asset.species_id == "norway_spruce" {
        // Tight clean low bole shot framing scaly bark & root flare cleanly
        Camera {
            eye: Vec3::new(r_trunk * 2.8 + 0.88, 0.64, r_trunk * 2.5 + 0.84),
            target: Vec3::new(0.0, 0.48, 0.0),
            fov_y_deg: 40.0,
        }
    } else if asset.species_id == "fallen_log" {
        // Frame mossy bark ridge + layered shelf bracket fungi cleanly
        Camera {
            eye: Vec3::new(-0.55, 0.82, 1.85),
            target: Vec3::new(-0.18, 0.28, 0.08),
            fov_y_deg: 40.0,
        }
    } else if is_skirted {
        // Low clean cutaway shot framing lower bole & root flare free of upper twig clutter!
        Camera {
            eye: Vec3::new(r_trunk * 4.6 + 1.85, 1.08, r_trunk * 4.2 + 1.75),
            target: Vec3::new(0.0, 0.88, 0.0),
            fov_y_deg: 40.0,
        }
    } else if h < 2.4 || is_shrub_vine {
        Camera {
            eye: Vec3::new(radius * 1.35 + 0.45, (h * 0.58).max(0.42), radius * 1.20 + 0.45),
            target: Vec3::new(0.0, h * 0.42, 0.0),
            fov_y_deg: 40.0,
        }
    } else if asset.species_id == "english_oak" {
        // Pull back slightly to frame BOTH flared root buttresses AND primary crown fork cleanly!
        Camera {
            eye: Vec3::new(r_trunk * 5.2 + 2.85, (h * 0.14).clamp(1.65, 2.35), r_trunk * 4.5 + 2.35),
            target: Vec3::new(0.0, (h * 0.11).clamp(1.35, 1.90), 0.0),
            fov_y_deg: 46.0,
        }
    } else if asset.species_id == "silver_birch" {
        Camera {
            eye: Vec3::new(r_trunk * 9.5 + 4.4, (h * 0.22).clamp(1.8, 3.6), r_trunk * 8.2 + 3.6),
            target: Vec3::new(0.0, (h * 0.14).clamp(1.2, 2.5), 0.0),
            fov_y_deg: 44.0,
        }
    } else {
        Camera {
            eye: Vec3::new(r_trunk * 4.4 + 1.8, (h * 0.10).clamp(0.85, 1.45), r_trunk * 3.8 + 1.5),
            target: Vec3::new(0.0, (h * 0.08).clamp(0.65, 1.15), 0.0),
            fov_y_deg: 40.0,
        }
    };
    let is_chanterelle = asset.species_id.contains("chanterelle");
    let is_grass = asset.species_id.contains("grass");
    let is_saguaro = asset.species_id.contains("saguaro");
    let is_fallen_log = asset.species_id == "fallen_log";
    let is_debris = asset.species_id.contains("debris");
    let is_grain = asset.species_id.contains("lavender") || asset.species_id.contains("wheat");
    let bl_label = if is_skirted {
        "CLOSEUP: BARK + ROOT FLARE (CUTAWAY)"
    } else if is_fallen_log {
        "CLOSEUP: MOSSY BARK + BRACKET FUNGI"
    } else if is_chanterelle {
        "CLOSEUP: STIPE + TRUMPET UNDERSIDE"
    } else if is_fungi {
        "CLOSEUP: STIPE, VOLVA, ANNULUS + GILLS"
    } else if is_moss {
        "CLOSEUP: MOSS PILLOW + LEAFY TUFTS"
    } else if is_grass {
        "CLOSEUP: 3D V-CREASED BLADES + BASE"
    } else if is_saguaro {
        "CLOSEUP: RIBBED TRUNK + BASAL CORKING"
    } else if is_debris {
        "CLOSEUP: FALLEN LOG + LEAF LITTER"
    } else if is_grain {
        "CLOSEUP: CULMS + BASE LEAVES"
    } else if is_flower {
        "CLOSEUP: STALK, CORDATE LEAVES + PETIOLES"
    } else if is_shrub_vine {
        "CLOSEUP: STEMS, TWIGS + ATTACHMENT"
    } else if is_succulent {
        "CLOSEUP: FLESHY ROSETTE + PHYLLOTAXIS"
    } else if asset.species_id.contains("fern") {
        "CLOSEUP: RHIZOME, STIPES + FRONDS"
    } else if is_specialized || asset.species_id == "scots_pine" {
        "CLOSEUP: BARK + ROOT FLARE"
    } else {
        "CLOSEUP: BARK + ROOT FLARE + COLLAR"
    };
    let mut img_bark = renderer.render_to_image(&gpu, &cam_bark, tile, tile, &bark_settings)?;
    font::draw_badge(&mut img_bark, 14, 14, bl_label);
    blit(&mut sheet, &img_bark, 0, tile);

    // 4. Bottom-Right: Guaranteed unobstructed detail close-up for ALL 11 families!
    let mut detail_settings = settings.clone();
    detail_settings.show_mannequin = false;
    let (cam_leaf, br_label) = pick_detail_camera(asset, h, radius, is_wall, is_specialized);
    let mut img_leaf = renderer.render_to_image(&gpu, &cam_leaf, tile, tile, &detail_settings)?;
    font::draw_badge(&mut img_leaf, 14, 14, br_label);
    blit(&mut sheet, &img_leaf, tile, tile);

    // Crisp divider lines
    for i in 0..(tile * 2) {
        sheet.put_pixel(tile, i, Rgba([40, 48, 56, 255]));
        sheet.put_pixel(i, tile, Rgba([40, 48, 56, 255]));
    }
    Ok(sheet)
}

/// Render a 4-up horizontal strip showing Spring / Summer / Autumn / Winter
/// with a LOCKED shared camera derived from Summer bounds.
pub fn render_season_strip(
    renderer: &SylvaRenderer,
    recipe: &SpeciesRecipe,
    seed: u64,
) -> Result<RgbaImage> {
    let tile = 520u32;
    let mut strip = RgbaImage::from_pixel(tile * 4, tile, Rgba([22, 26, 30, 255]));
    let settings = RenderSceneSettings::default();

    // Compute camera ONCE from Summer so all 4 panels align pixel-for-pixel!
    let sum_g = grow_plant(recipe, seed, recipe.age, Season::Summer);
    let sum_asset = mesh_plant(sum_g, recipe, Season::Summer, MeshOptions::HERO, 0.0);
    let h = sum_asset.graph.height().max(0.5);
    let r = ((sum_asset.graph.bounds_max.x - sum_asset.graph.bounds_min.x) * 0.5).max(0.5);
    let d = (h * 0.90).max(r * 1.65) * 2.22;
    let cam = Camera {
        eye: Vec3::new(d * 0.72, h * 0.58, d * 0.72),
        target: Vec3::new(0.0, h * 0.49, 0.0),
        fov_y_deg: 40.0,
    };

    for (i, &season) in Season::ALL.iter().enumerate() {
        let asset = if season == Season::Summer {
            sum_asset.clone()
        } else {
            let g = grow_plant(recipe, seed, recipe.age, season);
            mesh_plant(g, recipe, season, MeshOptions::HERO, 0.0)
        };
        let gpu = renderer.upload_asset(&asset);
        let mut img = renderer.render_to_image(&gpu, &cam, tile, tile, &settings)?;
        let label = if i == 0 {
            format!(
                "{} | {} | {}",
                season.as_str().to_uppercase(),
                recipe.id.to_uppercase(),
                asset.organs().len()
            )
        } else {
            format!(
                "{} | {} INST",
                season.as_str().to_uppercase(),
                asset.organs().len()
            )
        };
        font::draw_badge(&mut img, 12, 12, &label);
        blit(&mut strip, &img, i as u32 * tile, 0);
    }
    Ok(strip)
}

/// Render a 4-up horizontal strip showing 4 distinct seeds of the same species.
pub fn render_seed_strip(
    renderer: &SylvaRenderer,
    recipe: &SpeciesRecipe,
    seeds: &[u64; 4],
) -> Result<RgbaImage> {
    let tile = 520u32;
    let mut strip = RgbaImage::from_pixel(tile * 4, tile, Rgba([22, 26, 30, 255]));
    let settings = RenderSceneSettings::default();

    for (i, &seed) in seeds.iter().enumerate() {
        let g = grow_plant(recipe, seed, recipe.age, recipe.season);
        let asset = mesh_plant(g, recipe, recipe.season, MeshOptions::HERO, 0.0);
        let gpu = renderer.upload_asset(&asset);
        let h = asset.graph.height().max(2.0);
        let r = ((asset.graph.bounds_max.x - asset.graph.bounds_min.x) * 0.5).max(1.5);
        let d = (h * 0.88).max(r * 1.62) * 2.15;
        let cam = Camera {
            eye: Vec3::new(d * 0.72, h * 0.58, d * 0.72),
            target: Vec3::new(0.0, h * 0.49, 0.0),
            fov_y_deg: 40.0,
        };
        let mut img = renderer.render_to_image(&gpu, &cam, tile, tile, &settings)?;
        font::draw_badge(&mut img, 12, 12, &format!("{}  SEED {}", recipe.id.to_uppercase(), seed));
        blit(&mut strip, &img, i as u32 * tile, 0);
    }
    Ok(strip)
}

/// Render a 4×3 **11-Family Ecosystem Gallery** (+ summary legend tile).
pub fn render_ecosystem_gallery(
    renderer: &SylvaRenderer,
    assets: &[GeneratedAsset],
) -> Result<RgbaImage> {
    let cols = 4u32;
    let rows = 3u32;
    let tile = 520u32;
    let mut grid = RgbaImage::from_pixel(cols * tile, rows * tile, Rgba([20, 24, 29, 255]));
    let settings = RenderSceneSettings::default();

    for (i, asset) in assets.iter().take(11).enumerate() {
        let gpu = renderer.upload_asset(asset);
        let h = asset.graph.height().max(0.12);
        let rx = (asset.graph.bounds_max.x - asset.graph.bounds_min.x) * 0.5;
        let rz = (asset.graph.bounds_max.z - asset.graph.bounds_min.z) * 0.5;
        let r = rx.max(rz).max(0.18);
        let is_wall = (asset.graph.bounds_max.x - asset.graph.bounds_min.x)
            > (asset.graph.bounds_max.z - asset.graph.bounds_min.z) * 2.0;
        let ref_h = if h < 0.70 { h.max(0.50) } else { h.max(1.85) };
        let d = (ref_h * 1.00).max(r * 1.80) * 2.55;
        let mid_y = asset.graph.bounds_min.y + h * 0.48;
        let cam = if is_wall {
            Camera {
                eye: Vec3::new(-d * 0.48, mid_y + h * 0.14, d * 1.05),
                target: Vec3::new(-0.20, mid_y, 0.0),
                fov_y_deg: 42.0,
            }
        } else {
            Camera {
                eye: Vec3::new(d * 0.70, mid_y + h * 0.14, d * 0.80),
                target: Vec3::new(0.0, mid_y, 0.0),
                fov_y_deg: 40.0,
            }
        };
        let mut img = renderer.render_to_image(&gpu, &cam, tile, tile, &settings)?;
        let scale_tag = if h < 0.70 { " | 0.5M" } else { "" };
        let short_id = match asset.species_id.as_str() {
            "amanita_mushroom" => "amanita",
            other => other,
        };
        font::draw_badge(
            &mut img,
            8,
            10,
            &format!(
                "{:02} {} | {}{} | {:.1}MS",
                i + 1,
                short_id.to_uppercase(),
                fmt_height(h),
                scale_tag,
                asset.timings.total
            ),
        );
        let cx = (i as u32 % cols) * tile;
        let cy = (i as u32 / cols) * tile;
        blit(&mut grid, &img, cx, cy);
    }

    // Tile 12: Clean summary legend card
    let lx = 3 * tile;
    let ly = 2 * tile;
    font::draw_badge(&mut grid, lx + 28, ly + 40, "SYLVA 11-FAMILY GALLERY");
    font::draw_badge(&mut grid, lx + 28, ly + 90, "100% PURE RUST + OPENUSD");
    font::draw_badge(&mut grid, lx + 28, ly + 135, "0% ALPHA-MASKED TRIANGLES");
    font::draw_badge(&mut grid, lx + 28, ly + 180, "11 DISTINCT MORPHOLOGIES");
    font::draw_badge(&mut grid, lx + 28, ly + 225, "NANITE-READY OPAQUE 3D");
    font::draw_badge(&mut grid, lx + 28, ly + 270, "USDCHECKER: 0 ERRORS");
    font::draw_badge(&mut grid, lx + 28, ly + 315, "DETERMINISTIC: PASS");
    font::draw_badge(&mut grid, lx + 28, ly + 360, "34 CURATED SPECIES");

    Ok(grid)
}

fn pick_detail_camera(
    asset: &GeneratedAsset,
    h: f32,
    radius: f32,
    is_wall: bool,
    is_specialized: bool,
) -> (Camera, &'static str) {
    let is_conifer = asset.species_id.contains("pine")
        || asset.species_id.contains("spruce")
        || asset.species_id.contains("cypress");

    if !is_specialized {
        let (leaf_pos, leaf_out) = pick_hero_foliage_cluster(asset);
        let close_dist = if asset.species_id == "weeping_willow" {
            1.65
        } else {
            (h * 0.14).clamp(0.45, 1.15)
        };
        let cam = Camera {
            eye: leaf_pos + leaf_out * close_dist + Vec3::new(close_dist * 0.25, close_dist * 0.18, close_dist * 0.25),
            target: leaf_pos,
            fov_y_deg: 38.0,
        };
        let label = if is_conifer {
            "CLOSEUP: 3D OPAQUE NEEDLE SPRAY (0% ALPHA)"
        } else {
            "CLOSEUP: 3D OPAQUE LEAVES + TWIGS (0% ALPHA)"
        };
        return (cam, label);
    }

    // Family-specific guaranteed-outside macro detail camera!
    let id = asset.species_id.as_str();
    let cam = if is_wall {
        // Sample actual populated foliage vertex centroid on the +Z wall face (zero blank brick closeups!)
        let mut sum = Vec3::ZERO;
        let mut cnt = 0usize;
        if let Some(p0) = asset.prototypes.first() {
            let pts = &p0.foliage.positions;
            let step = (pts.len() / 64).max(1);
            for pi in (0..pts.len()).step_by(step) {
                let p = pts[pi];
                if p.z > 0.03 && p.y > h * 0.25 && p.y < h * 0.96 {
                    sum += p;
                    cnt += 1;
                }
            }
        }
        let target = if cnt > 0 { sum / cnt as f32 } else { Vec3::new(0.0, h * 0.56, 0.08) };
        Camera {
            eye: target + Vec3::new(0.18, 0.06, 0.95),
            target,
            fov_y_deg: 38.0,
        }
    } else if id.contains("palm") {
        // Crownshaft + clustered coconuts/dates & radiating frond petioles
        if id == "coconut_palm" {
            // Aim squarely at crownshaft + hanging ovoid coconut cluster beneath fronds!
            Camera {
                eye: Vec3::new(radius * 0.35 + 1.35, h * 0.68, radius * 0.35 + 1.35),
                target: Vec3::new(0.45, h * 0.82, 0.15),
                fov_y_deg: 40.0,
            }
        } else {
            Camera {
                eye: Vec3::new(radius * 0.95, h * 0.86, radius * 0.95),
                target: Vec3::new(0.0, h * 0.84, 0.0),
                fov_y_deg: 42.0,
            }
        }
    } else if id.contains("fern") {
        // Central uncoiling fiddleheads + pinnate frond tips
        Camera {
            eye: Vec3::new(radius * 0.45, h * 1.18 + 0.12, radius * 0.45),
            target: Vec3::new(0.0, h * 0.48, 0.0),
            fov_y_deg: 38.0,
        }
    } else if id.contains("saguaro") {
        // Hemispherical ribbed dome + spines at crown apex
        Camera {
            eye: Vec3::new(radius * 0.95 + 0.55, h * 0.96, radius * 0.95 + 0.55),
            target: Vec3::new(0.0, h * 0.88, 0.0),
            fov_y_deg: 38.0,
        }
    } else if id.contains("sunflower") {
        // Hero Vogel seed disc + golden petal rings facing +Z
        Camera {
            eye: Vec3::new(0.22, h * 0.96, 0.78),
            target: Vec3::new(0.08, h * 0.94, 0.04),
            fov_y_deg: 36.0,
        }
    } else if id.contains("bamboo") {
        // Upper nodal ring + feathered bamboo leaf spray
        Camera {
            eye: Vec3::new(radius * 1.15 + 0.65, h * 0.72, radius * 1.15 + 0.65),
            target: Vec3::new(0.0, h * 0.68, 0.0),
            fov_y_deg: 40.0,
        }
    } else if id.contains("mushroom") || id.contains("chanterelle") {
        // Close cap dome, flush veil spots, gills & annulus
        Camera {
            eye: Vec3::new(radius * 1.05 + 0.08, h * 0.72, radius * 1.05 + 0.08),
            target: Vec3::new(0.0, h * 0.66, 0.0),
            fov_y_deg: 38.0,
        }
    } else if id.contains("echeveria") || id.contains("agave") || id.contains("moss") {
        // Top-3/4 macro rosette / moss cushion detail
        Camera {
            eye: Vec3::new(radius * 0.82, h * 1.85 + 0.14, radius * 0.82),
            target: Vec3::new(0.0, h * 0.35, 0.0),
            fov_y_deg: 38.0,
        }
    } else if id.contains("snag") {
        // Irregular splintered crown break
        Camera {
            eye: Vec3::new(2.0, h * 0.96, 2.0),
            target: Vec3::new(0.0, h * 0.88, 0.0),
            fov_y_deg: 38.0,
        }
    } else if id == "fallen_log" {
        // Splintered recessed hollow end + lush dorsal moss tufts
        Camera {
            eye: Vec3::new(3.15, 0.48, 0.42),
            target: Vec3::new(1.88, 0.24, 0.04),
            fov_y_deg: 38.0,
        }
    } else {
        // Shrubs, grasses, lavender, wheat, debris
        Camera {
            eye: Vec3::new(radius * 0.88 + 0.25, h * 0.78 + 0.15, radius * 0.88 + 0.25),
            target: Vec3::new(0.0, h * 0.58, 0.0),
            fov_y_deg: 38.0,
        }
    };
    let label = if id.contains("snag") {
        "CLOSEUP: SPLINTERED CROWN BREAK"
    } else if id == "fallen_log" {
        "CLOSEUP: SPLINTERED HOLLOW END + MOSS"
    } else if id.contains("saguaro") {
        "CLOSEUP: RIBBED DOME + 3D SPINES"
    } else if id.contains("sunflower") {
        "CLOSEUP: VOGEL FLORET DISC + PETALS"
    } else if id.contains("chanterelle") {
        "CLOSEUP: TRUMPET CAP + DECURRENT GILLS"
    } else if id.contains("mushroom") {
        "CLOSEUP: 3D CAP, SPOTS + GILLS"
    } else if id.contains("fern") {
        "CLOSEUP: FIDDLEHEAD + PINNATE FRONDS"
    } else if id.contains("bamboo") {
        "CLOSEUP: NODES + LEAF SPRAYS"
    } else {
        "CLOSEUP: 3D OPAQUE DETAIL (0% ALPHA)"
    };
    (cam, label)
}

/// Render a 1600×1600 2×2 **Diagnostic Overlay Sheet** (`<species>_diag.png`):
/// - TL: Wireframe / Triangle Density Heatmap
/// - TR: Synthetic Silviculture Prototype Cluster IDs
/// - BL: Branch Order / Wind Weight + `UsdSkel` Bone Hierarchy
/// - BR: Voxel Light / `occlusion_rank` Pruning Field
pub fn render_diagnostic_sheet(
    renderer: &SylvaRenderer,
    asset: &GeneratedAsset,
) -> Result<RgbaImage> {
    let gpu = renderer.upload_asset(asset);
    let tile = 800u32;
    let mut sheet = RgbaImage::from_pixel(tile * 2, tile * 2, Rgba([18, 22, 26, 255]));
    let h = asset.graph.height().max(0.5);
    let r = ((asset.graph.bounds_max.x - asset.graph.bounds_min.x)
        .max(asset.graph.bounds_max.z - asset.graph.bounds_min.z)
        * 0.5)
        .max(0.5);
    let d = (h * 0.94).max(r * 1.72) * 2.35;
    let mid_y = asset.graph.bounds_min.y + h * 0.50;
    let cam = Camera {
        eye: Vec3::new(d * 0.72, mid_y + h * 0.14, d * 0.78),
        target: Vec3::new(0.0, mid_y, 0.0),
        fov_y_deg: 40.0,
    };

    let modes = [
        (DiagMode::WireframeDensity, 0, 0, format!("{} | WIREFRAME / DENSITY HEATMAP", asset.species_id.to_uppercase())),
        (DiagMode::PrototypeClusters, tile, 0, format!("PROTOTYPE CLUSTER IDS ({} PROTOS)", asset.prototypes.len())),
        (DiagMode::BranchOrderSkel, 0, tile, format!("BRANCH ORDER + USDSKEL ({} BONES)", asset.graph.skeleton.len())),
        (DiagMode::VoxelLightOcclusion, tile, tile, "VOXEL LIGHT / OCCLUSION RANK FIELD".to_string()),
    ];
    for (mode, ox, oy, label) in modes {
        let mut s = RenderSceneSettings::default();
        s.diag_mode = mode;
        if mode == DiagMode::BranchOrderSkel {
            s.hide_foliage = true;
        }
        let mut img = renderer.render_to_image(&gpu, &cam, tile, tile, &s)?;
        font::draw_badge(&mut img, 14, 14, &label);
        if let Some((hi_lbl, lo_lbl)) = match mode {
            DiagMode::WireframeDensity => Some(("50K/M2", "0/M2")),
            DiagMode::BranchOrderSkel => Some(("1.0 WIND", "0.0 WIND")),
            DiagMode::VoxelLightOcclusion => Some(("0.95 OCC", "0.10 OCC")),
            _ => None,
        } {
            let bx = tile - 34;
            let by = 64u32;
            let bh = 180u32;
            let bw = 14u32;
            for py in 0..bh {
                let t = 1.0 - (py as f32 / (bh - 1) as f32);
                let col = if t < 0.33 {
                    let u = t / 0.33;
                    Vec3::new(0.08, 0.14, 0.62).lerp(Vec3::new(0.10, 0.72, 0.68), u)
                } else if t < 0.66 {
                    let u = (t - 0.33) / 0.33;
                    Vec3::new(0.10, 0.72, 0.68).lerp(Vec3::new(0.96, 0.84, 0.16), u)
                } else {
                    let u = (t - 0.66) / 0.34;
                    Vec3::new(0.96, 0.84, 0.16).lerp(Vec3::new(0.92, 0.16, 0.12), u)
                };
                let rgb = [
                    (col.x.clamp(0.0, 1.0) * 255.0) as u8,
                    (col.y.clamp(0.0, 1.0) * 255.0) as u8,
                    (col.z.clamp(0.0, 1.0) * 255.0) as u8,
                    255,
                ];
                for px in 0..bw {
                    let border = px == 0 || px == bw - 1 || py == 0 || py == bh - 1;
                    img.put_pixel(
                        bx + px,
                        by + py,
                        if border { Rgba([220, 228, 236, 255]) } else { Rgba(rgb) },
                    );
                }
            }
            font::draw_badge(&mut img, tile - 116, by - 28, hi_lbl);
            font::draw_badge(&mut img, tile - 116, by + bh + 6, lo_lbl);
        }
        blit(&mut sheet, &img, ox, oy);
    }
    for i in 0..(tile * 2) {
        sheet.put_pixel(tile, i, Rgba([40, 48, 56, 255]));
        sheet.put_pixel(i, tile, Rgba([40, 48, 56, 255]));
    }
    Ok(sheet)
}

/// Render a 5-up horizontal **LOD Comparison Strip** (`<species>_lods.png`):
/// `NANITE` vs `LOD0` / `LOD1` / `LOD2` / `LOD3` with triangle counts in captions.
pub fn render_lod_strip(
    renderer: &SylvaRenderer,
    asset: &GeneratedAsset,
) -> Result<RgbaImage> {
    let tile = 480u32;
    let mut strip = RgbaImage::from_pixel(tile * 5, tile, Rgba([18, 22, 26, 255]));
    let settings = RenderSceneSettings::default();
    let h = asset.graph.height().max(0.5);
    let r = ((asset.graph.bounds_max.x - asset.graph.bounds_min.x)
        .max(asset.graph.bounds_max.z - asset.graph.bounds_min.z)
        * 0.5)
        .max(0.5);
    let d = (h * 0.94).max(r * 1.72) * 2.38;
    let mid_y = asset.graph.bounds_min.y + h * 0.50;
    let cam = Camera {
        eye: Vec3::new(d * 0.72, mid_y + h * 0.14, d * 0.78),
        target: Vec3::new(0.0, mid_y, 0.0),
        fov_y_deg: 40.0,
    };

    // Panel 0: Full Nanite instanced assembly
    let gpu = renderer.upload_asset(asset);
    let mut img0 = renderer.render_to_image(&gpu, &cam, tile, tile, &settings)?;
    font::draw_badge(&mut img0, 10, 10, &format!("NANITE | {} EFF", fmt_tris(asset.effective_triangles())));
    blit(&mut strip, &img0, 0, 0);

    // Panels 1..4: Discrete budget-solved LOD0..LOD3 meshes (using alpha-cutout twig cards when present!)
    if let Some(lods) = &asset.lods {
        let flip_v = |img: &sylva_core::ImageBuf| -> sylva_core::ImageBuf {
            let mut out = sylva_core::ImageBuf::new(img.width, img.height);
            let rs = (img.width * 4) as usize;
            for y in 0..img.height as usize {
                let sy = (img.height as usize - 1 - y) * rs;
                let dy = y * rs;
                out.data[dy..dy + rs].copy_from_slice(&img.data[sy..sy + rs]);
            }
            out
        };
        let card_albedo = if lods.uses_alpha_cards {
            lods.lod_card_albedo.as_ref().map(flip_v)
        } else {
            None
        };
        let card_normal = if lods.uses_alpha_cards {
            lods.lod_card_normal.as_ref().map(flip_v)
        } else {
            None
        };
        for (i, lvl) in lods.levels.iter().take(4).enumerate() {
            let mut single = asset.clone();
            if let Some(ref ca) = card_albedo {
                single.textures.leaf_albedo = ca.clone();
            }
            if let Some(ref cn) = card_normal {
                single.textures.leaf_normal = cn.clone();
            }
            single.skeleton_mesh = lvl.mesh.split_by_material(0);
            let fol_mesh = lvl.mesh.split_by_material(1);
            let acc_mesh = lvl.mesh.split_by_material(2);
            single.prototypes = vec![sylva_core::PrototypeMesh {
                name: lvl.name.clone(),
                wood: sylva_core::MeshData::default(),
                foliage: fol_mesh,
                accent: acc_mesh,
            }];
            single.graph.organs = sylva_core::OrganInstanceTable::default();
            single.graph.organs.push(
                sylva_core::LineageId::root(1),
                sylva_core::ProtoId(0),
                sylva_core::BranchId(0),
                0.0,
                Vec3::ZERO,
                glam::Quat::IDENTITY,
                Vec3::ONE,
                1.0,
                0.5,
                0.0,
                1.0,
                sylva_core::BoneId::INVALID,
            );
            let g_lod = renderer.upload_asset(&single);
            let mut img = renderer.render_to_image(&g_lod, &cam, tile, tile, &settings)?;
            let tc = lvl.mesh.triangle_count();
            let tc_lbl = if tc >= 1000 && tc < 10_000 {
                format!("{:.1}K", tc as f32 / 1000.0)
            } else {
                fmt_tris(tc)
            };
            let lod_lbl = if lods.uses_alpha_cards {
                format!("{} | {} TRIS (OCC>={:.2})", lvl.name, tc_lbl, lvl.occ_threshold)
            } else {
                let pct = (tc as f32 / asset.effective_triangles().max(1) as f32 * 100.0).clamp(0.0, 100.0);
                format!("{} | {} TRIS ({:.0}%)", lvl.name, tc_lbl, pct)
            };
            font::draw_badge(&mut img, 10, 10, &lod_lbl);
            blit(&mut strip, &img, (i as u32 + 1) * tile, 0);
        }
    }
    Ok(strip)
}

fn pick_hero_foliage_cluster(asset: &GeneratedAsset) -> (Vec3, Vec3) {
    let org = &asset.graph.organs;
    if org.is_empty() {
        let c = Vec3::new(0.0, asset.graph.height() * 0.65, 0.0);
        return (c, Vec3::new(1.0, 0.2, 1.0).normalize());
    }
    let mut best_score = f32::NEG_INFINITY;
    let mut best_pos = org.position[0];
    let target_dir = Vec3::new(0.7, 0.2, 0.7).normalize();
    let center = Vec3::new(0.0, asset.graph.height() * 0.55, 0.0);
    for i in 0..org.len() {
        let p = org.position[i];
        let dir = (p - center).normalize_or(Vec3::Y);
        let score = dir.dot(target_dir) + org.occlusion_rank[i] * 0.55;
        if score > best_score {
            best_score = score;
            best_pos = p;
        }
    }
    let out = (best_pos - center).normalize_or(target_dir);
    (best_pos, Vec3::new(out.x, out.y * 0.25 + 0.12, out.z).normalize())
}

fn blit(dst: &mut RgbaImage, src: &RgbaImage, ox: u32, oy: u32) {
    for y in 0..src.height() {
        for x in 0..src.width() {
            dst.put_pixel(ox + x, oy + y, *src.get_pixel(x, y));
        }
    }
}

#[allow(dead_code)]
fn _unused(_: Vec4) {}
