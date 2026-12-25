//! Vines on a wall: creepers that cling to it, and twiners trained along it. The wall's face is the plane z = 0; the plant
//! grows in front of it, from the ground at y = 0.

use crate::bark_mesh::compute_rmf_frames;
use crate::families::add_tube;
use crate::leaf_mesh::transform_mesh;
use crate::noise::{grad_fbm2_tile, worley2_ext_tile};
use crate::parts::{Plant, Row, along, arch, is_growing, lamina, shell, smooth_normals};
use crate::prototypes::{leaf_tint, sample_poly};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use sylva_core::{BoneId, BranchId, LineageRng, MeshData, PlantGraph, ProtoId, PrototypeMesh, Season, SpeciesRecipe, VineForm, VineHabit};

const GOLDEN: f32 = 2.399_963;
/// Main veins of a lobed leaf: angles from the direction of its tip, the same on both sides.
const VEINS: [f32; 3] = [0.0, 1.147, 1.938];
/// Distance between the points of a creeping stem.
const STEP: f32 = 0.05;

/// What all parts of one plant have in common.
struct Look<'a> {
    recipe: &'a SpeciesRecipe,
    form: &'a VineForm,
    season: Season,
    draft: bool,
    age: f32,
    /// Share of its final spread that the plant has reached.
    reach: f32,
    /// Height, and half the width, that a grown plant covers.
    tall: f32,
    wide: f32,
    leaf: Vec3,
    /// Colour of the newest leaves.
    fresh: Vec3,
    bark: Vec3,
    /// Share of the leaves that have not fallen.
    keep: f32,
}

/// The meshes of one part.
#[derive(Default)]
struct Bits {
    wood: MeshData,
    leaves: MeshData,
    accent: MeshData,
}

impl Bits {
    fn into_part(self, plant: &mut Plant, name: &str) -> ProtoId {
        plant.part(name, self.wood, self.leaves, self.accent)
    }
}

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0x71E5);
    let f = &recipe.foliage;
    let leaf = f.color_for_season(season);
    let fresh = match (f.deciduous, is_growing(season)) {
        (true, true) => Vec3::new(1.35, 1.2, 1.1),
        (true, false) => Vec3::ONE,
        (false, true) => Vec3::new(2.6, 2.3, 1.4),
        (false, false) => Vec3::new(1.5, 1.4, 1.1),
    };
    let l = Look {
        recipe,
        form: &recipe.vine,
        season,
        draft,
        age,
        reach: (0.22 + 0.78 * age).min(1.0),
        tall: recipe.growth.height,
        wide: recipe.growth.crown_radius,
        leaf,
        fresh: leaf * fresh,
        bark: Vec3::from_array(recipe.bark.base_color),
        keep: if f.deciduous { season.leaf_density_mult() } else { 1.0 },
    };
    let foot = match l.form.habit {
        VineHabit::Cling => cling(&l, &mut plant, &mut rng),
        VineHabit::Twine => twine(&l, &mut plant, &mut rng),
    };
    if l.form.support {
        let part = plant.part("Wall", MeshData::default(), MeshData::default(), wall(&l, &mut rng));
        plant.place(part, Vec3::ZERO, Quat::IDENTITY, 1.0, 0.0, 0.0);
        // No branch carries the wall, so the wind leaves it alone.
        if let (Some(host), Some(bone)) = (plant.graph.organs.host_branch.last_mut(), plant.graph.organs.bone_id.last_mut()) {
            (*host, *bone) = (BranchId(u32::MAX), BoneId(0));
        }
    }
    let (mut graph, body, parts) = plant.finish(recipe.growth.trunk_radius);
    // The axis stands where the trunk does.
    graph.branches.pos.iter_mut().for_each(|p| *p += foot);
    (graph, body, parts)
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Rotation of a leaf that points along the unit vector `dir` with its upper side toward `face`.
fn facing(dir: Vec3, face: Vec3) -> Quat {
    let up = (face - dir * face.dot(dir)).normalize_or(dir.any_orthonormal_vector());
    Quat::from_mat3(&Mat3::from_cols(up.cross(dir), up, dir))
}

fn put(m: &mut MeshData, mut part: MeshData, turn: Quat, at: Vec3) {
    transform_mesh(&mut part, Mat4::from_rotation_translation(turn, at));
    m.append(&part);
}

/// The same curve with `fine` points for each one.
fn smooth(pts: &[Vec3], fine: usize) -> Vec<Vec3> {
    let n = pts.len() - 1;
    (0..=n * fine).map(|i| {
        let k = (i / fine).min(n - 1);
        sylva_core::curve_at(pts, k, i as f32 / fine as f32 - k as f32).0
    }).collect()
}

/// Turns the tube just added since `v0` into a leaf stalk: one place on the leaf's picture, where the veins meet.
fn stalk(m: &mut MeshData, pts: &[Vec3], r: f32, color: Vec3) {
    let v0 = m.uvs.len();
    add_tube(m, pts, &vec![r; pts.len()], color, color, 3, 1, false);
    m.uvs[v0..].fill(Vec2::new(0.5, 0.29));
}

/// A woody stem with its seam toward the wall. `flute` is the depth of its hollows and how far they turn, in radians per metre.
fn stem(m: &mut MeshData, pts: &[Vec3], radii: &[f32], sides: usize, flute: [f32; 2], color: Vec3) {
    let frames = compute_rmf_frames(pts, Vec3::Z);
    let last = pts.len() - 1;
    let mut run = vec![0.0f32];
    for w in pts.windows(2) {
        run.push(run[run.len() - 1] + w[0].distance(w[1]));
    }
    let phase = pts[0].x * 7.0;
    let rib = |r: usize, s: usize| {
        let a = s as f32 / sides as f32 * TAU - flute[1] * run[r] + phase;
        1.0 + flute[0] * (0.6 * (3.0 * a).sin() + 0.4 * (2.0 * a + 1.3).sin() + 0.25 * (5.0 * a + 0.4).sin())
    };
    let point = |r: usize, s: usize| {
        let a = PI + s as f32 / sides as f32 * TAU;
        pts[r] + (frames[r].1 * a.cos() + frames[r].2 * a.sin()) * (radii[r] * rib(r, s))
    };
    // Bark at its true scale, but once round a thick stem.
    let round = TAU * radii[0];
    let tile = round.max(0.25);
    let ends = [pts[0] - frames[0].0 * (radii[0] * 0.4), pts[last] + frames[last].0 * radii[last]];
    shell(
        m, last + 1, sides, ends, 0, point,
        |r, s| color * (1.0 + 1.6 * (rib(r, s) - 1.0)).clamp(0.6, 1.3),
        |r, s| Vec2::new(s as f32 / sides as f32 * round / tile, run[r] / tile),
        |r| 0.05 * r as f32 / last as f32,
    );
}

/// A small round body from `foot` along the unit vector `dir`, `stretch` times as long as wide.
fn bead(m: &mut MeshData, foot: Vec3, dir: Vec3, r: f32, stretch: f32, colors: [Vec3; 2]) {
    let (x, z) = dir.any_orthonormal_pair();
    let long = 2.0 * r * stretch;
    let rows = [(0.13f32, 0.66f32), (0.52, 1.0), (0.87, 0.64)];
    let point = |i: usize, s: usize| {
        let a = s as f32 / 6.0 * TAU;
        foot + dir * (long * rows[i].0) + (x * a.cos() + z * a.sin()) * (r * rows[i].1)
    };
    let color = |i: usize, _: usize| colors[0].lerp(colors[1], i as f32 * 0.5);
    shell(m, 3, 6, [foot, foot + dir * long], 2, point, color, |i, s| Vec2::new(s as f32 / 6.0, i as f32 * 0.3), |_| 0.9);
}

// ---------------------------------------------------------------------------------------------- undivided leaves

/// Right half of a lobed leaf's edge from the tip to the notch at the stalk, which is the origin. `bay` deepens the bays,
/// `ear` pulls out the two lobes beside the stalk.
fn lobed_edge(bay: f32, ear: f32) -> Vec<Vec2> {
    let v = Vec2::new;
    vec![
        v(0.0, 1.0),
        v(0.075, 0.865),
        v(0.165, 0.74 - 0.03 * bay),
        v(0.33, 0.62).lerp(v(0.215, 0.50), bay),
        v(0.46, 0.525).lerp(v(0.36, 0.425), bay),
        v(0.61, 0.42),
        v(0.73, 0.33),
        v(0.705, 0.18),
        v(0.64, 0.04).lerp(v(0.53, 0.05), ear),
        v(0.50 + 0.08 * ear, -0.13 - 0.03 * ear),
        v(0.46, -0.25),
        v(0.33, -0.34),
        v(0.17, -0.28),
        v(0.045, -0.10),
    ]
}

/// The same for the unlobed leaf of a flowering shoot, with a wedge-shaped foot.
fn plain_edge() -> Vec<Vec2> {
    [(0.0, 1.0), (0.045, 0.90), (0.12, 0.76), (0.22, 0.60), (0.30, 0.45), (0.33, 0.31), (0.28, 0.17), (0.16, 0.065), (0.03, 0.006)]
        .map(|(x, y)| Vec2::new(x, y))
        .to_vec()
}

/// A leaf inside `edge`: stalk at the origin, tip along `+Z`, upper side `+Y`. No two halves are quite alike.
fn blade(edge: &[Vec2], length: f32, width: f32, tint: Vec3, draft: bool, rng: &mut LineageRng) -> MeshData {
    let rings = if draft { 1 } else { 3 };
    let foot = edge.iter().fold(0.0f32, |lo, e| lo.min(e.y));
    let half = edge.iter().fold(1e-3f32, |hi, e| hi.max(e.x));
    let (per_y, per_x) = (length / (1.0 - foot), width * 0.5 / half);
    let mut side = |s: f32| -> Vec<(Vec2, Vec2)> {
        let big = rng.range(0.9, 1.1);
        edge.iter().map(|e| {
            let drawn = Vec2::new(s * e.x, e.y);
            (drawn, drawn * Vec2::new(big * rng.range(0.96, 1.04), rng.range(0.97, 1.03)))
        }).collect()
    };
    let (left, right) = (side(-1.0), side(1.0));
    let rim: Vec<(Vec2, Vec2)> = left.iter().rev().chain(&right[1..]).copied().collect();
    let (sag, cup) = (rng.range(0.03, 0.30), rng.range(-0.10, 0.22));
    let (swing, twist) = (rng.range(-0.12, 0.12), rng.range(-0.20, 0.20));
    let place = |at: Vec2, f: f32| {
        let p = at * f;
        // The blade rises a little between its main veins.
        let off_vein = VEINS.iter().map(|v| (at.x.atan2(at.y).abs() - v).abs()).fold(PI, f32::min);
        let rise = 0.05 * (f * 2.0).min(1.0) * (1.0 - (-(off_vein / 0.18).powi(2)).exp());
        let y = rise - sag * (p.y.max(0.0).powi(2) + 0.3 * (-p.y).max(0.0)) + cup * p.x * p.x + twist * p.x * p.y;
        Vec3::new((p.x + swing * p.y * p.y) * per_x, y * length, p.y * per_y)
    };
    let mut m = MeshData::default();
    let mut push = |p: Vec3, drawn: Vec2, f: f32| {
        m.positions.push(p);
        m.normals.push(Vec3::ZERO);
        m.uvs.push(Vec2::new(0.5 + drawn.x * 0.64, 0.29 + drawn.y * 0.68));
        m.colors.push(tint * (0.94 + 0.10 * f));
        m.wind_weights.push(0.7 + 0.3 * f);
        m.mat_ids.push(1);
    };
    push(Vec3::ZERO, Vec2::ZERO, 0.0);
    for (drawn, at) in &rim {
        for k in 1..=rings {
            let f = k as f32 / rings as f32;
            push(place(*at, f), *drawn * f, f);
        }
    }
    let rings = rings as u32;
    for i in 0..rim.len() as u32 - 1 {
        let a = 1 + i * rings;
        let b = a + rings;
        m.indices.extend([0, a, b]);
        for k in 0..rings - 1 {
            m.indices.extend([a + k, a + k + 1, b + k + 1, a + k, b + k + 1, b + k]);
        }
    }
    smooth_normals(&mut m, 0, 0);
    m
}

/// How much vein there is at a place on the picture of a lobed leaf, 0 to 1: main veins fan out from the stalk, side veins
/// leave them toward the bays, and a fine net lies between.
pub fn fanned_veins(u: f32, v: f32, seed: u32) -> f32 {
    let (wx, wy) = (grad_fbm2_tile(u, v, 5, 5, 3, seed + 3) - 0.5, grad_fbm2_tile(u, v, 5, 5, 3, seed + 4) - 0.5);
    let at = Vec2::new((u - 0.5) / 0.64 + wx * 0.05, (v - 0.29) / 0.68 + wy * 0.05);
    let angle = at.x.atan2(at.y);
    let line = |d: f32, half: f32| (1.3 - d.abs() / half).clamp(0.0, 1.0);
    let (mut nearest, mut off) = (0, PI * 2.0);
    for (k, vein) in VEINS.iter().enumerate() {
        let d = angle.abs() - vein;
        if d.abs() < off.abs() {
            (nearest, off) = (k, d);
        }
    }
    let (far, aside) = (at.length() * off.cos(), at.length() * off.sin());
    let main = line(aside, 0.017 * (1.0 - 0.8 * far).clamp(0.25, 1.0));
    // Side veins of the two flanks alternate.
    let flank = if aside * angle > 0.0 { 0.5 } else { 0.0 };
    let c = (far - aside.abs() * 0.95) * 6.0 + nearest as f32 * 0.37 + flank + wy * 0.5;
    let fade = ((far - 0.05) * 8.0).clamp(0.0, 1.0) * (1.25 - aside.abs() * 2.2).clamp(0.0, 1.0);
    let second = line((c - c.round()) * 0.12, 0.0085) * fade;
    let (f1, f2, _) = worley2_ext_tile(u, v, 15, 15, seed + 5);
    let net = (-(f2 - f1) * 13.0).exp();
    main.max(second * 0.78).max(net * 0.40)
}

// ---------------------------------------------------------------------------------------------- creepers

/// One stem on the wall, a point every `STEP`.
struct Runner {
    pts: Vec<Vec3>,
    /// Direction at each point: 0 is straight up, positive to the right.
    heads: Vec<f32>,
    /// Radius at its foot.
    foot: f32,
    order: u32,
}

/// Where leaves can stand on a stem.
struct Site {
    at: Vec3,
    head: f32,
    /// Side of the stem, and how far along it.
    side: f32,
    t: f32,
    trunk: bool,
    draw: f32,
}

fn taper(foot: f32, t: f32) -> f32 {
    (foot * (1.0 - t).max(0.0).powf(0.8)).max(0.0016)
}

/// Grows a stem with its branches. A stem from the ground strives toward `home`, its branches keep half of their slant.
#[allow(clippy::too_many_arguments)]
fn creep(l: &Look, out: &mut Vec<Runner>, from: Vec3, mut head: f32, len: f32, foot: f32, order: u32, home: f32, rng: &mut LineageRng) {
    let lean = rng.range(-0.25, 0.25);
    // Each stops a little short of the wall's edge, or those that creep along it would lie inside one another.
    let edge = 0.04 * (lean + 0.25);
    let mut pts = vec![from];
    let mut heads = vec![head];
    for _ in 0..((len / STEP) as usize).max(4) {
        let prev = pts[pts.len() - 1];
        let goal = lean + if order == 0 { home } else { head * 0.55 };
        head += rng.normal_approx() * 0.20 - (head - goal) * 0.10;
        if prev.x.abs() > l.wide * 0.93 && head.sin() * prev.x > 0.0 {
            head -= 0.35 * prev.x.signum();
        }
        let mut p = prev + Vec3::new(head.sin(), head.cos(), 0.0) * STEP;
        p.x = p.x.clamp(-l.wide + edge, l.wide - edge);
        p.y = p.y.min(l.tall - 0.03 - edge);
        if order > 0 {
            p.y = p.y.max(0.10);
        }
        if p.distance(prev) < 0.3 * STEP {
            break;
        }
        pts.push(p);
        heads.push(head);
    }
    let last = pts.len() - 1;
    if last < 3 {
        return;
    }
    for (i, p) in pts.iter_mut().enumerate() {
        p.z = taper(foot, i as f32 / last as f32) * 0.95;
    }
    if order < 2 {
        let long = last as f32 * STEP;
        let gap = if order == 0 { 0.19 } else { 0.26 };
        let mut side = if rng.chance(0.5) { 1.0 } else { -1.0 };
        let mut d = rng.range(0.12, 0.4);
        while d < long * 0.92 {
            let i = (d / STEP) as usize;
            let len = if order == 0 { rng.range(0.45, 1.2) } else { rng.range(0.25, 0.6) } * l.reach.max(0.4);
            let turn = heads[i] + side * rng.range(0.6, 1.25);
            let thin = (taper(foot, i as f32 / last as f32) * 0.75).min(0.006);
            creep(l, out, pts[i], turn, len.min(0.35 + 0.9 * (long - d)), thin, order + 1, home, rng);
            side = -side;
            d += gap * rng.range(0.6, 1.5);
        }
    }
    out.push(Runner { pts, heads, foot, order });
}

fn cling(l: &Look, plant: &mut Plant, rng: &mut LineageRng) -> Vec3 {
    let mut runners = Vec::new();
    let stems = ((l.form.stems as f32 * l.reach).ceil() as u32).max(1);
    let trunk = l.recipe.growth.trunk_radius * (0.3 + 0.7 * l.age);
    for k in 0..stems {
        let x = (-0.62 + 1.24 * (k as f32 + 0.5) / stems as f32 + rng.range(-0.09, 0.09)) * l.wide * l.reach;
        let len = l.tall * l.reach * rng.range(0.75, 1.25) * (1.0 - 0.3 * (x / l.wide).powi(2));
        let head = rng.range(-0.3, 0.3) + x * 0.12;
        creep(l, &mut runners, Vec3::new(x, -0.04, 0.0), head, len, trunk * rng.range(0.6, 1.15), 0, 0.16 * x, rng);
    }

    let mut sites = Vec::new();
    for r in &runners {
        let last = r.pts.len() - 1;
        let old = r.foot > 0.006;
        let pts = if old && !l.draft { smooth(&r.pts, 2) } else { r.pts.clone() };
        let radii: Vec<f32> = (0..pts.len()).map(|i| taper(r.foot, i as f32 / (pts.len() - 1) as f32)).collect();
        stem(&mut plant.body, &pts, &radii, if old { 8 } else { 5 }, [if old { 0.06 } else { 0.0 }, 4.0], l.bark * rng.range(0.85, 1.2));
        for i in 1..last {
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            sites.push(Site { at: r.pts[i], head: r.heads[i], side, t: i as f32 / last as f32, trunk: r.order == 0, draw: rng.next_f32() });
        }
    }
    sites.sort_by(|a, b| a.draw.total_cmp(&b.draw));

    // Parts are built for five directions, so that leaves hang down whichever way their shoot grows.
    let ways = [-1.35f32, -0.7, 0.0, 0.7, 1.35];
    let kinds = if l.draft { 1 } else { 2 };
    let mut bank = |young: bool, name: &str| -> Vec<ProtoId> {
        (0..ways.len() * kinds).map(|i| {
            let mut r = plant.lineage.child(i as u32, if young { 0x71B5 } else { 0x5B7A }).rng(1);
            spray(l, ways[i / kinds], young, &mut r).into_part(plant, name)
        }).collect()
    };
    let (sprays, tips) = (bank(false, "LeafySpray"), bank(true, "RunnerTip"));
    let pick = |bank: &[ProtoId], head: f32, draw: f32| {
        let i = (0..ways.len()).min_by(|a, b| (ways[*a] - head).abs().total_cmp(&(ways[*b] - head).abs())).unwrap_or(0);
        (bank[i * kinds + ((draw * kinds as f32) as usize).min(kinds - 1)], Quat::from_rotation_z(ways[i] - head))
    };
    for r in &runners {
        let last = r.pts.len() - 1;
        let (part, turn) = pick(&tips, r.heads[last].clamp(-1.6, 1.6), rng.next_f32());
        plant.place(part, r.pts[last], turn, rng.range(0.85, 1.15), rng.range(-0.3, 0.3), rng.range(0.0, TAU));
    }
    // Leaves share the light: each patch of wall gets only a few layers of them.
    let columns = (l.wide * 2.0 / 0.09) as usize + 2;
    let patch = |p: Vec3| ((p.y.max(0.0) / 0.09) as usize) * columns + ((p.x + l.wide).max(0.0) / 0.09) as usize;
    let mut layers = vec![0u32; ((l.tall / 0.09) as usize + 2) * columns];
    for s in &sites {
        let here = patch(s.at);
        let bare = s.trunk && s.at.y < 0.11 * l.tall && !rng.chance(0.25);
        if bare || layers[here] as f32 >= 3.0 * l.form.cover || (layers[here] > 0 && rng.chance(0.35)) {
            continue;
        }
        layers[here] += 1;
        let (part, turn) = pick(&sprays, (s.head + s.side * rng.range(0.5, 1.2)).clamp(-1.55, 1.55), rng.next_f32());
        let size = rng.range(0.8, 1.12) * (1.0 - 0.25 * s.t);
        plant.place(part, s.at, turn, size, rng.range(-0.6, 0.6), rng.range(0.0, TAU));
    }

    if l.form.rootlets > 0.0 {
        let tufts: Vec<ProtoId> = (0..3).map(|k| {
            let mut r = plant.lineage.child(k, 0x2007).rng(1);
            rootlets(l, &mut r).into_part(plant, "Rootlets")
        }).collect();
        for r in runners.iter().filter(|r| r.order == 0) {
            let last = r.pts.len() - 1;
            for i in 1..last {
                let thick = taper(r.foot, i as f32 / last as f32);
                // Under a full cover of leaves nobody sees them.
                if thick < 0.005 || layers[patch(r.pts[i])] > 2 || !rng.chance(l.form.rootlets) {
                    continue;
                }
                let part = tufts[rng.range_u32(0, 2) as usize];
                plant.place(part, r.pts[i], Quat::from_rotation_z(-r.heads[i]), thick / ROOTED, rng.range(-0.5, 0.5), 0.0);
            }
        }
    }

    // Only a creeper that has come to the light flowers.
    let bushy = (l.form.bushy_shoots as f32 * ((l.age - 0.6) / 0.4).clamp(0.0, 1.3)).round() as usize;
    if bushy > 0 {
        let shoots: Vec<ProtoId> = (0..if l.draft { 1 } else { 4 }).map(|k| {
            let mut r = plant.lineage.child(k, 0xF10E).rng(1);
            flowering_shoot(l, &mut r).into_part(plant, "FloweringShoot")
        }).collect();
        for (i, s) in sites.iter().filter(|s| s.at.y > 0.84 * l.tall).take(bushy).enumerate() {
            let turn = Quat::from_rotation_y(rng.range(-0.7, 0.7)) * Quat::from_rotation_x(rng.range(-0.3, 0.2));
            plant.place(shoots[i % shoots.len()], s.at, turn, rng.range(0.8, 1.15), rng.range(-0.4, 0.4), rng.range(0.0, TAU));
        }
    }
    Vec3::ZERO
}

/// A side shoot of a creeper that grows from the origin along the wall in the direction `toward`, its leaves shingled in
/// front of it. A `young` one is the end of a runner, with leaves that shrink toward its tip.
fn spray(l: &Look, toward: f32, young: bool, rng: &mut LineageRng) -> Bits {
    let mut b = Bits::default();
    let f = &l.recipe.foliage;
    let side = Vec3::new(toward.cos(), -toward.sin(), 0.0);
    let long = f.leaf_length * rng.range(0.85, 1.15) * if young { 2.2 } else { 2.7 };
    let (lift, fall) = if young { (0.10, 0.03) } else { (0.32, 0.09) };
    let mut d = Vec3::new(toward.sin(), toward.cos(), lift).normalize();
    let mut pts = vec![Vec3::ZERO];
    for i in 0..6 {
        pts.push(pts[i] + d * (long / 6.0));
        d = (d + Vec3::new(rng.range(-0.2, 0.2), rng.range(-0.25, 0.15), -fall)).normalize_or(d);
    }
    let r0 = if young { 0.0018 } else { 0.0024 };
    let radii: Vec<f32> = (0..7).map(|i| r0 * (1.0 - 0.1 * i as f32)).collect();
    add_tube(&mut b.wood, &pts, &radii, l.bark * 1.1, l.bark.lerp(l.fresh, 0.5), 5, 0, true);
    let petiole = l.recipe.own("petiole_length", l.form.petiole);
    let green = l.leaf.lerp(l.fresh, 0.6);
    let n = if l.draft { 3 } else if young { rng.range_u32(4, 6) } else { rng.range_u32(6, 8) };
    for k in 0..n {
        if !rng.chance(l.keep) {
            continue;
        }
        let u = (k as f32 + 0.7) / n as f32;
        let (at, tan) = along(&pts, u);
        let s = if k % 2 == 0 { -1.0 } else { 1.0 };
        let size = rng.range(0.78, 1.12) * if young { 1.0 - 0.65 * u } else { 1.0 - 0.38 * u * u };
        let out = Vec3::Z * rng.range(0.25, if young { 0.4 } else { 0.95 });
        let reach = (tan * 0.45 + side * (s * rng.range(0.6, 1.0)) + out + Vec3::Y * 0.25).normalize();
        let end = at + reach * (petiole * size * rng.range(0.6, 1.35) * if young { 0.5 } else { 1.0 });
        // The blade hangs from its stalk, tip down and a little off the wall, and looks out and up to the light.
        let dir = Vec3::new(0.55 * reach.x + 0.35 * toward.sin() + rng.range(-0.35, 0.35), -1.0, rng.range(0.12, 0.45)).normalize();
        let face = Vec3::new(rng.range(-0.35, 0.35), rng.range(0.15, 0.55), 1.0);
        let mut tint = leaf_tint(f, l.season, l.leaf, u, false, rng);
        if young {
            tint = tint.lerp(l.fresh, u);
        } else if rng.chance(0.32 * u) {
            tint = tint.lerp(l.fresh, 0.5);
        } else if l.season == Season::Winter && rng.chance(0.15) {
            tint = tint.lerp(Vec3::new(0.095, 0.045, 0.032), 0.55);
        }
        let edge = lobed_edge((l.form.lobing + rng.range(-0.45, 0.45)).clamp(0.0, 1.0), rng.next_f32());
        let leaf = blade(&edge, f.leaf_length * size, f.leaf_width * size, tint, l.draft, rng);
        put(&mut b.leaves, leaf, facing(dir, face), end);
        // The stalk ends just behind the blade.
        let bend = at.lerp(end, 0.6) + Vec3::Z * 0.001;
        stalk(&mut b.leaves, &[at, bend, end - Vec3::Z * 0.0004], 0.0008, green);
    }
    b
}

/// Radius of the stem that a tuft of rootlets is made for.
const ROOTED: f32 = 0.008;

/// Rootlets on both flanks of a stem that runs along `+Y` through the origin, with their tips on the wall behind it.
fn rootlets(l: &Look, rng: &mut LineageRng) -> Bits {
    let mut b = Bits::default();
    for i in 0..if l.draft { 10 } else { 46 } {
        let s = if i % 2 == 0 { 1.0 } else { -1.0 };
        let (y, slant) = (rng.range(-0.034, 0.034), rng.range(-0.003, 0.003));
        let far = rng.range(0.010, 0.019);
        let pts = [
            Vec3::new(s * 0.0062, y, -0.002),
            Vec3::new(s * far * 0.85, y + slant, -0.0042),
            Vec3::new(s * far, y + slant * 2.0, -0.0077),
        ];
        let color = l.bark * Vec3::new(1.5, 1.2, 0.9) * rng.range(0.7, 1.15);
        add_tube(&mut b.wood, &pts, &[0.00045, 0.0004, 0.0002], color * 0.8, color, 3, 0, false);
    }
    b
}

/// A stiff shoot that stands off the wall, with unlobed leaves all round and round heads of flowers or berries at its end.
fn flowering_shoot(l: &Look, rng: &mut LineageRng) -> Bits {
    let mut b = Bits::default();
    let f = &l.recipe.foliage;
    let long = f.leaf_length * rng.range(3.4, 5.0);
    let mut d = Vec3::new(rng.range(-0.2, 0.2), 0.45, 0.85).normalize();
    let mut pts = vec![Vec3::ZERO];
    for i in 0..8 {
        pts.push(pts[i] + d * (long / 8.0));
        d = (d + Vec3::new(rng.range(-0.08, 0.08), 0.13, -0.05)).normalize();
    }
    let radii: Vec<f32> = (0..9).map(|i| 0.0036 - 0.0002 * i as f32).collect();
    let green = l.leaf.lerp(l.fresh, 0.7);
    add_tube(&mut b.wood, &pts, &radii, l.bark * 1.1, l.bark.lerp(green, 0.6), 6, 0, true);
    let n = if l.draft { 5 } else { rng.range_u32(11, 15) };
    for k in 0..n {
        let u = 0.18 + 0.78 * k as f32 / n as f32;
        let (at, tan) = along(&pts, u);
        let (x, z) = tan.any_orthonormal_pair();
        let a = k as f32 * GOLDEN + rng.range(-0.3, 0.3);
        let ring = x * a.cos() + z * a.sin();
        let end = at + (tan * 0.4 + ring * 0.9 + Vec3::Y * 0.2).normalize() * (l.form.petiole * rng.range(0.6, 1.0));
        let dir = (ring * 0.8 + tan * 0.2 - Vec3::Y * rng.range(0.15, 0.6)).normalize_or(ring);
        let face = Vec3::new(rng.range(-0.3, 0.3), 1.0, 0.4) + ring * 0.2;
        let tint = leaf_tint(f, l.season, l.leaf, u, false, rng).lerp(l.fresh, 0.35 * u * u);
        let size = rng.range(0.85, 1.2);
        let leaf = blade(&plain_edge(), f.leaf_length * 1.1 * size, f.leaf_width * 0.80 * size, tint, l.draft, rng);
        put(&mut b.leaves, leaf, facing(dir, face), end);
        stalk(&mut b.leaves, &[at, at.lerp(end, 0.6) + Vec3::Y * 0.002, end - Vec3::Y * 0.0004], 0.0009, green);
    }
    if l.season == Season::Summer {
        return b;
    }
    let ripe = Vec3::from_array(l.recipe.accent_color.unwrap_or([0.02, 0.02, 0.035]));
    let lime = Vec3::new(0.30, 0.38, 0.09);
    for head in 0..rng.range_u32(2, 4) {
        let (at, tan) = along(&pts, 1.0 - 0.06 * head as f32);
        let a = head as f32 * GOLDEN;
        let (x, z) = tan.any_orthonormal_pair();
        let dir = if head == 0 { tan } else { (tan * 0.7 + (x * a.cos() + z * a.sin()) * 0.8).normalize() };
        let hub = at + dir * rng.range(0.022, 0.036);
        add_tube(&mut b.accent, &[at, hub], &[0.0011, 0.0011], lime * 0.8, lime * 0.8, 5, 2, true);
        let flowers = if l.draft { 6 } else { 18 };
        for i in 0..flowers {
            // Spread evenly over a ball that is open only where its stalk comes in.
            let h = 1.0 - 1.7 * (i as f32 + 0.5) / flowers as f32;
            let (a, r) = (i as f32 * GOLDEN, (1.0 - h * h).max(0.0).sqrt());
            let (x, z) = dir.any_orthonormal_pair();
            let ray = (dir * h + (x * a.cos() + z * a.sin()) * r).normalize_or(dir);
            let foot = hub + ray * 0.0095;
            add_tube(&mut b.accent, &[hub, foot + ray * 0.0006], &[0.0005, 0.0005], lime * 0.9, lime * 0.9, 3, 2, false);
            if l.season == Season::Autumn {
                bead(&mut b.accent, foot, ray, 0.0021, 0.95, [lime * 0.8, lime * 1.15]);
                for s in 0..if l.draft { 0 } else { 5 } {
                    let (x, z) = ray.any_orthonormal_pair();
                    let a = s as f32 / 5.0 * TAU + i as f32;
                    let out = x * a.cos() + z * a.sin();
                    let from = foot + ray * 0.0022 + out * 0.0014;
                    let tip = from + (ray * 0.8 + out * 0.6) * 0.0036;
                    add_tube(&mut b.accent, &[from, tip], &[0.0002, 0.0004], lime * 1.2, Vec3::new(0.62, 0.44, 0.17), 3, 2, true);
                }
            } else {
                let r = l.recipe.own("fruit_diameter", l.form.berry) * 0.5 * rng.range(0.85, 1.1);
                bead(&mut b.accent, foot, ray, r, 1.0, [ripe * 1.3, ripe]);
            }
        }
    }
    b
}

// ---------------------------------------------------------------------------------------------- twiners

/// A branch that runs along the wall.
struct Limb {
    pts: Vec<Vec3>,
    radii: Vec<f32>,
    side: f32,
    order: u32,
}

impl Limb {
    fn long(&self) -> f32 {
        self.pts.windows(2).map(|w| w[0].distance(w[1])).sum()
    }
}

/// Lets a branch turn from the direction `d` to the side of the wall that `side` names, and run on near the height `level`.
#[allow(clippy::too_many_arguments)]
fn spread(
    l: &Look,
    out: &mut Vec<Limb>,
    from: Vec3,
    mut d: Vec3,
    foot: f32,
    side: f32,
    level: f32,
    long: f32,
    order: u32,
    rng: &mut LineageRng,
) {
    let (step, phase) = (0.09, rng.range(0.0, TAU));
    let level = level.clamp(0.3, l.tall - 0.08);
    let depth = foot + rng.range(0.06, 0.12);
    let mut pts = vec![from];
    for i in 0..((long / step) as usize).max(4) {
        let prev = pts[i];
        let rise = 2.2 * (level - prev.y) + 0.10 * (i as f32 * 0.9 + phase).sin();
        let goal = Vec3::new(side, rise, 1.5 * (depth - prev.z)).normalize();
        let stray = Vec3::new(rng.normal_approx() * 0.07, rng.normal_approx() * 0.07, rng.normal_approx() * 0.05);
        d = (d * 0.72 + goal * 0.28 + stray).normalize_or(d);
        let mut p = prev + d * step;
        p.z = p.z.max(foot + 0.012);
        if p.x.abs() > l.wide {
            break;
        }
        pts.push(p);
    }
    let last = pts.len() - 1;
    if last < 3 {
        return;
    }
    let radii: Vec<f32> = (0..=last).map(|i| (foot * (1.0 - i as f32 / last as f32).powf(0.7)).max(0.004)).collect();
    if order == 0 {
        for t in [0.28, 0.6] {
            let i = (t * last as f32) as usize;
            let away = if rng.chance(0.5) { 1.0 } else { -1.0 };
            let next = level + away * rng.range(0.30, 0.55);
            let long = l.wide * 0.9 * l.reach * (1.0 - t * 0.5);
            spread(l, out, pts[i], (pts[i + 1] - pts[i]).normalize_or(d), radii[i] * 0.7, side, next, long, 1, rng);
        }
    }
    out.push(Limb { pts, radii, side, order });
}

fn twine(l: &Look, plant: &mut Plant, rng: &mut LineageRng) -> Vec3 {
    let thick = l.recipe.growth.trunk_radius * (0.25 + 0.75 * l.age);
    let strands = ((l.form.stems as f32 * (l.age * 1.2).min(1.0)).round() as usize).max(1);
    let crown = l.tall * l.reach * rng.range(0.42, 0.52);
    let foot = Vec3::new(rng.range(-0.25, 0.25) * l.wide, 0.0, 2.6 * thick + 0.015);
    let lean = rng.range(-0.5, 0.5) * 0.35 * l.reach;
    let waves = [0; 4].map(|_| rng.range(0.0, TAU));
    let centre = |y: f32| {
        let t = y / crown;
        foot + Vec3::new(lean * t + 0.07 * ((t * 4.0 + waves[0]).sin() - waves[0].sin()), y, 0.012 * (t * 5.0 + waves[1]).sin())
    };
    // The stems wind round each other like the strands of a rope, now tight, now loose.
    let mut trunks = Vec::new();
    let steps = if l.draft { 14 } else { ((crown / 0.04) as usize).max(10) };
    for k in 0..strands {
        let share = [1.0, 0.8, 0.5, 0.65][k % 4];
        let mut pts = Vec::new();
        let mut radii = Vec::new();
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let y = -0.06 + (crown + 0.06) * t;
            let a = waves[2] + TAU * k as f32 / strands as f32 + l.form.twist * TAU * (y + 0.06 * (y * 5.0 + waves[3]).sin());
            let loose = 1.0 + 0.35 * (y * 4.1 + waves[1]).sin().max(0.0);
            let apart = thick * (0.95 * loose + 1.1 * (1.0 - ease(t / 0.25)));
            let off = if strands == 1 { 0.0 } else { apart * if k == 0 { 0.7 } else { 1.0 } };
            let c = centre(y.max(0.0));
            pts.push(Vec3::new(c.x + a.sin() * off, y, c.z + a.cos() * off * 0.75));
            radii.push(thick * share * (1.25 - 0.35 * ease(t / 0.2) - 0.12 * t) * (1.0 + 0.07 * (i as f32 * 0.55 + k as f32).sin()));
        }
        stem(&mut plant.body, &pts, &radii, if l.draft { 7 } else { 18 }, [0.15, 9.0 * l.form.twist.signum()], l.bark * 0.92);
        trunks.push((pts, radii));
    }

    let mut limbs = Vec::new();
    let first = if rng.chance(0.5) { 1.0 } else { -1.0 };
    for j in 0..((5.0 * l.age).round() as usize).clamp(2, 6) {
        let (pts, radii) = &trunks[j % strands];
        let end = pts.len() - 1;
        let d = (pts[end] - pts[end - 1]).normalize_or(Vec3::Y);
        let side = if j % 2 == 0 { first } else { -first };
        let level = l.tall * l.reach * ([0.93, 0.88, 0.70, 0.62, 0.80, 0.97][j] + rng.range(-0.03, 0.03));
        let size = radii[end] * if j < strands { 0.80 } else { 0.58 };
        spread(l, &mut limbs, pts[end] - d * 0.05, d, size, side, level, l.wide * 1.6 * l.reach, 0, rng);
    }
    for b in &limbs {
        let fine = if l.draft { 1 } else { 2 };
        let pts = smooth(&b.pts, fine);
        let radii: Vec<f32> = (0..pts.len()).map(|i| along_radii(&b.radii, i as f32 / (pts.len() - 1) as f32)).collect();
        stem(&mut plant.body, &pts, &radii, if b.order == 0 { 10 } else { 7 }, [0.08, 8.0 * l.form.twist.signum()], l.bark);
        if b.order == 0 && !l.draft {
            // A younger stem winds round it, out of its middle.
            let turns = b.long() * 3.2 * l.form.twist.signum();
            let n = (b.long() / 0.022) as usize;
            let whip: Vec<Vec3> = (0..=n).map(|i| {
                let t = i as f32 / n as f32;
                let (p, tan) = along(&b.pts, t);
                let u = tan.cross(Vec3::Z).normalize_or(Vec3::Y);
                let a = t * turns * TAU;
                p + (u * a.cos() + tan.cross(u) * a.sin()) * ((along_radii(&b.radii, t) + 0.005) * ease(t / 0.05))
            }).collect();
            let radii: Vec<f32> = (0..=n).map(|i| 0.0065 - 0.004 * i as f32 / n as f32).collect();
            stem(&mut plant.body, &whip, &radii, 5, [0.0, 0.0], l.bark * 1.15);
        }
    }
    dress(l, plant, &limbs, &trunks[0].0, rng);
    Vec3::new(foot.x, 0.0, foot.z)
}

fn along_radii(radii: &[f32], t: f32) -> f32 {
    let u = t.clamp(0.0, 1.0) * (radii.len() - 1) as f32;
    let i = (u as usize).min(radii.len() - 2);
    radii[i] + (radii[i + 1] - radii[i]) * (u - i as f32)
}

/// Hangs leafy shoots, flower chains and pods on the branches of a twiner.
fn dress(l: &Look, plant: &mut Plant, limbs: &[Limb], trunk: &[Vec3], rng: &mut LineageRng) {
    let kinds = |most: u32| if l.draft { 1 } else { most };
    // A recipe with a `[shrub]` table describes the shoots there, with their leaves, flowers and fruit.
    let shoots: Vec<ProtoId> = if let Some(form) = &l.recipe.shrub {
        crate::shrub::side_shoots(plant, l.recipe, form, l.season, l.draft, kinds(8))
    } else {
        (0..kinds(8)).map(|k| {
        let mut r = plant.lineage.child(k, 0x5007).rng(1);
        let (long, rise) = (r.range(0.25, 0.42), [0.9, 0.6, 0.4, 0.2][k as usize % 4]);
        let leaves = if l.draft { 3 } else { 6 };
        shoot(l, long, rise, leaves, 0.12, &mut r).into_part(plant, "LeafyShoot")
    }).collect()
    };
    let leaders: Vec<ProtoId> = if l.recipe.shrub.is_some() { Vec::new() } else { (0..kinds(3)).map(|k| {
        let mut r = plant.lineage.child(k, 0x1EAD).rng(1);
        let (long, rise) = (r.range(0.6, 0.95), r.range(0.8, 1.2));
        shoot(l, long, rise, 5, 0.5, &mut r).into_part(plant, "Leader")
    }).collect() };
    // Young plants do not flower.
    let grown = ((l.age - 0.35) / 0.4).clamp(0.0, 1.0);
    let bloom = grown * match l.season {
        Season::Spring => 1.0,
        Season::Summer => l.form.summer_chains,
        _ => 0.0,
    };
    let chain = l.recipe.own("chain_length", l.form.chain);
    let chains: Vec<ProtoId> = (0..if bloom > 0.0 { kinds(6) } else { 0 }).map(|k| {
        let mut r = plant.lineage.child(k, 0xB100).rng(1);
        flower_chain(l, chain * [1.0, 0.8, 1.15, 0.9, 1.08, 0.7][k as usize % 6], &mut r).into_part(plant, "FlowerChain")
    }).collect();
    let fruiting = grown > 0.0 && l.form.chains > 0.0 && matches!(l.season, Season::Autumn | Season::Winter);
    let pods: Vec<ProtoId> = (0..if fruiting { kinds(4) } else { 0 }).map(|k| {
        let mut r = plant.lineage.child(k, 0x90D5).rng(1);
        pod(l, &mut r).into_part(plant, "Pod")
    }).collect();

    for b in limbs {
        let long = b.long();
        let bare = if b.order == 0 { 0.14 } else { 0.05 };
        let mut hang = |parts: &[ProtoId], per_metre: f32, yaw: f32, pitch: f32, size: [f32; 2], rng: &mut LineageRng| {
            let n = if parts.is_empty() { 0 } else { (long * per_metre).round() as usize };
            for j in 0..n {
                let t = bare + (1.0 - bare) * (j as f32 + rng.next_f32()) / n as f32;
                let turn = Quat::from_rotation_y(rng.range(-yaw, yaw)) * Quat::from_rotation_x(rng.range(-pitch, pitch));
                let part = parts[rng.range_u32(0, parts.len() as u32 - 1) as usize];
                let (at, _) = along(&b.pts, t);
                plant.place(part, at, turn, rng.range(size[0], size[1]), rng.range(-0.5, 0.5), rng.range(0.0, TAU));
            }
        };
        hang(&chains, l.form.chains * bloom, 0.9, 0.0, [0.82, 1.12], rng);
        hang(&pods, l.form.chains * 0.10 * grown, 0.9, 0.0, [0.85, 1.1], rng);
        hang(&shoots, 7.0 * l.form.cover, 0.75, 0.25, [0.75, 1.1], rng);
        if b.order == 0 {
            hang(&leaders, 0.8, 0.7, 0.2, [0.7, 1.1], rng);
        }
        // Each branch ends in a shoot of its own.
        let turn = Quat::from_rotation_y(b.side * rng.range(0.9, 1.3));
        plant.place(shoots[0], b.pts[b.pts.len() - 1], turn, rng.range(0.7, 0.95), 0.0, rng.range(0.0, TAU));
    }
    // Where the recipe describes the shoots, its `cover` also says how leafy the wound stems are.
    let low = rng.range_u32(2, 5);
    let low = if l.recipe.shrub.is_some() { (low as f32 * l.form.cover * 2.0).round() as u32 } else { low };
    for _ in 0..low {
        let (at, _) = along(trunk, rng.range(0.25, 0.95));
        let part = shoots[rng.range_u32(0, shoots.len() as u32 - 1) as usize];
        plant.place(part, at, Quat::from_rotation_y(rng.range(-0.7, 0.7)), rng.range(0.7, 1.0), rng.range(-0.5, 0.5), rng.range(0.0, TAU));
    }
}

/// A shoot that leaves the wall along `+Z`, `rise` radians above the horizon, and sinks under its divided leaves. The first
/// share `bare` of it has none. In winter it shows its buds.
fn shoot(l: &Look, long: f32, rise: f32, leaves: u32, bare: f32, rng: &mut LineageRng) -> Bits {
    let mut b = Bits::default();
    let f = &l.recipe.foliage;
    let (bend, sway) = (rng.range(0.8, 1.5), rng.range(-0.3, 0.3));
    let mut pts = vec![Vec3::ZERO];
    for i in 0..8 {
        let t = i as f32 / 8.0;
        let a = rise - bend * t;
        pts.push(pts[i] + Vec3::new((sway * t).sin() * a.cos(), a.sin(), (sway * t).cos() * a.cos()) * (long / 8.0));
    }
    let radii: Vec<f32> = (0..9).map(|i| 0.0036 - 0.0003 * i as f32).collect();
    add_tube(&mut b.wood, &pts, &radii, l.bark, l.bark.lerp(l.leaf, 0.4), 5, 0, true);
    let whole = l.recipe.own("whole_leaf_length", l.form.whole_leaf);
    // Leaves are still unfolding while the plant flowers.
    let open = if l.season == Season::Spring { 0.80 } else { 1.0 };
    for k in 0..leaves {
        let u = bare + (1.0 - bare) * (k as f32 + 0.3) / leaves as f32;
        let (at, tan) = along(&pts, u);
        let a = k as f32 * GOLDEN + rng.range(-0.4, 0.4);
        let dir = (Vec3::X * (0.9 * a.cos()) + tan * 0.6 + Vec3::Y * (0.25 + 0.3 * a.sin())).normalize();
        if l.keep <= 0.0 {
            bead(&mut b.accent, at, dir, 0.0024, 1.7, [l.bark * 0.8, l.bark * Vec3::new(1.3, 1.05, 0.8)]);
            continue;
        }
        if !rng.chance(l.keep) {
            continue;
        }
        let young = ((u - 0.75) * 4.0).max(0.0);
        let tint = leaf_tint(f, l.season, l.leaf, u, false, rng).lerp(l.fresh, young);
        let size = open * rng.range(0.85, 1.08) * (1.0 - 0.45 * young);
        let [few, many] = l.form.leaflets;
        let pairs = rng.range_u32(few / 2, many / 2).max(1);
        put(&mut b.leaves, divided_leaf(l, whole * size, size, pairs, tint, rng), facing(dir, Vec3::Y), at);
    }
    b
}

/// A feathered leaf along `+Z`, upper side `+Y`: a sinking stalk with `pairs` of leaflets and one at its end.
fn divided_leaf(l: &Look, long: f32, size: f32, pairs: u32, tint: Vec3, rng: &mut LineageRng) -> MeshData {
    let mut m = MeshData::default();
    let f = &l.recipe.foliage;
    let (length, width) = (f.leaf_length * size, f.leaf_width * size);
    let axis = arch(rng.range(0.10, 0.35), rng.range(0.7, 1.3), 1.0, (long - length).max(long * 0.5), 8);
    stalk(&mut m, &axis, 0.0009, tint.lerp(Vec3::new(0.22, 0.24, 0.07), 0.6));
    for k in 0..pairs {
        let u = 0.22 + 0.72 * k as f32 / (pairs - 1).max(1) as f32;
        let (at, tan) = along(&axis, u);
        let up = tan.cross(Vec3::X).normalize_or(Vec3::Y);
        // Leaflets grow a little toward the end of the leaf.
        let grown = 0.72 + 0.28 * (u * 1.3).min(1.0);
        for s in [-1.0, 1.0] {
            let d = (Vec3::X * (s * rng.range(0.8, 1.0)) + tan * rng.range(0.35, 0.6) - up * rng.range(0.0, 0.35)).normalize();
            let (a, b) = (grown * rng.range(0.9, 1.1), grown * rng.range(0.9, 1.1));
            leaflet(&mut m, at, d, up + tan * rng.range(-0.25, 0.25), length * a, width * b, tint * rng.range(0.88, 1.12), l.draft, rng);
        }
    }
    let (at, tan) = along(&axis, 1.0);
    leaflet(&mut m, at, tan, tan.cross(Vec3::X), length * 1.05, width * 1.05, tint, l.draft, rng);
    m
}

/// An oval leaflet with a drawn-out tip.
#[allow(clippy::too_many_arguments)]
fn leaflet(m: &mut MeshData, at: Vec3, dir: Vec3, face: Vec3, length: f32, width: f32, tint: Vec3, draft: bool, rng: &mut LineageRng) {
    let widths: &[f32] = if draft { &[0.3, 1.0, 0.6, 0.0] } else { &[0.16, 0.76, 1.0, 0.96, 0.74, 0.40, 0.13, 0.0] };
    let steps = (widths.len() - 1) as f32;
    let side = dir.cross(face).normalize_or(Vec3::X);
    let (sink, wave) = (rng.range(0.1, 0.55), rng.range(0.0, TAU));
    let (mut p, mut d) = (at, dir);
    let mut rows = Vec::with_capacity(widths.len());
    for (i, w) in widths.iter().enumerate() {
        let up = side.cross(d).normalize_or(face);
        let half = 0.5 * width * w;
        let edge = up * (0.012 * length * (i as f32 * 1.9 + wave).sin());
        rows.push(Row { at: p + if *w > 0.0 { edge } else { Vec3::ZERO }, side, up, left: half, right: half });
        p += d * (length / steps);
        d = (d - (up * 0.5 + Vec3::Y * 0.5) * (sink / steps)).normalize_or(d);
    }
    lamina(m, &rows, 0.22, 1, |t, _| tint * (0.92 + 0.12 * t), |t| 0.7 + 0.3 * t);
}

/// A chain of pea flowers that hangs from the end of a short stalk along `+Z`. The upper flowers are open, the last still buds.
fn flower_chain(l: &Look, long: f32, rng: &mut LineageRng) -> Bits {
    let mut b = Bits::default();
    let (out, sway) = (rng.range(0.05, 0.14), rng.range(-0.03, 0.03));
    let mut pts = vec![Vec3::ZERO, Vec3::new(0.0, 0.008, out * 0.45), Vec3::new(rng.range(-0.008, 0.008), -0.004, out * 0.85)];
    for i in 0..=9 {
        let t = i as f32 / 9.0;
        pts.push(Vec3::new(sway * t * t, -0.030 - long * t, out + 0.02 * (t * 2.0).sin()));
    }
    let radii: Vec<f32> = (0..pts.len()).map(|i| 0.0021 - 0.00012 * i as f32).collect();
    let green = Vec3::new(0.20, 0.24, 0.07);
    add_tube(&mut b.wood, &pts, &radii, l.bark.lerp(green, 0.5), green, 5, 0, true);
    let n = (long * if l.draft { 90.0 } else { 300.0 }) as usize;
    for i in 0..n {
        let t = (i as f32 + 0.5) / n as f32;
        let at = sample_poly(&pts[3..], t);
        let a = i as f32 * GOLDEN + rng.range(-0.3, 0.3);
        let open = 1.0 - ease((t - 0.45 + rng.range(-0.08, 0.08)) / 0.5);
        let dir = Vec3::new(a.sin(), rng.range(-0.15, 0.25) - 0.35 * (1.0 - open), a.cos()).normalize();
        pea_flower(l, &mut b.accent, at, dir, open, (0.55 + 0.45 * ((1.0 - t) * 2.6).min(1.0)) * rng.range(0.92, 1.08));
    }
    b
}

/// One pea flower on its stalk: a round standard folded back above a deeper coloured boat of wings and keel. `open` is 0 for a
/// tight bud and 1 for a flower in full bloom.
fn pea_flower(l: &Look, m: &mut MeshData, at: Vec3, out: Vec3, open: f32, size: f32) {
    let base = Vec3::from_array(l.recipe.accent_color.unwrap_or([0.40, 0.31, 0.74]));
    let (pale, deep, bud) = (base.lerp(Vec3::ONE, 0.32) * 0.92, base * base, Vec3::from_array(l.form.bud_color));
    let green = Vec3::new(0.18, 0.20, 0.07);
    let long = l.recipe.own("flower_length", l.form.flower) * size;
    let side = Vec3::Y.cross(out).normalize_or(Vec3::X);
    let end = at + out * (long * (0.42 + 0.42 * open)) - Vec3::Y * 0.003;
    let mid = at.lerp(end, 0.5) + Vec3::Y * 0.0015;
    add_tube(m, &[at, mid, end], &[0.0005; 3], green.lerp(bud, 0.2), green.lerp(bud, 0.7), 3, 2, false);
    let face = (out - Vec3::Y * (1.1 - 0.9 * open)).normalize();
    if open < 0.35 {
        bead(m, end - face * 0.0006, face, long * (0.105 + 0.13 * open), 2.1, [bud * 0.85, bud.lerp(deep, open)]);
        return;
    }
    let cup = long * 0.2;
    add_tube(m, &[end - face * 0.001, end + face * cup], &[long * 0.07, long * 0.145], bud.lerp(green, 0.4), bud, 5, 2, false);
    let throat = end + face * (cup * 0.8);
    let up = (Vec3::Y - face * face.y).normalize_or(out);

    let back = (up + face * (0.75 - 0.85 * open)).normalize();
    let half = long * 0.52 * (0.55 + 0.45 * open);
    let (mut p, mut d) = (throat, (face * 0.8 + up * 0.6).normalize());
    let mut rows = Vec::with_capacity(5);
    for w in [0.30, 0.85, 1.0, 0.86, 0.42] {
        let front = side.cross(d);
        let front = if front.dot(face) < 0.0 { -front } else { front };
        rows.push(Row { at: p, side, up: front, left: half * w, right: half * w });
        d = d.lerp(back, 0.8).normalize_or(back);
        p += d * (long * 0.23);
    }
    // The mark that shows bees the way sits at the foot of the standard.
    let petal = deep.lerp(pale, open);
    lamina(m, &rows, -0.25, 2, |t, s| if t < 0.3 && s == 0.0 { Vec3::new(0.60, 0.58, 0.28) } else { petal * (1.05 - 0.12 * t) }, |_| 0.9);

    let bow = (face - up * 0.25).normalize();
    let rows = [(0.0, 0.25), (0.3, 0.8), (0.65, 1.0), (0.92, 0.55)].map(|(t, w)| {
        let half = long * 0.21 * w;
        Row { at: throat + bow * (long * 0.85 * t) + up * (long * 0.08), side, up: -up, left: half, right: half }
    });
    lamina(m, &rows, 1.1, 2, |t, _| deep * (1.25 - 0.35 * t), |_| 0.9);
}

/// A flat velvety pod, narrow above and wide toward its end, on a stalk that bends down from the wall.
fn pod(l: &Look, rng: &mut LineageRng) -> Bits {
    let mut b = Bits::default();
    let out = rng.range(0.05, 0.11);
    let top = Vec3::new(rng.range(-0.01, 0.01), -rng.range(0.05, 0.12), out);
    let pts = [Vec3::ZERO, Vec3::new(0.0, 0.004, out * 0.55), Vec3::new(top.x * 0.5, -0.018, out * 0.95), top];
    add_tube(&mut b.wood, &pts, &[0.0022, 0.0020, 0.0018, 0.0016], l.bark, l.bark * 0.9, 5, 0, true);
    let long = l.recipe.own("pod_length", l.form.pod) * rng.range(0.92, 1.08);
    let velvet = if l.season == Season::Autumn { Vec3::new(0.23, 0.22, 0.115) } else { Vec3::new(0.22, 0.165, 0.11) };
    // Place along the pod, and half width as a share of the widest.
    let along_pod = [0.02f32, 0.10, 0.25, 0.40, 0.52, 0.62, 0.74, 0.86, 0.95];
    let width = [0.16f32, 0.27, 0.48, 0.72, 0.86, 0.76, 0.96, 0.98, 0.62];
    let (turn, bow) = (Quat::from_rotation_y(rng.range(0.0, PI)), rng.range(-0.05, 0.05));
    let half = long * 0.088;
    let place = |t: f32, x: f32, z: f32| top + turn * Vec3::new(x + bow * long * t * t * 2.0, 0.0, z) - Vec3::Y * (long * t);
    let point = |i: usize, s: usize| {
        let (t, w, a) = (along_pod[i], width[i], s as f32 / 10.0 * TAU);
        // Thicker where a seed lies.
        let thick = if [4, 7].contains(&i) { 0.42 } else { 0.28 };
        place(t, a.cos() * half * w, a.sin() * half * w * thick)
    };
    let color = |i: usize, s: usize| velvet * (0.92 + 0.10 * (i as f32 * 1.7).sin()) * if s.is_multiple_of(5) { 1.25 } else { 1.0 };
    let ends = [place(-0.02, 0.0, 0.0), place(1.0, 0.0, 0.0)];
    shell(&mut b.accent, 9, 10, ends, 2, point, color, |i, s| Vec2::new(s as f32 / 10.0 * 0.4, along_pod[i]), |_| 0.8);
    b
}

// ---------------------------------------------------------------------------------------------- the wall

/// Courses of plain stone in front of a slab.
fn wall(l: &Look, rng: &mut LineageRng) -> MeshData {
    let mut m = MeshData::default();
    let (half, top) = (l.wide + 0.25, l.tall + 0.05);
    block(&mut m, Vec3::new(-half, -0.05, -0.24), Vec3::new(half, top, -0.008), Vec3::new(0.27, 0.25, 0.22));
    let courses = (top / 0.25).round().max(1.0);
    let high = top / courses;
    for j in 0..courses as u32 {
        let mut x = -half - rng.range(0.0, 0.4);
        while x < half {
            let next = x + rng.range(0.36, 0.62);
            let (a, b) = (x.max(-half), next.min(half));
            x = next;
            if b - a > 0.06 {
                let (y, tone) = (j as f32 * high, rng.range(0.27, 0.36));
                let color = Vec3::new(tone * 1.04, tone * 0.97, tone * 0.87);
                block(&mut m, Vec3::new(a + 0.004, y + 0.004, -0.03), Vec3::new(b - 0.004, y + high - 0.004, 0.0), color);
            }
        }
    }
    m
}

fn block(m: &mut MeshData, lo: Vec3, hi: Vec3, color: Vec3) {
    let (mid, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
    for n in [Vec3::Z, -Vec3::Z, Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y] {
        let u = if n.y == 0.0 { Vec3::Y.cross(n) } else { Vec3::X };
        let v = n.cross(u);
        let first = m.positions.len() as u32;
        for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = mid + (n + u * a + v * b) * half;
            m.positions.push(p);
            m.normals.push(n);
            m.uvs.push(Vec2::new(p.dot(u), p.dot(v)));
            m.colors.push(color);
            m.wind_weights.push(0.0);
            m.mat_ids.push(2);
        }
        m.indices.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shoots that creep along the edge of the wall once shared one line, one inside the other.
    #[test]
    fn no_two_shoots_share_a_line() {
        let recipe = SpeciesRecipe::from_toml(include_str!("../../../recipes/english_ivy.toml")).unwrap();
        for k in [0, 5, 6] {
            let seed = recipe.default_seed + k * 7919;
            let recipe = recipe.individual(seed);
            let (_, body, _) = build(&recipe, seed, recipe.age, recipe.season, false);
            let mut edges = std::collections::HashMap::new();
            for t in body.indices.as_chunks::<3>().0 {
                let c = t.map(|v| body.positions[v as usize].to_array().map(|x| (x * 5e4).round() as i32));
                for (a, b) in [(c[0], c[1]), (c[1], c[2]), (c[2], c[0])] {
                    *edges.entry((a.min(b), a.max(b))).or_insert(0) += usize::from(a != b);
                }
            }
            assert_eq!(edges.values().filter(|&&n| n > 2).count(), 0, "plant {k}");
        }
    }

    #[test]
    fn parts_sit_on_stems_and_the_wall_can_go() {
        for text in [include_str!("../../../recipes/english_ivy.toml"), include_str!("../../../recipes/wisteria_vine.toml")] {
            let mut recipe = SpeciesRecipe::from_toml(text).unwrap();
            let walls = |parts: &[PrototypeMesh]| parts.iter().filter(|p| p.name.starts_with("Wall")).count();
            assert_eq!(walls(&build(&recipe, 3, 1.0, Season::Summer, true).2), 1);
            recipe.vine.support = false;
            for (age, season) in [(0.3, Season::Summer), (1.0, Season::Spring), (1.0, Season::Autumn), (1.0, Season::Winter)] {
                let (graph, body, parts) = build(&recipe, 3, age, season, true);
                assert_eq!(walls(&parts), 0);
                assert!(!graph.organs.is_empty() && graph.bounds_max.is_finite() && body.positions.iter().all(|p| p.is_finite()));
                for foot in graph.organs.position.iter().step_by(23) {
                    let near = body.positions.iter().map(|p| p.distance(*foot)).fold(f32::MAX, f32::min);
                    assert!(near < 0.12, "{} {season:?}: a part {near} m from the nearest stem", recipe.id);
                }
            }
        }
    }
}
