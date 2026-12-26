//! Shrubs: several stems that fork toward leafy shoots, in a mound of heaps or clipped to a box.
//!
//! The shoots are set out over the crown's surface first. The wood then grows to them from the inside, a fork at a time, so every
//! shoot ends a branch and the inside stays bare.

mod bears;
mod canes;
mod leaves;

use crate::bark_mesh::compute_rmf_frames;
use crate::families::add_tube;
use crate::leaf_mesh::{add_petiole, transform_mesh};
use crate::leaf_outline::{blade, facing};
use crate::parts::{Plant, seat, shell, smooth_normals, uncross, unfold, withered};
use crate::prototypes::leaf_tint;
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use sylva_core::{
    BearPlace, ClippedRow, EditOp, FlowerForm, FlowerStage, LeafOrder, LeafOutline, LineageRng, MeshData, PlantGraph, ProtoId, PrototypeMesh,
    Season, ShrubBears, ShrubFlowers, ShrubHabit, ShrubParams, SpeciesRecipe,
};

const GOLDEN: f32 = 2.399_963;

/// Where a leafy shoot stands.
struct Shoot {
    at: Vec3,
    dir: Vec3,
    /// Takes one of the special parts: a flowering shoot, or the longer growth on top of a hedge.
    special: bool,
    size: f32,
}

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let usual = ShrubParams::default();
    let form = recipe.shrub.as_ref().unwrap_or(&usual);
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0x5B0B);
    let kit = Kit::new(recipe, form, season, draft);
    let g = &recipe.growth;
    let grown = 0.35 + 0.65 * age;
    let height = g.height * grown;
    let spacing = form.spacing * if draft { 1.35 } else { 1.0 };

    let stems = |rng: &mut LineageRng| (form.stems * (0.5 + 0.5 * age.min(1.2)) * rng.range(0.8, 1.2)).round().max(1.0) as usize;
    let thick = (g.trunk_radius * grown.powf(1.3)).max(form.shoot_radius * 1.5);
    let old = Vec3::from_array(recipe.bark.base_color);
    let bark = Bark { old, young: kit.wood, thin: form.shoot_radius, shreds: form.shreds, old_wood: form.old_wood, height, draft };
    // Flat stems, which are drawn as ribbons.
    let flat = |c: &canes::Cane| form.canes.ribbon[0] > 1.0 && c.path[0].1 > form.shoot_radius * 2.5;
    let mut canes = Vec::new();
    let (mut shoots, feet) = match (&form.clipped, form.habit) {
        (Some(row), _) => {
            let cuts = recipe.edits.iter().filter_map(|e| match e {
                EditOp::PrunePlane { t, .. } => Some(*t),
                _ => None,
            });
            let cut = cuts.fold(1.0f32, f32::min);
            clipped(recipe, row, height * cut, g.crown_radius * grown.min(1.0), spacing, age, &mut rng)
        }
        (None, ShrubHabit::Mound) => {
            let flowers = kit.flowers.map(|f| f.0);
            (mound(recipe, form, flowers, height, g.crown_radius * grown, spacing, age, &mut rng), vec![0.0])
        }
        (None, ShrubHabit::Patch) => (canes::patch(form, g.crown_radius * grown, height / recipe.foliage.twig_length, &mut rng), vec![0.0]),
        (None, ShrubHabit::Canes) => {
            let reach = if form.spacing > 0.0 { recipe.foliage.twig_length * if form.canes.trail { 1.0 } else { 0.5 } } else { 0.0 };
            let count = stems(&mut rng);
            canes = canes::canes(form, height, g.crown_radius * grown, reach, thick, draft, count, &mut rng);
            for cane in canes.iter_mut().filter(|c| flat(c)) {
                cane.path = canes::smooth(&cane.path);
            }
            let tips = !kit.bears.iter().any(|b| b.place == BearPlace::Canes);
            (canes::dress(form, &canes, tips, form.spray.per_node, &mut rng), vec![0.0])
        }
    };
    // Which of the outer shoots carry the season's flowers and fruit.
    let share = kit.on_shoots().map(|b| b.share).fold(0.0, f32::max) * ((age - 0.3) / 0.5).clamp(0.0, 1.0);
    if !kit.bears.is_empty() {
        let outer = form.habit != ShrubHabit::Mound;
        for s in &mut shoots {
            s.special = rng.chance(share) && (outer || s.at.y > height * 0.12);
        }
    }
    if form.habit == ShrubHabit::Canes {
        for cane in &canes {
            let from = plant.body.positions.len();
            if flat(cane) {
                bark.ribbon(&mut plant.body, &cane.path, form.canes.ribbon[0], form.canes.ribbon[1], &mut rng);
            } else {
                bark.limb(&mut plant.body, &cane.path, &mut rng);
            }
            if form.canes.prickles[0] > 0.0 {
                let [long, gap] = form.canes.prickles;
                bark.prickles(&mut plant.body, &cane.path, long, gap, Vec3::from_array(form.canes.prickle_color), &mut rng);
            }
            if form.canes.rings > 0.0 && !draft {
                canes::rings(&mut plant.body, &cane.path, form.canes.rings, &mut rng);
            }
            plant.cane(cane.path.iter().copied(), from);
        }
        for cane in canes.iter().filter(|_| form.canes.roots[0] > 0.0) {
            canes::roots(&mut plant.body, &cane.path, form.canes.roots, &mut rng);
        }
        // A heap of leaves round the foot, those outside leaning out.
        for i in 0..(form.canes.skirt as f32 * grown).round() as usize {
            let q = (i as f32 + 0.5) / form.canes.skirt as f32;
            let a = i as f32 * GOLDEN + rng.range(-0.2, 0.2);
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            let lean = 0.10 + 0.85 * q;
            let at = out * (form.base * (0.4 + 0.8 * q)) - Vec3::Y * 0.003;
            shoots.push(Shoot { at, dir: Vec3::Y * lean.cos() + out * lean.sin(), special: false, size: rng.range(0.85, 1.05) });
        }
    } else {
        let stems = stems(&mut rng);
        for path in branches(&shoots, &feet, stems, thick, form, g.gnarl, &mut rng) {
            let from = plant.body.positions.len();
            bark.limb(&mut plant.body, &path, &mut rng);
            // A clipped hedge is so dense that it stands as one block.
            if form.clipped.is_none() {
                plant.cane(path, from);
            }
        }
    }

    let mut set = |name: &str, count: u32, salt: u64, special: bool| -> Vec<(ProtoId, Vec<(usize, Vec3)>)> {
        let count = if draft { 1 } else { count };
        (0..count)
            .map(|k| {
                let mut r = plant.lineage.child(k, salt).rng(1);
                let part = kit.twig(special, k, count, &mut r);
                (plant.part(name, part.wood, part.foliage, part.accent), part.hooks)
            })
            .collect()
    };
    let stalked = form.leaves == LeafOrder::Stalked;
    let plain = set("Shoot", if stalked { 6 } else { 3 }, 0x5B01, false);
    let special = match (form.clipped.is_some(), kit.flowers.is_some() || share > 0.0) {
        (true, _) => set("TopShoot", 2, 0x5B02, true),
        (_, true) => set("FloweringShoot", 2, 0x5B03, true),
        _ => plain.clone(),
    };
    // Heads that hang from shoots, sit on canes or lie on the ground are parts of their own, so that down is down.
    let alone: Vec<Vec<(ProtoId, f32)>> = kit.bears.iter().enumerate().map(|(i, b)| {
        let n = if b.hang || matches!(b.place, BearPlace::Canes | BearPlace::Ground) { if draft { 1 } else { 3 } } else { 0 };
        (0..n).map(|k| {
            let mut r = plant.lineage.child(k, 0x5B10 + i as u64).rng(1);
            let mut t = Twig::default();
            let way = if b.hang || b.place == BearPlace::Ground { -Vec3::Y } else { Vec3::Y };
            kit.head(b, &mut t, Vec3::ZERO, way, &mut r);
            let low = [&t.wood, &t.foliage, &t.accent].iter().flat_map(|m| &m.positions).map(|p| p.y).fold(0.0, f32::min);
            (plant.part("Head", t.wood, t.foliage, t.accent), low)
        }).collect()
    }).collect();
    // Shoots of a clipped face all lean to the sky, and so do flat sprays and stalked leaves; others stand any way round.
    let level = form.leaves == LeafOrder::Spray && form.spray.flat > 0.5;
    let (spin, size) = if form.clipped.is_some() { (0.25, 0.06) } else if level || stalked { (0.4, 0.14) } else { (PI, 0.14) };
    for (i, s) in shoots.iter().enumerate() {
        let parts = if s.special { &special } else { &plain };
        let (part, hooks) = &parts[rng.range_u32(0, parts.len() as u32 - 1) as usize];
        let turn = aim(s.dir) * Quat::from_rotation_y(rng.range(-spin, spin));
        let scale = rng.range(1.0 - size, 1.0 + size) * s.size;
        plant.place(*part, s.at, turn, scale, rng.range(-0.7, 0.7), rng.range(0.0, TAU));
        for (b, at) in hooks {
            let own = &alone[*b];
            let yaw = Quat::from_rotation_y(rng.range(-PI, PI));
            plant.place(own[i % own.len()].0, s.at + turn * (*at * scale), yaw, rng.range(0.88, 1.08), rng.range(-0.5, 0.5), rng.range(0.0, TAU));
            plant.borne(Some(s.at));
        }
    }
    for (b, own) in kit.bears.iter().zip(&alone) {
        for cane in canes.iter().filter(|_| matches!(b.place, BearPlace::Canes | BearPlace::Ground)) {
            if !rng.chance(b.share * ((age - 0.3) / 0.5).clamp(0.0, 1.0)) {
                continue;
            }
            let pts = cane.points();
            let (part, low) = own[rng.range_u32(0, own.len() as u32 - 1) as usize];
            let yaw = Quat::from_rotation_y(rng.range(-PI, PI));
            let size = rng.range(0.85, 1.12);
            let (at, turn) = if b.place == BearPlace::Ground {
                let (p, d) = seat(&pts, rng.range(0.35, 0.9));
                let beside = d.cross(Vec3::Y).normalize_or(Vec3::X) * (b.width * 0.35 * if rng.chance(0.5) { 1.0 } else { -1.0 });
                ((p + beside).with_y(-low * size - 0.001), yaw)
            } else {
                let (p, d) = seat(&pts, 1.0);
                (p, if b.hang { yaw } else { aim(d) * yaw })
            };
            plant.place(part, at, turn, size, rng.range(-0.5, 0.5), rng.range(0.0, TAU));
            plant.borne((b.place != BearPlace::Ground).then_some(at));
        }
    }
    plant.finish(thick)
}

/// Leafy and flowering shoots for a climber, `count` of them. They leave its stem along `+Z`, a little upward.
pub(crate) fn side_shoots(plant: &mut Plant, recipe: &SpeciesRecipe, form: &ShrubParams, season: Season, draft: bool, count: u32) -> Vec<ProtoId> {
    let kit = Kit::new(recipe, form, season, draft);
    let share = kit.on_shoots().map(|b| b.share).fold(0.0, f32::max);
    (0..count)
        .map(|k| {
            let mut rng = plant.lineage.child(k, 0x5B20).rng(1);
            let mut t = kit.twig((k as f32 + 0.5) / (count as f32) < share, 0, 1, &mut rng);
            // From `+Y` with the sky at `+Z` to `+Z` with the sky at `+Y`.
            let turn = Quat::from_rotation_x(-rng.range(0.1, 0.9)) * Quat::from_mat3(&Mat3::from_cols(-Vec3::X, Vec3::Z, Vec3::Y));
            for m in [&mut t.wood, &mut t.foliage, &mut t.accent] {
                transform_mesh(m, Mat4::from_quat(turn));
            }
            // Its shoots stand upright on the climber, so that heads which hang can be part of them.
            for (b, at) in std::mem::take(&mut t.hooks) {
                let mut own = Twig::default();
                kit.head(kit.bears[b], &mut own, turn * at, -Vec3::Y, &mut rng);
                t.wood.append(&own.wood);
                t.foliage.append(&own.foliage);
                t.accent.append(&own.accent);
            }
            plant.part("LeafyShoot", t.wood, t.foliage, t.accent)
        })
        .collect()
}

/// Turns `+Y` along `dir` and keeps `+Z` toward the sky.
fn aim(dir: Vec3) -> Quat {
    let y = dir.normalize_or(Vec3::Y);
    let z = (Vec3::Y - y * y.y).try_normalize().unwrap_or(Vec3::Z);
    Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z))
}

/// Unit vector square to `axis`, `a` radians round it.
fn around(axis: Vec3, a: f32) -> Vec3 {
    let x = axis.any_orthonormal_vector();
    x * a.cos() + axis.cross(x) * a.sin()
}

/// `dir`, or where it turns away from `ahead` the nearest direction that still makes `least` headway. Wood that sets out or arrives
/// against its own way makes a hook.
fn onward(dir: Vec3, ahead: Vec3, least: f32) -> Vec3 {
    if dir.dot(ahead) >= least {
        return dir;
    }
    let side = (dir - ahead * dir.dot(ahead)).normalize_or(ahead.any_orthonormal_vector());
    ahead * least + side * (1.0 - least * least).sqrt()
}

/// A smooth curve that leaves `from` along `out` and arrives at `to` along `into`.
fn bow(from: Vec3, out: Vec3, to: Vec3, into: Vec3, steps: usize) -> Vec<Vec3> {
    let pull = from.distance(to) * 0.35;
    let (a, b) = (from + out * pull, to - into * pull);
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let s = 1.0 - t;
            from * (s * s * s) + a * (3.0 * s * s * t) + b * (3.0 * s * t * t) + to * (t * t * t)
        })
        .collect()
}

// ------------------------------------------------------------------------------------------------- where the shoots stand

/// Heaps of foliage piled into a mound, its shoots evenly spread over their open surface.
#[allow(clippy::too_many_arguments)]
fn mound(
    recipe: &SpeciesRecipe,
    form: &ShrubParams,
    flowers: Option<&ShrubFlowers>,
    height: f32,
    radius: f32,
    spacing: f32,
    age: f32,
    rng: &mut LineageRng,
) -> Vec<Shoot> {
    let reach = recipe.foliage.twig_length;
    let (top, wide) = ((height - reach).max(reach), (radius - reach * 0.8).max(reach * 0.5));
    let low = (height * recipe.growth.crown_base).clamp(0.04, top * 0.8);
    let belt = low + (top - low) * 0.30;
    // Young plants are single dense domes; with age the heaps drift apart.
    let apart = (form.apart * age).min(1.0);
    let uneven = 0.35 * form.uneven * (0.4 + 0.6 * age.min(1.3));
    let core = wide * (1.0 - 0.5 * form.cone);
    let mut heaps = vec![(Vec3::Y * belt, Vec3::new(core, top - belt, core) * (0.92 - 0.5 * apart), 0.5)];
    let n = (form.heaps as f32 * (0.4 + 0.6 * age)).max(4.0) as usize;
    for i in 0..n {
        let y = 1.0 - 1.45 * (i as f32 + 0.5) / n as f32;
        let a = i as f32 * GOLDEN + rng.range(-0.35, 0.35);
        let size = wide.min(top * 0.6) * rng.range(0.24, 0.42) * (1.0 - 0.3 * apart);
        let tall = (size * form.tall).min((top - low) * 0.45);
        // The mound is widest from its belt down to the ground.
        let flank = if y > 0.0 { (1.0 - y * y).powf(0.45) * (1.0 - form.cone) + (1.0 - y).powf(0.9) * form.cone } else { 1.0 };
        let size = size * (1.0 - 0.45 * form.cone * y.max(0.0));
        let out = flank * (wide - size) * rng.range(1.0 - uneven, 1.0);
        let up = if y > 0.0 { y * (top - belt - tall) } else { y / 0.45 * (belt - low - tall * 0.5) };
        let short = if i > 0 && y > 0.1 { rng.range(1.0 - uneven, 1.0) } else { 1.0 };
        let at = Vec3::new(a.cos() * out, low + (belt + up - low) * short, a.sin() * out);
        // Some heaps flower far more than others.
        heaps.push((at, Vec3::new(size, tall, size), rng.range(0.2, 1.8)));
    }

    let mut shoots: Vec<Shoot> = Vec::new();
    for (h, (centre, size, bloom)) in heaps.iter().enumerate() {
        let area = 4.0 * PI * (size.x * size.y * size.z).powf(2.0 / 3.0);
        for _ in 0..(area / (spacing * spacing) * 4.0) as usize {
            let u = rng.unit_vec3();
            let inner = rng.chance(form.inside);
            let at = *centre + u * *size * if inner { rng.range(0.45, 0.85) } else { 1.0 };
            let normal = (u / *size).normalize_or(Vec3::Y);
            let covered = |(k, (c, s, _)): (usize, &(Vec3, Vec3, f32))| k != h && ((at - *c) / *s).length_squared() < 0.88;
            if at.y < low || (!inner && (normal.y < -0.35 || heaps.iter().enumerate().any(covered))) {
                continue;
            }
            if shoots.iter().any(|s| s.at.distance_squared(at) < spacing * spacing) {
                continue;
            }
            let out = at.with_y(0.0).normalize_or_zero();
            let mut dir = normal * (1.0 - form.upright) + Vec3::Y * form.upright + out * 0.2 + rng.unit_vec3() * 0.18;
            let share = flowers.map_or(0.0, |f| f.share * bloom * ((age - 0.3) / 0.5).clamp(0.0, 1.0));
            let special = !inner && at.y > height * 0.25 && rng.chance(share);
            if special && flowers.is_some_and(|f| f.form == FlowerForm::Panicle) {
                dir = dir.normalize_or(Vec3::Y) + Vec3::Y * 1.3;
            }
            shoots.push(Shoot { at, dir: dir.normalize_or(Vec3::Y), special, size: 1.0 });
        }
    }
    shoots
}

/// Shoots just behind the faces of a clipped box, and where along the row its plants stand.
fn clipped(
    recipe: &SpeciesRecipe,
    row: &ClippedRow,
    height: f32,
    half: f32,
    spacing: f32,
    age: f32,
    rng: &mut LineageRng,
) -> (Vec<Shoot>, Vec<f32>) {
    let deep = recipe.foliage.twig_length;
    let half = half.max(deep * 1.2);
    let plants = (row.length * row.plants_per_metre).round().max(1.0);
    let apart = row.length / plants;
    let feet: Vec<f32> = (0..plants as usize).map(|i| (i as f32 + 0.5) * apart - row.length * 0.5).collect();
    // Young plants have not closed up into one hedge yet.
    let blocks: Vec<(f32, f32)> = if age >= 0.6 {
        vec![(0.0, row.length * 0.5)]
    } else {
        feet.iter().map(|x| (*x, (apart * 0.5 * (age / 0.6)).max(deep * 1.2))).collect()
    };
    let (p1, p2, p3) = (rng.range(0.0, TAU), rng.range(0.0, TAU), rng.range(0.0, TAU));
    // The older the hedge, the wavier its faces.
    let wave = 0.004 + 0.005 * age;
    let ground = 0.02;
    let mut shoots = Vec::new();
    let mut face = |corner: Vec3, a: Vec3, b: Vec3, normal: Vec3| {
        let (na, nb) = ((a.length() / spacing).round().max(1.0), (b.length() / spacing).round().max(1.0));
        for i in 0..na as usize {
            for j in 0..nb as usize {
                let mut place = |k: usize, n: f32| {
                    let edge = k == 0 || k + 1 == n as usize;
                    (k as f32 + 0.5 + if edge { 0.0 } else { rng.range(-0.3, 0.3) }) / n
                };
                let q = corner + a * place(i, na) + b * place(j, nb);
                let bulge = wave * ((q.x * 5.0 + p1).sin() + (q.y * 6.0 + p2).sin() + (q.z * 7.0 + q.x * 3.0 + p3).sin());
                let at = q + normal * (bulge + rng.range(-0.005, 0.005) - deep);
                shoots.push(Shoot { at, dir: (normal + rng.unit_vec3() * 0.06).normalize(), special: normal.y > 0.5, size: 1.0 });
            }
        }
    };
    for (x, long) in blocks {
        let (a, up, deep) = (Vec3::X * (2.0 * long), Vec3::Y * (height - ground), Vec3::Z * (2.0 * half));
        let foot = Vec3::new(x - long, ground, -half);
        face(foot + deep, a, up, Vec3::Z);
        face(foot, a, up, -Vec3::Z);
        face(foot + a, deep, up, Vec3::X);
        face(foot, deep, up, -Vec3::X);
        face(foot + up, a, deep, Vec3::Y);
    }
    (shoots, feet)
}

// ------------------------------------------------------------------------------------------------- the wood that carries them

/// A limb's points and its radius at each.
type Path = Vec<(Vec3, f32)>;

struct Wood<'a> {
    limbs: Vec<Path>,
    rng: &'a mut LineageRng,
    /// Radius of wood that feeds `n` shoots: `thin * n^power`, at most `thick`.
    thin: f32,
    power: f32,
    thick: f32,
    gnarl: f32,
    fork: f32,
}

fn branches(shoots: &[Shoot], feet: &[f32], stems: usize, thick: f32, form: &ShrubParams, gnarl: f32, rng: &mut LineageRng) -> Vec<Path> {
    let mut plants: Vec<Vec<&Shoot>> = feet.iter().map(|_| Vec::new()).collect();
    for s in shoots {
        let x = s.at.x + rng.range(-0.03, 0.03);
        let near = (0..feet.len()).min_by(|&a, &b| (feet[a] - x).abs().total_cmp(&(feet[b] - x).abs())).unwrap_or(0);
        plants[near].push(s);
    }
    // Each stem feeds the shoots on its own side.
    let mut groups: Vec<(Vec3, Vec<&Shoot>)> = Vec::new();
    for (x, mut own) in feet.iter().zip(plants) {
        let foot = Vec3::X * *x;
        let from = rng.range(0.0, TAU);
        let side = |s: &Shoot| ((s.at.z).atan2(s.at.x - x) - from).rem_euclid(TAU);
        own.sort_by(|a, b| side(a).total_cmp(&side(b)));
        let mut taken = 0;
        for k in 1..=stems {
            let share = if k == stems { 1.0 } else { (k as f32 + rng.range(-0.25, 0.25)) / stems as f32 };
            let to = ((own.len() as f32 * share) as usize).clamp(taken, own.len());
            if to > taken {
                groups.push((foot, own[taken..to].to_vec()));
            }
            taken = to;
        }
    }
    let most = groups.iter().map(|g| g.1.len()).max().unwrap_or(1).max(2);
    let power = (thick / form.shoot_radius).ln() / (most as f32).ln();
    let mut wood = Wood { limbs: Vec::new(), rng, thin: form.shoot_radius, power, thick, gnarl, fork: form.fork };
    for (foot, mut own) in groups {
        let out = (middle(&own) - foot).with_y(0.0).normalize_or_zero();
        let at = foot + out * (form.base * wood.rng.range(0.5, 1.1));
        let r = wood.radius(own.len());
        // Stems of plants that lie on the ground barely rise from it.
        let rise = (0.03 + r).min(middle(&own).y * 0.5 + r);
        let path = vec![
            (at - Vec3::Y * 0.05, r * 1.5),
            (at + Vec3::Y * (0.004f32).min(rise * 0.3), r * 1.3),
            (at + Vec3::Y * rise + out * 0.008, r * 1.05),
        ];
        wood.grow(path, (Vec3::Y + out * 0.35).normalize(), &mut own);
    }
    wood.limbs
}

fn middle(shoots: &[&Shoot]) -> Vec3 {
    shoots.iter().map(|s| s.at).sum::<Vec3>() / shoots.len().max(1) as f32
}

impl Wood<'_> {
    fn radius(&self, shoots: usize) -> f32 {
        (self.thin * (shoots as f32).powf(self.power)).min(self.thick)
    }

    /// Carries the limb on to where its shoots part, then splits them in two: the larger half stays with it.
    fn grow(&mut self, mut path: Path, mut dir: Vec3, shoots: &mut [&Shoot]) {
        let r = self.radius(shoots.len());
        if let [only] = shoots {
            self.extend(&mut path, dir, only.at, only.dir, r);
            self.limbs.push(path);
            return;
        }
        let far = |from: Vec3| {
            let away = |p: &Vec3| p.distance_squared(from);
            shoots.iter().map(|s| s.at).max_by(|a, b| away(a).total_cmp(&away(b))).unwrap_or(from)
        };
        let centre = middle(shoots);
        let end = far(centre);
        let other = far(end);
        let (axis, spread) = ((end - other).normalize_or(Vec3::X), end.distance(other));
        let way = centre - path[path.len() - 1].0;
        let (from, ahead) = (path[path.len() - 1].0, way.normalize_or(Vec3::Y));
        // It parts before it has passed any of them, or that one's wood would have to double back.
        let clear = |s: &&Shoot| {
            let to = s.at - from;
            to.dot(ahead) - (to - ahead * to.dot(ahead)).length() * 0.4
        };
        let run = (way.length() - (way.length() * 0.72).min(spread * self.fork)).min(shoots.iter().map(clear).fold(f32::INFINITY, f32::min));
        if run > r * 4.0 {
            let goal = from + ahead * run;
            dir = self.extend(&mut path, dir, goal, (ahead + Vec3::Y * 0.25).normalize_or(Vec3::Y), r);
        }
        shoots.sort_by(|a, b| a.at.dot(axis).total_cmp(&b.at.dot(axis)));
        let n = shoots.len();
        let half = ((n as f32 * self.rng.range(0.34, 0.66)).round() as usize).clamp(1, n - 1);
        let (a, b) = shoots.split_at_mut(half);
        let (main, side) = if a.len() >= b.len() { (a, b) } else { (b, a) };
        let start = (path[path.len() - 1].0, self.radius(side.len()));
        self.grow(vec![start], dir, side);
        // Where the larger half turns back too, the limb ends in a fork.
        if path.len() > 1 && (middle(main) - start.0).normalize_or(dir).dot(dir) < 0.15 {
            let r = self.radius(main.len());
            self.limbs.push(std::mem::replace(&mut path, vec![(start.0, r)]));
        }
        self.grow(path, dir, main);
    }

    /// Adds a crooked stretch that ends at `goal` heading `into`. Returns its last direction.
    fn extend(&mut self, path: &mut Path, dir: Vec3, goal: Vec3, into: Vec3, r: f32) -> Vec3 {
        let (from, r0) = path[path.len() - 1];
        let len = from.distance(goal);
        if len < 0.002 {
            return dir;
        }
        let ahead = (goal - from) / len;
        let steps = ((len / (r * 5.0).max(0.035)) as usize).clamp(2, 9);
        // A short thick piece has no room to turn.
        let least = (1.0 - len / (r.max(r0) * 12.0)).max(0.3);
        let curve = bow(from, onward((dir * 0.55 + ahead * 0.45).normalize_or(ahead), ahead, least), goal, onward(into, ahead, least), steps);
        let sway = self.gnarl * len * 0.11;
        let (a, b) = (self.rng.unit_vec3() * sway, self.rng.unit_vec3() * (sway * 0.7));
        for (i, p) in curve.iter().enumerate().skip(1) {
            let t = i as f32 / steps as f32;
            let off = if i < steps { a * (PI * t).sin() + b * (TAU * t).sin() } else { Vec3::ZERO };
            let mut p = *p + off - ahead * off.dot(ahead);
            // Low limbs lie on the ground, not in it. The last point is where the shoot stands.
            if i < steps {
                p.y = p.y.max(r * 0.8);
            }
            path.push((p, r0 + (r - r0) * (t * 2.5).min(1.0)));
        }
        let n = path.len();
        (path[n - 1].0 - path[n - 2].0).normalize_or(ahead)
    }
}

/// Takes the folds out of a stem that bends more tightly than it is thick.
fn settle(loops: &mut [Vec3], middle: &[Vec3], ends: [Vec3; 2]) {
    uncross(loops, middle);
    let sides = loops.len() / middle.len();
    let core: Vec<Vec3> = loops.iter().enumerate().map(|(j, p)| middle[j / sides].lerp(*p, 0.04)).collect();
    unfold(loops, &core, sides, ends, [0.85, 0.3]);
}

struct Bark {
    old: Vec3,
    young: Vec3,
    thin: f32,
    shreds: f32,
    old_wood: f32,
    height: f32,
    draft: bool,
}

impl Bark {
    fn limb(&self, m: &mut MeshData, path: &[(Vec3, f32)], rng: &mut LineageRng) {
        if path.len() < 2 {
            return;
        }
        let pts: Vec<Vec3> = path.iter().map(|p| p.0).collect();
        let frames = compute_rmf_frames(&pts, Vec3::Z);
        let mut run = vec![0.0f32];
        for w in pts.windows(2) {
            run.push(run[run.len() - 1] + w[0].distance(w[1]));
        }
        let (last, thick) = (pts.len() - 1, path[0].1);
        let sides: usize = match thick {
            _ if self.draft => 5,
            r if r > 0.012 => 12,
            r if r > 0.005 => 7,
            _ => 5,
        };
        // Old stringy stems are ropes of twisted ridges.
        let ridge = if thick > 0.008 && sides > 5 { 0.16 * self.shreds } else { 0.0 };
        let (p1, p2, shift) = (rng.range(0.0, TAU), rng.range(0.0, TAU), rng.next_f32());
        let groove = |i: usize, k: usize| {
            let a = k as f32 / sides as f32 * TAU;
            (a * 3.0 + p1 + run[i] * 5.0).sin() + 0.6 * (a * 5.0 + p2 - run[i] * 8.0).sin()
        };
        let point = |i: usize, k: usize| {
            // Each has its own turn, so that one which goes on from the end of another does not share its last loop.
            let (a, (_, u, v)) = ((k as f32 + p1 / TAU) / sides as f32 * TAU, frames[i]);
            pts[i] + (u * a.cos() + v * a.sin()) * (path[i].1 * (1.0 + ridge * groove(i, k)))
        };
        let mut loops: Vec<Vec3> = (0..pts.len() * sides).map(|j| point(j / sides, j % sides)).collect();
        let color = |i: usize, k: usize| {
            let old = ((path[i].1 / self.thin - 1.0) / (self.old_wood - 1.0).max(0.1)).clamp(0.0, 1.0);
            self.young.lerp(self.old, old) * (1.0 + 1.2 * ridge * groove(i, k))
        };
        let ends = [pts[0] - frames[0].0 * (path[0].1 * 0.4), pts[last] + frames[last].0 * (path[last].1 * 0.6)];
        settle(&mut loops, &pts, ends);
        let uv = |i: usize, k: usize| Vec2::new(k as f32 / sides as f32, shift + run[i] * 3.0);
        shell(m, pts.len(), sides, ends, 0, |i, k| loops[i * sides + k], color, uv, |i| 0.05 + 0.3 * (pts[i].y / self.height).clamp(0.0, 1.0));
        if self.shreds > 0.0 && thick > 0.007 && !self.draft {
            self.strips(m, path, &pts, run[last], rng);
        }
    }

    /// Long flat strips of bark that have come loose at one end.
    fn strips(&self, m: &mut MeshData, path: &[(Vec3, f32)], pts: &[Vec3], len: f32, rng: &mut LineageRng) {
        const ROWS: usize = 5;
        for _ in 0..(len * 45.0 * self.shreds) as usize {
            let from = rng.range(0.04, 0.80);
            let to = (from + rng.range(0.05, 0.16) / len).min(0.98);
            let (from, to) = if rng.chance(0.5) { (from, to) } else { (to, from) };
            let (a, wide, lift) = (rng.range(0.0, TAU), rng.range(0.0015, 0.0032), rng.range(0.001, 0.011));
            let across = around(seat(pts, (from + to) * 0.5).1, a);
            let mids: Vec<(Vec3, Vec3, f32)> = (0..ROWS)
                .map(|i| {
                    let t = i as f32 / (ROWS - 1) as f32;
                    let u = from + (to - from) * t;
                    let (p, d) = seat(pts, u);
                    let r = path[((u * (pts.len() - 1) as f32).round() as usize).min(pts.len() - 1)].1;
                    let out = (across - d * across.dot(d)).normalize_or(across);
                    (p + out * (r * (0.78 + 0.25 * t) + lift * t * t), out, wide * (1.0 - 0.7 * t * t))
                })
                .collect();
            // Round a sharp bend a strip would fold.
            let step = |i: usize| (mids[i + 1].0 - mids[i].0).normalize_or_zero();
            if (1..ROWS - 1).any(|i| step(i - 1).dot(step(i)) < 0.8) {
                continue;
            }
            let rows: Vec<[Vec3; 4]> = (0..ROWS)
                .map(|i| {
                    let (mid, out, w) = mids[i];
                    let d = (mids[(i + 1).min(ROWS - 1)].0 - mids[i.saturating_sub(1)].0).normalize_or(out.any_orthonormal_vector());
                    let side = d.cross(out).normalize_or(out.any_orthonormal_vector());
                    let up = side.cross(d) * 0.0005;
                    [mid + side * w, mid + up, mid - side * w, mid - up]
                })
                .collect();
            // Nor can one lie flat that twists by more than its own thickness, or turns so tightly that its edge runs backward.
            let twists = |w: &[[Vec3; 4]]| (w[1][0] - w[1][2]).dot((w[0][1] - w[0][3]).normalize_or_zero()).abs() > 0.00025;
            let backs = |w: &[[Vec3; 4]]| (w[1][0] - w[0][0]).dot(w[1][2] - w[0][2]) <= 0.0;
            if rows.windows(2).any(|w| twists(w) || backs(w)) {
                continue;
            }
            let centre = |i: usize| (rows[i][0] + rows[i][2]) * 0.5;
            let ends = [centre(0) * 1.3 - centre(1) * 0.3, centre(ROWS - 1) * 1.3 - centre(ROWS - 2) * 0.3];
            let tone = self.old * rng.range(0.9, 1.6);
            let shift = rng.next_f32();
            let uv = |i: usize, k: usize| Vec2::new(shift + k as f32 * 0.02, shift + i as f32 * 0.08);
            shell(m, ROWS, 4, ends, 0, |i, k| rows[i][k], |_, _| tone, uv, |_| 0.1);
        }
    }
}

// ------------------------------------------------------------------------------------------------- shoots

/// What all shoots of one plant share. They grow along `+Y` from the origin; `+Z` is their upper side.
struct Kit<'a> {
    recipe: &'a SpeciesRecipe,
    form: &'a ShrubParams,
    season: Season,
    leaf: Vec3,
    fresh: Vec3,
    flush: f32,
    wood: Vec3,
    flowers: Option<(&'a ShrubFlowers, FlowerStage)>,
    /// What the plant bears in this season.
    bears: Vec<&'a ShrubBears>,
    /// Share of its leaves that are on the plant.
    leafy: f32,
    /// Leaves get five cuts instead of nine. A leaf described by six rows needs no more: every cut falls on a row.
    coarse: bool,
    draft: bool,
}

#[derive(Default)]
struct Twig {
    wood: MeshData,
    foliage: MeshData,
    accent: MeshData,
    /// Where hanging heads start, and which of the plant's heads.
    hooks: Vec<(usize, Vec3)>,
}

impl<'a> Kit<'a> {
    fn new(recipe: &'a SpeciesRecipe, form: &'a ShrubParams, season: Season, draft: bool) -> Self {
        let now = leaves::quarter(season);
        Self {
            recipe,
            form,
            season,
            leaf: recipe.foliage.color_for_season(season),
            fresh: Vec3::from_array(form.fresh_color),
            flush: form.flush[now],
            wood: Vec3::from_array(recipe.foliage.twig_color.unwrap_or(recipe.bark.upper_color)),
            flowers: form.flowers.as_ref().map(|f| (f, f.seasons[now])).filter(|f| f.1 != FlowerStage::None),
            bears: form.bears.iter().filter(|b| b.seasons.contains(&season)).collect(),
            leafy: form.leafy[now],
            coarse: draft || matches!(&form.leaf.outline, LeafOutline::Rows { rows } if rows.len() <= 6),
            draft,
        }
    }

    /// The `k`th of `count` parts of its kind.
    fn twig(&self, special: bool, k: u32, count: u32, rng: &mut LineageRng) -> Twig {
        let mut t = Twig::default();
        let mut seats = leaves::Seats::default();
        let tip = match self.form.leaves {
            LeafOrder::Opposite => self.pairs(&mut t, special && self.form.clipped.is_some(), rng),
            LeafOrder::Rosette => self.rosette(&mut t, special, rng),
            LeafOrder::Tufted => self.tufts(&mut t, rng),
            LeafOrder::Spray => self.spray(&mut t, &mut seats, rng),
            LeafOrder::Scaly => self.scaly(&mut t, &mut seats, rng),
            LeafOrder::Stalked => self.stalked(&mut t, &mut seats, (k as f32 + 0.5) / count as f32, rng),
        };
        if seats.tips.is_empty() {
            seats.tips.push((tip, Vec3::Y));
        }
        if special {
            t.hooks = self.adorn(&mut t, &seats, rng);
        }
        if let (true, Some((flowers, stage))) = (special, self.flowers) {
            match flowers.form {
                // While buds open, every other truss is already out.
                FlowerForm::Truss if stage == FlowerStage::Open || (stage == FlowerStage::Bud && k % 2 == 1) => {
                    self.truss(&mut t, tip, rng);
                }
                FlowerForm::Truss => self.cluster(&mut t, tip, stage, Vec3::from_array(flowers.seed_color), rng),
                FlowerForm::Panicle => self.panicle(&mut t, tip, stage, Vec3::from_array(flowers.seed_color), rng),
            }
        }
        t
    }

    fn stick(&self, m: &mut MeshData, pts: &[Vec3], r0: f32, r1: f32, color: Vec3) {
        let last = (pts.len() - 1) as f32;
        let radii: Vec<f32> = (0..pts.len()).map(|i| r0 + (r1 - r0) * i as f32 / last).collect();
        let sides = if self.draft || r0 < 0.0012 { 3 } else if r0 < 0.003 { 4 } else { 6 };
        add_tube(m, pts, &radii, color, color, sides, 0, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn leaf(&self, m: &mut MeshData, at: Vec3, dir: Vec3, face: Vec3, size: [f32; 2], color: Vec3, rng: &mut LineageRng) {
        if !self.has_leaf(rng) {
            return;
        }
        if let Some(c) = &self.form.compound {
            let mut leaf = self.compound(c, size, color, rng);
            transform_mesh(&mut leaf, Mat4::from_rotation_translation(facing(dir.normalize_or(Vec3::Y), face), at));
            m.append(&leaf);
            return;
        }
        let tints = [Some(color), self.form.leaf.under.map(Vec3::from_array)];
        let mut leaf = match &self.form.ribbed {
            Some(b) => leaves::ribbed(b, self.form.leaf.fold, self.form.leaf.sag, size, color, 1.0, self.draft, rng),
            None => blade(&self.form.leaf, rng, size, tints, self.coarse),
        };
        // Stalks too short to draw are left out, so the blade starts on the wood.
        let stalk = Some(self.form.leaf.petiole * size[0] / self.recipe.foliage.leaf_length).filter(|s| *s >= 0.002).unwrap_or(0.0);
        leaf.positions.iter_mut().for_each(|p| p.z += stalk);
        if !self.draft {
            let tone = self.form.leaf.petiole_color.map_or(color * 1.3, Vec3::from_array);
            add_petiole(&mut leaf, stalk, (size[1] * 0.032).clamp(0.0004, 0.0018), tone, Vec2::new(0.5, 0.04));
        }
        transform_mesh(&mut leaf, Mat4::from_rotation_translation(facing(dir.normalize_or(Vec3::Y), face), at));
        m.append(&leaf);
    }

    fn size(&self, scale: f32) -> [f32; 2] {
        [self.recipe.foliage.leaf_length * scale, self.recipe.foliage.leaf_width * scale]
    }

    fn tint(&self, u: f32, rng: &mut LineageRng) -> Vec3 {
        leaf_tint(&self.recipe.foliage, self.season, self.leaf, u, false, rng) * rng.range(0.86, 1.14)
    }

    /// A tuft of upright shoots that end together at one level, as clipping leaves them, with leaves in opposite pairs.
    fn pairs(&self, t: &mut Twig, top: bool, rng: &mut LineageRng) -> Vec3 {
        let (len, r) = (self.recipe.foliage.twig_length, self.form.shoot_radius);
        // On a side face growth turns up to the light.
        let lean = if top || self.form.clipped.is_none() { 0.0 } else { 0.45 };
        let fresh = self.flush * if top { 1.0 } else { 0.35 };
        let core = bow(Vec3::ZERO, Vec3::Y, Vec3::new(0.0, len * 0.5, lean * len * 0.1), Vec3::Y, 3);
        self.stick(&mut t.wood, &core, r, r * 0.7, self.wood);
        let n = self.form.side_shoots.max(1);
        for i in 0..n {
            let q = ((i as f32 + 0.35) / n as f32).sqrt() * self.form.spacing * 0.62;
            let a = i as f32 * GOLDEN + rng.range(-0.3, 0.3);
            let side = Vec3::new(a.cos(), 0.0, a.sin());
            // New shoots stand a little proud of the cut.
            let proud = if rng.chance(0.5) { fresh * rng.range(0.0, 0.02) } else { 0.0 };
            let tip = side * q + Vec3::Y * (len * rng.range(0.93, 1.07) + proud);
            let foot = seat(&core, rng.range(0.25, 0.95)).0;
            let into = (Vec3::Y + side * 0.15 + Vec3::Z * lean).normalize();
            let shoot = bow(foot, (tip - foot).normalize_or(Vec3::Y), tip, into, 4);
            self.stick(&mut t.wood, &shoot, r * 0.6, r * 0.35, self.wood.lerp(self.fresh, 0.4 * fresh));
            let pairs = ((foot.distance(tip) * 0.8 / self.form.internode) as u32).max(3);
            let spin = rng.range(0.0, TAU);
            for k in 0..=pairs {
                let (at, d) = seat(&shoot, 1.0 - 0.8 * k as f32 / pairs as f32);
                let young = (1.0 - k as f32 / 2.5).max(0.0) * fresh;
                let (grown, open) = [(0.55, 0.5), (0.85, 0.95), (1.0, 1.25), (1.0, 1.4)][k.min(3) as usize];
                // Pairs stand crosswise, but twist toward one plane.
                let turn = spin + (k % 2) as f32 * 1.25;
                for half in [0.0, PI] {
                    let out = around(d, turn + half + rng.range(-0.2, 0.2));
                    let color = self.tint(0.5, rng).lerp(self.fresh * rng.range(0.85, 1.15), young);
                    let size = self.size(grown * rng.range(0.80, 1.12));
                    self.leaf(&mut t.foliage, at, out * f32::sin(open) + d * f32::cos(open), d + Vec3::Z * (lean * 0.6), size, color, rng);
                }
            }
        }
        core[core.len() - 1]
    }

    /// A bare shoot with a ring of leaves at its end, round a bud or a tuft of new leaves.
    fn rosette(&self, t: &mut Twig, flowering: bool, rng: &mut LineageRng) -> Vec3 {
        let (len, r) = (self.recipe.foliage.twig_length, self.form.shoot_radius);
        let tip = Vec3::new(rng.range(-0.1, 0.1), 1.0, rng.range(-0.1, 0.1)) * len;
        let axis = bow(Vec3::ZERO, (Vec3::Y + rng.unit_vec3() * 0.3).normalize(), tip, Vec3::Y, 4);
        self.stick(&mut t.wood, &axis, r, r * 0.8, self.wood);
        let hang = if self.season == Season::Winter { self.form.winter_droop } else { 0.0 };
        let n = (self.recipe.foliage.leaves_per_prototype as f32 * rng.range(0.88, 1.12)).round().max(4.0) as u32;
        let old = n * 2 / 5;
        let spin = rng.range(0.0, TAU);
        for i in 0..n + old {
            // Last year's leaves stand below this year's ring and hang lower.
            let last_year = i >= n;
            let u = if last_year { 1.0 } else { i as f32 / n as f32 };
            let at = if last_year { seat(&axis, rng.range(0.55, 0.80)).0 } else { tip - Vec3::Y * (0.14 * len * u) };
            let rise = if last_year { rng.range(-0.55, -0.10) } else { 0.75 - u + rng.range(-0.15, 0.15) } - hang;
            let a = spin + i as f32 * GOLDEN + rng.range(-0.2, 0.2);
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            let scale = if last_year { 0.95 } else { 0.72 + 0.35 * u } * rng.range(0.85, 1.10);
            let mut color = self.tint(0.4, rng) * if last_year { 0.85 } else { 1.0 };
            // The oldest leaves turn yellow before they drop.
            if last_year && self.season == Season::Autumn && rng.chance(0.14) {
                color = withered(Vec3::new(0.42, 0.34, 0.05), rng.range(0.0, 0.4));
            }
            let face = Vec3::Y * rise.cos() - out * rise.sin() + rng.unit_vec3() * 0.18;
            self.leaf(&mut t.foliage, at, out * rise.cos() + Vec3::Y * rise.sin(), face, self.size(scale), color, rng);
        }
        if flowering {
            return tip;
        }
        if rng.chance(self.flush) {
            for i in 0..6 {
                let (a, rise) = (spin + i as f32 * GOLDEN, 1.28 - 0.06 * i as f32);
                let out = Vec3::new(a.cos(), 0.0, a.sin());
                let [l, w] = self.size(rng.range(0.32, 0.48));
                let face = Vec3::Y * rise.cos() - out * rise.sin();
                let color = self.fresh * rng.range(0.85, 1.15);
                self.leaf(&mut t.foliage, tip, out * rise.cos() + Vec3::Y * rise.sin(), face, [l, w * 0.8], color, rng);
            }
        } else {
            bead(&mut t.accent, tip - Vec3::Y * 0.002, Vec3::Y, r * 5.0, r * 1.15, self.leaf.lerp(self.fresh, 0.5), 5);
        }
        tip
    }

    /// A stiff shoot with short side shoots, and a tight tuft of leaves at every node.
    fn tufts(&self, t: &mut Twig, rng: &mut LineageRng) -> Vec3 {
        let (len, r) = (self.recipe.foliage.twig_length, self.form.shoot_radius);
        let dir = (Vec3::Y + rng.unit_vec3() * 0.12).normalize();
        let axis = self.tufted_shoot(t, Vec3::ZERO, dir, len, r, rng);
        let n = self.form.side_shoots;
        for i in 0..n {
            let u = 0.12 + 0.68 * (i as f32 + rng.range(0.0, 0.6)) / n as f32;
            let out = around(Vec3::Y, i as f32 * GOLDEN + rng.range(-0.4, 0.4));
            let side = (Vec3::Y + out * rng.range(0.5, 1.0)).normalize();
            self.tufted_shoot(t, seat(&axis, u).0, side, len * rng.range(0.22, 0.45) * (1.0 - 0.35 * u), r * 0.6, rng);
        }
        axis[axis.len() - 1]
    }

    fn tufted_shoot(&self, t: &mut Twig, foot: Vec3, dir: Vec3, len: f32, r: f32, rng: &mut LineageRng) -> Vec<Vec3> {
        let out = (dir + rng.unit_vec3() * 0.35).normalize_or(dir);
        let axis = bow(foot, out, foot + dir * len, (dir + Vec3::Y * 0.4).normalize_or(dir), 4);
        self.stick(&mut t.wood, &axis, r, r * 0.6, self.wood);
        let nodes = ((len * 0.85 / self.form.internode) as u32).max(1);
        let spin = rng.range(0.0, TAU);
        for k in 0..=nodes {
            let (at, d) = seat(&axis, 1.0 - 0.8 * k as f32 / nodes as f32);
            let end = k == 0;
            for i in 0..self.recipe.foliage.leaves_per_prototype + if end { 2 } else { 0 } {
                let ring = around(d, spin + (k * 7 + i) as f32 * GOLDEN + rng.range(-0.25, 0.25));
                let open: f32 = if end { rng.range(0.12, 0.65) } else { rng.range(0.35, 0.95) };
                let scale = rng.range(0.6, 1.2) * if i % 3 == 0 { 0.7 } else { 1.0 };
                let young = if end { self.flush * rng.next_f32() } else { 0.0 };
                let color = self.tint(0.5, rng).lerp(self.fresh, young);
                let face = d * open.sin() - ring * open.cos() + rng.unit_vec3() * 0.35;
                self.leaf(&mut t.foliage, at, ring * open.sin() + d * open.cos(), face, self.size(scale), color, rng);
            }
        }
        axis
    }

    // --------------------------------------------------------------------------------------------- flowers

    fn accent(&self) -> Vec3 {
        Vec3::from_array(self.recipe.accent_color.unwrap_or([0.80, 0.78, 0.70]))
    }

    /// A dome of funnel flowers, facing outward from a short axis.
    fn truss(&self, t: &mut Twig, tip: Vec3, rng: &mut LineageRng) {
        let green = self.leaf.lerp(self.fresh, 0.6);
        let n = self.recipe.own("flowers_per_truss", 13.0).round().max(1.0) as u32;
        let tall = 0.032;
        self.stick(&mut t.wood, &[tip - Vec3::Y * 0.004, tip + Vec3::Y * tall], 0.0028, 0.0020, green);
        for i in 0..n {
            let u = i as f32 / n as f32;
            let tilt = 0.25 + 1.45 * (u + 0.2 / n as f32).powf(0.62);
            let a = i as f32 * GOLDEN;
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            let dir = (out * tilt.sin() + Vec3::Y * tilt.cos() + rng.unit_vec3() * 0.12).normalize();
            let foot = tip + Vec3::Y * (tall * (1.0 - 0.8 * u));
            let base = foot + dir * 0.026;
            self.stick(&mut t.wood, &[foot, foot + dir * 0.014 - Vec3::Y * 0.002, base], 0.0011, 0.0014, green);
            let len = self.recipe.own("corolla_length", 0.0425) * rng.range(0.92, 1.06);
            let up = if tilt > 0.4 { Vec3::Y } else { out };
            let (face, color) = ((dir + out * (0.25 * tilt.sin())).normalize(), self.accent() * rng.range(0.9, 1.1));
            funnel(&mut t.accent, base - dir * 0.001, face, up, len, color, self.draft, rng);
        }
    }

    /// Closed buds in their pale scales, or upright seed capsules.
    fn cluster(&self, t: &mut Twig, tip: Vec3, stage: FlowerStage, dry: Vec3, rng: &mut LineageRng) {
        let bud = stage == FlowerStage::Bud;
        let green = self.leaf.lerp(self.fresh, 0.7);
        let stem = if bud { green } else { dry * 1.2 };
        self.stick(&mut t.wood, &[tip - Vec3::Y * 0.004, tip + Vec3::Y * 0.025], 0.0026, 0.0018, stem);
        for i in 0..11 {
            let u = (i as f32 + 0.3) / 11.0;
            let a = i as f32 * GOLDEN;
            let spread = u.sqrt() * if bud { 0.75 } else { 0.60 };
            let dir = (Vec3::Y + Vec3::new(a.cos(), 0.0, a.sin()) * spread + rng.unit_vec3() * 0.08).normalize();
            let foot = tip + Vec3::Y * (0.024 * (1.0 - u));
            if bud {
                let deep = self.accent() * Vec3::new(0.65, 0.35, 0.75);
                bead(&mut t.accent, foot + dir * 0.006, dir, 0.032 * rng.range(0.85, 1.1), 0.0070, deep * rng.range(0.85, 1.2), 6);
                bead(&mut t.accent, foot, dir, 0.016, 0.0074, green * 1.2, 5);
            } else {
                let top = foot + dir * 0.024;
                self.stick(&mut t.wood, &[foot, top], 0.0010, 0.0010, stem);
                bead(&mut t.accent, top - Vec3::Y * 0.001, (dir + Vec3::Y * 0.8).normalize(), 0.018, 0.0027, dry * rng.range(0.8, 1.2), 5);
            }
        }
    }

    /// A straight stalk above the leaves with short branches full of tiny heads.
    fn panicle(&self, t: &mut Twig, foot: Vec3, stage: FlowerStage, dry: Vec3, rng: &mut LineageRng) {
        let green = self.leaf * 0.9;
        let (stem, heads) = match stage {
            FlowerStage::Seed => (dry, dry * 0.9),
            FlowerStage::Open => (green.lerp(dry, 0.25), self.accent()),
            _ => (green, self.leaf.lerp(self.accent(), 0.2) * 1.1),
        };
        let tall = self.recipe.own("flower_stalk_length", 0.24) * rng.range(0.85, 1.15);
        let sway = Vec3::new(rng.range(-0.1, 0.1), 0.0, rng.range(-0.1, 0.1));
        let stalk = bow(foot, Vec3::Y, foot + (Vec3::Y + sway) * tall, Vec3::Y, 6);
        self.stick(&mut t.wood, &stalk, 0.0012, 0.0005, stem);
        let n = if self.draft { 7 } else { 16 };
        for i in 0..n {
            let u = i as f32 / n as f32;
            let at = seat(&stalk, 0.22 + 0.76 * u).0;
            let dir = (Vec3::Y + around(Vec3::Y, i as f32 * GOLDEN) * 0.5).normalize();
            let len = tall * 0.20 * (1.0 - 0.75 * u) * rng.range(0.7, 1.2);
            let twig = bow(at, dir, at + dir * len, Vec3::Y, 2);
            self.stick(&mut t.wood, &twig, 0.0005, 0.0004, stem);
            for _ in 0..2 + (len / 0.007) as usize {
                // Each head sits on the side of its twig.
                let d = (Vec3::Y + rng.unit_vec3() * 0.8).normalize_or(Vec3::Y);
                let p = seat(&twig, rng.range(0.2, 1.0)).0;
                bead(&mut t.accent, p, d, 0.0036, 0.0013, heads * rng.range(0.75, 1.25), 4);
            }
        }
    }
}

/// A small pointed oval body: bud, capsule or flower head, its foot at `at`.
fn bead(m: &mut MeshData, at: Vec3, dir: Vec3, len: f32, r: f32, color: Vec3, sides: usize) {
    let rows: &[(f32, f32)] = if sides > 4 { &[(0.12, 0.62), (0.42, 1.0), (0.78, 0.62)] } else { &[(0.25, 1.0), (0.70, 0.85)] };
    let point = |i: usize, k: usize| at + dir * (len * rows[i].0) + around(dir, k as f32 / sides as f32 * TAU) * (r * rows[i].1);
    let uv = |i: usize, k: usize| Vec2::new(k as f32 / sides as f32, rows[i].0);
    shell(m, rows.len(), sides, [at, at + dir * len], 2, point, |i, _| color * (0.8 + 0.4 * rows[i].0), uv, |_| 0.9);
}

/// A funnel-shaped flower with five wavy lobes, the upper one spotted, and long curved stamens. `d` is where it faces.
#[allow(clippy::too_many_arguments)]
fn funnel(m: &mut MeshData, at: Vec3, d: Vec3, up: Vec3, len: f32, color: Vec3, draft: bool, rng: &mut LineageRng) {
    const LOBES: usize = 5;
    let (rows, seg) = if draft { (3, 2) } else { (5, 4) };
    let up = (up - d * up.dot(d)).normalize_or(d.any_orthonormal_vector());
    let side = d.cross(up);
    // Out from the axis at the angle `a`, a share `t` of the way from the foot to the end of a lobe.
    let surface = |a: f32, t: f32| {
        at + (up * a.cos() + side * a.sin()) * (len * (0.06 + 0.24 * t + 0.36 * t.powf(3.2))) + d * (len * (t - 0.30 * t.powi(4)))
    };
    let n = LOBES * seg;
    // How far the skin goes out at each step round, as a share of a lobe's middle.
    let reach = |k: usize| {
        // -1 and 1 in the notches between lobes, 0 along the middle of one.
        let across = ((k + seg / 2) % seg) as f32 / (seg / 2) as f32 - 1.0;
        1.0 - 0.40 * across.abs().powf(2.6)
    };
    let ruffle: Vec<f32> = (0..n).map(|_| rng.signed() * 0.05 * len).collect();
    let pale = color.lerp(Vec3::splat(0.85), 0.55);
    let (v0, i0) = (m.positions.len(), m.indices.len());
    let mut push = |p: Vec3, uv: Vec2, c: Vec3, wind: f32| {
        m.positions.push(p);
        m.normals.push(Vec3::ZERO);
        m.uvs.push(uv);
        m.colors.push(c);
        m.wind_weights.push(wind);
        m.mat_ids.push(2);
    };
    push(at, Vec2::new(0.5, 0.0), color, 0.9);
    for i in 0..rows {
        let out = i as f32 / (rows - 1) as f32;
        for j in 0..=n {
            let k = j % n;
            let t = (i as f32 + 0.35) / (rows as f32 - 0.65) * reach(k);
            let a = k as f32 * TAU / n as f32;
            let mut c = pale.lerp(color, out);
            if k == 0 && (0.4..0.9).contains(&out) {
                c = c.lerp(Vec3::new(0.62, 0.30, 0.10), 0.45);
            }
            push(surface(a, t) + d * (ruffle[k] * out.powi(4)), Vec2::new(j as f32 / n as f32, t), c, 0.9);
        }
    }
    let id = |i: usize, j: usize| (v0 + 1 + i * (n + 1) + j) as u32;
    for j in 0..n {
        m.indices.extend([v0 as u32, id(0, j), id(0, j + 1)]);
        for i in 0..rows - 1 {
            m.indices.extend([id(i, j), id(i + 1, j + 1), id(i, j + 1), id(i, j), id(i + 1, j), id(i + 1, j + 1)]);
        }
    }
    smooth_normals(m, v0, i0);
    for i in 0..rows {
        let (a, b) = (id(i, 0) as usize, id(i, n) as usize);
        let normal = (m.normals[a] + m.normals[b]).normalize_or(d);
        (m.normals[a], m.normals[b]) = (normal, normal);
    }
    if draft {
        return;
    }
    // Spots lie a hair above the inside of the upper lobe: on the skin as drawn, which cuts the corners of `surface`.
    let skin = m.positions[v0 + 1..].to_vec();
    let on_skin = |a: f32, t: f32| {
        let x = (a / TAU).rem_euclid(1.0) * n as f32;
        let (j, across) = ((x as usize).min(n - 1), x.fract());
        let reach = reach(j) + (reach((j + 1) % n) - reach(j)) * across;
        let y = (t / reach * (rows as f32 - 0.65) - 0.35).clamp(0.0, rows as f32 - 1.0);
        let i = (y as usize).min(rows - 2);
        let row = |i: usize| skin[i * (n + 1) + j].lerp(skin[i * (n + 1) + j + 1], across);
        row(i).lerp(row(i + 1), y - i as f32)
    };
    for _ in 0..7 {
        let (a, t) = (rng.range(-0.30, 0.30), rng.range(0.42, 0.78));
        let (v0, i0) = (m.positions.len(), m.indices.len());
        for (x, y) in [(-0.035, -0.02), (0.035, -0.02), (0.035, 0.03), (-0.035, 0.03)] {
            m.positions.push(on_skin(a + x, t + y) + d * 0.0005);
            m.normals.push(Vec3::ZERO);
            m.uvs.push(Vec2::new(0.5 + x, 0.5 + y));
            m.colors.push(Vec3::new(0.50, 0.17, 0.03));
            m.wind_weights.push(0.9);
            m.mat_ids.push(2);
        }
        let v = v0 as u32;
        m.indices.extend([v, v + 2, v + 1, v, v + 3, v + 2]);
        smooth_normals(m, v0, i0);
    }
    // Stamens sag along the lower lobe and curl up at the end; the style reaches furthest.
    for k in 0..6 {
        let style = k == 0;
        let long = if style { 1.30 } else { rng.range(0.80, 1.12) };
        let fan = if style { 0.0 } else { (k as f32 - 3.0) * 0.07 };
        let line: Vec<Vec3> = (0..4)
            .map(|i| {
                let t = i as f32 / 3.0;
                at + (d * (long * t) + up * (0.30 * t.powi(3) - 0.16 * (t * 2.6).sin()) + side * (fan * t)) * len
            })
            .collect();
        let r = if style { 0.0007 } else { 0.0005 };
        let end = if style { Vec3::new(0.55, 0.05, 0.10) } else { Vec3::new(0.78, 0.62, 0.66) };
        add_tube(m, &line, &[r, r, r, r * 1.8], Vec3::new(0.55, 0.12, 0.40), end, 3, 2, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grown(id: &str, k: u64, age: f32) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
        let mut r = SpeciesRecipe::from_toml(&std::fs::read_to_string(format!("../../recipes/{id}.toml")).unwrap()).unwrap();
        r.age = age;
        let seed = r.default_seed + k * 7919;
        build(&r.individual(seed), seed, age, r.season, false)
    }

    /// Plants whose bark once turned inside out: in tight bends of stems and roots, and on strips of loose bark.
    #[test]
    fn bark_faces_outward() {
        for (id, k) in [("sagebrush", 5), ("sagebrush", 20), ("heather", 3), ("heather", 22), ("monstera", 4), ("common_lilac", 17), ("rosemary", 15), ("blackthorn", 14)] {
            let (_, m, _) = grown(id, k, 1.0);
            let wrong = m.indices.as_chunks::<3>().0.iter().filter(|t| {
                let [a, b, c] = t.map(|i| m.positions[i as usize]);
                let n = t.iter().map(|&i| m.normals[i as usize]).sum::<Vec3>() / 3.0;
                (b - a).cross(c - a).normalize_or_zero().dot(n) < -0.2
            });
            assert_eq!(wrong.count(), 0, "{id} {k}");
        }
    }

    #[test]
    fn pumpkins_rest_on_the_soil() {
        let mut seen = 0;
        for k in 0..8 {
            let (graph, _, parts) = grown("pumpkin_vine", k, 1.0);
            let o = &graph.organs;
            for i in (0..o.len()).filter(|&i| parts[o.proto_id[i].0 as usize].name.starts_with("Head")) {
                let part = &parts[o.proto_id[i].0 as usize];
                let low = part.wood.positions.iter().chain(&part.accent.positions).map(|p| (o.position[i] + o.orientation[i].mul_vec3(*p * o.scale[i])).y).fold(f32::MAX, f32::min);
                assert!((-0.005..=0.0).contains(&low), "plant {k}: {low}");
                seen += 1;
            }
        }
        assert!(seen > 8, "{seen}");
    }

    /// Every habit, leaf order and kind of flower and fruit, in all seasons.
    #[test]
    fn recipes_choose_how_a_shrub_grows_and_what_it_bears() {
        let plain = include_str!("../../../recipes/boxwood_hedge.toml");
        let clipped = plain.find("[shrub.clipped]").unwrap();
        let after = plain.find("[shrub.leaf]").unwrap();
        let base = format!("{}{}", &plain[..clipped], &plain[after..]);
        let bears = |kind: &str, place: &str, head: &str| {
            format!("\n[[shrub.bears]]\nkind = \"{kind}\"\nplace = \"{place}\"\nhead = \"{head}\"\nseasons = [\"spring\"]\nshare = 1.0\nheads = 2\ncount = 5\nribs = 5\nstamens = 3\nsepals = 3\nlength = 0.02\nwidth = 0.02\nstalk = 0.01\n")
        };
        let forms = [
            ("mound", "spray", bears("flower", "tips", "plate") + &bears("bell", "nodes", "cluster")),
            ("canes", "scaly", bears("lipped", "canes", "spike") + &bears("berry", "ground", "cluster")),
            ("patch", "stalked", bears("lantern", "tips", "cone") + &bears("pea", "tips", "ball")),
            ("canes", "tufted", bears("catkin", "nodes", "cluster") + &bears("pod", "canes", "cluster") + &bears("bristle", "tips", "ball")),
        ];
        for (habit, leaves, extra) in forms {
            let mut r = SpeciesRecipe::from_toml(&(base.clone() + &extra)).unwrap();
            let s = r.shrub.as_mut().unwrap();
            s.habit = if habit == "canes" { ShrubHabit::Canes } else if habit == "patch" { ShrubHabit::Patch } else { ShrubHabit::Mound };
            s.leaves = match leaves { "spray" => LeafOrder::Spray, "scaly" => LeafOrder::Scaly, "stalked" => LeafOrder::Stalked, _ => LeafOrder::Tufted };
            s.leafy = [1.0, 0.5, 0.0, 0.0];
            r.growth.crown_radius = 0.6;
            for season in Season::ALL {
                let (graph, body, parts) = build(&r, 3, 1.0, season, false);
                assert!(!graph.organs.is_empty() && graph.bounds_max.is_finite(), "{habit}");
                for m in parts.iter().flat_map(|p| [&p.wood, &p.foliage, &p.accent]).chain([&body]) {
                    assert!(m.positions.iter().chain(&m.normals).all(|p| p.is_finite()) && m.indices.iter().all(|i| (*i as usize) < m.positions.len()));
                }
                let leaves: usize = parts.iter().map(|p| p.foliage.indices.len()).sum();
                assert!((season == Season::Spring) == (leaves > 0) || season == Season::Summer, "{habit} {season:?}");
                let flowers = parts.iter().any(|p| !p.accent.indices.is_empty());
                assert_eq!(flowers, season == Season::Spring, "{habit} {season:?}");
            }
        }
    }

    /// Bark turned inside out where a limb bends more tightly than it is thick, on most shrubs.
    #[test]
    fn bark_faces_outward_on_limbs_that_bend_sharply() {
        let bark = Bark { old: Vec3::ONE, young: Vec3::ONE, thin: 0.002, shreds: 0.0, old_wood: 4.0, height: 2.0, draft: false };
        for (r, step, turn) in [(0.02f32, 0.03f32, 0.4f32), (0.02, 0.01, 0.5), (0.03, 0.006, 0.35), (0.004, 0.003, 0.9)] {
            let (mut at, mut heading) = (Vec3::ZERO, 0.0f32);
            let mut path = vec![(at, r)];
            for i in 0..12 {
                // Straight, a hook of a few points, then straight on.
                heading += if (4..7).contains(&i) { turn } else { 0.0 };
                at += Vec3::new(heading.sin(), heading.cos(), 0.0) * step;
                path.push((at, r));
            }
            let mut m = MeshData::default();
            bark.limb(&mut m, &path, &mut LineageRng::new(3));
            let wrong = m
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|t| {
                    let [a, b, c] = t.map(|i| m.positions[i as usize]);
                    (b - a).cross(c - a).normalize_or_zero().dot(t.iter().map(|&i| m.normals[i as usize]).sum::<Vec3>() / 3.0) < -0.2
                })
                .count();
            assert_eq!(wrong, 0, "limb {r} m thick, turning {turn} every {step} m");
        }
    }

    #[test]
    fn every_shoot_ends_a_branch() {
        let mut rng = LineageRng::new(5);
        let mut shoot = || Shoot { at: Vec3::Y + rng.unit_vec3() * 0.6, dir: Vec3::Y, special: false, size: 1.0 };
        let shoots: Vec<Shoot> = (0..90).map(|_| shoot()).collect();
        let limbs = branches(&shoots, &[0.0], 3, 0.03, &ShrubParams::default(), 0.6, &mut rng);
        for s in &shoots {
            assert!(limbs.iter().any(|l| l[l.len() - 1].0.distance(s.at) < 0.003), "no wood at {}", s.at);
        }
        assert_eq!(limbs.iter().filter(|l| l[0].0.y < 0.0).count(), 3);
    }

    /// Shoots used to stand on a smooth curve, up to 2 cm off a cane drawn straight from point to point.
    #[test]
    fn shoots_stand_on_the_cane_as_drawn() {
        let r = SpeciesRecipe::from_toml(include_str!("../../../recipes/bramble.toml")).unwrap();
        let form = r.shrub.as_ref().unwrap();
        let mut rng = LineageRng::new(5);
        let canes = canes::canes(form, 2.5, 3.5, 0.1, 0.012, false, 12, &mut rng);
        let shoots = canes::dress(form, &canes, true, 1, &mut rng);
        assert!(shoots.len() > 100);
        for s in &shoots {
            let off = canes
                .iter()
                .flat_map(|c| c.path.windows(2))
                .map(|w| {
                    let (a, b) = (w[0].0, w[1].0);
                    let t = ((s.at - a).dot(b - a) / (b - a).length_squared().max(1e-12)).clamp(0.0, 1.0);
                    s.at.distance(a.lerp(b, t))
                })
                .fold(f32::INFINITY, f32::min);
            assert!(off < 1e-4, "a shoot stands {off} m off its cane");
        }
    }

    /// Limbs used to run past a shoot and come back for it in a hook a few centimetres long.
    #[test]
    fn shoots_and_bark_are_held_by_the_cane_that_bears_them() {
        for id in ["common_hazel", "red_osier_dogwood", "rosemary"] {
            let (g, body, _) = grown(id, 0, 1.0);
            let limbs = g.limbs.unwrap();
            let b = &limbs.branches;
            assert!(b.len() > 5 && limbs.body.len() == body.positions.len() && limbs.organs.len() == g.organs.len(), "{id}");
            assert!((0..b.len()).all(|i| b.parent[i].is_none_or(|p| (p.0 as usize) < i)), "{id}: bearers go first");
            assert!(limbs.body.iter().all(Option::is_some) && limbs.organs.iter().all(|o| o.0.is_some()), "{id}: nothing hangs in the air");
        }
        assert!(grown("boxwood_hedge", 0, 1.0).0.limbs.is_none());
    }

    #[test]
    fn limbs_do_not_double_back() {
        let mut hooks = 0;
        let mut all = 0;
        for seed in 0..20 {
            let mut rng = LineageRng::new(seed);
            let shoots: Vec<Shoot> = (0..120)
                .map(|_| {
                    let out = (rng.unit_vec3() + Vec3::Y * 0.4).normalize();
                    Shoot { at: Vec3::Y * 1.5 + out * rng.range(0.7, 1.2), dir: (out + Vec3::Y * 0.4).normalize(), special: false, size: 1.0 }
                })
                .collect();
            for limb in branches(&shoots, &[0.0], 5, 0.03, &ShrubParams::default(), 0.4, &mut rng) {
                let steps: Vec<Vec3> = limb.windows(2).map(|w| (w[1].0 - w[0].0).normalize_or_zero()).collect();
                all += 1;
                hooks += usize::from(steps.windows(2).any(|w| w[0].dot(w[1]) < -0.2));
            }
        }
        assert!(hooks * 200 <= all, "{hooks} of {all} limbs double back");
    }
}
