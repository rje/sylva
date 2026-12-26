//! Gate 6: every LOD and impostor, in every view on its own, and the switch from one to the next.

use crate::{LodGate, Status, generate_as};
use anyhow::Result;
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use sylva_core::{Season, SpeciesRecipe};
use sylva_mesh::MeshOptions;
use sylva_render::SylvaRenderer;
use sylva_render::lodcheck::{Match, View, camera_moves, match_views, switch_jump};

pub const LEVELS: [&str; 5] = ["LOD0", "LOD1", "LOD2", "LOD3", "IMPOSTOR"];
/// Camera angles between the baked impostor views, the last one from above.
const CAMERAS: [(f32, f32); 5] = [(0.35, 0.10), (1.75, 0.22), (3.55, 0.06), (5.05, 0.40), (2.60, 1.15)];
const SUNS: [(f32, f32); 6] = [(0.73, 0.77), (1.78, 0.26), (2.83, 1.22), (3.87, 0.77), (4.92, 0.26), (5.97, 1.22)];
const SEASONS: [Season; 4] = [Season::Spring, Season::Summer, Season::Autumn, Season::Winter];
/// Each worker has its own renderer and holds one plant, which bounds memory.
const WORKERS: usize = 3;

fn view(camera: usize, sun: usize) -> View {
    let ((azimuth, elevation), (sun_azimuth, sun_elevation)) = (CAMERAS[camera], SUNS[sun % SUNS.len()]);
    View { azimuth, elevation, sun_azimuth, sun_elevation }
}

/// Every camera under every sun.
pub fn all_views() -> Vec<View> {
    (0..SUNS.len() * CAMERAS.len()).map(|i| view(i % CAMERAS.len(), i / CAMERAS.len())).collect()
}

/// Which limits a measurement breaks. Silhouette overlap and card layers are reported without a limit.
pub fn broken(m: &Match, lim: &LodGate) -> Vec<String> {
    let within = |v: f32, r: [f32; 2]| (r[0]..=r[1]).contains(&v);
    let mut out = Vec::new();
    if !within(m.coverage(), lim.coverage) {
        out.push(format!("coverage {:.2}", m.coverage()));
    }
    if !within(m.brightness(), lim.brightness) {
        out.push(format!("brightness {:.2}", m.brightness()));
    }
    if m.color_delta() >= lim.color_max {
        out.push(format!("colour {:.1}", m.color_delta()));
    }
    out
}

/// How many of a level's views may lie outside the limits.
pub fn allowed(lim: &LodGate, id: &str, level: usize, views: usize) -> usize {
    lim.accepted.get(id).map_or((lim.bad_share_max * views as f32) as usize, |a| if views < 85 { (a[level] * views).div_ceil(85) } else { a[level] })
}

#[derive(Default)]
struct Row {
    views: usize,
    bad: usize,
    /// Distance outside the limits, and a description, of the worst view.
    worst: Option<(f32, String)>,
    least_overlap: f32,
    most_layers: f32,
}

struct Job {
    species: usize,
    seed: u64,
    season: Season,
    /// The recipe's own seed and season get every sun; the rest rotate through them.
    main: bool,
    turn: usize,
}

pub struct Outcome {
    pub status: Status,
    pub measured: String,
    pub details: Vec<String>,
}

/// `quick` looks at each recipe's own plant only, once from each camera and without the camera moves: a warning light between full
/// runs, never a pass. Without a graphics card a full look at one plant takes minutes.
pub fn run(recipes: &[SpeciesRecipe], lim: &LodGate, quick: bool) -> Result<Outcome> {
    if lim.sun_directions != SUNS.len() {
        anyhow::bail!("gates.toml asks for {} sun directions, the check has {}", lim.sun_directions, SUNS.len());
    }
    let mut jobs = Vec::new();
    for (species, r) in recipes.iter().enumerate() {
        for s in 0..lim.seeds {
            for (k, season) in SEASONS.into_iter().enumerate() {
                let main = s == 0 && season == r.season;
                if quick && !main {
                    continue;
                }
                jobs.push(Job { species, seed: r.default_seed + s * 7919, season, main, turn: s as usize * 4 + k });
            }
        }
    }
    let next = AtomicUsize::new(0);
    let rows: Mutex<BTreeMap<(usize, usize), Row>> = Mutex::default();
    let jumps: Mutex<HashMap<usize, Vec<(String, f32)>>> = Mutex::default();
    std::thread::scope(|scope| {
        let work = || -> Result<()> {
            let renderer = SylvaRenderer::new_headless()?;
            while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                let asset = generate_as(&recipes[job.species], job.seed, job.season, MeshOptions::hero_with_tex(512));
                let views: Vec<View> = if job.main && !quick {
                    all_views()
                } else {
                    (0..CAMERAS.len()).map(|c| view(c, c + job.turn)).collect()
                };
                let found = match_views(&renderer, &asset, &views)?;
                {
                    let mut rows = rows.lock().unwrap();
                    for f in &found {
                        let level = LEVELS.iter().position(|l| *l == f.representation).expect("unknown level");
                        let row = rows.entry((job.species, level)).or_insert(Row { least_overlap: 1.0, ..Default::default() });
                        let faults = broken(&f.result, lim);
                        row.views += 1;
                        row.bad += usize::from(!faults.is_empty());
                        row.least_overlap = row.least_overlap.min(f.result.overlap());
                        row.most_layers = row.most_layers.max(f.layers);
                        let off = (f.result.coverage() - 1.0).abs().max((f.result.brightness() - 1.0).abs()).max(f.result.color_delta() / 100.0);
                        if !faults.is_empty() && row.worst.as_ref().is_none_or(|w| off > w.0) {
                            let v = views[f.view];
                            let at = format!(
                                "{} (seed {}, {:?}, camera {:.0}/{:.0}, sun {:.0}/{:.0})", faults.join(", "), job.seed, job.season,
                                v.azimuth.to_degrees(), v.elevation.to_degrees(), v.sun_azimuth.to_degrees(), v.sun_elevation.to_degrees()
                            );
                            row.worst = Some((off, at));
                        }
                    }
                }
                if job.main && !quick {
                    let moves = camera_moves(&renderer, &asset, &view(0, 0))?;
                    let moves = moves.into_iter().map(|(n, c)| (n, switch_jump(&c))).collect();
                    jumps.lock().unwrap().insert(job.species, moves);
                }
            }
            Ok(())
        };
        let handles: Vec<_> = (0..WORKERS).map(|_| scope.spawn(work)).collect();
        handles.into_iter().try_for_each(|h| h.join().expect("LOD worker panicked"))
    })?;

    let (rows, jumps) = (rows.into_inner().unwrap(), jumps.into_inner().unwrap());
    let (mut good, mut moves_good, mut moves_total) = (0, 0, 0);
    let mut details = vec![format!("{:<22}{:<10}{:>10}{:>9}{:>14}{:>8}  worst view", "species", "level", "bad views", "allowed", "least overlap", "layers")];
    for (i, r) in recipes.iter().enumerate() {
        for (level, name) in LEVELS.iter().enumerate() {
            let Some(row) = rows.get(&(i, level)) else {
                details.push(format!("{:<22}{name:<10}  not generated", r.id));
                continue;
            };
            let most = allowed(lim, &r.id, level, row.views);
            good += usize::from(row.bad <= most);
            details.push(format!(
                "{:<22}{name:<10}{:>10}{most:>9}{:>14.2}{:>8.1}  {}{}", r.id, format!("{}/{}", row.bad, row.views), row.least_overlap, row.most_layers,
                if row.bad > most { "<- " } else { "" }, row.worst.as_ref().map_or("", |w| &w.1)
            ));
        }
        let moves = jumps.get(&i).map_or(&[][..], |m| m);
        moves_total += if quick { 0 } else { LEVELS.len() - 1 };
        moves_good += moves.iter().filter(|m| m.1 <= lim.switch_jump_max).count();
        let list: Vec<String> = moves.iter().map(|(n, j)| format!("{n} {j:.2}")).collect();
        details.push(format!("{:<22}camera move: {}", r.id, list.join(", ")));
    }
    let total = recipes.len() * LEVELS.len();
    let status = if good < total || moves_good < moves_total { Status::Fail } else { Status::Pass };
    Ok(Outcome {
        status,
        measured: format!("{good} of {total} rows, {moves_good} of {moves_total} switches"),
        details,
    })
}

#[cfg(test)]
mod tests {
    /// Ferns and grasses once lost everything but their rootstock at a distance.
    #[test]
    fn far_levels_keep_the_whole_plant() {
        for id in ["sword_fern", "meadow_grass", "saguaro_cactus"] {
            let r = sylva_species::load_builtin(id).unwrap();
            let a = crate::generate(&r, sylva_mesh::MeshOptions::hero_with_tex(128));
            let tall = |m: &sylva_core::MeshData| m.positions.iter().map(|p| p.y).fold(0.0, f32::max);
            let levels = &a.lods.as_ref().unwrap().levels;
            for (i, l) in levels.iter().enumerate() {
                assert!(tall(&l.mesh) > 0.8 * tall(&levels[0].mesh), "{id} LOD{i} is {} m tall", tall(&l.mesh));
            }
        }
    }
}
