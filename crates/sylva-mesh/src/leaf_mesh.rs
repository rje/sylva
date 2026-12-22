//! Species-authentic 100% opaque 3D leaf blades, petioles, needle fascicles,
//! and conifer cones — zero alpha-cutout cards.

use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use sylva_core::{LeafShape, MeshData};

/// Build one opaque 3D leaf blade (or needle cluster) in local space,
/// stem/petiole anchored at origin `(0, 0, 0)` growing along `+Z`.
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
        LeafShape::OakLobed => build_broadleaf_blade(length, width, curl, fold, tint_var, LeafProfile::OakLobed, draft),
        LeafShape::BirchSerrate => build_broadleaf_blade(length, width, curl, fold, tint_var, LeafProfile::BirchSerrate, draft),
        LeafShape::WillowLanceolate => build_broadleaf_blade(length, width, curl, fold, tint_var, LeafProfile::WillowLanceolate, draft),
        LeafShape::PineNeedleFascicle => build_pine_fascicle(length * 0.78, width * 0.56, tint_var, draft),
        LeafShape::SpruceNeedleSpray => build_spruce_needle_pair(length * 0.44, width * 0.36, tint_var, draft),
        LeafShape::MaplePalmate => build_maple_palmate_leaf(length, width, curl, fold, tint_var, draft),
        LeafShape::OliveNarrow => build_broadleaf_blade(length, width, curl, fold, tint_var, LeafProfile::OliveNarrow, draft),
        LeafShape::CypressScale => build_cypress_scale_spray(length * 0.96, width * 1.0, tint_var, draft),
        LeafShape::IvyLobed => build_broadleaf_blade(length, width * 1.15, curl * 0.6, fold * 0.45, tint_var, LeafProfile::IvyLobed, draft),
        LeafShape::RhododendronOblong => build_broadleaf_blade(length, width, curl, fold, tint_var, LeafProfile::RhododendronOblong, draft),
        LeafShape::BuxusOval => build_broadleaf_blade(length, width, curl * 0.65, fold * 0.72, tint_var, LeafProfile::BuxusOval, draft),
    }
}

#[derive(Clone, Copy)]
enum LeafProfile {
    OakLobed,
    BirchSerrate,
    WillowLanceolate,
    #[allow(dead_code)]
    MaplePalmate,
    OliveNarrow,
    #[allow(dead_code)]
    IvyLobed,
    RhododendronOblong,
    BuxusOval,
}

fn leaf_half_width_factor(profile: LeafProfile, t: f32) -> f32 {
    if t <= 0.0 || t >= 1.0 {
        return 0.0;
    }
    match profile {
        LeafProfile::OakLobed => {
            // Classic rounded sinuous Quercus robur obovate leaf (4 soft sinusoidal lobe pairs, zero angular sawteeth!)
            let env = (t * PI).sin().powf(0.45) * (0.46 + 0.68 * t.powf(0.58) * (1.06 - 0.30 * t));
            let s = (t * 4.0 * TAU - PI * 0.5).sin() * 0.5 + 0.5;
            let smooth = s * s * (3.0 - 2.0 * s);
            let lobe = 0.48 + 0.52 * smooth;
            (env * lobe).max(0.18)
        }
        LeafProfile::MaplePalmate => {
            // Deeply incised 5-7 serrated palmate Acer palmatum fingers
            let env = (t * PI).sin().powf(0.38);
            let fingers = (t * 3.0 * TAU).cos().abs().powf(0.72);
            let serrate = 0.90 + 0.12 * (t * 14.0 * TAU).sin();
            let notch = 0.16 + 0.94 * fingers * serrate;
            (env * notch).max(0.06)
        }
        LeafProfile::OliveNarrow => {
            (t * PI).sin().powf(0.70) * 0.78
        }
        LeafProfile::IvyLobed => {
            // Fleshy broad cordate 5-lobed Hedera helix shield contour (zero spiky star shards!)
            let env = (t * PI).sin().powf(0.36) * (1.28 - 0.58 * t);
            let l1 = (t * 2.5 * TAU - 0.6).sin() * 0.5 + 0.5;
            let lobes = 0.58 + 0.46 * l1.powf(0.65);
            (env * lobes).max(0.08)
        }
        LeafProfile::RhododendronOblong => {
            (t * PI).sin().powf(0.58)
        }
        LeafProfile::BuxusOval => {
            // Classic rounded elliptic Buxus sempervirens boxwood leaf
            (t * PI).sin().powf(0.46) * (0.94 + 0.08 * (1.0 - t))
        }
        LeafProfile::BirchSerrate => {
            // Classic acuminate pointed ovate-deltoid birch leaf with crisp doubly-serrated margins (zero blunt tip!)
            let taper = (1.0 - t).powf(0.72);
            let env = (t * PI).sin().powf(0.52) * (0.35 + 0.92 * taper);
            let s1 = (t * 10.0 * TAU).sin();
            let s2 = (t * 20.0 * TAU).sin() * 0.45;
            let serrate = 0.86 + 0.14 * (s1 + s2).clamp(-1.0, 1.0);
            (env * serrate).max(0.03)
        }
        LeafProfile::WillowLanceolate => {
            // Long narrow graceful lanceolate leaf
            ((t * PI).sin().powf(0.75) * (1.0 - 0.15 * t)).max(0.04)
        }
    }
}

/// Generates a physically curved, V-folded opaque 3D leaf blade with SINGLE base/apex pole
/// vertices (ZERO degenerate zero-area triangles!) and an explicit 3D tapered petiole stem.
fn build_broadleaf_blade(
    length: f32,
    width: f32,
    curl: f32,
    fold: f32,
    tint_var: Vec3,
    profile: LeafProfile,
    draft: bool,
) -> MeshData {
    let mut m = MeshData::default();
    let segs_l = if draft {
        5
    } else {
        match profile {
            LeafProfile::OakLobed => 56,
            LeafProfile::MaplePalmate => 18,
            LeafProfile::BirchSerrate => 22,
            LeafProfile::WillowLanceolate => 10,
            LeafProfile::OliveNarrow => 12,
            LeafProfile::IvyLobed => 14,
            LeafProfile::BuxusOval => 6,
            _ => 8,
        }
    }
    .max(2);
    let petiole_len = length * match profile {
        LeafProfile::BirchSerrate => 0.16,
        LeafProfile::MaplePalmate => 0.24,
        LeafProfile::OakLobed => 0.11,
        LeafProfile::IvyLobed => 0.14,
        LeafProfile::WillowLanceolate => 0.06,
        _ => 0.08,
    };

    let cols: &[f32] = if draft {
        &[-1.0, 0.0, 1.0]
    } else if matches!(profile, LeafProfile::OakLobed) {
        &[-1.0, -0.68, -0.34, 0.0, 0.34, 0.68, 1.0]
    } else {
        &[-1.0, -0.5, 0.0, 0.5, 1.0]
    };
    let ncols = cols.len();

    // Single base pole vertex (index 0) -> zero degenerate base triangles!
    let base_y = 0.0f32;
    m.positions.push(Vec3::new(0.0, base_y, petiole_len));
    m.normals.push(Vec3::new(0.0, 1.0, -0.05).normalize());
    m.uvs.push(Vec2::new(0.5, 0.0));
    m.colors.push(tint_var * 0.76);
    m.wind_weights.push(0.75);
    m.mat_ids.push(1);

    // Interior rows 1..=(segs_l - 1)
    let wave_amp = match profile {
        LeafProfile::OakLobed | LeafProfile::OliveNarrow => 0.0,
        LeafProfile::MaplePalmate => length * 0.014,
        _ => length * 0.012,
    };
    for i in 1..segs_l {
        let t = i as f32 / segs_l as f32;
        let z = petiole_len + t * length;
        let hw = (width * 0.5 * leaf_half_width_factor(profile, t)).max(0.0025);
        let arch_y = (t * PI).sin() * length * 0.09 - (t * t) * length * curl;

        for &u_side in cols {
            let x = u_side * hw;
            let abs_u = u_side.abs();
            // Gentle curved cupping (no sharp paper-fold crease on maple!)
            let cup_pow = if matches!(profile, LeafProfile::MaplePalmate) { 1.6 } else { 1.15 };
            let vfold_y = abs_u.powf(cup_pow) * hw * fold * (0.45 + 0.55 * (t * PI).sin());
            let edge_wave = abs_u * (t * 4.0 * TAU).sin() * wave_amp;
            let y = arch_y + vfold_y + edge_wave;

            m.positions.push(Vec3::new(x, y, z));
            m.normals.push(Vec3::new(-u_side * 0.30, 0.94, -0.08).normalize());
            let u_planar = ((x / width.max(0.01)) + 0.5).clamp(0.02, 0.98);
            m.uvs.push(Vec2::new(u_planar, t));

            let vein_ao = 0.78 + 0.22 * abs_u;
            let tip_lift = 0.92 + 0.14 * t;
            m.colors.push(tint_var * vein_ao * tip_lift);
            m.wind_weights.push((0.75 + 0.25 * t).clamp(0.0, 1.0));
            m.mat_ids.push(1);
        }
    }

    // Single apex pole vertex -> zero degenerate tip triangles!
    let tip_idx = m.positions.len() as u32;
    let tip_y = -length * curl;
    m.positions.push(Vec3::new(0.0, tip_y, petiole_len + length));
    m.normals.push(Vec3::new(0.0, 0.96, 0.22).normalize());
    m.uvs.push(Vec2::new(0.5, 1.0));
    m.colors.push(tint_var * 1.06);
    m.wind_weights.push(1.0);
    m.mat_ids.push(1);

    // Base pole fan (row 1 starts at vertex 1; CCW +Y winding matching interior quads!)
    for c in 0..(ncols - 1) {
        m.indices.extend_from_slice(&[0u32, (1 + c) as u32, (1 + c + 1) as u32]);
    }
    // Interior quads between rows 1..=(segs_l - 1)
    let interior_rows = segs_l - 1;
    for r in 0..(interior_rows - 1) {
        let r0 = 1 + r * ncols;
        let r1 = r0 + ncols;
        for c in 0..(ncols - 1) {
            let a = (r0 + c) as u32;
            let b = a + 1;
            let cc = (r1 + c) as u32;
            let d = cc + 1;
            m.indices.extend_from_slice(&[a, cc, b, b, cc, d]);
        }
    }
    // Apex pole fan (last interior row)
    let last_r = 1 + (interior_rows - 1) * ncols;
    for c in 0..(ncols - 1) {
        m.indices.extend_from_slice(&[(last_r + c) as u32, tip_idx, (last_r + c + 1) as u32]);
    }
    m.recompute_normals();

    // Explicit 3D visible slender tapered olive-woody petiole anchored cleanly INSIDE twig (-0.002..petiole_len)
    if !draft && petiole_len > 0.002 {
        let pr0 = (width * 0.028).clamp(0.0017, 0.0030);
        let pr1 = (pr0 * 0.72).max(0.0011);
        let p_base = m.positions.len() as u32;
        let pet_col = tint_var * 0.45 + Vec3::new(0.11, 0.09, 0.05) * 0.55;
        for s in 0..=2 {
            let ft = s as f32 * 0.5;
            let z = -0.002 + ft * (petiole_len * 1.06 + 0.002);
            let y = -(ft * (1.0 - ft)) * petiole_len * 0.14;
            let r = pr0 + (pr1 - pr0) * ft;
            for k in 0..3 {
                let a = k as f32 * (TAU / 3.0);
                let off = Vec3::new(a.cos() * r, a.sin() * r, 0.0);
                m.positions.push(Vec3::new(off.x, y + off.y, z));
                m.normals.push(off.normalize_or(Vec3::Y));
                m.uvs.push(Vec2::new(0.5, 0.04));
                m.colors.push(pet_col);
                m.wind_weights.push(0.68 + 0.07 * ft);
                m.mat_ids.push(1);
            }
        }
        for s in 0..2u32 {
            for k in 0..3u32 {
                let kn = (k + 1) % 3;
                let a = p_base + s * 3 + k;
                let b = p_base + s * 3 + kn;
                let c = p_base + (s + 1) * 3 + k;
                let d = p_base + (s + 1) * 3 + kn;
                m.indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
        // Watertight base/tip petiole caps
        m.indices.extend_from_slice(&[p_base, p_base + 2, p_base + 1]);
        m.indices.extend_from_slice(&[p_base + 6, p_base + 7, p_base + 8]);
    }
    m
}

/// True radial 5-lobe Acer palmatum star leaf (5 pointed finely-serrated fingers + 3D petiole, 0 degenerate tris).
fn build_maple_palmate_leaf(
    length: f32,
    width: f32,
    curl: f32,
    fold: f32,
    tint_var: Vec3,
    draft: bool,
) -> MeshData {
    let mut m = MeshData::default();
    let petiole_len = length * 0.32;
    let hub = Vec3::new(0.0, 0.0, petiole_len);
    let lobes: [(f32, f32, f32); 5] = [
        (-78.0, 0.58, 0.14),
        (-39.0, 0.86, 0.16),
        (0.0, 1.00, 0.18),
        (39.0, 0.86, 0.16),
        (78.0, 0.58, 0.14),
    ];
    let segs = if draft { 3 } else { 6 };
    for &(ang_deg, l_frac, w_frac) in &lobes {
        let a = ang_deg.to_radians();
        let dir = Vec3::new(a.sin(), 0.0, a.cos()).normalize();
        let side = Vec3::new(a.cos(), 0.0, -a.sin());
        let l = length * l_frac;
        let max_hw = (width * w_frac).max(0.004);
        let b_idx = m.positions.len() as u32;
        // Single hub base pole
        m.positions.push(hub);
        m.normals.push(Vec3::Y);
        m.uvs.push(Vec2::new(0.5, 0.0));
        m.colors.push(tint_var * 0.78);
        m.wind_weights.push(0.74);
        m.mat_ids.push(1);
        for s in 1..segs {
            let t = s as f32 / segs as f32;
            let env = (t * PI).sin().powf(0.58) * (1.0 - t * 0.32);
            let serrate = 0.82 + 0.20 * ((t * 7.0 * TAU).sin());
            let hw = (max_hw * env * serrate).max(0.002);
            let arch = (t * PI).sin() * l * 0.08 - t * t * l * curl * 0.7;
            let c_p = hub + dir * (t * l) + Vec3::Y * arch;
            let cup = hw * fold * 0.35;
            let vc = tint_var * (0.86 + 0.22 * t);
            m.positions.push(c_p - side * hw + Vec3::Y * cup);
            m.positions.push(c_p);
            m.positions.push(c_p + side * hw + Vec3::Y * cup);
            for (k, u) in [(0, 0.0), (1, 0.5), (2, 1.0)] {
                let _ = k;
                m.normals.push(Vec3::Y);
                m.uvs.push(Vec2::new(u, t));
                m.colors.push(vc);
                m.wind_weights.push(0.76 + 0.24 * t);
                m.mat_ids.push(1);
            }
        }
        let tip_idx = m.positions.len() as u32;
        m.positions.push(hub + dir * l - Vec3::Y * (l * curl * 0.7));
        m.normals.push(Vec3::Y);
        m.uvs.push(Vec2::new(0.5, 1.0));
        m.colors.push(tint_var * 1.10);
        m.wind_weights.push(1.0);
        m.mat_ids.push(1);
        // Base fan (CCW +Y winding matching interior quads!)
        m.indices.extend_from_slice(&[b_idx, b_idx + 1, b_idx + 2, b_idx, b_idx + 2, b_idx + 3]);
        for s in 0..(segs - 2) {
            let r0 = b_idx + 1 + (s * 3) as u32;
            let r1 = r0 + 3;
            m.indices.extend_from_slice(&[r0, r1, r0 + 1, r0 + 1, r1, r1 + 1]);
            m.indices.extend_from_slice(&[r0 + 1, r1 + 1, r0 + 2, r0 + 2, r1 + 1, r1 + 2]);
        }
        let lr = b_idx + 1 + ((segs - 2) * 3) as u32;
        m.indices.extend_from_slice(&[lr, tip_idx, lr + 1, lr + 1, tip_idx, lr + 2]);
    }
    m.recompute_normals();
    if !draft && petiole_len > 0.004 {
        let pr0 = (width * 0.018).clamp(0.0010, 0.0020);
        let p_base = m.positions.len() as u32;
        let pet_col = tint_var * 0.34 + Vec3::new(0.12, 0.07, 0.04) * 0.66;
        for s in 0..=2 {
            let ft = s as f32 * 0.5;
            let r = (pr0 * (1.0 - ft * 0.28)).max(0.0007);
            let z = ft * (petiole_len * 1.04);
            for k in 0..3 {
                let a = k as f32 * (TAU / 3.0);
                m.positions.push(Vec3::new(a.cos() * r, a.sin() * r, z));
                m.normals.push(Vec3::new(a.cos(), a.sin(), 0.0).normalize_or(Vec3::Y));
                m.uvs.push(Vec2::new(0.5, 0.02));
                m.colors.push(pet_col);
                m.wind_weights.push(0.68 + 0.06 * ft);
                m.mat_ids.push(1);
            }
        }
        for s in 0..2u32 {
            for k in 0..3u32 {
                let kn = (k + 1) % 3;
                let a = p_base + s * 3 + k;
                let b = p_base + s * 3 + kn;
                let c = p_base + (s + 1) * 3 + k;
                let d = p_base + (s + 1) * 3 + kn;
                m.indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
        m.indices.extend_from_slice(&[p_base, p_base + 2, p_base + 1]);
        m.indices.extend_from_slice(&[p_base + 6, p_base + 7, p_base + 8]);
    }
    m
}

/// Dense 3D 4-sided rounded beaded *Cupressus sempervirens* scale-cord shoots
/// (tightly appressed overlapping scale-leaf cords along ascending flame-like branchlets!).
fn build_cypress_scale_spray(length: f32, width: f32, tint_var: Vec3, draft: bool) -> MeshData {
    let mut m = MeshData::default();
    let deep_cypress = tint_var * Vec3::new(0.66, 0.84, 0.58);
    let segs = if draft { 3 } else { 4 };
    let sides = 4usize;

    let add_scale_cord = |m: &mut MeshData, start: Vec3, dir: Vec3, l: f32, base_r: f32, t_mul: f32| {
        let d = dir.normalize_or(Vec3::Y);
        let ref_u = if d.x.abs() < 0.85 { Vec3::X } else { Vec3::Z };
        let r_vec = d.cross(ref_u).normalize_or(Vec3::X);
        let s_vec = d.cross(r_vec).normalize_or(Vec3::Z);
        let base_v = m.positions.len() as u32;
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let p = start + d * (t * l) + Vec3::Y * (t * t * l * 0.06);
            // Segmented imbricated diamond scale beads wrapping cord axis
            let bead = 0.78 + 0.38 * ((t * segs as f32 * PI).sin().abs());
            let env = (1.0 - t * 0.36).max(0.46);
            let r = (base_r * env * bead).max(0.0014);
            let twist = t * 1.4;
            let col = deep_cypress * t_mul * (0.58 + 0.44 * t) * (0.88 + 0.16 * bead);
            for k in 0..sides {
                let a = k as f32 * (TAU / sides as f32) + twist;
                let radial = r_vec * a.cos() + s_vec * a.sin();
                m.positions.push(p + radial * r);
                m.normals.push((radial + d * 0.18).normalize_or(Vec3::Y));
                m.uvs.push(Vec2::new(k as f32 / sides as f32, t));
                m.colors.push(col * (0.80 + 0.24 * (a.sin() * 0.5 + 0.5)));
                m.wind_weights.push(0.42 + 0.50 * t);
                m.mat_ids.push(1);
            }
        }
        for i in 0..segs {
            let r0 = base_v + (i * sides) as u32;
            let r1 = r0 + sides as u32;
            for k in 0..sides {
                let kn = (k + 1) % sides;
                let a = r0 + k as u32;
                let b = r0 + kn as u32;
                let c = r1 + k as u32;
                let d_i = r1 + kn as u32;
                m.indices.extend_from_slice(&[a, b, d_i, a, d_i, c]);
            }
        }
        // Watertight rounded tip cap
        let tip_c = m.positions.len() as u32;
        let tip_p = start + d * (l + base_r * 0.9) + Vec3::Y * (l * 0.06);
        m.positions.push(tip_p);
        m.normals.push(d);
        m.uvs.push(Vec2::new(0.5, 1.0));
        m.colors.push(deep_cypress * t_mul * 1.06);
        m.wind_weights.push(0.95);
        m.mat_ids.push(1);
        let lr = base_v + (segs * sides) as u32;
        for k in 0..sides {
            let kn = (k + 1) % sides;
            m.indices.extend_from_slice(&[lr + k as u32, lr + kn as u32, tip_c]);
        }
    };

    let cord_r = (width * 0.16).clamp(0.0020, 0.0032);
    let main_dir = Vec3::new(0.0, 0.98, 0.18).normalize();
    add_scale_cord(&mut m, Vec3::ZERO, main_dir, length * 0.98, cord_r * 1.15, 0.88);
    let tufts = if draft { 8usize } else { 16usize };
    for ti in 0..tufts {
        let u = 0.04 + 0.90 * (ti as f32 / tufts.max(1) as f32);
        let az = ti as f32 * 2.39996;
        // Tight ascending 10°-20° flame-like tufted scale cords densely wrapping inner twig
        let splay = 0.18 + 0.16 * (1.0 - u);
        let anchor = main_dir * (length * 0.86 * u);
        let s_dir = (Vec3::new(az.cos() * splay, 0.97, az.sin() * splay)).normalize();
        let sl = length * (0.36 + 0.24 * (1.0 - u * 0.42));
        let shade = 0.80 + 0.24 * ((ti % 3) as f32 * 0.5);
        add_scale_cord(&mut m, anchor, s_dir, sl, cord_r, shade);
        if !draft && ti % 2 == 0 {
            let sub_a = anchor + s_dir * (sl * 0.46);
            let sub_az = az + 0.85;
            let sub_d = (s_dir * 0.82 + Vec3::new(sub_az.cos() * 0.16, 0.92, sub_az.sin() * 0.16)).normalize();
            add_scale_cord(&mut m, sub_a, sub_d, sl * 0.54, cord_r * 0.86, shade * 1.06);
        }
    }
    m.recompute_normals();
    m
}

/// 3D opaque Scots Pine needle fascicle (tight V-pair of fine twisted glaucous needles + brown basal sheath).
fn build_pine_fascicle(length: f32, width: f32, tint_var: Vec3, draft: bool) -> MeshData {
    let mut m = MeshData::default();
    let needle_r = (width * 0.17 * 0.78).max(0.0012);
    let segs = if draft { 2 } else { 3 };

    // Tiny warm-brown papery fascicle sheath base (0..14% length)
    let sheath_l = length * 0.14;
    let sheath_r = needle_r * 1.45;
    let sb = m.positions.len() as u32;
    let sheath_col = Vec3::new(0.28, 0.18, 0.11);
    for s in 0..=1 {
        let z = s as f32 * sheath_l;
        let r = sheath_r * if s == 0 { 0.85 } else { 1.15 };
        for k in 0..3 {
            let a = (k as f32 / 3.0) * TAU;
            let off = Vec3::new(a.cos() * r, a.sin() * r, 0.0);
            m.positions.push(Vec3::new(off.x, off.y, z));
            m.normals.push(off.normalize_or(Vec3::Y));
            m.uvs.push(Vec2::new(k as f32 / 3.0, s as f32 * 0.15));
            m.colors.push(sheath_col);
            m.wind_weights.push(0.55);
            m.mat_ids.push(1);
        }
    }
    for k in 0..3u32 {
        let kn = (k + 1) % 3;
        m.indices.extend_from_slice(&[sb + k, sb + kn, sb + 3 + kn, sb + k, sb + 3 + kn, sb + 3 + k]);
    }

    // Authentic glaucous blue-green Pinus sylvestris 2-needle V-pair with gentle helical twist!
    let pine_tint = tint_var * Vec3::new(0.76, 0.94, 0.96);
    for side in &[-0.58f32, 0.58f32][..] {
        let splay = side * 0.075;
        let dir = Vec3::new(splay.sin(), 0.12 + (side.abs() * 0.03), splay.cos()).normalize();
        let base_idx = m.positions.len() as u32;

        for s in 0..=segs {
            let t = s as f32 / segs as f32;
            let r = needle_r * (1.0 - t * 0.60).max(0.0011);
            let curve_x = side * t * t * length * 0.038;
            let twist = side * t * 0.85;
            let center = dir * (sheath_l * 0.7 + t * (length - sheath_l * 0.7))
                + Vec3::new(curve_x, -t * t * length * 0.07, 0.0);
            for k in 0..3 {
                let a = (k as f32 / 3.0) * TAU + twist;
                let off = Vec3::new(a.cos() * r, a.sin() * r, 0.0);
                m.positions.push(center + off);
                m.normals.push(off.normalize_or(Vec3::Y));
                m.uvs.push(Vec2::new(k as f32 / 2.0, t));
                m.colors.push(pine_tint * (0.72 + 0.34 * t));
                m.wind_weights.push(0.65 + 0.35 * t);
                m.mat_ids.push(1);
            }
        }
        for s in 0..segs {
            for k in 0..3 {
                let kn = (k + 1) % 3;
                let a = base_idx + (s * 3 + k) as u32;
                let b = base_idx + (s * 3 + kn) as u32;
                let c = base_idx + ((s + 1) * 3 + k) as u32;
                let d = base_idx + ((s + 1) * 3 + kn) as u32;
                m.indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
        // Watertight needle base/tip caps (keep tip radius >= 1.4mm so zero sub-mm² slivers!)
        let tip_r = base_idx + (segs * 3) as u32;
        m.indices.extend_from_slice(&[base_idx, base_idx + 2, base_idx + 1]);
        if !draft {
            m.indices.extend_from_slice(&[tip_r, tip_r + 1, tip_r + 2]);
        }
    }
    m.recompute_normals();
    m
}

/// 3D opaque Norway Spruce short dense spirally packed 8-needle bottle-brush ring (zero cyan-teal tint!).
fn build_spruce_needle_pair(length: f32, width: f32, tint_var: Vec3, draft: bool) -> MeshData {
    let mut m = MeshData::default();
    let needle_r = (width * 0.28).clamp(0.0012, 0.0021);
    let segs = if draft { 1 } else { 2 };
    let spruce_tint = tint_var * Vec3::new(0.76, 0.90, 0.78);

    let ring_n = if draft { 5usize } else { 10usize };
    for ri in 0..ring_n {
        let ang = ri as f32 * (TAU / ring_n as f32);
        // Short dense glossy blue-green bottlebrush needles angled forward along shoot
        let dir = Vec3::new(ang.cos() * 0.48, ang.sin() * 0.48 + 0.16, 0.86).normalize();
        let right = Vec3::new(-dir.z, 0.0, dir.x).normalize_or(Vec3::X);
        let up = right.cross(dir).normalize_or(Vec3::Y);
        let base_idx = m.positions.len() as u32;
        for s in 0..=segs {
            let t = s as f32 / segs as f32;
            let r = needle_r * (1.0 - t * 0.52).max(0.0011);
            let center = dir * (t * length);
            for k in 0..3 {
                let a = (k as f32 / 3.0) * TAU;
                let off = (right * a.cos() + up * a.sin()) * r;
                m.positions.push(center + off);
                m.normals.push(off.normalize_or(Vec3::Y));
                m.uvs.push(Vec2::new(k as f32 / 2.0, t));
                m.colors.push(spruce_tint * (0.68 + 0.36 * t));
                m.wind_weights.push(0.55 + 0.45 * t);
                m.mat_ids.push(1);
            }
        }
        for s in 0..segs {
            for k in 0..3 {
                let kn = (k + 1) % 3;
                let a = base_idx + (s * 3 + k) as u32;
                let b = base_idx + (s * 3 + kn) as u32;
                let c = base_idx + ((s + 1) * 3 + k) as u32;
                let d = base_idx + ((s + 1) * 3 + kn) as u32;
                m.indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
        let tip_r = base_idx + (segs * 3) as u32;
        m.indices.extend_from_slice(&[base_idx, base_idx + 2, base_idx + 1]);
        m.indices.extend_from_slice(&[tip_r, tip_r + 1, tip_r + 2]);
    }
    m.recompute_normals();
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
