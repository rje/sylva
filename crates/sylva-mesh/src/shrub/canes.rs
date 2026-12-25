//! Canes that arch from one root or trail over the ground, and carpets of small stems.

use super::{Bark, Path, Shoot, around, settle};
use crate::parts::{seat, shell};
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use sylva_core::{LineageRng, MeshData, ShrubParams};

pub(super) struct Cane {
    pub path: Path,
    /// A rod that branched off another cane.
    pub rod: bool,
}

impl Cane {
    pub fn points(&self) -> Vec<Vec3> {
        self.path.iter().map(|p| p.0).collect()
    }
}

/// Small stems side by side, lower toward the rim of the patch.
pub(super) fn patch(form: &ShrubParams, radius: f32, size: f32, rng: &mut LineageRng) -> Vec<Shoot> {
    let mut shoots: Vec<Shoot> = Vec::new();
    let space = form.spacing;
    let (p1, p2) = (rng.range(0.0, TAU), rng.range(0.0, TAU));
    for _ in 0..(PI * radius * radius / (space * space) * 6.0) as usize {
        let (a, q) = (rng.range(0.0, TAU), rng.next_f32().sqrt());
        // The edge of a patch runs in and out.
        let edge = radius * (0.84 + 0.10 * (a * 3.0 + p1).sin() + 0.06 * (a * 5.0 + p2).sin());
        let at = Vec3::new(a.cos(), 0.0, a.sin()) * (edge * q) + Vec3::Y * (form.shoot_radius * 0.5);
        if shoots.iter().any(|s| s.at.distance_squared(at) < space * space) {
            continue;
        }
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let dir = Vec3::Y + out * (0.65 * q * q * (1.0 - form.upright)) + rng.unit_vec3() * (0.35 * (1.0 - form.upright));
        let share = size * (1.0 - 0.40 * q.powi(3)) * rng.range(1.0 - 0.45 * form.uneven, 1.0);
        shoots.push(Shoot { at, dir: dir.normalize_or(Vec3::Y), special: false, size: share });
    }
    shoots
}

/// Angle from upright and heading of a cane as it goes, made into points one unit apart in all.
#[allow(clippy::too_many_arguments)]
fn curve(from: Vec3, lean: f32, bend: f32, late: f32, head: f32, wander: f32, steps: usize, rng: &mut LineageRng) -> Vec<Vec3> {
    let (w1, w2, p1, p2) = (rng.range(3.0, 7.0), rng.range(4.0, 9.0), rng.range(0.0, TAU), rng.range(0.0, TAU));
    let mut p = from;
    let mut pts = vec![p];
    for i in 0..steps {
        let t = (i as f32 + 0.5) / steps as f32;
        let a = lean + bend * t.powf(late) + wander * 0.28 * (t * w1 + p1).sin();
        let h = head + wander * 0.45 * (t * w2 + p2).sin();
        p += Vec3::new(a.sin() * h.cos(), a.cos(), a.sin() * h.sin()) / steps as f32;
        pts.push(p);
    }
    pts
}

/// The canes of one plant, `height` tall and `radius` wide. `reach` is what shoots add at their ends.
#[allow(clippy::too_many_arguments)]
pub(super) fn canes(form: &ShrubParams, height: f32, radius: f32, reach: f32, thick: f32, draft: bool, count: usize, rng: &mut LineageRng) -> Vec<Cane> {
    let c = &form.canes;
    let steps = if draft { 10 } else { 26 };
    let mut out: Vec<Cane> = Vec::new();
    let spin = rng.range(0.0, TAU);
    if c.trail {
        for k in 0..count {
            let head = spin + (k as f32 + rng.range(-0.3, 0.3)) * TAU / count as f32;
            let long = (radius - reach * 0.5).max(radius * 0.4) * rng.range(1.0 - 0.4 * form.uneven, 1.12);
            trail(&mut out, Vec3::ZERO, head, long, thick, c.rods, c.wander, c.taper, rng);
        }
        return out;
    }
    let top = (height - reach).max(height * 0.35);
    let mut far = 0.0f32;
    for k in 0..count {
        let head = spin + k as f32 * super::GOLDEN + rng.range(-0.3, 0.3);
        // Canes in the middle stand upright, those outside lean.
        let q = ((k as f32 + 0.5) / count as f32).sqrt();
        let pick = |r: [f32; 2], u: f32| (r[0] + (r[1] - r[0]) * u).to_radians();
        let lean = pick(c.lean, (q + rng.range(-0.15, 0.15)).clamp(0.0, 1.0));
        let bend = pick(c.bend, (q * 0.6 + rng.range(0.0, 0.4)).clamp(0.0, 1.0));
        let pts = curve(Vec3::ZERO, lean, bend, c.late, head, c.wander, steps, rng);
        let high = pts.iter().map(|p| p.y).fold(0.0, f32::max).max(0.15);
        let goal = top * if k == 0 { 1.0 } else { rng.range(c.shortest, 1.0) };
        let foot = Vec3::new(head.cos(), 0.0, head.sin()) * (form.base * q * rng.range(0.6, 1.1));
        let long = goal / high;
        let r = thick * rng.range(0.65, 1.0);
        // On below the ground the way it leaves it.
        let root = (pts[1] - pts[0]).normalize_or(Vec3::Y);
        let mut path = vec![(foot - root * (0.05 / root.y.max(0.4)), r * 1.15)];
        for (i, p) in pts.iter().enumerate() {
            let t = i as f32 / steps as f32;
            path.push((*p * long + foot, r * (1.0 - (1.0 - c.taper) * t)));
        }
        let mut limbs = vec![(path, 0u32)];
        let mut next = 0;
        while next < limbs.len() {
            let (path, order) = limbs[next].clone();
            next += 1;
            if order < c.rod_orders {
                let n = if order == 0 { c.rods } else { c.rods.div_ceil(2) };
                let pts: Vec<Vec3> = path[1..].iter().map(|p| p.0).collect();
                let len: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
                for i in 0..n {
                    let t = 0.08 + 0.72 * (i as f32 + rng.next_f32()) / n as f32;
                    let (at, d) = seat(&pts, t);
                    let open = (c.rod_angle * rng.range(0.7, 1.3)).to_radians();
                    let away = around(d, i as f32 * super::GOLDEN + rng.range(-0.4, 0.4)) + Vec3::Y * 0.5 + at.with_y(0.0).normalize_or_zero() * 0.4;
                    let away = (away - d * away.dot(d)).normalize_or(d.any_orthonormal_vector());
                    let dir = d * open.cos() + away * open.sin();
                    let long = len * (1.0 - t * 0.75) * rng.range(0.55, 0.95);
                    let lean = dir.y.clamp(-1.0, 1.0).acos();
                    let bend = pick(c.bend, rng.next_f32()) * 0.7;
                    let own = curve(Vec3::ZERO, lean, bend, c.late, dir.z.atan2(dir.x), c.wander * 0.7, steps * 2 / 3, rng);
                    let r = path[1 + ((t * steps as f32) as usize).min(pts.len() - 1)].1 * 0.62;
                    let last = own.len() - 1;
                    let long = long.min(rng.range(0.86, 1.0) * (top - at.y).max(0.2) / own.iter().map(|p| p.y).fold(0.05, f32::max));
                    let rod = own.iter().enumerate().map(|(i, p)| (at + *p * long, r * (1.0 - (1.0 - c.taper) * i as f32 / last as f32))).collect();
                    limbs.push((rod, order + 1));
                }
            }
            far = path.iter().map(|p| p.0.with_y(0.0).length()).fold(far, f32::max);
            out.push(Cane { path, rod: order > 0 });
        }
    }
    // Bends decide the shape, the recipe the width.
    let edge = (radius - reach * 0.6).max(radius * 0.4);
    let asked = edge / far.max(0.01);
    let wide = asked.clamp(0.45, 2.2);
    // Squeezed further, all canes would stand like a sheaf. Then only the far ends of the longest come in.
    let pull = |r: f32| {
        let free = 0.6 * edge;
        if asked >= 0.45 || r <= free { 1.0 } else { (free + (edge - free) * (1.0 - (-(r - free) / (edge - free)).exp())) / r }
    };
    for cane in &mut out {
        let (mut risen, mut ground) = (cane.rod, None);
        for (i, (p, r)) in cane.path.iter_mut().enumerate() {
            let wide = wide * pull(p.with_y(0.0).length() * wide);
            p.x *= wide;
            p.z *= wide;
            // What comes down to the ground lies on it. A thick cane is still lower than its own width just above its foot.
            risen |= p.y > *r;
            if ground.is_some() || (risen && p.y < *r) {
                p.y = *r;
                ground = ground.or(Some(i));
            }
        }
        // One that comes down past the upright would turn back under itself: it ends where it stops getting on.
        let path = &mut cane.path;
        let lying = ground.map_or(path.len(), |i| i.max(2));
        let long: f32 = path.windows(2).map(|w| w[0].0.distance(w[1].0)).sum::<f32>() / path.len() as f32;
        let stop = (lying + 1..path.len()).find(|&i| {
            let (step, before) = (path[i].0 - path[i - 1].0, path[i - 1].0 - path[i - 2].0);
            step.length() < long * 0.35 || step.dot(before.with_y(0.0)) <= 0.0
        });
        path.truncate(stop.unwrap_or(path.len()));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn trail(out: &mut Vec<Cane>, from: Vec3, mut head: f32, long: f32, thick: f32, rods: u32, wander: f32, taper: f32, rng: &mut LineageRng) {
    let step = 0.05f32.max(long / 40.0);
    let n = ((long / step) as usize).max(4);
    let rod = from != Vec3::ZERO;
    // Stems from one root start side by side.
    let beside = Vec3::new(head.cos(), 0.0, head.sin()) * (thick * 0.4);
    let mut path = if rod { Vec::new() } else { vec![(from + beside - Vec3::Y * 0.04, thick)] };
    let (mut p, home, phase) = (from, head, rng.range(0.0, TAU));
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let r = thick * (1.0 - (1.0 - taper) * t);
        let lift = (t * 9.0 + phase).sin().max(0.0) * thick * 1.5;
        p.y = r + lift * (t * 6.0).min(1.0) + if rod { 0.0 } else { thick * 3.0 * (1.0 - t * 5.0).max(0.0) };
        path.push((p, r));
        head += rng.normal_approx() * 0.35 * wander - (head - home) * 0.12;
        p += Vec3::new(head.cos(), 0.0, head.sin()) * step;
    }
    for i in 0..rods {
        let t = 0.15 + 0.55 * (i as f32 + rng.next_f32()) / rods as f32;
        let k = ((t * n as f32) as usize).min(path.len() - 2);
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let (at, r) = path[k + 1];
        trail(out, at, home + side * rng.range(0.6, 1.1), long * (1.0 - t) * rng.range(0.7, 1.0), r * 0.8, 0, wander, taper, rng);
    }
    out.push(Cane { path, rod });
}

/// Shoots along the canes, those at the ends going on in the cane's own direction.
pub(super) fn dress(form: &ShrubParams, canes: &[Cane], tips: bool, per_node: u32, rng: &mut LineageRng) -> Vec<Shoot> {
    let c = &form.canes;
    let mut shoots = Vec::new();
    if form.spacing <= 0.0 {
        return shoots;
    }
    for cane in canes {
        let pts = cane.points();
        let long: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
        let bare = if cane.rod { c.bare * 0.5 } else { c.bare };
        let n = (long * (1.0 - bare) / form.spacing).round() as usize;
        let spin = rng.range(0.0, TAU);
        for i in 0..n {
            let t = bare + (1.0 - bare) * (i as f32 + rng.range(0.2, 0.8)) / n as f32;
            let (at, d) = seat(&pts, t);
            for j in 0..per_node.clamp(1, 2) {
                let step = if per_node == 2 { PI * 0.5 } else { super::GOLDEN };
                let ring = around(d, spin + i as f32 * step + j as f32 * PI + rng.range(-0.3, 0.3));
                // Shoots turn up to the light, most from the upper side of an arch.
                let ring = ring + Vec3::Y * (1.6 * form.upright);
                let ring = (ring - d * ring.dot(d)).normalize_or(d.any_orthonormal_vector());
                let open = (c.shoot_angle * rng.range(0.75, 1.25)).to_radians();
                let dir = d * open.cos() + ring * open.sin();
                let dir = if at.y < 0.12 { dir.with_y(dir.y.abs().max(0.25)) } else { dir };
                let grow = 1.0 - 0.35 * (t - bare) / (1.0 - bare) * f32::from(u8::from(!c.trail));
                shoots.push(Shoot { at, dir: dir.normalize_or(Vec3::Y), special: true, size: grow * rng.range(0.85, 1.05) });
            }
        }
        if tips {
            let (at, d) = seat(&pts, 1.0);
            shoots.push(Shoot { at, dir: if d.y < -0.2 { (d + Vec3::Y * 0.5).normalize_or(Vec3::Y) } else { d }, special: true, size: 0.8 });
        }
    }
    shoots
}

impl Bark {
    /// Hooked prickles, or straight spines, all round a cane.
    pub(super) fn prickles(&self, m: &mut MeshData, path: &Path, long: f32, gap: f32, color: Vec3, rng: &mut LineageRng) {
        let pts: Vec<Vec3> = path.iter().map(|p| p.0).collect();
        let run: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
        let n = if self.draft { 0 } else { (run / gap) as usize };
        for i in 0..n {
            let t = 0.04 + 0.92 * (i as f32 + rng.next_f32()) / n as f32;
            let (at, d) = seat(&pts, t);
            let r = path[((t * (path.len() - 1) as f32) as usize).min(path.len() - 1)].1;
            let out = around(d, i as f32 * super::GOLDEN + rng.range(-0.3, 0.3));
            let size = long * rng.range(0.65, 1.1);
            let foot = at + out * (r * 0.45);
            // Broad at the foot, its point turned back down the cane.
            let hook = [foot, foot + out * (size * 0.55) - d * (size * 0.08), foot + out * (size * 0.9) - d * (size * 0.42)];
            let wide = [size * 0.20, size * 0.09, 0.0];
            let point = |i: usize, k: usize| {
                let a = k as f32 * TAU / 4.0;
                hook[i] + (d * (a.cos() * 1.5) + d.cross(out) * a.sin()) * wide[i]
            };
            shell(m, 2, 4, [hook[0] - out * (r * 0.2), hook[2]], 0, point, |_, _| color, |i, k| Vec2::new(k as f32 * 0.02, i as f32 * 0.02), |_| 0.1);
        }
    }

    /// A flat stem that turns about its own length like a screw, on a path from `smooth`.
    pub(super) fn ribbon(&self, m: &mut MeshData, path: &Path, flat: f32, turns: f32, rng: &mut LineageRng) {
        let pts: Vec<Vec3> = path.iter().map(|p| p.0).collect();
        let long: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
        let n = pts.len() - 1;
        let frames = crate::bark_mesh::compute_rmf_frames(&pts, Vec3::Z);
        let sides = if self.draft { 6 } else { 14 };
        let phase = rng.range(0.0, TAU);
        let point = |i: usize, k: usize| {
            let run = long * i as f32 / n as f32;
            let turn = phase + run * turns * TAU;
            let a = k as f32 / sides as f32 * TAU;
            let (r, (_, u, v)) = (path[i].1, frames[i]);
            let (ca, sa) = (a.cos(), a.sin() / flat);
            let (x, y) = (ca * turn.cos() - sa * turn.sin(), ca * turn.sin() + sa * turn.cos());
            pts[i] + (u * x + v * y) * (r * (1.0 + 0.07 * (run * 23.0 + a).sin()))
        };
        let mut loops: Vec<Vec3> = (0..=n).flat_map(|i| (0..sides).map(move |k| (i, k))).map(|(i, k)| point(i, k)).collect();
        settle(&mut loops, &pts, [pts[0], pts[n]]);
        let old = self.old;
        let shade = |i: usize, k: usize| old * (0.86 + 0.2 * ((i as f32 * 0.7 + k as f32 * 1.3).sin() * 0.5 + 0.5));
        let ends = [pts[0], pts[n]];
        shell(m, n + 1, sides, ends, 0, |i, k| loops[i * sides + k], shade, |i, k| Vec2::new(k as f32 / sides as f32, long * i as f32 / n as f32 * 1.5), |_| 0.05);
    }
}

/// The same path with points close enough together for a stem that turns like a screw.
pub(super) fn smooth(path: &Path) -> Path {
    let coarse: Vec<Vec3> = path.iter().map(|p| p.0).collect();
    let long: f32 = coarse.windows(2).map(|w| w[0].distance(w[1])).sum();
    let step = (path[0].1 * 0.9).max(0.02).max(long / 400.0);
    let mut fine = Path::new();
    for (i, w) in path.windows(2).enumerate() {
        let n = ((w[0].0.distance(w[1].0) / step).round() as usize).max(1);
        fine.extend((0..n).map(|k| {
            let t = k as f32 / n as f32;
            (sylva_core::curve_at(&coarse, i, t).0, w[0].1 + (w[1].1 - w[0].1) * t)
        }));
    }
    fine.extend(path.last());
    fine
}

/// Pale rings where scale leaves fell from a cane.
pub(super) fn rings(m: &mut MeshData, path: &Path, gap: f32, rng: &mut LineageRng) {
    let pts: Vec<Vec3> = path.iter().map(|p| p.0).collect();
    let long: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut run = gap * rng.range(0.5, 1.5);
    while run < long * 0.96 {
        let t = run / long;
        let (at, d) = seat(&pts, t);
        let r = path[((t * (path.len() - 1) as f32) as usize).min(path.len() - 1)].1 * 1.02;
        let point = |i: usize, k: usize| at + d * [-0.0022, 0.0, 0.0022][i] + around(d, k as f32 * TAU / 9.0) * (r * [0.98, 1.10, 0.98][i]);
        shell(m, 3, 9, [at - d * 0.0022, at + d * 0.0022], 0, point, |_, _| Vec3::new(0.34, 0.29, 0.24), |i, k| Vec2::new(k as f32 * 0.1, i as f32 * 0.02), |_| 0.05);
        run += gap * rng.range(0.85, 1.2);
    }
}

/// Cords that hang from a cane, some of them down to the ground.
pub(super) fn roots(m: &mut MeshData, path: &Path, [longest, per_metre]: [f32; 2], rng: &mut LineageRng) {
    let pts: Vec<Vec3> = path.iter().map(|p| p.0).collect();
    let long: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    for _ in 0..(long * per_metre).round() as usize {
        let (at, d) = seat(&pts, rng.range(0.15, 0.95));
        let out = (d.cross(Vec3::Y) * rng.signed() - Vec3::Y * 0.3).normalize_or(-Vec3::Y);
        let drop = (longest * rng.range(0.3, 1.0)).min(at.y);
        let end = at + out.with_y(0.0) * rng.range(0.03, 0.12) + Vec3::new(rng.signed(), 0.0, rng.signed()) * 0.05 - Vec3::Y * drop;
        let line = super::bow(at, out, end, -Vec3::Y, 8);
        let r = rng.range(0.0022, 0.0042);
        let tone = Vec3::new(0.17, 0.105, 0.06) * rng.range(0.8, 1.2);
        crate::families::add_tube(m, &line, &[r, r, r, r, r, r, r, r * 0.9, r * 0.5], tone, tone * 1.2, 5, 0, true);
    }
}
