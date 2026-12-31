//! PyO3 Python bindings exposing Sylva's pure-Rust procedural foliage generator
//! to `usdview` `PluginContainer`, Solaris Python SOPs, and CI validation scripts.

use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use std::path::PathBuf;
use sylva_core::{Season, TargetProfile};
use sylva_mesh::MeshOptions;
use sylva_species::{list_builtin_ids, load_from_path_or_id};
use sylva_usd::{export_asset_with_options, ExportOptions};

/// List all built-in Sylva species IDs available for `generate()`.
#[pyfunction]
fn list_species() -> Vec<&'static str> {
    list_builtin_ids()
}

struct GenerateStats {
    report: sylva_usd::ExportReport,
    species_id: String,
    eff_tris: usize,
    uniq_tris: usize,
    instances: usize,
    prototypes: usize,
    bones: usize,
    height_m: f32,
    alpha_masked_tris: usize,
    impostor_included: bool,
    gen_ms: f32,
}

/// Internal shared build + export helper (measures both growth and meshing time).
#[expect(clippy::too_many_arguments, reason = "one per Python keyword argument")]
fn run_generate(
    recipe_or_id: &str,
    out_dir: &str,
    seed: Option<u64>,
    age: Option<f32>,
    season: Option<&str>,
    target: Option<&str>,
    tex_res: u32,
    write_usdz: bool,
    density: Option<f32>,
    style: Option<&str>,
    no_impostor: bool,
    force_impostor: bool,
    look: Option<&str>,
    py: Python<'_>,
) -> PyResult<GenerateStats> {
    if !(128..=8192).contains(&tex_res) || !tex_res.is_power_of_two() {
        return Err(PyValueError::new_err(format!("tex_res must be power-of-two in 128..=8192 (got {tex_res})")));
    }
    if no_impostor && force_impostor {
        return Err(PyValueError::new_err("no_impostor and force_impostor are mutually exclusive"));
    }
    let mut recipe = load_from_path_or_id(recipe_or_id)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    let s = seed.unwrap_or(recipe.default_seed);
    let a = age.unwrap_or(recipe.age);
    if !a.is_finite() || !(sylva_core::AGE_MIN..=sylva_core::AGE_MAX).contains(&a) {
        return Err(PyValueError::new_err(format!("age must be in [{}..={}] (got {a})", sylva_core::AGE_MIN, sylva_core::AGE_MAX)));
    }
    let sea = match season {
        None => recipe.season,
        Some(sv) => match sv.to_ascii_lowercase().as_str() {
            "spring" => Season::Spring,
            "summer" => Season::Summer,
            "autumn" | "fall" => Season::Autumn,
            "winter" => Season::Winter,
            other => return Err(PyValueError::new_err(format!("Unknown season: {other}"))),
        },
    };
    let tgt = match target {
        None => recipe.target,
        Some(tv) => TargetProfile::parse(tv)
            .ok_or_else(|| PyValueError::new_err(format!("Unknown target: {tv} (expected standard/lod/ue5.7)")))?,
    };
    if let Some(d) = density {
        recipe.foliage.canopy_density = d.clamp(sylva_core::CANOPY_DENSITY_MIN, sylva_core::CANOPY_DENSITY_MAX);
    }
    if let Some(st) = style {
        recipe.style = match st.to_ascii_lowercase().as_str() {
            "nanite_realistic" | "realistic" => sylva_core::StyleProfile::NaniteRealistic,
            "realtime_cards" | "cards" => sylva_core::StyleProfile::RealtimeCards,
            "stylized_painterly" | "painterly" => sylva_core::StyleProfile::StylizedPainterly,
            "toon" => sylva_core::StyleProfile::Toon,
            "low_poly" | "lowpoly" => sylva_core::StyleProfile::LowPoly,
            "voxel" => sylva_core::StyleProfile::Voxel,
            other => return Err(PyValueError::new_err(format!("Unknown style '{other}' (expected nanite_realistic, realtime_cards, stylized_painterly, toon, low_poly, or voxel)"))),
        };
    }
    if let Some(name) = look {
        recipe = recipe.with_look(sylva_core::LookFile::find(name, None).map_err(PyValueError::new_err)?);
    }
    recipe.age = a;
    recipe.season = sea;
    recipe.target = tgt;

    let out_path = PathBuf::from(out_dir);
    py.detach(|| {
        let recipe = recipe.individual(s);
        let asset = sylva_mesh::plant(&recipe, s, a, sea, MeshOptions::hero_with_tex(tex_res));
        let include_impostor = if no_impostor {
            false
        } else if force_impostor {
            true
        } else {
            sylva_core::impostor_recommended(&recipe, asset.graph.height())
        };
        let rep = export_asset_with_options(
            &asset,
            &recipe,
            &out_path,
            ExportOptions { target: tgt, write_usdz, include_impostor, ..Default::default() },
        )?;
        let alpha_masked_tris = if tgt == TargetProfile::Lod {
            asset
                .lods
                .as_ref()
                .filter(|l| l.uses_alpha_cards)
                .and_then(|l| l.levels.first())
                .map(|lvl| {
                    lvl.mesh
                        .indices
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .filter(|t| lvl.mesh.mat_ids.get(t[0] as usize).copied().unwrap_or(0) == 1)
                        .count()
                })
                .unwrap_or(0)
        } else {
            0
        };
        Ok::<_, anyhow::Error>(GenerateStats {
            report: rep,
            species_id: asset.species_id.clone(),
            eff_tris: asset.effective_triangles(),
            uniq_tris: asset.unique_triangles(),
            instances: asset.organs().len(),
            prototypes: asset.prototypes.len(),
            bones: asset.graph.skeleton.len(),
            height_m: asset.graph.height(),
            alpha_masked_tris,
            impostor_included: include_impostor,
            gen_ms: asset.timings.total,
        })
    })
    .map_err(|e| PyRuntimeError::new_err(e.to_string()))
}

/// Generate a procedural foliage asset and export its layered OpenUSD package.
///
/// Args:
///     recipe_or_id: Built-in species ID or path to a `.toml` recipe file.
///     out_dir: Output directory path for the exported USD package.
///     seed: Optional deterministic RNG seed (defaults to recipe `default_seed`).
///     age: Optional maturity factor in `[0.25..=1.50]` (validated).
///     season: Optional season (`"spring"`, `"summer"`, `"autumn"`, `"winter"`).
///     target: Optional target profile (`"standard"`, `"lod"`, `"ue5.7"`).
///     tex_res: Power-of-two bark texture resolution in `128..=8192` (default `4096`).
///     write_usdz: Bundle a `.usdz` archive alongside the `.usda` package.
///     density: Optional canopy density multiplier override.
///     look: Optional art style: `painted_anime`, `low_poly`, `inked_cartoon`, `watercolour`, or a look file.
///     style: Older than looks. Optional style profile (`nanite_realistic`, `realtime_cards`, `stylized_painterly`, `toon`, `low_poly`, `voxel`).
///     no_impostor: Force-skip hemi-octahedral impostor baking (mutually exclusive with `force_impostor`).
///     force_impostor: Force hemi-octahedral impostor baking even on small understory flora.
#[expect(clippy::too_many_arguments, reason = "one per Python keyword argument")]
#[pyfunction]
#[pyo3(signature = (recipe_or_id, out_dir, seed=None, age=None, season=None, target=None, tex_res=4096, write_usdz=false, density=None, style=None, no_impostor=false, force_impostor=false, look=None))]
fn generate(
    py: Python<'_>,
    recipe_or_id: &str,
    out_dir: &str,
    seed: Option<u64>,
    age: Option<f32>,
    season: Option<&str>,
    target: Option<&str>,
    tex_res: u32,
    write_usdz: bool,
    density: Option<f32>,
    style: Option<&str>,
    no_impostor: bool,
    force_impostor: bool,
    look: Option<&str>,
) -> PyResult<String> {
    let st = run_generate(
        recipe_or_id, out_dir, seed, age, season, target, tex_res, write_usdz, density, style, no_impostor, force_impostor, look, py,
    )?;
    Ok(st.report.root_usda.display().to_string())
}

/// Generate a procedural foliage asset, export its layered OpenUSD package, and return a stats dict.
///
/// Args match `generate()`. Returns dict with keys:
///     `root_usda` (str), `usdz_path` (str | None), `species` (str),
///     `triangles` (int, effective instanced tris), `unique_triangles` (int),
///     `instances` (int), `prototypes` (int), `bones` (int), `height_m` (float),
///     `alpha_masked_tris` (int), `impostor_included` (bool),
///     `generation_ms` (float, includes growth + meshing), `bytes_total` (int).
#[expect(clippy::too_many_arguments, reason = "one per Python keyword argument")]
#[pyfunction]
#[pyo3(signature = (recipe_or_id, out_dir, seed=None, age=None, season=None, target=None, tex_res=4096, write_usdz=false, density=None, style=None, no_impostor=false, force_impostor=false, look=None))]
fn generate_with_stats<'py>(
    py: Python<'py>,
    recipe_or_id: &str,
    out_dir: &str,
    seed: Option<u64>,
    age: Option<f32>,
    season: Option<&str>,
    target: Option<&str>,
    tex_res: u32,
    write_usdz: bool,
    density: Option<f32>,
    style: Option<&str>,
    no_impostor: bool,
    force_impostor: bool,
    look: Option<&str>,
) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
    let st = run_generate(
        recipe_or_id, out_dir, seed, age, season, target, tex_res, write_usdz, density, style, no_impostor, force_impostor, look, py,
    )?;
    let d = pyo3::types::PyDict::new(py);
    d.set_item("root_usda", st.report.root_usda.display().to_string())?;
    d.set_item("usdz_path", st.report.usdz_path.as_ref().map(|p| p.display().to_string()))?;
    d.set_item("species", st.species_id)?;
    d.set_item("triangles", st.eff_tris)?;
    d.set_item("unique_triangles", st.uniq_tris)?;
    d.set_item("instances", st.instances)?;
    d.set_item("prototypes", st.prototypes)?;
    d.set_item("bones", st.bones)?;
    d.set_item("height_m", st.height_m)?;
    d.set_item("alpha_masked_tris", st.alpha_masked_tris)?;
    d.set_item("impostor_included", st.impostor_included)?;
    d.set_item("generation_ms", st.gen_ms)?;
    d.set_item("bytes_total", st.report.bytes_total)?;
    Ok(d)
}

#[pymodule]
fn sylva_py(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(list_species, m)?)?;
    m.add_function(wrap_pyfunction!(generate, m)?)?;
    m.add_function(wrap_pyfunction!(generate_with_stats, m)?)?;
    Ok(())
}
