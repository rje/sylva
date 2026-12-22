//! How bark is wrapped round a branch.
//!
//! Every trunk, limb and root has one wrap, worked out from its centre line alone. The sculpted forks, the tubes that
//! carry on from them and the lower levels of detail all ask the same wrap, so their bark lines up.

use crate::bark_mesh::{compute_rmf_frames, resample_curve};
use glam::{Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};
use sylva_core::{BranchId, BranchRole, PlantGraph};

/// Width of bark that one repeat of the texture covers, in metres.
const TILE: f32 = 1.0;
/// Bark on thin twigs is not squeezed below this girth, or it would turn to noise.
const LEAST_GIRTH: f32 = 0.10;

pub struct BranchWrap {
    pts: Vec<Vec3>,
    /// Distance along the branch, and the texture's own `v` there.
    along: Vec<f32>,
    v: Vec<f32>,
    /// Texture repeats per metre along the branch at each point.
    rate: Vec<f32>,
    frames: Vec<(Vec3, Vec3, Vec3)>,
    /// Whole repeats of the texture round the branch.
    pub around: f32,
    /// Roots are arches standing on the ground: their bark is measured from the crest down either flank.
    root: bool,
}

/// Bark ridges on a root are spaced as on a stem of this radius.
const ROOT_RIDGE_RADIUS: f32 = 0.5;

/// A place on a branch: angle round it, distance along it, texture `v`.
#[derive(Clone, Copy)]
pub struct Wrapped {
    pub angle: f32,
    pub along: f32,
    pub v: f32,
    pub u: f32,
}

impl BranchWrap {
    pub fn new(graph: &PlantGraph, id: BranchId) -> Self {
        let (mut pts, mut rads, _) = resample_curve(graph.branches.points(id), graph.branches.radii(id), 2);
        // Cut branches repeat their last point.
        let mut keep = vec![true; pts.len()];
        for i in 1..pts.len() {
            keep[i] = pts[i].distance(pts[i - 1]) > 1e-4;
        }
        let mut k = keep.iter();
        pts.retain(|_| *k.next().unwrap());
        let mut k = keep.iter();
        rads.retain(|_| *k.next().unwrap());
        if pts.len() < 2 {
            let p = pts.first().copied().unwrap_or(Vec3::ZERO);
            pts = vec![p, p + Vec3::Y * 0.01];
            rads = vec![0.01; 2];
        }
        let mut along = vec![0.0f32];
        for w in pts.windows(2) {
            along.push(along.last().unwrap() + w[0].distance(w[1]));
        }
        // Girth above any flare at the foot.
        let clear = (along.last().unwrap() * 0.2).min(1.5);
        let r = along.iter().zip(&rads).find(|(s, _)| **s >= clear).map_or(rads[0], |x| *x.1);
        let root = graph.branches.role[id.0 as usize] == BranchRole::Root;
        let around = (TAU * r / TILE).round().max(1.0);
        // Along the branch the texture runs at the same scale as round it.
        let rate: Vec<f32> = rads.iter().map(|r| if root { -1.0 / TILE } else { around / (TAU * r).max(LEAST_GIRTH) }).collect();
        let mut v = vec![0.0f32];
        for i in 1..pts.len() {
            v.push(v[i - 1] + (along[i] - along[i - 1]) * 0.5 * (rate[i] + rate[i - 1]));
        }
        let up = graph.branches.up_hints(id).first().copied().unwrap_or(Vec3::Z);
        let frames = compute_rmf_frames(&pts, up);
        Self { pts, along, v, rate, frames, around, root }
    }

    pub fn is_root(&self) -> bool {
        self.root
    }

    /// Nearest place on the centre line: segment, and how far along it. The ends run on past 0 and 1.
    fn nearest(&self, p: Vec3) -> (usize, f32) {
        let last = self.pts.len() - 2;
        let mut best = (0, 0.0, f32::MAX);
        for i in 0..=last {
            let (a, ab) = (self.pts[i], self.pts[i + 1] - self.pts[i]);
            let free = (p - a).dot(ab) / ab.length_squared();
            let t = free.clamp(0.0, 1.0);
            let d = p.distance_squared(a + ab * t);
            if d < best.2 {
                let ends = (i == 0 && free < 0.0) || (i == last && free > 1.0);
                best = (i, if ends { free } else { t }, d);
            }
        }
        (best.0, best.1)
    }

    fn at(&self, i: usize, t: f32) -> (f32, f32) {
        let ds = self.along[i + 1] - self.along[i];
        let v = if t < 0.0 {
            self.v[i] + t * ds * self.rate[i]
        } else if t > 1.0 {
            self.v[i + 1] + (t - 1.0) * ds * self.rate[i + 1]
        } else {
            self.v[i] + (self.v[i + 1] - self.v[i]) * t
        };
        (self.along[i] + ds * t, v)
    }

    /// Where a point on the bark lies.
    pub fn project(&self, p: Vec3) -> Wrapped {
        let (i, t) = self.nearest(p);
        let q = self.pts[i].lerp(self.pts[i + 1], t);
        let u = t.clamp(0.0, 1.0);
        let r = self.frames[i].1.lerp(self.frames[i + 1].1, u);
        let s = self.frames[i].2.lerp(self.frames[i + 1].2, u);
        let (along, v) = self.at(i, t);
        let (x, y) = ((p - q).dot(s), (p - q).dot(r));
        if self.root {
            // Over the top as on a cylinder, then straight down the flank.
            let arc = if y > 0.0 { x.atan2(y) * x.hypot(y) } else { x.signum() * (FRAC_PI_2 * x.abs() - y) };
            return Wrapped { angle: arc / ROOT_RIDGE_RADIUS, along, v, u: -arc / TILE };
        }
        let angle = x.atan2(y).rem_euclid(TAU);
        Wrapped { angle, along, v, u: angle / TAU * self.around }
    }

    /// The two directions across the branch at a ring centred on `p` with direction `tan`, and the ring's place.
    pub fn ring(&self, p: Vec3, tan: Vec3) -> (Vec3, Vec3, Wrapped) {
        let (i, t) = self.nearest(p);
        let r = self.frames[i].1.lerp(self.frames[i + 1].1, t.clamp(0.0, 1.0));
        let r = (r - tan * r.dot(tan)).normalize_or(tan.any_orthonormal_vector());
        let (along, v) = self.at(i, t);
        (r, tan.cross(r), Wrapped { angle: 0.0, along, v, u: 0.0 })
    }

    /// Texture coordinate of a tube's vertex `p`, a fraction `turn` of the way round its ring.
    pub fn ring_uv(&self, ring: Wrapped, turn: f32, p: Vec3) -> Vec2 {
        let u = if self.root { self.project(p).u } else { turn * self.around };
        Vec2::new(u, ring.v)
    }
}
