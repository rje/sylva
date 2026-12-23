//! Opaque 3D leaf blades, needles and cones.
//!
//! Blades are outline-driven: every row is a (left edge, midrib, right edge) triple whose edge points may
//! slide along the blade, so real lobes and teeth cost a handful of triangles instead of a dense grid.
//! Veins and relief belong to the normal map.

use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use glam::FloatExt;
use sylva_core::{LeafShape, LineageRng, MeshData};

/// Build one opaque leaf (or needle cluster) in local space: base at the origin, growing along `+Z`,
/// upper surface facing `+Y`.
pub fn build_opaque_leaf(
    shape: LeafShape,
    length: f32,
    width: f32,
    curl: f32,
    fold: f32,
    tint_var: Vec3,
    draft: bool,
) -> MeshData {
    match shape {
        LeafShape::PineNeedleFascicle => build_pine_fascicle(length * 0.78, width * 0.56, tint_var, draft),
        LeafShape::SpruceNeedleSpray => build_spruce_needles(length * 0.58, width * 0.36, tint_var, draft),
        LeafShape::CypressScale => build_cypress_scale_spray(length * 0.96, width, tint_var, draft),
        LeafShape::MaplePalmate => build_maple_palmate_leaf(length, width, curl, fold, tint_var, draft),
        LeafShape::IvyLobed => build_blade(&outline(shape, draft), 0.14, length, width * 1.15, curl * 0.6, fold * 0.45, tint_var, draft),
        LeafShape::BuxusOval => build_blade(&outline(shape, draft), 0.08, length, width, curl * 0.65, fold * 0.72, tint_var, draft),
        LeafShape::OakLobed => build_blade(&outline(shape, draft), 0.07, length, width, curl, fold, tint_var, draft),
        LeafShape::BirchSerrate => build_blade(&outline(shape, draft), 0.18, length, width, curl, fold, tint_var, draft),
        LeafShape::WillowLanceolate => build_blade(&outline(shape, draft), 0.06, length, width, curl, fold, tint_var, draft),
        LeafShape::OliveNarrow | LeafShape::RhododendronOblong => {
            build_blade(&outline(shape, draft), 0.08, length, width, curl, fold, tint_var, draft)
        }
    }
}

/// One outline row: position on the midrib, position of the edge point along the blade, half width (0..1).
type Row = (f32, f32, f32);

fn outline(shape: LeafShape, draft: bool) -> Vec<Row> {
    let smooth = |n: usize, f: &dyn Fn(f32) -> f32| -> Vec<Row> {
        (1..n)
            .map(|i| {
                // Cluster rows towards base and tip where the outline curves most.
                let t = i as f32 / n as f32;
                let t = 0.5 - 0.5 * (t * PI).cos() * (0.55 + 0.45 * (2.0 * t - 1.0).abs());
                (t, t, f(t))
            })
            .collect()
    };
    match shape {
        LeafShape::OakLobed if draft => smooth(6, &|t| (t * PI).sin().powf(0.6) * (0.45 + 0.6 * t).min(0.95)),
        LeafShape::OakLobed => {
            // Quercus robur: tiny basal auricles, four rounded forward-leaning lobes per side, widest at 60 %.
            let mut r = vec![(0.035, 0.015, 0.17), (0.09, 0.085, 0.13)];
            for (z, w, sinus) in [(0.215, 0.50, 0.25), (0.385, 0.80, 0.40), (0.560, 1.0, 0.50), (0.735, 0.84, 0.44)] {
                r.push((z - 0.048, z - 0.044, w * 0.80));
                r.push((z - 0.018, z - 0.008, w * 0.98));
                r.push((z + 0.016, z + 0.030, w * 0.97));
                r.push((z + 0.044, z + 0.056, w * 0.76));
                r.push((z + 0.080, z + 0.084, sinus));
            }
            r.extend([(0.865, 0.875, 0.52), (0.915, 0.93, 0.48), (0.965, 0.98, 0.26)]);
            r
        }
        LeafShape::BirchSerrate => {
            // Rhombic-ovate with an acuminate tip; each tooth is one long and one short edge.
            let w = |t: f32| ((t / 0.30).min(1.0) * PI * 0.5).sin().powf(0.75) * (1.0 - ((t - 0.30).max(0.0) / 0.70).powf(0.95)).max(0.0);
            if draft {
                return smooth(6, &w);
            }
            let teeth = 8;
            let mut r = vec![(0.03, 0.02, 0.25)];
            for i in 0..teeth {
                let t0 = 0.07 + 0.86 * i as f32 / teeth as f32;
                let dt = 0.86 / teeth as f32;
                r.push((t0 + dt * 0.45, t0 + dt * 0.70, (w(t0 + dt * 0.5) * 1.06).max(0.05)));
                r.push((t0 + dt * 0.75, t0 + dt * 0.78, (w(t0 + dt * 0.8) * 0.90).max(0.04)));
            }
            r
        }
        LeafShape::IvyLobed => {
            // Hedera helix: cordate base, two spreading lateral lobes, broad central lobe.
            vec![
                (0.04, -0.06, 0.34),
                (0.10, 0.02, 0.62),
                (0.18, 0.16, 0.74),
                (0.27, 0.36, 1.0),
                (0.40, 0.45, 0.62),
                (0.55, 0.56, 0.52),
                (0.72, 0.73, 0.42),
                (0.88, 0.89, 0.20),
            ]
        }
        LeafShape::WillowLanceolate => smooth(if draft { 4 } else { 7 }, &|t| (t * PI).sin().powf(0.75) * (1.0 - 0.15 * t)),
        LeafShape::OliveNarrow => smooth(if draft { 4 } else { 6 }, &|t| (t * PI).sin().powf(0.70) * 0.78),
        LeafShape::BuxusOval => smooth(if draft { 4 } else { 6 }, &|t| (t * PI).sin().powf(0.46) * (0.94 + 0.08 * (1.0 - t))),
        _ => smooth(if draft { 5 } else { 8 }, &|t| (t * PI).sin().powf(0.58)),
    }
}

fn push_vert(m: &mut MeshData, p: Vec3, uv: Vec2, c: Vec3, wind: f32) {
    m.positions.push(p);
    m.normals.push(Vec3::Y);
    m.uvs.push(uv);
    m.colors.push(c);
    m.wind_weights.push(wind);
    m.mat_ids.push(1);
}

/// Oak leaf: widest above the middle, with rounded lobes that never mirror left to right.
/// `lobes` a side, and a stalk `petiole` times as long as the blade.
pub fn lobed_leaf(rng: &mut LineageRng, length: f32, width: f32, lobes: f32, petiole: f32, tint: Vec3, draft: bool) -> MeshData {
    let (curl, fold) = (rng.range(0.02, 0.22), rng.range(0.10, 0.38));
    if draft {
        return build_blade(&outline(LeafShape::OakLobed, true), petiole, length, width, curl, fold, tint, true);
    }
    let lobes = (lobes + rng.range(-0.5, 0.5)).round().max(2.0) as u32;
    let wide = |z: f32| ((z / 0.62).min(1.0) * PI * 0.5).sin().powf(1.15) * (1.0 - ((z - 0.62).max(0.0) / 0.38).powi(2) * 0.42);
    let mut side = || -> Vec<(f32, f32)> {
        // Small ears at the base.
        let mut e = vec![(0.012, 0.13 * rng.range(0.7, 1.4)), (0.07, 0.10)];
        for k in 0..lobes {
            let gap = 0.76 / lobes as f32;
            let z = 0.10 + gap * (k as f32 + 0.62) + rng.range(-0.16, 0.16) * gap;
            let w = wide(z) * rng.range(0.86, 1.08);
            // Round heads that lean toward the tip, with narrower rounded bays between them.
            let bay = rng.range(0.44, 0.60);
            for (x, h) in [(-0.90, 0.04), (-0.72, 0.42), (-0.50, 0.76), (-0.18, 0.97), (0.16, 1.0), (0.46, 0.84), (0.66, 0.50), (0.76, 0.12)] {
                e.push((z + gap * 0.5 * (x + 0.22 * h), w * (bay + (1.0 - bay) * h)));
            }
        }
        e.extend([(0.900, 0.44 * rng.range(0.9, 1.1)), (0.945, 0.37), (0.978, 0.20)]);
        // Keep the edge running forward where neighbouring lobes were pushed together.
        for i in 1..e.len() {
            e[i].0 = e[i].0.max(e[i - 1].0 + 0.004).min(0.985);
        }
        e
    };
    let (l, r) = (side(), side());
    let n = l.len();
    // Lobes ride a little higher than the bays between them.
    let wave = |i: usize| if (2..n - 2).contains(&i) { [-0.10, 0.0, 0.06, 0.10, 0.10, 0.06, 0.0, -0.08][(i - 2) % 8] } else { 0.0 };
    let rows: Vec<Edges> = (0..n).map(|i| Edges { wave: wave(i), mid: (0.02 + 0.95 * i as f32 / (n - 1) as f32).lerp((l[i].0 + r[i].0) * 0.5, 0.75), sides: [l[i], r[i]] }).collect();
    build_blade_edges(&rows, 8, petiole, length, width, curl, fold, tint, false)
}

/// A cross-section whose two margins need not mirror each other: (position along the blade, half width).
struct Edges {
    mid: f32,
    /// How far the margin stands out of the leaf's plane, relative to the half width and the fold.
    wave: f32,
    sides: [(f32, f32); 2],
}

#[allow(clippy::too_many_arguments)]
fn build_blade(rows: &[Row], petiole: f32, length: f32, width: f32, curl: f32, fold: f32, tint: Vec3, draft: bool) -> MeshData {
    let rows: Vec<Edges> = rows.iter().enumerate().map(|(i, &(mid, along, w))| Edges { mid, wave: if i % 2 == 0 { 0.10 } else { -0.05 }, sides: [(along, w); 2] }).collect();
    build_blade_edges(&rows, 1, petiole, length, width, curl, fold, tint, draft)
}

/// Curved, folded blade from an outline, plus a slender 3-sided petiole. The midrib gets a vertex every `rib` rows.
#[allow(clippy::too_many_arguments)]
fn build_blade_edges(rows: &[Edges], rib: usize, petiole: f32, length: f32, width: f32, curl: f32, fold: f32, tint: Vec3, draft: bool) -> MeshData {
    let mut m = MeshData::default();
    let pet = length * petiole;
    let arch = |t: f32| (t.clamp(0.0, 1.0) * PI).sin() * length * 0.09 - t * t * length * curl;
    push_vert(&mut m, Vec3::new(0.0, 0.0, pet), Vec2::new(0.5, 0.0), tint * 0.90, 0.75);
    // Left margin, right margin, then the midrib they are stitched to.
    let n = rows.len();
    for side in [-1.0f32, 1.0] {
        for row in rows {
            let tm = row.mid;
            let (along, w) = row.sides[usize::from(side > 0.0)];
            let hw = (width * 0.5 * w).max(length * 0.004);
            let lift = hw * fold * (0.55 + 0.45 * (tm * PI).sin()) + row.wave * hw * fold * side;
            let uv = Vec2::new((side * hw / width.max(1e-4) + 0.5).clamp(0.02, 0.98), along.clamp(0.0, 1.0));
            push_vert(&mut m, Vec3::new(side * hw, arch(along) + lift, pet + along * length), uv, tint, 0.75 + 0.25 * tm);
        }
    }
    let ribs: Vec<usize> = (0..n - 1).step_by(rib).chain([n - 1]).collect();
    let rib0 = m.positions.len() as u32;
    for &r in &ribs {
        let tm = rows[r].mid;
        push_vert(&mut m, Vec3::new(0.0, arch(tm), pet + tm * length), Vec2::new(0.5, tm), tint * 0.95, 0.75 + 0.25 * tm);
    }
    let tip = m.positions.len() as u32;
    push_vert(&mut m, Vec3::new(0.0, arch(1.0), pet + length), Vec2::new(0.5, 1.0), tint * 1.03, 1.0);
    for (edge, flip) in [(1u32, false), (1 + n as u32, true)] {
        let mut tri = |a: u32, b: u32, c: u32| m.indices.extend(if flip { [a, c, b] } else { [a, b, c] });
        tri(0, edge, rib0);
        for (k, w) in ribs.windows(2).enumerate() {
            let (here, next) = (rib0 + k as u32, rib0 + k as u32 + 1);
            let turn = (w[0] + w[1]).div_ceil(2);
            for r in w[0]..w[1] {
                tri(edge + r as u32, edge + r as u32 + 1, if r < turn { here } else { next });
                if r + 1 == turn {
                    tri(edge + r as u32 + 1, next, here);
                }
            }
        }
        tri(edge + n as u32 - 1, tip, tip - 1);
    }
    m.recompute_normals();
    if !draft {
        add_petiole(&mut m, pet, (width * 0.022).clamp(0.0008, 0.0028), tint * 0.45 + Vec3::new(0.06, 0.05, 0.028), Vec2::new(0.5, 0.04));
    }
    m
}

/// Closed 3-sided petiole from inside the twig to just past the blade base (8 triangles), textured with one point.
pub(crate) fn add_petiole(m: &mut MeshData, len: f32, r0: f32, color: Vec3, uv: Vec2) {
    if len < 0.002 {
        return;
    }
    let b = m.positions.len() as u32;
    for (z, r, end) in [(-0.002, r0, -0.5), (len * 1.06, r0 * 0.7, 0.5)] {
        for k in 0..3 {
            let a = k as f32 * TAU / 3.0;
            let d = Vec3::new(a.cos(), a.sin(), 0.0);
            push_vert(m, d * r + Vec3::Z * z, uv, color, 0.7);
            // Rounded over the ends, so that the caps are lit from their own side.
            *m.normals.last_mut().unwrap() = (d + Vec3::Z * end).normalize();
        }
    }
    for k in 0..3u32 {
        let n = (k + 1) % 3;
        m.indices.extend_from_slice(&[b + k, b + n, b + 3 + n, b + k, b + 3 + n, b + 3 + k]);
    }
    m.indices.extend_from_slice(&[b, b + 2, b + 1, b + 3, b + 4, b + 5]);
}

/// Radial five-lobed Acer palmatum leaf. UVs are planar over the whole leaf so the palmate vein map lines up.
fn build_maple_palmate_leaf(length: f32, width: f32, curl: f32, fold: f32, tint: Vec3, draft: bool) -> MeshData {
    let mut m = MeshData::default();
    let pet = length * 0.32;
    let hub = Vec3::new(0.0, 0.0, pet);
    let segs = if draft { 3 } else { 6 };
    for (ang, l_frac, w_frac) in [(-78.0f32, 0.58f32, 0.14f32), (-39.0, 0.86, 0.16), (0.0, 1.0, 0.18), (39.0, 0.86, 0.16), (78.0, 0.58, 0.14)] {
        let (s, c) = ang.to_radians().sin_cos();
        let (dir, side) = (Vec3::new(s, 0.0, c), Vec3::new(c, 0.0, -s));
        let l = length * l_frac;
        let max_hw = (width * w_frac).max(0.004);
        let uv = |p: Vec3| Vec2::new(0.5 + p.x / length * 0.46, 0.08 + (p.z - pet) / length * 0.46).clamp(Vec2::splat(0.01), Vec2::splat(0.99));
        let b = m.positions.len() as u32;
        push_vert(&mut m, hub, uv(hub), tint * 0.92, 0.74);
        for i in 1..segs {
            let t = i as f32 / segs as f32;
            let teeth = if i % 2 == 0 { 0.86 } else { 1.06 };
            let hw = (max_hw * (t * PI).sin().powf(0.58) * (1.0 - t * 0.32) * teeth).max(0.002);
            let mid = hub + dir * (t * l) + Vec3::Y * ((t * PI).sin() * l * 0.08 - t * t * l * curl * 0.7);
            for k in [-1.0f32, 0.0, 1.0] {
                let p = mid + side * (hw * k) + Vec3::Y * (hw * fold * 0.35 * k.abs());
                push_vert(&mut m, p, uv(p), tint * (0.95 + 0.08 * t), 0.76 + 0.24 * t);
            }
        }
        let tip = m.positions.len() as u32;
        let p = hub + dir * l - Vec3::Y * (l * curl * 0.7);
        push_vert(&mut m, p, uv(p), tint * 1.04, 1.0);
        m.indices.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        for i in 0..(segs - 2) as u32 {
            let (r0, r1) = (b + 1 + i * 3, b + 4 + i * 3);
            m.indices.extend_from_slice(&[r0, r1, r0 + 1, r0 + 1, r1, r1 + 1, r0 + 1, r1 + 1, r0 + 2, r0 + 2, r1 + 1, r1 + 2]);
        }
        let e = tip - 3;
        m.indices.extend_from_slice(&[e, tip, e + 1, e + 1, tip, e + 2]);
    }
    m.recompute_normals();
    if !draft {
        add_petiole(&mut m, pet, (width * 0.018).clamp(0.0010, 0.0020), tint * 0.34 + Vec3::new(0.08, 0.046, 0.026), Vec2::new(0.5, 0.04));
    }
    m
}

/// Tapered 3-sided needle through `pts`, ending in a point. `6 * (pts - 2) + 3` triangles, no hidden caps.
fn add_needle(m: &mut MeshData, pts: &[Vec3], r: f32, c0: Vec3, c1: Vec3, wind: (f32, f32)) {
    let n = pts.len();
    let d = (pts[n - 1] - pts[0]).normalize_or(Vec3::Z);
    let u = d.cross(if d.y.abs() < 0.9 { Vec3::Y } else { Vec3::X }).normalize_or(Vec3::X);
    let v = d.cross(u);
    let b = m.positions.len() as u32;
    for (i, p) in pts[..n - 1].iter().enumerate() {
        let t = i as f32 / (n - 1) as f32;
        for k in 0..3 {
            let a = k as f32 * TAU / 3.0;
            let o = u * a.cos() + v * a.sin();
            push_vert(m, *p + o * (r * (1.0 - 0.35 * t)), Vec2::new(k as f32 / 2.0, t), c0.lerp(c1, t), wind.0 + (wind.1 - wind.0) * t);
            *m.normals.last_mut().unwrap() = o;
        }
    }
    let tip = m.positions.len() as u32;
    push_vert(m, pts[n - 1], Vec2::new(0.5, 1.0), c1, wind.1);
    *m.normals.last_mut().unwrap() = d;
    for i in 0..(n - 2) as u32 {
        for k in 0..3u32 {
            let (a, e) = (b + i * 3 + k, b + i * 3 + (k + 1) % 3);
            m.indices.extend_from_slice(&[a, e, e + 3, a, e + 3, a + 3]);
        }
    }
    let l = tip - 3;
    for k in 0..3u32 {
        m.indices.extend_from_slice(&[l + k, l + (k + 1) % 3, tip]);
    }
}

/// Flame-like tuft of scale-leaf cords, growing along `+Z`.
fn build_cypress_scale_spray(length: f32, width: f32, tint: Vec3, draft: bool) -> MeshData {
    let mut m = MeshData::default();
    let deep = tint * Vec3::new(0.74, 0.90, 0.66);
    let r = (width * 0.16).clamp(0.0020, 0.0032);
    let mut cord = |start: Vec3, dir: Vec3, l: f32, r: f32, shade: f32| {
        let end = start + dir * l + Vec3::Y * (l * 0.05);
        let mid = start.lerp(end, 0.55) + Vec3::Y * (l * 0.02);
        add_needle(&mut m, &[start, mid, end], r, deep * (shade * 0.66), deep * (shade * 1.05), (0.42, 0.92));
    };
    cord(Vec3::ZERO, Vec3::Z, length * 0.98, r * 1.3, 0.92);
    let tufts = if draft { 7 } else { 14 };
    for i in 0..tufts {
        let u = 0.04 + 0.90 * i as f32 / tufts as f32;
        let (s, c) = (i as f32 * 2.399_96).sin_cos();
        let splay = 0.24 + 0.18 * (1.0 - u);
        let dir = Vec3::new(c * splay, s * splay * 0.6, 0.95).normalize();
        let l = length * (0.36 + 0.24 * (1.0 - u * 0.42));
        let at = Vec3::Z * (length * 0.86 * u);
        cord(at, dir, l, r * 1.1, 0.88 + 0.08 * (i % 3) as f32);
        if !draft && i % 2 == 0 {
            let d2 = (dir + Vec3::new(-s * 0.32, c * 0.2, 0.1)).normalize();
            cord(at + dir * (l * 0.42), d2, l * 0.55, r * 0.95, 1.0);
        }
    }
    m
}

/// Scots pine fascicle: two long, slightly twisted needles from one sheath.
fn build_pine_fascicle(length: f32, width: f32, tint: Vec3, draft: bool) -> MeshData {
    let mut m = MeshData::default();
    let c = tint * Vec3::new(0.82, 0.96, 0.96);
    let r = (width * 0.15).max(0.0012);
    for side in [-1.0f32, 1.0] {
        let p = |t: f32| Vec3::new(side * (0.05 * t + 0.035 * t * t), 0.10 * t - 0.09 * t * t, t) * length;
        let pts = if draft { vec![p(0.0), p(1.0)] } else { vec![p(0.0), p(0.55), p(1.0)] };
        add_needle(&mut m, &pts, r, c * 0.74, c * 1.06, (0.65, 1.0));
    }
    m
}

/// One whorl of spruce needles around a shoot running along `+Z`, swept forward and denser on top.
fn build_spruce_needles(length: f32, width: f32, tint: Vec3, draft: bool) -> MeshData {
    let mut m = MeshData::default();
    let c = tint * Vec3::new(0.82, 0.94, 0.84);
    let r = (width * 0.26).clamp(0.0011, 0.0020);
    let n = if draft { 5 } else { 9 };
    for i in 0..n {
        let a = i as f32 * TAU / n as f32;
        let dir = Vec3::new(a.cos() * 0.80, a.sin() * 0.62 + 0.20, 0.62).normalize();
        let z = Vec3::Z * (i as f32 / n as f32 * length * 0.5);
        add_needle(&mut m, &[z, z + dir * length], r, c * 0.72, c * 1.08, (0.55, 1.0));
    }
    m
}

/// Species-distinct 3D woody conifer cones with a CLOSED dark-umber core spindle +
/// tightly shingled downward-curving rounded bract scales (zero 6-pointed star bursts!).
pub fn build_cone(length: f32, radius: f32, color: Vec3, is_spruce: bool) -> MeshData {
    let mut m = MeshData::default();
    // 1. Solid ovoid/cylindrical dark-umber core spindle
    let c_stacks = 6usize;
    let c_slices = 8usize;
    let core_col = color * 0.46;
    for st in 0..=c_stacks {
        let t = st as f32 / c_stacks as f32;
        let env = if is_spruce {
            (t * PI).sin().powf(0.55) * (1.0 - 0.22 * t)
        } else {
            (t * PI).sin().powf(0.75) * (0.86 + 0.26 * t)
        };
        let rr = (radius * 0.78 * env).max(0.001);
        let y = -t * length;
        for sl in 0..=c_slices {
            let a = sl as f32 / c_slices as f32 * TAU;
            m.positions.push(Vec3::new(a.cos() * rr, y, a.sin() * rr));
            m.normals.push(Vec3::new(a.cos(), -0.15, a.sin()).normalize());
            m.uvs.push(Vec2::new(sl as f32 / c_slices as f32, t));
            m.colors.push(core_col);
            m.wind_weights.push(0.4);
            m.mat_ids.push(2);
        }
    }
    let c_str = c_slices + 1;
    for st in 0..c_stacks {
        for sl in 0..c_slices {
            let a = (st * c_str + sl) as u32;
            let b = a + 1;
            let c = a + c_str as u32;
            let d = c + 1;
            m.indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }

    // 2. Tightly shingled rounded convex bract scales hugging core
    let rings = if is_spruce { 9usize } else { 6usize };
    let bracts_per_ring = if is_spruce { 8usize } else { 7usize };
    for ri in 0..rings {
        let t = (ri as f32 + 0.45) / rings as f32;
        let env = if is_spruce {
            (t * PI).sin().powf(0.55) * (1.0 - 0.22 * t)
        } else {
            (t * PI).sin().powf(0.75) * (0.86 + 0.26 * t)
        };
        let rr = radius * env.max(0.20);
        let y0 = -t * length + length * 0.08;
        let bl = length / rings as f32 * 1.45;
        let bw = rr * 0.42;
        let phase = (ri as f32) * (PI / bracts_per_ring as f32);
        for bi in 0..bracts_per_ring {
            let a = bi as f32 * (TAU / bracts_per_ring as f32) + phase;
            let rad = Vec3::new(a.cos(), 0.0, a.sin());
            let side = Vec3::new(-a.sin(), 0.0, a.cos());
            let base = Vec3::new(0.0, y0, 0.0) + rad * (rr * 0.68);
            let tip = Vec3::new(0.0, y0 - bl, 0.0) + rad * (rr * 0.94);
            let mid_l = Vec3::new(0.0, y0 - bl * 0.56, 0.0) + rad * (rr * 1.04) - side * bw;
            let mid_r = Vec3::new(0.0, y0 - bl * 0.56, 0.0) + rad * (rr * 1.04) + side * bw;
            let vb = m.positions.len() as u32;
            let n = (rad - Vec3::Y * 0.30).normalize();
            let c_base = color * 0.52;
            let c_tip = color * (0.96 + 0.14 * (1.0 - t));
            for (pos, uv, col) in [
                (base, Vec2::new(0.5, 0.0), c_base),
                (mid_l, Vec2::new(0.0, 0.55), color * 0.88),
                (mid_r, Vec2::new(1.0, 0.55), color * 0.88),
                (tip, Vec2::new(0.5, 1.0), c_tip),
            ] {
                m.positions.push(pos);
                m.normals.push(n);
                m.uvs.push(uv);
                m.colors.push(col);
                m.wind_weights.push(0.4);
                m.mat_ids.push(2);
            }
            m.indices.extend_from_slice(&[vb, vb + 1, vb + 3, vb, vb + 3, vb + 2]);
        }
    }
    m.recompute_normals();
    m
}

/// Transform all vertices and normals of a `MeshData` by an affine `Mat4`.
pub fn transform_mesh(mesh: &mut MeshData, mat: Mat4) {
    let normal_mat = mat.inverse().transpose();
    for p in &mut mesh.positions {
        *p = mat.transform_point3(*p);
    }
    for n in &mut mesh.normals {
        *n = normal_mat.transform_vector3(*n).normalize_or(Vec3::Y);
    }
}
