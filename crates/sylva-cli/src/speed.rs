//! `sylva speed`: how long each species takes and how much memory it needs, each in a process of its own.

use crate::export::{Order, write};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::Path;
use sylva_core::{SpeciesRecipe, TargetProfile};
use sylva_mesh::MeshOptions;

const BEGIN: &str = "<!-- sylva speed: begin -->";
const END: &str = "<!-- sylva speed: end -->";

/// Seconds, and the most memory the process had held by the end of each stage, in MB.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Row {
    id: String,
    geometry: f32,
    textures: f32,
    geometry_mb: f32,
    levels: f32,
    levels_mb: f32,
    usd: f32,
    gltf: f32,
    ktx2: f32,
    export_mb: f32,
    stored_triangles: usize,
}

/// The most memory this process has held so far, in MB. 0 where the system does not say.
fn peak_mb() -> f32 {
    #[cfg(unix)]
    {
        let mut used: libc::rusage = unsafe { std::mem::zeroed() };
        // SAFETY: getrusage fills the struct it is given.
        if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut used) } == 0 {
            // macOS counts bytes, Linux kilobytes.
            let unit = if cfg!(target_os = "macos") { 1_048_576.0 } else { 1024.0 };
            return (used.ru_maxrss as f64 / unit) as f32;
        }
    }
    0.0
}

/// Measures one species in this process and prints a line of JSON.
pub fn one(recipe: &SpeciesRecipe, tex_res: u32) -> Result<()> {
    // The plant first without its levels: the memory of the two stages can only be told apart in this order.
    let bare = sylva_verify::generate(recipe, MeshOptions::hero_with_tex(tex_res).without_lods());
    let t = bare.timings.clone();
    let geometry_mb = peak_mb();
    drop(bare);
    let asset = sylva_verify::generate(recipe, MeshOptions::hero_with_tex(tex_res));
    let levels_mb = peak_mb();
    let dir = std::env::temp_dir().join(format!("sylva_speed_{}_{}", recipe.id, std::process::id()));
    let order = Order { target: TargetProfile::Nanite, usdz: false, gltf: true, ktx2: true, levels_only: false, impostor: None, ue_external_refs: false };
    let written = write(&asset, recipe, &order, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    let spent = written?.1;
    let row = Row {
        id: recipe.id.clone(),
        geometry: (t.total - t.textures) / 1000.0,
        textures: t.textures / 1000.0,
        geometry_mb,
        levels: asset.timings.lods / 1000.0,
        levels_mb,
        usd: spent.usd / 1000.0,
        gltf: spent.gltf / 1000.0,
        ktx2: spent.ktx2 / 1000.0,
        export_mb: peak_mb(),
        stored_triangles: asset.nanite_cost().stored_triangles,
    };
    println!("{}", serde_json::to_string(&row)?);
    Ok(())
}

/// Runs this program once per species, prints the table and puts it into `file` between its two marks, if there is one.
pub fn all(species: &[String], tex_res: u32, file: Option<&Path>) -> Result<()> {
    let marks = |text: &str| Some((text.find(BEGIN)? + BEGIN.len(), text.find(END)?));
    let text = file.map(|f| std::fs::read_to_string(f).with_context(|| format!("cannot read {}", f.display()))).transpose()?;
    ensure!(text.as_deref().is_none_or(|t| marks(t).is_some()), "the file needs the lines '{BEGIN}' and '{END}'");
    let mut rows = Vec::new();
    let mut failed = Vec::new();
    for s in species {
        let out = std::process::Command::new(std::env::current_exe()?).args(["speed", s, "--one", "--tex-res", &tex_res.to_string()]).output()?;
        match serde_json::from_slice::<Row>(&out.stdout) {
            Ok(r) if out.status.success() => {
                eprintln!("{:<24}{:>7.1} s {:>7.0} MB", r.id, r.geometry + r.textures + r.levels + r.usd + r.gltf + r.ktx2, r.export_mb);
                rows.push(r);
            }
            _ => {
                eprintln!("{s}: failed, {}", String::from_utf8_lossy(&out.stderr).trim());
                failed.push(s.as_str());
            }
        }
    }
    let table = table(&rows, tex_res);
    print!("{table}");
    if let (Some(f), Some(t)) = (file, text) {
        let (a, b) = marks(&t).context("marks")?;
        std::fs::write(f, format!("{}\n{table}{}", &t[..a], &t[b..]))?;
    }
    ensure!(failed.is_empty(), "not measured: {}", failed.join(", "));
    Ok(())
}

fn table(rows: &[Row], tex_res: u32) -> String {
    let mut out = format!(
        "Textures {tex_res} px, {} threads, {} on {}. Seconds; memory is the most the process had held by the end of that stage, in MB.\n\n",
        rayon::current_num_threads(), std::env::consts::OS, std::env::consts::ARCH
    );
    out += "| Species | Stored triangles | Geometry | Textures | Memory | Levels and impostor | Memory | USD | glTF | KTX2 | Memory |\n";
    out += "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n";
    for r in rows {
        out += &format!(
            "| {} | {}K | {:.2} | {:.2} | {:.0} | {:.2} | {:.0} | {:.2} | {:.2} | {:.2} | {:.0} |\n",
            r.id, r.stored_triangles / 1000, r.geometry, r.textures, r.geometry_mb, r.levels, r.levels_mb, r.usd, r.gltf, r.ktx2, r.export_mb
        );
    }
    out
}
