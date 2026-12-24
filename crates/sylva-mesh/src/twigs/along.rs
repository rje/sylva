//! Slender twigs with leaves all along them. Ordinary ones grow like every twig; whips hang, and there `+Y` points down.

use super::{across, bud, tangent, wood_color, Twig, SKY};
use crate::leaf_mesh::{add_petiole, transform_mesh};
use crate::leaf_outline::{blade, facing};
use crate::parts::{lamina, shell, Row};
use crate::prototypes::{leaf_tint, sample_poly};
use glam::{Mat4, Quat, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use sylva_core::{FruitForm, FruitKind, MeshData, PrototypeMesh, PrototypeSpec, Season, SpeciesRecipe, TwigForm, TwigKind};

pub fn leafy(form: &TwigForm, spec: &PrototypeSpec, recipe: &SpeciesRecipe, season: Season, draft: bool) -> PrototypeMesh {
    let mut t = Twig::new(spec, recipe, season, draft);
    let f = &recipe.foliage;
    let whip = spec.kind == TwigKind::Hanging;
    let down = if whip { Vec3::Y } else { -SKY };
    let wood = wood_color(recipe) * t.rng.range(0.88, 1.12);
    let shoots = if whip { falling(&mut t, form, spec, wood) } else { spreading(&mut t, form, spec, wood) };
    for pts in &shoots {
        leaves(&mut t, form, pts, down, wood);
    }
    if f.deciduous && season == Season::Winter {
        for pts in &shoots {
            let (tip, tan) = (*pts.last().unwrap(), tangent(pts, 1.0));
            let (flat, _) = across(tan);
            let color = wood * Vec3::new(1.3, 0.85, 0.7);
            for s in if form.opposite { &[-1.0f32, 1.0][..] } else { &[0.0][..] } {
                bud(&mut t.out.wood, tip + (flat * (s * 0.0012) - tan * 0.0008), (tan + flat * (s * 0.35)).normalize(), 0.75, color);
            }
        }
    }
    if spec.kind == TwigKind::Fruiting || (whip && t.rng.chance(0.4)) {
        for fruit in &recipe.broadleaf.fruit {
            let Some(color) = fruit.color(season) else { continue };
            for pts in &shoots {
                for k in 0..1 + (length(pts) * 5.0) as u32 {
                    let u = if k == 0 { 0.99 } else { t.rng.range(0.25, 0.95) };
                    if t.rng.chance(0.75) {
                        bunch(&mut t, fruit, color, pts, u, down);
                    }
                }
            }
        }
    }
    t.out
}

fn length(pts: &[Vec3]) -> f32 {
    pts.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// An axis with side shoots that leave it alternately or in pairs, the longer ones forked again.
fn spreading(t: &mut Twig, form: &TwigForm, spec: &PrototypeSpec, wood: Vec3) -> Vec<Vec<Vec3>> {
    let len = t.recipe.foliage.twig_length * (0.88 + 0.24 * spec.vigor);
    let [r0, r1] = form.radius;
    let axis = t.path(Vec3::ZERO, Vec3::Y, len, 9, form.wander, 0.10 + 0.25 * spec.droop);
    t.stem(&axis, r0, r1, wood);
    let mut out = vec![axis.clone()];
    let n = if t.draft { form.shoots.div_ceil(2) } else { form.shoots };
    for i in 0..n {
        let u = 0.12 + 0.80 * (i as f32 + t.rng.range(0.0, 0.6)) / n as f32;
        let first = if i % 2 == 0 { 1.0 } else { -1.0 };
        for side in if form.opposite { &[1.0f32, -1.0][..] } else { &[1.0][..] } {
            if form.opposite && t.rng.chance(0.15) {
                continue;
            }
            let l = len * t.rng.range(form.shoot_length[0], form.shoot_length[1]) * (1.0 - 0.45 * u);
            let p = fork(t, form, &axis, u, side * first, l);
            t.stem(&p, r0 * 0.65, r1, wood);
            if l > len * 0.25 && !t.draft {
                for s in [1.0, -1.0] {
                    let (at, l) = (t.rng.range(0.35, 0.65), l * t.rng.range(0.35, 0.6));
                    let sub = fork(t, form, &p, at, s, l);
                    t.stem(&sub, r0 * 0.45, r1, wood);
                    out.push(sub);
                }
            }
            out.push(p);
        }
    }
    out
}

fn fork(t: &mut Twig, form: &TwigForm, on: &[Vec3], u: f32, side: f32, len: f32) -> Vec<Vec3> {
    let (at, tan) = (sample_poly(on, u), tangent(on, u));
    let (flat, up) = across(tan);
    let lift = t.rng.range(-0.35, 0.5) * (1.0 - form.flat);
    let d = tan * t.rng.range(0.65, 0.95) + flat * (side * t.rng.range(0.6, 0.85)) + up * lift;
    t.path(at, d, len, 5, form.wander, 0.08)
}

/// A whip: arches out from its branch, then hangs, and so do its side shoots.
fn falling(t: &mut Twig, form: &TwigForm, spec: &PrototypeSpec, wood: Vec3) -> Vec<Vec<Vec3>> {
    let twig = t.recipe.foliage.twig_length;
    let len = form.whip_length(twig, spec.light_exposure);
    let [r0, r1] = form.radius;
    let axis = hang(t, Vec3::ZERO, Vec3::new(0.0, -0.35, 1.0), len, form.wander);
    t.stem(&axis, r0, r1, wood);
    let mut out = vec![axis.clone()];
    let n = if t.draft { form.whip_shoots / 2 } else { form.whip_shoots };
    let spin = t.rng.range(0.0, TAU);
    for i in 0..n {
        let u = 0.06 + 0.74 * (i as f32 + t.rng.next_f32()) / n as f32;
        let (at, tan) = (sample_poly(&axis, u), tangent(&axis, u));
        let (flat, up) = across(tan);
        let a = spin + i as f32 * 2.399_963;
        let l = (twig * t.rng.range(form.shoot_length[0], form.shoot_length[1])).min(len * (1.0 - u) * 0.95);
        let p = hang(t, at, tan * 0.75 + (flat * a.cos() + up * a.sin()) * 0.7, l, form.wander);
        t.stem(&p, r0 * 0.6, r1, wood);
        out.push(p);
    }
    out
}

/// A limp shoot: sets out along `dir` and soon hangs straight down.
fn hang(t: &mut Twig, from: Vec3, dir: Vec3, len: f32, wander: f32) -> Vec<Vec3> {
    let (mut p, mut d, mut gone) = (from, dir.normalize_or(Vec3::Y), 0.0);
    let mut pts = vec![p];
    while gone < len - 1e-3 {
        // Short steps round the bend, long ones below it.
        let usual: f32 = if gone < 0.25 { 0.035 } else { 0.12 };
        let step = (usual * if t.draft { 2.0 } else { 1.0 }).min(len - gone);
        d = (d + Vec3::Y * (step / 0.10) + t.rng.unit_vec3() * (wander * step / 0.12)).normalize_or(Vec3::Y);
        p += d * step;
        gone += step;
        pts.push(p);
    }
    pts
}

fn leaves(t: &mut Twig, form: &TwigForm, pts: &[Vec3], down: Vec3, wood: Vec3) {
    let (recipe, season) = (t.recipe, t.season);
    let (f, leaf) = (&recipe.foliage, &recipe.broadleaf.leaf);
    let keep = if f.deciduous { season.leaf_density_mult().clamp(0.0, 1.0) } else { 1.0 };
    if keep <= 0.0 {
        return;
    }
    let whip = down == Vec3::Y;
    let base = f.color_for_season(season);
    let turned = f.deciduous && season == Season::Autumn;
    let sides = if form.opposite { 2 } else { 1 };
    let count = length(pts) * f.leaves_per_prototype as f32 * t.lush * if t.draft { 0.5 } else { 1.0 };
    let nodes = (count / sides as f32).ceil().max(1.0) as u32;
    // The two ranks of leaves lie level on a twig and any way round on a whip.
    let spin = if whip { t.rng.range(0.0, TAU) } else { 0.0 };
    let loose = 1.0 - form.flat;
    let hang = form.leaf_hang;
    for i in 0..nodes {
        let u = 0.10 + 0.90 * (i + 1) as f32 / nodes as f32;
        let (at, tan) = (sample_poly(pts, u), tangent(pts, u));
        let (flat, up) = across(tan);
        for k in 0..sides {
            if !t.rng.chance(keep) {
                continue;
            }
            // Each pair stands crosswise to the last one, unless the shoot is flat.
            let quarter = if form.opposite && i % 2 == 1 { FRAC_PI_2 * loose } else { 0.0 };
            let a = spin + (i * u32::from(!form.opposite) + k) as f32 * PI + quarter + t.rng.signed() * 0.9 * loose;
            let ring = flat * a.cos() + up * a.sin();
            let last = i + 1 == nodes && !form.opposite;
            let angle = form.leaf_angle.to_radians() * t.rng.range(0.82, 1.18) * if last { 0.3 } else { 1.0 };
            let d = (tan * angle.cos() + ring * angle.sin() + t.rng.unit_vec3() * 0.10).normalize_or(tan);
            let stalk = (d + down * (hang * 0.5)).normalize_or(d);
            let along = (d * (1.0 - hang) + down * hang + t.rng.unit_vec3() * 0.16).normalize_or(d);
            let face = if whip {
                ring + t.rng.unit_vec3() * 0.6
            } else {
                SKY * (1.0 - 0.6 * hang) + ring * (0.1 + 0.5 * hang) + t.rng.unit_vec3() * (0.38 - 0.2 * form.flat)
            };
            // The youngest leaves at the very tip are still small.
            let size = t.rng.range(0.74, 1.10) * (1.0 - 0.35 * u.powi(8));
            let tint = leaf_tint(f, season, base, u, false, &mut t.rng);
            let paler = |c| if turned { tint * 1.2 } else { Vec3::from_array(c) * (tint.y / base.y.max(1e-3)) };
            let under = leaf.under.filter(|_| !t.draft).map(paler);
            let mut b = blade(leaf, &mut t.rng, [f.leaf_length * size, f.leaf_width * size], [Some(tint), under], t.draft);
            let long = recipe.own("petiole_length", leaf.petiole) * size;
            transform_mesh(&mut b, Mat4::from_rotation_translation(facing(along, face), at + stalk * long));
            t.out.foliage.append(&b);
            if !t.draft {
                let mut s = MeshData::default();
                let color = leaf.petiole_color.map_or(tint.lerp(wood, 0.35), Vec3::from_array);
                add_petiole(&mut s, long, 0.0004 + 0.010 * long, color, Vec2::new(0.5, 0.04));
                transform_mesh(&mut s, Mat4::from_rotation_translation(Quat::from_rotation_arc(Vec3::Z, stalk), at));
                t.out.foliage.append(&s);
            }
        }
    }
}

/// Flowers or fruit that spring from one point of a shoot.
fn bunch(t: &mut Twig, form: &FruitForm, color: Vec3, on: &[Vec3], u: f32, down: Vec3) {
    let (at, tan) = (sample_poly(on, u), tangent(on, u));
    let (flat, up) = across(tan);
    let n = t.rng.range_u32(form.count[0], form.count[1]);
    let spin = t.rng.range(0.0, TAU);
    let green = color.lerp(Vec3::new(0.16, 0.18, 0.05), 0.6);
    let spray = (tan * 0.6 + flat * spin.cos() + up * spin.sin()).normalize_or(tan);
    for k in 0..n {
        let a = spin + k as f32 * 2.399_963;
        let ring = flat * a.cos() + up * a.sin();
        let (len, r) = (form.length * t.rng.range(0.88, 1.1), form.width * 0.5 * t.rng.range(0.92, 1.08));
        let color = color * t.rng.range(0.82, 1.18);
        // Flowers sit along a common stalk, everything else hangs on its own.
        let (set_out, half, sink) = if form.kind == FruitKind::Blossom {
            (spray, form.stalk * 0.5 * (k + 1) as f32 / n as f32, 0.1)
        } else {
            ((ring + tan * 0.4 + down * 0.4).normalize_or(down), form.stalk * 0.5 * t.rng.range(0.8, 1.2), 0.9)
        };
        let first = at + set_out * half;
        let foot = first + (set_out * 0.4 + down * sink).normalize_or(down) * half;
        if form.stalk > 0.0 {
            t.wood(&[at, first, foot], 0.0006, 0.0005, green);
        }
        let m = &mut t.out.accent;
        let hang = (down + ring * 0.25).normalize_or(down);
        match form.kind {
            FruitKind::Catkin => {
                // Overlapping scales show as beads in a spiral.
                let rings = if t.draft { 6 } else { 14 };
                bead(m, foot - hang * 0.001, hang, [len, r], [rings, 6], 0.16, color);
            }
            FruitKind::Drupe => bead(m, foot - hang * 0.0008, hang, [len, r], [6, 9], 0.0, color),
            FruitKind::Key => {
                let side = hang.cross(ring).normalize_or(hang.any_orthonormal_vector());
                for s in [-1.0f32, 1.0] {
                    let d = (side * s + hang * 0.35).normalize();
                    let broad = hang.cross(side).cross(d).normalize_or(hang);
                    bead(m, foot, d, [len * 0.30, len * 0.11], [4, 5], 0.0, color * 0.7);
                    // The wing: narrow at the seed, broad and round near its end.
                    let rows = [(0.16, 0.35), (0.42, 0.70), (0.72, 1.0), (0.92, 0.75), (1.0, 0.0)].map(|(x, w)| Row {
                        at: foot + d * (len * x) + broad * (r * 0.5 * x),
                        side: broad,
                        up: d.cross(broad),
                        left: r * w,
                        right: r * w,
                    });
                    lamina(m, &rows, 0.1, 2, |x, e| color * (0.9 + 0.35 * x - 0.15 * e.abs()), |_| 1.0);
                }
            }
            FruitKind::Blossom => {
                let open = (spray * 0.4 + ring).normalize_or(ring);
                let (x, z) = open.any_orthonormal_pair();
                for p in 0..4 {
                    let a = p as f32 * FRAC_PI_2;
                    let (out, side) = (x * a.cos() + z * a.sin(), z * a.cos() - x * a.sin());
                    let row = |y: f32, w: f32| Row {
                        at: foot + (out * y + open * (0.25 * y * y)) * len,
                        side,
                        up: open,
                        left: r * w,
                        right: r * w,
                    };
                    lamina(m, &[row(0.0, 0.4), row(0.55, 1.0), row(1.0, 0.0)], 0.1, 2, |_, _| color, |_| 1.0);
                }
                bead(m, foot, open, [len * 0.6, len * 0.22], [3, 5], 0.0, Vec3::new(0.62, 0.48, 0.10));
            }
        }
    }
}

/// A closed round body from `foot` along `dir`: `[length, radius]`, `[rings, sides]`, and how far its scales stand out.
fn bead(m: &mut MeshData, foot: Vec3, dir: Vec3, [len, r]: [f32; 2], [rings, sides]: [usize; 2], rough: f32, color: Vec3) {
    let (x, z) = dir.any_orthonormal_pair();
    let part = |i: usize| (i as f32 + 0.5) / rings as f32;
    let scale = |i: usize, s: usize| if (i + s).is_multiple_of(2) { 1.0 } else { -1.0 };
    let point = |i: usize, s: usize| {
        let a = s as f32 / sides as f32 * TAU;
        let girth = r * (part(i) * PI).sin().powf(0.55) * (1.0 + rough * scale(i, s));
        foot + dir * (part(i) * len) + (x * a.cos() + z * a.sin()) * girth
    };
    let shade = |i: usize, s: usize| color * (1.0 + 1.6 * rough * scale(i, s));
    let uv = |i: usize, s: usize| Vec2::new(s as f32 / sides as f32, part(i));
    shell(m, rings, sides, [foot, foot + dir * len], 2, point, shade, uv, |_| 0.9);
}
