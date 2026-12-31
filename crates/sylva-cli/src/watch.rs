//! `sylva watch`: draws a recipe again whenever its file is saved.

use anyhow::{Context, Result, bail};
use image::RgbaImage;
use std::path::Path;
use std::time::{Duration, Instant};
use sylva_core::{GeneratedAsset, Season, SpeciesRecipe};
use sylva_mesh::MeshOptions;
use sylva_render::SylvaRenderer;
use sylva_verify::views::{Light, fixed};

/// What to draw of a plant.
#[derive(Clone, Debug)]
pub struct Shot {
    /// `sheet` for four pictures in one, or a view of `sylva views`.
    pub view: String,
    pub size: u32,
    pub tex_res: u32,
    pub seed: Option<u64>,
    pub age: Option<f32>,
    pub season: Option<Season>,
    pub state: Option<sylva_core::PlantState>,
    pub patch: Option<f32>,
    pub look: Option<String>,
}

/// Grows a plant without its detail levels. A recipe can ask for something no builder can make; that is an error, not the end.
pub fn grow(recipe: &SpeciesRecipe, shot: &Shot) -> Result<GeneratedAsset> {
    let mut r = recipe.clone();
    r.age = shot.age.unwrap_or(r.age);
    crate::set_state(&mut r, shot.state)?;
    crate::set_patch(&mut r, shot.patch)?;
    crate::set_look(&mut r, shot.look.as_deref())?;
    let season = shot.season.unwrap_or(r.season);
    let opts = MeshOptions::hero_with_tex(shot.tex_res).without_lods();
    caught(|| sylva_verify::generate_as(&r, shot.seed.unwrap_or(r.default_seed), season, opts))
}

/// What `make` returns, or an error if it panics.
pub fn caught<T>(make: impl FnOnce() -> T) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(make)).map_err(|p| {
        let why = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()));
        anyhow::anyhow!("these values cannot be grown: {}", why.unwrap_or_default())
    })
}

pub fn draw(renderer: &SylvaRenderer, asset: &GeneratedAsset, shot: &Shot) -> Result<RgbaImage> {
    if shot.view == "sheet" {
        return sylva_render::render_contact_sheet(renderer, asset);
    }
    let views = fixed(asset, 35f32.to_radians(), Light::Front);
    let Some(v) = views.iter().find(|v| v.name == shot.view) else {
        let names: Vec<_> = views.iter().map(|v| v.name).collect();
        bail!("this plant has no view '{}'; it has sheet, {}", shot.view, names.join(", "));
    };
    renderer.render_supersampled(&renderer.upload_asset(asset), &v.camera, shot.size, shot.size, 2, &v.settings)
}

/// The recipe in `text`, or what is wrong with it, with the line.
pub fn parse(text: &str, home: Option<&Path>) -> Result<SpeciesRecipe> {
    SpeciesRecipe::from_toml_in(text, home).map_err(|e| anyhow::anyhow!("{}", e.to_string().trim_end()))
}

pub fn run(file: &Path, out: &Path, shot: &Shot, once: bool) -> Result<()> {
    if !file.is_file() {
        bail!("{} is not a file; `sylva new <name> --from <species>` makes one", file.display());
    }
    let renderer = SylvaRenderer::new_headless()?;
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    println!("Watching {}. Open {} in a viewer that follows changes. Ctrl+C stops.", file.display(), out.display());
    let mut last = None;
    loop {
        // Editors may remove the file for a moment while they save.
        let text = std::fs::read_to_string(file).ok();
        // A look file that is being written counts as well.
        let look = shot.look.as_ref().and_then(|l| std::fs::read_to_string(l).ok());
        if text.is_some() && last.as_ref() != Some(&(text.clone(), look.clone())) {
            let start = Instant::now();
            let drawn = parse(text.as_deref().unwrap_or(""), file.parent()).and_then(|r| {
                let asset = grow(&r, shot)?;
                save(&draw(&renderer, &asset, shot)?, out)?;
                Ok((r, asset))
            });
            match drawn {
                Ok((r, a)) => {
                    println!(
                        "{}: {}, {} triangles stored, {} parts placed, drawn in {:.1} s",
                        r.id, extent(&a), a.nanite_cost().stored_triangles, a.organs().len(), start.elapsed().as_secs_f32()
                    );
                    crate::warn_unread(&r);
                }
                Err(e) if once => return Err(e.context(format!("{}", file.display()))),
                Err(e) => println!("\n{}: {e:#}\nThe picture is still the last good one.\n", file.display()),
            }
            last = Some((text, look));
        }
        if once {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// How large a plant came out, for people.
pub fn extent(a: &GeneratedAsset) -> String {
    let (lo, hi) = a.drawn_bounds();
    let d = hi - lo;
    format!("{:.2} m tall, {:.2} by {:.2} m wide", d.y, d.x, d.z)
}

/// Under another name first, so that a viewer never reads half a picture.
fn save(img: &RgbaImage, out: &Path) -> Result<()> {
    let part = out.with_extension("part");
    img.save_with_format(&part, image::ImageFormat::Png)?;
    std::fs::rename(&part, out).with_context(|| format!("cannot write {}", out.display()))
}
