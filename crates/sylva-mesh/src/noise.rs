//! Fast deterministic tileable 2D/3D noise (value fBm, ridged, and Worley cellular)
//! for procedural bark displacement, lenticels, fissures, and PBR textures.

use std::f32::consts::TAU;

#[inline]
pub fn hash3(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393)
        ^ (y as u32).wrapping_mul(668_265_263)
        ^ (z as u32).wrapping_mul(2_147_483_647)
        ^ seed.wrapping_mul(1_597_334_677);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0x00FF_FFFF) as f32 * (1.0 / 16_777_215.0)
}

#[inline]
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn quintic(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn grad_dot(ix: i32, iy: i32, dx: f32, dy: f32, seed: u32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(374_761_393)
        ^ (iy as u32).wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(1_597_334_677);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    // 16 uniform unit-circle gradients for silky isotropic Perlin noise (zero boxy grid bias!)
    let (cos, sin) = WAYS[(h & 15) as usize];
    cos * dx + sin * dy
}

/// Cosine and sine of the 16 directions. Working them out for each pixel took most of the time of a 4K bark.
static WAYS: std::sync::LazyLock<[(f32, f32); 16]> = std::sync::LazyLock::new(|| {
    std::array::from_fn(|i| {
        let ang = i as f32 * (TAU / 16.0);
        (ang.cos(), ang.sin())
    })
});

/// Seamless periodic 2D Gradient (Perlin) noise in `[0, 1]` wrapping across `[0, px) × [0, py)`.
pub fn grad2_tile(x: f32, y: f32, px: i32, py: i32, seed: u32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let xf = x - xi as f32;
    let yf = y - yi as f32;
    let u = quintic(xf);
    let v = quintic(yf);
    let x0 = xi.rem_euclid(px);
    let x1 = (xi + 1).rem_euclid(px);
    let y0 = yi.rem_euclid(py);
    let y1 = (yi + 1).rem_euclid(py);

    let g00 = grad_dot(x0, y0, xf, yf, seed);
    let g10 = grad_dot(x1, y0, xf - 1.0, yf, seed);
    let g01 = grad_dot(x0, y1, xf, yf - 1.0, seed);
    let g11 = grad_dot(x1, y1, xf - 1.0, yf - 1.0, seed);
    let n = lerp(lerp(g00, g10, u), lerp(g01, g11, u), v);
    (n * 0.72 + 0.5).clamp(0.0, 1.0)
}

/// Multi-octave seamless periodic 2D Gradient fBm noise in `[0, 1]`.
pub fn grad_fbm2_tile(u: f32, v: f32, freq_x: i32, freq_y: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let mut fx = freq_x.max(1);
    let mut fy = freq_y.max(1);
    for o in 0..octaves {
        sum += amp * grad2_tile(u * fx as f32, v * fy as f32, fx, fy, seed.wrapping_add(o * 101));
        norm += amp;
        amp *= 0.5;
        fx *= 2;
        fy *= 2;
    }
    sum / norm.max(1e-5)
}

/// Multi-octave seamless periodic 2D Gradient ridged multifractal in `[0, 1]`.
pub fn grad_ridged2_tile(u: f32, v: f32, freq_x: i32, freq_y: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut weight = 1.0;
    let mut norm = 0.0;
    let mut fx = freq_x.max(1);
    let mut fy = freq_y.max(1);
    for o in 0..octaves {
        // Seamless per-octave phase offsets prevent horizontal/vertical grid-line alignment across octaves!
        let n = grad2_tile(
            u * fx as f32 + o as f32 * 0.373,
            v * fy as f32 + o as f32 * 0.531,
            fx,
            fy,
            seed.wrapping_add(o * 137),
        );
        let mut r = 1.0 - (n * 2.0 - 1.0).abs();
        r = r * r * weight;
        weight = (r * 1.65).clamp(0.25, 1.0);
        sum += amp * r;
        norm += amp;
        amp *= 0.5;
        fx *= 2;
        fy *= 2;
    }
    (sum / norm.max(1e-5)).clamp(0.0, 1.0)
}

/// Seamless tileable 2D Worley returning `(f1, f2, cell_hash)` where `cell_hash in [0, 1)`
/// uniquely identifies each rhytidome bark plate / scale / leaf areole for per-plate height & color!
pub fn worley2_ext_tile(u: f32, v: f32, freq_x: i32, freq_y: i32, seed: u32) -> (f32, f32, f32) {
    let gx = u * freq_x as f32;
    let gy = v * freq_y as f32;
    let ix = gx.floor() as i32;
    let iy = gy.floor() as i32;
    let mut f1 = 10.0f32;
    let mut f2 = 10.0f32;
    let mut best_hash = 0.5f32;

    for dy in -1..=1 {
        for dx in -1..=1 {
            let cx = (ix + dx).rem_euclid(freq_x);
            let cy = (iy + dy).rem_euclid(freq_y);
            let ox = hash3(cx, cy, 1, seed);
            let oy = hash3(cx, cy, 2, seed);
            let px = (ix + dx) as f32 + ox;
            let py = (iy + dy) as f32 + oy;
            let dist = ((px - gx).powi(2) + (py - gy).powi(2)).sqrt();
            if dist < f1 {
                f2 = f1;
                f1 = dist;
                best_hash = hash3(cx, cy, 7, seed ^ 0x51F1);
            } else if dist < f2 {
                f2 = dist;
            }
        }
    }
    (f1, f2, best_hash)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn value3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let zi = z.floor() as i32;
    let xf = smooth(x - xi as f32);
    let yf = smooth(y - yi as f32);
    let zf = smooth(z - zi as f32);

    let c000 = hash3(xi, yi, zi, seed);
    let c100 = hash3(xi + 1, yi, zi, seed);
    let c010 = hash3(xi, yi + 1, zi, seed);
    let c110 = hash3(xi + 1, yi + 1, zi, seed);
    let c001 = hash3(xi, yi, zi + 1, seed);
    let c101 = hash3(xi + 1, yi, zi + 1, seed);
    let c011 = hash3(xi, yi + 1, zi + 1, seed);
    let c111 = hash3(xi + 1, yi + 1, zi + 1, seed);

    let x00 = lerp(c000, c100, xf);
    let x10 = lerp(c010, c110, xf);
    let x01 = lerp(c001, c101, xf);
    let x11 = lerp(c011, c111, xf);
    lerp(lerp(x00, x10, yf), lerp(x01, x11, yf), zf)
}

/// Seamless periodic 2D noise wrapping across `[0, period_x) × [0, period_y)`.
pub fn value2_tile(x: f32, y: f32, px: i32, py: i32, seed: u32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let xf = smooth(x - xi as f32);
    let yf = smooth(y - yi as f32);
    let x0 = xi.rem_euclid(px);
    let x1 = (xi + 1).rem_euclid(px);
    let y0 = yi.rem_euclid(py);
    let y1 = (yi + 1).rem_euclid(py);

    let c00 = hash3(x0, y0, 0, seed);
    let c10 = hash3(x1, y0, 0, seed);
    let c01 = hash3(x0, y1, 0, seed);
    let c11 = hash3(x1, y1, 0, seed);
    lerp(lerp(c00, c10, xf), lerp(c01, c11, xf), yf)
}

pub fn fbm2_tile(u: f32, v: f32, freq_x: i32, freq_y: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let mut fx = freq_x.max(1);
    let mut fy = freq_y.max(1);
    for o in 0..octaves {
        sum += amp * value2_tile(u * fx as f32, v * fy as f32, fx, fy, seed.wrapping_add(o * 97));
        norm += amp;
        amp *= 0.5;
        fx *= 2;
        fy *= 2;
    }
    sum / norm.max(1e-5)
}

pub fn ridged_fbm2_tile(u: f32, v: f32, freq_x: i32, freq_y: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let mut fx = freq_x.max(1);
    let mut fy = freq_y.max(1);
    for o in 0..octaves {
        let n = value2_tile(u * fx as f32, v * fy as f32, fx, fy, seed.wrapping_add(o * 131));
        let r = 1.0 - (n * 2.0 - 1.0).abs();
        sum += amp * r * r;
        norm += amp;
        amp *= 0.5;
        fx *= 2;
        fy *= 2;
    }
    sum / norm.max(1e-5)
}

/// Seamless tileable 2D Worley (F2 - F1) cellular crack distance for bark plates.
pub fn worley2_tile(u: f32, v: f32, freq_x: i32, freq_y: i32, seed: u32) -> (f32, f32) {
    let gx = u * freq_x as f32;
    let gy = v * freq_y as f32;
    let ix = gx.floor() as i32;
    let iy = gy.floor() as i32;
    let mut f1 = 10.0f32;
    let mut f2 = 10.0f32;

    for dy in -1..=1 {
        for dx in -1..=1 {
            let cx = (ix + dx).rem_euclid(freq_x);
            let cy = (iy + dy).rem_euclid(freq_y);
            let ox = hash3(cx, cy, 1, seed);
            let oy = hash3(cx, cy, 2, seed);
            let px = (ix + dx) as f32 + ox;
            let py = (iy + dy) as f32 + oy;
            let dist = ((px - gx).powi(2) + (py - gy).powi(2)).sqrt();
            if dist < f1 {
                f2 = f1;
                f1 = dist;
            } else if dist < f2 {
                f2 = dist;
            }
        }
    }
    (f1, f2)
}

/// Share of the upper colour on bark that changes from thick plates to thin flakes within a short, ragged stretch of trunk.
/// `None` for bark that changes slowly.
pub fn flaking(style: sylva_core::BarkStyle, angle: f32, y: f32, height_share: f32, change_at: f32) -> Option<f32> {
    if style != sylva_core::BarkStyle::ScotsPinePlated {
        return None;
    }
    let ragged = (angle * 2.0 + y * 1.7).sin() * 0.030 + (angle * 5.0 - y * 3.1).cos() * 0.025 + (angle * 11.0 + y * 6.3).sin() * 0.020;
    let t = ((height_share + ragged - change_at) / 0.14 + 0.5).clamp(0.0, 1.0);
    Some(t * t * (3.0 - 2.0 * t))
}

/// The black, cracked base of a birch: how far it has replaced the white bark (0 to 1), and the height of its ridges (0 in a crack, 1 on top).
/// It climbs higher on a thicker trunk and ends in ragged tongues. `None` for bark without such a base.
pub fn corky_base(style: sylva_core::BarkStyle, angle: f32, y: f32, trunk_radius: f32) -> Option<(f32, f32)> {
    if style != sylva_core::BarkStyle::BirchLenticel {
        return None;
    }
    let top = trunk_radius * 6.0;
    let tongues = (angle * 3.0 + 0.7).sin() * 0.24 + (angle * 7.0 + y * 1.9).sin() * 0.16 + (angle * 13.0 - y * 4.1).cos() * 0.10;
    let t = ((1.0 + tongues - y / top) / 0.35).clamp(0.0, 1.0);
    // Cracks along two crossing spirals leave diamonds, about three times as tall as wide: eight around the trunk, wide enough for its mesh.
    let bend = (angle * 2.0 + y * 3.3).sin() * 0.5 + (angle * 5.0 - y * 7.9).sin() * 0.35;
    let climb = y * 1.3 / trunk_radius;
    let gap = (angle * 4.0 + climb + bend).sin().abs().min((angle * 4.0 - climb + bend * 0.6).sin().abs());
    let ridge = ((gap - 0.12) / 0.55).clamp(0.0, 1.0);
    Some((t * t * (3.0 - 2.0 * t), ridge * (2.0 - ridge)))
}

/// Colour of that base at the given ridge height.
pub fn corky_color(ridge: f32) -> glam::Vec3 {
    glam::Vec3::new(0.012, 0.011, 0.010).lerp(glam::Vec3::new(0.075, 0.066, 0.058), ridge)
}

/// Upright cells, one per unit of `x` and `y`, `tall` times as high as wide: how far a point is from the nearest border, in cell
/// widths, and a number (0 to 1) that tells its cell from the others. Repeats after `nx` by `ny` cells.
pub fn upright_cells(x: f32, y: f32, nx: i32, ny: i32, tall: f32, seed: u32) -> (f32, f32) {
    let (cx, cy) = (x.floor() as i32, y.floor() as i32);
    let mut middles = [(0.0f32, 0.0f32, 0.0f32); 15];
    for (k, middle) in middles.iter_mut().enumerate() {
        let (gx, gy) = (cx + k as i32 % 5 - 2, cy + k as i32 / 5 - 1);
        let own = |z: i32| hash3(gx.rem_euclid(nx), gy.rem_euclid(ny), z, seed);
        *middle = (gx as f32 + 0.5 + (own(1) - 0.5) * 0.8 - x, gy as f32 + 0.5 + (own(2) - 0.5) * 0.95 - y, own(7));
    }
    let far = |m: &(f32, f32, f32)| m.0 * m.0 + m.1 * m.1;
    let own = middles.iter().copied().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or_default();
    let mut gap = f32::MAX;
    for m in &middles {
        let (dx, dy) = (m.0 - own.0, m.1 - own.1);
        if dx * dx + dy * dy > 1e-6 {
            // Measured square to the border as it lies on the bark, not in the squashed cells.
            let across = dy / tall;
            let n = dx.hypot(across);
            // Borders that run across the cells are tighter, as cracks in bark are.
            gap = gap.min((far(m) - far(&own)) * 0.5 / n + 0.17 * (across / n).powi(2));
        }
    }
    (gap, own.2)
}

/// The thick bark low on an old pine: height of its plates (0 in a crack, 1 on top) and a number (0 to 1) that tells one plate from
/// the next. Plates are about 13 cm wide. `None` for bark without them.
pub fn thick_plates(style: sylva_core::BarkStyle, angle: f32, y: f32, radius: f32) -> Option<(f32, f32)> {
    if style != sylva_core::BarkStyle::ScotsPinePlated {
        return None;
    }
    const TALL: f32 = 2.6;
    let around = (TAU * radius / 0.13).round().max(5.0);
    let wide = TAU * radius / around;
    let bend = (angle * 3.0 + y * 5.1).sin() * 0.16 + (angle * 7.0 - y * 11.0).sin() * 0.12 + (angle * 4.0 + y * 23.0).sin() * 0.08;
    let shift = (angle * 5.0 - y * 3.7).cos() * 0.14 + (angle * 11.0 + y * 6.1).sin() * 0.09;
    let (gap, id) = upright_cells(angle / TAU * around + bend, y / (wide * TALL) + shift, around as i32, 1 << 20, TALL, 613);
    let t = (gap / 0.26).clamp(0.0, 1.0);
    Some((t * (2.0 - t), id))
}

/// How far those plates stand out on a stem of the given radius, from the bottom of a crack to the top of a plate.
pub fn plate_depth(radius: f32) -> f32 {
    radius * 0.085
}

/// Colour of those plates: black-brown in the cracks, grey-brown on top, and reddish where a plate has lately lost its outer layers.
pub fn plate_color(base: glam::Vec3, crack: glam::Vec3, ridge: f32, id: f32) -> glam::Vec3 {
    let red = ((id - 0.62) / 0.25).clamp(0.0, 1.0) * 0.8;
    let top = base * glam::Vec3::ONE.lerp(glam::Vec3::new(1.28, 0.95, 0.78), red) * (0.84 + 0.34 * (id * 7.0).fract());
    (crack * 0.8).lerp(top, 0.12 + 0.88 * ridge)
}

/// Ridged bark weathers in streaks many metres long: grey where it is old, fresh where strips have come off. They also hide that the texture repeats.
pub fn streaked(bark: &sylva_core::BarkParams, angle: f32, y: f32, color: glam::Vec3) -> glam::Vec3 {
    if bark.style != sylva_core::BarkStyle::Ridged {
        return color;
    }
    let at = |around: f32, up: f32, seed: u32| value3(angle.cos() * around, y * up, angle.sin() * around, seed);
    let light = 0.66 + 0.42 * at(5.0, 0.11, 811) + 0.26 * at(1.4, 0.045, 813);
    let old = ((at(3.2, 0.07, 817) - 0.42) * 2.6).clamp(0.0, 1.0);
    let grey = glam::Vec3::splat(color.dot(glam::Vec3::new(0.30, 0.59, 0.11)) * 1.12);
    color.lerp(grey, old * 0.84 * bark.ridges.weather) * (1.0 + (light - 1.0) * (bark.ridges.weather * 2.0).min(1.0))
}

/// Seamless cylindrical 3D bark displacement sample wrapping cleanly around `angle in [0, TAU)`.
pub fn bark_cyl_displacement(
    angle: f32,
    height_v: f32,
    freq: f32,
    style: sylva_core::BarkStyle,
    seed: u32,
) -> f32 {
    let cx = angle.cos() * freq * 0.35;
    let cz = angle.sin() * freq * 0.35;
    let y_s = height_v * 0.42;
    match style {
        sylva_core::BarkStyle::FurrowedOak => {
            let warp = value3(cx * 0.5, y_s * 0.7, cz * 0.5, seed) * 0.85;
            let ridge = (angle * (freq.round().max(6.0)) + warp * TAU * 0.35).sin() * 0.5 + 0.5;
            let n = value3(cx * 1.4, y_s * 1.8, cz * 1.4, seed + 17);
            ((ridge.powf(0.75) * 0.68 + n * 0.32) - 0.5) * 2.0
        }
        sylva_core::BarkStyle::WillowRidged => {
            let warp = value3(cx * 0.6, y_s * 0.9, cz * 0.6, seed + 3) * 1.2;
            let ridge = (angle * (freq.round().max(8.0)) + warp * 3.0).sin().abs();
            ((ridge * 0.75 + value3(cx * 1.6, y_s * 1.5, cz * 1.6, seed + 29) * 0.25) - 0.45) * 2.0
        }
        sylva_core::BarkStyle::BirchLenticel | sylva_core::BarkStyle::ScotsPinePlated | sylva_core::BarkStyle::Blocky => {
            // Papery bark is a smooth sheet: only slow swellings. A birch's lines are colour; the rough lower bark
            // of both has its own functions, `corky_base` and `thick_plates`.
            (value3(cx * 0.4, y_s * 0.8, cz * 0.4, seed + 51) - 0.5) * 0.42
        }
        sylva_core::BarkStyle::SpruceScaly => {
            let warp = value3(cx * 0.4, y_s * 0.6, cz * 0.4, seed + 7) * 0.9;
            let plate = (angle * (freq.round().max(9.0)) + warp * 2.4).sin() * 0.5 + 0.5;
            let break_h = value3(cx * 1.1, y_s * 2.4, cz * 1.1, seed + 71);
            ((plate * 0.65 + break_h * 0.35) - 0.5) * 1.7
        }
        sylva_core::BarkStyle::PalmRinged => {
            let ring = (height_v * 14.0).sin();
            ring * 0.45
        }
        sylva_core::BarkStyle::SmoothGrey | sylva_core::BarkStyle::Mottled | sylva_core::BarkStyle::Ribboned | sylva_core::BarkStyle::GreenCulm | sylva_core::BarkStyle::SucculentSkin => 0.0,
        sylva_core::BarkStyle::CypressFibrous => {
            // Strips a few millimetres wide belong to the texture; the stem itself only swells in long, low waves.
            (value3(cx * 0.6, y_s * 0.5, cz * 0.6, seed + 33) - 0.5) * 0.5
        }
        sylva_core::BarkStyle::Ridged => {
            // Ridges a hand or two wide that lean into one another, parted by furrows narrower than they are.
            let lean = (value3(cx * 0.5, height_v * 0.16, cz * 0.5, seed + 33) - 0.5) * 3.4 + (value3(cx * 1.3, height_v * 0.45, cz * 1.3, seed + 35) - 0.5) * 1.3;
            let ridge = ((angle * freq.round().max(8.0) + lean * 2.0) * 0.5).sin().abs();
            let deep = 0.55 + 0.45 * value3(cx * 0.8, height_v * 0.22, cz * 0.8, seed + 37);
            (ridge.powf(0.6) - 0.72) * 2.0 * deep
        }
        sylva_core::BarkStyle::WeatheredGrey | sylva_core::BarkStyle::FibrousFern => {
            let warp = value3(cx * 0.8, y_s * 1.1, cz * 0.8, seed + 33) * 1.1;
            let r = (angle * 10.0 + warp * 3.0).sin() * 0.5 + 0.5;
            (r - 0.5) * 2.1
        }
    }
}
