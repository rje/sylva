//! Runs the gates of `docs/GOAL.md` and prints the scorecard.
//!
//! Limits come from `quality/gates.toml`. A gate without a check says so; it never passes by default.

pub mod bvh;
pub mod freeze;
pub mod geometry;
pub mod gltf;
pub mod inputs;
pub mod lods;
pub mod repeat;
pub mod suite;
pub mod traits;
pub mod reviews;
pub mod views;
pub mod wind;
mod selftest;

use anyhow::{Context, Result};
use geometry::{GeometryLimits, GeometryReport};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use sylva_core::{GeneratedAsset, SpeciesRecipe};
use sylva_mesh::MeshOptions;

#[derive(Clone, Debug, Deserialize)]
pub struct Limits {
    /// Gates that must pass at the current milestone.
    pub due: Vec<u8>,
    pub exemplars: Vec<String>,
    pub wind: wind::WindLimits,
    pub tests: suite::TestLimits,
    pub repeat: RepeatLimits,
    pub geometry: GeometryGate,
    pub lod: LodGate,
    pub traits: traits::TraitLimits,
    pub reviews: reviews::ReviewLimits,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LodGate {
    pub coverage: [f32; 2],
    pub brightness: [f32; 2],
    pub color_max: f32,
    pub seeds: u64,
    pub sun_directions: usize,
    pub switch_jump_max: f32,
    /// Views outside the limits, for LOD0 to LOD3 and the impostor, in the version last accepted. A later one may not have more.
    pub accepted: BTreeMap<String, [usize; 5]>,
    /// Share of the views that may lie outside, for a plant without an accepted version.
    pub bad_share_max: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RepeatLimits {
    pub processes: usize,
    pub threads: Vec<usize>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GeometryGate {
    pub seeds: u64,
    /// Share of a plant's triangles.
    pub inverted_share_max: f32,
    pub degenerate_max: usize,
    pub non_manifold_max: usize,
    pub open_edges_max: usize,
    pub floating_max: usize,
    pub exposed_feet_max: usize,
    pub kinks_max: usize,
    /// Younger plants checked besides the full-grown ones, as shares of full age, each on this many seeds.
    pub young_ages: Vec<f32>,
    pub young_seeds: u64,
    pub contact_gap_m: f32,
    /// Plants lower than `small_below_m` are seen from closer by.
    pub contact_gap_small_m: f32,
    pub small_below_m: f32,
    pub min_triangle_aspect: f32,
}

impl GeometryGate {
    /// How a plant of this height is measured.
    pub fn measures(&self, height: f32) -> GeometryLimits {
        let contact_gap_m = if height < self.small_below_m { self.contact_gap_small_m } else { self.contact_gap_m };
        GeometryLimits { contact_gap_m, min_triangle_aspect: self.min_triangle_aspect }
    }

    pub fn accepts(&self, r: &GeometryReport) -> bool {
        r.inverted as f32 <= self.inverted_share_max * r.triangles as f32
            && r.degenerate <= self.degenerate_max
            && r.non_manifold <= self.non_manifold_max
            && r.open_edges <= self.open_edges_max
            && r.floating <= self.floating_max
            && r.exposed_feet <= self.exposed_feet_max
            && r.kinks <= self.kinks_max
    }
}

impl Limits {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("read {}: run this in Sylva's own folder, or name the file with --limits", path.display()))?;
        toml::from_str(&text).with_context(|| format!("parse {}", path.display()))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum Status {
    Pass,
    Fail,
    /// Due, but nobody has written the check yet, or something it needs is absent.
    Missing,
    /// Belongs to a later milestone, and has no check yet.
    NotDue,
    /// The check exists but was not asked for in this run.
    NotRun,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Pass => "PASS",
            Status::Fail => "FAIL",
            Status::Missing => "MISSING",
            Status::NotDue => "NOT DUE",
            Status::NotRun => "NOT RUN",
        }
    }

    fn of(ok: bool) -> Self {
        if ok { Status::Pass } else { Status::Fail }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Gate {
    pub number: u8,
    pub name: &'static str,
    pub status: Status,
    pub measured: String,
    pub details: Vec<String>,
}

const NAMES: [&str; 21] = [
    "Checks are real",
    "Tests and lints",
    "Repeatable",
    "Geometry",
    "Botany and variety",
    "LODs and impostors",
    "Recognisable",
    "Dropped (artists' models)",
    "Defects",
    "Generality",
    "Breadth",
    "No special cases",
    "glTF in Blender",
    "Unreal, Unity",
    "Wind",
    "Generation speed",
    "Authoring",
    "Honest docs",
    "Dropped (paperwork)",
    "Close-up",
    "Dropped (runtime cost)",
];
const CHECKED: [u8; 11] = [1, 2, 3, 4, 5, 6, 7, 9, 13, 15, 20];

pub fn generate(r: &SpeciesRecipe, opts: MeshOptions) -> GeneratedAsset {
    generate_as(r, r.default_seed, r.season, opts)
}

pub fn generate_as(r: &SpeciesRecipe, seed: u64, season: sylva_core::Season, opts: MeshOptions) -> GeneratedAsset {
    let r = &r.individual(seed);
    let graph = sylva_growth::grow_plant(r, seed, r.age, season);
    sylva_mesh::mesh_plant(graph, r, season, opts, 0.0)
}

/// Names in the recipe's `[individuals]` that its builder never asks for, in any season: misspelt, or meant for another builder.
pub fn unknown_ranges(r: &SpeciesRecipe) -> Vec<String> {
    let r = SpeciesRecipe { asked: Default::default(), ..r.clone() };
    // Some parts come in one season only, and not on every plant.
    for seed in r.default_seed..r.default_seed + 5 {
        for season in [r.season].into_iter().chain(sylva_core::Season::ALL) {
            if r.unasked().is_empty() {
                return Vec::new();
            }
            generate_as(&r, seed, season, MeshOptions::DRAFT);
        }
    }
    r.unasked().into_iter().map(str::to_string).collect()
}

pub struct Request<'a> {
    pub recipes: &'a [SpeciesRecipe],
    /// The species were asked for by name, so every gate answers for all of them.
    pub named: bool,
    /// Gate 6 looks at each recipe's own plant only, which can fail but not pass.
    pub glance: bool,
    pub limits: &'a Limits,
    /// Gates to run. Empty runs every gate that has a check.
    pub gates: &'a [u8],
}

pub fn run(req: &Request) -> Result<Vec<Gate>> {
    let wanted = |n: u8| req.gates.is_empty() || req.gates.contains(&n);
    let due: Vec<SpeciesRecipe> = req.recipes.iter().filter(|r| req.named || req.limits.exemplars.contains(&r.id)).cloned().collect();
    let review = |gate| -> Result<_> {
        let batch = reviews::latest(Path::new("quality"), reviews::task(gate))?;
        Ok(batch.map_or_else(|| (Status::Missing, "no complete review".to_string(), Vec::new()), |b| b.judge(gate, &req.limits.reviews)))
    };
    let mut out = Vec::new();
    for (i, name) in NAMES.into_iter().enumerate() {
        let number = i as u8 + 1;
        let mut gate = Gate { number, name, status: if req.limits.due.contains(&number) { Status::Missing } else { Status::NotDue }, measured: String::new(), details: Vec::new() };
        if CHECKED.contains(&number) {
            gate.status = Status::NotRun;
            if wanted(number) {
                (gate.status, gate.measured, gate.details) = match number {
                    1 => selftest::run(req.limits)?,
                    2 => suite::run(&req.limits.tests)?,
                    3 => repeat::run(&due, &req.limits.repeat)?,
                    4 => check_geometry(req, &due),
                    5 => {
                        let (numbers, measured, mut details) = traits::run(&due, &req.limits.traits, Path::new("quality/references"))?;
                        let (seen, said, more) = review(5)?;
                        details.extend(more);
                        // Both halves have to pass; one that fails says more than one that is missing.
                        let status = if numbers == Status::Pass { seen } else { numbers };
                        (status, format!("{measured}; reviewers: {said}"), details)
                    }
                    7 | 9 | 20 => review(number)?,
                    13 => {
                        let (status, measured, details) = gltf::run(&due)?;
                        // Clean files are all there is to say until the engines are checked too.
                        (if status == Status::Missing && !req.limits.due.contains(&13) { Status::NotDue } else { status }, measured, details)
                    }
                    15 => {
                        let lim = &req.limits.wind;
                        let (status, measured, details) = wind::run(&due, &wind::WindLimits { seeds: if req.glance { 2 } else { lim.seeds }, ..lim.clone() });
                        (if status == Status::Missing && !req.limits.due.contains(&15) { Status::NotDue } else { status }, measured, details)
                    }
                    _ => {
                        let o = lods::run(&due, &req.limits.lod, req.glance)?;
                        let status = if req.glance && o.status == Status::Pass { Status::NotRun } else { o.status };
                        (status, o.measured + if req.glance { ", at a glance" } else { "" }, o.details)
                    }
                };
            }
        }
        out.push(gate);
    }
    Ok(out)
}

fn check_geometry(req: &Request, due: &[SpeciesRecipe]) -> (Status, String, Vec<String>) {
    let lim = &req.limits.geometry;
    let is_due = |id: &str| due.iter().any(|d| d.id == id);
    let look = |r: &SpeciesRecipe, (k, age): (u64, f32)| {
        let aged = SpeciesRecipe { age: r.age * age, ..r.clone() };
        let asset = generate_as(&aged, r.default_seed + k * 7919, r.season, MeshOptions::hero_with_tex(128).without_lods());
        geometry::check(&asset, lim.measures(asset.graph.height()))
    };
    // A few plants at a time: each check already uses every core.
    let mut rows = Vec::new();
    for r in req.recipes {
        let mut seeds: Vec<(u64, f32)> = (0..if is_due(&r.id) { lim.seeds } else { 1 }).map(|k| (k, 1.0)).collect();
        if is_due(&r.id) {
            seeds.extend(lim.young_ages.iter().flat_map(|&age| (0..lim.young_seeds).map(move |k| (k, age))));
        }
        let mut all: Vec<GeometryReport> = Vec::new();
        seeds.chunks(4).for_each(|some| all.par_extend(some.par_iter().map(|&k| look(r, k))));
        let faulty = all.iter().filter(|g| !lim.accepts(g)).count();
        // The table shows the first plant with a defect.
        let first = all.iter().position(|g| !lim.accepts(g)).unwrap_or(0);
        let mut shown = all.swap_remove(first);
        if faulty > 0 && seeds.len() > 1 {
            shown.notes.insert(0, format!("{faulty} of {} plants have defects, first seed {} at {} of full age", seeds.len(), r.default_seed + seeds[first].0 * 7919, seeds[first].1));
        }
        rows.push((r.id.clone(), shown));
    }
    let clean = |only_due: bool| rows.iter().filter(|r| lim.accepts(&r.1) && (is_due(&r.0) || !only_due)).count();
    let mut details = vec![format!(
        "{:<22}{:>9}{:>10}{:>12}{:>14}{:>12}{:>10}{:>7}{:>7}",
        "species", "tris", "inverted", "degenerate", "non-manifold", "open edges", "floating", "feet", "kinks"
    )];
    for (id, r) in &rows {
        details.push(format!(
            "{:<22}{:>9}{:>10}{:>12}{:>14}{:>12}{:>10}{:>7}{:>7}{}",
            id, r.triangles, r.inverted, r.degenerate, r.non_manifold, r.open_edges, r.floating, r.exposed_feet, r.kinks,
            if lim.accepts(r) { "" } else if is_due(id) { "  <-" } else { "  not due" }
        ));
        details.extend(r.notes.iter().take(4).map(|n| format!("    {n}")));
    }
    let measured = format!("{} of {} species clean; {} of {} in the catalog", clean(true), due.len(), clean(false), rows.len());
    (Status::of(clean(true) == due.len()), measured, details)
}

/// The scorecard as saved for later comparison: what ran, on what, and how it went.
#[derive(Serialize)]
pub struct Scorecard<'a> {
    pub species: Vec<&'a str>,
    pub gates: &'a [Gate],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_range_of_every_recipe_is_used() {
        let recipes = sylva_species::load_all_builtin().unwrap();
        let idle: Vec<_> = recipes.par_iter().filter(|r| !r.individuals.is_empty()).map(|r| (&r.id, unknown_ranges(r))).filter(|x| !x.1.is_empty()).collect();
        assert!(idle.is_empty(), "{idle:?}");
        let mut wrong = recipes.into_iter().find(|r| r.id == "dog_rose").unwrap();
        wrong.individuals.insert("fruit_lenght".into(), [0.01, 0.02]);
        assert_eq!(unknown_ranges(&wrong), ["fruit_lenght"]);
    }
}
