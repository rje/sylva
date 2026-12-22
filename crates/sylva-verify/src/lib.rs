//! Runs the gates of `docs/GOAL.md` and prints the scorecard.
//!
//! Limits come from `quality/gates.toml`. A gate without a check says so; it never passes by default.

pub mod bvh;
pub mod geometry;
pub mod inputs;
pub mod lods;
pub mod repeat;
pub mod suite;
pub mod views;
mod selftest;

use anyhow::{Context, Result};
use geometry::{GeometryLimits, GeometryReport};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::Path;
use sylva_core::{GeneratedAsset, SpeciesRecipe};
use sylva_mesh::MeshOptions;

#[derive(Clone, Debug, Deserialize)]
pub struct Limits {
    pub exemplars: Vec<String>,
    pub tests: suite::TestLimits,
    pub repeat: RepeatLimits,
    pub geometry: GeometryGate,
    pub lod: LodGate,
    #[serde(default)]
    pub proposed: Proposed,
}

/// Limits waiting for the owner's approval.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Proposed {
    pub lod: Option<ProposedLod>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ProposedLod {
    pub overlap_min: [f32; 5],
    pub layers_max: [f32; 5],
}

#[derive(Clone, Debug, Deserialize)]
pub struct LodGate {
    pub coverage: [f32; 2],
    pub brightness: [f32; 2],
    pub color_max: f32,
    pub seeds: u64,
    pub sun_directions: usize,
    pub switch_jump_max: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RepeatLimits {
    pub processes: usize,
    pub threads: Vec<usize>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GeometryGate {
    pub inverted_max: usize,
    pub degenerate_max: usize,
    pub non_manifold_max: usize,
    pub open_edges_max: usize,
    pub floating_max: usize,
    pub contact_gap_m: f32,
    pub min_triangle_aspect: f32,
}

impl GeometryGate {
    pub fn measures(&self) -> GeometryLimits {
        GeometryLimits { contact_gap_m: self.contact_gap_m, min_triangle_aspect: self.min_triangle_aspect }
    }

    pub fn accepts(&self, r: &GeometryReport) -> bool {
        r.inverted <= self.inverted_max
            && r.degenerate <= self.degenerate_max
            && r.non_manifold <= self.non_manifold_max
            && r.open_edges <= self.open_edges_max
            && r.floating <= self.floating_max
    }
}

impl Limits {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("parse {}", path.display()))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum Status {
    Pass,
    Fail,
    /// Every approved limit is met, but the gate also needs one that is still only proposed.
    Unapproved,
    /// Nobody has written a check for this gate yet.
    NoCheck,
    /// The check exists but was not asked for in this run.
    NotRun,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Pass => "PASS",
            Status::Fail => "FAIL",
            Status::Unapproved => "UNAPPROVED",
            Status::NoCheck => "NO CHECK",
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
    "Against the yardstick",
    "Defects",
    "Generality",
    "Breadth",
    "No special cases",
    "MAGE, Bevy, Blender",
    "Unreal, Unity",
    "Wind",
    "Generation speed",
    "Authoring",
    "Honest docs",
    "Nothing skipped",
    "Close-up",
    "Runtime cost",
];
const CHECKED: [u8; 5] = [1, 2, 3, 4, 6];

pub fn generate(r: &SpeciesRecipe, opts: MeshOptions) -> GeneratedAsset {
    generate_as(r, r.default_seed, r.season, opts)
}

pub fn generate_as(r: &SpeciesRecipe, seed: u64, season: sylva_core::Season, opts: MeshOptions) -> GeneratedAsset {
    let r = &r.individual(seed);
    let graph = sylva_growth::grow_plant(r, seed, r.age, season);
    sylva_mesh::mesh_plant(graph, r, season, opts, 0.0)
}

pub struct Request<'a> {
    pub recipes: &'a [SpeciesRecipe],
    pub limits: &'a Limits,
    /// Gates to run. Empty runs every gate that has a check.
    pub gates: &'a [u8],
}

pub fn run(req: &Request) -> Result<Vec<Gate>> {
    let wanted = |n: u8| req.gates.is_empty() || req.gates.contains(&n);
    let mut out = Vec::new();
    for (i, name) in NAMES.into_iter().enumerate() {
        let number = i as u8 + 1;
        let mut gate = Gate { number, name, status: Status::NoCheck, measured: String::new(), details: Vec::new() };
        if CHECKED.contains(&number) {
            gate.status = Status::NotRun;
            if wanted(number) {
                (gate.status, gate.measured, gate.details) = match number {
                    1 => selftest::run(req.limits)?,
                    2 => suite::run(&req.limits.tests)?,
                    3 => repeat::run(req.recipes, &req.limits.repeat)?,
                    4 => check_geometry(req),
                    _ => {
                        let overlap = req.limits.proposed.lod.as_ref();
                        let o = lods::run(req.recipes, &req.limits.lod, overlap)?;
                        (o.status, o.measured, o.details)
                    }
                };
            }
        }
        out.push(gate);
    }
    Ok(out)
}

fn check_geometry(req: &Request) -> (Status, String, Vec<String>) {
    let lim = &req.limits.geometry;
    // Two plants at a time: each check already uses every core.
    let mut rows = Vec::new();
    for pair in req.recipes.chunks(2) {
        rows.par_extend(pair.par_iter().map(|r| {
            let asset = generate(r, MeshOptions::hero_with_tex(128).without_lods());
            (r.id.clone(), geometry::check(&asset, lim.measures()))
        }));
    }
    let good = rows.iter().filter(|r| lim.accepts(&r.1)).count();
    let mut details = vec![format!(
        "{:<22}{:>9}{:>10}{:>12}{:>14}{:>12}{:>10}",
        "species", "tris", "inverted", "degenerate", "non-manifold", "open edges", "floating"
    )];
    for (id, r) in &rows {
        details.push(format!(
            "{:<22}{:>9}{:>10}{:>12}{:>14}{:>12}{:>10}{}",
            id, r.triangles, r.inverted, r.degenerate, r.non_manifold, r.open_edges, r.floating,
            if lim.accepts(r) { "" } else { "  <-" }
        ));
        details.extend(r.notes.iter().take(4).map(|n| format!("    {n}")));
    }
    (Status::of(good == rows.len()), format!("{good} of {} species clean", rows.len()), details)
}

/// The scorecard as saved for later comparison: what ran, on what, and how it went.
#[derive(Serialize)]
pub struct Scorecard<'a> {
    pub species: Vec<&'a str>,
    pub gates: &'a [Gate],
}
