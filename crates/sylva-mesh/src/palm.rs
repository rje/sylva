//! Palms: one trunk, marked by the leaves it has lost, under a spiral of feather or fan leaves of all ages.

use crate::parts::{Plant, Row, along, flake, lamina, shell, withered};
use glam::{Mat3, Quat, Vec2, Vec3};
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};
use sylva_core::wind::Stem;
use sylva_core::{
    BranchRole, BranchTable, LineageRng, MeshData, PalmBlade, PalmForm, PalmFruit, PlantGraph, PrototypeMesh, Season, SpeciesRecipe,
};

const GOLDEN: f32 = 2.399_963;
/// Pieces of a leaf's midrib.
const RIB: usize = 40;
/// Height and width of one repeat of the trunk's texture, in metres.
const TILE: f32 = 0.5;
/// The part of that texture without cracks, for stalks.
const CLEAR: [f32; 2] = [0.015, 0.09];
/// Green leaves are built at this many ages.
const AGES: usize = 5;
/// Half the angle that the segments of an open fan cover.
const FAN: f32 = 2.4;

/// Leaves of one age.
struct Stage {
    name: &'static str,
    /// Angle above the horizon at the foot.
    rise: f32,
    /// 0 = still folded up, 1 = spread.
    open: f32,
    /// How far the tips have dried; from 1 on, the whole leaf.
    wither: f32,
    bright: f32,
}

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let form = recipe.palm.clone().unwrap_or_default();
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0x9A1A);

    // A palm first grows its full crown and the full width of its trunk near the ground, and only then rises.
    let leafy = ease(age / 0.5);
    let size = 0.22 + 0.78 * leafy;
    let depth = form.crown_depth * (0.15 + 0.85 * leafy);
    let petiole = recipe.own("petiole_length", form.petiole_length) * size;
    let blade = recipe.own("blade_length", form.blade_length) * size;
    let reach = petiole + if form.blade == PalmBlade::Fan { blade * 0.66 } else { blade };
    let risen = ((age - 0.15) / 0.85).clamp(0.0, 1.3).powf(1.15);
    // The youngest leaves stand above the trunk and count as height.
    let top = (recipe.growth.height - 0.9 * reach / size).max(0.5) * risen + depth * 0.6 * (1.0 - risen).max(0.0) + 0.04;
    let radius = recipe.growth.trunk_radius * (0.3 + 0.7 * ease(age / 0.4));
    let trunk = Trunk::grow(&form, Vec3::from_array(recipe.growth.trunk_lean).length(), top, radius, depth.min(top * 0.8), &mut rng);
    let boots_from = (trunk.len - trunk.depth) * (1.0 - recipe.own("boot_share", form.boot_share).clamp(0.0, 1.0));
    trunk.body(&mut plant.body, recipe, &form, boots_from, draft, &mut rng);

    // Leaves of a palm without a trunk rest on the ground instead of hanging.
    let hold = trunk.len - trunk.depth * 0.6;
    let room = (hold / (0.9 * reach)).clamp(0.0, 1.0);
    let [young, old] = form.rise_deg.map(f32::to_radians);
    let old = old.max(0.30) + (old - old.max(0.30)) * room;
    let leaf = Leaf {
        petiole,
        blade,
        width: recipe.own("blade_width", form.blade_width) * size,
        pairs: (recipe.own("leaflet_pairs", form.leaflet_pairs) * (0.45 + 0.55 * leafy)).round().max(6.0) as usize,
        leaflet: [recipe.foliage.leaf_length * size, recipe.foliage.leaf_width * (0.5 + 0.5 * leafy)],
        threads: form.threads * (1.0 - 0.8 * ((age - 0.3) / 0.5).clamp(0.0, 1.0)),
        size,
        color: recipe.foliage.color_for_season(season),
        floor: 0.03 - hold.max(0.0),
        draft,
        form: &form,
    };
    let rise_at = |u: f32| young + (old - young) * u.powf(0.85);
    let mut stages = vec![Stage { name: "Spear", rise: 1.52, open: 0.05, wither: 0.0, bright: 1.25 }];
    for k in 0..AGES {
        let u = (k as f32 + 0.5) / AGES as f32;
        let last = k + 1 == AGES;
        stages.push(Stage {
            name: ["FrondYoung", "FrondPrime", "FrondLevel", "FrondArched", "FrondOld"][k],
            rise: rise_at(u),
            open: if k == 0 { 0.72 } else { 1.0 },
            wither: if last { 0.35 } else { 0.0 },
            bright: 1.14 - 0.30 * u,
        });
    }
    stages.push(Stage { name: "FrondDry", rise: -0.62, open: 0.35, wither: 1.0, bright: 1.0 });
    let kinds = if draft { 1 } else { 3 };
    let root = plant.lineage;
    let built: Vec<_> = (0..stages.len() * kinds)
        .into_par_iter()
        .map(|i| leaf.build(&stages[i / kinds], &mut root.child(i as u32, 0xF20D).rng(1)))
        .collect();
    let mut leaves = Vec::new();
    for (i, (stem, [wood, foliage, accent])) in built.into_iter().enumerate() {
        leaves.push(plant.stem(stages[i / kinds].name, stem, wood, foliage, accent));
    }

    let n = (5.0 + (recipe.own("green_fronds", form.leaves) - 5.0) * leafy).round().max(4.0) as usize;
    let turn = rng.range(0.0, TAU);
    let mut stalks = Vec::with_capacity(n);
    for i in 0..n {
        let u = (i as f32 + 0.5) / n as f32;
        let k = ((u * AGES as f32) as usize).min(AGES - 1);
        let az = turn + i as f32 * GOLDEN + rng.range(-0.12, 0.12);
        let at = trunk.side(trunk.len - trunk.depth * 0.95 * u.powf(0.8), az, 0.8);
        let higher = rise_at(u) - stages[k + 1].rise + rng.range(-0.07, 0.07);
        let pose = Quat::from_rotation_y(az) * Quat::from_rotation_x(-higher) * Quat::from_rotation_z(rng.range(-0.18, 0.18));
        let scale = (0.80 + 0.20 * (u / 0.15).min(1.0)) * rng.range(0.90, 1.07);
        let (sin, cos) = stages[k + 1].rise.sin_cos();
        stalks.push((at, pose * Vec3::new(0.0, sin, cos)));
        plant.place(leaves[(k + 1) * kinds + i % kinds], at, pose, scale, rng.range(-0.4, 0.4), rng.range(0.0, TAU));
    }
    for i in 0..1 + usize::from(rng.chance(0.5)) {
        let az = turn - (i + 1) as f32 * GOLDEN;
        let pose = Quat::from_rotation_y(az) * Quat::from_rotation_x(0.05 + 0.10 * i as f32);
        plant.place(leaves[i % kinds], trunk.side(trunk.len - 0.02, az, 0.3), pose, 0.80 - 0.12 * i as f32, 0.2, 0.0);
    }

    // Dry leaves hang against the trunk, once it is tall enough to hang from.
    let hang_from = trunk.len - trunk.depth * 0.9;
    let skirt = recipe.own("skirt_length", form.skirt_length);
    let dry = (form.dead_leaves * skirt / form.skirt_length.max(1e-3)).round() as usize;
    for i in 0..dry {
        let u = (i as f32 + rng.next_f32()) / dry as f32;
        let s = hang_from - skirt * u;
        if s < reach * 0.8 {
            continue;
        }
        let az = turn + (n + i) as f32 * GOLDEN + rng.range(-0.2, 0.2);
        // Those above press the lower ones closer to the trunk.
        let pose = Quat::from_rotation_y(az)
            * Quat::from_rotation_x(0.22 * u + rng.range(-0.10, 0.12))
            * Quat::from_rotation_z(rng.range(-0.3, 0.3));
        let part = leaves[(AGES + 1) * kinds + i % kinds];
        plant.place(part, trunk.side(s, az, 0.85), pose, rng.range(0.80, 1.0), rng.range(-0.7, 0.5) - 0.3 * u, rng.range(0.0, TAU));
    }

    boots(&mut plant, &trunk, recipe, &form, boots_from, size, draft, &mut rng);
    if form.fibre > 0.0 {
        let mats: Vec<_> = (0..if draft { 1 } else { 4 })
            .map(|k| {
                let mesh = fibre(form.stalk_width[0] * size, draft, &mut root.child(k, 0xF1B2).rng(1));
                plant.part("Fibre", mesh, MeshData::default(), MeshData::default())
            })
            .collect();
        for i in 0..(form.fibre * leafy) as usize {
            let s = trunk.len - trunk.depth * rng.range(0.25, 1.8);
            if s > 0.05 {
                let az = rng.range(0.0, TAU);
                plant.place(
                    mats[i % mats.len()],
                    trunk.side(s, az, 0.9),
                    Quat::from_rotation_y(az) * Quat::from_rotation_z(rng.range(-0.5, 0.5)),
                    rng.range(0.7, 1.25),
                    rng.range(-0.8, 0.8),
                    0.0,
                );
            }
        }
    }
    if age > 0.45 {
        clusters(&mut plant, &trunk, &stalks, recipe, &form.fruit, season, draft, &mut rng);
    }

    let (mut graph, body, protos) = plant.finish(radius);
    // The axis follows the curve of the trunk, so that collision and sway do too.
    let marks: Vec<f32> = (0..=6).map(|k| k as f32 / 6.0 * trunk.len).collect();
    let points: Vec<Vec3> = marks.iter().map(|&s| trunk.at(s).0).collect();
    let radii: Vec<f32> = marks.iter().map(|&s| trunk.thick(s)).collect();
    graph.branches = BranchTable::default();
    graph.branches.push_branch(root.child(0, 1), None, 0.0, 0, BranchRole::Trunk, age, 1.0, 1.0, &points, &radii, &[Vec3::Z; 7]);
    (graph, body, protos)
}

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * (2.0 - x)
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn rgb(c: [f32; 3]) -> Vec3 {
    Vec3::from_array(c)
}

struct Trunk {
    /// Evenly spaced points from the ground to the bud.
    line: Vec<Vec3>,
    len: f32,
    radius: f32,
    /// Length at the top that carries the green leaves.
    depth: f32,
    foot: f32,
    foot_height: f32,
    taper: f32,
}

/// One loop of the trunk's skin.
struct Loop {
    s: f32,
    /// How far it stands out from the smooth trunk.
    out: f32,
    /// Leaf scars are not quite level.
    tilt: f32,
    turn: f32,
    shade: f32,
    /// Moves the texture around the trunk.
    shift: f32,
}

impl Trunk {
    /// `lean` is how far the crown stands from above the foot, as a share of the height.
    fn grow(form: &PalmForm, lean: f32, top: f32, radius: f32, depth: f32, rng: &mut LineageRng) -> Self {
        const N: usize = 64;
        let az = rng.range(0.0, TAU);
        let (out, across) = (Vec3::new(az.sin(), 0.0, az.cos()), Vec3::new(az.cos(), 0.0, -az.sin()));
        // It leaves the ground at a slant and rights itself.
        let slant = lean * rng.range(0.45, 1.45) / 0.4;
        let (wave, phase, turns) = (0.006 + lean * rng.range(0.1, 0.4), rng.range(0.0, TAU), rng.range(0.8, 1.6));
        let mut p = Vec3::ZERO;
        let mut line = vec![p];
        for i in 0..N {
            let t = (i as f32 + 0.5) / N as f32;
            let a = slant * (1.0 - t).powf(1.5);
            let side = wave * ((t * turns * TAU + phase).sin() - phase.sin());
            p += (out * a.sin() + Vec3::Y * a.cos() + across * side).normalize() / N as f32;
            line.push(p);
        }
        let len = top / p.y;
        line.iter_mut().for_each(|q| *q *= len);
        Self { line, len, radius, depth, foot: form.foot, foot_height: form.foot_height.min(len * 0.3).max(0.01), taper: form.taper }
    }

    /// Centre and direction at the length `s` above the ground.
    fn at(&self, s: f32) -> (Vec3, Vec3) {
        if s <= 0.0 {
            return (Vec3::Y * s, Vec3::Y);
        }
        let (p, d) = along(&self.line, s / self.len);
        // Level where it meets the ground.
        (p, Vec3::Y.lerp(d, smooth(s / (4.0 * self.radius))).normalize())
    }

    fn thick(&self, s: f32) -> f32 {
        let s = s.clamp(0.0, self.len);
        let swell = 1.0 + (self.foot - 1.0) * (-(s / self.foot_height).powf(1.3)).exp();
        let bud = 1.0 - 0.72 * smooth((s - self.len + self.depth) / self.depth);
        self.radius * swell * (1.0 - (1.0 - self.taper) * s / self.len) * bud
    }

    /// The place `share` of the way from the centre to the skin, toward `az`.
    fn side(&self, s: f32, az: f32, share: f32) -> Vec3 {
        let (p, d) = self.at(s);
        let x = (Vec3::X - d * d.x).normalize();
        p + (x * az.sin() + x.cross(d) * az.cos()) * (self.thick(s) * share)
    }

    /// The bare skin, with a ring for every lost leaf up to `boots_from`.
    fn body(&self, m: &mut MeshData, recipe: &SpeciesRecipe, form: &PalmForm, boots_from: f32, draft: bool, rng: &mut LineageRng) {
        let sides = if draft { 12 } else { 30 };
        let plain = |s: f32, shift: f32| Loop { s, out: 0.0, tilt: 0.0, turn: 0.0, shade: 1.0, shift };
        let mut shift = 0.0;
        let mut loops = vec![plain(-0.06 - 0.3 * self.radius, shift)];
        let mut s = 0.0;
        while s < self.len - 0.012 {
            if !draft && form.ring_spacing > 0.0 && s < boots_from {
                // Leaves followed one another faster and faster, so scars lie closer together higher up.
                let step = form.ring_spacing * (1.35 - 0.7 * s / self.len) * rng.range(0.7, 1.3);
                let (tilt, turn, lip) = (step * rng.range(0.0, 0.2), rng.range(0.0, TAU), self.thick(s) * 0.022 * rng.range(0.5, 1.3));
                for (f, out, shade) in [(0.0, 1.0, 1.08), (0.10, -1.0, 0.58), (0.32, -0.8, 0.74), (0.44, 0.35, 1.0)] {
                    loops.push(Loop { s: s + f * step, out: out * lip, tilt, turn, shade, shift });
                    // The jump hides in the groove, and no crack comes back at the same place higher up.
                    if f == 0.0 {
                        shift = rng.next_f32();
                    }
                }
                s += step;
            } else {
                loops.push(plain(s, shift));
                s += (self.len * 0.12).min(if draft { 0.35 } else { 0.10 });
            }
        }
        loops.push(plain(self.len, shift));
        let frames: Vec<_> = loops
            .iter()
            .map(|l| {
                let (p, d) = self.at(l.s);
                let x = (Vec3::X - d * d.x).normalize();
                (p, x, x.cross(d), d, self.thick(l.s))
            })
            .collect();
        let (p1, p2, p3) = (rng.range(0.0, TAU), rng.range(0.0, TAU), rng.range(0.0, TAU));
        let point = |i: usize, k: usize| {
            let (l, (p, x, z, d, r)) = (&loops[i], frames[i]);
            let a = k as f32 * TAU / sides as f32;
            let uneven = 0.014 * (2.0 * a + p1 + l.s * 0.9).sin() + 0.011 * (3.0 * a + p2 - l.s * 1.7).sin();
            let roots = 0.05 * (-l.s.max(0.0) / 0.12).exp() * (5.0 * a + p3).sin();
            p + (x * a.sin() + z * a.cos()) * (r * (1.0 + uneven + roots) + l.out) + d * (l.tilt * (a - l.turn).cos())
        };
        let [base, upper, dark] = [recipe.bark.base_color, recipe.bark.upper_color, recipe.bark.crevice_color].map(rgb);
        let color = |i: usize, k: usize| {
            let (s, a) = (loops[i].s, k as f32 * TAU / sides as f32);
            if s > boots_from {
                return dark * 1.5;
            }
            let weathered = 1.0 + 0.09 * (s * 2.3 + p1 + 1.3 * a.sin()).sin() + 0.07 * (s * 5.9 + p2 + 1.7 * a.cos()).sin();
            let damp = 1.0 - 0.35 * (-s.max(0.0) / 0.15).exp();
            base.lerp(upper, smooth(s / (self.len * recipe.bark.upper_transition_t).max(0.1))) * (1.25 * loops[i].shade * weathered * damp)
        };
        let tiles = (TAU * self.radius / TILE).round().max(1.0);
        let uv = |i: usize, k: usize| Vec2::new(k as f32 / sides as f32 * tiles + loops[i].shift, loops[i].s / TILE);
        let last = loops.len() - 1;
        let ends = [frames[0].0 - Vec3::Y * 0.02, frames[last].0 + frames[last].3 * (0.4 * frames[last].4)];
        shell(m, loops.len(), sides, ends, 0, point, color, uv, |i| 0.04 * (loops[i].s / self.len).max(0.0));
    }
}

/// A solid stalk through `line`, which gives a position along the part and a place. `half` gives half its width and half its
/// thickness, `grain` the stretch of texture it wears. Its width lies along `across`; the side `direction x across` is flatter,
/// as the upper side of a leafstalk is.
#[allow(clippy::too_many_arguments)]
fn beam(
    m: &mut MeshData,
    line: &[(f32, Vec3)],
    across: Vec3,
    sides: usize,
    mat: u8,
    grain: [f32; 2],
    half: impl Fn(f32) -> [f32; 2],
    color: impl Fn(f32, f32) -> Vec3,
) {
    let last = line.len() - 1;
    let frames: Vec<_> = (0..=last)
        .map(|i| {
            let d = (line[(i + 1).min(last)].1 - line[i.saturating_sub(1)].1).normalize_or(Vec3::Y);
            let side = (across - d * across.dot(d)).normalize_or(d.any_orthonormal_vector());
            (line[i].1, d, side, d.cross(side), half(line[i].0))
        })
        .collect();
    let round = |k: usize| (k as f32 * TAU / sides as f32).sin_cos();
    let point = |i: usize, k: usize| {
        let (p, _, side, up, h) = frames[i];
        let (y, x) = round(k);
        p + side * (x.signum() * x.abs().powf(0.8) * h[0]) + up * (y * h[1] * if y > 0.0 { 0.55 } else { 1.0 })
    };
    let ends = [frames[0].0 - frames[0].1 * 0.0005, frames[last].0 + frames[last].1 * (0.1 * frames[last].4[1])];
    let uv = |i: usize, k: usize| Vec2::new(k as f32 / sides as f32, mix(grain[0], grain[1], i as f32 / last as f32));
    shell(m, line.len(), sides, ends, mat, point, |i, k| color(line[i].0, round(k).0), uv, |i| 0.6 * line[i].0);
}

/// The midrib of a leaf in the YZ plane: it leaves at `rise` and sinks under its own weight, the more the flatter it lies.
fn midrib(rise: f32, sag: f32, len: f32, floor: f32) -> Vec<Vec3> {
    let (mut a, mut p) = (rise, Vec3::ZERO);
    let mut out = vec![p];
    for i in 0..RIB {
        let t = (i as f32 + 0.5) / RIB as f32;
        a -= sag * a.cos().max(0.0) * 2.0 * t / RIB as f32;
        p += Vec3::new(0.0, a.sin(), a.cos()) * (len / RIB as f32);
        out.push(Vec3::new(p.x, p.y.max(floor), p.z));
    }
    out
}

/// Place and direction at `t` on the drawn line, which cuts the corners of the ideal curve.
fn on(pts: &[Vec3], t: f32) -> (Vec3, Vec3) {
    let u = t.clamp(0.0, 1.0) * (pts.len() - 1) as f32;
    let i = (u as usize).min(pts.len() - 2);
    (pts[i].lerp(pts[i + 1], u - i as f32), along(pts, t).1)
}

/// Carries a blade on from its last row: `len` further along `dir`, sinking by `droop`, half as wide as `half` says.
fn hang(rows: &mut Vec<Row>, mut dir: Vec3, len: f32, steps: usize, droop: f32, floor: f32, half: impl Fn(f32) -> f32) {
    let Some(&foot) = rows.last() else { return };
    let (mut at, mut side, mut up) = (foot.at, foot.side, foot.up);
    for i in 1..=steps {
        let v = i as f32 / steps as f32;
        dir = (dir - Vec3::Y * (droop * (0.4 + 1.2 * v) / steps as f32)).normalize();
        at += dir * (len / steps as f32);
        at.y = at.y.max(floor);
        side = (side - dir * side.dot(dir)).normalize_or(side);
        let flat = dir.cross(side);
        up = if flat.dot(up) < 0.0 { -flat } else { flat };
        let w = if i == steps { 0.0 } else { half(v) };
        rows.push(Row { at, side, up, left: w, right: w });
    }
}

/// A loose, curling thread that starts at `at`.
#[allow(clippy::too_many_arguments)]
fn thread(m: &mut MeshData, mut at: Vec3, mut dir: Vec3, len: f32, half: f32, droop: f32, mat: u8, color: Vec3, rng: &mut LineageRng) {
    const STEPS: usize = 7;
    let mut side = dir.any_orthonormal_vector();
    let mut rows = Vec::with_capacity(STEPS + 1);
    for i in 0..=STEPS {
        let w = if i == STEPS { 0.0 } else { half };
        rows.push(Row { at, side, up: dir.cross(side), left: w, right: w });
        dir = (dir + rng.unit_vec3() * 0.55 - Vec3::Y * (droop / STEPS as f32)).normalize_or(-Vec3::Y);
        side = (side - dir * side.dot(dir)).normalize_or(dir.any_orthonormal_vector());
        at += dir * (len / STEPS as f32);
    }
    lamina(m, &rows, 0.0, mat, |_, _| color, |_| 0.1);
}

/// Sizes of this plant's leaves, in metres.
struct Leaf<'a> {
    form: &'a PalmForm,
    petiole: f32,
    blade: f32,
    width: f32,
    pairs: usize,
    leaflet: [f32; 2],
    threads: f32,
    /// Size of its leaves against those of a grown plant.
    size: f32,
    color: Vec3,
    /// The ground, seen from a leaf's foot.
    floor: f32,
    draft: bool,
}

impl Leaf<'_> {
    /// The line it bends along, then stalk, blade, and what else is on it.
    fn build(&self, stage: &Stage, rng: &mut LineageRng) -> (Stem, [MeshData; 3]) {
        match self.form.blade {
            PalmBlade::Feather => self.feather(stage, rng),
            PalmBlade::Fan => self.fan(stage, rng),
        }
    }

    /// Half the width and half the thickness of the stalk, `s` metres from the trunk.
    fn girth(&self, s: f32) -> [f32; 2] {
        let clasp = (-(s / (0.17 * self.size)).powf(1.4)).exp();
        let [foot, mid] = self.form.stalk_width.map(|w| 0.5 * w * self.size);
        [mix(mid, foot, clasp), mid * 0.75 + (foot - mid) * 0.22 * clasp]
    }

    /// What the wind bends: the stalk, and all of the leaf's area beyond `bare`.
    fn stem(&self, line: Vec<Vec3>, len: f32, bare: f32, tip: f32) -> Stem {
        let n = line.len();
        let t = |i: usize| i as f32 / (n - 1) as f32;
        let thick = |t: f32| self.girth(t * len)[1] * (1.0 - (1.0 - tip) * ((t - bare) / (1.0 - bare)).clamp(0.0, 1.0));
        Stem {
            radius: (0..n).map(|i| thick(t(i)).max(0.0012)).collect(),
            leaves: (0..n).map(|i| if t(i) > bare { 1.0 } else { 0.0 }).collect(),
            line,
            fan: false,
        }
    }

    /// The stalk along `pts`, narrowing to `tip` of its width beyond `bare`, a share of its length.
    fn stalk(&self, m: &mut MeshData, pts: &[Vec3], len: f32, bare: f32, tip: f32, stage: &Stage) {
        let mut line: Vec<(f32, Vec3)> =
            [0.0, 0.05, 0.11, 0.18, 0.27, 0.38].map(|s: f32| s * self.size / len).map(|t| (t, on(pts, t).0)).to_vec();
        let from = line[5].0 + 0.02;
        line.extend((0..=RIB).map(|i| (i as f32 / RIB as f32, pts[i])).filter(|p| p.0 > from).step_by(if self.draft { 4 } else { 1 }));
        if self.draft {
            line.push((1.0 + 1e-3, pts[RIB] + (pts[RIB] - pts[RIB - 1]) * 0.04));
        }
        let half =
            |t: f32| self.girth(t * len).map(|g| (g * (1.0 - (1.0 - tip) * ((t - bare) / (1.0 - bare)).clamp(0.0, 1.0))).max(0.0012));
        let [foot, further] = self.form.stalk_color.map(rgb);
        let color = |t: f32, y: f32| {
            let live = foot.lerp(further, smooth(t * len / (0.55 * self.size))) * stage.bright.min(1.1);
            // The trunk's texture is darker than the colour it stands for.
            withered(live, 0.8 * (stage.wither - 0.3).max(0.0) / 0.7) * (1.35 + 0.1 * y)
        };
        beam(m, &line, Vec3::X, if self.draft { 6 } else { 10 }, 0, CLEAR, half, color);
    }

    fn feather(&self, stage: &Stage, rng: &mut LineageRng) -> (Stem, [MeshData; 3]) {
        let (mut wood, mut blade) = (MeshData::default(), MeshData::default());
        let form = self.form;
        let len = self.petiole + self.blade;
        let bare = self.petiole / len;
        let dry = stage.wither >= 1.0;
        let mut pts = midrib(stage.rise, form.sag * rng.range(0.8, 1.2) * if dry { 1.5 } else { 1.0 }, len, self.floor);
        let sway = rng.signed() * 0.07 * len * stage.open;
        for (i, p) in pts.iter_mut().enumerate() {
            p.x = sway * (i as f32 / RIB as f32).powi(2);
        }
        let twist = rng.signed() * 0.7 * stage.open;
        self.stalk(&mut wood, &pts, len, bare, 0.13, stage);

        let [long, wide] = self.leaflet;
        let green = withered(self.color * stage.bright, stage.wither.powi(4));
        let spines = if form.thorns > 0.0 { 0.15 } else { 0.0 };
        let steps = match (self.draft, form.droop > 0.3) {
            (true, _) => 3,
            (_, true) => 9,
            _ => 6,
        };
        let fold = form.leaflet_fold * if dry { 2.5 } else { 1.0 };
        for sign in [-1.0, 1.0] {
            let shift = rng.range_u32(0, 2) as usize;
            for i in 0..self.pairs {
                let member = (i + shift) % 3;
                // Members of a group stand closer together than groups do.
                let even = i as f32 + 0.5 + 0.38 * form.bristly * (1.0 - member as f32) + rng.range(-0.12, 0.12);
                let u = (even / self.pairs as f32).clamp(0.0, 1.0);
                let t = bare + (1.0 - bare) * u * 0.985;
                let (p, d) = on(&pts, t);
                let x = Quat::from_axis_angle(d, twist * u * u) * (Vec3::X - d * d.x).normalize_or(Vec3::X);
                let up = d.cross(x);
                let raise = (0.12 + form.bristly * ([-0.50, 0.10, 0.75][member] + rng.range(-0.15, 0.15))) * stage.open;
                let lean = mix(1.45, 0.45 + 0.35 * form.bristly + 0.60 * u * u + rng.range(-0.05, 0.05), stage.open);
                let out = x * (sign * raise.cos()) + up * raise.sin();
                let dir = (out * lean.cos() + d * lean.sin()).normalize();
                let is_spine = u < spines;
                let (l, half, droop, steps) = if is_spine {
                    (form.thorns * self.size * (0.30 + 0.70 * u / spines) * rng.range(0.8, 1.1), 0.0042 * self.size, 0.0, 2)
                } else {
                    let v = (u - spines) / (1.0 - spines);
                    let l = long * (0.60 + 0.40 * smooth(v / 0.28)) * (1.0 - 0.70 * v.powf(2.6)) * rng.range(0.94, 1.06);
                    let limp = form.droop * rng.range(0.75, 1.3) * mix(0.15, 1.0, stage.open) * if dry { 2.0 } else { 1.0 };
                    (l, 0.5 * wide * (1.0 - 0.45 * v.powi(3)) * if dry { 0.7 } else { 1.0 }, 1.9 * limp, steps)
                };
                let side = (d - dir * d.dot(dir)).normalize_or(up);
                let flat = dir.cross(side);
                let up = if flat.dot(up) < 0.0 { -flat } else { flat };
                // It sits on the flank of the midrib.
                let flank = 0.8 * self.girth(t * len)[0] * (1.0 - 0.87 * ((t - bare) / (1.0 - bare)).clamp(0.0, 1.0));
                let mut rows = vec![Row { at: p + x * (sign * flank), side, up, left: half * 0.45, right: half * 0.45 }];
                hang(&mut rows, dir, l, steps, droop, self.floor, |v| half * (0.45 + 0.55 * smooth(v / 0.18)) * (1.0 - v.powf(2.4)));
                let shade = rng.range(0.90, 1.10);
                let dry_tip = stage.wither * rng.range(0.6, 1.4) * (0.4 + 0.8 * u);
                let color = |v: f32, e: f32| {
                    let c = green * (shade * (0.86 + 0.20 * v) * if e == 0.0 { 1.14 } else { 1.0 });
                    if is_spine {
                        c.lerp(rgb(form.stalk_color[1]), 0.6)
                    } else {
                        withered(c, if dry { 0.0 } else { (dry_tip * v * v * 1.6).min(1.0) })
                    }
                };
                lamina(&mut blade, &rows, fold, 1, color, |v| t * 0.6 + 0.12 * v);
            }
        }
        (self.stem(pts, len, bare, 0.13), [wood, blade, MeshData::default()])
    }

    fn fan(&self, stage: &Stage, rng: &mut LineageRng) -> (Stem, [MeshData; 3]) {
        let (mut wood, mut blade, mut extra) = (MeshData::default(), MeshData::default(), MeshData::default());
        let form = self.form;
        let dry = stage.wither >= 1.0;
        let (front, back) = (self.blade * 0.66, self.blade * 0.36);
        // The stalk runs on into the blade for a short way.
        let len = self.petiole + front * 0.22;
        let bare = self.petiole / len;
        let pts = midrib(stage.rise, form.sag * rng.range(0.8, 1.2) * if dry { 3.0 } else { 1.0 }, len, self.floor);
        self.stalk(&mut wood, &pts, len, bare, 0.18, stage);

        let (hub, d) = on(&pts, bare);
        let x = Vec3::X;
        // A spread blade nods a little against its stalk.
        let ahead = Quat::from_rotation_x(0.28 * stage.open * f32::from(u8::from(!dry))) * d;
        let up = ahead.cross(x);
        let spread = if dry { 0.33 } else { mix(0.03, 1.0, stage.open) };
        let cup = if dry { 0.0 } else { rng.range(0.10, 0.26) + 0.5 * (1.0 - stage.open) };
        let place = |a: f32, r: f32| {
            let (sin, cos) = (a * spread).sin_cos();
            let p = hub + (ahead * cos + x * sin) * r + up * (r * cup * sin.abs() - 0.16 * r * r / front + 0.003 * self.size);
            p.with_y(p.y.max(self.floor))
        };
        let [free, wide] = self.leaflet;
        let rim = |q: f32| mix(front, back, q.powf(1.5)) * mix(1.0, (self.width / self.blade) / 0.92, (PI * q).sin().max(0.0));
        let count = ((FAN * 2.0 * (rim(0.45) - free * 0.8).max(front * 0.2) / wide.max(1e-3)).round() as usize).clamp(18, 90);
        let half = FAN / count as f32;
        // A pleat keeps its width, so it is deep where the fan is closed.
        let fold = ((1.09f32 / spread).powi(2) - 1.0).sqrt().min(9.0);
        let (joined, loose) = if self.draft {
            (2, 3)
        } else if dry {
            (3, 6)
        } else {
            (5, 8)
        };
        let green = withered(self.color * stage.bright, stage.wither.powi(4));
        let mut splits = Vec::new();
        for k in 0..count {
            let a = -FAN + half * (2 * k + 1) as f32;
            let q = (a / FAN).abs();
            let reach = rim(q);
            let whole = (reach - free * mix(1.0, 0.62, q)).max(reach * 0.3);
            let mut rows: Vec<Row> = (0..=joined)
                .map(|i| {
                    let r = mix(0.045 * front, whole, i as f32 / joined as f32);
                    let (e0, e1) = (place(a - half, r), place(a + half, r));
                    let along = place(a, r * 1.01) - place(a, r * 0.99);
                    let side = (e1 - e0).normalize_or(x);
                    let n = along.cross(side).normalize_or(up);
                    let n = if n.dot(up) < 0.0 { -n } else { n };
                    let w = 0.5 * e0.distance(e1);
                    Row { at: (e0 + e1) * 0.5 - n * (w * fold), side, up: n, left: w, right: w }
                })
                .collect();
            let edge = rows[joined];
            splits.push(place(a + half, whole));
            let dir = (rows[joined].at - rows[joined - 1].at).normalize();
            let limp =
                form.droop * rng.range(0.7, 1.35) * mix(0.1, 1.0, stage.open) * if dry { 1.4 } else { 0.8 + 0.6 * stage.wither / 0.35 };
            hang(&mut rows, dir, (reach - whole) * rng.range(0.93, 1.08), loose, 2.4 * limp, self.floor, |v| {
                edge.left * (1.0 - v.powf(1.5))
            });
            let shade = rng.range(0.92, 1.08);
            let dry_tip = stage.wither * rng.range(0.5, 1.5);
            let color = |v: f32, e: f32| {
                // Down in a pleat it is darker; the ribs are pale.
                let c = green * (shade * (0.90 + 0.14 * v) * if e == 0.0 { 1.12 } else { 0.94 });
                withered(c, if dry { 0.0 } else { (dry_tip * v.powi(5)).min(1.0) })
            };
            lamina(&mut blade, &rows, fold, 1, color, |v| 0.5 + 0.4 * v * v);
        }
        // The stalk bends. The blade is stiff and goes along with its end.
        let mut stem = self.stem(pts.clone(), len, bare, 0.18);
        let last = stem.leaves.len() - 1;
        stem.leaves[..last].fill(0.0);
        stem.leaves[last] = 1.0;
        if self.draft {
            return (stem, [wood, blade, extra]);
        }
        let threads = if dry { 0.0 } else { self.threads };
        for _ in 0..threads as usize {
            let k = rng.range_u32(0, count as u32 - 2) as usize;
            let dir = (splits[k] - hub).normalize_or(ahead) + rng.unit_vec3() * 0.4;
            thread(
                &mut extra,
                splits[k],
                dir.normalize_or(ahead),
                rng.range(0.12, 0.32) * self.size,
                0.0005,
                0.8,
                2,
                Vec3::new(0.66, 0.64, 0.52),
                rng,
            );
        }
        // Hooked teeth along both edges of the stalk.
        if form.thorns > 0.0 {
            let n = (self.petiole / (0.021 * self.size)) as usize;
            for i in 2..n {
                for sign in [-1.0, 1.0] {
                    let t = bare * (i as f32 + rng.range(-0.3, 0.3)) / n as f32;
                    let (p, d) = on(&pts, t);
                    let l = form.thorns * self.size * rng.range(0.55, 1.1) * (1.15 - 0.6 * i as f32 / n as f32);
                    let foot = p + x * (sign * self.girth(t * len)[0] * 0.8);
                    let hook = if rng.chance(0.75) { 0.8 } else { -0.8 };
                    let row = |far: f32, on: f32, w: f32| Row {
                        at: foot + x * (sign * l * far) + d * (l * on * hook),
                        side: d,
                        up: d.cross(x),
                        left: w,
                        right: w,
                    };
                    let rows = [row(0.0, 0.0, l * 0.42), row(0.75, 0.08, l * 0.22), row(1.2, 0.55, 0.0)];
                    lamina(&mut wood, &rows, 0.0, 0, |v, _| Vec3::new(0.36, 0.13, 0.05) * (1.3 - 0.5 * v), |_| t * 0.6);
                }
            }
        }
        (stem, [wood, blade, extra])
    }
}

/// Stubs of old leaves in the spiral that the leaves stood in, from `from` up to the crown.
#[allow(clippy::too_many_arguments)]
fn boots(
    plant: &mut Plant,
    trunk: &Trunk,
    recipe: &SpeciesRecipe,
    form: &PalmForm,
    from: f32,
    size: f32,
    draft: bool,
    rng: &mut LineageRng,
) {
    let to = trunk.len - trunk.depth * 0.7;
    let [wide, long] = form.boot_size.map(|b| b * size);
    if recipe.own("boot_share", form.boot_share) <= 0.0 || from >= to {
        return;
    }
    let root = plant.lineage;
    let kinds = if draft { 1 } else { 6 };
    // Those just below the crown are long and freshly cut; further down they have weathered and worn short.
    let mut parts = Vec::new();
    for (g, name) in ["BootWorn", "BootOld", "BootFresh"].into_iter().enumerate() {
        for k in 0..kinds {
            let mesh = boot(recipe, form, wide, long, g, draft, &mut root.child((g * 8 + k) as u32, 0xB007).rng(1));
            parts.push(plant.part(name, mesh, MeshData::default(), MeshData::default()));
        }
    }
    let fresh_from = to - 4.0 * trunk.radius;
    let start = rng.range(0.0, TAU);
    let (mut s, mut i) = (from.max(0.02), 0usize);
    while s < to {
        let grade =
            if s + rng.range(-0.15, 0.15) > fresh_from { 2 } else { usize::from((s - from) / (to - from) + rng.range(-0.25, 0.25) > 0.30) };
        let az = start + i as f32 * GOLDEN + rng.range(-0.11, 0.11);
        let foot = (s + rng.range(-0.12, 0.12) * wide).max(0.01);
        let (_, d) = trunk.at(foot);
        let r = trunk.thick(foot);
        let pose = Quat::from_rotation_arc(Vec3::Y, d) * Quat::from_rotation_y(az) * Quat::from_rotation_z(rng.range(-0.17, 0.17));
        let sink = if form.boot_split { 0.07 * r + 0.008 } else { 0.19 * wide };
        // Picked at random, since any fixed order would show as spiral stripes.
        let part = parts[grade * kinds + rng.range_u32(0, kinds as u32 - 1) as usize];
        plant.place(part, trunk.side(foot, az, (1.0 - sink / r).max(0.3)), pose, rng.range(0.82, 1.18), rng.range(-1.0, 1.0), 0.0);
        s += wide * wide * 0.52 / (TAU * r);
        i += 1;
    }
}

/// One stub: its foot at the origin, inside the trunk, growing up (+Y) and out (+Z). `grade` is 0 = worn, 1 = old, 2 = fresh.
fn boot(recipe: &SpeciesRecipe, form: &PalmForm, wide: f32, long: f32, grade: usize, draft: bool, rng: &mut LineageRng) -> MeshData {
    let mut m = MeshData::default();
    let long = long * [0.7, 0.9, 1.9][grade];
    let weathered = rng.range(0.68, 1.12);
    let [side, dark] = [recipe.bark.upper_color, recipe.bark.crevice_color].map(|c| rgb(c) * weathered);
    let foot = [side.lerp(dark, 0.35), side, rgb(form.stalk_color[0]).lerp(side, 0.5)][grade];
    let cut = side.lerp(Vec3::new(0.50, 0.40, 0.27), [0.10, 0.28, 0.80][grade]);
    if !form.boot_split {
        let lean = rng.range(0.55, 0.80);
        cut_base(
            &mut m,
            [wide, wide * 0.36, long * rng.range(0.75, 1.3)],
            lean,
            grade == 0,
            [dark, foot, cut].map(|c| c * 1.3),
            draft,
            rng,
        );
        return m;
    }
    let grain = [rng.range(0.15, 0.4), rng.range(0.6, 0.9)];
    let steps = if draft { 3 } else { 6 };
    let sides = if draft { 6 } else { 10 };
    let shape = |lean: f32, splay: f32, w: f32, thick: f32, l: f32, m: &mut MeshData| {
        let end = Vec3::new(splay, l, 0.0);
        let place = |t: f32| end * t + Vec3::Z * (l * lean * t.powf(0.8) + 0.03 * (PI * t).sin() * w / 0.15);
        let mut line: Vec<(f32, Vec3)> = (0..=steps).map(|i| i as f32 / steps as f32).map(|t| (t, place(t))).collect();
        // The cut face: a pale disc a little inside the rim.
        line.push((1.01, place(1.0) + (place(1.0) - place(0.9)).normalize() * 0.0025));
        let half = |t: f32| {
            let body = (0.72 + 0.28 * smooth(t / 0.25)) * (1.0 - 0.42 * smooth((t - 0.2) / 0.8));
            let rim = if t > 1.0 { 0.84 } else { 1.0 };
            [0.5 * w * body * rim, 0.5 * thick * (1.0 - 0.25 * t) * rim]
        };
        let color = |t: f32, y: f32| if t > 1.0 { cut * 1.3 } else { dark.lerp(foot, smooth(t * 1.8)) * (1.25 - 0.15 * y) };
        beam(m, &line, Vec3::X, sides, 0, grain, half, color);
    };
    // As the trunk thickens, a leaf's broad foot tears down the middle and the halves cross those of its neighbours.
    for sign in [-1.0, 1.0] {
        let l = long * rng.range(0.8, 1.15);
        shape(rng.range(0.16, 0.34), sign * wide * rng.range(0.42, 0.62), wide * 0.52, 0.016, l, &mut m);
    }
    m
}

/// The foot of a leaf cut off close to the trunk: a flat, keeled body of `size` (width, thickness, length) that leans out, and a
/// diamond-shaped cut that faces away from the trunk. `colors` are those of its foot, its sides and the cut.
fn cut_base(m: &mut MeshData, size: [f32; 3], lean: f32, worn: bool, colors: [Vec3; 3], draft: bool, rng: &mut LineageRng) {
    let [wide, thick, long] = size;
    let d = Vec3::new(rng.range(-0.12, 0.12), lean.cos(), lean.sin()).normalize();
    let out = (Vec3::Z - d * d.z).normalize();
    let x = d.cross(out);
    let corners = [(-1.0, 0.0), (-0.58, -0.24), (0.58, -0.24), (1.0, 0.0), (0.32, 0.58), (-0.32, 0.58)]
        .map(|(a, b): (f32, f32)| Vec2::new(a * 0.5 * wide * rng.range(0.90, 1.08), (b + rng.range(-0.09, 0.09)) * thick));
    // Two points at each corner keep the edge between them sharp.
    let blunt = if worn { 0.20 } else { 0.06 };
    let outline: Vec<Vec2> = (0..6)
        .flat_map(|k| {
            let c = corners[k];
            [c.lerp(corners[(k + 5) % 6], blunt), c.lerp(corners[(k + 1) % 6], blunt)]
        })
        .collect();
    let n = Vec3::new(rng.range(-0.28, 0.28), rng.range(0.05, 0.50), 1.0).normalize();
    let steps: &[f32] = if draft { &[0.0, 1.0] } else { &[0.0, 0.3, 0.65, 1.0] };
    let mut loops: Vec<Vec<Vec3>> = steps
        .iter()
        .map(|&f| {
            let place = |c: &Vec2| {
                let q = x * c.x + out * c.y;
                let reach = ((d * long - q).dot(n) / d.dot(n)).max(long * 0.2);
                q * (1.0 + 0.22 * (1.0 - f).powi(2)) + d * (reach * f)
            };
            let rough = if f == 1.0 { 0.0 } else { 0.012 * wide };
            outline.iter().map(place).map(|p| p + out * (rough * rng.signed())).collect()
        })
        .collect();
    // The cut starts right behind its rim, so that the light breaks there. Its fibres have torn unevenly.
    let rim = loops[loops.len() - 1].clone();
    let middle = rim.iter().sum::<Vec3>() / rim.len() as f32;
    for (inward, uneven) in [(if worn { 0.08 } else { 0.025 }, 0.0), (0.45, 0.014)] {
        loops.push(rim.iter().map(|p| p.lerp(middle, inward) + n * (0.0012 + uneven * wide * rng.signed())).collect());
    }
    let sides = outline.len();
    let color = |i: usize, _: usize| match steps.get(i) {
        Some(&f) => colors[0].lerp(colors[1], smooth(f * 1.6)),
        None => colors[2],
    };
    let from = rng.range(0.2, 0.6);
    // The bark goes round the sides, and lies flat across the cut.
    let flat = |p: Vec3| Vec2::new(p.dot(x), p.dot(out)) * (0.7 / TILE) + Vec2::splat(from);
    let uv = |i: usize, k: usize| {
        if i < steps.len() { Vec2::new(k as f32 / sides as f32, from + (i as f32 / loops.len() as f32) * long / TILE) } else { flat(loops[i][k % sides]) }
    };
    shell(m, loops.len(), sides, [Vec3::ZERO, middle + n * 0.0012], 0, |i, k| loops[i][k], color, uv, |_| 0.05);
    *m.uvs.last_mut().expect("the middle of the cut") = flat(middle);
}

/// A torn piece of the brown cloth between leaf bases, its foot at the origin, inside the trunk.
fn fibre(wide: f32, draft: bool, rng: &mut LineageRng) -> MeshData {
    let mut m = MeshData::default();
    let brown = Vec3::new(0.25, 0.145, 0.07);
    let tall = wide * rng.range(1.2, 1.8);
    let rows: Vec<Row> = (0..=6)
        .map(|i| {
            let t = i as f32 / 6.0;
            let at = Vec3::new(0.0, tall * t, wide * t.sqrt() * (0.42 + rng.range(-0.02, 0.02)));
            let w = 0.5 * wide * (0.7 + 0.4 * (PI * t).sin());
            Row { at, side: Vec3::X, up: Vec3::Z, left: w * rng.range(0.7, 1.1), right: w * rng.range(0.7, 1.1) }
        })
        .collect();
    lamina(&mut m, &rows, -0.35, 0, |t, s| brown * (0.75 + 0.35 * t + 0.1 * s), |_| 0.05);
    let cloth = m.positions.len() as u32;
    for _ in 0..if draft { 6 } else { 70 } {
        let from = m.positions[rng.range_u32(6, cloth - 1) as usize];
        let dir = Vec3::new(rng.signed(), rng.range(-0.3, 0.9), rng.range(0.1, 0.8)).normalize_or(Vec3::Z);
        let color = brown * rng.range(0.7, 1.7);
        thread(&mut m, from, dir, wide * rng.range(0.6, 1.8), 0.0011, 1.8, 0, color, rng);
    }
    m
}

/// Hangs the clusters of flowers and fruit that the season has among the lower leaf bases. `stalks` are the foot and the direction
/// of each leaf.
#[allow(clippy::too_many_arguments)]
fn clusters(
    plant: &mut Plant,
    trunk: &Trunk,
    stalks: &[(Vec3, Vec3)],
    recipe: &SpeciesRecipe,
    f: &PalmFruit,
    season: Season,
    draft: bool,
    rng: &mut LineageRng,
) {
    let mut kinds: Vec<(&str, Option<f32>)> = Vec::new();
    if let Some(at) = f.fruit_seasons.iter().position(|s| *s == season) {
        match f.fruit_seasons.len() {
            4.. => kinds.extend([
                ("FruitUnripe", Some(0.0)),
                ("FruitRipening", Some(0.5)),
                ("FruitRipe", Some(1.0)),
                ("FruitUnripe", Some(0.15)),
            ]),
            1 => kinds.extend([("FruitRipe", Some(1.0)); 2]),
            n => kinds.extend([("Fruit", Some(at as f32 / (n - 1) as f32)); 2]),
        }
    }
    if f.flower_seasons.contains(&season) {
        kinds.push(("Flowers", None));
    }
    let len = recipe.own("inflorescence_length", f.length);
    let hold = trunk.len - trunk.depth * 0.85;
    let n = recipe.own("cluster_count", f.clusters).round() as usize;
    if kinds.is_empty() || n == 0 || hold < len {
        return;
    }
    let flower = recipe.accent_color.map_or(Vec3::new(0.62, 0.55, 0.34), rgb);
    let root = plant.lineage;
    let parts: Vec<_> = kinds
        .iter()
        .enumerate()
        .map(|(k, (name, ripe))| {
            let (mesh, nuts) = cluster(f, len, *ripe, flower, draft, &mut root.child(k as u32, 0xF2D7).rng(1));
            (plant.part(name, MeshData::default(), MeshData::default(), mesh), nuts)
        })
        .collect();
    let start = rng.range(0.0, TAU);
    let near = |gap: f32, room: f32| (1.0 - gap / room).max(0.0);
    let mut hung: Vec<Vec3> = Vec::new();
    for i in 0..n {
        let (part, nuts) = &parts[i % parts.len()];
        let scale = rng.range(0.88, 1.08);
        // Large fruits hang where they are least in the way of other bunches and of leafstalks.
        let mut best = (f32::INFINITY, Vec3::ZERO, Quat::IDENTITY);
        for _ in 0..if nuts.is_empty() { 1 } else { 80 } {
            let az = start + (i as f32 + rng.range(-0.4, 0.4)) * TAU / n as f32;
            let at = trunk.side(trunk.len - trunk.depth * rng.range(0.55, 0.92), az, 0.85);
            let pose = Quat::from_rotation_y(az) * Quat::from_rotation_x(rng.range(-0.22, 0.22));
            let crowd: f32 = nuts
                .iter()
                .map(|&c| {
                    let p = at + pose * (c * scale);
                    let others: f32 = hung.iter().map(|h| 4.0 * near(p.distance(*h), f.size[0])).sum();
                    let leaves: f32 = stalks
                        .iter()
                        .map(|&(foot, d)| near(p.distance(foot + d * (p - foot).dot(d).clamp(0.0, 1.3)), 0.5 * f.size[1] + 0.035))
                        .sum();
                    others + leaves
                })
                .sum();
            if crowd < best.0 {
                best = (crowd, at, pose);
            }
        }
        let (_, at, pose) = best;
        hung.extend(nuts.iter().map(|&c| at + pose * (c * scale)));
        plant.place(*part, at, pose, scale, rng.range(-0.4, 0.4), rng.range(0.0, TAU));
    }
}

/// A twig of `len` that starts at `at` and sinks by `weight`.
fn sinking(at: Vec3, dir: Vec3, len: f32, steps: usize, weight: f32, rng: &mut LineageRng) -> Vec<Vec3> {
    let mut dir = dir.normalize_or(Vec3::Y);
    let mut path = vec![at];
    for i in 0..steps {
        dir = (dir - Vec3::Y * (weight / steps as f32) + rng.unit_vec3() * 0.10).normalize_or(-Vec3::Y);
        path.push(path[i] + dir * (len / steps as f32));
    }
    path
}

/// A cluster whose stalk starts at the origin toward +Z. `ripe` runs from 0 to 1; without it the cluster is in flower.
/// Also returns the centres of its fruits if they are large ones in a bunch.
#[allow(clippy::needless_range_loop)]
fn cluster(f: &PalmFruit, len: f32, ripe: Option<f32>, flower: Vec3, draft: bool, rng: &mut LineageRng) -> (MeshData, Vec<Vec3>) {
    let mut m = MeshData::default();
    let bunch = ripe.is_some() && f.count < f.strands;
    let len = if bunch { len * 0.62 } else { len };
    let rise = f.rise_deg.to_radians();
    // Fruit weighs more than flowers.
    let pts =
        midrib(rise + if ripe.is_some() { 0.0 } else { 0.12 }, f.sag * if ripe.is_some() { 1.0 } else { 0.8 }, len, f32::NEG_INFINITY);
    let stalk = if ripe.is_some() { rgb(f.stalk_color) } else { flower * 0.8 };
    let thick = 0.010 + 0.006 * len;
    let line: Vec<(f32, Vec3)> = pts.iter().enumerate().step_by(2).map(|(i, p)| (i as f32 / RIB as f32, *p)).collect();
    beam(
        &mut m,
        &line,
        Vec3::X,
        7,
        2,
        [0.0, 1.0],
        |t| [thick * 1.5 * (1.0 - 0.75 * t), thick * (1.0 - 0.70 * t)],
        |_, y| stalk * (1.0 + 0.08 * y),
    );

    // The woody sheath it broke out of.
    let husk = midrib(rise + 0.45, f.sag * 0.3, len.min(1.4) * 0.6, f32::NEG_INFINITY);
    let rows: Vec<Row> = (0..=10)
        .map(|i| {
            let t = i as f32 / 10.0;
            let (at, d) = on(&husk, t);
            let w = if i == 10 { 0.0 } else { 0.042 * len.min(1.4) * (0.35 + 0.65 * (PI * (0.12 + 0.80 * t)).sin()) };
            Row { at, side: Vec3::X, up: -d.cross(Vec3::X), left: w, right: w }
        })
        .collect();
    lamina(&mut m, &rows, 0.65, 2, |t, s| Vec3::new(0.21, 0.115, 0.055) * (0.8 + 0.3 * t + 0.1 * s), |t| 0.3 * t);

    let ripeness = |rng: &mut LineageRng| {
        rgb(f.colors[0]).lerp(rgb(f.colors[1]), smooth(ripe.unwrap_or(0.0) * 1.3 - 0.15 + rng.signed() * if bunch { 0.12 } else { 0.30 }))
    };
    let around = |path: &[Vec3], t: f32, k: usize| {
        let (p, d) = on(path, t);
        let (sin, cos) = (k as f32 * GOLDEN).sin_cos();
        let x = (Vec3::X - d * d.x).normalize_or(d.any_orthonormal_vector());
        (p, d, x * cos + d.cross(x) * sin)
    };
    let twig = 0.0010 + 0.0030 * f.strand_length;
    let mut nuts = Vec::new();
    if bunch {
        let n = (f.count * rng.range(0.75, 1.15)).round().max(1.0) as usize;
        let spot = |k: usize| mix(f.bare, 1.0, (k as f32 + 0.5) / n as f32);
        let [long, wide] = f.size;
        let mut at: Vec<Vec3> = (0..n)
            .map(|k| {
                let (p, _, out) = around(&pts, spot(k), k);
                p + out * (wide * 0.7) - Vec3::Y * (long * 0.45)
            })
            .collect();
        // Push them apart, and off the stalk, until they only touch. They are longer than wide, and hang upright.
        let squash = Vec3::new(1.0, wide / long, 1.0);
        for _ in 0..200 {
            for i in 0..n {
                for j in 0..i {
                    let gap = (at[i] - at[j]) * squash;
                    let near = wide * 1.10 - gap.length();
                    if near > 0.0 {
                        let push = gap.normalize_or(Vec3::X) * (near * 0.5);
                        at[i] += push;
                        at[j] -= push;
                    }
                }
                for p in &pts {
                    let gap = (at[i] - *p) * squash;
                    let near = wide * 0.54 + thick - gap.length();
                    if near > 0.0 {
                        at[i] += gap.normalize_or(-Vec3::Y) * near;
                    }
                }
            }
        }
        nuts.clone_from(&at);
        for (k, c) in at.into_iter().enumerate() {
            let (p, _, out) = around(&pts, spot(k), k);
            let top = (Vec3::Y * 2.6 - out * 0.5 + (p - c).normalize_or(Vec3::Y) * 0.8).normalize_or(Vec3::Y);
            let color = ripeness(rng);
            fruit(&mut m, c, top, f, rng.range(0.86, 1.0), color, if draft { [4, 6] } else { [14, 24] }, rng);
            let tip = c + top * (long * 0.44);
            flake(&mut m, tip, top, wide * 0.30, wide * 0.10, Vec3::new(0.24, 0.15, 0.07), rng);
            let bow = p.lerp(tip, 0.5) + Vec3::Y * (p.distance(tip) * 0.2);
            beam(&mut m, &[(0.0, p), (0.5, bow), (1.0, tip)], Vec3::X, 5, 2, [0.0, 0.3], |_| [wide * 0.035; 2], |_, _| stalk * 0.9);
        }
    }

    // The stalks that carry the strands: the main one and its branches.
    let mut carriers = vec![(pts.clone(), f.bare)];
    for b in 0..f.branches as usize {
        let u = (b as f32 + 0.5) / f.branches;
        let (p, d, out) = around(&pts, mix(f.bare, 0.95, u), b);
        let path = sinking(p, d + out * 0.75, f.branch_length * (1.0 - 0.45 * u) * rng.range(0.85, 1.1), 12, 1.3, rng);
        let line: Vec<(f32, Vec3)> = path.iter().enumerate().map(|(i, p)| (i as f32 / 12.0, *p)).collect();
        beam(&mut m, &line, d.any_orthonormal_vector(), 5, 2, [0.0, 0.8], |t| [thick * 0.32 * (1.0 - 0.6 * t); 2], |_, _| stalk);
        carriers.push((path, 0.12));
    }

    // Besides its large fruits, a bunch keeps some strands that bear none.
    let n = if draft {
        8
    } else if bunch {
        14
    } else {
        f.strands as usize
    };
    let each = if bunch { 0 } else { (f.count / f.strands).round().max(1.0) as usize };
    for k in 0..n {
        let (carrier, bare) = &carriers[k % carriers.len()];
        let place = k / carriers.len();
        let u = ((place as f32 + 0.5) * carriers.len() as f32 / n as f32).min(1.0);
        let (p, d, out) = around(carrier, mix(*bare, 0.99, u), place);
        let l = f.strand_length * rng.range(0.72, 1.12) * (1.0 - 0.3 * u);
        let path = sinking(p, out + d * 0.7, l, 6, if ripe.is_some() { 3.0 } else { 1.6 }, rng);
        let line: Vec<(f32, Vec3)> = path.iter().enumerate().map(|(i, p)| (i as f32 / 6.0, *p)).collect();
        let side = d.any_orthonormal_vector();
        beam(&mut m, &line, side, 4, 2, [0.0, 0.5], |t| [twig * (1.0 - 0.4 * t); 2], |_, _| stalk * 1.05);
        if ripe.is_some() {
            for j in 0..if draft { each.min(3) } else { each } {
                let (p, d) = on(&path, mix(0.30, 1.0, (j as f32 + rng.range(0.2, 0.8)) / each as f32));
                let a = d.any_orthonormal_vector();
                let out = Quat::from_axis_angle(d, j as f32 * GOLDEN + k as f32) * a;
                let top = (out * -0.8 + Vec3::Y * 0.8).normalize_or(Vec3::Y);
                let c = p + out * (f.size[1] * 0.36) - Vec3::Y * (f.size[0] * 0.12);
                let color = ripeness(rng);
                // Small fruits need fewer triangles.
                let fine = if draft || f.size[0] < 0.02 { [3, 5] } else { [5, 8] };
                fruit(&mut m, c, top, f, rng.range(0.85, 1.12), color, fine, rng);
            }
        } else {
            // Flowers sit all round the strand, close enough to hide it.
            let beads = ((l / 0.0065) as usize).clamp(2, if draft { 4 } else { 40 });
            for j in 0..beads {
                let (p, _) = on(&path, mix(0.06, 1.0, (j as f32 + 0.5) / beads as f32));
                let r = twig + rng.range(0.0014, 0.0032);
                bead(&mut m, p + rng.unit_vec3() * (0.7 * r), r, flower * rng.range(0.80, 1.15));
            }
        }
    }
    (m, nuts)
}

/// An egg with its stalk end toward `top`. `fine` is the number of loops and of sides.
#[allow(clippy::too_many_arguments)]
fn fruit(m: &mut MeshData, at: Vec3, top: Vec3, f: &PalmFruit, scale: f32, color: Vec3, fine: [usize; 2], rng: &mut LineageRng) {
    let x = top.any_orthonormal_vector();
    let turn = Mat3::from_cols(x, top, x.cross(top));
    let [long, wide] = f.size.map(|s| 0.5 * s * scale);
    let [loops, sides] = fine;
    let (spin, bruise) = (rng.range(0.0, TAU), rng.range(0.0, TAU));
    let point = |i: usize, k: usize| {
        let v = (i + 1) as f32 / (loops + 1) as f32;
        let (sin, cos) = (v * PI).sin_cos();
        let a = k as f32 * TAU / sides as f32;
        // Three keels with flat sides between them, clearest toward the tip, which they draw out to a blunt point.
        let keel = 1.0 + f.edges * (1.6 * (1.0 - (1.5 * a).sin().abs()) - 0.58) * (0.6 + 0.8 * v);
        // Broadest a little below the stalk.
        let r = wide * sin * (1.0 + 0.10 * cos) * (1.0 - 2.2 * f.edges * v * v) * keel;
        let a = a + spin;
        at + turn * Vec3::new(a.cos() * r, long * cos, a.sin() * r)
    };
    let shade = |i: usize, k: usize| {
        let (v, a) = (i as f32 / loops as f32, k as f32 * TAU / sides as f32);
        color * (0.94 + 0.10 * (a * 2.0 + bruise + v * 3.0).sin() + 0.08 * (1.0 - v))
    };
    shell(
        m,
        loops,
        sides,
        [at + top * long, at - top * long],
        2,
        point,
        shade,
        |i, k| Vec2::new(k as f32 / sides as f32, i as f32 / loops as f32),
        |_| 0.4,
    );
}

/// A flower no larger than a grain.
fn bead(m: &mut MeshData, at: Vec3, r: f32, color: Vec3) {
    let v0 = m.positions.len() as u32;
    for n in [Vec3::X, Vec3::Y, Vec3::Z, -Vec3::X, -Vec3::Y, -Vec3::Z] {
        m.positions.push(at + n * r);
        m.normals.push(n);
        m.uvs.push(Vec2::new(0.5 + 0.5 * n.x, 0.5 + 0.5 * n.y));
        m.colors.push(color);
        m.wind_weights.push(0.5);
        m.mat_ids.push(2);
    }
    for t in [[0, 1, 2], [1, 3, 2], [3, 4, 2], [4, 0, 2], [1, 0, 5], [3, 1, 5], [4, 3, 5], [0, 4, 5]] {
        m.indices.extend(t.map(|i| v0 + i));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_start_at_their_foot_and_leaves_stay_above_the_ground() {
        for blade in [PalmBlade::Feather, PalmBlade::Fan] {
            let form = PalmForm { blade, ..Default::default() };
            let leaf = Leaf {
                form: &form,
                petiole: 0.8,
                blade: 1.2,
                width: 1.1,
                pairs: 20,
                leaflet: [0.4, 0.03],
                threads: 5.0,
                size: 1.0,
                color: Vec3::splat(0.1),
                floor: -0.2,
                draft: false,
            };
            let stage = Stage { name: "", rise: 0.2, open: 1.0, wither: 0.0, bright: 1.0 };
            let (_, [wood, foliage, _]) = leaf.build(&stage, &mut LineageRng::new(7));
            assert!(wood.positions.iter().any(|p| p.length() < 0.001));
            assert!(foliage.triangle_count() > 500);
            assert!(foliage.positions.iter().all(|p| p.is_finite() && p.y > -0.25));
        }
    }
}
