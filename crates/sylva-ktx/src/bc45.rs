//! BC4 and BC5, unsigned. Khronos Data Format Specification 1.4, sections 19.1 and 19.3.
//! Integer arithmetic only, so every machine writes the same bytes.

/// The eight values of a block, times 35, so that sevenths and fifths stay whole.
fn palette(r0: i32, r1: i32) -> [i32; 8] {
    let mut p = [35 * r0, 35 * r1, 0, 0, 0, 0, 0, 35 * 255];
    if r0 > r1 {
        for k in 1..7 {
            p[k as usize + 1] = 5 * ((7 - k) * r0 + k * r1);
        }
    } else {
        for k in 1..5 {
            p[k as usize + 1] = 7 * ((5 - k) * r0 + k * r1);
        }
    }
    p
}

fn assign(v: &[u8; 16], r0: i32, r1: i32) -> (i64, [u8; 16]) {
    let p = palette(r0, r1);
    let (mut sum, mut codes) = (0, [0; 16]);
    for (code, &x) in codes.iter_mut().zip(v) {
        let (d, k) = (0..8).map(|k| ((p[k] - 35 * x as i32).abs(), k)).min().unwrap();
        *code = k as u8;
        sum += (d as i64).pow(2);
    }
    (sum, codes)
}

/// The sum that `assign` finds, without the codes: all 16 values at once, which the compiler turns into vector instructions.
fn error(v: &[i16; 16], r0: i32, r1: i32) -> i64 {
    let mut near = [i16::MAX; 16];
    for p in palette(r0, r1).map(|p| p as i16) {
        for (n, x) in near.iter_mut().zip(v) {
            *n = (p - x).abs().min(*n);
        }
    }
    near.iter().map(|&d| d as i32 * d as i32).sum::<i32>() as i64
}

/// Moves both ends in ever smaller steps for as long as the error falls.
fn search(v: &[i16; 16], start: (i32, i32), eight: bool) -> (i64, i32, i32) {
    let legal = |a: i32, b: i32| (0..256).contains(&a) && (0..256).contains(&b) && (a > b) == eight;
    let mut best = (error(v, start.0, start.1), start.0, start.1);
    for step in [8, 4, 2, 1] {
        loop {
            let (_, a, b) = best;
            for (da, db) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, 1), (1, -1), (1, 1), (-1, -1)] {
                let (a, b) = (a + da * step, b + db * step);
                if legal(a, b) {
                    best = best.min((error(v, a, b), a, b));
                }
            }
            if (best.1, best.2) == (a, b) {
                break;
            }
        }
    }
    best
}

pub fn encode_bc4(v: &[u8; 16]) -> [u8; 8] {
    let (lo, hi) = (*v.iter().min().unwrap() as i32, *v.iter().max().unwrap() as i32);
    let near = v.map(|x| 35 * x as i16);
    let mut best = (error(&near, lo, hi), lo, hi);
    if best.0 > 0 {
        // From the full range and from a narrower one, since either can end in a dip that is not the lowest.
        for inset in [0, (hi - lo) / 8] {
            best = best.min(search(&near, (hi - inset, lo + inset), true));
        }
        // Six steps, with 0 and 255 exact: the ends need only span what lies between. Without a 0 or 255, eight steps are better.
        let inner = || v.iter().map(|&x| x as i32).filter(|x| (1..255).contains(x));
        if let (Some(a), Some(b), true) = (inner().min(), inner().max(), lo == 0 || hi == 255) {
            for inset in [0, (b - a) / 8] {
                best = best.min(search(&near, (a + inset, b - inset), false));
            }
        }
    }
    let (_, r0, r1) = best;
    let codes = assign(v, r0, r1).1;
    let bits = codes.iter().rev().fold(0u64, |b, &c| b << 3 | c as u64);
    (bits << 16 | (r1 as u64) << 8 | r0 as u64).to_le_bytes()
}

/// Rounded to the nearest of 255 steps. Graphics cards keep more digits.
pub fn decode_bc4(block: &[u8; 8]) -> [u8; 16] {
    let p = palette(block[0] as i32, block[1] as i32);
    let bits = u64::from_le_bytes(*block) >> 16;
    std::array::from_fn(|i| ((p[(bits >> (3 * i) & 7) as usize] + 17) / 35) as u8)
}

pub fn encode_bc5(red: &[u8; 16], green: &[u8; 16]) -> [u8; 16] {
    let (r, g) = (encode_bc4(red), encode_bc4(green));
    std::array::from_fn(|i| if i < 8 { r[i] } else { g[i - 8] })
}

pub fn decode_bc5(block: &[u8; 16]) -> ([u8; 16], [u8; 16]) {
    (decode_bc4(block[..8].try_into().unwrap()), decode_bc4(block[8..].try_into().unwrap()))
}
