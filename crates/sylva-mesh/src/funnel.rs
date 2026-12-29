//! Funnel-shaped mushrooms whose cap flows into the stem, with blunt, forked ridges running down it, in groups of all sizes.

use sylva_core::formula::smooth;
use crate::parts::{Plant, shell, smooth_normals};
use glam::{Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use sylva_core::{LineageRng, MeshData, PlantGraph, PrototypeMesh, Season, SpeciesRecipe};

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let form = &recipe.funnel;
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0xF077);
    // Spring brings the first buttons.
    let ripe = (0.3 + 0.7 * age) * if season == Season::Spring { 0.4 } else { 1.0 };
    let number = rng.range_u32(form.count[0], form.count[1]).max(3) as f32 * (0.4 + 0.6 * age.min(1.0));
    // One mushroom of each stage, then others at random, the largest first.
    let mut stages = vec![rng.range(0.82, 1.0), rng.range(0.55, 0.75), rng.range(0.12, 0.30)];
    while stages.len() < number.round() as usize {
        stages.push(rng.range(0.15, 1.0));
    }
    stages.sort_by(|a, b| b.total_cmp(a));
    let mut standing: Vec<Standing> = Vec::new();
    for (i, stage) in stages.iter().enumerate() {
        let mut r = plant.lineage.child(i as u32, 0xF0CA).rng(1);
        let (mesh, size) = fruit_body(recipe, (stage * ripe).min(1.0), rng.range(0.82, 1.15), draft, &mut r);
        let Some(s) = find_place(&standing, size, recipe.growth.crown_radius, &mut rng) else { continue };
        let part = plant.part("FruitBody", MeshData::default(), MeshData::default(), mesh);
        let toward = (s.top - s.foot).normalize();
        let turn = Quat::from_rotation_arc(Vec3::Y, toward) * Quat::from_rotation_y(rng.range(0.0, TAU));
        plant.place(part, s.foot, turn, 1.0, rng.range(-0.3, 0.3), rng.range(0.0, TAU));
        standing.push(s);
    }
    plant.finish(recipe.growth.trunk_radius)
}

#[derive(Clone, Copy)]
struct Size {
    height: f32,
    cap_r: f32,
    stem_r: f32,
}

/// A mushroom in its place; `top` is the middle of its cap.
struct Standing {
    foot: Vec3,
    top: Vec3,
    size: Size,
    /// Not beside another: the next may join it.
    first: bool,
}

/// A free place: mostly right beside another one, leaning away from it, otherwise alone.
fn find_place(standing: &[Standing], size: Size, spread: f32, rng: &mut LineageRng) -> Option<Standing> {
    let firsts: Vec<&Standing> = standing.iter().filter(|s| s.first).collect();
    for k in 0..90 {
        let turn = rng.range(0.0, TAU);
        let lone = standing.is_empty() || k > 50 || (standing.len() > 1 && firsts.len() < 3 && rng.chance(0.3));
        let out = Vec3::new(turn.cos(), 0.0, turn.sin());
        let (foot, lean) = if standing.is_empty() {
            (Vec3::ZERO, rng.range(0.0, 0.15))
        } else if lone {
            let a = rng.range(0.0, TAU);
            (Vec3::new(a.cos(), 0.0, a.sin()) * ((spread - size.cap_r).max(size.cap_r) * rng.range(0.45, 1.0)), rng.range(0.0, 0.22))
        } else {
            let beside = firsts[rng.range_u32(0, firsts.len() as u32 - 1) as usize];
            (beside.foot + out * ((beside.size.stem_r + size.stem_r) * rng.range(0.8, 1.2)), rng.range(0.12, 0.50))
        };
        let top = foot + (out * lean.sin() + Vec3::Y * lean.cos()) * size.height;
        let s = Standing { foot, top, size, first: lone };
        if standing.iter().all(|other| are_clear(&s, other)) {
            return Some(s);
        }
    }
    None
}

/// Whether two caps miss each other: side by side, or the lower one well under the rim of the higher and clear of its stem.
fn are_clear(a: &Standing, b: &Standing) -> bool {
    let flat = |v: Vec3| Vec2::new(v.x, v.z).length();
    if flat(a.top - b.top) > (a.size.cap_r + b.size.cap_r) * 0.94 {
        return true;
    }
    let (low, high) = if a.top.y < b.top.y { (a, b) } else { (b, a) };
    let stem = high.foot.lerp(high.top, low.top.y / high.top.y);
    high.top.y - low.top.y > high.size.cap_r * 0.30 + 0.006 && flat(low.top - stem) > low.size.cap_r + high.size.stem_r * 1.5
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A line through points in the plane of radius and height, followed by its length.
struct Outline {
    points: Vec<Vec2>,
    lengths: Vec<f32>,
}

impl Outline {
    fn new(points: Vec<Vec2>) -> Self {
        let mut lengths = vec![0.0f32];
        for w in points.windows(2) {
            lengths.push(lengths[lengths.len() - 1] + w[0].distance(w[1]));
        }
        Self { points, lengths }
    }

    fn at(&self, s: f32) -> Vec2 {
        let i = self.lengths.partition_point(|l| *l <= s).clamp(1, self.points.len() - 1);
        let (a, b) = (self.lengths[i - 1], self.lengths[i]);
        self.points[i - 1].lerp(self.points[i], ((s - a) / (b - a).max(1e-9)).clamp(0.0, 1.0))
    }

    /// The way out of the flesh.
    fn out(&self, s: f32) -> Vec2 {
        let d = (self.at(s + 0.0006) - self.at(s - 0.0006)).normalize_or(Vec2::Y);
        Vec2::new(d.y, -d.x)
    }
}

/// A mushroom at stage `g`: 0 = button, 0.35 = round cap with a rolled rim, 1 = wide funnel with a waved rim.
fn fruit_body(recipe: &SpeciesRecipe, g: f32, size: f32, draft: bool, rng: &mut LineageRng) -> (MeshData, Size) {
    let form = &recipe.funnel;
    let mut m = MeshData::default();
    let height = recipe.growth.height * size * (0.30 + 0.70 * smooth(g / 0.8));
    let cap_r = recipe.own("cap_diameter", form.cap_diameter) * 0.5 * size * (0.22 + 0.78 * smooth(g / 0.9).powf(0.9));
    let stem_r = recipe.own("stem_diameter", form.stem_diameter) * 0.5 * size * (0.72 + 0.28 * g);
    let sink = 0.008 * size;
    let open = smooth((g - 0.25) / 0.6);

    // The cap's upper side from the middle to the rim: a young one bends down all the way, a grown one rises out of a hollow
    // and turns down only at the rim.
    let n = if draft { 8 } else { ((cap_r / 0.0016) as usize).clamp(8, 16) };
    let curl = rng.range(0.8, 1.2);
    let mut top = vec![Vec2::ZERO];
    for i in 0..n {
        let t = (i as f32 + 0.5) / n as f32;
        let young = -2.0 * t.powf(1.4);
        let grown = form.hollow * 1.15 * smooth(t / 0.22) * (1.0 - smooth((t - 0.18) / 0.75)) + 0.12 - curl * 1.5 * t.powi(7);
        top.push(top[i] + Vec2::from_angle(mix(young, grown, open)) / n as f32);
    }
    let widest = top.iter().map(|p| p.x).fold(0.0, f32::max);
    top.iter_mut().for_each(|p| *p *= cap_r / widest);
    let highest = top.iter().map(|p| p.y).fold(f32::MIN, f32::max);
    top.iter_mut().for_each(|p| p.y += height - highest);
    let along = |i: usize| (top[(i + 1).min(n)] - top[i.saturating_sub(1)]).normalize_or(Vec2::X);
    let below = |d: Vec2| Vec2::new(d.y, -d.x);
    let thick = |r: f32| cap_r * (0.085 + 0.05 * (1.0 - open) + 0.10 * (1.0 - r / cap_r).max(0.0));
    let (d, t) = (along(n), thick(top[n].x));
    let rim = [(0.30, 0.22), (0.34, 0.60), (0.05, 0.95)].map(|(on, down)| top[n] + d * (t * on) + below(d) * (t * down));

    // The underside follows the upper one, then runs down into the stem in one sweep: a cone in some, a trumpet in others.
    let cone = rng.range(0.35, 1.0) * open;
    let join = (stem_r * 1.9).max(cap_r * mix(0.55, 0.80, cone));
    let under: Vec<Vec2> = (1..n).rev().map(|i| top[i] + below(along(i)) * thick(top[i].x)).filter(|p| p.x > join).collect();
    let end = under.last().copied().unwrap_or(rim[2]);
    let nearest = (1..=n).min_by(|&i, &j| (top[i].x - end.x).abs().total_cmp(&(top[j].x - end.x).abs())).unwrap_or(n);
    let arrive = along(nearest);
    let neck = Vec2::new(stem_r, (end.y - (end.x - stem_r) * mix(0.55, 1.15, open) - stem_r * 0.7).max(height * 0.24));
    let reach = neck.distance(end);
    let (stem_rings, sweep_rings) = if draft { (5, 5) } else { (9, 12) };
    let mut outer: Vec<Vec2> = (0..stem_rings)
        .map(|i| {
            let t = i as f32 / (stem_rings - 1) as f32;
            Vec2::new(stem_r * (0.74 + 0.26 * smooth(t * 1.2)) * (0.45 + t * 6.0).min(1.0).sqrt(), mix(-sink, neck.y, t))
        })
        .collect();
    for i in 1..sweep_rings {
        let t = i as f32 / sweep_rings as f32;
        let (t2, t3) = (t * t, t * t * t);
        let leave = Vec2::Y * (reach * mix(1.0, 0.70, cone));
        let turn = arrive * (reach * mix(0.9, 0.7, cone));
        outer.push(neck * (2.0 * t3 - 3.0 * t2 + 1.0) + leave * (t3 - 2.0 * t2 + t) + end * (3.0 * t2 - 2.0 * t3) + turn * (t3 - t2));
    }
    outer.extend(under.iter().rev());
    let outside = outer.len();
    let mut line = outer.clone();
    line.extend(rim.iter().rev());
    line.extend(top[1..].iter().rev());

    // What makes each one lopsided: a waved and lobed rim, folds, an off-centre cap and a bent stem.
    let phase: [f32; 8] = std::array::from_fn(|_| rng.range(0.0, TAU));
    let wave = form.wave * smooth((g - 0.2) / 0.6) * rng.range(0.75, 1.2);
    let folds: Vec<[f32; 3]> = (0..rng.range_u32(0, 3))
        .map(|_| [rng.range(0.0, TAU), rng.range(0.18, 0.36), rng.range(0.07, 0.20)])
        .collect();
    let (bow, bow_to) = (rng.range(0.0, 0.16) * height, Vec2::from_angle(rng.range(0.0, TAU)));
    let (tilt, tilt_to, aside) = (rng.range(0.02, 0.20), Vec2::from_angle(rng.range(0.0, TAU)), rng.range(0.0, 0.16));
    let oval = rng.range(0.86, 1.0);
    let place = |p: Vec2, a: f32| {
        let q = (p.x / cap_r).clamp(0.0, 1.1);
        let (far, edge) = (wave * q.powf(2.2), q.powi(4));
        let s = |k: f32, i: usize| (a * k + phase[i]).sin();
        let mut lift = 0.13 * s(2.0, 0) + 0.10 * s(3.0, 1) + 0.075 * s(5.0, 2) + (0.035 * s(9.0, 3) + 0.020 * s(16.0, 5)) * edge;
        let mut wide = 0.05 * s(2.0, 4) + 0.06 * s(3.0, 5) + 0.045 * s(5.0, 6) + (0.022 * s(11.0, 7) + 0.014 * s(19.0, 2)) * edge;
        for [at, half, deep] in &folds {
            let off = (a - at + PI).rem_euclid(TAU) - PI;
            let b = deep * (-(off / half).powi(2)).exp();
            wide -= b * q;
            lift += b * 0.5;
        }
        let flat = Vec2::new(a.cos(), a.sin() * mix(oval, 1.0, q.min(1.0))) * (p.x * (1.0 + far * wide)) + tilt_to * (aside * cap_r * far);
        let y = p.y + far * lift * cap_r + tilt * far * flat.dot(tilt_to);
        let flat = flat + bow_to * (bow * ((p.y / height).clamp(0.0, 1.0) * 2.6).sin());
        Vec3::new(flat.x, y, flat.y)
    };

    let fresh = Vec3::from_array(recipe.accent_color.unwrap_or([0.76, 0.37, 0.03]));
    let ridge_color = Vec3::from_array(form.ridge_color);
    let stem_color = Vec3::from_array(recipe.bark.base_color);
    let foot_color = Vec3::from_array(form.foot_color);
    // Old caps bleach a little.
    let skin = fresh.lerp(ridge_color, rng.range(0.0, 0.25) * open);
    let soil = Vec3::new(0.085, 0.058, 0.036);
    let sides = if draft { 32 } else { ((TAU * cap_r / 0.0016) as usize).clamp(48, 128) };
    let color = |i: usize, s: usize| {
        let (p, a) = (line[i], s as f32 * TAU / sides as f32);
        let q = p.x / cap_r;
        let base = if i < outside {
            let c = foot_color.lerp(stem_color, smooth(p.y / (0.35 * height)));
            let c = c.lerp(ridge_color * 0.62, smooth((p.y - neck.y * 0.75) / (height * 0.25)));
            soil.lerp(c, 0.25 + 0.75 * smooth((p.y + 0.001) / 0.005))
        } else {
            let c = (skin * (0.80 + 0.25 * q)).lerp(ridge_color, 0.35 * q.powi(6));
            // The hollow is deeper in colour.
            c.lerp(skin * Vec3::new(0.78, 0.62, 0.50), open * (1.0 - smooth(q / 0.35)))
        };
        base * (1.0 + 0.06 * (a * 3.0 + phase[0] + q * 5.0).sin() + 0.05 * (a * 7.0 - q * 9.0).sin())
    };
    let uv = |i: usize, s: usize| {
        let v = if i < outside { line[i].y / height * 0.5 } else { 0.5 + 0.4 * line[i].x / cap_r };
        Vec2::new(s as f32 / sides as f32, v)
    };
    let ends = [place(Vec2::new(0.0, -sink - 0.001), 0.0), place(top[0], 0.0)];
    shell(&mut m, line.len(), sides, ends, 2, |i, s| place(line[i], s as f32 * TAU / sides as f32), color, uv, |_| 0.05);

    // The smallest buttons have no ridges yet.
    if g > 0.10 {
        outer.push(rim[2]);
        let outer = Outline::new(outer);
        let ridges = Ridges {
            start: outer.lengths[stem_rings - 1] - form.ridge_run * neck.y,
            run: form.ridge_run * neck.y,
            spacing: form.ridge_spacing * if draft { 2.0 } else { 1.0 },
            tall: form.ridge_height * size.sqrt(),
            step: if draft { 0.004 } else { 0.0016 },
            wander: [rng.range(0.0, TAU), rng.range(0.0, TAU)],
            colors: [stem_color, ridge_color],
            outer,
        };
        ridges.build(&mut m, stem_r, &place, rng);
    }
    (m, Size { height, cap_r, stem_r })
}

/// Blunt ridges on the underside. Each keeps to its share of the turn, and forks where that has grown too wide.
struct Ridges {
    outer: Outline,
    /// Where the lowest begin, along the outline, and the stretch over which the others follow.
    start: f32,
    run: f32,
    spacing: f32,
    tall: f32,
    step: f32,
    wander: [f32; 2],
    /// On the stem and under the cap.
    colors: [Vec3; 2],
}

struct Branch {
    /// The turn it keeps to, and that of the ridge it leaves.
    at: f32,
    from: Option<f32>,
    share: f32,
    start: f32,
}

impl Ridges {
    fn build(&self, m: &mut MeshData, stem_r: f32, place: &impl Fn(Vec2, f32) -> Vec3, rng: &mut LineageRng) {
        let first = ((TAU * stem_r / (self.spacing * 1.15)).round() as usize).max(12);
        let share = TAU / first as f32;
        let mut todo: Vec<Branch> = (0..first)
            .map(|k| {
                let at = (k as f32 + rng.range(-0.2, 0.2)) * share;
                Branch { at, from: None, share, start: self.start + rng.range(0.0, 0.5) * self.run }
            })
            .collect();
        let end = self.outer.lengths[self.outer.lengths.len() - 1];
        while let Some(b) = todo.pop() {
            let widest = self.spacing * rng.range(1.45, 2.3);
            let stop = end - rng.range(0.0, 0.0012);
            let steps = ((stop - b.start) / self.step).max(0.0) as usize;
            if steps < 3 {
                continue;
            }
            let along = |i: usize| b.start + (stop - b.start) * i as f32 / steps as f32;
            let fork = (3..steps.saturating_sub(2)).find(|&i| b.share * self.outer.at(along(i)).x > widest);
            let places: Vec<f32> = (0..=fork.unwrap_or(steps)).map(along).collect();
            self.ridge(m, &b, &places, if fork.is_some() { f32::INFINITY } else { end + 0.0004 }, place, rng.range(0.93, 1.05));
            if fork.is_some() {
                let start = places[places.len() - 2];
                for side in [-0.25, 0.25] {
                    todo.push(Branch { at: b.at + side * b.share, from: Some(b.at), share: b.share * 0.5, start });
                }
            }
        }
    }

    /// One ridge through `places` along the outline, dying out toward `end`.
    fn ridge(&self, m: &mut MeshData, b: &Branch, places: &[f32], end: f32, place: &impl Fn(Vec2, f32) -> Vec3, tint: f32) {
        let (v0, i0) = (m.positions.len(), m.indices.len());
        let length = self.outer.lengths[self.outer.lengths.len() - 1] - self.start;
        for &s in places {
            let (p, out) = (self.outer.at(s), self.outer.out(s));
            let far = smooth((s - self.start) / length);
            let a = b.from.map_or(b.at, |from| mix(from, b.at, smooth((s - b.start) / 0.006)));
            let sway = (a * 7.0 + s * 420.0 + self.wander[0]).sin() + 0.6 * (a * 13.0 - s * 700.0 + self.wander[1]).sin();
            let a = a + 0.10 * far * sway * self.spacing / p.x.max(0.002);
            let begun = if b.from.is_none() { smooth((s - b.start) / 0.012) } else { 1.0 };
            let rise = begun.min(smooth((end - s) / 0.004));
            let tall = self.tall * rise * (0.75 + 0.5 * far);
            let half = self.spacing * 0.27 * (0.55 + 0.45 * rise) / p.x;
            let color = self.colors[0].lerp(self.colors[1], smooth((s - self.start) / 0.008)) * tint;
            // Rounded on top, with its sides sunk into the flesh; where it dies out all of it dips under.
            for (across, up, light) in [(-1.0, 0.0, 0.55), (-0.6, 0.72, 0.95), (0.0, 1.0, 1.10), (0.6, 0.72, 0.95), (1.0, 0.0, 0.55)] {
                let lift = if up > 0.0 { tall * up - 0.00025 * (1.0 - rise) } else { -0.0004 };
                m.positions.push(place(p + out * lift, a + half * across));
                m.normals.push(Vec3::ZERO);
                m.uvs.push(Vec2::new(b.at * 0.37 + across * 0.02, s * 8.0));
                m.colors.push(color * light);
                m.wind_weights.push(0.05);
                m.mat_ids.push(2);
            }
        }
        for i in 0..places.len() - 1 {
            for k in 0..4 {
                let a = (v0 + i * 5 + k) as u32;
                m.indices.extend([a, a + 6, a + 1, a, a + 5, a + 6]);
            }
        }
        smooth_normals(m, v0, i0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mushrooms_stand_in_the_ground_and_differ() {
        let recipe = SpeciesRecipe::from_toml(include_str!("../../../recipes/chanterelle_cluster.toml")).unwrap();
        for (seed, age) in [(1, 1.0), (2, 1.0), (3, 0.3), (4, 0.05)] {
            let (graph, _, parts) = build(&recipe.individual(seed), seed, age, Season::Autumn, false);
            assert!(graph.organs.len() >= 2 && graph.bounds_min.y < -0.004 && graph.bounds_max.y < 0.12, "{:?}", graph.bounds_max);
            assert!(parts.iter().all(|p| p.accent.positions.iter().all(|v| v.is_finite())));
            assert_ne!(parts[0].accent.positions.len(), parts[parts.len() - 1].accent.positions.len());
        }
    }
}
