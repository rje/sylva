//! Broad leaves drawn from a `LeafOutline`: foot of the blade at the origin, tip along `+Z`, upper side `+Y`.

use crate::parts::smooth_normals;
use glam::{Vec2, Vec3};
use std::f32::consts::PI;
use sylva_core::{LeafForm, LeafOutline, LeafTeeth, LineageRng, MeshData};

/// Directions of the main veins on the texture of a palmate leaf, seen from its foot.
const PALMATE: [f32; 5] = [-1.361, -0.681, 0.0, 0.681, 1.361];
/// How far the two sides of a two-coloured leaf stand apart at the midrib, as a share of its length.
const THICKNESS: f32 = 0.012;

/// One corner of the blade: place (x to the right, y toward the tip), distance from its midrib, place on the texture.
#[derive(Clone, Copy)]
struct Corner {
    at: Vec2,
    off: f32,
    uv: Vec2,
}

/// A line across a blade or lobe: left edge, midrib, right edge. All three are the same where it comes to a point.
type Cut = [Corner; 3];

/// A blade of the given size. `tints` are the colours of its upper and, if that differs, its lower side.
pub fn blade(form: &LeafForm, rng: &mut LineageRng, [length, width]: [f32; 2], tints: [Option<Vec3>; 2], draft: bool) -> MeshData {
    let teeth = form.teeth.filter(|_| !draft);
    let mut patches = match &form.outline {
        LeafOutline::Curve { power, base, gain, .. } => {
            let half = |t: f32| (t.clamp(0.0, 1.0) * PI).sin().max(0.0).powf(*power) * (base + gain * t);
            let most = (1..64).map(|i| half(i as f32 / 64.0)).fold(1e-3, f32::max);
            vec![simple(|t| Vec3::new(t, t, if t <= 0.0 || t >= 1.0 { 0.0 } else { half(t) / most }), teeth, draft)]
        }
        LeafOutline::Rows { rows } => {
            let pts: Vec<Vec3> = rows.iter().copied().map(Vec3::from_array).collect();
            let last = pts.len() - 1;
            let edge = |t: f32| {
                let u = t.clamp(0.0, 1.0) * last as f32;
                let i = (u as usize).min(last - 1);
                sylva_core::curve_at(&pts, i, u - i as f32).0
            };
            vec![simple(edge, teeth, draft)]
        }
        LeafOutline::Lobes { lobes, web } => palmate(lobes, *web, teeth, draft),
    };
    let (lo, hi) = patches.iter().flatten().flatten().fold((0.0f32, 0.0f32), |(l, h), c| (l.min(c.at.x), h.max(c.at.x)));
    let across = width / length / (hi - lo).max(1e-3);
    for c in patches.iter_mut().flatten().flatten() {
        c.at.x *= across;
        c.off *= across;
    }

    let fold = rng.range(form.fold[0], form.fold[1]);
    let sag = rng.range(form.sag[0], form.sag[1]);
    let (wave, swing) = (rng.range(0.0, 0.012), rng.range(-0.06, 0.06));
    let place = |c: &Corner| {
        // Sideways swing, sinking tip, raised halves, and a slight wave along the edge.
        let far = c.at.length_squared();
        let y = c.off * fold - far * sag + wave * (c.off * 30.0).min(1.0) * (c.at.y * 14.0 + c.at.x * 9.0).sin();
        Vec3::new(c.at.x + swing * c.at.y * c.at.y, y, c.at.y) * length
    };
    let mut m = MeshData::default();
    for (lower, tint) in tints.into_iter().enumerate().filter_map(|(i, t)| Some((i == 1, t?))) {
        for cuts in &patches {
            let (v0, i0) = (m.positions.len(), m.indices.len());
            let mut rows: Vec<[u32; 3]> = Vec::with_capacity(cuts.len());
            for cut in cuts {
                let pointed = cut[0].at == cut[2].at;
                let mut ids = [m.positions.len() as u32; 3];
                for (k, c) in cut.iter().enumerate().skip(usize::from(pointed) * 2) {
                    let mut p = place(c);
                    let mut uv = c.uv;
                    if lower && c.off == 0.0 {
                        uv.x += 0.0005;
                        if !pointed {
                            p.y -= length * THICKNESS;
                        }
                    }
                    if !pointed {
                        ids[k] = m.positions.len() as u32;
                    }
                    m.positions.push(p);
                    m.normals.push(Vec3::ZERO);
                    m.uvs.push(uv.clamp(Vec2::splat(0.01), Vec2::splat(0.99)));
                    m.colors.push(tint * (0.92 + 0.12 * c.at.y.clamp(0.0, 1.0)));
                    m.wind_weights.push(0.74 + 0.26 * c.at.y.clamp(0.0, 1.0));
                    m.mat_ids.push(1);
                }
                rows.push(ids);
            }
            for w in rows.windows(2) {
                for k in 0..2 {
                    let (a, b, c, d) = (w[0][k], w[1][k], w[0][k + 1], w[1][k + 1]);
                    for t in [[a, b, c], [b, d, c]] {
                        if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
                            m.indices.extend(if lower { [t[0], t[2], t[1]] } else { t });
                        }
                    }
                }
            }
            smooth_normals(&mut m, v0, i0);
        }
    }
    m
}

/// Stations from foot to tip of an edge: place, how far a tooth is pushed forward there, and how deep its notch is.
fn stations(teeth: Option<LeafTeeth>, count: u32, plain: usize) -> Vec<[f32; 3]> {
    let Some(teeth) = teeth else {
        return (0..=plain).map(|i| [i as f32 / plain as f32, 0.0, 0.0]).collect();
    };
    let mut out = Vec::new();
    let one = 1.0 / count as f32;
    for i in 0..count {
        let (from, push) = (i as f32 * one, teeth.lean * 0.20 * one);
        out.push([from, 0.0, teeth.depth]);
        if teeth.double {
            out.push([from + 0.34 * one, push * 0.4, teeth.depth * 0.3]);
            out.push([from + 0.44 * one, 0.0, teeth.depth * 0.8]);
        }
        out.push([from + 0.80 * one, push, 0.0]);
    }
    out.push([1.0, 0.0, 0.0]);
    out
}

/// A blade with one midrib. `edge` gives [along the midrib, along the edge, half width] from foot to tip.
fn simple(edge: impl Fn(f32) -> Vec3, teeth: Option<LeafTeeth>, draft: bool) -> Vec<Cut> {
    let count = teeth.map_or(0, |t| t.count.max(1));
    stations(teeth, count, if draft { 5 } else { 9 }).into_iter().map(|[t, push, notch]| {
        let e = edge(t);
        let half = e.z.max(0.0) * (1.0 - notch * (t * 5.0).min(1.0));
        let mid = Corner { at: Vec2::new(0.0, e.x), off: 0.0, uv: Vec2::new(0.5, e.x) };
        if half < 1e-3 {
            return [mid; 3];
        }
        let side = |s: f32| Corner { at: Vec2::new(s * half, e.y + push), off: half, uv: Vec2::new(0.5 + 0.5 * s, e.y + push) };
        [side(-1.0), mid, side(1.0)]
    }).collect()
}

/// Lobes round one point. Neighbours share the bottom of the notch between them, so the blade is one sheet.
fn palmate(lobes: &[[f32; 3]], web: f32, teeth: Option<LeafTeeth>, draft: bool) -> Vec<Vec<Cut>> {
    let n = lobes.len();
    let angle = |i: usize| lobes[i][0].to_radians();
    let toward = |a: f32| Vec2::new(a.sin(), a.cos());
    // The notch on the left of lobe `i`; the outermost two edges turn back toward the stalk.
    let notch = |i: usize| {
        if i == 0 {
            return toward(angle(0) - 0.35) * (lobes[0][1] * web * 0.7);
        }
        if i == n {
            return toward(angle(n - 1) + 0.35) * (lobes[n - 1][1] * web * 0.7);
        }
        toward((angle(i - 1) + angle(i)) * 0.5) * (web * 0.5 * (lobes[i - 1][1] + lobes[i][1]))
    };
    (0..n).map(|i| {
        let [_, long, wide] = lobes[i];
        let dir = toward(angle(i));
        let right = Vec2::new(dir.y, -dir.x);
        let vein = PALMATE.into_iter().min_by(|a, b| (a - angle(i)).abs().total_cmp(&(b - angle(i)).abs())).unwrap_or(0.0);
        let corner = |along: f32, side: f32| {
            let on_map = toward(vein) * along + Vec2::new(vein.cos(), -vein.sin()) * side;
            Corner { at: dir * along + right * side, off: side.abs(), uv: Vec2::new(0.5, 0.08) + on_map * 0.46 }
        };
        let split = |p: Vec2| (p.dot(dir), p.dot(right).abs());
        let ((left_at, left_off), (right_at, right_off)) = (split(notch(i)), split(notch(i + 1)));
        let from = 0.5 * (left_at + right_at);
        // Widest a little way out from the notch, then a long drawn-out point.
        let half = |s: f32, start: f32| {
            if s < 0.24 {
                let x = s / 0.24;
                start + (wide * 0.5 - start) * x * (2.0 - x)
            } else {
                wide * 0.5 * (1.0 - ((s - 0.24) / 0.76).powf(1.15)).max(0.0).powf(1.2)
            }
        };
        let count = teeth.map_or(0, |t| ((t.count as f32 * long).round() as u32).max(2));
        let mut cuts = vec![[corner(0.0, 0.0); 3]];
        for [s, push, deep] in stations(teeth, count, if draft { 3 } else { 6 }) {
            let mid = corner(from + (long - from) * s, 0.0);
            if s >= 1.0 {
                cuts.push([mid; 3]);
                break;
            }
            let keep = 1.0 - deep * (s * 6.0).min(1.0);
            let edge = |at: f32, start: f32| (at + (long - at) * (s + push), half(s, start) * keep);
            let ((la, lo), (ra, ro)) = (edge(left_at, left_off), edge(right_at, right_off));
            cuts.push([corner(la, -lo), mid, corner(ra, ro)]);
        }
        cuts
    }).collect()
}

/// Rotation of a blade that points along `dir` with its upper side toward `face`.
pub fn facing(dir: Vec3, face: Vec3) -> glam::Quat {
    let y = (face - dir * face.dot(dir)).normalize_or(dir.any_orthonormal_vector());
    glam::Quat::from_mat3(&glam::Mat3::from_cols(y.cross(dir), y, dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blades_have_their_size_and_face_up() {
        let teeth = Some(LeafTeeth { count: 5, depth: 0.2, lean: 0.6, double: true });
        let simple = LeafForm { teeth, ..Default::default() };
        let lobes = vec![[-78.0, 0.6, 0.24], [-39.0, 0.86, 0.3], [0.0, 1.0, 0.3], [39.0, 0.86, 0.3], [78.0, 0.6, 0.24]];
        let palm = LeafForm { outline: LeafOutline::Lobes { lobes, web: 0.35 }, teeth, ..Default::default() };
        for form in [simple, palm] {
            let m = blade(&form, &mut LineageRng::new(3), [0.08, 0.06], [Some(Vec3::ONE), None], false);
            let (lo, hi) = m.positions.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
            assert!((hi.x - lo.x - 0.06).abs() < 0.008 && (hi.z - 0.08).abs() < 0.004, "{lo} {hi}");
            for t in m.indices.as_chunks::<3>().0 {
                let [a, b, c] = [0, 1, 2].map(|k| m.positions[t[k] as usize]);
                let up = (b - a).cross(c - a);
                assert!(up.y > 0.0, "{a} {b} {c}");
            }
        }
    }
}
