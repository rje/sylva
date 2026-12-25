//! Flowers and fruit that a recipe lists under `shrub.bears`.

use super::leaves::Seats;
use super::{GOLDEN, Kit, Twig, around, bead, bow};
use crate::families::add_tube;
use crate::parts::{Row, lamina, seat, shell};
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use sylva_core::{BearHead, BearKind, BearPlace, LineageRng, MeshData, ShrubBears};

/// One flower or fruit of a head: its foot, the way it faces, and its size.
struct Seat {
    at: Vec3,
    dir: Vec3,
    size: f32,
}

fn v(c: [f32; 3]) -> Vec3 {
    Vec3::from_array(c)
}

impl Kit<'_> {
    /// What this season brings that sits on shoots.
    pub(super) fn on_shoots(&self) -> impl Iterator<Item = &ShrubBears> {
        self.bears.iter().copied().filter(|b| matches!(b.place, BearPlace::Tips | BearPlace::Nodes))
    }

    /// Adds the heads that go with their shoot, and returns the places where hanging ones start.
    pub(super) fn adorn(&self, t: &mut Twig, seats: &Seats, rng: &mut LineageRng) -> Vec<(usize, Vec3)> {
        let mut hooks = Vec::new();
        for (index, b) in self.bears.iter().enumerate() {
            let from: &[(Vec3, Vec3)] = match b.place {
                BearPlace::Tips => &seats.tips,
                BearPlace::Nodes => &seats.nodes,
                _ => continue,
            };
            let n = (b.heads as usize).min(from.len());
            for i in 0..n {
                let k = match b.place {
                    BearPlace::Tips => i,
                    _ => ((i as f32 + rng.next_f32()) / n as f32 * from.len() as f32) as usize,
                };
                let (at, dir) = from[k.min(from.len() - 1)];
                if b.hang {
                    hooks.push((index, at));
                } else {
                    self.head(b, t, at - dir * 0.0005, dir, rng);
                }
            }
        }
        hooks
    }

    /// A head on its stalk, from `at` in the direction `dir`.
    pub(super) fn head(&self, b: &ShrubBears, t: &mut Twig, at: Vec3, dir: Vec3, rng: &mut LineageRng) {
        let green = v(b.stalk_color);
        let dir = dir.normalize_or(Vec3::Y);
        let thin = (b.width * 0.045).clamp(0.00035, 0.004);
        let mut hub = at;
        if b.stalk > 0.0 {
            let long = b.stalk * rng.range(0.8, 1.15);
            let stray = (dir + rng.unit_vec3() * 0.18).normalize_or(dir);
            hub = at + stray * long;
            let r = thin.max(b.size[1] * 0.008).max(b.stalk * 0.012);
            // It goes on into the hollow at the foot of a ribbed fruit.
            let sunk = if b.kind == BearKind::Berry && b.ribs > 0 && b.count <= 1 { b.length * (DIP + 0.01) } else { 0.0 };
            self.stick(&mut t.wood, &bow(at, dir, hub + dir * sunk, dir, 3), r, r * 0.85, green);
        }
        let n = if self.draft { b.count.min(8) } else { b.count }.max(1);
        let [long, wide] = b.size;
        let (x, z) = dir.any_orthonormal_pair();
        let ring = |a: f32| x * a.cos() + z * a.sin();
        let spin = rng.range(0.0, TAU);
        let mut seats: Vec<Seat> = Vec::with_capacity(n as usize);
        match b.head {
            BearHead::Cluster if n == 1 => {
                let end = hub + dir * b.foot_stalk;
                if b.foot_stalk > 0.001 {
                    self.stick(&mut t.wood, &[hub, end], thin, thin, green);
                }
                seats.push(Seat { at: end, dir, size: 1.0 });
            }
            BearHead::Cluster => {
                for i in 0..n {
                    let q = ((i as f32 + 0.4) / n as f32).sqrt() * b.spread.to_radians();
                    let way = (dir * q.cos() + ring(spin + i as f32 * GOLDEN) * q.sin()).normalize();
                    let long = (b.foot_stalk * rng.range(0.75, 1.2)).max(0.0006);
                    // Heavy fruit bends its stalk toward the ground, which lies along `dir` for a hanging head.
                    let end = hub + way * long;
                    if b.foot_stalk > 0.001 {
                        self.stick(&mut t.wood, &[hub, hub + (way * 0.55 + dir * 0.1) * long, end], thin, thin, green);
                    }
                    seats.push(Seat { at: end, dir: (way + dir * if b.hang { 0.7 } else { 0.0 }).normalize(), size: rng.range(0.88, 1.08) });
                }
            }
            BearHead::Plate => {
                let arms = if self.draft { 3 } else { ((n as f32).sqrt() as u32).clamp(4, 12) };
                let place = |i: u32, of: u32| {
                    let q = ((i as f32 + 0.5) / of as f32).sqrt();
                    let a = spin + i as f32 * GOLDEN;
                    hub + ring(a) * (q * wide * 0.5) + dir * (long * (1.0 - 0.35 * q * q))
                };
                for i in 0..arms {
                    let end = place(i, arms) - dir * (long * 0.22);
                    let r = thin.max(wide * 0.005);
                    self.stick(&mut t.wood, &bow(hub, (dir + ring(spin + i as f32 * GOLDEN) * 0.6).normalize(), end, dir, 3), r, r * 0.7, green);
                }
                for i in 0..n {
                    let at = place(i, n) + rng.unit_vec3() * (b.width * 0.18);
                    let near = (0..arms).map(|k| place(k, arms) - dir * (long * 0.22)).min_by(|a, c| a.distance_squared(at).total_cmp(&c.distance_squared(at)));
                    if let Some(from) = near.filter(|_| !self.draft) {
                        add_tube(&mut t.wood, &[from, at], &[thin * 0.7, thin * 0.7], green, green, 3, 0, false);
                    }
                    let out = (at - hub).with_y(0.0) / wide.max(1e-3);
                    seats.push(Seat { at, dir: (dir + out * 0.4 + rng.unit_vec3() * 0.15).normalize_or(dir), size: rng.range(0.85, 1.1) });
                }
            }
            BearHead::Ball => {
                let r = wide * 0.5;
                let mid = hub + dir * (r * 0.9);
                let core = r - b.length.min(r * 0.5);
                self.stick(&mut t.wood, &[hub - dir * 0.001, mid], thin * 1.5, thin, green);
                let around_core = |i: usize, k: usize| {
                    let h = [-0.75f32, 0.0, 0.75][i];
                    mid + (dir * h + ring(k as f32 * TAU / 7.0) * (1.0 - h * h).sqrt()) * core
                };
                shell(&mut t.accent, 3, 7, [mid - dir * core, mid + dir * core], 2, around_core, |_, _| green.lerp(v(b.color), 0.35) * 0.7, |i, k| Vec2::new(k as f32 / 7.0, i as f32 * 0.3), |_| 0.9);
                for i in 0..n {
                    // Open only where the stalk comes in.
                    let h = 1.0 - 1.86 * (i as f32 + 0.5) / n as f32;
                    let way = (dir * h + ring(spin + i as f32 * GOLDEN) * (1.0 - h * h).max(0.0).sqrt()).normalize_or(dir);
                    // Below the flat sides of the core.
                    let deep = core * rng.range(0.70, 0.80);
                    seats.push(Seat { at: mid + way * deep, dir: (way + rng.unit_vec3() * 0.12).normalize(), size: rng.range(0.88, 1.08) });
                }
            }
            BearHead::Cone | BearHead::Spike => {
                let axis = bow(hub, dir, hub + (dir + rng.unit_vec3() * 0.10).normalize() * long, dir, 6);
                let r = thin.max(long * 0.008);
                self.stick(&mut t.wood, &axis, r, r * 0.5, green);
                for i in 0..n {
                    let u = (i as f32 + 0.5) / n as f32;
                    // A cone is widest a little above its foot, so more flowers stand there.
                    let u = if b.head == BearHead::Cone { 1.0 - (1.0 - u).sqrt() } else { u };
                    let (p, d) = seat(&axis, 0.04 + 0.96 * u);
                    let half = match b.head {
                        BearHead::Cone => wide * 0.5 * (1.0 - u).powf(0.8) * (u * 9.0 + 0.45).min(1.0),
                        _ => wide * 0.5 * (1.0 - 0.4 * u * u),
                    };
                    let out = d.any_orthonormal_vector();
                    let out = (out * (spin + i as f32 * GOLDEN).cos() + d.cross(out) * (spin + i as f32 * GOLDEN).sin()).normalize();
                    let deep = if b.head == BearHead::Cone { rng.range(0.55, 1.0) } else { rng.range(0.9, 1.05) };
                    let off = out * (half - b.length).max(0.0004) * deep + d * (half * 0.25);
                    let stalked = (half - b.length) > 0.002;
                    // Without a stalk of its own a flower sits on the axis.
                    let at = p + if stalked { off } else { off.clamp_length_max(0.0006) };
                    if stalked && !self.draft {
                        add_tube(&mut t.wood, &[p, at], &[thin * 0.6, thin * 0.6], green, green, 3, 0, false);
                    }
                    // Flowers open from the foot up; the last ones are still small.
                    let size = (1.15 - u).min(1.0) * rng.range(0.85, 1.08);
                    let dir = if b.hang { out * 0.6 - Vec3::Y * 0.5 } else { out + d * (0.25 + 0.6 * u) };
                    seats.push(Seat { at, dir: (dir + rng.unit_vec3() * 0.12).normalize_or(out), size });
                }
            }
        }
        for s in seats {
            self.organ(b, t, s, rng);
        }
    }

    fn organ(&self, b: &ShrubBears, t: &mut Twig, s: Seat, rng: &mut LineageRng) {
        let mut color = v(b.color);
        if let Some(other) = b.other_color {
            color = color.lerp(v(other), rng.next_f32());
        }
        let color = color * rng.range(0.90, 1.08);
        let m = &mut t.accent;
        let (long, wide) = (b.length * s.size, b.width * s.size);
        if b.sepals > 0 {
            self.scales(b, m, &s, rng);
        }
        match b.kind {
            BearKind::Flower => self.petals(b, m, &s, color, rng),
            BearKind::Bell => bell(m, s.at, s.dir, long, wide, color, b.inner_color.map_or(color, v)),
            BearKind::Lipped => lipped(b, m, &s, color, rng),
            BearKind::Pea => pea(m, s.at, s.dir, wide, color, b.inner_color.map_or(color * 0.85, v)),
            BearKind::Berry if b.drupelets > 0 => {
                for i in 0..b.drupelets {
                    let h = 1.0 - 1.9 * (i as f32 + 0.5) / b.drupelets as f32;
                    let way = s.dir * h + around(s.dir, i as f32 * GOLDEN) * (1.0 - h * h).max(0.0).sqrt();
                    let r = wide * 1.15 / (b.drupelets as f32).sqrt();
                    let at = s.at + s.dir * (long * 0.5) + s.dir * (way.dot(s.dir) * (long * 0.5 - r)) + (way - s.dir * way.dot(s.dir)) * (wide * 0.5 - r * 0.8);
                    bead(m, at - way * r, way, r * 2.0, r, color * rng.range(0.8, 1.2), 5);
                }
            }
            BearKind::Berry => berry(b, m, s.at, s.dir, [long, wide], color, self.draft),
            BearKind::Catkin => catkin(m, s.at, s.dir, [long, wide], color, v(b.center_color), self.draft, rng),
            BearKind::Pod => pod(b, m, s.at, s.dir, [long, wide], color, self.draft, rng),
            BearKind::Bristle => {
                let (r, foot) = (wide * 0.5, b.inner_color.map_or(color, v));
                let end = s.at + s.dir * long;
                let sides = if wide > 0.002 { 5 } else { 3 };
                add_tube(m, &[s.at, s.at.lerp(end, 0.22), s.at.lerp(end, 0.8), end], &[r, r, r * 0.95, r * 0.12], foot, color, sides, 2, true);
                if b.stamens > 0 {
                    bead(m, end - s.dir * r, s.dir, r * 7.0, r * 2.4, v(b.center_color), 4);
                }
            }
            BearKind::Lantern => lantern(b, m, &s, [long, wide], color, self.draft),
        }
    }

    fn scales(&self, b: &ShrubBears, m: &mut MeshData, s: &Seat, rng: &mut LineageRng) {
        let green = v(b.stalk_color) * 1.15;
        let wrap = matches!(b.kind, BearKind::Berry);
        let r = if wrap { b.width * 0.5 * s.size } else { b.width * 0.03 };
        for i in 0..b.sepals {
            let out = around(s.dir, i as f32 * TAU / b.sepals as f32 + rng.range(-0.15, 0.15));
            let side = s.dir.cross(out);
            let long = b.sepal * rng.range(0.85, 1.15);
            // Round a nut they hug it; under a flower they spread.
            let rows: Vec<Row> = [(0.0f32, 0.5f32), (0.4, 1.0), (0.75, 0.7), (1.0, 0.0)].iter().map(|(t, w)| {
                let q = t * long;
                let at = if wrap {
                    let h = (q / b.length.max(1e-4)).min(1.3);
                    s.at + s.dir * (q - 0.0004) + out * (r * ((h.min(1.0) * PI).sin().max(0.0).powf(0.5) * 1.12 + 0.15 + 0.35 * (h - 0.8).max(0.0)))
                } else {
                    let a = (b.open * 1.05).to_radians().min(1.9);
                    s.at + s.dir * (q * a.cos() - 0.0006) + out * (r * 0.5 + q * a.sin())
                };
                let half = w * long * if wrap { TAU * r / b.sepals as f32 / long * 0.62 } else { 0.20 };
                Row { at, side, up: out, left: half, right: half }
            }).collect();
            let tone = green * rng.range(0.85, 1.15);
            lamina(m, &rows, 0.1, 2, |t, _| tone * (0.9 + 0.2 * t), |_| 0.9);
        }
    }

    /// Petals round a centre. A flower less than a centimetre wide gets two triangles for each petal.
    fn petals(&self, b: &ShrubBears, m: &mut MeshData, s: &Seat, color: Vec3, rng: &mut LineageRng) {
        let (d, tube) = (s.dir, (b.length * s.size).max(0.0));
        let inner = b.inner_color.map_or(color, v);
        let reach = b.width * 0.5 * s.size;
        let throat = s.at + d * tube;
        if tube > 0.0012 {
            let r = (reach * 0.16).max(0.0004);
            add_tube(m, &[s.at, s.at.lerp(throat, 0.6), throat + d * r * 0.4], &[r * 0.6, r * 0.8, r * 1.35], inner * 0.9, inner, if reach > 0.01 { 7 } else { 4 }, 2, false);
        }
        let spin = rng.range(0.0, TAU);
        let small = b.width < 0.012 || self.draft;
        for layer in 0..b.rings.max(1) {
            let deep = layer as f32 / b.rings.max(1) as f32;
            let open = (b.open * (1.0 - 0.72 * deep)).to_radians();
            let long = reach / open.sin().clamp(0.5, 1.0) * (1.0 - 0.35 * deep);
            for i in 0..b.petals {
                let a = spin + (i as f32 + layer as f32 * 0.5) * TAU / b.petals as f32 + rng.range(-0.06, 0.06);
                let out = around(d, a);
                let side = d.cross(out);
                let half = long * b.petal_width * 0.5;
                if small {
                    let way = d * open.cos() + out * open.sin();
                    let (v0, up) = (m.positions.len() as u32, d * open.sin() - out * open.cos());
                    let mid = throat + way * (long * 0.62);
                    for (p, q) in [(throat, 0.0), (mid + side * half, 0.6), (throat + way * long, 1.0), (mid - side * half, 0.6)] {
                        m.positions.push(p);
                        m.normals.push(up);
                        m.uvs.push(Vec2::new(0.5 + q * 0.3, q));
                        m.colors.push(inner.lerp(color, (q * 1.7).min(1.0)));
                        m.wind_weights.push(0.9);
                        m.mat_ids.push(2);
                    }
                    m.indices.extend([v0, v0 + 1, v0 + 2, v0, v0 + 2, v0 + 3]);
                    continue;
                }
                let bend = rng.range(-0.15, 0.45);
                let mut p = throat + out * (reach * 0.05);
                let shape: &[f32] = if b.petal_width < 0.45 { &[0.5, 0.85, 1.0, 0.8, 0.3] } else { &[0.28, 0.74, 1.0, 0.98, 0.62] };
                let last = (shape.len() - 1) as f32;
                let rows: Vec<Row> = shape.iter().enumerate().map(|(k, w)| {
                    let a = open + bend * (k as f32 / last - 0.3) * (1.0 - deep);
                    let way = d * a.cos() + out * a.sin();
                    if k > 0 {
                        p += way * (long / last);
                    }
                    let ruffle = side * (rng.signed() * half * 0.05);
                    Row { at: p + ruffle, side, up: d * a.sin() - out * a.cos(), left: half * w * rng.range(0.94, 1.06), right: half * w * rng.range(0.94, 1.06) }
                }).collect();
                let tone = color * rng.range(0.93, 1.05);
                lamina(m, &rows, 0.16, 2, |t, _| if t < 0.3 { inner } else { inner.lerp(tone, ((t - 0.25) * 4.0).min(1.0)) }, |_| 0.9);
            }
        }
        let centre = v(b.center_color);
        if b.stamens == 0 {
            if !self.draft {
                let r = (reach * 0.14).max(0.0004);
                bead(m, throat - d * r * 0.3, d, r * 1.5, r, centre, 4);
            }
            return;
        }
        let n = if self.draft { 3 } else { b.stamens };
        for i in 0..n {
            let q = ((i as f32 + 0.5) / n as f32).sqrt() * 0.95;
            let way = d * q.cos() + around(d, i as f32 * GOLDEN) * q.sin();
            let long = b.stamen * s.size * rng.range(0.75, 1.1);
            let r = (long * 0.022).clamp(0.00016, 0.0006);
            let end = throat + way * long;
            let pale = color.lerp(centre, 0.25);
            add_tube(m, &[throat, end], &[r, r * 0.8], pale, pale, 3, 2, false);
            bead(m, end - way * r, way, r * 5.0, r * 2.4, centre * rng.range(0.85, 1.15), 4);
        }
    }
}

/// An urn that hangs from its foot, its mouth a little turned out.
fn bell(m: &mut MeshData, at: Vec3, d: Vec3, long: f32, wide: f32, color: Vec3, mouth: Vec3) {
    let rows = [(0.05f32, 0.55f32), (0.35, 1.0), (0.70, 0.86), (0.90, 0.52), (1.0, 0.72)];
    let point = |i: usize, k: usize| at + d * (long * rows[i].0) + around(d, k as f32 * TAU / 7.0) * (wide * 0.5 * rows[i].1);
    let shade = |i: usize, _: usize| color.lerp(mouth, [0.9, 0.3, 0.0, 0.3, 0.7][i]);
    shell(m, 5, 7, [at, at + d * (long * 0.92)], 2, point, shade, |i, k| Vec2::new(k as f32 / 7.0, rows[i].0), |_| 0.9);
}

/// Row places along a line, their widths given as shares of `half`.
fn petal_rows(pts: &[Vec3], side: Vec3, half: f32, widths: &[f32]) -> Vec<Row> {
    pts.iter().zip(widths).enumerate().map(|(i, (p, w))| {
        let d = if i + 1 < pts.len() { pts[i + 1] - *p } else { *p - pts[i - 1] }.normalize_or(Vec3::Y);
        Row { at: *p, side, up: side.cross(d).normalize_or(Vec3::Y), left: half * w, right: half * w }
    }).collect()
}

fn lipped(b: &ShrubBears, m: &mut MeshData, s: &Seat, color: Vec3, rng: &mut LineageRng) {
    let (long, wide) = (b.length * s.size, b.width * s.size);
    let up = (Vec3::Y - s.dir * s.dir.y).normalize_or(s.dir.any_orthonormal_vector());
    let side = s.dir.cross(up).normalize_or(Vec3::X);
    let tube = long * 0.62;
    let throat = s.at + s.dir * tube - up * (long * 0.05);
    let pipe = bow(s.at, (s.dir + up * 0.25).normalize(), throat, (s.dir - up * 0.2).normalize(), 3);
    let r = wide * 0.13;
    add_tube(m, &pipe, &[r * 0.15, r * 0.7, r * 0.9, r * 1.5], b.inner_color.map_or(color, v), color, 5, 2, false);
    let lobe = long - tube;
    // Both lips start in the wall of the tube, a little way down it.
    let wall = |out: Vec3| throat - s.dir * (r * 0.5) + out * (r * 1.3);
    let hood = bow(wall(up), (s.dir + up * 0.5).normalize(), throat + s.dir * (lobe * 0.45) + up * (lobe * 0.95), (up - s.dir * 0.8).normalize(), 4);
    lamina(m, &petal_rows(&hood, side, wide * 0.32, &[0.45, 0.85, 1.0, 0.9, 0.45]), -0.2, 2, |_, _| color, |_| 0.9);
    let lip = bow(wall(-up), s.dir, throat + s.dir * (lobe * 0.75) - up * (lobe * 0.95), (-up - s.dir * 0.5).normalize(), 4);
    lamina(m, &petal_rows(&lip, side, wide * 0.36, &[0.35, 0.55, 1.0, 1.0, 0.5]), 0.2, 2, |t, _| color * (1.08 - 0.1 * t), |_| 0.9);
    // Stamens stand on the lower wall of the tube.
    let root = pipe[2] - up * (r * 0.8);
    for i in 0..b.stamens {
        let fan = side * ((i as f32 - (b.stamens - 1) as f32 * 0.5) * 0.22);
        let end = throat + (s.dir * 0.95 + up * 0.25 + fan) * (b.stamen * s.size) * rng.range(0.9, 1.1);
        let line = bow(root, (s.dir + up * 0.6 + fan).normalize(), end, (s.dir - up * 0.5).normalize(), 3);
        let r = (long * 0.012).clamp(0.00016, 0.0005);
        let tone = color.lerp(Vec3::splat(0.7), 0.4);
        add_tube(m, &line, &[r, r, r, r * 2.2], tone, v(b.center_color), 3, 2, true);
    }
}

/// A banner that stands up, two wings that hold the keel between them, and a green cup behind.
fn pea(m: &mut MeshData, at: Vec3, d: Vec3, wide: f32, color: Vec3, keel: Vec3) {
    let up = (Vec3::Y - d * d.y).normalize_or(d.any_orthonormal_vector());
    let side = d.cross(up).normalize_or(Vec3::X);
    let foot = at + d * (wide * 0.16);
    let banner = bow(foot, (d + up * 0.3).normalize(), at + d * (wide * 0.40) + up * (wide * 0.85), (up - d * 0.35).normalize(), 5);
    lamina(m, &petal_rows(&banner, side, wide * 0.46, &[0.22, 0.62, 0.96, 1.0, 0.86, 0.46]), -0.22, 2, |t, across| color * (0.90 + 0.12 * t - 0.10 * (1.0 - across.abs()) * (1.0 - t)), |_| 0.9);
    let boat = bow(foot, d, at + d * (wide * 0.92) - up * (wide * 0.14), (d + up * 0.6).normalize(), 4);
    let mut rows = petal_rows(&boat, side, wide * 0.20, &[0.3, 0.8, 1.0, 0.8, 0.3]);
    rows.iter_mut().for_each(|r| r.up = -up);
    lamina(m, &rows, 0.9, 2, |_, _| keel, |_| 0.9);
    for s in [-1.0, 1.0] {
        let wing = bow(foot + side * (s * wide * 0.07), (d + side * (s * 0.35)).normalize(), at + d * (wide * 0.98) + side * (s * wide * 0.17) + up * (wide * 0.02), (d + up * 0.25).normalize(), 4);
        lamina(m, &petal_rows(&wing, (up - side * (s * 0.35)).normalize(), wide * 0.19, &[0.30, 0.75, 1.0, 0.95, 0.45]), 0.15, 2, |t, _| color * (0.88 + 0.10 * t), |_| 0.9);
    }
    let cup = [at - d * (wide * 0.04), at + d * (wide * 0.08), at + d * (wide * 0.26)];
    add_tube(m, &cup, &[wide * 0.05, wide * 0.11, wide * 0.12], Vec3::new(0.16, 0.22, 0.07), Vec3::new(0.20, 0.26, 0.08), 6, 2, false);
}

/// How far the poles of a ribbed fruit sink in, as a share of its length.
const DIP: f32 = 0.07;

fn berry(b: &ShrubBears, m: &mut MeshData, at: Vec3, d: Vec3, [long, wide]: [f32; 2], color: Vec3, draft: bool) {
    let sides = if draft { 5 } else if b.ribs > 0 { (b.ribs * 4) as usize } else if wide > 0.012 { 10 } else { 7 };
    let rings = if draft { 3 } else if wide > 0.05 { 14 } else if wide > 0.008 { 6 } else { 4 };
    let tip = b.inner_color.map_or(color, v);
    let (x, z) = d.any_orthonormal_pair();
    let point = |i: usize, k: usize| {
        let h = (i as f32 + 0.5) / rings as f32;
        let a = k as f32 * TAU / sides as f32;
        let r = (h * PI).sin().powf(if b.ribs > 0 { 0.62 } else { 0.9 }) * wide * 0.5;
        let groove = if b.ribs > 0 { 1.0 - 0.13 * (0.5 + 0.5 * (a * b.ribs as f32).cos()).powi(3) } else { 1.0 };
        // The poles of a ribbed fruit sink in.
        let y = 0.5 - 0.5 * (h * PI).cos() * if b.ribs > 0 { 0.94 } else { 1.0 };
        at + d * (long * y) + (x * a.cos() + z * a.sin()) * (r * groove)
    };
    let shade = |i: usize, k: usize| {
        let h = (i as f32 + 0.5) / rings as f32;
        let a = k as f32 * TAU / sides as f32;
        let dark = if b.ribs > 0 { 1.0 - 0.35 * (0.5 + 0.5 * (a * b.ribs as f32).cos()).powi(4) } else { 1.0 };
        color.lerp(tip, ((h - 0.80) * 8.0).clamp(0.0, 1.0)) * dark
    };
    let dip = if b.ribs > 0 { DIP } else { 0.0 };
    let ends = [at + d * (long * dip), at + d * (long * (1.0 - dip))];
    shell(m, rings, sides, ends, 2, point, shade, |i, k| Vec2::new(k as f32 / sides as f32, i as f32 / rings as f32), |_| 0.9);
}

#[allow(clippy::too_many_arguments)]
fn catkin(m: &mut MeshData, at: Vec3, d: Vec3, [long, wide]: [f32; 2], color: Vec3, pollen: Vec3, draft: bool, rng: &mut LineageRng) {
    let (rings, sides) = if draft { (5, 4) } else { (((long / (wide * 0.32)) as usize).clamp(8, 40), 7) };
    let bend = around(d, rng.range(0.0, TAU)) * (long * 0.08);
    let bumps: Vec<f32> = (0..rings * sides).map(|_| rng.range(0.78, 1.15)).collect();
    let point = |i: usize, k: usize| {
        let h = (i as f32 + 0.5) / rings as f32;
        let a = (k as f32 + 0.5 * (i % 2) as f32) * TAU / sides as f32;
        let r = wide * 0.5 * (h * PI).sin().max(0.0).powf(0.35) * (if i.is_multiple_of(2) { 0.86 } else { 1.06 }) * bumps[i * sides + k];
        at + d * (long * h) + bend * (h * h) + around(d, a) * r
    };
    let shade = |i: usize, k: usize| color.lerp(pollen, ((bumps[i * sides + k] - 0.86) * 4.0).clamp(0.0, 1.0)) * if i.is_multiple_of(2) { 0.85 } else { 1.08 };
    shell(m, rings, sides, [at, at + d * long + bend], 2, point, shade, |i, k| Vec2::new(k as f32 / sides as f32, i as f32 * 0.1), |_| 0.9);
}

/// A flat pod, pinched between its seeds when it has `ribs`.
#[allow(clippy::too_many_arguments)]
fn pod(b: &ShrubBears, m: &mut MeshData, at: Vec3, d: Vec3, [long, wide]: [f32; 2], color: Vec3, draft: bool, rng: &mut LineageRng) {
    let seeds = b.ribs.max(1) as usize;
    let rings = if draft { 5 } else { (seeds * 5).clamp(8, 90) };
    let (x, z) = d.any_orthonormal_pair();
    let (phase, bend) = (rng.range(0.0, TAU), rng.range(-0.06, 0.06));
    let point = |i: usize, k: usize| {
        let h = (i as f32 + 0.5) / rings as f32;
        let a = k as f32 * TAU / 8.0;
        let seed = (h * seeds as f32 * PI).sin().abs();
        let half = wide * 0.5 * (h * PI).sin().powf(0.3) * if seeds > 1 { 0.68 + 0.32 * seed.powf(0.6) } else { 1.0 };
        let turn = phase + b.twist * TAU * h;
        let (p, q) = (a.cos() * half, a.sin() * half * (0.12 + 0.12 * seed));
        at + d * (long * h) + x * (p * turn.cos() - q * turn.sin() + bend * long * h * h) + z * (p * turn.sin() + q * turn.cos())
    };
    let shade = |i: usize, k: usize| color * (0.9 + 0.14 * (i as f32 * 1.3 + k as f32).sin());
    shell(m, rings, 8, [at, at + d * long + x * (bend * long)], 2, point, shade, |i, k| Vec2::new(k as f32 / 8.0, i as f32 / rings as f32), |_| 0.9);
}

/// Ribs from a shoulder under the stalk to a round mouth, a skin between them, and a spindle of seeds inside. Without `petals`
/// the skin is gone.
fn lantern(b: &ShrubBears, m: &mut MeshData, s: &Seat, [long, wide]: [f32; 2], color: Vec3, draft: bool) {
    let d = s.dir;
    let profile = [(0.0f32, 0.05f32), (0.04, 0.20), (0.14, 0.34), (0.30, 0.52), (0.50, 0.78), (0.68, 0.98), (0.78, 1.0), (0.88, 0.86), (0.96, 0.52), (1.0, 0.36)];
    let ribs = b.ribs.max(3) as usize;
    let per = if draft { 1 } else { 3 };
    let sides = ribs * per;
    let (x, z) = d.any_orthonormal_pair();
    let dark = b.inner_color.map_or(Vec3::splat(0.03), v);
    let place = |i: usize, a: f32, push: f32| {
        let (h, r) = profile[i];
        s.at + d * (long * h) + (x * a.cos() + z * a.sin()) * (wide * 0.5 * r + push)
    };
    if b.petals > 0 {
        // Skin bulges a little between the ribs. Seen from below through the mouth, its inner side closes it.
        for inner in [false, true] {
            let (v0, i0) = (m.positions.len(), m.indices.len());
            for (i, ring) in profile.iter().enumerate() {
                for k in 0..=sides {
                    let a = k as f32 * TAU / sides as f32;
                    let between = (k % per) as f32 / per as f32;
                    let puff = (between * PI).sin() * wide * 0.022 - if inner { 0.0012 } else { 0.0 };
                    m.positions.push(place(i, a, puff));
                    m.normals.push(Vec3::ZERO);
                    m.uvs.push(Vec2::new(k as f32 / sides as f32, ring.0));
                    let near = if k % per == 0 { 0.72 } else { 1.0 };
                    m.colors.push(color * (near * if inner { 0.65 } else { 0.82 + 0.25 * ring.1 }));
                    m.wind_weights.push(0.9);
                    m.mat_ids.push(2);
                }
            }
            let w = sides + 1;
            for (i, ring) in profile.iter().enumerate().take(profile.len() - 1) {
                for k in 0..sides {
                    let [a, c, e, f] = [i * w + k, i * w + k + 1, (i + 1) * w + k + 1, (i + 1) * w + k].map(|q| (v0 + q) as u32);
                    let t = [[a, c, e], [a, e, f]];
                    let out = (m.positions[a as usize] - s.at - d * (long * ring.0)).normalize_or(x);
                    for t in t {
                        let [p, q, r] = t.map(|q| m.positions[q as usize]);
                        let away = (q - p).cross(r - p).dot(out) > 0.0;
                        m.indices.extend(if away != inner { t } else { [t[0], t[2], t[1]] });
                    }
                }
            }
            crate::parts::smooth_normals(m, v0, i0);
        }
    }
    for k in 0..ribs {
        let a = k as f32 * TAU / ribs as f32;
        let line: Vec<Vec3> = (0..profile.len()).map(|i| place(i, a, 0.0)).collect();
        add_tube(m, &line, &vec![wide * 0.011; line.len()], dark, dark, 4, 2, true);
    }
    let mouth: Vec<Vec3> = (0..=16).map(|k| place(profile.len() - 1, k as f32 * TAU / 16.0, 0.0)).collect();
    add_tube(m, &mouth, &[wide * 0.012; 17], dark, dark, 4, 2, false);
    let spindle = s.at + d * (long * 0.10);
    // Its cord goes on into it.
    add_tube(m, &[s.at, spindle + d * (long * 0.03)], &[wide * 0.01; 2], dark, dark, 4, 2, false);
    let rows = [(0.05f32, 0.3f32), (0.3, 0.9), (0.6, 1.0), (0.9, 0.4)];
    let body = |i: usize, k: usize| spindle + d * (long * 0.66 * rows[i].0) + around(d, k as f32 * TAU / 7.0) * (wide * 0.13 * rows[i].1);
    shell(m, 4, 7, [spindle, spindle + d * (long * 0.66)], 2, body, |i, k| dark * (1.0 + 0.6 * ((i + k) % 2) as f32), |i, k| Vec2::new(k as f32 / 7.0, i as f32 * 0.3), |_| 0.9);
}
