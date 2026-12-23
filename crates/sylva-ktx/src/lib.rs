//! Compressed textures for delivery: BC4, BC5 and BC7 in KTX2. See `docs/plans/delivery.md`, sections 3 and 4.
//!
//! The mip levels come from the caller. Work is split by rows of blocks and each block stands alone,
//! so the number of threads cannot change a byte.

pub mod bc45;
pub mod ktx;
pub mod mode5;
pub mod plant;

pub use mode5::{Modes56, Texels};
use rayon::prelude::*;
use std::borrow::Cow;

/// The lowest alpha that passes a cutoff of 0.5.
pub const CUTOFF: u8 = 128;

#[derive(Debug, Clone, PartialEq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// An encoder for BC7. The C++ one plugs in here; `Modes56` is the one in Rust.
/// The result for a block must depend on that block alone.
pub trait Bc7Encoder: Sync {
    fn encode(&self, blocks: &[Texels], out: &mut [[u8; 16]]);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Red.
    Bc4,
    /// Red and green.
    Bc5,
    Bc7,
    Bc7Srgb,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::Bc4, Format::Bc5, Format::Bc7, Format::Bc7Srgb];

    pub fn block_bytes(self) -> usize {
        if self == Format::Bc4 { 8 } else { 16 }
    }
}

/// RGBA8, first row at the top.
#[derive(Debug, Clone, PartialEq)]
pub struct Image<'a> {
    pub width: u32,
    pub height: u32,
    pub rgba: Cow<'a, [u8]>,
}

impl<'a> Image<'a> {
    pub fn new(width: u32, height: u32, rgba: impl Into<Cow<'a, [u8]>>) -> Result<Self> {
        let rgba = rgba.into();
        if width == 0 || height == 0 || rgba.len() as u64 != width as u64 * height as u64 * 4 {
            return Err(Error(format!("{} bytes for {width} x {height} texels", rgba.len())));
        }
        Ok(Self { width, height, rgba })
    }

    /// Past the edge, the last row and column repeat.
    fn block(&self, bx: u32, by: u32) -> Texels {
        std::array::from_fn(|i| {
            let x = (bx * 4 + i as u32 % 4).min(self.width - 1) as usize;
            let y = (by * 4 + i as u32 / 4).min(self.height - 1) as usize;
            let at = (y * self.width as usize + x) * 4;
            self.rgba[at..at + 4].try_into().unwrap()
        })
    }
}

/// Blocks of every level, largest level first.
#[derive(Debug, Clone, PartialEq)]
pub struct Texture {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub levels: Vec<Vec<u8>>,
}

/// What `compress` had to encode again in one level.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Repairs {
    pub blocks: usize,
    /// Texels on the wrong side before the repair.
    pub texels: usize,
    /// Sum and maximum of the change of alpha in the repaired blocks.
    pub alpha_sum: u64,
    pub alpha_max: u8,
}

impl Repairs {
    fn add(self, o: Self) -> Self {
        Self {
            blocks: self.blocks + o.blocks,
            texels: self.texels + o.texels,
            alpha_sum: self.alpha_sum + o.alpha_sum,
            alpha_max: self.alpha_max.max(o.alpha_max),
        }
    }
}

fn level_size(width: u32, height: u32, level: u32) -> (u32, u32) {
    ((width >> level).max(1), (height >> level).max(1))
}

pub(crate) fn level_bytes(format: Format, width: u32, height: u32, level: u32) -> u64 {
    let (w, h) = level_size(width, height, level);
    w.div_ceil(4) as u64 * h.div_ceil(4) as u64 * format.block_bytes() as u64
}

fn wrong(a: &Texels, b: &Texels, cutoff: u8) -> usize {
    a.iter().zip(b).filter(|(a, b)| (a[3] >= cutoff) != (b[3] >= cutoff)).count()
}

fn bc7_row(blocks: &[Texels], encoder: &dyn Bc7Encoder, cutoff: Option<u8>) -> (Vec<u8>, Repairs) {
    let mut out = vec![[0; 16]; blocks.len()];
    encoder.encode(blocks, &mut out);
    let mut repairs = Repairs::default();
    if let Some(cutoff) = cutoff {
        for (t, o) in blocks.iter().zip(&mut out) {
            let texels = wrong(t, &mode5::decode(o), cutoff);
            if texels > 0 {
                *o = mode5::repair(t, cutoff);
                let moved = || t.iter().zip(mode5::decode(o)).map(|(a, b)| a[3].abs_diff(b[3]));
                let alpha_sum = moved().map(u64::from).sum();
                repairs = repairs.add(Repairs { blocks: 1, texels, alpha_sum, alpha_max: moved().max().unwrap() });
            }
        }
    }
    (out.into_flattened(), repairs)
}

/// Compresses ready-made levels. `cutoff` is for cut-outs in BC7: the lowest alpha that passes. Blocks in which
/// a texel would change sides are then encoded again. `encoder` is not used for BC4 and BC5.
pub fn compress(levels: &[Image], format: Format, encoder: &dyn Bc7Encoder, cutoff: Option<u8>) -> Result<(Texture, Vec<Repairs>)> {
    let first = levels.first().ok_or_else(|| Error("no levels".into()))?;
    let (width, height) = (first.width, first.height);
    if cutoff.is_some() && !matches!(format, Format::Bc7 | Format::Bc7Srgb) {
        return Err(Error(format!("{format:?} has no alpha to cut out")));
    }
    let (mut data, mut repairs) = (vec![], vec![]);
    for (i, l) in levels.iter().enumerate() {
        if i > 31 || (l.width, l.height) != level_size(width, height, i as u32) {
            return Err(Error(format!("level {i} of {width} x {height} is {} x {}", l.width, l.height)));
        }
        let row = |by: u32| {
            let blocks: Vec<_> = (0..l.width.div_ceil(4)).map(|bx| l.block(bx, by)).collect();
            match format {
                Format::Bc4 => (blocks.iter().flat_map(|t| bc45::encode_bc4(&t.map(|t| t[0]))).collect(), Repairs::default()),
                Format::Bc5 => {
                    let rows = blocks.iter().flat_map(|t| bc45::encode_bc5(&t.map(|t| t[0]), &t.map(|t| t[1])));
                    (rows.collect(), Repairs::default())
                }
                _ => bc7_row(&blocks, encoder, cutoff),
            }
        };
        let rows: Vec<(Vec<u8>, Repairs)> = (0..l.height.div_ceil(4)).into_par_iter().map(row).collect();
        repairs.push(rows.iter().fold(Repairs::default(), |a, r| a.add(r.1)));
        data.push(rows.into_iter().flat_map(|r| r.0).collect());
    }
    Ok((Texture { format, width, height, levels: data }, repairs))
}

impl Texture {
    /// All levels as pixels. BC4 fills red only, BC5 red and green, as on a graphics card.
    pub fn decode(&self) -> Result<Vec<Image<'static>>> {
        let level = |(i, data): (usize, &Vec<u8>)| {
            if i > 31 || data.len() as u64 != level_bytes(self.format, self.width, self.height, i as u32) {
                return Err(Error(format!("level {i} has {} bytes", data.len())));
            }
            let (w, h) = level_size(self.width, self.height, i as u32);
            let (w, across) = (w as usize, w.div_ceil(4) as usize);
            let size = self.format.block_bytes();
            let mut rgba = vec![0; w * h as usize * 4];
            rgba.par_chunks_mut(w * 16).zip(data.par_chunks(across * size)).for_each(|(pixels, row)| {
                for (bx, b) in row.chunks_exact(size).enumerate() {
                    let texels: Texels = match self.format {
                        Format::Bc4 => bc45::decode_bc4(b.try_into().unwrap()).map(|r| [r, 0, 0, 255]),
                        Format::Bc5 => {
                            let (r, g) = bc45::decode_bc5(b.try_into().unwrap());
                            std::array::from_fn(|i| [r[i], g[i], 0, 255])
                        }
                        _ => mode5::decode(b.try_into().unwrap()),
                    };
                    for (i, t) in texels.iter().enumerate() {
                        let (x, at) = (bx * 4 + i % 4, (i / 4 * w + bx * 4 + i % 4) * 4);
                        if x < w && at < pixels.len() {
                            pixels[at..at + 4].copy_from_slice(t);
                        }
                    }
                }
            });
            Image::new(w as u32, h, rgba)
        };
        self.levels.iter().enumerate().map(level).collect()
    }
}

/// The check of cut-outs: how many texels of each level lie on the other side of the cutoff than in `source`.
/// Anything but zeros is a fault. Takes pixels, so that another decoder can supply them.
pub fn wrong_side(source: &[Image], decoded: &[Image], cutoff: u8) -> Result<Vec<usize>> {
    if source.len() != decoded.len() {
        return Err(Error(format!("{} levels instead of {}", decoded.len(), source.len())));
    }
    let count = |(i, (a, b)): (usize, (&Image, &Image))| {
        if (a.width, a.height, a.rgba.len()) != (b.width, b.height, b.rgba.len()) {
            return Err(Error(format!("level {i} is {} x {} instead of {} x {}", b.width, b.height, a.width, a.height)));
        }
        let pairs = a.rgba.as_chunks::<4>().0.iter().zip(b.rgba.as_chunks::<4>().0);
        Ok(pairs.filter(|(a, b)| (a[3] >= cutoff) != (b[3] >= cutoff)).count())
    };
    source.iter().zip(decoded).enumerate().map(count).collect()
}
