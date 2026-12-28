//! Simple CPU RGBA/RGB image buffers for procedural PBR bark and leaf venation baking.

use std::path::Path;

#[derive(Clone, Debug)]
pub struct ImageBuf {
    pub width: u32,
    pub height: u32,
    /// RGBA8 row-major pixels.
    pub data: Vec<u8>,
}

impl ImageBuf {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            data: vec![0u8; (width * height * 4) as usize],
        }
    }

    #[inline]
    pub fn set_rgba(&mut self, x: u32, y: u32, r: u8, g: u8, b: u8, a: u8) {
        let idx = ((y * self.width + x) * 4) as usize;
        self.data[idx] = r;
        self.data[idx + 1] = g;
        self.data[idx + 2] = b;
        self.data[idx + 3] = a;
    }

    pub fn write_png(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let writer = std::io::BufWriter::new(file);
        let encoder = image::codecs::png::PngEncoder::new_with_quality(
            writer,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Sub,
        );
        image::ImageEncoder::write_image(
            encoder,
            &self.data,
            self.width,
            self.height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| e.to_string())
    }

    pub fn write_png_rgb8(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut rgb = Vec::with_capacity((self.width * self.height * 3) as usize);
        for px in self.data.as_chunks::<4>().0 {
            rgb.push(px[0]);
            rgb.push(px[1]);
            rgb.push(px[2]);
        }
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let writer = std::io::BufWriter::new(file);
        let encoder = image::codecs::png::PngEncoder::new_with_quality(
            writer,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Sub,
        );
        image::ImageEncoder::write_image(
            encoder,
            &rgb,
            self.width,
            self.height,
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|e| e.to_string())
    }

    pub fn write_png_l8(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut l8 = Vec::with_capacity((self.width * self.height) as usize);
        for px in self.data.as_chunks::<4>().0 {
            l8.push(px[0]);
        }
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let writer = std::io::BufWriter::new(file);
        let encoder = image::codecs::png::PngEncoder::new_with_quality(
            writer,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Sub,
        );
        image::ImageEncoder::write_image(
            encoder,
            &l8,
            self.width,
            self.height,
            image::ExtendedColorType::L8,
        )
        .map_err(|e| e.to_string())
    }

    /// The levels every renderer, baker and export uses. `colour`: sRGB, with or without a cutout; otherwise plain numbers.
    pub fn mips(&self, colour: bool) -> Vec<ImageBuf> {
        match colour {
            true if self.has_cutout() => self.generate_mip_chain_cutout(crate::ALPHA_CUTOFF),
            true => self.generate_mip_chain_srgb(),
            false => self.generate_mip_chain(),
        }
    }

    /// Generate a box-filtered mipmap chain (level 0 = self down to 1×1), averaging the stored values.
    pub fn generate_mip_chain(&self) -> Vec<ImageBuf> {
        self.mip_chain(|v| v as f32, |v| v.round() as u8)
    }

    /// The same for sRGB colour, averaged as light the way engines do it. Averaging the stored values darkens mips.
    pub fn generate_mip_chain_srgb(&self) -> Vec<ImageBuf> {
        let lut: Vec<f32> = (0..256).map(|v| srgb_eotf(v as f32 / 255.0)).collect();
        // A step of the table is a fifth of a level where the curve is steepest.
        const STEPS: usize = 1 << 14;
        static BACK: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        let back = BACK.get_or_init(|| (0..=STEPS).map(|i| (srgb_oetf(i as f32 / STEPS as f32) * 255.0).round() as u8).collect());
        self.mip_chain(|v| lut[v as usize], |v| back[((v * STEPS as f32 + 0.5) as usize).min(STEPS)])
    }

    fn mip_chain(&self, decode: impl Fn(u8) -> f32, encode: impl Fn(f32) -> u8) -> Vec<ImageBuf> {
        let mut chain = vec![self.clone()];
        let mut w = self.width;
        let mut h = self.height;
        while w > 1 || h > 1 {
            let nw = (w / 2).max(1);
            let nh = (h / 2).max(1);
            let prev = chain.last().unwrap();
            let mut next = ImageBuf::new(nw, nh);
            for y in 0..nh {
                for x in 0..nw {
                    let mut acc = [0.0f32; 4];
                    for dy in 0..2 {
                        for dx in 0..2 {
                            let sx = (x * 2 + dx).min(prev.width - 1);
                            let sy = (y * 2 + dy).min(prev.height - 1);
                            let i = ((sy * prev.width + sx) * 4) as usize;
                            for (sum, v) in acc[..3].iter_mut().zip(&prev.data[i..]) {
                                *sum += decode(*v);
                            }
                            acc[3] += prev.data[i + 3] as f32;
                        }
                    }
                    let di = ((y * nw + x) * 4) as usize;
                    for (v, sum) in next.data[di..].iter_mut().zip(&acc[..3]) {
                        *v = encode(sum * 0.25);
                    }
                    next.data[di + 3] = (acc[3] * 0.25).round() as u8;
                }
            }
            chain.push(next);
            w = nw;
            h = nh;
        }
        chain
    }

    /// Colour mip chain for alpha-tested textures. Every region keeps its coverage at every level: the share of texels that
    /// pass is spread by error diffusion (Yuksel, "Alpha Distribution for Alpha Testing", 2017). Plain box mips make
    /// cutout foliage dissolve with distance, and scaling alpha for the texture as a whole gives everything to its dense parts:
    /// leaves swell while thin things like spines, needles and stems vanish.
    pub fn generate_mip_chain_cutout(&self, cutoff: f32) -> Vec<ImageBuf> {
        self.spread_cutout(cutoff, self.generate_mip_chain_srgb())
    }

    /// The alpha of [`Self::generate_mip_chain_cutout`] alone; the smaller levels have no colour.
    pub fn mips_of_cutout(&self) -> Vec<ImageBuf> {
        let mut chain = vec![self.clone()];
        let (mut w, mut h) = (self.width, self.height);
        while w > 1 || h > 1 {
            (w, h) = ((w / 2).max(1), (h / 2).max(1));
            chain.push(ImageBuf::new(w, h));
        }
        self.spread_cutout(crate::ALPHA_CUTOFF, chain)
    }

    fn spread_cutout(&self, cutoff: f32, mut chain: Vec<ImageBuf>) -> Vec<ImageBuf> {
        let cut = (cutoff * 255.0).ceil() as u8;
        let (mut w, mut h) = (self.width as usize, self.height as usize);
        let mut cover: Vec<f32> = self.data.as_chunks::<4>().0.iter().map(|p| f32::from(u8::from(p[3] >= cut))).collect();
        for m in chain.iter_mut().skip(1) {
            let (nw, nh) = (m.width as usize, m.height as usize);
            cover = (0..nw * nh)
                .map(|i| {
                    let (x, y) = (i % nw * 2, i / nw * 2);
                    let at = |dx: usize, dy: usize| cover[(y + dy).min(h - 1) * w + (x + dx).min(w - 1)];
                    (at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) * 0.25
                })
                .collect();
            (w, h) = (nw, nh);
            let mut left = cover.clone();
            for y in 0..h {
                // Alternate rows run the other way, so that errors do not all drift to one side.
                let ahead: isize = if y % 2 == 0 { 1 } else { -1 };
                for k in 0..w {
                    let x = if ahead > 0 { k } else { w - 1 - k };
                    let want = left[y * w + x];
                    let on = want >= 0.5 && cover[y * w + x] > 0.0;
                    m.data[(y * w + x) * 4 + 3] = if on { 255 } else { 0 };
                    let off = want - f32::from(u8::from(on));
                    for (dx, dy, share) in [(ahead, 0, 7.0), (-ahead, 1, 3.0), (0, 1, 5.0), (ahead, 1, 1.0)] {
                        let (nx, ny) = (x as isize + dx, y + dy);
                        if (0..w as isize).contains(&nx) && ny < h && cover[ny * w + nx as usize] > 0.0 {
                            left[ny * w + nx as usize] += off * share / 16.0;
                        }
                    }
                }
            }
        }
        chain
    }

    pub fn has_cutout(&self) -> bool {
        self.data.as_chunks::<4>().0.iter().any(|p| p[3] < 250)
    }
}

pub fn srgb_eotf(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

pub fn srgb_oetf(v: f32) -> f32 {
    if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

#[derive(Clone, Debug)]
pub struct TextureSet {
    pub bark_albedo: ImageBuf,
    pub bark_normal: ImageBuf,
    /// Packed ORM: R = Ambient Occlusion / Cavity, G = Roughness, B = Metallic (0).
    pub bark_orm: ImageBuf,
    pub bark_height: ImageBuf,
    pub leaf_albedo: ImageBuf,
    pub leaf_normal: ImageBuf,
    /// Packed ORM: R = AO, G = Roughness, B = Metallic (0).
    pub leaf_orm: ImageBuf,
    pub leaf_sss: ImageBuf,
    /// Fine grain for flowers, fruit, spines and flesh. Averages `ACCENT_REF`; vertex colours carry the hue.
    pub accent_albedo: ImageBuf,
    pub accent_normal: ImageBuf,
    pub accent_orm: ImageBuf,
}

/// Linear grey that `accent_albedo` averages.
pub const ACCENT_REF: f32 = 0.5;

impl TextureSet {
    pub fn write_all(&self, dir: &Path) -> Result<(), String> {
        self.write_subset(dir, true)
    }

    pub fn write_bark_only(&self, dir: &Path) -> Result<(), String> {
        self.write_subset(dir, false)
    }

    pub fn write_accent(&self, dir: &Path) -> Result<(), String> {
        self.accent_albedo.write_png_rgb8(&dir.join("accent_albedo.png"))?;
        self.accent_normal.write_png_rgb8(&dir.join("accent_normal.png"))?;
        self.accent_orm.write_png_rgb8(&dir.join("accent_orm.png"))
    }

    fn write_subset(&self, dir: &Path, include_leaf: bool) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let mut jobs: Vec<(&ImageBuf, &str, bool)> = vec![
            (&self.bark_albedo, "bark_albedo.png", false),
            (&self.bark_normal, "bark_normal.png", false),
            (&self.bark_orm, "bark_orm.png", false),
            (&self.bark_height, "bark_height.png", true),
        ];
        if include_leaf {
            jobs.push((&self.leaf_albedo, "leaf_albedo.png", false));
            jobs.push((&self.leaf_normal, "leaf_normal.png", false));
            jobs.push((&self.leaf_orm, "leaf_orm.png", false));
            jobs.push((&self.leaf_sss, "leaf_sss.png", true));
        }
        std::thread::scope(|s| {
            let handles: Vec<_> = jobs
                .iter()
                .map(|(buf, name, is_gray)| {
                    let p = dir.join(name);
                    let gray = *is_gray;
                    s.spawn(move || if gray { buf.write_png_l8(&p) } else { buf.write_png_rgb8(&p) })
                })
                .collect();
            for h in handles {
                h.join().map_err(|_| "png thread panic".to_string())??;
            }
            Ok(())
        })
    }
}
