//! Light stored region by region: each part of a plant's detail level gets its own brightness and its own lean of the
//! surface, so that it answers to the sun as the same part of the real plant does.
//!
//! One correction for a whole level can only get the average right. Seen against the sun, or from the side the crown is
//! thin on, the level is then too bright or too dark, because its cards do not face the way the leaves they stand for do.

use crate::light::{Blocked, Lit, STEP, Stage, luma, shade, sun_dir};
use crate::raster::{GBuffer, GSample, OrthoView};
use glam::{Vec2, Vec3, Vec4};
use rayon::prelude::*;
use std::f32::consts::TAU;
use sylva_core::MeshData;

const TIERS: usize = 4;
const SECTORS: usize = 6;
const REGIONS: usize = TIERS * SECTORS;
/// Directions to look from, as azimuth and elevation in degrees.
const VIEWS: [(f32, f32); 7] = [(10.0, 8.0), (70.0, 20.0), (130.0, 8.0), (190.0, 20.0), (250.0, 8.0), (310.0, 20.0), (40.0, 62.0)];
const SUNS: usize = 6;
/// Regions with fewer texels than this in a view are left out of it.
const FEWEST: f32 = 12.0;

/// Mean light from one region in one look.
#[derive(Clone, Copy, Default)]
pub(crate) struct Glow {
    /// From what can be changed, and from the rest.
    own: f32,
    rest: f32,
    /// How `own` changes as the surface leans along each axis.
    lean: Vec3,
    texels: f32,
}

pub(crate) type Glows = Vec<[Glow; REGIONS]>;

/// The two tiers and the two sectors a point lies between, each with its share.
fn place(stage: &Stage, tall: [f32; 2], p: Vec3) -> [(usize, f32); 4] {
    let h = ((p.y - tall[0]) / (tall[1] - tall[0]).max(1e-3) * TIERS as f32 - 0.5).clamp(0.0, (TIERS - 1) as f32);
    let a = (p.z - stage.center.z).atan2(p.x - stage.center.x).rem_euclid(TAU) / TAU * SECTORS as f32;
    let (t, s) = ((h as usize).min(TIERS - 2), a as usize % SECTORS);
    let (u, v) = (h - t as f32, a.fract());
    let at = |t: usize, s: usize| t * SECTORS + s % SECTORS;
    [(at(t, s), (1.0 - u) * (1.0 - v)), (at(t, s + 1), (1.0 - u) * v), (at(t + 1, s), u * (1.0 - v)), (at(t + 1, s + 1), u * v)]
}

/// Measures every region in every look. `changes` tells which texels can be changed.
pub(crate) fn measure(stage: &Stage, tall: [f32; 2], px: usize, draw: &(dyn Fn(&mut GBuffer) + Sync), blocked: Blocked, changes: &(dyn Fn(&GSample) -> bool + Sync)) -> Glows {
    let seen: Vec<GBuffer> = VIEWS
        .par_iter()
        .map(|&(az, el)| {
            let ((sa, ca), (se, ce)) = (az.to_radians().sin_cos(), el.to_radians().sin_cos());
            let fwd = Vec3::new(ca * ce, se, sa * ce);
            let right = Vec3::Y.cross(fwd).normalize();
            let mut gb = GBuffer::new(px, px, 1, OrthoView { center: stage.center, right, up: fwd.cross(right), fwd, half: Vec2::splat(stage.radius) });
            gb.sky = Some(Vec4::W);
            draw(&mut gb);
            gb
        })
        .collect();
    (0..VIEWS.len() * SUNS)
        .into_par_iter()
        .map(|look| {
            let (gb, sun) = (&seen[look / SUNS], sun_dir(look % SUNS));
            let mut out = [Glow::default(); REGIONS];
            for (i, p) in gb.px.iter().enumerate().filter(|p| p.1.z.is_finite()) {
                let at = |i: usize| ((i as f32 + 0.5) / px as f32 * 2.0 - 1.0) * stage.radius;
                let q = stage.center + gb.view.right * at(i % px) - gb.view.up * at(i / px) + gb.view.fwd * p.z;
                let from = q + p.surface * (STEP * stage.radius * p.surface.dot(sun).signum());
                let arrives = if blocked(from, sun) { 0.0 } else { 1.0 };
                let sent = |normal: Vec3| {
                    let s = shade(&Lit { albedo: p.albedo, normal, ao: p.ao, rough: p.rough, sss: p.sss, foliage: p.foliage, sun: arrives, sky: p.sky }, gb.view.fwd, sun);
                    (luma(s.reflected + s.through), luma(s.shine))
                };
                let (body, shine) = sent(p.normal);
                let mut g = Glow { rest: body + shine, texels: 1.0, ..Default::default() };
                if changes(p) {
                    (g.own, g.rest) = (body, shine);
                    // A card seen from behind shows its normal turned round, and any lean with it.
                    let (e, long) = (if p.turned { -0.25 } else { 0.25 }, p.normal.length());
                    let step = |axis: Vec3| (sent((p.normal + axis * (e * long)).normalize_or(p.normal) * long).0 - body) / 0.25;
                    g.lean = Vec3::new(step(Vec3::X), step(Vec3::Y), step(Vec3::Z));
                }
                for (r, share) in place(stage, tall, q) {
                    let o = &mut out[r];
                    (o.own, o.rest) = (o.own + g.own * share, o.rest + g.rest * share);
                    (o.lean, o.texels) = (o.lean + g.lean * share, o.texels + share);
                }
            }
            for o in &mut out {
                let k = 1.0 / o.texels.max(1e-3);
                (o.own, o.rest, o.lean) = (o.own * k, o.rest * k, o.lean * k);
            }
            out
        })
        .collect()
}

/// Brightness and lean for every region.
pub(crate) struct Fit([(f32, Vec3); REGIONS]);

impl Fit {
    /// What brings `got` closest to `want`, both from [`measure`], in all looks at once. `scale` is how many texels of `want`
    /// one of `got` covers.
    pub fn solve(want: &Glows, got: &Glows, scale: f32) -> Self {
        Self(std::array::from_fn(|r| {
            // Normal equations for (gain - 1, lean). Both are held back, so that they only move for a clear gain.
            let mut a = [[0.0f32; 5]; 4];
            let mut sum = 0.0;
            for (w, g) in want.iter().zip(got).map(|(w, g)| (w[r], g[r])) {
                let seen = w.texels.min(g.texels * scale);
                if seen < FEWEST {
                    continue;
                }
                let aim = (w.own + w.rest).max(1e-5);
                let row = [g.own, g.lean.x, g.lean.y, g.lean.z].map(|v| v / aim);
                let miss = 1.0 - (g.own + g.rest) / aim;
                let k = seen.sqrt();
                sum += k;
                for i in 0..4 {
                    for j in 0..4 {
                        a[i][j] += k * row[i] * row[j];
                    }
                    a[i][4] += k * row[i] * miss;
                }
            }
            if sum <= 0.0 {
                return (1.0, Vec3::ZERO);
            }
            for (i, hold) in [0.01, 0.02, 0.02, 0.02].into_iter().enumerate() {
                a[i][i] += hold * sum;
            }
            let x = eliminate(a);
            ((1.0 + x[0]).clamp(0.6, 1.6), Vec3::new(x[1], x[2], x[3]).clamp_length_max(0.7))
        }))
    }

    /// Changes the corners `which` picks by their material.
    pub fn onto(&self, stage: &Stage, tall: [f32; 2], m: &mut MeshData, which: impl Fn(u8) -> bool) {
        for i in 0..m.positions.len() {
            if !which(m.mat_ids[i]) {
                continue;
            }
            let (mut gain, mut lean) = (0.0, Vec3::ZERO);
            for (r, share) in place(stage, tall, m.positions[i]) {
                gain += self.0[r].0 * share;
                lean += self.0[r].1 * share;
            }
            m.colors[i] = (m.colors[i] * gain).clamp(Vec3::ZERO, Vec3::splat(4.2));
            m.normals[i] = (m.normals[i] + lean).normalize_or(m.normals[i]);
        }
    }
}

/// Four equations, the right-hand side in the last column. They are symmetric with a raised diagonal, so no rows need swapping.
fn eliminate(mut a: [[f32; 5]; 4]) -> [f32; 4] {
    for i in 0..4 {
        for j in i + 1..4 {
            let k = a[j][i] / a[i][i];
            for c in i..5 {
                a[j][c] -= k * a[i][c];
            }
        }
    }
    let mut x = [0.0; 4];
    for i in (0..4).rev() {
        x[i] = (a[i][4] - (i + 1..4).map(|j| a[i][j] * x[j]).sum::<f32>()) / a[i][i];
    }
    x
}

/// How far the whole plant is off in the worst look.
pub(crate) fn worst(want: &Glows, got: &Glows) -> f32 {
    let mean = |g: &[Glow; REGIONS]| g.iter().map(|g| (g.own + g.rest) * g.texels).sum::<f32>() / g.iter().map(|g| g.texels).sum::<f32>().max(1e-3);
    want.iter().zip(got).map(|(w, g)| (mean(g) / mean(w).max(1e-5) - 1.0).abs()).fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_equations_are_solved() {
        let x = eliminate([[4.0, 1.0, 0.0, 0.0, 6.0], [1.0, 3.0, 1.0, 0.0, 10.0], [0.0, 1.0, 5.0, 2.0, 25.0], [0.0, 0.0, 2.0, 6.0, 30.0]]);
        for (got, want) in x.iter().zip([1.0, 2.0, 3.0, 4.0]) {
            assert!((got - want).abs() < 1e-4, "{x:?}");
        }
    }

    #[test]
    fn a_region_that_is_too_dark_is_raised_and_the_others_stay() {
        let glow = |own: f32| Glow { own, rest: 0.1, lean: Vec3::ZERO, texels: 100.0 };
        let want: Glows = vec![[glow(1.0); REGIONS]; 6];
        let mut got = want.clone();
        got.iter_mut().for_each(|g| g[5] = glow(0.8));
        let fit = Fit::solve(&want, &got, 1.0);
        assert!((fit.0[5].0 - 1.25).abs() < 0.03, "{}", fit.0[5].0);
        assert!((fit.0[4].0 - 1.0).abs() < 1e-3);
    }
}
