//! Large tussock grasses: a dense fountain of long thin blades, and feathery plumes on canes above it.

use crate::families::add_tube;
use crate::grass::{GOLDEN, fan, on_line, wear_scan};
use crate::parts::{Plant, Row, arch, lamina, shell, withered};
use glam::{Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use sylva_core::wind::Stem;
use sylva_core::{LineageRng, MeshData, PlantGraph, ProtoId, PrototypeMesh, Season, SpeciesRecipe};

/// Blades of one shoot.
const BLADES: usize = 9;

/// How one generation of shoots stands.
struct Stage {
    name: &'static str,
    rise: f32,
    bend: f32,
    late: f32,
    /// Length of its blades, as a share of the longest.
    size: f32,
    /// How far its blades turn away from the outward direction, in radians.
    around: f32,
    /// Where it stands, as shares of the tussock's radius.
    ring: (f32, f32),
    /// Share of the living shoots; the dry ones are counted apart.
    share: f32,
    dry: f32,
}

#[rustfmt::skip]
const STAGES: [Stage; 4] = [
    Stage { name: "ShootInner",  rise: 1.45, bend: 1.90, late: 2.0, size: 1.00, around: PI,  ring: (0.00, 0.50), share: 0.26, dry: 0.0 },
    Stage { name: "ShootMiddle", rise: 1.38, bend: 2.80, late: 1.5, size: 0.95, around: 1.4, ring: (0.25, 0.85), share: 0.42, dry: 0.0 },
    Stage { name: "ShootOuter",  rise: 1.20, bend: 2.75, late: 1.1, size: 0.92, around: 1.1, ring: (0.50, 1.00), share: 0.32, dry: 0.0 },
    Stage { name: "ShootDry",    rise: 0.75, bend: 2.00, late: 0.9, size: 0.55, around: 1.2, ring: (0.60, 1.00), share: 1.00, dry: 1.0 },
];

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0x7055);
    let form = &recipe.tussock;
    let young = age.min(1.0);
    let leaf = recipe.foliage.color_for_season(season);
    let base = recipe.growth.crown_radius * form.base * (0.4 + 0.6 * age);
    // The shoots stand on a low mound of old leaf bases.
    let top = base * 0.22;
    let mound = |u: f32| top * (1.0 - u * u);
    let old = withered(leaf, 1.0);
    let rows = [(-0.04, 0.85), (0.0, 1.0), (0.45 * top, 0.80), (0.80 * top, 0.48), (0.97 * top, 0.18)];
    let sides = 18;
    let around = |s: usize| {
        let a = s as f32 * TAU / sides as f32;
        Vec3::new(a.sin(), 0.0, a.cos())
    };
    shell(
        &mut plant.body,
        rows.len(),
        sides,
        [Vec3::Y * -0.05, Vec3::Y * top],
        0,
        |r, s| around(s) * (base * rows[r].1) + Vec3::Y * rows[r].0,
        |_, s| old * if s % 2 == 0 { 0.40 } else { 0.52 },
        |r, s| Vec2::new(s as f32 / sides as f32, r as f32 * 0.25),
        |_| 0.0,
    );

    let blade = Blade {
        // Young blades are shorter and stand up more.
        long: recipe.foliage.leaf_length * (0.3 + 0.7 * age),
        wide: recipe.foliage.leaf_width,
        upright: 1.0 - young,
        weep: form.weep,
        color: leaf,
        scanned: recipe.foliage.scan.is_some(),
        draft,
    };
    let shoots = form.shoots as f32 * (0.2 + 0.8 * age) * if draft { 0.35 } else { 1.0 };
    let dead = (form.dead * young * if season == Season::Winter { 1.7 } else { 1.0 }).min(0.6);
    for (i, s) in STAGES.iter().enumerate() {
        let parts: Vec<ProtoId> = (0..if draft { 1 } else { 3 })
            .map(|k| {
                let mut r = plant.lineage.child((i * 8 + k) as u32, 0x5007).rng(1);
                let (sheath, blades) = shoot(s, &blade, &mut r);
                // Dry blades lie on the ground.
                if s.dry > 0.0 {
                    plant.part(s.name, sheath, blades, MeshData::default())
                } else {
                    plant.stem(s.name, fan(&blades, blade.wide), sheath, blades, MeshData::default())
                }
            })
            .collect();
        let n = (shoots * s.share * if s.dry > 0.0 { dead } else { 1.0 - dead }).round() as usize;
        let (lo, hi) = s.ring;
        for k in 0..n {
            let u = (lo * lo + (hi * hi - lo * lo) * (k as f32 + 0.5) / n as f32).sqrt();
            let az = k as f32 * GOLDEN + rng.range(-0.4, 0.4);
            let at = Vec3::new(az.sin(), 0.0, az.cos()) * (base * 0.95 * u) + Vec3::Y * (mound(u) * 0.7);
            // Only shoots whose blades end well above the ground may tilt.
            let tilt = if lo < 0.2 { rng.range(-0.06, 0.06) } else { 0.0 };
            let turn = Quat::from_rotation_y(az + rng.range(-0.35, 0.35)) * Quat::from_rotation_x(tilt);
            plant.place(parts[k % parts.len()], at, turn, rng.range(0.82, 1.1), rng.range(-0.7, 0.7), rng.range(0.0, TAU));
        }
    }

    // Plumes come in late summer, are fullest in autumn and stay, ragged, through winter.
    if season != Season::Spring && age > 0.4 {
        let silk = recipe.accent_color.map_or(Vec3::new(0.80, 0.71, 0.56), Vec3::from_array);
        let plume = Plume {
            long: recipe.own("plume_length", form.plume_length),
            open: form.plume_open * if season == Season::Summer { 0.75 } else { 1.0 },
            full: if draft { 0.15 } else if season == Season::Winter { 0.6 } else { 1.0 },
            color: silk * if season == Season::Winter { 0.82 } else { 1.0 },
        };
        let straw = Vec3::from_array(recipe.bark.base_color);
        let canes: Vec<ProtoId> = (0..if draft { 1 } else { 5 })
            .map(|k| {
                let mut r = plant.lineage.child(k, 0xCA9E).rng(1);
                let nod = form.nod * r.range(0.5, 1.5);
                let (line, cane, hairs) = cane(recipe.growth.height, recipe.growth.trunk_radius, nod, straw, &plume, &mut r);
                plant.stem("Cane", line, cane, MeshData::default(), hairs)
            })
            .collect();
        let n = (recipe.own("cane_count", form.canes as f32) * ((age - 0.4) / 0.6).min(1.0)).round() as usize;
        for k in 0..n {
            let u = ((k as f32 + 0.5) / n as f32).sqrt();
            let az = k as f32 * GOLDEN + rng.range(-0.4, 0.4);
            let at = Vec3::new(az.sin(), 0.0, az.cos()) * (base * 0.8 * u) + Vec3::Y * (mound(0.8 * u) * 0.7);
            let turn = Quat::from_rotation_y(az)
                * Quat::from_rotation_x(0.02 + 0.24 * u + rng.range(-0.05, 0.05))
                * Quat::from_rotation_y(rng.range(-1.2, 1.2));
            let size = (0.72 + 0.28 * young) * if k == 0 { 1.0 } else { rng.range(0.74, 1.0) };
            plant.place(canes[k % canes.len()], at, turn, size, rng.range(-0.4, 0.4), rng.range(0.0, TAU));
        }
    }
    plant.finish(recipe.growth.trunk_radius)
}

/// What all blades of a plant share.
struct Blade {
    long: f32,
    wide: f32,
    /// 0 for a grown plant, near 1 for a seedling.
    upright: f32,
    weep: f32,
    color: Vec3,
    /// Whether they wear the scanned ones.
    scanned: bool,
    draft: bool,
}

/// A shoot whose blades head for +Z: a pale rolled sheath at the origin, and blades that leave it one above the other.
fn shoot(s: &Stage, b: &Blade, rng: &mut LineageRng) -> (MeshData, MeshData) {
    let (mut sheath, mut blades) = (MeshData::default(), MeshData::default());
    let h = b.long * rng.range(0.08, 0.13);
    let color = withered(b.color, s.dry);
    let thick = b.wide * 0.5;
    let pale = withered(b.color, 0.75) * 1.2;
    add_tube(&mut sheath, &[Vec3::ZERO, Vec3::Y * (h * 0.5), Vec3::Y * h], &[thick * 1.05, thick, thick * 0.6], pale, color, 5, 0, true);
    for k in 0..BLADES {
        let u = k as f32 / (BLADES - 1) as f32;
        let foot = Vec3::Y * (h * (0.35 + 0.6 * u));
        let path = Path {
            // The youngest blade is the highest and the steepest.
            rise: s.rise + 0.12 * u + rng.range(-0.13, 0.13) + 0.12 * b.upright,
            bend: s.bend * b.weep * rng.range(0.8, 1.15) * (1.0 - 0.45 * b.upright),
            late: s.late,
            len: b.long * s.size * rng.range(0.62, 1.08),
        };
        long_blade(&mut blades, foot, rng.range(-s.around, s.around), &path, b, color * rng.range(0.8, 1.2), s.dry, rng);
    }
    (sheath, blades)
}

/// The curve of a blade, as for `arch`.
struct Path {
    rise: f32,
    bend: f32,
    late: f32,
    len: f32,
}

impl Path {
    /// Like `arch`, but a blade that reaches the ground, `floor` above its foot, lies down on it.
    fn points(&self, steps: usize, floor: f32) -> Vec<Vec3> {
        let step = self.len / steps as f32;
        let mut p = Vec3::ZERO;
        let mut out = vec![p];
        for i in 0..steps {
            let t = (i as f32 + 0.5) / steps as f32;
            let mut a = (self.rise - self.bend * t.powf(self.late)).max(-1.35);
            if p.y + a.sin() * step < floor {
                a = a.max(0.0);
            }
            p += Vec3::new(0.0, a.sin(), a.cos()) * step;
            out.push(p);
        }
        out
    }
}

#[allow(clippy::too_many_arguments)]
fn long_blade(m: &mut MeshData, foot: Vec3, yaw: f32, path: &Path, b: &Blade, color: Vec3, dry: f32, rng: &mut LineageRng) {
    let steps = if b.draft { 7 } else { 18 };
    let pts = path.points(steps, 0.006 - foot.y);
    let turn = Quat::from_rotation_y(yaw);
    let (twist, sway) = (rng.range(-1.3, 1.3), rng.range(-0.10, 0.10) * path.len);
    let wide = b.wide * rng.range(0.75, 1.1);
    let rows: Vec<Row> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let d = (pts[(i + 1).min(steps)] - pts[i.saturating_sub(1)]).normalize_or(Vec3::Z);
            let roll = Quat::from_axis_angle(d, twist * t * t);
            let up = d.cross(Vec3::X).normalize_or(Vec3::Y);
            let half = 0.5 * wide * (0.8 + 0.2 * (t / 0.12).min(1.0)) * (1.0 - t.powf(1.9));
            let at = foot + turn * (pts[i] + Vec3::X * (sway * t * t));
            Row { at, side: turn * (roll * Vec3::X), up: turn * (roll * up), left: half, right: half }
        })
        .collect();
    // Many tips are dry; the midrib is pale.
    let tip = if rng.chance(0.5) { rng.range(0.3, 1.0) } else { 0.1 };
    let tone = |t: f32, s: f32| {
        let live = color * (0.62 + 0.45 * t + if s == 0.0 { 0.14 } else { 0.0 });
        withered(live, dry.max(tip * ((t - 0.72) / 0.28).max(0.0)))
    };
    let first = m.uvs.len();
    lamina(m, &rows, 0.32, 1, tone, |t| 0.1 + 0.9 * t);
    if b.scanned {
        wear_scan(m, first, rng);
    }
}

struct Plume {
    long: f32,
    /// Angle between its axis and its lowest branches.
    open: f32,
    /// Share of its hairs that are there.
    full: f32,
    color: Vec3,
}

/// A cane whose plume ends `height` above the origin. Returns the cane and the plume.
fn cane(height: f32, radius: f32, nod: f32, straw: Vec3, plume: &Plume, rng: &mut LineageRng) -> (Stem, MeshData, MeshData) {
    let (mut wood, mut hairs) = (MeshData::default(), MeshData::default());
    let steps = 24;
    let pts = arch(1.56, nod, 3.0, height, steps);
    let radii: Vec<f32> = (0..=steps).map(|i| radius * (1.0 - 0.6 * i as f32 / steps as f32)).collect();
    add_tube(&mut wood, &pts, &radii, straw * 0.8, straw, 7, 0, true);
    let heart = plume.color * Vec3::new(0.62, 0.50, 0.36);
    let start = 1.0 - (plume.long / height).min(0.6);
    let branches = 120;
    for k in 0..branches {
        let u = (k as f32 + rng.next_f32()) / branches as f32;
        let (from, axis) = on_line(&pts, start + (1.0 - start) * u * 0.98);
        let out = Quat::from_axis_angle(axis, k as f32 * GOLDEN) * axis.cross(Vec3::X).normalize_or(Vec3::Z);
        // Longest a little above the foot and shorter toward the top: a torpedo.
        let len = plume.long * (0.09 + 0.27 * (0.65 + 0.35 * (u / 0.15).min(1.0)) * (1.0 - u).powf(0.7)) * rng.range(0.8, 1.12);
        let apart = plume.open * (1.0 - 0.45 * u) * rng.range(0.55, 1.25);
        let mut dir = axis * apart.cos() + out * apart.sin();
        let (mut p, mut branch) = (from, vec![from]);
        for i in 0..6 {
            // All of them lean a little to one side, and their ends hang.
            dir = (dir + (Vec3::Z * 0.07 + out * 0.03 - Vec3::Y * 0.16) * (0.15 + 0.12 * i as f32)).normalize_or(axis);
            p += dir * (len / 6.0);
            branch.push(p);
        }
        add_tube(&mut hairs, &branch, &[0.0006, 0.0006, 0.0005, 0.0005, 0.0004, 0.0003, 0.0002], heart, heart, 3, 2, false);
        let n = (len / 0.0016 * plume.full) as usize;
        for i in 0..n {
            let t = (i as f32 + rng.next_f32()) / n as f32;
            let (foot, along) = on_line(&branch, t);
            let aside = Quat::from_axis_angle(along, i as f32 * GOLDEN) * along.any_orthonormal_vector();
            let way = (along + aside * rng.range(0.2, 0.6)).normalize();
            let off = foot - from;
            let soft = (off - axis * off.dot(axis) + out * 0.01).normalize_or(out);
            let tone = heart.lerp(plume.color, (0.35 + 0.9 * t).min(1.0)) * rng.range(0.88, 1.1);
            hair(&mut hairs, foot, way * rng.range(0.018, 0.032), soft, rng.range(-0.9, 0.9), tone);
        }
    }
    (Stem { line: pts, radius: radii, ..Default::default() }, wood, hairs)
}

/// A tuft of silky hairs drawn as one pointed sliver. It is lit as part of the plume's soft surface, which faces `soft`.
fn hair(m: &mut MeshData, foot: Vec3, reach: Vec3, soft: Vec3, roll: f32, color: Vec3) {
    const HALF: f32 = 0.0012;
    let way = reach.normalize();
    let up = Quat::from_axis_angle(way, roll) * (soft - way * soft.dot(way)).normalize_or(way.any_orthonormal_vector());
    let side = up.cross(way);
    let first = m.normals.len();
    let rows = [Row { at: foot, side, up, left: HALF, right: HALF }, Row { at: foot + reach, side, up, left: 0.0, right: 0.0 }];
    lamina(m, &rows, 0.3, 2, |t, _| color * (0.85 + 0.25 * t), |_| 0.95);
    for n in &mut m.normals[first..] {
        *n = (*n + soft * 1.5).normalize_or(soft);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blades_lie_down_on_the_ground_and_keep_their_length() {
        let path = Path { rise: 1.2, bend: 2.75, late: 1.1, len: 1.5 };
        let pts = path.points(18, -0.1);
        assert!(pts.iter().all(|p| p.y >= -0.1 - 1e-4));
        let len: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
        assert!((len - 1.5).abs() < 1e-3, "{len}");
    }
}
