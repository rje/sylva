//! Collision shapes: capsules along the trunk and the limbs thick enough to stop a person.

use crate::{BranchRole, BranchTable, PlantGraph};
use glam::Vec3;
use serde::Serialize;

/// Thinnest wood that gets a shape, as a radius in metres. A walker pushes thinner limbs aside.
pub const MIN_RADIUS: f32 = 0.04;

/// A capsule from `a` to `b`, in the plant's own space (metres, y up).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Capsule {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub radius: f32,
}

/// Follows every solid limb with as few capsules as keep their surface within a quarter of its radius.
pub fn capsules(graph: &PlantGraph) -> Vec<Capsule> {
    let limbs = graph.limbs.as_ref().map_or(Vec::new(), |l| along(&l.branches));
    if limbs.is_empty() { along(&graph.branches) } else { limbs }
}

fn along(b: &BranchTable) -> Vec<Capsule> {
    let mut out = Vec::new();
    for i in 0..b.len() {
        if b.severed[i] || matches!(b.role[i], BranchRole::Root | BranchRole::Rachis | BranchRole::VineStem | BranchRole::Whip) {
            continue;
        }
        let r = b.point_range[i].start as usize..b.point_range[i].end as usize;
        let (pos, rad) = (&b.pos[r.clone()], &b.radius[r]);
        let thick = rad.iter().take_while(|r| **r >= MIN_RADIUS).count();
        if thick >= 2 {
            follow(&pos[..thick], &rad[..thick], &mut out);
        }
    }
    out
}

fn follow(pos: &[Vec3], rad: &[f32], out: &mut Vec<Capsule>) {
    let last = pos.len() - 1;
    let (a, b) = (pos[0], pos[last]);
    let axis = b - a;
    let radius = rad.iter().sum::<f32>() / rad.len() as f32;
    let off = |i: usize| {
        let t = if axis.length_squared() > 0.0 { ((pos[i] - a).dot(axis) / axis.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
        (pos[i].distance(a + axis * t) + (rad[i] - radius).abs()) / rad[i]
    };
    let worst = (0..=last).max_by(|&i, &j| off(i).total_cmp(&off(j))).unwrap_or(0);
    if last < 2 || off(worst) <= 0.25 {
        out.push(Capsule { a: a.to_array(), b: b.to_array(), radius });
        return;
    }
    // An end is worst when only the thickness is wrong; halving narrows its range.
    let cut = if worst == 0 || worst == last { last / 2 } else { worst };
    follow(&pos[..=cut], &rad[..=cut], out);
    follow(&pos[cut..], &rad[cut..], out);
}
