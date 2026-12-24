//! Cushion mosses: firm domes, often several merged into one, packed with leafy shoots that stand square to the surface.

use crate::families::add_tube;
use crate::parts::{Plant, Row, along, arch, lamina, shell};
use glam::{Quat, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};
use sylva_core::{LineageRng, MeshData, PlantGraph, PrototypeMesh, Season, SpeciesRecipe};

const GOLDEN: f32 = 2.399_963;
/// Latitudes between which a dome is built, and above which shoots stand on it.
const FOOT: f32 = -0.70;
const LOWEST: f32 = -0.35;

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let form = &recipe.cushion;
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0xC054);
    let old = age.min(1.2);
    // The cushion grows by adding shoots: its leaves are nearly as long from the start.
    let long = recipe.foliage.leaf_length * (0.75 + 0.25 * old.min(1.0));
    let spread = recipe.growth.crown_radius * (0.12 + 0.88 * old.powf(0.9));
    let height = (recipe.growth.height * (0.28 + 0.72 * old.powf(0.7))).min(spread * 1.1);
    let domes = lay_out(spread - long * 0.8, (height - long * 1.2).max(height * 0.4), form.domes, age, &mut rng);

    let peat = Vec3::from_array(recipe.bark.base_color);
    for d in &domes {
        let (rings, sides) = if d.axes.x < 0.03 || draft { (9, 20) } else { (17, 44) };
        let angle = |i: usize| FOOT + (FRAC_PI_2 - 0.08 - FOOT) * i as f32 / (rings - 1) as f32;
        let ends = [Vec3::new(d.middle.x, d.point(on_sphere(FOOT, 0.0)).y - 0.001, d.middle.z), d.point(Vec3::Y)];
        let point = |i: usize, s: usize| d.point(on_sphere(angle(i), s as f32 * TAU / sides as f32));
        let uv = |i: usize, s: usize| Vec2::new(s as f32 / sides as f32, i as f32 / rings as f32);
        shell(&mut plant.body, rings, sides, ends, 0, point, |_, _| peat, uv, |_| 0.0);
    }

    let shoots: Vec<_> = (0..if draft { 2 } else { 6 })
        .map(|k| {
            let mut r = plant.lineage.child(k, 0x5007).rng(1);
            let (stem, leaves) = shoot(recipe, long, season, draft, &mut r);
            plant.part("Shoot", stem, leaves, MeshData::default())
        })
        .collect();
    let mut feet = Vec::new();
    for (j, d) in domes.iter().enumerate() {
        let (count, latitude) = d.even_spread(form.spacing);
        for i in 0..count {
            let jitter = |rng: &mut LineageRng| rng.range(-0.3, 0.3) * form.spacing;
            let up = (latitude((i as f32 + 0.5) / count as f32) + jitter(&mut rng) / d.axes.y).min(1.55);
            let q = on_sphere(up, i as f32 * GOLDEN + jitter(&mut rng) / (d.axes.x * up.cos().max(0.1)));
            let foot = d.point(q);
            // Where domes meet, each stops at the other's surface.
            if foot.y < 0.0015 || domes.iter().enumerate().any(|(k, o)| k != j && o.level(foot) < 0.90) {
                continue;
            }
            let astray = Vec3::new(rng.signed(), rng.signed(), rng.signed()) * 0.20;
            let out = ((q / d.axes).normalize() + astray).normalize();
            let turn = Quat::from_rotation_arc(Vec3::Y, out) * Quat::from_rotation_y(rng.range(0.0, TAU));
            // Neighbours are of one shade, which drifts over the cushion.
            let tint = 0.45 * (foot.x * 71.0 + d.phase[0]).sin() * (foot.z * 58.0 + d.phase[1]).cos() + rng.range(-0.4, 0.4);
            plant.place(shoots[i % shoots.len()], foot, turn, rng.range(0.84, 1.14), tint, rng.range(0.0, TAU));
            feet.push((foot, out));
        }
    }

    let capsules = (recipe.own("capsules", form.capsules) * old).round().max(0.0) as usize;
    if capsules > 0 && !feet.is_empty() {
        let kinds: Vec<_> = (0..if draft { 1 } else { 4 })
            .map(|k| {
                let mut r = plant.lineage.child(k, 0xCA75).rng(1);
                let mesh = capsule(recipe, long, &mut r);
                plant.part("Capsule", MeshData::default(), MeshData::default(), mesh)
            })
            .collect();
        for i in 0..capsules {
            let (foot, out) = feet[rng.range_u32(0, feet.len() as u32 - 1) as usize];
            // Stalks turn up toward the light.
            let turn = Quat::from_rotation_arc(Vec3::Y, (out + Vec3::Y * 0.8).normalize()) * Quat::from_rotation_y(rng.range(0.0, TAU));
            plant.place(kinds[i % kinds.len()], foot, turn, rng.range(0.8, 1.2), rng.range(-0.5, 0.5), rng.range(0.0, TAU));
        }
    }
    plant.finish(recipe.growth.trunk_radius)
}

fn on_sphere(latitude: f32, turn: f32) -> Vec3 {
    Vec3::new(latitude.cos() * turn.cos(), latitude.sin(), latitude.cos() * turn.sin())
}

/// A squat ball half sunk in the ground, a little uneven.
struct Dome {
    middle: Vec3,
    axes: Vec3,
    phase: [f32; 4],
}

impl Dome {
    fn new(at: Vec3, radius: f32, height: f32, rng: &mut LineageRng) -> Self {
        // Widest a little above the ground, so that the edge is crisp.
        let low = height * 0.25;
        let phase = std::array::from_fn(|_| rng.range(0.0, TAU));
        Self { middle: at + Vec3::Y * low, axes: Vec3::new(radius, height - low, radius), phase }
    }

    /// The surface in the direction `q` from the middle.
    fn point(&self, q: Vec3) -> Vec3 {
        let p = &self.phase;
        let swell = (q.x * 3.1 + q.z * 2.3 + p[0]).sin() + (q.z * 4.3 - q.x * 1.7 + q.y * 2.0 + p[1]).sin();
        let dent = (q.x * 9.0 + p[2]).sin() * (q.z * 8.0 + p[3]).sin();
        self.middle + q * self.axes * (1.0 + 0.04 * swell + 0.02 * dent)
    }

    /// Below 1 inside, above 1 outside.
    fn level(&self, p: Vec3) -> f32 {
        ((p - self.middle) / self.axes).length_squared()
    }

    /// How many shoots fit at this distance, and the latitude below which a given share of them stands.
    fn even_spread(&self, spacing: f32) -> (usize, impl Fn(f32) -> f32) {
        const STEPS: usize = 96;
        let latitude = |i: f32| LOWEST + (FRAC_PI_2 - LOWEST) * i / STEPS as f32;
        let mut area = vec![0.0f32];
        for i in 0..STEPS {
            let (s, c) = latitude(i as f32 + 0.5).sin_cos();
            let band = Vec2::new(self.axes.x * s, self.axes.y * c).length() * (FRAC_PI_2 - LOWEST) / STEPS as f32;
            area.push(area[i] + band * TAU * self.axes.x * c);
        }
        let all = area[STEPS];
        let find = move |share: f32| {
            let i = area.partition_point(|a| *a < share * all).clamp(1, STEPS);
            latitude((i - 1) as f32 + (share * all - area[i - 1]) / (area[i] - area[i - 1]).max(1e-12))
        };
        ((all / (spacing * spacing)) as usize, find)
    }
}

/// One dome while young; later a large one with smaller ones grown into its side, and a few new ones beside it.
fn lay_out(spread: f32, height: f32, most: u32, age: f32, rng: &mut LineageRng) -> Vec<Dome> {
    let ground = |a: f32| Vec3::new(a.cos(), 0.0, a.sin());
    let merged = if age < 0.35 { 0 } else { rng.range_u32(1, most.max(1)) - 1 };
    let turn = rng.range(0.0, TAU);
    let main = spread * if merged == 0 { 1.0 } else { rng.range(0.70, 0.86) };
    let mut domes = vec![Dome::new(ground(turn) * (spread - main), main, height, rng)];
    for _ in 0..merged {
        let r = spread * rng.range(0.38, 0.60);
        let at = ground(turn + TAU * 0.5 + rng.range(-1.5, 1.5)) * (spread - r);
        let tall = height * (r / main).powf(0.6) * rng.range(0.85, 1.0);
        domes.push(Dome::new(at, r, tall, rng));
    }
    if age > 0.5 {
        for _ in 0..rng.range_u32(0, 2) {
            let r = rng.range(0.007, 0.015);
            domes.push(Dome::new(ground(rng.range(0.0, TAU)) * (spread + r * rng.range(0.6, 1.4)), r, r * 0.8, rng));
        }
    }
    domes
}

/// The top of a shoot: a short stem crowded with channelled leaves, the outer ones leaning out, the inner ones upright.
fn shoot(recipe: &SpeciesRecipe, long: f32, season: Season, draft: bool, rng: &mut LineageRng) -> (MeshData, MeshData) {
    let form = &recipe.cushion;
    let (mut stem, mut leaves) = (MeshData::default(), MeshData::default());
    let (green, tip) = (recipe.foliage.color_for_season(season), Vec3::from_array(form.tip_color));
    // Dry leaves turn whitish from the tip down, wet ones are green.
    let dry = match season {
        Season::Summer => 0.85,
        Season::Winter => 0.65,
        Season::Spring | Season::Autumn => 0.50,
    };
    let tall = long * 0.45;
    let peat = Vec3::from_array(recipe.bark.base_color);
    let line = [-0.35 * long, tall * 0.4, tall].map(|y| Vec3::Y * y);
    add_tube(&mut stem, &line, &[long * 0.06, long * 0.055, long * 0.035], peat, green * 0.6, 5, 0, true);
    let count = if draft { form.leaves / 2 } else { form.leaves }.max(3);
    let steps = if draft { 3 } else { 5 };
    for k in 0..count {
        let u = k as f32 / (count - 1) as f32;
        let turn = Quat::from_rotation_y(k as f32 * GOLDEN + rng.range(-0.25, 0.25));
        let lean = form.splay * (1.0 - 0.87 * u.powf(0.9)) + rng.range(-0.12, 0.12);
        let bend = form.curl * rng.range(0.4, 1.3) * (1.0 - 0.5 * u);
        let l = long * (1.0 - 0.2 * u * u) * rng.range(0.85, 1.12);
        // The margins are raised, so the leaf looks narrower than it is laid flat.
        let half = 0.5 * recipe.foliage.leaf_width * rng.range(0.85, 1.1) / form.channel.hypot(1.0);
        let mut at = Vec3::Y * (tall * (1.25 * u - 0.25));
        let rows: Vec<Row> = (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                let (s, c) = (lean + bend * (t - 0.35)).sin_cos();
                if i > 0 {
                    at += turn * Vec3::new(0.0, c, s) * (l / steps as f32);
                }
                let taper = 1.0 - ((t - 0.35).max(0.0) / 0.65).powi(4);
                let w = if i == steps { 0.0 } else { half * (0.75 + 0.25 * (t / 0.3).min(1.0)) * taper };
                Row { at, side: turn * Vec3::X, up: turn * Vec3::new(0.0, s, -c), left: w, right: w }
            })
            .collect();
        let shade = rng.range(0.94, 1.06);
        let color = |t: f32, s: f32| {
            let c = (green * (0.40 + 0.60 * (t * 2.2).min(1.0))).lerp(tip, dry * ((t - 0.35) / 0.65).clamp(0.0, 1.0));
            c * (shade * (0.86 + 0.14 * s.abs()))
        };
        lamina(&mut leaves, &rows, form.channel, 1, color, |t| 0.1 * t);
    }
    (stem, leaves)
}

/// A spore capsule: a small curved urn with a beaked lid, nodding on a wiry stalk.
fn capsule(recipe: &SpeciesRecipe, long: f32, rng: &mut LineageRng) -> MeshData {
    let form = &recipe.cushion;
    let mut m = MeshData::default();
    let brown = Vec3::from_array(recipe.accent_color.unwrap_or([0.16, 0.045, 0.018]));
    // It stands in the cushion, and its length counts from the tips of the shoots' stems.
    let foot = Vec3::Y * (long * -0.2);
    let height = form.stalk_length * rng.range(0.7, 1.3) + long * 0.65;
    let stalk: Vec<Vec3> = arch(FRAC_PI_2, rng.range(0.5, 1.0), 3.5, height, 8).into_iter().map(|p| foot + p).collect();
    add_tube(&mut m, &stalk, &[0.00014; 9], brown * 1.5, brown * 1.2, 5, 2, false);
    let (top, d) = along(&stalk, 1.0);
    let size = form.capsule_length;
    let nod = d.y.atan2(d.z);
    let body: Vec<Vec3> = arch(nod, 0.9, 1.0, size, 5).into_iter().map(|p| top - d * (size * 0.08) + p).collect();
    let (rings, sides) = (body.len(), 8);
    let radius = [0.10, 0.17, 0.21, 0.20, 0.17, 0.13].map(|r| r * size);
    let point = |i: usize, s: usize| {
        let (_, d) = along(&body, i as f32 / (rings - 1) as f32);
        let a = s as f32 * TAU / sides as f32;
        body[i] + (Vec3::X * a.cos() + Vec3::X.cross(d) * a.sin()) * radius[i]
    };
    let (_, last) = along(&body, 1.0);
    let ends = [body[0] - d * (size * 0.10), body[rings - 1] + last * (size * 0.38)];
    let color = |i: usize, _: usize| if i + 2 < rings { brown } else { brown * 1.6 };
    shell(&mut m, rings, sides, ends, 2, point, color, |i, s| Vec2::new(s as f32 / sides as f32, i as f32 * 0.1), |_| 0.1);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shoots_stand_on_the_cushion_and_grow_in_number_not_in_size() {
        let recipe = SpeciesRecipe::from_toml(include_str!("../../../recipes/forest_moss_cushion.toml")).unwrap();
        let of = |age: f32| build(&recipe.individual(5), 5, age, Season::Summer, false);
        let ((young, _, small), (grown, _, large)) = (of(0.15), of(1.0));
        assert!(grown.organs.len() > young.organs.len() * 6, "{} {}", young.organs.len(), grown.organs.len());
        let tall = |p: &PrototypeMesh| p.foliage.positions.iter().map(|v| v.y).fold(0.0, f32::max);
        assert!(tall(&small[0]) > tall(&large[0]) * 0.6);
        assert!(grown.bounds_max.y < 0.12 && large.iter().all(|p| p.foliage.positions.iter().all(|v| v.is_finite())));
    }
}
