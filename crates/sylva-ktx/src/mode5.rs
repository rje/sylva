//! BC7: a decoder for all eight modes, an encoder for modes 5 and 6, and the repair of cut-outs in mode 5.
//! Khronos Data Format Specification 1.4, section 20.1; the tables were read out of its text by a script.

use crate::Bc7Encoder;

/// RGBA, row by row.
pub type Texels = [[u8; 4]; 16];

/// Table 122: subsets, partition, rotation and index selection bits, colour, alpha, own and shared p-bits, index bits.
#[rustfmt::skip]
const MODES: [[u32; 10]; 8] = [
    [3, 4, 0, 0, 4, 0, 1, 0, 3, 0],
    [2, 6, 0, 0, 6, 0, 0, 1, 3, 0],
    [3, 6, 0, 0, 5, 0, 0, 0, 2, 0],
    [2, 6, 0, 0, 7, 0, 1, 0, 2, 0],
    [1, 0, 2, 1, 5, 6, 0, 0, 2, 3],
    [1, 0, 2, 0, 7, 8, 0, 0, 2, 2],
    [1, 0, 0, 0, 7, 7, 1, 0, 4, 0],
    [2, 6, 0, 0, 5, 5, 1, 0, 2, 0],
];
// Tables 127 and 128: the subset of texel i in bit i, or in bits 2i and 2i + 1.
#[rustfmt::skip]
const P2: [u16; 64] = [0xCCCC, 0x8888, 0xEEEE, 0xECC8, 0xC880, 0xFEEC, 0xFEC8, 0xEC80, 0xC800, 0xFFEC, 0xFE80, 0xE800, 0xFFE8, 0xFF00, 0xFFF0, 0xF000, 0xF710, 0x008E, 0x7100, 0x08CE, 0x008C, 0x7310, 0x3100, 0x8CCE, 0x088C, 0x3110, 0x6666, 0x366C, 0x17E8, 0x0FF0, 0x718E, 0x399C, 0xAAAA, 0xF0F0, 0x5A5A, 0x33CC, 0x3C3C, 0x55AA, 0x9696, 0xA55A, 0x73CE, 0x13C8, 0x324C, 0x3BDC, 0x6996, 0xC33C, 0x9966, 0x0660, 0x0272, 0x04E4, 0x4E40, 0x2720, 0xC936, 0x936C, 0x39C6, 0x639C, 0x9336, 0x9CC6, 0x817E, 0xE718, 0xCCF0, 0x0FCC, 0x7744, 0xEE22];
#[rustfmt::skip]
const P3: [u32; 64] = [0xAA685050, 0x6A5A5040, 0x5A5A4200, 0x5450A0A8, 0xA5A50000, 0xA0A05050, 0x5555A0A0, 0x5A5A5050, 0xAA550000, 0xAA555500, 0xAAAA5500, 0x90909090, 0x94949494, 0xA4A4A4A4, 0xA9A59450, 0x2A0A4250, 0xA5945040, 0x0A425054, 0xA5A5A500, 0x55A0A0A0, 0xA8A85454, 0x6A6A4040, 0xA4A45000, 0x1A1A0500, 0x0050A4A4, 0xAAA59090, 0x14696914, 0x69691400, 0xA08585A0, 0xAA821414, 0x50A4A450, 0x6A5A0200, 0xA9A58000, 0x5090A0A8, 0xA8A09050, 0x24242424, 0x00AA5500, 0x24924924, 0x24499224, 0x50A50A50, 0x500AA550, 0xAAAA4444, 0x66660000, 0xA5A0A5A0, 0x50A050A0, 0x69286928, 0x44AAAA44, 0x66666600, 0xAA444444, 0x54A854A8, 0x95809580, 0x96969600, 0xA85454A8, 0x80959580, 0xAA141414, 0x96960000, 0xAAAA1414, 0xA05050A0, 0xA0A5A5A0, 0x96000000, 0x40804080, 0xA9A8A9A8, 0xAAAAAA44, 0x2A4A5254];
// Tables 131, 129 and 130: the anchor of the second subset of two, and of the second and third of three.
#[rustfmt::skip]
const A2: [u8; 64] = [15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 2, 8, 2, 2, 8, 8, 15, 2, 8, 2, 2, 8, 8, 2, 2, 15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6, 6, 2, 6, 8, 15, 15, 2, 2, 15, 15, 15, 15, 15, 2, 2, 15];
#[rustfmt::skip]
const A32: [u8; 64] = [3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3, 3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5, 15, 15, 8, 15, 3, 5, 6, 10, 8, 15, 15, 3, 15, 5, 15, 15, 15, 15, 3, 15, 5, 5, 5, 8, 5, 10, 5, 10, 8, 13, 15, 12, 3, 3];
#[rustfmt::skip]
const A33: [u8; 64] = [15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8, 15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6, 10, 15, 15, 10, 8, 15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8, 15, 3, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8];

/// Table 132.
fn weight(bits: u32, i: u32) -> u32 {
    match bits {
        2 => i * 21 + (i >> 1),
        3 => i * 9 + (i >> 2),
        _ => (i << 2) + (i >> 2) + (i >> 1 & 1),
    }
}

fn mix(a: u8, b: u8, w: u32) -> u8 {
    (((64 - w) * a as u32 + w * b as u32 + 32) >> 6) as u8
}

/// Repeats the top bits of an `n`-bit value below it.
fn widen(v: u8, n: u32) -> u8 {
    v << (8 - n) | (v as u32 >> (2 * n - 8)) as u8
}

pub fn decode(block: &[u8; 16]) -> Texels {
    let bits = u128::from_le_bytes(*block);
    let mode = bits.trailing_zeros();
    if mode > 7 {
        return [[0; 4]; 16];
    }
    let [ns, pb, rb, isb, cb, ab, epb, spb, ib, ib2] = MODES[mode as usize];
    let mut at = mode + 1;
    let mut take = |n: u32| {
        let v = (bits >> at) as u8 & ((1u32 << n) - 1) as u8;
        at += n;
        v
    };
    let (part, rot, swap) = (take(pb) as usize, take(rb) as usize, take(isb) == 1);
    let count = 2 * ns as usize;
    let mut ends = [[255u8; 4]; 6];
    for c in 0..if ab > 0 { 4 } else { 3 } {
        ends[..count].iter_mut().for_each(|e| e[c] = take(if c < 3 { cb } else { ab }));
    }
    let mut p = [0; 6];
    for e in 0..count {
        p[e] = if epb == 1 || spb == 1 && e % 2 == 0 { take(1) } else { p[e.saturating_sub(1)] };
    }
    let extra = epb + spb;
    for (e, p) in ends[..count].iter_mut().zip(p) {
        for (c, x) in e.iter_mut().enumerate().take(if ab > 0 { 4 } else { 3 }) {
            *x = widen(*x << extra | p, extra + if c < 3 { cb } else { ab });
        }
    }
    let mut first = [0; 16];
    for (i, x) in first.iter_mut().enumerate() {
        let anchor = i == 0 || ns == 2 && i == A2[part] as usize || ns == 3 && (i == A32[part] as usize || i == A33[part] as usize);
        *x = take(ib - anchor as u32);
    }
    let mut second = first;
    if ib2 > 0 {
        for (i, x) in second.iter_mut().enumerate() {
            *x = take(ib2 - (i == 0) as u32);
        }
    }
    let ib2 = if ib2 > 0 { ib2 } else { ib };
    std::array::from_fn(|i| {
        let subset = match ns {
            1 => 0,
            2 => (P2[part] >> i & 1) as usize,
            _ => (P3[part] >> (2 * i) & 3) as usize,
        };
        let (a, b) = (ends[2 * subset], ends[2 * subset + 1]);
        let (one, two) = (weight(ib, first[i] as u32), weight(ib2, second[i] as u32));
        let (colour, alpha) = if swap { (two, one) } else { (one, two) };
        let mut t = std::array::from_fn(|c| mix(a[c], b[c], if c < 3 { colour } else { alpha }));
        if rot > 0 {
            t.swap(3, rot - 1);
        }
        t
    })
}

/// How the ends of a line are stored.
#[derive(Clone, Copy, PartialEq)]
enum Grid {
    Seven,
    SevenAndP,
    Eight,
}

impl Grid {
    /// The code nearest to `x`, and the value it stands for.
    fn snap(self, x: f32, p: u8) -> (u8, u8) {
        match self {
            Grid::Seven => {
                let c = (x * (127.0 / 255.0) + 0.5).clamp(0.0, 127.0) as u8;
                (c, widen(c, 7))
            }
            Grid::SevenAndP => {
                let c = ((x - p as f32) * 0.5 + 0.5).clamp(0.0, 127.0) as u8;
                (c, c << 1 | p)
            }
            Grid::Eight => {
                let c = (x + 0.5).clamp(0.0, 255.0) as u8;
                (c, c)
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Line {
    code: [[u8; 4]; 2],
    p: [u8; 2],
    index: [u8; 16],
    error: u32,
}

impl Line {
    /// The first index is stored without its top bit, so that bit has to be 0.
    fn anchored(mut self, bits: u32) -> Self {
        let top = (1u8 << bits) - 1;
        if self.index[0] > top / 2 {
            self.code.swap(0, 1);
            self.p.swap(0, 1);
            self.index.iter_mut().for_each(|i| *i = top - *i);
        }
        self
    }
}

/// The nearest step for every texel, and the sum of the errors. Goes step by step over all 16 texels at once, which the
/// compiler turns into vector instructions. Of equally near steps the first counts.
fn nearest(t: &[[i16; 16]; 4], ends: [[u8; 4]; 2], w: [u32; 4], bits: u32) -> ([u8; 16], u32) {
    let (mut best, mut index) = ([u32::MAX; 16], [0u32; 16]);
    for k in 0..1u32 << bits {
        let mut sum = [0u32; 16];
        for c in (0..4).filter(|&c| w[c] > 0) {
            let step = mix(ends[0][c], ends[1][c], weight(bits, k)) as i16;
            for (s, x) in sum.iter_mut().zip(&t[c]) {
                let d = step - x;
                *s += (d as i32 * d as i32) as u32 * w[c];
            }
        }
        for ((b, i), s) in best.iter_mut().zip(&mut index).zip(sum) {
            *i = if s < *b { k } else { *i };
            *b = s.min(*b);
        }
    }
    (index.map(|i| i as u8), best.iter().sum())
}

/// The two ends of the longest direction through the texels.
fn spread(t: &Texels, w: [u32; 4]) -> [[f32; 4]; 2] {
    let mean: [f32; 4] = std::array::from_fn(|c| t.iter().map(|t| t[c] as f32).sum::<f32>() / 16.0);
    let away = |t: &[u8; 4]| -> [f32; 4] { std::array::from_fn(|c| if w[c] > 0 { t[c] as f32 - mean[c] } else { 0.0 }) };
    let mut m = [[0f32; 4]; 4];
    for d in t.iter().map(away) {
        for a in 0..4 {
            for b in 0..4 {
                m[a][b] += d[a] * d[b] * w[b] as f32;
            }
        }
    }
    let widest = (0..4).fold(0, |a, b| if m[b][b] > m[a][a] { b } else { a });
    let mut axis: [f32; 4] = std::array::from_fn(|c| m[c][widest]);
    for _ in 0..8 {
        let next: [f32; 4] = std::array::from_fn(|a| (0..4).map(|b| m[a][b] * axis[b]).sum());
        let big = next.iter().fold(0f32, |a, b| a.max(b.abs()));
        if big == 0.0 {
            return [mean; 2];
        }
        axis = next.map(|x| x / big);
    }
    let length: f32 = (0..4).map(|c| axis[c] * axis[c] * w[c] as f32).sum();
    let along = |t| -> f32 { away(t).iter().zip(axis).zip(w).map(|((d, a), w)| d * a * w as f32).sum::<f32>() / length };
    let (lo, hi) = t.iter().map(along).fold((0f32, 0f32), |(lo, hi), x| (lo.min(x), hi.max(x)));
    [lo, hi].map(|x| std::array::from_fn(|c| mean[c] + axis[c] * x))
}

/// The ends that fit best when every texel keeps its index.
fn refit(t: &Texels, index: &[u8; 16], bits: u32) -> Option<[[f32; 4]; 2]> {
    let (mut aa, mut ab, mut bb, mut ta, mut tb) = (0f32, 0f32, 0f32, [0f32; 4], [0f32; 4]);
    for (t, &i) in t.iter().zip(index) {
        let b = weight(bits, i as u32) as f32 / 64.0;
        let a = 1.0 - b;
        (aa, ab, bb) = (aa + a * a, ab + a * b, bb + b * b);
        for c in 0..4 {
            ta[c] += a * t[c] as f32;
            tb[c] += b * t[c] as f32;
        }
    }
    let det = aa * bb - ab * ab;
    (det > 1e-4)
        .then(|| [std::array::from_fn(|c| (bb * ta[c] - ab * tb[c]) / det), std::array::from_fn(|c| (aa * tb[c] - ab * ta[c]) / det)])
}

fn fit(t: &Texels, w: [u32; 4], grid: Grid, bits: u32) -> Line {
    let mut best = Line { code: [[0; 4]; 2], p: [0; 2], index: [0; 16], error: u32::MAX };
    let mut ends = spread(t, w);
    let channels: [[i16; 16]; 4] = std::array::from_fn(|c| t.map(|t| t[c] as i16));
    let all = |v| w[3] > 0 && t.iter().all(|t| t[3] == v);
    let tries: &[[u8; 2]] = match grid {
        // Alpha of 255 everywhere stays 255, and 0 stays 0.
        Grid::SevenAndP if all(255) => &[[1, 1]],
        Grid::SevenAndP if !all(0) => &[[0, 0], [0, 1], [1, 0], [1, 1]],
        _ => &[[0, 0]],
    };
    for _ in 0..4 {
        let before = best.error;
        for &p in tries {
            let s: [[(u8, u8); 4]; 2] = std::array::from_fn(|e| ends[e].map(|x| grid.snap(x, p[e])));
            let (index, error) = nearest(&channels, s.map(|e| e.map(|x| x.1)), w, bits);
            if error < best.error {
                best = Line { code: s.map(|e| e.map(|x| x.0)), p, index, error };
            }
        }
        if best.error == before || best.error == 0 {
            break;
        }
        match refit(t, &best.index, bits) {
            Some(e) => ends = e,
            None => break,
        }
    }
    best
}

/// Colour of mode 5. One colour alone is stored exactly, a third of the way between two ends.
fn colour5(t: &Texels, w: [u32; 4]) -> Line {
    let first = t[0];
    if t.iter().any(|t| t[..3] != first[..3]) {
        return fit(t, w, Grid::Seven, 2);
    }
    let mut code = [[0; 4]; 2];
    for c in 0..3 {
        let near = first[c] >> 1;
        let pair = |d: u8| (near.saturating_sub(1) + d / 8, near.saturating_sub(3) + d % 8);
        let good = |&(a, b): &(u8, u8)| a < 128 && b < 128 && mix(widen(a, 7), widen(b, 7), 21) == first[c];
        (code[0][c], code[1][c]) = (0..32).map(pair).find(good).expect("every value has a pair");
    }
    Line { code, p: [0; 2], index: [1; 16], error: 0 }
}

#[derive(Default)]
struct Bits(u128, u32);

impl Bits {
    fn put(&mut self, v: u8, n: u32) {
        self.0 |= (v as u128) << self.1;
        self.1 += n;
    }

    fn indices(&mut self, index: &[u8; 16], n: u32) {
        index.iter().enumerate().for_each(|(i, &x)| self.put(x, n - (i == 0) as u32));
    }
}

fn pack5(rotation: u8, colour: Line, alpha: Line) -> [u8; 16] {
    let (colour, alpha) = (colour.anchored(2), alpha.anchored(2));
    let mut b = Bits::default();
    b.put(1 << 5, 6);
    b.put(rotation, 2);
    (0..3).for_each(|c| colour.code.iter().for_each(|e| b.put(e[c], 7)));
    alpha.code.iter().for_each(|e| b.put(e[3], 8));
    b.indices(&colour.index, 2);
    b.indices(&alpha.index, 2);
    b.0.to_le_bytes()
}

fn pack6(line: Line) -> [u8; 16] {
    let line = line.anchored(4);
    let mut b = Bits::default();
    b.put(1 << 6, 7);
    (0..4).for_each(|c| line.code.iter().for_each(|e| b.put(e[c], 7)));
    line.p.iter().for_each(|&p| b.put(p, 1));
    b.indices(&line.index, 4);
    b.0.to_le_bytes()
}

/// Mode 5 with the lowest and highest alpha as ends. Every texel takes the nearest step on its own side
/// of `cutoff`, the lowest alpha that passes. An end always lies on that side, so no texel can change sides.
pub fn repair(t: &Texels, cutoff: u8) -> [u8; 16] {
    let lo = t.iter().map(|t| t[3]).min().unwrap();
    let hi = t.iter().map(|t| t[3]).max().unwrap();
    let step = |k: u8| mix(lo, hi, weight(2, k as u32));
    let index = t.map(|t| {
        let same = (0..4).filter(|&k| (step(k) >= cutoff) == (t[3] >= cutoff));
        same.min_by_key(|&k| step(k).abs_diff(t[3])).expect("an end is on this side")
    });
    let alpha = Line { code: [[lo; 4], [hi; 4]], p: [0; 2], index, error: 0 };
    pack5(0, colour5(t, [1, 1, 1, 0]), alpha)
}

/// The encoder without C++: modes 5 and 6 only. `weights` say what an error counts in each channel.
pub struct Modes56 {
    pub weights: [u8; 4],
}

impl Default for Modes56 {
    fn default() -> Self {
        Self { weights: [1; 4] }
    }
}

impl Modes56 {
    pub fn block(&self, t: &Texels) -> [u8; 16] {
        let w = self.weights.map(u32::from);
        let six = fit(t, w, Grid::SevenAndP, 4);
        let (mut error, mut out) = (six.error, None);
        for rotation in 0..4u8 {
            if error == 0 {
                break;
            }
            let turn = |mut x: [u8; 4]| {
                if rotation > 0 {
                    x.swap(3, rotation as usize - 1);
                }
                x
            };
            let (t, w) = (t.map(turn), turn(self.weights).map(u32::from));
            let colour = colour5(&t, [w[0], w[1], w[2], 0]);
            if colour.error >= error {
                continue;
            }
            let alpha = fit(&t, [0, 0, 0, w[3]], Grid::Eight, 2);
            if colour.error + alpha.error < error {
                error = colour.error + alpha.error;
                out = Some(pack5(rotation, colour, alpha));
            }
        }
        out.unwrap_or_else(|| pack6(six))
    }
}

impl Bc7Encoder for Modes56 {
    fn encode(&self, blocks: &[Texels], out: &mut [[u8; 16]]) {
        // Neighbours are often the same, above all where a picture is empty.
        let mut last: Option<(&Texels, [u8; 16])> = None;
        for (t, o) in blocks.iter().zip(out) {
            *o = last.filter(|l| l.0 == t).map_or_else(|| self.block(t), |l| l.1);
            last = Some((t, *o));
        }
    }
}
