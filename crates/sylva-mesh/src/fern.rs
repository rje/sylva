//! Tufted ferns: once-divided fronds of mixed ages around a short crown.

use crate::families::add_tube;
use crate::parts::{Plant, Row, along, arch, lamina, withered};
use crate::surfaces::{Strip, strips};
use glam::{Quat, Vec3};
use rayon::prelude::*;
use std::f32::consts::TAU;
use sylva_core::wind::Stem;
use sylva_core::{LineageRng, MeshData, PlantGraph, PrototypeMesh, Season, SpeciesRecipe};

pub(crate) const GOLDEN: f32 = 2.399_963;

/// How one generation of fronds stands.
struct Stage {
    name: &'static str,
    rise: f32,
    bend: f32,
    late: f32,
    /// Share of the clump's fronds.
    share: f32,
    size: (f32, f32),
    wither: f32,
    bright: f32,
    sori: bool,
}

/// One growing point of a clump: where it stands (`off` in crown radii) and how much of the clump it carries.
struct Head {
    az: f32,
    off: f32,
    vigour: f32,
    share: f32,
    placed: usize,
}

/// Sizes that differ from plant to plant, relative to the usual ones; `wide` is a frond's width over its length.
struct Part {
    /// Scanned leaflets: upper sides, then lower sides.
    scan: Option<[Vec<&'static Strip>; 2]>,
    wide: f32,
    leaflet: f32,
    thumb: f32,
    stalk: f32,
}

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0xFE27);
    let leaf = recipe.foliage.color_for_season(season);
    let brown = Vec3::from_array(recipe.bark.base_color);
    let length = recipe.growth.height * 1.02 * (0.35 + 0.65 * age);
    // Longer fronds lean out further under their own weight.
    let heavy = 1.6 * (recipe.growth.height - 1.07);
    let spring = season == Season::Spring;
    #[rustfmt::skip]
    let stages = [
        Stage { name: "FrondYoung",  rise: 1.42, bend: 1.15, late: 2.6, share: 0.15, size: (0.86, 1.02), wither: 0.0, bright: if spring { 1.35 } else { 1.14 }, sori: false },
        Stage { name: "FrondPrime",  rise: 1.24, bend: 1.60, late: 1.9, share: 0.20, size: (0.92, 1.08), wither: 0.0, bright: 1.0, sori: true },
        Stage { name: "FrondPrime",  rise: 1.06, bend: 1.75, late: 1.5, share: 0.21, size: (0.88, 1.06), wither: 0.0, bright: 0.94, sori: true },
        Stage { name: "FrondArched", rise: 0.86, bend: 1.50, late: 1.2, share: 0.20, size: (0.80, 1.02), wither: 0.0, bright: 0.86, sori: false },
        Stage { name: "FrondOld",    rise: 0.62, bend: 1.10, late: 1.1, share: 0.13, size: (0.72, 0.95), wither: 0.28, bright: 0.74, sori: false },
        Stage { name: "FrondDead",   rise: 0.34, bend: 0.85, late: 0.9, share: 0.11, size: (0.55, 0.85), wither: 1.0, bright: 0.8, sori: false },
    ];
    let count = recipe.own("frond_count", 88.0) * (0.3 + 0.7 * age);
    // Sizes of a grown plant's parts, relative to the usual ones.
    let part = Part {
        scan: recipe.foliage.scan.as_deref().and_then(strips).map(|s| [false, true].map(|under| s.iter().filter(|s| s.under == under).collect())),
        wide: recipe.own("frond_width", length * 0.152) / length.max(1e-3) * (0.35 + 0.65 * age),
        leaflet: recipe.own("pinna_width", 0.0088) / 0.0088,
        thumb: recipe.own("auricle_length", 0.0031) / 0.0031,
        stalk: recipe.own("stipe_diameter", 0.0031) / 0.0031,
    };
    let crown = recipe.growth.trunk_radius * (0.5 + 0.5 * age);
    // An old clump has several growing points close together, each with a whorl of its own. The first stands in the middle.
    let points = 1 + ((rng.range(2.0, 6.0) * age).round() as usize).max(usize::from(age > 0.5));
    let turn = rng.range(0.0, TAU);
    let mut heads: Vec<Head> = (0..points)
        .map(|i| {
            let off = if i == 0 { rng.range(0.0, 0.3) } else { rng.range(0.7, 1.25) };
            let az = turn + i as f32 * TAU / (points - 1).max(1) as f32 + rng.range(-0.5, 0.5);
            Head { az, off, vigour: rng.range(0.94, 1.06), share: rng.range(0.4, 1.0), placed: rng.range_u32(0, 50) as usize }
        })
        .collect();
    let kinds = if draft { 1 } else { 4 };
    // The clump has seen more light from one side, and grew longer there.
    let sunny = rng.range(0.0, TAU);
    let built: Vec<_> = (0..stages.len() * kinds)
        .into_par_iter()
        .map(|i| frond(&stages[i / kinds], &part, length, leaf, brown, draft, &mut plant.lineage.child(i as u32, 0xF20D).rng(1)))
        .collect();
    let mut fronds = built.into_iter();
    for s in &stages {
        let parts: Vec<_> = fronds.by_ref().take(kinds).map(|(line, stem, blade, spores)| plant.stem(s.name, line, stem, blade, spores)).collect();
        for k in 0..(count * s.share).round() as usize {
            let mut pick = rng.next_f32() * heads.iter().map(|h| h.share).sum::<f32>();
            let h = heads.iter().position(|h| { pick -= h.share; pick <= 0.0 }).unwrap_or(0);
            let h = &mut heads[h];
            h.placed += 1;
            // Dead fronds lie wherever they fell.
            let az = if s.wither > 0.9 { rng.range(0.0, TAU) } else { h.placed as f32 * GOLDEN + rng.range(-0.5, 0.5) };
            // Toward the rest of the clump there is no room to lean, and outward there is more.
            let crowded = -(az - h.az).cos() * h.off.min(1.0) * (1.0 - s.wither);
            // Young fronds rise from the middle of the crown, old ones from its edge.
            let out = crown * ((0.25 + 0.75 * (1.0 - s.rise / 1.5)) * rng.range(0.8, 1.2)).min(0.92) * 0.8;
            let at = Vec3::new(h.az.sin(), 0.0, h.az.cos()) * (h.off * crown) + Vec3::new(az.sin() * out, 0.028 - 0.012 * s.wither, az.cos() * out);
            let turn = Quat::from_rotation_y(az) * Quat::from_rotation_x(rng.range(-0.17, 0.15) * (1.0 - 0.8 * s.wither) - 0.24 * crowded + heavy * (1.0 - s.wither)) * Quat::from_rotation_y(rng.range(-0.3, 0.3)) * Quat::from_rotation_z(rng.range(-0.30, 0.30));
            let size = h.vigour * rng.range(s.size.0, s.size.1) * (1.0 + 0.09 * (az - sunny).cos()) * if rng.chance(0.14) { rng.range(0.62, 0.85) } else { 1.0 };
            plant.place(parts[k % parts.len()], at, turn, size, rng.range(-0.5, 0.5), rng.range(0.0, TAU));
        }
    }
    if spring {
        let mut r = plant.lineage.child(7, 0xF1DD).rng(1);
        let part = crozier(length, leaf, brown, &mut r);
        let part = plant.stem("Crozier", part.0, part.1, part.2, MeshData::default());
        for k in 0..9 {
            let az = k as f32 * GOLDEN;
            let at = Vec3::new(az.sin(), 0.0, az.cos()) * (crown * rng.range(0.1, 0.4)) + Vec3::Y * 0.02;
            plant.place(part, at, Quat::from_rotation_y(az + rng.range(-0.5, 0.5)), rng.range(0.55, 1.1), 0.0, 0.0);
        }
    }
    // Under each point a stub of rootstock wrapped in old stalk bases.
    for h in &heads {
        let foot = Vec3::new(h.az.sin(), 0.0, h.az.cos()) * (h.off * crown);
        let rows = [(-0.05, 0.6), (0.0, 0.9), (0.028, 0.82), (0.044, 0.47), (0.056, 0.10)];
        add_tube(&mut plant.body, &rows.map(|r| foot + Vec3::Y * r.0), &rows.map(|r| crown * r.1), brown * 0.5, brown * 0.8, 14, 0, true);
    }
    plant.finish(crown)
}

/// A frond lying in the YZ plane, stalk at the origin. Returns its line, stalk, blade and spore cases.
fn frond(s: &Stage, part: &Part, len: f32, leaf: Vec3, brown: Vec3, draft: bool, rng: &mut LineageRng) -> (Stem, MeshData, MeshData, MeshData) {
    let (mut stem, mut blade, mut spores) = (MeshData::default(), MeshData::default(), MeshData::default());
    let mut pts = arch(s.rise, s.bend * rng.range(0.72, 1.25), s.late * rng.range(0.85, 1.2), len, 18);
    let sway = rng.range(0.03, 0.24) * len * if rng.chance(0.5) { -1.0 } else { 1.0 };
    // A frond turns about its midrib on the way to the tip, so that some of its lower side shows.
    let twist = rng.range(-1.0, 1.0) * if s.wither > 0.9 { 1.6 } else { 1.0 };
    for (i, p) in pts.iter_mut().enumerate() {
        let t = i as f32 / 18.0;
        p.x = sway * t * t;
        p.y = p.y.max(-0.012 + 0.02 * t);
    }
    let stalk = rng.range(0.20, 0.25);
    let radius = |t: f32| 0.0018 * part.stalk * (1.0 - 0.8 * t) * (1.0 + 0.8 * (1.0 - t / 0.06).max(0.0));
    let radii: Vec<f32> = (0..=18).map(|i| radius(i as f32 / 18.0)).collect();
    let straw = withered(leaf, 0.55 + 0.45 * s.wither);
    add_tube(&mut stem, &pts, &radii, brown.lerp(straw, 0.35), straw * 1.1, 6, 0, true);
    let frame = |t: f32| {
        let (_, along) = along(&pts, t);
        // On the drawn stalk, which cuts the corners of the ideal curve.
        let u = t * 18.0;
        let i = (u as usize).min(17);
        let up = Quat::from_axis_angle(along, twist * t * t) * along.cross(Vec3::X).normalize_or(Vec3::Y);
        (pts[i].lerp(pts[i + 1], u - i as f32), along, up, up.cross(along).normalize_or(Vec3::X))
    };
    // Papery scales clothe the stalk and thin out along the midrib.
    for k in 0..if draft { 0 } else { 70 } {
        let t = (k as f32 / 70.0).powf(1.6) * 0.8;
        let (p, d, up, x) = frame(t);
        let a = k as f32 * GOLDEN;
        let out = x * a.cos() + up * a.sin();
        let side = d.cross(out);
        let l = rng.range(0.004, 0.009) * (1.0 - 0.5 * t);
        let base = p + out * (radius(t) * 0.7);
        let rows = [Row { at: base, side, up: out, left: l * 0.16, right: l * 0.16 }, Row { at: base + (d * 0.8 + out * 0.5) * l, side, up: out, left: 0.0, right: 0.0 }];
        let c = Vec3::new(0.30, 0.16, 0.06) * rng.range(0.7, 1.3);
        lamina(&mut stem, &rows, 0.0, 0, |_, _| c, |_| t * 0.4);
    }

    let widest = len * part.wide * rng.range(0.45, 0.55);
    let green = withered(leaf * s.bright, s.wither);
    // No frond is flawless: leaflets twist, and stretches of it are yellowing or scorched.
    let unrest = rng.range(0.10, 0.55);
    let marks: Vec<(f32, f32, f32)> = (0..2).map(|_| (rng.range(0.25, 1.0), rng.range(0.03, 0.12), if rng.chance(0.5) { rng.range(0.2, 0.8) } else { 0.0 })).collect();
    let tired = |t: f32| marks.iter().map(|(at, wide, how)| how * (1.0 - ((t - at) / wide).abs()).max(0.0)).fold(0.0, f32::max);
    let (mut t, mut k) = (stalk, 0usize);
    while t < 0.995 {
        let u = (t - stalk) / (1.0 - stalk);
        // Shorter toward the stalk, then tapering evenly to the tip.
        let near = (u / 0.22).min(1.0);
        let size = (0.55 + 0.45 * near * (2.0 - near)) * (1.0 - u.powf(2.3)).max(0.0) + 0.05;
        let sgn = if k % 2 == 0 { 1.0 } else { -1.0 };
        k += 1;
        let (p, d, up, x) = frame(t);
        let lean = 0.10 + 0.62 * u.powi(3) + rng.range(-0.05, 0.05);
        let curl = s.wither * rng.range(0.3, 1.3) + unrest * rng.range(-0.2, 0.9);
        let roll = unrest * rng.signed() * 0.45 + tired(t) * 0.5;
        let out = x * sgn;
        let dir = (out * lean.cos() + d * lean.sin() + up * rng.range(-0.05, 0.12)).normalize();
        // The blade is twisted a little so that it faces the light.
        let up = (up + d * (roll - 0.22) + out * rng.range(-0.10, 0.10)).normalize();
        let tipward = dir.cross(up).normalize() * sgn;
        let tipward = if tipward.dot(d) < 0.0 { -tipward } else { tipward };
        let l = widest * size * rng.range(0.94, 1.05);
        let half = (0.0047 * part.leaflet * size.powf(0.4)).min(l * 0.2);
        // Each tooth rises slowly and drops back just past its point, so that it aims at the leaflet's tip.
        let teeth = if draft { 6 } else { ((l / 0.0044) as usize).clamp(6, 14) * 2 };
        let scan = part.scan.as_ref().map(|[upper, under]| (upper[(rng.next_f32() * upper.len() as f32) as usize % upper.len()], under[k % under.len()]));
        let ripple = (rng.range(0.0, TAU), rng.range(9.0, 15.0), half * unrest * rng.range(0.3, 1.1));
        let mut rows = vec![Row { at: p, side: tipward, up, left: half * 0.12, right: half * 0.12 }];
        let mut ways = vec![0.0];
        for i in 1..=teeth {
            let v = if draft { i as f32 } else { i as f32 - if i % 2 == 0 { 0.62 } else { 0.0 } * f32::from(u8::from(i < teeth)) } / teeth as f32;
            let tooth = if i % 2 == 0 { 0.82 } else { 1.10 };
            let done = i == teeth;
            // The thumb-like lobe at the base points toward the frond's tip.
            let reach = 0.0045 * part.thumb * size.powf(1.4).min(1.0);
            let (left, right, bow) = if let Some((s, _)) = scan {
                let ([near, far], ear) = s.half(v);
                (half * far * tooth, half * near * tooth + reach * ear, s.at(v).bow * l * 0.6)
            } else {
                let body = half * (1.0 - v.powf(2.2)).max(0.0).powf(0.8) * tooth;
                (body, body + (1.0 - ((v - 0.07) / 0.09).abs()).max(0.0) * reach, l * 0.05 * v * v)
            };
            let wave = (ripple.0 + ripple.1 * v).sin() * ripple.2 * v;
            let sag = up * (wave - l * (0.10 + curl * 0.7) * v * v) + tipward * bow;
            rows.push(Row { at: p + dir * (l * v) + sag, side: tipward, up, left: if done { 0.0 } else { left }, right: if done { 0.0 } else { right } });
            ways.push(v);
        }
        let shade = rng.range(0.88, 1.12);
        let scorched = if rng.chance(0.05) { rng.range(0.4, 0.9) } else { 0.0 };
        let c = |v: f32, e: f32| {
            let c = green * shade * (0.86 + 0.18 * v + 0.05 * e.abs());
            withered(c * Vec3::new(1.0 + 1.1 * tired(t), 1.0 + 0.35 * tired(t), 1.0), (scorched * v * v).max(tired(t) * (0.15 + 0.7 * v)))
        };
        let (first, fold) = (blade.uvs.len(), if s.wither > 0.9 { 0.8 } else { 0.10 });
        lamina(&mut blade, &rows, fold, 1, c, |v| t * 0.6 + 0.12 * v);
        if let Some((upper, under)) = scan {
            on_scan(&mut blade, first, upper, &ways, half / l);
            if s.sori && !draft && u > 0.35 && size > 0.12 {
                // Spore cases line the lower side, which is paler. It hangs a hair below the upper one.
                let first = blade.uvs.len();
                let below: Vec<Row> = rows.iter().map(|r| Row { at: r.at - up * 0.0005, side: r.side, up: -up, left: r.left * 0.985, right: r.right * 0.985 }).collect();
                lamina(&mut blade, &below, -fold, 1, |v, e| c(v, e) * Vec3::new(2.0, 1.6, 2.0), |v| t * 0.6 + 0.12 * v);
                on_scan(&mut blade, first, under, &ways, half / l);
            }
        } else if s.sori && !draft && u > 0.45 && size > 0.12 {
            let dots = (l / 0.0055) as usize;
            for i in 1..dots {
                let v = 0.12 + 0.74 * i as f32 / dots as f32;
                if rng.chance(0.14) {
                    continue;
                }
                let v = v + rng.range(-0.012, 0.012);
                let (q, row) = (v * teeth as f32, (v * teeth as f32) as usize);
                let at = rows[row].at.lerp(rows[(row + 1).min(teeth)].at, q.fract());
                for side in [-1.0, 1.0] {
                    let x = half * rng.range(0.34, 0.50) * (1.0 - v.powf(2.2)).powf(0.8);
                    spore_case(&mut spores, at + tipward * (x * side) + up * (x * 0.10), -up, dir, 0.0010 * rng.range(0.55, 1.25), rng);
                }
            }
        }
        t += (0.0073 * size.powf(0.45)).max(0.0024) / len;
    }
    (Stem { line: pts, radius: radii, ..Default::default() }, stem, blade, spores)
}

/// Lays the corners that `lamina` made from `first` on over a scanned leaflet.
///
/// A leaflet narrower for its length (`slim`: half its width over its length) than the scanned one shows only the middle
/// of it, so that the picture is not drawn out lengthwise.
fn on_scan(m: &mut MeshData, first: usize, leaflet: &Strip, ways: &[f32], slim: f32) {
    let share = (slim / leaflet.slim()).min(1.0);
    for (i, uv) in m.uvs[first..].iter_mut().enumerate() {
        // `lamina` puts the margin away from the frond's tip first, and ends in a single point.
        let row = (i / 3).min(ways.len() - 1);
        let side = if row + 1 == ways.len() { 0 } else { 1 - (i % 3) as i32 };
        let s = leaflet.at(ways[row]);
        *uv = s.uv(0).lerp(s.uv(side), share);
    }
}

fn spore_case(m: &mut MeshData, at: Vec3, out: Vec3, x: Vec3, r: f32, rng: &mut LineageRng) {
    let z = out.cross(x);
    let v0 = m.positions.len();
    let i0 = m.indices.len();
    let c = Vec3::new(0.27, 0.135, 0.055).lerp(Vec3::new(0.16, 0.19, 0.06), rng.next_f32() * 0.7) * rng.range(0.55, 1.25);
    for k in 0..6 {
        let a = k as f32 * TAU / 5.0;
        let p = if k == 5 { at + out * (r * 0.9) } else { at + (x * a.cos() + z * a.sin()) * r + out * 0.00008 };
        m.positions.push(p);
        m.normals.push(Vec3::ZERO);
        m.uvs.push(glam::Vec2::new(0.5 + 0.5 * a.cos(), 0.5 + 0.5 * a.sin()));
        m.colors.push(c);
        m.wind_weights.push(0.4);
        m.mat_ids.push(2);
    }
    for k in 0..5u32 {
        let v = v0 as u32;
        m.indices.extend([v + (k + 1) % 5, v + k, v + 5]);
    }
    smooth_normals_facing(m, v0, i0, out);
}

fn smooth_normals_facing(m: &mut MeshData, v0: usize, i0: usize, out: Vec3) {
    let t = [0, 1, 2].map(|j| m.positions[m.indices[i0 + j] as usize]);
    if (t[1] - t[0]).cross(t[2] - t[0]).dot(out) < 0.0 {
        for t in m.indices[i0..].as_chunks_mut::<3>().0 {
            t.swap(0, 1);
        }
    }
    crate::parts::smooth_normals(m, v0, i0);
}

/// A frond still rolled up, clothed in golden scales.
fn crozier(len: f32, leaf: Vec3, brown: Vec3, rng: &mut LineageRng) -> (Stem, MeshData, MeshData) {
    let (mut stem, mut blade) = (MeshData::default(), MeshData::default());
    let h = len * 0.30;
    let r0 = 0.030;
    let mut pts: Vec<Vec3> = (0..10).map(|i| Vec3::Y * (h * i as f32 / 10.0)).collect();
    for i in 0..=34 {
        let u = i as f32 / 34.0;
        let (a, r) = (u * TAU * 1.6, r0 * (1.0 - 0.80 * u));
        let c = Vec3::new(0.0, h, r0 - 0.35 * (r0 - r));
        pts.push(c + Vec3::new(0.0, a.sin() * r, -a.cos() * r));
    }
    let n = pts.len();
    let radii: Vec<f32> = (0..n).map(|i| 0.0042 * (1.0 - 0.68 * i as f32 / n as f32)).collect();
    add_tube(&mut stem, &pts, &radii, brown, leaf.lerp(brown, 0.4) * 1.2, 7, 0, true);
    for k in 0..260 {
        let t = 0.02 + 0.96 * k as f32 / 260.0;
        let (p, d) = along(&pts, t);
        let a = k as f32 * GOLDEN;
        let y = d.cross(Vec3::X).normalize_or(Vec3::Y);
        let out = Vec3::X * a.cos() + y * a.sin();
        let l = rng.range(0.004, 0.009);
        let side = d.cross(out);
        let base = p + out * (0.0032 * (1.0 - 0.6 * t));
        let rows = [Row { at: base, side, up: out, left: l * 0.14, right: l * 0.14 }, Row { at: base + (d * 0.7 + out * 0.7) * l, side, up: out, left: 0.0, right: 0.0 }];
        let c = Vec3::new(0.46, 0.27, 0.09) * rng.range(0.7, 1.25);
        lamina(&mut blade, &rows, 0.0, 1, |_, _| c, |_| 0.05);
    }
    // The coil goes along with the top of the upright stalk.
    (Stem { line: pts[..11].to_vec(), radius: radii[..11].to_vec(), ..Default::default() }, stem, blade)
}
