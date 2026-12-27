//! Twigs of the `excurrent` and `decurrent` growth models: grown along `+Y`, upper side `+Z`, origin on the branch.

use crate::leaf_mesh::{lobed_leaf, transform_mesh};
use crate::families::add_tube;
use crate::parts::{shell, smooth_normals, withered};
use crate::prototypes::{add_micro_tube, leaf_tint, sample_poly};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use sylva_core::{LineageRng, MeshData, PrototypeMesh, PrototypeSpec, Season, SpeciesRecipe, TwigKind};

pub mod along;

/// Dorsal direction of every twig: the side turned to the sky.
const SKY: Vec3 = Vec3::Z;

pub mod conifers;

struct Twig<'a> {
    recipe: &'a SpeciesRecipe,
    season: Season,
    draft: bool,
    rng: LineageRng,
    /// Share of the full foliage: twigs that grew in shade carry less.
    lush: f32,
    /// Points drawn per step of a path, so that crooked shoots bend instead of breaking.
    fine: usize,
    out: PrototypeMesh,
    /// Where big fruit hang, and how thick they are.
    big: Vec<(Vec3, f32)>,
}

impl<'a> Twig<'a> {
    fn new(spec: &PrototypeSpec, recipe: &'a SpeciesRecipe, season: Season, draft: bool) -> Self {
        let empty = MeshData::default;
        Self {
            recipe, season, draft,
            rng: LineageRng::new(spec.seed),
            lush: 0.28 + 0.78 * spec.light_exposure,
            fine: 1,
            big: Vec::new(),
            out: PrototypeMesh { name: spec.name.clone(), wood: empty(), foliage: empty(), accent: empty(), stem: None },
        }
    }

    /// A path that keeps its heading but wanders, bending by `droop` radians over its length.
    fn path(&mut self, from: Vec3, dir: Vec3, len: f32, steps: usize, wander: f32, droop: f32) -> Vec<Vec3> {
        let (mut p, mut d) = (from, dir.normalize_or(Vec3::Y));
        let mut pts = vec![p];
        for _ in 0..steps {
            d = (d + self.rng.unit_vec3() * wander - SKY * (droop / steps as f32)).normalize_or(d);
            p += d * (len / steps as f32);
            pts.push(p);
        }
        if self.fine < 2 {
            return pts;
        }
        let n = steps * self.fine;
        (0..=n).map(|i| {
            let k = (i / self.fine).min(steps - 1);
            sylva_core::curve_at(&pts, k, i as f32 / self.fine as f32 - k as f32).0
        }).collect()
    }

    /// A round stem with bark at its true scale, closed at the tip by the bud that sits there.
    fn stem(&mut self, pts: &[Vec3], r0: f32, r1: f32, color: Vec3) {
        if self.draft {
            return self.wood(pts, r0, r1, color);
        }
        let last = (pts.len() - 1) as f32;
        let nodes = 4.0 + self.rng.next_f32() * 3.0;
        // Slightly swollen where leaves once stood.
        let radii: Vec<f32> = (0..pts.len()).map(|i| {
            let t = i as f32 / last;
            (r0 + (r1 - r0) * t) * (1.0 + 0.16 * (t * nodes * TAU).cos().max(0.0).powi(4))
        }).collect();
        let (v0, at) = (self.out.wood.uvs.len(), Vec2::new(self.rng.next_f32(), self.rng.next_f32()));
        add_tube(&mut self.out.wood, pts, &radii, color, color * Vec3::new(1.12, 1.02, 0.9), 5, 0, true);
        for uv in &mut self.out.wood.uvs[v0..] {
            *uv = at + *uv * Vec2::new(TAU * r0, 0.24);
        }
    }

    fn wood(&mut self, pts: &[Vec3], r0: f32, r1: f32, color: Vec3) {
        add_micro_tube(&mut self.out.wood, pts, r0, r1, color, if r0 > 0.004 { 5 } else { 3 });
    }
}

fn tangent(pts: &[Vec3], t: f32) -> Vec3 {
    (sample_poly(pts, (t + 0.04).min(1.0)) - sample_poly(pts, (t - 0.04).max(0.0))).normalize_or(Vec3::Y)
}

/// Unit vectors across a shoot: (sideways, upward).
fn across(tan: Vec3) -> (Vec3, Vec3) {
    let up = (SKY - tan * tan.dot(SKY)).normalize_or(Vec3::X);
    (tan.cross(up), up)
}

// ---------------------------------------------------------------------------------------------- needles

/// Spruce-like twigs: single stiff needles all round the shoot, fewest underneath, on ribbed orange-brown wood.
pub fn needled(spec: &PrototypeSpec, recipe: &SpeciesRecipe, season: Season, draft: bool) -> PrototypeMesh {
    let mut t = Twig::new(spec, recipe, season, draft);
    let len = recipe.foliage.twig_length;
    match spec.kind {
        TwigKind::Spray => {
            // A flat fan: side shoots on both sides, longest near the base, some carrying shoots of their own.
            let droop = 0.15 + 0.35 * spec.droop;
            let axis = t.path(Vec3::ZERO, Vec3::Y, len, 9, 0.05, droop);
            shoot(&mut t, &axis, 0.0036, 0.10);
            let pairs = if draft { 4 } else { 8 };
            let paired = recipe.crown.needles.opposite;
            for i in 0..pairs {
                let u = 0.10 + 0.84 * i as f32 / pairs as f32;
                for side in [-1.0f32, 1.0] {
                    if t.rng.chance(0.07) {
                        continue;
                    }
                    let u = if paired { u + 0.02 } else { (u + side * 0.022 + t.rng.range(-0.035, 0.035)).clamp(0.03, 0.97) };
                    let (at, tan) = (sample_poly(&axis, u), tangent(&axis, u));
                    let (flat, up) = across(tan);
                    let l = (len * (1.0 - u) * 0.52 + 0.035).min(len * 0.36) * t.rng.range(0.55, 1.2);
                    let d = tan * t.rng.range(0.6, 0.95) + flat * (side * t.rng.range(0.62, 0.85)) + up * t.rng.range(-0.16, 0.10);
                    let side_axis = t.path(at, d, l, 3, 0.09, droop * 0.9);
                    shoot(&mut t, &side_axis, 0.0022, 0.0);
                    if l > len * 0.17 {
                        for (k, s) in [(0.36, side), (0.62, -side)] {
                            let (at, tan) = (sample_poly(&side_axis, k), tangent(&side_axis, k));
                            let (flat, _) = across(tan);
                            let sub = l * (1.0 - k) * t.rng.range(0.45, 0.7) + 0.02;
                            let p = t.path(at, tan * 0.75 + flat * (s * 0.7), sub, 2, 0.04, droop * 0.6);
                            shoot(&mut t, &p, 0.0016, 0.0);
                        }
                    }
                }
            }
        }
        TwigKind::Hanging => {
            // A tassel: here `+Y` points down, so shoots leave the axis at a narrow angle all round it.
            let axis = t.path(Vec3::ZERO, Vec3::Y, len * 0.95, 9, 0.045, 0.0);
            shoot(&mut t, &axis, 0.0026, 0.04);
            let n = if draft { 5 } else { 9 };
            for i in 0..n {
                let u = 0.08 + 0.84 * (i as f32 + t.rng.range(-0.3, 0.3)).max(0.0) / n as f32;
                let (at, tan) = (sample_poly(&axis, u), tangent(&axis, u));
                let (x, y) = across(tan);
                let a = i as f32 * 2.399_963;
                let l = len * t.rng.range(0.10, 0.34) * (1.0 - 0.45 * u);
                let p = t.path(at, tan * 0.95 + (x * a.cos() + y * a.sin()) * 0.45, l, 2, 0.05, 0.0);
                shoot(&mut t, &p, 0.0017, 0.0);
            }
        }
        TwigKind::Tip => {
            let axis = t.path(Vec3::ZERO, Vec3::Y, len * 0.8, 7, 0.015, 0.0);
            shoot(&mut t, &axis, 0.0075, 0.0);
            // Last year's whorl at its foot, no two shoots alike, and a few weak ones scattered up the leader.
            let (whorl, weak) = (t.rng.range_u32(4, 6), t.rng.range_u32(3, 6));
            let spin = t.rng.range(0.0, TAU);
            for k in 0..whorl + weak {
                let ring = k < whorl;
                let a = if ring { spin + k as f32 / whorl as f32 * TAU + t.rng.range(-0.35, 0.35) } else { t.rng.range(0.0, TAU) };
                let u = if ring { t.rng.range(0.01, 0.07) } else { t.rng.range(0.12, 0.62) };
                let l = len * if ring { t.rng.range(0.26, 0.56) } else { t.rng.range(0.07, 0.20) };
                let d = Vec3::new(a.cos(), t.rng.range(0.55, 1.15), a.sin());
                let p = t.path(sample_poly(&axis, u), d, l, 5, 0.05, 0.0);
                shoot(&mut t, &p, 0.0026, 0.0);
            }
        }
        TwigKind::Pendant(_) => {}
        TwigKind::Fruiting => {
            let axis = t.path(Vec3::ZERO, Vec3::Y, len * 0.16, 3, 0.05, 0.0);
            shoot(&mut t, &axis, 0.0036, 0.0);
            let n = t.rng.range_u32(1, 3);
            let color = Vec3::from_array(recipe.accent_color.unwrap_or([0.20, 0.10, 0.045]));
            for k in 0..n {
                let a = k as f32 / n as f32 * TAU + t.rng.range(-0.3, 0.3);
                let out = Vec3::new(a.cos(), 0.0, a.sin());
                let at = sample_poly(&axis, 0.55 + 0.4 * k as f32 / n as f32);
                let hang = (Vec3::Y + out * 0.22).normalize();
                let foot = at + out * 0.012 + Vec3::Y * 0.012;
                t.wood(&[at, foot, foot + hang * 0.012], 0.0032, 0.0032, wood_color(recipe));
                let (l, r) = (recipe.own("cone_length", 0.13) * t.rng.range(0.93, 1.07), recipe.own("cone_width", 0.0345) * 0.5 * t.rng.range(0.93, 1.07));
                let shade = t.rng.range(0.85, 1.15);
                if recipe.crown.needles.cone == sylva_core::ConeForm::Ball {
                    let shields = recipe.own("cone_scales", 12.0).round().max(3.0) as usize;
                    conifers::shield_cone(&mut t, foot, hang, l, shields, color * shade);
                    continue;
                }
                cone(&mut t.out.accent, foot + hang * 0.006, hang, l, r, color * shade, draft);
            }
            for k in 0..4 {
                let a = k as f32 * 1.7 + 0.5;
                let l = len * t.rng.range(0.16, 0.28);
                let p = t.path(sample_poly(&axis, 0.3 + 0.2 * k as f32), Vec3::new(a.cos(), 0.4, a.sin()), l, 4, 0.05, 0.0);
                shoot(&mut t, &p, 0.0020, 0.0);
            }
        }
    }
    t.out
}

fn wood_color(recipe: &SpeciesRecipe) -> Vec3 {
    Vec3::from_array(recipe.foliage.twig_color.unwrap_or(recipe.bark.upper_color))
}

/// A shoot with its needles. `bare` is the share at its base that has lost them.
fn shoot(t: &mut Twig, pts: &[Vec3], r0: f32, bare: f32) {
    let f = &t.recipe.foliage;
    let wood = wood_color(t.recipe) * t.rng.range(0.85, 1.12);
    t.wood(pts, r0, 0.0005, wood);
    let form = &t.recipe.crown.needles;
    if f.deciduous && t.season == Season::Winter && form.spur <= 0.0 {
        return;
    }
    if form.bundle > 0 {
        return bundles(t, pts, r0, bare, wood);
    }
    let len: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    // Leaves per metre of shoot.
    let n = (len * f.leaves_per_prototype as f32 * t.lush * if t.draft { 0.5 } else { 1.0 }).ceil() as u32;
    let base = f.color_for_season(t.season);
    let spin = t.rng.next_f32();
    // In the shade inside the crown a needle is a sliver; out in the light it has its true shape.
    let whole = t.lush > 0.62 && !t.draft;
    // Slivers in the shade are widened a little to stand for their neighbours.
    let n = if whole { n } else { n * 9 / 10 };
    let mut last = 0.0;
    for i in 0..n {
        let u = if form.opposite && i % 2 == 1 { last } else { bare + (1.0 - bare) * (i as f32 + t.rng.next_f32()) / n as f32 };
        last = u;
        let (at, tan) = (sample_poly(pts, u), tangent(pts, u));
        let (flat, up) = across(tan);
        // All round the shoot; those from the underside curve out to the sides.
        let a = if form.opposite {
            let turn = if i / 2 % 2 == 0 { 0.4 } else { 0.4 + 0.5 * PI };
            turn * (1.0 - form.flat) + (i % 2) as f32 * PI
        } else {
            (spin + i as f32 * 0.618_034).fract() * TAU
        };
        // They stand closest along the top, where they hide the shoot.
        let a = if form.opposite { a } else { a + 0.55 * a.cos() };
        let ring = (flat * a.cos() + up * if a.sin() < 0.0 { a.sin() * 0.45 } else { a.sin() }).normalize_or(up);
        // Combed into two ranks: every needle swings out to the side it is on, the upper ones less.
        let ring = if form.flat > 0.0 { ring.lerp(flat * a.cos().signum() + up * (0.22 * a.sin()), form.flat).normalize_or(flat) } else { ring };
        let end = ((u - 0.90) / 0.10).max(0.0);
        let mut c = leaf_tint(f, t.season, base, u, true, &mut t.rng);
        if t.season == Season::Spring && u > 0.55 {
            // The new year's growth.
            c = c.lerp(f.color_for_season(Season::Spring) * 1.7, 0.8);
        }
        let d = (tan * ((0.80 + 0.9 * end + 0.45 * a.sin().max(0.0)) * (1.0 - 0.55 * form.flat)) + ring * 0.80 + up * 0.12 + t.rng.unit_vec3() * if form.opposite { 0.06 } else { 0.14 }).normalize_or(tan);
        let l = f.leaf_length * t.rng.range(0.78, 1.15) * (1.0 - 0.25 * end);
        // Flat needles turn their upper side to the sky.
        let side = d.cross(if form.flat > 0.0 { ring.lerp(up, form.flat) } else { ring }).normalize_or(flat);
        // One with four sides is a rod that shows now a side and now an edge.
        let square = form.flat == 0.0 && form.under.is_none();
        let side = if square { Quat::from_axis_angle(d, t.rng.range(-0.95, 0.95)) * side } else { side };
        let side = side * (f.leaf_width * if whole { 0.5 } else { 0.7 });
        if square && whole {
            rod(&mut t.out.foliage, at, d * l, side, up, c, 0.55 + 0.45 * u);
        } else {
            needle(&mut t.out.foliage, at, d * l, side, up, c, 0.55 + 0.45 * u, (whole || square).then_some(if square { 0.88 } else { 0.84 }));
        }
        if let (Some(under), true) = (form.under, whole) {
            belly(&mut t.out.foliage, at - up * 0.0005, d * l, side, -up, Vec3::from_array(under), 0.55 + 0.45 * u);
        }
    }
}

/// Needles that spring together from one point: whorls round the shoot, or rosettes on short spurs, which stay in winter.
fn bundles(t: &mut Twig, pts: &[Vec3], r0: f32, bare: f32, wood: Vec3) {
    let f = &t.recipe.foliage;
    let form = &t.recipe.crown.needles;
    let len: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    let gone = f.deciduous && t.season == Season::Winter;
    let whole = t.lush > 0.62 && !t.draft;
    // In the shade fewer, wider needles stand for all.
    let count = if whole { form.bundle } else { (form.bundle * 3).div_ceil(5).max(2) };
    let half = f.leaf_width * if whole { 0.5 } else { 0.8 };
    let nodes = ((len * (1.0 - bare) / form.gap.max(0.001) * if t.draft { 0.5 } else { 1.0 }) as u32).max(1);
    let base = f.color_for_season(t.season);
    for i in 0..nodes {
        let u = bare + (1.0 - bare) * (i as f32 + t.rng.range(0.3, 0.9)) / nodes as f32;
        let (at, tan) = (sample_poly(pts, u), tangent(pts, u));
        let (flat, up) = across(tan);
        let turn = i as f32 * if form.spur > 0.0 { 2.399_963 } else { PI / form.bundle as f32 };
        let out = (flat * turn.cos() + up * turn.sin()).normalize_or(up);
        let c = leaf_tint(f, t.season, base, u, true, &mut t.rng);
        let (hub, axis) = if form.spur > 0.0 {
            let s = form.spur * t.rng.range(0.7, 1.2);
            t.wood(&[at, at + out * (s * 0.5), at + out * s], r0.min(0.0016) + 0.0004, 0.0014, wood);
            (at + out * s, (out + tan * 0.25 + up * 0.25).normalize_or(out))
        } else {
            (at, tan)
        };
        if gone {
            continue;
        }
        let (x, y) = axis.any_orthonormal_pair();
        let spin = if form.spur > 0.0 { t.rng.range(0.0, TAU) } else { turn };
        for k in 0..count {
            // On a spur they fill a wide bowl; round a shoot they stand off at one angle.
            let (a, open) = if form.spur > 0.0 {
                (spin + k as f32 * 2.399_963, 0.25 + 1.5 * ((k as f32 + 0.5) / count as f32).sqrt())
            } else {
                (spin + k as f32 / count as f32 * TAU, 1.0)
            };
            let d = if form.spur > 0.0 {
                (axis + (x * a.cos() + y * a.sin()) * open + t.rng.unit_vec3() * 0.12).normalize_or(axis)
            } else {
                (tan * 0.62 + (flat * a.cos() + up * a.sin()) + t.rng.unit_vec3() * 0.10).normalize_or(axis)
            };
            let l = f.leaf_length * t.rng.range(0.8, 1.12);
            let side = d.cross(axis).normalize_or(flat) * half;
            needle(&mut t.out.foliage, hub, d * l, side, up, c * t.rng.range(0.9, 1.1), 0.55 + 0.45 * u, whole.then_some(0.84));
        }
    }
}

/// The pale lower side of a needle: one triangle, broadest near the tip, just below the needle itself.
fn belly(m: &mut MeshData, at: Vec3, d: Vec3, side: Vec3, down: Vec3, c: Vec3, wind: f32) {
    let b = m.positions.len() as u32;
    let mut n = side.cross(d).normalize_or(down);
    let mut side = side;
    if n.dot(down) < 0.0 {
        (n, side) = (-n, -side);
    }
    for (p, uv, shade) in [
        (at, Vec2::new(0.5, 0.0), 0.78),
        (at + d * 0.9 + side, Vec2::new(0.68, 0.9), 1.10),
        (at + d * 0.9 - side, Vec2::new(0.32, 0.9), 1.10),
    ] {
        m.positions.push(p);
        m.normals.push(n);
        m.uvs.push(uv);
        m.colors.push(c * shade);
        m.wind_weights.push(wind);
        m.mat_ids.push(1);
    }
    m.indices.extend([b, b + 1, b + 2]);
}

/// A needle with four sides: two of them, which meet in an edge, as thick as it is wide, narrow at its foot and drawn out to a point.
fn rod(m: &mut MeshData, at: Vec3, d: Vec3, side: Vec3, up: Vec3, c: Vec3, wind: f32) {
    let b = m.positions.len() as u32;
    let mut n = side.cross(d).normalize_or(up);
    let mut side = side;
    if n.dot(up) < 0.0 {
        (n, side) = (-n, -side);
    }
    let (half, out) = (side.length(), side.normalize_or(up));
    let mut push = |p: Vec3, normal: Vec3, uv: Vec2, shade: f32| {
        m.positions.push(p);
        m.normals.push(normal.normalize_or(up));
        m.uvs.push(uv);
        m.colors.push(c * shade);
        m.wind_weights.push(wind);
        m.mat_ids.push(1);
    };
    for (t, wide, shade) in [(0.0, 0.35, 0.60), (0.55, 1.0, 1.0)] {
        for e in [-1.0, 0.0, 1.0] {
            let over = (1.0 - f32::abs(e)) * half;
            push(at + d * t + (side * e + n * over) * wide, n * 0.45 + out * e + n * (1.0 - f32::abs(e)), Vec2::new(0.5 + 0.3 * e, t), shade);
        }
    }
    push(at + d + n * (half * 0.3), n, Vec2::new(0.5, 1.0), 1.15);
    m.indices.extend([b, b + 3, b + 4, b, b + 4, b + 1, b + 1, b + 4, b + 5, b + 1, b + 5, b + 2, b + 3, b + 6, b + 4, b + 4, b + 6, b + 5]);
}

/// A needle from `at` along `d`. A full one has a ridge along its back and keeps its width up to `whole` of its length.
#[allow(clippy::too_many_arguments)]
fn needle(m: &mut MeshData, at: Vec3, d: Vec3, side: Vec3, up: Vec3, c: Vec3, wind: f32, whole: Option<f32>) {
    let b = m.positions.len() as u32;
    let mut n = side.cross(d).normalize_or(up);
    let mut side = side;
    // Both faces turned to the sky, whichever way round that makes the corners run.
    if n.dot(up) < 0.0 {
        (n, side) = (-n, -side);
    }
    let mut push = |p: Vec3, normal: Vec3, uv: Vec2, shade: f32| {
        m.positions.push(p);
        m.normals.push(normal.normalize_or(up));
        m.uvs.push(uv);
        m.colors.push(c * shade);
        m.wind_weights.push(wind);
        m.mat_ids.push(1);
    };
    if let Some(even) = whole {
        // Pale at the tip.
        let lean = side.normalize_or(up) * 0.7;
        for (e, normal) in [(-1.0, n - lean), (1.0, n + lean)] {
            push(at + side * (e * 0.7), normal, Vec2::new(0.5 + 0.15 * e, 0.0), 0.70);
            push(at + d * even + side * e, normal, Vec2::new(0.5 + 0.3 * e, even), 1.0);
        }
        push(at + d, n, Vec2::new(0.5, 1.0), 1.45);
        m.indices.extend([b, b + 2, b + 3, b, b + 3, b + 1, b + 1, b + 3, b + 4]);
    } else {
        // Two triangles are enough for a point at the tip. Cut off square, it is a strip of paper when a shoot hangs in one's face.
        push(at, n, Vec2::new(0.5, 0.0), 0.74);
        push(at + d * 0.52 + side, n, Vec2::new(0.76, 0.52), 0.94);
        push(at + d, n, Vec2::new(0.5, 1.0), 1.20);
        push(at + d * 0.44 - side, n, Vec2::new(0.24, 0.44), 0.94);
        m.indices.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }
}

/// A hanging cone: thin, rounded, overlapping scales in spirals round a dark core.
fn cone(m: &mut MeshData, top: Vec3, down: Vec3, len: f32, radius: f32, color: Vec3, draft: bool) {
    let turn = Quat::from_rotation_arc(Vec3::Y, down);
    let girth = |t: f32| radius * ((t * 1.02 + 0.02).min(1.0) * PI).sin().max(0.0).powf(0.42) * (1.08 - 0.30 * t);
    let sides = 8;
    let rings = 9;
    let at = |r: usize, s: usize| {
        let (t, a) = ((r as f32 + 0.5) / rings as f32, s as f32 / sides as f32 * TAU);
        top + turn * Vec3::new(a.cos() * girth(t) * 0.72, t * len, a.sin() * girth(t) * 0.72)
    };
    shell(m, rings, sides, [top, top + down * len], 2, at, |_, _| color * 0.35, |r, s| Vec2::new(s as f32 / sides as f32, r as f32 / rings as f32), |_| 0.5);
    let n = if draft { 40 } else { 130 };
    for i in 0..n {
        let t = 0.02 + 0.93 * i as f32 / n as f32;
        let a = i as f32 * 2.399_963;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let side = Vec3::new(-a.sin(), 0.0, a.cos());
        let g = girth(t);
        let (l, w) = (len * 0.135, (g * 0.62).max(0.003));
        let root = out * (g * 0.62) + Vec3::Y * (t * len);
        let (v0, i0) = (m.positions.len(), m.indices.len());
        // Root, two shoulders, a blunt tip that stands off a little.
        for (x, y, z, shade) in [(-0.35, 0.0, 0.0, 0.45), (0.35, 0.0, 0.0, 0.45), (-1.0, 0.55, 0.30, 0.85), (1.0, 0.55, 0.30, 0.85), (-0.5, 0.97, 0.36, 1.25), (0.5, 0.97, 0.36, 1.25)] {
            let p = root + side * (w * x) + Vec3::Y * (l * y) + out * (g * z * (1.0 - 0.10 * f32::abs(x)));
            m.positions.push(top + turn * p);
            m.normals.push(Vec3::ZERO);
            m.uvs.push(Vec2::new(0.5 + 0.5 * x, y));
            m.colors.push(color * shade);
            m.wind_weights.push(0.5);
            m.mat_ids.push(2);
        }
        let b = v0 as u32;
        m.indices.extend([b, b + 3, b + 1, b, b + 2, b + 3, b + 2, b + 5, b + 3, b + 2, b + 4, b + 5]);
        smooth_normals(m, v0, i0);
    }
}

// ---------------------------------------------------------------------------------------------- broad leaves

/// Oak-like twigs: crooked, stubby shoots with leaves bunched at every end. Bare with buds in winter.
pub fn leafy(spec: &PrototypeSpec, recipe: &SpeciesRecipe, season: Season, draft: bool) -> PrototypeMesh {
    let mut t = Twig::new(spec, recipe, season, draft);
    let len = recipe.foliage.twig_length * (0.88 + 0.24 * spec.vigor);
    let wood = wood_color(recipe);
    t.fine = if draft { 1 } else { 2 };
    let axis = t.path(Vec3::ZERO, Vec3::Y, len, 9, 0.24, 0.10);
    t.stem(&axis, 0.0058, 0.0021, wood);
    let mut ends = vec![(axis.clone(), 1.0f32)];
    let n = if draft { 3 } else { 6 + (3.0 * spec.vigor) as u32 };
    for i in 0..n {
        let u = 0.16 + 0.74 * (i as f32 + t.rng.range(-0.25, 0.25)).max(0.0) / n as f32;
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let (at, tan) = (sample_poly(&axis, u), tangent(&axis, u));
        let (flat, up) = across(tan);
        let l = len * t.rng.range(0.20, 0.46) * (1.0 - 0.45 * u);
        let d = tan * 0.62 + flat * (side * t.rng.range(0.6, 1.0)) + up * t.rng.range(-0.30, 0.45);
        let p = t.path(at, d, l, 5, 0.26, 0.05);
        t.stem(&p, 0.0033, 0.0018, wood);
        if l > len * 0.20 && !draft {
            for k in 0..t.rng.range_u32(1, 2) {
                let v = 0.35 + 0.3 * k as f32;
                let (at, tan) = (sample_poly(&p, v), tangent(&p, v));
                let (flat, up) = across(tan);
                let s = if k == 0 { -side } else { side };
                let (lift, short) = (t.rng.range(-0.2, 0.4), t.rng.range(0.3, 0.55));
                let sub = t.path(at, tan * 0.6 + flat * (s * 0.8) + up * lift, l * short, 3, 0.22, 0.0);
                t.stem(&sub, 0.0022, 0.0016, wood);
                ends.push((sub, 0.85));
            }
        }
        ends.push((p, 0.95));
    }

    let f = &recipe.foliage;
    let bare = f.deciduous && season == Season::Winter;
    let keep = if f.deciduous { season.leaf_density_mult().clamp(0.0, 1.0) } else { 1.0 };
    let base = f.color_for_season(season);
    let (lobes, stalk) = (recipe.own("lobes", 4.5), recipe.own("petiole_length", f.leaf_length * 0.05) / f.leaf_length);
    let per_end = (f.leaves_per_prototype as f32 * (0.55 + 0.45 * spec.light_exposure) / ends.len() as f32).max(3.0);
    for (i, (p, size)) in ends.iter().enumerate() {
        let tip = *p.last().unwrap();
        let tan = tangent(p, 1.0);
        let (flat, up) = across(tan);
        // A cluster of plump, scaly buds at the end of the shoot.
        for k in 0..if draft { 1 } else { 3 } {
            let a = k as f32 * 2.1;
            let d = (tan + (flat * a.cos() + up * a.sin()) * if k == 0 { 0.0 } else { 0.8 }).normalize();
            let size = if k == 0 { 1.0 } else { t.rng.range(0.6, 0.85) };
            bud(&mut t.out.wood, tip - d * 0.0008, d, size, wood * Vec3::new(1.25, 0.85, 0.65));
        }
        if bare {
            continue;
        }
        let n = (per_end * t.rng.range(0.8, 1.2)).round() as u32;
        let bunch = n - n / 3;
        let spin = t.rng.range(0.0, TAU);
        for k in 0..n {
            if !t.rng.chance(keep) {
                continue;
            }
            // Most leaves crowd the last centimetre; the rest stand along the shoot.
            let u = if k < bunch { 1.0 - 0.012 * k as f32 / size } else { t.rng.range(0.30, 0.88) };
            let (at, tan) = (sample_poly(p, u), tangent(p, u));
            let (flat, up) = across(tan);
            let a = spin + k as f32 * 2.399_963;
            let ring = flat * a.cos() + up * (a.sin() * 0.55);
            let first = f32::from(u8::from(k == 0));
            let d = (tan * (0.42 + first) + ring * (1.0 - 0.5 * first) + t.rng.unit_vec3() * 0.14 - SKY * t.rng.range(0.0, 0.25)).normalize_or(tan);
            let face = SKY + t.rng.unit_vec3() * 0.34 + ring * 0.10;
            let y = (face - d * face.dot(d)).normalize_or(up);
            let tint = leaf_tint(f, season, base, u, false, &mut t.rng);
            // By late summer a few leaves are scorched or yellowing.
            let tint = if season == Season::Summer && t.rng.chance(0.04) { withered(tint * Vec3::new(1.5, 1.25, 0.8), t.rng.range(0.05, 0.55)) } else { tint };
            // Leaves at the end of a bunch are the biggest.
            let s = size * t.rng.range(0.72, 1.08) * if k < bunch { 1.0 } else { 0.82 };
            let (length, width) = (f.leaf_length * s, f.leaf_width * s);
            let scanned = f.scan.as_deref().and_then(|name| crate::surfaces::leaf(name, &mut t.rng, length, width, lobes, stalk, tint));
            let mut leaf = scanned.unwrap_or_else(|| lobed_leaf(&mut t.rng, length, width, lobes, stalk, tint, draft));
            transform_mesh(&mut leaf, Mat4::from_rotation_translation(Quat::from_mat3(&Mat3::from_cols(y.cross(d), y, d)), at));
            t.out.foliage.append(&leaf);
        }
        if spec.kind == TwigKind::Fruiting && i % 2 == 0 {
            match season {
                Season::Summer | Season::Autumn => acorns(&mut t, tip, tan, season),
                Season::Spring => catkins(&mut t, tip),
                Season::Winter => {}
            }
        }
    }
    t.out
}

/// A blunt egg-shaped bud, five millimetres long.
fn bud(m: &mut MeshData, at: Vec3, d: Vec3, size: f32, color: Vec3) {
    let (x, z) = d.any_orthonormal_pair();
    let rows = [(0.0, 0.0011), (0.0014, 0.0019), (0.0032, 0.0016), (0.0046, 0.0008)];
    let at_row = |i: usize, s: usize| {
        let a = s as f32 / 5.0 * TAU + i as f32 * 0.6;
        at + (d * rows[i].0 + (x * a.cos() + z * a.sin()) * rows[i].1) * size
    };
    shell(m, 4, 5, [at - d * 0.0004, at + d * (0.0053 * size)], 0, at_row, |i, _| color * [0.7, 1.0, 1.1, 0.85][i], |i, s| Vec2::new(s as f32 * 0.003, i as f32 * 0.002), |_| 1.0);
}

/// One to three acorns at the end of a long bare stalk.
fn acorns(t: &mut Twig, tip: Vec3, tan: Vec3, season: Season) {
    let l = t.recipe.own("acorn_stalk_length", 0.06) * t.rng.range(0.8, 1.2);
    let d = (tan * 0.7 - SKY * 0.7 + t.rng.unit_vec3() * 0.3).normalize_or(-SKY);
    let stalk = t.path(tip - tan * 0.003, d, l, 4, 0.06, 0.8);
    let green = Vec3::new(0.16, 0.20, 0.05);
    t.wood(&stalk, 0.0013, 0.0011, green);
    let nut = if season == Season::Autumn { Vec3::new(0.24, 0.12, 0.035) } else { Vec3::new(0.24, 0.31, 0.08) };
    for k in 0..t.rng.range_u32(1, 3) {
        let at = sample_poly(&stalk, 1.0 - 0.28 * k as f32);
        let a = t.rng.range(0.0, TAU);
        let dir = (-SKY * 0.6 + Vec3::new(a.cos(), a.sin(), 0.0) * 0.7).normalize();
        let (len, r) = (t.recipe.own("acorn_length", 0.0245) * t.rng.range(0.92, 1.08), t.rng.range(0.0065, 0.0080));
        let turn = Quat::from_rotation_arc(Vec3::Y, dir);
        let mut lathe = |profile: &[(f32, f32)], ends: [f32; 2], color: Vec3, cup: bool| {
            let sides = 12;
            shell(
                &mut t.out.accent, profile.len(), sides, ends.map(|y| at + turn * (Vec3::Y * y)), 2,
                |i, s| {
                    let a = s as f32 / sides as f32 * TAU;
                    at + turn * Vec3::new(a.cos() * profile[i].1, profile[i].0, a.sin() * profile[i].1)
                },
                |i, s| {
                    if cup {
                        // Dark between the scales that cover it.
                        color * 0.5
                    } else {
                        // Fine stripes from end to end, paler where the cup covered it.
                        color * (1.0 + 0.07 * (s as f32 * 2.4).sin()) * (1.18 - 0.30 * i as f32 / profile.len() as f32)
                    }
                },
                |i, s| Vec2::new(s as f32 / sides as f32, i as f32 / profile.len() as f32),
                |_| 0.9,
            );
        };
        // The nut, then the scaly cup over its base.
        lathe(
            &[(len * 0.10, r * 0.6), (len * 0.28, r * 0.95), (len * 0.50, r), (len * 0.70, r * 0.91), (len * 0.86, r * 0.66), (len * 0.95, r * 0.36), (len * 0.98, r * 0.13)],
            [len * 0.05, len * 1.06],
            nut,
            false,
        );
        let felt = Vec3::new(0.19, 0.16, 0.105);
        let cup = [(0.0, r * 0.45), (len * 0.045, r * 0.80), (len * 0.10, r * 1.00), (len * 0.16, r * 1.12), (len * 0.22, r * 1.18), (len * 0.28, r * 1.19), (len * 0.34, r * 1.15), (len * 0.335, r * 0.94)];
        lathe(&cup, [-0.001, len * 0.30], felt, true);
        if t.draft {
            continue;
        }
        // Small pointed scales pressed flat, each row covering the feet of the next, crowded toward the rim.
        let wall = |y: f32| {
            let i = cup[..7].partition_point(|c| c.0 < y).clamp(1, 6);
            let (a, b) = (cup[i - 1], cup[i]);
            a.1 + (b.1 - a.1) * ((y - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
        };
        for i in 0..84 {
            let u = (i as f32 + 0.5) / 84.0;
            let a = i as f32 * 2.399_963 + t.rng.range(-0.12, 0.12);
            let (y, long) = (len * (0.012 + 0.29 * u.powf(0.8)), len * (0.085 - 0.030 * u) * t.rng.range(0.85, 1.15));
            let wide = (wall(y) * 0.30).min(long * 0.62);
            let (out, side) = (Vec3::new(a.cos(), 0.0, a.sin()), Vec3::new(-a.sin(), 0.0, a.cos()));
            let (v0, i0) = (t.out.accent.positions.len(), t.out.accent.indices.len());
            let shade = t.rng.range(0.85, 1.2);
            for (x, along, lift, tone) in [(0.0f32, -0.10f32, 0.01f32, 0.55f32), (-1.0, 0.30, 0.015, 0.95), (1.0, 0.30, 0.015, 0.95), (0.0, 0.35, 0.085, 1.25), (0.0, 1.0, 0.055, 1.55)] {
                let h = y + long * along;
                let p = out * (wall(h) + r * lift) + side * (wide * x) + Vec3::Y * h;
                let m = &mut t.out.accent;
                m.positions.push(at + turn * p);
                m.normals.push(Vec3::ZERO);
                m.uvs.push(Vec2::new(0.5 + 0.5 * x, along.max(0.0)));
                m.colors.push(felt * (shade * tone));
                m.wind_weights.push(0.9);
                m.mat_ids.push(2);
            }
            let b = v0 as u32;
            t.out.accent.indices.extend([b, b + 1, b + 3, b, b + 3, b + 2, b + 1, b + 4, b + 3, b + 3, b + 4, b + 2]);
            smooth_normals(&mut t.out.accent, v0, i0);
        }
    }
}

/// Thin beaded tassels of flowers.
fn catkins(t: &mut Twig, tip: Vec3) {
    for _ in 0..t.rng.range_u32(3, 6) {
        let jitter = t.rng.unit_vec3() * 0.6;
        let l = t.rng.range(0.025, 0.055);
        let p = t.path(tip - Vec3::Y * 0.002, -SKY + jitter, l, 7, 0.10, 0.6);
        t.wood(&p, 0.0005, 0.0005, Vec3::new(0.30, 0.36, 0.08));
        for q in p.iter().skip(2) {
            let r = t.rng.range(0.0015, 0.0022);
            crate::parts::crumb(&mut t.out.accent, *q, Vec3::Y, r, r * 1.6, false, Vec3::new(0.42, 0.44, 0.10), &mut t.rng);
        }
    }
}
