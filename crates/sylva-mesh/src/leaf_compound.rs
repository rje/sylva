//! Leaves made of leaflets, in the frame of `leaf_outline::blade`: foot at the origin, tip along `+Z`, upper side `+Y`.

use crate::leaf_mesh::transform_mesh;
use crate::leaf_outline::{blade, facing};
use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use sylva_core::{LeafDivision, LeafForm, LineageRng, MeshData};

/// A whole leaf of length `long`, with leaflets of `leaflet` = [length, width].
#[allow(clippy::too_many_arguments)]
pub fn compound(leaf: &LeafForm, form: &LeafDivision, rng: &mut LineageRng, long: f32, leaflet: [f32; 2], tints: [Option<Vec3>; 2], stalk: Vec3, draft: bool) -> MeshData {
    let mut m = MeshData::default();
    let n = rng.range_u32(form.pairs[0], form.pairs[1]).max(1);
    let angle = form.angle.to_radians();
    let put = |m: &mut MeshData, rng: &mut LineageRng, at: Vec3, dir: Vec3, face: Vec3, size: f32| {
        let d = (dir - Vec3::Y * form.droop + rng.unit_vec3() * 0.08).normalize_or(dir);
        let mut b = blade(leaf, rng, [leaflet[0] * size, leaflet[1] * size], tints, draft);
        transform_mesh(&mut b, Mat4::from_rotation_translation(facing(d, face + rng.unit_vec3() * 0.15), at));
        m.append(&b);
    };
    if form.fingers {
        for i in 0..n {
            let s = if n > 1 { i as f32 / (n - 1) as f32 * 2.0 - 1.0 } else { 0.0 };
            let a = s * angle;
            let dir = Vec3::new(a.sin(), 0.0, a.cos());
            let size = (1.0 - form.taper * s.abs().powf(1.5)) * rng.range(0.92, 1.05);
            let foot = dir * (0.03 * leaflet[0]);
            if !draft {
                cord(&mut m, &[Vec3::ZERO, foot * 1.1], 0.024 * leaflet[1], 0.016 * leaflet[1], stalk);
            }
            put(&mut m, rng, foot, dir, Vec3::Y + dir * 0.15, size);
        }
        return m;
    }
    // The stalk arches over and swings a little.
    let (sag, swing) = (rng.range(leaf.sag[0], leaf.sag[1]), rng.range(-0.08, 0.08));
    let line = |t: f32| Vec3::new(swing * t * t, -sag * t * t, t) * long;
    let tan = |t: f32| (line(t + 0.02) - line(t - 0.02)).normalize_or(Vec3::Z);
    let steps = if draft { 2 } else { 5 };
    let tip = if form.end { 0.99 } else { 0.96 };
    let spine: Vec<Vec3> = (0..=steps).map(|i| line(i as f32 / steps as f32 * tip)).collect();
    let thick = 0.0005 + 0.0045 * long;
    cord(&mut m, &spine, thick, thick * 0.45, stalk);
    let split = form.twice[1] > 0;
    // Leaflets of a leaf divided once stop short of its tip by their own reach.
    let last = if split { 0.97 } else { (1.0 - leaflet[0] * 0.55 / long).clamp(0.6, 0.98) };
    let first = if split { 0.10 } else { 0.16 };
    for i in 0..n {
        let k = if n > 1 { i as f32 / (n - 1) as f32 } else { 1.0 };
        let t = first + (last - first) * k;
        for side in [-1.0f32, 1.0] {
            let t = (t + rng.range(-0.12, 0.12) * (last - first) / n as f32).clamp(0.02, tip - 0.005);
            let (at, along) = (line(t), tan(t));
            let a = angle * rng.range(0.9, 1.1);
            let dir = along * a.cos() + Vec3::X * (side * a.sin());
            let up = along.cross(Vec3::X).normalize_or(Vec3::Y);
            if split {
                // Longest side stalks below the middle.
                let reach = long * form.side * (0.45 + 0.55 * ((0.15 + 0.80 * k) * PI).sin()) * (1.0 - form.taper * (1.0 - k)) * rng.range(0.9, 1.08);
                let droop = form.droop * reach;
                // Enough pieces to follow the bend to 0.4 mm; the leaflets stand on those pieces, not on the true curve.
                let pieces = if draft { 2 } else { ((droop.abs() * 625.0).sqrt().ceil() as usize).clamp(2, 6) };
                let bend = |i: usize| {
                    let s = i as f32 / pieces as f32;
                    at + dir * (reach * s) - Vec3::Y * (droop * s * s)
                };
                let row = |s: f32| {
                    let i = ((s * pieces as f32) as usize).min(pieces - 1);
                    bend(i).lerp(bend(i + 1), s * pieces as f32 - i as f32)
                };
                let knots: Vec<Vec3> = (0..pieces).map(bend).chain([row(0.98)]).collect();
                cord(&mut m, &knots, thick * 0.45, thick * 0.25, stalk);
                small_leaflets(&mut m, rng, form, &row, up, leaflet, tints[0].unwrap_or(stalk), draft);
            } else {
                let size = (1.0 - form.taper * (1.0 - k)) * rng.range(0.92, 1.06);
                put(&mut m, rng, at + dir * (thick * 0.5), dir, up, size);
            }
        }
    }
    if form.end && !split {
        put(&mut m, rng, line(last + (1.0 - last) * 0.3), tan(1.0), Vec3::Y, 1.08);
    }
    m
}

/// The leaflets along one side stalk: a comb of small six-cornered blades.
#[allow(clippy::too_many_arguments)]
fn small_leaflets(m: &mut MeshData, rng: &mut LineageRng, form: &LeafDivision, row: &impl Fn(f32) -> Vec3, up: Vec3, [long, wide]: [f32; 2], tint: Vec3, draft: bool) {
    let pairs = rng.range_u32(form.twice[0], form.twice[1]).max(1);
    // A draft shows fewer and wider ones.
    let (pairs, wide) = if draft { (pairs.div_ceil(2), wide * 2.0) } else { (pairs, wide) };
    let tan = (row(1.0) - row(0.0)).normalize_or(Vec3::X);
    let across = up.cross(tan).normalize_or(Vec3::Z);
    for i in 0..=pairs {
        let end = i == pairs;
        let s = 0.08 + 0.90 * (i as f32 + 0.5).min(pairs as f32) / pairs as f32;
        let at = row(s.min(0.98));
        for side in if end { &[0.0f32][..] } else { &[-1.0f32, 1.0][..] } {
            let d = (tan * if end { 1.0 } else { 0.45 } + across * (side * 0.9) - Vec3::Y * (form.droop * 0.6) + rng.unit_vec3() * 0.10).normalize_or(tan);
            let l = long * rng.range(0.86, 1.1) * if i == 0 { 0.8 } else { 1.0 };
            let x = up.cross(d).normalize_or(across) * (wide * 0.5 * l / long);
            let n = d.cross(x).normalize_or(up);
            let n = if n.dot(up) < 0.0 { -n } else { n };
            let c = tint * rng.range(0.85, 1.15);
            let b = m.positions.len() as u32;
            for (y, w, shade) in [(0.0, 0.0, 0.85), (0.30, -1.0, 0.95), (0.30, 1.0, 0.95), (0.72, -0.86, 1.05), (0.72, 0.86, 1.05), (1.0, 0.0, 1.1)] {
                m.positions.push(at + d * (l * y) + x * w);
                m.normals.push((n + x.normalize_or_zero() * (w * 0.25)).normalize_or(n));
                m.uvs.push(Vec2::new(0.5 + 0.42 * w, 0.04 + 0.92 * y));
                m.colors.push(c * shade);
                m.wind_weights.push(0.85 + 0.15 * y);
                m.mat_ids.push(1);
            }
            m.indices.extend([0, 2, 1, 1, 2, 4, 1, 4, 3, 3, 4, 5].map(|i| b + i));
        }
    }
}

/// A thin three-sided stalk drawn with the leaf's material.
fn cord(m: &mut MeshData, pts: &[Vec3], r0: f32, r1: f32, color: Vec3) {
    let (b, last) = (m.positions.len() as u32, pts.len() - 1);
    for (i, p) in pts.iter().enumerate() {
        let t = (pts[(i + 1).min(last)] - pts[i.saturating_sub(1)]).normalize_or(Vec3::Z);
        let x = Vec3::Y.cross(t).normalize_or(Vec3::X);
        let y = t.cross(x);
        let r = r0 + (r1 - r0) * i as f32 / last as f32;
        for k in 0..3 {
            let a = k as f32 / 3.0 * TAU + PI * 0.5;
            let d = x * a.cos() + y * a.sin();
            m.positions.push(*p + d * r);
            m.normals.push(d);
            m.uvs.push(Vec2::new(0.5, 0.04));
            m.colors.push(color);
            m.wind_weights.push(0.7 + 0.2 * i as f32 / last as f32);
            m.mat_ids.push(1);
        }
    }
    for i in 0..last as u32 {
        for k in 0..3 {
            let (a, c) = (b + i * 3 + k, b + i * 3 + (k + 1) % 3);
            m.indices.extend([a, c, c + 3, a, c + 3, a + 3]);
        }
    }
    let e = b + last as u32 * 3;
    m.indices.extend([b, b + 2, b + 1, e, e + 1, e + 2]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingers_reach_the_end_of_the_stalk() {
        let leaf = LeafForm::default();
        let form = LeafDivision { fingers: true, pairs: [5, 5], ..Default::default() };
        let m = compound(&leaf, &form, &mut LineageRng::new(3), 0.2, [0.12, 0.04], [Some(Vec3::ONE), None], Vec3::ONE, false);
        // Each leaflet's own stalk starts at the origin, where the leaf's stalk ends.
        assert_eq!(m.positions.iter().filter(|p| p.length() < 0.0011).count(), 5 * 3);
    }

    #[test]
    fn compound_leaves_have_their_size() {
        let leaf = LeafForm::default();
        for (twice, leaflet) in [([0, 0], [0.07, 0.03]), ([10, 12], [0.008, 0.003])] {
            let form = LeafDivision { twice, ..Default::default() };
            let m = compound(&leaf, &form, &mut LineageRng::new(3), 0.25, leaflet, [Some(Vec3::ONE), None], Vec3::ONE, false);
            let far = m.positions.iter().map(|p| p.z).fold(0.0, f32::max);
            assert!((far - 0.25).abs() < 0.05, "{far}");
            assert!(m.positions.iter().all(|p| p.is_finite()));
        }
    }
}
