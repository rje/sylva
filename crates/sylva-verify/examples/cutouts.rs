//! Pictures for the project page: each plant alone on a clear ground, cropped, with its size in metres.
//!
//!     cargo run --profile quick -p sylva-verify --example cutouts -- <folder> <pixels> [species ...]
//!
//! Without species it draws all of them. `english_oak@seed=7,age=0.5,season=autumn` draws another plant of a species, and a
//! path that ends in `.toml` a recipe of your own. Plants that already have a picture in the folder are left out. `sizes.tsv` gets a line for each
//! new one: species, family, display name, pixels per metre, and how many pixels the ground is above the picture's lower edge.
use anyhow::Context;
use glam::{Quat, Vec3};
use image::{Rgba, imageops};
use std::io::Write;
use sylva_core::{Season, SpeciesRecipe};
use sylva_render::{Camera, RenderSceneSettings, SylvaRenderer};

/// Narrow, so that near and far parts keep about the same scale.
const FOV: f32 = 14.0;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    anyhow::ensure!(args.len() >= 2, "cutouts <folder> <pixels> [species ...]");
    let (out, px, wanted) = (std::path::Path::new(&args[0]), args[1].parse::<u32>()?, &args[2..]);
    std::fs::create_dir_all(out)?;
    let mut sizes = std::fs::OpenOptions::new().create(true).append(true).open(out.join("sizes.tsv"))?;
    let renderer = SylvaRenderer::new_headless()?;
    let settings = RenderSceneSettings { show_mannequin: false, isolate: true, sun_azimuth_deg: -38.0, sun_elevation_deg: 40.0, ..Default::default() };
    let all = sylva_species::load_all_builtin()?;
    let names: Vec<String> = if wanted.is_empty() { all.iter().map(|r| r.id.clone()).collect() } else { wanted.to_vec() };
    for name in &names {
        let (id, changes) = name.split_once('@').unwrap_or((name, ""));
        let mut r = match std::fs::read_to_string(id) {
            Ok(text) if id.ends_with(".toml") => SpeciesRecipe::from_toml_in(&text, std::path::Path::new(id).parent())?,
            _ => all.iter().find(|r| r.id == id).with_context(|| format!("no species {id}"))?.clone(),
        };
        let name = &name.replace(id, &r.id);
        let mut seed = r.default_seed;
        let mut look = Vec3::new(0.35, 0.10, 1.0).normalize();
        for (key, value) in changes.split(',').filter_map(|c| c.split_once('=')) {
            match key {
                "seed" => seed = value.parse()?,
                "age" => r.age = value.parse()?,
                "season" => r.season = Season::ALL.into_iter().find(|s| format!("{s:?}").eq_ignore_ascii_case(value)).context("no such season")?,
                "turn" => look = Quat::from_rotation_y(value.parse::<f32>()?.to_radians()) * Vec3::new(0.0, 0.16, 1.0).normalize(),
                _ => anyhow::bail!("{key}: only seed, age, season and turn"),
            }
        }
        let file = out.join(format!("{name}.png"));
        if file.exists() {
            continue;
        }
        let asset = sylva_verify::generate_as(&r, seed, r.season, sylva_mesh::MeshOptions::hero_with_tex(2048).without_lods());
        let gpu = renderer.upload_asset(&asset);
        let (lo, hi) = asset.drawn_bounds();
        let (target, wide) = ((lo + hi) * 0.5, (hi - lo).length());
        let half = (FOV * 0.5).to_radians().tan();
        let away = wide * 0.5 / half;
        let camera = Camera { eye: target + look * away, target, fov_y_deg: FOV };
        let mut picture = renderer.render_supersampled(&gpu, &camera, px, px, 2, &settings)?;
        let (mut x0, mut y0, mut x1, mut y1) = (px, px, 0, 0);
        for (x, y, p) in picture.enumerate_pixels_mut() {
            let a = f32::from(p[3]) / 255.0;
            if a < 0.01 {
                *p = Rgba([0; 4]);
                continue;
            }
            // The renderer leaves colours multiplied by their coverage.
            for c in 0..3 {
                p[c] = (f32::from(p[c]) / a).min(255.0) as u8;
            }
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        if x1 <= x0 || y1 <= y0 {
            println!("{name}: NOTHING DRAWN");
            continue;
        }
        let scale = px as f32 / (2.0 * away * half);
        let ground = px as f32 * 0.5 + (target.y * (1.0 - look.y * look.y).sqrt()) * scale;
        imageops::crop_imm(&picture, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image().save(&file)?;
        writeln!(sizes, "{name}\t{}\t{}\t{scale:.3}\t{:.0}", r.family, r.display_name, y1 as f32 + 1.0 - ground)?;
        println!("{name} {}x{} {:.2} m", x1 - x0 + 1, y1 - y0 + 1, hi.y - lo.y);
    }
    Ok(())
}
