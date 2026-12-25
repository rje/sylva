//! Leafy shoots of free-growing shrubs, leaves made of leaflets, and blades cut or marked between their side veins.

use super::{GOLDEN, Kit, Twig, bow};
use crate::leaf_outline::{blade, facing};
use crate::leaf_mesh::transform_mesh;
use crate::parts::{along, arch, seat, shell, smooth_normals};
use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use sylva_core::{CompoundLeaf, LineageRng, MeshData, RibbedBlade, Season};

/// Where flowers and fruit can sit on a shoot.
#[derive(Default)]
pub(super) struct Seats {
    /// Ends of the shoot and of its side shoots, and which way they point.
    pub tips: Vec<(Vec3, Vec3)>,
    /// Places beside leaves, and the way out from the wood.
    pub nodes: Vec<(Vec3, Vec3)>,
}

impl Kit<'_> {
    /// Whether a leaf is on the plant in this season.
    pub(super) fn has_leaf(&self, rng: &mut LineageRng) -> bool {
        self.leafy >= 1.0 || (self.leafy > 0.0 && rng.chance(self.leafy))
    }

    /// A shoot with side shoots, and leaves along both.
    pub(super) fn spray(&self, t: &mut Twig, seats: &mut Seats, rng: &mut LineageRng) -> Vec3 {
        let s = &self.form.spray;
        let (len, r) = (self.recipe.foliage.twig_length, self.form.shoot_radius);
        let side_way = |a: f32| Vec3::new(a.cos(), 0.0, a.sin() * (1.0 - s.flat));
        let lean = side_way(rng.range(0.0, TAU)) * 0.14;
        let axis = bow(Vec3::ZERO, (Vec3::Y - lean).normalize(), (Vec3::Y + lean) * len, (Vec3::Y + lean * 1.5).normalize(), if self.draft { 3 } else { 6 });
        self.stick(&mut t.wood, &axis, r, r * 0.45, self.wood);
        self.leafy_axis(t, seats, &axis, s.bare, 1.0, rng);
        let n = if self.draft { self.form.side_shoots.min(3) } else { self.form.side_shoots };
        let spin = rng.range(0.0, TAU);
        for i in 0..n {
            // Opposite shoots stand in pairs like the leaves.
            let (row, rows) = if s.per_node == 2 { (i / 2, n.div_ceil(2)) } else { (i, n) };
            let u = (0.10 + 0.75 * (row as f32 + rng.range(0.2, 0.8)) / rows as f32).min(0.9);
            let a = match (s.per_node, s.flat > 0.5) {
                (_, true) => i as f32 * PI + rng.range(-0.3, 0.3),
                (2, _) => spin + row as f32 * PI * 0.5 + i as f32 * PI + rng.range(-0.2, 0.2),
                _ => spin + i as f32 * GOLDEN + rng.range(-0.3, 0.3),
            };
            let (at, d) = seat(&axis, u);
            let open = (s.side_angle * rng.range(0.8, 1.2)).to_radians();
            let out = side_way(a).normalize_or(Vec3::X);
            let dir = (d * open.cos() + out * open.sin()).normalize();
            let long = len * s.side_length * (1.0 - 0.45 * u) * rng.range(0.7, 1.2);
            let into = if s.thorns { dir } else { (dir + d * 0.35).normalize() };
            let side = bow(at, dir, at + dir * long, into, if self.draft { 2 } else { 4 });
            self.stick(&mut t.wood, &side, r * 0.62, if s.thorns { 0.00025 } else { r * 0.34 }, self.wood);
            self.leafy_axis(t, seats, &side, (s.bare * 0.6).max(0.06), if s.thorns { 0.75 } else { 1.0 }, rng);
        }
        axis[axis.len() - 1]
    }

    fn leafy_axis(&self, t: &mut Twig, seats: &mut Seats, axis: &[Vec3], bare: f32, end: f32, rng: &mut LineageRng) {
        let s = &self.form.spray;
        let long: f32 = axis.windows(2).map(|w| w[0].distance(w[1])).sum();
        let n = ((long * (end - bare) / (self.form.internode * if self.draft { 2.0 } else { 1.0 })).round() as u32).max(1);
        let (tip, tip_dir) = seat(axis, 1.0);
        seats.tips.push((tip, tip_dir));
        let spin = rng.range(0.0, TAU);
        let per = s.per_node.max(1);
        let turn = if per == 1 { GOLDEN } else { PI / per as f32 };
        let sky = Vec3::new(0.0, 0.62, 0.78);
        for k in 0..=n {
            let back = (k as f32 / n as f32).powf(1.0 + s.crowd);
            let (at, d) = seat(axis, end - (end - bare) * back);
            let x = (Vec3::X - d * d.x).normalize_or(d.any_orthonormal_vector());
            let z = x.cross(d);
            let near = [0.45, 0.72, 0.90, 1.0][k.min(3) as usize];
            for j in 0..per {
                // In a flat spray leaves point left and right in turn.
                let a = if s.flat > 0.5 { (k + j) as f32 * PI + rng.range(-0.25, 0.25) } else { spin + k as f32 * turn + j as f32 * TAU / per as f32 + rng.range(-0.2, 0.2) };
                let ring = x * a.cos() + z * (a.sin() * (1.0 - 0.7 * s.flat));
                let ring = ring.normalize_or(x);
                if j == 0 || rng.chance(0.5) {
                    seats.nodes.push((at, (ring + d * 0.4).normalize()));
                }
                let open = rng.range(s.open[0], s.open[1]).to_radians() * near;
                let dir = ring * open.sin() + d * open.cos() - sky * (s.hang * (0.4 + 0.6 * near) * rng.range(0.5, 1.2));
                let face = d * (1.0 - s.flat) + sky * (0.35 + s.flat) + rng.unit_vec3() * 0.2;
                let grown = [0.55, 0.80, 0.95, 1.0][k.min(3) as usize] * rng.range(0.82, 1.12);
                let fresh = self.flush * (1.0 - k as f32 / 3.0).max(0.0);
                let color = self.aged(self.tint(0.5, rng), back, rng).lerp(self.fresh * rng.range(0.85, 1.15), fresh);
                self.leaf(&mut t.foliage, at, dir, face, self.size(grown), color, rng);
            }
        }
    }

    /// The colour of a leaf that stands a share `back` of the way from the tip to the foot of its shoot.
    fn aged(&self, color: Vec3, back: f32, rng: &mut LineageRng) -> Vec3 {
        match self.form.aged_color {
            Some(old) => color.lerp(Vec3::from_array(old) * rng.range(0.7, 1.3), (back * 1.4 - 0.3 + rng.range(-0.35, 0.35)).clamp(0.0, 1.0)),
            None => color,
        }
    }

    /// A shoot clad in tiny scales: a square cord whose rows step in and out.
    pub(super) fn scaly(&self, t: &mut Twig, seats: &mut Seats, rng: &mut LineageRng) -> Vec3 {
        let s = &self.form.spray;
        let (len, r) = (self.recipe.foliage.twig_length, self.form.shoot_radius);
        let lean = Vec3::new(rng.signed(), 0.0, rng.signed()) * 0.15;
        let axis = bow(Vec3::ZERO, Vec3::Y, (Vec3::Y + lean) * len, Vec3::Y, 5);
        self.stick(&mut t.wood, &axis, r * 0.8, r * 0.4, self.wood);
        let mut cord = |pts: &[Vec3], from: f32, rng: &mut LineageRng| {
            let long: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>() * (1.0 - from);
            let step = self.recipe.foliage.leaf_length * if self.draft { 3.0 } else { 0.55 };
            let rows = ((long / step) as usize).clamp(3, 90) * 2;
            let wide = self.recipe.foliage.leaf_width;
            let color = self.tint(0.5, rng);
            let place = |i: usize| along(pts, from + (1.0 - from) * i as f32 / (rows - 1) as f32);
            let point = |i: usize, k: usize| {
                let (p, d) = place(i);
                let (x, z) = d.any_orthonormal_pair();
                let a = k as f32 * TAU / 4.0 + (i / 2 % 2) as f32 * PI / 4.0;
                let grown = 1.0 - 0.45 * (i as f32 / rows as f32).powi(3);
                p + (x * a.cos() + z * a.sin()) * (wide * grown * if i.is_multiple_of(2) { 0.62 } else { 1.05 })
            };
            let shade = |i: usize, _: usize| {
                let young = self.flush * ((i as f32 / rows as f32 - 0.7) / 0.3).clamp(0.0, 1.0);
                color.lerp(self.fresh, young) * if i.is_multiple_of(2) { 0.72 } else { 1.12 }
            };
            let ends = [place(0).0, place(rows - 1).0 + place(rows - 1).1 * wide];
            if self.has_leaf(rng) {
                shell(&mut t.foliage, rows, 4, ends, 1, point, shade, |i, k| Vec2::new(0.3 + 0.1 * k as f32, 0.2 + 0.6 * i as f32 / rows as f32), |_| 0.9);
            }
            let (tip, d) = seat(pts, 1.0);
            seats.tips.push((tip, d));
        };
        cord(&axis, s.bare, rng);
        for i in 0..self.form.side_shoots {
            let u = 0.15 + 0.7 * (i as f32 + rng.next_f32()) / self.form.side_shoots as f32;
            let (at, d) = seat(&axis, u);
            let (x, z) = d.any_orthonormal_pair();
            let a = i as f32 * GOLDEN;
            let open = (s.side_angle * rng.range(0.8, 1.2)).to_radians();
            let dir = d * open.cos() + (x * a.cos() + z * a.sin()) * open.sin();
            let end = at + (dir + Vec3::Y * 0.4).normalize() * (len * s.side_length * (1.0 - 0.4 * u) * rng.range(0.7, 1.2));
            cord(&bow(at, dir, end, Vec3::Y, 4), 0.0, rng);
        }
        axis[axis.len() - 1]
    }

    /// One big leaf on a long stalk with a knee below the blade. `stage` runs from 0 for the youngest kind to 1.
    pub(super) fn stalked(&self, t: &mut Twig, seats: &mut Seats, stage: f32, rng: &mut LineageRng) -> Vec3 {
        let grown = 0.45 + 0.55 * stage;
        let len = self.recipe.foliage.twig_length * (0.55 + 0.45 * stage) * rng.range(0.9, 1.1);
        let out = -Vec3::Z;
        let end = Vec3::Y * len + out * (len * 0.16);
        let axis = bow(Vec3::ZERO, Vec3::Y, end, (Vec3::Y + out * 0.5).normalize(), if self.draft { 3 } else { 7 });
        seats.tips.push((end, Vec3::Y));
        seats.nodes.push((Vec3::ZERO, (Vec3::Y + Vec3::X * 0.35).normalize()));
        // The stalk falls with its leaf.
        if !self.has_leaf(rng) {
            return end;
        }
        let r = self.form.shoot_radius;
        self.stick(&mut t.wood, &axis, r * 1.5, r * 0.8, self.wood);
        let color = self.aged(self.tint(0.5, rng), stage, rng).lerp(self.fresh, self.flush * (1.0 - stage).powi(2));
        let drop = self.form.spray.hang * rng.range(0.7, 1.3);
        let side = Vec3::X * rng.range(-0.25, 0.25);
        let dir = (out + Vec3::Y * (0.35 - drop) + side).normalize();
        let size = self.size(grown * rng.range(0.95, 1.05));
        let mut m = match &self.form.ribbed {
            Some(b) => ribbed(b, self.form.leaf.fold, self.form.leaf.sag, size, color, stage, self.draft, rng),
            None => blade(&self.form.leaf, rng, size, [Some(color), self.form.leaf.under.map(Vec3::from_array)], self.coarse),
        };
        transform_mesh(&mut m, Mat4::from_rotation_translation(facing(dir, Vec3::Y + out * 0.3 + side), end));
        t.foliage.append(&m);
        end
    }

    /// A leaf of several leaflets, its stalk at the origin and its axis along `+Z`, upper side `+Y`.
    pub(super) fn compound(&self, form: &CompoundLeaf, [length, width]: [f32; 2], color: Vec3, rng: &mut LineageRng) -> MeshData {
        let mut m = MeshData::default();
        let n = rng.range_u32(form.leaflets[0], form.leaflets[1]).max(2);
        let scale = length / self.recipe.foliage.leaf_length;
        let long = form.stalk * scale;
        let axis = arch(rng.range(0.05, 0.3), rng.range(0.2, 0.7), 1.0, long, if self.draft { 2 } else { 5 });
        let r = (long * 0.008).clamp(0.0004, 0.0016);
        let tone = self.form.leaf.petiole_color.map_or(color * 1.3, Vec3::from_array);
        let v0 = m.uvs.len();
        crate::families::add_tube(&mut m, &axis, &vec![r; axis.len()], tone, tone, 3, 1, false);
        m.uvs[v0..].fill(Vec2::new(0.5, 0.05));
        let under = self.form.leaf.under.map(Vec3::from_array);
        let mut put = |at: Vec3, dir: Vec3, face: Vec3, size: f32, rng: &mut LineageRng| {
            let size = [length * size * rng.range(0.92, 1.06), width * size * rng.range(0.92, 1.06)];
            let tone = color * rng.range(0.9, 1.1);
            let mut one = blade(&self.form.leaf, rng, size, [Some(tone), under], self.coarse);
            transform_mesh(&mut one, Mat4::from_rotation_translation(facing(dir.normalize_or(Vec3::Z), face), at));
            m.append(&one);
        };
        let (tip, tan) = seat(&axis, 1.0);
        let up = tan.cross(Vec3::X).normalize_or(Vec3::Y);
        if form.palmate {
            for i in 0..n {
                let k = i as f32 - (n - 1) as f32 * 0.5;
                let a = k * if n > 3 { 1.05 } else { 1.35 };
                let size = 1.0 - 0.16 * k.abs();
                put(tip, tan * a.cos() + Vec3::X * a.sin() - up * 0.15, up, size, rng);
            }
            return m;
        }
        let pairs = n / 2;
        for k in 0..pairs {
            let u = 1.0 - 0.62 * (k as f32 + if n % 2 == 1 { 0.75 } else { 0.05 }) / pairs as f32;
            let (at, tan) = seat(&axis, u);
            let up = tan.cross(Vec3::X).normalize_or(Vec3::Y);
            for s in [-1.0, 1.0] {
                let dir = Vec3::X * s + tan * rng.range(0.30, 0.60) - up * rng.range(0.0, 0.25);
                put(at, dir, up, 0.92 - 0.10 * k as f32, rng);
            }
        }
        if n % 2 == 1 {
            put(tip, tan, up, 1.05, rng);
        }
        if form.wing > 0.0 && !self.draft {
            let rows: Vec<crate::parts::Row> = (0..5).map(|i| {
                let (at, tan) = seat(&axis, 0.35 + 0.65 * i as f32 / 4.0);
                let half = form.wing * 0.5 * scale;
                crate::parts::Row { at: at + Vec3::Y * r, side: Vec3::X, up: tan.cross(Vec3::X), left: half, right: half }
            }).collect();
            crate::parts::lamina(&mut m, &rows, 0.1, 1, |_, _| color, |_| 0.8);
        }
        m
    }
}

/// A blade from the strips between its side veins, foot at the origin, tip along `+Z`, upper side `+Y`. `stage` runs from 0
/// for a young whole leaf to 1 for a grown one with all its holes and cuts.
#[allow(clippy::too_many_arguments)]
pub(super) fn ribbed(
    form: &RibbedBlade,
    fold: [f32; 2],
    sag: [f32; 2],
    [length, width]: [f32; 2],
    color: Vec3,
    stage: f32,
    draft: bool,
    rng: &mut LineageRng,
) -> MeshData {
    let (h, flat) = (form.heart, 1.0 - (form.heart * 5.0).min(1.0));
    // Right half of the edge: from the notch at the stalk round to the tip. Widest point at 0.5.
    let edge = [
        Vec3::ZERO,
        Vec3::new(0.17, 0.05 * flat - h, 0.0),
        Vec3::new(0.38, 0.17 * flat - h * 0.75, 0.0),
        Vec3::new(0.495, 0.36 - h * 0.4, 0.0),
        Vec3::new(0.455, 0.58, 0.0),
        Vec3::new(0.31, 0.78, 0.0),
        Vec3::new(0.13, 0.92, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
    ];
    let rim = |u: f32| {
        let x = u.clamp(0.0, 1.0) * (edge.len() - 1) as f32;
        let i = (x as usize).min(edge.len() - 2);
        sylva_core::curve_at(&edge, i, x - i as f32).0
    };
    let n = form.ribs.max(2) as usize;
    let marked = form.vein_color.is_some() || form.blotch > 0.0;
    let open = form.holes > 0.0 || form.cuts > 0.0;
    let across: &[f32] = match (draft, marked) {
        (true, _) => &[0.0, 0.5, 1.0],
        _ if form.cuts > 0.0 => &[0.0, 0.1, 0.28, 0.5, 0.72, 0.9, 1.0],
        (_, true) => &[0.0, 0.40, 0.5, 0.60, 1.0],
        _ => &[0.0, 0.25, 0.5, 0.75, 1.0],
    };
    let out: &[f32] = match (draft, open) {
        (true, _) => &[0.0, 0.5, 1.0],
        (_, true) => &[0.0, 0.09, 0.15, 0.22, 0.29, 0.36, 0.43, 0.52, 0.64, 0.78, 0.91, 1.0],
        _ => &[0.0, 0.16, 0.42, 0.72, 1.0],
    };
    let (fold, sag) = (rng.range(fold[0], fold[1]), rng.range(sag[0], sag[1]));
    let (swing, wave, phase) = (rng.range(-0.05, 0.05), rng.range(0.005, 0.02), rng.range(0.0, TAU));
    let ratio = width / length;
    let place = |p: Vec3, s: f32, lift: f32| {
        let x = p.x * ratio;
        let y = x.abs() * fold - (p.y * p.y.abs() + x * x * 1.6) * sag + lift + wave * s * (p.y * 15.0 + x * 9.0 + phase).sin();
        Vec3::new(x + swing * p.y * p.y, y, p.y) * length
    };
    let vein = form.vein_color.map(Vec3::from_array);
    let blotch = Vec3::from_array(form.blotch_color);
    let mut m = MeshData::default();
    for half in [-1.0f32, 1.0] {
        // Between two strips: a hole beside the midrib, a bridge, then a cut that runs out to the edge.
        let gaps: Vec<[f32; 3]> = (0..=n).map(|j| {
            let inner = j > 0 && j < n;
            let there = |share: f32, rng: &mut LineageRng| if inner && rng.chance(share) { rng.range(0.75, 1.15) } else { 0.0 };
            let hole = there((stage * 2.6 - 0.45).clamp(0.0, 0.95), rng) * form.holes;
            let cut = there((stage * 2.6 - 1.05).clamp(0.0, 0.95), rng) * form.cuts;
            [hole, cut, rng.range(0.44, 0.58)]
        }).collect();
        let gap = |j: usize, s: f32| {
            let [hole, cut, from] = gaps[j];
            let round = if s > 0.10 && s < 0.42 { ((s - 0.10) / 0.32 * PI).sin().powf(0.6) * hole } else { 0.0 };
            let open = ((s - from) / 0.2).clamp(0.0, 1.0).sqrt();
            round + cut * open * (0.55 + 0.45 * s)
        };
        let line = |j: usize, s: f32| {
            let u = j as f32 / n as f32;
            let (a, b) = (Vec3::new(0.0, 0.9 * u.powf(1.15), 0.0), rim(0.045 + 0.955 * u));
            a.lerp(b, s) + Vec3::Y * (-(0.10 * (s * (1.0 - s))) * (1.0 - u))
        };
        // The edge itself runs in a curve from vein to vein, and a lobe between two cuts has round corners.
        let bulge = |j: usize, q: f32| {
            let u = |q: f32| 0.045 + 0.955 * (j as f32 + q) / n as f32;
            rim(u(q)) - rim(u(0.0)).lerp(rim(u(1.0)), q)
        };
        let corner = |j: usize, q: f32| {
            let side = |cut: f32, q: f32| if cut > 0.0 { (1.0 - 2.4 * q).max(0.0).powi(2) } else { 0.0 };
            0.12 * (side(gaps[j][1], q) + side(gaps[j + 1][1], 1.0 - q))
        };
        for j in 0..n {
            let (v0, i0) = (m.positions.len(), m.indices.len());
            let streaks: Vec<f32> = across.iter().map(|_| if rng.chance(form.blotch) { rng.range(0.35, 1.0) } else { 0.0 }).collect();
            let from = rng.range(0.0, 0.5);
            for s in out {
                for (c, q) in across.iter().enumerate() {
                    let s = &(s - corner(j, *q) * s.powi(4));
                    let (g0, g1) = (0.5 * gap(j, *s), 0.5 * gap(j + 1, *s));
                    let along = g0 + (1.0 - g0 - g1) * q;
                    let at = line(j, *s).lerp(line(j + 1, *s), along) + bulge(j, along) * (s * s);
                    // A whole blade is flat again at its edge, so that the edge runs smoothly past the veins.
                    let level = if open { 1.0 - 0.5 * s } else { 1.0 - s * s };
                    let lift = form.pillow * (q * PI).sin() * (s * 4.0).min(1.0) * level;
                    let mut p = place(Vec3::new(at.x * half, at.y, 0.0), *s, lift);
                    // Both halves meet in the midrib.
                    if *s == 0.0 {
                        p = place(Vec3::new(0.0, at.y, 0.0), 0.0, 0.0);
                    }
                    let mut tone = color * (0.92 + 0.14 * s);
                    if form.blotch > 0.0 {
                        tone = tone.lerp(blotch, streaks[c] * ((s - from) * 3.0 + 0.6).clamp(0.0, 1.0));
                    }
                    if let Some(v) = vein {
                        let on = if *s == 0.0 { 1.0 } else if c == across.len() / 2 { 1.0 - 0.6 * s } else { 0.12 };
                        tone = tone.lerp(v, on);
                    }
                    m.positions.push(p);
                    m.normals.push(Vec3::ZERO);
                    m.uvs.push(Vec2::new(0.5 + at.x * half * 0.9, ((at.y + h) / (1.0 + h)).clamp(0.02, 0.98)));
                    m.colors.push(tone);
                    m.wind_weights.push(0.74 + 0.26 * s);
                    m.mat_ids.push(1);
                }
            }
            let w = across.len();
            for i in 0..out.len() - 1 {
                for k in 0..w - 1 {
                    let a = v0 + i * w + k;
                    let q = [a, a + 1, a + w + 1, a + w].map(|v| v as u32);
                    for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                        let [x, y, z] = t.map(|v| m.positions[v as usize]);
                        if (y - x).cross(z - x).length_squared() > 1e-16 {
                            m.indices.extend(if half > 0.0 { [t[0], t[1], t[2]] } else { [t[0], t[2], t[1]] });
                        }
                    }
                }
            }
            smooth_normals(&mut m, v0, i0);
        }
    }
    // Strips that touch share their light.
    let mut same: std::collections::HashMap<[i32; 3], Vec3> = std::collections::HashMap::new();
    let key = |p: Vec3| (p / length * 20_000.0).round().as_ivec3().to_array();
    for (p, n) in m.positions.iter().zip(&m.normals) {
        *same.entry(key(*p)).or_default() += *n;
    }
    for (p, n) in m.positions.iter().zip(m.normals.iter_mut()) {
        *n = same[&key(*p)].normalize_or(*n);
    }
    m
}

/// Seasons as indices, spring first.
pub(super) fn quarter(season: Season) -> usize {
    match season {
        Season::Spring => 0,
        Season::Summer => 1,
        Season::Autumn => 2,
        Season::Winter => 3,
    }
}
