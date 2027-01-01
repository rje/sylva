//! `sylva pack`: a set of plants from one file, with hints for scattering tools. Builds only what changed.

use crate::export::{Order, write};
use crate::{new, watch};
use anyhow::{Context, Result, bail, ensure};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;
use sylva_core::{AGE_MAX, AGE_MIN, PlantState, Season, SpeciesRecipe, TargetProfile};
use sylva_verify::inputs::hex;

/// Version of `pack.json`; docs/05-delivery-contract.md, section 15, says what it promises.
const SCHEMA_VERSION: &str = "1.0";

const BUILTIN_PACKS: &[(&str, &str)] = &[
    ("temperate", include_str!("../../../packs/temperate.toml")),
    ("boreal", include_str!("../../../packs/boreal.toml")),
    ("dry", include_str!("../../../packs/dry.toml")),
    ("tropical", include_str!("../../../packs/tropical.toml")),
    ("wetland", include_str!("../../../packs/wetland.toml")),
    ("garden", include_str!("../../../packs/garden.toml")),
    ("fantasy", include_str!("../../../packs/fantasy.toml")),
];

#[derive(clap::Args, Clone, Debug)]
pub struct Options {
    /// Bark texture resolution, as in `sylva build`.
    #[arg(long, default_value_t = 2048)]
    pub tex_res: u32,
    /// Also write glTF.
    #[arg(long)]
    pub gltf: bool,
    /// Only glTF with the detail levels and its pictures: no full plant, no OpenUSD. Much smaller.
    #[arg(long, conflicts_with_all = ["usdz", "reference"])]
    pub levels_only: bool,
    /// Also write block-compressed textures.
    #[arg(long)]
    pub ktx2: bool,
    /// Also write a `.usdz` of each plant.
    #[arg(long)]
    pub usdz: bool,
    /// Also write pictures with their camera and light, for `engines/*` import tests.
    #[arg(long)]
    pub reference: bool,
    /// `standard`, `lod` or `ue5.7`. Defaults to each recipe's `target`.
    #[arg(long, value_parser = crate::parse_target)]
    pub target: Option<TargetProfile>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Layer {
    Canopy,
    Shrub,
    Ground,
}

/// A pack file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pack {
    title: String,
    /// For every plant that names none. Without it each recipe's own.
    season: Option<Season>,
    /// One art style for all of them: the name of a look, or a look file as seen from the pack file.
    look: Option<String>,
    plants: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    /// Built-in id, or a recipe file as seen from the pack file.
    species: String,
    ages: Option<Vec<f32>>,
    seeds: Option<Vec<u64>>,
    /// In place of `seeds`: this many, counted up from the recipe's own.
    variants: Option<u64>,
    season: Option<Season>,
    /// `living`, `dead`, `stump`, `felled`, `snowy`: one plant of each for every age and seed.
    states: Option<Vec<PlantState>>,
    /// Metres: squares of ground cover in place of single plants, one for every seed. They fit beside each other in any order.
    patch: Option<f32>,
    layer: Option<Layer>,
    density_per_ha: Option<f64>,
    density_per_100m2: Option<f64>,
    spacing_m: Option<[f64; 2]>,
    habitat: Option<String>,
}

/// `pack.json`.
#[derive(Serialize, Deserialize)]
struct Listing {
    schema_version: String,
    title: String,
    /// Every plant of the pack is there. False while it is being built and after a failure.
    complete: bool,
    plants: Vec<Plant>,
    failed: Vec<Failed>,
}

#[derive(Serialize, Deserialize)]
struct Plant {
    species_id: String,
    display_name: String,
    family: String,
    layer: Option<Layer>,
    density_per_ha: Option<f64>,
    spacing_m: Option<[f64; 2]>,
    habitat: Option<String>,
    variants: Vec<Variant>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Variant {
    folder: String,
    seed: u64,
    age: f32,
    season: Season,
    #[serde(default)]
    state: PlantState,
    /// Side of the square, for ground cover.
    #[serde(default)]
    patch_size_m: Option<f32>,
    #[serde(flatten)]
    size: Size,
    bytes: u64,
    /// Of everything that decides what the files hold.
    made_from: String,
    files: Vec<File>,
}

/// Taken over from the plant's manifest.
#[derive(Clone, Serialize, Deserialize)]
struct Size {
    height_m: f32,
    crown_radius_m: f32,
    bounds_min: [f32; 3],
    bounds_max: [f32; 3],
}

#[derive(Clone, Serialize, Deserialize)]
struct File {
    path: String,
    bytes: u64,
    sha256: String,
}

#[derive(Serialize, Deserialize)]
struct Failed {
    folder: String,
    why: String,
}

/// One folder to fill.
struct Job {
    /// Its place in `Listing::plants`.
    plant: usize,
    folder: String,
    seed: u64,
    /// With the age, season and target of this job.
    recipe: SpeciesRecipe,
    made_from: String,
}

/// What a run did, by folder.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub built: Vec<String>,
    pub kept: Vec<String>,
    pub failed: Vec<String>,
    /// Plants on disk that the pack no longer asks for.
    pub left_over: Vec<String>,
}

/// This program. Any change to its code or to what is built into it gives another answer.
pub fn program() -> Result<String> {
    Ok(hex(&std::fs::read(std::env::current_exe()?).context("cannot read the running program")?))
}

fn is_file_name(name: &str) -> bool {
    name.ends_with(".toml")
}

/// The text of a pack, and the folder its recipe files are looked up in.
fn text_of(pack: &str) -> Result<(String, PathBuf)> {
    if is_file_name(pack) {
        let text = std::fs::read_to_string(pack).with_context(|| format!("cannot read {pack}"))?;
        return Ok((text, Path::new(pack).parent().unwrap_or(Path::new("")).to_path_buf()));
    }
    let Some((_, text)) = BUILTIN_PACKS.iter().find(|(name, _)| *name == pack) else {
        let names: Vec<_> = BUILTIN_PACKS.iter().map(|(name, _)| *name).collect();
        bail!("no built-in pack is called '{pack}'; there are {}. The name of a pack file ends in .toml", names.join(", "));
    };
    Ok((text.to_string(), PathBuf::new()))
}

impl Entry {
    fn recipe(&self, home: &Path) -> Result<(String, SpeciesRecipe)> {
        let file = home.join(&self.species);
        let text = if is_file_name(&self.species) {
            std::fs::read_to_string(&file).with_context(|| format!("cannot read {}", file.display()))?
        } else {
            let found = sylva_species::BUILTIN_RECIPES.iter().find(|(id, _)| *id == self.species);
            found.context("no built-in species has this name; `sylva list-species` shows them. The name of a recipe file ends in .toml")?.1.to_string()
        };
        let recipe = SpeciesRecipe::from_toml_in(&text, file.parent())?;
        ensure!(new::is_good_id(&recipe.id), "the recipe's id '{}' cannot name a folder: use small letters, digits and _", recipe.id);
        Ok((text, recipe))
    }

    fn seeds(&self, recipe: &SpeciesRecipe) -> Result<Vec<u64>> {
        let seeds = match (&self.seeds, self.variants) {
            (Some(_), Some(_)) => bail!("give `seeds` or `variants`, not both"),
            (Some(seeds), None) => seeds.clone(),
            (None, n) => (0..n.unwrap_or(1)).map(|i| recipe.default_seed.wrapping_add(i)).collect(),
        };
        ensure!(!seeds.is_empty(), "`seeds` or `variants` asks for no plant");
        Ok(seeds)
    }

    fn ages(&self, recipe: &SpeciesRecipe) -> Result<Vec<f32>> {
        let ages = self.ages.clone().unwrap_or_else(|| vec![recipe.age]);
        ensure!(!ages.is_empty(), "`ages` is empty");
        if let Some(wrong) = ages.iter().find(|a| !(AGE_MIN..=AGE_MAX).contains(*a)) {
            bail!("age {wrong} is outside {AGE_MIN} to {AGE_MAX}");
        }
        Ok(ages)
    }

    /// The recipe in each state asked for.
    fn states(&self, recipe: SpeciesRecipe) -> Result<Vec<SpeciesRecipe>> {
        let recipe = match self.patch {
            Some(metres) => recipe.as_patch(metres).map_err(anyhow::Error::msg)?,
            None => recipe,
        };
        let states = self.states.clone().unwrap_or_else(|| vec![recipe.state]);
        ensure!(!states.is_empty(), "`states` is empty");
        states.into_iter().map(|s| recipe.clone().in_state(s).map_err(anyhow::Error::msg)).collect()
    }

    fn density_per_ha(&self) -> Result<Option<f64>> {
        ensure!(self.density_per_ha.is_none() || self.density_per_100m2.is_none(), "give `density_per_ha` or `density_per_100m2`, not both");
        let density = self.density_per_ha.or(self.density_per_100m2.map(|d| d * 100.0));
        ensure!(density.is_none_or(|d| d > 0.0 && d.is_finite()), "the density must be above 0");
        Ok(density)
    }

    fn spacing_m(&self) -> Result<Option<[f64; 2]>> {
        ensure!(self.spacing_m.is_none_or(|[near, far]| 0.0 < near && near <= far && far.is_finite()), "`spacing_m` must be [least, most], above 0");
        Ok(self.spacing_m)
    }
}

/// Reads a pack completely, so that a mistake shows before anything is built.
fn plan(pack: &str, options: &Options, program: &str) -> Result<(Listing, Vec<Job>)> {
    let (text, home) = text_of(pack)?;
    let asked: Pack = toml::from_str(&text).with_context(|| format!("{pack} is not a pack"))?;
    ensure!(!asked.plants.is_empty(), "{pack} lists no plants");
    let look = asked.look.as_ref().map(|l| sylva_core::LookFile::find(l, Some(&home))).transpose().map_err(anyhow::Error::msg)?;
    let (mut plants, mut jobs, mut folders) = (Vec::new(), Vec::new(), HashSet::new());
    for (plant, entry) in asked.plants.iter().enumerate() {
        let mut read = || -> Result<()> {
            let (text, mut recipe) = entry.recipe(&home)?;
            recipe.season = entry.season.or(asked.season).unwrap_or(recipe.season);
            recipe.target = options.target.unwrap_or(recipe.target);
            if let Some(look) = &look {
                recipe = recipe.with_look(look.clone());
            }
            for recipe in entry.states(recipe.clone())? {
                for age in entry.ages(&recipe)? {
                    for seed in entry.seeds(&recipe)? {
                        let season = recipe.state.season(recipe.season).as_str();
                        let state = if recipe.state == PlantState::Living { String::new() } else { format!("_{}", recipe.state.as_str()) };
                        let state = match &recipe.patch {
                            Some(p) => format!("{state}_patch{:.0}cm", p.size * 100.0),
                            None => state,
                        };
                        let folder = format!("{}_seed{seed}_age{:03.0}_{season}{state}", recipe.id, age * 100.0);
                        ensure!(folders.insert(folder.clone()), "{folder} is in the pack twice");
                        let made_from = hex(format!("{program}\n{options:?}\n{seed}\n{age:?}\n{season}{state}\n{text}{}", recipe.look().map_or(String::new(), |l| format!("\n{l:?}"))).as_bytes());
                        jobs.push(Job { plant, folder, seed, recipe: SpeciesRecipe { age, ..recipe.clone() }, made_from });
                    }
                }
            }
            plants.push(Plant {
                species_id: recipe.id,
                display_name: recipe.display_name,
                family: recipe.family,
                layer: entry.layer,
                density_per_ha: entry.density_per_ha()?,
                spacing_m: entry.spacing_m()?,
                habitat: entry.habitat.clone(),
                variants: Vec::new(),
            });
            Ok(())
        };
        read().with_context(|| format!("{pack}, plant {} ({})", plant + 1, entry.species))?;
    }
    Ok((Listing { schema_version: SCHEMA_VERSION.into(), title: asked.title, complete: false, plants, failed: Vec::new() }, jobs))
}

impl Variant {
    /// The files are all there and hold what was written.
    fn is_intact(&self, out: &Path) -> bool {
        self.files.par_iter().all(|f| {
            let path = out.join(&self.folder).join(&f.path);
            path.metadata().is_ok_and(|m| m.len() == f.bytes) && std::fs::read(&path).is_ok_and(|b| hex(&b) == f.sha256)
        })
    }
}

impl Listing {
    fn save(&self, out: &Path) -> Result<()> {
        // An interrupted run must not leave half a list.
        let part = out.join("pack.json.part");
        std::fs::write(&part, serde_json::to_string_pretty(self)? + "\n")?;
        Ok(std::fs::rename(part, out.join("pack.json"))?)
    }
}

/// Every file below `dir`, sorted.
fn files_in(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() { found.extend(files_in(&path)?) } else { found.push(path) }
    }
    found.sort();
    Ok(found)
}

/// Builds `job` beside its folder and then puts it in place, so that a failure leaves the older plant alone.
/// `ours`: an earlier run made that folder.
fn build(job: &Job, options: &Options, out: &Path, ours: bool) -> Result<Variant> {
    let (dir, part) = (out.join(&job.folder), out.join(".building"));
    ensure!(ours || !dir.exists() || dir.join("manifest.json").exists(), "{} is in the way: it is not a plant that Sylva made", dir.display());
    if part.exists() {
        std::fs::remove_dir_all(&part)?;
    }
    watch::caught(|| -> Result<()> {
        let r = &job.recipe;
        let asset = crate::generate_export(r, job.seed, options.tex_res, None);
        let order = Order { target: r.target, usdz: options.usdz, gltf: options.gltf || options.levels_only, ktx2: options.ktx2, levels_only: options.levels_only, impostor: None, ue_external_refs: false };
        write(&asset, r, &order, &part)?;
        if options.reference {
            crate::reference::write(&asset, &part)?;
        }
        Ok(())
    })??;
    let size: Size = serde_json::from_slice(&std::fs::read(part.join("manifest.json"))?)?;
    let files = files_in(&part)?.par_iter().map(|f| {
        let bytes = std::fs::read(f)?;
        let names: Vec<_> = f.strip_prefix(&part)?.iter().map(|n| n.to_string_lossy()).collect();
        Ok(File { path: names.join("/"), bytes: bytes.len() as u64, sha256: hex(&bytes) })
    }).collect::<Result<Vec<_>>>()?;
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::rename(&part, &dir)?;
    Ok(Variant {
        folder: job.folder.clone(),
        seed: job.seed,
        age: job.recipe.age,
        season: job.recipe.state.season(job.recipe.season),
        state: job.recipe.state,
        patch_size_m: job.recipe.patch.as_ref().map(|p| p.size),
        size,
        bytes: files.iter().map(|f| f.bytes).sum(),
        made_from: job.made_from.clone(),
        files,
    })
}

/// Folders in `out` that hold a plant and are not among `wanted`.
fn left_over(out: &Path, wanted: &[Job]) -> Result<Vec<String>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(out)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name != ".building" && entry.path().join("manifest.json").exists() && !wanted.iter().any(|j| j.folder == name) {
            found.push(name);
        }
    }
    found.sort();
    Ok(found)
}

/// Brings `out` in line with `pack`, a pack file or the name of a built-in one. `program` stands for the code that builds.
pub fn run(pack: &str, out: &Path, options: &Options, program: &str) -> Result<Outcome> {
    let (mut listing, jobs) = plan(pack, options, program)?;
    std::fs::create_dir_all(out)?;
    let file = out.join("pack.json");
    let mut known: HashMap<String, Variant> = HashMap::new();
    if file.exists() {
        match serde_json::from_slice::<Listing>(&std::fs::read(&file)?) {
            Ok(old) => known.extend(old.plants.into_iter().flat_map(|p| p.variants).map(|v| (v.folder.clone(), v))),
            Err(e) => eprintln!("warning: {} cannot be read, so everything is built again: {e}", file.display()),
        }
    }
    let mut done: Vec<Option<Variant>> = jobs.iter().map(|j| known.get(&j.folder).filter(|v| v.made_from == j.made_from && v.is_intact(out)).cloned()).collect();
    let mut outcome = Outcome { left_over: left_over(out, &jobs)?, ..Default::default() };
    outcome.kept = done.iter().flatten().map(|v| v.folder.clone()).collect();
    println!("{}: {} plants, {} of them up to date", listing.title, jobs.len(), outcome.kept.len());

    let mut save = |done: &[Option<Variant>], failed: Vec<Failed>| {
        for (i, plant) in listing.plants.iter_mut().enumerate() {
            plant.variants = jobs.iter().zip(done).filter(|(j, _)| j.plant == i).filter_map(|(_, v)| v.clone()).collect();
        }
        listing.complete = done.iter().all(Option::is_some);
        listing.failed = failed;
        listing.save(out)
    };
    // Also when nothing is built: the hints may have changed.
    save(&done, Vec::new())?;
    let mut failed = Vec::new();
    for i in 0..jobs.len() {
        if done[i].is_some() {
            continue;
        }
        let (job, start) = (&jobs[i], Instant::now());
        match build(job, options, out, known.contains_key(&job.folder)) {
            Ok(v) => {
                println!("built {:<52} {:>6.2} m {:>7.1} MB {:>6.1} s", v.folder, v.size.height_m, v.bytes as f64 / 1e6, start.elapsed().as_secs_f32());
                outcome.built.push(v.folder.clone());
                done[i] = Some(v);
                // After each plant, so that a stopped run goes on where it was.
                save(&done, Vec::new())?;
            }
            Err(e) => {
                eprintln!("FAILED {}: {e:#}", job.folder);
                outcome.failed.push(job.folder.clone());
                failed.push(Failed { folder: job.folder.clone(), why: format!("{e:#}") });
            }
        }
    }
    save(&done, failed)?;
    for folder in &outcome.left_over {
        println!("not in this pack, and not deleted: {}", out.join(folder).display());
    }
    let bytes: u64 = done.iter().flatten().map(|v| v.bytes).sum();
    println!("{} built, {} kept, {} failed; {:.1} MB, listed in {}", outcome.built.len(), outcome.kept.len(), outcome.failed.len(), bytes as f64 / 1e6, file.display());
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: Options = Options { tex_res: 128, gltf: false, levels_only: false, ktx2: false, usdz: false, reference: false, target: None };

    const POST: &str = r#"
        id = "ID"
        display_name = "Post"
        family = "deadwood"
        solver = "deadwood"
        default_seed = 7
        [growth]
        height = 1.0
        crown_radius = 0.1
        trunk_radius = 0.05
        [lod]
        impostor = "never"
        [bark]
        base_color = [0.3, 0.3, 0.3]
        crevice_color = [0.1, 0.1, 0.1]
        upper_color = [0.3, 0.3, 0.3]
        roughness = 0.9
        [foliage]
        leaf_length = 0.1
        leaf_width = 0.05
        deciduous = false
        summer_color = [0.2, 0.2, 0.2]
        spring_color = [0.2, 0.2, 0.2]
        autumn_color = [0.2, 0.2, 0.2]
        sss_color = [0.2, 0.2, 0.2]
        roughness = 0.5
        [nodes]
        line = { op = "line", length = 1 , rise = 90 }
        out = { op = "sweep", line = "@line", radius = "0.05 * (1 - 0.2 * t)", sides = 6, rings = 4 }"#;

    /// An empty folder of its own for each test.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sylva_pack_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A pack of two recipes that build in seconds.
    fn small_pack(dir: &Path, seeds: &str) -> String {
        for id in ["post", "stake"] {
            std::fs::write(dir.join(format!("{id}.toml")), POST.replace("ID", id)).unwrap();
        }
        write_pack(dir, &format!("title = \"t\"\n[[plants]]\nspecies = \"post.toml\"\nseeds = {seeds}\n[[plants]]\nspecies = \"stake.toml\"\ndensity_per_100m2 = 3"))
    }

    fn write_pack(dir: &Path, text: &str) -> String {
        let file = dir.join("p.toml");
        std::fs::write(&file, text).unwrap();
        file.to_str().unwrap().to_string()
    }

    fn listing(out: &Path) -> Listing {
        serde_json::from_slice(&std::fs::read(out.join("pack.json")).unwrap()).unwrap()
    }

    fn folders(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| format!("{n}_age100_summer")).collect()
    }

    #[test]
    fn a_pack_file_says_what_to_build() {
        let dir = folder("read");
        let pack = write_pack(&dir, r#"
            title = "t"
            season = "autumn"
            [[plants]]
            species = "silver_birch"
            ages = [0.4, 1.0]
            variants = 2
            layer = "canopy"
            density_per_ha = 40
            spacing_m = [3, 8.5]
            habitat = "here"
            [[plants]]
            species = "sword_fern"
            seeds = [5]
            season = "winter"
            density_per_100m2 = 1.5"#);
        let (listing, jobs) = plan(&pack, &SMALL, "").unwrap();
        let names: Vec<_> = jobs.iter().map(|j| j.folder.as_str()).collect();
        assert_eq!(names, ["silver_birch_seed7713_age040_autumn", "silver_birch_seed7714_age040_autumn", "silver_birch_seed7713_age100_autumn", "silver_birch_seed7714_age100_autumn", "sword_fern_seed5_age100_winter"]);
        assert_eq!((jobs[0].recipe.age, jobs[0].recipe.season), (0.4, Season::Autumn));
        let birch = &listing.plants[0];
        assert_eq!((birch.layer, birch.density_per_ha, birch.spacing_m, birch.habitat.as_deref()), (Some(Layer::Canopy), Some(40.0), Some([3.0, 8.5]), Some("here")));
        assert_eq!(listing.plants[1].density_per_ha, Some(150.0));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn mistakes_in_a_pack_file_are_named() {
        let dir = folder("wrong");
        std::fs::write(dir.join("broken.toml"), "id = ").unwrap();
        for (plant, says) in [
            ("species = \"no_such_plant\"", "no built-in species"),
            ("species = \"none.toml\"", "cannot read"),
            ("species = \"broken.toml\"", "TOML parse error"),
            ("species = \"sword_fern\"\nspacing = 3", "unknown field `spacing`"),
            ("species = \"sword_fern\"\nlayer = \"roof\"", "unknown variant `roof`"),
            ("species = \"sword_fern\"\nseason = \"May\"", "unknown variant `May`"),
            ("species = \"sword_fern\"\nseeds = [-1]", "invalid value"),
            ("species = \"sword_fern\"\nseeds = [1]\nvariants = 2", "not both"),
            ("species = \"sword_fern\"\nseeds = [1, 1]", "twice"),
            ("species = \"sword_fern\"\nvariants = 0", "no plant"),
            ("species = \"sword_fern\"\nages = []", "`ages` is empty"),
            ("species = \"sword_fern\"\nages = [9.0]", "age 9 is outside 0.25 to 1.5"),
            ("species = \"sword_fern\"\ndensity_per_ha = 1\ndensity_per_100m2 = 1", "not both"),
            ("species = \"sword_fern\"\ndensity_per_ha = 0", "above 0"),
            ("species = \"sword_fern\"\nspacing_m = [3, 2]", "[least, most]"),
        ] {
            let pack = write_pack(&dir, &format!("title = \"t\"\n[[plants]]\n{plant}"));
            let e = format!("{:#}", plan(&pack, &SMALL, "").err().unwrap_or_else(|| panic!("accepted: {plant}")));
            assert!(e.contains(says) && e.contains("p.toml"), "{plant}: {e}");
        }
        assert!(plan("no_such_pack", &SMALL, "").err().unwrap().to_string().contains("temperate, boreal"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The packs hold the species of 1.0, each in the row of the plan it stands in, with the hints of its definition.
    #[test]
    fn built_in_packs_follow_the_plan_and_the_definitions() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let table = std::fs::read_to_string(root.join("docs/species-plan.md")).unwrap();
        let rows: Vec<&str> = table.lines().filter(|l| l.starts_with("| ")).skip(1).collect();
        assert_eq!(rows.len(), BUILTIN_PACKS.len());
        for ((name, _), row) in BUILTIN_PACKS.iter().zip(rows) {
            let (listing, _) = plan(name, &SMALL, "").unwrap();
            let mut have: Vec<&str> = listing.plants.iter().map(|p| p.species_id.as_str()).collect();
            let mut want: Vec<&str> = row.split(['|', ',']).map(str::trim).filter(|w| w.starts_with('*')).map(|w| w.trim_matches('*')).collect();
            have.sort();
            want.sort();
            assert_eq!(have, want, "{name}");
            for p in &listing.plants {
                let [near, _] = p.spacing_m.unwrap();
                // No more plants fit when each stands `near` from six others.
                assert!(p.density_per_ha.unwrap() <= 11547.0 / (near * near), "{}: too many for their spacing", p.species_id);
                let Ok(text) = std::fs::read_to_string(root.join(format!("quality/species/{}.toml", p.species_id))) else { continue };
                #[derive(Deserialize)]
                struct Definition {
                    layer: Layer,
                    habitat: String,
                    spacing_m: [f64; 2],
                }
                let d: Definition = toml::from_str(&text).unwrap();
                assert_eq!((p.layer, p.habitat.as_ref(), p.spacing_m), (Some(d.layer), Some(&d.habitat), Some(d.spacing_m)), "{}", p.species_id);
            }
        }
    }

    #[test]
    fn only_what_changed_is_built_again() {
        let dir = folder("again");
        let out = dir.join("out");
        let build = |pack: &str| {
            let done = run(pack, &out, &SMALL, "a").unwrap();
            assert_eq!(done.failed, folders(&[]));
            (done.built, done.left_over)
        };
        let nothing = (vec![], vec![]);
        let all = folders(&["post_seed1", "post_seed2", "stake_seed7"]);
        let pack = small_pack(&dir, "[1, 2]");
        assert_eq!(build(&pack), (all.clone(), vec![]));
        let first = listing(&out);
        assert!(first.complete && first.plants[0].variants.len() == 2 && first.plants[0].variants[0].size.height_m > 0.5);
        assert_eq!(build(&pack), nothing, "nothing changed");

        // Hints decide no file, but the list has to follow them.
        let text = std::fs::read_to_string(&pack).unwrap();
        write_pack(&dir, &text.replace("density_per_100m2 = 3", "density_per_100m2 = 4"));
        assert_eq!(build(&pack), nothing, "another density");
        assert_eq!(listing(&out).plants[1].density_per_ha, Some(400.0));

        small_pack(&dir, "[1, 3]");
        assert_eq!(build(&pack), (folders(&["post_seed3"]), folders(&["post_seed2"])), "another seed");
        assert!(out.join(&all[1]).join("manifest.json").exists(), "what the pack no longer lists must stay");

        std::fs::write(dir.join("stake.toml"), POST.replace("ID", "stake").replace("rings = 4", "rings = 5")).unwrap();
        assert_eq!(build(&pack).0, all[2..], "another recipe");

        let made = out.join(&all[2]);
        std::fs::remove_file(made.join("manifest.json")).unwrap();
        assert_eq!(build(&pack).0, all[2..], "a missing file");
        let picture = made.join("textures/bark_normal.png");
        let mut bytes = std::fs::read(&picture).unwrap();
        bytes[0] ^= 1;
        std::fs::write(&picture, bytes).unwrap();
        assert_eq!(build(&pack).0, all[2..], "a changed file of the same size");
        assert_eq!(build(&pack).0, nothing.0, "nothing changed again");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn another_program_or_flag_builds_everything_again() {
        let made_from = |options: &Options, program: &str| plan("wetland", options, program).unwrap().1.into_iter().map(|j| j.made_from).collect::<Vec<_>>();
        let first = made_from(&SMALL, "a");
        assert_eq!(first, made_from(&SMALL, "a"));
        assert_eq!(first.iter().collect::<HashSet<_>>().len(), first.len());
        let others = [
            (SMALL, "b"),
            (Options { tex_res: 256, ..SMALL }, "a"),
            (Options { gltf: true, ..SMALL }, "a"),
            (Options { target: Some(TargetProfile::Lod), ..SMALL }, "a"),
        ];
        for (options, program) in others {
            assert!(made_from(&options, program).iter().zip(&first).all(|(a, b)| a != b), "{options:?} {program}");
        }
    }

    #[test]
    fn a_failed_plant_does_not_stop_the_others() {
        let dir = folder("fail");
        let out = dir.join("out");
        let pack = small_pack(&dir, "[1]");
        let (bad, good) = (folders(&["post_seed1"]), folders(&["stake_seed7"]));
        // Somebody's own folder in its place.
        std::fs::create_dir_all(out.join(&bad[0])).unwrap();
        std::fs::write(out.join(&bad[0]).join("notes.txt"), "mine").unwrap();
        let done = run(&pack, &out, &SMALL, "a").unwrap();
        assert_eq!((&done.built, &done.failed), (&good, &bad));
        assert!(out.join(&bad[0]).join("notes.txt").exists());
        let list = listing(&out);
        assert!(!list.complete && list.failed[0].folder == bad[0] && list.plants[0].variants.is_empty());
        std::fs::remove_dir_all(out.join(&bad[0])).unwrap();
        assert_eq!(run(&pack, &out, &SMALL, "a").unwrap().built, bad);
        assert!(listing(&out).complete);
        // A builder that gives up is an error like any other.
        let gave_up = watch::caught(|| panic!("no such plant")).map_err(|e| e.to_string());
        assert!(gave_up.is_err_and(|e: String| e.contains("no such plant")));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
