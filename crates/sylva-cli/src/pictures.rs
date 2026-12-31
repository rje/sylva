//! `sylva compare` and `sylva colour`: a photo beside the plant, and the colours of a picture as a recipe wants them.

use anyhow::{Context, Result, bail, ensure};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbImage, imageops};
use std::path::Path;
use std::str::FromStr;
use glam::Vec3;
use sylva_core::{GeneratedAsset, SpeciesRecipe};
use sylva_render::{Camera, RenderSceneSettings, SylvaRenderer};
use sylva_verify::views::{FOV_DEG, Light, fixed, settings};

/// Four numbers from 0 to 1 with commas between them: left, top, right and bottom of a part of a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part([f32; 4]);

impl Part {
    pub const WHOLE: Self = Self([0.0, 0.0, 1.0, 1.0]);

    /// In pixels: left, top, width, height.
    fn of(self, wide: u32, high: u32) -> [u32; 4] {
        let at = |v: f32, n: u32| ((v * n as f32).round() as u32).min(n - 1);
        let (x, y) = (at(self.0[0], wide), at(self.0[1], high));
        let end = |v: f32, n: u32| (v * n as f32).round() as u32;
        [x, y, end(self.0[2], wide).clamp(x + 1, wide) - x, end(self.0[3], high).clamp(y + 1, high) - y]
    }
}

fn shares(text: &str) -> Result<Vec<f32>, String> {
    text.split(',').map(|s| s.trim().parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v)).ok_or(format!("`{s}` is not a number from 0 to 1"))).collect()
}

impl FromStr for Part {
    type Err = String;
    fn from_str(text: &str) -> Result<Self, String> {
        match shares(text)?[..] {
            [a, b, c, d] if a < c && b < d => Ok(Self([a, b, c, d])),
            _ => Err("this takes left,top,right,bottom as shares of the picture, such as 0.2,0.1,0.8,0.9".into()),
        }
    }
}

/// A place in a picture and how far round it to look, all as shares of it.
#[derive(Clone, Copy, Debug)]
pub struct Spot([f32; 3]);

impl FromStr for Spot {
    type Err = String;
    fn from_str(text: &str) -> Result<Self, String> {
        match shares(text)?[..] {
            [x, y] => Ok(Self([x, y, 0.01])),
            [x, y, r] => Ok(Self([x, y, r])),
            _ => Err("this takes x,y as shares of the picture from its top left corner, such as 0.4,0.6, or x,y,radius".into()),
        }
    }
}

/// A photo the way it was held.
fn open(file: &Path) -> Result<DynamicImage> {
    let mut from = ImageReader::open(file).with_context(|| format!("cannot open {}", file.display()))?.with_guessed_format()?.into_decoder().with_context(|| format!("{} is not a PNG or JPEG picture", file.display()))?;
    let way = from.orientation()?;
    let mut img = DynamicImage::from_decoder(from)?;
    img.apply_orientation(way);
    Ok(img)
}

/// What stands beside the photo.
pub struct Beside<'a> {
    pub shot: &'a crate::watch::Shot,
    pub crop: Part,
    pub part: Part,
    /// Where the plant stands in the whole photo. Then it is drawn there too, from eye level.
    pub fit: Option<Part>,
    pub turn: f32,
    pub light: Light,
}

/// A camera at eye level that looks straight ahead, as one that keeps trunks upright, and the part of its picture that shows the plant in the box `fit` of a
/// picture `aspect` times as wide as high. Also how many times as wide as high the plant is as seen from there.
fn stand_in(renderer: &SylvaRenderer, gpu: &sylva_render::GpuAsset, asset: &GeneratedAsset, fit: [f32; 4], aspect: f32, turn: f32) -> Result<(Camera, [f32; 4], f32)> {
    let (lo, hi) = asset.drawn_bounds();
    let (mid, tall) = ((lo + hi) * 0.5, (hi.y - lo.y).max(0.02));
    let wide = (hi.x - lo.x).max(hi.z - lo.z).max(tall);
    let toward = Vec3::new(turn.cos(), 0.0, turn.sin());
    let away = 0.62 * wide / (0.5 * FOV_DEG).to_radians().tan() + 0.5 * wide;
    let eye = Vec3::new(mid.x, lo.y + (0.5 * tall).min(1.6), mid.z) + toward * away;
    let look = |half: f32| Camera { eye, target: eye - toward, fov_y_deg: 2.0 * half.atan().to_degrees() };
    // Where the plant lies in a picture that surely has all of it. Everything is measured at one metre from the eye.
    const N: u32 = 1024;
    let all = 1.1 * wide.max(hi.y - eye.y).max(eye.y - lo.y) / (away - 0.71 * wide);
    let bare = RenderSceneSettings { isolate: true, show_mannequin: false, ..Default::default() };
    let drawn = renderer.render_supersampled(gpu, &look(all), N, N, 1, &bare)?;
    let (mut x, mut y) = ([N, 0], [N, 0]);
    for (px, py, _) in drawn.enumerate_pixels().filter(|p| p.2.0[3] > 0) {
        (x, y) = ([x[0].min(px), x[1].max(px + 1)], [y[0].min(py), y[1].max(py + 1)]);
    }
    ensure!(x[0] < x[1], "the plant cannot be seen from the side");
    let at = |v: u32| (v as f32 / N as f32 * 2.0 - 1.0) * all;
    let (left, right, top, foot) = (at(x[0]), at(x[1]), at(y[0]), at(y[1]));
    // The same height and foot as in the photo, and the same middle.
    let high = (foot - top) / (fit[3] - fit[1]);
    let frame_top = foot - fit[3] * high;
    let frame_left = 0.5 * (left + right) - 0.5 * (fit[0] + fit[2]) * high * aspect;
    let frame = [frame_left, frame_top, frame_left + high * aspect, frame_top + high];
    let half = frame.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    Ok((look(half), frame.map(|v| 0.5 + 0.5 * v / half), (right - left) / (foot - top)))
}

/// The photo on the left and the plant on the right, in the same shape and size.
pub fn compare(recipe: &SpeciesRecipe, photo: &Path, out: &Path, how: &Beside) -> Result<()> {
    let photo = open(photo)?;
    let [x, y, w, h] = how.crop.of(photo.width(), photo.height());
    let high = how.shot.size;
    let wide = (high as f32 * w as f32 / h as f32).round() as u32;
    ensure!((32..=8192).contains(&wide), "this part of the photo is too narrow or too wide");
    let left = photo.crop_imm(x, y, w, h).resize_exact(wide, high, imageops::FilterType::CatmullRom).to_rgb8();

    let asset = crate::watch::grow(recipe, how.shot)?;
    let renderer = SylvaRenderer::new_headless()?;
    let gpu = renderer.upload_asset(&asset);
    let mut seen = String::new();
    let (camera, settings, part, square) = if let Some(fit) = how.fit {
        ensure!(how.shot.view == "plant", "--fit is for the whole plant; for the view {} choose a --part", how.shot.view);
        ensure!(how.part == Part::WHOLE, "--fit finds the part by itself; leave --part out");
        // From shares of the whole photo to shares of what is used of it.
        let [l, t, r, b] = how.crop.0;
        let fit = [(fit.0[0] - l) / (r - l), (fit.0[1] - t) / (b - t), (fit.0[2] - l) / (r - l), (fit.0[3] - t) / (b - t)];
        let aspect = wide as f32 / high as f32;
        let (camera, part, spread) = stand_in(&renderer, &gpu, &asset, fit, aspect, how.turn.to_radians())?;
        seen = format!("\nIn the photo it is {:.2} times as wide as high, yours {spread:.2}.", (fit[2] - fit[0]) * aspect / (fit[3] - fit[1]));
        let settings = settings(how.light, camera.eye - camera.target);
        (camera, settings, part, true)
    } else {
        let views = fixed(&asset, how.turn.to_radians(), how.light);
        let Some(v) = views.iter().find(|v| v.name == how.shot.view) else {
            bail!("this plant has no view '{}'; it has {}", how.shot.view, views.iter().map(|v| v.name).collect::<Vec<_>>().join(", "));
        };
        (v.camera.clone(), v.settings.clone(), how.part.0, false)
    };
    // The part is cut from a picture that is as much larger, so that it stays sharp.
    let [l, t, r, b] = part;
    let (full_w, full_h) = if square { ((wide as f32 / (r - l)).max(high as f32 / (b - t)), 0.0) } else { (wide as f32 / (r - l), high as f32 / (b - t)) };
    let full_h = if square { full_w } else { full_h };
    let scale = (4096.0 / full_w.max(full_h)).min(1.0);
    let size = ((full_w * scale).round().max(16.0) as u32, (full_h * scale).round().max(16.0) as u32);
    let drawn = renderer.render_supersampled(&gpu, &camera, size.0, size.1, 2, &settings)?;
    let [x, y, w, h] = Part(part.map(|v| v.clamp(0.0, 1.0))).of(size.0, size.1);
    let right = DynamicImage::ImageRgba8(drawn).crop_imm(x, y, w, h).resize_exact(wide, high, imageops::FilterType::CatmullRom).to_rgb8();

    const GAP: u32 = 8;
    let mut sheet = RgbImage::from_pixel(2 * wide + GAP, high, image::Rgb([255, 255, 255]));
    imageops::replace(&mut sheet, &left, 0, 0);
    imageops::replace(&mut sheet, &right, i64::from(wide + GAP), 0);
    sheet.save(out).with_context(|| format!("cannot write {}", out.display()))?;
    println!("Wrote {}: the photo on the left, {} on the right ({}, view {}).{seen}", out.display(), recipe.id, crate::watch::extent(&asset), how.shot.view);
    crate::warn_unread(recipe);
    Ok(())
}

type Rgb = [f32; 3];

fn linear(v: u8) -> f32 {
    let v = f32::from(v) / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn shown(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    ((if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) * 255.0).round() as u8
}

fn said(c: Rgb) -> String {
    format!("rgb({:.3}, {:.3}, {:.3})   #{:02x}{:02x}{:02x}", c[0], c[1], c[2], shown(c[0]), shown(c[1]), shown(c[2]))
}

/// The middle one of the colours round a place, for each channel: a speck of light or dirt does not count.
fn colour_at(img: &RgbImage, Spot([x, y, r]): Spot) -> Rgb {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let (cx, cy, r) = (x * (w - 1.0), y * (h - 1.0), (r * w).max(0.5));
    let mut all: [Vec<u8>; 3] = Default::default();
    for py in (cy - r).max(0.0) as u32..=((cy + r) as u32).min(img.height() - 1) {
        for px in (cx - r).max(0.0) as u32..=((cx + r) as u32).min(img.width() - 1) {
            if (px as f32 - cx).hypot(py as f32 - cy) <= r + 0.5 {
                all.iter_mut().zip(img.get_pixel(px, py).0).for_each(|(a, v)| a.push(v));
            }
        }
    }
    all.map(|mut a| {
        let mid = a.len() / 2;
        linear(*a.select_nth_unstable(mid).1)
    })
}

/// The few colours that a picture is mostly made of: each with its share and a place where it is found.
fn main_colours(img: &RgbImage, count: usize) -> Vec<(Rgb, f32, [f32; 2])> {
    let step = ((img.width() * img.height()) as f32 / 20_000.0).sqrt().max(1.0) as usize;
    // Compared as the eye sees them, not as light adds up.
    let dots: Vec<(Rgb, [f32; 2])> = (0..img.height())
        .step_by(step)
        .flat_map(|y| (0..img.width()).step_by(step).map(move |x| (x, y)))
        .map(|(x, y)| (img.get_pixel(x, y).0.map(f32::from), [x as f32 / img.width() as f32, y as f32 / img.height() as f32]))
        .collect();
    let apart = |a: &Rgb, b: &Rgb| a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f32>();
    // Each start is the colour furthest from those before it.
    let mut mids = vec![dots[dots.len() / 2].0];
    while mids.len() < count {
        let far = |d: &(Rgb, [f32; 2])| mids.iter().map(|m| apart(m, &d.0)).fold(f32::MAX, f32::min);
        let next = dots.iter().max_by(|a, b| far(a).total_cmp(&far(b))).expect("a picture has dots");
        if far(next) < 64.0 {
            break;
        }
        mids.push(next.0);
    }
    let nearest = |mids: &[Rgb], c: &Rgb| (0..mids.len()).min_by(|a, b| apart(&mids[*a], c).total_cmp(&apart(&mids[*b], c))).unwrap_or(0);
    for _ in 0..12 {
        let mut sums = vec![([0.0f32; 3], 0.0f32); mids.len()];
        for (c, _) in &dots {
            let s = &mut sums[nearest(&mids, c)];
            s.0.iter_mut().zip(c).for_each(|(s, v)| *s += v);
            s.1 += 1.0;
        }
        mids = mids.iter().zip(sums).map(|(old, (s, n))| if n > 0.0 { s.map(|v| v / n) } else { *old }).collect();
    }
    let mut out: Vec<_> = mids
        .iter()
        .enumerate()
        .filter_map(|(k, m)| {
            let own: Vec<_> = dots.iter().filter(|d| nearest(&mids, &d.0) == k).collect();
            let at = own.iter().min_by(|a, b| apart(m, &a.0).total_cmp(&apart(m, &b.0)))?.1;
            Some((m.map(|v| linear(v.round() as u8)), own.len() as f32 / dots.len() as f32, at))
        })
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

/// Prints the colours at `spots`, or the main ones. What is seen at `white` counts as white paper, which takes the light out of the photo.
pub fn colours(file: &Path, spots: &[Spot], white: Option<Spot>) -> Result<()> {
    const PAPER: f32 = 0.9;
    let img = open(file)?.to_rgb8();
    let light = white.map_or([1.0; 3], |w| colour_at(&img, w).map(|v| PAPER / v.max(0.01)));
    let real = |c: Rgb| [c[0] * light[0], c[1] * light[1], c[2] * light[2]].map(|v| v.min(1.0));
    if spots.is_empty() {
        println!("share   found at     colour");
        for (c, share, at) in main_colours(&img, 8) {
            println!("{:4.0}%   {:.2},{:.2}   {}", share * 100.0, at[0], at[1], said(real(c)));
        }
    }
    for s in spots {
        println!("{:.2},{:.2}   {}", s.0[0], s.0[1], said(real(colour_at(&img, *s))));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_and_spots_are_read_or_refused() {
        assert_eq!("0.25,0,0.75,0.5".parse::<Part>().unwrap().of(400, 200), [100, 0, 200, 100]);
        for bad in ["", "0,0,1", "0.5,0,0.5,1", "0,0,2,1", "a,0,1,1"] {
            assert!(bad.parse::<Part>().is_err(), "{bad}");
        }
        assert!("0.5,0.5".parse::<Spot>().is_ok() && "0.5,0.5,0.1".parse::<Spot>().is_ok() && "0.5".parse::<Spot>().is_err());
    }

    #[test]
    fn a_colour_comes_back_as_the_light_it_is() {
        let img = RgbImage::from_fn(100, 100, |x, _| if x < 70 { image::Rgb([188, 188, 188]) } else { image::Rgb([255, 0, 0]) });
        let grey = colour_at(&img, Spot([0.3, 0.5, 0.02]));
        assert!(grey.iter().all(|v| (v - 0.5).abs() < 0.01), "{grey:?}");
        let main = main_colours(&img, 8);
        assert_eq!(main.len(), 2);
        assert!((main[0].1 - 0.7).abs() < 0.02 && main[1].2[0] > 0.69);
        assert_eq!((0..=255).map(|v| shown(linear(v))).collect::<Vec<_>>(), (0..=255).collect::<Vec<u8>>());
    }
}
