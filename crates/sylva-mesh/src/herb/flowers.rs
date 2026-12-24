//! What herbs carry at the end of a stem: heads with rays, spikes of whorled flowers and ears of spikelets.

use super::{GOLDEN, Look, Meshes, Spire, profile, sheet, smooth};
use crate::parts::{along, arch};
use glam::{Mat3, Quat, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use sylva_core::{HerbEar, HerbHead, HerbSpike, HerbStage, LineageRng, MeshData};

/// Width of a ray from foot to tip.
const RAY: [(f32, f32); 6] = [(0.0, 0.42), (0.15, 0.70), (0.42, 1.0), (0.70, 0.86), (0.88, 0.46), (1.0, 0.0)];
/// A bract: broad below, drawn out into a long point.
const BRACT: [(f32, f32); 6] = [(0.0, 0.80), (0.18, 1.0), (0.40, 0.86), (0.60, 0.42), (0.80, 0.15), (1.0, 0.0)];
const LOBE: [(f32, f32); 4] = [(0.0, 0.45), (0.4, 0.95), (0.7, 1.0), (1.0, 0.35)];

/// A petal or bract that leaves `foot` toward +Z of its `frame`, its upper side toward +Y.
struct Petal<'a> {
    foot: Vec3,
    frame: Quat,
    /// Angle above the frame's horizon at the foot, and how far it turns down toward the tip.
    rise: f32,
    bend: f32,
    long: f32,
    wide: f32,
    shape: &'a [(f32, f32)],
    /// How far the margins are raised, as a share of the half width.
    hollow: f32,
    /// Depth of two lengthwise furrows that fade toward the tip, as a share of the half width.
    crease: f32,
    twist: f32,
    /// Points along and across.
    grid: [usize; 2],
    mat: u8,
}

impl Petal<'_> {
    /// `color` takes the position along the petal (0 to 1) and across it (-1 to 1).
    fn build(&self, m: &mut MeshData, color: impl Fn(f32, f32) -> Vec3, wind: f32) {
        let [rows, cols] = self.grid;
        let mid = arch(self.rise, self.bend, 1.0, self.long, rows - 1);
        let facing = self.frame * along(&mid, 0.5).1.cross(Vec3::X);
        let place = |i: usize, j: usize| (i as f32 / (rows - 1) as f32, 2.0 * j as f32 / (cols - 1) as f32 - 1.0);
        let point = |i: usize, j: usize| {
            let (t, x) = place(i, j);
            let (p, d) = along(&mid, t);
            let roll = Quat::from_axis_angle(d, self.twist * t);
            let width = profile(self.shape, t);
            let lift = self.hollow * x * x + self.crease * (3.0 * PI * x).cos() * (1.0 - t);
            let across = roll * Vec3::X * x + roll * d.cross(Vec3::X) * lift;
            (self.foot + self.frame * (p + across * (0.5 * self.wide * width)), Vec2::new(0.5 + 0.48 * x * width, t))
        };
        let shade = |i: usize, j: usize| {
            let (t, x) = place(i, j);
            color(t, x)
        };
        sheet(m, rows, cols, facing, self.mat, point, shade, |_| wind);
    }
}

/// A head that faces +Y, its neck at the origin.
pub(super) fn head(look: &Look, h: &HerbHead, neck: f32, rng: &mut LineageRng) -> Meshes {
    let recipe = look.recipe;
    let mut out = Meshes::default();
    let dried = |c: Vec3| c.lerp(Vec3::from_array(look.form.dry_color), look.dry * 0.8);
    let green = dried(look.leaf);
    let (disc, eye, anther) = (Vec3::from_array(h.disc_color), Vec3::from_array(h.eye_color), Vec3::from_array(h.anther_color));
    let ray_length = recipe.own("ray_length", h.ray_length) * look.grown;
    let r = 0.5 * recipe.own("head_diameter", h.diameter) * look.grown - 0.9 * ray_length;
    let r = r.max(ray_length * 0.3);
    let spent = look.is_spent();

    // The solid cup under the florets, bulging as the seeds fill.
    let deep = 0.42 * r;
    let bulge = if spent { 0.26 } else { 0.10 } * r;
    let face = |p: f32| deep * 1.02 + bulge * (1.0 - p * p) - 0.05 * r * (-(p / 0.25).powi(2)).exp();
    let under = |p: f32| (p * r, face(p) - 0.012 * r);
    let cup = [
        (neck, -0.08 * deep), ((1.3 * neck).max(0.3 * r), 0.06 * deep), (0.62 * r, 0.28 * deep), (0.88 * r, 0.62 * deep),
        (r, 0.95 * deep), under(0.96), under(0.7), under(0.4), under(0.0),
    ];
    let solid = Spire { at: Vec3::ZERO, up: Vec3::Y, across: Vec3::X, flat: 1.0, sides: if look.draft { 12 } else { 36 }, mat: 0 };
    let floor = [look.stem, green, green, green, green, disc * 0.12, disc * 0.12, eye * 0.5, eye * 0.5];
    solid.build(&mut out.wood, &cup, |i| if spent && i > 4 { anther * 0.6 } else { floor[i] }, 0.45);

    // Florets open from the rim inward.
    let n = if look.draft { h.florets / 4 } else { h.florets }.max(1);
    let gap = r * (PI / n as f32).sqrt();
    let front = if look.stage == HerbStage::Bloom { rng.range(0.45, 0.75) } else { 1.1 };
    let sink = 0.03 * r;
    for k in 0..n {
        let p = ((k as f32 + 0.5) / n as f32).sqrt();
        let a = k as f32 * GOLDEN;
        let radial = Vec3::new(a.sin(), 0.0, a.cos());
        let up = (Vec3::Y + radial * (0.3 * p)).normalize();
        let at = radial * (0.97 * r * p) + Vec3::Y * face(p) - up * sink;
        let across = radial.cross(Vec3::Y);
        let part = |sides: usize, flat: f32, lift: f32| Spire { at: at + up * lift, up, across, flat, sides, mat: 2 };
        let tone = rng.range(0.82, 1.15);
        let m = &mut out.accent;
        if spent {
            let c = if rng.chance(0.7) { anther * 0.5 } else { Vec3::from_array(look.form.dry_color) } * tone;
            let seed = [(0.42 * gap, 0.0), (0.46 * gap, sink + 0.7 * gap), (0.0, sink + 1.4 * gap)];
            part(5, 0.6, 0.0).build(m, &seed, |i| c * [0.5, 1.0, 1.3][i], 0.45);
            continue;
        }
        let tall = gap * rng.range(1.0, 1.35);
        if p < front {
            let c = eye.lerp(disc * 0.6, smooth((p - front + 0.25) / 0.25) * 0.7) * tone;
            let bud = [(0.40 * gap, 0.0), (0.42 * gap, sink + 0.55 * tall), (0.0, sink + 1.15 * tall)];
            part(5, 1.0, 0.0).build(m, &bud, |i| c * [0.45, 0.95, 1.25][i], 0.45);
            continue;
        }
        let tube = [(0.30 * gap, 0.0), (0.33 * gap, sink + 0.55 * tall), (0.56 * gap, sink + tall), (0.0, sink + 0.75 * tall)];
        part(5, 1.0, 0.0).build(m, &tube, |i| disc * ([0.35, 0.7, 1.1, 0.4][i] * tone), 0.45);
        let column = [(0.16 * gap, 0.0), (0.14 * gap, 0.8 * tall), (0.0, 0.9 * tall)];
        part(3, 1.0, sink + 0.7 * tall).build(m, &column, |_| anther * tone, 0.45);
        if rng.chance(0.7) {
            let style = [(0.10 * gap, 0.0), (0.26 * gap, 0.28 * tall), (0.0, 0.42 * tall)];
            part(3, 1.0, sink + 1.42 * tall).build(m, &style, |_| disc * (1.35 * tone), 0.45);
        }
    }

    let in_bud = look.stage == HerbStage::Bud;
    let gold = Vec3::from_array(recipe.accent_color.unwrap_or(h.disc_color));
    let rays = if spent { 0 } else { recipe.own("ray_count", h.rays).round() as usize };
    for i in 0..rays {
        let layer = (i % 2) as f32;
        let yaw = (i as f32 + rng.range(-0.28, 0.28)) / rays as f32 * TAU;
        let frame = Quat::from_rotation_y(yaw);
        let bend = rng.range(0.1, 0.55);
        let long = ray_length * rng.range(0.86, 1.1);
        let ray = Petal {
            foot: frame * Vec3::new(0.0, 0.97 * deep - 0.02 * r * layer, 0.93 * r),
            frame,
            rise: if in_bud { rng.range(1.75, 2.05) } else { rng.range(-0.02, 0.30) - 0.16 * layer },
            bend: if in_bud { -0.3 * bend } else { bend },
            long: long * if in_bud { 0.8 } else { 1.0 },
            wide: 0.33 * long * rng.range(0.85, 1.15) * if in_bud { 0.6 } else { 1.0 },
            shape: &RAY,
            hollow: rng.range(-0.10, 0.35),
            crease: 0.09,
            twist: rng.range(-0.5, 0.5),
            grid: if look.draft { [5, 3] } else { [10, 7] },
            mat: 2,
        };
        let c = gold * rng.range(0.88, 1.08);
        let warm = c * Vec3::new(0.88, 0.62, 0.6);
        ray.build(&mut out.accent, |t, x| warm.lerp(c, smooth(t / 0.4)) * (0.96 + 0.05 * (3.0 * PI * x).cos()), 0.5);
    }

    let bract_length = recipe.own("bract_length", h.bract_length) * look.grown;
    for k in 0..h.bracts {
        // Four overlapping rows, the outermost at the rim.
        let row = (k * 4 / h.bracts) as usize;
        let frame = Quat::from_rotation_y(k as f32 * GOLDEN + rng.range(-0.1, 0.1));
        let closing = match look.stage {
            HerbStage::Bud => [0.75, 0.5, 0.2, 0.1][row],
            HerbStage::Ripe | HerbStage::Dead => 0.15,
            _ => 0.0,
        };
        let long = bract_length * rng.range(0.85, 1.1);
        let bract = Petal {
            foot: frame * Vec3::new(0.0, [0.90, 0.60, 0.37, 0.18][row] * deep, [0.99, 0.88, 0.70, 0.50][row] * r - 0.02 * r),
            frame,
            rise: [0.34, 0.28, 0.16, 0.05][row] + closing + rng.range(-0.1, 0.1),
            bend: if in_bud { 1.2 } else { rng.range(0.45, 0.75) },
            long,
            wide: 0.52 * long,
            shape: &BRACT,
            hollow: 0.3,
            crease: 0.0,
            twist: rng.range(-0.3, 0.3),
            grid: if look.draft { [4, 3] } else { [8, 5] },
            mat: 1,
        };
        let c = green * rng.range(0.78, 1.0);
        bract.build(&mut out.foliage, |t, x| c * (1.0 + 0.35 * x * x + 0.2 * (1.0 - t)), 0.5);
    }
    out
}

/// The spike or ear at the end of the stem through `pts`, which is `long` metres long.
pub(super) fn along_stem(look: &Look, pts: &[Vec3], long: f32, m: &mut Meshes, rng: &mut LineageRng) {
    if let Some(s) = &look.form.spike {
        spike(look, s, pts, long, &mut m.accent, rng);
    }
    if let Some(e) = &look.form.ear {
        ear(look, e, pts, long, &mut m.accent, rng);
    }
}

/// Part of `v` at right angles to the unit vector `d`.
fn beside(v: Vec3, d: Vec3) -> Vec3 {
    (v - d * v.dot(d)).normalize_or(d.any_orthonormal_vector())
}

fn spike(look: &Look, s: &HerbSpike, pts: &[Vec3], long: f32, m: &mut MeshData, rng: &mut LineageRng) {
    let size = (look.recipe.own("spike_length", s.length) * rng.range(0.8, 1.15) * look.grown).max(s.gap * 1.5);
    let accent = Vec3::from_array(look.recipe.accent_color.unwrap_or(s.calyx_color));
    let calyx = Vec3::from_array(s.calyx_color).lerp(Vec3::from_array(look.form.dry_color), look.dry * 0.85);
    let whorls = ((size - s.gap) / s.spacing).round().max(1.0) as usize;
    for w in 0..=whorls {
        let u = w as f32 / whorls as f32;
        // The lowest whorl stands apart from the others, which crowd toward the tip.
        let h = if w == 0 { 0.0 } else { s.gap + (size - s.gap) * ((w - 1) as f32 / (whorls - 1).max(1) as f32).powf(0.85) };
        let (p, d) = along(pts, 1.0 - (size - h) / long);
        let x = beside(Vec3::X, d);
        let z = d.cross(x);
        let n = (s.flowers * (1.0 - 0.35 * u) * if w == 0 { 0.7 } else { 1.0 }).round().max(2.0) as usize;
        let spread = 1.05 - 0.65 * u - if w == whorls { 0.25 } else { 0.0 };
        for k in 0..n {
            // Two groups on opposite sides, at right angles to those of the whorl below.
            let fan = ((k / 2) as f32 + 0.5) / n.div_ceil(2) as f32 - 0.5;
            let a = (w % 2) as f32 * FRAC_PI_2 + (k % 2) as f32 * PI + fan * 2.2 + rng.range(-0.12, 0.12);
            let out = x * a.cos() + z * a.sin();
            let tilt = spread + rng.range(-0.15, 0.15);
            let up = d * tilt.cos() + out * tilt.sin();
            let tall = s.calyx_length * rng.range(0.85, 1.1) * (1.0 - 0.2 * u);
            let tone = rng.range(0.8, 1.2);
            let tube = Spire { at: p + out * 0.0004, up, across: out, flat: 1.0, sides: 5, mat: 2 };
            let rows = [(0.11 * tall, 0.0), (0.215 * tall, 0.55 * tall), (0.155 * tall, 0.93 * tall), (0.0, tall)];
            tube.build(m, &rows, |i| calyx * ([0.8, 1.0, 0.9, 1.5][i] * tone), 0.45);
            if look.stage != HerbStage::Bloom || !rng.chance(s.open) {
                continue;
            }
            // Two large lobes toward the top of the spike, three smaller ones below.
            let above = beside(d, up);
            let frame = Quat::from_mat3(&Mat3::from_cols(up.cross(above), up, above));
            for (turn, l, w) in [(0.42, 0.62, 0.49), (-0.42, 0.62, 0.49), (2.2, 0.46, 0.37), (-2.2, 0.46, 0.37), (PI, 0.52, 0.40)] {
                let lobe = Petal {
                    foot: p + out * 0.0004 + up * (0.95 * tall),
                    frame: frame * Quat::from_rotation_y(turn),
                    rise: rng.range(0.5, 0.9),
                    bend: rng.range(0.6, 1.2),
                    long: l * tall,
                    wide: w * tall,
                    shape: &LOBE,
                    hollow: 0.15,
                    crease: 0.0,
                    twist: 0.0,
                    grid: if look.draft { [2, 2] } else { [4, 3] },
                    mat: 2,
                };
                lobe.build(m, |t, _| accent * ((0.75 + 0.35 * t) * tone), 0.45);
            }
        }
    }
}

/// Radii and heights of a scale, as shares of its half width and its length.
const SCALE: [(f32, f32); 5] = [(0.55, 0.0), (1.0, 0.34), (0.90, 0.62), (0.42, 0.88), (0.0, 1.0)];

fn ear(look: &Look, e: &HerbEar, pts: &[Vec3], long: f32, m: &mut MeshData, rng: &mut LineageRng) {
    let size = look.recipe.own("spike_length", e.length) * rng.range(0.88, 1.1) * look.grown;
    let awn = look.recipe.own("awn_length", e.awn) * look.grown;
    let florets = look.recipe.own("florets_per_spikelet", e.florets).round() as usize;
    let color = if look.is_spent() {
        Vec3::from_array(look.recipe.accent_color.unwrap_or(look.form.dry_color))
    } else {
        look.leaf.lerp(Vec3::new(0.22, 0.29, 0.09), 0.7)
    };
    let last = e.spikelets.max(2) as usize - 1;
    for k in 0..=last {
        let u = k as f32 / last as f32;
        let (p, d) = along(pts, 1.0 - size * (1.0 - 0.93 * u) / long);
        let rank = beside(Vec3::X * 0.88 + d.cross(Vec3::X) * 0.48, d);
        // Two ranks; the one at the tip stands across them.
        let out = match k {
            _ if k == last => d.cross(rank),
            _ if k % 2 == 0 => rank,
            _ => -rank,
        };
        let fan = d.cross(out);
        let scale = [0.45, 0.65, 0.85].get(k).copied().unwrap_or(1.0) * (1.0 - 0.25 * smooth((u - 0.6) / 0.4)) * look.grown;
        let (l, w) = (e.scale[0] * scale, e.scale[1] * scale);
        // Two empty scales at the foot, then the florets, each a little higher and nearer the middle.
        for i in 0..florets + 2 {
            let side: f32 = if i % 2 == 0 { 1.0 } else { -1.0 };
            let empty = i < 2;
            let nth = i.saturating_sub(2) as f32;
            let floret = (1.0 - 0.05 * nth, (0.30 - 0.09 * nth).max(0.0), 0.10 + 0.10 * nth);
            let (share, splay, lift) = if empty { (0.74, 0.42, 0.0) } else { floret };
            let up = (d + out * (0.30 - 0.05 * lift) + fan * (side * splay)).normalize();
            let at = p + out * ((0.10 + 0.15 * lift) * l) + fan * (side * if empty { 0.13 } else { 0.08 } * l) + d * (lift * l);
            let tone = rng.range(0.88, 1.10);
            let rows = SCALE.map(|(r, h)| (r * 0.5 * w * share, h * l * share));
            let husk = Spire { at, up, across: fan, flat: 0.8, sides: if look.draft { 4 } else { 6 }, mat: 2 };
            husk.build(m, &rows, |i| color * ([0.62, 0.95, 1.0, 1.12, 1.2][i] * tone), 0.45);
            if empty || nth > 2.0 || k < 3 || awn < 0.002 {
                continue;
            }
            let long = awn * (0.55 + 0.5 * u) * rng.range(0.6, 1.05);
            let way = up + d * 0.6 + out * rng.range(-0.08, 0.12) + fan * rng.range(-0.1, 0.1);
            let bristle = Spire { at: at + up * (0.93 * l * share), up: way, across: fan, flat: 1.0, sides: 3, mat: 2 };
            bristle.build(m, &[(0.00024, 0.0), (0.00015, 0.5 * long), (0.0, long)], |i| color * [1.05, 1.15, 1.25][i], 0.45);
        }
    }
}
