//! Woody cones that stand up from the roots around a trunk: the knees of a swamp cypress, the breathing roots of a mangrove.

use glam::{Vec2, Vec3};
use std::f32::consts::TAU;
use sylva_core::wind::Address;
use sylva_core::{GeneratedAsset, LineageId, SpeciesRecipe};

pub(crate) fn add(asset: &mut GeneratedAsset, recipe: &SpeciesRecipe, draft: bool) {
    let (Some(form), false) = (&recipe.collar.knees, asset.skeleton_mesh.is_empty()) else { return };
    let mut rng = LineageId::root(asset.seed).rng(0x5EE5);
    // A sapling has none yet.
    let old = ((asset.graph.branches.age.first().copied().unwrap_or(1.0) - 0.25) / 0.6).clamp(0.0, 1.0);
    let count = (form.count * old * rng.range(0.7, 1.3)).round() as usize;
    let bole = recipe.growth.trunk_radius;
    let m = &mut asset.skeleton_mesh;
    let (skinned, addressed) = (!m.bone_ids.is_empty(), !m.wind.is_empty());
    let foot = {
        let low = m.positions.iter().zip(&m.colors).filter(|(p, _)| p.y < bole * 2.0);
        let (sum, n) = low.fold((Vec3::ZERO, 0.0f32), |(s, n), (_, c)| (s + *c, n + 1.0));
        sum / n.max(1.0)
    };
    let color = form.color.map_or(foot, Vec3::from_array);
    // They follow a few long roots, in loose rows.
    let rows: Vec<f32> = (0..form.rows.max(1)).map(|i| (i as f32 + rng.range(-0.3, 0.3)) * TAU / form.rows.max(1) as f32).collect();
    let mut stand: Vec<(Vec3, f32)> = Vec::new();
    for k in 0..count {
        let tall = form.height[0] + (form.height[1] - form.height[0]) * rng.next_f32().powf(1.8);
        let thick = tall * rng.range(form.width[0], form.width[1]) * 0.5;
        // One that finds no room beside the others is left out.
        let Some(at) = (0..12).find_map(|_| {
            let far = form.reach[0] + (form.reach[1] - form.reach[0]) * rng.next_f32().powf(1.3);
            let turn = rows[k % rows.len()] + rng.signed() * (0.10 + 0.5 / far.max(1.0));
            let at = Vec3::new(turn.cos(), 0.0, turn.sin()) * (bole * 1.9 + far);
            stand.iter().all(|(p, r)| p.distance(at) > (r + thick) * 1.15).then_some(at)
        }) else { continue };
        stand.push((at, thick));

        let (sides, rings) = if draft { (6, 4) } else { (((thick * 260.0) as usize).clamp(9, 28), 12) };
        let lean = Vec3::new(rng.signed(), 0.0, rng.signed()) * (tall * 0.10);
        let (lobes, turn) = (rng.range(2.0, 4.99).floor(), rng.range(0.0, TAU));
        let (flat, face) = (rng.range(0.72, 1.0), rng.range(0.0, TAU));
        let ribs = (TAU * thick).max(0.1).ceil();
        let base = m.positions.len();
        // From under the soil, wide at the foot, to a round knob.
        let sunk = (tall * 0.25).min(0.12);
        for i in 0..=rings {
            let t = i as f32 / rings as f32;
            // The knob ends in a point: rounding would leave a hair-wide hole.
            let round = if i == rings { 0.0 } else { (1.0 - ((t - 0.80) / 0.20).max(0.0).powi(2)).max(0.0).sqrt() };
            let girth = thick * (form.knob + (1.0 - form.knob) * (1.0 - t).powf(1.6)) * round;
            let y = t * (tall + sunk) - sunk;
            for j in 0..=sides {
                let a = (j % sides) as f32 / sides as f32 * TAU;
                let bump = 1.0 + 0.10 * (a * lobes + turn + t * 1.4).sin() * (1.0 - 0.5 * t);
                let (s, c) = (a + face).sin_cos();
                let side = Vec3::new(c, 0.0, s * flat) * (girth * bump);
                let side = Vec3::new(side.x * face.cos() - side.z * face.sin(), 0.0, side.x * face.sin() + side.z * face.cos());
                m.positions.push(at + side + Vec3::Y * y + lean * (t * t));
                m.normals.push(Vec3::ZERO);
                m.uvs.push(Vec2::new(j as f32 / sides as f32 * ribs, y));
                m.colors.push(color * (0.82 + 0.25 * t));
            }
        }
        let stride = sides + 1;
        for i in 0..rings {
            for j in 0..sides {
                let [a, b, c, d] = [i * stride + j, i * stride + j + 1, (i + 1) * stride + j, (i + 1) * stride + j + 1].map(|v| (base + v) as u32);
                m.indices.extend(if i + 1 == rings { vec![a, c, b] } else { vec![a, c, b, b, c, d] });
            }
        }
        // Normals of the surface as it lies, the seam shared.
        let mut own = vec![Vec3::ZERO; m.positions.len() - base];
        let first = m.indices.len() - sides * (6 * rings - 3);
        for t in m.indices[first..].as_chunks::<3>().0 {
            let [x, y, z] = t.map(|v| m.positions[v as usize]);
            let n = (y - x).cross(z - x);
            for v in t {
                own[*v as usize - base] += n;
            }
        }
        for i in 0..=rings {
            let (l, r) = (i * stride, i * stride + sides);
            let both = own[l] + own[r];
            (own[l], own[r]) = (both, both);
        }
        let crown = own[rings * stride..].iter().copied().sum::<Vec3>();
        own[rings * stride..].fill(crown);
        m.normals[base..].iter_mut().zip(own).for_each(|(to, n)| *to = n.normalize_or(Vec3::Y));
        // The bottom is closed too, under the soil.
        let hub = m.positions.len() as u32;
        m.positions.push(at - Vec3::Y * sunk);
        m.normals.push(-Vec3::Y);
        m.uvs.push(Vec2::new(0.5, 0.0));
        m.colors.push(color * 0.8);
        m.indices.extend((0..sides as u32).flat_map(|j| [base as u32 + j, base as u32 + j + 1, hub]));

        let n = m.positions.len();
        m.wind_weights.resize(n, 0.0);
        m.mat_ids.resize(n, 0);
        if addressed {
            m.wind.resize(n, Address::STILL);
        }
        if skinned {
            m.bone_ids.resize(n, 0);
            m.bone_ids2.resize(n, 0);
            m.bone_weights2.resize(n, 1.0);
        }
    }
}
