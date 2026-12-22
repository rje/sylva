//! LOD verification: visual strips plus numbers measured against the instanced source at real switch sizes.

use crate::{font, Camera, GpuAsset, RenderSceneSettings, Representation, SylvaRenderer};
use anyhow::Result;
use glam::Vec3;
use image::{Rgba, RgbaImage};
use sylva_core::{GeneratedAsset, LOD_SCREEN_SIZES};

const VIEWPORT_PX: f32 = 1080.0;
const VIEW_FOV_DEG: f32 = 50.0;

/// How closely one representation reproduces the instanced plant (averaged over several views).
#[derive(Clone, Debug)]
pub struct LodReport {
    pub name: String,
    pub triangles: usize,
    /// Plant height in pixels on a 1080p screen at the switch distance.
    pub pixels: u32,
    /// Covered area relative to the source (1.0 = identical).
    pub coverage: f32,
    /// Intersection over union of the soft silhouettes.
    pub iou: f32,
    /// Mean plant colour difference in 0..255 sRGB units.
    pub color_delta: f32,
    /// Mean brightness relative to the source.
    pub luma: f32,
}

impl LodReport {
    /// Tolerances for a transition that does not visibly pop.
    pub fn passes(&self) -> bool {
        (0.88..=1.12).contains(&self.coverage) && (0.90..=1.10).contains(&self.luma) && self.color_delta < 12.0
    }
}

struct Framing {
    center: Vec3,
    height: f32,
    extent: f32,
}

fn framing(asset: &GeneratedAsset) -> Framing {
    let (lo, hi) = (asset.graph.bounds_min, asset.graph.bounds_max);
    let height = (hi.y - lo.y).max(0.05);
    let wide = (hi.x - lo.x).max(hi.z - lo.z);
    Framing { center: (lo + hi) * 0.5, height, extent: height.max(wide) * 1.12 }
}

/// Camera at the distance where the plant covers `frac` of a 1080p viewport, cropped to the plant.
fn switch_camera(f: &Framing, frac: f32, azimuth: f32, elevation: f32) -> (Camera, u32) {
    let dist = f.height / (2.0 * frac * (VIEW_FOV_DEG * 0.5).to_radians().tan());
    let dist = dist.max(f.extent * 1.1);
    let dir = Vec3::new(azimuth.cos() * elevation.cos(), elevation.sin(), azimuth.sin() * elevation.cos());
    let fov = 2.0 * (f.extent * 0.5 / dist).atan();
    let px = (f.extent / f.height * frac * VIEWPORT_PX).round().clamp(16.0, 1400.0) as u32;
    (Camera { eye: f.center + dir * dist, target: f.center, fov_y_deg: fov.to_degrees() }, px)
}

fn representations(gpu: &GpuAsset) -> Vec<(Representation, f32)> {
    let mut v: Vec<_> = (0..4).map(|i| (Representation::Lod(i), LOD_SCREEN_SIZES[i])).collect();
    v.push((Representation::Impostor, LOD_SCREEN_SIZES[4]));
    v.retain(|r| gpu.supports(r.0));
    v
}

fn describe(asset: &GeneratedAsset, r: Representation) -> (String, usize) {
    match r {
        Representation::Instanced => ("INSTANCED".into(), asset.effective_triangles()),
        Representation::Lod(i) => (
            format!("LOD{i}"),
            asset.lods.as_ref().and_then(|l| l.levels.get(i)).map_or(0, |l| l.mesh.triangle_count()),
        ),
        Representation::Impostor => ("IMPOSTOR".into(), 2),
    }
}

/// Measure every LOD and the impostor against a heavily supersampled render of the source.
pub fn check_lods(renderer: &SylvaRenderer, asset: &GeneratedAsset) -> Result<Vec<LodReport>> {
    let gpu = renderer.upload_asset(asset);
    let f = framing(asset);
    // Deliberately between baked impostor views, where blending is at its worst.
    let views = [(0.35f32, 0.10f32), (1.75, 0.22), (3.55, 0.06), (5.05, 0.40)];
    let mut out = Vec::new();
    for (r, frac) in representations(&gpu) {
        let (mut cov_a, mut cov_b, mut inter, mut union) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let (mut ca, mut cb) = ([0.0f64; 3], [0.0f64; 3]);
        for (az, el) in views {
            let (cam, px) = switch_camera(&f, frac, az, el);
            let mut s = RenderSceneSettings { show_mannequin: false, isolate: true, ..Default::default() };
            let ss = (2048 / px).clamp(2, 8);
            let truth = renderer.render_supersampled(&gpu, &cam, px, px, ss, &s)?;
            s.representation = r;
            let test = renderer.render_supersampled(&gpu, &cam, px, px, 2, &s)?;
            for (a, b) in truth.pixels().zip(test.pixels()) {
                let (x, y) = (a[3] as f64 / 255.0, b[3] as f64 / 255.0);
                cov_a += x;
                cov_b += y;
                inter += x.min(y);
                union += x.max(y);
                for c in 0..3 {
                    ca[c] += a[c] as f64;
                    cb[c] += b[c] as f64;
                }
            }
        }
        let ma = ca.map(|v| v / cov_a.max(1e-6));
        let mb = cb.map(|v| v / cov_b.max(1e-6));
        let luma = |m: [f64; 3]| m[0] * 0.2126 + m[1] * 0.7152 + m[2] * 0.0722;
        let (name, triangles) = describe(asset, r);
        out.push(LodReport {
            name,
            triangles,
            pixels: (frac * VIEWPORT_PX) as u32,
            coverage: (cov_b / cov_a.max(1e-6)) as f32,
            iou: (inter / union.max(1e-6)) as f32,
            color_delta: ((0..3).map(|c| (ma[c] - mb[c]).powi(2)).sum::<f64>() / 3.0).sqrt() as f32,
            luma: (luma(mb) / luma(ma).max(1e-6)) as f32,
        });
    }
    Ok(out)
}

/// Two rows: every representation at the same (close) size, then source vs LOD at the real switch size.
pub fn render_lod_strip(renderer: &SylvaRenderer, asset: &GeneratedAsset) -> Result<RgbaImage> {
    let gpu = renderer.upload_asset(asset);
    let f = framing(asset);
    let mut cols = vec![(Representation::Instanced, 1.0)];
    cols.extend(representations(&gpu));
    let tile = 480u32;
    let mut sheet = RgbaImage::from_pixel(tile * cols.len() as u32, tile * 2, Rgba([18, 22, 26, 255]));
    let close = RenderSceneSettings { show_mannequin: false, ..Default::default() };
    let dist = f.extent * 1.75;
    let cam = Camera {
        eye: f.center + Vec3::new(0.66, 0.24, 0.71).normalize() * dist,
        target: f.center,
        fov_y_deg: 36.0,
    };
    for (i, &(r, frac)) in cols.iter().enumerate() {
        let x = i as u32 * tile;
        let (name, tris) = describe(asset, r);
        let mut img = renderer.render_to_image(&gpu, &cam, tile, tile, &RenderSceneSettings { representation: r, ..close.clone() })?;
        font::draw_badge(&mut img, 10, 10, &format!("{name} | {} TRIS", crate::fmt_tris(tris)));
        crate::blit(&mut sheet, &img, x, 0);
        if r == Representation::Instanced {
            font::draw_badge(&mut sheet, 10, tile + 10, "AT SWITCH SIZE (1080P)");
            font::draw_badge(&mut sheet, 10, tile + 44, "LEFT: SOURCE  RIGHT: LOD");
            continue;
        }
        // Side by side at true pixel size, magnified with nearest filtering so differences stay visible.
        let (c, px) = switch_camera(&f, frac, 0.8, 0.14);
        let (ss, half) = ((2048 / px).clamp(2, 8), tile / 2);
        let a = renderer.render_supersampled(&gpu, &c, px, px, ss, &close)?;
        let b = renderer.render_supersampled(&gpu, &c, px, px, 2, &RenderSceneSettings { representation: r, ..close.clone() })?;
        for (k, im) in [a, b].iter().enumerate() {
            let filter = if px > half { image::imageops::FilterType::Triangle } else { image::imageops::FilterType::Nearest };
            let scaled = image::imageops::resize(im, half - 2, half - 2, filter);
            crate::blit(&mut sheet, &scaled, x + k as u32 * half, tile + half / 2);
        }
        font::draw_badge(&mut sheet, x + 10, tile + 10, &format!("{name} | {} PX TALL", (frac * VIEWPORT_PX) as u32));
    }
    Ok(sheet)
}
