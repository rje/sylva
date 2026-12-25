//! Bark that comes off: papery curls round a birch, long strips that hang from a gum tree, plates that stand off a hickory.

use glam::{Vec2, Vec3};
use sylva_core::{BranchRole, GeneratedAsset, LineageId, SpeciesRecipe};

pub(crate) fn add(asset: &mut GeneratedAsset, recipe: &SpeciesRecipe, draft: bool) {
    if recipe.bark.peel.is_empty() || asset.skeleton_mesh.is_empty() {
        return;
    }
    let b = &asset.graph.branches;
    // The middle line of all wood stout enough: point, way and radius.
    let thinnest = recipe.bark.peel.iter().map(|p| p.wood[0]).fold(f32::INFINITY, f32::min);
    let mut wood: Vec<(Vec3, Vec3, f32)> = Vec::new();
    for i in 0..b.len() {
        if !matches!(b.role[i], BranchRole::Trunk | BranchRole::Bough | BranchRole::Branch) || b.severed.get(i).copied().unwrap_or(false) {
            continue;
        }
        let id = sylva_core::BranchId(i as u32);
        for (p, r) in b.points(id).windows(2).zip(b.radii(id).windows(2)) {
            let n = (p[0].distance(p[1]) / (r[0] * 0.7).max(0.02)).ceil().clamp(1.0, 40.0);
            for k in 0..n as usize {
                let (t, way) = (k as f32 / n, (p[1] - p[0]).normalize_or(Vec3::Y));
                let r = r[0] + (r[1] - r[0]) * t;
                if r >= thinnest * 0.8 {
                    wood.push((p[0].lerp(p[1], t), if way.y < -0.2 { -way } else { way }, r));
                }
            }
        }
    }
    if wood.is_empty() {
        return;
    }
    let m = &mut asset.skeleton_mesh;
    let (skinned, addressed) = (!m.bone_ids.is_empty(), !m.wind.is_empty());
    // Where each triangle of the bark lies along the sum of all areas.
    let mut sum = 0.0f64;
    let reach: Vec<f64> = m.indices.as_chunks::<3>().0.iter().map(|t| {
        let [a, b, c] = t.map(|v| m.positions[v as usize]);
        sum += if a.y > 0.05 { 0.5 * (b - a).cross(c - a).length() as f64 } else { 0.0 };
        sum
    }).collect();
    let mut rng = LineageId::root(asset.seed).rng(0x9EE1);
    for form in &recipe.bark.peel {
        let count = (form.per_m2 as f64 * sum * if draft { 0.25 } else { 1.0 }).min(6000.0) as usize;
        for _ in 0..count {
            let at = rng.next_f32() as f64 * sum;
            let t = m.indices.as_chunks::<3>().0[reach.partition_point(|&s| s < at).min(reach.len() - 1)];
            let (u, v) = (rng.next_f32(), rng.next_f32());
            let [size, wide, turns, sway] = [rng.range(form.length[0], form.length[1]), rng.range(form.width[0], form.width[1]), rng.range(form.curl[0], form.curl[1]), rng.signed()];
            let lift = rng.next_f32();
            let (u, v) = if u + v > 1.0 { (1.0 - u, 1.0 - v) } else { (u, v) };
            let [a, b, c] = t.map(|v| m.positions[v as usize]);
            let p = a + (b - a) * u + (c - a) * v;
            let Some(&(mid, way, r)) = wood.iter().min_by(|x, y| (x.0.distance(p) - x.2).total_cmp(&(y.0.distance(p) - y.2))) else { continue };
            if r < form.wood[0] || r > form.wood[1] || p.y < form.above {
                continue;
            }
            let out = (p - mid).reject_from(way).normalize_or_zero();
            if out == Vec3::ZERO || p.distance(mid) > r * 2.0 {
                continue;
            }
            let round = way.cross(out);
            // Which way it comes off: round the wood, or along it, downwards.
            let (dir, side) = if form.along { (-way, round) } else if sway < 0.0 { (round, way) } else { (-round, way) };
            let foot = t[0] as usize;
            let (uv, color) = (m.uvs[foot], m.colors[foot]);
            let grain = {
                let [x, y, z] = t.map(|v| m.uvs[v as usize]);
                ((y - x).perp_dot(z - x).abs() / (b - a).cross(c - a).length().max(1e-9)).sqrt().clamp(0.05, 4.0)
            };
            let inner = Vec3::from_array(form.inner_color) * rng.range(0.85, 1.15);
            let thick = form.thickness;
            let (steps, cols) = if draft { (3, 1) } else { ((4.0 + turns.abs() * 9.0).round().clamp(5.0, 14.0) as usize, 3) };
            // The strips of a long narrow piece cannot differ by more than about its width, or it would fold.
            let loose = (1.5 * wide / size).min(1.0);
            let face = side.cross(dir).dot(out).signum();
            let step = 1.0 / steps as f32;
            // Each strip across the piece comes off a little differently, so that its end is ragged and it rolls askew.
            let strips: Vec<Vec<Vec3>> = (0..=cols).map(|c| {
                let x = c as f32 / cols as f32 * 2.0 - 1.0;
                let across = x * 0.5 * wide;
                let own = size * rng.range(1.0 - form.ragged * loose, 1.0);
                let turns = turns * (1.0 + (0.25 * x * sway + 0.12 * rng.signed()) * loose);
                // Its foot lies in the bark, round the stem if it is wide that way.
                let sink = if form.along { r - (r * r - across * across).max(0.0).sqrt() } else { 0.0 };
                let mut q = p + side * across - out * (sink + thick + 0.002);
                let mut line = vec![q];
                let mut lean = 0.0f32;
                for k in 0..steps {
                    let s = (k as f32 + 0.5) * step;
                    lean += turns * std::f32::consts::TAU * step * 2.0 * s;
                    let mut d = dir * lean.cos() + out * lean.sin();
                    if !form.along && lean < 0.5 {
                        d = (d + out * (0.10 + 0.15 * lift)).normalize();
                    }
                    // Long strips hang from where they still hold.
                    let fall = form.hang * s;
                    d = (d * (1.0 - fall) + (Vec3::NEG_Y + out * 0.15) * fall + side * (0.12 * sway * s)).normalize_or(d);
                    q += d * (own * step) - side * (across * form.taper * step);
                    line.push(q);
                }
                line
            }).collect();
            let first = m.positions.len() as u32;
            let frame = |k: usize, c: usize| {
                let d = strips[c][(k + 1).min(steps)] - strips[c][k.max(1) - 1];
                let over = strips[(c + 1).min(cols)][k] - strips[c.max(1) - 1][k];
                (d, over, (over.cross(d) * face).normalize_or(out))
            };
            let mut push = |k: usize, c: usize, y: f32, normal: Option<Vec3>| {
                let up = frame(k, c).2;
                m.positions.push(strips[c][k] + up * (0.5 * thick * y));
                m.normals.push(normal.unwrap_or(up * y));
                let (s, x) = (k as f32 * step, c as f32 / cols as f32 - 0.5);
                let run = Vec2::new(x * wide, s * size) * grain;
                let run = if form.along { run } else { Vec2::new(run.y, run.x) };
                // The bast side is smooth: it shows a small patch of the pattern, drawn wide.
                m.uvs.push(uv + run * if y > 0.0 { 1.0 } else { 0.12 });
                m.colors.push(if y > 0.0 { color * (1.0 + 0.08 * s) } else { inner });
                m.wind_weights.push(m.wind_weights[foot]);
                m.mat_ids.push(0);
                if addressed {
                    m.wind.push(m.wind[foot]);
                }
                if skinned {
                    m.bone_ids.push(m.bone_ids[foot]);
                    m.bone_ids2.push(m.bone_ids2[foot]);
                    m.bone_weights2.push(m.bone_weights2[foot]);
                }
            };
            for y in [1.0f32, -1.0] {
                for k in 0..=steps {
                    for c in 0..=cols {
                        push(k, c, y, None);
                    }
                }
            }
            // The rim has corners of its own, which look outward. Its sides follow each other round the sheet.
            let sides: [Vec<(usize, usize)>; 4] = [
                (0..=steps).rev().map(|k| (k, 0)).collect(),
                (0..=cols).map(|c| (0, c)).collect(),
                (0..=steps).map(|k| (k, cols)).collect(),
                (0..=cols).rev().map(|c| (steps, c)).collect(),
            ];
            for (side, line) in sides.iter().enumerate() {
                for &(k, c) in line {
                    let (d, over, _) = frame(k, c);
                    let away = [-over, -d, over, d][side].normalize_or(out);
                    push(k, c, 1.0, Some(away));
                    push(k, c, -1.0, Some(away));
                }
            }
            // A thin closed sheet: its two faces, and a rim round them.
            let (cols, steps) = (cols as u32, steps as u32);
            let under = (cols + 1) * (steps + 1);
            let at = |k: u32, c: u32| first + k * (cols + 1) + c;
            let mut quad = |q: [u32; 4]| {
                let [a, b, c, d] = q;
                m.indices.extend(if face > 0.0 { [a, b, c, a, c, d] } else { [a, c, b, a, d, c] });
            };
            for k in 0..steps {
                for c in 0..cols {
                    let q = [at(k, c), at(k, c + 1), at(k + 1, c + 1), at(k + 1, c)];
                    quad(q);
                    // Split along the same diagonal, or the sides of a twisted piece would cross.
                    quad([q[0], q[3], q[2], q[1]].map(|v| v + under));
                }
            }
            let mut v = first + 2 * under;
            for n in [steps, cols, steps, cols] {
                for _ in 0..n {
                    quad([v, v + 1, v + 3, v + 2]);
                    v += 2;
                }
                v += 2;
            }
        }
    }
}
