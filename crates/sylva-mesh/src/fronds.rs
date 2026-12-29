//! Ferns with fronds divided two or three times: single fronds from stems under the ground, or a crown on a trunk.

use crate::families::add_tube;
use crate::noise::{grad_ridged2_tile, worley2_ext_tile};
use crate::parts::{Plant, Row, along, lamina, shell};
use glam::{Quat, Vec2, Vec3};
use rayon::prelude::*;
use std::f32::consts::TAU;
use sylva_core::wind::Stem;
use sylva_core::{BranchRole, FernForm, FernStand, LineageRng, MeshData, PlantGraph, PrototypeMesh, Season, SpeciesRecipe};

/// The golden angle, in radians.
const GOLDEN: f32 = 2.399_963;

/// Pieces a frond's midrib is drawn with.
const STEPS: usize = 28;
/// Height of the dome that closes a trunk, in trunk radii.
const DOME: f32 = 0.35;

struct Pose {
    rise: f32,
    nod: f32,
    droop: f32,
}

/// How one generation of fronds stands and looks.
struct Stage {
    name: &'static str,
    pose: Pose,
    /// Share of the living fronds.
    share: f32,
    size: (f32, f32),
    /// 0 is green, 1 is brown and curled.
    dry: f32,
    live: Vec3,
    /// How far the pinnae hang.
    sag: f32,
    /// Where on the crown it stands, in trunk radii from the middle.
    off: f32,
}

struct Look {
    green: Vec3,
    stalk: Vec3,
    rachis: Vec3,
    hair: Vec3,
}

/// Everything about a blade that its pinnae share.
struct Cut<'a> {
    form: &'a FernForm,
    look: Look,
    longest: f32,
    /// Above 1, leaflets and lobes are fewer and larger.
    coarse: f32,
    dry: f32,
    sag: f32,
    /// Nothing hangs lower than this.
    floor: f32,
}

/// Where a side branch of the blade starts, and `main`, the direction of what it grows on.
struct Shoot {
    at: Vec3,
    dir: Vec3,
    up: Vec3,
    main: Vec3,
    len: f32,
    radius: f32,
    sway: f32,
}

struct Leaflet {
    at: Vec3,
    dir: Vec3,
    up: Vec3,
    main: Vec3,
    len: f32,
    width: f32,
    lobes: usize,
    curl: f32,
}

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let form = recipe.fern.clone().unwrap_or_default();
    match form.stand {
        FernStand::Colony => colony(recipe, &form, seed, age, season, draft),
        FernStand::Crown => crown(recipe, &form, seed, age, season, draft),
    }
}

type Built = (PlantGraph, MeshData, Vec<PrototypeMesh>);

fn colony(recipe: &SpeciesRecipe, form: &FernForm, seed: u64, age: f32, season: Season, draft: bool) -> Built {
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0xB2AC);
    let f = &recipe.foliage;
    let (summer, brown) =
        (Vec3::from_array(f.summer_color), Vec3::from_array(if f.deciduous { f.autumn_color } else { recipe.bark.upper_color }));
    let (spring, fallen) = (season == Season::Spring, f.deciduous && season == Season::Winter);
    let turning = f.deciduous && season == Season::Autumn;
    let thick = recipe.own("stipe_diameter", form.stalk_radius * 2.0) * 0.5 * (0.5 + 0.5 * age);

    let kinds: usize = if draft { 1 } else { 6 };
    let mut stages: Vec<Stage> = (0..kinds)
        .map(|i| {
            Stage {
                name: if spring {
                    "FrondYoung"
                } else if fallen {
                    "FrondDead"
                } else {
                    "Frond"
                },
                pose: Pose {
                    rise: form.rise + rng.range(-0.10, 0.08),
                    nod: form.nod * rng.range(0.80, 1.20),
                    droop: form.droop * rng.range(0.7, 1.4),
                },
                share: 0.0,
                size: if spring { (0.45, 0.85) } else { (0.62, 1.04) },
                // In autumn some fronds are still turning when others are long brown.
                dry: if fallen {
                    1.0
                } else if turning {
                    0.35 + 0.65 * (i as f32 + 0.5) / kinds as f32
                } else {
                    0.0
                },
                live: if spring { Vec3::from_array(f.spring_color) } else { summer * rng.range(0.88, 1.14) },
                sag: rng.range(0.15, 0.60),
                off: 0.0,
            }
        })
        .collect();
    let top = stages.iter().flat_map(|s| s.pose.curve(form.stalk, 1.0)).map(|p| p.y).fold(0.1, f32::max);
    let length = recipe.growth.height / top * (0.35 + 0.65 * age);
    let root = recipe.growth.trunk_radius;
    // Feet are up to four stem radii deep in the soil. The rest makes up for fronds placed smaller.
    let floor = root * 6.5 + 0.012;
    if fallen {
        for s in &mut stages {
            s.pose.rise -= rng.range(0.35, 0.85);
            s.pose.droop += 0.5;
        }
    }
    let coarse = if draft { 4.0 } else { 1.0 };
    let built: Vec<_> = (0..kinds)
        .into_par_iter()
        .map(|i| frond(form, &stages[i], length, thick, brown, coarse, floor, &mut plant.lineage.child(i as u32, 0xF20D).rng(1)))
        .collect();
    let parts: Vec<_> =
        built.into_iter().zip(&stages).map(|((line, stem, blade), s)| plant.stem(s.name, line, stem, blade, MeshData::default())).collect();
    let rolled: Vec<_> = (0..if spring { 3 } else { 0 })
        .map(|i| {
            let mut r = plant.lineage.child(i, 0xF1DD).rng(1);
            let look = Look::of(form, Vec3::from_array(f.spring_color), brown, 0.0);
            let (stem, blade) = crozier(length * r.range(0.24, 0.36), thick, form, &look, &mut r);
            plant.part("Crozier", stem, blade, MeshData::default())
        })
        .collect();

    // Feet keep their distance from one another, since each stands on its own stretch of the stem below.
    let spread = recipe.growth.crown_radius * 0.6 * (0.4 + 0.6 * age);
    let count = (recipe.own("frond_count", form.fronds) * (0.2 + 0.8 * age)).round().max(1.0) as usize;
    let mut feet: Vec<Vec3> = Vec::new();
    for _ in 0..count * 30 {
        let (az, r) = (rng.range(0.0, TAU), spread * rng.next_f32().sqrt());
        let at = Vec3::new(az.sin() * r, -root * rng.range(2.5, 4.0), az.cos() * r);
        if feet.len() < count && feet.iter().all(|q| q.distance(at) > spread * 1.1 / (count as f32).sqrt()) {
            feet.push(at);
        }
    }
    let bright = rng.range(0.0, TAU);
    for (k, &at) in feet.iter().enumerate() {
        // Blades bend outward, where there is room, and toward the light.
        let stray = rng.range(0.0, TAU);
        let way = at / spread * 0.8 + Vec3::new(bright.sin(), 0.0, bright.cos()) * 0.35 + Vec3::new(stray.sin(), 0.0, stray.cos()) * 0.55;
        let (nod, roll) = if fallen { (0.0, 0.0) } else { (rng.range(-0.08, 0.14), rng.range(-0.12, 0.12)) };
        let turn = Quat::from_rotation_y(way.x.atan2(way.z)) * Quat::from_rotation_x(nod) * Quat::from_rotation_z(roll);
        let size = rng.range(stages[0].size.0, stages[0].size.1);
        let (part, size) = if !rolled.is_empty() && rng.chance(form.croziers) {
            (rolled[k % rolled.len()], rng.range(0.45, 1.15))
        } else {
            (parts[k % kinds], size)
        };
        plant.place(part, at, turn, size, rng.range(-0.6, 0.6), rng.range(0.0, TAU));
    }
    // The stem under the ground runs from each foot to the nearest one that is older.
    for (k, &to) in feet.iter().enumerate() {
        let from = feet[..k]
            .iter()
            .copied()
            .min_by(|a, b| a.distance(to).total_cmp(&b.distance(to)))
            .unwrap_or(to + Vec3::new(0.0, -root, spread * 0.3));
        let bend = Vec3::new(rng.signed(), -0.2, rng.signed()) * (from.distance(to) * 0.12);
        let pts: Vec<Vec3> = (0..=6).map(|i| i as f32 / 6.0).map(|t| from.lerp(to, t) + bend * (4.0 * t * (1.0 - t))).collect();
        let bark = Vec3::from_array(recipe.bark.base_color);
        add_tube(&mut plant.body, &pts, &[root; 7], bark * 0.6, bark * 0.7, 6, 0, true);
    }
    plant.finish(root)
}

fn crown(recipe: &SpeciesRecipe, form: &FernForm, seed: u64, age: f32, season: Season, draft: bool) -> Built {
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0x72EE);
    let spring = season == Season::Spring;
    let live = recipe.foliage.color_for_season(if spring { Season::Summer } else { season });
    let fresh = if spring { Vec3::from_array(recipe.foliage.spring_color) } else { live * 1.12 };
    let brown = Vec3::from_array(recipe.bark.upper_color);
    let pose = |rise: f32, droop: f32| Pose { rise: form.rise + rise, nod: form.nod, droop: form.droop * droop };
    let radius = recipe.growth.trunk_radius * (0.45 + 0.55 * age);

    // The crown's width sets how long the fronds are. What they do not reach of the height is trunk.
    let far = |p: &Pose, axis: usize| p.curve(form.stalk, 1.0).iter().map(|q| q[axis]).fold(0.1, f32::max);
    let grown = (recipe.growth.crown_radius - recipe.growth.trunk_radius * 0.5) / far(&pose(0.0, 1.0), 2);
    let tall = (recipe.growth.height - grown * 0.85 * far(&pose(0.30, 0.95), 1)).max(recipe.growth.height * 0.3);
    // A young plant spreads its fronds on the ground for years before it has a trunk.
    let height = (tall * ((age - 0.2) / 0.8).max(0.0).powf(1.25)).max(0.05);
    let length = grown * (0.45 + 0.55 * age.min(1.1));
    let trunk = Trunk { height, radius, lean: Vec3::new(rng.signed(), 0.0, rng.signed()) * (0.05 * height), seed: seed as u32 ^ 0x5EED };

    let alive = |name, pose, share, size, live, sag, off| Stage { name, pose, share, size, dry: 0.0, live, sag, off };
    let mut stages = vec![
        alive("FrondYoung", pose(0.30, 0.95), 0.18, (0.70, 0.90), fresh, 0.20, 0.25),
        alive("FrondPrime", pose(0.06, 1.00), 0.27, (0.88, 1.05), live, 0.28, 0.45),
        alive("FrondPrime", pose(-0.12, 1.10), 0.30, (0.85, 1.04), live * 0.95, 0.34, 0.62),
        alive("FrondOld", pose(-0.42, 1.12), 0.25, (0.75, 0.98), live * 0.82, 0.50, 0.78),
    ];
    let living = stages.len();
    // Dead fronds hang down along the trunk once there is one.
    let room = height * 0.85 / length;
    let skirt = (form.skirt * smooth((height - 0.5) / 1.2) * rng.range(0.7, 1.3)).round() as usize;
    if skirt > 0 {
        for (nod, sag) in [(1.45, 0.5), (1.25, 0.8)] {
            stages.push(Stage {
                name: "FrondDead",
                pose: Pose { rise: 0.20, nod, droop: 0.22 },
                share: 0.0,
                size: (0.32, 0.72),
                dry: 1.0,
                live,
                sag,
                off: 0.94,
            });
        }
    }
    let thick = recipe.own("stipe_diameter", form.stalk_radius * 2.0) * 0.5 * (0.45 + 0.55 * age.min(1.0));
    let built: Vec<_> = stages
        .par_iter()
        .enumerate()
        .map(|(i, s)| {
            let coarse = if draft {
                5.0
            } else if s.dry > 0.0 {
                2.0
            } else {
                1.0
            };
            frond(form, s, length, thick, brown, coarse, 0.02 - height, &mut plant.lineage.child(i as u32, 0xF20D).rng(1))
        })
        .collect();
    let parts: Vec<_> =
        built.into_iter().zip(&stages).map(|((line, stem, blade), s)| plant.stem(s.name, line, stem, blade, MeshData::default())).collect();

    let count = recipe.own("frond_count", form.fronds) * (0.30 + 0.70 * age.min(1.15));
    let (top, mut k) = (trunk.axis(height), rng.range_u32(0, 90) as usize);
    let on_top = |az: f32, off: f32| {
        top + Vec3::new(az.sin(), 0.0, az.cos()) * (radius * off) + Vec3::Y * (radius * DOME * (1.0 - off * off).sqrt() - 0.02)
    };
    for (s, &part) in stages[..living].iter().zip(&parts) {
        for _ in 0..(count * s.share).round().max(1.0) as usize {
            k += 1;
            let az = k as f32 * GOLDEN + rng.range(-0.25, 0.25);
            let turn =
                Quat::from_rotation_y(az) * Quat::from_rotation_x(rng.range(-0.14, 0.16)) * Quat::from_rotation_z(rng.range(-0.16, 0.16));
            let at = on_top(az, s.off * rng.range(0.85, 1.12));
            plant.place(part, at, turn, rng.range(s.size.0, s.size.1), rng.range(-0.5, 0.5), rng.range(0.0, TAU));
        }
    }
    for i in 0..skirt {
        let s = &stages[living + i % 2];
        let az = i as f32 * GOLDEN + rng.range(-0.5, 0.5);
        let at = trunk.surface(az, height - rng.range(0.03, 0.22), 0.94);
        let turn =
            Quat::from_rotation_y(az) * Quat::from_rotation_x(rng.range(-0.18, 0.12)) * Quat::from_rotation_z(rng.range(-0.22, 0.22));
        plant.place(parts[living + i % 2], at, turn, rng.range(s.size.0, s.size.1).min(room), rng.range(-0.9, 0.6), rng.range(0.0, TAU));
    }

    // In spring a ring of croziers unrolls in the middle. The rest of the year the next ones wait there, small and tight.
    let look = Look::of(form, fresh, brown, 0.0);
    let rolled: Vec<_> = (0..if draft { 1 } else { 3 })
        .map(|i| {
            let mut r = plant.lineage.child(i, 0xF1DD).rng(1);
            let (stem, blade) = crozier(length * r.range(0.13, 0.20), thick * 1.15, form, &look, &mut r);
            plant.part("Crozier", stem, blade, MeshData::default())
        })
        .collect();
    let (waiting, size) = if spring { (form.croziers, (0.65, 1.15)) } else { (form.croziers * 0.45, (0.32, 0.55)) };
    for i in 0..(waiting * (0.4 + 0.6 * age.min(1.0))).round() as usize {
        // The coil faces the middle of the crown.
        let az = i as f32 * GOLDEN + rng.range(-0.3, 0.3);
        let turn = Quat::from_rotation_y(az + rng.range(2.7, 3.6)) * Quat::from_rotation_x(rng.range(-0.22, 0.02));
        plant.place(rolled[i % rolled.len()], on_top(az, rng.range(0.10, 0.36)), turn, rng.range(size.0, size.1), 0.0, 0.0);
    }

    trunk.mesh(recipe, Vec3::from_array(form.hair_color), draft, &mut plant.body);
    dress(&mut plant, &trunk, recipe, form, draft, &mut rng);
    let axis: Vec<Vec3> = (0..=6).map(|i| trunk.axis(height * i as f32 / 6.0)).collect();
    let lineage = plant.lineage.child(0, 1);
    let (mut graph, body, protos) = plant.finish(radius);
    // The trunk ends under the crown, not at the plant's highest point.
    graph.branches = Default::default();
    graph.branches.push_branch(lineage, None, 0.0, 0, BranchRole::Trunk, age, 1.0, 1.0, &axis, &[radius; 7], &[Vec3::Z; 7]);
    (graph, body, protos)
}

/// Clothes the trunk: matted roots all over, the feet of old fronds toward the top, wool around the growing point.
fn dress(plant: &mut Plant, trunk: &Trunk, recipe: &SpeciesRecipe, form: &FernForm, draft: bool, rng: &mut LineageRng) {
    let (bark, hair) = (Vec3::from_array(recipe.bark.base_color), Vec3::from_array(form.hair_color));
    let kinds: u32 = if draft { 1 } else { 4 };
    let own = |plant: &Plant, i: u32, salt: u64| plant.lineage.child(i, salt).rng(1);
    let mats: Vec<_> = (0..kinds)
        .map(|i| {
            let mesh = root_mat(trunk.radius, bark, &mut own(plant, i, 0x2007));
            plant.part("Roots", mesh, MeshData::default(), MeshData::default())
        })
        .collect();
    let stubs: Vec<_> = (0..kinds)
        .map(|i| {
            let mesh = frond_foot(form, bark, &mut own(plant, i, 0x57B5));
            plant.part("FrondFoot", mesh, MeshData::default(), MeshData::default())
        })
        .collect();
    let wool: Vec<_> = (0..kinds.min(2))
        .map(|i| {
            let mesh = tuft(hair, &mut own(plant, i, 0x3001));
            plant.part("Wool", mesh, MeshData::default(), MeshData::default())
        })
        .collect();

    let h = trunk.height;
    let spread = if draft { 0.06 } else { 0.0125 };
    for k in 0..(TAU * trunk.radius * h / spread) as usize {
        let az = k as f32 * GOLDEN + rng.range(-0.2, 0.2);
        let y = h * (1.0 - rng.next_f32()).powf(0.9);
        // Roots follow the trunk outward where it widens at the ground.
        let slope = (trunk.girth(y) - trunk.girth(y - 0.08)) / 0.08;
        let turn = Quat::from_rotation_y(az) * Quat::from_rotation_x(slope.atan()) * Quat::from_rotation_z(rng.range(-0.22, 0.22));
        plant.place(mats[k % mats.len()], trunk.surface(az, y, 0.965), turn, rng.range(0.7, 1.15), rng.range(-1.0, 1.0), 0.0);
    }
    // Lower down they have sunk into the roots.
    let zone = (0.45 * h).min(1.3);
    for k in 0..(zone / if draft { 0.06 } else { 0.017 }) as usize {
        let down = k as f32 * if draft { 0.06 } else { 0.017 };
        if rng.next_f32() < 0.12 + 0.6 * down / zone {
            continue;
        }
        let az = k as f32 * GOLDEN + rng.range(-0.12, 0.12);
        let turn = Quat::from_rotation_y(az) * Quat::from_rotation_z(rng.range(-0.18, 0.18));
        plant.place(
            stubs[k % stubs.len()],
            trunk.surface(az, h - down, 0.93),
            turn,
            rng.range(0.75, 1.15) * (1.0 - 0.3 * down / zone),
            rng.range(-0.8, 0.8),
            0.0,
        );
    }
    for k in 0..if draft { 8 } else { 64 } {
        let az = k as f32 * GOLDEN;
        let off = ((k as f32 + 0.5) / 64.0).sqrt().min(0.98);
        let out = Vec3::new(az.sin(), 0.0, az.cos());
        let at = trunk.axis(h) + out * (trunk.radius * off) + Vec3::Y * (trunk.radius * DOME * (1.0 - off * off).sqrt() - 0.012);
        let turn = Quat::from_rotation_arc(Vec3::Y, (Vec3::Y + out * (off * 1.3)).normalize()) * Quat::from_rotation_y(rng.range(0.0, TAU));
        plant.place(wool[k % wool.len()], at, turn, rng.range(0.7, 1.3), rng.range(-0.8, 0.8), 0.0);
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Pose {
    /// A midrib of `len` in the YZ plane: its stalk rises, bends back where the blade begins, and arches over.
    fn curve(&self, stalk: f32, len: f32) -> Vec<Vec3> {
        let mut pts = vec![Vec3::ZERO];
        for i in 0..STEPS {
            let t = (i as f32 + 0.5) / STEPS as f32;
            let a = self.rise - self.nod * smooth((t - stalk) / 0.30 + 0.5) - self.droop * t.powf(1.6);
            pts.push(pts[i] + Vec3::new(0.0, a.sin(), a.cos()) * (len / STEPS as f32));
        }
        pts
    }
}

impl Look {
    fn of(form: &FernForm, live: Vec3, brown: Vec3, dry: f32) -> Self {
        let faded = |c: [f32; 3], by: f32| Vec3::from_array(c).lerp(brown * by, dry);
        Self {
            green: live.lerp(brown, dry),
            stalk: faded(form.stalk_color, 0.8),
            rachis: faded(form.rachis_color, 1.15),
            hair: Vec3::from_array(form.hair_color),
        }
    }
}

/// Length of the pinnae at `u` along the blade, as a share of the longest.
fn outline(form: &FernForm, u: f32) -> f32 {
    let s = if u < form.widest {
        form.foot + (1.0 - form.foot) * smooth(u / form.widest)
    } else {
        1.0 - ((u - form.widest) / (1.0 - form.widest)).powf(form.tip)
    };
    (s * (1.0 - form.lowest) + form.lowest * (-u / 0.12).exp()).max(0.03)
}

/// A tube that sways as the frond does at its foot, and a little more toward its tip.
#[allow(clippy::too_many_arguments)]
fn twig(m: &mut MeshData, pts: &[Vec3], radii: &[f32], c0: Vec3, c1: Vec3, sides: usize, sway: f32) {
    let v0 = m.positions.len();
    add_tube(m, pts, radii, c0, c1, sides, 0, false);
    m.wind_weights[v0..].iter_mut().for_each(|w| *w = sway + *w * 0.2);
}

fn hair(m: &mut MeshData, at: Vec3, way: Vec3, across: Vec3, len: f32, color: Vec3, sway: f32) {
    let (side, up) = (across.cross(way).normalize_or(Vec3::X), across);
    let half = (len * 0.035).max(0.00025);
    let rows = [Row { at, side, up, left: half, right: half }, Row { at: at + way * len, side, up, left: 0.0, right: 0.0 }];
    lamina(m, &rows, 0.0, 0, |t, _| color * (0.8 + 0.5 * t), |_| sway);
}

/// A frond lying in the YZ plane, foot at the origin. Returns the line it bends along, its midribs and its blade.
#[allow(clippy::too_many_arguments)]
fn frond(
    form: &FernForm,
    stage: &Stage,
    len: f32,
    thick: f32,
    brown: Vec3,
    coarse: f32,
    floor: f32,
    rng: &mut LineageRng,
) -> (Stem, MeshData, MeshData) {
    let (mut stem, mut blade) = (MeshData::default(), MeshData::default());
    let mut pts = stage.pose.curve(form.stalk, len);
    let sway = rng.signed() * 0.09 * len;
    for (i, p) in pts.iter_mut().enumerate().skip(3) {
        let t = i as f32 / STEPS as f32;
        p.x = sway * t * t;
        p.y = p.y.max(floor + 0.02 * t);
    }
    let radius = |t: f32| thick * (1.0 - 0.82 * t) * (1.0 + 0.5 * (1.0 - t / 0.05).max(0.0));
    let radii: Vec<f32> = (0..=STEPS).map(|i| radius(i as f32 / STEPS as f32)).collect();
    let look = Look::of(form, stage.live, brown, stage.dry);
    let sides = if coarse > 1.0 { 6 } else { 10 };
    add_tube(&mut stem, &pts, &radii, look.stalk, look.rachis, sides, 0, true);
    for (i, c) in stem.colors.iter_mut().enumerate() {
        let t = (i / (sides + 1)) as f32 / STEPS as f32;
        // Dark and hairy at the foot, pale along the blade.
        *c = (look.hair * 0.35).lerp(look.stalk, smooth(t / 0.07)).lerp(look.rachis, smooth((t - form.stalk * 0.6) / 0.25));
    }
    // A blade turns a little about its midrib on the way to the tip.
    let twist = rng.signed() * 0.35;
    let frame = |t: f32| {
        let u = t * STEPS as f32;
        let i = (u as usize).min(STEPS - 1);
        let d = along(&pts, t).1;
        let up = Quat::from_axis_angle(d, twist * t * t) * d.cross(Vec3::X).normalize_or(Vec3::Y);
        (pts[i].lerp(pts[i + 1], u - i as f32), d, up, up.cross(d).normalize_or(Vec3::X))
    };
    for k in 0..if coarse > 1.0 { 0 } else { 130 } {
        let t = 0.11 * (k as f32 / 130.0).powf(1.3);
        let ((p, d, up, x), a) = (frame(t), k as f32 * GOLDEN);
        let out = x * a.cos() + up * a.sin();
        hair(
            &mut stem,
            p + out * (radius(t) * 0.85),
            (d * 0.7 + out * 0.6).normalize(),
            out,
            thick * rng.range(0.9, 2.4),
            look.hair * rng.range(0.6, 1.3),
            0.45 * t,
        );
    }

    let long = len * (1.0 - form.stalk);
    // Dead pinnae shrink and fold up along the midrib.
    let cut = Cut { form, longest: long * form.pinna * (1.0 - 0.25 * stage.dry), look, coarse, dry: stage.dry, sag: stage.sag, floor };
    let mut u = 0.0f32;
    while u < 0.985 {
        let size = outline(form, u);
        let gap = form.spacing * form.pinna * if u < form.widest { 1.0 } else { size };
        for sgn in [1.0, -1.0] {
            let v = (u + if sgn > 0.0 { gap * rng.range(0.0, 0.14) } else { 0.0 }).min(0.99);
            let t = form.stalk + (1.0 - form.stalk) * v;
            let (at, main, up, x) = frame(t);
            let lean = form.lean + 0.55 * v * v + 0.55 * cut.dry + rng.range(-0.05, 0.05);
            let dir = (x * (sgn * lean.cos()) + main * lean.sin() + up * rng.range(-0.05, 0.10)).normalize();
            let len = cut.longest * size * rng.range(0.92, 1.05);
            let green = cut.look.green * rng.range(0.90, 1.10);
            if len > 0.02 {
                let shoot = Shoot { at, dir, up, main, len, radius: (radius(t) * 0.55).min(len * 0.006).max(0.0004), sway: 0.45 * t };
                pinna(&mut stem, &mut blade, &cut, &shoot, false, green, rng);
            } else {
                let l = Leaflet { at, dir, up, main, len, width: (len * 0.42).clamp(0.002, 0.007), lobes: 0, curl: cut.dry * 0.4 };
                l.draw(&mut blade, green, 0.45 * t);
            }
        }
        u += gap.max(0.006 / long);
    }
    let (at, dir, up, main) = frame(1.0);
    Leaflet { at: at - dir * 0.002, dir, up, main, len: 0.007, width: 0.003, lobes: 0, curl: 0.0 }.draw(&mut blade, cut.look.green, 0.45);
    (Stem { line: pts, radius: radii, ..Default::default() }, stem, blade)
}

/// A side branch of the blade with its leaflets. On long ones the leaflets are branches themselves: then this draws them too.
fn pinna(stem: &mut MeshData, blade: &mut MeshData, cut: &Cut, shoot: &Shoot, second: bool, green: Vec3, rng: &mut LineageRng) {
    let (form, len) = (cut.form, shoot.len);
    let steps = if second { 4 } else { 9 };
    let sag = (cut.sag * rng.range(0.5, 1.5) + 0.5 * cut.dry) * if second { 0.35 } else { 1.0 };
    let (mut pts, mut dirs) = (vec![shoot.at], Vec::with_capacity(steps));
    for i in 0..steps {
        let s = (i as f32 + 0.5) / steps as f32;
        let d = (shoot.dir - Vec3::Y * (sag * s.powf(1.3)) + shoot.main * (0.12 * s)).normalize_or(shoot.dir);
        let mut p = pts[i] + d * (len / steps as f32);
        p.y = p.y.max(cut.floor);
        dirs.push((p - pts[i]).normalize_or(d));
        pts.push(p);
    }
    let radii: Vec<f32> = (0..=steps).map(|i| shoot.radius * (1.0 - 0.8 * i as f32 / steps as f32)).collect();
    twig(stem, &pts, &radii, cut.look.rachis, cut.look.rachis.lerp(green, 0.3), if second { 3 } else { 5 }, shoot.sway);

    let share = if second { 0.0 } else { smooth((len / cut.longest - 0.25) / 0.75) };
    let reach = len * (form.pinnule[0] + (form.pinnule[1] - form.pinnule[0]) * share);
    let divided = !second && reach > form.divided_from;
    let [full, narrow] = form.leaflet.map(|x| x * cut.coarse);
    let width = if reach > full { (reach * 0.25).max(narrow) } else { (reach * 0.42).min(narrow).max(0.0024) };
    let pitch = if divided { 2.05 * reach * form.pinnule[0] } else { width / 0.93 };
    let stagger = rng.range(0.1, 0.5);
    for sgn in [1.0, -1.0] {
        let mut s = shoot.radius + pitch * (0.75 + if sgn > 0.0 { stagger } else { 0.0 });
        while s < len * 0.985 {
            let x = s / len;
            let i = ((x * steps as f32) as usize).min(steps - 1);
            let (at, main) = (pts[i].lerp(pts[i + 1], x * steps as f32 - i as f32), dirs[i]);
            let up = (shoot.up - main * shoot.up.dot(main)).normalize_or(Vec3::Y);
            let size = (0.72 + 0.28 * (x / 0.12).min(1.0)) * (1.0 - x.powf(form.pinna_tip)) + 0.07;
            let lean = form.lean * 0.55 + 0.45 * x * x + rng.range(-0.06, 0.06);
            let dir = (main.cross(up) * (sgn * lean.cos()) + main * lean.sin() + up * rng.range(-0.10, 0.10)).normalize();
            let l = reach * size * rng.range(0.93, 1.06);
            // The youngest tissue, at the tips, is the palest.
            let tone = green * rng.range(0.87, 1.12) * (Vec3::ONE + Vec3::new(0.30, 0.18, 0.0) * (x * (1.0 - cut.dry)));
            let sway = shoot.sway + 0.09 * x;
            if divided && l > 0.02 {
                let next = Shoot { at, dir, up, main, len: l, radius: shoot.radius * 0.45, sway };
                pinna(stem, blade, cut, &next, true, tone, rng);
            } else {
                let width = if divided { l * 0.35 } else { width * size.max(0.25).sqrt() };
                let lobes = if l > full { (l / narrow).round() as usize } else { 0 };
                Leaflet { at, dir, up, main, len: l, width, lobes, curl: 0.5 * cut.dry + rng.range(-0.05, 0.15) }.draw(blade, tone, sway);
            }
            s += pitch * size.max(0.2).powf(0.4);
        }
    }
    let (at, dir) = (pts[steps] - dirs[steps - 1] * 0.0005, dirs[steps - 1]);
    let up = (shoot.up - dir * shoot.up.dot(dir)).normalize_or(Vec3::Y);
    let end =
        Leaflet { at, dir, up, main: shoot.main, len: (reach * 0.12).max(0.003), width: (reach * 0.06).max(0.0015), lobes: 0, curl: 0.0 };
    end.draw(blade, green, shoot.sway + 0.09);
}

impl Leaflet {
    /// Joined to its midrib by its whole foot if it is simple, by half of it if it has lobes. Its margins are rolled under.
    fn draw(&self, m: &mut MeshData, green: Vec3, sway: f32) {
        let side = self.up.cross(self.dir).normalize_or(Vec3::X);
        let (side, half) = (if side.dot(self.main) < 0.0 { -side } else { side }, self.width * 0.5);
        let row = |v: f32, half: f32| {
            let at =
                self.at + self.dir * (self.len * v) + side * (self.len * 0.10 * v * v) - self.up * (self.len * (0.10 + self.curl) * v * v);
            Row { at, side, up: self.up, left: half, right: half }
        };
        let mut rows = vec![row(0.0, half * if self.lobes > 2 { 0.5 } else { 0.92 })];
        if self.lobes < 3 {
            rows.extend([row(0.45, half), row(0.82, half * 0.74)]);
        } else {
            for i in 0..self.lobes {
                for (f, wide) in [(0.62, 1.0), (1.0, 0.52)] {
                    let v = (i as f32 + f) / self.lobes as f32 * 0.96;
                    if i + 1 < self.lobes || f < 1.0 {
                        rows.push(row(v, half * wide * (1.0 - 0.85 * v.powf(2.6))));
                    }
                }
            }
        }
        rows.push(row(1.0, 0.0));
        lamina(m, &rows, -0.15, 1, |v, e| green * (0.90 + 0.16 * v + 0.05 * e.abs()), |v| sway + 0.03 * v);
    }
}

/// A frond still rolled up. Where the lowest pinnae are the largest, they stand beside the middle with coils of their own.
fn crozier(height: f32, thick: f32, form: &FernForm, look: &Look, rng: &mut LineageRng) -> (MeshData, MeshData) {
    let (mut stem, mut blade) = (MeshData::default(), MeshData::default());
    let nod = rng.range(-0.10, 0.10) * height;
    let path: Vec<Vec3> = (0..=8).map(|i| i as f32 / 8.0).map(|t| Vec3::new(0.0, height * t, nod * t * t)).collect();
    let coil = thick * rng.range(3.8, 4.6);
    scroll(&mut stem, &mut blade, &path, Vec3::Z, coil, thick, look, rng);
    if form.foot > 0.6 && form.widest < 0.2 {
        for sgn in [1.0, -1.0] {
            let t = rng.range(0.72, 0.84);
            let (from, out, up) =
                (Vec3::new(0.0, height * t, nod * t * t), height * rng.range(0.08, 0.14) * sgn, height * rng.range(0.12, 0.20));
            let path: Vec<Vec3> =
                (0..=6).map(|i| i as f32 / 6.0).map(|t| from + Vec3::new(out * (1.0 - (1.0 - t).powi(2)), up * t, 0.0)).collect();
            scroll(&mut stem, &mut blade, &path, Vec3::new(-0.8 * sgn, 0.0, 0.5), coil * rng.range(0.8, 1.0), thick * 0.68, look, rng);
        }
    }
    (stem, blade)
}

/// A stalk along `path` that ends in a coil turning over to the side `toward`, filled with small coils that are its pinnae.
#[allow(clippy::too_many_arguments)]
fn scroll(
    stem: &mut MeshData,
    blade: &mut MeshData,
    path: &[Vec3],
    toward: Vec3,
    coil: f32,
    thick: f32,
    look: &Look,
    rng: &mut LineageRng,
) {
    const ROUND: usize = 36;
    let foot = path.len() - 1;
    let ahead = (path[foot] - path[foot - 1]).normalize_or(Vec3::Y);
    let side = (toward - ahead * toward.dot(ahead)).normalize_or(Vec3::Z);
    let (x, middle) = (ahead.cross(side), path[foot] + side * coil);
    let mut pts = path.to_vec();
    for i in 1..=ROUND {
        let u = i as f32 / ROUND as f32;
        let (a, r) = (u * TAU * 1.7, coil * (1.0 - 0.8 * u));
        pts.push(middle + (ahead * a.sin() - side * a.cos()) * r);
    }
    let last = pts.len() - 1;
    let radii: Vec<f32> = (0..=last).map(|i| thick * (1.0 - 0.72 * (i.saturating_sub(foot) as f32 / ROUND as f32).powf(0.8))).collect();
    add_tube(stem, &pts, &radii, look.stalk, look.stalk.lerp(look.green, 0.6), 9, 0, true);

    for j in 0..13 {
        let u = 0.04 + 0.8 * j as f32 / 13.0;
        let i = foot + (u * ROUND as f32) as usize;
        let (p, ahead) = (pts[i], (pts[i + 1] - pts[i - 1]).normalize_or(ahead));
        let (inward, r0) = ((middle - p).normalize_or(side), coil * 0.36 * (1.0 - 0.62 * u) * rng.range(0.9, 1.1));
        for sgn in [1.0, -1.0] {
            let y = (inward * 0.8 + x * (sgn * 0.6)).normalize();
            let mut curl = vec![p];
            for k in 1..12 {
                let w = k as f32 / 11.0;
                let (a, r) = (w * TAU * 1.25, r0 * (1.0 - 0.6 * w));
                curl.push(p + x * (sgn * radii[i] * 1.1 * (k as f32 * 0.5).min(1.0)) + y * (r0 - r * a.cos()) + ahead * (r * a.sin()));
            }
            let thin: Vec<f32> = (0..12).map(|k| r0 * 0.30 * (1.0 - 0.6 * k as f32 / 11.0)).collect();
            twig(stem, &curl, &thin, look.hair.lerp(look.green, 0.4), look.green * 1.2, 5, 0.3);
            for k in 2..11 {
                let main = (curl[k + 1] - curl[k - 1]).normalize_or(ahead);
                let up = main.cross(x).normalize_or(inward);
                for z in [1.0, -1.0] {
                    let dir = (x * (0.8 * z) + main * 0.5 + up * 0.2).normalize();
                    let up = (up - dir * up.dot(dir)).normalize_or(inward);
                    let l = Leaflet { at: curl[k], dir, up, main, len: r0 * 0.55, width: r0 * 0.28, lobes: 0, curl: 0.5 };
                    l.draw(blade, look.green * rng.range(1.0, 1.5), 0.3);
                }
            }
        }
    }
    // Wool lies along the stalk and stands out all round the back of the coil.
    for k in 0..700 {
        let t = 0.95 * (k as f32 / 700.0).powf(0.7);
        let u = t * last as f32;
        let i = (u as usize).min(last - 1);
        let (p, d, a) = (pts[i].lerp(pts[i + 1], u - i as f32), (pts[i + 1] - pts[i]).normalize_or(ahead), k as f32 * GOLDEN);
        let out = if i >= foot {
            ((p - middle).normalize_or(side) * rng.range(0.25, 1.2) + x * rng.range(-0.9, 0.9)).normalize_or(x)
        } else {
            let y = d.cross(x).normalize_or(side);
            y * a.cos() + d.cross(y) * a.sin()
        };
        let out = (out - d * out.dot(d)).normalize_or(x);
        hair(
            stem,
            p + out * (radii[i] * 0.8),
            (out + d * 0.8).normalize(),
            out,
            thick * rng.range(0.5, 1.2),
            look.hair * rng.range(0.7, 1.5),
            0.45 * t,
        );
    }
}

/// The trunk of a tree fern: a slender core inside a thick coat of roots.
struct Trunk {
    height: f32,
    radius: f32,
    lean: Vec3,
    seed: u32,
}

impl Trunk {
    fn axis(&self, y: f32) -> Vec3 {
        let t = y / self.height;
        Vec3::Y * y + self.lean * (t * t.abs())
    }

    fn girth(&self, y: f32) -> f32 {
        let t = (y / self.height).clamp(0.0, 1.0);
        self.radius * (1.0 + 0.34 * (-y.max(0.0) / 0.22).exp() + 0.07 * smooth((t - 0.75) / 0.25))
    }

    /// How far the skin stands out at an angle and height, around 1.
    fn relief(&self, az: f32, y: f32) -> f32 {
        // The pattern repeats every two metres.
        let (u, v) = ((az / TAU).rem_euclid(1.0), y * 0.5);
        let roots = grad_ridged2_tile(u, v, 24, 9, 3, self.seed);
        let (near, _, id) = worley2_ext_tile(u, v, 9, 22, self.seed ^ 0xB055);
        let feet = (1.0 - near * 1.3).max(0.0) * (0.4 + 0.6 * id) * (0.35 + 0.65 * (y / self.height).clamp(0.0, 1.0));
        0.95 + 0.07 * roots + 0.10 * feet
    }

    /// A point `depth` of the way out to the skin.
    fn surface(&self, az: f32, y: f32, depth: f32) -> Vec3 {
        self.axis(y) + Vec3::new(az.sin(), 0.0, az.cos()) * (self.girth(y) * self.relief(az, y) * depth)
    }

    fn mesh(&self, recipe: &SpeciesRecipe, hair: Vec3, draft: bool, m: &mut MeshData) {
        let (step, sides) = if draft { (0.10, 24) } else { (0.02, 80) };
        let (foot, body, dome) = (-0.12, ((self.height + 0.12) / step) as usize + 4, 6);
        let level = |r: usize| {
            let t = r as f32 / (body - 1) as f32;
            if r < body {
                (foot + (self.height - foot) * t, 1.0, 0.0)
            } else {
                let a = (r + 1 - body) as f32 / (dome + 1) as f32 * TAU * 0.25;
                (self.height, a.cos(), a.sin() * self.radius * DOME)
            }
        };
        let turn = |s: usize| s as f32 / sides as f32 * TAU;
        let bark = Vec3::from_array(recipe.bark.base_color);
        let point = |r: usize, s: usize| {
            let (y, wide, lift) = level(r);
            let core = self.axis(y);
            core + (self.surface(turn(s), y, 1.0) - core) * wide + Vec3::Y * lift
        };
        let color = |r: usize, s: usize| {
            let (y, wide, _) = level(r);
            let c = bark * (0.45 + 6.0 * (self.relief(turn(s), y) - 0.95)).clamp(0.35, 1.25);
            c.lerp(hair * 0.6, (1.0 - wide).max(smooth((y - self.height + 0.18) / 0.18) * 0.7))
        };
        let around = (TAU * self.radius / 0.55).round().max(1.0);
        let uv = |r: usize, s: usize| Vec2::new(s as f32 / sides as f32 * around, (level(r).0 + level(r).2 - foot) / 0.55);
        let ends = [self.axis(foot), self.axis(self.height) + Vec3::Y * (self.radius * DOME * 1.01)];
        shell(m, body + dome, sides, ends, 0, point, color, uv, |r| 0.1 * (level(r).0 / self.height).clamp(0.0, 1.0));
    }
}

/// Rootlets that spring from one point and run down over a trunk of radius `r`, which lies behind the origin.
fn root_mat(r: f32, bark: Vec3, rng: &mut LineageRng) -> MeshData {
    let mut m = MeshData::default();
    for _ in 0..15 {
        let (fan, len) = (rng.signed() * 0.55, rng.range(0.09, 0.24));
        let (wave, loose, thin) = (rng.range(0.0, TAU), rng.range(0.003, 0.012), rng.range(0.0009, 0.0024));
        let pts: Vec<Vec3> = (0..=7)
            .map(|i| i as f32 / 7.0)
            .map(|t| {
                let x = (fan.sin() * len * t + (wave + t * 7.0).sin() * 0.006 * t).clamp(-0.8 * r, 0.8 * r);
                let lift = loose * (t * TAU * 0.5).sin() - 0.004 * t;
                Vec3::new(x, -len * fan.cos() * t, (r * r - x * x).sqrt() - r + lift)
            })
            .collect();
        let radii: Vec<f32> = (0..=7).map(|i| thin * (1.0 - 0.55 * i as f32 / 7.0)).collect();
        let c = bark * rng.range(0.6, 1.9) * Vec3::new(1.12, 1.0, 0.92);
        add_tube(&mut m, &pts, &radii, c, c * 0.8, 4, 0, true);
    }
    m.wind_weights.fill(0.0);
    m
}

/// What is left of an old frond: a stout foot that clasps the trunk and ends in dry fibres.
fn frond_foot(form: &FernForm, bark: Vec3, rng: &mut LineageRng) -> MeshData {
    let mut m = MeshData::default();
    let (len, thick, bow) = (rng.range(0.05, 0.11), form.stalk_radius * rng.range(0.95, 1.2), rng.range(0.4, 0.8));
    let pts: Vec<Vec3> =
        (0..=5).map(|i| i as f32 / 5.0).map(|t| Vec3::new(0.0, len * t * (0.55 + 0.45 * t), len * bow * t * (1.0 - 0.35 * t))).collect();
    let radii: Vec<f32> = (0..=5).map(|i| thick * (1.25 - 0.45 * i as f32 / 5.0)).collect();
    let hair_color = Vec3::from_array(form.hair_color);
    add_tube(&mut m, &pts, &radii, bark * 0.8, bark * rng.range(1.2, 2.0), 8, 0, true);
    for k in 0..40 {
        let t = (k as f32 / 40.0).sqrt();
        let ((p, d), a) = (along(&pts, t), k as f32 * GOLDEN);
        let y = d.cross(Vec3::X).normalize_or(Vec3::Y);
        let out = Vec3::X * a.cos() + y * a.sin();
        let base = p + out * (thick * (1.25 - 0.45 * t) * 0.8);
        hair(
            &mut m,
            base,
            (d + out * rng.range(0.2, 0.9)).normalize(),
            out,
            rng.range(0.012, 0.035),
            hair_color * rng.range(0.4, 1.1),
            0.0,
        );
    }
    m.wind_weights.fill(0.0);
    m
}

/// A brush of soft hairs from one point.
fn tuft(color: Vec3, rng: &mut LineageRng) -> MeshData {
    let mut m = MeshData::default();
    for k in 0..46 {
        let (a, open) = (k as f32 * GOLDEN, 0.9 * (k as f32 / 46.0).sqrt());
        let across = Vec3::new(a.cos(), 0.0, a.sin());
        let way = (Vec3::Y + across * open).normalize();
        hair(
            &mut m,
            Vec3::ZERO,
            way,
            (across - way * across.dot(way)).normalize_or(Vec3::X),
            rng.range(0.018, 0.045),
            color * rng.range(0.6, 1.4),
            0.0,
        );
    }
    m.wind_weights.fill(0.0);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_stands_reach_their_height_with_sound_meshes() {
        for text in [include_str!("../../../recipes/bracken_fern.toml"), include_str!("../../../recipes/tree_fern.toml")] {
            let recipe = SpeciesRecipe::from_toml(text).unwrap();
            for season in Season::ALL {
                let (graph, body, parts) = build(&recipe, recipe.default_seed, 1.0, season, true);
                for m in parts.iter().flat_map(|p| [&p.wood, &p.foliage]).chain([&body]) {
                    assert!(m.positions.iter().chain(&m.normals).all(|p| p.is_finite()), "{} in {season:?}", recipe.id);
                    assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()), "{} in {season:?}", recipe.id);
                }
                if season == Season::Summer {
                    let share = graph.bounds_max.y / recipe.growth.height;
                    assert!((0.8..1.25).contains(&share), "{} is {share} of its height", recipe.id);
                }
            }
        }
    }
}
