//! Woody grasses: a stand of tall jointed culms, bare below, with fine leafy branches from their upper joints.

use crate::families::add_tube;
use crate::grass::on_line;
use crate::parts::{Plant, Row, arch, lamina, shell, smooth_normals};
use glam::{Mat3, Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use sylva_core::{LineageRng, MeshData, PlantGraph, ProtoId, PrototypeMesh, Season, SpeciesRecipe};

/// How steeply a spray sets out when it is not turned, in radians above the horizon.
const RISE: f32 = 0.85;
/// Lengths of the sprays made as parts, as shares of the longest.
const SIZES: [f32; 3] = [1.0, 0.66, 0.38];

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0xCA9E);
    let (form, growth) = (&recipe.cane, &recipe.growth);
    // Every year's culms come up thicker and taller. Those of a young stand are thin, short-jointed and leafy from low down.
    let young = age.min(1.0);
    let height = growth.height * (0.25 + 0.75 * age);
    let thick = growth.trunk_radius * (0.3 + 0.7 * young);
    let internode = recipe.own("internode_length", form.internode) * (0.45 + 0.55 * young);
    let bare = growth.crown_base * (0.3 + 0.7 * young);
    let reach = form.branch_length * (0.45 + 0.55 * young);
    let nod = recipe.own("nod_angle", form.nod);
    let count = (recipe.own("culm_count", form.culms as f32) * (0.35 + 0.65 * young)).round().max(1.0) as usize;
    let stand = (growth.crown_radius * (0.4 + 0.6 * young) - reach * 0.65).max(growth.crown_radius * 0.2);

    let leaf = Leaf {
        long: recipe.foliage.leaf_length,
        wide: recipe.foliage.leaf_width,
        color: recipe.foliage.color_for_season(season),
        // Last year's leaves turn yellow as the new ones open.
        yellow: if season == Season::Spring { 0.07 } else { 0.0 },
    };
    let twigs = Vec3::from_array(recipe.bark.upper_color);
    let kinds = if draft { 1 } else { 3 };
    let mut sprays: Vec<Vec<ProtoId>> = Vec::new();
    for (i, size) in SIZES.iter().enumerate() {
        let mut parts = Vec::new();
        for k in 0..kinds {
            let mut r = plant.lineage.child((i * 8 + k) as u32, 0x5B4A).rng(1);
            let (wood, leaves) = spray(reach * size, &leaf, twigs, draft, &mut r);
            parts.push(plant.part("Spray", wood, leaves, MeshData::default()));
        }
        sprays.push(parts);
    }
    let husks: Vec<ProtoId> = (0..if form.sheaths > 0 { kinds } else { 0 })
        .map(|k| {
            let mut r = plant.lineage.child(k as u32, 0x54EA).rng(1);
            let mesh = sheath(thick, Vec3::from_array(form.sheath_color), None, &mut r);
            plant.part("Sheath", MeshData::default(), MeshData::default(), mesh)
        })
        .collect();

    let green = Vec3::from_array(form.color);
    let sides = if draft { 8 } else { 20 };
    let mut feet = vec![Vec3::ZERO];
    while feet.len() < count {
        feet.push(free_spot(&feet, stand, &mut rng));
    }
    for (i, &foot) in feet.iter().enumerate() {
        let edge = foot.length() / stand;
        let out = foot.normalize_or(Vec3::X);
        let vigour = if i == 0 { 1.0 } else { rng.range(0.72, 1.0) };
        let (sort, tone) = (rng.next_f32(), rng.range(0.88, 1.12));
        // This year's culms are dark with fresh white rings, the oldest yellow.
        let fresh = sort < 0.3;
        let old = sort > 1.0 - form.aged;
        let color = if fresh {
            Vec3::from_array(form.fresh_color)
        } else if old {
            green.lerp(Vec3::from_array(form.aged_color), rng.range(0.35, 1.0))
        } else {
            green
        };
        let culm = Culm {
            height: height * vigour * 1.03,
            radius: thick * vigour.powf(1.2) * if i == 0 { 1.0 } else { rng.range(0.88, 1.1) },
            internode,
            // Culms at the edge lean toward the light, and their tops hang outward.
            lean: out * (edge * rng.range(0.02, 0.09)) + Vec3::new(rng.signed(), 0.0, rng.signed()) * 0.02,
            toward: (out + Vec3::new(rng.signed(), 0.0, rng.signed()) * 1.1).normalize_or(Vec3::X),
            nod: nod * rng.range(0.6, 1.2),
            // At the edge they also keep their branches from lower down.
            bare: bare * rng.range(0.95 - 0.28 * edge, 1.1),
            groove: form.groove,
            color: color * tone,
            ring: Vec3::from_array(recipe.bark.crevice_color),
            bloom: form.bloom * if fresh { 1.0 } else if sort < 0.5 { 0.35 } else { 0.0 },
        };
        let from = plant.body.positions.len();
        let joints = culm.build(&mut plant.body, foot, sides, &mut rng);
        let sunk = (foot, culm.radius);
        plant.cane(std::iter::once(sunk).chain(joints.iter().map(|j| (j.at, j.r))), from);
        for (j, joint) in joints.iter().enumerate() {
            let up = (joint.t - culm.bare) / (1.0 - culm.bare);
            if up < 0.0 {
                if !husks.is_empty() && !old && j < form.sheaths as usize && rng.chance(0.45) {
                    let turn = rng.range(0.0, TAU);
                    wrap(&mut plant, husks[j % husks.len()], joint, turn, joint.r / thick, &mut rng);
                }
                continue;
            }
            let size = reach * (0.7 + 0.3 * (up / 0.12).min(1.0)) * (0.18 + 0.82 * (1.0 - up).powf(0.6));
            for b in 0..form.branches {
                // The two strongest stand either side of the hollow; more of them spread round the joint.
                let apart = if b == 0 { -0.35 } else { (0.45 + 0.35 * ((b - 1) / 2) as f32) * if b % 2 == 1 { 1.0 } else { -1.0 } };
                let out = Quat::from_axis_angle(joint.dir, apart + rng.range(-0.3, 0.3)) * joint.side;
                let want = size / (1.0 + 0.47 * b as f32) * rng.range(0.75, 1.15);
                let near = |s: f32| (want / (reach * s)).ln().abs();
                let k = (0..SIZES.len()).min_by(|&p, &q| near(SIZES[p]).total_cmp(&near(SIZES[q]))).unwrap_or(0);
                let part = sprays[k][rng.range_u32(0, kinds as u32 - 1) as usize];
                let start = joint.dir * RISE.cos() + out * RISE.sin();
                let at = joint.at + out * (joint.r * 0.7) + joint.dir * (joint.r * 0.2);
                hang(&mut plant, part, at, start, out, (want / (reach * SIZES[k])).clamp(0.7, 1.25), &mut rng);
                plant.borne(Some(joint.at));
            }
        }
        // The culm itself ends in a leafy twig.
        if let Some(tip) = joints.last() {
            let part = sprays[SIZES.len() - 1][i % kinds];
            hang(&mut plant, part, tip.at, tip.dir, culm.toward, 0.8, &mut rng);
        }
    }

    if season == Season::Spring && age > 0.5 {
        let husks: Vec<ProtoId> = (0..kinds + 1)
            .map(|k| {
                let mut r = plant.lineage.child(k as u32, 0x5400).rng(1);
                let mesh = sheath(thick, Vec3::from_array(form.sheath_color), Some(form.blotches), &mut r);
                plant.part("ShootSheath", MeshData::default(), MeshData::default(), mesh)
            })
            .collect();
        for _ in 0..2 + count / 6 {
            let foot = free_spot(&feet, stand, &mut rng);
            feet.push(foot);
            let radius = thick * rng.range(0.75, 1.0);
            shoot(&mut plant, foot, radius * rng.range(8.0, 36.0), radius, &husks, thick, &mut rng);
        }
    }
    plant.finish(thick)
}

/// A place in the stand away from the others.
fn free_spot(taken: &[Vec3], stand: f32, rng: &mut LineageRng) -> Vec3 {
    let mut best = (Vec3::ZERO, -1.0);
    for _ in 0..4 {
        let (u, a) = (stand * rng.next_f32().sqrt(), rng.range(0.0, TAU));
        let p = Vec3::new(a.sin(), 0.0, a.cos()) * u;
        let room = taken.iter().map(|q| q.distance(p)).fold(f32::INFINITY, f32::min);
        if room > best.1 {
            best = (p, room);
        }
    }
    best.0
}

struct Culm {
    height: f32,
    radius: f32,
    /// Length of the longest internode.
    internode: f32,
    /// Sideways part of the direction it sets out in.
    lean: Vec3,
    /// Heading of the top as it bends over, and how far it bends.
    toward: Vec3,
    nod: f32,
    /// Share of the height below the first branch.
    bare: f32,
    groove: f32,
    color: Vec3,
    /// Colour of the scars at the joints.
    ring: Vec3,
    bloom: f32,
}

/// A joint of a culm, or its tip.
struct Joint {
    at: Vec3,
    dir: Vec3,
    /// The side its branches are on.
    side: Vec3,
    r: f32,
    /// Share of the culm's length below it.
    t: f32,
}

/// One loop of a culm's skin; `flank` is the angle of its hollow.
struct Ring {
    at: Vec3,
    dir: Vec3,
    r: f32,
    color: Vec3,
    groove: f32,
    flank: f32,
}

impl Culm {
    fn thickness(&self, t: f32) -> f32 {
        (self.radius * (1.0 - 0.93 * t.powf(1.45))).max(0.0016)
    }

    /// Lengths of the internodes from the ground up: short at the foot, longest at a third of the way, then ever shorter.
    fn internodes(&self) -> Vec<f32> {
        let n = ((self.height / (0.655 * self.internode)).round() as usize).clamp(8, 90);
        let shape = |i: usize| {
            let u = (i as f32 + 0.5) / n as f32;
            if u < 0.37 { 0.24 + 0.76 * (PI * 0.5 * u / 0.37).sin().powf(0.9) } else { 1.0 - 0.87 * ((u - 0.37) / 0.63).powf(1.25) }
        };
        let sum: f32 = (0..n).map(shape).sum();
        (0..n).map(|i| shape(i) * self.height / sum).collect()
    }

    /// Adds the culm to `m` and returns its joints from the ground up, the tip last.
    fn build(&self, m: &mut MeshData, foot: Vec3, sides: usize, rng: &mut LineageRng) -> Vec<Joint> {
        const SUNK: f32 = 0.06;
        let lengths = self.internodes();
        let n = lengths.len();
        // Straight from joint to joint.
        let (mut pts, mut dirs, mut ts) = (vec![foot - Vec3::Y * SUNK], Vec::new(), vec![0.0f32]);
        for (i, &len) in lengths.iter().enumerate() {
            let mid = ts[i] + 0.5 * len / self.height;
            let bend = self.nod * ((mid - 0.45) / 0.55).max(0.0).powi(2);
            let dir = (Vec3::Y * bend.cos() + self.toward * bend.sin() + self.lean).normalize();
            pts.push(pts[i] + dir * len);
            dirs.push(dir);
            ts.push(ts[i] + len / self.height);
        }
        // All branches of a culm lie in one plane, to one side and the other in turn.
        let a = rng.range(0.0, TAU);
        let plane = Vec3::new(a.cos(), 0.0, a.sin());
        let across = |dir: Vec3| (plane - dir * plane.dot(dir)).normalize_or(Vec3::X);
        let flank = |j: usize| if j % 2 == 1 { PI } else { 0.0 };
        // Where buds sit the hollow is deep; further down a culm is only a little flat.
        let hollow = |j: usize| if ts[j] > self.bare - 0.06 { self.groove } else { self.groove * 0.15 };

        let first = Ring { at: pts[0], dir: dirs[0], r: self.thickness(0.0) * 1.02, color: self.color * 0.6, groove: 0.0, flank: 0.0 };
        let (mut rings, mut joints) = (vec![first], Vec::new());
        for j in 1..n {
            let (at, dir, r) = (pts[j], (dirs[j - 1] + dirs[j]).normalize(), self.thickness(ts[j]));
            let e = (r * 0.17).min(lengths[j - 1].min(lengths[j]) * 0.12);
            let tone = self.color * rng.range(0.95, 1.05);
            let white = tone.lerp(Vec3::new(0.55, 0.60, 0.50), self.bloom);
            let scar = self.ring.lerp(tone, 0.2);
            // Going up: skin, white wax, the sharp scar of the sheath, a dark hollow, the blunt ridge, skin.
            let below = [(-3.4, 0.985, tone, 1.0), (-3.0, 0.99, white, 1.0), (-0.5, 1.0, white, 0.4), (-0.2, 1.055, scar * 1.2, 0.0)];
            let above = [(0.15, 1.05, scar, 0.0), (0.5, 0.995, scar, 0.0), (1.5, 1.05, tone * 0.8, 0.3), (3.4, 1.0, tone * 0.93, 1.0)];
            let waxed = self.bloom > 0.0;
            for (k, (up, wide, color, deep)) in below.into_iter().enumerate() {
                if k != 1 || waxed {
                    let groove = hollow(j - 1) * deep;
                    rings.push(Ring { at: at + dir * (e * up), dir, r: r * wide, color, groove, flank: flank(j - 1) });
                }
            }
            for (up, wide, color, deep) in above {
                rings.push(Ring { at: at + dir * (e * up), dir, r: r * wide, color, groove: hollow(j) * deep, flank: flank(j) });
            }
            joints.push(Joint { at, dir, side: across(dir) * flank(j).cos(), r, t: ts[j] });
        }
        let (tip, dir, r) = (pts[n], dirs[n - 1], self.thickness(1.0));
        rings.push(Ring { at: tip, dir, r, color: self.color, groove: 0.0, flank: 0.0 });
        joints.push(Joint { at: tip - dir * 0.004, dir, side: across(dir), r, t: 1.0 });

        let point = |i: usize, s: usize| {
            let ring = &rings[i];
            let x = across(ring.dir);
            let z = ring.dir.cross(x);
            // Corners stand closer together where the hollows are.
            let even = s as f32 * TAU / sides as f32;
            let a = even - 0.15 * (2.0 * even).sin();
            let off = (a - ring.flank + PI).rem_euclid(TAU) - PI;
            let r = ring.r * (1.0 - ring.groove * (-(off / 0.4).powi(2)).exp());
            ring.at + (x * a.cos() + z * a.sin()) * r
        };
        let round = TAU * self.radius;
        let mut walked = 0.0;
        let up: Vec<f32> = (0..rings.len())
            .map(|i| {
                walked += if i > 0 { rings[i].at.distance(rings[i - 1].at) } else { 0.0 };
                walked
            })
            .collect();
        shell(
            m,
            rings.len(),
            sides,
            [rings[0].at, tip + dir * r],
            0,
            point,
            |i, _| rings[i].color,
            |i, s| Vec2::new(s as f32 / sides as f32, up[i] / round),
            |i| 0.45 * up[i] / walked,
        );
        joints
    }
}

/// Places a spray whose foot is at `at` and that sets out along `start`; it keeps drooping toward the ground.
fn hang(plant: &mut Plant, part: ProtoId, at: Vec3, start: Vec3, out: Vec3, scale: f32, rng: &mut LineageRng) {
    let flat = Vec3::new(start.x, 0.0, start.z);
    let ahead = if flat.length() > 0.05 { flat } else { Vec3::new(out.x, 0.0, out.z) };
    let ahead = ahead.normalize_or(Vec3::X);
    let slope = start.y.atan2(start.dot(ahead));
    let turn = Quat::from_rotation_y(ahead.x.atan2(ahead.z)) * Quat::from_rotation_x(RISE - slope);
    plant.place(part, at, turn, scale, rng.range(-0.8, 0.8), rng.range(0.0, TAU));
}

/// Puts a sheath round a culm just above a joint.
fn wrap(plant: &mut Plant, part: ProtoId, joint: &Joint, turn: f32, scale: f32, rng: &mut LineageRng) {
    let out = Quat::from_axis_angle(joint.dir, turn) * joint.side;
    let facing = Quat::from_mat3(&Mat3::from_cols(joint.dir.cross(out), joint.dir, out));
    plant.place(part, joint.at + out * (joint.r * 0.9), facing, scale, rng.range(-0.6, 0.6), rng.range(0.0, TAU));
    plant.borne(Some(joint.at));
}

struct Leaf {
    long: f32,
    wide: f32,
    color: Vec3,
    /// Share of the leaves that are yellow.
    yellow: f32,
}

/// A leafy branch in the YZ plane, its foot at the origin: twigs to either side in a flat spray that droops at the end.
fn spray(len: f32, leaf: &Leaf, color: Vec3, draft: bool, rng: &mut LineageRng) -> (MeshData, MeshData) {
    let mut s = Spray { wood: MeshData::default(), leaves: MeshData::default(), leaf, color, draft };
    let steps = 14;
    let mut pts = arch(RISE, rng.range(1.2, 1.7), 1.25, len, steps);
    let sway = rng.range(-0.12, 0.12) * len;
    let share = |i: usize| i as f32 / steps as f32;
    for (i, p) in pts.iter_mut().enumerate() {
        p.x = sway * share(i).powi(2);
    }
    let radius = |t: f32| (0.0004 + 0.0030 * len) * (1.0 - t) + 0.0008;
    let radii: Vec<f32> = (0..=steps).map(|i| radius(share(i))).collect();
    add_tube(&mut s.wood, &pts, &radii, color, color * 1.1, 5, 0, true);
    let twigs = ((len / 0.085).round() as usize).max(3);
    let mut flank = if rng.chance(0.5) { 1.0 } else { -1.0 };
    for k in 0..twigs {
        let t = 0.16 + 0.80 * (k as f32 + rng.range(0.0, 0.4)) / twigs as f32;
        let (p, d) = on_line(&pts, t);
        let long = (0.10 + 0.24 * len.powf(0.6) * (1.0 - 0.75 * t)) * rng.range(0.75, 1.2);
        let toward = d * 0.8 + Vec3::X * (flank * 0.75) + Vec3::Y * rng.range(-0.05, 0.25);
        s.twig(p, toward, long, radius(t) * 0.6, long > 0.2, rng);
        flank = -flank;
    }
    let (tip, d) = on_line(&pts, 1.0);
    s.twig(tip - d * 0.001, d, 0.07, 0.0008, false, rng);
    (s.wood, s.leaves)
}

struct Spray<'a> {
    wood: MeshData,
    leaves: MeshData,
    leaf: &'a Leaf,
    color: Vec3,
    draft: bool,
}

impl Spray<'_> {
    /// A thin twig that sinks toward its end, where its leaves stand; a longer one forks twice.
    fn twig(&mut self, from: Vec3, toward: Vec3, len: f32, r: f32, forks: bool, rng: &mut LineageRng) {
        const STEPS: usize = 5;
        let r = r.max(0.0007);
        let (mut p, mut d) = (from, toward.normalize_or(Vec3::Z));
        let mut pts = vec![p];
        for i in 0..STEPS {
            d = (d - Vec3::Y * (0.10 + 0.04 * i as f32)).normalize_or(Vec3::NEG_Y);
            p += d * (len / STEPS as f32);
            pts.push(p);
        }
        let radii: Vec<f32> = (0..=STEPS).map(|i| r * (1.0 - 0.09 * i as f32)).collect();
        add_tube(&mut self.wood, &pts, &radii, self.color, self.color * 1.15, 3, 0, false);
        let beside = |e: Vec3| e.cross(Vec3::Y).normalize_or(Vec3::X);
        if forks {
            for (t, flank) in [(0.30, 1.0), (0.58, -1.0)] {
                let (q, e) = on_line(&pts, t);
                self.twig(q, e * 0.75 + beside(e) * (flank * 0.7), len * 0.42, 0.0008, false, rng);
            }
        }
        let count = ((len / 0.032).round() as usize).clamp(3, 6);
        let mut flank = if rng.chance(0.5) { 1.0 } else { -1.0 };
        for k in 0..count {
            let t = 1.0 - 0.6 * (1.0 - (k + 1) as f32 / count as f32);
            let (q, e) = on_line(&pts, t.min(0.985));
            let apart = if k + 1 == count { 0.0 } else { rng.range(0.45, 0.80) };
            let way = e * apart.cos() + beside(e) * (flank * apart.sin()) - Vec3::Y * rng.range(0.05, 0.45);
            self.leaf(q, way.normalize_or(Vec3::NEG_Y), rng);
            flank = -flank;
        }
    }

    /// One leaf: a short stalk, widest at a quarter of its length, then a long fine point.
    fn leaf(&mut self, at: Vec3, way: Vec3, rng: &mut LineageRng) {
        const OUTLINE: [(f32, f32); 8] =
            [(0.0, 0.08), (0.035, 0.10), (0.11, 0.66), (0.25, 1.0), (0.45, 0.94), (0.66, 0.66), (0.84, 0.30), (1.0, 0.0)];
        let size = rng.range(0.68, 1.15);
        let len = self.leaf.long * size;
        let half = 0.5 * self.leaf.wide * size.powf(0.7) * rng.range(0.9, 1.1);
        let up = Quat::from_axis_angle(way, rng.range(-0.55, 0.55)) * (Vec3::Y - way * way.y).normalize_or(way.any_orthonormal_vector());
        let side = up.cross(way);
        let sag = rng.range(0.08, 0.30) * len;
        let rows: Vec<Row> = OUTLINE
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.draft || matches!(*i, 0 | 3 | 5 | 7))
            .map(|(_, &(v, w))| Row { at: at + way * (len * v) - Vec3::Y * (sag * v * v), side, up, left: half * w, right: half * w })
            .collect();
        let color = if rng.chance(self.leaf.yellow) { Vec3::new(0.40, 0.32, 0.05) } else { self.leaf.color } * rng.range(0.8, 1.2);
        lamina(&mut self.leaves, &rows, 0.16, 1, |t, s| color * (0.94 + 0.12 * t + 0.04 * s.abs()), |t| 0.4 + 0.6 * t);
    }
}

/// The husk of a joint for a culm of radius `r`, its foot at the origin and the culm behind it. A dry one stands off at the
/// tip; one on a new shoot lies close, with `blotches`.
fn sheath(r: f32, color: Vec3, blotches: Option<f32>, rng: &mut LineageRng) -> MeshData {
    const N: usize = 10;
    const FOOT: f32 = 0.9;
    let mut m = MeshData::default();
    let color = color * rng.range(0.85, 1.15);
    let dark = Vec3::new(0.085, 0.040, 0.028);
    let (tall, reach) = if blotches.is_some() { (5.2 * r, 2.75) } else { (6.5 * r, 2.2) };
    let (loose, skew) = (rng.range(0.4, 1.6), rng.range(-0.25, 0.25));
    for i in 0..=N {
        // It comes out of the culm at once, so that its lower edge is a clean ring.
        let v = if i == 0 { 0.0 } else { (i as f32 / N as f32 - 0.09).max(0.012) / 0.91 };
        for k in 0..=N {
            let s = k as f32 / N as f32 * 2.0 - 1.0;
            let a = s * reach * (1.0 - v.powf(1.6)).max(0.02) + skew * v;
            let off = match blotches {
                _ if i == 0 => FOOT,
                Some(_) => 1.06 - 0.26 * v,
                None => 1.09 + loose * (v - 0.35).max(0.0).powi(2),
            };
            // The thin margins stay pale.
            let covered = blotches.unwrap_or(0.0) * (0.45 + 0.8 * v) * if s.abs() > 0.9 { 0.1 } else { rng.range(0.35, 1.4) };
            m.positions.push(Vec3::new(a.sin() * off * r, v * tall, a.cos() * off * r - FOOT * r));
            m.normals.push(Vec3::ZERO);
            m.uvs.push(Vec2::new(k as f32 / N as f32, v));
            m.colors.push(color.lerp(dark, covered.min(0.95)) * if k % 2 == 0 { 1.0 } else { 0.88 });
            m.wind_weights.push(0.05);
            m.mat_ids.push(2);
        }
    }
    let wide = N as u32 + 1;
    for i in 0..N as u32 {
        for k in 0..N as u32 {
            let a = i * wide + k;
            m.indices.extend([a, a + 1, a + wide + 1, a, a + wide + 1, a + wide]);
        }
    }
    smooth_normals(&mut m, 0, 0);
    m
}

/// A new shoot: a pointed cone, all of it wrapped in overlapping sheaths made for a culm of radius `made_for`.
fn shoot(plant: &mut Plant, foot: Vec3, tall: f32, radius: f32, sheaths: &[ProtoId], made_for: f32, rng: &mut LineageRng) {
    const STEPS: usize = 9;
    let lean = Vec3::new(rng.signed(), 0.0, rng.signed()) * 0.06;
    let core = |u: f32| foot + (Vec3::Y + lean * u) * (tall * u);
    let mut pts = vec![foot - Vec3::Y * 0.06];
    let mut radii = vec![radius * 0.8];
    for i in 0..=STEPS {
        let u = i as f32 / STEPS as f32;
        pts.push(core(u));
        radii.push((radius * (1.0 - u)).max(0.0012));
    }
    let pale = Vec3::new(0.30, 0.25, 0.10);
    let from = plant.body.positions.len();
    add_tube(&mut plant.body, &pts, &radii, pale, pale, 12, 0, true);
    plant.cane(pts.into_iter().zip(radii), from);
    let first = rng.range(0.0, TAU);
    // The lowest sheath starts in the soil.
    let mut y = -0.02;
    for k in 0..40 {
        let u = y / tall;
        if u > 0.93 {
            break;
        }
        let dir = (Vec3::Y + lean * (2.0 * u)).normalize();
        let r = radius * (1.0 - u.max(0.0));
        let side = dir.any_orthonormal_vector();
        let joint = Joint { at: core(u), dir, side, r, t: u };
        let turn = first + k as f32 * PI + rng.range(-0.3, 0.3);
        wrap(plant, sheaths[k % sheaths.len()], &joint, turn, r / made_for, rng);
        y += 2.0 * r + 0.004;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn culms_reach_their_height_and_internodes_are_longest_at_a_third() {
        let culm = Culm {
            height: 15.0,
            radius: 0.043,
            internode: 0.38,
            lean: Vec3::ZERO,
            toward: Vec3::X,
            nod: 0.0,
            bare: 0.6,
            groove: 0.13,
            color: Vec3::ONE,
            ring: Vec3::ONE,
            bloom: 1.0,
        };
        let lengths = culm.internodes();
        let longest = (0..lengths.len()).max_by(|&a, &b| lengths[a].total_cmp(&lengths[b])).unwrap();
        assert!((0.3..0.45).contains(&(longest as f32 / lengths.len() as f32)));
        assert!((0.33..0.43).contains(&lengths[longest]), "{}", lengths[longest]);
        let mut m = MeshData::default();
        let joints = culm.build(&mut m, Vec3::ZERO, 20, &mut sylva_core::LineageId::root(1).rng(1));
        assert!((joints.last().unwrap().at.y - 14.94).abs() < 0.02);
        assert!(joints.iter().all(|j| j.r > 0.0) && m.indices.len() > 1000);
    }
}
