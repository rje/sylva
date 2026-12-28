//! Shared `wgpu 30` PBR + Foliage SSS instanced renderer used by both
//! `sylva render` (headless PNG contact sheets) and `sylva-studio` (live viewport).

pub mod visible;
pub use visible::use_gpu;
mod font;
pub mod lodcheck;
mod look;
pub mod pipeline;

pub use pipeline::{
    Camera, DiagMode, GpuAsset, RenderSceneSettings, Representation, SylvaRenderer, ViewportTarget,
};

pub use lodcheck::{check_lods, pairs, render_lod_strip, LodReport};

use anyhow::Result;
use glam::Vec3;
use image::{Rgba, RgbaImage};
use sylva_core::{GeneratedAsset, Season, SpeciesRecipe};
use sylva_growth::grow_plant;
use sylva_mesh::{mesh_plant, MeshOptions};

use look::{across, frame, Look};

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

/// Render a 1600×1600 2×2 contact sheet for one species: the whole plant from the side and from a corner, both next to a 1.8 m person
/// or a 0.5 m rod, then its foot and a close-up.
pub fn render_contact_sheet(
    renderer: &SylvaRenderer,
    asset: &GeneratedAsset,
) -> Result<RgbaImage> {
    let gpu = renderer.upload_asset(asset);
    let look = Look::new(asset);
    let tile = 800u32;
    let mut sheet = RgbaImage::from_pixel(tile * 2, tile * 2, Rgba([22, 26, 30, 255]));
    let whole = RenderSceneSettings::default();
    let close = RenderSceneSettings { show_mannequin: false, ..Default::default() };
    let (base, cutaway) = look.base();
    let detail = look.detail();

    let name = format!("{}  |  H={}", asset.species_id.to_uppercase(), fmt_height(asset.drawn_height()));
    let counts = format!(
        "PLACED:{}  STORED:{}  PARTS:{}  {:.1}MS",
        fmt_tris(asset.effective_triangles()),
        fmt_tris(asset.unique_triangles()),
        asset.prototypes.len(),
        asset.timings.total
    );
    let base_label = format!("BASE  |  {} ACROSS{}", fmt_height(across(&base)), if cutaway { "  |  LEAVES HIDDEN" } else { "" });
    let detail_label = format!("CLOSEUP  |  {} ACROSS", fmt_height(across(&detail)));

    let tiles = [
        (frame(look.all(), look.side()), whole.clone(), name),
        (frame(look.all(), look.corner()), whole, counts),
        (base, RenderSceneSettings { hide_foliage: cutaway, ..close.clone() }, base_label),
        (detail, close, detail_label),
    ];
    for (i, (cam, settings, label)) in tiles.iter().enumerate() {
        let mut img = renderer.render_to_image(&gpu, cam, tile, tile, settings)?;
        font::draw_badge(&mut img, 14, 14, label);
        blit(&mut sheet, &img, i as u32 % 2 * tile, i as u32 / 2 * tile);
    }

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
    let sum_asset = mesh_plant(sum_g, recipe, Season::Summer, MeshOptions::HERO.without_lods(), 0.0);
    let look = Look::new(&sum_asset);
    let cam = frame(look.all(), look.corner());

    for (i, &season) in Season::ALL.iter().enumerate() {
        let asset = if season == Season::Summer {
            sum_asset.clone()
        } else {
            let g = grow_plant(recipe, seed, recipe.age, season);
            mesh_plant(g, recipe, season, MeshOptions::HERO.without_lods(), 0.0)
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

    let assets: Vec<GeneratedAsset> = seeds
        .iter()
        .map(|&seed| {
            let recipe = &recipe.individual(seed);
            let g = grow_plant(recipe, seed, recipe.age, recipe.season);
            mesh_plant(g, recipe, recipe.season, MeshOptions::HERO.without_lods(), 0.0)
        })
        .collect();
    // One camera for every tile, so differences in size show.
    let looks: Vec<Look> = assets.iter().map(Look::new).collect();
    let cam = frame(looks.iter().flat_map(Look::all), looks[0].corner());
    for (i, (asset, &seed)) in assets.iter().zip(seeds).enumerate() {
        let gpu = renderer.upload_asset(asset);
        let mut img = renderer.render_to_image(&gpu, &cam, tile, tile, &settings)?;
        font::draw_badge(&mut img, 12, 12, &format!("{}  SEED {}", recipe.id.to_uppercase(), seed));
        blit(&mut strip, &img, i as u32 * tile, 0);
    }
    Ok(strip)
}

/// Render all given plants four to a row, with their totals in the last tile.
pub fn render_ecosystem_gallery(
    renderer: &SylvaRenderer,
    assets: &[GeneratedAsset],
) -> Result<RgbaImage> {
    let cols = 4u32;
    let rows = (assets.len() as u32 + 1).div_ceil(cols);
    let tile = 520u32;
    let mut grid = RgbaImage::from_pixel(cols * tile, rows * tile, Rgba([20, 24, 29, 255]));
    let settings = RenderSceneSettings::default();

    for (i, asset) in assets.iter().enumerate() {
        let gpu = renderer.upload_asset(asset);
        let look = Look::new(asset);
        let cam = frame(look.all(), look.corner());
        let mut img = renderer.render_to_image(&gpu, &cam, tile, tile, &settings)?;
        let (name, height) = (asset.species_id.to_uppercase(), fmt_height(asset.drawn_height()));
        let label = format!("{:02} {name} | {height} | {:.0}MS", i + 1, asset.timings.total);
        font::draw_badge(&mut img, 8, 10, &label);
        blit(&mut grid, &img, i as u32 % cols * tile, i as u32 / cols * tile);
    }

    let (lx, ly) = ((cols - 1) * tile, (rows - 1) * tile);
    let sum = |count: fn(&GeneratedAsset) -> usize| fmt_tris(assets.iter().map(count).sum());
    let totals = [
        format!("{} PLANTS", assets.len()),
        format!("{} TRIANGLES PLACED", sum(GeneratedAsset::effective_triangles)),
        format!("{} TRIANGLES STORED", sum(GeneratedAsset::unique_triangles)),
        "PERSON 1.8M  |  ROD 0.5M".to_string(),
    ];
    for (i, line) in totals.iter().enumerate() {
        font::draw_badge(&mut grid, lx + 28, ly + 40 + i as u32 * 45, line);
    }
    Ok(grid)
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
    let look = Look::new(asset);
    let cam = frame(look.all(), look.corner());

    let modes = [
        (DiagMode::WireframeDensity, 0, 0, format!("{} | WIREFRAME / DENSITY HEATMAP", asset.species_id.to_uppercase())),
        (DiagMode::PrototypeClusters, tile, 0, format!("PROTOTYPE CLUSTER IDS ({} PROTOS)", asset.prototypes.len())),
        (DiagMode::BranchOrderSkel, 0, tile, format!("BRANCH ORDER + USDSKEL ({} BONES)", asset.graph.skeleton.len())),
        (DiagMode::VoxelLightOcclusion, tile, tile, "VOXEL LIGHT / OCCLUSION RANK FIELD".to_string()),
    ];
    for (mode, ox, oy, label) in modes {
        let s = RenderSceneSettings {
            diag_mode: mode,
            hide_foliage: mode == DiagMode::BranchOrderSkel,
            ..Default::default()
        };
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

fn blit(dst: &mut RgbaImage, src: &RgbaImage, ox: u32, oy: u32) {
    for y in 0..src.height() {
        for x in 0..src.width() {
            dst.put_pixel(ox + x, oy + y, *src.get_pixel(x, y));
        }
    }
}
