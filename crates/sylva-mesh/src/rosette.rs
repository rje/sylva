//! Fleshy rosettes: thick leaves in a golden spiral round a short stem, with offsets and flower stalks.

use crate::families::add_tube;
use crate::noise::grad_fbm2_tile;
use crate::parts::{Plant, along, shell, withered};
use glam::{Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use sylva_core::{FlowerStalkParams, LineageRng, MeshData, PlantGraph, ProtoId, PrototypeMesh, RosetteParams, Season, SpeciesRecipe};

const GOLDEN: f32 = 2.399_963;
/// Leaves are modelled at this many ages, from the bud to the rim, and each age twice.
const AGES: usize = 5;

struct Paint {
    bud: Vec3,
    prime: Vec3,
    old: Vec3,
    edge: Vec3,
    blush: f32,
    tip: Vec3,
    /// Teeth and end spine.
    horn: Vec3,
}

/// Sizes in metres of this plant's largest leaf and of what grows on it.
struct Sizes {
    length: f32,
    width: f32,
    /// Spacing and length.
    teeth: Option<(f32, f32)>,
    spine: f32,
}

/// The parts and measures that the plant shares with its offsets.
struct Kit {
    form: RosetteParams,
    leaves: Vec<ProtoId>,
    dry: Vec<ProtoId>,
    length: f32,
    width: f32,
    /// Height and radius of the stem.
    stem: f32,
    radius: f32,
}

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0x5057);
    let mut form = recipe.rosette.clone().unwrap_or_default();
    let young = form.seedling;
    let ripe = age.min(1.0);
    // Past its prime a plant hardly grows, but keeps adding leaves and offsets.
    let grown = young.length + (1.0 - young.length) * ripe + 0.2 * (age - ripe);
    form.curl[0] += young.curl * (1.0 - ripe) * 0.3;
    form.curl[1] += young.curl * (1.0 - ripe);

    let sizes = Sizes {
        length: recipe.foliage.leaf_length * grown,
        width: recipe.foliage.leaf_width * grown * mix(young.width, 1.0, ripe),
        teeth: form.teeth.map(|t| {
            let sparser = if draft { 6.0 } else { 1.0 };
            (recipe.own("tooth_spacing", t.spacing) * sparser, recipe.own("tooth_length", t.length))
        }),
        spine: recipe.own("end_spine_length", form.end_spine),
    };
    let summer = Vec3::from_array(recipe.foliage.summer_color);
    let turned = recipe.foliage.color_for_season(season) / summer.max(Vec3::splat(0.02));
    let cold = matches!(season, Season::Autumn | Season::Winter);
    let paint = Paint {
        bud: Vec3::from_array(form.bud_color) * turned,
        prime: summer * turned,
        old: Vec3::from_array(form.old_color) * turned,
        edge: Vec3::from_array(form.edge_color) * turned,
        blush: (form.blush * if cold { 1.6 } else { 1.0 }).min(1.0),
        tip: Vec3::from_array(form.tip_color),
        horn: recipe.accent_color.map_or(Vec3::new(0.16, 0.085, 0.045), Vec3::from_array),
    };

    let mut leaves = Vec::new();
    for i in 0..AGES * 2 {
        let x = ((i / 2) as f32 + 0.5) / AGES as f32;
        let mut r = plant.lineage.child(i as u32, 0x1EAF).rng(1);
        let (blade, horn) = leaf(&form, &paint, &sizes, x, false, draft, &mut r);
        leaves.push(plant.part(["LeafBud", "LeafInner", "LeafMiddle", "LeafOuter", "LeafRim"][i / 2], MeshData::default(), blade, horn));
    }
    let mut dry = Vec::new();
    for i in 0..if form.dry > 0 { 2 } else { 0 } {
        let mut r = plant.lineage.child(i, 0xD2D2).rng(1);
        let (blade, horn) = leaf(&form, &paint, &sizes, 1.0, true, draft, &mut r);
        dry.push(plant.part("LeafDry", MeshData::default(), blade, horn));
    }

    // The stem is as tall as it takes for the topmost leaf tips to reach the plant's height.
    let height = recipe.growth.height * grown;
    let stem = stem_for(&form, sizes.length, height).clamp(0.12 * height, 0.65 * height);
    let radius = recipe.growth.trunk_radius * grown;
    let count = recipe.own("leaf_count", form.leaves) * mix(young.leaves, 1.0, age);
    let kit = Kit { form, leaves, dry, length: sizes.length, width: sizes.width, stem, radius };
    let bare = Vec3::from_array(recipe.bark.base_color);
    rosette(&mut plant, &kit, Vec3::ZERO, 1.0, count, bare, &mut rng);

    if let Some(o) = kit.form.offsets
        && age > 0.7
    {
        let number = (recipe.own("offset_count", o.count) * ((age - 0.6) / 0.4).min(2.0)).round() as usize;
        let mut az = rng.range(0.0, TAU);
        for _ in 0..number {
            az += TAU / number as f32 * rng.range(0.8, 1.2);
            let size = rng.range(o.size[0], o.size[1]);
            let away = recipe.growth.crown_radius * grown - (kit.length + radius) * size * rng.range(0.8, 1.05);
            let at = Vec3::new(az.sin(), 0.0, az.cos()) * away.max(radius * 1.5);
            rosette(&mut plant, &kit, at, size, count * o.leaves * (0.5 + 0.5 * size / o.size[1]), bare, &mut rng);
        }
    }
    if let Some(f) = &kit.form.flowers
        && age > 0.6
        && f.seasons.contains(&season)
    {
        let stalks: Vec<ProtoId> = (0..2)
            .map(|i| {
                let mut r = plant.lineage.child(i, 0xF10E).rng(1);
                let mesh = flower_stalk(recipe, f, paint.horn, &mut r);
                plant.part("FlowerStalk", MeshData::default(), MeshData::default(), mesh)
            })
            .collect();
        let first = rng.range(0.0, TAU);
        for k in 0..rng.range_u32(1, f.stalks.max(1)) {
            // Out of the leaf axils halfway up.
            let az = first + k as f32 * GOLDEN;
            let foot = Vec3::new(az.sin() * radius * 0.5, stem * 0.5, az.cos() * radius * 0.5);
            plant.place(stalks[k as usize % 2], foot, Quat::from_rotation_y(az), rng.range(0.88, 1.06), 0.0, rng.range(0.0, TAU));
        }
    }
    plant.finish(radius)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A smooth curve through `points` that never swings past them.
pub(crate) fn curve(points: &[[f32; 2]], t: f32) -> f32 {
    let Some(i) = points.windows(2).position(|w| t <= w[1][0]) else {
        return points.last().map_or(1.0, |p| p[1]);
    };
    let slope = |j: usize| (points[j + 1][1] - points[j][1]) / (points[j + 1][0] - points[j][0]).max(1e-6);
    let steep = |j: usize| {
        let (a, b) = (slope(j.max(1) - 1), slope(j.min(points.len() - 2)));
        if a * b <= 0.0 { 0.0 } else { 2.0 * a * b / (a + b) }
    };
    let ([x0, y0], [x1, y1]) = (points[i], points[i + 1]);
    let h = (x1 - x0).max(1e-6);
    let u = ((t - x0) / h).clamp(0.0, 1.0);
    let (u2, u3) = (u * u, u * u * u);
    (2.0 * u3 - 3.0 * u2 + 1.0) * y0 + (u3 - 2.0 * u2 + u) * h * steep(i) + (3.0 * u2 - 2.0 * u3) * y1 + (u3 - u2) * h * steep(i + 1)
}

/// How grown a leaf is that stands at `x`, from 0 in the bud to 1 at the rim.
fn ripeness(form: &RosetteParams, x: f32) -> f32 {
    1.0 - (1.0 - x).powf(form.matures)
}

fn rise(form: &RosetteParams, x: f32) -> f32 {
    mix(form.rise[0], form.rise[1], x.powf(form.upright)).to_radians()
}

fn curl(form: &RosetteParams, x: f32) -> f32 {
    mix(form.curl[0], form.curl[1], ripeness(form, x)).to_radians()
}

fn share_of_length(form: &RosetteParams, x: f32) -> f32 {
    mix(form.size[0], form.size[1], ripeness(form, x)) * mix(1.0, form.size[2] / form.size[1], smooth((x - 0.5) / 0.5))
}

/// Where on the stem, from 0 at the ground to 1 at the top, the leaf at `x` sits.
fn seat(x: f32) -> f32 {
    0.02 + 0.90 * (1.0 - x).powf(0.8)
}

/// The stem on which the highest leaf tip stands at `height`.
fn stem_for(form: &RosetteParams, length: f32, height: f32) -> f32 {
    let top = |x: f32| {
        let (mut y, mut top) = (0.0f32, 0.0f32);
        for k in 0..8 {
            y += (rise(form, x) + curl(form, x) * (k as f32 + 0.5) / 8.0).sin() / 8.0;
            top = top.max(y);
        }
        top * share_of_length(form, x) * length
    };
    (0..20).map(|i| i as f32 / 19.0).map(|x| (height - top(x)) / seat(x)).fold(f32::MAX, f32::min)
}

/// Radius of the stem at `h` of its height.
fn stem_radius(h: f32) -> f32 {
    (1.0 - h * h).max(0.0).sqrt()
}

/// One stem with its leaves, oldest first.
fn rosette(plant: &mut Plant, kit: &Kit, centre: Vec3, scale: f32, count: f32, bare: Vec3, rng: &mut LineageRng) {
    let (stem, radius, form) = (kit.stem * scale, kit.radius * scale, &kit.form);
    let rows = [-0.12, 0.0, 0.25, 0.5, 0.7, 0.85, 0.95];
    let point = |r: usize, s: usize| {
        let (a, w) = (s as f32 * TAU / 16.0, radius * stem_radius(rows[r]));
        centre + Vec3::new(a.cos() * w, rows[r] * stem, a.sin() * w)
    };
    let ends = [centre - Vec3::Y * (stem * 0.2), centre + Vec3::Y * stem];
    shell(&mut plant.body, rows.len(), 16, ends, 0, point, |_, _| bare, |r, s| Vec2::new(s as f32 / 16.0, r as f32 / 6.0), |_| 0.0);

    let first = rng.range(0.0, TAU);
    let count = (count.round() as usize).max(5);
    let dry = if kit.dry.is_empty() { 0 } else { (form.dry as f32 * scale.sqrt()).round() as usize };
    for i in 0..count + dry {
        let old = i < dry;
        let x = if old { 1.0 } else { 1.0 - (i - dry) as f32 / (count - 1) as f32 };
        let shrunk = if old { rng.range(0.7, 0.95) } else { 1.0 };
        let size = share_of_length(form, x) * scale * (1.0 + form.uneven * rng.range(-0.09, 0.05)) * shrunk;
        let h = seat(x);
        let az = first + i as f32 * GOLDEN + rng.signed() * 0.10 * form.uneven;
        let away = radius * stem_radius(h) * 0.65;
        let foot = Vec3::new(az.sin() * away, h * stem, az.cos() * away);
        // The lowest leaves lie on the ground, not in it.
        let lowest = ((0.2 * kit.width * scale - foot.y) / (kit.length * size)).clamp(-1.0, 1.0).asin() - 0.5 * curl(form, x).min(0.0);
        let up = if old { lowest } else { (rise(form, x) + rng.signed() * 0.10 * form.uneven).max(lowest) };
        let kind = ((x * AGES as f32) as usize).min(AGES - 1) * 2 + rng.range_u32(0, 1) as usize;
        let part = if old { kit.dry[i % 2] } else { kit.leaves[kind] };
        let turn = Quat::from_rotation_y(az) * Quat::from_rotation_x(-up) * Quat::from_rotation_z(rng.signed() * 0.10 * form.uneven);
        plant.place(part, centre + foot, turn, size, rng.range(-0.4, 0.4), rng.range(0.0, TAU));
    }
}

/// A leaf that grows from the origin along +Z with its upper side toward +Y. `x` is its place from bud to rim.
/// Returns the leaf, and its teeth and end spine.
fn leaf(form: &RosetteParams, paint: &Paint, sizes: &Sizes, x: f32, dry: bool, draft: bool, rng: &mut LineageRng) -> (MeshData, MeshData) {
    let (mut blade, mut horn) = (MeshData::default(), MeshData::default());
    let (rings, sides) = if draft { (12, 12) } else { (30, 24) };
    let loose = form.uneven * if dry { 3.0 } else { 1.0 };
    let curl = curl(form, x) + rng.signed() * 0.10 * loose;
    let sideways = rng.signed() * 0.10 * loose;
    let hollow = (mix(form.hollow[0], form.hollow[1], ripeness(form, x)) + if dry { 60.0 } else { 0.0 }).to_radians();
    let full = sizes.width * mix(form.bud_width, 1.0, x);

    // Loops crowd toward the tip, where the outline turns fastest.
    let ways: Vec<f32> = (0..rings).map(|i| 1.0 - (1.0 - i as f32 / (rings - 1) as f32).powf(1.6)).collect();
    let mut at = Vec3::ZERO;
    let mut before = 0.0;
    let mut line = Vec::with_capacity(rings);
    for &t in &ways {
        let mid = 0.5 * (t + before);
        let (a, b) = (curl * mid, sideways * mid);
        at += Vec3::new(b.sin(), a.sin() * b.cos(), a.cos() * b.cos()) * ((t - before) * sizes.length);
        before = t;
        line.push(at);
    }
    let wide: Vec<f32> = ways.iter().map(|&t| (curve(&form.outline, t) * full).max(1e-4)).collect();
    let plump = full * if dry { 0.35 } else { 1.0 };
    let thick: Vec<f32> = ways.iter().zip(&wide).map(|(&t, w)| (curve(&form.thickness, t) * plump).min(w * 1.1)).collect();
    // Angle that the cross-section spans.
    let span = |r: usize| (hollow * (0.35 + 0.65 * smooth(ways[r] * 3.0))).max(0.02);
    let upward = |r: usize| Vec3::new(0.0, (curl * ways[r]).cos(), -(curl * ways[r]).sin());
    let point = |r: usize, s: usize| {
        let a = s as f32 * TAU / sides as f32;
        let (across, up) = (a.cos(), upward(r));
        let round = wide[r] / span(r);
        let phi = across * 0.5 * span(r);
        let normal = up * phi.cos() - Vec3::X * phi.sin();
        let body = a.sin().abs().powf(form.edge);
        let off = if a.sin() > 0.0 {
            (0.34 * thick[r] * body).min(0.8 * round)
        } else {
            -0.66 * thick[r] * mix(body, 1.0 - across.abs(), form.keel * smooth((ways[r] - 0.35) / 0.4))
        };
        line[r] + Vec3::X * (round * phi.sin()) + up * (round * (1.0 - phi.cos())) + normal * off
    };

    let living = paint.bud.lerp(paint.prime, smooth(x / 0.35)).lerp(paint.old, smooth((x - 0.45) / 0.55));
    let color = |r: usize, s: usize| {
        let (t, across) = (ways[r], (s as f32 * TAU / sides as f32).cos().abs());
        let base = living * mix(form.foot, 1.0, smooth(t / 0.3));
        let margin = smooth((across.powi(4) - 0.55) / 0.45) * smooth((t - 0.25) / 0.3);
        let c = base.lerp(paint.edge, margin.max(0.8 * smooth((t - 0.9) / 0.1)) * paint.blush);
        let c = if dry { withered(c, 0.92) * (0.75 + 0.35 * t) } else { c };
        c.lerp(paint.tip, smooth((t - form.tip_from) / (1.0 - form.tip_from).max(1e-3) * 1.6))
    };
    let uv = |r: usize, s: usize| Vec2::new(0.5 + 0.5 * (s as f32 * TAU / sides as f32).cos(), ways[r]);
    let last = rings - 1;
    let onward = (line[last] - line[last - 1]).normalize_or(Vec3::Z);
    let ends = [line[0], line[last] + onward * (full * 0.01)];
    shell(&mut blade, rings, sides, ends, 1, point, color, uv, |r| 0.10 * ways[r] * ways[r]);

    if let Some((spacing, long)) = sizes.teeth {
        for (sign, s) in [(1.0f32, 0), (-1.0, sides / 2)] {
            let mut t = 0.05 + rng.next_f32() * spacing / sizes.length;
            while t < 0.985 {
                let r = ways.partition_point(|&w| w <= t).clamp(1, last) - 1;
                let (a, b) = (point(r, s), point(r + 1, s));
                let foot = a.lerp(b, (t - ways[r]) / (ways[r + 1] - ways[r]));
                let phi = 0.5 * span(r);
                let out = Vec3::X * (sign * phi.cos()) + upward(r) * phi.sin();
                let size = long * rng.range(0.75, 1.2) * (0.5 + 0.5 * ((1.0 - t) * 8.0).min(1.0));
                tooth(&mut horn, foot, out, (b - a).normalize_or(Vec3::Z), size, paint.horn * rng.range(0.8, 1.2));
                t += spacing / sizes.length * rng.range(0.8, 1.2);
            }
        }
    }
    if sizes.spine > 0.0 {
        let (tip, long) = (line[last], sizes.spine);
        // Share of the length behind and beyond the tip, and radius against the length.
        let rows = [(-0.90, 0.090), (-0.30, 0.130), (0.10, 0.115), (0.55, 0.060)];
        let (x, y) = (Vec3::X, onward.cross(Vec3::X).normalize_or(Vec3::Y));
        let ring = |r: usize, s: usize| {
            let a = s as f32 * TAU / 8.0;
            tip + onward * (long * rows[r].0) + (x * a.cos() + y * a.sin()) * (long * rows[r].1)
        };
        let ends = [tip - onward * long, tip + onward * long];
        let dark = |r: usize, _: usize| paint.horn * [0.8, 0.45, 0.35, 0.30][r];
        shell(&mut horn, 4, 8, ends, 2, ring, dark, |r, s| Vec2::new(s as f32 / 8.0, r as f32 / 4.0), |_| 0.10);
    }
    (blade, horn)
}

/// A hooked tooth on a broad low base, its foot sunk into the margin.
fn tooth(m: &mut MeshData, foot: Vec3, out: Vec3, tipward: Vec3, long: f32, color: Vec3) {
    let flat = tipward.cross(out).normalize_or(Vec3::Y);
    // Outward, toward the leaf's tip, half its length along the margin, half its thickness.
    let rows = [(-0.30, 0.0, 0.55, 0.20), (0.12, 0.03, 0.24, 0.13), (0.65, 0.22, 0.07, 0.06)];
    let point = |r: usize, s: usize| {
        let (o, f, l, h) = rows[r];
        let a = s as f32 * TAU / 4.0;
        foot + (out * o + tipward * (f + l * a.cos()) + flat * (h * a.sin())) * long
    };
    let ends = [foot - out * (0.4 * long), foot + (out + tipward * 0.55) * long];
    shell(m, 3, 4, ends, 2, point, |r, _| color * [1.8, 1.2, 0.9][r], |r, s| Vec2::new(s as f32 * 0.25, r as f32 * 0.3), |_| 0.05);
}

/// A stalk that rises along +Y, leaning toward +Z, and bends over at the top under a one-sided row of bells.
fn flower_stalk(recipe: &SpeciesRecipe, form: &FlowerStalkParams, petal: Vec3, rng: &mut LineageRng) -> MeshData {
    let mut m = MeshData::default();
    let long = recipe.own("flower_stalk_length", form.length) * rng.range(0.9, 1.1);
    let count = (recipe.own("flowers_per_stalk", form.flowers) + rng.range(-1.0, 1.0)).round().max(2.0) as usize;
    let bell_length = recipe.own("flower_length", form.flower_length);
    let color = Vec3::from_array(form.stalk_color);
    let steps = 34;
    let lean = rng.range(1.25, 1.42);
    let mut at = Vec3::ZERO;
    let mut line = vec![at];
    for i in 0..steps {
        let a = lean - 3.4 * smooth(((i as f32 + 0.5) / steps as f32 - 0.66) / 0.34);
        at += Vec3::new(0.0, a.sin(), a.cos()) * (long / steps as f32);
        line.push(at);
    }
    let thick = long * 0.0125;
    let radii: Vec<f32> = (0..=steps).map(|i| thick * (1.0 - 0.55 * i as f32 / steps as f32)).collect();
    add_tube(&mut m, &line, &radii, color * 0.9, color * 1.1, 8, 2, true);
    for k in 0..count {
        let t = 0.74 + 0.25 * k as f32 / (count - 1) as f32;
        let from = along(&line, t).0;
        let side = if k % 2 == 0 { -1.0 } else { 1.0 };
        let out = Vec3::new(side * 0.8, 0.2, 0.6).normalize();
        // Buds toward the end are smaller and hang on shorter stalks.
        let l = bell_length * (0.85 - 0.45 * k as f32 / count as f32);
        let line = [from, from + out * (l * 0.6) + Vec3::Y * (l * 0.1), from + out * l - Vec3::Y * (l * 0.35)];
        add_tube(&mut m, &line, &[thick * 0.42, thick * 0.36, thick * 0.42], color, color, 6, 2, true);
        let turn = Quat::from_rotation_z(side * 0.35) * Quat::from_rotation_x(rng.range(-0.5, 0.0));
        let size = bell_length * (1.05 - 0.55 * k as f32 / count as f32);
        bell(&mut m, line[2], turn, size, petal, Vec3::from_array(form.mouth_color), color);
    }
    // Small fleshy bracts up the stalk.
    for k in 0..5 {
        let (from, _) = along(&line, 0.12 + 0.12 * k as f32);
        let a = k as f32 * GOLDEN;
        let out = Vec3::new(a.sin(), 0.0, a.cos());
        let l = bell_length * 0.8;
        let line = [from, from + out * (l * 0.3) + Vec3::Y * (l * 0.4), from + out * (l * 0.5) + Vec3::Y * l];
        add_tube(&mut m, &line, &[thick * 0.55, thick * 0.75, thick * 0.2], color, color * Vec3::new(1.0, 1.4, 1.3), 6, 2, true);
    }
    m
}

/// An urn-shaped flower that hangs from `at`: five petals grown together, open at the mouth, under five spread sepals.
fn bell(m: &mut MeshData, at: Vec3, turn: Quat, long: f32, petal: Vec3, mouth: Vec3, sepal: Vec3) {
    const SIDES: usize = 20;
    // Down from the stalk, and radius; the last three rows run back up inside.
    let rows = [
        (0.0, 0.10), (0.03, 0.24), (0.12, 0.31), (0.35, 0.335), (0.60, 0.29),
        (0.82, 0.27), (1.0, 0.36), (0.985, 0.30), (0.80, 0.21), (0.50, 0.20),
    ];
    let point = |r: usize, s: usize| {
        let a = s as f32 * TAU / SIDES as f32;
        let (down, wide) = rows[r];
        let five = (5.0 * a).cos();
        let wide = wide * (1.0 + 0.07 * five);
        let lobe = if r == 6 || r == 7 { 0.09 * five.max(0.0) } else { 0.0 };
        at + turn * (Vec3::new(a.cos() * wide, -down - lobe, a.sin() * wide) * long)
    };
    let color = |r: usize, _: usize| match r {
        0..=4 => petal * (0.9 + 0.04 * r as f32),
        5 => petal.lerp(mouth, 0.35),
        6 | 7 => mouth,
        8 => mouth * 0.6,
        _ => mouth * 0.3,
    };
    let ends = [at + turn * Vec3::Y * (0.02 * long), at - turn * Vec3::Y * (0.45 * long)];
    shell(m, rows.len(), SIDES, ends, 2, point, color, |r, s| Vec2::new(s as f32 / SIDES as f32, r as f32 * 0.1), |_| 0.6);
    for k in 0..5 {
        let a = (k as f32 + 0.5) * TAU / 5.0;
        let (out, side) = (Vec3::new(a.cos(), 0.0, a.sin()), Vec3::new(-a.sin(), 0.0, a.cos()));
        let rows = [(0.10, 0.0, 0.10), (0.34, -0.08, 0.12), (0.52, -0.22, 0.08)];
        let point = |r: usize, s: usize| {
            let (o, y, w) = rows[r];
            let b = s as f32 * TAU / 6.0;
            at + turn * ((out * o + Vec3::Y * (y + 0.04 * b.sin()) + side * (w * b.cos())) * long)
        };
        let ends = [at, at + turn * ((out * 0.60 - Vec3::Y * 0.34) * long)];
        shell(m, 3, 6, ends, 2, point, |_, _| sepal * Vec3::new(1.0, 1.3, 1.25), |r, s| Vec2::new(s as f32 / 6.0, r as f32 * 0.2), |_| 0.6);
    }
}

/// The skin at `u` across and `v` along a leaf: paleness of lines, height, and tone round 0.5.
pub fn skin(recipe: &SpeciesRecipe, form: &RosetteParams, u: f32, v: f32, seed: u32) -> [f32; 3] {
    let across = 2.0 * u - 1.0;
    let wax = grad_fbm2_tile(u, v, 5, 8, 3, seed + 29);
    let grain = grad_fbm2_tile(u, v, 90, 110, 2, seed + 31) - 0.5;
    // Where the powder is rubbed off, the skin below is darker and shinier.
    let rubbed = smooth((wax - 0.60) / 0.08);
    let mut tone = 0.5 + form.bloom * ((wax - 0.5) * 0.45 + grain * 0.10 - 0.16 * rubbed);
    let mut height = 0.5 + grain * 0.05 * form.bloom;
    if form.fibres > 0.0 {
        let fibre = grad_fbm2_tile(u, v, 70, 3, 2, seed + 47) - 0.5;
        let band = grad_fbm2_tile(u, v, 2, 26, 2, seed + 53) - 0.5;
        tone += form.fibres * (0.30 * fibre + 0.30 * band);
        height += form.fibres * 0.10 * fibre;
    }
    let mut pale = 0.0f32;
    let gap = form.teeth.map_or(0.0, |t| recipe.own("tooth_spacing", t.spacing) / recipe.foliage.leaf_length.max(1e-3));
    for &[further, beside] in &form.prints {
        // The neighbour's outline where it lay on this leaf.
        let ahead = v + further;
        if ahead >= 1.0 {
            continue;
        }
        let half = curve(&form.outline, ahead) / curve(&form.outline, v).max(0.02);
        let scallop = if gap > 0.0 { 0.035 * (PI * v / gap).sin().abs() } else { 0.0 };
        for side in [-1.0f32, 1.0] {
            let line = beside + side * (half - scallop);
            if line.abs() > 0.94 {
                continue;
            }
            let shows = smooth(v * 6.0 - 0.6) * smooth((0.94 - line.abs()) / 0.06);
            let off = (across - line) * side;
            let bump = |at: f32, wide: f32| (-((off - at) / wide).powi(2)).exp() * shows;
            // A groove, with a raised and paler lip on its inner side.
            height += 0.09 * bump(-0.05, 0.03) - 0.18 * bump(0.0, 0.022);
            pale = pale.max(0.16 * bump(-0.03, 0.03));
        }
    }
    [pale, height.clamp(0.0, 1.0), tone.clamp(0.22, 0.95)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plants_have_the_height_of_their_recipe() {
        for text in [include_str!("../../../recipes/agave.toml"), include_str!("../../../recipes/echeveria_rosette.toml")] {
            let recipe = SpeciesRecipe::from_toml(text).unwrap();
            for seed in [recipe.default_seed, 7, 21] {
                let own = recipe.individual(seed);
                let (graph, _, _) = build(&own, seed, 1.0, Season::Summer, true);
                let tall = graph.bounds_max.y / own.growth.height;
                assert!((0.85..1.15).contains(&tall), "{} {seed}: {tall}", recipe.id);
            }
        }
    }
}
