//! Tufted meadow grasses: leafy shoots, and flowering stems that stand well above them.

use crate::families::add_tube;
use crate::parts::{Plant, Row, along, arch, is_growing, lamina, withered};
use glam::{Quat, Vec3};
use std::f32::consts::TAU;
use sylva_core::wind::Stem;
use sylva_core::{LineageRng, MeshData, PlantGraph, PrototypeMesh, Season, SpeciesRecipe};

pub(crate) const GOLDEN: f32 = 2.399_963;

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0x6A55);
    let leaf = recipe.foliage.color_for_season(season);
    let grown = 0.35 + 0.65 * age;
    let (long, wide) = (recipe.foliage.leaf_length * grown, recipe.foliage.leaf_width);
    let tuft = recipe.growth.crown_radius * grown;

    let shoots: Vec<_> = (0..if draft { 2 } else { 6 })
        .map(|k| {
            let mut r = plant.lineage.child(k, 0x5007).rng(1);
            let (sheath, blades) = shoot(recipe, long, wide, leaf, 0.0, draft, &mut r);
            plant.stem("Shoot", fan(&blades, wide), sheath, blades, MeshData::default())
        })
        .collect();
    let old: Vec<_> = (0..2)
        .map(|k| {
            let mut r = plant.lineage.child(k, 0x01D5).rng(1);
            let (sheath, blades) = shoot(recipe, long * 0.8, wide * 0.8, leaf, 1.0, draft, &mut r);
            plant.stem("OldShoot", fan(&blades, wide * 0.8), sheath, blades, MeshData::default())
        })
        .collect();
    let n = (rng.range(150.0, 210.0) * (0.25 + 0.75 * age)) as usize;
    for i in 0..n {
        let u = ((i as f32 + 0.5) / n as f32).sqrt();
        let az = i as f32 * GOLDEN + rng.range(-0.3, 0.3);
        let at = Vec3::new(az.sin(), 0.0, az.cos()) * (tuft * u * rng.range(0.85, 1.1));
        // Shoots at the rim lean outward; those in the middle stand up.
        let lean = 0.06 + 0.52 * u * u + rng.range(-0.08, 0.10);
        let turn = Quat::from_rotation_y(az) * Quat::from_rotation_x(lean) * Quat::from_rotation_y(rng.range(0.0, TAU));
        let is_old = u > 0.45 && rng.chance(if is_growing(season) { 0.10 } else { 0.32 });
        let part = if is_old { old[i % old.len()] } else { shoots[i % shoots.len()] };
        plant.place(part, at - Vec3::Y * 0.004, turn, rng.range(0.72, 1.12), rng.range(-0.8, 0.8), rng.range(0.0, TAU));
    }

    // Flowering stems come with summer and stand as straw into autumn.
    if matches!(season, Season::Summer | Season::Autumn) && age > 0.3 {
        let dry = if season == Season::Autumn { 0.85 } else { 0.0 };
        let stems: Vec<_> = (0..if draft { 1 } else { 5 })
            .map(|k| {
                let mut r = plant.lineage.child(k, 0xC017).rng(1);
                let (line, stem, blades, ear) = flowering_stem(recipe, wide, leaf, dry, draft, &mut r);
                plant.stem("FloweringStem", line, stem, blades, ear)
            })
            .collect();
        for i in 0..rng.range(15.0, 32.0) as usize {
            let u = rng.next_f32().sqrt();
            let az = i as f32 * GOLDEN + rng.range(-0.5, 0.5);
            let at = Vec3::new(az.sin(), 0.0, az.cos()) * (tuft * 0.85 * u);
            let turn = Quat::from_rotation_y(az) * Quat::from_rotation_x(0.03 + 0.20 * u + rng.range(-0.05, 0.05));
            plant.place(stems[i % stems.len()], at - Vec3::Y * 0.004, turn, rng.range(0.74, 1.0), rng.range(-0.5, 0.5), rng.range(0.0, TAU));
        }
    }
    add_tube(&mut plant.body, &[Vec3::Y * -0.03, Vec3::Y * -0.012, Vec3::Y * 0.002], &[tuft * 0.8, tuft * 0.95, tuft * 0.7], leaf * 0.3, withered(leaf, 1.0) * 0.5, 14, 0, true);
    plant.finish(recipe.growth.trunk_radius)
}

/// How a shoot bends: along a line up its middle, as stiff as one of its blades.
pub(crate) fn fan(blades: &MeshData, wide: f32) -> Stem {
    let middle = blades.positions.iter().sum::<Vec3>().normalize_or(Vec3::Y);
    let reach = blades.positions.iter().fold(0.0f32, |r, p| r.max(p.length()));
    let at = |i: usize| i as f32 / 8.0;
    Stem {
        line: (0..=8).map(|i| middle * (reach * at(i))).collect(),
        // A rod as stiff as a folded blade.
        radius: (0..=8).map(|i| wide * 0.18 * (1.0 - 0.8 * at(i))).collect(),
        leaves: Vec::new(),
        fan: true,
    }
}

/// One blade leaving `from` toward +Z, turned by `yaw` around the stem.
#[allow(clippy::too_many_arguments)]
fn blade(m: &mut MeshData, collar: &Collar, from: Vec3, yaw: f32, rise: f32, bend: f32, len: f32, width: f32, color: Vec3, tip_dead: f32, draft: bool, rng: &mut LineageRng) {
    let steps = if draft { 5 } else { 10 };
    let pts = arch(rise, bend, 1.5, len, steps);
    let turn = Quat::from_rotation_y(yaw);
    let scanned = collar.scanned;
    let (twist, sway) = (rng.range(-1.1, 1.1), rng.range(-0.10, 0.10) * len);
    let rows: Vec<Row> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let (p, d) = along(&pts, t);
            let up = d.cross(Vec3::X).normalize_or(Vec3::Y);
            let roll = Quat::from_axis_angle(d, twist * t * t);
            let half = 0.5 * width * (0.72 + 0.28 * (t / 0.15).min(1.0)) * (1.0 - t.powf(2.4)).max(0.0);
            Row { at: from + turn * (p + Vec3::X * (sway * t * t)), side: turn * (roll * Vec3::X), up: turn * (roll * up), left: half, right: half }
        })
        .collect();
    let c = |t: f32, s: f32| withered(color * (0.72 + 0.34 * t + 0.05 * s.abs()), tip_dead * ((t - 0.55) / 0.45).max(0.0));
    let first = m.uvs.len();
    lamina(m, &rows, 0.32, 1, c, |t| 0.1 + 0.9 * t);
    if !draft {
        collar_parts(m, collar, &rows[0], color);
    }
    if scanned {
        wear_scan(m, first, rng);
    }
}

/// Lays the blade added since the corner `first` on over one of the scanned ones.
pub(crate) fn wear_scan(m: &mut MeshData, first: usize, rng: &mut LineageRng) {
    let column = rng.range_u32(0, crate::surfaces::BLADES - 1);
    m.uvs[first..].iter_mut().for_each(|uv| *uv = crate::surfaces::on_blade(column, *uv));
}

/// Position and direction at `t` in 0..1 on the straight pieces between evenly spaced points, where a tube is drawn.
pub(crate) fn on_line(pts: &[Vec3], t: f32) -> (Vec3, Vec3) {
    let u = t.clamp(0.0, 1.0) * (pts.len() - 1) as f32;
    let i = (u as usize).min(pts.len() - 2);
    (pts[i].lerp(pts[i + 1], u - i as f32), (pts[i + 1] - pts[i]).normalize_or(Vec3::Y))
}

fn collar_parts(m: &mut MeshData, collar: &Collar, foot: &Row, color: Vec3) {
    // Where blade meets sheath: a low membrane across the base, and a claw at either edge that clasps the stem.
    let pale = |_: f32, _: f32| color.lerp(Vec3::new(0.40, 0.42, 0.22), 0.6);
    let edge = |lift: f32| Row { at: foot.at + foot.up * (0.0002 + lift), side: foot.side, up: foot.up, left: foot.left * 0.95, right: foot.right * 0.95 };
    lamina(m, &[edge(0.0), edge(collar.ligule)], 0.0, 1, pale, |_| 0.1);
    for (s, w) in [(-1.0, foot.left), (1.0, foot.right)] {
        let root = foot.at + foot.side * (s * w * 0.8);
        let claw = (foot.up * 0.8 - foot.side * (s * 0.6)).normalize() * collar.auricle;
        let across = foot.side.cross(foot.up);
        let row = |t: f32, half: f32| Row { at: root + claw * t, side: across, up: foot.side * s, left: half, right: half };
        lamina(m, &[row(0.0, collar.auricle * 0.22), row(1.0, 0.0)], 0.0, 1, pale, |_| 0.1);
    }
}

/// Heights of the membrane and length of the claws where a blade leaves its sheath.
struct Collar {
    ligule: f32,
    auricle: f32,
    /// Whether blades wear the scanned ones.
    scanned: bool,
}

impl Collar {
    fn of(recipe: &SpeciesRecipe) -> Self {
        Self { ligule: recipe.own("ligule_length", 0.00035), auricle: recipe.own("auricle_length", 0.0009), scanned: recipe.foliage.scan.is_some() }
    }
}

/// A leafy shoot: rolled sheaths, reddish at the base, with blades in two ranks.
fn shoot(recipe: &SpeciesRecipe, long: f32, wide: f32, leaf: Vec3, dead: f32, draft: bool, rng: &mut LineageRng) -> (MeshData, MeshData) {
    let (mut sheath, mut blades) = (MeshData::default(), MeshData::default());
    let h = long * rng.range(0.24, 0.36);
    let r = wide * 0.30;
    let green = withered(leaf, dead);
    let base = Vec3::new(0.24, 0.085, 0.075).lerp(green, 0.3);
    add_tube(&mut sheath, &[Vec3::ZERO, Vec3::Y * (h * 0.3), Vec3::Y * h], &[r * 1.3, r * 1.1, r * 0.6], base, green * 0.95, 5, 0, true);
    let n = if draft { 2 } else { 4 };
    for k in 0..n {
        let u = k as f32 / (n - 1) as f32;
        let yaw = if k % 2 == 0 { 0.0 } else { TAU / 2.0 } + rng.range(-0.45, 0.45);
        // The youngest blade is the highest and the straightest.
        let rise = 0.85 + 0.50 * u + rng.range(-0.14, 0.14);
        let bend = (1.75 - 1.0 * u) * rng.range(0.6, 1.25) + dead * 0.6;
        let l = long * rng.range(0.55, 1.0) * (0.72 + 0.28 * u);
        let tip = if rng.chance(0.30) { rng.range(0.4, 1.0) } else { 0.0 };
        blade(&mut blades, &Collar::of(recipe), Vec3::Y * (h * (0.42 + 0.55 * u)), yaw, rise, bend, l, wide * rng.range(0.72, 1.1), green * rng.range(0.84, 1.16), tip.max(dead), draft, rng);
    }
    (sheath, blades)
}

/// A flowering stem `height` tall: joints, stem leaves and an open, one-sided flower head.
fn flowering_stem(recipe: &SpeciesRecipe, wide: f32, leaf: Vec3, dry: f32, draft: bool, rng: &mut LineageRng) -> (Stem, MeshData, MeshData, MeshData) {
    let (mut stem, mut blades, mut ear) = (MeshData::default(), MeshData::default(), MeshData::default());
    let green = withered(leaf, dry);
    let height = recipe.growth.height;
    let head = recipe.own("panicle_length", 0.175) * rng.range(0.85, 1.15);
    let (nod, side) = (rng.range(0.25, 0.7), rng.range(-0.05, 0.05) * height);
    let steps = 22;
    let mut pts = arch(1.55, nod, 4.0, height, steps);
    for (i, p) in pts.iter_mut().enumerate() {
        let t = i as f32 / steps as f32;
        p.x = side * t * t;
    }
    let joints = ((recipe.own("node_count", 3.0) + rng.range(-0.3, 0.3)).round() as usize).clamp(2, 4);
    let places: &[f32] = [&[0.13, 0.38][..], &[0.10, 0.27, 0.47], &[0.08, 0.20, 0.34, 0.50]][joints - 2];
    // A stem is straight between its joints and sets off in a slightly new direction at each.
    for place in places {
        let (a, by) = (rng.range(0.0, TAU), rng.range(0.03, 0.09));
        for (i, p) in pts.iter_mut().enumerate() {
            *p += Vec3::new(a.sin(), 0.0, a.cos()) * ((i as f32 / steps as f32 - place).max(0.0) * by * height);
        }
    }
    let radius = |t: f32| 0.0013 * (1.0 - 0.72 * t);
    let radii: Vec<f32> = (0..=steps).map(|i| radius(i as f32 / steps as f32)).collect();
    add_tube(&mut stem, &pts, &radii, green.lerp(Vec3::new(0.24, 0.09, 0.08), 0.35), green * 1.12, 5, 0, true);
    // Joints, a little swollen and darker, each with a sheath and a short blade above it.
    for (j, place) in places.iter().enumerate() {
        let t = place * rng.range(0.9, 1.1);
        let (p, d) = along(&pts, t);
        let r = radius(t);
        add_tube(&mut stem, &[p - d * 0.0042, p - d * 0.0012, p + d * 0.0014, p + d * 0.0042], &[r * 0.98, r * 1.42, r * 1.36, r * 0.98], green * 0.62, green * 0.70, 6, 0, false);
        let top = t + rng.range(0.11, 0.15);
        let (q, _) = along(&pts, top);
        let (mid, _) = along(&pts, (t + top) * 0.5);
        add_tube(&mut stem, &[p + d * 0.002, mid, q], &[r * 1.35, r * 1.4, r * 1.2], green * 0.95, green, 5, 0, false);
        let l = recipe.own("flag_blade_length", 0.09) * rng.range(0.9, 1.1) * (1.0 + 0.2 * (joints - 1 - j) as f32);
        blade(&mut blades, &Collar::of(recipe), q, GOLDEN * j as f32 * 1.3 + rng.range(-0.3, 0.3), 1.05, rng.range(0.7, 1.5), l, wide * 0.8, green, 0.4 + dry, draft, rng);
    }
    // Branches leave the axis at uneven intervals toward two sides, the lowest the longest.
    let kind = Spikelet { len: recipe.own("spikelet_length", 0.0137) * 1.28, wide: recipe.own("spikelet_width", 0.0025) * 1.15, florets: recipe.own("florets", 7.0) };
    let nodes = if draft { 5 } else { 9 };
    let start = 1.0 - head / height;
    for k in 0..nodes {
        let u = (k as f32 + rng.range(-0.22, 0.22)).max(0.0) / nodes as f32;
        let (p, d) = along(&pts, start + (1.0 - start) * u);
        let flank = if k % 2 == 0 { 1.0 } else { -1.0 };
        let pair = if k == 0 { rng.next_f32() < recipe.own("lowest_branches", 2.0) - 1.0 } else { k < 3 };
        for b in 0..1 + usize::from(pair) {
            let a = flank * rng.range(0.35, 1.0) + b as f32 * 0.5;
            let out = Vec3::new(a.sin(), 0.0, a.cos());
            let l = head * (0.40 * (1.0 - u) + 0.05) * if b == 0 { 1.0 } else { 0.45 } * rng.range(0.85, 1.15);
            let dir = (d * rng.range(1.0, 1.7) + out * 0.8).normalize();
            let end = p + dir * l - Vec3::Y * (l * 0.10);
            let mid = p + dir * (l * 0.5);
            add_tube(&mut stem, &[p, mid, end], &[0.00035, 0.00028, 0.00020], green, green * 1.1, 3, 0, false);
            let grains = ((l / 0.011) as usize).clamp(1, if b == 0 { 6 } else { 2 });
            for g in 0..grains {
                let v = 1.0 - g as f32 / grains as f32 * 0.72;
                let at = if v > 0.5 { mid.lerp(end, v * 2.0 - 1.0) } else { p.lerp(mid, v * 2.0) };
                let yaw = if g % 2 == 0 { 0.32 } else { -0.32 };
                let aim = (dir + dir.cross(Vec3::Y).normalize_or(Vec3::X) * if g == 0 { 0.0 } else { yaw } + Vec3::Y * 0.15).normalize();
                spikelet(&mut ear, at, aim, &kind, green, dry, draft, rng);
            }
        }
    }
    let (tip, d) = along(&pts, 1.0);
    spikelet(&mut ear, tip - d * 0.001, d, &kind, green, dry, draft, rng);
    (Stem { line: pts, radius: radii, ..Default::default() }, stem, blades, ear)
}

/// The usual spikelet of one plant, before the part is scaled into place.
struct Spikelet {
    len: f32,
    wide: f32,
    florets: f32,
}

/// A slim, flattened spindle of overlapping scales, green and wine red with pale edges.
#[allow(clippy::too_many_arguments)]
fn spikelet(m: &mut MeshData, at: Vec3, dir: Vec3, kind: &Spikelet, green: Vec3, dry: f32, draft: bool, rng: &mut LineageRng) {
    let len = kind.len * rng.range(0.93, 1.07);
    // Relative to a spikelet six times as long as wide.
    let plump = kind.wide / kind.len * 5.4;
    let flat = Quat::from_axis_angle(dir, rng.range(0.0, TAU)) * dir.any_orthonormal_vector();
    let thick = dir.cross(flat);
    let wine = withered(Vec3::new(0.17, 0.045, 0.075), dry * 0.8);
    let blush = rng.range(0.15, 0.8);
    let n = if draft { 3 } else { (kind.florets + rng.range(-0.8, 0.8)).round().max(3.0) as usize };
    for i in 0..n {
        let u = i as f32 / n as f32;
        let s = if i % 2 == 0 { 1.0 } else { -1.0 };
        let l = len * (0.46 - 0.10 * u);
        let base = at + dir * (len * 0.62 * u);
        let aim = (dir + flat * (s * 0.17 * plump)).normalize();
        let up = (flat * s - dir * 0.1).normalize();
        let half = len * 0.080 * plump;
        let row = |v: f32, w: f32, lift: f32| Row { at: base + aim * (l * v) + up * (lift * len), side: thick, up, left: w, right: w };
        let rows = [row(0.0, half * 0.35, 0.0), row(0.40, half, 0.035), row(0.75, half * 0.7, 0.025), row(1.0, 0.0, 0.0)];
        let pale = withered(Vec3::new(0.42, 0.44, 0.24), dry);
        lamina(m, &rows, -0.75, 2, |t, e| if e == 0.0 { green.lerp(wine, blush * t) } else { green.lerp(wine, blush).lerp(pale, 0.35) }, |_| 0.95);
    }
}
