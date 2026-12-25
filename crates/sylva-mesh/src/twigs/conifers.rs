//! Twigs of pines, with long needles in pairs, and of cypresses, with scales pressed to the shoot.
//! Like the other twigs they grow along `+Y`, upper side `+Z`, origin on the branch.

use super::{across, bud, tangent, wood_color, Twig, SKY};
use crate::parts::{crumb, shell, smooth_normals, withered};
use crate::prototypes::{leaf_tint, sample_poly};
use glam::{Quat, Vec2, Vec3};
use std::f32::consts::TAU;
use sylva_core::{MeshData, PrototypeMesh, PrototypeSpec, Season, SpeciesRecipe, TwigKind};

const GOLDEN: f32 = 2.399_963;

fn length(pts: &[Vec3]) -> f32 {
    pts.windows(2).map(|w| w[0].distance(w[1])).sum()
}

// ---------------------------------------------------------------------------------------------- paired needles

/// Pine-like twigs: every year's shoot ends in a whorl of short brushes, and the older wood behind them is bare.
pub fn tufted(spec: &PrototypeSpec, recipe: &SpeciesRecipe, season: Season, draft: bool) -> PrototypeMesh {
    let mut t = Twig::new(spec, recipe, season, draft);
    let len = recipe.foliage.twig_length * (0.88 + 0.24 * spec.vigor);
    let upright = spec.kind == TwigKind::Tip;
    // Side twigs curve up toward the light; a leader has its light straight ahead.
    let axis = t.path(Vec3::ZERO, Vec3::Y, len, 8, 0.06, if upright { 0.0 } else { -0.50 });
    brush(&mut t, &axis, 0.0042, 0.34);
    for (u, reach) in [(0.32f32, 0.46f32), (0.64, 0.33)] {
        let count = if draft { 2 } else { t.rng.range_u32(3, 4) };
        let spin = t.rng.range(0.0, TAU);
        for k in 0..count {
            let at = (u + t.rng.range(-0.025, 0.025)).clamp(0.05, 0.95);
            let (foot, tan) = (sample_poly(&axis, at), tangent(&axis, at));
            let (flat, up) = across(tan);
            let a = spin + (k as f32 + t.rng.range(-0.2, 0.2)) / count as f32 * TAU;
            // Few shoots grow downward.
            let lift = if upright { a.sin() } else { a.sin().max(-0.35) };
            let d = tan * t.rng.range(0.55, 0.90) + (flat * a.cos() + up * lift) * 0.85;
            let l = len * reach * t.rng.range(0.70, 1.15);
            let side = t.path(foot, d, l, 4, 0.07, if upright { 0.0 } else { -0.45 });
            brush(&mut t, &side, 0.0030, if u < 0.5 { 0.28 } else { 0.08 });
            if u < 0.5 && !draft {
                for s in [-1.0f32, 1.0] {
                    let (foot, tan) = (sample_poly(&side, 0.52), tangent(&side, 0.52));
                    let (flat, up) = across(tan);
                    let d = tan * 0.75 + flat * (s * t.rng.range(0.6, 0.9)) + up * t.rng.range(0.0, 0.4);
                    let l = l * t.rng.range(0.34, 0.52);
                    let small = t.path(foot, d, l, 3, 0.06, -0.2);
                    brush(&mut t, &small, 0.0022, 0.05);
                }
            }
        }
    }
    if spec.kind == TwigKind::Fruiting {
        let color = Vec3::from_array(recipe.accent_color.unwrap_or([0.20, 0.13, 0.075]));
        let spin = t.rng.range(0.0, TAU);
        let n = t.rng.range_u32(1, 3);
        for k in 0..n {
            // At the foot of a year's shoot, pointing back along the twig.
            let u = if k == 0 { 0.66 } else { 0.34 };
            let (at, tan) = (sample_poly(&axis, u), tangent(&axis, u));
            let (flat, up) = across(tan);
            let a = spin + k as f32 * 2.2;
            let out = (flat * a.cos() + up * (a.sin() * 0.5 - 0.35)).normalize_or(flat);
            let l = recipe.own("cone_length", 0.045) * t.rng.range(0.92, 1.08);
            let r = recipe.own("cone_width", 0.025) * 0.5 * t.rng.range(0.94, 1.06);
            let foot = at + out * (0.006 + r * 0.55);
            t.wood(&[at, at + out * 0.004, foot], 0.0024, 0.0024, wood_color(recipe));
            let shade = t.rng.range(0.85, 1.15);
            pointed_cone(&mut t.out.accent, foot - out * 0.002, (out * 0.50 - tan * 0.86).normalize_or(-tan), l, r, color * shade, draft);
        }
    }
    t.out
}

/// A shoot with its needles, in pairs all round it and leaning toward its tip. `bare` is the share at its base without any.
fn brush(t: &mut Twig, pts: &[Vec3], r0: f32, bare: f32) {
    let f = &t.recipe.foliage;
    let wood = wood_color(t.recipe) * t.rng.range(0.85, 1.12);
    let r1 = r0.min(0.0019);
    t.wood(pts, r0, r1, wood);
    let whole = t.lush > 0.80 && !t.draft;
    // In the shade fewer and slightly wider needles stand for all.
    let share = t.lush * if t.draft { 0.4 } else if whole { 1.0 } else { 0.65 };
    let bundle = match t.recipe.crown.needles.bundle {
        0 => 2,
        n => n,
    };
    let pairs = (length(pts) * (1.0 - bare) * f.leaves_per_prototype as f32 / bundle as f32 * share).ceil() as u32;
    let half = f.leaf_width * if whole { 0.5 } else { 0.72 };
    let base = f.color_for_season(t.season);
    let spin = t.rng.range(0.0, TAU);
    for i in 0..pairs {
        let u = bare + (1.0 - bare) * (i as f32 + t.rng.next_f32()) / pairs as f32;
        let (at, tan) = (sample_poly(pts, u), tangent(pts, u));
        let (flat, up) = across(tan);
        let a = spin + i as f32 * GOLDEN;
        let ring = flat * a.cos() + up * a.sin();
        let end = ((u - 0.86) / 0.14).max(0.0);
        let forward = tan * (0.72 + 0.95 * end + t.rng.range(0.0, 0.3));
        let d = (forward + ring * (0.82 - 0.40 * end) + t.rng.unit_vec3() * 0.12).normalize_or(tan);
        let l = f.leaf_length * t.rng.range(0.80, 1.14) * (1.0 - 0.18 * end);
        // The oldest needles sit furthest back; in autumn they turn and fall.
        let old = u < 0.5 && t.rng.chance(if t.season == Season::Autumn { 0.40 } else { 0.03 });
        let tint = leaf_tint(f, t.season, base, u * 0.6, false, &mut t.rng);
        let tint = if old { withered(tint, 0.85) * Vec3::new(1.35, 0.95, 0.65) } else { tint };
        let wide = d.cross(ring).normalize_or(flat);
        let r = r0 + (r1 - r0) * u;
        for k in 0..bundle {
            // Two needles part to the sides, more of them spread like a brush.
            let (s, q) = if bundle == 2 { ([-1.0f32, 1.0][k as usize], 0.0) } else { let a = (k as f32 + 0.5) / bundle as f32 * TAU; (a.cos(), a.sin() * 0.12) };
            let own = (d + wide * (s * t.rng.range(0.06, 0.17)) + ring * (s * 0.04 + q)).normalize_or(d);
            let turn = t.rng.range(0.5, 1.4) * s;
            let curl = tan * (l * t.rng.range(0.04, 0.16));
            let needle = Needle { foot: at + ring * (r * 0.7), along: own * l, curl, side: wide, half, turn };
            needle.draw(&mut t.out.foliage, up, tint, 0.55 + 0.45 * u, whole);
        }
    }
    let (tip, tan) = (pts[pts.len() - 1], tangent(pts, 1.0));
    if t.season == Season::Spring && t.lush > 0.55 {
        candle(t, tip, tan);
    } else if whole && r0 > 0.0025 {
        // Small side shoots hide theirs between the last needles.
        bud(&mut t.out.wood, tip - tan * 0.001, tan, 1.6, Vec3::new(0.26, 0.13, 0.07));
    }
}

/// The new year's shoot in spring: pale, upright, its needles still short and pressed to it.
fn candle(t: &mut Twig, tip: Vec3, tan: Vec3) {
    let l = t.rng.range(0.035, 0.085);
    let up = (tan * 0.9 + SKY * 0.5).normalize_or(tan);
    let pts = t.path(tip - tan * 0.002, up, l, 3, 0.05, 0.0);
    t.wood(&pts, 0.0030, 0.0020, Vec3::new(0.36, 0.32, 0.16));
    let f = &t.recipe.foliage;
    let base = f.color_for_season(Season::Spring) * 1.6;
    let n = if t.draft { 10 } else { 44 };
    for i in 0..n {
        let u = (i as f32 + 0.5) / n as f32;
        let (at, tan) = (sample_poly(&pts, u), tangent(&pts, u));
        let (flat, up) = across(tan);
        let a = i as f32 * GOLDEN;
        let ring = flat * a.cos() + up * a.sin();
        let d = (tan + ring * 0.28).normalize_or(tan) * (f.leaf_length * t.rng.range(0.16, 0.30));
        let side = d.cross(ring).normalize_or(flat);
        let needle = Needle { foot: at + ring * 0.0016, along: d, curl: Vec3::ZERO, side, half: f.leaf_width * 0.5, turn: 0.0 };
        needle.draw(&mut t.out.foliage, up, base * t.rng.range(0.85, 1.15), 1.0, false);
    }
    // Pollen cones crowd the foot of some of them.
    if t.rng.chance(0.3) && !t.draft {
        for i in 0..12 {
            let at = sample_poly(&pts, 0.04 + 0.022 * i as f32);
            let (flat, up) = across(up);
            let a = i as f32 * GOLDEN;
            let out = flat * a.cos() + up * a.sin();
            crumb(&mut t.out.accent, at + out * 0.0024, out, 0.0024, 0.006, true, Vec3::new(0.52, 0.38, 0.10), &mut t.rng);
        }
    }
}

struct Needle {
    foot: Vec3,
    along: Vec3,
    /// How far the tip has bent away from the straight line.
    curl: Vec3,
    side: Vec3,
    /// Half its width.
    half: f32,
    /// Twist from foot to tip, in radians.
    turn: f32,
}

impl Needle {
    /// A narrow blade, twisted along its length and pointed; lit as if it were round.
    fn draw(&self, m: &mut MeshData, up: Vec3, color: Vec3, wind: f32, whole: bool) {
        let rows: &[(f32, f32)] = if whole { &[(0.0, 0.8), (0.42, 1.0), (0.84, 0.8)] } else { &[(0.0, 0.8), (0.55, 1.0)] };
        let d = self.along.normalize_or(Vec3::Y);
        let flip = if d.cross(self.side).dot(up) < 0.0 { -1.0 } else { 1.0 };
        let b = m.positions.len() as u32;
        let mut push = |p: Vec3, normal: Vec3, x: f32, t: f32| {
            m.positions.push(p);
            m.normals.push(normal.normalize_or(up));
            m.uvs.push(Vec2::new(x, t));
            // Grey-brown sheath at the foot, paler point.
            m.colors.push(color * (0.62 + 0.42 * (t * 4.0).min(1.0) + 0.16 * t));
            m.wind_weights.push(wind);
            m.mat_ids.push(1);
        };
        let place = |t: f32| self.foot + self.along * t + self.curl * (t * t);
        let mut face = up;
        for &(t, w) in rows {
            let side = Quat::from_axis_angle(d, self.turn * t) * (self.side * flip);
            face = d.cross(side);
            for e in [-1.0f32, 1.0] {
                push(place(t) + side * (e * w * self.half), face + side * (e * 0.7), 0.5 + 0.3 * e, t);
            }
        }
        push(place(1.0), face, 0.5, 1.0);
        let last = rows.len() as u32 - 1;
        for r in 0..last {
            let a = b + r * 2;
            m.indices.extend([a, a + 2, a + 3, a, a + 3, a + 1]);
        }
        let a = b + last * 2;
        m.indices.extend([a, a + 2, a + 1]);
    }
}

/// An egg-shaped, pointed cone from `foot` along `dir`; its closed scales show as raised rhombs.
fn pointed_cone(m: &mut MeshData, foot: Vec3, dir: Vec3, len: f32, radius: f32, color: Vec3, draft: bool) {
    let turn = Quat::from_rotation_arc(Vec3::Y, dir);
    let girth = |t: f32| radius * (t.clamp(0.0, 1.0).powf(0.62) * std::f32::consts::PI).sin().max(0.0).powf(0.72);
    let surface = |t: f32, a: f32, off: f32| foot + turn * Vec3::new(a.cos() * girth(t) * off, t * len, a.sin() * girth(t) * off);
    let (rings, sides) = (9, 9);
    let level = |r: usize| (r as f32 + 0.5) / rings as f32;
    shell(
        m, rings, sides, [foot, foot + dir * len], 2,
        |r, s| surface(level(r), s as f32 / sides as f32 * TAU, 0.86),
        |_, _| color * 0.30,
        |r, s| Vec2::new(s as f32 / sides as f32, level(r)),
        |_| 0.5,
    );
    let n = if draft { 24 } else { 72 };
    for i in 0..n {
        let t = 0.05 + 0.90 * (i as f32 + 0.5) / n as f32;
        let a = i as f32 * GOLDEN;
        let g = girth(t).max(radius * 0.2);
        // Wide enough to meet the neighbours.
        let (da, dt) = ((radius * 0.38 * (0.4 + 0.6 * g / radius) / g).min(0.9), 0.085);
        let (v0, i0) = (m.positions.len(), m.indices.len());
        let rim = 0.94;
        let corners = [(t, a, 1.10, 1.30), (t, a + da, rim, 0.62), (t + dt, a, rim, 0.70), (t, a - da, rim, 0.62), (t - dt, a, rim, 0.50)];
        for (k, (t, a, off, shade)) in corners.into_iter().enumerate() {
            m.positions.push(surface(t.clamp(0.012, 0.988), a, off));
            m.normals.push(Vec3::ZERO);
            m.uvs.push([Vec2::splat(0.5), Vec2::new(1.0, 0.5), Vec2::new(0.5, 1.0), Vec2::new(0.0, 0.5), Vec2::new(0.5, 0.0)][k]);
            m.colors.push(color * shade);
            m.wind_weights.push(0.5);
            m.mat_ids.push(2);
        }
        let b = v0 as u32;
        m.indices.extend([b, b + 2, b + 1, b, b + 3, b + 2, b, b + 4, b + 3, b, b + 1, b + 4]);
        smooth_normals(m, v0, i0);
    }
}

// ---------------------------------------------------------------------------------------------- scale leaves

/// Cypress-like twigs: an upright tuft of thin round cords that fork in every direction, each hidden by pressed scales.
/// `leaf_length` is one scale, `leaf_width` the thickness of a cord, `leaves_per_prototype` the forks per metre of shoot.
pub fn scaled(spec: &PrototypeSpec, recipe: &SpeciesRecipe, season: Season, draft: bool) -> PrototypeMesh {
    let mut t = Twig::new(spec, recipe, season, draft);
    let berries = spec.kind == TwigKind::Fruiting && recipe.crown.needles.cone == sylva_core::ConeForm::Berry;
    let fruiting = spec.kind == TwigKind::Fruiting && !berries;
    let len = recipe.foliage.twig_length * if fruiting { 0.6 } else { 0.9 + 0.2 * spec.vigor };
    let axis = t.path(Vec3::ZERO, Vec3::Y, len, 9, 0.07, 0.0);
    let thick = recipe.foliage.leaf_width * 0.5;
    let flat = recipe.crown.needles.flat;
    let wood = wood_color(recipe) * t.rng.range(0.85, 1.12);
    // Brown below, green where the scales are still alive.
    let green = 5;
    t.wood(&axis[..=green], 0.0022, thick * 1.7, wood);
    let step = recipe.foliage.leaf_length * 3.0;
    cord(&mut t, &axis[green - 1..], thick * 1.9, thick * 1.1, step);
    // Side shoots start on the line as it is drawn, not on the curve it cuts short.
    let axis: Vec<Vec3> = axis[..green - 1].iter().copied().chain(drawn(&axis[green - 1..], step)).collect();
    let n = match (draft, fruiting) {
        (true, _) => 6,
        (_, true) => 7,
        _ => 17,
    };
    for i in 0..n {
        let u = 0.05 + 0.90 * (i as f32 + t.rng.range(-0.3, 0.3)).max(0.0) / n as f32;
        let (foot, tan) = (sample_poly(&axis, u), tangent(&axis, u));
        let (x, y) = across(tan);
        let a = i as f32 * GOLDEN + t.rng.range(-0.3, 0.3);
        let out = in_plane(x * a.cos() + y * a.sin(), x, i, flat);
        let l = len * (0.12 + 0.40 * (1.0 - u)) * t.rng.range(0.75, 1.2);
        let d = (tan * t.rng.range(0.75, 1.05) + out * 0.70).normalize_or(tan);
        // Every shoot turns up as it grows.
        let side: Vec<Vec3> = (0..=5).map(|k| k as f32 / 5.0).map(|s| foot + d * (l * s) + Vec3::Y * (0.26 * l * s * s)).collect();
        let side = spray(&mut t, &side, thick);
        if berries {
            hang_berries(&mut t, &side);
        }
    }
    if fruiting {
        let ripe = Vec3::from_array(recipe.accent_color.unwrap_or([0.21, 0.165, 0.12]));
        let spin = t.rng.range(0.0, TAU);
        for k in 0..t.rng.range_u32(2, 4) {
            let u = 0.16 + 0.17 * k as f32;
            let (at, tan) = (sample_poly(&axis, u), tangent(&axis, u));
            let (x, y) = across(tan);
            let a = spin + k as f32 * 2.1;
            let out = (x * a.cos() + y * a.sin() + tan * 0.35).normalize_or(x);
            let l = recipe.own("cone_length", 0.030) * t.rng.range(0.90, 1.10);
            let foot = at + out * 0.008;
            t.wood(&[at, at + out * 0.004, foot + out * 0.002], 0.0020, 0.0024, wood);
            // A cone takes two years to ripen, so green and brown ones hang side by side.
            let color = if t.rng.chance(0.4) { Vec3::new(0.17, 0.21, 0.075) } else { ripe * t.rng.range(0.85, 1.15) };
            let shields = recipe.own("cone_scales", 12.0).round().max(6.0) as usize;
            shield_cone(&mut t, foot, out, l, shields, color);
        }
    }
    t.out
}

/// Small smooth berries under a bloom of wax, each on the end of a tiny side cord.
fn hang_berries(t: &mut Twig, side: &[Vec3]) {
    let ripe = Vec3::from_array(t.recipe.accent_color.unwrap_or([0.12, 0.17, 0.32]));
    let sides = if t.draft { 4 } else { 6 };
    let n = (length(side) / 0.011).min(7.0) as usize;
    for k in 0..n {
        let u = 0.2 + 0.72 * (k as f32 + t.rng.range(0.1, 0.9)) / n as f32;
        let (at, tan) = (sample_poly(side, u), tangent(side, u));
        let (x, y) = across(tan);
        let a = k as f32 * GOLDEN + t.rng.range(-0.5, 0.5);
        let out = (x * a.cos() + y * a.sin() + tan * 0.4).normalize_or(x);
        let l = t.recipe.own("cone_length", 0.0055) * t.rng.range(0.85, 1.1);
        let foot = at + out * t.rng.range(0.003, 0.006);
        t.wood(&[at, foot + out * (l * 0.1)], 0.0006, 0.0006, Vec3::new(0.09, 0.13, 0.05));
        // Some are still green.
        let color = if t.rng.chance(0.2) { Vec3::new(0.16, 0.24, 0.16) } else { ripe * t.rng.range(0.8, 1.25) };
        let steps = if t.draft { 3 } else { 5 };
        let turn = |i: usize| i as f32 / steps as f32 * std::f32::consts::PI;
        let line: Vec<Vec3> = (0..=steps).map(|i| foot + out * (l * 0.5 * (1.0 - turn(i).cos()))).collect();
        let radii: Vec<f32> = (0..=steps).map(|i| l * 0.48 * turn(i).sin().max(0.03)).collect();
        crate::families::add_tube(&mut t.out.accent, &line, &radii, color, color * 0.9, sides, 0, true);
    }
}

/// Turns shoot `i` from the direction `out` toward the plane of a flat spray, left and right by turns.
fn in_plane(out: Vec3, sideways: Vec3, i: usize, flat: f32) -> Vec3 {
    if flat <= 0.0 {
        return out;
    }
    let side = if i.is_multiple_of(2) { sideways } else { -sideways };
    out.lerp(side, flat).normalize_or(side)
}

/// A side shoot: a cord with shorter cords on all sides, the longer ones forked again. Gives back the line it is drawn along.
fn spray(t: &mut Twig, pts: &[Vec3], thick: f32) -> Vec<Vec3> {
    let scale = t.recipe.foliage.leaf_length;
    let whole = t.lush > 0.80 && !t.draft;
    let step = if whole { scale * 2.0 } else { scale * 5.0 };
    cord(t, pts, thick * 1.45, thick * 1.05, step);
    let pts = &drawn(pts, step)[..];
    let len = length(pts);
    let forks = t.recipe.foliage.leaves_per_prototype as f32 * if t.draft { 0.35 } else if whole { 1.0 } else { 0.6 };
    let n = (len * forks).round().max(1.0) as u32;
    let spin = t.rng.range(0.0, TAU);
    let flat = t.recipe.crown.needles.flat;
    for i in 0..n {
        let u = (0.10 + 0.86 * (i as f32 + t.rng.range(0.2, 0.8)) / n as f32).min(0.97);
        let (foot, tan) = (sample_poly(pts, u), tangent(pts, u));
        let (x, y) = across(tan);
        let a = spin + i as f32 * GOLDEN;
        let out = in_plane(x * a.cos() + y * a.sin(), x, i as usize, flat);
        let l = (len * (1.0 - u) * 0.42 + 0.009).min(0.045) * t.rng.range(0.65, 1.2);
        let d = (tan * 0.95 + out * 0.75 + Vec3::Y * 0.15).normalize_or(tan);
        let sub = [foot, foot + d * (l * 0.5), foot + d * l + Vec3::Y * (l * 0.14)];
        let step = if whole { scale * 2.0 } else { l };
        cord(t, &sub, thick * 1.15, thick * 0.95, step);
        let sub = drawn(&sub, step);
        if l > 0.016 && !t.draft {
            let m = (l * forks * 1.1) as u32;
            for k in 0..m {
                let v = 0.22 + 0.62 * (k as f32 + 0.5) / m as f32;
                let at = sample_poly(&sub, v);
                let (x, y) = across(d);
                let b = a + k as f32 * GOLDEN + 1.2;
                let e = (d * 0.95 + in_plane(x * b.cos() + y * b.sin(), x, k as usize, flat) * 0.75).normalize_or(d);
                let s = t.rng.range(0.005, 0.011);
                cord(t, &[at, at + e * s], thick, thick * 0.9, s);
            }
        }
    }
    pts.to_vec()
}

/// How many rings `cord` puts on a line, and how far along the last one stands. It keeps back from the tip, which closes to a point.
fn rings(len: f32, step: f32) -> (u32, f32) {
    let n = (len / step).round().max(1.0) as u32;
    (n, 1.0 - (0.4 / n as f32).min(0.0025 / len.max(0.001)))
}

/// The line that `cord` really draws: straight from ring to ring, and on to the tip.
fn drawn(pts: &[Vec3], step: f32) -> Vec<Vec3> {
    let (n, end) = rings(length(pts), step);
    (0..=n).map(|k| sample_poly(pts, k as f32 / n as f32 * end)).chain(pts.last().copied()).collect()
}

/// A shoot hidden by scales: three-sided, each ring of corners turned against the last. A ring every `step`.
fn cord(t: &mut Twig, pts: &[Vec3], r0: f32, r1: f32, step: f32) {
    const SIDES: u32 = 3;
    let f = &t.recipe.foliage;
    let whole = t.lush > 0.80 && !t.draft;
    // Where no light gets in, fewer and thicker cords stand for all.
    let fat = if whole { 1.15 } else { 1.65 };
    let len = length(pts);
    let (n, end) = rings(len, step);
    let base = f.color_for_season(t.season);
    let tint = leaf_tint(f, t.season, base, 0.5, false, &mut t.rng);
    // Growing ends are paler; toward spring they are yellow with pollen.
    let fresh = match t.season {
        Season::Winter => tint.lerp(Vec3::new(0.26, 0.19, 0.055), 0.45),
        Season::Spring => tint * Vec3::new(1.7, 1.55, 1.2),
        _ => tint * Vec3::new(1.40, 1.30, 1.05),
    };
    let across_foot = across(tangent(pts, 0.0)).0;
    let m = &mut t.out.foliage;
    let b = m.positions.len() as u32;
    for k in 0..=n {
        let u = k as f32 / n as f32 * end;
        let (p, tan) = (sample_poly(pts, u), tangent(pts, u));
        let x = (across_foot - tan * tan.dot(across_foot)).normalize_or(tan.any_orthonormal_vector());
        let y = tan.cross(x);
        let r = (r0 + (r1 - r0) * u) * fat;
        let shade = if k % 2 == 0 { 0.84 } else { 1.12 };
        let color = tint.lerp(fresh, ((u - 0.55) / 0.45).max(0.0));
        for s in 0..SIDES {
            let a = (s as f32 + 0.5 * (k % 2) as f32) / SIDES as f32 * TAU;
            let out = x * a.cos() + y * a.sin();
            m.positions.push(p + out * r);
            m.normals.push(out);
            m.uvs.push(Vec2::new(0.35 + 0.1 * s as f32, 0.15 + 0.7 * u));
            m.colors.push(color * shade);
            m.wind_weights.push(0.6 + 0.4 * u);
            m.mat_ids.push(1);
        }
    }
    m.positions.push(pts[pts.len() - 1]);
    m.normals.push(tangent(pts, 1.0));
    m.uvs.push(Vec2::new(0.5, 0.9));
    m.colors.push(fresh);
    m.wind_weights.push(1.0);
    m.mat_ids.push(1);
    let at = |k: u32, s: u32| b + k * SIDES + s % SIDES;
    for k in 0..n {
        for s in 0..SIDES {
            m.indices.extend(if k % 2 == 0 {
                [at(k, s), at(k, s + 1), at(k + 1, s), at(k, s + 1), at(k + 1, s + 1), at(k + 1, s)]
            } else {
                [at(k, s), at(k, s + 1), at(k + 1, s + 1), at(k, s), at(k + 1, s + 1), at(k + 1, s)]
            });
        }
    }
    for s in 0..SIDES {
        m.indices.extend([at(n, s), at(n, s + 1), b + (n + 1) * SIDES]);
    }
}

/// A woody ball of shields that meet edge to edge, each with a small point in its middle. It hangs on `foot`, facing `dir`.
pub(super) fn shield_cone(t: &mut Twig, foot: Vec3, dir: Vec3, len: f32, shields: usize, color: Vec3) {
    let turn = Quat::from_rotation_arc(Vec3::Y, dir);
    let spin = t.rng.range(0.0, TAU);
    let middles: Vec<(Vec3, f32)> = (0..shields).map(|i| {
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / shields as f32;
        let (q, a) = ((1.0 - y * y).sqrt(), spin + i as f32 * GOLDEN);
        ((Vec3::new(a.cos() * q, y, a.sin() * q) + t.rng.unit_vec3() * 0.12).normalize(), t.rng.range(0.82, 1.15))
    }).collect();
    // Half the angle between neighbouring shields.
    let size = 1.9 / (shields as f32).sqrt();
    // Distance from the middle of the cone in shares of its radius, and shade, in direction `d`.
    let look = |d: Vec3| {
        let (mut near, mut next, mut tone) = (9.0f32, 9.0f32, 1.0f32);
        for (c, own) in &middles {
            let a = c.dot(d).clamp(-1.0, 1.0).acos();
            if a < near {
                (next, near, tone) = (near, a, *own);
            } else {
                next = next.min(a);
            }
        }
        let seam = 1.0 - ((next - near) / 0.22).clamp(0.0, 1.0);
        let point = (-(near / 0.13).powi(2)).exp();
        let dome = 1.0 - (near / size).powi(2).min(1.0);
        (0.94 + 0.05 * dome - 0.09 * seam * seam + 0.09 * point, tone * (1.0 - 0.72 * seam * seam) * (1.0 + 0.35 * point))
    };
    let (rings, sides) = if t.draft { (8, 12) } else { (16, 26) };
    let heading = |r: usize, s: usize| {
        let (v, a) = ((r as f32 + 0.8) / (rings as f32 + 0.6) * std::f32::consts::PI, s as f32 / sides as f32 * TAU);
        Vec3::new(a.cos() * v.sin(), -v.cos(), a.sin() * v.sin())
    };
    let middle = foot + dir * (len * 0.46);
    // A little longer than wide.
    let at = |d: Vec3| middle + turn * (d * Vec3::new(0.46, 0.5, 0.46) * (len * look(d).0));
    shell(
        &mut t.out.accent, rings, sides, [at(-Vec3::Y), at(Vec3::Y)], 2,
        |r, s| at(heading(r, s)),
        |r, s| color * look(heading(r, s)).1,
        |r, s| Vec2::new(s as f32 / sides as f32, r as f32 / rings as f32),
        |_| 0.5,
    );
}
