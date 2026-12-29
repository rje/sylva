//! Herbs with upright stems: one stout leafy stem, a tuft of straws, or a cushion with bare flower stalks fanning out of it.

mod flowers;

use crate::bark_mesh::compute_rmf_frames;
use crate::families::add_tube;
use crate::leaf_mesh::transform_mesh;
use crate::noise::fbm2_tile;
use crate::parts::{Plant, Row, along, arch, lamina, shell, smooth_normals};
use glam::{Mat4, Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use sylva_core::{
    HerbForm, HerbLeafKind, HerbStage, LineageRng, MeshData, PlantGraph, ProtoId, PrototypeMesh, Season, SpeciesRecipe,
    wind::Stem,
};

pub(crate) const GOLDEN: f32 = 2.399_963;

/// Season, age and colours, shared by all parts of a plant.
struct Look<'a> {
    recipe: &'a SpeciesRecipe,
    form: &'a HerbForm,
    stage: HerbStage,
    age: f32,
    /// Size of leaves and flowers relative to a grown plant's.
    grown: f32,
    leaf: Vec3,
    stem: Vec3,
    /// How far leaves and stems of a plant that dies back have dried, 0 to 1.
    dry: f32,
    draft: bool,
}

impl<'a> Look<'a> {
    fn of(recipe: &'a SpeciesRecipe, form: &'a HerbForm, age: f32, season: Season, draft: bool) -> Self {
        let usual = form.seasons[season as usize];
        // A young annual lags behind: still in leaf when the others flower, and in flower when they are ripe.
        let stage = match usual {
            _ if form.leaf.kind == HerbLeafKind::Narrow => usual,
            HerbStage::Bud | HerbStage::Bloom | HerbStage::Ripe | HerbStage::Cut if age < 0.45 => HerbStage::Leafy,
            HerbStage::Bloom if age < 0.65 => HerbStage::Bud,
            HerbStage::Ripe if age < 0.65 => HerbStage::Bloom,
            _ => usual,
        };
        let leaf = match form.winter_color {
            Some(c) if season == Season::Winter => Vec3::from_array(c),
            _ if stage != usual => Vec3::from_array(recipe.foliage.spring_color),
            _ => recipe.foliage.color_for_season(season),
        };
        let dry = match stage {
            HerbStage::Ripe => 0.85,
            HerbStage::Dead | HerbStage::Cut => 1.0,
            _ => 0.0,
        };
        let stem = Vec3::from_array(recipe.bark.upper_color).lerp(Vec3::from_array(form.dry_color), dry);
        Self { recipe, form, stage, age, grown: 0.35 + 0.65 * age.min(1.0), leaf, stem, dry, draft }
    }

    fn is_spent(&self) -> bool {
        matches!(self.stage, HerbStage::Ripe | HerbStage::Dead)
    }

    /// A number of stems or shoots, which grows with age.
    fn count(&self, name: &str, usual: f32) -> usize {
        (self.recipe.own(name, usual) * self.age.min(1.3).powf(1.4)).round().max(1.0) as usize
    }
}

/// The three materials of a part.
#[derive(Default)]
struct Meshes {
    wood: MeshData,
    foliage: MeshData,
    accent: MeshData,
    /// The line it bends along in the wind. Without one it is stiff.
    stem: Option<Stem>,
}

impl Meshes {
    fn add(&mut self, other: &Meshes, place: Mat4) {
        for (to, from) in [(&mut self.wood, &other.wood), (&mut self.foliage, &other.foliage), (&mut self.accent, &other.accent)] {
            let mut m = from.clone();
            transform_mesh(&mut m, place);
            to.append(&m);
        }
    }

    fn into_part(self, plant: &mut Plant, name: &str) -> ProtoId {
        match self.stem {
            Some(stem) => plant.stem(name, stem, self.wood, self.foliage, self.accent),
            None => plant.part(name, self.wood, self.foliage, self.accent),
        }
    }
}

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let form = recipe.herb.clone().unwrap_or_default();
    let look = Look::of(recipe, &form, age, season, draft);
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0x4E2B);
    let tall = recipe.growth.height * (0.15 + 0.85 * age.min(1.1));
    match form.leaf.kind {
        HerbLeafKind::Narrow => cushion(&mut plant, &look, tall, &mut rng),
        HerbLeafKind::Broad if form.stems < 1.5 => single(&mut plant, &look, tall, &mut rng),
        _ => tuft(&mut plant, &look, tall, &mut rng),
    }
    plant.finish(recipe.growth.trunk_radius)
}

/// One stem, with its leaves and its flower as parts of their own.
fn single(plant: &mut Plant, look: &Look, tall: f32, rng: &mut LineageRng) {
    let kinds = leaf_kinds(look, rng);
    let stem = leafy_stem(look, tall, rng);
    plant.body = stem.wood;
    let parts: Vec<ProtoId> = kinds.into_iter().map(|m| m.into_part(plant, "Leaf")).collect();
    for h in &stem.leaves {
        plant.place(parts[h.kind], h.at, h.turn, h.scale, rng.range(-0.6, 0.6), rng.range(0.0, TAU));
    }
    if let Some((flower, at, turn)) = stem.flower {
        let part = flower.into_part(plant, "Flower");
        plant.place(part, at, turn, 1.0, 0.0, 0.0);
    }
}

/// Several stems from one foot, those at its rim leaning outward.
fn tuft(plant: &mut Plant, look: &Look, tall: f32, rng: &mut LineageRng) {
    let form = look.form;
    let grass = form.leaf.kind == HerbLeafKind::Grass;
    let green = grass && look.stage == HerbStage::Leafy;
    let kinds = if grass { vec![] } else { leaf_kinds(look, rng) };
    let parts: Vec<ProtoId> = (0..if look.draft { 2 } else { 6 })
        .map(|k| {
            let mut r = plant.lineage.child(k, 0x57E3).rng(1);
            if green {
                return grass_shoot(look, &mut r).into_part(plant, "Shoot");
            }
            if grass {
                return straw(look, tall, &mut r).into_part(plant, "Straw");
            }
            let stem = leafy_stem(look, tall, &mut r);
            let mut all = Meshes { wood: stem.wood, stem: Some(stem.line), ..Default::default() };
            for h in &stem.leaves {
                all.add(&kinds[h.kind], Mat4::from_scale_rotation_translation(Vec3::splat(h.scale), h.turn, h.at));
            }
            if let Some((flower, at, turn)) = &stem.flower {
                all.add(flower, Mat4::from_rotation_translation(*turn, *at));
            }
            all.into_part(plant, "Stem")
        })
        .collect();
    let n = if green { look.count("shoot_count", form.shoots) } else { look.count("stem_count", form.stems) };
    let foot = look.recipe.growth.crown_radius * look.grown;
    // Ripe stems nod with the wind, more or less the same way.
    let lee = rng.range(0.0, TAU);
    for i in 0..n {
        let u = ((i as f32 + 0.5) / n as f32).sqrt();
        let az = i as f32 * GOLDEN + rng.range(-0.3, 0.3);
        let at = Vec3::new(az.sin(), 0.0, az.cos()) * (foot * u * rng.range(0.85, 1.1));
        let lean = 0.03 + form.lean * u * u + rng.range(-0.04, 0.05);
        let spin = if look.is_spent() { lee - az + rng.range(-1.2, 1.2) } else { rng.range(0.0, TAU) };
        let turn = Quat::from_rotation_y(az) * Quat::from_rotation_x(lean) * Quat::from_rotation_y(spin);
        let scale = if look.stage == HerbStage::Cut { rng.range(0.75, 1.1) } else { rng.range(0.84, 1.0) };
        plant.place(parts[i % parts.len()], at - Vec3::Y * 0.004, turn, scale, rng.range(-0.6, 0.6), rng.range(0.0, TAU));
    }
}

/// A dome of leafy shoots on short woody branches, and a wider dome of flower stalks.
fn cushion(plant: &mut Plant, look: &Look, tall: f32, rng: &mut LineageRng) {
    let form = look.form;
    let wide = look.recipe.growth.crown_radius * look.grown;
    let bark = Vec3::from_array(look.recipe.bark.base_color);
    let thick = look.recipe.growth.trunk_radius * look.grown;
    let n = 11;
    let branches: Vec<Vec<Vec3>> = (0..n)
        .map(|k| {
            let turn = Quat::from_rotation_y(k as f32 * TAU / n as f32 + rng.range(-0.2, 0.2));
            let mut pts = arch(rng.range(0.25, 0.70), -0.5, 1.0, wide * rng.range(0.25, 0.42), 5);
            for (i, p) in pts.iter_mut().enumerate() {
                *p = turn * (*p + Vec3::X * (rng.range(-0.004, 0.004) * look.grown * i as f32)) - Vec3::Y * 0.015;
            }
            let radii: Vec<f32> = (0..pts.len()).map(|i| thick * (1.0 - 0.11 * i as f32)).collect();
            add_tube(&mut plant.body, &pts, &radii, bark, bark * 0.8, if look.draft { 4 } else { 7 }, 0, true);
            pts
        })
        .collect();

    let variants = if look.draft { 2 } else { 6 };
    let long = form.shoot_length * look.grown;
    let shoots: Vec<ProtoId> = (0..variants)
        .map(|k| {
            let mut r = plant.lineage.child(k, 0x5007).rng(1);
            narrow_shoot(look, long, &mut r).into_part(plant, "Shoot")
        })
        .collect();
    let low = Dome { wide: wide * 0.74, tall: tall * 0.52, edge: 1.45, reach: (0.72, 1.02), long };
    dome(plant, look, &shoots, look.count("shoot_count", form.shoots), &low, &branches, rng);
    if look.stage == HerbStage::Leafy {
        return;
    }
    let long = tall * 0.92;
    let stalks: Vec<ProtoId> = (0..variants)
        .map(|k| {
            let mut r = plant.lineage.child(k, 0x57A1).rng(1);
            let (bow, lift) = (r.range(-0.06, 0.06) * long, r.range(0.03, 0.08) * long);
            // Stalks that lean out curve up again.
            let pts: Vec<Vec3> = (0..=9).map(|i| i as f32 / 9.0).map(|t| Vec3::new(bow * t * t, long * t, -lift * t * t)).collect();
            let radii: Vec<f32> = (0..=9).map(|i| tall * (0.0023 - 0.00007 * i as f32)).collect();
            let mut m = Meshes::default();
            add_tube(&mut m.wood, &pts, &radii, look.stem * 0.9, look.stem * 1.08, 4, 0, true);
            flowers::along_stem(look, &pts, long, &mut m, &mut r);
            m.stem = Some(Stem { line: pts, radius: radii, ..Default::default() });
            m.into_part(plant, "Stalk")
        })
        .collect();
    let high = Dome { wide, tall, edge: 1.32, reach: (0.80, 1.03), long };
    dome(plant, look, &stalks, look.count("stem_count", form.stems), &high, &branches, rng);
}

/// Half an ellipsoid that the tips of parts reach.
struct Dome {
    wide: f32,
    tall: f32,
    /// Angle of the lowest parts from the vertical.
    edge: f32,
    /// Least and most, as a share of the way to the surface.
    reach: (f32, f32),
    /// Length of a part before it is scaled to fit.
    long: f32,
}

fn dome(plant: &mut Plant, look: &Look, parts: &[ProtoId], n: usize, d: &Dome, branches: &[Vec<Vec3>], rng: &mut LineageRng) {
    // Old plants fall open in the middle.
    let open = (look.age - 1.0).max(0.0) * 0.9;
    for i in 0..n {
        let share = (i as f32 + 0.5) / n as f32;
        let lean = (open.cos() + (d.edge.cos() - open.cos()) * share).acos() + rng.range(-0.1, 0.1);
        let lean = lean.max(0.0);
        let az = i as f32 * GOLDEN + rng.range(-0.25, 0.25);
        let b = (az.rem_euclid(TAU) / TAU * branches.len() as f32).round() as usize % branches.len();
        let (at, _) = along(&branches[b], 0.15 + 0.85 * (lean / d.edge).min(1.0));
        let surface = 1.0 / (lean.sin() / d.wide).hypot(lean.cos() / d.tall);
        let tip = Vec3::new(az.sin() * lean.sin(), lean.cos(), az.cos() * lean.sin()) * (surface * rng.range(d.reach.0, d.reach.1));
        let way = tip - at;
        let dir = way.normalize_or(Vec3::Y);
        let turn = Quat::from_rotation_y(dir.x.atan2(dir.z)) * Quat::from_rotation_x(dir.y.clamp(-1.0, 1.0).acos());
        let turn = turn * Quat::from_rotation_y(rng.range(-0.5, 0.5));
        let scale = (way.length() / d.long).clamp(0.4, 1.35);
        plant.place(parts[i % parts.len()], at, turn, scale, rng.range(-0.7, 0.7), rng.range(0.0, TAU));
    }
}

/// A leaf on a stem; `kind` is its place in [`leaf_kinds`].
struct Hung {
    kind: usize,
    at: Vec3,
    turn: Quat,
    scale: f32,
}

struct LeafyStem {
    line: Stem,
    wood: MeshData,
    leaves: Vec<Hung>,
    flower: Option<(Meshes, Vec3, Quat)>,
}

/// Size of a leaf by its place on the stem.
const LEAF_SIZE: [(f32, f32); 6] = [(0.0, 0.50), (0.12, 0.80), (0.40, 1.0), (0.62, 0.90), (0.85, 0.50), (1.0, 0.30)];

/// An upright stem with leaves in a spiral. A head at its end faces +Z.
fn leafy_stem(look: &Look, tall: f32, rng: &mut LineageRng) -> LeafyStem {
    let form = look.form;
    let tall = tall * match look.stage {
        HerbStage::Leafy => 0.45,
        HerbStage::Bud => 0.85,
        HerbStage::Cut => 0.12,
        _ => 1.0,
    };
    let flowering = !matches!(look.stage, HerbStage::Leafy | HerbStage::Cut);
    let head = form.head.as_ref().filter(|_| flowering);
    let tilt = head.map_or(0.0, |h| {
        let stage = match look.stage {
            HerbStage::Bud => 0,
            HerbStage::Bloom => 1,
            _ => 2,
        };
        h.tilt[stage] + rng.range(-0.10, 0.10)
    });
    // Straight up to the neck, which turns the head to one side.
    let neck = (tall * 0.075).min(0.2);
    let steps = if look.draft { 8 } else { 20 };
    let lean = rng.range(-0.03, 0.03) * tall;
    let bow = rng.range(0.004, 0.016) * tall;
    let mut pts: Vec<Vec3> = (0..=steps)
        .map(|i| i as f32 / steps as f32)
        .map(|t| Vec3::new(lean * (t * 2.5).sin(), (tall - neck) * t, -bow * (t * 3.0).sin()))
        .collect();
    pts[0].y = -0.03;
    let mut end = pts[steps];
    for i in 0..8 {
        let a = tilt * smooth((i as f32 + 0.5) / 8.0);
        end += Vec3::new(0.0, a.cos(), a.sin()) * (neck / 8.0);
        pts.push(end);
    }
    let base = look.recipe.growth.trunk_radius * (0.25 + 0.75 * look.age.min(1.1)) * if look.stage == HerbStage::Leafy { 0.6 } else { 1.0 };
    let radius = |i: usize| base * (1.0 - 0.42 * (i as f32 / steps as f32).min(1.0));
    let radii: Vec<f32> = (0..pts.len()).map(radius).collect();
    let mut wood = MeshData::default();
    ridged(&mut wood, &pts, &radii, look.stem, look.draft);
    if !look.draft {
        bristles(&mut wood, &pts, &radii, form.bristles, look.stem, rng);
    }

    let mut leaves = Vec::new();
    let share = match look.stage {
        HerbStage::Cut => 0.0,
        HerbStage::Dead => 0.5,
        HerbStage::Leafy => 0.7,
        _ => 1.0,
    };
    let n = (look.recipe.own("leaf_count", form.leaf.count) * look.grown * share).round() as usize;
    let first = rng.range(0.0, TAU);
    for k in 0..n {
        let u = (k as f32 + 0.5) / n as f32;
        let t = 0.07 + 0.88 * u;
        let (p, _) = along(&pts[..=steps], t);
        // The lowest leaves stand in crossed pairs, the others in a spiral.
        let az = first + if k < 4 { (k % 2) as f32 * PI + (k / 2) as f32 * PI * 0.5 } else { k as f32 * GOLDEN } + rng.range(-0.2, 0.2);
        let out = Vec3::new(az.sin(), 0.0, az.cos());
        let fading = k < 3 && look.dry == 0.0 && look.age > 0.6 && look.stage != HerbStage::Leafy && rng.chance(0.7);
        let kind = if fading {
            5 + k % 2
        } else if u > 0.62 {
            3 + k % 2
        } else {
            k % 3
        };
        let up = 0.30 * u + rng.range(-0.18, 0.15) + if look.stage == HerbStage::Leafy { 0.4 * u } else { 0.0 };
        leaves.push(Hung {
            kind,
            at: p + out * (radius((t * steps as f32) as usize) * 0.7),
            turn: Quat::from_rotation_y(az) * Quat::from_rotation_x(-up),
            scale: profile(&LEAF_SIZE, u) * rng.range(0.88, 1.1),
        });
    }

    let last = pts.len() - 1;
    let flower = if let Some(h) = head {
        Some((flowers::head(look, h, radii[last], rng), pts[last], Quat::from_rotation_x(tilt)))
    } else if flowering {
        let mut m = Meshes::default();
        flowers::along_stem(look, &pts, tall, &mut m, rng);
        Some((m, Vec3::ZERO, Quat::IDENTITY))
    } else {
        None
    };
    LeafyStem { line: Stem { line: pts, radius: radii, ..Default::default() }, wood, leaves, flower }
}

/// A stem with fine lengthwise ridges.
fn ridged(m: &mut MeshData, pts: &[Vec3], radii: &[f32], color: Vec3, draft: bool) {
    let frames = compute_rmf_frames(pts, Vec3::Z);
    let sides = if draft { 8 } else { 28 };
    let mut run = vec![0.0f32];
    for w in pts.windows(2) {
        run.push(run[run.len() - 1] + w[0].distance(w[1]));
    }
    let last = pts.len() - 1;
    let ridge = |s: usize| -> f32 { if s.is_multiple_of(2) { 1.0 } else { 0.94 } };
    shell(
        m,
        pts.len(),
        sides,
        [pts[0] - Vec3::Y * 0.002, pts[last] + frames[last].0 * 0.0005],
        0,
        |i, s| {
            let a = s as f32 * TAU / sides as f32;
            pts[i] + (frames[i].1 * a.cos() + frames[i].2 * a.sin()) * (radii[i] * ridge(s))
        },
        |i, s| color * (0.86 + 0.24 * i as f32 / last as f32) * ridge(s) * ridge(s),
        |i, s| Vec2::new(2.0 * s as f32 / sides as f32, run[i] / 0.12),
        |i| 0.45 * i as f32 / last as f32,
    );
}

/// Stiff pale hairs that catch the light along the edge of a stem.
fn bristles(m: &mut MeshData, pts: &[Vec3], radii: &[f32], per_cm2: f32, color: Vec3, rng: &mut LineageRng) {
    let skin: f32 = pts.windows(2).zip(radii).map(|(w, r)| w[0].distance(w[1]) * TAU * r).sum();
    let pale = color * 0.6 + Vec3::new(0.26, 0.28, 0.20);
    for _ in 0..((skin * 1e4 * per_cm2) as usize).min(6000) {
        let t = rng.next_f32();
        let (p, d) = along(pts, t);
        let r = radii[(t * (radii.len() - 1) as f32) as usize];
        let out = Quat::from_axis_angle(d, rng.range(0.0, TAU)) * d.any_orthonormal_vector();
        let long = rng.range(0.0012, 0.0030);
        let hair = Spire { at: p + out * (r * 0.88), up: out + d * rng.range(-0.4, 0.4), across: d, flat: 1.0, sides: 3, mat: 0 };
        // Closed at the foot, like the stem that it stands in.
        let foot = m.positions.len() as u32;
        hair.build(m, &[(0.00013, 0.0), (0.0, long)], |_| pale, 0.45 * t);
        m.indices.extend([foot, foot + 2, foot + 1]);
    }
}

/// Three broad leaves, two narrower ones for the upper stem and two that have yellowed.
fn leaf_kinds(look: &Look, rng: &mut LineageRng) -> Vec<Meshes> {
    let f = &look.recipe.foliage;
    let size = Vec2::new(f.leaf_width, f.leaf_length) * look.grown;
    let heart = look.form.leaf.heart;
    let yellow = look.leaf.lerp(Vec3::new(0.40, 0.30, 0.045), 0.8);
    // Share of the width, how heart-shaped, and whether it has yellowed.
    let kinds = [
        (1.0, 1.0, false),
        (1.0, 0.9, false),
        (0.9, 0.8, false),
        (0.7, 0.45, false),
        (0.58, 0.25, false),
        (0.95, 1.0, true),
        (0.85, 0.9, true),
    ];
    kinds
        .into_iter()
        .map(|(narrow, base, old)| {
            let color = if old { yellow } else { look.leaf } * rng.range(0.86, 1.10);
            let limp = if old { 0.7 } else { 0.75 * look.dry };
            broad_leaf(look, size * Vec2::new(narrow, 1.0), heart * base, limp, color, rng)
        })
        .collect()
}

/// Right margin of a leaf from the stalk to the tip: shares of the half width and of the length.
const HEART: [(f32, f32); 17] = [
    (0.0, 0.0), (0.11, 0.028), (0.22, 0.046), (0.34, 0.046), (0.50, 0.020), (0.74, 0.0), (0.92, 0.055), (0.99, 0.13), (1.0, 0.21),
    (0.96, 0.31), (0.885, 0.41), (0.77, 0.53), (0.63, 0.65), (0.46, 0.765), (0.25, 0.875), (0.09, 0.95), (0.0, 1.0),
];
const OVAL: [(f32, f32); 17] = [
    (0.0, 0.0), (0.09, 0.030), (0.20, 0.060), (0.33, 0.090), (0.50, 0.125), (0.68, 0.165), (0.83, 0.215), (0.94, 0.28), (1.0, 0.36),
    (0.98, 0.44), (0.91, 0.52), (0.80, 0.61), (0.66, 0.70), (0.47, 0.79), (0.25, 0.88), (0.09, 0.95), (0.0, 1.0),
];

/// Points on the right margin of a leaf of length 1, each with its share of the way round. Teeth point outward.
fn outline(heart: f32, teeth: u32, half: f32) -> Vec<(f32, Vec2)> {
    let c: Vec<Vec2> = OVAL
        .iter()
        .zip(&HEART)
        .map(|(o, h)| Vec2::new((o.0 + (h.0 - o.0) * heart) * half, o.1 + (h.1 - o.1) * heart))
        .collect();
    let mut run = vec![0.0f32];
    for w in c.windows(2) {
        run.push(run[run.len() - 1] + w[0].distance(w[1]));
    }
    let total = run[run.len() - 1];
    let point = |q: f32, out: f32| {
        let s = q * total;
        let i = run.partition_point(|r| *r < s).clamp(1, c.len() - 1);
        let d = (c[i] - c[i - 1]) / (run[i] - run[i - 1]);
        (q, c[i - 1] + d * (s - run[i - 1]) + Vec2::new(d.y, -d.x) * out)
    };
    let (from, to) = (0.24, 0.93);
    let step = (to - from) / teeth as f32;
    let mut edge: Vec<_> = [0.0, 0.04, 0.09, 0.15, 0.21].map(|q| point(q, 0.0)).to_vec();
    for k in 0..teeth {
        let q = from + step * k as f32;
        edge.push(point(q, 0.0));
        edge.push(point(q + step * 0.56, 0.42 * step * total * (1.0 - 0.4 * q)));
    }
    edge.extend([0.945, 0.975, 1.0].map(|q| point(q, 0.0)));
    edge
}

/// Columns of a leaf: from the midrib to the side vein, and from there to the margin.
const TO_VEIN: [f32; 5] = [0.0, 0.07, 0.5, 0.9, 1.0];
const TO_MARGIN: [f32; 3] = [0.12, 0.55, 1.0];

/// A stalked, toothed leaf with three main veins, growing out along +Z from the stem. `size` is width and length, and
/// `limp` goes from fresh (0) to hanging and curled (1).
fn broad_leaf(look: &Look, size: Vec2, heart: f32, limp: f32, color: Vec3, rng: &mut LineageRng) -> Meshes {
    let (wide, long) = (size.x, size.y);
    let half = 0.5 * wide / long;
    let edge = outline(heart, if look.draft { 5 } else { look.form.leaf.teeth.max(1) }, half);
    let mut out = Meshes::default();

    let rise = rng.range(0.65, 0.90) - 0.4 * limp;
    let dip = rng.range(0.35, 0.65) + 0.9 * limp;
    let stalk = look.recipe.own("petiole_length", look.form.leaf.stalk) * look.grown;
    let mut pts = arch(rise, dip, 1.0, stalk, 6);
    let foot = pts[6];
    pts[0].z -= 0.003;
    let thick = 0.014 * long;
    let radii: Vec<f32> = (0..=6).map(|i| thick * (1.5 - 0.5 * (i as f32 * 0.5).min(1.0) - 0.05 * i as f32)).collect();
    let pale = color * 1.35 + Vec3::splat(0.015);
    add_tube(&mut out.wood, &pts, &radii, look.stem.lerp(pale, 0.4), pale, 6, 0, true);

    let droop = rng.range(0.55, 1.0) * (1.0 - 0.6 * limp);
    let mid: Vec<Vec3> = arch(rise - dip - 0.12 - 0.35 * limp, droop, 0.8, long, 12).into_iter().map(|p| foot + p).collect();
    let top = along(&mid, 0.5).1.cross(Vec3::X);
    let (sway, roll) = (rng.range(-0.06, 0.06) * long, rng.range(-0.25, 0.25));
    let (fold, phase) = (rng.range(0.16, 0.30) + 0.3 * limp, rng.range(0.0, TAU));
    let seed = rng.range_u32(0, 1 << 30);
    let surface = |x: f32, z: f32, puff: f32| {
        let (p, d) = along(&mid, z);
        let turn = Quat::from_axis_angle(d, roll * z);
        let up = turn * d.cross(Vec3::X).normalize_or(Vec3::Y);
        let a = x.abs() / half;
        // Raised between the veins, bent down and waved toward the margin.
        let wave = 0.012 * a * a * (z * 17.0 + phase + if x > 0.0 { 1.5 } else { 0.0 }).sin();
        let h = x.abs() * fold * (1.0 - 0.6 * z) - 0.42 * x * x / half * (0.6 + 0.4 * z) * (1.0 + limp) + 0.012 * puff + wave;
        p + turn * Vec3::X * (x * long) + Vec3::X * (sway * z * z) + up * (h * long)
    };
    let side = TO_VEIN.len() - 1 + TO_MARGIN.len();
    // Place on a flat leaf of length 1, and the column counted from the midrib.
    let flat = |i: usize, j: usize| {
        let (q, margin) = edge[i];
        let z = 0.75 * q + 0.25 * q * q;
        let vein = Vec2::new(half * 0.60 * (1.0 - (-4.2 * z).exp()) * (1.0 - z.powf(2.5)), z);
        let rib = Vec2::new(0.0, 0.6 * q + 0.4 * q * q);
        let k = j.abs_diff(side);
        let p = if k < TO_VEIN.len() { rib.lerp(vein, TO_VEIN[k]) } else { vein.lerp(margin, TO_MARGIN[k - TO_VEIN.len()]) };
        (Vec2::new(if j < side { -p.x } else { p.x }, p.y.clamp(0.0, 1.0)), k)
    };
    let point = |i: usize, j: usize| {
        let (p, k) = flat(i, j);
        let puff = match k {
            0 | 4 => -0.4,
            2 | 6 => 1.0,
            _ => 0.0,
        };
        let uv = Vec2::new(0.5 + 0.48 * p.x / half, p.y);
        (surface(p.x, p.y, puff * (1.0 - smooth((p.y - 0.3) / 0.5))), uv)
    };
    let shade = |i: usize, j: usize| {
        let (p, k) = flat(i, j);
        let vein = match k {
            0 => 1.0 - 0.6 * p.y,
            4 => 1.0 - smooth((p.y - 0.25) / 0.4),
            _ => 0.0,
        };
        let tone = 0.90 + 0.22 * fbm2_tile(0.5 + p.x, p.y, 7, 9, 2, seed) + if k == side { 0.05 } else { 0.0 };
        color * (tone + 0.5 * vein) + Vec3::splat(0.02 * vein)
    };
    sheet(&mut out.foliage, edge.len(), 2 * side + 1, top, 1, point, shade, |i| 0.55 + 0.45 * edge[i].0);
    out
}

/// A shoot with narrow leaves in crossed pairs, crowded toward its tip, and tufts of small leaves in their axils.
fn narrow_shoot(look: &Look, long: f32, rng: &mut LineageRng) -> Meshes {
    let mut out = Meshes::default();
    let bow = rng.range(-0.05, 0.05) * long;
    let pts: Vec<Vec3> = (0..=6).map(|i| i as f32 / 6.0).map(|t| Vec3::new(bow * t * t, long * t, -0.12 * long * t * t)).collect();
    let radii: Vec<f32> = (0..=6).map(|i| 0.0016 - 0.00013 * i as f32).collect();
    let bark = Vec3::from_array(look.recipe.bark.base_color);
    add_tube(&mut out.wood, &pts, &radii, bark, look.leaf * 0.9, 5, 0, true);
    let f = &look.recipe.foliage;
    let pairs = ((look.form.leaf.count * 0.5) as usize).max(2) / if look.draft { 2 } else { 1 };
    let turned = rng.range(0.0, TAU);
    let m = &mut out.foliage;
    for k in 0..pairs {
        let t = 0.20 + 0.80 * (k as f32 / (pairs - 1).max(1) as f32).powf(0.85);
        let (p, _) = along(&pts, t);
        let size = (0.75 + 0.5 * t) * (1.0 - 2.4 * (t - 0.8).max(0.0));
        for pair in 0..2 {
            let yaw = turned + (k as f32 * 0.5 + pair as f32) * PI + rng.range(-0.2, 0.2);
            // Lower leaves spread, the youngest stand up around the tip.
            let rise = 0.45 + 0.95 * t * t + rng.range(-0.15, 0.15);
            let long = f.leaf_length * size * rng.range(0.85, 1.1);
            narrow_leaf(m, p, yaw, rise, long, f.leaf_width * (0.7 + 0.3 * size), look.leaf * rng.range(0.85, 1.12), look.draft, rng);
            if t < 0.85 && !look.draft {
                for aside in [-0.5, 0.5] {
                    let (yaw, rise) = (yaw + aside + rng.range(-0.2, 0.2), rng.range(0.7, 1.2));
                    let long = f.leaf_length * rng.range(0.27, 0.46);
                    narrow_leaf(m, p, yaw, rise, long, f.leaf_width * 0.55, look.leaf * rng.range(0.95, 1.2), false, rng);
                }
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn narrow_leaf(m: &mut MeshData, foot: Vec3, yaw: f32, rise: f32, long: f32, wide: f32, color: Vec3, draft: bool, rng: &mut LineageRng) {
    const WIDTH: [(f32, f32); 5] = [(0.0, 0.55), (0.25, 0.9), (0.5, 1.0), (0.8, 0.85), (1.0, 0.3)];
    let steps = if draft { 2 } else { 4 };
    let pts = arch(rise, rng.range(0.1, 0.6), 1.0, long, steps);
    let turn = Quat::from_rotation_y(yaw);
    let rows: Vec<Row> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let (p, d) = along(&pts, t);
            let half = 0.5 * wide * profile(&WIDTH, t);
            Row { at: foot + turn * p, side: turn * Vec3::X, up: turn * d.cross(Vec3::X).normalize_or(Vec3::Y), left: half, right: half }
        })
        .collect();
    lamina(m, &rows, -0.4, 1, |t, s| color * (0.85 + 0.2 * t + 0.12 * s.abs()), |t| 0.4 + 0.6 * t);
}

/// A grass blade that leaves `from` toward +Z, turned by `yaw` around the stem.
#[allow(clippy::too_many_arguments)]
fn blade(m: &mut MeshData, look: &Look, from: Vec3, yaw: f32, rise: f32, bend: f32, size: Vec2, color: Vec3, rng: &mut LineageRng) {
    let (wide, long) = (size.x, size.y);
    let steps = if look.draft { 5 } else { 10 };
    let pts = arch(rise, bend, 1.5, long, steps);
    let turn = Quat::from_rotation_y(yaw);
    let (twist, sway) = (rng.range(-1.1, 1.1) * (1.0 + 2.0 * look.dry), rng.range(-0.10, 0.10) * long);
    let rows: Vec<Row> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let (p, d) = along(&pts, t);
            let up = d.cross(Vec3::X).normalize_or(Vec3::Y);
            let roll = Quat::from_axis_angle(d, twist * t * t);
            let half = 0.5 * wide * (0.72 + 0.28 * (t / 0.15).min(1.0)) * (1.0 - t.powf(2.4)).max(0.0);
            let at = from + turn * (p + Vec3::X * (sway * t * t));
            Row { at, side: turn * (roll * Vec3::X), up: turn * (roll * up), left: half, right: half }
        })
        .collect();
    let first = m.uvs.len();
    lamina(m, &rows, 0.32 + 0.9 * look.dry, 1, |t, s| color * (0.78 + 0.30 * t + 0.05 * s.abs()), |t| 0.1 + 0.9 * t);
    if look.recipe.foliage.scan.is_some() {
        let column = rng.range_u32(0, crate::surfaces::BLADES - 1);
        m.uvs[first..].iter_mut().for_each(|uv| *uv = crate::surfaces::on_blade(column, *uv));
    }
}

/// A young shoot of grass: rolled sheaths and a few blades in two ranks.
fn grass_shoot(look: &Look, rng: &mut LineageRng) -> Meshes {
    let mut out = Meshes::default();
    let f = &look.recipe.foliage;
    let long = f.leaf_length * look.grown * 0.8;
    let (h, r) = (long * rng.range(0.22, 0.34), f.leaf_width * 0.16);
    let pale = look.leaf * 1.2 + Vec3::splat(0.04);
    add_tube(&mut out.wood, &[Vec3::ZERO, Vec3::Y * (h * 0.3), Vec3::Y * h], &[r * 1.3, r * 1.1, r * 0.6], pale, look.leaf, 5, 0, true);
    let n = if look.draft { 2 } else { 4 };
    for k in 0..n {
        let u = k as f32 / (n - 1) as f32;
        let yaw = k as f32 * PI + rng.range(-0.45, 0.45);
        // The youngest blade is the highest and the straightest.
        let (rise, bend) = (0.85 + 0.50 * u + rng.range(-0.14, 0.14), (1.6 - 0.9 * u) * rng.range(0.6, 1.25));
        let size = Vec2::new(f.leaf_width * rng.range(0.5, 0.75), long * rng.range(0.6, 1.0));
        blade(&mut out.foliage, look, Vec3::Y * (h * (0.42 + 0.55 * u)), yaw, rise, bend, size, look.leaf * rng.range(0.85, 1.15), rng);
    }
    out.stem = Some(crate::parts::fan(&out.wood, &out.foliage));
    out
}

/// Joints of a straw, and where the topmost sheath ends, as shares of its height.
const JOINTS: [f32; 4] = [0.06, 0.17, 0.31, 0.49];
const LAST_SHEATH: f32 = 0.70;

/// A hollow straw `tall` high with swollen joints, a sheathed blade at each, and an ear on a long bare neck.
fn straw(look: &Look, tall: f32, rng: &mut LineageRng) -> Meshes {
    let mut out = Meshes::default();
    let cut = look.stage == HerbStage::Cut;
    let nod = match &look.form.ear {
        Some(e) if look.is_spent() => e.nod * rng.range(0.2, 1.0),
        _ => rng.range(0.0, 0.25),
    };
    // Nearly all of the nod is in the neck.
    let steps = if look.draft { 12 } else { 32 };
    let mut pts = arch(1.55, nod, 9.0, tall, steps);
    for place in JOINTS {
        let (a, by) = (rng.range(0.0, TAU), rng.range(0.005, 0.030));
        for (i, p) in pts.iter_mut().enumerate() {
            *p += Vec3::new(a.sin(), 0.0, a.cos()) * ((i as f32 / steps as f32 - place).max(0.0) * by * tall);
        }
    }
    let radius = |t: f32| look.recipe.growth.trunk_radius * (1.0 - 0.5 * t);
    if cut {
        let top = tall * rng.range(0.14, 0.20);
        let stub = [0.0, 0.5, 1.0].map(|t| along(&pts, t * top / tall).0);
        add_tube(&mut out.wood, &stub, &[radius(0.0), radius(0.1), radius(0.1)], look.stem * 0.8, look.stem * 1.1, 7, 0, true);
        let sleeve = [0.45, 0.7, 0.9].map(|t| along(&pts, t * top / tall).0);
        let r = radius(0.1) * 1.3;
        add_tube(&mut out.wood, &sleeve, &[r, r * 1.05, r * 1.1], look.stem * 0.85, look.stem * 0.95, 7, 0, true);
        return out;
    }
    let radii: Vec<f32> = (0..=steps).map(|i| radius(i as f32 / steps as f32)).collect();
    add_tube(&mut out.wood, &pts, &radii, look.stem * 0.85, look.stem * 1.1, 6, 0, true);
    let f = &look.recipe.foliage;
    let az = rng.range(0.0, TAU);
    for (k, &joint) in JOINTS.iter().enumerate() {
        let (p, d) = along(&pts, joint);
        let r = radius(joint);
        let knot = [-0.004, -0.0012, 0.0012, 0.004].map(|h| p + d * h);
        add_tube(&mut out.wood, &knot, &[r * 0.98, r * 1.42, r * 1.36, r * 0.98], look.stem * 0.6, look.stem * 0.7, 7, 0, false);
        let top = JOINTS.get(k + 1).copied().unwrap_or(LAST_SHEATH) - 0.03;
        let sheath = [p + d * 0.002, along(&pts, (joint + top) * 0.5).0, along(&pts, top).0];
        let (below, above) = (look.leaf.lerp(look.stem, 0.6), look.leaf.lerp(look.stem, 0.3));
        add_tube(&mut out.wood, &sheath, &[r * 1.30, r * 1.35, r * 1.2], below, above, 7, 0, true);
        // The lowest blade of a ripe straw has gone.
        if k == 0 && look.dry > 0.0 {
            continue;
        }
        let long = f.leaf_length * [0.8, 1.05, 1.0, 0.75][k] * rng.range(0.8, 1.1) * look.grown;
        let size = Vec2::new(f.leaf_width * (1.0 - 0.4 * look.dry), long);
        let rise = 1.05 - 0.35 * look.dry + rng.range(-0.15, 0.15);
        let bend = rng.range(0.9, 1.9) + 1.2 * look.dry;
        let color = look.leaf * rng.range(0.85, 1.15);
        blade(&mut out.foliage, look, sheath[2] - d * 0.001, az + k as f32 * PI + rng.range(-0.4, 0.4), rise, bend, size, color, rng);
    }
    flowers::along_stem(look, &pts, tall, &mut out, rng);
    out.stem = Some(Stem { line: pts, radius: radii, ..Default::default() });
    out
}

pub(crate) fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Value at `t` on straight lines through `keys`, whose first numbers rise.
pub(crate) fn profile(keys: &[(f32, f32)], t: f32) -> f32 {
    for w in keys.windows(2) {
        if t <= w[1].0 {
            return w[0].1 + (w[1].1 - w[0].1) * ((t - w[0].0) / (w[1].0 - w[0].0)).max(0.0);
        }
    }
    keys[keys.len() - 1].1
}

/// A sheet through a grid of points, its upper side toward `up`. Cells that shrink to nothing are left out.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sheet(
    m: &mut MeshData,
    rows: usize,
    cols: usize,
    up: Vec3,
    mat: u8,
    point: impl Fn(usize, usize) -> (Vec3, Vec2),
    color: impl Fn(usize, usize) -> Vec3,
    wind: impl Fn(usize) -> f32,
) {
    let (v0, i0) = (m.positions.len(), m.indices.len());
    for i in 0..rows {
        for j in 0..cols {
            let (p, uv) = point(i, j);
            m.positions.push(p);
            m.normals.push(Vec3::ZERO);
            m.uvs.push(uv);
            m.colors.push(color(i, j));
            m.wind_weights.push(wind(i));
            m.mat_ids.push(mat);
        }
    }
    let mut tris: Vec<[usize; 3]> = Vec::with_capacity(rows * cols * 2);
    let mut facing = 0.0;
    for i in 0..rows - 1 {
        for j in 0..cols - 1 {
            let a = v0 + i * cols + j;
            for t in [[a, a + 1, a + cols + 1], [a, a + cols + 1, a + cols]] {
                let [p, q, r] = t.map(|k| m.positions[k]);
                let n = (q - p).cross(r - p);
                if n.length_squared() > 1e-16 {
                    facing += n.dot(up);
                    tris.push(t);
                }
            }
        }
    }
    for [a, b, c] in tris {
        let t = if facing < 0.0 { [a, c, b] } else { [a, b, c] };
        m.indices.extend(t.map(|k| k as u32));
    }
    smooth_normals(m, v0, i0);
}

/// A small solid that stands on `at` and closes in a tip. Its foot is open and hidden in what carries it.
pub(crate) struct Spire {
    pub(crate) at: Vec3,
    pub(crate) up: Vec3,
    pub(crate) across: Vec3,
    /// Thickness at right angles to `across`, relative to the width.
    pub(crate) flat: f32,
    pub(crate) sides: usize,
    pub(crate) mat: u8,
}

impl Spire {
    /// `rows` holds radii and heights from the foot up; the last is the tip. `color` takes the row.
    pub(crate) fn build(&self, m: &mut MeshData, rows: &[(f32, f32)], color: impl Fn(usize) -> Vec3, wind: f32) {
        let up = self.up.normalize_or(Vec3::Y);
        let x = (self.across - up * self.across.dot(up)).normalize_or(up.any_orthonormal_vector());
        let z = up.cross(x) * self.flat;
        let (v0, i0, sides, last) = (m.positions.len(), m.indices.len(), self.sides, rows.len() - 1);
        // Every one shows another piece of the picture.
        let shift = Vec2::new((self.at.x * 91.7).fract(), (self.at.z * 57.3 + self.at.y * 33.1).fract());
        let mut push = |p: Vec3, i: usize, u: f32| {
            m.positions.push(p);
            m.normals.push(Vec3::ZERO);
            m.uvs.push(shift + Vec2::new(u * 0.4, i as f32 / last as f32 * 0.4));
            m.colors.push(color(i));
            m.wind_weights.push(wind);
            m.mat_ids.push(self.mat);
        };
        for (i, &(r, h)) in rows[..last].iter().enumerate() {
            for k in 0..sides {
                let a = k as f32 * TAU / sides as f32;
                push(self.at + up * h + (x * a.cos() + z * a.sin()) * r, i, k as f32 / sides as f32);
            }
        }
        push(self.at + up * rows[last].1, last, 0.5);
        let at = |i: usize, k: usize| (v0 + i * sides + k % sides) as u32;
        let tip = (v0 + last * sides) as u32;
        for k in 0..sides {
            for i in 0..last - 1 {
                m.indices.extend([at(i, k), at(i, k + 1), at(i + 1, k), at(i, k + 1), at(i + 1, k + 1), at(i + 1, k)]);
            }
            m.indices.extend([at(last - 1, k), at(last - 1, k + 1), tip]);
        }
        smooth_normals(m, v0, i0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bristles_are_closed() {
        let mut m = MeshData::default();
        bristles(&mut m, &[Vec3::ZERO, Vec3::Y * 0.1], &[0.01, 0.01], 4.0, Vec3::ONE, &mut LineageRng::new(1));
        let mut edges = std::collections::HashMap::new();
        for t in m.indices.as_chunks::<3>().0 {
            for k in 0..3 {
                *edges.entry((t[k], t[(k + 1) % 3])).or_insert(0) += 1;
            }
        }
        assert!(edges.len() > 100 && edges.iter().all(|(e, n)| *n == 1 && edges.contains_key(&(e.1, e.0))));
    }

    #[test]
    fn herbs_are_whole_in_every_season_and_at_every_age() {
        for text in [
            include_str!("../../../recipes/sunflower.toml"),
            include_str!("../../../recipes/lavender.toml"),
            include_str!("../../../recipes/wheat_clump.toml"),
        ] {
            let recipe = SpeciesRecipe::from_toml(text).unwrap();
            assert!(recipe.herb.is_some(), "{} has no [herb]", recipe.id);
            for season in Season::ALL {
                for age in [0.25, 0.6, 1.0, 1.4] {
                    let (graph, body, parts) = build(&recipe.individual(3), 3, age, season, false);
                    let what = format!("{} {season:?} at age {age}", recipe.id);
                    assert!(!graph.organs.is_empty() && graph.bounds_max.y > 0.04, "{what} is empty");
                    let meshes = parts.iter().flat_map(|p| [&p.wood, &p.foliage, &p.accent]).chain([&body]);
                    let mut triangles = 0;
                    for m in meshes {
                        assert!(m.positions.iter().all(|p| p.is_finite()), "{what} has a broken point");
                        triangles += m.triangle_count();
                        for t in m.indices.as_chunks::<3>().0 {
                            let [a, b, c] = t.map(|i| m.positions[i as usize]);
                            let n = t.iter().map(|&i| m.normals[i as usize]).sum::<Vec3>();
                            let face = (b - a).cross(c - a);
                            assert!(face.length() == 0.0 || face.normalize().dot(n) > -0.5, "{what} has a triangle turned over");
                        }
                    }
                    assert!((50..200_000).contains(&triangles), "{what} has {triangles} triangles");
                }
            }
        }
    }
}
