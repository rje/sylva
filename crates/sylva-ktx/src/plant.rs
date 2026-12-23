//! The textures of a plant, packed as a material reads them. Section 3.2 of the plan says why each has its format.

use crate::{Bc7Encoder, CUTOFF, Format, Image, compress, ktx};
use anyhow::{Context, Result, ensure};
use rayon::prelude::*;
use serde::Serialize;
use std::path::Path;
use sylva_core::{ALPHA_CUTOFF, GeneratedAsset, ImageBuf};

/// One line of the manifest's `textures`.
#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub name: String,
    /// The PNGs that hold the same.
    pub png: Vec<String>,
    pub ktx2: String,
    pub used_by: Vec<&'static str>,
    pub width: u32,
    pub height: u32,
    pub levels: usize,
    pub format: &'static str,
    pub channels: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cutoff: Option<f32>,
}

struct Map {
    name: String,
    png: Vec<String>,
    image: ImageBuf,
    format: Format,
    used_by: Vec<&'static str>,
    channels: Vec<&'static str>,
}

const COLOUR: [&str; 3] = ["red", "green", "blue"];
const SURFACE: [&str; 3] = ["occlusion", "roughness", "transmission"];

/// Puts one channel of `b` into `a`.
fn with(a: &ImageBuf, b: &ImageBuf, from: usize, to: usize) -> Result<ImageBuf> {
    ensure!((a.width, a.height) == (b.width, b.height), "maps of different size cannot share a texture");
    let mut out = a.clone();
    for (p, q) in out.data.as_chunks_mut::<4>().0.iter_mut().zip(b.data.as_chunks::<4>().0) {
        p[to] = q[from];
    }
    Ok(out)
}

fn maps(asset: &GeneratedAsset, impostor: bool, gltf: Vec<(String, ImageBuf)>) -> Result<Vec<Map>> {
    let t = &asset.textures;
    let mut out: Vec<Map> = Vec::new();
    let mut add = |name: &str, png: &[&str], image: ImageBuf, format: Format, used_by: &[&'static str], channels: &[&'static str]| {
        out.push(Map { name: name.into(), png: png.iter().map(|p| format!("textures/{p}.png")).collect(), image, format, used_by: used_by.into(), channels: channels.into() });
    };
    let colour = |img: &ImageBuf| if img.has_cutout() { ["red", "green", "blue", "opacity"].to_vec() } else { COLOUR.to_vec() };
    let both = &["usd", "gltf"][..];
    let has = |mat: usize| match mat {
        1 => asset.prototypes.iter().any(|p| !p.foliage.is_empty()),
        2 => asset.prototypes.iter().any(|p| !p.accent.is_empty()),
        _ => true,
    };
    if has(0) {
        add("bark_albedo", &["bark_albedo"], t.bark_albedo.clone(), Format::Bc7Srgb, &["usd"], &colour(&t.bark_albedo));
        add("bark_normal", &["bark_normal"], t.bark_normal.clone(), Format::Bc5, both, &["normal_x", "normal_y"]);
        add("bark_surface", &["bark_orm"], t.bark_orm.clone(), Format::Bc7, both, &SURFACE[..2]);
    }
    if has(1) {
        add("leaf_albedo", &["leaf_albedo"], t.leaf_albedo.clone(), Format::Bc7Srgb, &["usd"], &colour(&t.leaf_albedo));
        add("leaf_normal", &["leaf_normal"], t.leaf_normal.clone(), Format::Bc5, both, &["normal_x", "normal_y"]);
        add("leaf_surface", &["leaf_orm", "leaf_sss"], with(&t.leaf_orm, &t.leaf_sss, 0, 2)?, Format::Bc7, both, &SURFACE);
    }
    if has(2) {
        add("accent_albedo", &["accent_albedo"], t.accent_albedo.clone(), Format::Bc7Srgb, &["usd"], &colour(&t.accent_albedo));
        add("accent_normal", &["accent_normal"], t.accent_normal.clone(), Format::Bc5, both, &["normal_x", "normal_y"]);
        add("accent_surface", &["accent_orm"], t.accent_orm.clone(), Format::Bc7, both, &SURFACE[..2]);
    }
    for (file, image) in gltf {
        let channels = colour(&image);
        add(&file, &[&file], image, Format::Bc7Srgb, &["gltf"], &channels);
    }
    let Some(l) = &asset.lods else { return Ok(out) };
    if let (Some(albedo), Some(normal), Some(orm), Some(sss)) = (&l.lod_card_albedo, &l.lod_card_normal, &l.lod_card_orm, &l.lod_card_sss) {
        add("lod_card_albedo", &["lod_card_albedo"], albedo.clone(), Format::Bc7Srgb, &["usd"], &colour(albedo));
        // All three: its length says how far the leaves under a texel agree.
        add("lod_card_normal", &["lod_card_normal"], normal.clone(), Format::Bc7, both, &["normal_x", "normal_y", "normal_z"]);
        add("lod_card_surface", &["lod_card_orm", "lod_card_sss"], with(orm, sss, 0, 2)?, Format::Bc7, both, &SURFACE);
    }
    if !impostor {
        return Ok(out);
    }
    for (name, img) in [
        ("impostor_atlas", &l.impostor_atlas),
        ("impostor_atlas_spring", &l.impostor_atlas_spring),
        ("impostor_atlas_autumn", &l.impostor_atlas_autumn),
        ("impostor_atlas_winter", &l.impostor_atlas_winter),
    ] {
        if let Some(img) = img {
            add(name, &[name], img.clone(), Format::Bc7Srgb, both, &colour(img));
        }
    }
    for (name, files, normal, depth) in [
        ("impostor_normal_depth", ["impostor_normal_os", "impostor_depth"], &l.impostor_normal_os, &l.impostor_depth),
        ("impostor_normal_depth_winter", ["impostor_normal_winter", "impostor_depth_winter"], &l.impostor_normal_winter, &l.impostor_depth_winter),
    ] {
        if let (Some(n), Some(d)) = (normal, depth) {
            add(name, &files, with(n, d, 0, 3)?, Format::Bc7, both, &["normal_x", "normal_y", "normal_z", "depth"]);
        }
    }
    if let (Some(orm), Some(sss)) = (&l.impostor_orm, &l.impostor_sss) {
        add("impostor_surface", &["impostor_orm", "impostor_sss"], with(orm, sss, 0, 2)?, Format::Bc7, both, &SURFACE);
    }
    if let Some(orm) = &l.impostor_orm_winter {
        add("impostor_surface_winter", &["impostor_orm_winter"], orm.clone(), Format::Bc7, both, &SURFACE[..2]);
    }
    for (name, img) in [("impostor_sun", &l.impostor_sun), ("impostor_sun_winter", &l.impostor_sun_winter)] {
        if let Some(img) = img {
            add(name, &[name], img.clone(), Format::Bc7, both, &["towards_x", "towards_y", "towards_z", "always"]);
        }
    }
    Ok(out)
}

/// Writes `textures/ktx2/*.ktx2` into the plant's folder. `gltf`: the colour maps that only glTF uses, by file name without its end.
pub fn export(asset: &GeneratedAsset, impostor: bool, gltf: Vec<(String, ImageBuf)>, encoder: &dyn Bc7Encoder, dir: &Path) -> Result<Vec<Entry>> {
    std::fs::create_dir_all(dir.join("textures/ktx2"))?;
    let one = |m: Map| -> Result<Entry> {
        let srgb = m.format == Format::Bc7Srgb;
        let cut = srgb && m.image.has_cutout();
        let mips = m.image.mips(srgb);
        let levels = mips.iter().map(|l| Image::new(l.width, l.height, &l.data[..])).collect::<crate::Result<Vec<_>>>()?;
        let (texture, _) = compress(&levels, m.format, encoder, cut.then_some(CUTOFF))?;
        let file = format!("textures/ktx2/{}.ktx2", m.name);
        std::fs::write(dir.join(&file), ktx::write(&texture)?).with_context(|| file.clone())?;
        Ok(Entry {
            name: m.name,
            png: m.png,
            ktx2: file,
            used_by: m.used_by,
            width: texture.width,
            height: texture.height,
            levels: texture.levels.len(),
            format: match m.format {
                Format::Bc4 => "bc4_unorm",
                Format::Bc5 => "bc5_unorm",
                Format::Bc7 => "bc7_unorm",
                Format::Bc7Srgb => "bc7_srgb",
            },
            channels: m.channels,
            cutoff: cut.then_some(ALPHA_CUTOFF),
        })
    };
    maps(asset, impostor, gltf)?.into_par_iter().map(one).collect()
}
