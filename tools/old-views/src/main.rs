//! `old-views <out> <size> <species>:<seed>:<view>:<turn>…` writes one PNG per job, numbered from 0.

#[allow(dead_code)]
#[path = "../../../crates/sylva-verify/src/views.rs"]
mod views;

use anyhow::{Context, Result};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (out, size) = (std::path::Path::new(&args[0]), args[1].parse::<u32>()?);
    let renderer = sylva_render::SylvaRenderer::new_headless()?;
    for (i, job) in args[2..].iter().enumerate() {
        let f: Vec<&str> = job.split(':').collect();
        let recipe = sylva_species::load_builtin(f[0])?;
        let graph = sylva_growth::grow_plant(&recipe, f[1].parse()?, recipe.age, recipe.season);
        let asset = sylva_mesh::mesh_plant(graph, &recipe, recipe.season, sylva_mesh::MeshOptions::hero_with_tex(2048), 0.0);
        let shot = views::fixed(&asset, f[3].parse()?, views::Light::Front).into_iter().find(|s| s.name == f[2]).context("no such view")?;
        renderer.render_to_image(&renderer.upload_asset(&asset), &shot.camera, size, size, &shot.settings)?.save(out.join(format!("{i}.png")))?;
    }
    Ok(())
}
