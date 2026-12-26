//! Gilled mushrooms with a ring and a warty veil, in every stage from button to upturned old cap.

use crate::noise::{fbm2_tile, grad_fbm2_tile};
use crate::parts::{Plant, shell, smooth_normals, strip};
use glam::{Quat, Vec2, Vec3};
use std::f32::consts::TAU;
use sylva_core::{LineageRng, MeshData, PlantGraph, PrototypeMesh, SpeciesRecipe};

const SIDES: usize = 56;

/// The scanned picture: the skin of the cap in true colour, the stem beside it with its foot at the top, warts below.
/// Everything but the cap is relative, so its colour comes from here.
const SKIN: Vec3 = Vec3::new(0.539, 0.048, 0.089);
const REF: f32 = sylva_core::ACCENT_REF;
/// Half the width of the cap's square, and its middle.
const CAP: (f32, Vec2) = (0.3075, Vec2::new(0.3125, 0.6875));

/// A place on the stem's picture: `a` in turns around it, `t` from the ground to the cap.
fn on_stem(a: f32, t: f32) -> Vec2 {
    let across = 1.0 - (2.0 * a.rem_euclid(1.0) - 1.0).abs();
    Vec2::new(0.630 + 0.180 * across, 0.995 - 0.610 * t.clamp(0.0, 1.0))
}

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0xA3A1);
    // One mushroom of each stage, then a few more at random.
    let mut stages = vec![0.72 + 0.12 * rng.next_f32(), rng.range(0.40, 0.55), rng.range(0.10, 0.18)];
    for _ in 0..rng.range(1.0, 4.0) as usize {
        stages.push(rng.range(0.15, 1.0));
    }
    let mut taken: Vec<(Vec3, f32)> = Vec::new();
    for (i, &g) in stages.iter().enumerate() {
        let g = g * (0.3 + 0.7 * age);
        let size = rng.range(0.82, 1.15);
        let mut r = plant.lineage.child(i as u32, 0xCA95).rng(1);
        let (mesh, cap_r) = mushroom(recipe, g, size, draft, &mut r);
        let mut at = Vec3::ZERO;
        for k in 0..60 {
            if i > 0 {
                let a = rng.range(0.0, TAU);
                at = Vec3::new(a.cos(), 0.0, a.sin()) * (recipe.growth.crown_radius * (0.35 + 0.02 * k as f32) * rng.range(0.7, 1.2));
            }
            if taken.iter().all(|t| t.0.distance(at) > (t.1 + cap_r) * 0.96) {
                break;
            }
        }
        taken.push((at, cap_r));
        let part = plant.part("Mushroom", MeshData::default(), MeshData::default(), mesh);
        let turn = Quat::from_rotation_y(rng.range(0.0, TAU)) * Quat::from_rotation_x(rng.range(0.0, 0.10));
        plant.place(part, at, turn, 1.0, rng.range(-0.3, 0.3), rng.range(0.0, TAU));
    }
    plant.finish(recipe.growth.trunk_radius)
}

pub(crate) fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A mushroom at stage `g`: 0 = egg, 0.45 = open dome, 0.8 = flat, 1 = upturned and fading. Returns the cap radius.
fn mushroom(recipe: &SpeciesRecipe, g: f32, size: f32, draft: bool, rng: &mut LineageRng) -> (MeshData, f32) {
    let mut m = MeshData::default();
    let sides = if draft { 24 } else { SIDES };
    let red = Vec3::from_array(recipe.accent_color.unwrap_or([0.5, 0.03, 0.02]));
    let flesh = Vec3::from_array(recipe.bark.base_color);
    let soil = Vec3::new(0.085, 0.058, 0.036);
    let height = recipe.growth.height * size * (0.30 + 0.70 * smooth(g / 0.75));
    let tall = recipe.growth.height;
    let cap_r = recipe.own("cap_diameter", tall * 0.88) * 0.5 * size * (0.35 + 0.65 * smooth(g / 0.85));
    let foot_r = recipe.own("stem_diameter", tall * 0.091) * 0.55 * size;

    // Stem: a bulb in the ground, a slight waist and a flare under the cap.
    let (bow, dir) = (rng.range(0.0, 0.10) * height, rng.range(0.0, TAU));
    let bulb = recipe.own("bulb_diameter", tall * 0.174) * 0.5 * size * (1.0 + 0.3 * (1.0 - g));
    let axis = |t: f32| Vec3::new(dir.cos(), 0.0, dir.sin()) * (bow * (t * 2.6).sin() * t) + Vec3::Y * (-0.014 * size + (height + 0.014 * size) * t);
    let stem_r = |t: f32| {
        let y = t * height;
        let b = (y / (bulb * 2.1)).min(1.0);
        let base = foot_r * (1.0 - 0.18 * t + 0.10 * (1.0 - ((t - 0.95) / 0.12).abs()).max(0.0));
        base + (bulb - base) * (1.0 - smooth(b)) * (0.72 + 0.28 * smooth(b * 5.0))
    };
    // The bulb is round underneath.
    let stem_r = |t: f32| stem_r(t) * (0.35 + 0.65 * (t * (height + 0.014 * size) / (0.006 * size)).min(1.0).sqrt());
    // A button's bulb is as wide as its cap, but stays inside the dome where the two meet.
    let dome = |t: f32| cap_r * 0.90 * (1.0 - (0.90 - (1.0 - t) * height / cap_r).max(0.0).powi(2)).sqrt();
    let stem_r = |t: f32| stem_r(t).min(dome(t));
    let (rings, around) = if draft { (12, 24) } else { (84, 80) };
    let seed = rng.range_u32(0, 1 << 30);
    let bands = recipe.own("volva_rings", 3.0).round();
    let ring_at = 1.0 - (0.13 + 0.12 * smooth((g - 0.4) / 0.5));
    // Relief of the stem, as a share of its radius: long torn fibres, scales below the ring, and the veil's ridges on the bulb.
    let relief = |s: usize, t: f32| {
        let u = (s % around) as f32 / around as f32;
        let fibres = 2.0 * grad_fbm2_tile(u, t, 22, 5, 3, seed) - 1.0;
        let scales = fbm2_tile(u, t, 13, 22, 3, seed ^ 0x51) - 0.5;
        let y = t * height / (bulb * 2.3);
        let ragged = fbm2_tile(u, t, 9, 30, 3, seed ^ 0xA7);
        // The veil tears unevenly: its ridges rise and sink on the way round, and are missing for a stretch here and there.
        let tilt = 0.55 * (fbm2_tile(u, 0.3, 4, 3, 2, seed ^ 0xB1) - 0.5) + 0.35 * (ragged - 0.5);
        let whole = smooth((fbm2_tile(u, (y * bands + tilt).floor() * 0.37, 6, 5, 2, seed ^ 0xC3) - 0.40) / 0.16);
        let ridge = ((y * bands + tilt).rem_euclid(1.0) * 1.25).min(1.0).powi(2) * (1.0 - smooth((y - 0.75) / 0.4)) * smooth(y * 6.0);
        // Loose woolly fibres all the way up, and flocks that stand off the stem below the ring.
        let wool = fbm2_tile(u, t, 34, 14, 3, seed ^ 0x6D) - 0.5;
        0.085 * fibres + 0.07 * wool + 0.13 * scales * smooth((ring_at - t) / 0.15) + ridge * whole * (0.03 + 0.20 * ragged)
    };
    // Half the rings go to the lowest third, where the ridges are.
    let ring_t = |i: usize| (i as f32 / (rings - 1) as f32).powf(1.45);
    shell(
        &mut m,
        rings,
        around,
        [axis(0.0) - Vec3::Y * 0.002, axis(1.0) + Vec3::Y * 0.001],
        2,
        |i, s| {
            let (t, a) = (ring_t(i), s as f32 * TAU / around as f32);
            axis(t) + Vec3::new(a.cos(), 0.0, a.sin()) * (stem_r(t) * (1.0 + relief(s, t)))
        },
        |i, s| {
            let t = ring_t(i);
            let deep = relief(s, t);
            let dirt = (1.0 - smooth(t * height / (0.016 * size))) * (0.75 - 3.0 * deep);
            // Hollows between scales see less light, and hold a little earth near the ground.
            (flesh * (0.80 + 2.6 * deep).clamp(0.50, 1.0)).lerp(soil, dirt.clamp(0.0, 0.85))
        },
        |i, s| on_stem(s as f32 / around as f32, ring_t(i)),
        |i| ring_t(i) * 0.05,
    );

    // The cap's outline from the middle to the rim: it starts level and turns down by `curl`.
    let curl = 2.05 - 2.25 * smooth(g * 0.62) - 0.55 * smooth((g - 0.5) / 0.5);
    let (tilt_a, tilt) = (rng.range(0.0, TAU), Quat::from_rotation_x(rng.range(0.03, 0.16) * smooth(g * 2.0)));
    let tilt = Quat::from_rotation_y(tilt_a) * tilt;
    let n = if draft { 8 } else { 18 };
    let mut top = vec![Vec2::ZERO];
    for i in 0..n {
        let t = (i as f32 + 0.5) / n as f32;
        // Old caps dip in the middle and turn up at the rim.
        let a = curl * t.powf(1.25) + 0.16 * smooth((g - 0.6) / 0.4) * (t * TAU * 0.8).cos();
        top.push(top[i] + Vec2::new(a.cos(), -a.sin()) / n as f32);
    }
    let widest = top.iter().map(|p| p.x).fold(0.0, f32::max);
    top.iter_mut().for_each(|p| *p *= cap_r / widest);
    let rim = top[n];
    // A solid body: as thick in the middle as the cap is domed, so that the underside of an open one is nearly level.
    let thick = |r: f32| cap_r * (0.040 + (0.15 + 0.11 * smooth(g * 1.6)) * (1.0 - r / cap_r).max(0.0).powf(0.8));
    // The underside runs back to the stem a flesh's thickness below the skin.
    // Measured at right angles to it, for the rim of a young cap hangs straight down.
    let along = |i: usize| (top[(i + 1).min(n)] - top[i.saturating_sub(1)]).normalize_or(Vec2::X);
    let below: Vec<Vec2> = (0..=n).rev().map(|i| top[i] - along(i).perp() * thick(top[i].x)).collect();
    let under: Vec<Vec2> = below.iter().copied().filter(|p| p.x > foot_r * 0.4).collect();
    let mut line: Vec<Vec2> = top[1..].to_vec();
    // A rounded rim: the skin folds a little way under.
    let (d, t) = (along(n), thick(rim.x));
    line.push(rim + d * (t * 0.24) - d.perp() * (t * 0.38));
    line.push(rim + d * (t * 0.05) - d.perp() * (t * 0.85));
    line.extend(&under);
    let seat = axis(1.0) + Vec3::Y * (thick(0.0) * 0.75);
    let lobes = (rng.range(0.0, TAU), rng.range(0.008, 0.020) * smooth(g * 1.4) + 0.022 * smooth((g - 0.75) / 0.25));
    let place = |p: Vec2, a: f32| {
        let wave = 1.0 + lobes.1 * ((a * 3.0 + lobes.0).sin() + 0.5 * (a * 5.0 - lobes.0).sin()) * (p.x / cap_r).powi(2);
        let lift = lobes.1 * 1.6 * (a * 4.0 + lobes.0 * 2.0).sin() * (p.x / cap_r).powi(3) * cap_r;
        seat + tilt * Vec3::new(a.cos() * p.x * wave, p.y + lift, a.sin() * p.x * wave)
    };
    let fade = smooth((g - 0.78) / 0.22);
    // What turns the scan's red into this mushroom's.
    let tone = |c: Vec3| (c / SKIN * REF).min(Vec3::splat(REF * 2.2));
    let ripe = red.lerp(Vec3::new(0.56, 0.20, 0.055), fade * 0.7);
    let blotch = rng.range(0.0, TAU);
    let spun = rng.range(0.0, TAU);
    let first = m.positions.len();
    let skin = |p: Vec2, a: f32| {
        let t = p.x / cap_r;
        let mottle = 0.5 + 0.25 * (a * 3.0 + t * 5.0 + blotch).sin() + 0.25 * (a * 7.0 - t * 11.0).sin();
        let rim = ripe.lerp(Vec3::new(0.62, 0.17, 0.025), 0.55);
        tone((ripe * (0.82 + 0.3 * mottle)).lerp(rim, t.powi(9) * 0.6))
    };
    shell(
        &mut m,
        line.len(),
        sides,
        [place(Vec2::ZERO, 0.0), seat - Vec3::Y * (thick(0.0) * 1.05)],
        2,
        |i, s| {
            let a = s as f32 * TAU / sides as f32;
            // The thin rim is finely grooved in old caps.
            let groove = if s % 2 == 0 { -0.004 } else { 0.0 } * cap_r * smooth((line[i].x / cap_r - 0.82) / 0.18) * smooth(g * 1.5);
            place(line[i] + Vec2::Y * groove, a)
        },
        |i, s| match i {
            _ if i <= n + 1 => skin(line[i], s as f32 * TAU / sides as f32),
            _ => flesh * Vec3::new(0.92, 0.86, 0.72),
        },
        |i, s| {
            let a = s as f32 * TAU / sides as f32 + spun;
            if i <= n + 1 { CAP.1 + Vec2::from_angle(a) * (CAP.0 * (line[i].x / cap_r).min(1.0)) } else { on_stem(a / TAU, 0.75) }
        },
        |_| 0.05,
    );

    // The top is one point, right in the middle of the picture.
    m.uvs[first + line.len() * (sides + 1)] = CAP.1;

    // Gills: deep crowded blades that stop short of the stem, with short ones between them at the rim.
    if g > 0.22 {
        let count = if draft { 40 } else { 168 };
        let inner = foot_r * 1.25;
        let deep = recipe.own("gill_depth", 0.0092) * (0.67 + 0.33 * smooth(g)) * size;
        for k in 0..count {
            let a = (k as f32 + rng.range(-0.18, 0.18)) * TAU / count as f32;
            let from = match k % 4 {
                0 => inner,
                2 => inner + (cap_r - inner) * rng.range(0.02, 0.25),
                _ => inner + (cap_r - inner) * rng.range(0.35, 0.68),
            };
            let steps = if draft { 3 } else { 6 };
            let (mut hi, mut lo) = (Vec::new(), Vec::new());
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let r = from + (rim.x * 0.985 - from) * t;
                // Follow the underside at this radius.
                // Seen from the stem: a young cap's rim curls in, and its outline passes the same radius twice.
                let j = under.iter().rposition(|p| p.x >= r).unwrap_or(0).min(under.len() - 2);
                let (p, q) = (under[j], under[j + 1]);
                let f = if (p.x - q.x).abs() > 1e-6 { ((p.x - r) / (p.x - q.x)).clamp(0.0, 1.0) } else { 0.0 };
                let at = p.lerp(q, f);
                // The edges of all gills lie on one surface, which meets the cap at its rim; short ones rise to it at once.
                let x = (r - inner) / (rim.x * 0.985 - inner);
                let d = deep * (0.04 + 0.96 * smooth(x / 0.22 + 0.25) * smooth((1.0 - x) / 0.32)) * (0.15 + 0.85 * smooth(t / 0.17));
                hi.push(place(at + Vec2::Y * 0.0006, a));
                lo.push(place(at - Vec2::Y * d, a));
            }
            let c = flesh * Vec3::new(0.98, 0.93, 0.80) * rng.range(0.92, 1.05);
            let from = m.positions.len();
            strip(&mut m, &hi, &lo, 2, |_, low| if low { c * 1.04 } else { c * 0.55 });
            m.uvs[from..].iter_mut().for_each(|uv| *uv = on_stem(k as f32 * 0.37 + uv.x * 0.05, 0.55 + 0.4 * uv.y));
        }
    }

    // The ring: what is left of a thin skin that covered the gills. It hangs limp against the stem, torn at the hem.
    if g > 0.30 {
        let (at, r) = (axis(ring_at), stem_r(ring_at));
        let drop = foot_r * rng.range(1.0, 1.7);
        let wide = r + foot_r * rng.range(0.16, 0.40);
        let (pleat, sag) = (rng.range(9.0, 15.0).round(), rng.range(0.0, TAU));
        let (rows, around) = if draft { (5, 24) } else { (12, 112) };
        // Frayed all round, with a few tears that reach far up.
        let notch = |u: f32| {
            (fbm2_tile(u, 0.0, 30, 4, 3, seed ^ 0x33) - 0.38).max(0.0) + 2.6 * (fbm2_tile(u, 0.5, 7, 4, 2, seed ^ 0x34) - 0.56).max(0.0)
        };
        // Down the outside, round the hem and back up the inside.
        let skirt = |i: usize, s: usize| {
            let inside = i >= rows;
            let v = if inside { (2 * rows - 1 - i) as f32 } else { i as f32 } / (rows - 1) as f32;
            let (u, a) = ((s % around) as f32 / around as f32, s as f32 * TAU / around as f32);
            let crease = grad_fbm2_tile(u, v * 0.5, 13, 3, 3, seed ^ 0x35) - 0.5;
            let fold = 0.018 * (a * pleat + sag).sin() + 0.05 * (a * 3.0 - sag).sin() + 0.26 * crease;
            // Stands off a little below its seat, then sinks back onto the stem.
            let q = r * 0.93 + (wide - r * 0.93) * (smooth(v * 2.4) - 0.30 * smooth((v - 0.45) / 0.55));
            let hem = smooth((v - 0.86) / 0.14);
            let thin = 0.0004 + 0.0004 * hem;
            // Never through the stem.
            let q = (q * (1.0 + fold * v)).max(r * 1.05 + 0.0008) + if inside { -thin } else { hem * 0.0002 };
            let y = -drop * v * (1.0 - (0.75 * notch(u) * v * v).min(0.7)) + (0.13 * (a * 2.0 + sag).sin() + 0.05 * (a * 5.0 + sag).sin()) * drop * v;
            at + Vec3::new(a.cos() * q, y, a.sin() * q)
        };
        let shade = |i: usize, s: usize| {
            let v = 1.0 - (i as f32 - rows as f32 + 0.5).abs() / rows as f32;
            let a = s as f32 * TAU / around as f32;
            flesh.lerp(Vec3::new(0.66, 0.50, 0.20), v.powi(8) * 0.55) * (0.98 - 0.10 * v + 0.05 * (a * pleat + sag).sin() * v)
        };
        let ends = [at + Vec3::Y * (foot_r * 0.05), at - Vec3::Y * (foot_r * 0.05)];
        shell(&mut m, 2 * rows, around, ends, 2, skirt, shade, |i, s| on_stem(s as f32 / around as f32, 0.45 + 0.015 * i as f32), |_| 0.05);
    }

    // Veil remains: broken rings of scales on the bulb, and warts on the cap that thin out with age.
    let cream = flesh * Vec3::new(0.95, 0.90, 0.78);
    for band in 0..bands as i32 {
        let t = (bulb * (0.75 + 0.62 * band as f32) + 0.004 * size) / height;
        // On a squat button the upper rings are still part of the veil under the cap.
        if t > 0.8 {
            break;
        }
        let around = 26 - band * 4;
        for k in 0..around {
            if rng.chance(0.45) {
                continue;
            }
            let a = (k as f32 + rng.range(-0.3, 0.3)) * TAU / around as f32;
            let out = Vec3::new(a.cos(), 0.6, a.sin()).normalize();
            let at = axis(t + rng.range(-0.012, 0.012)) + Vec3::new(a.cos(), 0.0, a.sin()) * (stem_r(t) * 0.99);
            wart(&mut m, at, out, bulb * rng.range(0.06, 0.15), bulb * rng.range(0.06, 0.12), 0.6, cream * rng.range(0.85, 1.05), rng);
        }
    }
    let warts = if draft { 40 } else { (190.0 - 95.0 * smooth((g - 0.7) / 0.3)) as usize };
    let grown = smooth(g / 0.6);
    for k in 0..warts {
        let t = ((k as f32 + 0.5) / warts as f32).powf(0.46) * 0.985;
        let a = k as f32 * 2.399_963 + rng.range(-0.25, 0.25);
        let i = ((t * n as f32) as usize).min(n - 1);
        let p = top[i].lerp(top[i + 1], t * n as f32 - i as f32);
        let at = place(p, a);
        let e = 0.012;
        let q = top[i + 1] - top[i];
        let run = place(p + q * 0.1, a) - at;
        let out = run.cross(place(p, a - e) - at).normalize_or(Vec3::Y);
        let out = if out.dot(tilt * Vec3::new(-q.y * a.cos(), q.x, -q.y * a.sin())) < 0.0 { -out } else { out };
        // Large and touching on a button; small, scattered and denser at the rim once the cap has spread.
        let w = cap_r * (0.105 - 0.052 * grown) * (1.12 - 0.50 * t * grown) * (0.45 + 0.95 * rng.next_f32().powf(1.4));
        // Thin at the rim, where the flesh below is thin too and a deep foot would come out underneath.
        let tall = (w * rng.range(0.55, 1.05) * (1.0 - 0.48 * grown)).min(thick(p.x) * 2.2);
        wart(&mut m, at, out, w, tall, 1.0 - 0.55 * grown, cream * rng.range(0.88, 1.06), rng);
    }
    (m, cap_r)
}

/// A scrap of the torn veil: a soft crumb with a ragged edge that is thin all round, so it does not look like a chip of stone.
/// While the cap is young (`peak` = 1) it rises to a point; later it is a low flake.
#[allow(clippy::too_many_arguments)]
fn wart(m: &mut MeshData, at: Vec3, out: Vec3, r: f32, tall: f32, peak: f32, color: Vec3, rng: &mut LineageRng) {
    let x = Quat::from_axis_angle(out, rng.range(0.0, TAU)) * out.any_orthonormal_vector();
    let z = out.cross(x);
    let n = rng.range_u32(9, 13) as usize;
    let squash = rng.range(0.55, 0.95);
    let (two, three) = (rng.range(0.0, TAU), rng.range(0.0, TAU));
    let rim: Vec<(Vec2, f32)> = (0..n)
        .map(|k| {
            let a = (k as f32 + rng.range(-0.28, 0.28)) * TAU / n as f32;
            let reach = 1.0 + 0.16 * (2.0 * a + two).sin() + 0.13 * (3.0 * a + three).sin() + rng.range(-0.13, 0.13);
            (Vec2::new(a.cos(), a.sin() * squash) * reach, rng.range(0.10, 0.42))
        })
        .collect();
    let mid = Vec2::new(rng.range(-0.2, 0.2), rng.range(-0.2, 0.2));
    let (cell, turn) = (rng.range_u32(0, 3) as f32, Vec2::from_angle(rng.range(0.0, TAU)));
    let world = |p: Vec2, h: f32| at + (x * p.x + z * p.y) * r + out * (tall * h);
    let uv = |p: Vec2| Vec2::new((cell + 0.5) * 0.25, 0.1875) + p.rotate(turn) * Vec2::new(0.066, 0.100);
    let push = |m: &mut MeshData, p: Vec2, h: f32, spread: f32, shade: f32| {
        m.positions.push(world(p, h));
        m.normals.push(Vec3::ZERO);
        m.uvs.push(uv(p * spread));
        m.colors.push(color * shade);
        m.wind_weights.push(0.05);
        m.mat_ids.push(2);
    };
    // The top, from the edge over an inner ring to the middle.
    let (v0, i0) = (m.positions.len(), m.indices.len());
    rim.iter().for_each(|&(p, h)| push(m, p, h, 1.0, 0.90));
    for &(p, h) in &rim {
        let h = 0.5 * h + 0.52 + 0.12 * peak + rng.range(-0.16, 0.16);
        push(m, p.lerp(mid, rng.range(0.30, 0.52)), h, 1.0, 1.0);
    }
    push(m, mid, 0.80 + 0.50 * peak + rng.range(-0.15, 0.15), 1.0, 1.05);
    let n32 = n as u32;
    let at = |ring: u32, k: u32| v0 as u32 + ring * n32 + k % n32;
    for k in 0..n32 {
        m.indices.extend([at(0, k), at(0, k + 1), at(1, k + 1), at(0, k), at(1, k + 1), at(1, k), at(1, k), at(1, k + 1), at(2, 0)]);
    }
    smooth_normals(m, v0, i0);
    // The thin edge, lit apart from the top, and a foot sunk into the skin.
    let (v1, i1) = (m.positions.len(), m.indices.len());
    rim.iter().for_each(|&(p, h)| push(m, p, h, 1.0, 0.84));
    rim.iter().for_each(|&(p, _)| push(m, p * 0.86, -0.3, 0.8, 0.58));
    push(m, Vec2::ZERO, -0.42, 1.0, 0.5);
    let at = |ring: u32, k: u32| v1 as u32 + ring * n32 + k % n32;
    for k in 0..n32 {
        m.indices.extend([at(1, k), at(1, k + 1), at(0, k + 1), at(1, k), at(0, k + 1), at(0, k), at(1, k + 1), at(1, k), at(2, 0)]);
    }
    smooth_normals(m, v1, i1);
}
