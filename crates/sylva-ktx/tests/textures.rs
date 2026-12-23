use sylva_ktx::*;

struct Random(u64);

impl Random {
    fn next(&mut self, below: u32) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % below as u64) as u32
    }

    fn texels(&mut self) -> Texels {
        // Some blocks narrow, some wide, some with alpha at both extremes.
        let (low, span, hard) = (self.next(200), 1 + self.next(56), self.next(2) == 0);
        std::array::from_fn(|_| {
            let mut t = std::array::from_fn(|_| (low + self.next(span)) as u8);
            if hard {
                t[3] = [0, 255, 127, 128][self.next(4) as usize];
            }
            t
        })
    }
}

/// Slow waves with a little noise in colour, and a ragged soft-edged leaf shape in alpha.
fn picture(w: u32, h: u32, cutout: bool) -> Image<'static> {
    let mut r = Random(5);
    let mut out = vec![];
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let wave = |a: f32, b: f32| (128.0 + 90.0 * (a * u + b * v).sin()) as u32;
            let noise = r.next(9);
            let (dx, dy) = (u - 0.5, v - 0.5);
            let edge = (0.4 + 0.05 * (40.0 * dy.atan2(dx)).sin() - (dx * dx + dy * dy).sqrt()) * 1500.0;
            let alpha = if cutout { (128.0 + edge).clamp(0.0, 255.0) as u32 } else { 255 };
            out.extend([wave(9.0, 4.0) + noise, wave(-5.0, 11.0) + noise, wave(20.0, 3.0), alpha].map(|x| x as u8));
        }
    }
    Image::new(w, h, out).unwrap()
}

/// Full chain by picking texels; alpha is 0 or 255 below the first level.
fn chain(first: Image<'static>, cutoff: u8) -> Vec<Image<'static>> {
    let mut all = vec![first];
    while let Some(a) = all.last().filter(|a| a.width.max(a.height) > 1) {
        let (w, h) = ((a.width / 2).max(1), (a.height / 2).max(1));
        let texel = |i: u32| {
            let at = ((i / w * a.height / h * a.width + i % w * a.width / w) * 4) as usize;
            let t = &a.rgba[at..at + 4];
            [t[0], t[1], t[2], if t[3] >= cutoff { 255 } else { 0 }]
        };
        let next = Image::new(w, h, (0..w * h).flat_map(texel).collect::<Vec<_>>()).unwrap();
        all.push(next);
    }
    all
}

fn plain(levels: &[Image], format: Format) -> Texture {
    compress(levels, format, &Modes56::default(), None).unwrap().0
}

fn decibels(a: &Image, b: &Image, channel: usize) -> f64 {
    let pairs = a.rgba.iter().zip(b.rgba.iter()).skip(channel).step_by(4);
    let mse = pairs.map(|(a, b)| (a.abs_diff(*b) as f64).powi(2)).sum::<f64>() / (a.rgba.len() / 4) as f64;
    10.0 * (255.0 * 255.0 / mse).log10()
}

#[test]
fn known_blocks_decode_to_known_values() {
    let bytes = |s: &str| -> Vec<u8> { (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect() };
    let mut modes = [0; 8];
    for line in include_str!("known.txt").lines().filter(|l| !l.starts_with('#')) {
        let [kind, block, texels] = line.split(' ').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let (block, texels) = (bytes(block), bytes(texels));
        let got = match kind {
            "bc4" => bc45::decode_bc4(&block.try_into().unwrap()).to_vec(),
            "bc5" => <[_; 2]>::from(bc45::decode_bc5(&block.try_into().unwrap())).concat(),
            _ => {
                modes[block[0].trailing_zeros() as usize] += 1;
                mode5::decode(&block.try_into().unwrap()).concat()
            }
        };
        assert_eq!(got, texels, "{line}");
    }
    assert_eq!(modes, [4; 8]);
    assert_eq!(mode5::decode(&[0; 16]), [[0; 4]; 16], "reserved mode");
}

#[test]
fn one_colour_is_exact() {
    for v in 0..=255u8 {
        let t = [[v, 255 - v, v ^ 85, v.wrapping_mul(7)]; 16];
        assert_eq!(mode5::decode(&Modes56::default().block(&t)), t);
        assert_eq!(bc45::decode_bc4(&bc45::encode_bc4(&[v; 16])), [v; 16]);
    }
}

#[test]
fn errors_stay_below_the_measured_limit() {
    let level = [picture(256, 256, false)];
    for (format, limits) in [(Format::Bc4, &[53.4][..]), (Format::Bc5, &[53.4, 52.6]), (Format::Bc7, &[42.7, 45.0, 45.2])] {
        let got = &plain(&level, format).decode().unwrap()[0];
        for (c, limit) in limits.iter().enumerate() {
            let d = decibels(&level[0], got, c);
            println!("{format:?} channel {c}: {d:.2} dB");
            assert!(d > *limit, "{format:?} channel {c}: {d:.2} dB");
        }
        if format == Format::Bc7 {
            assert!(got.rgba.iter().skip(3).step_by(4).all(|&a| a == 255), "opaque stays opaque");
        }
    }
}

/// Against every pair of ends there is, with the unrounded values of the specification's table 121.
#[test]
fn bc4_is_close_to_the_best_there_is() {
    let steps = |a: u8, b: u8| {
        let (a, b, n) = (a as f64, b as f64, if a > b { 7 } else { 5 });
        let mut s = [a, b, 0.0, 0.0, 0.0, 0.0, 0.0, 255.0];
        (1..n).for_each(|k| s[k + 1] = ((n - k) as f64 * a + k as f64 * b) / n as f64);
        s
    };
    let error = |v: &[u8; 16], a: u8, b: u8| {
        let s = steps(a, b);
        v.iter().map(|&x| s.iter().map(|s| (s - x as f64).powi(2)).fold(f64::MAX, f64::min)).sum::<f64>()
    };
    let (mut r, mut ours, mut best) = (Random(3), 0.0, 0.0);
    for _ in 0..48 {
        let v = r.texels().map(|t| t[3]);
        let b = bc45::encode_bc4(&v);
        ours += error(&v, b[0], b[1]);
        best += (0..=65535u16).map(|e| error(&v, e as u8, (e >> 8) as u8)).fold(f64::MAX, f64::min);
    }
    println!("squared error {ours:.1}, best possible {best:.1}");
    assert!(ours <= best * 1.03);
}

#[test]
fn repaired_blocks_have_no_texel_on_the_wrong_side() {
    let mut r = Random(1);
    for _ in 0..100_000 {
        let (t, cutoff) = (r.texels(), r.next(256) as u8);
        let got = mode5::decode(&mode5::repair(&t, cutoff));
        assert!(t.iter().zip(got).all(|(a, b)| (a[3] >= cutoff) == (b[3] >= cutoff)), "{cutoff} {t:?}");
    }
}

#[test]
fn cutouts_keep_every_texel_on_its_side() {
    let levels = chain(picture(256, 128, true), CUTOFF);
    let raw = plain(&levels, Format::Bc7Srgb);
    let before = wrong_side(&levels, &raw.decode().unwrap(), CUTOFF).unwrap();
    let (fixed, repairs) = compress(&levels, Format::Bc7Srgb, &Modes56::default(), Some(CUTOFF)).unwrap();
    let after = wrong_side(&levels, &fixed.decode().unwrap(), CUTOFF).unwrap();
    println!("wrong before {before:?}, repairs {:?}", repairs[0]);
    assert!(before[0] > 0, "the case has to need repair");
    assert_eq!(after, [0; 9]);
    assert_eq!(repairs[0].texels, before[0]);
    for (i, r) in repairs.iter().enumerate() {
        let changed = raw.levels[i].chunks(16).zip(fixed.levels[i].chunks(16)).filter(|(a, b)| a != b).count();
        assert_eq!(changed, r.blocks, "only blocks that need it change");
    }
}

#[test]
fn the_check_catches_planted_faults() {
    let levels = chain(picture(128, 128, true), CUTOFF);
    let set = |from: u8, to: u8| {
        let mut l = levels.clone();
        l[0].rgba.to_mut()[4 * 777 + 3] = from;
        let source = l.clone();
        l[0].rgba.to_mut()[4 * 777 + 3] = to;
        wrong_side(&source, &l, CUTOFF).unwrap().iter().sum::<usize>()
    };
    assert_eq!((set(128, 127), set(129, 128), set(127, 128)), (1, 0, 1));

    // Levels made for a cutoff of 0.45, and one repaired block put back as it was.
    let other = chain(picture(128, 128, true), 115);
    let made = compress(&other, Format::Bc7, &Modes56::default(), Some(115)).unwrap().0.decode().unwrap();
    assert!(wrong_side(&levels, &made, CUTOFF).unwrap().iter().any(|&n| n > 0));
    let raw = plain(&levels, Format::Bc7);
    let mut one = compress(&levels, Format::Bc7, &Modes56::default(), Some(CUTOFF)).unwrap().0;
    let at = (0..raw.levels[0].len()).step_by(16).find(|&i| raw.levels[0][i..i + 16] != one.levels[0][i..i + 16]).unwrap();
    one.levels[0][at..at + 16].copy_from_slice(&raw.levels[0][at..at + 16]);
    assert!(wrong_side(&levels, &one.decode().unwrap(), CUTOFF).unwrap()[0] > 0);

    let mut swapped = levels.clone();
    swapped.swap(1, 2);
    assert!(wrong_side(&levels, &swapped, CUTOFF).is_err());
    assert!(wrong_side(&levels, &levels[..7], CUTOFF).is_err());
}

#[test]
fn threads_do_not_change_a_byte() {
    let levels = chain(picture(256, 256, true), CUTOFF);
    for format in Format::ALL {
        let cutoff = matches!(format, Format::Bc7 | Format::Bc7Srgb).then_some(CUTOFF);
        let run = |n| {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap();
            pool.install(|| ktx::write(&compress(&levels, format, &Modes56::default(), cutoff).unwrap().0).unwrap())
        };
        let one = run(1);
        assert!([2, 3, 10].into_iter().all(|n| run(n) == one), "{format:?}");
    }
}

#[test]
fn ktx2_reads_back_equal() {
    let levels = chain(picture(256, 128, true), CUTOFF);
    for format in Format::ALL {
        let t = plain(&levels, format);
        let file = ktx::write(&t).unwrap();
        assert_eq!(ktx::read(&file).unwrap(), t);
        let word = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap());
        assert_eq!([word(12), word(20), word(24), word(40), word(44)], [[139, 141, 145, 146][format as usize], 256, 128, 9, 2]);
        // sRGB is transfer function 2, linear 1; after the header, nine levels and three words of descriptor.
        assert_eq!(word(80 + 9 * 24 + 12) >> 16 & 255, if format == Format::Bc7Srgb { 2 } else { 1 });
    }
}

#[test]
fn ktx2_refuses_what_is_wrong() {
    let levels = chain(picture(128, 128, false), CUTOFF);
    let good = plain(&levels, Format::Bc7);
    let refused = |change: fn(&mut Texture)| {
        let mut t = good.clone();
        change(&mut t);
        ktx::write(&t).is_err()
    };
    assert!(refused(|t| drop(t.levels.pop())));
    assert!(refused(|t| t.levels.swap(0, 1)));
    assert!(refused(|t| t.width = 96));
    let small = chain(picture(64, 64, false), CUTOFF);
    assert!(ktx::write(&plain(&small, Format::Bc7)).is_err());
    assert!(compress(&[levels[0].clone(), levels[2].clone()], Format::Bc7, &Modes56::default(), None).is_err());
    assert!(compress(&levels, Format::Bc5, &Modes56::default(), Some(CUTOFF)).is_err());

    let file = ktx::write(&good).unwrap();
    assert!((0..file.len()).step_by(37).all(|n| ktx::read(&file[..n]).is_err()));
    // A damaged file is refused or read as something else, but never brings the reader down.
    let mut r = Random(9);
    for i in (0..600).chain((600..file.len()).step_by(61)) {
        let mut bad = file.clone();
        bad[i] ^= 1 + r.next(255) as u8;
        if let Ok(t) = ktx::read(&bad) {
            assert_eq!((t.format, t.width, t.levels.len()), (Format::Bc7, 128, 8), "byte {i}");
        }
    }
}
