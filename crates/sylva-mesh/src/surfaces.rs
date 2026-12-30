//! Surfaces taken from scans of real plants: bark that tiles, and single leaves with their traced outlines.
//!
//! Made by `tools/surfaces/prepare.py`; sources and licenses are in `quality/SOURCES.md`. A scan gives the grain, veins,
//! blotches and bites. The recipe still sets the colour, and the generator the size, bend and place of every part.

use glam::{Vec2, Vec3};
use image::{RgbImage, imageops::FilterType};
use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::{Mutex, OnceLock};
use sylva_core::{ImageBuf, LineageRng, MeshData, SpeciesRecipe};

macro_rules! file {
    ($name:literal) => {
        include_bytes!(concat!("../surfaces/", $name))
    };
}

struct BarkFiles {
    color: &'static [u8],
    normal: &'static [u8],
    height: &'static [u8],
}

struct LeafFiles {
    color: &'static [u8],
    normal: &'static [u8],
    mesh: &'static str,
}

fn bark_files(name: &str) -> Option<BarkFiles> {
    Some(match name {
        "oak_bark" => {
            BarkFiles { color: file!("oak_bark_color.jpg"), normal: file!("oak_bark_normal.jpg"), height: file!("oak_bark_height.jpg") }
        }
        "saguaro_skin" => BarkFiles {
            color: file!("saguaro_skin_color.jpg"),
            normal: file!("saguaro_skin_normal.jpg"),
            height: file!("saguaro_skin_height.jpg"),
        },
        "spruce_bark" => BarkFiles {
            color: file!("spruce_bark_color.jpg"),
            normal: file!("spruce_bark_normal.jpg"),
            height: file!("spruce_bark_height.jpg"),
        },
        _ => return None,
    })
}

fn leaf_files(name: &str) -> Option<LeafFiles> {
    Some(match name {
        "oak_leaves" => LeafFiles {
            color: file!("oak_leaves_color.jpg"),
            normal: file!("oak_leaves_normal.jpg"),
            mesh: include_str!("../surfaces/oak_leaves.mesh"),
        },
        "grass_blades" => LeafFiles {
            color: file!("grass_blades_color.jpg"),
            normal: file!("grass_blades_normal.jpg"),
            mesh: include_str!("../surfaces/grass_blades.mesh"),
        },
        "fern_leaflets" => LeafFiles {
            color: file!("fern_leaflets_color.jpg"),
            normal: file!("fern_leaflets_normal.jpg"),
            mesh: include_str!("../surfaces/fern_leaflets.mesh"),
        },
        _ => return None,
    })
}

/// Every picture is decoded once; sizes differ between the studio's preview and an export.
fn picture(bytes: &'static [u8], res: u32) -> RgbImage {
    type Cache = Mutex<HashMap<(usize, u32), RgbImage>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let key = (bytes.as_ptr() as usize, res);
    if let Some(hit) = cache.lock().unwrap().get(&key) {
        return hit.clone();
    }
    let full = image::load_from_memory(bytes).expect("a built-in surface").to_rgb8();
    let img = if full.width() == res { full } else { image::imageops::resize(&full, res, res, FilterType::Triangle) };
    cache.lock().unwrap().insert(key, img.clone());
    img
}

fn linear(v: u8) -> f32 {
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|i| {
            let c = i as f32 / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        })
    })[v as usize]
}

fn display(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let c = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (c * 255.0 + 0.5) as u8
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn copy(img: &RgbImage) -> ImageBuf {
    let mut out = ImageBuf::new(img.width(), img.height());
    for (o, p) in out.data.as_chunks_mut::<4>().0.iter_mut().zip(img.pixels()) {
        o.copy_from_slice(&[p[0], p[1], p[2], 255]);
    }
    out
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Albedo, normal, packed occlusion and roughness, height. `None` if the recipe's bark is not from a scan.
pub fn bark(recipe: &SpeciesRecipe, res: u32) -> Option<(ImageBuf, ImageBuf, ImageBuf, ImageBuf)> {
    let files = bark_files(recipe.bark.scan.as_deref()?)?;
    let (color, height) = (picture(files.color, res), picture(files.height, res));
    let n = (res * res) as f32;
    let mean = color.pixels().map(|p| Vec3::from(p.0.map(linear))).sum::<Vec3>() / n;
    // Bring the scan to the recipe's colour, but keep half of its own hue.
    let want = Vec3::from_array(recipe.bark.base_color);
    let grey = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    let gain = (want * 0.5 + mean * (0.5 * grey(want) / grey(mean))) / mean;
    // Where the middle of the height range lies differs from scan to scan.
    let level = height.pixels().map(|p| p[0] as f32).sum::<f32>() / n / 255.0;
    let (mut albedo, mut orm, mut relief) = (ImageBuf::new(res, res), ImageBuf::new(res, res), ImageBuf::new(res, res));
    for (i, (c, h)) in color.pixels().zip(height.pixels()).enumerate() {
        let tone = Vec3::from(c.0.map(linear)) * gain;
        let h = h[0] as f32 / 255.0;
        let open = smoothstep(level - 0.30, level + 0.05, h);
        let at = i * 4..i * 4 + 4;
        albedo.data[at.clone()].copy_from_slice(&[display(tone.x), display(tone.y), display(tone.z), 255]);
        orm.data[at.clone()].copy_from_slice(&[byte(0.45 + 0.55 * open), byte(recipe.bark.roughness + 0.04 * (1.0 - open)), 0, 255]);
        let h = byte(0.5 + (h - level));
        relief.data[at].copy_from_slice(&[h, h, h, 255]);
    }
    Some((albedo, copy(&picture(files.normal, res)), orm, relief))
}

/// Albedo, normal, packed occlusion and roughness for flesh, petals and fruit. The picture is used as it is: vertex colours
/// of `ACCENT_REF` leave it unchanged. `None` if the recipe names no scan for them.
pub fn accent(recipe: &SpeciesRecipe, res: u32) -> Option<(ImageBuf, ImageBuf, ImageBuf)> {
    let (color, normal): (&'static [u8], &'static [u8]) = match recipe.accent_scan.as_deref()? {
        "fly_agaric" => (file!("fly_agaric_color.jpg"), file!("fly_agaric_normal.jpg")),
        _ => return None,
    };
    let color = picture(color, res);
    let mut orm = ImageBuf::new(res, res);
    for (o, c) in orm.data.as_chunks_mut::<4>().0.iter_mut().zip(color.pixels()) {
        // Dark cracks are deep and dry.
        let light = c.0.iter().copied().max().unwrap_or(0) as f32 / 255.0;
        *o = [byte(0.6 + 0.4 * smoothstep(0.1, 0.5, light)), byte(recipe.accent_roughness + 0.1 * (1.0 - light)), 0, 255];
    }
    Some((copy(&color), copy(&picture(normal, res)), orm))
}

/// Albedo, normal, packed occlusion and roughness, transmission, for blades of the average colour `base`.
pub fn leaves(recipe: &SpeciesRecipe, base: Vec3, res: u32) -> Option<(ImageBuf, ImageBuf, ImageBuf, ImageBuf)> {
    let files = leaf_files(recipe.foliage.scan.as_deref()?)?;
    let color = picture(files.color, res);
    let (mut albedo, mut orm, mut sss) = (ImageBuf::new(res, res), ImageBuf::new(res, res), ImageBuf::new(res, res));
    for (i, c) in color.pixels().enumerate() {
        // Stored at half brightness, relative to the leaf's average.
        let ratio = Vec3::from(c.0.map(linear)) * 2.0;
        let tone = base * ratio;
        // Veins are paler than the blade between them, and thicker.
        let vein = (ratio.element_sum() / 3.0 - 1.0).clamp(-0.5, 0.8);
        let at = i * 4..i * 4 + 4;
        albedo.data[at.clone()].copy_from_slice(&[display(tone.x), display(tone.y), display(tone.z), 255]);
        orm.data[at.clone()].copy_from_slice(&[
            byte(0.96),
            byte(recipe.foliage.roughness + 0.22 * vein.max(0.0) - 0.10 * vein.min(0.0)),
            0,
            255,
        ]);
        let through = byte(0.82 - 0.24 * vein);
        sss.data[at].copy_from_slice(&[through, through, through, 255]);
    }
    Some((albedo, copy(&picture(files.normal, res)), orm, sss))
}

/// A traced leaf: its foot at the origin, its tip at (0, 1).
struct Traced {
    /// Bumps a side, and width for a length of one.
    lobes: f32,
    width: f32,
    /// Across and along the blade.
    at: Vec<Vec2>,
    uv: Vec<Vec2>,
    tris: Vec<[u32; 3]>,
}

fn traced(name: &str) -> Option<&'static [Traced]> {
    type Sets = Mutex<HashMap<String, &'static [Traced]>>;
    static SETS: OnceLock<Sets> = OnceLock::new();
    let mut sets = SETS.get_or_init(Default::default).lock().unwrap();
    if let Some(hit) = sets.get(name) {
        return Some(hit);
    }
    let mut all: Vec<Traced> = Vec::new();
    for line in leaf_files(name)?.mesh.lines() {
        let mut words = line.split_whitespace();
        let kind = words.next();
        let n: Vec<f32> = words.filter_map(|w| w.parse().ok()).collect();
        match (kind, all.last_mut()) {
            (Some("leaf"), _) => all.push(Traced { lobes: n[0], width: n[1], at: vec![], uv: vec![], tris: vec![] }),
            (Some("v"), Some(l)) => {
                l.at.push(Vec2::new(n[0], n[1]));
                l.uv.push(Vec2::new(n[2], n[3]));
            }
            (Some("t"), Some(l)) => l.tris.push([n[0] as u32, n[1] as u32, n[2] as u32]),
            _ => {}
        }
    }
    // Kept for the life of the program, like the pictures.
    let set: &'static [Traced] = Box::leak(all.into_boxed_slice());
    sets.insert(name.into(), set);
    Some(set)
}

/// One leaf from the set `name`: foot at the origin, growing along `+Z`, upper side `+Y`. Shapes with about `lobes` bumps a
/// side are the likeliest.
pub fn leaf(name: &str, rng: &mut LineageRng, length: f32, width: f32, lobes: f32, petiole: f32, tint: Vec3) -> Option<MeshData> {
    let set = traced(name)?;
    let odds: Vec<f32> = set.iter().map(|l| (-((l.lobes - lobes) * 1.6).powi(2)).exp() + 0.01).collect();
    let mut draw = rng.next_f32() * odds.iter().sum::<f32>();
    let pick = odds
        .iter()
        .position(|o| {
            draw -= o;
            draw <= 0.0
        })
        .unwrap_or(set.len() - 1);
    let l = &set[pick];
    let flip = if rng.chance(0.5) { -1.0 } else { 1.0 };
    // No two leaves dry, sag or fold alike.
    let (fold, sag, arch) = (rng.range(0.03, 0.34), rng.range(-0.04, 0.34), rng.range(0.03, 0.13));
    let (sway, twist) = (rng.range(-0.10, 0.10), rng.range(-0.30, 0.30));
    let (wave, phase, turns) = (rng.range(0.02, 0.10), rng.range(0.0, PI * 2.0), rng.range(1.5, 3.2));
    let stalk = length * petiole;
    let across = width / l.width;
    let mut m = MeshData::default();
    for (p, uv) in l.at.iter().zip(&l.uv) {
        let (x, z) = (p.x * flip * across, p.y);
        let out = x.abs() / width;
        let y = length * (arch * (z * PI).sin() - sag * z * z)
            // A rounded valley along the midrib, open wider in some places than in others.
            + x * x / (x.abs() + width * 0.14) * fold * (1.0 - 0.4 * z) * (1.0 + 0.45 * (z * turns * PI + phase).cos())
            + x * twist * z
            + length * wave * out * 2.0 * (z * turns * PI + phase + if x > 0.0 { 1.7 } else { 0.0 }).sin();
        m.positions.push(Vec3::new(x + length * sway * z * z, y, stalk + z * length));
        m.normals.push(Vec3::Y);
        m.uvs.push(*uv);
        m.colors.push(tint * (0.94 + 0.08 * z));
        m.wind_weights.push(0.75 + 0.25 * z);
        m.mat_ids.push(1);
    }
    for t in &l.tris {
        // Seen from above, along runs away from the viewer and across to one side or, turned over, to the other.
        let [a, b, c] = *t;
        let (p, q, r) = (l.at[a as usize], l.at[b as usize], l.at[c as usize]);
        let up = (q - p).perp_dot(r - p) * flip < 0.0;
        m.indices.extend(if up { [a, b, c] } else { [a, c, b] });
    }
    m.recompute_normals();
    add_petiole(
        &mut m,
        stalk,
        (width * 0.022).clamp(0.0008, 0.0028),
        tint * 0.45 + Vec3::new(0.06, 0.05, 0.028),
        l.uv[1],
    );
    Some(m)
}

/// Closed 3-sided petiole from inside the twig to just past the blade base (8 triangles), textured with one point.
fn add_petiole(m: &mut MeshData, len: f32, r0: f32, color: Vec3, uv: Vec2) {
    if len < 0.002 {
        return;
    }
    let b = m.positions.len() as u32;
    for (z, r, end) in [(-0.002, r0, -0.5), (len * 1.06, r0 * 0.7, 0.5)] {
        for k in 0..3 {
            let a = k as f32 * PI * 2.0 / 3.0;
            let d = Vec3::new(a.cos(), a.sin(), 0.0);
            push_vert(m, d * r + Vec3::Z * z, uv, color, 0.7);
            // Rounded over the ends, so that the caps are lit from their own side.
            *m.normals.last_mut().unwrap() = (d + Vec3::Z * end).normalize();
        }
    }
    for k in 0..3u32 {
        let n = (k + 1) % 3;
        m.indices.extend_from_slice(&[b + k, b + n, b + 3 + n, b + k, b + 3 + n, b + 3 + k]);
    }
    m.indices.extend_from_slice(&[b, b + 2, b + 1, b + 3, b + 4, b + 5]);
}

fn push_vert(m: &mut MeshData, p: Vec3, uv: Vec2, c: Vec3, wind: f32) {
    m.positions.push(p);
    m.normals.push(Vec3::Y);
    m.uvs.push(uv);
    m.colors.push(c);
    m.wind_weights.push(wind);
    m.mat_ids.push(1);
}

/// A long narrow leaflet, from its foot (0) to its tip (1), as cross-sections in order.
pub struct Strip {
    /// It shows the lower side.
    pub under: bool,
    rows: Vec<Section>,
    /// The widest half away from the ear at the foot.
    half: f32,
    /// How far the ear reaches past that.
    ear: f32,
}

/// Lengths are relative to the leaflet's. The first of each pair is the side with the ear, which faces the frond's tip.
#[derive(Clone, Copy)]
pub struct Section {
    along: f32,
    /// Sideways bend of the midrib, toward the ear's side.
    pub bow: f32,
    half: [f32; 2],
    u: [f32; 3],
    v: f32,
}

impl Section {
    /// The place in the picture of the margin on the ear's side (-1), the midrib (0) or the other margin (1).
    pub fn uv(&self, side: i32) -> Vec2 {
        Vec2::new(self.u[(side + 1) as usize], self.v)
    }
}

impl Strip {
    /// Half its width, as a share of its length.
    pub fn slim(&self) -> f32 {
        self.half
    }

    pub fn at(&self, along: f32) -> Section {
        let k = self.rows.partition_point(|r| r.along < along).clamp(1, self.rows.len() - 1);
        let (a, b) = (&self.rows[k - 1], &self.rows[k]);
        let t = ((along - a.along) / (b.along - a.along).max(1e-6)).clamp(0.0, 1.0);
        let mix = |x: f32, y: f32| x + (y - x) * t;
        Section {
            along,
            bow: mix(a.bow, b.bow),
            half: [0, 1].map(|i| mix(a.half[i], b.half[i])),
            u: [0, 1, 2].map(|i| mix(a.u[i], b.u[i])),
            v: mix(a.v, b.v),
        }
    }

    /// Half widths on the ear's side and the other: of the blade, for a blade of half width one, and of the ear alone, for an
    /// ear that reaches out by one.
    pub fn half(&self, along: f32) -> ([f32; 2], f32) {
        let s = self.at(along);
        let [near, far] = s.half.map(|h| h / self.half);
        // The other side has no ear, so it tells how wide the blade itself is there.
        let blade = if along < 0.25 { near.min(far.max(0.6 * near)) } else { near };
        ([blade, far], (near - blade) * self.half / self.ear.max(1e-3))
    }
}

/// The leaflets of the set `name`, upper sides first.
pub fn strips(name: &str) -> Option<&'static [Strip]> {
    type Sets = Mutex<HashMap<String, &'static [Strip]>>;
    static SETS: OnceLock<Sets> = OnceLock::new();
    let mut sets = SETS.get_or_init(Default::default).lock().unwrap();
    if let Some(hit) = sets.get(name) {
        return Some(hit);
    }
    let mut all: Vec<Strip> = Vec::new();
    for line in leaf_files(name)?.mesh.lines() {
        let n: Vec<f32> = line.split_whitespace().skip(1).filter_map(|w| w.parse().ok()).collect();
        match (line.split_whitespace().next(), all.last_mut()) {
            (Some("upper" | "under"), _) => all.push(Strip { under: line.starts_with("under"), rows: vec![], half: 0.0, ear: 0.0 }),
            (Some("r"), Some(s)) => {
                s.rows.push(Section { along: n[0], bow: n[1], half: [-n[2], n[3]], u: [n[4], n[5], n[6]], v: n[7] });
            }
            _ => {}
        }
    }
    all.retain(|s| s.rows.len() > 3);
    for s in &mut all {
        let foot = |s: &Strip, i: usize| s.rows.iter().filter(|r| r.along < 0.2).map(|r| r.half[i]).fold(0.0, f32::max);
        // Seen from below, the ear is on the other hand.
        if foot(s, 1) > foot(s, 0) {
            for r in &mut s.rows {
                r.half.swap(0, 1);
                r.u.swap(0, 2);
                r.bow = -r.bow;
            }
        }
        s.half = s.rows.iter().filter(|r| r.along > 0.25).map(|r| 0.5 * (r.half[0] + r.half[1])).fold(1e-3, f32::max);
        s.ear = foot(s, 0) - foot(s, 1).min(foot(s, 0));
        // Straight beside the stalk, whatever way the leaflet was pressed.
        s.rows[0].along = 0.0;
        s.rows[0].bow = 0.0;
    }
    if all.is_empty() {
        return None;
    }
    let set: &'static [Strip] = Box::leak(all.into_boxed_slice());
    sets.insert(name.into(), set);
    Some(set)
}

/// Straightened blades side by side in one picture.
pub const BLADES: u32 = 8;
/// Share of a column left free on either side of its blade.
const MARGIN: f32 = 0.05;

/// Puts a blade's own coordinates (across, and foot to tip) on column `k` of the picture.
pub fn on_blade(k: u32, uv: Vec2) -> Vec2 {
    Vec2::new((k as f32 + MARGIN + uv.x * (1.0 - 2.0 * MARGIN)) / BLADES as f32, 0.002 + uv.y * 0.996)
}

/// Where a corner of a leaf's mesh lies on that leaf, from its place in the set's picture: 0.5 is the midrib, and `y` runs
/// from foot to tip.
pub fn on_leaf(name: &str, uv: Vec2) -> Option<Vec2> {
    if name == "grass_blades" {
        let tidy = |v: f32| (v * 4096.0).round() / 4096.0;
        let across = ((uv.x * BLADES as f32).fract() - MARGIN) / (1.0 - 2.0 * MARGIN);
        return Some(Vec2::new(tidy(across), tidy((uv.y - 0.002) / 0.996)));
    }
    if let Some(set) = strips(name) {
        return set.iter().find_map(|s| on_strip(s, uv));
    }
    let corners = traced(name)?.iter().flat_map(|l| l.uv.iter().zip(&l.at).map(|(uv, at)| (*uv, Vec2::new(0.5 + at.x / l.width, at.y))));
    corners.min_by(|a, b| a.0.distance_squared(uv).total_cmp(&b.0.distance_squared(uv))).map(|c| c.1)
}

fn on_strip(s: &Strip, uv: Vec2) -> Option<Vec2> {
    let (first, last) = (&s.rows[0], &s.rows[s.rows.len() - 1]);
    let along = first.along + (uv.y - first.v) / (last.v - first.v) * (last.along - first.along);
    if !(-0.02..=1.02).contains(&along) {
        return None;
    }
    let k = s.rows.partition_point(|r| r.v < uv.y).clamp(1, s.rows.len() - 1);
    let (a, b) = (&s.rows[k - 1], &s.rows[k]);
    let along = a.along + (uv.y - a.v) / (b.v - a.v) * (b.along - a.along);
    let u = s.at(along).u;
    let (lo, hi) = (u[0].min(u[2]), u[0].max(u[2]));
    if uv.x < lo - 0.004 || uv.x > hi + 0.004 {
        return None;
    }
    // Only margins and midribs carry points.
    let side = (0..3).min_by(|&i, &j| (u[i] - uv.x).abs().total_cmp(&(u[j] - uv.x).abs()))?;
    let side = if hi - lo < 1e-4 { 1 } else { side };
    Some(Vec2::new(side as f32 * 0.5, (along * 4096.0).round() / 4096.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sylva_core::LineageId;

    #[test]
    fn traced_leaves_face_up_and_keep_their_size() {
        let mut rng = LineageId::root(3).rng(1);
        for lobes in [2.0, 3.0, 5.0] {
            let m = leaf("oak_leaves", &mut rng, 0.12, 0.07, lobes, 0.05, Vec3::ONE).unwrap();
            let (lo, hi) = m.positions.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.z), h.max(p.z)));
            assert!((0.12..0.14).contains(&(hi - lo)), "length {}", hi - lo);
            let up = m.indices.as_chunks::<3>().0.iter().filter(|t| {
                let [a, b, c] = [0, 1, 2].map(|k| m.positions[t[k] as usize]);
                (b - a).cross(c - a).y > 0.0
            });
            assert!(up.count() * 10 > m.indices.len() / 3 * 7);
        }
    }

    #[test]
    fn leaflets_have_an_ear_on_one_side_and_are_found_again() {
        let set = strips("fern_leaflets").unwrap();
        assert!(set.iter().any(|s| s.under) && set.iter().any(|s| !s.under));
        for s in set {
            assert!(s.ear > 0.02 && s.half > 0.04, "ear {} half {}", s.ear, s.half);
            for i in 1..20 {
                let along = i as f32 / 20.0;
                for side in [-1, 0, 1] {
                    let p = on_leaf("fern_leaflets", s.at(along).uv(side)).unwrap();
                    assert!((p.y - along).abs() < 0.002, "{along} {p}");
                    assert_eq!(p.x, 0.5 + 0.5 * side as f32, "at {along}");
                }
            }
        }
    }

    #[test]
    fn a_point_of_the_picture_is_found_on_its_leaf() {
        for l in traced("oak_leaves").unwrap() {
            for (at, uv) in l.at.iter().zip(&l.uv) {
                let p = on_leaf("oak_leaves", *uv).unwrap();
                assert!((p.y - at.y).abs() < 0.01 && ((p.x - 0.5) * l.width - at.x).abs() < 0.01, "{at} {p}");
            }
        }
    }
}
