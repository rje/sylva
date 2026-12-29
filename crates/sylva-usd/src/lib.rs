#![recursion_limit = "256"]
//! Pure-Rust OpenUSD layered exporter powered by `openusd 0.9.0` (zero C++).
//!
//! Produces composition-ready packages (standard, `lod`, `--target ue5.7`, and optional `.usdz`):
//! - `<species>.usda`: entry point with `kind = "component"`, `assetInfo`, `payload`,
//!   and real `profile` (`nanite`|`lod`) + `season` (`spring`..`winter`) VariantSets
//! - `layers/prototypes.usdc`: opaque 3D twig/frond/spray prototypes (omitted if empty)
//! - `layers/skel.usdc`: `UsdSkel` structural bone rig + mass/COM/wind-area/stiffness attrs
//! - `layers/geo_nanite.usdc`: `TrunkAndBoughs` + `CanopyInstancer` (+ UE5.7 `NaniteAssembly*API` under `--target ue5.7`)
//! - `layers/geo_lod.usdc`: budget-solved `LOD0`–`LOD3` meshes + `Impostor` card
//! - `layers/mtl.usda`: dual **`MaterialX` (`ND_standard_surface_surfaceshader`) + `UsdPreviewSurface`**
//!   binding ALL 8 procedural PBR maps (`albedo`, `normal`, `orm`, `height`, `sss`)
//! - `textures/*.png`: 4K/2K production PBR source maps (`bark_*` + `leaf_*`)

use anyhow::{Context, Result};
use glam::Mat4;
use openusd::gf;
use openusd::sdf::{
    self, AssetPath, ChildrenKey, FieldKey, LayerOffset, ListOp, Payload, Reference, SpecType,
    Specifier, Variability,
};
use openusd::tf;
use openusd::usda::TextWriter;
use openusd::usdc::CrateWriter;
use openusd::usdz::ArchiveWriter;
use openusd::vt::{self, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use sylva_core::{GeneratedAsset, MeshData, Season, SpeciesRecipe, TargetProfile, tint_reference};

#[derive(Clone, Copy, Debug)]
pub struct ExportOptions {
    pub target: TargetProfile,
    pub write_usdz: bool,
    pub include_impostor: bool,
    /// Emit `NaniteAssemblyExternalRefAPI` `/Game/...` paths on inline prototypes (default false for clean drop-in import).
    pub ue_external_refs: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            target: TargetProfile::Nanite,
            write_usdz: false,
            include_impostor: true,
            ue_external_refs: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ExportReport {
    pub root_usda: PathBuf,
    pub usdz_path: Option<PathBuf>,
    pub files: Vec<PathBuf>,
    pub bytes_total: u64,
}

/// Convenience wrapper with default export options.
pub fn export_asset(
    asset: &GeneratedAsset,
    recipe: &SpeciesRecipe,
    out_dir: &Path,
) -> Result<ExportReport> {
    export_asset_with_options(asset, recipe, out_dir, ExportOptions::default())
}

/// Export a complete layered OpenUSD asset package (and optional `.usdz`) into `out_dir`.
pub fn export_asset_with_options(
    asset: &GeneratedAsset,
    recipe: &SpeciesRecipe,
    out_dir: &Path,
    opts: ExportOptions,
) -> Result<ExportReport> {
    let layers_dir = out_dir.join("layers");
    let tex_dir = out_dir.join("textures");
    std::fs::create_dir_all(&layers_dir)?;
    std::fs::create_dir_all(&tex_dir)?;

    let root_name = sanitize_ident(&asset.species_id);
    let root_usda = out_dir.join(format!("{}.usda", asset.species_id));
    let mtl_path = layers_dir.join("mtl.usda");
    let mtl_impostor_path = layers_dir.join("mtl_impostor.usda");
    let protos_path = layers_dir.join("prototypes.usdc");
    let skel_path = layers_dir.join("skel.usdc");
    let geo_path = layers_dir.join("geo_nanite.usdc");
    let lod_path = layers_dir.join("geo_lod.usda");
    let lod_meshes_path = layers_dir.join("lod_meshes.usdc");
    let recipe_path = out_dir.join("recipe.toml");
    let has_protos = !asset.prototypes.is_empty();
    let has_lods = asset.lods.is_some();
    let has_any_foliage = asset.prototypes.iter().any(|p| !p.foliage.is_empty())
        || asset
            .lods
            .as_ref()
            .is_some_and(|l| l.levels.iter().any(|lvl| lvl.mesh.mat_ids.contains(&1)));
    let write_skel = !recipe.is_static && !asset.graph.skeleton.is_empty();
    let foliage_tiles_uv = has_any_foliage
        && asset
            .prototypes
            .iter()
            .any(|p| p.foliage.uvs.iter().any(|uv| uv.x.abs() > 1.05 || uv.y.abs() > 1.05));
    let has_impostor_atlas = opts.include_impostor
        && asset
            .lods
            .as_ref()
            .and_then(|l| l.impostor_atlas.as_ref())
            .is_some();
    let has_impostor_normal = opts.include_impostor
        && asset
            .lods
            .as_ref()
            .and_then(|l| l.impostor_normal.as_ref())
            .is_some();
    let has_lod_cards = asset
        .lods
        .as_ref()
        .is_some_and(|l| l.uses_alpha_cards && l.lod_card_albedo.is_some());
    let has_impostor_spring = opts.include_impostor
        && asset
            .lods
            .as_ref()
            .and_then(|l| l.impostor_atlas_spring.as_ref())
            .is_some();
    let has_impostor_autumn = opts.include_impostor
        && asset
            .lods
            .as_ref()
            .and_then(|l| l.impostor_atlas_autumn.as_ref())
            .is_some();
    let has_impostor_winter = opts.include_impostor
        && asset
            .lods
            .as_ref()
            .and_then(|l| l.impostor_atlas_winter.as_ref())
            .is_some();
    let has_impostor_normal_winter = opts.include_impostor
        && asset
            .lods
            .as_ref()
            .and_then(|l| l.impostor_normal_winter.as_ref())
            .is_some();
    let impostor_path = tex_dir.join("impostor_atlas.png");
    let impostor_normal_path = tex_dir.join("impostor_normal.png");
    let impostor_normal_os_path = tex_dir.join("impostor_normal_os.png");
    let impostor_depth_path = tex_dir.join("impostor_depth.png");
    let impostor_depth_winter_path = tex_dir.join("impostor_depth_winter.png");
    let impostor_orm_path = tex_dir.join("impostor_orm.png");
    let impostor_orm_winter_path = tex_dir.join("impostor_orm_winter.png");
    let impostor_sss_path = tex_dir.join("impostor_sss.png");
    let impostor_normal_winter_path = tex_dir.join("impostor_normal_winter.png");
    let has_impostor_normal_os = opts.include_impostor
        && asset.lods.as_ref().and_then(|l| l.impostor_normal_os.as_ref()).is_some();
    let has_impostor_depth = opts.include_impostor
        && asset.lods.as_ref().and_then(|l| l.impostor_depth.as_ref()).is_some();
    let has_impostor_depth_winter = opts.include_impostor
        && asset.lods.as_ref().and_then(|l| l.impostor_depth_winter.as_ref()).is_some();
    let impostor_sun: Vec<_> = asset
        .lods
        .iter()
        .filter(|_| opts.include_impostor)
        .flat_map(|l| [("impostor_sun.png", &l.impostor_sun), ("impostor_sun_winter.png", &l.impostor_sun_winter)])
        .filter_map(|(name, img)| Some((tex_dir.join(name), img.as_ref()?)))
        .collect();
    let has_impostor_orm = opts.include_impostor
        && asset.lods.as_ref().and_then(|l| l.impostor_orm.as_ref()).is_some();
    let has_impostor_orm_winter = opts.include_impostor
        && asset.lods.as_ref().and_then(|l| l.impostor_orm_winter.as_ref()).is_some();
    let has_impostor_sss = opts.include_impostor
        && asset.lods.as_ref().and_then(|l| l.impostor_sss.as_ref()).is_some();
    let impostor_maps = ImpostorMaps {
        atlas: has_impostor_atlas,
        normal: has_impostor_normal,
        normal_os: has_impostor_normal_os,
        depth: has_impostor_depth,
        orm: has_impostor_orm,
        sss: has_impostor_sss,
    };
    let lod_card_albedo_path = tex_dir.join("lod_card_albedo.png");
    let lod_card_normal_path = tex_dir.join("lod_card_normal.png");
    let lod_card_orm_path = tex_dir.join("lod_card_orm.png");
    let has_lod_card_orm = has_lod_cards
        && asset.lods.as_ref().and_then(|l| l.lod_card_orm.as_ref()).is_some();
    let impostor_meta_path = out_dir.join("impostor_meta.json");
    let manifest_path = out_dir.join("manifest.json");
    let impostor_spring_path = tex_dir.join("impostor_atlas_spring.png");
    let impostor_autumn_path = tex_dir.join("impostor_atlas_autumn.png");
    let impostor_winter_path = tex_dir.join("impostor_atlas_winter.png");
    let has_debris = !asset.debris_mesh.is_empty();
    let debris_path = layers_dir.join("debris.usdc");
    let has_accent = asset.prototypes.iter().any(|p| !p.accent.is_empty())
        || asset.skeleton_mesh.mat_ids.contains(&2)
        || asset
            .lods
            .as_ref()
            .is_some_and(|l| l.levels.iter().any(|lvl| lvl.mesh.mat_ids.contains(&2)));
    let accent_base = glam::Vec3::splat(sylva_core::ACCENT_REF);

    // Write textures + all layers in parallel!
    std::thread::scope(|s| -> Result<()> {
        let h_tex = s.spawn(|| -> Result<()> {
            if has_any_foliage {
                asset
                    .textures
                    .write_all(&tex_dir)
                    .map_err(|e| anyhow::anyhow!("Failed writing textures: {e}"))?;
            } else {
                asset
                    .textures
                    .write_bark_only(&tex_dir)
                    .map_err(|e| anyhow::anyhow!("Failed writing bark textures: {e}"))?;
            }
            if has_accent {
                asset.textures.write_accent(&tex_dir).map_err(|e| anyhow::anyhow!("Failed writing accent textures: {e}"))?;
            }
            if has_impostor_atlas
                && let Some(atlas) = asset.lods.as_ref().and_then(|l| l.impostor_atlas.as_ref()) {
                    atlas
                        .write_png(&impostor_path)
                        .map_err(|e| anyhow::anyhow!("Failed writing impostor_atlas.png: {e}"))?;
                }
            if has_impostor_normal
                && let Some(norm) = asset.lods.as_ref().and_then(|l| l.impostor_normal.as_ref()) {
                    norm
                        .write_png_rgb8(&impostor_normal_path)
                        .map_err(|e| anyhow::anyhow!("Failed writing impostor_normal.png: {e}"))?;
                }
            if has_impostor_normal_os
                && let Some(nos) = asset.lods.as_ref().and_then(|l| l.impostor_normal_os.as_ref()) {
                    nos.write_png_rgb8(&impostor_normal_os_path)
                        .map_err(|e| anyhow::anyhow!("Failed writing impostor_normal_os.png: {e}"))?;
                }
            if has_impostor_depth
                && let Some(dep) = asset.lods.as_ref().and_then(|l| l.impostor_depth.as_ref()) {
                    dep.write_png_l8(&impostor_depth_path)
                        .map_err(|e| anyhow::anyhow!("Failed writing impostor_depth.png: {e}"))?;
                }
            if has_impostor_depth_winter
                && let Some(dep) = asset.lods.as_ref().and_then(|l| l.impostor_depth_winter.as_ref()) {
                    dep.write_png_l8(&impostor_depth_winter_path)
                        .map_err(|e| anyhow::anyhow!("Failed writing impostor_depth_winter.png: {e}"))?;
                }
            if has_impostor_orm
                && let Some(orm) = asset.lods.as_ref().and_then(|l| l.impostor_orm.as_ref()) {
                    orm.write_png_rgb8(&impostor_orm_path)
                        .map_err(|e| anyhow::anyhow!("Failed writing impostor_orm.png: {e}"))?;
                }
            if has_impostor_orm_winter
                && let Some(orm) = asset.lods.as_ref().and_then(|l| l.impostor_orm_winter.as_ref()) {
                    orm.write_png_rgb8(&impostor_orm_winter_path)
                        .map_err(|e| anyhow::anyhow!("Failed writing impostor_orm_winter.png: {e}"))?;
                }
            if has_impostor_sss
                && let Some(sss) = asset.lods.as_ref().and_then(|l| l.impostor_sss.as_ref()) {
                    sss.write_png_l8(&impostor_sss_path)
                        .map_err(|e| anyhow::anyhow!("Failed writing impostor_sss.png: {e}"))?;
                }
            for (path, img) in &impostor_sun {
                img.write_png(path).map_err(|e| anyhow::anyhow!("Failed writing {}: {e}", path.display()))?;
            }
            if has_lod_cards {
                if let Some(ca) = asset.lods.as_ref().and_then(|l| l.lod_card_albedo.as_ref()) {
                    ca.write_png(&lod_card_albedo_path)
                        .map_err(|e| anyhow::anyhow!("Failed writing lod_card_albedo.png: {e}"))?;
                }
                if let Some(cn) = asset.lods.as_ref().and_then(|l| l.lod_card_normal.as_ref()) {
                    cn.write_png_rgb8(&lod_card_normal_path)
                        .map_err(|e| anyhow::anyhow!("Failed writing lod_card_normal.png: {e}"))?;
                }
                if let Some(co) = asset.lods.as_ref().and_then(|l| l.lod_card_orm.as_ref()) {
                    co.write_png_rgb8(&lod_card_orm_path)
                        .map_err(|e| anyhow::anyhow!("Failed writing lod_card_orm.png: {e}"))?;
                }
            }
            if has_lod_cards
                && let Some(t) = asset.lods.as_ref().and_then(|l| l.lod_card_sss.as_ref()) {
                    t.write_png_l8(&tex_dir.join("lod_card_sss.png"))
                        .map_err(|e| anyhow::anyhow!("Failed writing lod_card_sss.png: {e}"))?;
                }
            if has_impostor_spring
                && let Some(atlas) = asset.lods.as_ref().and_then(|l| l.impostor_atlas_spring.as_ref()) {
                    atlas
                        .write_png(&impostor_spring_path)
                        .map_err(|e| anyhow::anyhow!("Failed writing impostor_atlas_spring.png: {e}"))?;
                }
            if has_impostor_autumn
                && let Some(atlas) = asset.lods.as_ref().and_then(|l| l.impostor_atlas_autumn.as_ref()) {
                    atlas
                        .write_png(&impostor_autumn_path)
                        .map_err(|e| anyhow::anyhow!("Failed writing impostor_atlas_autumn.png: {e}"))?;
                }
            if has_impostor_winter
                && let Some(atlas) = asset.lods.as_ref().and_then(|l| l.impostor_atlas_winter.as_ref()) {
                    atlas
                        .write_png(&impostor_winter_path)
                        .map_err(|e| anyhow::anyhow!("Failed writing impostor_atlas_winter.png: {e}"))?;
                }
            if has_impostor_normal_winter
                && let Some(norm) = asset.lods.as_ref().and_then(|l| l.impostor_normal_winter.as_ref()) {
                    norm
                        .write_png_rgb8(&impostor_normal_winter_path)
                        .map_err(|e| anyhow::anyhow!("Failed writing impostor_normal_winter.png: {e}"))?;
                }
            Ok(())
        });
        let h_rec = s.spawn(|| -> Result<()> {
            // Building this file again must give this plant.
            let mut saved = recipe.clone();
            saved.authored_seed.get_or_insert(recipe.default_seed);
            saved.default_seed = asset.seed;
            let txt = saved.to_toml().context("serialize recipe.toml")?;
            std::fs::write(&recipe_path, txt)?;
            if has_impostor_atlas
                && let Some(lods) = &asset.lods {
                    let meta_json = serde_json::to_string_pretty(&lods.impostor_meta)
                        .context("serialize impostor_meta.json")?;
                    std::fs::write(&impostor_meta_path, meta_json)?;
                }
            let manifest_json = build_manifest_json(
                asset,
                recipe,
                opts.target,
                has_accent,
                impostor_maps,
            )?;
            std::fs::write(&manifest_path, manifest_json)?;
            Ok(())
        });
        let h_mtl = s.spawn(|| write_mtl_layer(asset, recipe, has_accent, has_any_foliage, foliage_tiles_uv, opts.target, &mtl_path));
        let h_mtl_imp = s.spawn(|| {
            if has_impostor_atlas || has_lod_cards {
                write_mtl_impostor_layer(
                    &mtl_impostor_path,
                    &asset.species_id,
                    opts.target,
                    impostor_maps,
                    has_lod_cards,
                    has_lod_card_orm,
                    &recipe.foliage,
                )
            } else {
                Ok(())
            }
        });
        let h_skl = s.spawn(|| {
            if write_skel {
                write_skel_layer(asset, &skel_path)
            } else {
                Ok(())
            }
        });
        let h_prt = s.spawn(|| {
            if has_protos {
                write_prototypes_layer(asset, accent_base, &protos_path)
            } else {
                Ok(())
            }
        });
        let h_geo = s.spawn(|| write_geo_nanite_layer(asset, recipe.is_static, opts.target, opts.ue_external_refs, &geo_path));
        let h_lod_m = s.spawn(|| {
            if has_lods {
                write_lod_meshes_layer(asset, recipe.is_static, accent_base, opts.target, opts.include_impostor, &lod_meshes_path)
            } else {
                Ok(())
            }
        });
        let h_lod = s.spawn(|| {
            if has_lods {
                write_geo_lod_layer(asset, recipe.is_static, opts.target, opts.include_impostor, &lod_path)
            } else {
                Ok(())
            }
        });
        let h_deb = s.spawn(|| {
            if has_debris {
                write_debris_layer(asset, &debris_path)
            } else {
                Ok(())
            }
        });
        let h_root = s.spawn(|| {
            write_root_entry_layer(asset, recipe, &root_name, has_lods, opts.include_impostor, opts.target, &root_usda)
        });

        for h in [h_tex, h_rec, h_mtl, h_mtl_imp, h_skl, h_prt, h_geo, h_lod_m, h_lod, h_deb, h_root] {
            h.join().map_err(|_| anyhow::anyhow!("USD writer thread panicked"))??;
        }
        Ok(())
    })?;

    let mut files = vec![
        tex_dir.join("bark_albedo.png"),
        tex_dir.join("bark_normal.png"),
        tex_dir.join("bark_orm.png"),
        tex_dir.join("bark_height.png"),
        recipe_path,
        mtl_path,
        geo_path,
        root_usda.clone(),
    ];
    if has_any_foliage {
        files.push(tex_dir.join("leaf_albedo.png"));
        files.push(tex_dir.join("leaf_normal.png"));
        files.push(tex_dir.join("leaf_orm.png"));
        files.push(tex_dir.join("leaf_sss.png"));
    }
    if has_accent {
        files.extend(["accent_albedo.png", "accent_normal.png", "accent_orm.png"].map(|f| tex_dir.join(f)));
    }
    if write_skel {
        files.push(skel_path);
    }
    if has_protos {
        files.push(protos_path);
    }
    if has_lods {
        files.push(lod_meshes_path);
        files.push(lod_path);
    }
    if has_impostor_atlas || has_lod_cards {
        files.push(mtl_impostor_path);
    }
    if has_impostor_atlas {
        files.push(impostor_path);
    }
    if has_impostor_normal {
        files.push(impostor_normal_path);
    }
    if has_impostor_normal_os {
        files.push(impostor_normal_os_path);
    }
    if has_impostor_depth {
        files.push(impostor_depth_path);
    }
    if has_impostor_depth_winter {
        files.push(impostor_depth_winter_path);
    }
    if has_impostor_orm {
        files.push(impostor_orm_path);
    }
    if has_impostor_orm_winter {
        files.push(impostor_orm_winter_path);
    }
    if has_impostor_sss {
        files.push(impostor_sss_path);
    }
    files.extend(impostor_sun.into_iter().map(|(path, _)| path));
    if has_lod_cards {
        files.push(lod_card_albedo_path);
        if lod_card_normal_path.exists() {
            files.push(lod_card_normal_path);
        }
        let card_sss = tex_dir.join("lod_card_sss.png");
        if has_lod_cards && card_sss.exists() {
            files.push(card_sss);
        }
        if has_lod_card_orm && lod_card_orm_path.exists() {
            files.push(lod_card_orm_path);
        }
    }
    if has_impostor_spring {
        files.push(impostor_spring_path);
    }
    if has_impostor_autumn {
        files.push(impostor_autumn_path);
    }
    if has_impostor_winter {
        files.push(impostor_winter_path);
    }
    if has_impostor_normal_winter {
        files.push(impostor_normal_winter_path);
    }
    if has_debris {
        files.push(debris_path);
    }

    // Optional self-contained `.usdz` archive (root entry layer MUST be first per USDZ spec!)
    // Keep JSON sidecars (`manifest.json`, `impostor_meta.json`) strictly outside `.usdz` for clean usdchecker compliance!
    let usdz_path = if opts.write_usdz {
        let up = out_dir.join(format!("{}.usdz", asset.species_id));
        let mut arch = ArchiveWriter::create(&up)
            .map_err(|e| anyhow::anyhow!("USDZ create failed: {e}"))?;
        let root_name_file = root_usda.file_name().unwrap().to_string_lossy().to_string();
        arch.add_layer(&root_name_file, &std::fs::read(&root_usda)?)
            .map_err(|e| anyhow::anyhow!("USDZ add root failed: {e}"))?;
        for f in &files {
            if f == &root_usda {
                continue;
            }
            if let Ok(rel) = f.strip_prefix(out_dir) {
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                arch.add_layer(&rel_str, &std::fs::read(f)?)
                    .map_err(|e| anyhow::anyhow!("USDZ add {rel_str} failed: {e}"))?;
            }
        }
        arch.finish()
            .map_err(|e| anyhow::anyhow!("USDZ finish failed: {e}"))?;
        files.push(up.clone());
        Some(up)
    } else {
        None
    };

    files.push(manifest_path);
    if has_impostor_atlas && impostor_meta_path.exists() {
        files.push(impostor_meta_path);
    }

    let bytes_total = files
        .iter()
        .filter_map(|p| std::fs::metadata(p).ok().map(|m| m.len()))
        .sum();

    Ok(ExportReport {
        root_usda,
        usdz_path,
        files,
        bytes_total,
    })
}

/// Adds a field to the manifest in `dir`, for files written after it.
pub fn add_to_manifest(dir: &Path, key: &str, value: serde_json::Value) -> Result<()> {
    let path = dir.join("manifest.json");
    let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
    manifest[key] = value;
    std::fs::write(&path, serde_json::to_string_pretty(&manifest)?)?;
    Ok(())
}

/// Which impostor textures were baked.
#[derive(Clone, Copy)]
struct ImpostorMaps {
    atlas: bool,
    normal: bool,
    normal_os: bool,
    depth: bool,
    orm: bool,
    sss: bool,
}

fn build_manifest_json(
    asset: &GeneratedAsset,
    recipe: &SpeciesRecipe,
    target: TargetProfile,
    has_accent: bool,
    maps: ImpostorMaps,
) -> Result<String> {
    let mut lod_tris = serde_json::Map::new();
    let mut lod_screen = serde_json::Map::new();
    if let Some(lods) = &asset.lods {
        for (lvl, size) in lods.levels.iter().zip(asset.graph.lod_sizes()) {
            lod_tris.insert(lvl.name.clone(), serde_json::json!(lvl.mesh.triangle_count()));
            lod_screen.insert(lvl.name.clone(), serde_json::json!(size));
        }
        if maps.atlas {
            lod_screen.insert("Impostor".into(), serde_json::json!(asset.graph.lod_sizes()[4]));
        }
        if maps.atlas && !lods.impostor_mesh.is_empty() {
            lod_tris.insert("Impostor".into(), serde_json::json!(lods.impostor_mesh.triangle_count()));
        }
    }
    let (bmin, bmax) = asset.drawn_bounds();
    let height_m = bmax.y - bmin.y;
    let crown_radius_m = ((bmax.x - bmin.x).max(bmax.z - bmin.z) * 0.5).max(0.0);
    let impostor_recommended = sylva_core::impostor_recommended(recipe, height_m);
    let tgt_str = target.as_str();
    let (imp_proj, imp_grid, imp_rad, imp_cy) = if maps.atlas {
        asset
            .lods
            .as_ref()
            .map(|l| {
                (
                    l.impostor_meta.projection.as_str(),
                    l.impostor_meta.grid_size,
                    l.impostor_meta.radius_m,
                    l.impostor_meta.center_y_m,
                )
            })
            .unwrap_or(("", 0, 0.0, 0.0))
    } else {
        ("", 0, 0.0, 0.0)
    };

    let solver_snake = match recipe.solver {
        sylva_core::GrowthSolver::PalubickiSelfOrg => "palubicki_self_org",
        sylva_core::GrowthSolver::ConiferWhorled => "conifer_whorled",
        sylva_core::GrowthSolver::Excurrent => "excurrent",
        sylva_core::GrowthSolver::Decurrent => "decurrent",
        sylva_core::GrowthSolver::Palm => "palm",
        sylva_core::GrowthSolver::Fern => "fern",
        sylva_core::GrowthSolver::Shrub => "shrub",
        sylva_core::GrowthSolver::Vine => "vine",
        sylva_core::GrowthSolver::Grass => "grass",
        sylva_core::GrowthSolver::Herbaceous => "herbaceous",
        sylva_core::GrowthSolver::Succulent => "succulent",
        sylva_core::GrowthSolver::Fungi => "fungi",
        sylva_core::GrowthSolver::Deadwood => "deadwood",
    };
    let uses_alpha_cards = asset.lods.as_ref().is_some_and(|l| l.uses_alpha_cards);
    let emitted_bone_count = if recipe.is_static { 0 } else { asset.graph.skeleton.len() };
    let impostor = sylva_core::impostor(asset, recipe).filter(|_| maps.atlas);
    let mut manifest = serde_json::json!({
        "schema_version": "2.4",
        "species_id": asset.species_id,
        "display_name": asset.display_name,
        "family": recipe.family,
        "solver": solver_snake,
        "seed": asset.seed,
        "season": asset.season.as_str(),
        "state": recipe.state.as_str(),
        "patch_size_m": recipe.patch.as_ref().map(|p| p.size),
        "age": recipe.age,
        "target": tgt_str,
        "height_m": height_m,
        "crown_radius_m": crown_radius_m,
        "bounds_min": [bmin.x, bmin.y, bmin.z],
        "bounds_max": [bmax.x, bmax.y, bmax.z],
        "unique_triangles": asset.unique_triangles(),
        "effective_triangles": asset.effective_triangles(),
        "prototype_count": asset.prototypes.len(),
        "instance_count": asset.graph.organs.len(),
        "bone_count": emitted_bone_count,
        "cost_nanite": asset.nanite_cost(),
        "cost_traditional": asset.traditional_cost(maps.atlas),
        "lod_triangles": lod_tris,
        "lod_max_screen_height_fraction": lod_screen,
        "uv_convention": "v_up (OpenUSD st: v = 0 is the bottom image row)",
        "lod_foliage_mode": if uses_alpha_cards { "alpha_cards" } else { "opaque_decimated_3d" },
        "lod_alpha_threshold": if uses_alpha_cards { sylva_core::ALPHA_CUTOFF } else { 0.0 },
        "has_accent": has_accent,
        // Light petals pass, against what they reflect. 0 where the accent material is fruit, cones or caps.
        "accent_through": if has_accent { asset.accent_through() } else { 0.0 },
        "deciduous": recipe.foliage.deciduous,
        "seasons": seasons_of(asset, recipe).iter().map(|s| s.as_str()).collect::<Vec<_>>(),
        "texture_res_bark": asset.textures.bark_albedo.width,
        "texture_res_leaf": asset.textures.leaf_albedo.width,
        "normal_convention": "opengl_y_up",
        "orm_channels": "R=ao,G=roughness,B=metallic",
        "root_usda": format!("{}.usda", asset.species_id),
        "nanite_alpha_masked_triangles": 0,
        "display_color_mode": "absolute_linear",
        "tint_primvar": "sylva:tint",
        // Point colours divided by these give `sylva:tint`, for engines that import only `displayColor`.
        "tint_reference": {
            "bark": tint_reference(asset.bark_tint).to_array(),
            "foliage": tint_reference(asset.leaf_tint).to_array(),
            "accent": tint_reference(glam::Vec3::splat(sylva_core::ACCENT_REF)).to_array(),
        },
        // Solid wood as capsules in metres: two ends and a radius. Empty for plants one walks through.
        "collision": sylva_core::collision::capsules(&asset.graph),
        "has_impostor": maps.atlas,
        "impostor_recommended": impostor_recommended,
        "impostor_projection": imp_proj,
        "impostor_grid_size": imp_grid,
        "impostor_radius_m": imp_rad,
        "impostor_center_y_m": imp_cy,
        "impostor_has_normal": maps.normal,
        "impostor_has_normal_os": maps.normal_os,
        "impostor_has_depth": maps.depth,
        "impostor_has_orm": maps.orm,
        "impostor_has_sss": maps.sss,
        "wind_sway_recommended": {
            "amplitude_m": recipe.wind.sway,
            "frequency_hz": recipe.wind.rate,
            "gust_strength": recipe.wind.gust,
        },
        "wind_sway_basis": "family_table",
        // Seasons whose impostor has colours of its own. The others look like summer.
        "season_maps": impostor.iter().flat_map(|i| i.maps.keys()).collect::<Vec<_>>(),
    });
    if !asset.wind.is_still() {
        // docs/05-delivery-contract.md, section 12.
        manifest["wind"] = serde_json::json!({
            "rows": asset.wind.flat(),
            "gltf_vertex": ["TEXCOORD_2", "TEXCOORD_3"],
            "gltf_instance": "_WIND",
            "usd_vertex": ["st2", "st3"],
            "usd_instance": "sylva:wind",
            "usd_rows": "sylva:wind:rows",
        });
    }
    let lit = |p: &sylva_core::PrototypeMesh| [&p.wood, &p.foliage, &p.accent].iter().any(|m| !m.sky.is_empty());
    if !asset.graph.organs.sky.is_empty() || !asset.skeleton_mesh.sky.is_empty() || asset.prototypes.iter().any(lit) {
        // Share of the open sky's light that reaches a surface with normal n. A placed part multiplies two of them: its own, with n in
        // the part's space, and its instance's, with n in the plant's.
        manifest["sky"] = serde_json::json!({
            "usd_primvar": "sylva:sky",
            // Already worked out for the vertex: x for its normal, y for the opposite one.
            "gltf_vertex": "TEXCOORD_1",
            // USD, and placed parts in glTF.
            "formula": "max(0, w + dot(xyz, n))",
        });
        if !asset.graph.organs.sky.is_empty() {
            manifest["sky"]["gltf_instance"] = "_SKY".into();
        }
    }
    if !asset.graph.organs.is_empty() {
        // Multiplies the colour of a placed part, wood and all. Detail levels and the impostor have it in their pictures.
        manifest["instance_tint"] = serde_json::json!({ "usd_primvar": "sylva:instanceTint", "gltf_instance": "_TINT" });
    }
    if let Some(i) = impostor {
        manifest["impostor"] = serde_json::json!(i);
    }
    serde_json::to_string_pretty(&manifest).context("serialize manifest.json")
}

fn sanitize_ident(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for (i, ch) in s.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if i == 0 && ch.is_ascii_digit() {
                out.push('_');
            }
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "Plant".to_string()
    } else {
        let mut c = out.chars();
        let first = c.next().unwrap().to_ascii_uppercase();
        format!("{first}{}", c.as_str())
    }
}

fn glam_to_gf_mat4d(m: Mat4) -> gf::Mat4d {
    // OpenUSD stores row-major row vectors (`v' = v * M`), matching glam's column-major memory layout directly!
    let cols = m.to_cols_array();
    let mut flat = [0.0f64; 16];
    for (i, &v) in cols.iter().enumerate() {
        flat[i] = v as f64;
    }
    gf::Mat4d(flat)
}

fn add_stage_meta(data: &mut sdf::Data, default_prim: &str, doc: &str) {
    let root = data.create_spec(sdf::Path::abs_root(), SpecType::PseudoRoot);
    root.add(FieldKey::DefaultPrim, Value::Token(default_prim.into()));
    root.add(FieldKey::Documentation, Value::String(doc.to_string()));
    root.add(FieldKey::Comment, Value::String("Generated by Sylva (pure Rust OpenUSD)".into()));
    let mut cld = vt::Dictionary::new();
    if default_prim == "Looks" || default_prim == "ImpostorLooks" {
        cld.insert("sylva:normalConvention".into(), Value::String("opengl_y_up".into()));
    }
    root.add(FieldKey::CustomLayerData, Value::Dictionary(cld));
    root.add("upAxis", Value::Token("Y".into()));
    root.add("metersPerUnit", Value::Double(1.0));
}

fn create_prim(
    data: &mut sdf::Data,
    path: &str,
    type_name: Option<&str>,
    specifier: Specifier,
) -> Result<()> {
    let p = sdf::Path::new(path).map_err(|e| anyhow::anyhow!("Invalid prim path {path}: {e}"))?;
    let spec = data.create_spec(p, SpecType::Prim);
    spec.add(FieldKey::Specifier, Value::Specifier(specifier));
    if let Some(tn) = type_name {
        spec.add(FieldKey::TypeName, Value::Token(tn.into()));
    }
    Ok(())
}

fn set_prim_children(data: &mut sdf::Data, path: &str, children: &[&str]) {
    let p = sdf::Path::new(path).unwrap();
    if let Some(spec) = data.spec_mut(&p) {
        spec.add(
            ChildrenKey::PrimChildren,
            Value::TokenVec(children.iter().map(|s| tf::Token::from(*s)).collect()),
        );
    }
}

fn add_attr(
    data: &mut sdf::Data,
    prim_path: &str,
    attr_name: &str,
    type_name: &str,
    value: Value,
    uniform: bool,
    prop_list: &mut Vec<tf::Token>,
) -> Result<()> {
    let ap = sdf::Path::new(&format!("{prim_path}.{attr_name}"))
        .map_err(|e| anyhow::anyhow!("Invalid attr path {prim_path}.{attr_name}: {e}"))?;
    let spec = data.create_spec(ap, SpecType::Attribute);
    spec.add(FieldKey::TypeName, Value::Token(type_name.into()));
    if uniform {
        spec.add(FieldKey::Variability, Value::Variability(Variability::Uniform));
    }
    spec.add(FieldKey::Default, value);
    prop_list.push(attr_name.into());
    Ok(())
}

fn add_port(
    data: &mut sdf::Data,
    prim_path: &str,
    attr_name: &str,
    type_name: &str,
    prop_list: &mut Vec<tf::Token>,
) -> Result<()> {
    let ap = sdf::Path::new(&format!("{prim_path}.{attr_name}"))
        .map_err(|e| anyhow::anyhow!("Invalid port path {prim_path}.{attr_name}: {e}"))?;
    let spec = data.create_spec(ap, SpecType::Attribute);
    spec.add(FieldKey::TypeName, Value::Token(type_name.into()));
    prop_list.push(attr_name.into());
    Ok(())
}

fn connect_attr(data: &mut sdf::Data, prim_path: &str, attr_name: &str, target: &str) {
    let ap = sdf::Path::new(&format!("{prim_path}.{attr_name}")).unwrap();
    if let Some(spec) = data.spec_mut(&ap) {
        spec.add(
            FieldKey::ConnectionPaths,
            Value::PathListOp(ListOp::explicit(vec![sdf::Path::new(target).unwrap()])),
        );
    }
}

fn add_attr_with_interp(
    data: &mut sdf::Data,
    prim_path: &str,
    attr_name: &str,
    type_name: &str,
    value: Value,
    interp: &str,
    prop_list: &mut Vec<tf::Token>,
) -> Result<()> {
    add_attr(data, prim_path, attr_name, type_name, value, false, prop_list)?;
    let ap = sdf::Path::new(&format!("{prim_path}.{attr_name}")).unwrap();
    if let Some(spec) = data.spec_mut(&ap) {
        spec.add("interpolation", Value::Token(interp.into()));
    }
    Ok(())
}

fn add_rel(
    data: &mut sdf::Data,
    prim_path: &str,
    rel_name: &str,
    targets: &[&str],
    prop_list: &mut Vec<tf::Token>,
) -> Result<()> {
    let rp = sdf::Path::new(&format!("{prim_path}.{rel_name}"))
        .map_err(|e| anyhow::anyhow!("Invalid rel path {prim_path}.{rel_name}: {e}"))?;
    let spec = data.create_spec(rp, SpecType::Relationship);
    let paths: Vec<sdf::Path> = targets.iter().map(|t| sdf::Path::new(t).unwrap()).collect();
    spec.add(FieldKey::TargetPaths, Value::PathListOp(ListOp::explicit(paths)));
    spec.add(FieldKey::Variability, Value::Variability(Variability::Uniform));
    prop_list.push(rel_name.into());
    Ok(())
}

fn finish_props(data: &mut sdf::Data, prim_path: &str, props: Vec<tf::Token>) {
    let p = sdf::Path::new(prim_path).unwrap();
    if let Some(spec) = data.spec_mut(&p) {
        spec.add(ChildrenKey::PropertyChildren, Value::TokenVec(props));
    }
}

/// The table of limbs that `primvars:st2` and `primvars:sylva:wind` point into. A plant that stands still has none.
fn write_wind_rows(data: &mut sdf::Data, path: &str, asset: &GeneratedAsset, props: &mut Vec<tf::Token>) -> Result<()> {
    if asset.wind.is_still() {
        return Ok(());
    }
    let rows = asset.wind.block().iter().map(|v| gf::vec4f(v.x, v.y, v.z, v.w)).collect();
    add_attr(data, path, "sylva:wind:rows", "float4[]", Value::Vec4fVec(rows), true, props)
}

fn apply_api_schemas(data: &mut sdf::Data, prim_path: &str, schemas: &[&str]) {
    let p = sdf::Path::new(prim_path).unwrap();
    if let Some(spec) = data.spec_mut(&p) {
        spec.add(
            FieldKey::ApiSchemas,
            Value::TokenListOp(ListOp::prepended(schemas.iter().map(|s| tf::Token::from(*s)))),
        );
    }
}

/// What a mesh prim is bound to.
#[derive(Clone, Copy, Default)]
struct MeshLinks<'a> {
    material: Option<&'a str>,
    skeleton: Option<&'a str>,
    skel_weights: bool,
}

fn sky_values(sky: &[glam::Vec4]) -> Vec<gf::Vec4f> {
    sky.iter().map(|s| gf::vec4f(s.x, s.y, s.z, s.w)).collect()
}

fn write_mesh_prim(
    data: &mut sdf::Data,
    path: &str,
    mesh: &MeshData,
    links: MeshLinks<'_>,
    double_sided: bool,
    base_ref: Option<glam::Vec3>,
) -> Result<()> {
    let MeshLinks { material: material_target, skeleton: skel_target, skel_weights: write_skel_primvars } = links;
    create_prim(data, path, Some("Mesh"), Specifier::Def)?;
    let mut props = Vec::new();

    let (bmin, bmax) = mesh.bounds();
    let extent = vec![
        gf::vec3f(bmin.x, bmin.y, bmin.z),
        gf::vec3f(bmax.x, bmax.y, bmax.z),
    ];
    add_attr(data, path, "extent", "float3[]", Value::Vec3fVec(extent), false, &mut props)?;

    let pts: Vec<gf::Vec3f> = mesh.positions.iter().map(|p| gf::vec3f(p.x, p.y, p.z)).collect();
    let norms: Vec<gf::Vec3f> = mesh.normals.iter().map(|n| gf::vec3f(n.x, n.y, n.z)).collect();
    let uvs: Vec<gf::Vec2f> = mesh.uvs.iter().map(|uv| gf::vec2f(uv.x, uv.y)).collect();
    let cols: Vec<gf::Vec3f> = mesh.colors.iter().map(|c| gf::vec3f(c.x, c.y, c.z)).collect();
    let tints: Vec<gf::Vec3f> = if let Some(ref_c) = base_ref {
        let denom = tint_reference(ref_c);
        mesh.colors
            .iter()
            .map(|c| {
                // Plain ratio to the texture's reference colour. Values above 1 are meaningful (lighter leaves).
                let t = (*c / denom).clamp(glam::Vec3::splat(0.02), glam::Vec3::splat(4.0));
                gf::vec3f(t.x, t.y, t.z)
            })
            .collect()
    } else {
        vec![gf::vec3f(1.0, 1.0, 1.0); mesh.colors.len()]
    };
    let tangents: Vec<gf::Vec4f> = mesh
        .compute_tangents()
        .into_iter()
        .map(|t| gf::vec4f(t.x, t.y, t.z, t.w))
        .collect();
    let fvc = vec![3i32; mesh.indices.len() / 3];
    let fvi: Vec<i32> = mesh.indices.iter().map(|&i| i as i32).collect();

    add_attr(data, path, "points", "point3f[]", Value::Vec3fVec(pts), false, &mut props)?;
    add_attr(data, path, "faceVertexCounts", "int[]", Value::IntVec(fvc), false, &mut props)?;
    add_attr(data, path, "faceVertexIndices", "int[]", Value::IntVec(fvi), false, &mut props)?;
    add_attr_with_interp(data, path, "normals", "normal3f[]", Value::Vec3fVec(norms), "vertex", &mut props)?;
    add_attr_with_interp(data, path, "primvars:st", "texCoord2f[]", Value::Vec2fVec(uvs), "vertex", &mut props)?;
    add_attr_with_interp(data, path, "primvars:tangents", "float4[]", Value::Vec4fVec(tangents), "vertex", &mut props)?;
    add_attr_with_interp(data, path, "primvars:displayColor", "color3f[]", Value::Vec3fVec(cols), "vertex", &mut props)?;
    add_attr_with_interp(data, path, "primvars:sylva:tint", "color3f[]", Value::Vec3fVec(tints), "vertex", &mut props)?;
    add_attr(data, path, "subdivisionScheme", "token", Value::Token("none".into()), true, &mut props)?;
    add_attr(data, path, "doubleSided", "bool", Value::Bool(double_sided), true, &mut props)?;
    if !mesh.wind_weights.is_empty() {
        add_attr_with_interp(
            data,
            path,
            "primvars:sylva:windWeight",
            "float[]",
            Value::FloatVec(mesh.wind_weights.clone()),
            "vertex",
            &mut props,
        )?;
    }

    if mesh.wind.len() == mesh.positions.len() && mesh.wind.iter().any(|a| *a != sylva_core::wind::Address::STILL) {
        for (k, name) in ["primvars:st2", "primvars:st3"].into_iter().enumerate() {
            let v = mesh.wind.iter().map(|a| a.attributes()[k]).map(|v| gf::vec2f(v.x, v.y)).collect();
            add_attr_with_interp(data, path, name, "texCoord2f[]", Value::Vec2fVec(v), "vertex", &mut props)?;
        }
    }

    if !mesh.sky.is_empty() && mesh.sky.len() == mesh.positions.len() {
        add_attr_with_interp(data, path, "primvars:sylva:sky", "float4[]", Value::Vec4fVec(sky_values(&mesh.sky)), "vertex", &mut props)?;
    }

    if !mesh.positions.is_empty() && !mesh.bone_ids.is_empty() && mesh.bone_ids.len() == mesh.positions.len() {
        let hbi: Vec<i32> = mesh.bone_ids.iter().map(|&b| b as i32).collect();
        add_attr_with_interp(
            data,
            path,
            "primvars:sylva:hostBoneIndex",
            "int[]",
            Value::IntVec(hbi),
            "vertex",
            &mut props,
        )?;
    }
    let mut schemas = Vec::new();
    if let Some(mtl) = material_target {
        schemas.push("MaterialBindingAPI");
        add_rel(data, path, "material:binding", &[mtl], &mut props)?;
    }
    if let Some(skel) = skel_target {
        schemas.push("SkelBindingAPI");
        add_rel(data, path, "skel:skeleton", &[skel], &mut props)?;
    }
    if write_skel_primvars && !mesh.positions.is_empty() {
        if !schemas.contains(&"SkelBindingAPI") {
            schemas.push("SkelBindingAPI");
        }
        let n = mesh.positions.len();
        let has_2 = mesh.bone_ids2.len() == n && mesh.bone_weights2.len() == n;
        let mut joint_idx: Vec<i32> = Vec::with_capacity(n * 2);
        let mut joint_wts: Vec<f32> = Vec::with_capacity(n * 2);
        for vi in 0..n {
            let b0 = mesh.bone_ids.get(vi).copied().unwrap_or(0) as i32;
            let b1 = if has_2 { mesh.bone_ids2[vi] as i32 } else { b0 };
            let w0 = if has_2 { mesh.bone_weights2[vi].clamp(0.5, 1.0) } else { 1.0 };
            let w1 = (1.0 - w0).max(0.0);
            joint_idx.push(b0);
            joint_idx.push(b1);
            joint_wts.push(w0);
            joint_wts.push(w1);
        }
        add_attr_with_interp(data, path, "primvars:skel:jointIndices", "int[]", Value::IntVec(joint_idx), "vertex", &mut props)?;
        add_attr_with_interp(data, path, "primvars:skel:jointWeights", "float[]", Value::FloatVec(joint_wts), "vertex", &mut props)?;
        let id_mat = gf::Mat4d::scale([1.0, 1.0, 1.0]);
        add_attr(data, path, "primvars:skel:geomBindTransform", "matrix4d", Value::Matrix4d(id_mat), true, &mut props)?;
        // ElementSize = 2 for smooth 2-influence bone blending (zero collar tearing under wind!)
        for attr in ["primvars:skel:jointIndices", "primvars:skel:jointWeights"] {
            let ap = sdf::Path::new(&format!("{path}.{attr}")).unwrap();
            if let Some(spec) = data.spec_mut(&ap) {
                spec.add("elementSize", Value::Int(2));
            }
        }
    }
    if !schemas.is_empty() {
        apply_api_schemas(data, path, &schemas);
    }

    finish_props(data, path, props);
    Ok(())
}

fn add_uv_tex_wrap(
    data: &mut sdf::Data,
    mat_path: &str,
    node_name: &str,
    st_out: &str,
    tex_rel: &str,
    colorspace: &str,
    wrap_mode: &str,
) -> Result<String> {
    let tpath = format!("{mat_path}/{node_name}");
    create_prim(data, &tpath, Some("Shader"), Specifier::Def)?;
    let mut tp = Vec::new();
    add_attr(data, &tpath, "info:id", "token", Value::Token("UsdUVTexture".into()), true, &mut tp)?;
    add_attr(&mut *data, &tpath, "inputs:file", "asset", Value::AssetPath(AssetPath::new(tex_rel)), false, &mut tp)?;
    add_attr(data, &tpath, "inputs:sourceColorSpace", "token", Value::Token(colorspace.into()), true, &mut tp)?;
    add_attr(data, &tpath, "inputs:wrapS", "token", Value::Token(wrap_mode.into()), true, &mut tp)?;
    add_attr(data, &tpath, "inputs:wrapT", "token", Value::Token(wrap_mode.into()), true, &mut tp)?;
    add_port(data, &tpath, "inputs:st", "float2", &mut tp)?;
    connect_attr(data, &tpath, "inputs:st", st_out);
    add_port(data, &tpath, "outputs:rgb", "float3", &mut tp)?;
    add_port(data, &tpath, "outputs:r", "float", &mut tp)?;
    add_port(data, &tpath, "outputs:g", "float", &mut tp)?;
    add_port(data, &tpath, "outputs:a", "float", &mut tp)?;
    finish_props(data, &tpath, tp);
    Ok(tpath)
}

fn add_uv_tex(
    data: &mut sdf::Data,
    mat_path: &str,
    node_name: &str,
    st_out: &str,
    tex_rel: &str,
    colorspace: &str,
) -> Result<String> {
    let wrap_mode = if tex_rel.contains("leaf_") { "clamp" } else { "repeat" };
    add_uv_tex_wrap(data, mat_path, node_name, st_out, tex_rel, colorspace, wrap_mode)
}

/// Dual-bound **`UsdPreviewSurface` (`outputs:surface`) + `MaterialX` (`outputs:mtlx:surface`)**
/// strictly opaque PBR materials (ZERO `opacityThreshold` or `Impostor` leaking into `nanite`!).
fn write_mtl_layer(
    asset: &GeneratedAsset,
    recipe: &SpeciesRecipe,
    has_accent: bool,
    has_any_foliage: bool,
    foliage_tiles_uv: bool,
    target: TargetProfile,
    path: &Path,
) -> Result<()> {
    let mut data = sdf::Data::new();
    add_stage_meta(&mut data, "Looks", "Sylva dual MaterialX + UsdPreviewSurface strictly opaque PBR materials");
    set_prim_children(&mut data, "/", &["Looks"]);
    create_prim(&mut data, "/Looks", Some("Scope"), Specifier::Def)?;
    let mut look_kids = vec!["Bark"];
    if has_any_foliage {
        look_kids.push("Foliage");
    }
    if has_accent {
        look_kids.push("Accent");
    }
    set_prim_children(&mut data, "/Looks", &look_kids);
    let fol_wrap = if foliage_tiles_uv { "repeat" } else { "clamp" };

    let sp_id = &asset.species_id;
    #[allow(clippy::too_many_arguments)]
    let mut add_dual_mat = |name: &str,
                            color: [f32; 3],
                            rough: f32,
                            albedo_rel: Option<&str>,
                            normal_rel: Option<&str>,
                            orm_rel: Option<&str>,
                            height_rel: Option<&str>,
                            sss_rel: Option<&str>,
                            sss_col: [f32; 3]|
     -> Result<()> {
        let mpath = format!("/Looks/{name}");
        let spath = format!("{mpath}/PreviewSurface");
        let mtlx_path = format!("{mpath}/MaterialXSurface");
        create_prim(&mut data, &mpath, Some("Material"), Specifier::Def)?;
        let mut children = vec!["PreviewSurface", "MaterialXSurface"];

        // 1. UsdPreviewSurface (instant Hydra/usdview preview, strictly opaque!)
        create_prim(&mut data, &spath, Some("Shader"), Specifier::Def)?;
        let mut sprops = Vec::new();
        add_attr(&mut data, &spath, "info:id", "token", Value::Token("UsdPreviewSurface".into()), true, &mut sprops)?;
        add_attr(&mut data, &spath, "inputs:metallic", "float", Value::Float(0.0), false, &mut sprops)?;
        add_attr(&mut data, &spath, "inputs:opacity", "float", Value::Float(1.0), false, &mut sprops)?;
        add_port(&mut data, &spath, "outputs:surface", "token", &mut sprops)?;

        // 2. MaterialX standard_surface (Solaris/Karma/UE5 Substrate/Blender!) with full textured graph!
        create_prim(&mut data, &mtlx_path, Some("Shader"), Specifier::Def)?;
        let mut xprops = Vec::new();
        add_attr(&mut data, &mtlx_path, "info:id", "token", Value::Token("ND_standard_surface_surfaceshader".into()), true, &mut xprops)?;
        add_attr(&mut data, &mtlx_path, "inputs:base", "float", Value::Float(1.0), false, &mut xprops)?;
        if orm_rel.is_none() {
            add_attr(&mut data, &mtlx_path, "inputs:metalness", "float", Value::Float(0.0), false, &mut xprops)?;
        }
        if sss_rel.is_some() {
            add_attr(&mut data, &mtlx_path, "inputs:subsurface_color", "color3f", Value::Vec3f(gf::vec3f(sss_col[0], sss_col[1], sss_col[2])), false, &mut xprops)?;
            add_attr(&mut data, &mtlx_path, "inputs:subsurface_scale", "float", Value::Float(0.005), false, &mut xprops)?;
            add_attr(&mut data, &mtlx_path, "inputs:thin_walled", "bool", Value::Bool(true), false, &mut xprops)?;
        }
        add_port(&mut data, &mtlx_path, "outputs:out", "token", &mut xprops)?;

        let mut has_mtlx_disp = false;
        if albedo_rel.is_some() || normal_rel.is_some() || orm_rel.is_some() {
            let st_path = format!("{mpath}/STReader");
            children.push("STReader");
            create_prim(&mut data, &st_path, Some("Shader"), Specifier::Def)?;
            let mut rp = Vec::new();
            add_attr(&mut data, &st_path, "info:id", "token", Value::Token("UsdPrimvarReader_float2".into()), true, &mut rp)?;
            add_attr(&mut data, &st_path, "inputs:varname", "string", Value::String("st".into()), false, &mut rp)?;
            add_port(&mut data, &st_path, "outputs:result", "float2", &mut rp)?;
            finish_props(&mut data, &st_path, rp);
            let st_out = format!("{st_path}.outputs:result");

            // Shared MaterialX UV reader
            let mtc_path = format!("{mpath}/MtlxTexCoord");
            children.push("MtlxTexCoord");
            create_prim(&mut data, &mtc_path, Some("Shader"), Specifier::Def)?;
            let mut mtcp = Vec::new();
            add_attr(&mut data, &mtc_path, "info:id", "token", Value::Token("ND_texcoord_vector2".into()), true, &mut mtcp)?;
            add_attr(&mut data, &mtc_path, "inputs:index", "int", Value::Int(0), false, &mut mtcp)?;
            add_port(&mut data, &mtc_path, "outputs:out", "float2", &mut mtcp)?;
            finish_props(&mut data, &mtc_path, mtcp);
            let mtc_out = format!("{mtc_path}.outputs:out");

            let mut mtlx_base_out: Option<String> = None;
            if let Some(tex) = albedo_rel {
                let eff_wrap = if sss_rel.is_some() { fol_wrap } else { "repeat" };
                let tp = add_uv_tex_wrap(&mut data, &mpath, "DiffuseTex", &st_out, tex, "sRGB", eff_wrap)?;
                children.push("DiffuseTex");
                add_port(&mut data, &spath, "inputs:diffuseColor", "color3f", &mut sprops)?;
                connect_attr(&mut data, &spath, "inputs:diffuseColor", &format!("{tp}.outputs:rgb"));

                let mx_wrap = eff_wrap;
                let mx_a = format!("{mpath}/MtlxAlbedo");
                children.push("MtlxAlbedo");
                create_prim(&mut data, &mx_a, Some("Shader"), Specifier::Def)?;
                let mut mp = Vec::new();
                add_attr(&mut data, &mx_a, "info:id", "token", Value::Token("ND_image_color3".into()), true, &mut mp)?;
                add_attr(&mut data, &mx_a, "inputs:file", "asset", Value::AssetPath(AssetPath::new(tex)), false, &mut mp)?;
                if let Some(fspec) = data.spec_mut(&sdf::Path::new(&format!("{mx_a}.inputs:file")).unwrap()) {
                    fspec.add("colorSpace", Value::Token("srgb_texture".into()));
                }
                add_attr(&mut data, &mx_a, "inputs:uaddressmode", "string", Value::String(mx_wrap.into()), false, &mut mp)?;
                add_attr(&mut data, &mx_a, "inputs:vaddressmode", "string", Value::String(mx_wrap.into()), false, &mut mp)?;
                add_port(&mut data, &mx_a, "inputs:texcoord", "float2", &mut mp)?;
                connect_attr(&mut data, &mx_a, "inputs:texcoord", &mtc_out);
                add_port(&mut data, &mx_a, "outputs:out", "color3f", &mut mp)?;
                finish_props(&mut data, &mx_a, mp);

                if sss_rel.is_some() {
                    // Wire `primvars:sylva:tint` (ND_geompropvalue_color3) -> ND_multiply_color3 -> MtlxSeasonTint!
                    let mx_gp = format!("{mpath}/MtlxTintPrimvar");
                    children.push("MtlxTintPrimvar");
                    create_prim(&mut data, &mx_gp, Some("Shader"), Specifier::Def)?;
                    let mut gp = Vec::new();
                    add_attr(&mut data, &mx_gp, "info:id", "token", Value::Token("ND_geompropvalue_color3".into()), true, &mut gp)?;
                    add_attr(&mut data, &mx_gp, "inputs:geomprop", "string", Value::String("sylva:tint".into()), false, &mut gp)?;
                    add_attr(&mut data, &mx_gp, "inputs:default", "color3f", Value::Vec3f(gf::vec3f(1.0, 1.0, 1.0)), false, &mut gp)?;
                    add_port(&mut data, &mx_gp, "outputs:out", "color3f", &mut gp)?;
                    finish_props(&mut data, &mx_gp, gp);

                    let mx_pt = format!("{mpath}/MtlxTintMul");
                    children.push("MtlxTintMul");
                    create_prim(&mut data, &mx_pt, Some("Shader"), Specifier::Def)?;
                    let mut ptp = Vec::new();
                    add_attr(&mut data, &mx_pt, "info:id", "token", Value::Token("ND_multiply_color3".into()), true, &mut ptp)?;
                    add_port(&mut data, &mx_pt, "inputs:in1", "color3f", &mut ptp)?;
                    connect_attr(&mut data, &mx_pt, "inputs:in1", &format!("{mx_a}.outputs:out"));
                    add_port(&mut data, &mx_pt, "inputs:in2", "color3f", &mut ptp)?;
                    connect_attr(&mut data, &mx_pt, "inputs:in2", &format!("{mx_gp}.outputs:out"));
                    add_port(&mut data, &mx_pt, "outputs:out", "color3f", &mut ptp)?;
                    finish_props(&mut data, &mx_pt, ptp);

                    // Insert ND_multiply_color3 so `season` VariantSet tints MaterialX identically to UsdPreviewSurface!
                    let mx_mul = format!("{mpath}/MtlxSeasonTint");
                    children.push("MtlxSeasonTint");
                    create_prim(&mut data, &mx_mul, Some("Shader"), Specifier::Def)?;
                    let mut mup = Vec::new();
                    add_attr(&mut data, &mx_mul, "info:id", "token", Value::Token("ND_multiply_color3".into()), true, &mut mup)?;
                    add_port(&mut data, &mx_mul, "inputs:in1", "color3f", &mut mup)?;
                    connect_attr(&mut data, &mx_mul, "inputs:in1", &format!("{mx_pt}.outputs:out"));
                    add_attr(&mut data, &mx_mul, "inputs:in2", "color3f", Value::Vec3f(gf::vec3f(1.0, 1.0, 1.0)), false, &mut mup)?;
                    add_port(&mut data, &mx_mul, "outputs:out", "color3f", &mut mup)?;
                    finish_props(&mut data, &mx_mul, mup);
                    mtlx_base_out = Some(format!("{mx_mul}.outputs:out"));
                } else {
                    // Wire `primvars:sylva:tint` on Bark MaterialX base_color too!
                    let mx_gp = format!("{mpath}/MtlxTintPrimvar");
                    children.push("MtlxTintPrimvar");
                    create_prim(&mut data, &mx_gp, Some("Shader"), Specifier::Def)?;
                    let mut gp = Vec::new();
                    add_attr(&mut data, &mx_gp, "info:id", "token", Value::Token("ND_geompropvalue_color3".into()), true, &mut gp)?;
                    add_attr(&mut data, &mx_gp, "inputs:geomprop", "string", Value::String("sylva:tint".into()), false, &mut gp)?;
                    add_attr(&mut data, &mx_gp, "inputs:default", "color3f", Value::Vec3f(gf::vec3f(1.0, 1.0, 1.0)), false, &mut gp)?;
                    add_port(&mut data, &mx_gp, "outputs:out", "color3f", &mut gp)?;
                    finish_props(&mut data, &mx_gp, gp);

                    let mx_pt = format!("{mpath}/MtlxTintMul");
                    children.push("MtlxTintMul");
                    create_prim(&mut data, &mx_pt, Some("Shader"), Specifier::Def)?;
                    let mut ptp = Vec::new();
                    add_attr(&mut data, &mx_pt, "info:id", "token", Value::Token("ND_multiply_color3".into()), true, &mut ptp)?;
                    add_port(&mut data, &mx_pt, "inputs:in1", "color3f", &mut ptp)?;
                    connect_attr(&mut data, &mx_pt, "inputs:in1", &format!("{mx_a}.outputs:out"));
                    add_port(&mut data, &mx_pt, "inputs:in2", "color3f", &mut ptp)?;
                    connect_attr(&mut data, &mx_pt, "inputs:in2", &format!("{mx_gp}.outputs:out"));
                    add_port(&mut data, &mx_pt, "outputs:out", "color3f", &mut ptp)?;
                    finish_props(&mut data, &mx_pt, ptp);
                    mtlx_base_out = Some(format!("{mx_pt}.outputs:out"));
                }
            } else {
                add_attr(&mut data, &spath, "inputs:diffuseColor", "color3f", Value::Vec3f(gf::vec3f(color[0], color[1], color[2])), false, &mut sprops)?;
                add_attr(&mut data, &mtlx_path, "inputs:base_color", "color3f", Value::Vec3f(gf::vec3f(color[0], color[1], color[2])), false, &mut xprops)?;
            }
            if let Some(ntex) = normal_rel {
                let eff_wrap = if sss_rel.is_some() { fol_wrap } else { "repeat" };
                let tp = add_uv_tex_wrap(&mut data, &mpath, "NormalTex", &st_out, ntex, "raw", eff_wrap)?;
                // Required by UsdPreviewSurface/UsdUVTexture spec for 8-bit tangent-space normal maps!
                let nprops_path = sdf::Path::new(&tp).unwrap();
                let mut extra = Vec::new();
                add_attr(&mut data, &tp, "inputs:scale", "float4", Value::Vec4f(gf::vec4f(2.0, 2.0, 2.0, 1.0)), false, &mut extra)?;
                add_attr(&mut data, &tp, "inputs:bias", "float4", Value::Vec4f(gf::vec4f(-1.0, -1.0, -1.0, 0.0)), false, &mut extra)?;
                if let Some(spec) = data.spec_mut(&nprops_path) {
                    let mut cur = match spec.get(ChildrenKey::PropertyChildren.as_str()) {
                        Some(Value::TokenVec(v)) => v.clone(),
                        _ => Vec::new(),
                    };
                    cur.extend(extra);
                    spec.add(ChildrenKey::PropertyChildren, Value::TokenVec(cur));
                }
                children.push("NormalTex");
                add_port(&mut data, &spath, "inputs:normal", "normal3f", &mut sprops)?;
                connect_attr(&mut data, &spath, "inputs:normal", &format!("{tp}.outputs:rgb"));

                // MaterialX ND_image_vector3 -> ND_normalmap -> MaterialXSurface.inputs:normal
                let mx_wrap = eff_wrap;
                let mx_ni = format!("{mpath}/MtlxNormalImg");
                children.push("MtlxNormalImg");
                create_prim(&mut data, &mx_ni, Some("Shader"), Specifier::Def)?;
                let mut mp = Vec::new();
                add_attr(&mut data, &mx_ni, "info:id", "token", Value::Token("ND_image_vector3".into()), true, &mut mp)?;
                add_attr(&mut data, &mx_ni, "inputs:file", "asset", Value::AssetPath(AssetPath::new(ntex)), false, &mut mp)?;
                if let Some(fspec) = data.spec_mut(&sdf::Path::new(&format!("{mx_ni}.inputs:file")).unwrap()) {
                    fspec.add("colorSpace", Value::Token("raw".into()));
                }
                add_attr(&mut data, &mx_ni, "inputs:uaddressmode", "string", Value::String(mx_wrap.into()), false, &mut mp)?;
                add_attr(&mut data, &mx_ni, "inputs:vaddressmode", "string", Value::String(mx_wrap.into()), false, &mut mp)?;
                add_port(&mut data, &mx_ni, "inputs:texcoord", "float2", &mut mp)?;
                connect_attr(&mut data, &mx_ni, "inputs:texcoord", &mtc_out);
                add_port(&mut data, &mx_ni, "outputs:out", "float3", &mut mp)?;
                finish_props(&mut data, &mx_ni, mp);

                let mx_nm = format!("{mpath}/MtlxNormalMap");
                children.push("MtlxNormalMap");
                create_prim(&mut data, &mx_nm, Some("Shader"), Specifier::Def)?;
                let mut np = Vec::new();
                add_attr(&mut data, &mx_nm, "info:id", "token", Value::Token("ND_normalmap".into()), true, &mut np)?;
                add_port(&mut data, &mx_nm, "inputs:in", "float3", &mut np)?;
                connect_attr(&mut data, &mx_nm, "inputs:in", &format!("{mx_ni}.outputs:out"));
                add_port(&mut data, &mx_nm, "outputs:out", "float3", &mut np)?;
                finish_props(&mut data, &mx_nm, np);
                add_port(&mut data, &mtlx_path, "inputs:normal", "float3", &mut xprops)?;
                connect_attr(&mut data, &mtlx_path, "inputs:normal", &format!("{mx_nm}.outputs:out"));
            }
            if let Some(otex) = orm_rel {
                let eff_wrap = if sss_rel.is_some() { fol_wrap } else { "repeat" };
                let tp = add_uv_tex_wrap(&mut data, &mpath, "OrmTex", &st_out, otex, "raw", eff_wrap)?;
                children.push("OrmTex");
                add_port(&mut data, &spath, "inputs:occlusion", "float", &mut sprops)?;
                connect_attr(&mut data, &spath, "inputs:occlusion", &format!("{tp}.outputs:r"));
                add_port(&mut data, &spath, "inputs:roughness", "float", &mut sprops)?;
                connect_attr(&mut data, &spath, "inputs:roughness", &format!("{tp}.outputs:g"));

                // MaterialX ORM image -> ND_separate3_color3 -> G into specular_roughness
                let mx_wrap = eff_wrap;
                let mx_oi = format!("{mpath}/MtlxOrmImg");
                children.push("MtlxOrmImg");
                create_prim(&mut data, &mx_oi, Some("Shader"), Specifier::Def)?;
                let mut op = Vec::new();
                add_attr(&mut data, &mx_oi, "info:id", "token", Value::Token("ND_image_color3".into()), true, &mut op)?;
                add_attr(&mut data, &mx_oi, "inputs:file", "asset", Value::AssetPath(AssetPath::new(otex)), false, &mut op)?;
                if let Some(fspec) = data.spec_mut(&sdf::Path::new(&format!("{mx_oi}.inputs:file")).unwrap()) {
                    fspec.add("colorSpace", Value::Token("raw".into()));
                }
                add_attr(&mut data, &mx_oi, "inputs:uaddressmode", "string", Value::String(mx_wrap.into()), false, &mut op)?;
                add_attr(&mut data, &mx_oi, "inputs:vaddressmode", "string", Value::String(mx_wrap.into()), false, &mut op)?;
                add_port(&mut data, &mx_oi, "inputs:texcoord", "float2", &mut op)?;
                connect_attr(&mut data, &mx_oi, "inputs:texcoord", &mtc_out);
                add_port(&mut data, &mx_oi, "outputs:out", "color3f", &mut op)?;
                finish_props(&mut data, &mx_oi, op);

                let mx_sp = format!("{mpath}/MtlxOrmSplit");
                children.push("MtlxOrmSplit");
                create_prim(&mut data, &mx_sp, Some("Shader"), Specifier::Def)?;
                let mut spp = Vec::new();
                add_attr(&mut data, &mx_sp, "info:id", "token", Value::Token("ND_separate3_color3".into()), true, &mut spp)?;
                add_port(&mut data, &mx_sp, "inputs:in", "color3f", &mut spp)?;
                connect_attr(&mut data, &mx_sp, "inputs:in", &format!("{mx_oi}.outputs:out"));
                add_port(&mut data, &mx_sp, "outputs:outr", "float", &mut spp)?;
                add_port(&mut data, &mx_sp, "outputs:outg", "float", &mut spp)?;
                add_port(&mut data, &mx_sp, "outputs:outb", "float", &mut spp)?;
                finish_props(&mut data, &mx_sp, spp);
                add_port(&mut data, &mtlx_path, "inputs:specular_roughness", "float", &mut xprops)?;
                connect_attr(&mut data, &mtlx_path, "inputs:specular_roughness", &format!("{mx_sp}.outputs:outg"));
                add_port(&mut data, &mtlx_path, "inputs:metalness", "float", &mut xprops)?;
                connect_attr(&mut data, &mtlx_path, "inputs:metalness", &format!("{mx_sp}.outputs:outb"));
                // Keep MaterialX base_color un-multiplied by AO so UE5 Lumen GI doesn't double-darken crevices!
                // (UsdPreviewSurface.inputs:occlusion still carries the ORM red channel.)
            } else {
                add_attr(&mut data, &spath, "inputs:roughness", "float", Value::Float(rough), false, &mut sprops)?;
                add_attr(&mut data, &mtlx_path, "inputs:specular_roughness", "float", Value::Float(rough), false, &mut xprops)?;
            }
            if let Some(bc_src) = mtlx_base_out {
                add_port(&mut data, &mtlx_path, "inputs:base_color", "color3f", &mut xprops)?;
                connect_attr(&mut data, &mtlx_path, "inputs:base_color", &bc_src);
            }
            if let Some(htex) = height_rel {
                let tp = add_uv_tex(&mut data, &mpath, "HeightTex", &st_out, htex, "raw")?;
                children.push("HeightTex");
                // Scale PreviewSurface displacement to +/-1cm (never +1.0m!) matching MaterialX ND_displacement_float!
                let ht_scale = format!("{tp}.inputs:scale");
                let ht_bias = format!("{tp}.inputs:bias");
                let ht_props = {
                    let spec = data.spec_mut(&sdf::Path::new(&tp).unwrap()).unwrap();
                    let mut v = match spec.get(ChildrenKey::PropertyChildren.into()) {
                        Some(Value::TokenVec(existing)) => existing.clone(),
                        _ => Vec::new(),
                    };
                    v.push("inputs:scale".into());
                    v.push("inputs:bias".into());
                    v
                };
                data.spec_mut(&sdf::Path::new(&tp).unwrap()).unwrap().add(
                    ChildrenKey::PropertyChildren,
                    Value::TokenVec(ht_props),
                );
                let sc_spec = data.create_spec(sdf::Path::new(&ht_scale).unwrap(), SpecType::Attribute);
                sc_spec.add(FieldKey::TypeName, Value::Token("float4".into()));
                sc_spec.add(FieldKey::Variability, Value::Variability(Variability::Varying));
                sc_spec.add(FieldKey::Default, Value::Vec4f(gf::vec4f(0.02, 0.02, 0.02, 1.0)));
                let bi_spec = data.create_spec(sdf::Path::new(&ht_bias).unwrap(), SpecType::Attribute);
                bi_spec.add(FieldKey::TypeName, Value::Token("float4".into()));
                bi_spec.add(FieldKey::Variability, Value::Variability(Variability::Varying));
                bi_spec.add(FieldKey::Default, Value::Vec4f(gf::vec4f(-0.01, -0.01, -0.01, 0.0)));
                add_port(&mut data, &spath, "inputs:displacement", "float", &mut sprops)?;
                connect_attr(&mut data, &spath, "inputs:displacement", &format!("{tp}.outputs:r"));

                // Wire bark_height.png into MaterialX displacement output!
                let mx_wrap = if sss_rel.is_some() { "clamp" } else { "repeat" };
                let mx_hi = format!("{mpath}/MtlxHeightImg");
                children.push("MtlxHeightImg");
                create_prim(&mut data, &mx_hi, Some("Shader"), Specifier::Def)?;
                let mut hp = Vec::new();
                add_attr(&mut data, &mx_hi, "info:id", "token", Value::Token("ND_image_float".into()), true, &mut hp)?;
                add_attr(&mut data, &mx_hi, "inputs:file", "asset", Value::AssetPath(AssetPath::new(htex)), false, &mut hp)?;
                if let Some(fspec) = data.spec_mut(&sdf::Path::new(&format!("{mx_hi}.inputs:file")).unwrap()) {
                    fspec.add("colorSpace", Value::Token("raw".into()));
                }
                add_attr(&mut data, &mx_hi, "inputs:uaddressmode", "string", Value::String(mx_wrap.into()), false, &mut hp)?;
                add_attr(&mut data, &mx_hi, "inputs:vaddressmode", "string", Value::String(mx_wrap.into()), false, &mut hp)?;
                add_port(&mut data, &mx_hi, "inputs:texcoord", "float2", &mut hp)?;
                connect_attr(&mut data, &mx_hi, "inputs:texcoord", &mtc_out);
                add_port(&mut data, &mx_hi, "outputs:out", "float", &mut hp)?;
                finish_props(&mut data, &mx_hi, hp);

                let mx_hc = format!("{mpath}/MtlxHeightCenter");
                children.push("MtlxHeightCenter");
                create_prim(&mut data, &mx_hc, Some("Shader"), Specifier::Def)?;
                let mut hcp = Vec::new();
                add_attr(&mut data, &mx_hc, "info:id", "token", Value::Token("ND_subtract_float".into()), true, &mut hcp)?;
                add_port(&mut data, &mx_hc, "inputs:in1", "float", &mut hcp)?;
                connect_attr(&mut data, &mx_hc, "inputs:in1", &format!("{mx_hi}.outputs:out"));
                add_attr(&mut data, &mx_hc, "inputs:in2", "float", Value::Float(0.5), false, &mut hcp)?;
                add_port(&mut data, &mx_hc, "outputs:out", "float", &mut hcp)?;
                finish_props(&mut data, &mx_hc, hcp);

                let mx_dp = format!("{mpath}/MtlxDisplace");
                children.push("MtlxDisplace");
                create_prim(&mut data, &mx_dp, Some("Shader"), Specifier::Def)?;
                let mut dpp = Vec::new();
                add_attr(&mut data, &mx_dp, "info:id", "token", Value::Token("ND_displacement_float".into()), true, &mut dpp)?;
                add_port(&mut data, &mx_dp, "inputs:displacement", "float", &mut dpp)?;
                connect_attr(&mut data, &mx_dp, "inputs:displacement", &format!("{mx_hc}.outputs:out"));
                add_attr(&mut data, &mx_dp, "inputs:scale", "float", Value::Float(0.02), false, &mut dpp)?;
                add_port(&mut data, &mx_dp, "outputs:out", "token", &mut dpp)?;
                finish_props(&mut data, &mx_dp, dpp);
                has_mtlx_disp = true;
            }
            if let Some(stex) = sss_rel {
                // Wired directly into MaterialXSurface.inputs:subsurface (zero orphan nodes!)
                let mx_ss = format!("{mpath}/MtlxSssImg");
                children.push("MtlxSssImg");
                create_prim(&mut data, &mx_ss, Some("Shader"), Specifier::Def)?;
                let mut sp = Vec::new();
                add_attr(&mut data, &mx_ss, "info:id", "token", Value::Token("ND_image_float".into()), true, &mut sp)?;
                add_attr(&mut data, &mx_ss, "inputs:file", "asset", Value::AssetPath(AssetPath::new(stex)), false, &mut sp)?;
                if let Some(fspec) = data.spec_mut(&sdf::Path::new(&format!("{mx_ss}.inputs:file")).unwrap()) {
                    fspec.add("colorSpace", Value::Token("raw".into()));
                }
                add_attr(&mut data, &mx_ss, "inputs:uaddressmode", "string", Value::String(fol_wrap.into()), false, &mut sp)?;
                add_attr(&mut data, &mx_ss, "inputs:vaddressmode", "string", Value::String(fol_wrap.into()), false, &mut sp)?;
                add_port(&mut data, &mx_ss, "inputs:texcoord", "float2", &mut sp)?;
                connect_attr(&mut data, &mx_ss, "inputs:texcoord", &mtc_out);
                add_port(&mut data, &mx_ss, "outputs:out", "float", &mut sp)?;
                finish_props(&mut data, &mx_ss, sp);
                add_port(&mut data, &mtlx_path, "inputs:subsurface", "float", &mut xprops)?;
                connect_attr(&mut data, &mtlx_path, "inputs:subsurface", &format!("{mx_ss}.outputs:out"));
            }
        } else {
            add_attr(&mut data, &spath, "inputs:diffuseColor", "color3f", Value::Vec3f(gf::vec3f(color[0], color[1], color[2])), false, &mut sprops)?;
            add_attr(&mut data, &spath, "inputs:roughness", "float", Value::Float(rough), false, &mut sprops)?;
            add_attr(&mut data, &mtlx_path, "inputs:base_color", "color3f", Value::Vec3f(gf::vec3f(color[0], color[1], color[2])), false, &mut xprops)?;
            add_attr(&mut data, &mtlx_path, "inputs:specular_roughness", "float", Value::Float(rough), false, &mut xprops)?;
        }

        finish_props(&mut data, &spath, sprops);
        finish_props(&mut data, &mtlx_path, xprops);
        set_prim_children(&mut data, &mpath, &children);

        let mut mprops = Vec::new();
        add_port(&mut data, &mpath, "outputs:surface", "token", &mut mprops)?;
        connect_attr(&mut data, &mpath, "outputs:surface", &format!("{spath}.outputs:surface"));
        add_port(&mut data, &mpath, "outputs:mtlx:surface", "token", &mut mprops)?;
        connect_attr(&mut data, &mpath, "outputs:mtlx:surface", &format!("{mtlx_path}.outputs:out"));
        if has_mtlx_disp {
            add_port(&mut data, &mpath, "outputs:mtlx:displacement", "token", &mut mprops)?;
            connect_attr(&mut data, &mpath, "outputs:mtlx:displacement", &format!("{mpath}/MtlxDisplace.outputs:out"));
        }
        if target == TargetProfile::Ue57 {
            add_attr(
                &mut data,
                &mpath,
                "unreal:materialPath",
                "string",
                Value::String(format!("/Game/Foliage/{sp_id}/M_{sp_id}_{name}")),
                true,
                &mut mprops,
            )?;
        }
        finish_props(&mut data, &mpath, mprops);
        Ok(())
    };

    let b = asset.bark_tint;
    let l = asset.leaf_tint;
    let s = asset.leaf_sss_tint;
    add_dual_mat(
        "Bark",
        [b.x, b.y, b.z],
        asset.bark_roughness,
        Some("../textures/bark_albedo.png"),
        Some("../textures/bark_normal.png"),
        Some("../textures/bark_orm.png"),
        Some("../textures/bark_height.png"),
        None,
        [0.0; 3],
    )?;
    if has_any_foliage {
        add_dual_mat(
            "Foliage",
            [l.x, l.y, l.z],
            asset.leaf_roughness,
            Some("../textures/leaf_albedo.png"),
            Some("../textures/leaf_normal.png"),
            Some("../textures/leaf_orm.png"),
            None,
            Some("../textures/leaf_sss.png"),
            [s.x, s.y, s.z],
        )?;
    }
    if has_accent {
        add_dual_mat(
            "Accent",
            [sylva_core::ACCENT_REF; 3],
            recipe.accent_roughness,
            Some("../textures/accent_albedo.png"),
            Some("../textures/accent_normal.png"),
            Some("../textures/accent_orm.png"),
            None,
            None,
            [0.0; 3],
        )?;
    }

    TextWriter::write_to_file(&data, path.to_str().unwrap())
        .map_err(|e| anyhow::anyhow!("TextWriter failed for {}: {e}", path.display()))?;
    Ok(())
}

/// Isolated cutout impostor + LOD alpha-card material layer (`layers/mtl_impostor.usda`)
/// referenced SOLELY by `layers/geo_lod.usda` so flattened `profile="nanite"` stages contain 0 `opacityThreshold`s!
fn write_mtl_impostor_layer(
    path: &Path,
    sp_id: &str,
    target: TargetProfile,
    maps: ImpostorMaps,
    has_lod_cards: bool,
    has_lod_card_orm: bool,
    foliage: &sylva_core::FoliageParams,
) -> Result<()> {
    let ImpostorMaps { atlas: has_impostor, normal: has_normal, orm: has_orm, sss: has_sss, .. } = maps;
    let (leaf_roughness, sss_color) = (foliage.roughness, foliage.sss_color);
    let mut data = sdf::Data::new();
    add_stage_meta(&mut data, "ImpostorLooks", "Isolated distant LOD cutout materials (never loaded by nanite)");
    set_prim_children(&mut data, "/", &["ImpostorLooks"]);
    create_prim(&mut data, "/ImpostorLooks", Some("Scope"), Specifier::Def)?;
    let mut il_children = Vec::new();
    if has_impostor {
        il_children.push("Impostor");
    }
    if has_lod_cards {
        il_children.push("LodCards");
    }
    set_prim_children(&mut data, "/ImpostorLooks", &il_children);

    if has_impostor {
    let mpath = "/ImpostorLooks/Impostor";
    let spath = format!("{mpath}/PreviewSurface");
    let st_path = format!("{mpath}/STReader");
    create_prim(&mut data, mpath, Some("Material"), Specifier::Def)?;

    create_prim(&mut data, &st_path, Some("Shader"), Specifier::Def)?;
    let mut rp = Vec::new();
    add_attr(&mut data, &st_path, "info:id", "token", Value::Token("UsdPrimvarReader_float2".into()), true, &mut rp)?;
    add_attr(&mut data, &st_path, "inputs:varname", "string", Value::String("st".into()), false, &mut rp)?;
    add_port(&mut data, &st_path, "outputs:result", "float2", &mut rp)?;
    finish_props(&mut data, &st_path, rp);
    let st_out = format!("{st_path}.outputs:result");

    let tp = add_uv_tex(&mut data, mpath, "DiffuseTex", &st_out, "../textures/impostor_atlas.png", "sRGB")?;
    for wrap_attr in ["inputs:wrapS", "inputs:wrapT"] {
        if let Some(spec) = data.spec_mut(&sdf::Path::new(&format!("{tp}.{wrap_attr}")).unwrap()) {
            spec.add(FieldKey::Default, Value::Token("clamp".into()));
        }
    }

    let mut imp_children = vec![
        "PreviewSurface", "STReader", "DiffuseTex", "MtlxTexCoord", "MtlxAlbedo",
        "MtlxSplit", "MtlxRgb", "MtlxImpostorTint", "MtlxAlphaCut", "MtlxOpacityRgb",
        "MaterialXSurface",
    ];
    let mut norm_tp_opt: Option<String> = None;
    if has_normal {
        let ntp = add_uv_tex(&mut data, mpath, "NormalTex", &st_out, "../textures/impostor_normal.png", "raw")?;
        for wrap_attr in ["inputs:wrapS", "inputs:wrapT"] {
            if let Some(spec) = data.spec_mut(&sdf::Path::new(&format!("{ntp}.{wrap_attr}")).unwrap()) {
                spec.add(FieldKey::Default, Value::Token("clamp".into()));
            }
        }
        let mut extra = Vec::new();
        add_attr(&mut data, &ntp, "inputs:scale", "float4", Value::Vec4f(gf::vec4f(2.0, 2.0, 2.0, 1.0)), false, &mut extra)?;
        add_attr(&mut data, &ntp, "inputs:bias", "float4", Value::Vec4f(gf::vec4f(-1.0, -1.0, -1.0, 0.0)), false, &mut extra)?;
        if let Some(spec) = data.spec_mut(&sdf::Path::new(&ntp).unwrap()) {
            let mut cur = match spec.get(ChildrenKey::PropertyChildren.as_str()) {
                Some(Value::TokenVec(v)) => v.clone(),
                _ => Vec::new(),
            };
            cur.extend(extra);
            spec.add(ChildrenKey::PropertyChildren, Value::TokenVec(cur));
        }
        imp_children.push("NormalTex");
        norm_tp_opt = Some(ntp);
    }

    create_prim(&mut data, &spath, Some("Shader"), Specifier::Def)?;
    let mut sprops = Vec::new();
    add_attr(&mut data, &spath, "info:id", "token", Value::Token("UsdPreviewSurface".into()), true, &mut sprops)?;
    let imp_rough = (leaf_roughness * 0.55 + 0.85 * 0.45).clamp(0.64, 0.84);
    if has_orm {
        let otp = add_uv_tex(&mut data, mpath, "OrmTex", &st_out, "../textures/impostor_orm.png", "raw")?;
        for wa in ["inputs:wrapS", "inputs:wrapT"] {
            if let Some(spec) = data.spec_mut(&sdf::Path::new(&format!("{otp}.{wa}")).unwrap()) {
                spec.add(FieldKey::Default, Value::Token("clamp".into()));
            }
        }
        imp_children.push("OrmTex");
        add_port(&mut data, &spath, "inputs:occlusion", "float", &mut sprops)?;
        connect_attr(&mut data, &spath, "inputs:occlusion", &format!("{otp}.outputs:r"));
        add_port(&mut data, &spath, "inputs:roughness", "float", &mut sprops)?;
        connect_attr(&mut data, &spath, "inputs:roughness", &format!("{otp}.outputs:g"));
    } else {
        add_attr(&mut data, &spath, "inputs:roughness", "float", Value::Float(imp_rough), false, &mut sprops)?;
    }
    add_attr(&mut data, &spath, "inputs:metallic", "float", Value::Float(0.0), false, &mut sprops)?;
    add_attr(&mut data, &spath, "inputs:opacityThreshold", "float", Value::Float(0.5), false, &mut sprops)?;
    add_port(&mut data, &spath, "inputs:diffuseColor", "color3f", &mut sprops)?;
    connect_attr(&mut data, &spath, "inputs:diffuseColor", &format!("{tp}.outputs:rgb"));
    if let Some(ref ntp) = norm_tp_opt {
        add_port(&mut data, &spath, "inputs:normal", "normal3f", &mut sprops)?;
        connect_attr(&mut data, &spath, "inputs:normal", &format!("{ntp}.outputs:rgb"));
    }
    add_port(&mut data, &spath, "inputs:opacity", "float", &mut sprops)?;
    connect_attr(&mut data, &spath, "inputs:opacity", &format!("{tp}.outputs:a"));
    add_port(&mut data, &spath, "outputs:surface", "token", &mut sprops)?;
    finish_props(&mut data, &spath, sprops);

    let mtc = format!("{mpath}/MtlxTexCoord");
    create_prim(&mut data, &mtc, Some("Shader"), Specifier::Def)?;
    let mut mtcp = Vec::new();
    add_attr(&mut data, &mtc, "info:id", "token", Value::Token("ND_texcoord_vector2".into()), true, &mut mtcp)?;
    add_attr(&mut data, &mtc, "inputs:index", "int", Value::Int(0), false, &mut mtcp)?;
    add_port(&mut data, &mtc, "outputs:out", "float2", &mut mtcp)?;
    finish_props(&mut data, &mtc, mtcp);

    let mx_a = format!("{mpath}/MtlxAlbedo");
    create_prim(&mut data, &mx_a, Some("Shader"), Specifier::Def)?;
    let mut mp = Vec::new();
    add_attr(&mut data, &mx_a, "info:id", "token", Value::Token("ND_image_color4".into()), true, &mut mp)?;
    add_attr(&mut data, &mx_a, "inputs:file", "asset", Value::AssetPath(AssetPath::new("../textures/impostor_atlas.png")), false, &mut mp)?;
    if let Some(fspec) = data.spec_mut(&sdf::Path::new(&format!("{mx_a}.inputs:file")).unwrap()) {
        fspec.add("colorSpace", Value::Token("srgb_texture".into()));
    }
    add_attr(&mut data, &mx_a, "inputs:uaddressmode", "string", Value::String("clamp".into()), false, &mut mp)?;
    add_attr(&mut data, &mx_a, "inputs:vaddressmode", "string", Value::String("clamp".into()), false, &mut mp)?;
    add_port(&mut data, &mx_a, "inputs:texcoord", "float2", &mut mp)?;
    connect_attr(&mut data, &mx_a, "inputs:texcoord", &format!("{mtc}.outputs:out"));
    add_port(&mut data, &mx_a, "outputs:out", "color4f", &mut mp)?;
    finish_props(&mut data, &mx_a, mp);

    let mx_sep = format!("{mpath}/MtlxSplit");
    create_prim(&mut data, &mx_sep, Some("Shader"), Specifier::Def)?;
    let mut sepp = Vec::new();
    add_attr(&mut data, &mx_sep, "info:id", "token", Value::Token("ND_separate4_color4".into()), true, &mut sepp)?;
    add_port(&mut data, &mx_sep, "inputs:in", "color4f", &mut sepp)?;
    connect_attr(&mut data, &mx_sep, "inputs:in", &format!("{mx_a}.outputs:out"));
    for ch in ["outputs:outr", "outputs:outg", "outputs:outb", "outputs:outa"] {
        add_port(&mut data, &mx_sep, ch, "float", &mut sepp)?;
    }
    finish_props(&mut data, &mx_sep, sepp);

    let mx_rgb = format!("{mpath}/MtlxRgb");
    create_prim(&mut data, &mx_rgb, Some("Shader"), Specifier::Def)?;
    let mut rgbp = Vec::new();
    add_attr(&mut data, &mx_rgb, "info:id", "token", Value::Token("ND_combine3_color3".into()), true, &mut rgbp)?;
    for (in_ch, out_ch) in [("inputs:in1", "outr"), ("inputs:in2", "outg"), ("inputs:in3", "outb")] {
        add_port(&mut data, &mx_rgb, in_ch, "float", &mut rgbp)?;
        connect_attr(&mut data, &mx_rgb, in_ch, &format!("{mx_sep}.outputs:{out_ch}"));
    }
    add_port(&mut data, &mx_rgb, "outputs:out", "color3f", &mut rgbp)?;
    finish_props(&mut data, &mx_rgb, rgbp);

    let mx_tint = format!("{mpath}/MtlxImpostorTint");
    create_prim(&mut data, &mx_tint, Some("Shader"), Specifier::Def)?;
    let mut tp_mx = Vec::new();
    add_attr(&mut data, &mx_tint, "info:id", "token", Value::Token("ND_multiply_color3".into()), true, &mut tp_mx)?;
    add_port(&mut data, &mx_tint, "inputs:in1", "color3f", &mut tp_mx)?;
    connect_attr(&mut data, &mx_tint, "inputs:in1", &format!("{mx_rgb}.outputs:out"));
    add_attr(&mut data, &mx_tint, "inputs:in2", "color3f", Value::Vec3f(gf::vec3f(1.0, 1.0, 1.0)), false, &mut tp_mx)?;
    add_port(&mut data, &mx_tint, "outputs:out", "color3f", &mut tp_mx)?;
    finish_props(&mut data, &mx_tint, tp_mx);

    // Cutout alpha threshold node (`outa > 0.5 ? 1.0 : 0.0`) matching UsdPreviewSurface!
    let mx_cut = format!("{mpath}/MtlxAlphaCut");
    create_prim(&mut data, &mx_cut, Some("Shader"), Specifier::Def)?;
    let mut cp = Vec::new();
    add_attr(&mut data, &mx_cut, "info:id", "token", Value::Token("ND_ifgreater_float".into()), true, &mut cp)?;
    add_port(&mut data, &mx_cut, "inputs:value1", "float", &mut cp)?;
    connect_attr(&mut data, &mx_cut, "inputs:value1", &format!("{mx_sep}.outputs:outa"));
    add_attr(&mut data, &mx_cut, "inputs:value2", "float", Value::Float(0.5), false, &mut cp)?;
    add_attr(&mut data, &mx_cut, "inputs:in1", "float", Value::Float(1.0), false, &mut cp)?;
    add_attr(&mut data, &mx_cut, "inputs:in2", "float", Value::Float(0.0), false, &mut cp)?;
    add_port(&mut data, &mx_cut, "outputs:out", "float", &mut cp)?;
    finish_props(&mut data, &mx_cut, cp);

    let mx_opac = format!("{mpath}/MtlxOpacityRgb");
    create_prim(&mut data, &mx_opac, Some("Shader"), Specifier::Def)?;
    let mut opp = Vec::new();
    add_attr(&mut data, &mx_opac, "info:id", "token", Value::Token("ND_combine3_color3".into()), true, &mut opp)?;
    for in_ch in ["inputs:in1", "inputs:in2", "inputs:in3"] {
        add_port(&mut data, &mx_opac, in_ch, "float", &mut opp)?;
        connect_attr(&mut data, &mx_opac, in_ch, &format!("{mx_cut}.outputs:out"));
    }
    add_port(&mut data, &mx_opac, "outputs:out", "color3f", &mut opp)?;
    finish_props(&mut data, &mx_opac, opp);

    let mx_s = format!("{mpath}/MaterialXSurface");
    create_prim(&mut data, &mx_s, Some("Shader"), Specifier::Def)?;
    let mut xp = Vec::new();
    add_attr(&mut data, &mx_s, "info:id", "token", Value::Token("ND_standard_surface_surfaceshader".into()), true, &mut xp)?;
    add_attr(&mut data, &mx_s, "inputs:base", "float", Value::Float(1.0), false, &mut xp)?;
    let imp_rough_mx = (leaf_roughness * 0.55 + 0.85 * 0.45).clamp(0.64, 0.84);
    if has_orm {
        let mx_orm = format!("{mpath}/MtlxOrmImg");
        create_prim(&mut data, &mx_orm, Some("Shader"), Specifier::Def)?;
        let mut op = Vec::new();
        add_attr(&mut data, &mx_orm, "info:id", "token", Value::Token("ND_image_vector3".into()), true, &mut op)?;
        add_attr(&mut data, &mx_orm, "inputs:file", "asset", Value::AssetPath(AssetPath::new("../textures/impostor_orm.png")), false, &mut op)?;
        if let Some(fspec) = data.spec_mut(&sdf::Path::new(&format!("{mx_orm}.inputs:file")).unwrap()) {
            fspec.add("colorSpace", Value::Token("raw".into()));
        }
        add_attr(&mut data, &mx_orm, "inputs:uaddressmode", "string", Value::String("clamp".into()), false, &mut op)?;
        add_attr(&mut data, &mx_orm, "inputs:vaddressmode", "string", Value::String("clamp".into()), false, &mut op)?;
        add_port(&mut data, &mx_orm, "inputs:texcoord", "float2", &mut op)?;
        connect_attr(&mut data, &mx_orm, "inputs:texcoord", &format!("{mtc}.outputs:out"));
        add_port(&mut data, &mx_orm, "outputs:out", "float3", &mut op)?;
        finish_props(&mut data, &mx_orm, op);
        let mx_os = format!("{mpath}/MtlxOrmSep");
        create_prim(&mut data, &mx_os, Some("Shader"), Specifier::Def)?;
        let mut osp = Vec::new();
        add_attr(&mut data, &mx_os, "info:id", "token", Value::Token("ND_separate3_vector3".into()), true, &mut osp)?;
        add_port(&mut data, &mx_os, "inputs:in", "float3", &mut osp)?;
        connect_attr(&mut data, &mx_os, "inputs:in", &format!("{mx_orm}.outputs:out"));
        add_port(&mut data, &mx_os, "outputs:outx", "float", &mut osp)?;
        add_port(&mut data, &mx_os, "outputs:outy", "float", &mut osp)?;
        finish_props(&mut data, &mx_os, osp);
        add_port(&mut data, &mx_s, "inputs:specular_roughness", "float", &mut xp)?;
        connect_attr(&mut data, &mx_s, "inputs:specular_roughness", &format!("{mx_os}.outputs:outy"));
        imp_children.push("MtlxOrmImg");
        imp_children.push("MtlxOrmSep");
    } else {
        add_attr(&mut data, &mx_s, "inputs:specular_roughness", "float", Value::Float(imp_rough_mx), false, &mut xp)?;
    }
    add_port(&mut data, &mx_s, "inputs:base_color", "color3f", &mut xp)?;
    connect_attr(&mut data, &mx_s, "inputs:base_color", &format!("{mx_tint}.outputs:out"));
    if has_normal {
        let mx_ni = format!("{mpath}/MtlxNormalImg");
        create_prim(&mut data, &mx_ni, Some("Shader"), Specifier::Def)?;
        let mut nip = Vec::new();
        add_attr(&mut data, &mx_ni, "info:id", "token", Value::Token("ND_image_vector3".into()), true, &mut nip)?;
        add_attr(&mut data, &mx_ni, "inputs:file", "asset", Value::AssetPath(AssetPath::new("../textures/impostor_normal.png")), false, &mut nip)?;
        if let Some(fspec) = data.spec_mut(&sdf::Path::new(&format!("{mx_ni}.inputs:file")).unwrap()) {
            fspec.add("colorSpace", Value::Token("raw".into()));
        }
        add_attr(&mut data, &mx_ni, "inputs:uaddressmode", "string", Value::String("clamp".into()), false, &mut nip)?;
        add_attr(&mut data, &mx_ni, "inputs:vaddressmode", "string", Value::String("clamp".into()), false, &mut nip)?;
        add_port(&mut data, &mx_ni, "inputs:texcoord", "float2", &mut nip)?;
        connect_attr(&mut data, &mx_ni, "inputs:texcoord", &format!("{mtc}.outputs:out"));
        add_port(&mut data, &mx_ni, "outputs:out", "float3", &mut nip)?;
        finish_props(&mut data, &mx_ni, nip);

        let mx_nm = format!("{mpath}/MtlxNormalMap");
        create_prim(&mut data, &mx_nm, Some("Shader"), Specifier::Def)?;
        let mut nmp = Vec::new();
        add_attr(&mut data, &mx_nm, "info:id", "token", Value::Token("ND_normalmap".into()), true, &mut nmp)?;
        add_port(&mut data, &mx_nm, "inputs:in", "float3", &mut nmp)?;
        connect_attr(&mut data, &mx_nm, "inputs:in", &format!("{mx_ni}.outputs:out"));
        add_port(&mut data, &mx_nm, "outputs:out", "float3", &mut nmp)?;
        finish_props(&mut data, &mx_nm, nmp);
        add_port(&mut data, &mx_s, "inputs:normal", "float3", &mut xp)?;
        connect_attr(&mut data, &mx_s, "inputs:normal", &format!("{mx_nm}.outputs:out"));
        imp_children.push("MtlxNormalImg");
        imp_children.push("MtlxNormalMap");
    }
    if has_sss {
        let mx_si = format!("{mpath}/MtlxSssImg");
        create_prim(&mut data, &mx_si, Some("Shader"), Specifier::Def)?;
        let mut sip = Vec::new();
        add_attr(&mut data, &mx_si, "info:id", "token", Value::Token("ND_image_float".into()), true, &mut sip)?;
        add_attr(&mut data, &mx_si, "inputs:file", "asset", Value::AssetPath(AssetPath::new("../textures/impostor_sss.png")), false, &mut sip)?;
        if let Some(fspec) = data.spec_mut(&sdf::Path::new(&format!("{mx_si}.inputs:file")).unwrap()) {
            fspec.add("colorSpace", Value::Token("raw".into()));
        }
        add_attr(&mut data, &mx_si, "inputs:uaddressmode", "string", Value::String("clamp".into()), false, &mut sip)?;
        add_attr(&mut data, &mx_si, "inputs:vaddressmode", "string", Value::String("clamp".into()), false, &mut sip)?;
        add_port(&mut data, &mx_si, "inputs:texcoord", "float2", &mut sip)?;
        connect_attr(&mut data, &mx_si, "inputs:texcoord", &format!("{mtc}.outputs:out"));
        add_port(&mut data, &mx_si, "outputs:out", "float", &mut sip)?;
        finish_props(&mut data, &mx_si, sip);
        add_port(&mut data, &mx_s, "inputs:subsurface", "float", &mut xp)?;
        connect_attr(&mut data, &mx_s, "inputs:subsurface", &format!("{mx_si}.outputs:out"));
        add_attr(&mut data, &mx_s, "inputs:subsurface_color", "color3f", Value::Vec3f(gf::vec3f(sss_color[0], sss_color[1], sss_color[2])), false, &mut xp)?;
        imp_children.push("MtlxSssImg");
    }
    add_port(&mut data, &mx_s, "inputs:opacity", "color3f", &mut xp)?;
    connect_attr(&mut data, &mx_s, "inputs:opacity", &format!("{mx_opac}.outputs:out"));
    add_port(&mut data, &mx_s, "outputs:out", "token", &mut xp)?;
    finish_props(&mut data, &mx_s, xp);

    set_prim_children(&mut data, mpath, &imp_children);
    let mut mprops = Vec::new();
    add_port(&mut data, mpath, "outputs:surface", "token", &mut mprops)?;
    connect_attr(&mut data, mpath, "outputs:surface", &format!("{spath}.outputs:surface"));
    add_port(&mut data, mpath, "outputs:mtlx:surface", "token", &mut mprops)?;
    connect_attr(&mut data, mpath, "outputs:mtlx:surface", &format!("{mx_s}.outputs:out"));
    if target == TargetProfile::Ue57 {
        add_attr(
            &mut data,
            mpath,
            "unreal:materialPath",
            "string",
            Value::String(format!("/Game/Foliage/{sp_id}/M_{sp_id}_Impostor")),
            true,
            &mut mprops,
        )?;
    }
    finish_props(&mut data, mpath, mprops);
    }

    // Optional `/ImpostorLooks/LodCards` alpha-cutout twig/spray card material for `LOD0`–`LOD3`!
    if has_lod_cards {
        let cm = "/ImpostorLooks/LodCards";
        let cs = format!("{cm}/PreviewSurface");
        let cst = format!("{cm}/STReader");
        create_prim(&mut data, cm, Some("Material"), Specifier::Def)?;
        create_prim(&mut data, &cst, Some("Shader"), Specifier::Def)?;
        let mut crp = Vec::new();
        add_attr(&mut data, &cst, "info:id", "token", Value::Token("UsdPrimvarReader_float2".into()), true, &mut crp)?;
        add_attr(&mut data, &cst, "inputs:varname", "string", Value::String("st".into()), false, &mut crp)?;
        add_port(&mut data, &cst, "outputs:result", "float2", &mut crp)?;
        finish_props(&mut data, &cst, crp);
        let cst_out = format!("{cst}.outputs:result");

        let ctp = add_uv_tex(&mut data, cm, "DiffuseTex", &cst_out, "../textures/lod_card_albedo.png", "sRGB")?;
        for wa in ["inputs:wrapS", "inputs:wrapT"] {
            if let Some(spec) = data.spec_mut(&sdf::Path::new(&format!("{ctp}.{wa}")).unwrap()) {
                spec.add(FieldKey::Default, Value::Token("clamp".into()));
            }
        }
        let cntp = add_uv_tex(&mut data, cm, "NormalTex", &cst_out, "../textures/lod_card_normal.png", "raw")?;
        for wa in ["inputs:wrapS", "inputs:wrapT"] {
            if let Some(spec) = data.spec_mut(&sdf::Path::new(&format!("{cntp}.{wa}")).unwrap()) {
                spec.add(FieldKey::Default, Value::Token("clamp".into()));
            }
        }
        let mut cextra = Vec::new();
        add_attr(&mut data, &cntp, "inputs:scale", "float4", Value::Vec4f(gf::vec4f(2.0, 2.0, 2.0, 1.0)), false, &mut cextra)?;
        add_attr(&mut data, &cntp, "inputs:bias", "float4", Value::Vec4f(gf::vec4f(-1.0, -1.0, -1.0, 0.0)), false, &mut cextra)?;
        if let Some(spec) = data.spec_mut(&sdf::Path::new(&cntp).unwrap()) {
            let mut cur = match spec.get(ChildrenKey::PropertyChildren.as_str()) {
                Some(Value::TokenVec(v)) => v.clone(),
                _ => Vec::new(),
            };
            cur.extend(cextra);
            spec.add(ChildrenKey::PropertyChildren, Value::TokenVec(cur));
        }

        create_prim(&mut data, &cs, Some("Shader"), Specifier::Def)?;
        let mut csp = Vec::new();
        add_attr(&mut data, &cs, "info:id", "token", Value::Token("UsdPreviewSurface".into()), true, &mut csp)?;
        let card_rough = leaf_roughness.clamp(0.52, 0.72);
        let mut lc_children = vec![
            "PreviewSurface", "STReader", "DiffuseTex", "NormalTex", "MtlxTexCoord",
            "MtlxAlbedo", "MtlxSplit", "MtlxRgb", "MtlxSeasonTint", "MtlxAlphaCut",
            "MtlxOpacityRgb", "MtlxNormalImg", "MtlxNormalMap", "MaterialXSurface",
        ];
        if has_lod_card_orm {
            let cotp = add_uv_tex(&mut data, cm, "OrmTex", &cst_out, "../textures/lod_card_orm.png", "raw")?;
            for wa in ["inputs:wrapS", "inputs:wrapT"] {
                if let Some(spec) = data.spec_mut(&sdf::Path::new(&format!("{cotp}.{wa}")).unwrap()) {
                    spec.add(FieldKey::Default, Value::Token("clamp".into()));
                }
            }
            lc_children.push("OrmTex");
            add_port(&mut data, &cs, "inputs:occlusion", "float", &mut csp)?;
            connect_attr(&mut data, &cs, "inputs:occlusion", &format!("{cotp}.outputs:r"));
            add_port(&mut data, &cs, "inputs:roughness", "float", &mut csp)?;
            connect_attr(&mut data, &cs, "inputs:roughness", &format!("{cotp}.outputs:g"));
        } else {
            add_attr(&mut data, &cs, "inputs:roughness", "float", Value::Float(card_rough), false, &mut csp)?;
        }
        add_attr(&mut data, &cs, "inputs:metallic", "float", Value::Float(0.0), false, &mut csp)?;
        add_attr(&mut data, &cs, "inputs:opacityThreshold", "float", Value::Float(sylva_core::ALPHA_CUTOFF), false, &mut csp)?;
        add_port(&mut data, &cs, "inputs:diffuseColor", "color3f", &mut csp)?;
        connect_attr(&mut data, &cs, "inputs:diffuseColor", &format!("{ctp}.outputs:rgb"));
        add_port(&mut data, &cs, "inputs:normal", "normal3f", &mut csp)?;
        connect_attr(&mut data, &cs, "inputs:normal", &format!("{cntp}.outputs:rgb"));
        add_port(&mut data, &cs, "inputs:opacity", "float", &mut csp)?;
        connect_attr(&mut data, &cs, "inputs:opacity", &format!("{ctp}.outputs:a"));
        add_port(&mut data, &cs, "outputs:surface", "token", &mut csp)?;
        finish_props(&mut data, &cs, csp);

        let c_mtc = format!("{cm}/MtlxTexCoord");
        create_prim(&mut data, &c_mtc, Some("Shader"), Specifier::Def)?;
        let mut p = Vec::new();
        add_attr(&mut data, &c_mtc, "info:id", "token", Value::Token("ND_texcoord_vector2".into()), true, &mut p)?;
        add_attr(&mut data, &c_mtc, "inputs:index", "int", Value::Int(0), false, &mut p)?;
        add_port(&mut data, &c_mtc, "outputs:out", "float2", &mut p)?;
        finish_props(&mut data, &c_mtc, p);

        let c_alb = format!("{cm}/MtlxAlbedo");
        create_prim(&mut data, &c_alb, Some("Shader"), Specifier::Def)?;
        let mut p = Vec::new();
        add_attr(&mut data, &c_alb, "info:id", "token", Value::Token("ND_image_color4".into()), true, &mut p)?;
        add_attr(&mut data, &c_alb, "inputs:file", "asset", Value::AssetPath(AssetPath::new("../textures/lod_card_albedo.png")), false, &mut p)?;
        if let Some(fspec) = data.spec_mut(&sdf::Path::new(&format!("{c_alb}.inputs:file")).unwrap()) {
            fspec.add("colorSpace", Value::Token("srgb_texture".into()));
        }
        add_attr(&mut data, &c_alb, "inputs:uaddressmode", "string", Value::String("clamp".into()), false, &mut p)?;
        add_attr(&mut data, &c_alb, "inputs:vaddressmode", "string", Value::String("clamp".into()), false, &mut p)?;
        add_port(&mut data, &c_alb, "inputs:texcoord", "float2", &mut p)?;
        connect_attr(&mut data, &c_alb, "inputs:texcoord", &format!("{c_mtc}.outputs:out"));
        add_port(&mut data, &c_alb, "outputs:out", "color4f", &mut p)?;
        finish_props(&mut data, &c_alb, p);

        let c_sep = format!("{cm}/MtlxSplit");
        create_prim(&mut data, &c_sep, Some("Shader"), Specifier::Def)?;
        let mut p = Vec::new();
        add_attr(&mut data, &c_sep, "info:id", "token", Value::Token("ND_separate4_color4".into()), true, &mut p)?;
        add_port(&mut data, &c_sep, "inputs:in", "color4f", &mut p)?;
        connect_attr(&mut data, &c_sep, "inputs:in", &format!("{c_alb}.outputs:out"));
        for ch in ["outputs:outr", "outputs:outg", "outputs:outb", "outputs:outa"] {
            add_port(&mut data, &c_sep, ch, "float", &mut p)?;
        }
        finish_props(&mut data, &c_sep, p);

        let c_rgb = format!("{cm}/MtlxRgb");
        create_prim(&mut data, &c_rgb, Some("Shader"), Specifier::Def)?;
        let mut p = Vec::new();
        add_attr(&mut data, &c_rgb, "info:id", "token", Value::Token("ND_combine3_color3".into()), true, &mut p)?;
        for (in_ch, out_ch) in [("inputs:in1", "outr"), ("inputs:in2", "outg"), ("inputs:in3", "outb")] {
            add_port(&mut data, &c_rgb, in_ch, "float", &mut p)?;
            connect_attr(&mut data, &c_rgb, in_ch, &format!("{c_sep}.outputs:{out_ch}"));
        }
        add_port(&mut data, &c_rgb, "outputs:out", "color3f", &mut p)?;
        finish_props(&mut data, &c_rgb, p);

        let c_tint = format!("{cm}/MtlxSeasonTint");
        create_prim(&mut data, &c_tint, Some("Shader"), Specifier::Def)?;
        let mut p = Vec::new();
        add_attr(&mut data, &c_tint, "info:id", "token", Value::Token("ND_multiply_color3".into()), true, &mut p)?;
        add_port(&mut data, &c_tint, "inputs:in1", "color3f", &mut p)?;
        connect_attr(&mut data, &c_tint, "inputs:in1", &format!("{c_rgb}.outputs:out"));
        add_attr(&mut data, &c_tint, "inputs:in2", "color3f", Value::Vec3f(gf::vec3f(1.0, 1.0, 1.0)), false, &mut p)?;
        add_port(&mut data, &c_tint, "outputs:out", "color3f", &mut p)?;
        finish_props(&mut data, &c_tint, p);

        let c_cut = format!("{cm}/MtlxAlphaCut");
        create_prim(&mut data, &c_cut, Some("Shader"), Specifier::Def)?;
        let mut p = Vec::new();
        add_attr(&mut data, &c_cut, "info:id", "token", Value::Token("ND_ifgreater_float".into()), true, &mut p)?;
        add_port(&mut data, &c_cut, "inputs:value1", "float", &mut p)?;
        connect_attr(&mut data, &c_cut, "inputs:value1", &format!("{c_sep}.outputs:outa"));
        add_attr(&mut data, &c_cut, "inputs:value2", "float", Value::Float(sylva_core::ALPHA_CUTOFF), false, &mut p)?;
        add_attr(&mut data, &c_cut, "inputs:in1", "float", Value::Float(1.0), false, &mut p)?;
        add_attr(&mut data, &c_cut, "inputs:in2", "float", Value::Float(0.0), false, &mut p)?;
        add_port(&mut data, &c_cut, "outputs:out", "float", &mut p)?;
        finish_props(&mut data, &c_cut, p);

        let c_opac = format!("{cm}/MtlxOpacityRgb");
        create_prim(&mut data, &c_opac, Some("Shader"), Specifier::Def)?;
        let mut p = Vec::new();
        add_attr(&mut data, &c_opac, "info:id", "token", Value::Token("ND_combine3_color3".into()), true, &mut p)?;
        for in_ch in ["inputs:in1", "inputs:in2", "inputs:in3"] {
            add_port(&mut data, &c_opac, in_ch, "float", &mut p)?;
            connect_attr(&mut data, &c_opac, in_ch, &format!("{c_cut}.outputs:out"));
        }
        add_port(&mut data, &c_opac, "outputs:out", "color3f", &mut p)?;
        finish_props(&mut data, &c_opac, p);

        let c_ni = format!("{cm}/MtlxNormalImg");
        create_prim(&mut data, &c_ni, Some("Shader"), Specifier::Def)?;
        let mut p = Vec::new();
        add_attr(&mut data, &c_ni, "info:id", "token", Value::Token("ND_image_vector3".into()), true, &mut p)?;
        add_attr(&mut data, &c_ni, "inputs:file", "asset", Value::AssetPath(AssetPath::new("../textures/lod_card_normal.png")), false, &mut p)?;
        if let Some(fspec) = data.spec_mut(&sdf::Path::new(&format!("{c_ni}.inputs:file")).unwrap()) {
            fspec.add("colorSpace", Value::Token("raw".into()));
        }
        add_attr(&mut data, &c_ni, "inputs:uaddressmode", "string", Value::String("clamp".into()), false, &mut p)?;
        add_attr(&mut data, &c_ni, "inputs:vaddressmode", "string", Value::String("clamp".into()), false, &mut p)?;
        add_port(&mut data, &c_ni, "inputs:texcoord", "float2", &mut p)?;
        connect_attr(&mut data, &c_ni, "inputs:texcoord", &format!("{c_mtc}.outputs:out"));
        add_port(&mut data, &c_ni, "outputs:out", "float3", &mut p)?;
        finish_props(&mut data, &c_ni, p);

        let c_nm = format!("{cm}/MtlxNormalMap");
        create_prim(&mut data, &c_nm, Some("Shader"), Specifier::Def)?;
        let mut p = Vec::new();
        add_attr(&mut data, &c_nm, "info:id", "token", Value::Token("ND_normalmap".into()), true, &mut p)?;
        add_port(&mut data, &c_nm, "inputs:in", "float3", &mut p)?;
        connect_attr(&mut data, &c_nm, "inputs:in", &format!("{c_ni}.outputs:out"));
        add_port(&mut data, &c_nm, "outputs:out", "float3", &mut p)?;
        finish_props(&mut data, &c_nm, p);

        let c_mx = format!("{cm}/MaterialXSurface");
        create_prim(&mut data, &c_mx, Some("Shader"), Specifier::Def)?;
        let mut p = Vec::new();
        add_attr(&mut data, &c_mx, "info:id", "token", Value::Token("ND_standard_surface_surfaceshader".into()), true, &mut p)?;
        add_attr(&mut data, &c_mx, "inputs:base", "float", Value::Float(1.0), false, &mut p)?;
        add_attr(&mut data, &c_mx, "inputs:thin_walled", "bool", Value::Bool(true), false, &mut p)?;
        let card_rough_mx = leaf_roughness.clamp(0.52, 0.72);
        if has_lod_card_orm {
            let c_oi = format!("{cm}/MtlxOrmImg");
            create_prim(&mut data, &c_oi, Some("Shader"), Specifier::Def)?;
            let mut op = Vec::new();
            add_attr(&mut data, &c_oi, "info:id", "token", Value::Token("ND_image_vector3".into()), true, &mut op)?;
            add_attr(&mut data, &c_oi, "inputs:file", "asset", Value::AssetPath(AssetPath::new("../textures/lod_card_orm.png")), false, &mut op)?;
            if let Some(fspec) = data.spec_mut(&sdf::Path::new(&format!("{c_oi}.inputs:file")).unwrap()) {
                fspec.add("colorSpace", Value::Token("raw".into()));
            }
            add_attr(&mut data, &c_oi, "inputs:uaddressmode", "string", Value::String("clamp".into()), false, &mut op)?;
            add_attr(&mut data, &c_oi, "inputs:vaddressmode", "string", Value::String("clamp".into()), false, &mut op)?;
            add_port(&mut data, &c_oi, "inputs:texcoord", "float2", &mut op)?;
            connect_attr(&mut data, &c_oi, "inputs:texcoord", &format!("{c_mtc}.outputs:out"));
            add_port(&mut data, &c_oi, "outputs:out", "float3", &mut op)?;
            finish_props(&mut data, &c_oi, op);
            let c_os = format!("{cm}/MtlxOrmSep");
            create_prim(&mut data, &c_os, Some("Shader"), Specifier::Def)?;
            let mut osp = Vec::new();
            add_attr(&mut data, &c_os, "info:id", "token", Value::Token("ND_separate3_vector3".into()), true, &mut osp)?;
            add_port(&mut data, &c_os, "inputs:in", "float3", &mut osp)?;
            connect_attr(&mut data, &c_os, "inputs:in", &format!("{c_oi}.outputs:out"));
            add_port(&mut data, &c_os, "outputs:outx", "float", &mut osp)?;
            add_port(&mut data, &c_os, "outputs:outy", "float", &mut osp)?;
            finish_props(&mut data, &c_os, osp);
            add_port(&mut data, &c_mx, "inputs:specular_roughness", "float", &mut p)?;
            connect_attr(&mut data, &c_mx, "inputs:specular_roughness", &format!("{c_os}.outputs:outy"));
            lc_children.push("MtlxOrmImg");
            lc_children.push("MtlxOrmSep");
        } else {
            add_attr(&mut data, &c_mx, "inputs:specular_roughness", "float", Value::Float(card_rough_mx), false, &mut p)?;
        }
        add_attr(&mut data, &c_mx, "inputs:subsurface", "float", Value::Float(0.24), false, &mut p)?;
        add_attr(&mut data, &c_mx, "inputs:subsurface_color", "color3f", Value::Vec3f(gf::vec3f(sss_color[0], sss_color[1], sss_color[2])), false, &mut p)?;
        add_port(&mut data, &c_mx, "inputs:base_color", "color3f", &mut p)?;
        connect_attr(&mut data, &c_mx, "inputs:base_color", &format!("{c_tint}.outputs:out"));
        add_port(&mut data, &c_mx, "inputs:normal", "float3", &mut p)?;
        connect_attr(&mut data, &c_mx, "inputs:normal", &format!("{c_nm}.outputs:out"));
        add_port(&mut data, &c_mx, "inputs:opacity", "color3f", &mut p)?;
        connect_attr(&mut data, &c_mx, "inputs:opacity", &format!("{c_opac}.outputs:out"));
        add_port(&mut data, &c_mx, "outputs:out", "token", &mut p)?;
        finish_props(&mut data, &c_mx, p);

        set_prim_children(&mut data, cm, &lc_children);
        let mut cmp = Vec::new();
        add_port(&mut data, cm, "outputs:surface", "token", &mut cmp)?;
        connect_attr(&mut data, cm, "outputs:surface", &format!("{cs}.outputs:surface"));
        add_port(&mut data, cm, "outputs:mtlx:surface", "token", &mut cmp)?;
        connect_attr(&mut data, cm, "outputs:mtlx:surface", &format!("{c_mx}.outputs:out"));
        if target == TargetProfile::Ue57 {
            add_attr(
                &mut data,
                cm,
                "unreal:materialPath",
                "string",
                Value::String(format!("/Game/Foliage/{sp_id}/M_{sp_id}_LodCards")),
                true,
                &mut cmp,
            )?;
        }
        finish_props(&mut data, cm, cmp);
    }

    TextWriter::write_to_file(&data, path.to_str().unwrap())
        .map_err(|e| anyhow::anyhow!("TextWriter failed for {}: {e}", path.display()))?;
    Ok(())
}

fn write_skel_layer(asset: &GeneratedAsset, path: &Path) -> Result<()> {
    let mut data = sdf::Data::new();
    add_stage_meta(&mut data, "Skeleton", "UsdSkel structural hierarchy + wind physics metadata");
    set_prim_children(&mut data, "/", &["Skeleton"]);

    let spath = "/Skeleton";
    create_prim(&mut data, spath, Some("Skeleton"), Specifier::Def)?;
    let mut props = Vec::new();
    let rig = &asset.graph.skeleton;
    let mut rig_fixed;
    let rig_ref = if rig.rest_local.len() == rig.bind_world.len() && rig.parents.len() == rig.bind_world.len() {
        rig_fixed = rig.clone();
        rig_fixed.recompute_rest_from_bind();
        &rig_fixed
    } else {
        rig
    };
    let mut joints: Vec<tf::Token> = Vec::with_capacity(rig_ref.len());
    let mut full_paths: Vec<String> = Vec::with_capacity(rig_ref.len());
    for i in 0..rig_ref.len() {
        let p = rig_ref.parents[i];
        let fp = if p >= 0 && (p as usize) < full_paths.len() {
            format!("{}/{}", full_paths[p as usize], rig_ref.names[i])
        } else {
            rig_ref.names[i].clone()
        };
        joints.push(tf::Token::from(fp.as_str()));
        full_paths.push(fp);
    }
    let bind_xforms: Vec<gf::Mat4d> = rig_ref.bind_world.iter().map(|&m| glam_to_gf_mat4d(m)).collect();
    let rest_xforms: Vec<gf::Mat4d> = rig_ref.rest_local.iter().map(|&m| glam_to_gf_mat4d(m)).collect();
    let com: Vec<gf::Vec3f> = rig_ref.center_of_mass.iter().map(|p| gf::vec3f(p.x, p.y, p.z)).collect();

    add_attr(&mut data, spath, "joints", "token[]", Value::TokenVec(joints), true, &mut props)?;
    add_attr(&mut data, spath, "bindTransforms", "matrix4d[]", Value::Matrix4dVec(bind_xforms), true, &mut props)?;
    add_attr(&mut data, spath, "restTransforms", "matrix4d[]", Value::Matrix4dVec(rest_xforms), true, &mut props)?;
    add_attr(&mut data, spath, "sylva:massKg", "float[]", Value::FloatVec(rig.mass_kg.clone()), true, &mut props)?;
    add_attr(&mut data, spath, "sylva:windAreaM2", "float[]", Value::FloatVec(rig.wind_area_m2.clone()), true, &mut props)?;
    add_attr(&mut data, spath, "sylva:stiffness", "float[]", Value::FloatVec(rig.stiffness.clone()), true, &mut props)?;
    add_attr(&mut data, spath, "sylva:centerOfMass", "float3[]", Value::Vec3fVec(com), true, &mut props)?;
    finish_props(&mut data, spath, props);

    write_crate(&data, path)
        .map_err(|e| anyhow::anyhow!("CrateWriter failed for {}: {e}", path.display()))?;
    Ok(())
}

fn write_prototypes_layer(asset: &GeneratedAsset, accent_base: glam::Vec3, path: &Path) -> Result<()> {
    let mut data = sdf::Data::new();
    add_stage_meta(&mut data, "Prototypes", "Synthetic Silviculture opaque 3D twig prototypes");
    set_prim_children(&mut data, "/", &["Prototypes"]);
    create_prim(&mut data, "/Prototypes", Some("Scope"), Specifier::Def)?;

    let proto_names: Vec<String> = asset.prototypes.iter().map(|p| p.name.clone()).collect();
    let proto_refs: Vec<&str> = proto_names.iter().map(|s| s.as_str()).collect();
    set_prim_children(&mut data, "/Prototypes", &proto_refs);

    for proto in &asset.prototypes {
        if proto.wood.is_empty() && proto.foliage.is_empty() && proto.accent.is_empty() {
            anyhow::bail!("Refusing to export empty prototype '{}' in species '{}' (would break UE5.7 Nanite Assembly ref)", proto.name, asset.species_id);
        }
        let ppath = format!("/Prototypes/{}", proto.name);
        create_prim(&mut data, &ppath, Some("Xform"), Specifier::Def)?;
        let mut kids = Vec::new();
        if !proto.wood.is_empty() {
            kids.push("Wood");
            write_mesh_prim(&mut data, &format!("{ppath}/Wood"), &proto.wood, MeshLinks::default(), false, Some(asset.bark_tint))?;
        }
        if !proto.foliage.is_empty() {
            kids.push("Foliage");
            write_mesh_prim(&mut data, &format!("{ppath}/Foliage"), &proto.foliage, MeshLinks::default(), true, Some(asset.leaf_tint))?;
        }
        if !proto.accent.is_empty() {
            kids.push("Accent");
            write_mesh_prim(&mut data, &format!("{ppath}/Accent"), &proto.accent, MeshLinks::default(), true, Some(accent_base))?;
        }
        set_prim_children(&mut data, &ppath, &kids);
    }

    write_crate(&data, path)
        .map_err(|e| anyhow::anyhow!("CrateWriter failed for {}: {e}", path.display()))?;
    Ok(())
}

/// The seasons that the files can switch between. A dead, cut or snowy plant keeps the one it was built in.
fn seasons_of<'a>(asset: &'a GeneratedAsset, recipe: &SpeciesRecipe) -> &'a [Season] {
    if recipe.state == sylva_core::PlantState::Living { &Season::ALL } else { std::slice::from_ref(&asset.season) }
}

fn write_geo_nanite_layer(asset: &GeneratedAsset, is_static: bool, target: TargetProfile, ue_external_refs: bool, path: &Path) -> Result<()> {
    let mut data = sdf::Data::new();
    let assembly_name = "Assembly";
    let is_ue57 = target == TargetProfile::Ue57;
    add_stage_meta(&mut data, assembly_name, "Sylva Nanite-ready opaque assembly");
    set_prim_children(&mut data, "/", &[assembly_name]);

    let root_path = format!("/{assembly_name}");
    let has_protos = !asset.prototypes.is_empty() && !asset.graph.organs.is_empty();
    let has_skel = !is_static && !asset.graph.skeleton.is_empty();
    // Standard OpenUSD UsdSkel (SkelRoot + Skeleton + SkelBindingAPI) is preserved across BOTH standard & ue5.7!
    // Static non-instanced deadwood/debris export cleanly as Xform + staticMesh.
    create_prim(&mut data, &root_path, Some(if has_skel { "SkelRoot" } else { "Xform" }), Specifier::Def)?;
    let mut rprops = Vec::new();
    write_wind_rows(&mut data, &root_path, asset, &mut rprops)?;
    if is_ue57 && has_protos && !is_static {
        apply_api_schemas(&mut data, &root_path, &["NaniteAssemblyRootAPI"]);
        let mesh_type = if has_skel { "skeletalMesh" } else { "staticMesh" };
        add_attr(&mut data, &root_path, "unreal:naniteAssembly:meshType", "token", Value::Token(mesh_type.into()), true, &mut rprops)?;
    }
    finish_props(&mut data, &root_path, rprops);

    let has_wood = !asset.skeleton_mesh.is_empty();
    let mut kids: Vec<&str> = Vec::new();
    if has_skel {
        kids.push("Skeleton");
    }
    if has_wood {
        kids.push("TrunkAndBoughs");
    }
    // What lies on the trunk or was sawn through it: snow, the face of a stump.
    let cover = asset.skeleton_mesh.split_by_material(2);
    if !cover.is_empty() {
        kids.push("TrunkAccent");
    }
    kids.push("Looks");
    if has_protos {
        kids.push("CanopyInstancer");
    }
    set_prim_children(&mut data, &root_path, &kids);

    // Reference standard OpenUSD UsdSkel skeleton whenever skeleton is non-empty!
    let skel_path = format!("{root_path}/Skeleton");
    if has_skel {
        create_prim(&mut data, &skel_path, Some("Skeleton"), Specifier::Def)?;
        data.spec_mut(&sdf::Path::new(&skel_path).unwrap()).unwrap().add(
            FieldKey::References,
            Value::ReferenceListOp(ListOp::prepended(vec![Reference {
                asset_path: "./skel.usdc".into(),
                prim_path: sdf::Path::default(),
                layer_offset: LayerOffset::IDENTITY,
                custom_data: vt::Dictionary::new(),
            }])),
        );
    }

    // Reference looks
    let looks_path = format!("{root_path}/Looks");
    create_prim(&mut data, &looks_path, Some("Scope"), Specifier::Def)?;
    data.spec_mut(&sdf::Path::new(&looks_path).unwrap()).unwrap().add(
        FieldKey::References,
        Value::ReferenceListOp(ListOp::prepended(vec![Reference {
            asset_path: "./mtl.usda".into(),
            prim_path: sdf::Path::default(),
            layer_offset: LayerOffset::IDENTITY,
            custom_data: vt::Dictionary::new(),
        }])),
    );

    // TrunkAndBoughs mesh (omitted cleanly when non-woody species has 0 trunk triangles!)
    if has_wood {
        let mut bark = MeshData::default();
        if !cover.is_empty() {
            for m in [0, 1] {
                bark.append(&asset.skeleton_mesh.split_by_material(m));
            }
        }
        write_mesh_prim(
            &mut data,
            &format!("{root_path}/TrunkAndBoughs"),
            if cover.is_empty() { &asset.skeleton_mesh } else { &bark },
            MeshLinks {
                material: Some(&format!("{looks_path}/Bark")),
                skeleton: has_skel.then_some(&*skel_path),
                skel_weights: has_skel,
            },
            false,
            Some(asset.bark_tint),
        )?;
    }
    if !cover.is_empty() {
        let links = MeshLinks { material: Some(&format!("{looks_path}/Accent")), skeleton: has_skel.then_some(&*skel_path), skel_weights: has_skel };
        write_mesh_prim(&mut data, &format!("{root_path}/TrunkAccent"), &cover, links, true, Some(glam::Vec3::splat(sylva_core::ACCENT_REF)))?;
    }

    if has_protos {
        let inst_path = format!("{root_path}/CanopyInstancer");
        create_prim(&mut data, &inst_path, Some("PointInstancer"), Specifier::Def)?;
        // Inside the instancer, or viewers draw every part once more at the origin.
        set_prim_children(&mut data, &inst_path, &["Prototypes"]);
        let protos_path = format!("{inst_path}/Prototypes");
        create_prim(&mut data, &protos_path, Some("Scope"), Specifier::Def)?;
        data.spec_mut(&sdf::Path::new(&protos_path).unwrap()).unwrap().add(
            FieldKey::References,
            Value::ReferenceListOp(ListOp::prepended(vec![Reference {
                asset_path: "./prototypes.usdc".into(),
                prim_path: sdf::Path::default(),
                layer_offset: LayerOffset::IDENTITY,
                custom_data: vt::Dictionary::new(),
            }])),
        );
        let proto_names: Vec<String> = asset.prototypes.iter().map(|p| p.name.clone()).collect();
        let proto_refs: Vec<&str> = proto_names.iter().map(|s| s.as_str()).collect();
        set_prim_children(&mut data, &protos_path, &proto_refs);

        let mut target_paths = Vec::with_capacity(asset.prototypes.len());
        for proto in &asset.prototypes {
            let pp = format!("{protos_path}/{}", proto.name);
            create_prim(&mut data, &pp, None, Specifier::Over)?;
            if is_ue57 && !is_static && ue_external_refs {
                apply_api_schemas(&mut data, &pp, &["NaniteAssemblyExternalRefAPI"]);
                let mut eprops = Vec::new();
                add_attr(
                    &mut data,
                    &pp,
                    "unreal:naniteAssembly:meshAssetPath",
                    "string",
                    Value::String(format!("/Game/Foliage/{}/SM_{}_{}", asset.species_id, asset.species_id, proto.name)),
                    true,
                    &mut eprops,
                )?;
                finish_props(&mut data, &pp, eprops);
            }
            let mut pkids = Vec::new();
            if !proto.wood.is_empty() {
                pkids.push("Wood");
                let wp = format!("{pp}/Wood");
                create_prim(&mut data, &wp, None, Specifier::Over)?;
                apply_api_schemas(&mut data, &wp, &["MaterialBindingAPI"]);
                let mut pr = Vec::new();
                add_rel(&mut data, &wp, "material:binding", &[&format!("{looks_path}/Bark")], &mut pr)?;
                finish_props(&mut data, &wp, pr);
            }
            if !proto.foliage.is_empty() {
                pkids.push("Foliage");
                let fp = format!("{pp}/Foliage");
                create_prim(&mut data, &fp, None, Specifier::Over)?;
                apply_api_schemas(&mut data, &fp, &["MaterialBindingAPI"]);
                let mut pr = Vec::new();
                add_rel(&mut data, &fp, "material:binding", &[&format!("{looks_path}/Foliage")], &mut pr)?;
                finish_props(&mut data, &fp, pr);
            }
            if !proto.accent.is_empty() {
                pkids.push("Accent");
                let ap = format!("{pp}/Accent");
                create_prim(&mut data, &ap, None, Specifier::Over)?;
                apply_api_schemas(&mut data, &ap, &["MaterialBindingAPI"]);
                let mut pr = Vec::new();
                add_rel(&mut data, &ap, "material:binding", &[&format!("{looks_path}/Accent")], &mut pr)?;
                finish_props(&mut data, &ap, pr);
            }
            set_prim_children(&mut data, &pp, &pkids);
            target_paths.push(pp);
        }

        // CanopyInstancer (UsdGeomPointInstancer) + Pivot Painter 2.0 + UE5.7 skin bindings
        if is_ue57 && has_skel {
            apply_api_schemas(&mut data, &inst_path, &["NaniteAssemblySkelBindingAPI", "SkelBindingAPI"]);
        }
        let mut iprops = Vec::new();
        let g = &asset.graph;
        let org = &g.organs;
        // Compute tight CanopyInstancer extent from transformed prototype AABBs (no underground extent!)
        let mut imin = glam::Vec3::splat(f32::INFINITY);
        let mut imax = glam::Vec3::splat(f32::NEG_INFINITY);
        for oi in 0..org.len() {
            let pid = org.proto_id[oi].0 as usize;
            let pos = org.position[oi];
            let sc = org.scale[oi].max_element().max(0.1);
            let pr = asset.prototypes.get(pid).map(|p| {
                let mut rmax = 0.2f32;
                for v in &p.foliage.positions {
                    rmax = rmax.max(v.length());
                }
                rmax
            }).unwrap_or(0.3) * sc;
            imin = imin.min(pos - glam::Vec3::splat(pr));
            imax = imax.max(pos + glam::Vec3::splat(pr));
        }
        if !imin.x.is_finite() {
            imin = g.bounds_min;
            imax = g.bounds_max;
        }
        imin.y = imin.y.max(0.0);
        let extent = vec![
            gf::vec3f(imin.x, imin.y, imin.z),
            gf::vec3f(imax.x, imax.y, imax.z),
        ];
        add_attr(&mut data, &inst_path, "extent", "float3[]", Value::Vec3fVec(extent), false, &mut iprops)?;
        let target_refs: Vec<&str> = target_paths.iter().map(|s| s.as_str()).collect();
        add_rel(&mut data, &inst_path, "prototypes", &target_refs, &mut iprops)?;
        let proto_indices: Vec<i32> = org.proto_id.iter().map(|p| p.0 as i32).collect();
        let positions: Vec<gf::Vec3f> = org.position.iter().map(|p| gf::vec3f(p.x, p.y, p.z)).collect();
        let half = gf::f16::from_f32;
        let orientations: Vec<gf::Quath> = org.orientation.iter().map(|q| gf::Quath { w: half(q.w), x: half(q.x), y: half(q.y), z: half(q.z) }).collect();
        let scales: Vec<gf::Vec3f> = org.scale.iter().map(|s| gf::vec3f(s.x, s.y, s.z)).collect();
        let mut bind_joints: Vec<i32> = Vec::with_capacity(org.len() * 2);
        let mut bind_weights: Vec<f32> = Vec::with_capacity(org.len() * 2);
        for (oi, b) in org.bone_id.iter().enumerate() {
            let b0 = if b.is_valid() { b.0 as i32 } else { 0 };
            let p0 = g.skeleton.parents.get(b0 as usize).copied().unwrap_or(-1);
            if p0 >= 0 && p0 != b0 {
                let occ = org.occlusion_rank.get(oi).copied().unwrap_or(0.5);
                let w0 = (0.74 + 0.20 * occ).clamp(0.70, 0.95);
                let w1 = 1.0 - w0;
                bind_joints.push(b0);
                bind_joints.push(p0);
                bind_weights.push(w0);
                bind_weights.push(w1);
            } else {
                bind_joints.push(b0);
                bind_joints.push(b0);
                bind_weights.push(1.0);
                bind_weights.push(0.0);
            }
        }
        let orders: Vec<i32> = org
            .host_branch
            .iter()
            .map(|hb| g.branches.order.get(hb.0 as usize).copied().unwrap_or(1) as i32)
            .collect();

        add_attr(&mut data, &inst_path, "protoIndices", "int[]", Value::IntVec(proto_indices), false, &mut iprops)?;
        add_attr(&mut data, &inst_path, "positions", "point3f[]", Value::Vec3fVec(positions.clone()), false, &mut iprops)?;
        add_attr(&mut data, &inst_path, "orientations", "quath[]", Value::QuathVec(orientations), false, &mut iprops)?;
        add_attr(&mut data, &inst_path, "scales", "float3[]", Value::Vec3fVec(scales), false, &mut iprops)?;
        let tints = org.seasonal_tint.iter().map(|&t| sylva_core::instance_tint(t)).map(|c| gf::vec3f(c.x, c.y, c.z)).collect();
        add_attr_with_interp(&mut data, &inst_path, "primvars:sylva:instanceTint", "color3f[]", Value::Vec3fVec(tints), "varying", &mut iprops)?;
        if org.sky.len() == org.len() {
            add_attr_with_interp(&mut data, &inst_path, "primvars:sylva:sky", "float4[]", Value::Vec4fVec(sky_values(&org.sky)), "varying", &mut iprops)?;
        }
        if is_ue57 && has_skel {
            add_rel(&mut data, &inst_path, "skel:skeleton", &[&skel_path], &mut iprops)?;
            add_attr(&mut data, &inst_path, "unreal:naniteAssembly:bindJoints", "int[]", Value::IntVec(bind_joints), false, &mut iprops)?;
            add_attr(&mut data, &inst_path, "unreal:naniteAssembly:bindJointWeights", "float[]", Value::FloatVec(bind_weights), false, &mut iprops)?;
            for attr in ["unreal:naniteAssembly:bindJoints", "unreal:naniteAssembly:bindJointWeights"] {
                let ap = sdf::Path::new(&format!("{inst_path}.{attr}")).unwrap();
                if let Some(spec) = data.spec_mut(&ap) {
                    spec.add("elementSize", Value::Int(2));
                    spec.add("interpolation", Value::Token("varying".into()));
                }
            }
        }
        let host_bone_indices: Vec<i32> = org
            .bone_id
            .iter()
            .map(|b| if b.is_valid() { b.0 as i32 } else { 0 })
            .collect();
        let parent_indices: Vec<i32> = org
            .bone_id
            .iter()
            .map(|b| {
                if b.is_valid() {
                    g.skeleton.parents.get(b.0 as usize).copied().unwrap_or(-1)
                } else {
                    -1
                }
            })
            .collect();
        let branch_extents: Vec<f32> = org
            .host_branch
            .iter()
            .map(|hb| {
                if (hb.0 as usize) < g.branches.len() {
                    g.branches.arc_lens(*hb).last().copied().unwrap_or(0.5)
                } else {
                    0.5
                }
            })
            .collect();
        let pivot_positions: Vec<gf::Vec3f> = org
            .host_branch
            .iter()
            .map(|hb| {
                if (hb.0 as usize) < g.branches.len() {
                    let p0 = g.branches.points(*hb).first().copied().unwrap_or(glam::Vec3::ZERO);
                    gf::vec3f(p0.x, p0.y, p0.z)
                } else {
                    gf::vec3f(0.0, 0.0, 0.0)
                }
            })
            .collect();
        let pivot_axes: Vec<gf::Vec3f> = org
            .host_branch
            .iter()
            .map(|hb| {
                if (hb.0 as usize) < g.branches.len() {
                    let pts = g.branches.points(*hb);
                    let ax = if pts.len() >= 2 {
                        (pts[pts.len() - 1] - pts[0]).normalize_or(glam::Vec3::Y)
                    } else {
                        glam::Vec3::Y
                    };
                    gf::vec3f(ax.x, ax.y, ax.z)
                } else {
                    gf::vec3f(0.0, 1.0, 0.0)
                }
            })
            .collect();
        if !asset.wind.is_still() {
            let held = (0..org.len()).map(|k| asset.wind.organ(k).to_vec4()).map(|v| gf::vec4f(v.x, v.y, v.z, v.w)).collect();
            add_attr_with_interp(&mut data, &inst_path, "primvars:sylva:wind", "float4[]", Value::Vec4fVec(held), "varying", &mut iprops)?;
        }
        // Pivot Painter 2.0 universal shader primvars (omitted cleanly on static deadwood `!has_skel`!)
        if has_skel {
            add_attr_with_interp(&mut data, &inst_path, "primvars:sylva:pivotPos", "float3[]", Value::Vec3fVec(pivot_positions), "varying", &mut iprops)?;
            add_attr_with_interp(&mut data, &inst_path, "primvars:sylva:pivotAxis", "float3[]", Value::Vec3fVec(pivot_axes), "varying", &mut iprops)?;
            add_attr_with_interp(&mut data, &inst_path, "primvars:sylva:hostBoneIndex", "int[]", Value::IntVec(host_bone_indices), "varying", &mut iprops)?;
            add_attr_with_interp(&mut data, &inst_path, "primvars:sylva:parentBoneIndex", "int[]", Value::IntVec(parent_indices), "varying", &mut iprops)?;
            add_attr_with_interp(&mut data, &inst_path, "primvars:sylva:branchExtent", "float[]", Value::FloatVec(branch_extents), "varying", &mut iprops)?;
            add_attr_with_interp(&mut data, &inst_path, "primvars:sylva:branchOrder", "int[]", Value::IntVec(orders), "varying", &mut iprops)?;
            add_attr_with_interp(&mut data, &inst_path, "primvars:sylva:windPhase", "float[]", Value::FloatVec(org.wind_phase.clone()), "varying", &mut iprops)?;
            add_attr_with_interp(&mut data, &inst_path, "primvars:sylva:occlusionRank", "float[]", Value::FloatVec(org.occlusion_rank.clone()), "varying", &mut iprops)?;
        }
        finish_props(&mut data, &inst_path, iprops);
    }

    write_crate(&data, path)
        .map_err(|e| anyhow::anyhow!("CrateWriter failed for {}: {e}", path.display()))?;
    Ok(())
}

/// The crate writer hands over every number on its own. Sent straight to the disk, a large tree would take minutes.
fn write_crate(data: &impl openusd::sdf::AbstractData, path: &Path) -> anyhow::Result<()> {
    let mut out = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(path)?);
    CrateWriter::write(data, &mut out)?;
    Ok(std::io::Write::flush(&mut out)?)
}

/// Write binary `layers/lod_meshes.usdc` containing pure Mesh geometry (+ UE5.7 skinning primvars,
/// zero external `material:binding`/`skel:skeleton` target paths) so `openusd 0.9.0`'s `CrateWriter` stays 100% clean.
fn write_lod_meshes_layer(
    asset: &GeneratedAsset,
    is_static: bool,
    accent_base: glam::Vec3,
    _target: TargetProfile,
    include_impostor: bool,
    path: &Path,
) -> Result<()> {
    let Some(lods) = &asset.lods else { return Ok(()) };
    let emit_skel = !is_static && !asset.graph.skeleton.is_empty();
    let mut data = sdf::Data::new();
    add_stage_meta(&mut data, "LODAssembly", "Sylva binary LOD0-LOD3 fallback meshes + impostor");
    set_prim_children(&mut data, "/", &["LODAssembly"]);
    create_prim(&mut data, "/LODAssembly", Some(if emit_skel { "SkelRoot" } else { "Xform" }), Specifier::Def)?;

    let mut rprops = Vec::new();
    write_wind_rows(&mut data, "/LODAssembly", asset, &mut rprops)?;
    finish_props(&mut data, "/LODAssembly", rprops);

    let mut kids: Vec<String> = Vec::new();
    for lvl in &lods.levels {
        kids.push(lvl.name.clone());
    }
    let has_impostor = include_impostor && !lods.impostor_mesh.is_empty();
    if has_impostor {
        kids.push("Impostor".into());
    }
    let kid_refs: Vec<&str> = kids.iter().map(|s| s.as_str()).collect();
    set_prim_children(&mut data, "/LODAssembly", &kid_refs);
    for lvl in &lods.levels {
        let lp = format!("/LODAssembly/{}", lvl.name);
        create_prim(&mut data, &lp, Some("Xform"), Specifier::Def)?;
        let bark = lvl.mesh.split_by_material(0);
        let fol = lvl.mesh.split_by_material(1);
        let acc = lvl.mesh.split_by_material(2);
        let mut sub_kids = Vec::new();
        if !bark.is_empty() {
            write_mesh_prim(&mut data, &format!("{lp}/Bark"), &bark, MeshLinks { skel_weights: emit_skel, ..Default::default() }, false, Some(asset.bark_tint))?;
            sub_kids.push("Bark");
        }
        if !fol.is_empty() {
            write_mesh_prim(&mut data, &format!("{lp}/Foliage"), &fol, MeshLinks { skel_weights: emit_skel, ..Default::default() }, true, Some(asset.leaf_tint))?;
            sub_kids.push("Foliage");
        }
        if !acc.is_empty() {
            write_mesh_prim(&mut data, &format!("{lp}/Accent"), &acc, MeshLinks { skel_weights: emit_skel, ..Default::default() }, true, Some(accent_base))?;
            sub_kids.push("Accent");
        }
        set_prim_children(&mut data, &lp, &sub_kids);
    }
    if has_impostor {
        write_mesh_prim(&mut data, "/LODAssembly/Impostor", &lods.impostor_mesh, MeshLinks::default(), true, None)?;
    }
    write_crate(&data, path)
        .map_err(|e| anyhow::anyhow!("CrateWriter failed for {}: {e}", path.display()))?;
    Ok(())
}

/// Tiny ASCII assembler `layers/geo_lod.usda` referencing binary `./lod_meshes.usdc` + `./mtl.usda`
/// and authoring per-material `Bark`/`Foliage`/`Impostor` bindings via `over` prims.
fn write_geo_lod_layer(asset: &GeneratedAsset, is_static: bool, _target: TargetProfile, include_impostor: bool, path: &Path) -> Result<()> {
    let Some(lods) = &asset.lods else { return Ok(()) };
    let bind_skel = !is_static && !asset.graph.skeleton.is_empty();
    let mut data = sdf::Data::new();
    add_stage_meta(&mut data, "LODAssembly", "Sylva LOD0-LOD3 material-bound assembly with nested `lod` VariantSet");
    set_prim_children(&mut data, "/", &["LODAssembly"]);
    create_prim(&mut data, "/LODAssembly", Some(if bind_skel { "SkelRoot" } else { "Xform" }), Specifier::Def)?;
    {
        let spec = data.spec_mut(&sdf::Path::new("/LODAssembly").unwrap()).unwrap();
        spec.add(
            FieldKey::References,
            Value::ReferenceListOp(ListOp::prepended(vec![Reference {
                asset_path: "./lod_meshes.usdc".into(),
                prim_path: sdf::Path::default(),
                layer_offset: LayerOffset::IDENTITY,
                custom_data: vt::Dictionary::new(),
            }])),
        );
        // Nested `lod` VariantSet so loading `profile="lod"` displays ONLY the selected LOD (default LOD0, never stacked!)
        let vsets = vec!["lod".to_string()];
        let mut sel = HashMap::new();
        sel.insert("lod".to_string(), "LOD0".to_string());
        spec.add(FieldKey::VariantSetNames, Value::StringListOp(ListOp::prepended(vsets.clone())));
        spec.add(FieldKey::VariantSelection, Value::VariantSelectionMap(sel));
        spec.add(ChildrenKey::VariantSetChildren, Value::TokenVec(vec![tf::Token::from("lod")]));
    }

    let skel_path = "/LODAssembly/Skeleton";
    if bind_skel {
        create_prim(&mut data, skel_path, Some("Skeleton"), Specifier::Def)?;
        data.spec_mut(&sdf::Path::new(skel_path).unwrap()).unwrap().add(
            FieldKey::References,
            Value::ReferenceListOp(ListOp::prepended(vec![Reference {
                asset_path: "./skel.usdc".into(),
                prim_path: sdf::Path::default(),
                layer_offset: LayerOffset::IDENTITY,
                custom_data: vt::Dictionary::new(),
            }])),
        );
    }

    let looks_path = "/LODAssembly/Looks";
    create_prim(&mut data, looks_path, Some("Scope"), Specifier::Def)?;
    data.spec_mut(&sdf::Path::new(looks_path).unwrap()).unwrap().add(
        FieldKey::References,
        Value::ReferenceListOp(ListOp::prepended(vec![Reference {
            asset_path: "./mtl.usda".into(),
            prim_path: sdf::Path::default(),
            layer_offset: LayerOffset::IDENTITY,
            custom_data: vt::Dictionary::new(),
        }])),
    );

    let has_impostor_atlas = include_impostor && lods.impostor_atlas.is_some();
    let has_lod_cards = lods.uses_alpha_cards && lods.lod_card_albedo.is_some();
    let mut kids: Vec<String> = Vec::new();
    if bind_skel {
        kids.push("Skeleton".into());
    }
    kids.push("Looks".into());
    if has_impostor_atlas || has_lod_cards {
        let imp_looks_path = "/LODAssembly/ImpostorLooks";
        create_prim(&mut data, imp_looks_path, Some("Scope"), Specifier::Def)?;
        data.spec_mut(&sdf::Path::new(imp_looks_path).unwrap()).unwrap().add(
            FieldKey::References,
            Value::ReferenceListOp(ListOp::prepended(vec![Reference {
                asset_path: "./mtl_impostor.usda".into(),
                prim_path: sdf::Path::default(),
                layer_offset: LayerOffset::IDENTITY,
                custom_data: vt::Dictionary::new(),
            }])),
        );
        kids.push("ImpostorLooks".into());
    }
    for lvl in &lods.levels {
        kids.push(lvl.name.clone());
    }
    let has_impostor = include_impostor && !lods.impostor_mesh.is_empty();
    if has_impostor {
        kids.push("Impostor".into());
    }
    let kid_refs: Vec<&str> = kids.iter().map(|s| s.as_str()).collect();
    set_prim_children(&mut data, "/LODAssembly", &kid_refs);

    for lvl in &lods.levels {
        let lp = format!("/LODAssembly/{}", lvl.name);
        create_prim(&mut data, &lp, None, Specifier::Over)?;
        let bark = lvl.mesh.split_by_material(0);
        let fol = lvl.mesh.split_by_material(1);
        let acc = lvl.mesh.split_by_material(2);
        let mut sub_kids = Vec::new();
        if !bark.is_empty() {
            let bp = format!("{lp}/Bark");
            create_prim(&mut data, &bp, None, Specifier::Over)?;
            let mut pr = Vec::new();
            add_rel(&mut data, &bp, "material:binding", &[&format!("{looks_path}/Bark")], &mut pr)?;
            if bind_skel {
                apply_api_schemas(&mut data, &bp, &["MaterialBindingAPI", "SkelBindingAPI"]);
                add_rel(&mut data, &bp, "skel:skeleton", &[skel_path], &mut pr)?;
            } else {
                apply_api_schemas(&mut data, &bp, &["MaterialBindingAPI"]);
            }
            finish_props(&mut data, &bp, pr);
            sub_kids.push("Bark");
        }
        if !fol.is_empty() {
            let fp = format!("{lp}/Foliage");
            create_prim(&mut data, &fp, None, Specifier::Over)?;
            let mut pr = Vec::new();
            let fol_mtl = if lods.uses_alpha_cards && lods.lod_card_albedo.is_some() {
                "/LODAssembly/ImpostorLooks/LodCards".to_string()
            } else {
                format!("{looks_path}/Foliage")
            };
            add_rel(&mut data, &fp, "material:binding", &[&fol_mtl], &mut pr)?;
            if bind_skel {
                apply_api_schemas(&mut data, &fp, &["MaterialBindingAPI", "SkelBindingAPI"]);
                add_rel(&mut data, &fp, "skel:skeleton", &[skel_path], &mut pr)?;
            } else {
                apply_api_schemas(&mut data, &fp, &["MaterialBindingAPI"]);
            }
            finish_props(&mut data, &fp, pr);
            sub_kids.push("Foliage");
        }
        if !acc.is_empty() {
            let ap = format!("{lp}/Accent");
            create_prim(&mut data, &ap, None, Specifier::Over)?;
            let mut pr = Vec::new();
            add_rel(&mut data, &ap, "material:binding", &[&format!("{looks_path}/Accent")], &mut pr)?;
            if bind_skel {
                apply_api_schemas(&mut data, &ap, &["MaterialBindingAPI", "SkelBindingAPI"]);
                add_rel(&mut data, &ap, "skel:skeleton", &[skel_path], &mut pr)?;
            } else {
                apply_api_schemas(&mut data, &ap, &["MaterialBindingAPI"]);
            }
            finish_props(&mut data, &ap, pr);
            sub_kids.push("Accent");
        }
        set_prim_children(&mut data, &lp, &sub_kids);
    }
    if has_impostor {
        let imp_mtl = if has_impostor_atlas {
            "/LODAssembly/ImpostorLooks/Impostor".to_string()
        } else {
            format!("{looks_path}/Foliage")
        };
        let ip = "/LODAssembly/Impostor";
        create_prim(&mut data, ip, None, Specifier::Over)?;
        apply_api_schemas(&mut data, ip, &["MaterialBindingAPI"]);
        let mut pr = Vec::new();
        add_attr(&mut data, ip, "doubleSided", "bool", Value::Bool(true), false, &mut pr)?;
        add_rel(&mut data, ip, "material:binding", &[&imp_mtl], &mut pr)?;
        finish_props(&mut data, ip, pr);
    }

    // Author nested `variantSet "lod"` toggling visibility cleanly so ONLY 1 LOD level renders at a time!
    {
        let mut lod_names: Vec<String> = lods.levels.iter().map(|l| l.name.clone()).collect();
        if has_impostor {
            lod_names.push("Impostor".into());
        }
        let vs_path = "/LODAssembly{lod=}";
        let vs_tokens: Vec<tf::Token> = lod_names.iter().map(|s| tf::Token::from(s.as_str())).collect();
        data.create_spec(sdf::Path::new(vs_path).unwrap(), SpecType::VariantSet)
            .add(ChildrenKey::VariantChildren, Value::TokenVec(vs_tokens));
        for active in &lod_names {
            let vpath = format!("/LODAssembly{{lod={active}}}");
            data.create_spec(sdf::Path::new(&vpath).unwrap(), SpecType::Variant);
            let mut hidden_kids: Vec<&str> = Vec::new();
            for other in &lod_names {
                if other != active {
                    let opath = format!("{vpath}{other}");
                    create_prim(&mut data, &opath, None, Specifier::Over)?;
                    let mut op = Vec::new();
                    add_attr(&mut data, &opath, "visibility", "token", Value::Token("invisible".into()), false, &mut op)?;
                    finish_props(&mut data, &opath, op);
                    hidden_kids.push(other.as_str());
                }
            }
            set_prim_children(&mut data, &vpath, &hidden_kids);
        }
    }

    TextWriter::write_to_file(&data, path.to_str().unwrap())
        .map_err(|e| anyhow::anyhow!("TextWriter failed for {}: {e}", path.display()))?;
    Ok(())
}

fn write_debris_layer(asset: &GeneratedAsset, path: &Path) -> Result<()> {
    let mut data = sdf::Data::new();
    add_stage_meta(&mut data, "Debris", "Severed deadwood / pruning debris");
    set_prim_children(&mut data, "/", &["Debris"]);
    write_mesh_prim(&mut data, "/Debris", &asset.debris_mesh, MeshLinks::default(), false, None)?;
    write_crate(&data, path)
        .map_err(|e| anyhow::anyhow!("CrateWriter failed for {}: {e}", path.display()))?;
    Ok(())
}

fn write_root_entry_layer(
    asset: &GeneratedAsset,
    recipe: &SpeciesRecipe,
    root_name: &str,
    has_lods: bool,
    include_impostor: bool,
    target: TargetProfile,
    path: &Path,
) -> Result<()> {
    let mut data = sdf::Data::new();
    let (imp_w, imp_h) = if include_impostor {
        asset
            .lods
            .as_ref()
            .and_then(|l| l.impostor_atlas.as_ref())
            .map(|i| (i.width, i.height))
            .unwrap_or((0, 0))
    } else {
        (0, 0)
    };
    let tgt_str = match target {
        TargetProfile::Nanite => "standard",
        TargetProfile::Lod => "lod",
        TargetProfile::Ue57 => "ue5.7",
    };
    let alpha_masked_tris: i32 = if target == TargetProfile::Lod {
        asset
            .lods
            .as_ref()
            .filter(|l| l.uses_alpha_cards)
            .and_then(|l| l.levels.first())
            .map(|lvl| {
                lvl.mesh
                    .indices
                    .as_chunks::<3>().0.iter()
                    .filter(|t| lvl.mesh.mat_ids.get(t[0] as usize).copied().unwrap_or(0) == 1)
                    .count() as i32
            })
            .unwrap_or(0)
    } else {
        0
    };
    let style_str = match recipe.style {
        sylva_core::StyleProfile::NaniteRealistic => "nanite_realistic",
        sylva_core::StyleProfile::RealtimeCards => "realtime_cards",
        sylva_core::StyleProfile::StylizedPainterly => "stylized_painterly",
        sylva_core::StyleProfile::Toon => "toon",
        sylva_core::StyleProfile::LowPoly => "low_poly",
        sylva_core::StyleProfile::Voxel => "voxel",
    };
    let doc = format!(
        "Sylva asset '{}' (seed: {}, target: {}, bones: {}, bark: {}px, leaf: {}px, impostor: {}x{}px, effective tris: {}, alpha-masked: {})",
        asset.display_name,
        asset.seed,
        tgt_str,
        if recipe.is_static { 0 } else { asset.graph.skeleton.len() },
        asset.textures.bark_albedo.width,
        asset.textures.leaf_albedo.width,
        imp_w,
        imp_h,
        asset.effective_triangles(),
        alpha_masked_tris
    );
    add_stage_meta(&mut data, root_name, &doc);
    set_prim_children(&mut data, "/", &[root_name]);

    let rpath = format!("/{root_name}");
    create_prim(
        &mut data,
        &rpath,
        Some(if !recipe.is_static && !asset.graph.skeleton.is_empty() { "SkelRoot" } else { "Xform" }),
        Specifier::Def,
    )?;

    {
        let spec = data.spec_mut(&sdf::Path::new(&rpath).unwrap()).unwrap();
        spec.add(FieldKey::Kind, Value::Token(if target == TargetProfile::Ue57 && !asset.prototypes.is_empty() && !recipe.is_static { "assembly" } else { "component" }.into()));
        let mut ainfo = vt::Dictionary::new();
        ainfo.insert("identifier".into(), Value::AssetPath(AssetPath::new(format!("./{}.usda", asset.species_id))));
        ainfo.insert("name".into(), Value::String(root_name.to_string()));
        ainfo.insert("version".into(), Value::String("0.2.0".into()));
        spec.add(FieldKey::AssetInfo, Value::Dictionary(ainfo));

        // Lazy payload: when `profile` VariantSet is present, author payload SOLELY inside the
        // variant blocks so switching `profile = "lod"` NEVER double-loads `geo_nanite.usdc`!
        if !has_lods {
            spec.add(
                FieldKey::Payload,
                Value::PayloadListOp(ListOp::prepended(vec![Payload {
                    asset_path: "./layers/geo_nanite.usdc".into(),
                    prim_path: sdf::Path::default(),
                    layer_offset: LayerOffset::IDENTITY,
                }])),
            );
        }

        let mut vsets = vec!["season".to_string()];
        let mut sel = HashMap::new();
        sel.insert("season".to_string(), asset.season.as_str().to_string());
        if has_lods {
            vsets.insert(0, "profile".to_string());
            sel.insert(
                "profile".to_string(),
                if target == TargetProfile::Lod { "lod".to_string() } else { "nanite".to_string() },
            );
        }
        spec.add(FieldKey::VariantSetNames, Value::StringListOp(ListOp::prepended(vsets.clone())));
        spec.add(FieldKey::VariantSelection, Value::VariantSelectionMap(sel));
        spec.add(
            ChildrenKey::VariantSetChildren,
            Value::TokenVec(vsets.iter().map(|s| tf::Token::from(s.as_str())).collect()),
        );
    }

    let mut rprops = Vec::new();
    add_attr(&mut data, &rpath, "sylva:species", "string", Value::String(asset.species_id.clone()), true, &mut rprops)?;
    add_attr(&mut data, &rpath, "sylva:seed", "uint64", Value::Uint64(asset.seed), true, &mut rprops)?;
    add_attr(&mut data, &rpath, "sylva:season", "string", Value::String(asset.season.as_str().to_string()), true, &mut rprops)?;
    add_attr(&mut data, &rpath, "sylva:state", "string", Value::String(recipe.state.as_str().to_string()), true, &mut rprops)?;
    add_attr(&mut data, &rpath, "sylva:age", "float", Value::Float(recipe.age), true, &mut rprops)?;
    add_attr(&mut data, &rpath, "sylva:target", "string", Value::String(tgt_str.to_string()), true, &mut rprops)?;
    add_attr(&mut data, &rpath, "sylva:recipePath", "string", Value::String("./recipe.toml".to_string()), true, &mut rprops)?;
    add_attr(&mut data, &rpath, "sylva:density", "float", Value::Float(recipe.foliage.canopy_density), true, &mut rprops)?;
    add_attr(&mut data, &rpath, "sylva:style", "string", Value::String(style_str.to_string()), true, &mut rprops)?;
    add_attr(&mut data, &rpath, "sylva:alphaMaskedTriangles", "int", Value::Int(alpha_masked_tris), true, &mut rprops)?;
    let emitted_bones = if recipe.is_static { 0 } else { asset.graph.skeleton.len() as i32 };
    add_attr(&mut data, &rpath, "sylva:boneCount", "int", Value::Int(emitted_bones), true, &mut rprops)?;
    add_attr(&mut data, &rpath, "sylva:textureResolution", "int", Value::Int(asset.textures.bark_albedo.width as i32), true, &mut rprops)?;
    add_attr(&mut data, &rpath, "sylva:barkTextureResolution", "int", Value::Int(asset.textures.bark_albedo.width as i32), true, &mut rprops)?;
    add_attr(&mut data, &rpath, "sylva:leafTextureResolution", "int", Value::Int(asset.textures.leaf_albedo.width as i32), true, &mut rprops)?;
    finish_props(&mut data, &rpath, rprops);


    // VariantSet `profile` (`nanite` | `lod`)
    if has_lods {
        let pvset = format!("{rpath}{{profile=}}");
        data.create_spec(sdf::Path::new(&pvset).unwrap(), SpecType::VariantSet).add(
            ChildrenKey::VariantChildren,
            Value::TokenVec(vec!["nanite".into(), "lod".into()]),
        );
        for (vn, file) in [("nanite", "./layers/geo_nanite.usdc"), ("lod", "./layers/geo_lod.usda")] {
            let vp = format!("{rpath}{{profile={vn}}}");
            let spec = data.create_spec(sdf::Path::new(&vp).unwrap(), SpecType::Variant);
            spec.add(
                FieldKey::Payload,
                Value::PayloadListOp(ListOp::prepended(vec![Payload {
                    asset_path: file.into(),
                    prim_path: sdf::Path::default(),
                    layer_offset: LayerOffset::IDENTITY,
                }])),
            );
            let mut pr = Vec::new();
            add_attr(&mut data, &vp, "sylva:profile", "token", Value::Token(vn.into()), true, &mut pr)?;
            let var_alpha_tris = if vn == "nanite" {
                0
            } else {
                asset
                    .lods
                    .as_ref()
                    .filter(|l| l.uses_alpha_cards)
                    .and_then(|l| l.levels.first())
                    .map(|lvl| {
                        lvl.mesh
                            .indices
                            .as_chunks::<3>().0.iter()
                            .filter(|t| lvl.mesh.mat_ids.get(t[0] as usize).copied().unwrap_or(0) == 1)
                            .count() as i32
                    })
                    .unwrap_or(0)
            };
            add_attr(&mut data, &vp, "sylva:alphaMaskedTriangles", "int", Value::Int(var_alpha_tris), true, &mut pr)?;
            finish_props(&mut data, &vp, pr);
        }
    }

    // Functional VariantSet `season` (deciduous `winter` hides CanopyInstancer!)
    let vset_path = format!("{rpath}{{season=}}");
    data.create_spec(sdf::Path::new(&vset_path).unwrap(), SpecType::VariantSet).add(
        ChildrenKey::VariantChildren,
        Value::TokenVec(seasons_of(asset, recipe).iter().map(|s| tf::Token::from(s.as_str())).collect()),
    );

    for s in seasons_of(asset, recipe).iter().copied() {
        let vpath = format!("{rpath}{{season={}}}", s.as_str());
        data.create_spec(sdf::Path::new(&vpath).unwrap(), SpecType::Variant);
        let mut vp = Vec::new();
        let t = match s {
            Season::Spring => 0.15f32,
            Season::Summer => 0.45,
            Season::Autumn => 0.82,
            Season::Winter => 1.0,
        };
        let col = if s == Season::Winter && recipe.foliage.deciduous {
            asset.bark_tint
        } else {
            recipe.foliage.color_for_season(s)
        };
        add_attr(&mut data, &vpath, "sylva:season", "string", Value::String(s.as_str().to_string()), true, &mut vp)?;
        add_attr(&mut data, &vpath, "sylva:seasonT", "float", Value::Float(t), true, &mut vp)?;
        add_attr(&mut data, &vpath, "sylva:leafTint", "color3f", Value::Vec3f(gf::vec3f(col.x, col.y, col.z)), true, &mut vp)?;
        finish_props(&mut data, &vpath, vp);
        if recipe.state != sylva_core::PlantState::Living {
            continue;
        }

        // Normalized chromatic multipliers <= 1.0 (zero bright-leaf channel clipping!)
        let (rx, ry, rz) = match s {
            Season::Summer => (1.0f32, 1.0f32, 1.0f32),
            Season::Spring => if recipe.foliage.deciduous { (0.94, 1.0, 0.74) } else { (0.96, 1.0, 0.91) },
            Season::Autumn => if recipe.foliage.deciduous { (1.0, 0.50, 0.19) } else { (0.96, 0.98, 0.95) },
            Season::Winter => (0.82, 0.85, 0.80),
        };
        let sss_c = if recipe.foliage.deciduous {
            match s {
                Season::Spring => [0.38f32, 0.68, 0.14],
                Season::Autumn => [0.82f32, 0.34, 0.08],
                Season::Winter => [0.0f32, 0.0, 0.0],
                _ => recipe.foliage.sss_color,
            }
        } else {
            match s {
                Season::Spring => [
                    (recipe.foliage.sss_color[0] * 1.18).min(1.0),
                    (recipe.foliage.sss_color[1] * 1.16).min(1.0),
                    recipe.foliage.sss_color[2] * 0.95,
                ],
                Season::Winter => [
                    recipe.foliage.sss_color[0] * 0.80,
                    recipe.foliage.sss_color[1] * 0.84,
                    recipe.foliage.sss_color[2] * 0.92,
                ],
                _ => recipe.foliage.sss_color,
            }
        };
        let mut v_children: Vec<String> = Vec::new();
        let has_any_foliage = asset.prototypes.iter().any(|p| !p.foliage.is_empty())
            && !recipe.is_static;
        if has_any_foliage {
            let looks_ov = format!("{vpath}Looks");
            let fol_ov = format!("{looks_ov}/Foliage");
            let tex_ov = format!("{fol_ov}/DiffuseTex");
            let mtlx_ov = format!("{fol_ov}/MtlxSeasonTint");
            create_prim(&mut data, &looks_ov, None, Specifier::Over)?;
            create_prim(&mut data, &fol_ov, None, Specifier::Over)?;
            create_prim(&mut data, &tex_ov, None, Specifier::Over)?;
            let mut tp = Vec::new();
            add_attr(&mut data, &tex_ov, "inputs:scale", "float4", Value::Vec4f(gf::vec4f(rx, ry, rz, 1.0)), false, &mut tp)?;
            finish_props(&mut data, &tex_ov, tp);
            create_prim(&mut data, &mtlx_ov, None, Specifier::Over)?;
            let mut mp = Vec::new();
            add_attr(&mut data, &mtlx_ov, "inputs:in2", "color3f", Value::Vec3f(gf::vec3f(rx, ry, rz)), false, &mut mp)?;
            finish_props(&mut data, &mtlx_ov, mp);
            // Season-aware MaterialX SSS color (autumn deciduous backlit glow shifts warm amber-russet!)
            let mtlx_surf_ov = format!("{fol_ov}/MaterialXSurface");
            create_prim(&mut data, &mtlx_surf_ov, None, Specifier::Over)?;
            let mut sss_p = Vec::new();
            add_attr(&mut data, &mtlx_surf_ov, "inputs:subsurface_color", "color3f", Value::Vec3f(gf::vec3f(sss_c[0], sss_c[1], sss_c[2])), false, &mut sss_p)?;
            finish_props(&mut data, &mtlx_surf_ov, sss_p);
            set_prim_children(&mut data, &fol_ov, &["DiffuseTex", "MtlxSeasonTint", "MaterialXSurface"]);
            set_prim_children(&mut data, &looks_ov, &["Foliage"]);
            v_children.push("Looks".into());
        }

        // Swap to foliage-only tinted seasonal impostor atlases so trunk bark NEVER turns orange/green!
        let atlas_override = if include_impostor {
            match s {
                Season::Spring if asset.lods.as_ref().and_then(|l| l.impostor_atlas_spring.as_ref()).is_some() => {
                    Some("./textures/impostor_atlas_spring.png")
                }
                Season::Autumn if asset.lods.as_ref().and_then(|l| l.impostor_atlas_autumn.as_ref()).is_some() => {
                    Some("./textures/impostor_atlas_autumn.png")
                }
                Season::Winter if asset.lods.as_ref().and_then(|l| l.impostor_atlas_winter.as_ref()).is_some() => {
                    Some("./textures/impostor_atlas_winter.png")
                }
                _ => None,
            }
        } else {
            None
        };
        let has_cards_ov = has_lods
            && asset.lods.as_ref().is_some_and(|l| l.uses_alpha_cards && l.lod_card_albedo.is_some());
        if has_lods && (atlas_override.is_some() || has_cards_ov) {
            let il_ov = format!("{vpath}ImpostorLooks");
            create_prim(&mut data, &il_ov, None, Specifier::Over)?;
            let mut il_kids: Vec<&str> = Vec::new();
            if let Some(file_rel) = atlas_override {
                let im_ov = format!("{il_ov}/Impostor");
                let it_ov = format!("{im_ov}/DiffuseTex");
                let imx_ov = format!("{im_ov}/MtlxAlbedo");
                create_prim(&mut data, &im_ov, None, Specifier::Over)?;
                create_prim(&mut data, &it_ov, None, Specifier::Over)?;
                let mut itp = Vec::new();
                add_attr(&mut data, &it_ov, "inputs:file", "asset", Value::AssetPath(AssetPath::new(file_rel)), false, &mut itp)?;
                finish_props(&mut data, &it_ov, itp);
                create_prim(&mut data, &imx_ov, None, Specifier::Over)?;
                let mut imp_mx = Vec::new();
                add_attr(&mut data, &imx_ov, "inputs:file", "asset", Value::AssetPath(AssetPath::new(file_rel)), false, &mut imp_mx)?;
                finish_props(&mut data, &imx_ov, imp_mx);
                let mut im_kids = vec!["DiffuseTex", "MtlxAlbedo"];
                if s == Season::Winter
                    && asset
                        .lods
                        .as_ref()
                        .and_then(|l| l.impostor_normal_winter.as_ref())
                        .is_some()
                {
                    let nt_ov = format!("{im_ov}/NormalTex");
                    let nmx_ov = format!("{im_ov}/MtlxNormalImg");
                    create_prim(&mut data, &nt_ov, None, Specifier::Over)?;
                    let mut ntp = Vec::new();
                    add_attr(&mut data, &nt_ov, "inputs:file", "asset", Value::AssetPath(AssetPath::new("./textures/impostor_normal_winter.png")), false, &mut ntp)?;
                    finish_props(&mut data, &nt_ov, ntp);
                    create_prim(&mut data, &nmx_ov, None, Specifier::Over)?;
                    let mut nmp = Vec::new();
                    add_attr(&mut data, &nmx_ov, "inputs:file", "asset", Value::AssetPath(AssetPath::new("./textures/impostor_normal_winter.png")), false, &mut nmp)?;
                    finish_props(&mut data, &nmx_ov, nmp);
                    im_kids.push("NormalTex");
                    im_kids.push("MtlxNormalImg");
                }
                if s == Season::Winter
                    && asset
                        .lods
                        .as_ref()
                        .and_then(|l| l.impostor_orm_winter.as_ref())
                        .is_some()
                {
                    let ot_ov = format!("{im_ov}/OrmTex");
                    let omx_ov = format!("{im_ov}/MtlxOrmImg");
                    create_prim(&mut data, &ot_ov, None, Specifier::Over)?;
                    let mut otp = Vec::new();
                    add_attr(&mut data, &ot_ov, "inputs:file", "asset", Value::AssetPath(AssetPath::new("./textures/impostor_orm_winter.png")), false, &mut otp)?;
                    finish_props(&mut data, &ot_ov, otp);
                    create_prim(&mut data, &omx_ov, None, Specifier::Over)?;
                    let mut omp = Vec::new();
                    add_attr(&mut data, &omx_ov, "inputs:file", "asset", Value::AssetPath(AssetPath::new("./textures/impostor_orm_winter.png")), false, &mut omp)?;
                    finish_props(&mut data, &omx_ov, omp);
                    im_kids.push("OrmTex");
                    im_kids.push("MtlxOrmImg");
                }
                if s == Season::Winter
                    && asset
                        .lods
                        .as_ref()
                        .and_then(|l| l.impostor_sss.as_ref())
                        .is_some()
                {
                    let mx_ov_s = format!("{im_ov}/MaterialXSurface");
                    create_prim(&mut data, &mx_ov_s, None, Specifier::Over)?;
                    let mut sp = Vec::new();
                    add_attr(&mut data, &mx_ov_s, "inputs:subsurface", "float", Value::Float(0.0), false, &mut sp)?;
                    finish_props(&mut data, &mx_ov_s, sp);
                    im_kids.push("MaterialXSurface");
                }
                set_prim_children(&mut data, &im_ov, &im_kids);
                il_kids.push("Impostor");
            }
            if has_cards_ov {
                let lc_ov = format!("{il_ov}/LodCards");
                let lct_ov = format!("{lc_ov}/DiffuseTex");
                let lcmx_ov = format!("{lc_ov}/MtlxSeasonTint");
                create_prim(&mut data, &lc_ov, None, Specifier::Over)?;
                create_prim(&mut data, &lct_ov, None, Specifier::Over)?;
                let mut lctp = Vec::new();
                add_attr(&mut data, &lct_ov, "inputs:scale", "float4", Value::Vec4f(gf::vec4f(rx, ry, rz, 1.0)), false, &mut lctp)?;
                finish_props(&mut data, &lct_ov, lctp);
                create_prim(&mut data, &lcmx_ov, None, Specifier::Over)?;
                let mut lcmp = Vec::new();
                add_attr(&mut data, &lcmx_ov, "inputs:in2", "color3f", Value::Vec3f(gf::vec3f(rx, ry, rz)), false, &mut lcmp)?;
                finish_props(&mut data, &lcmx_ov, lcmp);
                let lc_surf_ov = format!("{lc_ov}/MaterialXSurface");
                create_prim(&mut data, &lc_surf_ov, None, Specifier::Over)?;
                let mut lcsp = Vec::new();
                add_attr(&mut data, &lc_surf_ov, "inputs:subsurface_color", "color3f", Value::Vec3f(gf::vec3f(sss_c[0], sss_c[1], sss_c[2])), false, &mut lcsp)?;
                finish_props(&mut data, &lc_surf_ov, lcsp);
                set_prim_children(&mut data, &lc_ov, &["DiffuseTex", "MtlxSeasonTint", "MaterialXSurface"]);
                il_kids.push("LodCards");
            }
            set_prim_children(&mut data, &il_ov, &il_kids);
            v_children.push("ImpostorLooks".into());
        }

        // Deciduous winter hides Foliage & Accent inside Prototypes (keeps woody twigs visible!) + LOD0-3 Foliage!
        if s == Season::Winter && recipe.foliage.deciduous {
            if !asset.prototypes.is_empty() {
                let in_ov = format!("{vpath}CanopyInstancer");
                create_prim(&mut data, &in_ov, None, Specifier::Over)?;
                set_prim_children(&mut data, &in_ov, &["Prototypes"]);
                let pr_ov = format!("{in_ov}/Prototypes");
                create_prim(&mut data, &pr_ov, None, Specifier::Over)?;
                let mut pr_kids: Vec<String> = Vec::new();
                for proto in &asset.prototypes {
                    let has_pf = !proto.foliage.is_empty();
                    let has_pa = !proto.accent.is_empty();
                    if !has_pf && !has_pa {
                        continue;
                    }
                    let pov = format!("{pr_ov}/{}", proto.name);
                    create_prim(&mut data, &pov, None, Specifier::Over)?;
                    let mut psub: Vec<&str> = Vec::new();
                    if has_pf {
                        let fov = format!("{pov}/Foliage");
                        create_prim(&mut data, &fov, None, Specifier::Over)?;
                        let mut op = Vec::new();
                        add_attr(&mut data, &fov, "visibility", "token", Value::Token("invisible".into()), false, &mut op)?;
                        finish_props(&mut data, &fov, op);
                        psub.push("Foliage");
                    }
                    if has_pa {
                        let aov = format!("{pov}/Accent");
                        create_prim(&mut data, &aov, None, Specifier::Over)?;
                        let mut op = Vec::new();
                        add_attr(&mut data, &aov, "visibility", "token", Value::Token("invisible".into()), false, &mut op)?;
                        finish_props(&mut data, &aov, op);
                        psub.push("Accent");
                    }
                    set_prim_children(&mut data, &pov, &psub);
                    pr_kids.push(proto.name.clone());
                }
                let pr_refs: Vec<&str> = pr_kids.iter().map(|s| s.as_str()).collect();
                set_prim_children(&mut data, &pr_ov, &pr_refs);
                v_children.push("CanopyInstancer".into());
            }
            if has_lods {
                if let Some(lods) = &asset.lods {
                    for lvl in &lods.levels {
                        let has_fol = lvl.mesh.mat_ids.contains(&1);
                        let has_acc = lvl.mesh.mat_ids.contains(&2);
                        if !has_fol && !has_acc {
                            continue;
                        }
                        let lov = format!("{vpath}{}", lvl.name);
                        create_prim(&mut data, &lov, None, Specifier::Over)?;
                        let mut hidden_sub: Vec<&str> = Vec::new();
                        if has_fol {
                            let fov = format!("{lov}/Foliage");
                            create_prim(&mut data, &fov, None, Specifier::Over)?;
                            let mut op = Vec::new();
                            add_attr(&mut data, &fov, "visibility", "token", Value::Token("invisible".into()), false, &mut op)?;
                            finish_props(&mut data, &fov, op);
                            hidden_sub.push("Foliage");
                        }
                        if has_acc {
                            let aov = format!("{lov}/Accent");
                            create_prim(&mut data, &aov, None, Specifier::Over)?;
                            let mut op = Vec::new();
                            add_attr(&mut data, &aov, "visibility", "token", Value::Token("invisible".into()), false, &mut op)?;
                            finish_props(&mut data, &aov, op);
                            hidden_sub.push("Accent");
                        }
                        set_prim_children(&mut data, &lov, &hidden_sub);
                        v_children.push(lvl.name.clone());
                    }
                }
                if include_impostor
                    && recipe.foliage.canopy_density > 0.01
                    && !asset.prototypes.is_empty()
                    && asset.lods.as_ref().and_then(|l| l.impostor_atlas_winter.as_ref()).is_none()
                {
                    let imp_ov = format!("{vpath}Impostor");
                    create_prim(&mut data, &imp_ov, None, Specifier::Over)?;
                    let mut op = Vec::new();
                    add_attr(&mut data, &imp_ov, "visibility", "token", Value::Token("invisible".into()), false, &mut op)?;
                    finish_props(&mut data, &imp_ov, op);
                    v_children.push("Impostor".into());
                }
            }
        }
        let vc_refs: Vec<&str> = v_children.iter().map(|s| s.as_str()).collect();
        set_prim_children(&mut data, &vpath, &vc_refs);
    }

    TextWriter::write_to_file(&data, path.to_str().unwrap())
        .map_err(|e| anyhow::anyhow!("TextWriter failed for {}: {e}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Quat, Vec2, Vec3};
    use sylva_core::{
        BarkParams, BarkStyle, FoliageParams, GrowthParams, GrowthSolver, ImageBuf, LeafShape,
        PlantGraph, ProtoId, PrototypeMesh, PrototypeSpec, SkeletonRig, TextureSet,
    };

    fn dummy_asset() -> GeneratedAsset {
        let m = MeshData {
            positions: vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)],
            normals: vec![Vec3::Z; 3],
            uvs: vec![Vec2::ZERO, Vec2::X, Vec2::Y],
            colors: vec![Vec3::ONE; 3],
            wind_weights: vec![0.0, 0.0, 1.0],
            mat_ids: vec![0; 3],
            indices: vec![0, 1, 2],
            ..Default::default()
        };

        let mut graph = PlantGraph {
            species_id: "spike_oak".into(),
            species_seed: 42,
            bounds_min: Vec3::new(-1.0, 0.0, -1.0),
            bounds_max: Vec3::new(1.0, 2.0, 1.0),
            ..Default::default()
        };
        graph.prototypes.push(PrototypeSpec {
            kind: Default::default(),
            id: ProtoId(0),
            name: "Twig_00".into(),
            light_exposure: 1.0,
            vigor: 1.0,
            droop: 0.2,
            seed: 99,
        });
        graph.organs.push(
            sylva_core::LineageId::root(1),
            ProtoId(0),
            sylva_core::BranchId(0),
            0.5,
            Vec3::new(0.0, 1.0, 0.0),
            Quat::IDENTITY,
            Vec3::ONE,
            1.0,
            0.5,
            0.2,
            0.9,
            sylva_core::BoneId(0),
        );
        graph.skeleton = SkeletonRig {
            names: vec!["Root".into(), "Trunk_01".into()],
            parents: vec![-1, 0],
            rest_local: vec![Mat4::IDENTITY, Mat4::from_translation(Vec3::Y)],
            bind_world: vec![Mat4::IDENTITY, Mat4::from_translation(Vec3::Y)],
            mass_kg: vec![120.0, 45.0],
            center_of_mass: vec![Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.0, 1.5, 0.0)],
            wind_area_m2: vec![4.0, 2.0],
            stiffness: vec![1.0, 0.6],
            branch_order: vec![0, 0],
            branch_bone_chains: Vec::new(),
        };

        let mut img = ImageBuf::new(4, 4);
        for y in 0..4 {
            for x in 0..4 {
                img.set_rgba(x, y, 120, 160, 80, 255);
            }
        }
        GeneratedAsset {
            species_id: "spike_oak".into(),
            display_name: "Spike Oak".into(),
            seed: 42,
            season: Season::Summer,
            graph,
            skeleton_mesh: m.clone(),
            proxy_mesh: m.clone(),
            prototypes: vec![PrototypeMesh {
                name: "Twig_00".into(),
                wood: m.clone(),
                foliage: m,
                accent: MeshData::default(),
                stem: None,
            }],
            textures: TextureSet {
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
            bark_tint: Vec3::new(0.2, 0.16, 0.12),
            bark_upper_tint: Vec3::new(0.22, 0.18, 0.14),
            leaf_tint: Vec3::new(0.2, 0.35, 0.1),
            leaf_sss_tint: Vec3::new(0.4, 0.6, 0.15),
            bark_roughness: 0.9,
            leaf_roughness: 0.45,
            timings: Default::default(),
            debris_mesh: MeshData::default(),
            lods: None,
            wind: Default::default(),
        }
    }

    #[test]
    fn phase0_usd_spike_roundtrips_and_passes_usdchecker() {
        let asset = dummy_asset();
        let recipe = SpeciesRecipe {
            recipe_version: 1,
            patch: None,
            id: "spike_oak".into(),
            display_name: "Spike Oak".into(),
            family: "broadleaf".into(),
            solver: GrowthSolver::PalubickiSelfOrg,
            default_seed: 42,
            age: 1.0,
            season: Season::Summer,
            style: Default::default(),
            target: TargetProfile::Ue57,
            growth: GrowthParams {
                height: 10.0, crown_radius: 4.0, crown_base: 0.3, trunk_radius: 0.4,
                pipe_exponent: 2.2, root_flare: 0.4, flare_lobes: 6, apical_dominance: 0.5,
                phototropism: 0.3, gravitropism: 0.1, gnarl: 0.4, branch_angle_deg: 45.0,
                branch_angle_var_deg: 10.0, epochs: 6, max_branches: 100, max_order: 3,
                self_prune_light: 0.2, trunk_lean: [0.0; 3], pendulous_whips: 0.0,
                whip_length: 2.0, exposed_roots: 4,
            },
            bark: BarkParams { scan: None, tile: 1.0, ridges: Default::default(), blocks: 13, wood_color: [0.56, 0.39, 0.22], heart_color: [0.40, 0.235, 0.115], peel: Vec::new(),
                style: BarkStyle::FurrowedOak, base_color: [0.2, 0.16, 0.12],
                crevice_color: [0.08, 0.06, 0.04], upper_color: [0.22, 0.18, 0.14],
                upper_transition_t: 0.5, roughness: 0.9, displacement_amp: 0.02,
                displacement_freq: 10.0, base_moss: 0.2,
            },
            foliage: FoliageParams { scan: None,
                leaf_shape: LeafShape::OakLobed, deciduous: true, prototype_count: 1,
                leaves_per_prototype: 10, leaf_length: 0.14, leaf_width: 0.09,
                twig_length: 1.0, twig_color: None, canopy_density: 1.0, summer_color: [0.2, 0.35, 0.1],
                spring_color: [0.35, 0.5, 0.15], autumn_color: [0.55, 0.28, 0.08],
                sss_color: [0.4, 0.6, 0.15], roughness: 0.45, cone_chance: 0.0,
            },
            collar: Default::default(),
            herb: None,
            crown: Default::default(),
            cushion: Default::default(),
            funnel: Default::default(),
            cane: Default::default(),
            tussock: Default::default(),
            fern: None,
            broadleaf: Default::default(),
            shrub: None,
            vine: Default::default(),
            rosette: None,
            assembly: None,
            nodes: None,
            forb: None,
            palm: None,
            conifer: None,
            variant: None,
            is_static: false,
            state: Default::default(),
            wind: Default::default(),
            lod: Default::default(),
            accent_color: None,
            accent_scan: None,
            accent_roughness: 0.72,
            variation: 1.0,
            individuals: Default::default(),
            authored_seed: None,
            asked: Default::default(),
            edits: vec![],
        };

        let tmp = std::env::temp_dir().join("sylva_phase3_spike");
        let _ = std::fs::remove_dir_all(&tmp);
        let report = export_asset_with_options(
            &asset,
            &recipe,
            &tmp,
            ExportOptions { target: TargetProfile::Ue57, write_usdz: true, include_impostor: true, ue_external_refs: false },
        )
        .expect("export_asset");
        assert!(report.root_usda.exists());
        assert!(report.usdz_path.as_ref().unwrap().exists());

        let stage = openusd::usd::Stage::open(report.root_usda.to_str().unwrap())
            .expect("Stage::open");
        assert!(stage.root_prims().unwrap().iter().any(|t| t.as_str() == "Spike_oak"));

        if Path::new("/usr/bin/usdchecker").exists() {
            for target_file in [report.root_usda.as_path(), report.usdz_path.as_ref().unwrap().as_path()] {
                let out = std::process::Command::new("/usr/bin/usdchecker")
                    .arg(target_file)
                    .output()
                    .expect("run usdchecker");
                let stdout = String::from_utf8_lossy(&out.stdout);
                let stderr = String::from_utf8_lossy(&out.stderr);
                assert!(
                    out.status.success(),
                    "usdchecker failed for {}:\nstdout:\n{stdout}\nstderr:\n{stderr}",
                    target_file.display()
                );
            }
        }
    }

    /// Unreal drops rotations of any other type without a word, and draws parts that lie outside the instancer once
    /// more at the origin. `usdchecker` accepts both.
    #[test]
    fn copies_of_parts_are_written_as_the_point_instancer_schema_says() {
        let dir = std::env::temp_dir().join("sylva_instancer_schema");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("geo_nanite.usdc");
        write_geo_nanite_layer(&dummy_asset(), false, TargetProfile::Ue57, false, &file).unwrap();
        let stage = openusd::usd::Stage::open(file.to_str().unwrap()).unwrap();
        let root = stage.root_prims().unwrap()[0].as_str().to_string();
        let text = |path: String, field: FieldKey| format!("{:?}", stage.field::<Value>(sdf::Path::new(&path).unwrap(), field).unwrap());
        let ty = text(format!("/{root}/CanopyInstancer.orientations"), FieldKey::TypeName);
        assert!(ty.contains("quath[]"), "{ty}");
        let parts = text(format!("/{root}/CanopyInstancer.prototypes"), FieldKey::TargetPaths);
        assert!(parts.contains("CanopyInstancer/Prototypes/"), "{parts}");
    }

    #[test]
    fn profile_variant_uses_single_payload_and_binary_geo_lod() {
        let mut asset = dummy_asset();
        let lod_mesh = asset.skeleton_mesh.clone();
        asset.lods = Some(sylva_core::LodSet {
            levels: vec![
                sylva_core::LodLevel { name: "LOD0".into(), target_tris: 100, occ_threshold: 0.2, mesh: lod_mesh.clone() },
                sylva_core::LodLevel { name: "LOD1".into(), target_tris: 50, occ_threshold: 0.4, mesh: lod_mesh.clone() },
                sylva_core::LodLevel { name: "LOD2".into(), target_tris: 25, occ_threshold: 0.6, mesh: lod_mesh.clone() },
                sylva_core::LodLevel { name: "LOD3".into(), target_tris: 10, occ_threshold: 0.8, mesh: lod_mesh.clone() },
            ],
            impostor_mesh: lod_mesh,
            impostor_atlas: Some(ImageBuf::new(8, 8)),
            impostor_normal: Some(ImageBuf::new(8, 8)),
            impostor_atlas_spring: None,
            impostor_atlas_autumn: None,
            impostor_atlas_winter: None,
            impostor_normal_winter: None,
            impostor_normal_os: None,
            impostor_depth: None,
            impostor_depth_winter: None,
            impostor_orm: None,
            impostor_orm_winter: None,
            impostor_sss: None,
            impostor_sun: None,
            impostor_sun_winter: None,
            impostor_meta: sylva_core::ImpostorMeta {
                projection: "hemi_octahedral_azimuth_elev_4x4".into(),
                grid_size: 4,
                atlas_width: 8,
                atlas_height: 8,
                radius_m: 1.0,
                height_m: 2.0,
                center_y_m: 1.0,
                center_m: [0.0, 1.0, 0.0],
                bounds_min_y_m: 0.0,
                half_extent_m: 1.0,
                cell_pad_fraction: 0.05,
                alpha_cutoff: sylva_core::ALPHA_CUTOFF,
                sun_range: sylva_core::SUN_RANGE,
                max_level: sylva_core::IMPOSTOR_LEVEL_MAX,
                depth_shadow: 0.0,
                depth_shadow_winter: 0.0,
                crown: Default::default(),
                normal_space: "view_tangent_opengl_y_up".into(),
                albedo_lighting: "unlit_soft_ao".into(),
                octahedral_mapping: "u=2*st.x-1, v=2*st.y-1; x=0.5*(u+v), z=0.5*(u-v), y=1-|x|-|z|; dir=normalize(x,y,z)".into(),
                tile_angles_deg: vec![[0.0, 0.0]],
                tile_view_dirs: vec![[0.0, 0.0, 1.0]],
            },
            lod_card_albedo: None,
            lod_card_normal: None,
            lod_card_orm: None,
            lod_card_sss: None,
            uses_alpha_cards: false,
        });
        let recipe = SpeciesRecipe {
            recipe_version: 1,
            patch: None,
            id: "spike_lod".into(),
            display_name: "Spike LOD".into(),
            family: "broadleaf".into(),
            solver: GrowthSolver::PalubickiSelfOrg,
            default_seed: 42,
            age: 1.0,
            season: Season::Summer,
            style: Default::default(),
            target: TargetProfile::Ue57,
            growth: GrowthParams {
                height: 10.0, crown_radius: 4.0, crown_base: 0.3, trunk_radius: 0.4,
                pipe_exponent: 2.2, root_flare: 0.4, flare_lobes: 6, apical_dominance: 0.5,
                phototropism: 0.3, gravitropism: 0.1, gnarl: 0.4, branch_angle_deg: 45.0,
                branch_angle_var_deg: 10.0, epochs: 6, max_branches: 100, max_order: 3,
                self_prune_light: 0.2, trunk_lean: [0.0; 3], pendulous_whips: 0.0,
                whip_length: 2.0, exposed_roots: 4,
            },
            bark: BarkParams { scan: None, tile: 1.0, ridges: Default::default(), blocks: 13, wood_color: [0.56, 0.39, 0.22], heart_color: [0.40, 0.235, 0.115], peel: Vec::new(),
                style: BarkStyle::FurrowedOak, base_color: [0.2, 0.16, 0.12],
                crevice_color: [0.08, 0.06, 0.04], upper_color: [0.22, 0.18, 0.14],
                upper_transition_t: 0.5, roughness: 0.9, displacement_amp: 0.02,
                displacement_freq: 10.0, base_moss: 0.2,
            },
            foliage: FoliageParams { scan: None,
                leaf_shape: LeafShape::OakLobed, deciduous: true, prototype_count: 1,
                leaves_per_prototype: 10, leaf_length: 0.14, leaf_width: 0.09,
                twig_length: 1.0, twig_color: None, canopy_density: 1.0, summer_color: [0.2, 0.35, 0.1],
                spring_color: [0.35, 0.5, 0.15], autumn_color: [0.55, 0.28, 0.08],
                sss_color: [0.4, 0.6, 0.15], roughness: 0.45, cone_chance: 0.0,
            },
            collar: Default::default(),
            herb: None,
            crown: Default::default(),
            cushion: Default::default(),
            funnel: Default::default(),
            cane: Default::default(),
            tussock: Default::default(),
            fern: None,
            broadleaf: Default::default(),
            shrub: None,
            vine: Default::default(),
            rosette: None,
            assembly: None,
            nodes: None,
            forb: None,
            palm: None,
            conifer: None,
            variant: None,
            is_static: false,
            state: Default::default(),
            wind: Default::default(),
            lod: Default::default(),
            accent_color: None,
            accent_scan: None,
            accent_roughness: 0.72,
            variation: 1.0,
            individuals: Default::default(),
            authored_seed: None,
            asked: Default::default(),
            edits: vec![],
        };
        asset.species_id = "spike_lod".into();
        let tmp = std::env::temp_dir().join("sylva_single_payload_test");
        let _ = std::fs::remove_dir_all(&tmp);
        let rep = export_asset_with_options(
            &asset,
            &recipe,
            &tmp,
            ExportOptions { target: TargetProfile::Ue57, write_usdz: false, include_impostor: true, ue_external_refs: false },
        )
        .expect("export with lods");
        assert!(tmp.join("layers/geo_lod.usda").exists());
        assert!(tmp.join("layers/lod_meshes.usdc").exists());
        assert!(tmp.join("textures/impostor_atlas.png").exists());
        assert!(tmp.join("textures/impostor_normal.png").exists());
        assert!(tmp.join("impostor_meta.json").exists());
        assert!(tmp.join("manifest.json").exists());
        let manifest_txt = std::fs::read_to_string(tmp.join("manifest.json")).unwrap();
        let manifest_v: serde_json::Value = serde_json::from_str(&manifest_txt).unwrap();
        assert_eq!(manifest_v["tint_primvar"], "sylva:tint");
        assert_eq!(manifest_v["display_color_mode"], "absolute_linear");
        assert_eq!(manifest_v["orm_channels"], "R=ao,G=roughness,B=metallic");
        assert_eq!(manifest_v["impostor_has_normal"], true);
        let imp_mtl_txt = std::fs::read_to_string(tmp.join("layers/mtl_impostor.usda")).unwrap();
        assert!(imp_mtl_txt.contains("impostor_normal.png"));
        let txt = std::fs::read_to_string(&rep.root_usda).unwrap();
        let before_vset = txt.split("variantSet \"profile\"").next().unwrap_or("");
        assert!(
            !before_vset.contains("payload = @./layers/geo_nanite.usdc@"),
            "prim-level payload must not be authored alongside profile VariantSet:\n{txt}"
        );
        assert!(txt.contains("payload = @./layers/geo_lod.usda@"));
        assert!(txt.contains("payload = @./layers/geo_nanite.usdc@"));
        if Path::new("/usr/bin/usdchecker").exists() {
            let out = std::process::Command::new("/usr/bin/usdchecker")
                .arg(&rep.root_usda)
                .output()
                .expect("run usdchecker");
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(
                out.status.success(),
                "usdchecker failed for {}:\nstdout:\n{stdout}\nstderr:\n{stderr}",
                rep.root_usda.display()
            );
        }
    }
}
