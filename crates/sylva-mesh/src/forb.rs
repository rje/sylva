//! Soft plants put together from the named leaves and flowers of a recipe: see `ForbForm`.

use crate::families::add_tube;
use crate::herb::{GOLDEN, Spire, profile, sheet, smooth};
use crate::leaf_mesh::transform_mesh;
use crate::noise::fbm2_tile;
use crate::parts::{Plant, along, arch, shell};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use sylva_core::wind::Stem;
use sylva_core::{
    ForbBell, ForbBloom, ForbFlorets, ForbForm, ForbHead, ForbHeadKind, ForbLeaf, ForbLeaves, ForbOrder, ForbPetals, ForbSolid, ForbStem,
    ForbTuft, HerbStage, LineageRng, MeshData, PlantGraph, PrototypeMesh, Season, SpeciesRecipe,
};

/// Season, age and colours, shared by all parts of a plant.
struct Look<'a> {
    recipe: &'a SpeciesRecipe,
    form: &'a ForbForm,
    stage: HerbStage,
    age: f32,
    /// Size of leaves and flowers relative to a grown plant's.
    grown: f32,
    leaf: Vec3,
    stem: Vec3,
    dry_color: Vec3,
    /// How far leaves and stems have dried, 0 to 1.
    dry: f32,
    draft: bool,
}

impl<'a> Look<'a> {
    fn of(recipe: &'a SpeciesRecipe, form: &'a ForbForm, age: f32, season: Season, draft: bool) -> Self {
        let stage = match form.seasons[season as usize] {
            HerbStage::Bud | HerbStage::Bloom | HerbStage::Ripe if age < 0.45 => HerbStage::Leafy,
            HerbStage::Bloom if age < 0.65 => HerbStage::Bud,
            HerbStage::Ripe if age < 0.65 => HerbStage::Bloom,
            usual => usual,
        };
        let dry = match stage {
            HerbStage::Ripe => form.ripe_dry,
            HerbStage::Dead | HerbStage::Cut => 1.0,
            _ => 0.0,
        };
        Self {
            recipe,
            form,
            stage,
            age,
            grown: 0.35 + 0.65 * age.min(1.0),
            leaf: recipe.foliage.color_for_season(season),
            stem: Vec3::from_array(recipe.bark.upper_color),
            dry_color: Vec3::from_array(form.dry_color),
            dry,
            draft,
        }
    }

    /// A number of stems or shoots, which grows with age.
    fn count(&self, name: Option<&str>, usual: f32) -> usize {
        let n = name.map_or(usual, |name| self.recipe.own(name, usual));
        if n < 1.5 { 1 } else { (n * self.age.min(1.3).powf(1.4)).round().max(1.0) as usize }
    }

    fn leaf(&self, name: &str) -> &'a ForbLeaf {
        self.form.leaf.get(name).unwrap_or_else(|| panic!("{}: no [forb.leaf.{name}]", self.recipe.id))
    }

    fn bloom(&self, name: &str) -> &'a ForbBloom {
        self.form.bloom.get(name).unwrap_or_else(|| panic!("{}: no [forb.bloom.{name}]", self.recipe.id))
    }

    /// Colour of a flower's part, which fades when the plant is dead.
    fn faded(&self, c: [f32; 3]) -> Vec3 {
        let c = Vec3::from_array(c);
        if self.stage == HerbStage::Dead { c.lerp(self.dry_color, 0.6) } else { c }
    }
}

/// The three materials of a part.
#[derive(Default)]
struct Meshes {
    wood: MeshData,
    foliage: MeshData,
    accent: MeshData,
}

impl Meshes {
    fn add(&mut self, other: Meshes, place: Mat4) {
        for (to, mut from) in [(&mut self.wood, other.wood), (&mut self.foliage, other.foliage), (&mut self.accent, other.accent)] {
            if !from.positions.is_empty() {
                transform_mesh(&mut from, place);
                to.append(&from);
            }
        }
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let form = recipe.forb.clone().unwrap_or_default();
    let look = Look::of(recipe, &form, age, season, draft);
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0xF0B5);
    let foot = recipe.own("foot_radius", form.foot) * look.grown;
    let lee = rng.range(0.0, TAU);
    let stub = (foot * 0.4).min(recipe.growth.trunk_radius * 1.5).max(0.001);
    let earth = look.dry_color * 0.4;
    add_tube(&mut plant.body, &[Vec3::Y * -0.03, Vec3::Y * -0.018, Vec3::Y * -0.006], &[stub * 0.7, stub, stub * 0.8], earth, earth, 8, 0, true);
    for i in 0..form.runners[0].round() as usize {
        runner(&mut plant.body, &look, foot, i, form.runners[1], &mut rng);
    }

    // Young plants stop at the bud where older ones bloom.
    let bud = look.stage == HerbStage::Bud;
    let there = |stages: &[HerbStage]| stages.is_empty() || stages.contains(&look.stage) || (bud && stages.contains(&HerbStage::Bloom));
    for (k, t) in form.tuft.iter().enumerate() {
        if !there(&t.stages) {
            continue;
        }
        let n = look.count((k == 0).then_some("shoot_count"), t.count);
        let variants = (t.variants as usize).min(n).clamp(1, if draft { 2 } else { 12 });
        let parts: Vec<_> = (0..variants)
            .map(|v| {
                let mut r = plant.lineage.child((k * 32 + v) as u32, 0x7F07).rng(1);
                let m = shoot(&look, t, k == 0, &mut r);
                if t.rise[0] + t.rise[1] > 100.0 {
                    plant.stem("Shoot", fan(&m.wood, &m.foliage), m.wood, m.foliage, m.accent)
                } else {
                    plant.part("Shoot", m.wood, m.foliage, m.accent)
                }
            })
            .collect();
        for i in 0..n {
            let (at, turn) = stand(i, n, t.ring, t.lean, foot, form.lee, lee, &mut rng);
            let scale = if n == 1 { 1.0 } else { rng.range(0.8, 1.08) };
            plant.place(parts[i % variants], at, turn, scale, rng.range(-0.6, 0.6), rng.range(0.0, TAU));
        }
    }

    for (k, s) in form.stem.iter().enumerate() {
        let bare = matches!(look.stage, HerbStage::Leafy | HerbStage::Cut);
        if look.stage == HerbStage::Cut || !there(&s.stages) || (bare && !s.always && s.stages.is_empty()) {
            continue;
        }
        let n = look.count((k == 0).then_some("stem_count"), s.count);
        let filed = s.file > 0.0;
        let variants = if filed { n } else { (s.variants as usize).min(n).clamp(1, if draft { 2 } else { 12 }) };
        let parts: Vec<_> = (0..variants)
            .map(|v| {
                let mut r = plant.lineage.child((k * 64 + v) as u32, 0x57E4).rng(1);
                let (line, m) = grow(&look, s, v, variants, !bare, &mut r);
                plant.stem("Stem", line, m.wood, m.foliage, m.accent)
            })
            .collect();
        for i in 0..n {
            let (at, turn) = if filed { file(i, n, s, foot, &mut rng) } else { stand(i, n, s.ring, s.lean, foot, form.lee, lee, &mut rng) };
            let scale = if n <= variants { 1.0 } else { rng.range(0.9, 1.0) };
            plant.place(parts[i % variants], at, turn, scale, rng.range(-0.5, 0.5), rng.range(0.0, TAU));
        }
    }
    plant.finish(recipe.growth.trunk_radius)
}

/// Where the `i`th of `n` shoots stands, and how it leans.
#[allow(clippy::too_many_arguments)]
fn stand(i: usize, n: usize, ring: [f32; 2], lean: [f32; 2], foot: f32, same: f32, lee: f32, rng: &mut LineageRng) -> (Vec3, Quat) {
    let (lo, hi) = (ring[0], ring[1]);
    let u = if n == 1 { lo } else { (lo * lo + (hi * hi - lo * lo) * (i as f32 + 0.5) / n as f32).sqrt() };
    let az = i as f32 * GOLDEN + rng.range(-0.35, 0.35);
    let to = |a: f32| Vec3::new(a.sin(), 0.0, a.cos());
    let at = to(az) * (foot * u * rng.range(0.88, 1.1)) - Vec3::Y * 0.003;
    let way = to(az).lerp(to(lee + rng.range(-0.5, 0.5)), same).normalize_or(to(az));
    let tilt = (mix(lean[0], lean[1], u) * rng.range(0.7, 1.25)).to_radians();
    (at, Quat::from_axis_angle(Vec3::Y.cross(way).normalize_or(Vec3::X), tilt) * Quat::from_rotation_y(way.x.atan2(way.z)))
}

/// Where the `i`th stem of a file stands, counted from the middle. All are the same distance apart, and lean and face outward.
fn file(i: usize, n: usize, s: &ForbStem, foot: f32, rng: &mut LineageRng) -> (Vec3, Quat) {
    let (inner, u) = (0.2 * foot, i as f32 / (n.max(2) - 1) as f32);
    let r = mix(inner * inner, foot * foot, u).sqrt();
    let az = s.file.to_radians() * (r - inner) / (foot - inner);
    let tilt = rng.range(s.lean[0], s.lean[1]).to_radians();
    (Vec3::new(az.sin(), 0.0, az.cos()) * r - Vec3::Y * 0.003, Quat::from_rotation_y(az) * Quat::from_rotation_x(tilt))
}

/// A stem that creeps over the ground.
fn runner(m: &mut MeshData, look: &Look, foot: f32, i: usize, radius: f32, rng: &mut LineageRng) {
    let mut a = i as f32 * GOLDEN + rng.range(-0.3, 0.3);
    // Each starts a little further out than the last. Two of them starting as one would share their first ring.
    let mut p = Vec3::new(a.sin(), 0.0, a.cos()) * (radius * 0.4 * (i + 1) as f32);
    let steps = 14;
    let mut pts = vec![];
    for _ in 0..=steps {
        pts.push(p + Vec3::Y * (radius * 0.6));
        a += rng.range(-0.35, 0.35);
        p += Vec3::new(a.sin(), 0.0, a.cos()) * (foot * rng.range(0.9, 1.1) / steps as f32);
    }
    let radii: Vec<f32> = (0..=steps).map(|k| radius * (1.0 - 0.5 * k as f32 / steps as f32)).collect();
    add_tube(m, &pts, &radii, look.stem * 0.8, look.stem, 6, 0, true);
}

/// How a shoot bends: along a line up its middle, as stiff as one of its leaves.
pub(crate) fn fan(wood: &MeshData, foliage: &MeshData) -> Stem {
    let all = || foliage.positions.iter().chain(&wood.positions);
    let middle = all().sum::<Vec3>().normalize_or(Vec3::Y);
    let reach = all().fold(0.01f32, |r, p| r.max(p.length()));
    let at = |i: usize| i as f32 / 8.0;
    Stem {
        line: (0..=8).map(|i| middle * (reach * at(i))).collect(),
        radius: (0..=8).map(|i| reach * 0.004 * (1.0 - 0.8 * at(i))).collect(),
        leaves: Vec::new(),
        fan: true,
    }
}

/// Leaves that all come from one point of the ground, the outermost first.
fn shoot(look: &Look, t: &ForbTuft, first: bool, rng: &mut LineageRng) -> Meshes {
    let mut out = Meshes::default();
    let kind = look.leaf(&t.leaf);
    let usual = if first { look.recipe.own("leaves_per_shoot", t.leaves) } else { t.leaves };
    let n = (usual * look.grown.sqrt() + rng.range(-0.4, 0.4)).round().max(1.0) as usize;
    let turned = rng.range(0.0, TAU);
    for i in 0..n {
        let u = if n == 1 { rng.next_f32() } else { i as f32 / (n - 1) as f32 };
        let jitter = rng.range(-0.22, 0.22);
        let az = match t.order {
            ForbOrder::Spiral => turned + i as f32 * GOLDEN + jitter,
            ForbOrder::Opposite => turned + (i % 2) as f32 * PI + (i / 2) as f32 * FRAC_PI_2 + jitter,
            ForbOrder::Ranks => turned + (i % 2) as f32 * PI + jitter * 0.5,
            ForbOrder::Ring => turned + i as f32 * TAU / n as f32 + jitter * 0.5,
        };
        let rise = (mix(t.rise[0], t.rise[1], u) + rng.range(-7.0, 7.0)).to_radians();
        let scale = mix(t.scale[0], t.scale[1], u) * rng.range(0.85, 1.08);
        let foot = Vec3::new(0.0, 0.0005 * i as f32 / n as f32, t.radius * (1.0 - u));
        let m = leaf(look, kind, rise, scale, Some(0.004), t.dry.max(look.dry), rng);
        out.add(m, Mat4::from_quat(Quat::from_rotation_y(az)) * Mat4::from_translation(foot));
    }
    out
}

/// A curve like `arch`'s that lies down where it would sink below `floor`.
fn path(rise: f32, bend: f32, late: f32, len: f32, steps: usize, floor: Option<f32>) -> Vec<Vec3> {
    let Some(floor) = floor else { return arch(rise, bend, late, len, steps) };
    let step = len / steps as f32;
    let mut p = Vec3::ZERO;
    let mut out = vec![p];
    for i in 0..steps {
        let t = (i as f32 + 0.5) / steps as f32;
        let mut a = rise - bend * t.powf(late);
        if p.y + a.sin() * step < floor {
            a = if p.y < floor - step * 0.2 { 0.25 } else { a.max(0.0) };
        }
        p += Vec3::new(0.0, a.sin(), a.cos()) * step;
        out.push(p);
    }
    out
}

/// A leaf that leaves the origin toward +Z, `rise` radians above the horizon.
fn leaf(look: &Look, kind: &ForbLeaf, rise: f32, scale: f32, floor: Option<f32>, dry: f32, rng: &mut LineageRng) -> Meshes {
    let mut out = Meshes::default();
    let f = &look.recipe.foliage;
    let size = Vec2::new(f.leaf_width * kind.size[1], f.leaf_length * kind.size[0]) * (scale * look.grown);
    let live = kind.color.map_or(look.leaf, Vec3::from_array) * rng.range(0.86, 1.12);
    let color = live.lerp(look.dry_color, dry * rng.range(0.8, 1.0));
    let bend = |b: f32, rng: &mut LineageRng| (b * rng.range(0.75, 1.2)).to_radians() + dry * 0.35;
    let long_stalk = if kind.stalk > 0.0 { look.recipe.own("petiole_length", kind.stalk) * scale * look.grown } else { 0.0 };
    let (mut foot, mut angle) = (Vec3::ZERO, rise);
    let stalk_color = kind.stalk_color.map_or(color * 1.2 + Vec3::splat(0.01), Vec3::from_array).lerp(look.dry_color, dry);
    if long_stalk > 1e-3 {
        let turn = bend(kind.stalk_bend, rng);
        let steps = if look.draft { 4 } else { 9 };
        let pts = path(rise, turn, 1.4, long_stalk, steps, floor);
        let r = kind.stalk_radius * scale.sqrt() * look.grown;
        let radii: Vec<f32> = (0..=steps).map(|i| r * (1.3 - 0.5 * i as f32 / steps as f32)).collect();
        add_tube(&mut out.wood, &pts, &radii, stalk_color, stalk_color, if r > 0.003 { 9 } else { 5 }, 0, true);
        foot = pts[steps];
        let d = pts[steps] - pts[steps - 1];
        angle = d.y.atan2(d.z);
    }
    let angle = angle - kind.hinge.to_radians();
    let steps = if look.draft { 5 } else { kind.grid[0].max(8) };
    let mid = path(angle, bend(kind.bend, rng), kind.late, size.y, steps, floor.map(|y| y - foot.y));
    if kind.rolled {
        let pts: Vec<Vec3> = mid.iter().map(|p| foot + *p).collect();
        let sway = rng.range(-0.08, 0.08) * size.y;
        let pts: Vec<Vec3> = pts.iter().enumerate().map(|(i, p)| *p + Vec3::X * (sway * (i as f32 / steps as f32).powi(2))).collect();
        let radii: Vec<f32> = (0..=steps).map(|i| 0.5 * size.x * (1.0 - (i as f32 / steps as f32).powi(3)).max(0.06)).collect();
        add_tube(&mut out.foliage, &pts, &radii, color * 0.8, color * 1.1, 4, 1, true);
        return out;
    }
    if kind.leaflets.is_empty() {
        let place = Mat4::from_translation(foot);
        blade(&mut out.foliage, look, kind, &mid, size, place, color, dry, rng);
        return out;
    }
    let end = kind.leaflets.iter().fold(0.0f32, |e, l| e.max(l[0]));
    if end > 0.02 {
        let stem: Vec<Vec3> = (0..=8).map(|i| foot + along(&mid, end * i as f32 / 8.0).0).collect();
        let r = kind.stalk_radius * scale.sqrt() * look.grown;
        let radii: Vec<f32> = (0..=8).map(|i| r * (0.8 - 0.4 * i as f32 / 8.0)).collect();
        add_tube(&mut out.wood, &stem, &radii, stalk_color, stalk_color, 5, 0, true);
    }
    for &[at, turned, share] in &kind.leaflets {
        let (p, d) = along(&mid, at.min(1.0));
        let up = d.cross(Vec3::X).normalize_or(Vec3::Y);
        let turn = Quat::from_axis_angle(up, (turned + rng.range(-7.0, 7.0)).to_radians());
        let dir = turn * d;
        let frame = Quat::from_mat3(&Mat3::from_cols(up.cross(dir), up, dir));
        let size = size * (share * rng.range(0.88, 1.08));
        let own = arch(rng.range(-0.05, 0.2), bend(kind.bend * 0.7, rng), kind.late, size.y, steps);
        let place = Mat4::from_rotation_translation(frame, foot + p);
        if kind.again.is_empty() {
            blade(&mut out.foliage, look, kind, &own, size, place, color * rng.range(0.93, 1.07), dry, rng);
            continue;
        }
        let end = kind.again.iter().fold(0.0f32, |e, l| e.max(l[0]));
        let stem: Vec<Vec3> = (0..=4).map(|i| place.transform_point3(along(&own, end * i as f32 / 4.0).0)).collect();
        let r = kind.stalk_radius * scale.sqrt() * look.grown;
        add_tube(&mut out.wood, &stem, &[0.6, 0.55, 0.5, 0.45, 0.4].map(|s| s * r), stalk_color, stalk_color, 5, 0, true);
        for &[at, turned, share] in &kind.again {
            let (p, d) = along(&own, at.min(1.0));
            let up = d.cross(Vec3::X).normalize_or(Vec3::Y);
            let dir = Quat::from_axis_angle(up, (turned + rng.range(-7.0, 7.0)).to_radians()) * d;
            let frame = Quat::from_mat3(&Mat3::from_cols(up.cross(dir), up, dir));
            let size = size * (share * rng.range(0.9, 1.08));
            let own = arch(rng.range(-0.05, 0.2), bend(kind.bend * 0.7, rng), kind.late, size.y, steps);
            let place = place * Mat4::from_rotation_translation(frame, p);
            blade(&mut out.foliage, look, kind, &own, size, place, color * rng.range(0.93, 1.07), dry, rng);
        }
    }
    out
}

/// A cut across a blade: place on the outline, share of the width kept left and right, and how far the edge is pushed on.
struct Station {
    q: f32,
    keep: [f32; 2],
    push: f32,
}

fn stations(kind: &ForbLeaf, draft: bool, rng: &mut LineageRng) -> Vec<Station> {
    let plain = |q: f32| Station { q, keep: [1.0; 2], push: 0.0 };
    let rows = if draft { 5 } else { kind.grid[0].max(3) };
    let mut out = Vec::new();
    match kind.teeth.filter(|_| !draft) {
        None => out.extend((0..=rows).map(|i| plain(i as f32 / rows as f32))),
        Some(t) => {
            let n = t.count.max(1);
            let one = 1.0 / n as f32;
            for i in 0..n {
                let from = i as f32 * one;
                let deep = t.depth * (from * 6.0).min(1.0);
                let notch = |share: f32, rng: &mut LineageRng| [1, 2].map(|_| 1.0 - (deep * share * rng.range(0.75, 1.2)).min(0.93));
                out.push(Station { q: from, keep: notch(1.0, rng), push: 0.0 });
                let tip = 0.5 + 0.38 * t.lean;
                if t.double || t.depth > 0.4 {
                    out.push(Station { q: from + 0.5 * tip * one, keep: notch(if t.double { 0.25 } else { 0.62 }, rng), push: 0.0 });
                    if t.double {
                        out.push(Station { q: from + 0.68 * tip * one, keep: notch(0.55, rng), push: 0.0 });
                    }
                }
                let keep = [1, 2].map(|_| 1.0 - 0.25 * t.depth * rng.next_f32());
                out.push(Station { q: from + tip * one, keep, push: t.lean * 0.3 * one });
                if t.depth > 0.4 {
                    out.push(Station { q: from + 0.5 * (1.0 + tip) * one, keep: notch(0.62, rng), push: 0.0 });
                }
            }
            out.push(plain(1.0));
        }
    }
    if !draft {
        for k in 0..kind.torn {
            let q = 0.12 + 0.82 * (k as f32 + rng.next_f32()) / kind.torn as f32;
            let half = if rng.chance(0.5) { [rng.range(0.06, 0.4), 1.0] } else { [1.0, rng.range(0.06, 0.4)] };
            out.extend([Station { q: q - 0.006, ..plain(0.0) }, Station { q, keep: half, push: 0.0 }, Station { q: q + 0.006, ..plain(0.0) }]);
        }
        out.sort_by(|a, b| a.q.total_cmp(&b.q));
    }
    out
}

/// A blade along the line `mid`, which lies in the plane of Y and Z and starts at the origin.
#[allow(clippy::too_many_arguments)]
fn blade(m: &mut MeshData, look: &Look, kind: &ForbLeaf, mid: &[Vec3], size: Vec2, place: Mat4, color: Vec3, dry: f32, rng: &mut LineageRng) {
    let (wide, long) = (size.x, size.y);
    let line: Vec<Vec3> = kind.outline.iter().copied().map(Vec3::from_array).collect();
    let most = line.iter().fold(1e-3f32, |w, p| w.max(p.z));
    let edge = |q: f32| {
        let u = q.clamp(0.0, 1.0) * (line.len() - 1) as f32;
        let i = (u as usize).min(line.len() - 2);
        sylva_core::curve_at(&line, i, u - i as f32).0
    };
    let cuts = stations(kind, look.draft, rng);
    let side = if look.draft { 1 } else { kind.grid[1].max(1) };
    // A narrow column beside the midrib keeps its colour off the blade.
    let ribbed = side > 1 && kind.rib[0].max(kind.rib[1]) > 0.0;
    let mut across: Vec<f32> = (0..=side).map(|k| k as f32 / side as f32).collect();
    if ribbed {
        across.insert(1, 0.07);
    }
    let middle = across.len() - 1;
    let flat = |i: usize, j: usize| {
        let s = &cuts[i];
        let e = edge(s.q);
        let left = j < middle;
        let a = across[j.abs_diff(middle)];
        let half = e.z.max(0.0) / most * s.keep[usize::from(!left)];
        let z = mix(e.x, e.y + s.push, a);
        (Vec2::new(if left { -a * half } else { a * half }, z), a)
    };
    let start = (mid[1] - mid[0]).normalize_or(Vec3::Z);
    let (roll, sway) = (rng.range(-1.0, 1.0) * kind.twist.to_radians() * (1.0 + dry), rng.range(-0.05, 0.05) * long);
    let (fold, cup) = (kind.fold.to_radians() * rng.range(0.8, 1.2) + 0.5 * dry, kind.cup.to_radians());
    let phase = [rng.range(0.0, TAU), rng.range(0.0, TAU)];
    // 1 on a strand and 0 between two; the outermost runs a little inside the edge.
    let strand = |a: f32| if kind.strands[0] > 0.0 { (0.5 + 0.5 * (TAU * a * (kind.strands[0] + 0.5)).cos()).powi(3) } else { 0.0 };
    let slack: Vec<f32> = (0..cuts.len()).scan(0.0, |s, i| {
        if cuts[i].keep[0].min(cuts[i].keep[1]) < 0.5 {
            *s = if kind.torn > 0 { rng.range(0.0, 0.35) } else { 0.0 };
        }
        Some(*s)
    }).collect();
    let half = 0.5 * wide;
    let pads = |a: f32, z: f32| (PI * (kind.pucker[0] * z - kind.pucker[1] * a * kind.pucker[0] * 0.3)).sin().abs();
    let point = |i: usize, j: usize| {
        let (p, share) = flat(i, j);
        let a = p.x.abs();
        let (at, d) = if p.y < 0.0 { (start * (p.y * long), start) } else { along(mid, p.y.min(1.0)) };
        let turn = Quat::from_axis_angle(d, roll * p.y.max(0.0));
        let up = d.cross(Vec3::X).normalize_or(Vec3::Y);
        let (out, lift) = if cup.abs() > 0.01 { ((cup * a).sin() / cup, (1.0 - (cup * a).cos()) / cup) } else { (a, 0.0) };
        let ripple = kind.wave[1] * a * a * (TAU * kind.wave[0] * p.y + phase[usize::from(p.x > 0.0)]).sin();
        let pad = kind.pucker[2] * (pads(a, p.y) - 0.5) * (a * 6.0).min(1.0) * (1.0 - a * a * 0.7);
        let lift = lift + ripple - kind.strands[1] * strand(share) * (1.0 - p.y.max(0.0)) + pad - slack[i] * a * a;
        let (x, y) = (out * fold.cos() - lift * fold.sin(), out * fold.sin() + lift * fold.cos());
        let v = turn * (Vec3::X * (x * p.x.signum()) + up * y) * half;
        let q = at + v + Vec3::X * (sway * p.y * p.y);
        (place.transform_point3(q), Vec2::new(0.5 + 0.48 * p.x, p.y.clamp(0.0, 1.0)))
    };
    let seed = rng.range_u32(0, 1 << 30);
    let rib = Vec3::from_array(kind.rib_color).lerp(look.dry_color, dry * 0.8);
    let tip_dry = if rng.chance(kind.dry_tips) { 0.5 } else { 0.0 };
    let shade = |i: usize, j: usize| {
        let (p, a) = flat(i, j);
        let z = p.y.clamp(0.0, 1.0);
        let tone = 0.90 + 0.20 * fbm2_tile(0.5 + p.x * 0.5, z, 6, 9, 2, seed);
        let mut c = color * (tone + 0.06 * a);
        if kind.pucker[2] > 0.0 {
            c = c.lerp(rib, 0.22 * (1.0 - pads(p.x.abs(), z)).powi(3));
        }
        if kind.strands[1] > 0.0 {
            c = c.lerp(rib, 0.45 * strand(a) * (1.0 - z));
        }
        if kind.mark[2] > 0.0 {
            let off = (z - (kind.mark[0] - 0.22 * p.x.abs())).abs() / kind.mark[1].max(1e-3);
            c = c.lerp(rib, kind.mark[2] * (1.0 - smooth(off)));
        }
        if j.abs_diff(middle) <= usize::from(ribbed) {
            c = c.lerp(rib, mix(kind.rib[0], kind.rib[1], z));
        }
        c.lerp(look.dry_color, tip_dry * smooth((z - 0.8) / 0.2))
    };
    let first = m.uvs.len();
    let up = place.transform_vector3(along(mid, 0.4).1.cross(Vec3::X));
    sheet(m, cuts.len(), 2 * middle + 1, up, 1, point, shade, |i| 0.3 + 0.7 * cuts[i].q);
    if look.recipe.foliage.scan.is_some() {
        let column = rng.range_u32(0, crate::surfaces::BLADES - 1);
        m.uvs[first..].iter_mut().for_each(|uv| *uv = crate::surfaces::on_blade(column, *uv));
    }
}

/// A stem or side branch: its points, evenly spaced, and radii.
struct Axis {
    pts: Vec<Vec3>,
    radii: Vec<f32>,
    long: f32,
    /// Which flower a single one carries, 0 to 1: see `ForbHead::shown`.
    pick: f32,
    /// Colour that it takes on for its age, and how much of it.
    age: Option<(Vec3, f32)>,
}

impl Axis {
    fn radius(&self, t: f32) -> f32 {
        let u = t.clamp(0.0, 1.0) * (self.radii.len() - 1) as f32;
        let i = (u as usize).min(self.radii.len() - 2);
        mix(self.radii[i], self.radii[i + 1], u - i as f32)
    }

    /// Position, direction, and the side that the stem leans to, at right angles to it.
    fn at(&self, t: f32) -> (Vec3, Vec3, Vec3) {
        let (p, d) = along(&self.pts, t);
        let front = Vec3::X.cross(d).normalize_or(d.any_orthonormal_vector());
        (p, d, front)
    }
}

/// How far the stalk of a single flower hooks over, in radians: while it is a bud, and if it nods, when it is open too.
fn hook(look: &Look, s: &ForbStem, pick: f32) -> f32 {
    let head = s.head.iter().find(|h| h.kind == ForbHeadKind::Single && (h.nod || h.bud.is_some()));
    head.map_or(0.0, |h| if stage_of(look, h, pick) >= if h.nod { 1 } else { 2 } { h.droop.to_radians() } else { 0.0 })
}

/// 0 for fruit, 1 for an open flower and 2 for a bud.
fn stage_of(look: &Look, h: &ForbHead, u: f32) -> usize {
    match look.stage {
        HerbStage::Bud => 2,
        HerbStage::Ripe | HerbStage::Dead => 0,
        _ if u < h.shown[0] => 0,
        _ if u > h.shown[1] => 2,
        _ => 1,
    }
}

fn grow(look: &Look, s: &ForbStem, v: usize, variants: usize, flowering: bool, rng: &mut LineageRng) -> (Stem, Meshes) {
    let mut out = Meshes::default();
    let share = if variants == 1 { 1.0 } else { v as f32 / (variants - 1) as f32 };
    let stage = match look.stage {
        HerbStage::Leafy => 0.7,
        HerbStage::Bud => 0.88,
        _ => 1.0,
    };
    let tall = look.recipe.growth.height * mix(s.height[1], s.height[0], share) * stage * (0.15 + 0.85 * look.age.min(1.1));
    let pick = (v as f32 * 0.618 + 0.5).fract();
    let hook = if flowering { hook(look, s, pick) } else { 0.0 };
    // More points where a flower hooks over, so that its stalk bends in a curve.
    let steps = if look.draft { 10 } else if hook > 0.0 { 56 } else { 28 };
    let bow = s.bow.to_radians() * rng.range(0.85, 1.15);
    let (wave, swing) = (rng.range(0.0, TAU), rng.range(0.6, 1.2) * s.crooked);
    let mut p = Vec3::ZERO;
    let mut pts = vec![p];
    for i in 0..steps {
        let t = (i as f32 + 0.5) / steps as f32;
        let a = bow * smooth((t - s.bow_span[0]) / (s.bow_span[1] - s.bow_span[0]).max(0.01)) + hook * smooth((t - 0.86) / 0.12);
        let aside = swing * 2.0 * (t * 5.0 + wave).cos();
        p += Vec3::new(aside, a.cos(), a.sin() + swing * (t * 4.0 + wave * 2.0).sin()) / steps as f32;
        pts.push(p);
    }
    let top = pts.iter().fold(0.1f32, |y, p| y.max(p.y));
    pts.iter_mut().for_each(|p| *p *= tall / top);
    let long: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    let base = look.recipe.growth.trunk_radius * s.radius[0] * (0.3 + 0.7 * look.age.min(1.0)) * mix(1.0, 0.85, share);
    let radii = (0..=steps).map(|i| base * mix(1.0, s.radius[1], i as f32 / steps as f32)).collect();
    let age = match (s.old_color, s.young_color) {
        (Some(old), _) if share < 0.3 => Some((Vec3::from_array(old), 1.0 - share / 0.3)),
        (_, Some(young)) if share > 0.9 => Some((Vec3::from_array(young), 0.9)),
        _ => None,
    };
    let axis = Axis { pts, radii, long, pick, age };
    dress(look, s, &axis, 0, flowering, &mut out, rng);
    // Of a short stem under long leaves one sees the leaves move, and those reach far past the line of the stem.
    let far = out.foliage.positions.iter().fold(0.0f32, |r, p| r.max(p.length()));
    let line = if far > 1.9 * long { fan(&out.wood, &out.foliage) } else { Stem { line: axis.pts, radius: axis.radii, ..Default::default() } };
    (line, out)
}

/// Draws a stem and all that it carries. `level` is 0 for the stem, 1 for its branches and 2 for theirs.
fn dress(look: &Look, s: &ForbStem, axis: &Axis, level: usize, flowering: bool, out: &mut Meshes, rng: &mut LineageRng) {
    let color = s.color.map_or(look.stem, Vec3::from_array).lerp(look.dry_color, look.dry);
    let thick = axis.radii[0];
    let sides = if look.draft { 4 } else if thick > 0.008 { 12 } else if thick > 0.002 { 8 } else { 5 };
    let first = out.wood.positions.len();
    add_tube(&mut out.wood, &axis.pts, &axis.radii, color * 0.88, color * 1.08, sides, 0, true);
    let aged = |c: Vec3| axis.age.map_or(c, |(to, much)| c.lerp(to, much));
    let tip = s.tip_color.filter(|_| level == 0 && flowering).map(|c| Vec3::from_array(c).lerp(look.dry_color, look.dry * 0.7));
    let last = (axis.pts.len() - 1) as f32;
    for (i, c) in out.wood.colors[first..].iter_mut().enumerate() {
        let t = ((i / (sides + 1)) as f32 / last).min(1.0);
        if let Some(tip) = tip {
            *c = c.lerp(tip, smooth((t - s.bow_span[0]) / 0.12));
        }
        *c = aged(*c);
    }
    for l in &s.leaves {
        let usual = if level == 0 { look.recipe.own("leaf_count", l.count) } else { l.on_branches / level as f32 };
        stem_leaves(look, s, l, axis, usual, level, color, out, rng);
    }
    if let Some(b) = &s.branches
        && level < 2
    {
        let n = if level == 0 { look.recipe.own("branch_count", b.count) } else { b.again };
        let n = (n * look.grown).round() as usize;
        let turned = rng.range(0.0, TAU);
        for i in 0..n {
            let u = (i as f32 + rng.range(0.25, 0.75)) / n as f32;
            let t = if level == 0 { mix(b.span[0], b.span[1], u) } else { mix(0.35, 0.75, u) };
            let (p, d, front) = axis.at(t);
            let az = turned + i as f32 * GOLDEN + rng.range(-0.3, 0.3);
            let away = Quat::from_axis_angle(d, az) * front;
            let share = mix(b.length[0], b.length[1], u) * if level == 0 { 1.0 } else { 0.9 };
            let long = axis.long * share * rng.range(0.85, 1.12);
            let pick = (i as f32 * 0.618 + axis.pick * 1.7 + 0.1).fract();
            let hook = if flowering { hook(look, s, pick) } else { 0.0 };
            let steps = if look.draft { 6 } else if hook > 0.0 { 36 } else { 16 };
            let (mut q, mut pts) = (p, vec![p]);
            for k in 0..steps {
                let v = (k as f32 + 0.5) / steps as f32;
                let a = (b.angle - b.lift * smooth(v * 1.3)).to_radians() + hook * smooth((v - 0.8) / 0.16);
                q += (d * a.cos() + away * a.sin()) * (long / steps as f32);
                pts.push(q);
            }
            let foot = axis.radius(t) * 0.75;
            let radii = (0..=steps).map(|k| foot * mix(1.0, 0.65, k as f32 / steps as f32)).collect();
            dress(look, s, &Axis { pts, radii, long, pick, age: axis.age }, level + 1, flowering, out, rng);
        }
    }
    if flowering {
        for (k, h) in s.head.iter().enumerate() {
            if level == 0 || h.on_branches {
                head(look, h, axis, k == 0, out, rng);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stem_leaves(look: &Look, s: &ForbStem, l: &ForbLeaves, axis: &Axis, usual: f32, level: usize, color: Vec3, out: &mut Meshes, rng: &mut LineageRng) {
    let bare = l.leaf == "none";
    let kind = if bare { &ForbLeaf::default() } else { look.leaf(&l.leaf) };
    let n = usual.round() as usize;
    let turned = if l.one_sided > 0.0 { 0.0 } else { rng.range(0.0, TAU) };
    // Pairs share a joint.
    let joints = match l.order {
        ForbOrder::Opposite => n.div_ceil(2),
        ForbOrder::Ring => 1,
        _ => n,
    };
    for i in 0..n {
        let joint = match l.order {
            ForbOrder::Opposite => i / 2,
            ForbOrder::Ring => 0,
            _ => i,
        };
        let u = if joints < 2 { 0.0 } else { joint as f32 / (joints - 1) as f32 };
        let step = (l.span[1] - l.span[0]) / (joints.max(2) - 1) as f32;
        let t = mix(l.span[0], l.span[1], u) + if joints == n { rng.range(-0.15, 0.15) * step } else { 0.0 };
        let (p, d, front) = axis.at(t);
        let r = axis.radius(t);
        let jitter = rng.range(-0.2, 0.2);
        let az = match l.order {
            ForbOrder::Spiral => i as f32 * GOLDEN + jitter,
            ForbOrder::Opposite => (i % 2) as f32 * PI + joint as f32 * FRAC_PI_2 + jitter * 0.4,
            ForbOrder::Ranks => (i % 2) as f32 * PI + jitter + FRAC_PI_2,
            ForbOrder::Ring => i as f32 * TAU / n as f32 + jitter * 0.4,
        } + turned;
        let az = ((az + PI).rem_euclid(TAU) - PI) * (1.0 - l.one_sided);
        let first = i == 0 || l.order != ForbOrder::Opposite || i % 2 == 0;
        if s.joint > 0.0 && first && level == 0 {
            let c = s.joint_color.map_or(color * 0.7, Vec3::from_array).lerp(look.dry_color, look.dry * 0.8);
            let h = r * 0.9;
            let ring = [-1.6, -0.5, 0.5, 1.6].map(|k| p + d * (k * h));
            add_tube(&mut out.wood, &ring, &[r * 0.98, r * (1.0 + s.joint), r * (1.0 + s.joint), r * 0.98], c, c, 8, 0, false);
        }
        if bare {
            continue;
        }
        let (mut at, mut dir, mut side) = (p, d, front);
        if l.sheath > 0.0 {
            let top = (t + step * l.sheath).min(0.985);
            let (mid, _, _) = axis.at((t + top) * 0.5);
            (at, dir, side) = axis.at(top);
            let green = look.leaf.lerp(color, 0.4).lerp(look.dry_color, look.dry * 0.8);
            add_tube(&mut out.wood, &[p + d * r, mid, at], &[r * 1.18, r * 1.22, r * 1.12], green, green * 1.05, 8, 0, true);
        }
        if look.stage == HerbStage::Dead && l.kept < 1.0 && rng.next_f32() >= l.kept {
            continue;
        }
        let scale = if u < 0.5 { mix(l.scale[0], l.scale[1], u * 2.0) } else { mix(l.scale[1], l.scale[2], u * 2.0 - 1.0) };
        let scale = scale * rng.range(0.88, 1.1) * if level == 0 { 1.0 } else { 0.7 };
        let rise = (mix(l.rise[0], l.rise[1], u) + rng.range(-7.0, 7.0)).to_radians();
        let m = leaf(look, kind, rise, scale, None, look.dry, rng);
        // The leaf's own frame: up along the stem, out from it.
        let out_dir = Quat::from_axis_angle(dir, az) * side;
        let frame = Quat::from_mat3(&Mat3::from_cols(dir.cross(out_dir), dir, out_dir));
        out.add(m, Mat4::from_rotation_translation(frame, at + out_dir * (axis.radius(t) * 0.6)));
    }
}

/// Puts flowers on a stem.
fn head(look: &Look, h: &ForbHead, axis: &Axis, first: bool, out: &mut Meshes, rng: &mut LineageRng) {
    let own = |name: &str, usual: f32| if first { look.recipe.own(name, usual) } else { usual };
    let n = own("flower_count", h.count).round().max(1.0) as usize;
    let length = own("spike_length", h.length) * look.grown;
    let above = h.below * look.grown;
    let scale = |u: f32| mix(h.scale[0], h.scale[1], u) * look.grown;
    match h.kind {
        ForbHeadKind::Single => {
            let (p, d, front) = axis.at(1.0);
            let stage = stage_of(look, h, axis.pick);
            flower(look, h, stage, p - d * 0.0004, d, front, if h.fit > 0.0 { axis.radius(1.0) / h.fit } else { scale(1.0) }, out, rng);
        }
        ForbHeadKind::Raceme | ForbHeadKind::Panicle => {
            let turned = rng.range(0.0, TAU);
            for i in 0..n {
                let u = if n == 1 { 0.5 } else { i as f32 / (n - 1) as f32 };
                let t = 1.0 - (above + length * (1.0 - u)) / axis.long;
                let step = length / axis.long / n as f32;
                let (p, d, front) = axis.at(t.max(0.02) + rng.range(-0.25, 0.25) * step * if u < 1.0 { 1.0 } else { 0.0 });
                let az = match h.order {
                    ForbOrder::Spiral => turned + i as f32 * GOLDEN,
                    ForbOrder::Opposite => (i % 2) as f32 * PI + (i / 2) as f32 * FRAC_PI_2,
                    ForbOrder::Ranks => (i % 2) as f32 * PI + FRAC_PI_2,
                    ForbOrder::Ring => turned + i as f32 * TAU / n as f32,
                };
                let az = ((az + PI).rem_euclid(TAU) - PI) * (1.0 - h.one_sided) + rng.range(-0.15, 0.15);
                let away = Quat::from_axis_angle(d, az) * front;
                let open = mix(h.angle[0], h.angle[1], u).to_radians();
                let long = mix(h.stalk[0], h.stalk[1], u) * look.grown * rng.range(0.85, 1.1);
                let stalk = stalk(look, h, p, d * open.cos() + away * open.sin(), long, out);
                if h.kind == ForbHeadKind::Raceme {
                    let (end, dir) = stalk;
                    let end = if long < 1e-3 { p + away * (axis.radius(t) * 0.8) } else { end[end.len() - 1] };
                    flower(look, h, stage_of(look, h, u), end, dir, away, scale(u), out, rng);
                    continue;
                }
                let line = stalk.0;
                let grains = (h.grains * long * if look.draft { 0.3 } else { 1.0 }).round().max(1.0) as usize;
                for g in 0..grains {
                    let v = 0.15 + 0.85 * (g as f32 + 0.5) / grains as f32;
                    let (q, way) = along(&line, v);
                    let aside = Quat::from_axis_angle(way, g as f32 * GOLDEN) * way.any_orthonormal_vector();
                    let dir = (way + aside * rng.range(0.3, 0.6)).normalize();
                    flower(look, h, stage_of(look, h, u), q, dir, aside, scale(u) * rng.range(0.85, 1.1), out, rng);
                }
            }
        }
        ForbHeadKind::Umbel => {
            let t = 1.0 - above / axis.long;
            let (p, d, front) = axis.at(t);
            for i in 0..n {
                let u = 1.0 - ((i as f32 + 0.5) / n as f32).sqrt();
                let az = (i as f32 * GOLDEN + PI).rem_euclid(TAU) - PI;
                let away = Quat::from_axis_angle(d, az * (1.0 - h.one_sided)) * front;
                let open = (mix(h.angle[0], h.angle[1], u) + rng.range(-4.0, 4.0)).to_radians();
                let long = rng.range(h.stalk[0].min(h.stalk[1]), h.stalk[0].max(h.stalk[1])) * look.grown;
                let (line, dir) = stalk(look, h, p - d * 0.0005, d * open.cos() + away * open.sin(), long, out);
                let pick = (i as f32 * 0.618 + 0.4).fract();
                flower(look, h, stage_of(look, h, pick), line[line.len() - 1], dir, away, scale(u), out, rng);
            }
        }
    }
}

/// The stalk of a flower or a branch of a panicle: its line, and the direction of its end.
fn stalk(look: &Look, h: &ForbHead, from: Vec3, dir: Vec3, long: f32, out: &mut Meshes) -> (Vec<Vec3>, Vec3) {
    if long < 1e-3 {
        return (vec![from, from + dir * 1e-3], dir);
    }
    let steps = if look.draft { 3 } else { 6 };
    let mut way = dir.normalize_or(Vec3::Y);
    let (mut p, mut line) = (from, vec![from]);
    for _ in 0..steps {
        // Turns toward the ground, but no further than straight down.
        let axis = way.cross(-Vec3::Y);
        let left = way.angle_between(-Vec3::Y);
        if let Some(axis) = axis.try_normalize() {
            way = Quat::from_axis_angle(axis, (h.droop.to_radians() / steps as f32).min(left)) * way;
        }
        p += way * (long / steps as f32);
        line.push(p);
    }
    let color = h.stalk_color.map_or(look.stem, Vec3::from_array).lerp(look.dry_color, look.dry);
    let r = h.stalk_radius * look.grown;
    let radii: Vec<f32> = (0..=steps).map(|i| r * (1.1 - 0.3 * i as f32 / steps as f32)).collect();
    add_tube(&mut out.wood, &line, &radii, color, color, if r > 0.002 { 8 } else { 4 }, 0, true);
    (line, way)
}

/// One flower, bud or fruit at `at`, facing along `dir`. `away` settles its turn when it faces straight up.
#[allow(clippy::too_many_arguments)]
fn flower(look: &Look, h: &ForbHead, stage: usize, at: Vec3, dir: Vec3, away: Vec3, scale: f32, out: &mut Meshes, rng: &mut LineageRng) {
    let name = match stage {
        0 => h.fruit.as_ref().unwrap_or(&h.open),
        2 => h.bud.as_ref().unwrap_or(&h.open),
        _ => &h.open,
    };
    if name.is_empty() || name == "none" {
        return;
    }
    let face = dir.lerp(Vec3::Z, h.face).normalize_or(dir);
    let stray = Vec3::new(rng.signed(), rng.signed(), rng.signed()) * h.stray.to_radians();
    let y = (face + stray).normalize_or(face);
    let up = if y.y.abs() > 0.96 { away } else { Vec3::Y };
    let z = (up - y * up.dot(y)).normalize_or(y.any_orthonormal_vector());
    let turn = Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z));
    let m = bloom(look, look.bloom(name), turn.inverse() * -Vec3::Y, rng);
    out.add(m, Mat4::from_scale_rotation_translation(Vec3::splat(scale), turn, at));
}

/// A flower that faces +Y, with the ground toward `down`.
fn bloom(look: &Look, b: &ForbBloom, down: Vec3, rng: &mut LineageRng) -> Meshes {
    let mut out = Meshes::default();
    for s in &b.solid {
        solid(&mut out.accent, look, s, rng);
    }
    for f in &b.florets {
        florets(&mut out.accent, look, f, down, rng);
    }
    for g in &b.bell {
        bell(&mut out.accent, look, g, rng);
    }
    for p in &b.petals {
        petals(if p.leafy { &mut out.foliage } else { &mut out.accent }, look, p, rng);
    }
    out
}

fn petals(m: &mut MeshData, look: &Look, p: &ForbPetals, rng: &mut LineageRng) {
    let n = if p.at.is_empty() { p.count.round().max(1.0) as usize } else { p.at.len() };
    let turned = rng.range(0.0, TAU);
    let shape: Vec<(f32, f32)> = p.shape.iter().map(|s| (s[0], s[1])).collect();
    let [rows, cols] = if look.draft { [4, 3] } else { p.grid.map(|g| g.max(2)) };
    let color = look.faded(p.color);
    let (foot_color, edge_color) = (p.foot_color.map(|c| look.faded(c)), p.edge_color.map(|c| look.faded(c)));
    let mat = if p.leafy { 1 } else { 2 };
    for k in 0..n {
        let u = if n == 1 { 0.0 } else { k as f32 / (n - 1) as f32 };
        let yaw = match p.at.get(k) {
            Some(a) => a.to_radians(),
            None if p.spiral => turned + k as f32 * GOLDEN,
            None => turned + k as f32 * TAU / n as f32 + rng.range(-0.06, 0.06),
        };
        let frame = Quat::from_rotation_y(yaw);
        let scale = mix(p.scale[0], p.scale[1], u) * (1.0 + p.vary * rng.signed());
        let (long, half) = (p.size[0] * scale, 0.5 * p.size[1] * scale);
        let rise = (mix(p.rise[0], p.rise[1], u) + 60.0 * p.vary * rng.signed()).to_radians();
        let bend = (mix(p.bend[0], p.bend[1], u) * (1.0 + 2.0 * p.vary * rng.signed())).to_radians();
        let mid = arch(rise, bend, p.late, long, (rows - 1).max(6));
        let foot = Vec3::new(0.0, mix(p.height[0], p.height[1], u), mix(p.radius[0], p.radius[1], u));
        let (cup, roll, phase) = (p.cup.to_radians(), p.twist.to_radians() * rng.signed(), rng.range(0.0, TAU));
        let spot = |i: usize, j: usize| {
            let (t, x) = (i as f32 / (rows - 1) as f32, 2.0 * j as f32 / (cols - 1) as f32 - 1.0);
            let point = (((x + 1.0) * 0.5 * p.cut[0]).fract() * 2.0 - 1.0).abs();
            (t * (1.0 - p.cut[1] * point * smooth((t - 0.3) / 0.7)), t, x)
        };
        let point = |i: usize, j: usize| {
            let (along_it, t, x) = spot(i, j);
            let (q, d) = along(&mid, along_it);
            let width = profile(&shape, t);
            let a = x.abs() * width;
            let (side, lift) = if cup.abs() > 0.01 { ((cup * a).sin() / cup, (1.0 - (cup * a).cos()) / cup) } else { (a, 0.0) };
            let lift = lift + p.ruffle * width * t * (x * 6.0 + t * 5.0 + phase).sin();
            let turn = Quat::from_axis_angle(d, roll * t);
            let v = turn * (Vec3::X * (side * x.signum()) + d.cross(Vec3::X).normalize_or(Vec3::Y) * lift) * half;
            (frame * (foot + q + v), Vec2::new(0.5 + 0.48 * x * width, t))
        };
        let tone = rng.range(0.93, 1.06);
        let shade = |i: usize, j: usize| {
            let (_, t, x) = spot(i, j);
            let mut c = color * (0.95 + 0.05 * (3.0 * PI * x).cos());
            if let Some(f) = foot_color {
                c = c.lerp(f, 1.0 - smooth((t - 0.5 * p.foot) / p.foot.max(0.01)));
            }
            if let Some(e) = edge_color {
                c = c.lerp(e, x.abs().max(t).powi(5));
            }
            c * tone
        };
        let up = frame * along(&mid, 0.3).1.cross(Vec3::X);
        sheet(m, rows, cols, up, mat, point, shade, |_| 0.5);
        let Some(s) = p.spots.as_ref().filter(|_| !look.draft) else { continue };
        // Points on the very triangles that were just drawn, so that no dot sinks in or floats.
        let on = |t: f32, x: f32| {
            let (u, v) = (t.clamp(0.0, 1.0) * (rows - 1) as f32, (x.clamp(-1.0, 1.0) + 1.0) * 0.5 * (cols - 1) as f32);
            let (i, j) = ((u as usize).min(rows - 2), (v as usize).min(cols - 2));
            let (a, b) = (u - i as f32, v - j as f32);
            let [p00, p01, p10, p11] = [(i, j), (i, j + 1), (i + 1, j), (i + 1, j + 1)].map(|(i, j)| point(i, j).0);
            if b >= a { p00 + (p01 - p00) * b + (p11 - p01) * a } else { p00 + (p10 - p00) * a + (p11 - p10) * b }
        };
        let dot = look.faded(s.color);
        for _ in 0..s.count.round() as usize {
            let (t, x) = (rng.range(s.from, s.to), rng.signed() * s.reach);
            let r = s.size * rng.range(0.6, 1.25);
            let (dt, dx) = (r * s.long.sqrt() / long, r / s.long.sqrt() / (half * profile(&shape, t)).max(1e-4));
            let rim: Vec<Vec3> = (0..6).map(|k| k as f32 * TAU / 6.0).map(|a| on(t + dt * a.cos(), x + dx * a.sin())).collect();
            let middle = on(t, x);
            let normal = (rim[0] - rim[3]).cross(rim[1] - rim[4]).normalize_or(up);
            for face in [1.0f32, -1.0] {
                let v0 = m.positions.len() as u32;
                for p in std::iter::once(&middle).chain(&rim) {
                    m.positions.push(*p + normal * (face * 0.00012));
                    m.normals.push(normal * face);
                    m.uvs.push(Vec2::new(0.5, 0.5));
                    m.colors.push(dot);
                    m.wind_weights.push(0.5);
                    m.mat_ids.push(mat);
                }
                for k in 0..6u32 {
                    let (a, b) = (v0 + 1 + k, v0 + 1 + (k + 1) % 6);
                    m.indices.extend(if face > 0.0 { [v0, a, b] } else { [v0, b, a] });
                }
            }
        }
    }
}

fn solid(m: &mut MeshData, look: &Look, s: &ForbSolid, rng: &mut LineageRng) {
    let (low, top) = (look.faded(s.color), look.faded(s.top_color.unwrap_or(s.color)));
    let sides = if look.draft { s.sides.min(6) } else { s.sides }.max(3);
    let last = s.profile.len() - 1;
    let high = (s.profile[last][1] - s.profile[0][1]).max(1e-6);
    for k in 0..s.ring[0].round().max(1.0) as usize {
        let a = k as f32 * TAU / s.ring[0].max(1.0) + 0.4;
        let foot = Vec3::new(a.sin(), 0.0, a.cos()) * s.ring[1];
        let bumps: Vec<f32> = (0..=last).flat_map(|_| 0..sides).map(|_| 1.0 + s.rough * rng.signed()).collect();
        let tone = rng.range(0.92, 1.08);
        let point = |r: usize, i: usize| {
            let a = i as f32 * TAU / sides as f32;
            let rib = 1.0 + s.ribs[1] * (a * s.ribs[0]).cos();
            let [radius, h] = s.profile[r];
            foot + Vec3::new(a.sin(), 0.0, a.cos()) * (radius.max(2e-5) * rib * bumps[r * sides + i]) + Vec3::Y * h
        };
        let shade = |r: usize, i: usize| low.lerp(top, (s.profile[r][1] - s.profile[0][1]) / high) * (tone * (0.9 + 0.1 * bumps[r * sides + i]));
        let ends = [foot + Vec3::Y * s.profile[0][1], foot + Vec3::Y * (s.profile[last][1] + s.profile[last][0] * 0.1)];
        shell(m, last + 1, sides, ends, 2, point, shade, |r, i| Vec2::new(i as f32 / sides as f32, r as f32 * 0.2), |_| 0.45);
    }
}

fn florets(m: &mut MeshData, look: &Look, f: &ForbFlorets, down: Vec3, rng: &mut LineageRng) {
    let n = (f.count * if look.draft { 0.3 } else { 1.0 }).round().max(1.0) as usize;
    let (from, to) = (f.from.to_radians(), f.to.to_radians());
    let color = look.faded(f.color);
    let tip = f.tip_color.map_or(color, |c| look.faded(c));
    let eye = f.eye_color.map_or(color, |c| look.faded(c));
    for k in 0..n {
        let u = (k as f32 + 0.5) / n as f32;
        // Even over a flat disc or over a ball.
        let polar = if to <= FRAC_PI_2 {
            mix(from.sin().powi(2), to.sin().powi(2), u).sqrt().min(1.0).asin()
        } else {
            mix(from.cos(), to.cos(), u).clamp(-1.0, 1.0).acos()
        };
        let a = k as f32 * GOLDEN;
        let off = Vec3::new(polar.sin() * a.sin(), polar.cos(), polar.sin() * a.cos());
        let up = Vec3::Y.lerp(off, f.fan) + Vec3::new(rng.signed(), rng.signed(), rng.signed()) * 0.07;
        let up = (up.normalize_or(off) + down * f.droop).normalize_or(off);
        let foot = off * Vec3::new(f.core[0], f.core[1], f.core[0]) + Vec3::Y * f.height;
        let long = mix(f.length[0], f.length[1], u) * rng.range(0.85, 1.1);
        let sink = (long * 0.15).min(f.core[1].max(0.0003));
        let half = f.width * 0.5;
        let across = off.cross(Vec3::Y).normalize_or(Vec3::X);
        let part = Spire { at: foot - up * sink, up, across, flat: 1.0, sides: f.sides.max(3), mat: 2 };
        let long = long + sink;
        let rows = [(half * f.shape[0], 0.0), (half * f.shape[1], 0.5 * long), (half * f.shape[2], 0.9 * long), (0.0, long)];
        let body = color.lerp(eye, (1.0 - u * 1.6).max(0.0)) * rng.range(0.86, 1.12);
        part.build(m, &rows, |i| [body * 0.8, body, tip, tip][i], 0.5);
        let hairs = f.plume[0].round() as usize;
        for h in 0..if look.draft { hairs / 3 } else { hairs } {
            let a = h as f32 * TAU / hairs as f32 + k as f32;
            let side = Quat::from_axis_angle(up, a) * across;
            let hair = Spire { at: part.at + up * (long * 0.97), up: side + up * 0.45, across: up, flat: 1.0, sides: 3, mat: 2 };
            hair.build(m, &[(0.00009, 0.0), (0.00007, 0.6 * f.plume[1]), (0.0, f.plume[1])], |_| tip, 0.6);
        }
    }
}

fn bell(m: &mut MeshData, look: &Look, b: &ForbBell, rng: &mut LineageRng) {
    let [rows, around] = if look.draft { [5, 10] } else { b.grid };
    let around = (around.div_ceil(b.lobes.max(1) as usize).max(2) * b.lobes.max(1) as usize).max(6);
    let wall: Vec<(f32, f32)> = b.profile.iter().map(|p| (p[1], p[0])).collect();
    let cut = b.cut.clamp(0.0, 0.9);
    let curl = b.curl.to_radians().max(0.02);
    let turned = if b.slant > 0.0 { 0.0 } else { rng.range(0.0, TAU) };
    let slant = wall.last().map_or(0.0, |w| w.1) * b.slant.to_radians().tan() / b.length.max(1e-4);
    let color = look.faded(b.color);
    let foot = b.foot_color.map_or(color, |c| look.faded(c));
    let tone = rng.range(0.92, 1.08);
    let mut skin = |shrink: f32, color: Vec3, foot: Vec3, outward: bool| {
        let share = |i: usize, s: usize| {
            let phase = (s as f32 * b.lobes as f32 / around as f32).fract();
            let gap = (2.0 * phase - 1.0).abs();
            let low = slant * (1.0 + (s as f32 * TAU / around as f32).cos());
            (i as f32 / (rows - 1) as f32 * (1.0 - low)).min(1.0 - cut * gap.powi(2))
        };
        let point = |i: usize, s: usize| {
            let t = share(i, s);
            let a = turned + s as f32 * TAU / around as f32;
            let start = 1.0 - cut;
            let (mut r, mut h) = (profile(&wall, t.min(start)), t.min(start) * b.length);
            if t > start && cut > 0.0 {
                let v = (t - start) / cut;
                let arc = cut * b.length / curl;
                r += arc * (1.0 - (curl * v).cos()) + (profile(&wall, t) - profile(&wall, start));
                h += arc * (curl * v).sin();
            }
            (Vec3::new(a.sin(), 0.0, a.cos()) * (r * shrink) + Vec3::Y * h, Vec2::new(s as f32 / around as f32, t))
        };
        let shade = |i: usize, s: usize| foot.lerp(color, smooth(share(i, s) * 1.6)) * tone;
        let (v0, i0) = (m.positions.len(), m.indices.len());
        sheet(m, rows, around + 1, Vec3::Y, 2, point, shade, |_| 0.5);
        // Both ends of a row meet at the seam.
        for i in 0..rows {
            let (a, b) = (v0 + i * (around + 1), v0 + i * (around + 1) + around);
            let n = (m.normals[a] + m.normals[b]).normalize_or(Vec3::Y);
            (m.normals[a], m.normals[b]) = (n, n);
        }
        let sum: f32 = (v0..m.positions.len()).map(|k| m.normals[k].dot(m.positions[k] * Vec3::new(1.0, 0.0, 1.0))).sum();
        if (sum > 0.0) != outward {
            m.normals[v0..].iter_mut().for_each(|n| *n = -*n);
            m.indices[i0..].as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
        }
    };
    skin(1.0, color, foot, true);
    if let Some(c) = b.inner_color {
        let c = look.faded(c);
        skin(0.96, c, c, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plants_from_recipes_are_whole_in_every_season_and_at_every_age() {
        let mut heavy = Vec::new();
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../recipes");
        for file in std::fs::read_dir(folder).unwrap() {
            let recipe = SpeciesRecipe::from_toml(&std::fs::read_to_string(file.unwrap().path()).unwrap()).unwrap();
            if recipe.forb.is_none() {
                continue;
            }
            for season in Season::ALL {
                for age in [0.25, 0.6, 1.0, 1.4] {
                    let (graph, body, parts) = build(&recipe.individual(3), 3, age, season, false);
                    let what = format!("{} {season:?} at age {age}", recipe.id);
                    let mut triangles = 0;
                    for m in parts.iter().flat_map(|p| [&p.wood, &p.foliage, &p.accent]).chain([&body]) {
                        assert!(m.positions.iter().all(|p| p.is_finite()), "{what} has a broken point");
                        triangles += m.triangle_count();
                    }
                    assert!(!graph.organs.is_empty() || recipe.forb.as_ref().unwrap().tuft.is_empty(), "{what} is empty");
                    if triangles >= 600_000 {
                        heavy.push(format!("{what} has {triangles} triangles"));
                    }
                }
            }
        }
        assert!(heavy.is_empty(), "{heavy:#?}");
    }
}
