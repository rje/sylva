//! Columnar cacti: pleated stems whose ribs multiply with height, with arms and spine clusters.

use crate::bark_mesh::compute_rmf_frames;
use crate::parts::{Plant, Row, crumb, flake, lamina, shell};
use glam::{Mat3, Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use sylva_core::{LineageRng, MeshData, PlantGraph, PrototypeMesh, Season, SpeciesRecipe};

/// Points across one rib, valley to valley.
const ACROSS: usize = 8;

/// A growing point for spines: place, outward direction, direction up the stem, distance to the stem's tip, height.
struct Areole {
    at: Vec3,
    out: Vec3,
    up: Vec3,
    to_tip: f32,
    rib: usize,
}

struct Skin {
    green: Vec3,
    cork: Vec3,
    /// Height up to which old skin has turned to cork.
    cork_top: f32,
}

/// The scanned skin: strips one rib wide side by side, each from one amount of cork (0, 1, 2) at its foot to another.
const STRIPS: [(u8, u8); 5] = [(0, 0), (1, 0), (1, 1), (2, 1), (2, 2)];
/// Height of a strip, and how many cushions it shows.
const TILE: f32 = 0.5;
const CUSHIONS: f32 = 18.0;

/// The turn from one part to the next in a spiral.
const GOLDEN: f32 = 2.399_963;

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let mut plant = Plant::new(recipe, seed, age);
    let mut rng = plant.lineage.rng(0xCAC7);
    let height = recipe.growth.height * (0.08 + 0.92 * age);
    let radius = recipe.growth.trunk_radius * (0.35 + 0.65 * age);
    let skin = Skin {
        green: Vec3::from_array(recipe.bark.base_color),
        cork: Vec3::from_array(recipe.bark.crevice_color),
        cork_top: (height * rng.range(0.10, 0.20)).min(1.4),
    };
    let mut areoles = Vec::new();

    // The trunk is narrow at the ground, widest about a third of the way up, and slightly waisted between years.
    let lean = Vec3::new(rng.signed(), 0.0, rng.signed()) * 0.018;
    let steps = if draft { 20 } else { (height / 0.085) as usize + 12 };
    let waist = rng.range(0.0, TAU);
    let trunk: Vec<(Vec3, f32)> = column(steps, height, radius * 0.9, |y| {
        let t = y / height;
        let swell = 0.74 + 0.26 * smooth(t / 0.34) - 0.16 * smooth((t - 0.45) / 0.55) + 0.10 * (-y.max(0.0) / 0.07).exp();
        (lean * (y * t) + Vec3::Y * (y - 0.12 * (1.0 - t).powi(24)), radius * swell * (1.0 + 0.018 * (y * 5.1 + waist).sin() + 0.012 * (y * 11.7).sin()))
    });
    let ribs = (recipe.own("rib_count", 20.5) * (0.7 + 0.3 * age)).round() as usize;
    stem(&mut plant.body, &trunk, ribs, 0.0, &skin, &mut areoles, &mut rng);

    // Arms leave from about one level, once the plant is tall enough.
    let grown = (height - recipe.own("height_at_first_arms", 2.6)) / 2.4;
    let arms = if grown < 0.0 { 0 } else { 1 + ((recipe.own("arm_count", 3.0).round() - 1.0) * grown.min(1.0)).round() as usize };
    let level = recipe.own("arm_start_height", 2.4).min(height * 0.75);
    let first = rng.range(0.0, TAU);
    for k in 0..arms {
        let az = first + (k as f32 + rng.range(-0.22, 0.22)) * TAU / arms as f32;
        let y = level + rng.signed() * 0.12 * (1.0 + k as f32 * 0.5);
        let (core, r) = trunk.iter().copied().min_by(|a, b| (a.0.y - y).abs().total_cmp(&(b.0.y - y).abs())).unwrap_or((Vec3::Y * y, radius));
        let out = Vec3::new(az.cos(), 0.0, az.sin());
        let thick = r * rng.range(0.66, 0.84);
        let tall = (height - y) * rng.range(0.35, 0.95) * if k > 2 && rng.chance(0.4) { 0.25 } else { 1.0 };
        arm(&mut plant.body, core, r, out, thick, tall.max(thick), &skin, draft, &mut areoles, &mut rng);
    }

    let kinds: Vec<_> = [("SpinesYoung", 0), ("SpinesPrime", 1), ("SpinesPrime", 1), ("SpinesPrime", 1), ("SpinesOld", 2), ("SpinesOld", 2)]
        .into_iter()
        .enumerate()
        .map(|(i, (name, kind))| {
            let mut r = plant.lineage.child(i as u32, 0x591E).rng(1);
            let mesh = spines(kind, recipe.own("spine_length", 0.030) / 0.030, recipe.own("spines_per_areole", 25.0) / 25.0, draft, &mut r);
            plant.part(name, MeshData::default(), MeshData::default(), mesh)
        })
        .collect();
    let flower = (season == Season::Spring && age > 0.5).then(|| {
        let mut r = plant.lineage.child(9, 0xF10E).rng(1);
        let (cup, petals) = flower(&mut r);
        plant.part("Flower", MeshData::default(), cup, petals)
    });
    for (i, a) in areoles.iter().enumerate() {
        let old = (1.0 - a.at.y / (skin.cork_top * 1.05)).clamp(0.0, 1.0);
        // Old wood sheds its spines.
        if a.at.y < 0.03 || rng.next_f32() < old * 0.6 {
            continue;
        }
        let part = if a.to_tip < 0.30 { kinds[0] } else if old > 0.25 { kinds[4 + i % 2] } else { kinds[1 + i % 3] };
        let up = (a.up - a.out * a.up.dot(a.out)).normalize_or(Vec3::Y);
        let turn = Quat::from_mat3(&Mat3::from_cols(a.out.cross(up), a.out, up));
        if let Some(f) = flower
            && (0.05..0.42).contains(&a.to_tip)
            && (a.rib * 7 + i) % 11 == 0
        {
            plant.place(f, a.at - a.out * 0.004, turn * Quat::from_rotation_x(-0.35), rng.range(0.8, 1.1), 0.0, 0.0);
            continue;
        }
        plant.place(part, a.at - a.out * 0.0036, turn * Quat::from_rotation_y(rng.range(-0.3, 0.3)), rng.range(0.82, 1.12), rng.range(-0.7, 0.7), 0.0);
    }
    plant.finish(radius)
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Loops of a stem `height` long that ends in a dome of radius `dome`.
fn column(steps: usize, height: f32, dome: f32, shape: impl Fn(f32) -> (Vec3, f32)) -> Vec<(Vec3, f32)> {
    let body = height - dome;
    let mut out: Vec<_> = (0..steps).map(|i| shape(body * i as f32 / (steps - 1) as f32)).collect();
    let r = out[steps - 1].1;
    for k in 1..=10 {
        let a = k as f32 / 10.0 * PI * 0.475;
        out.push((shape(body + dome * a.sin()).0, r * a.cos()));
    }
    out
}

/// A pleated stem through `loops`. `neck` is how much of its length is the corky joint to the trunk.
///
/// Ribs multiply upward: here and there one splits in two along its crest. Each rib is a strip of its own, from valley to
/// valley, so that the skin lies on it undistorted.
#[allow(clippy::needless_range_loop)]
fn stem(m: &mut MeshData, loops: &[(Vec3, f32)], ribs: usize, neck: f32, skin: &Skin, areoles: &mut Vec<Areole>, rng: &mut LineageRng) {
    let pts: Vec<Vec3> = loops.iter().map(|l| l.0).collect();
    let frames = compute_rmf_frames(&pts, Vec3::Z);
    let mut run = vec![0.0f32];
    for w in pts.windows(2) {
        run.push(run[run.len() - 1] + w[0].distance(w[1]));
    }
    let (last, total) = (pts.len() - 1, run[run.len() - 1]);
    // Every third pair of ribs is a single one lower down. Twins are (k, k + 1); the height is where they part.
    let mut parts = vec![(0i32, -9.0f32); ribs];
    for k in (0..ribs.saturating_sub(1)).step_by(3) {
        let at = total * rng.range(0.06, 0.42);
        (parts[k], parts[k + 1]) = ((1, at), (-1, at));
    }
    let apart = |i: usize, k: usize| if parts[k].0 == 0 { 1.0 } else { smooth((run[i] - parts[k].1) / 0.22) };
    let edges: Vec<Vec<f32>> = (0..pts.len())
        .map(|i| {
            let mut e = vec![0.0f32];
            // Twins widen slowly, or their neighbours would be pushed aside with a kink.
            let wide = |k: usize| if parts[k].0 == 0 { 1.0 } else { smooth((run[i] - parts[k].1 + 0.35) / 1.1) };
            (0..ribs).for_each(|k| e.push(e[k] + 0.56 + 0.44 * wide(k)));
            let sum = e[ribs];
            e.iter().map(|x| x / sum * TAU).collect()
        })
        .collect();
    let wobble: Vec<f32> = (0..ribs).map(|_| rng.range(0.0, TAU)).collect();
    // Where across a rib its crest lies: twins that have yet to part share one between them.
    let ridge = |i: usize, k: usize| 0.5 + 0.36 * parts[k].0 as f32 * (1.0 - apart(i, k));
    let place = |i: usize, k: usize, s: usize| {
        let (c, half) = (ridge(i, k), ACROSS / 2);
        if s <= half { c * s as f32 / half as f32 } else { c + (1.0 - c) * (s - half) as f32 / half as f32 }
    };
    let point = |i: usize, k: usize, s: usize| {
        let (c, q) = (ridge(i, k), place(i, k, s));
        let a = edges[i][k] + (edges[i][k + 1] - edges[i][k]) * q;
        // Narrow rounded crest between clean V-shaped valleys. Ribs flatten out toward the joint and the tip.
        let x = if q < c { (c - q) / c } else { (q - c) / (1.0 - c) };
        let crest = 1.0 - (x * x + 0.012).sqrt().min(1.0).powf(1.25);
        // Between twins there is no valley yet, only the round back of the rib they come from.
        let shared = (parts[k].0 > 0 && q > c) || (parts[k].0 < 0 && q < c);
        let crest = if shared { crest.max((1.0 - apart(i, k)) * (0.90 + 0.10 * (1.0 - (1.0 - x) * (1.0 - x)))) } else { crest };
        let flat = if neck > 0.0 { smooth((run[i] - neck * 0.65) / (neck * 0.6)) } else { 0.8 + 0.2 * smooth(run[i] / 0.02) };
        let depth = 0.23 * flat * (0.45 + 0.55 * smooth((total - run[i]) / 0.25));
        // Both sides of a valley must meet, so what sets one rib apart fades out toward its edges.
        let own = 0.012 * (run[i] * 9.0 + wobble[k]).sin() * (PI * q).sin();
        let r = loops[i].1 * (1.0 - depth * (1.0 - crest)) * (1.0 + own);
        let (_, x, y) = frames[i];
        pts[i] + (x * a.cos() + y * a.sin()) * r
    };
    let color = |i: usize, k: usize, s: usize| {
        let crest = 1.0 - (2.0 * s as f32 / ACROSS as f32 - 1.0).abs();
        let y = pts[i].y;
        let patch = 0.5 + 0.28 * (y * 6.3 + wobble[k] * 2.0).sin() + 0.22 * (y * 17.0 + wobble[k] * 5.0).sin();
        // Little light reaches the bottom of a valley.
        let mut c = skin.green * (0.62 + 0.46 * crest.powf(0.7)) * (0.92 + 0.16 * patch);
        // The newest growth is a fresher green.
        c = c.lerp(skin.green * Vec3::new(0.92, 1.12, 0.80), smooth(1.0 - (total - run[i]) / 0.5) * 0.7);
        if neck > 0.0 {
            // The narrow start of an arm is dull and a little corky, but still green.
            c = c.lerp(skin.green * 0.52 + skin.cork * 0.10, 1.0 - smooth((run[i] - neck * 0.80) / (neck * 0.45)));
        }
        c
    };

    // Loops are evenly spaced below the dome; whole numbers of them make up a strip of skin.
    let step = run[1].max(1e-4);
    let per = (TILE / step).round().max(1.0) as usize;
    // The skin's normals ignore where one rib ends and the next begins.
    let around = ribs * ACROSS;
    let mut bend = vec![Vec3::ZERO; pts.len() * around];
    let at = |i: usize, k: usize, s: usize| i * around + (k * ACROSS + s) % around;
    let grid: Vec<Vec3> = (0..pts.len()).flat_map(|i| (0..ribs).flat_map(move |k| (0..ACROSS).map(move |s| (i, k, s)))).map(|(i, k, s)| point(i, k, s)).collect();
    let ends = [pts[0] - frames[0].0 * (loops[0].1 * 0.4), pts[last] + frames[last].0 * (loops[last].1 * 0.25)];
    let outward = {
        let (a, b, c) = (grid[at(1, 0, 4)], grid[at(1, 0, 5)], grid[at(2, 0, 4)]);
        (b - a).cross(c - a).dot(a - pts[1]) > 0.0
    };
    for i in 0..last {
        for k in 0..ribs {
            for s in 0..ACROSS {
                let q = [at(i, k, s), at(i, k, s + 1), at(i + 1, k, s + 1), at(i + 1, k, s)];
                let n = (grid[q[2]] - grid[q[0]]).cross(grid[q[3]] - grid[q[1]]) * if outward { 1.0 } else { -1.0 };
                q.iter().for_each(|&j| bend[j] += n);
            }
        }
    }
    // Twins wear one pattern, which they share out between them until they part.
    let lead = |k: usize| if parts[k].0 < 0 { k - 1 } else { k };
    let shift = |k: usize| lead(k) * 7 % per;
    let (mut feet, mut tops) = (Vec::new(), Vec::new());
    for k in 0..ribs {
        let turned = parts[k].0 == 0 && rng.chance(0.5);
        let lay = |m: &mut MeshData, i: usize, strip: usize| -> Vec<u32> {
            let straight = i.min(last - 10);
            let v = (straight + shift(k)) as f32 / per as f32 + (run[i] - run[straight]) / TILE;
            let share = 0.5 + 0.5 * apart(i, k);
            (0..=ACROSS)
                .map(|s| {
                    let q = place(i, k, s);
                    let u = if parts[k].0 < 0 { 1.0 - (1.0 - q) * share } else { q * share };
                    let u = if turned { 1.0 - u } else { u };
                    m.positions.push(grid[at(i, k, s)]);
                    m.normals.push(bend[at(i, k, s)].normalize_or(Vec3::Y));
                    m.uvs.push(Vec2::new((strip as f32 + 0.012 + u * 0.976) / STRIPS.len() as f32, v));
                    m.colors.push(color(i, k, s));
                    m.wind_weights.push(0.04 * run[i] / total);
                    m.mat_ids.push(0);
                    m.positions.len() as u32 - 1
                })
                .collect()
        };
        // How much cork a height has: it reaches higher on one side of the plant than on the other.
        let cork_at = |i: usize| {
            let y = pts[i.min(last)].y + 0.22 * (lead(k) as f32 * TAU / ribs as f32 + wobble[0]).sin() * skin.cork_top;
            if y < skin.cork_top * 0.45 { 2 } else if y < skin.cork_top { 1 } else { 0u8 }
        };
        let pick = |cork: u8, i: usize| {
            let goal = cork_at(i + per).clamp(cork.saturating_sub(1), cork);
            (STRIPS.iter().position(|&s| s == (cork, goal)).unwrap_or(0), goal)
        };
        let (mut strip, mut cork) = pick(cork_at(0), 0);
        let mut row = lay(m, 0, strip);
        feet.push(row.clone());
        for i in 1..=last {
            let next = lay(m, i, strip);
            for s in 0..ACROSS {
                let (a, b, c, d) = (row[s], row[s + 1], next[s + 1], next[s]);
                m.indices.extend(if outward { [a, b, c, a, c, d] } else { [a, c, b, a, d, c] });
            }
            row = next;
            // Where the pattern starts over, a rib may pass to another strip.
            if i + 10 <= last && (i + shift(k)) % per == 0 {
                let (new, goal) = pick(cork, i);
                cork = goal;
                if new != strip {
                    strip = new;
                    row = lay(m, i, strip);
                }
            }
        }
        tops.push(row);
    }
    for (rows, e, up) in [(feet, 0, false), (tops, 1, true)] {
        let tip = m.positions.len() as u32;
        let axis = if up { frames[last].0 } else { -frames[0].0 };
        m.positions.push(ends[e]);
        m.normals.push(axis);
        m.uvs.push(m.uvs[rows[0][ACROSS / 2] as usize]);
        m.colors.push(m.colors[rows[0][ACROSS / 2] as usize]);
        m.wind_weights.push(m.wind_weights[rows[0][0] as usize]);
        m.mat_ids.push(0);
        for row in &rows {
            for s in 0..ACROSS {
                let (a, b) = (row[s], row[s + 1]);
                m.indices.extend(if outward == up { [a, b, tip] } else { [b, a, tip] });
            }
        }
    }

    for k in 0..ribs {
        // Below the fork the first twin carries the cushions of both, on the back they share.
        let from = if parts[k].0 < 0 { parts[k].1 + 0.05 } else { neck + 0.03 };
        let shift = shift(k) as f32 / per as f32;
        let mut n = ((from.max(neck + 0.03) / (step * per as f32) + shift) * CUSHIONS).ceil();
        for i in 0..last {
            loop {
                let next = ((n + 0.5) / CUSHIONS - shift) * step * per as f32;
                if next >= run[i + 1] {
                    break;
                }
                n += 1.0;
                if next < run[i] {
                    continue;
                }
                let f = (next - run[i]) / (run[i + 1] - run[i]);
                // From the shared back over to the twin's own crest, always on an edge of the mesh.
                let over = if parts[k].0 > 0 { ((1.0 - apart(i, k)) * (ACROSS / 2) as f32).round() as usize } else { 0 };
                let crest = |i: usize| grid[at(i, k, ACROSS / 2 + over)];
                let at = crest(i).lerp(crest(i + 1), f);
                let core = pts[i].lerp(pts[i + 1], f);
                let up = (crest(i + 1) - crest(i)).normalize_or(Vec3::Y);
                let out = (at - core).normalize_or(Vec3::X);
                let out = (out - up * out.dot(up)).normalize_or(Vec3::X);
                areoles.push(Areole { at, out, up, to_tip: total - next, rib: k });
            }
        }
    }
}

/// An arm: a pinched corky joint, a sudden swell, and a tight upward curve.
#[allow(clippy::too_many_arguments)]
fn arm(m: &mut MeshData, core: Vec3, trunk_r: f32, out: Vec3, r: f32, tall: f32, skin: &Skin, draft: bool, areoles: &mut Vec<Areole>, rng: &mut LineageRng) {
    // Any tighter and the inside of the bend folds over itself.
    let bend = r * rng.range(1.45, 2.2);
    let start = core + out * (trunk_r * 0.62);
    let straight = trunk_r * 0.38 + 0.08;
    let arc = bend * PI * 0.5;
    let length = straight + arc + tall;
    let tilt = rng.range(-0.02, 0.10);
    let across = out.cross(Vec3::Y);
    let sway = rng.range(-0.06, 0.06);
    let neck = straight + 0.02;
    let waist = rng.range(0.0, TAU);
    let shape = |s: f32| {
        let past = (s - straight).clamp(0.0, arc) / bend;
        let up = (s - straight - arc).max(0.0);
        let p = start + out * (s.min(straight) + bend * past.sin() + up * tilt) + Vec3::Y * (bend * (1.0 - past.cos()) + up - 0.05 * smooth(s / arc) * (1.0 - smooth(s / length))) + across * (sway * up * up / tall);
        // A narrow woody neck where it joins the trunk, then full width almost at once.
        let full = 0.50 + 0.50 * smooth((s - straight * 0.80) / (r * 1.25));
        (p, r * full * (1.0 + 0.022 * (s * 6.0 + waist).sin()) * (1.0 - 0.10 * smooth((s - length * 0.6) / (length * 0.4))))
    };
    let steps = if draft { 14 } else { (length / 0.055) as usize + 6 };
    let loops = column(steps, length, r * 0.9, shape);
    let ribs = rng.range(12.0, 17.9) as usize;
    stem(m, &loops, ribs, neck, skin, areoles, rng);
}

/// Height of the highest of `faces` over the place `x`, `z`.
fn top_at(faces: &[[Vec3; 3]], x: f32, z: f32) -> Option<f32> {
    let over = |[a, b, c]: &[Vec3; 3]| {
        let whole = (b.x - a.x) * (c.z - a.z) - (c.x - a.x) * (b.z - a.z);
        let u = ((x - a.x) * (c.z - a.z) - (c.x - a.x) * (z - a.z)) / whole;
        let v = ((b.x - a.x) * (z - a.z) - (x - a.x) * (b.z - a.z)) / whole;
        (whole.abs() > 1e-14 && u >= 0.0 && v >= 0.0 && u + v <= 1.0).then_some(a.y + u * (b.y - a.y) + v * (c.y - a.y))
    };
    faces.iter().filter_map(over).max_by(f32::total_cmp)
}

/// One spine cluster on its woolly cushion: outward is +Y, up the stem is +Z.
/// 0 = soft growing bristles, 1 = full armour, 2 = worn stubs.
/// `long` and `many` scale the spines' length and number.
fn spines(kind: usize, long: f32, many: f32, draft: bool, rng: &mut LineageRng) -> MeshData {
    let mut m = MeshData::default();
    let wool = [Vec3::new(0.24, 0.185, 0.115), Vec3::new(0.052, 0.043, 0.035), Vec3::new(0.048, 0.043, 0.038)][kind] * rng.range(0.9, 1.1);
    // The foot of the cushion is the part's origin.
    let r = [0.0074, 0.0060, 0.0056][kind];
    let tall = [0.0052, 0.0036, 0.0032][kind];
    // Spines stand in the felt.
    let root = Vec3::Y * (0.69 * tall);
    flake(&mut m, Vec3::Y * (0.3 * tall + 0.0003), Vec3::Y, r, tall, wool, rng);
    let cushion: Vec<[Vec3; 3]> = m.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| m.positions[i as usize])).collect();
    let count = |n: f32| (n * many).round() as usize;
    let (flat, centre) = if draft { (6, 2) } else { [(count(18.0), count(10.0)), (count(19.0), count(6.0)), (count(10.0), count(3.0))][kind] };
    let turn = rng.range(0.0, TAU);
    // Felt: short hairs all over the cushion, so that its outline is soft.
    for i in 0..if draft { 0 } else { 46 } {
        let (a, q) = (i as f32 * GOLDEN, ((i as f32 + 0.5) / 46.0).sqrt());
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        // It stands on the cushion as drawn, whose rim is ragged.
        let foot = (0..12).map(|k| out * (r * 0.86 * q * (1.0 - 0.08 * k as f32))).find_map(|p| Some(p.with_y(top_at(&cushion, p.x, p.z)? - 0.0002)));
        let foot = foot.unwrap_or(Vec3::Y * tall * 0.6);
        let way = (out * (0.35 + 0.9 * q) + Vec3::Y * 0.7 + rng.unit_vec3() * 0.5).normalize_or(Vec3::Y);
        let side = way.any_orthonormal_vector() * 0.00045;
        let v = m.positions.len() as u32;
        for (p, shade) in [(foot - side, 0.8), (foot + side, 0.8), (foot + way * rng.range(0.0018, 0.0040), 1.5)] {
            m.positions.push(p);
            m.normals.push((way + Vec3::Y).normalize());
            m.uvs.push(Vec2::new(0.5, 0.5));
            m.colors.push(wool * shade);
            m.wind_weights.push(0.0);
            m.mat_ids.push(2);
        }
        m.indices.extend([v, v + 1, v + 2]);
    }
    let mut spine = |around: f32, raise: f32, len: f32, r: f32| {
        // Every cluster is its own: no two have the same star.
        let (around, raise, len) = (around + rng.range(-0.16, 0.16), raise + rng.range(-0.13, 0.13), len * long * rng.range(0.80, 1.15));
        let d = Vec3::new(around.cos() * raise.cos(), raise.sin(), around.sin() * raise.cos());
        let x = d.any_orthonormal_vector();
        let z = d.cross(x);
        let (v, tone) = (m.positions.len() as u32, rng.range(0.75, 1.2));
        let (foot, tip) = match kind {
            0 => (Vec3::new(0.40, 0.27, 0.13), Vec3::new(0.62, 0.48, 0.27)),
            1 => (Vec3::new(0.075, 0.045, 0.032), Vec3::new(0.20, 0.105, 0.060)),
            _ => (Vec3::new(0.06, 0.05, 0.045), Vec3::new(0.10, 0.085, 0.075)),
        };
        // Dark at the foot, pale along the middle, reddish toward the point.
        let middle = [Vec3::new(0.55, 0.42, 0.22), Vec3::new(0.50, 0.345, 0.205), Vec3::new(0.21, 0.19, 0.165)][kind];
        let sag = Vec3::Z * (-len * 0.10);
        for k in 0..3 {
            let a = k as f32 * TAU / 3.0;
            let n = x * a.cos() + z * a.sin();
            for (p, c, t) in [(d * 0.001 + root + n * r, foot, 0.0), (d * (len * 0.45) + root + sag * 0.2 + n * (r * 0.72), middle, 0.45), (d * len + root + sag + n * (r * 0.06), tip, 1.0)] {
                m.positions.push(p);
                m.normals.push(n);
                m.uvs.push(Vec2::new(k as f32 / 3.0, t));
                m.colors.push(c * tone);
                m.wind_weights.push(0.0);
                m.mat_ids.push(2);
            }
        }
        for k in 0..3u32 {
            let (a, b) = (v + k * 3, v + (k + 1) % 3 * 3);
            for (a, b) in [(a, b), (a + 1, b + 1)] {
                m.indices.extend([a, a + 1, b, b, a + 1, b + 1]);
            }
        }
    };
    for i in 0..flat {
        let a = turn + (i as f32 + rng_at(i, 0.25)) * TAU / flat as f32;
        spine(a, [0.75, 0.22, 0.25][kind] + rng_at(i + 40, 0.14), [0.028, 0.0255, 0.019][kind] * (1.0 + rng_at(i + 80, 0.32)), [0.00055, 0.00055, 0.00060][kind]);
    }
    for i in 0..centre {
        // One or two of the longest hang down; the others stand out every which way.
        let stout = if i < 2 { 1.0 } else { 0.0 };
        let a = if i < 2 { -PI * 0.5 + (i as f32 - 0.5) * 0.9 } else { turn + i as f32 * GOLDEN };
        spine(a, 0.95 - 0.25 * stout + rng_at(i + 160, 0.35), [0.041, 0.040, 0.030][kind] * (1.0 + 0.2 * stout + rng_at(i + 200, 0.22)), [0.00075, 0.00085, 0.00085][kind] * (1.0 + 0.45 * stout));
    }
    m
}

/// A fixed scatter of ±`amount`, so clusters differ by their own generator only where it matters.
fn rng_at(i: usize, amount: f32) -> f32 {
    ((i as f32 * 12.9898).sin() * 43_758.547).fract() * amount
}

/// A white, waxy, many-petalled flower on a scaly green tube.
fn flower(rng: &mut LineageRng) -> (MeshData, MeshData) {
    let (mut tube, mut petals) = (MeshData::default(), MeshData::default());
    let long = 0.075;
    let r = |t: f32| 0.011 + 0.012 * t * t;
    let point = |i: usize, s: usize| {
        let (t, a) = (i as f32 / 6.0, s as f32 * TAU / 12.0);
        Vec3::new(a.cos() * r(t), long * t, a.sin() * r(t))
    };
    shell(&mut tube, 7, 12, [Vec3::Y * -0.004, Vec3::Y * (long * 0.8)], 1, point, |i, _| Vec3::new(0.13, 0.21, 0.07) * (0.8 + 0.06 * i as f32), |i, s| Vec2::new(s as f32 / 12.0, i as f32 / 6.0), |_| 0.0);
    for ring in 0..3 {
        for k in 0..13 {
            let a = (k as f32 + ring as f32 * 0.33) * TAU / 13.0;
            let (out, side) = (Vec3::new(a.cos(), 0.0, a.sin()), Vec3::new(-a.sin(), 0.0, a.cos()));
            let open = 0.45 + 0.42 * ring as f32 + rng.range(-0.1, 0.1);
            let l = rng.range(0.024, 0.030);
            let rows: Vec<Row> = (0..5)
                .map(|i| {
                    let t = i as f32 / 4.0;
                    let lean = open * (0.4 + 0.8 * t);
                    let d = Vec3::Y * lean.cos() + out * lean.sin();
                    let w = 0.0075 * (0.45 + 0.55 * (t * 2.0).min(1.0)) * (1.0 - t.powi(4) * 0.75);
                    Row { at: out * 0.018 + Vec3::Y * (long * 0.93) + d * (l * t), side, up: (Vec3::Y * lean.sin() - out * lean.cos()), left: w, right: w }
                })
                .collect();
            let c = if ring == 2 { Vec3::new(0.50, 0.58, 0.36) } else { Vec3::new(0.82, 0.82, 0.72) };
            lamina(&mut petals, &rows, 0.18, 2, |t, _| c * (0.8 + 0.2 * t), |_| 0.0);
        }
    }
    for k in 0..70 {
        let a = k as f32 * 2.399_963;
        let q = (k as f32 / 70.0).sqrt() * 0.016;
        let foot = Vec3::new(a.cos() * q, long * 0.80, a.sin() * q);
        crumb(&mut petals, foot + Vec3::Y * 0.014, Vec3::Y, 0.0016, 0.0018, true, Vec3::new(0.78, 0.60, 0.16), rng);
        let x = Vec3::new(a.sin(), 0.0, -a.cos()) * 0.0004;
        crate::parts::strip(&mut petals, &[foot - x, foot - x + Vec3::Y * 0.015], &[foot + x, foot + x + Vec3::Y * 0.015], 2, |_, _| Vec3::new(0.7, 0.68, 0.45));
    }
    (tube, petals)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn felt_stands_on_its_cushion() {
        for seed in 0..12 {
            for kind in 0..3 {
                let m = spines(kind, 1.0, 1.0, false, &mut LineageRng::new(seed));
                let faces: Vec<_> = m.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| m.positions[i as usize])).collect();
                // The cushion's 80 faces come first, then 46 hairs of one face each.
                let (cushion, hairs) = (&faces[..80], &faces[80..126]);
                for h in hairs {
                    let foot = (h[0] + h[1]) * 0.5;
                    let top = top_at(cushion, foot.x, foot.z).expect("a hair beside its cushion");
                    assert!((0.0..0.0005).contains(&(top - foot.y)), "a hair {} m under the felt", top - foot.y);
                }
            }
        }
    }
}
