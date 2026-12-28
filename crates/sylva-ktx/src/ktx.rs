//! KTX 2.0: a writer for what this crate makes, and a reader for the same.
//! KTX specification 2.0, sections 2 to 5; descriptors after the Khronos Data Format Specification 1.4, sections 5.6.4 to 5.6.7.

use crate::{Error, Format, Result, Texture, level_bytes};
use structured_zstd::{decoding::FrameDecoder, encoding};

const MAGIC: [u8; 12] = *b"\xABKTX 20\xBB\r\n\x1A\n";
const ZSTANDARD: u32 = 2;
/// 19 takes eight times as long and saves 2 to 4% of the file. Changing this changes every file.
const EFFORT: i32 = 7;
/// Keys in the order the specification asks for. First row at the top, first texel at the left.
const VALUES: [(&str, &str); 2] = [("KTXorientation", "rd"), ("KTXwriter", "Sylva")];
const MIN_SIDE: u32 = 128;

/// Number, colour model, transfer function (1 linear, 2 sRGB) and samples.
fn numbers(f: Format) -> (u32, u32, u32, u32) {
    match f {
        Format::Bc4 => (139, 131, 1, 1),
        Format::Bc5 => (141, 132, 1, 2),
        Format::Bc7 => (145, 134, 1, 1),
        Format::Bc7Srgb => (146, 134, 2, 1),
    }
}

fn descriptor(f: Format) -> Vec<u8> {
    let (_, model, transfer, samples) = numbers(f);
    let block = 24 + 16 * samples;
    let bits = 8 * f.block_bytes() as u32 / samples;
    // Version 2, BT.709 primaries, straight alpha, blocks of 4 x 4 texels.
    let mut words = vec![4 + block, 0, 2 | block << 16, model | 1 << 8 | transfer << 16, 0x0303, f.block_bytes() as u32, 0];
    for s in 0..samples {
        words.extend([(s * bits) | ((bits - 1) << 16) | (s << 24), 0, 0, u32::MAX]);
    }
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn key_values() -> Vec<u8> {
    let mut out = vec![];
    for (key, value) in VALUES {
        let pair = format!("{key}\0{value}\0");
        out.extend((pair.len() as u32).to_le_bytes());
        out.extend(pair.bytes());
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}

fn check(t: &Texture) -> Result<()> {
    let (w, h) = (t.width, t.height);
    if !(w.is_power_of_two() && h.is_power_of_two() && w.min(h) >= MIN_SIDE) {
        return Err(Error(format!("{w} x {h}: sides must be powers of two from {MIN_SIDE} up")));
    }
    let full = w.max(h).ilog2() as usize + 1;
    if t.levels.len() != full {
        return Err(Error(format!("{} levels instead of {full}", t.levels.len())));
    }
    for (i, l) in t.levels.iter().enumerate() {
        let want = level_bytes(t.format, w, h, i as u32);
        if l.len() as u64 != want {
            return Err(Error(format!("level {i} has {} bytes instead of {want}", l.len())));
        }
    }
    Ok(())
}

pub fn write(t: &Texture) -> Result<Vec<u8>> {
    check(t)?;
    let (dfd, kvd) = (descriptor(t.format), key_values());
    let packed: Vec<_> =
        t.levels.iter().map(|l| encoding::compress_slice_to_vec(l, encoding::CompressionLevel::from_level(EFFORT))).collect();
    let dfd_at = 80 + 24 * packed.len();
    let kvd_at = dfd_at + dfd.len();
    let mut out = MAGIC.to_vec();
    let mut u32s = |v: &[usize]| v.iter().for_each(|&x| out.extend((x as u32).to_le_bytes()));
    u32s(&[numbers(t.format).0 as usize, 1, t.width as usize, t.height as usize, 0, 0, 1, packed.len(), ZSTANDARD as usize]);
    u32s(&[dfd_at, dfd.len(), kvd_at, kvd.len(), 0, 0, 0, 0]);
    // Smallest level first in the file, largest first in the index.
    let mut at = kvd_at + kvd.len() + packed.iter().map(Vec::len).sum::<usize>();
    for (p, l) in packed.iter().zip(&t.levels) {
        at -= p.len();
        [at, p.len(), l.len()].iter().for_each(|&x| out.extend((x as u64).to_le_bytes()));
    }
    out.extend(dfd);
    out.extend(kvd);
    packed.iter().rev().for_each(|p| out.extend(p));
    Ok(out)
}

/// Reads a file of `write` and refuses all else: other formats, sizes, descriptors or key values.
pub fn read(file: &[u8]) -> Result<Texture> {
    let err = |s: &str| Error(s.into());
    let part = |at: u64, len: u64| -> Result<&[u8]> {
        let end = at.checked_add(len).filter(|&e| e <= file.len() as u64).ok_or_else(|| err("file cut short"))?;
        Ok(&file[at as usize..end as usize])
    };
    let u32_at = |at: u64| Ok::<_, Error>(u32::from_le_bytes(part(at, 4)?.try_into().unwrap()));
    let u64_at = |at: u64| Ok::<_, Error>(u64::from_le_bytes(part(at, 8)?.try_into().unwrap()));
    if part(0, 12)? != MAGIC {
        return Err(err("not a KTX 2.0 file"));
    }
    let number = u32_at(12)?;
    let format = Format::ALL.into_iter().find(|&f| numbers(f).0 == number).ok_or_else(|| err("unknown format"))?;
    let (width, height, count) = (u32_at(20)?, u32_at(24)?, u32_at(40)?);
    if [u32_at(16)?, u32_at(28)?, u32_at(32)?, u32_at(36)?, u32_at(44)?] != [1, 0, 0, 1, ZSTANDARD] {
        return Err(err("not a plain 2D texture with Zstandard"));
    }
    if u64_at(64)? != 0 || u64_at(72)? != 0 {
        return Err(err("unexpected global data"));
    }
    if part(u32_at(48)? as u64, u32_at(52)? as u64)? != descriptor(format) {
        return Err(err("descriptor does not match the format"));
    }
    if part(u32_at(56)? as u64, u32_at(60)? as u64)? != key_values() {
        return Err(err("unexpected orientation or writer"));
    }
    if count == 0 || count > 32 || width == 0 || height == 0 {
        return Err(err("impossible size or level count"));
    }
    let mut levels = vec![];
    for i in 0..count {
        let entry = 80 + 24 * i as u64;
        let (data, size) = (part(u64_at(entry)?, u64_at(entry + 8)?)?, u64_at(entry + 16)?);
        if size != level_bytes(format, width, height, i) || size > 1 << 32 {
            return Err(Error(format!("level {i} states {size} bytes")));
        }
        let mut level = vec![0; size as usize];
        let got = FrameDecoder::new().decode_all(data, &mut level).map_err(|e| Error(format!("level {i}: {e}")))?;
        if got as u64 != size {
            return Err(Error(format!("level {i} holds {got} bytes instead of {size}")));
        }
        levels.push(level);
    }
    let t = Texture { format, width, height, levels };
    check(&t)?;
    Ok(t)
}
