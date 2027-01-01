//! Writes a grown plant in every format asked for.

use anyhow::Result;
use std::path::Path;
use std::time::Instant;
use sylva_core::{GeneratedAsset, SpeciesRecipe, TargetProfile};
use sylva_usd::{ExportOptions, ExportReport, export_asset_with_options};

pub struct Order {
    pub target: TargetProfile,
    pub usdz: bool,
    pub gltf: bool,
    pub ktx2: bool,
    /// Keep only the glTF file with the detail levels and the pictures it uses.
    pub levels_only: bool,
    /// `None` leaves it to the recipe.
    pub impostor: Option<bool>,
    pub ue_external_refs: bool,
}

/// Milliseconds spent on each format.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spent {
    pub usd: f32,
    pub gltf: f32,
    pub ktx2: f32,
}

pub fn write(asset: &GeneratedAsset, recipe: &SpeciesRecipe, order: &Order, dir: &Path) -> Result<(ExportReport, Spent)> {
    let include_impostor = order.impostor.unwrap_or_else(|| sylva_core::impostor_recommended(recipe, asset.drawn_height()));
    let mut spent = Spent::default();
    let start = Instant::now();
    let options = ExportOptions { target: order.target, write_usdz: order.usdz, include_impostor, ue_external_refs: order.ue_external_refs };
    let mut report = export_asset_with_options(asset, recipe, dir, options)?;
    spent.usd = start.elapsed().as_secs_f32() * 1000.0;
    if order.gltf {
        let start = Instant::now();
        let impostor = sylva_core::impostor(asset, recipe).filter(|_| include_impostor);
        report.files.extend(sylva_gltf::export(asset, &sylva_core::collision::Shapes::of(recipe, &asset.graph, asset.drawn_height()), impostor.as_ref(), dir)?);
        let files = serde_json::json!({ "levels": format!("{}.gltf", recipe.id), "full": format!("{}_full.gltf", recipe.id) });
        sylva_usd::add_to_manifest(dir, "gltf", files)?;
        spent.gltf = start.elapsed().as_secs_f32() * 1000.0;
    }
    if order.ktx2 {
        let start = Instant::now();
        let colours = if order.gltf { sylva_gltf::base_colors(asset) } else { Vec::new() };
        let made = sylva_ktx::plant::export(asset, include_impostor, colours, &sylva_ktx::Modes56::default(), dir)?;
        sylva_usd::add_to_manifest(dir, "textures", serde_json::json!(made))?;
        spent.ktx2 = start.elapsed().as_secs_f32() * 1000.0;
    }
    if order.levels_only {
        only_levels(dir, &recipe.id)?;
        report.files.retain(|f| f.exists());
        report.root_usda = dir.join(format!("{}.gltf", recipe.id));
        report.bytes_total = report.files.iter().filter_map(|f| Some(f.metadata().ok()?.len())).sum();
    }
    Ok((report, spent))
}

/// Takes away the full plant, OpenUSD and the pictures that only those use. The far stand-in's are named in the manifest alone.
fn only_levels(dir: &Path, id: &str) -> Result<()> {
    let levels: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join(format!("{id}.gltf")))?)?;
    let used: Vec<&str> = levels["images"].as_array().into_iter().flatten().filter_map(|i| i["uri"].as_str()?.strip_prefix("textures/")).collect();
    for file in std::fs::read_dir(dir.join("textures"))? {
        let path = file?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name.ends_with(".png") && !name.starts_with("impostor") && !used.contains(&&*name) {
            std::fs::remove_file(path)?;
        }
    }
    std::fs::remove_dir_all(dir.join("layers"))?;
    for name in [format!("{id}.usda"), format!("{id}_full.gltf"), format!("{id}_full.bin")] {
        std::fs::remove_file(dir.join(name))?;
    }
    sylva_usd::add_to_manifest(dir, "root_usda", serde_json::Value::Null)?;
    sylva_usd::add_to_manifest(dir, "gltf", serde_json::json!({ "levels": format!("{id}.gltf") }))
}
