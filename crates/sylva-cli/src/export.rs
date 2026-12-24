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
        report.files.extend(sylva_gltf::export(asset, &sylva_core::collision::capsules(&asset.graph), impostor.as_ref(), dir)?);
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
    Ok((report, spent))
}
