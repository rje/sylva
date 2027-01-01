//! `sylva scene`: many things standing together on a ground, in one picture.

use crate::{load_from_path_or_id, parse_season};
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Quat, Vec2, Vec3};
use rayon::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use sylva_core::formula::{Field, Formula, Names, Place};
use sylva_core::{GeneratedAsset, LookFile, MeshData, SpeciesRecipe, splitmix64};
use sylva_mesh::MeshOptions;
use sylva_render::{Camera, Placed, RenderSceneSettings, Representation, SylvaRenderer};

/// A scene file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scene {
    /// One art style for all.
    look: Option<String>,
    season: Option<String>,
    /// Width and height of the picture.
    #[serde(default = "wide")]
    size: [u32; 2],
    /// 0 is a clear sky, 1 a full one.
    #[serde(default)]
    clouds: f32,
    /// How far from the middle of the picture shadows reach, in metres.
    shadows: Option<f32>,
    #[serde(default = "half")]
    tex_res: u32,
    camera: Eye,
    #[serde(default)]
    sun: Sun,
    /// The recipe of what all stands on. Without it the ground is level and not drawn.
    ground: Option<String>,
    things: Vec<Thing>,
}

fn wide() -> [u32; 2] {
    [1600, 900]
}

fn half() -> u32 {
    1024
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Eye {
    /// Across, metres above the ground there, and toward the viewer.
    eye: [f32; 3],
    /// What it looks at, in metres from the origin.
    to: [f32; 3],
    #[serde(default = "fov")]
    fov: f32,
}

fn fov() -> f32 {
    45.0
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Sun {
    /// Degrees from the viewer's side (+Z) round toward +X.
    from: f32,
    high: f32,
}

impl Default for Sun {
    fn default() -> Self {
        Self { from: 42.0, high: 44.0 }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Thing {
    /// A built-in plant or a recipe file, as seen from the scene file.
    what: String,
    seeds: Option<Vec<u64>>,
    age: Option<f32>,
    /// A square of ground cover this wide, in place of one plant.
    patch: Option<f32>,
    /// By hand: `[x, z]`, and after that degrees round and a factor on the size if wanted.
    #[serde(default)]
    at: Vec<Vec<f32>>,
    /// Or strewn: how many places are tried in `within`.
    #[serde(default)]
    count: usize,
    /// Least x and z, most x and z.
    within: Option<[f32; 4]>,
    /// How likely it grows at a place, 0 to 1. Knows `x`, `y`, `z` and the way the ground faces there, `nx`, `ny`, `nz`.
    #[serde(rename = "where")]
    likely: Option<String>,
    /// Least distance between two of them.
    #[serde(default)]
    apart: f32,
    /// Least and most factor on its size.
    #[serde(default = "one")]
    size: [f32; 2],
    /// Metres it stands in the ground.
    #[serde(default)]
    sink: f32,
    /// Share by which it leans with the ground.
    #[serde(default)]
    lean: f32,
}

fn one() -> [f32; 2] {
    [1.0, 1.0]
}

/// The ground seen from above, by squares.
struct Ground {
    low: Vec2,
    step: f32,
    across: usize,
    squares: Vec<Vec<[Vec3; 3]>>,
}

impl Ground {
    fn new(m: &MeshData) -> Self {
        let (lo, hi) = m.bounds();
        let (low, wide) = (Vec2::new(lo.x, lo.z), (hi.x - lo.x).max(hi.z - lo.z).max(1e-3));
        let across = 256;
        let step = wide * 1.0001 / across as f32;
        let mut squares = vec![Vec::new(); across * across];
        for t in m.indices.as_chunks::<3>().0 {
            let t = t.map(|i| m.positions[i as usize]);
            let cell = |v: f32, from: f32| (((v - from) / step) as usize).min(across - 1);
            let span = |f: fn(Vec3) -> f32, from: f32| cell(t.iter().map(|p| f(*p)).fold(f32::MAX, f32::min), from)..=cell(t.iter().map(|p| f(*p)).fold(f32::MIN, f32::max), from);
            for z in span(|p| p.z, low.y) {
                for x in span(|p| p.x, low.x) {
                    squares[z * across + x].push(t);
                }
            }
        }
        Self { low, step, across, squares }
    }

    /// The highest place there, and the way it faces.
    fn at(&self, x: f32, z: f32) -> Option<(f32, Vec3)> {
        let (i, j) = ((x - self.low.x) / self.step, (z - self.low.y) / self.step);
        if i < 0.0 || j < 0.0 || i as usize >= self.across || j as usize >= self.across {
            return None;
        }
        let p = Vec2::new(x, z);
        self.squares[j as usize * self.across + i as usize].iter().filter_map(|t| {
            let [a, b, c] = t.map(|q| Vec2::new(q.x, q.z));
            let area = (b - a).perp_dot(c - a);
            let (u, v) = ((p - a).perp_dot(c - a) / area, (b - a).perp_dot(p - a) / area);
            let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or(Vec3::Y);
            (u >= -1e-4 && v >= -1e-4 && u + v <= 1.0001).then(|| (t[0].y + u * (t[1].y - t[0].y) + v * (t[2].y - t[0].y), if n.y < 0.0 { -n } else { n }))
        }).max_by(|a, b| a.0.total_cmp(&b.0))
    }
}

/// No names but those of the place.
struct Plain(u64);

impl Names for Plain {
    fn named(&self, name: &str) -> Result<Formula, String> {
        Err(format!("`{name}` is not known here; `x`, `y`, `z`, `nx`, `ny` and `nz` are"))
    }
    fn seed(&self) -> u64 {
        self.0
    }
    fn outline(&self) -> Option<std::sync::Arc<Vec<Vec2>>> {
        None
    }
}

fn chance(seed: u64) -> f32 {
    (splitmix64(seed) >> 40) as f32 / (1u64 << 24) as f32
}

fn grow(recipe: &SpeciesRecipe, seed: u64, tex_res: u32, lods: bool) -> GeneratedAsset {
    let opts = MeshOptions { impostor: Some(false), lods, ..MeshOptions::hero_with_tex(tex_res) };
    sylva_mesh::plant(&recipe.individual(seed), seed, recipe.age, recipe.season, opts)
}

pub fn run(file: &Path, out: &Path, look: Option<&str>, tex_res: Option<u32>) -> Result<()> {
    let text = std::fs::read_to_string(file).with_context(|| format!("cannot read {}", file.display()))?;
    let scene: Scene = toml::from_str(&text).with_context(|| format!("{}", file.display()))?;
    let home = file.parent().unwrap_or(Path::new(""));
    let tex_res = tex_res.unwrap_or(scene.tex_res);
    let style = look.or(scene.look.as_deref()).filter(|l| *l != "none").map(|l| LookFile::find(l, Some(home)).map_err(anyhow::Error::msg)).transpose()?;
    let season = scene.season.as_deref().map(parse_season).transpose()?;
    let load = |what: &str| -> Result<SpeciesRecipe> {
        let near = home.join(what);
        let mut r = load_from_path_or_id(if near.is_file() { near.to_str().unwrap_or(what) } else { what })?;
        r.season = season.unwrap_or(r.season);
        Ok(match &style { Some(l) => r.with_look(l.clone()), None => r })
    };
    // Every different plant is grown once.
    let mut wanted: Vec<(SpeciesRecipe, u64)> = Vec::new();
    if let Some(g) = &scene.ground {
        let r = load(g)?;
        wanted.push((r.clone(), r.default_seed));
    }
    let mut kinds: Vec<std::ops::Range<usize>> = Vec::new();
    for t in &scene.things {
        let mut r = load(&t.what).with_context(|| t.what.clone())?;
        r.age = t.age.unwrap_or(r.age);
        crate::set_patch(&mut r, t.patch)?;
        let from = wanted.len();
        let seeds = t.seeds.clone().unwrap_or_else(|| vec![r.default_seed]);
        ensure!(!seeds.is_empty(), "{}: `seeds` is empty", t.what);
        wanted.extend(seeds.into_iter().map(|s| (r.clone(), s)));
        kinds.push(from..wanted.len());
    }
    let started = std::time::Instant::now();
    let mut grown: Vec<GeneratedAsset> = wanted.iter().map(|(r, s)| grow(r, *s, tex_res, false)).collect();
    let ground = scene.ground.as_ref().map(|_| Ground::new(&grown[0].skeleton_mesh));
    let under = |x: f32, z: f32| match &ground { Some(g) => g.at(x, z), None => Some((0.0, Vec3::Y)) };

    // Which plant, where, and whether it was put there by hand.
    let mut stands: Vec<(usize, Mat4, bool)> = Vec::new();
    let mut tally: HashMap<&str, usize> = HashMap::new();
    for (k, t) in scene.things.iter().enumerate() {
        let of = kinds[k].clone();
        let seed = splitmix64(0x5CE9E ^ (k as u64) << 32);
        let mut put = |i: usize, p: Vec2, turn: f32, size: f32| -> bool {
            let Some((y, n)) = under(p.x, p.y) else { return false };
            let tilt = Quat::from_rotation_arc(Vec3::Y, Vec3::Y.lerp(n, t.lean).normalize_or(Vec3::Y));
            let what = of.start + (splitmix64(seed ^ i as u64 ^ 0xA1) % of.len() as u64) as usize;
            stands.push((what, Mat4::from_scale_rotation_translation(Vec3::splat(size), tilt * Quat::from_rotation_y(turn.to_radians()), Vec3::new(p.x, y - t.sink * size, p.y)), i < 1000));
            *tally.entry(&t.what).or_default() += 1;
            true
        };
        for (i, a) in t.at.iter().enumerate() {
            ensure!((2..=4).contains(&a.len()), "{}: a place in `at` is [x, z], [x, z, turn] or [x, z, turn, size]", t.what);
            ensure!(put(i, Vec2::new(a[0], a[1]), a.get(2).copied().unwrap_or(0.0), a.get(3).copied().unwrap_or(1.0)), "{}: there is no ground at {}, {}", t.what, a[0], a[1]);
        }
        if t.count == 0 {
            continue;
        }
        let [x0, z0, x1, z1] = t.within.with_context(|| format!("{}: `count` needs `within = [x, z, x, z]`", t.what))?;
        let likely = t.likely.as_ref().map(|f| Formula::parse(f).and_then(|f| f.bind(&Plain(seed))).map(|f| Field::new(&f))).transpose().map_err(|e| anyhow::anyhow!("{}: where: {e}", t.what))?;
        let mut taken: HashMap<(i32, i32), Vec<Vec2>> = HashMap::new();
        for i in 0..t.count {
            let r = |n: u64| chance(seed ^ (i as u64) << 8 ^ n);
            let p = Vec2::new(x0 + (x1 - x0) * r(1), z0 + (z1 - z0) * r(2));
            if let Some(f) = &likely {
                let Some((y, n)) = under(p.x, p.y) else { continue };
                if f.num(&Place { element: splitmix64(i as u64), ..Default::default() }.at(Vec3::new(p.x, y, p.y)).facing(n)) <= r(3) {
                    continue;
                }
            }
            if t.apart > 0.0 {
                let cell = (p / t.apart).floor().as_ivec2();
                let close = |c: (i32, i32)| taken.get(&c).is_some_and(|l| l.iter().any(|q| q.distance(p) < t.apart));
                if (-1..=1).any(|x| (-1..=1).any(|y| close((cell.x + x, cell.y + y)))) {
                    continue;
                }
                taken.entry((cell.x, cell.y)).or_default().push(p);
            }
            put(1000 + i, p, 360.0 * r(4), t.size[0] + (t.size[1] - t.size[0]) * r(5));
        }
    }

    let eye = Vec3::from(scene.camera.eye);
    let eye = Vec3::new(eye.x, under(eye.x, eye.z).map_or(0.0, |g| g.0) + eye.y, eye.z);
    let cam = Camera { eye, target: scene.camera.to.into(), fov_y_deg: scene.camera.fov };
    let tan = (cam.fov_y_deg.to_radians() * 0.5).tan();
    let look_at = (cam.target - cam.eye).normalize_or(Vec3::NEG_Z);
    let wide = scene.size[0] as f32 / scene.size[1].max(1) as f32;
    let bounds: Vec<(Vec3, Vec3)> = grown.par_iter().map(|a| a.drawn_bounds()).collect();
    let weight: Vec<usize> = grown.iter().map(|a| a.effective_triangles()).collect();
    let mut seen: Vec<(Placed, f32)> = Vec::new();
    if ground.is_some() {
        seen.push((Placed { what: 0, at: Mat4::IDENTITY, drawn: Representation::Instanced, own: 0.1, inked: false }, 1.0));
    }
    let all = stands.len();
    for (what, at, by_hand) in stands {
        let (lo, hi) = bounds[what];
        let size = at.x_axis.truncate().length();
        let (mid, r) = (at.transform_point3((lo + hi) * 0.5), (hi - lo).length() * 0.5 * size);
        let to = mid - cam.eye;
        let far = to.length();
        // What stands behind the eye or beside the picture, too far to throw a shadow into it, is left out.
        if to.dot(look_at) < -2.0 * r - 10.0 || (far > r * 4.0 + 20.0 && to.normalize().dot(look_at) < (wide * tan).hypot(1.0).recip() * 0.8 - r / far) {
            continue;
        }
        let share = (hi.y - lo.y) * size / (2.0 * tan * far.max(0.1));
        seen.push((Placed { what, at, drawn: Representation::Instanced, own: 2.0 * r, inked: share > if by_hand { 0.05 } else { 0.5 } }, share));
    }
    // Only what is heavy and small in the picture needs its levels of detail.
    const LARGE: f32 = 0.35;
    let simple = |p: &(Placed, f32)| p.1 < LARGE && weight[p.0.what] > 20_000;
    let mut needs: Vec<usize> = seen.iter().filter(|p| simple(p)).map(|p| p.0.what).collect();
    needs.sort_unstable();
    needs.dedup();
    for what in needs {
        grown[what] = grow(&wanted[what].0, wanted[what].1, tex_res, true);
    }
    for p in &mut seen {
        if let (true, Some(l)) = (simple(p), &grown[p.0.what].lods) {
            let level = if p.1 > 0.08 { 0 } else if p.1 > 0.03 { 1 } else { 2 };
            p.0.drawn = Representation::Lod(level.min(l.levels.len() - 1));
        }
    }
    let triangles: usize = seen.iter().map(|(p, _)| match (p.drawn, &grown[p.what].lods) {
        (Representation::Lod(l), Some(s)) => s.levels[l].mesh.triangle_count(),
        _ => weight[p.what],
    }).sum();
    let placed: Vec<Placed> = seen.into_iter().map(|p| p.0).collect();
    let grew = started.elapsed().as_secs_f32();
    let renderer = SylvaRenderer::new_headless()?;
    let things: Vec<_> = grown.iter().map(|a| renderer.upload_asset(a)).collect();
    let settings = RenderSceneSettings { sun_azimuth_deg: scene.sun.from, sun_elevation_deg: scene.sun.high, shadow_reach: scene.shadows, ..Default::default() };
    let picture = renderer.render_scene(&things, &placed, &cam, scene.size[0], scene.size[1], scene.clouds, &settings)?;
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    picture.save(out).with_context(|| format!("cannot write {}", out.display()))?;
    let mut tally: Vec<_> = tally.into_iter().collect();
    tally.sort();
    println!("Wrote {}: {} of {} things in view, {:.1}M triangles, grown in {grew:.1} s, {:.1} s in all.", out.display(), placed.len() - usize::from(ground.is_some()), all, triangles as f32 / 1e6, started.elapsed().as_secs_f32());
    println!("{}", tally.iter().map(|(n, c)| format!("{c} {}", PathBuf::from(n).file_stem().unwrap_or_default().to_string_lossy())).collect::<Vec<_>>().join(", "));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ground_knows_its_height_and_slope() {
        // A slope that rises by half a metre for each metre to the right.
        let m = MeshData {
            positions: [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)].map(|(x, z)| Vec3::new(x, 0.5 * x, z)).to_vec(),
            indices: vec![0, 2, 1, 0, 3, 2],
            ..Default::default()
        };
        let g = Ground::new(&m);
        let (y, n) = g.at(3.0, 1.0).unwrap();
        assert!((y - 1.5).abs() < 1e-4 && n.y > 0.0 && (n.x / n.y + 0.5).abs() < 1e-4, "{y} {n}");
        assert!(g.at(4.5, 1.0).is_none() && g.at(-0.1, 1.0).is_none());
    }

    #[test]
    fn the_example_and_the_guide_can_be_read() {
        let scene: Scene = toml::from_str(include_str!("../../../scenes/meadow/meadow.toml")).unwrap();
        assert!(scene.ground.is_some() && scene.things.len() > 5);
        let guide = include_str!("../../../docs/guide/scene.md");
        let text = guide.split("```toml").nth(1).unwrap().split("```").next().unwrap();
        let scene: Scene = toml::from_str(text).unwrap();
        for t in &scene.things {
            assert!(t.likely.as_ref().is_none_or(|f| Formula::parse(f).unwrap().bind(&Plain(1)).is_ok()));
            load_from_path_or_id(&t.what).unwrap();
        }
    }
}
