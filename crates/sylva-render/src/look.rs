//! Where the preview sheets' cameras stand. Everything follows from the plant's shape, so a new species needs nothing here.

use std::collections::{HashMap, HashSet};

use glam::{Mat3, Vec3};
use sylva_core::{BranchId, GeneratedAsset};

use crate::pipeline::{scale_reference, Camera};

const FOV_DEG: f32 = 40.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Wood,
    Leaf,
    /// Flowers, fruit, cones, caps, spines.
    Accent,
}

/// A plant as a cloud of points, thinned out to a few hundred thousand.
pub struct Look {
    points: Vec<(Vec3, Kind)>,
    /// Opposite corners of the box around the person or the rod that shows the scale.
    reference: [Vec3; 2],
    /// Much wider than deep, like a hedge or a vine on a wall: seen from +z, others from +x.
    broad: bool,
    foot: Vec3,
    trunk_radius: f32,
    /// Has a trunk with boughs. Other plants carry only an axis.
    tree: bool,
}

impl Look {
    pub fn new(asset: &GeneratedAsset) -> Self {
        let (org, body) = (asset.organs(), &asset.skeleton_mesh.positions);
        let placed = || (0..org.len()).filter_map(|i| Some((org.matrix(i), asset.prototypes.get(org.proto_id[i].0 as usize)?)));
        let total: usize = placed().map(|(_, p)| p.wood.positions.len() + p.foliage.positions.len() + p.accent.positions.len()).sum();
        let mut points: Vec<_> = body.iter().step_by(body.len() / 50_000 + 1).map(|p| (*p, Kind::Wood)).collect();
        for (at, p) in placed() {
            for (mesh, kind) in [(&p.wood, Kind::Wood), (&p.foliage, Kind::Leaf), (&p.accent, Kind::Accent)] {
                points.extend(mesh.positions.iter().step_by(total / 200_000 + 1).map(|v| (at.transform_point3(*v), kind)));
            }
        }
        let b = &asset.graph.branches;
        let (foot, trunk_radius) = if b.is_empty() { (Vec3::ZERO, 0.0) } else { (b.points(BranchId(0))[0], b.radii(BranchId(0))[0]) };
        let (at, rod, broad) = scale_reference(&asset.graph);
        let (half, tall) = if rod { (0.03, 0.5) } else { (0.3, 1.8) };
        Self {
            points,
            reference: [at - Vec3::new(half, 0.0, half), at + Vec3::new(half, tall, half)],
            broad,
            foot,
            trunk_radius,
            tree: b.len() > 2,
        }
    }

    /// The plant and what stands next to it for scale.
    pub fn all(&self) -> impl Iterator<Item = Vec3> + '_ {
        let r = self.reference;
        let corners = (0..8).map(move |i| Vec3::new(r[i & 1].x, r[i >> 1 & 1].y, r[i >> 2].z));
        self.points.iter().map(|p| p.0).chain(corners)
    }

    /// Lowest and highest corner, height, and half the larger width.
    fn size(&self) -> (Vec3, f32, f32) {
        let (lo, hi) = bounds(self.points.iter().map(|p| p.0));
        let d = (hi - lo).max(Vec3::splat(0.01));
        (lo, d.y, d.x.max(d.z) * 0.5)
    }

    pub fn side(&self) -> Vec3 {
        if self.broad { Vec3::new(-0.35, 0.06, 1.0) } else { Vec3::new(1.0, 0.06, 0.28) }.normalize()
    }

    /// From the sunny corner, and the flatter the plant, the more from above.
    pub fn corner(&self) -> Vec3 {
        let (_, height, wide) = self.size();
        let up = 0.1 + 0.6 * (wide / height - 0.5).clamp(0.0, 1.0);
        if self.broad { Vec3::new(-0.5, up, 1.0) } else { Vec3::new(0.72, up, 0.78) }.normalize()
    }

    /// The foot of the plant, and whether leaves must go for the trunk to show.
    pub fn base(&self) -> (Camera, bool) {
        let (lo, height, wide) = self.size();
        let half = (self.trunk_radius * 3.5).max(wide * 0.2).max(0.4).min(wide * 0.5);
        let ground = lo.y.max(0.0);
        // Some plants have nothing in the middle, like a vine that climbs a wall in two places.
        let aside = |p: &Vec3| (*p - self.foot).with_y(0.0).length();
        let low = self.points.iter().filter(|(p, k)| *k != Kind::Accent && p.y < ground + half).map(|p| p.0);
        let foot = low.min_by(|p, q| aside(p).total_cmp(&aside(q))).filter(|p| aside(p) > half).unwrap_or(self.foot);
        let target = foot.with_y(ground + (half * 0.8).min(height * 0.4));
        let corner = self.corner();
        let toward = corner.with_y(corner.y * 0.5).normalize();
        let dist = half * 3.5;

        let view = facing(toward);
        let inside = |p: Vec3| p.x.abs() < half && p.y.abs() < half && p.z < dist;
        let seen = self.points.iter().map(|(p, k)| (view * (*p - target), *k)).filter(|(p, _)| inside(*p));
        let cell = half / 8.0;
        let nearest = nearest(seen, cell);
        let on_trunk = |(p, k): &&(Vec3, Kind)| *k == Kind::Wood && aside(p) < self.trunk_radius * 2.0;
        let trunk = self.points.iter().filter(on_trunk).map(|(p, _)| view * (*p - target));
        let trunk: HashSet<_> = trunk.filter(|p| inside(*p)).map(|p| square(p, cell)).collect();
        let covered = trunk.iter().filter(|s| nearest.get(*s).is_some_and(|(_, k)| *k == Kind::Leaf)).count();
        (Camera { eye: target + toward * dist, target, fov_y_deg: FOV_DEG }, self.tree && covered * 2 > trunk.len())
    }

    /// The best close-up: flowers and fruit before leaves, leaves before wood, and of bare wood the top.
    pub fn detail(&self) -> Camera {
        let (lo, height, wide) = self.size();
        let half = (wide.min(height) * 0.25).clamp(0.03, 0.45);
        let toward = self.corner();
        let view = facing(toward);
        let nearest = nearest(self.points.iter().map(|(p, k)| (view * *p, *k)), half / 4.0);
        let back = view.transpose();
        let worth = |(p, k): &(Vec3, Kind)| match k {
            Kind::Wood => (((back * *p).y - lo.y) / height).powi(2),
            Kind::Leaf => 2.0,
            Kind::Accent => 6.0,
        };
        // What stands well in front or behind does not count: it would hide the rest or be out of place.
        let score = |(row, col): (i32, i32), z: f32| -> f32 {
            let around = (-4..=4).flat_map(|r| (-4..=4).map(move |c| (row + r, col + c)));
            around.filter_map(|s| nearest.get(&s)).filter(|(p, _)| (p.z - z).abs() < half).map(worth).sum()
        };
        let best = nearest.iter().map(|(s, (p, _))| (score(*s, p.z), *s, *p)).max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let target = back * best.map_or(Vec3::ZERO, |b| b.2);
        Camera { eye: target + toward * half / (FOV_DEG * 0.5).to_radians().tan(), target, fov_y_deg: FOV_DEG }
    }
}

/// The camera in direction `toward` that sees all points, in a square picture with a small margin.
pub fn frame(points: impl Iterator<Item = Vec3>, toward: Vec3) -> Camera {
    let view = facing(toward);
    let seen: Vec<Vec3> = points.map(|p| view * p).collect();
    let (lo, hi) = bounds(seen.iter().copied());
    let mid = (lo + hi) * 0.5;
    let edge = (FOV_DEG * 0.5).to_radians().tan() * 0.9;
    let dist = seen.iter().map(|p| *p - mid).map(|p| p.z + p.x.abs().max(p.y.abs()) / edge).fold(0.1, f32::max);
    let target = view.transpose() * mid;
    Camera { eye: target + toward * dist, target, fov_y_deg: FOV_DEG }
}

/// How many metres a square picture shows at the distance of its target.
pub fn across(cam: &Camera) -> f32 {
    2.0 * cam.eye.distance(cam.target) * (cam.fov_y_deg * 0.5).to_radians().tan()
}

/// Turns the world so that x is right, y up and z towards the viewer.
fn facing(toward: Vec3) -> Mat3 {
    let right = Vec3::Y.cross(toward).normalize();
    Mat3::from_cols(right, toward.cross(right), toward).transpose()
}

fn bounds(points: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    let (lo, hi) = points.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)));
    if lo.is_finite() { (lo, hi) } else { (Vec3::ZERO, Vec3::ZERO) }
}

/// Row and column.
fn square(p: Vec3, cell: f32) -> (i32, i32) {
    ((p.y / cell).floor() as i32, (p.x / cell).floor() as i32)
}

/// The point nearest to the viewer in every square of a grid.
fn nearest(points: impl Iterator<Item = (Vec3, Kind)>, cell: f32) -> HashMap<(i32, i32), (Vec3, Kind)> {
    let mut out: HashMap<_, (Vec3, Kind)> = HashMap::new();
    for (p, k) in points {
        let old = out.entry(square(p, cell)).or_insert((p, k));
        if p.z > old.0.z {
            *old = (p, k);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A trunk of 10 m with a crown of leaves from `from` metres up.
    fn tree(from: f32) -> Look {
        let ring = |r: f32, y: f32, k: Kind| {
            (0..200).map(move |i| i as f32 * 0.0314).map(move |a| (Vec3::new(a.cos() * r, y, a.sin() * r), k))
        };
        let mut points = Vec::new();
        for i in 0..400 {
            let y = i as f32 * 0.025;
            points.extend(ring(0.3, y, Kind::Wood));
            if y >= from {
                points.extend(ring(1.0, y, Kind::Leaf));
            }
        }
        let reference = [Vec3::new(-0.3, 0.0, 2.0), Vec3::new(0.3, 1.8, 2.6)];
        Look { points, reference, broad: false, foot: Vec3::ZERO, trunk_radius: 0.3, tree: true }
    }

    #[test]
    fn frame_holds_everything_and_wastes_nothing() {
        let look = tree(3.0);
        for toward in [look.side(), look.corner()] {
            let cam = frame(look.all(), toward);
            let view = facing(toward);
            let reach = look.all().map(|p| view * (p - cam.eye)).map(|p| p.x.abs().max(p.y.abs()) / (-p.z * 20f32.to_radians().tan()));
            let most = reach.fold(0.0, f32::max);
            assert!((0.89..0.91).contains(&most), "{most}");
        }
    }

    #[test]
    fn leaves_go_only_where_they_cover_the_trunk() {
        assert!(tree(0.0).base().1);
        assert!(!tree(3.0).base().1);
    }

    #[test]
    fn close_up_prefers_flowers() {
        let mut look = tree(3.0);
        let flower = Vec3::new(0.75, 6.0, 0.85);
        look.points.extend((0..500).map(|i| (flower + Vec3::new(0.0, i as f32 * 0.0007, (i % 20) as f32 * 0.015), Kind::Accent)));
        let cam = look.detail();
        assert!(cam.target.distance(flower) < 0.6, "{:?}", cam.target);
    }
}
