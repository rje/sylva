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
