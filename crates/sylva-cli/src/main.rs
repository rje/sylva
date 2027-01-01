//! The `sylva` command.

mod export;
mod guide;
mod new;
mod pack;
mod pictures;
mod reference;
mod review;
mod scene;
mod speed;
mod watch;
mod yardstick;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::time::Instant;
use sylva_core::{GeneratedAsset, Season, SpeciesRecipe, TargetProfile};
use sylva_mesh::MeshOptions;
use sylva_render::{
    render_contact_sheet, render_diagnostic_sheet, render_ecosystem_gallery, render_lod_strip,
    render_season_strip, render_seed_strip, check_lods, SylvaRenderer,
};
use sylva_species::{load_all_builtin, load_builtin, load_from_path_or_id, GALLERY_SPECIES};
use sylva_usd::{export_asset_with_options, ExportOptions};

#[derive(Parser)]
#[command(name = "sylva", version, about = "Grows plants from recipes and exports them for game engines, Blender and USD",
    after_help = "New here, or an AI agent? `sylva guide start` says how to work with it.")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Generate a layered OpenUSD asset package from a recipe path or built-in species ID.
    Build {
        /// Built-in species ID (e.g. `english_oak`) or path to `.toml` recipe.
        species: String,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long)]
        age: Option<f32>,
        #[arg(long)]
        season: Option<String>,
        /// `dead`, `stump`, `felled` or `snowy`. Stump and felled tree fit together and need a trunk.
        #[arg(long, value_parser = sylva_core::PlantState::parse)]
        state: Option<sylva_core::PlantState>,
        /// Ground cover: a square of this many metres, full of these plants, that fits beside itself.
        #[arg(long, value_name = "METRES")]
        patch: Option<f32>,
        /// Target export schema (`standard`, `lod`, or `ue5.7`). Defaults to recipe's `target`.
        #[arg(long)]
        target: Option<String>,
        /// Bark texture resolution (default 4096 = 4K production source; leaf caps at min(tex_res, 2048)).
        #[arg(long, default_value_t = 4096)]
        tex_res: u32,
        /// Also package a self-contained `.usdz` archive beside the layered directory.
        #[arg(long)]
        usdz: bool,
        /// Also write glTF: `<id>.gltf` with levels of detail and `<id>_full.gltf` with every twig placed.
        #[arg(long)]
        gltf: bool,
        /// Only glTF with the detail levels and its pictures: no full plant, no OpenUSD. Much smaller.
        #[arg(long, conflicts_with_all = ["usdz", "reference", "plant_only", "check"])]
        levels_only: bool,
        /// Also write the textures block-compressed, with all mip levels (BC7 and BC5 in KTX2), for game engines.
        #[arg(long)]
        ktx2: bool,
        /// Also write pictures with their camera and light, for `engines/*` import tests.
        #[arg(long)]
        reference: bool,
        /// Skip baking/exporting 8x8 hemi-octahedral impostor atlases and metadata (saves ~20-25 MB for understory/deadwood).
        #[arg(long)]
        no_impostor: bool,
        /// Force baking/exporting 8x8 hemi-octahedral impostor atlases even when `impostor_recommended` is false.
        #[arg(long)]
        force_impostor: bool,
        /// Export the plant itself only, in a second or two: no detail levels, impostor or stored shade. For Unreal with Nanite.
        #[arg(long, conflicts_with_all = ["no_impostor", "force_impostor"])]
        plant_only: bool,
        /// Emit `NaniteAssemblyExternalRefAPI` `/Game/...` paths on inline prototypes (default false for clean drop-in import).
        #[arg(long)]
        ue_external_refs: bool,
        /// Override canopy density multiplier [0.10..3.20].
        #[arg(long)]
        density: Option<f32>,
        /// An art style: painted_anime, low_poly, inked_cartoon, watercolour, or a look file of yours.
        #[arg(long, value_name = "NAME_OR_FILE")]
        look: Option<String>,
        /// Older than looks, and hardly shows. Use `--look`.
        #[arg(long, hide = true)]
        style: Option<String>,
        /// Run `usdchecker` after exporting to verify OpenUSD compliance.
        #[arg(long)]
        check: bool,
        /// Output directory (defaults to `out/<species_id>` so builds never clobber each other).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Build a set of plants from one file, and `pack.json` with hints for scattering tools. Builds only what changed.
    Pack {
        /// A pack file (`.toml`), or a built-in pack: temperate, boreal, dry, tropical, wetland, garden, fantasy.
        pack: String,
        /// Output directory (default: `out/packs/<name>`).
        #[arg(long)]
        out: Option<PathBuf>,
        #[command(flatten)]
        options: pack::Options,
    },
    /// Render headless `wgpu` PNG contact sheets, season/seed strips, diagnostic or LOD sheets.
    Render {
        /// Built-in species ID or path to a `.toml` recipe file for a 2x2 contact sheet.
        #[arg(value_name = "SPECIES", conflicts_with = "species")]
        plant: Option<String>,
        /// The same as naming it without a flag.
        #[arg(long)]
        species: Option<String>,
        /// Render 2x2 contact sheets for all built-in species recipes.
        #[arg(long)]
        all: bool,
        /// Override deterministic RNG seed.
        #[arg(long)]
        seed: Option<u64>,
        /// Override plant age multiplier [0.25..1.50].
        #[arg(long)]
        age: Option<f32>,
        /// Override season (`spring`, `summer`, `autumn`, or `winter`).
        #[arg(long)]
        season: Option<String>,
        /// `dead`, `stump`, `felled` or `snowy`. Stump and felled tree fit together and need a trunk.
        #[arg(long, value_parser = sylva_core::PlantState::parse)]
        state: Option<sylva_core::PlantState>,
        /// Ground cover: a square of this many metres, full of these plants, that fits beside itself.
        #[arg(long, value_name = "METRES")]
        patch: Option<f32>,
        /// Override canopy density multiplier [0.10..3.20].
        #[arg(long)]
        density: Option<f32>,
        /// An art style: painted_anime, low_poly, inked_cartoon, watercolour, or a look file of yours.
        #[arg(long, value_name = "NAME_OR_FILE")]
        look: Option<String>,
        /// Older than looks, and hardly shows. Use `--look`.
        #[arg(long, hide = true)]
        style: Option<String>,
        /// Bark texture resolution for rendered assets (default 2048). Leaves take it too, up to 2048; the leaf cards of the detail levels are up to twice as large.
        #[arg(long, default_value_t = 2048)]
        tex_res: u32,
        /// Render 4-up season strip (spring/summer/autumn/winter) for `<SPECIES_OR_RECIPE>`.
        #[arg(long)]
        seasons: Option<String>,
        /// Render 4-up seed variation strip for `<SPECIES_OR_RECIPE>` (`[seed, seed+17, seed+101, seed+773]`).
        #[arg(long)]
        seeds: Option<String>,
        /// Render 2x2 diagnostic overlay sheet (density, cluster IDs, wind/skel, occlusion) for `<SPECIES_OR_RECIPE>`.
        #[arg(long)]
        diag: Option<String>,
        /// Render 5-panel LOD comparison strip (Nanite + LOD0-LOD3) for `<SPECIES_OR_RECIPE>`.
        #[arg(long)]
        lods: Option<String>,
        /// Render the gallery: one plant of each family on one sheet.
        #[arg(long)]
        gallery: bool,
        /// Output directory for rendered PNGs.
        #[arg(long, default_value = "renders/out")]
        out: PathBuf,
    },
    /// Benchmark release build + USD export latency & assert bit-identical thread determinism.
    Bench {
        /// Species to run (default: all).
        species: Vec<String>,
        #[arg(long)]
        export: bool,
        /// Leave out the LOD and impostor bake, to time plant generation alone.
        #[arg(long)]
        no_lods: bool,
    },
    /// Measure every LOD and the impostor against the instanced source at real on-screen switch sizes.
    Lodcheck {
        /// Species IDs or recipe paths (default: every built-in recipe).
        species: Vec<String>,
        #[arg(long, default_value_t = 1024)]
        tex_res: u32,
        /// Exit with an error when any representation is out of tolerance.
        #[arg(long)]
        strict: bool,
        /// Instead of measuring, save the plant and each level side by side here, in a typical view and in the worst one.
        #[arg(long)]
        pictures: Option<PathBuf>,
    },
    /// Remember what every species comes out as (quality/frozen.json), or compare with it. For changes that must not change a plant.
    #[command(hide = true)]
    Freeze {
        /// Species (default: all).
        species: Vec<String>,
        /// Compare instead of saving; exits with an error if a plant changed.
        #[arg(long)]
        check: bool,
        #[arg(long, default_value = "quality/frozen.json")]
        file: PathBuf,
    },
    /// Check plants and print a scorecard: `sylva verify my_plant.toml --gates 4` looks for holes and loose pieces. Exits with an error unless all checks pass.
    Verify {
        /// Species to check (default: all).
        species: Vec<String>,
        /// Only these gates, e.g. `--gates 1,4`.
        #[arg(long, value_delimiter = ',')]
        gates: Vec<u8>,
        #[arg(long, default_value = "quality/gates.toml")]
        limits: PathBuf,
        /// Only the fast gates (1 and 4) on every species, plus the LOD gate on one small plant. About a minute.
        #[arg(long, conflicts_with_all = ["gates", "species"])]
        quick: bool,
        /// The LOD gate looks at each recipe's own plant only: a warning light while working, never a pass.
        #[arg(long, conflicts_with = "quick")]
        glance: bool,
        /// Fetch and check the outside files listed in quality/inputs.toml and quality/references, then stop.
        #[arg(long, conflicts_with_all = ["gates", "species", "quick"])]
        setup: bool,
        /// Gates known to fail, e.g. `--known-red 4,6`, for CI. The run then fails if any other gate that
        /// ran fails, or if one of these passes and should leave the list.
        #[arg(long, value_delimiter = ',')]
        known_red: Vec<u8>,
        /// Where a complete run (every gate) writes the scorecard as JSON.
        #[arg(long, default_value = "quality/scorecard.json")]
        json: PathBuf,
    },
    /// Blind reviews: draw a batch of pictures from the commit's hash, or read the answers to one.
    Review {
        /// Folder of the batch.
        dir: PathBuf,
        /// Compare the answers in `<dir>/answers` with the key instead of making pictures.
        #[arg(long)]
        score: bool,
        /// Allow uncommitted changes, to look at the pictures. Such a batch decides nothing.
        #[arg(long)]
        trial: bool,
        /// Only these questions: name, variety, defects, closeup, yardstick, better.
        #[arg(long, value_delimiter = ',')]
        only: Vec<String>,
    },
    /// Render the fixed views that every species is judged by.
    Views {
        species: Vec<String>,
        /// Only these views, e.g. `--only leaf_0.5m,plant`.
        #[arg(long, value_delimiter = ',')]
        only: Vec<String>,
        /// front, back or overcast.
        #[arg(long, default_value = "front")]
        light: String,
        #[arg(long)]
        seed: Option<u64>,
        /// Age from 0 to 1, in place of the recipe's own.
        #[arg(long)]
        age: Option<f32>,
        /// An art style: painted_anime, low_poly, inked_cartoon, watercolour, or a look file of yours.
        #[arg(long, value_name = "NAME_OR_FILE")]
        look: Option<String>,
        #[arg(long)]
        season: Option<String>,
        /// `dead`, `stump`, `felled` or `snowy`. Stump and felled tree fit together and need a trunk.
        #[arg(long, value_parser = sylva_core::PlantState::parse)]
        state: Option<sylva_core::PlantState>,
        /// Ground cover: a square of this many metres, full of these plants, that fits beside itself.
        #[arg(long, value_name = "METRES")]
        patch: Option<f32>,
        /// Walk around the plant by this many degrees.
        #[arg(long, default_value_t = 35.0)]
        turn: f32,
        #[arg(long, default_value_t = 1200)]
        size: u32,
        #[arg(long, default_value_t = 2048)]
        tex_res: u32,
        #[arg(long, default_value = "renders/views")]
        out: PathBuf,
    },
    /// Start a recipe of your own from an existing one.
    New {
        /// Its id: small letters, digits and _, such as `downy_oak`.
        name: String,
        /// Built-in species ID or recipe file to start from.
        #[arg(long)]
        from: String,
        /// Name for people. Default: made from the id.
        #[arg(long)]
        display_name: Option<String>,
        /// File to write (default: `<name>.toml` here).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Draw a recipe again whenever its file is saved.
    Watch {
        recipe: PathBuf,
        /// `sheet`, or a view of `sylva views`: plant, above, below, leaf_0.5m, leaf_3m, bark_0.5m, bark_3m, fork_3m.
        #[arg(long, default_value = "sheet")]
        view: String,
        /// Pixels. A sheet is always 1600.
        #[arg(long, default_value_t = 1000)]
        size: u32,
        #[arg(long, default_value_t = 512)]
        tex_res: u32,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long)]
        age: Option<f32>,
        /// An art style: painted_anime, low_poly, inked_cartoon, watercolour, or a look file of yours.
        #[arg(long, value_name = "NAME_OR_FILE")]
        look: Option<String>,
        #[arg(long)]
        season: Option<String>,
        /// `dead`, `stump`, `felled` or `snowy`. Stump and felled tree fit together and need a trunk.
        #[arg(long, value_parser = sylva_core::PlantState::parse)]
        state: Option<sylva_core::PlantState>,
        /// Ground cover: a square of this many metres, full of these plants, that fits beside itself.
        #[arg(long, value_name = "METRES")]
        patch: Option<f32>,
        /// Picture to write (default: `<recipe>.png` beside the recipe).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Draw once and stop. Exits with an error if the recipe has a mistake.
        #[arg(long)]
        once: bool,
    },
    /// Measure time and memory of each species, each in a process of its own.
    Speed {
        /// Species IDs or recipe paths (default: every built-in recipe).
        species: Vec<String>,
        #[arg(long, default_value_t = 2048)]
        tex_res: u32,
        /// Put the table into this file, between its two marks.
        #[arg(long)]
        write: Option<PathBuf>,
        /// Measure one species in this process and print JSON.
        #[arg(long, hide = true)]
        one: bool,
    },
    /// Print a JSON Schema of recipes, for editors that complete and check them (docs/recipe.schema.json).
    Schema {
        /// Write it to this file instead.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// How to work with Sylva: match a photo, make a leaf or a bark, write an art style. Without a topic, lists them.
    Guide {
        /// Such as `start`, `photo` or `look`.
        topic: Option<String>,
    },
    /// Draw many plants and other things together on a ground, as a scene file says.
    Scene {
        /// The scene file (`.toml`).
        file: PathBuf,
        /// Another art style than the file names, or `none`.
        #[arg(long, value_name = "NAME_OR_FILE")]
        look: Option<String>,
        #[arg(long)]
        tex_res: Option<u32>,
        #[arg(long, default_value = "scene.png")]
        out: PathBuf,
    },
    /// Put a photo and the plant beside each other, in the same shape and size.
    Compare {
        /// Recipe file, or built-in species ID.
        recipe: String,
        /// PNG or JPEG.
        photo: PathBuf,
        /// A view of `sylva views`: plant, above, below, leaf_0.5m, leaf_3m, bark_0.5m, bark_3m, fork_3m.
        #[arg(long, default_value = "plant")]
        view: String,
        /// The part of the photo to use: left,top,right,bottom from 0 to 1, such as `0.2,0.1,0.8,0.9`.
        #[arg(long, value_name = "L,T,R,B")]
        crop: Option<pictures::Part>,
        /// The part of the plant's picture to use, in the same way.
        #[arg(long, value_name = "L,T,R,B")]
        part: Option<pictures::Part>,
        /// Where the plant stands in the photo, from its left edge to its foot. Yours is then drawn as high, on the same ground, from eye level.
        #[arg(long, value_name = "L,T,R,B")]
        fit: Option<pictures::Part>,
        /// Height of the picture in pixels.
        #[arg(long, default_value_t = 900)]
        size: u32,
        /// Walk around the plant by this many degrees.
        #[arg(long, default_value_t = 35.0)]
        turn: f32,
        /// front, back or overcast.
        #[arg(long, default_value = "front")]
        light: String,
        #[arg(long, default_value_t = 1024)]
        tex_res: u32,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long)]
        age: Option<f32>,
        /// An art style: painted_anime, low_poly, inked_cartoon, watercolour, or a look file of yours.
        #[arg(long, value_name = "NAME_OR_FILE")]
        look: Option<String>,
        #[arg(long)]
        season: Option<String>,
        /// `dead`, `stump`, `felled` or `snowy`. Stump and felled tree fit together and need a trunk.
        #[arg(long, value_parser = sylva_core::PlantState::parse)]
        state: Option<sylva_core::PlantState>,
        #[arg(long, default_value = "compare.png")]
        out: PathBuf,
    },
    /// Read colours off a picture as a recipe wants them: linear, ready to paste.
    #[command(alias = "color")]
    Colour {
        /// PNG or JPEG.
        picture: PathBuf,
        /// Places as x,y from the top left corner, 0 to 1, such as `0.4,0.6`; with a third number, how far round it to look. Without any: the main colours.
        spots: Vec<pictures::Spot>,
        /// A place that is white in truth, such as paper or a pale stone. Takes the light out of the photo.
        #[arg(long, value_name = "X,Y")]
        white: Option<pictures::Spot>,
    },
    /// Print a built-in recipe.
    Recipe {
        /// Its species ID, such as `english_oak`.
        species: String,
    },
    /// List the art styles that come with Sylva, or print one as a start for your own.
    Looks {
        /// The one to print, such as `painted_anime`.
        name: Option<String>,
    },
    /// List the shared groups that a recipe can start a part of its graph from, or print one of them.
    Shared {
        /// The one to print, such as `netted_leaf`.
        name: Option<String>,
    },
    /// Find built-in plants to start from by what their recipes say: `sylva find heart leaves`, `sylva find pods`, `sylva find plumb`.
    Find {
        /// All of them have to be in the recipe, in its description, a comment or its graph.
        #[arg(required = true)]
        words: Vec<String>,
        /// How many to show.
        #[arg(long, default_value_t = 20)]
        most: usize,
    },
    /// List built-in species recipe IDs.
    ListSpecies {
        /// Optional botanical family filter (e.g. broadleaf, conifer, fern, palm, fungi).
        #[arg(long)]
        family: Option<String>,
        /// Output species list as JSON.
        #[arg(long)]
        json: bool,
    },
}

fn parse_season(s: &str) -> Result<Season> {
    match s.to_ascii_lowercase().as_str() {
        "spring" => Ok(Season::Spring),
        "summer" => Ok(Season::Summer),
        "autumn" | "fall" => Ok(Season::Autumn),
        "winter" => Ok(Season::Winter),
        other => anyhow::bail!("Unknown season '{other}' (expected spring/summer/autumn/winter)"),
    }
}

fn parse_light(s: &str) -> Result<sylva_verify::views::Light> {
    use sylva_verify::views::Light;
    match s {
        "front" => Ok(Light::Front),
        "back" => Ok(Light::Back),
        "overcast" => Ok(Light::Overcast),
        other => anyhow::bail!("Unknown light '{other}' (expected front/back/overcast)"),
    }
}

fn parse_target(s: &str) -> Result<TargetProfile> {
    TargetProfile::parse(s)
        .ok_or_else(|| anyhow::anyhow!("Unknown target '{s}' (expected standard/lod/ue5.7)"))
}

fn set_state(r: &mut SpeciesRecipe, state: Option<sylva_core::PlantState>) -> Result<()> {
    if let Some(state) = state {
        *r = r.clone().in_state(state).map_err(anyhow::Error::msg)?;
    }
    Ok(())
}

fn set_patch(r: &mut SpeciesRecipe, metres: Option<f32>) -> Result<()> {
    if let Some(metres) = metres {
        *r = r.clone().as_patch(metres).map_err(anyhow::Error::msg)?;
    }
    Ok(())
}

fn set_look(r: &mut SpeciesRecipe, look: Option<&str>) -> Result<()> {
    if let Some(name) = look {
        *r = r.clone().with_look(sylva_core::LookFile::find(name, None).map_err(anyhow::Error::msg)?);
    }
    Ok(())
}

/// What the files of a plant are kept under where nobody gives a name.
fn folder_of(r: &SpeciesRecipe) -> String {
    let state = if r.state == Default::default() { String::new() } else { format!("_{}", r.state.as_str()) };
    format!("{}{state}{}", r.id, if r.patch.is_some() { "_patch" } else { "" })
}

fn check_tex_res(tex_res: u32) -> Result<()> {
    anyhow::ensure!((128..=8192).contains(&tex_res) && tex_res.is_power_of_two(), "--tex-res must be a power of two in 128..=8192 (got {tex_res})");
    Ok(())
}

/// The plant as it is exported: with an impostor only if the recipe or its height asks for one.
fn generate_export(recipe: &SpeciesRecipe, seed: u64, tex_res: u32, impostor: Option<bool>) -> GeneratedAsset {
    generate_with(recipe, seed, recipe.age, recipe.season, MeshOptions { impostor, ..MeshOptions::hero_with_tex(tex_res) })
}

fn generate_hero(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, tex_res: u32) -> GeneratedAsset {
    generate_with(recipe, seed, age, season, MeshOptions::hero_with_tex(tex_res))
}

fn generate_with(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, opts: MeshOptions) -> GeneratedAsset {
    sylva_mesh::plant(&recipe.individual(seed), seed, age, season, opts)
}

fn warn_unread(r: &SpeciesRecipe) {
    // A dead or cut plant needs only some of them.
    if r.state != sylva_core::PlantState::Living {
        return;
    }
    for name in r.hidden_values() {
        eprintln!("warning: {}: `{name}` in [nodes] does nothing, because [individuals] has a range of that name, which wins. Remove one of them.", r.id);
    }
    for (name, like) in r.unread_values() {
        eprintln!("warning: {}: `{name}` does nothing, because no formula there reads it{like}", r.id);
    }
    for name in r.unused_ranges() {
        eprintln!("warning: {}: `{name}` in [individuals] does nothing. No formula of the graph uses it; is it misspelt?", r.id);
    }
}

/// The recipes' schema as a file.
fn schema_text() -> Result<String> {
    Ok(serde_json::to_string_pretty(&sylva_core::SpeciesRecipe::schema())? + "\n")
}

fn main() -> Result<()> {
    // `sylva shared | head` ends quietly, as other commands do.
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let cli = Cli::parse();
    sylva_render::use_gpu();
    match cli.cmd {
        Cmd::Lodcheck { species, tex_res, strict, pictures } => {
            let recipes = if species.is_empty() {
                load_all_builtin()?
            } else {
                species.iter().map(|s| load_from_path_or_id(s)).collect::<Result<Vec<_>, _>>()?
            };
            let renderer = SylvaRenderer::new_headless()?;
            if let Some(dir) = pictures {
                std::fs::create_dir_all(&dir)?;
                for r in &recipes {
                    let asset = generate_hero(r, r.default_seed, r.age, r.season, tex_res);
                    for p in sylva_render::pairs(&renderer, &asset, &sylva_verify::lods::all_views())? {
                        let stem = format!("{}-{}-{}", r.id, p.name.to_lowercase(), p.which);
                        p.plant.save(dir.join(format!("{stem}-plant.png")))?;
                        p.level.save(dir.join(format!("{stem}-level.png")))?;
                        println!("{stem} {} px, brightness {:.2}", p.level.width(), p.brightness);
                    }
                }
                return Ok(());
            }
            println!(
                "{:<20} {:<9} {:>8} {:>5} {:>9} {:>6} {:>7} {:>6}",
                "species", "lod", "tris", "px", "coverage", "IoU", "colour", "luma"
            );
            let (mut failed, mut total) = (0, 0);
            for r in &recipes {
                let asset = generate_hero(r, r.default_seed, r.age, r.season, tex_res);
                for l in check_lods(&renderer, &asset)? {
                    total += 1;
                    failed += usize::from(!l.passes());
                    println!(
                        "{:<20} {:<9} {:>8} {:>5} {:>9.3} {:>6.3} {:>7.1} {:>6.2}{}",
                        r.id, l.name, l.triangles, l.pixels, l.coverage, l.iou, l.color_delta, l.luma,
                        if l.passes() { "" } else { "  <- out of tolerance" }
                    );
                }
            }
            println!("{}/{} within tolerance (coverage 0.88-1.12, luma 0.90-1.10, colour < 12)", total - failed, total);
            if strict && failed > 0 {
                anyhow::bail!("{failed} representation(s) out of tolerance");
            }
        }
        Cmd::Freeze { species, check, file } => {
            let recipes = if species.is_empty() { load_all_builtin()? } else { species.iter().map(|s| load_from_path_or_id(s)).collect::<Result<Vec<_>, _>>()? };
            if !check {
                sylva_verify::freeze::save(&recipes, &file)?;
            } else if !sylva_verify::freeze::check(&recipes, &file)? {
                std::process::exit(1);
            }
        }
        Cmd::Verify { species, gates, quick, glance, limits, known_red, setup, json } => {
            if setup {
                let (ready, total, problems) = sylva_verify::inputs::setup("quality".as_ref(), "target/inputs".as_ref())?;
                problems.iter().for_each(|p| println!("{p}"));
                println!("{ready} of {total} inputs ready in target/inputs");
                std::process::exit(i32::from(ready < total));
            }
            let recipes = if species.is_empty() {
                load_all_builtin()?
            } else {
                species.iter().map(|s| load_from_path_or_id(s)).collect::<Result<Vec<_>, _>>()?
            };
            let limits = sylva_verify::Limits::load(&limits)?;
            let named = !species.is_empty();
            let run = |recipes: &[_], named: bool, gates: &[u8]| sylva_verify::run(&sylva_verify::Request { recipes, named, glance, limits: &limits, gates });
            let mut card = run(&recipes, named, if quick { &[1, 4] } else { &gates })?;
            if quick {
                let lod = run(&[load_from_path_or_id("sword_fern")?], true, &[6])?;
                card[5] = lod.into_iter().nth(5).expect("gate 6");
                card[5].measured += " (sword fern only)";
            }
            for g in card.iter().filter(|g| !g.details.is_empty()) {
                println!("--- {} {}", g.number, g.name);
                g.details.iter().for_each(|d| println!("{d}"));
            }
            if named {
                recipes.iter().for_each(warn_unread);
            }
            println!("\nScorecard, {} species", recipes.len());
            // Who asks for some checks wants to hear of those.
            for g in card.iter().filter(|g| gates.is_empty() || gates.contains(&g.number)) {
                println!("{:>3}  {:<24}{:<10}{}", g.number, g.name, g.status.label(), g.measured);
            }
            let passed = card.iter().filter(|g| g.status == sylva_verify::Status::Pass).count();
            let due = card.iter().filter(|g| g.status != sylva_verify::Status::NotDue).count();
            if gates.is_empty() {
                println!("{passed} of {due} gates due now pass");
            }
            let species = recipes.iter().map(|r| r.id.as_str()).collect();
            if !quick && gates.is_empty() {
                let saved = sylva_verify::Scorecard { species, gates: &card };
                std::fs::write(&json, serde_json::to_string_pretty(&saved)? + "\n")?;
            }
            if !known_red.is_empty() {
                use sylva_verify::Status::{Fail, Missing, NotDue, NotRun, Pass};
                let surprises: Vec<_> = card.iter().filter(|g| match g.status {
                    Pass => known_red.contains(&g.number),
                    Fail => !known_red.contains(&g.number),
                    Missing | NotDue | NotRun => false,
                }).collect();
                for g in &surprises {
                    println!("unexpected: gate {} is {}", g.number, g.status.label());
                }
                std::process::exit(i32::from(!surprises.is_empty()));
            }
            // A run of chosen gates answers only for those.
            let all = !quick && gates.is_empty();
            if card.iter().any(|g| g.status == sylva_verify::Status::Fail) || (all && passed < due) {
                std::process::exit(1);
            }
        }
        Cmd::Review { dir, score, trial, only } => {
            if score {
                let limits = sylva_verify::Limits::load("quality/gates.toml".as_ref())?;
                let batch = sylva_verify::reviews::Batch::read(&dir, "quality/prompts/names.toml".as_ref())?;
                sylva_verify::reviews::TASKS.iter().flat_map(|t| batch.table(t)).for_each(|l| println!("{l}"));
                for gate in [5, 7, 8, 9, 20] {
                    let (status, measured, _) = batch.judge(gate, &limits.reviews);
                    println!("{gate:>3}  {:<8} {measured}", status.label());
                }
            } else {
                let limits = sylva_verify::Limits::load("quality/gates.toml".as_ref())?;
                review::make(&dir, &limits.exemplars, &only, trial)?;
            }
        }
        Cmd::Views { species, only, light, seed, age, look, season, state, patch, turn, size, tex_res, out } => {
            use sylva_verify::views::fixed;
            let light = parse_light(&light)?;
            let known = sylva_verify::views::NAMES;
            if species.is_empty() {
                println!("sylva views <plant>... draws these; `--only` picks some, and so does `--view` of `watch` and `compare`:\n");
                known.iter().for_each(|(name, about)| println!("  {name:10} {about}"));
                return Ok(());
            }
            if let Some(wrong) = only.iter().find(|o| known.iter().all(|k| k.0 != o.as_str())) {
                anyhow::bail!("there is no view `{wrong}`; there are {}", known.map(|k| k.0).join(", "));
            }
            std::fs::create_dir_all(&out)?;
            let renderer = SylvaRenderer::new_headless()?;
            for id in &species {
                let mut r = load_from_path_or_id(id)?;
                r.age = age.unwrap_or(r.age);
                set_state(&mut r, state)?;
                set_patch(&mut r, patch)?;
                set_look(&mut r, look.as_deref())?;
                let season = season.as_deref().map(parse_season).transpose()?.unwrap_or(r.season);
                let opts = MeshOptions::hero_with_tex(tex_res).without_lods();
                let asset = sylva_verify::generate_as(&r, seed.unwrap_or(r.default_seed), season, opts);
                let gpu = renderer.upload_asset(&asset);
                for shot in fixed(&asset, turn.to_radians(), light) {
                    if only.is_empty() || only.iter().any(|o| o == shot.name) {
                        let img = renderer.render_supersampled(&gpu, &shot.camera, size, size, 2, &shot.settings)?;
                        img.save(out.join(format!("{}_{}.png", folder_of(&r), shot.name)))?;
                    }
                }
            }
        }
        Cmd::New { name, from, display_name, out } => {
            let file = out.unwrap_or_else(|| PathBuf::from(format!("{name}.toml")));
            anyhow::ensure!(!file.exists(), "{} exists already", file.display());
            std::fs::write(&file, new::derive(&new::text_of(&from)?, &name, display_name.as_deref())?)?;
            let f = file.display();
            println!("Wrote {f}, a copy of {from} with its own id and seed.\n\nNext:");
            println!("  sylva watch {f}            draws it each time you save the file");
            println!("  sylva render --seeds {f}   four individuals side by side");
            println!("  sylva verify {f} --gates 4 looks for holes and loose pieces");
            println!("  sylva build {f} --gltf     exports it to out/{name}\n");
            println!("Start with [growth] height and crown_radius. [individuals], if there is one, holds the ranges that other seeds draw from:");
            println!("change both. The comments in the file explain the fields; `sylva guide plant` shows the whole way.");
        }
        Cmd::Watch { recipe, view, size, tex_res, seed, age, look, season, state, patch, out, once } => {
            anyhow::ensure!((128..=8192).contains(&tex_res) && tex_res.is_power_of_two(), "--tex-res must be a power of two in 128..=8192");
            anyhow::ensure!((64..=4096).contains(&size), "--size must be from 64 to 4096");
            let shot = watch::Shot { view, size, tex_res, seed, age, state, patch, look, season: season.as_deref().map(parse_season).transpose()? };
            watch::run(&recipe, &out.unwrap_or_else(|| recipe.with_extension("png")), &shot, once)?;
        }
        Cmd::Speed { species, tex_res, write, one } => {
            if one {
                speed::one(&load_from_path_or_id(species.first().map_or("", String::as_str))?, tex_res)?;
            } else {
                let all = || sylva_species::list_builtin_ids().into_iter().map(String::from).collect();
                speed::all(&if species.is_empty() { all() } else { species }, tex_res, write.as_deref())?;
            }
        }
        Cmd::Schema { out } => match out {
            Some(file) => std::fs::write(&file, schema_text()?).with_context(|| format!("cannot write {}", file.display()))?,
            None => print!("{}", schema_text()?),
        },
        Cmd::Guide { topic } => guide::print(topic.as_deref())?,
        Cmd::Scene { file, look, tex_res, out } => scene::run(&file, &out, look.as_deref(), tex_res)?,
        Cmd::Compare { recipe, photo, view, crop, part, fit, size, turn, light, tex_res, seed, age, look, season, state, out } => {
            anyhow::ensure!((128..=8192).contains(&tex_res) && tex_res.is_power_of_two(), "--tex-res must be a power of two in 128..=8192");
            anyhow::ensure!((64..=4096).contains(&size), "--size must be from 64 to 4096");
            let shot = watch::Shot { view, size, tex_res, seed, age, state, patch: None, look, season: season.as_deref().map(parse_season).transpose()? };
            let whole = pictures::Part::WHOLE;
            let how = pictures::Beside { shot: &shot, crop: crop.unwrap_or(whole), part: part.unwrap_or(whole), fit, turn, light: parse_light(&light)? };
            pictures::compare(&load_from_path_or_id(&recipe)?, &photo, &out, &how)?;
        }
        Cmd::Colour { picture, spots, white } => pictures::colours(&picture, &spots, white)?,
        Cmd::Recipe { species } => print!("{}", new::text_of(&species)?),
        Cmd::Looks { name: None } => {
            for (name, _) in sylva_core::LOOKS {
                println!("{name:14} {}", sylva_core::LookFile::find(name, None).map_err(anyhow::Error::msg)?.about);
            }
        }
        Cmd::Looks { name: Some(name) } => {
            let found = sylva_core::LOOKS.iter().find(|l| l.0 == name);
            print!("{}", found.with_context(|| format!("there is no look `{name}`; `sylva looks` lists them"))?.1);
        }
        Cmd::Shared { name: None } => {
            for (name, text) in sylva_core::shared::SHARED {
                println!("{name:16} {}", sylva_core::shared::about(text));
            }
        }
        Cmd::Shared { name: Some(name) } => {
            let found = sylva_core::shared::SHARED.iter().find(|s| s.0 == name);
            print!("{}", found.with_context(|| format!("there is no shared group `{name}`; `sylva shared` lists them"))?.1);
        }
        Cmd::Find { words, most } => {
            let found = new::find(&words);
            anyhow::ensure!(!found.is_empty(), "no recipe says all of that; try fewer words, or one part of a word, such as `pod`");
            for (id, about, line) in found.iter().take(most) {
                println!("{id}\n    {about}");
                if let Some(line) = line {
                    println!("    > {line}");
                }
            }
            if found.len() > most {
                println!("\nand {} more; `--most {}` shows them all", found.len() - most, found.len());
            }
        }
        Cmd::ListSpecies { family, json } => {
            let mut recipes = load_all_builtin()?;
            recipes.sort_by(|a, b| a.family.cmp(&b.family).then_with(|| a.id.cmp(&b.id)));
            if let Some(ref fam) = family {
                let fl = fam.to_ascii_lowercase();
                recipes.retain(|r| r.family.to_ascii_lowercase() == fl);
            }
            if json {
                let entries: Vec<serde_json::Value> = recipes
                    .iter()
                    .map(|r| {
                        serde_json::json!({
                            "id": r.id,
                            "family": r.family,
                            "display_name": r.display_name,
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&entries)?);
            } else {
                use std::io::Write;
                let mut out = std::io::stdout().lock();
                for r in recipes {
                    // Whoever reads this may have seen enough, as `head` has.
                    if writeln!(out, "{:<26} | {:<12} | {}", r.id, r.family, r.display_name).is_err() {
                        break;
                    }
                }
            }
        }
        Cmd::Build { species, seed, age, season, state, patch, target, tex_res, usdz, gltf, levels_only, ktx2, reference, no_impostor, force_impostor, plant_only, ue_external_refs, density, look, style, check, out } => {
            check_tex_res(tex_res)?;
            if no_impostor && force_impostor {
                anyhow::bail!("--no-impostor and --force-impostor are mutually exclusive");
            }
            let mut recipe = load_from_path_or_id(&species)?;
            set_state(&mut recipe, state)?;
            set_patch(&mut recipe, patch)?;
            set_look(&mut recipe, look.as_deref())?;
            let s = seed.unwrap_or(recipe.default_seed);
            let a = if let Some(raw_a) = age {
                let c = raw_a.clamp(sylva_core::AGE_MIN, sylva_core::AGE_MAX);
                if (c - raw_a).abs() > 1e-5 {
                    eprintln!("warning: --age {raw_a} clamped to {c} ([{:.2}..{:.2}])", sylva_core::AGE_MIN, sylva_core::AGE_MAX);
                }
                c
            } else {
                recipe.age
            };
            let sea = match season {
                Some(ref st) => parse_season(st)?,
                None => recipe.season,
            };
            let tgt = match target {
                Some(ref ts) => parse_target(ts)?,
                None => recipe.target,
            };
            let tgt_name = tgt.as_str();
            if let Some(d) = density {
                let c = d.clamp(sylva_core::CANOPY_DENSITY_MIN, sylva_core::CANOPY_DENSITY_MAX);
                if (c - d).abs() > 1e-5 {
                    eprintln!("warning: --density {d} clamped to {c} ([{:.2}..{:.2}])", sylva_core::CANOPY_DENSITY_MIN, sylva_core::CANOPY_DENSITY_MAX);
                }
                recipe.foliage.canopy_density = c;
            }
            if let Some(ref st) = style {
                recipe.style = match st.to_ascii_lowercase().as_str() {
                    "nanite_realistic" | "realistic" => sylva_core::StyleProfile::NaniteRealistic,
                    "realtime_cards" | "cards" => sylva_core::StyleProfile::RealtimeCards,
                    "stylized_painterly" | "painterly" => sylva_core::StyleProfile::StylizedPainterly,
                    "toon" => sylva_core::StyleProfile::Toon,
                    "low_poly" | "lowpoly" => sylva_core::StyleProfile::LowPoly,
                    "voxel" => sylva_core::StyleProfile::Voxel,
                    other => anyhow::bail!("Unknown style '{other}' (expected nanite_realistic, realtime_cards, stylized_painterly, toon, low_poly, or voxel)"),
                };
            }
            recipe.age = a;
            recipe.season = sea;
            recipe.target = tgt;
            if plant_only && tgt == TargetProfile::Lod {
                anyhow::bail!("--plant-only leaves out the detail levels that the target `lod` consists of");
            }
            let impostor = if no_impostor || plant_only { Some(false) } else { force_impostor.then_some(true) };
            let asset = if plant_only {
                generate_with(&recipe, s, recipe.age, recipe.season, MeshOptions { impostor, lods: false, ..MeshOptions::hero_with_tex(tex_res) })
            } else {
                generate_export(&recipe, s, tex_res, impostor)
            };
            let out_dir = out.unwrap_or_else(|| PathBuf::from("out").join(folder_of(&recipe)));
            let (rep, spent) = export::write(&asset, &recipe, &export::Order { target: tgt, usdz, gltf: gltf || levels_only, ktx2, levels_only, impostor, ue_external_refs }, &out_dir)?;
            for p in rep.files.iter().filter(|p| p.extension().is_some_and(|e| e == "gltf")) {
                println!("wrote {}", p.display());
            }
            if ktx2 {
                println!("wrote compressed textures to {}", out_dir.join("textures/ktx2").display());
            }
            println!(
                "Built {} (seed {}, target={}, tex={}px) -> {} | eff={:.2}M tris | uniq={}K tris | protos={} | bones={} | inst={} | gen={:.1}ms | usd={:.1}ms | size={:.2}MB",
                asset.species_id,
                s,
                tgt_name,
                asset.textures.bark_albedo.width,
                rep.root_usda.display(),
                asset.effective_triangles() as f32 / 1_000_000.0,
                (asset.unique_triangles() + 500) / 1000,
                asset.prototypes.len(),
                asset.graph.skeleton.len(),
                asset.organs().len(),
                asset.timings.total,
                spent.usd,
                rep.bytes_total as f32 / 1_048_576.0
            );
            if reference {
                reference::write(&asset, &out_dir)?;
            }
            if check {
                let bin = if std::path::Path::new("/usr/bin/usdchecker").exists() {
                    "/usr/bin/usdchecker"
                } else if std::path::Path::new("/opt/homebrew/bin/usdchecker").exists() {
                    "/opt/homebrew/bin/usdchecker"
                } else {
                    "usdchecker"
                };
                let status = std::process::Command::new(bin).arg(&rep.root_usda).status()?;
                if !status.success() {
                    anyhow::bail!("usdchecker failed for {}", rep.root_usda.display());
                }
                if let Some(ref up) = rep.usdz_path {
                    let st_z = std::process::Command::new(bin).arg(up).status()?;
                    if !st_z.success() {
                        anyhow::bail!("usdchecker failed for {}", up.display());
                    }
                }
            }
        }
        Cmd::Pack { pack, out, options } => {
            check_tex_res(options.tex_res)?;
            let name = std::path::Path::new(&pack).file_stem().unwrap_or_default();
            let done = pack::run(&pack, &out.unwrap_or_else(|| PathBuf::from("out/packs").join(name)), &options, &pack::program()?)?;
            anyhow::ensure!(done.failed.is_empty(), "{} not built: {}", done.failed.len(), done.failed.join(", "));
        }
        Cmd::Render { plant, species, all, seed, age, season, state, patch, density, look, style, tex_res, seasons, seeds, diag, lods, gallery, out } => {
            check_tex_res(tex_res)?;
            let species = species.or(plant);
            let apply_render_overrides = |r: &mut SpeciesRecipe| -> Result<()> {
                if let Some(a) = age {
                    let c = a.clamp(sylva_core::AGE_MIN, sylva_core::AGE_MAX);
                    if (c - a).abs() > 1e-5 {
                        eprintln!("warning: --age {a} clamped to {c} ([{:.2}..{:.2}])", sylva_core::AGE_MIN, sylva_core::AGE_MAX);
                    }
                    r.age = c;
                }
                if let Some(ref st) = season { r.season = parse_season(st)?; }
                set_state(r, state)?;
                set_patch(r, patch)?;
                set_look(r, look.as_deref())?;
                if let Some(d) = density {
                    let c = d.clamp(sylva_core::CANOPY_DENSITY_MIN, sylva_core::CANOPY_DENSITY_MAX);
                    if (c - d).abs() > 1e-5 {
                        eprintln!("warning: --density {d} clamped to {c} ([{:.2}..{:.2}])", sylva_core::CANOPY_DENSITY_MIN, sylva_core::CANOPY_DENSITY_MAX);
                    }
                    r.foliage.canopy_density = c;
                }
                if let Some(ref st) = style {
                    r.style = match st.to_ascii_lowercase().as_str() {
                        "nanite_realistic" | "realistic" => sylva_core::StyleProfile::NaniteRealistic,
                        "realtime_cards" | "cards" => sylva_core::StyleProfile::RealtimeCards,
                        "stylized_painterly" | "painterly" => sylva_core::StyleProfile::StylizedPainterly,
                        "toon" => sylva_core::StyleProfile::Toon,
                        "low_poly" | "lowpoly" => sylva_core::StyleProfile::LowPoly,
                        "voxel" => sylva_core::StyleProfile::Voxel,
                        other => anyhow::bail!("Unknown style '{other}' (expected nanite_realistic, realtime_cards, stylized_painterly, toon, low_poly, or voxel)"),
                    };
                }
                Ok(())
            };
            let mode_count = usize::from(gallery)
                + usize::from(all)
                + usize::from(species.is_some())
                + usize::from(seasons.is_some())
                + usize::from(seeds.is_some())
                + usize::from(diag.is_some())
                + usize::from(lods.is_some());
            if mode_count > 1 {
                anyhow::bail!("Conflicting render flags: pass only one of <SPECIES>, --all, --seasons, --seeds, --diag, --lods, or --gallery");
            }
            std::fs::create_dir_all(&out)?;
            let renderer = SylvaRenderer::new_headless()?;

            if gallery {
                let capped = tex_res.min(1024);
                if tex_res > 1024 {
                    eprintln!("Note: capping --tex-res {tex_res} -> {capped} for headless gallery render.");
                }
                let mut assets = Vec::new();
                for &id in GALLERY_SPECIES {
                    let mut r = load_builtin(id)?;
                    apply_render_overrides(&mut r)?;
                    assets.push(generate_hero(&r, r.default_seed, r.age, r.season, capped));
                }
                let img = render_ecosystem_gallery(&renderer, &assets)?;
                let p = out.join("ecosystem_gallery.png");
                img.save(&p)?;
                println!("Saved {}", p.display());
            } else if let Some(sp) = diag {
                let capped = tex_res.min(1024);
                if tex_res > 1024 {
                    eprintln!("Note: capping --tex-res {tex_res} -> {capped} for headless diag render.");
                }
                let mut recipe = load_from_path_or_id(&sp)?;
                apply_render_overrides(&mut recipe)?;
                let s = seed.unwrap_or(recipe.default_seed);
                let asset = generate_hero(&recipe, s, recipe.age, recipe.season, capped);
                let img = render_diagnostic_sheet(&renderer, &asset)?;
                let p = out.join(format!("{}_diag.png", recipe.id));
                img.save(&p)?;
                println!("Saved {}", p.display());
            } else if let Some(sp) = lods {
                let capped = tex_res.min(1024);
                if tex_res > 1024 {
                    eprintln!("Note: capping --tex-res {tex_res} -> {capped} for headless lods render.");
                }
                let mut recipe = load_from_path_or_id(&sp)?;
                apply_render_overrides(&mut recipe)?;
                let s = seed.unwrap_or(recipe.default_seed);
                let asset = generate_hero(&recipe, s, recipe.age, recipe.season, capped);
                let img = render_lod_strip(&renderer, &asset)?;
                let p = out.join(format!("{}_lods.png", recipe.id));
                img.save(&p)?;
                println!("Saved {}", p.display());
            } else if let Some(sp) = seasons {
                let mut recipe = load_from_path_or_id(&sp)?;
                apply_render_overrides(&mut recipe)?;
                let s = seed.unwrap_or(recipe.default_seed);
                let img = render_season_strip(&renderer, &recipe, s)?;
                let p = out.join(format!("{}_seasons.png", recipe.id));
                img.save(&p)?;
                println!("Saved {}", p.display());
            } else if let Some(sp) = seeds {
                let mut recipe = load_from_path_or_id(&sp)?;
                apply_render_overrides(&mut recipe)?;
                let base = seed.unwrap_or(recipe.default_seed);
                let seed_list = [base, base + 17, base + 101, base + 773];
                let img = render_seed_strip(&renderer, &recipe, &seed_list)?;
                let p = out.join(format!("{}_seeds.png", recipe.id));
                img.save(&p)?;
                println!("Saved {}", p.display());
            } else if all {
                for mut recipe in load_all_builtin()? {
                    apply_render_overrides(&mut recipe)?;
                    let s = seed.unwrap_or(recipe.default_seed);
                    let asset = generate_with(&recipe, s, recipe.age, recipe.season, MeshOptions::hero_with_tex(tex_res).without_lods());
                    let img = render_contact_sheet(&renderer, &asset)?;
                    let p = out.join(format!("{}_sheet.png", recipe.id));
                    img.save(&p)?;
                    println!(
                        "Saved {} (eff={:.2}M tris, gen={:.1}ms)",
                        p.display(),
                        asset.effective_triangles() as f32 / 1_000_000.0,
                        asset.timings.total
                    );
                }
            } else if let Some(sp) = species {
                let mut recipe = load_from_path_or_id(&sp)?;
                apply_render_overrides(&mut recipe)?;
                let s = seed.unwrap_or(recipe.default_seed);
                // The sheet shows no detail levels, and they take most of the time.
                let asset = generate_with(&recipe, s, recipe.age, recipe.season, MeshOptions::hero_with_tex(tex_res).without_lods());
                let img = render_contact_sheet(&renderer, &asset)?;
                let p = out.join(format!("{}_sheet.png", recipe.id));
                img.save(&p)?;
                println!("Saved {}", p.display());
                warn_unread(&recipe);
            } else {
                anyhow::bail!("Name a species or a recipe file, or use --all, --diag <id>, --lods <id>, --seasons <id>, --seeds <id>, or --gallery");
            }
        }
        Cmd::Bench { species, export, no_lods } => {
            let generate = |r: &SpeciesRecipe| {
                let opts = MeshOptions::hero_with_tex(512);
                generate_with(r, r.default_seed, r.age, r.season, if no_lods { opts.without_lods() } else { opts })
            };
            println!("=== Sylva Benchmark Suite (cached 512px preview textures) ===");
            let recipes = if species.is_empty() {
                load_all_builtin()?
            } else {
                species.iter().map(|s| load_from_path_or_id(s)).collect::<Result<Vec<_>, _>>()?
            };
            let mut all_ok = true;
            for r in &recipes {
                // Warmup (primes texture cache so bench measures pure geometry + assembly speed!)
                let _ = generate(r);
                let a = generate(r);
                let usd_ms = if export {
                    let tmp = std::env::temp_dir().join(format!("sylva_bench_{}", r.id));
                    let _ = std::fs::remove_dir_all(&tmp);
                    let t = Instant::now();
                    export_asset_with_options(
                        &a,
                        r,
                        &tmp,
                        ExportOptions {
                            target: TargetProfile::Ue57,
                            write_usdz: false,
                            include_impostor: sylva_core::impostor_recommended(r, a.drawn_height()),
                            ue_external_refs: false,
                        },
                    )?;
                    let elapsed = t.elapsed().as_secs_f32() * 1000.0;
                    let _ = std::fs::remove_dir_all(&tmp);
                    elapsed
                } else {
                    0.0
                };
                let single_pool = rayon::ThreadPoolBuilder::new().num_threads(1).build()?;
                let a_single = single_pool.install(|| generate(r));
                let eq_mesh = |m: &sylva_core::MeshData, n: &sylva_core::MeshData| -> bool {
                    m.positions.len() == n.positions.len()
                        && m.normals.len() == n.normals.len()
                        && m.uvs.len() == n.uvs.len()
                        && m.colors.len() == n.colors.len()
                        && m.wind_weights.len() == n.wind_weights.len()
                        && m.mat_ids == n.mat_ids
                        && m.bone_ids == n.bone_ids
                        && m.indices == n.indices
                        && m.positions
                            .iter()
                            .zip(n.positions.iter())
                            .all(|(p, q)| p.x.to_bits() == q.x.to_bits() && p.y.to_bits() == q.y.to_bits() && p.z.to_bits() == q.z.to_bits())
                        && m.normals
                            .iter()
                            .zip(n.normals.iter())
                            .all(|(p, q)| p.x.to_bits() == q.x.to_bits() && p.y.to_bits() == q.y.to_bits() && p.z.to_bits() == q.z.to_bits())
                        && m.uvs
                            .iter()
                            .zip(n.uvs.iter())
                            .all(|(p, q)| p.x.to_bits() == q.x.to_bits() && p.y.to_bits() == q.y.to_bits())
                        && m.colors
                            .iter()
                            .zip(n.colors.iter())
                            .all(|(p, q)| p.x.to_bits() == q.x.to_bits() && p.y.to_bits() == q.y.to_bits() && p.z.to_bits() == q.z.to_bits())
                        && m.wind_weights
                            .iter()
                            .zip(n.wind_weights.iter())
                            .all(|(p, q)| p.to_bits() == q.to_bits())
                };
                let oa = a.organs();
                let ob = a_single.organs();
                let org_det_ok = oa.len() == ob.len()
                    && oa.lineage == ob.lineage
                    && oa.proto_id == ob.proto_id
                    && oa.host_branch == ob.host_branch
                    && oa.bone_id == ob.bone_id
                    && oa.host_t.iter().zip(ob.host_t.iter()).all(|(p, q)| p.to_bits() == q.to_bits())
                    && oa.position.iter().zip(ob.position.iter()).all(|(p, q)| p.x.to_bits() == q.x.to_bits() && p.y.to_bits() == q.y.to_bits() && p.z.to_bits() == q.z.to_bits())
                    && oa.orientation.iter().zip(ob.orientation.iter()).all(|(p, q)| p.x.to_bits() == q.x.to_bits() && p.y.to_bits() == q.y.to_bits() && p.z.to_bits() == q.z.to_bits() && p.w.to_bits() == q.w.to_bits())
                    && oa.scale.iter().zip(ob.scale.iter()).all(|(p, q)| p.x.to_bits() == q.x.to_bits() && p.y.to_bits() == q.y.to_bits() && p.z.to_bits() == q.z.to_bits())
                    && oa.age.iter().zip(ob.age.iter()).all(|(p, q)| p.to_bits() == q.to_bits())
                    && oa.seasonal_tint.iter().zip(ob.seasonal_tint.iter()).all(|(p, q)| p.to_bits() == q.to_bits())
                    && oa.wind_phase.iter().zip(ob.wind_phase.iter()).all(|(p, q)| p.to_bits() == q.to_bits())
                    && oa.occlusion_rank.iter().zip(ob.occlusion_rank.iter()).all(|(p, q)| p.to_bits() == q.to_bits());
                let det_ok = eq_mesh(&a.skeleton_mesh, &a_single.skeleton_mesh)
                    && a.prototypes.len() == a_single.prototypes.len()
                    && a.prototypes.iter().zip(a_single.prototypes.iter()).all(|(p, q)| {
                        eq_mesh(&p.wood, &q.wood)
                            && eq_mesh(&p.foliage, &q.foliage)
                            && eq_mesh(&p.accent, &q.accent)
                    })
                    && org_det_ok
                    && match (&a.lods, &a_single.lods) {
                        (Some(p), Some(q)) => {
                            let img = |x: &Option<sylva_core::ImageBuf>, y: &Option<sylva_core::ImageBuf>| {
                                x.as_ref().map(|i| &i.data) == y.as_ref().map(|i| &i.data)
                            };
                            p.levels.len() == q.levels.len()
                                && p.levels.iter().zip(&q.levels).all(|(x, y)| eq_mesh(&x.mesh, &y.mesh))
                                && img(&p.impostor_atlas, &q.impostor_atlas)
                                && img(&p.impostor_depth, &q.impostor_depth)
                                && img(&p.impostor_normal_os, &q.impostor_normal_os)
                                && img(&p.lod_card_albedo, &q.lod_card_albedo)
                        }
                        (None, None) => true,
                        _ => false,
                    };
                if !det_ok {
                    all_ok = false;
                }
                println!(
                    "{:<20} | gen={:6.2}ms (grow {:5.2} bark {:5.2} proto {:5.2} tex {:5.2}) | lods={:6.1}ms | usd={:6.2}ms | det={}",
                    r.id,
                    a.timings.total,
                    a.timings.growth,
                    a.timings.bark_mesh,
                    a.timings.prototypes,
                    a.timings.textures,
                    a.timings.lods,
                    usd_ms,
                    if det_ok { "PASS" } else { "FAIL" }
                );
                let n = a.nanite_cost();
                println!(
                    "    nanite       stored {:>5}K tris ({}K trunk + {} parts, largest {:.1}K) | {:>5} instances | {} bones | {:.2} verts/tri | {:.1}M if every part were drawn in full",
                    n.stored_triangles / 1000, n.trunk_triangles / 1000, n.parts, n.largest_part_triangles as f32 / 1000.0,
                    n.instances, n.bones, n.vertices_per_triangle, n.placed_triangles as f32 / 1e6
                );
                if let Some(t) = a.traditional_cost(true) {
                    let levels: Vec<String> = t.levels.iter().map(|l| format!("{} {:.1}K/{}", l.name, l.triangles as f32 / 1000.0, l.materials)).collect();
                    println!("    traditional  {} (triangles/draw calls) | {:.0} MB of maps", levels.join(" | "), t.texture_mb);
                }
            }
            if !all_ok {
                anyhow::bail!("Benchmark FAILED: output is not repeatable");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Engines light two-sided leaves by winding, so winding and normals have to agree.
    #[test]
    fn winding_agrees_with_normals() {
        use rayon::prelude::*;
        let bad: Vec<String> = sylva_species::load_kinds()
            .unwrap()
            .into_par_iter()
            .flat_map_iter(|r| {
                let a = sylva_mesh::plant(&r, r.default_seed, r.age, r.season, MeshOptions::hero_with_tex(64).without_lods());
                let mut parts = vec![("bark", a.skeleton_mesh.clone())];
                for (kind, f) in [("wood", 0), ("foliage", 1), ("accent", 2)] {
                    let mut all = sylva_core::MeshData::default();
                    for p in &a.prototypes {
                        all.append([&p.wood, &p.foliage, &p.accent][f]);
                    }
                    parts.push((kind, all));
                }
                parts.into_iter().filter_map(move |(name, m)| {
                    let (wrong, total) = (sylva_verify::geometry::inverted(&m), m.indices.len() / 3);
                    (wrong * 100 > total).then(|| format!("{} {name}: {wrong}/{total}", r.id))
                })
            })
            .collect();
        assert!(bad.is_empty(), "winding contradicts normals:\n{}", bad.join("\n"));
    }
}

#[cfg(test)]
mod schema_tests {
    #[test]
    fn the_schema_in_docs_is_todays() {
        assert!(include_str!("../../../docs/recipe.schema.json") == super::schema_text().unwrap(), "run: sylva schema --out docs/recipe.schema.json");
    }
}
