//! LOD verification: visual strips plus numbers measured against the instanced source at real switch sizes.

use crate::{font, Camera, GpuAsset, RenderSceneSettings, Representation, SylvaRenderer};
use anyhow::Result;
use glam::Vec3;
use image::{Rgba, RgbaImage};
use sylva_core::GeneratedAsset;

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

fn representations(gpu: &GpuAsset, sizes: [f32; 5]) -> Vec<(Representation, f32)> {
    let mut v: Vec<_> = (0..4).map(|i| (Representation::Lod(i), sizes[i])).collect();
    v.push((Representation::Impostor, sizes[4]));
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

/// Where the camera and the sun are, in radians.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub azimuth: f32,
    pub elevation: f32,
    pub sun_azimuth: f32,
    pub sun_elevation: f32,
}

impl View {
    fn settings(&self, representation: Representation) -> RenderSceneSettings {
        RenderSceneSettings {
            show_mannequin: false,
            isolate: true,
            sun_azimuth_deg: self.sun_azimuth.to_degrees(),
            sun_elevation_deg: self.sun_elevation.to_degrees(),
            representation,
            ..Default::default()
        }
    }
}

/// Sums over the pixels of a source image and a test image, both premultiplied over nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct Match {
    area: [f64; 2],
    overlap: [f64; 2],
    color: [[f64; 3]; 2],
}

impl Match {
    pub fn add(&mut self, truth: &RgbaImage, test: &RgbaImage) {
        for (a, b) in truth.pixels().zip(test.pixels()) {
            let (x, y) = (a[3] as f64 / 255.0, b[3] as f64 / 255.0);
            self.area[0] += x;
            self.area[1] += y;
            self.overlap[0] += x.min(y);
            self.overlap[1] += x.max(y);
            for c in 0..3 {
                self.color[0][c] += a[c] as f64;
                self.color[1][c] += b[c] as f64;
            }
        }
    }

    fn mean(&self, k: usize) -> [f64; 3] {
        self.color[k].map(|v| v / self.area[k].max(1e-6))
    }

    /// Covered area relative to the source.
    pub fn coverage(&self) -> f32 {
        (self.area[1] / self.area[0].max(1e-6)) as f32
    }

    /// Silhouette intersection over union.
    pub fn overlap(&self) -> f32 {
        (self.overlap[0] / self.overlap[1].max(1e-6)) as f32
    }

    pub fn brightness(&self) -> f32 {
        let luma = |m: [f64; 3]| m[0] * 0.2126 + m[1] * 0.7152 + m[2] * 0.0722;
        (luma(self.mean(1)) / luma(self.mean(0)).max(1e-6)) as f32
    }

    /// Difference between the mean plant colours, 0..255.
    pub fn color_delta(&self) -> f32 {
        let (a, b) = (self.mean(0), self.mean(1));
        ((0..3).map(|c| (a[c] - b[c]).powi(2)).sum::<f64>() / 3.0).sqrt() as f32
    }
}

/// One view of one representation at its switch size, compared with the source.
pub struct ViewMatch {
    pub representation: String,
    pub view: usize,
    pub result: Match,
    /// Surface drawn per covered pixel when nothing is hidden early: the worst case for overdraw.
    pub layers: f32,
}

/// Area of a mesh as seen along `dir`, counting every layer, in square metres.
fn projected_area(m: &sylva_core::MeshData, dir: Vec3) -> f64 {
    let at = |i: u32| m.positions[i as usize];
    m.indices.as_chunks::<3>().0.iter().map(|t| f64::from((at(t[1]) - at(t[0])).cross(at(t[2]) - at(t[0])).dot(dir).abs()) * 0.5).sum()
}

/// Compares each representation with a heavily supersampled render of the source, view by view.
pub fn match_views(renderer: &SylvaRenderer, asset: &GeneratedAsset, views: &[View]) -> Result<Vec<ViewMatch>> {
    let gpu = renderer.upload_asset(asset);
    let f = framing(asset);
    let levels = representations(&gpu, asset.graph.lod_sizes());
    let mut out = Vec::new();
    // Views under the same sun after each other, so that they share the shadow map.
    let mut order: Vec<_> = views.iter().enumerate().collect();
    order.sort_by_key(|(_, v)| (v.sun_azimuth.to_bits(), v.sun_elevation.to_bits()));
    for (view, v) in order {
        // The plant is drawn once, from as far as the last level is seen, and averaged to the size of each level. All levels are looked at from
        // there: it is their size in pixels that counts.
        let sizes: Vec<_> = levels.iter().map(|&(_, frac)| switch_camera(&f, frac, v.azimuth, v.elevation)).collect();
        let far = |c: &Camera| c.eye.distance(c.target);
        let Some(cam) = sizes.iter().map(|s| &s.0).max_by(|a, b| far(a).total_cmp(&far(b))) else { break };
        let fine = sizes.iter().map(|s| 2 * s.1).max().unwrap().max(2048);
        let plant = renderer.render_samples(&gpu, cam, fine, fine, &v.settings(Representation::Instanced))?;
        for (level, (&(r, _), &(_, px))) in levels.iter().zip(&sizes).enumerate() {
            let truth = plant.image(px, px);
            let test = renderer.render_supersampled(&gpu, cam, px, px, 2, &v.settings(r))?;
            let mut result = Match::default();
            result.add(&truth, &test);
            let pixel = f64::from(f.extent / px as f32).powi(2);
            let drawn = match (r, &asset.lods) {
                (Representation::Lod(i), Some(l)) => projected_area(&l.levels[i].mesh, (cam.eye - cam.target).normalize()),
                (_, Some(l)) => f64::from(2.0 * l.impostor_meta.radius_m).powi(2),
                _ => 0.0,
            };
            let layers = (drawn / (result.area[1] * pixel).max(1e-9)) as f32;
            out.push((level, ViewMatch { representation: describe(asset, r).0, view, result, layers }));
        }
    }
    out.sort_by_key(|(level, m)| (*level, m.view));
    Ok(out.into_iter().map(|(_, m)| m).collect())
}

/// The plant and one of its levels in the same view, on the ground and under the sky as in a game, at the size it has on screen.
pub struct Pair {
    pub name: String,
    /// "typical": half of all views match better, half worse. "worst": none matches worse.
    pub which: &'static str,
    /// Brightness of the level relative to the plant.
    pub brightness: f32,
    pub plant: RgbaImage,
    pub level: RgbaImage,
}

/// Pictures for people to judge the levels by: for each of them the typical view and the worst one.
pub fn pairs(renderer: &SylvaRenderer, asset: &GeneratedAsset, views: &[View]) -> Result<Vec<Pair>> {
    let found = match_views(renderer, asset, views)?;
    let gpu = renderer.upload_asset(asset);
    let f = framing(asset);
    let mut out = Vec::new();
    for (r, frac) in representations(&gpu, asset.graph.lod_sizes()) {
        let name = describe(asset, r).0;
        let off = |m: &&ViewMatch| (m.result.brightness() - 1.0).abs().max((m.result.coverage() - 1.0).abs());
        let mut of_level: Vec<&ViewMatch> = found.iter().filter(|m| m.representation == name).collect();
        of_level.sort_by(|a, b| off(a).total_cmp(&off(b)));
        for (which, k) in [("typical", of_level.len() / 2), ("worst", of_level.len() - 1)] {
            let (m, v) = (of_level[k], views[of_level[k].view]);
            let (cam, px) = switch_camera(&f, frac, v.azimuth, v.elevation);
            let draw = |r: Representation, ss: u32| renderer.render_supersampled(&gpu, &cam, px, px, ss, &RenderSceneSettings { isolate: false, ..v.settings(r) });
            out.push(Pair { name: name.clone(), which, brightness: m.result.brightness(), plant: draw(Representation::Instanced, (2048 / px).clamp(2, 8))?, level: draw(r, 2)? });
        }
    }
    Ok(out)
}

/// Frames before, during and after a crossfade, in a camera move that backs away and circles the plant.
const FADE_FRAMES: usize = 12;
const STEADY_FRAMES: usize = 6;
const RETREAT_PER_FRAME: f32 = 1.01;
const TURN_PER_FRAME: f32 = 0.0087;

/// Mean change per plant pixel between two frames, 0..255.
pub fn frame_change(a: &RgbaImage, b: &RgbaImage) -> f64 {
    let (mut sum, mut area) = (0.0, 0.0);
    for (p, q) in a.pixels().zip(b.pixels()) {
        sum += (0..4).map(|c| p[c].abs_diff(q[c]) as f64).sum::<f64>() / 4.0;
        area += p[3].max(q[3]) as f64 / 255.0;
    }
    sum / area.max(1e-6)
}

/// Largest change during the switch relative to the average change in the ordinary frames around it.
pub fn switch_jump(changes: &[f64]) -> f32 {
    let fade = STEADY_FRAMES..changes.len() - STEADY_FRAMES;
    let steady = changes[..fade.start].iter().chain(&changes[fade.end..]).sum::<f64>() / (2 * STEADY_FRAMES) as f64;
    (changes[fade].iter().copied().fold(0.0, f64::max) / steady.max(1e-6)) as f32
}

/// Moves the camera through each switch between neighbouring levels, blending one into the other.
/// Returns the name of each switch and its frame-to-frame changes.
pub fn camera_moves(renderer: &SylvaRenderer, asset: &GeneratedAsset, view: &View) -> Result<Vec<(String, Vec<f64>)>> {
    let gpu = renderer.upload_asset(asset);
    let f = framing(asset);
    let mut out = Vec::new();
    for pair in representations(&gpu, asset.graph.lod_sizes()).windows(2) {
        let ((from, _), (to, frac)) = (pair[0], pair[1]);
        let frames = 2 * STEADY_FRAMES + FADE_FRAMES + 1;
        let (at_switch, px) = switch_camera(&f, frac, view.azimuth, view.elevation);
        let (mut last, mut changes) = (None::<RgbaImage>, Vec::new());
        for i in 0..frames {
            let k = i as f32 - (frames / 2) as f32;
            let away = at_switch.eye - at_switch.target;
            let turned = glam::Quat::from_rotation_y(k * TURN_PER_FRAME) * away * RETREAT_PER_FRAME.powf(k);
            let cam = Camera { eye: at_switch.target + turned, ..at_switch.clone() };
            let fade = ((i as f32 - STEADY_FRAMES as f32) / FADE_FRAMES as f32).clamp(0.0, 1.0);
            let shot = |r| renderer.render_supersampled(&gpu, &cam, px, px, 2, &view.settings(r));
            let img = if fade <= 0.0 {
                shot(from)?
            } else if fade >= 1.0 {
                shot(to)?
            } else {
                let (mut a, b) = (shot(from)?, shot(to)?);
                for (p, q) in a.iter_mut().zip(b.iter()) {
                    *p = (*p as f32 * (1.0 - fade) + *q as f32 * fade).round() as u8;
                }
                a
            };
            if let Some(prev) = &last {
                changes.push(frame_change(prev, &img));
            }
            last = Some(img);
        }
        out.push((format!("{}>{}", describe(asset, from).0, describe(asset, to).0), changes));
    }
    Ok(out)
}

/// Every LOD and the impostor against the source, averaged over four views.
pub fn check_lods(renderer: &SylvaRenderer, asset: &GeneratedAsset) -> Result<Vec<LodReport>> {
    // Deliberately between baked impostor views, where blending is at its worst.
    let views = [(0.35f32, 0.10f32), (1.75, 0.22), (3.55, 0.06), (5.05, 0.40)];
    let sun = RenderSceneSettings::default();
    let gpu = renderer.upload_asset(asset);
    let f = framing(asset);
    let mut out = Vec::new();
    for (r, frac) in representations(&gpu, asset.graph.lod_sizes()) {
        let mut m = Match::default();
        for (azimuth, elevation) in views {
            let v = View {
                azimuth,
                elevation,
                sun_azimuth: sun.sun_azimuth_deg.to_radians(),
                sun_elevation: sun.sun_elevation_deg.to_radians(),
            };
            let (cam, px) = switch_camera(&f, frac, azimuth, elevation);
            let ss = (2048 / px).clamp(2, 8);
            let truth = renderer.render_supersampled(&gpu, &cam, px, px, ss, &v.settings(Representation::Instanced))?;
            m.add(&truth, &renderer.render_supersampled(&gpu, &cam, px, px, 2, &v.settings(r))?);
        }
        let (name, triangles) = describe(asset, r);
        out.push(LodReport {
            name,
            triangles,
            pixels: (frac * VIEWPORT_PX) as u32,
            coverage: m.coverage(),
            iou: m.overlap(),
            color_delta: m.color_delta(),
            luma: m.brightness(),
        });
    }
    Ok(out)
}

/// Two rows: every representation at the same (close) size, then source vs LOD at the real switch size.
pub fn render_lod_strip(renderer: &SylvaRenderer, asset: &GeneratedAsset) -> Result<RgbaImage> {
    let gpu = renderer.upload_asset(asset);
    let f = framing(asset);
    let mut cols = vec![(Representation::Instanced, 1.0)];
    cols.extend(representations(&gpu, asset.graph.lod_sizes()));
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
