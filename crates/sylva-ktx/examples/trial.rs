//! Compresses one PAM image (RGBA, 8 bits) and prints error, size and time:
//! `trial <in.pam> <bc4|bc5|bc7|bc7srgb> <out.ktx2> [cutout]`
//! PNG to PAM: `ffmpeg -i x.png -pix_fmt rgba x.pam`. Writes the decoded levels beside the output, as `.rgba`.
//! The mips here are plain averages, or 0 and 255 for a cut-out's alpha; the real ones come from `sylva-core`.

use std::time::Instant;
use sylva_ktx::*;

fn halve(a: &Image, cut: bool) -> Image<'static> {
    let (w, h) = ((a.width / 2).max(1), (a.height / 2).max(1));
    let mut out = vec![];
    for y in 0..h {
        for x in 0..w {
            for c in 0..4 {
                let at = |dx: u32, dy: u32| {
                    let (x, y) = ((2 * x + dx).min(a.width - 1), (2 * y + dy).min(a.height - 1));
                    a.rgba[((y * a.width + x) * 4 + c) as usize] as u32
                };
                let v = (at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4;
                out.push(if cut && c == 3 { if v >= 128 { 255 } else { 0 } } else { v as u8 });
            }
        }
    }
    Image::new(w, h, out).unwrap()
}

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let file = std::fs::read(&args[0])?;
    let end = file.windows(7).position(|w| w == b"ENDHDR\n").ok_or("not a PAM file")? + 7;
    let head = std::str::from_utf8(&file[..end])?;
    let field = |k: &str| head.lines().find_map(|l| l.strip_prefix(k)?.trim().parse::<u32>().ok()).ok_or("PAM header");
    if field("DEPTH")? != 4 || field("MAXVAL")? != 255 {
        return Err("needs RGBA with 8 bits".into());
    }
    let cut = args.get(3).is_some_and(|a| a == "cutout");
    let (format, channels) = match args[1].as_str() {
        "bc4" => (Format::Bc4, 1),
        "bc5" => (Format::Bc5, 2),
        "bc7" => (Format::Bc7, 4),
        _ => (Format::Bc7Srgb, 4),
    };
    let mut levels = vec![Image::new(field("WIDTH")?, field("HEIGHT")?, &file[end..])?];
    while levels.last().unwrap().width.max(levels.last().unwrap().height) > 1 {
        levels.push(halve(levels.last().unwrap(), cut));
    }
    let t0 = Instant::now();
    let (texture, repairs) = compress(&levels, format, &Modes56::default(), cut.then_some(CUTOFF))?;
    let encode = t0.elapsed();
    let t0 = Instant::now();
    let packed = ktx::write(&texture)?;
    let pack = t0.elapsed();
    std::fs::write(&args[2], &packed)?;
    let decoded = ktx::read(&packed)?.decode()?;
    std::fs::write(format!("{}.rgba", args[2]), decoded.iter().flat_map(|l| l.rgba.iter().copied()).collect::<Vec<_>>())?;

    let pairs = || levels[0].rgba.as_chunks::<4>().0.iter().zip(decoded[0].rgba.as_chunks::<4>().0);
    for c in 0..channels {
        let (sum, max) = pairs().fold((0u64, 0), |(s, m), (a, b)| {
            let d = a[c].abs_diff(b[c]);
            (s + (d as u64).pow(2), m.max(d))
        });
        let mse = sum as f64 / pairs().len() as f64;
        println!("channel {c}: {:.2} dB, worst {max}", 10.0 * (255.0 * 255.0 / mse).log10());
    }
    if format == Format::Bc5 {
        let normal = |t: &[u8]| {
            let [x, y] = [t[0], t[1]].map(|v| v as f64 / 127.5 - 1.0);
            let z = (1.0 - x * x - y * y).max(0.0).sqrt();
            let l = (x * x + y * y + z * z).sqrt();
            [x / l, y / l, z / l]
        };
        let mut angles: Vec<f64> = pairs()
            .map(|(a, b)| {
                let (a, b) = (normal(a), normal(b));
                (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt().min(2.0) / 2.0
            })
            .map(|half| 2.0 * half.asin().to_degrees())
            .collect();
        angles.sort_by(f64::total_cmp);
        let mean = angles.iter().sum::<f64>() / angles.len() as f64;
        println!("angle: mean {mean:.2}, worst 1% from {:.2} degrees", angles[angles.len() * 99 / 100]);
    }
    let (blocks, texels) = repairs.iter().fold((0, 0), |(b, t), r| (b + r.blocks, t + r.texels));
    let r = repairs[0];
    if cut {
        println!("repaired {blocks} blocks with {texels} wrong texels, {} and {} of them in level 0", r.blocks, r.texels);
        println!("alpha moved {:.1} on average, {} at most", r.alpha_sum as f64 / (r.blocks.max(1) * 16) as f64, r.alpha_max);
        println!("wrong after repair: {:?}", wrong_side(&levels, &decoded, CUTOFF)?);
    }
    let raw: usize = texture.levels.iter().map(Vec::len).sum();
    println!("{raw} bytes on the card, {} in the file; encoded in {encode:.2?}, packed in {pack:.2?}", packed.len());
    Ok(())
}
