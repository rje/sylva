//! glTF 2.0 export.
//!
//! Two files share one `textures/` folder:
//! - `<id>.gltf`, for engines with levels of detail. The scene holds LOD0; `MSFT_lod` names LOD1 to LOD3 and the sizes on screen at
//!   which they take over. A viewer without that extension simply shows LOD0.
//! - `<id>_full.gltf`, the whole plant at full detail. Twigs are placed with `EXT_mesh_gpu_instancing`, which is marked as
//!   required: without it a viewer would pile every twig up at the origin. Such viewers use the first file.
//!
//! Point colours multiply the texture, as glTF asks. They are ratios to its mean colour and pass 1, which glTF does not allow, so each
//! surface has a gain: colours are divided by it and the `*_base_color.png` made for these files is multiplied by it.

use anyhow::{Context, Result};
use glam::{Vec2, Vec3};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use sylva_core::{ALPHA_CUTOFF, GeneratedAsset, ImageBuf, Impostor, MeshData, collision::Shapes, srgb_eotf, srgb_oetf};

const FLOAT: u32 = 5126;
const UINT: u32 = 5125;
const USHORT: u32 = 5123;
const VERTICES: u32 = 34962;
const INDICES: u32 = 34963;

/// Writes both files into `dir` and returns their paths. The PNGs named in them must already be in `dir/textures`.
pub fn export(asset: &GeneratedAsset, collision: &Shapes, impostor: Option<&Impostor>, dir: &Path) -> Result<Vec<PathBuf>> {
    let tex = dir.join("textures");
    let sss = |name: &str, img: &ImageBuf, color: &ImageBuf| transmission(img, color, sylva_core::LEAF_THROUGH).write_png(&tex.join(name)).map_err(|e| anyhow::anyhow!("{name}: {e}"));
    let mut out = Vec::new();
    let gains = SURFACES.map(|s| gain(asset, s));
    for (name, img) in base_colors(asset) {
        img.write_png(&tex.join(format!("{name}.png"))).map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
    }
    if asset.prototypes.iter().any(|p| !p.foliage.is_empty()) {
        sss("leaf_transmission.png", &asset.textures.leaf_sss, &asset.textures.leaf_albedo)?;
    }
    if let Some((mask, color)) = asset.lods.as_ref().and_then(|l| l.lod_card_sss.as_ref().zip(l.lod_card_albedo.as_ref())) {
        sss("lod_card_transmission.png", mask, color)?;
    }
    // Petals have their colour in the points, which this light does not see in glTF: it takes their mean.
    if let Some(color) = asset.petal_color() {
        let mut all = ImageBuf::new(1, 1);
        all.data.fill(255);
        let light = transmission(&all, &asset.textures.accent_albedo, color / Surface::Accent.base(asset) * asset.accent_through());
        light.write_png(&tex.join("accent_transmission.png")).map_err(|e| anyhow::anyhow!("accent_transmission.png: {e}"))?;
    }
    if asset.lods.as_ref().is_some_and(|l| !l.levels.is_empty()) {
        out.extend(levels(asset, collision, impostor, gains).write(dir, &asset.species_id)?);
    }
    out.extend(full(asset, collision, impostor, gains).write(dir, &format!("{}_full", asset.species_id))?);
    Ok(out)
}

/// Colour maps as glTF needs them: brighter by what its point colours, which end at 1, cannot hold. Names without `.png`.
pub fn base_colors(asset: &GeneratedAsset) -> Vec<(String, ImageBuf)> {
    SURFACES.into_iter().filter_map(|s| Some((format!("{}_base_color", s.name()), brighten(albedo(asset, s)?, gain(asset, s)?)))).collect()
}

/// The four textured surfaces a plant can have.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Surface {
    Bark,
    Leaf,
    Accent,
    Card,
}

const SURFACES: [Surface; 4] = [Surface::Bark, Surface::Leaf, Surface::Accent, Surface::Card];

/// What each of `SURFACES` is brightened by; `None` where the plant lacks it.
type Gains = [Option<Vec3>; 4];

impl Surface {
    fn of(mat: u8, cards: bool) -> Self {
        match mat {
            0 => Self::Bark,
            1 if cards => Self::Card,
            1 => Self::Leaf,
            _ => Self::Accent,
        }
    }

    fn name(self) -> &'static str {
        ["bark", "leaf", "accent", "lod_card"][self as usize]
    }

    fn base(self, asset: &GeneratedAsset) -> Vec3 {
        sylva_core::tint_reference(match self {
            Self::Bark => asset.bark_tint,
            Self::Leaf | Self::Card => asset.leaf_tint,
            Self::Accent => Vec3::splat(sylva_core::ACCENT_REF),
        })
    }
}

fn albedo(asset: &GeneratedAsset, s: Surface) -> Option<&ImageBuf> {
    match s {
        Surface::Bark => Some(&asset.textures.bark_albedo),
        Surface::Leaf => Some(&asset.textures.leaf_albedo),
        Surface::Accent => Some(&asset.textures.accent_albedo),
        Surface::Card => asset.lods.as_ref()?.lod_card_albedo.as_ref(),
    }
}

/// Cards replace leaves in the levels of plants that use them.
fn has_cards(asset: &GeneratedAsset) -> bool {
    asset.lods.as_ref().is_some_and(|l| l.uses_alpha_cards && l.lod_card_albedo.is_some())
}

/// The largest point colour on a surface, at least 1. Capped where the brightest thousandth of the texture would pass white.
fn gain(asset: &GeneratedAsset, s: Surface) -> Option<Vec3> {
    let cards = has_cards(asset);
    let near = std::iter::once(&asset.skeleton_mesh).chain(asset.prototypes.iter().flat_map(|p| [&p.wood, &p.foliage, &p.accent])).map(|m| (m, false));
    let far = asset.lods.iter().flat_map(|l| &l.levels).map(|l| (&l.mesh, cards));
    let base = s.base(asset);
    let top = near
        .chain(far)
        .flat_map(|(m, cards)| m.colors.iter().zip(&m.mat_ids).filter(move |(_, id)| Surface::of(**id, cards) == s).map(|(c, _)| *c / base))
        .reduce(Vec3::max)?;
    let img = albedo(asset, s)?;
    let room = Vec3::from_array([0, 1, 2].map(|c| {
        let mut count = [0usize; 256];
        for p in img.data.as_chunks::<4>().0.iter().filter(|p| p[3] >= 128) {
            count[p[c] as usize] += 1;
        }
        let mut left = count.iter().sum::<usize>() / 1000;
        let brightest = (1..256).rev().find(|&v| count[v] > left || { left -= count[v]; false }).unwrap_or(1);
        1.0 / srgb_eotf(brightest as f32 / 255.0)
    }));
    Some(top.min(room).max(Vec3::ONE))
}

fn brighten(img: &ImageBuf, gain: Vec3) -> ImageBuf {
    let lut = gain.to_array().map(|g| (0..256).map(|v| (srgb_oetf((srgb_eotf(v as f32 / 255.0) * g).min(1.0)) * 255.0).round() as u8).collect::<Vec<_>>());
    let mut out = img.clone();
    for p in out.data.as_chunks_mut::<4>().0 {
        for c in 0..3 {
            p[c] = lut[c][p[c] as usize];
        }
    }
    out
}

/// Share of a leaf's surface that glTF treats as passing light. The rest reflects. It is kept low, since that share is taken from
/// what the leaf reflects, and viewers without the extension must still show the leaf at its right brightness.
const PASSING: f32 = 0.2;

/// Colour of the passing light, with the mask in the alpha channel, where glTF looks for it.
fn transmission(mask: &ImageBuf, color: &ImageBuf, through: Vec3) -> ImageBuf {
    let mut out = brighten(color, through / PASSING);
    for y in 0..out.height {
        for x in 0..out.width {
            let from = ((y * mask.height / out.height * mask.width + x * mask.width / out.width) * 4) as usize;
            out.data[((y * out.width + x) * 4 + 3) as usize] = mask.data[from];
        }
    }
    out
}

fn levels<'a>(asset: &'a GeneratedAsset, collision: &'a Shapes, impostor: Option<&'a Impostor>, gains: Gains) -> Doc<'a> {
    let lods = asset.lods.as_ref().expect("levels");
    let mut doc = Doc::new(asset, collision, impostor, gains);
    let cards = has_cards(asset);
    let mut nodes = Vec::new();
    for level in &lods.levels {
        let parts: Vec<_> = (0..3u8).map(|m| (m, level.mesh.split_by_material(m))).filter(|(_, m)| !m.is_empty()).collect();
        let prims: Vec<Value> = parts.iter().map(|(m, mesh)| doc.primitive(mesh, *m, cards && *m == 1, level.name == "LOD0")).collect();
        let mesh = doc.push("meshes", json!({ "name": level.name, "primitives": prims }));
        nodes.push(doc.push("nodes", json!({ "name": level.name, "mesh": mesh })));
    }
    let root = nodes[0];
    if nodes.len() > 1 {
        doc.used.push("MSFT_lod");
        let node = &mut doc.lists["nodes"][root];
        node["extensions"] = json!({ "MSFT_lod": { "ids": &nodes[1..] } });
        // One number a level: the share of the screen's height above which it is drawn.
        let sizes: Vec<f32> = (0..nodes.len()).map(|i| asset.graph.lod_sizes()[i + 1]).collect();
        node["extras"] = json!({ "MSFT_screencoverage": sizes });
    }
    doc.scene(asset, vec![root]);
    doc
}

fn full<'a>(asset: &'a GeneratedAsset, collision: &'a Shapes, impostor: Option<&'a Impostor>, gains: Gains) -> Doc<'a> {
    let mut doc = Doc::new(asset, collision, impostor, gains);
    let mut roots = Vec::new();
    let parts: Vec<_> = (0..3u8).map(|m| (m, asset.skeleton_mesh.split_by_material(m))).filter(|(_, m)| !m.is_empty()).collect();
    if !parts.is_empty() {
        let prims: Vec<Value> = parts.iter().map(|(m, mesh)| doc.primitive(mesh, *m, false, true)).collect();
        let mesh = doc.push("meshes", json!({ "name": "Wood", "primitives": prims }));
        roots.push(doc.push("nodes", json!({ "name": "Wood", "mesh": mesh })));
    }
    let org = &asset.graph.organs;
    for (i, proto) in asset.prototypes.iter().enumerate() {
        let of: Vec<usize> = (0..org.len()).filter(|&k| org.proto_id[k].0 as usize == i).collect();
        let parts: Vec<_> = [(0u8, &proto.wood), (1, &proto.foliage), (2, &proto.accent)].into_iter().filter(|(_, m)| !m.is_empty()).collect();
        if of.is_empty() || parts.is_empty() {
            continue;
        }
        let prims: Vec<Value> = parts.iter().map(|(m, mesh)| doc.primitive(mesh, *m, false, true)).collect();
        let mesh = doc.push("meshes", json!({ "name": proto.name, "primitives": prims }));
        let t = doc.floats(of.iter().flat_map(|&k| org.position[k].to_array()), "VEC3", None, false);
        let r = doc.floats(of.iter().flat_map(|&k| org.orientation[k].normalize().to_array()), "VEC4", None, false);
        let s = doc.floats(of.iter().flat_map(|&k| org.scale[k].to_array()), "VEC3", None, false);
        let phase = doc.floats(of.iter().map(|&k| org.wind_phase[k]), "SCALAR", None, false);
        let mut attributes = json!({ "TRANSLATION": t, "ROTATION": r, "SCALE": s, "_WIND_PHASE": phase });
        // Four numbers like `_SKY`: Blender mixes up custom attributes of different width.
        attributes["_TINT"] = json!(doc.floats(of.iter().flat_map(|&k| org.colour(k).extend(1.0).to_array()), "VEC4", None, false));
        if !asset.wind.is_still() {
            attributes["_WIND"] = json!(doc.floats(of.iter().flat_map(|&k| asset.wind.organ(k).to_vec4().to_array()), "VEC4", None, false));
        }
        if org.sky.len() == org.len() {
            attributes["_SKY"] = json!(doc.floats(of.iter().flat_map(|&k| org.sky[k].to_array()), "VEC4", None, false));
        }
        roots.push(doc.push(
            "nodes",
            json!({ "name": proto.name, "mesh": mesh, "extensions": { "EXT_mesh_gpu_instancing": { "attributes": attributes } } }),
        ));
        doc.need("EXT_mesh_gpu_instancing");
    }
    doc.scene(asset, roots);
    doc
}

struct Doc<'a> {
    asset: &'a GeneratedAsset,
    collision: &'a Shapes,
    impostor: Option<&'a Impostor>,
    gains: Gains,
    bin: Vec<u8>,
    lists: Map<String, Value>,
    used: Vec<&'static str>,
    required: Vec<&'static str>,
    materials: Vec<((u8, bool), usize)>,
    root: Value,
}

impl<'a> Doc<'a> {
    fn new(asset: &'a GeneratedAsset, collision: &'a Shapes, impostor: Option<&'a Impostor>, gains: Gains) -> Self {
        let lists = ["accessors", "bufferViews", "images", "materials", "meshes", "nodes", "textures"];
        Self {
            asset,
            collision,
            impostor,
            gains,
            bin: Vec::new(),
            lists: lists.into_iter().map(|k| (k.to_owned(), json!([]))).collect(),
            used: Vec::new(),
            required: Vec::new(),
            materials: Vec::new(),
            root: Value::Null,
        }
    }

    fn push(&mut self, list: &str, v: Value) -> usize {
        let l = self.lists[list].as_array_mut().expect("list");
        l.push(v);
        l.len() - 1
    }

    fn need(&mut self, ext: &'static str) {
        for l in [&mut self.used, &mut self.required] {
            if !l.contains(&ext) {
                l.push(ext);
            }
        }
    }

    fn floats(&mut self, v: impl Iterator<Item = f32>, kind: &str, target: Option<u32>, bounds: bool) -> usize {
        let start = self.bin.len();
        let v: Vec<f32> = v.collect();
        let n = match kind {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            _ => 4,
        };
        self.bin.extend(v.iter().flat_map(|f| f.to_le_bytes()));
        let view = self.view(start, target);
        let mut a = json!({ "bufferView": view, "componentType": FLOAT, "count": v.len() / n, "type": kind });
        if bounds {
            let fold = |f: fn(f32, f32) -> f32, z: f32| -> Vec<f32> { (0..n).map(|k| v.iter().skip(k).step_by(n).fold(z, |a, &b| f(a, b))).collect() };
            a["min"] = json!(fold(f32::min, f32::INFINITY));
            a["max"] = json!(fold(f32::max, f32::NEG_INFINITY));
        }
        self.push("accessors", a)
    }

    fn view(&mut self, start: usize, target: Option<u32>) -> usize {
        let mut v = json!({ "buffer": 0, "byteOffset": start, "byteLength": self.bin.len() - start });
        if let Some(t) = target {
            v["target"] = json!(t);
        }
        self.push("bufferViews", v)
    }

    /// Pairs of 16-bit numbers for 0 to 1.
    fn pairs(&mut self, v: impl Iterator<Item = [u16; 2]>, target: Option<u32>) -> usize {
        let start = self.bin.len();
        self.bin.extend(v.flatten().flat_map(u16::to_le_bytes));
        let count = (self.bin.len() - start) / 4;
        let view = self.view(start, target);
        self.push("accessors", json!({ "bufferView": view, "componentType": USHORT, "normalized": true, "count": count, "type": "VEC2" }))
    }

    /// `near`: seen from close enough for twigs to turn and leaves to flutter by themselves.
    fn primitive(&mut self, m: &MeshData, mat: u8, card: bool, near: bool) -> Value {
        let material = self.material(mat, card);
        let surface = Surface::of(mat, card);
        let full = surface.base(self.asset) * self.gains[surface as usize].unwrap_or(Vec3::ONE);
        let at = Some(VERTICES);
        // glTF puts v = 0 at the top of the image. Its bitangent still points up the image, so tangents stay as they are.
        let position = self.floats(m.positions.iter().flat_map(|p| p.to_array()), "VEC3", at, true);
        let normal = self.floats(m.normals.iter().flat_map(|n| n.normalize_or(Vec3::Y).to_array()), "VEC3", at, false);
        let tangent = self.floats(m.compute_tangents().iter().flat_map(|t| t.to_array()), "VEC4", at, false);
        let uv = self.floats(m.uvs.iter().flat_map(|u: &Vec2| [u.x, 1.0 - u.y]), "VEC2", at, false);
        let start = self.bin.len();
        for c in &m.colors {
            let c = (*c / full).clamp(Vec3::ZERO, Vec3::ONE).extend(1.0) * 65535.0;
            self.bin.extend(c.to_array().iter().flat_map(|v| (v.round() as u16).to_le_bytes()));
        }
        let view = self.view(start, at);
        let color = json!({ "bufferView": view, "componentType": USHORT, "normalized": true, "count": m.colors.len(), "type": "VEC4" });
        let color = self.push("accessors", color);
        let wind = self.floats(m.wind_weights.iter().copied(), "SCALAR", at, false);
        let mut attributes = json!({ "POSITION": position, "NORMAL": normal, "TANGENT": tangent, "TEXCOORD_0": uv, "COLOR_0": color, "_WIND_WEIGHT": wind });
        let lit = m.sky.len() == m.positions.len();
        let moves = !self.asset.wind.is_still() && m.wind.len() == m.positions.len();
        if lit {
            // Blender mixes up custom attributes when a mesh has several, and engines read a second UV set without being told how.
            let sides = m.sky.iter().zip(&m.normals).flat_map(|(s, n)| [*n, -*n].map(|n| sylva_core::open_to_sky(*s, n).min(4.0)));
            attributes["TEXCOORD_1"] = json!(self.floats(sides, "VEC2", at, false));
        } else if moves {
            // The sets of glTF must have no gaps. This one says that the whole sky is open.
            attributes["TEXCOORD_1"] = json!(self.floats(m.positions.iter().flat_map(|_| [1.0; 2]), "VEC2", at, false));
        }
        if moves {
            attributes["TEXCOORD_2"] = json!(self.pairs(m.wind.iter().map(|a| a.pack()[0]), at));
            if near {
                attributes["TEXCOORD_3"] = json!(self.pairs(m.wind.iter().map(|a| a.pack()[1]), at));
            }
        }
        let start = self.bin.len();
        self.bin.extend(m.indices.iter().flat_map(|i| i.to_le_bytes()));
        let view = self.view(start, Some(INDICES));
        let indices = self.push("accessors", json!({ "bufferView": view, "componentType": UINT, "count": m.indices.len(), "type": "SCALAR" }));
        json!({
            "attributes": attributes,
            "indices": indices,
            "material": material,
        })
    }

    fn texture(&mut self, file: &str) -> usize {
        let uri = format!("textures/{file}");
        let images = self.lists["images"].as_array().expect("images");
        if let Some(i) = images.iter().position(|v| v["uri"] == uri.as_str()) {
            return i;
        }
        let image = self.push("images", json!({ "uri": uri }));
        self.push("textures", json!({ "source": image, "sampler": 0 }))
    }

    fn material(&mut self, mat: u8, card: bool) -> usize {
        if let Some((_, i)) = self.materials.iter().find(|(k, _)| *k == (mat, card)) {
            return *i;
        }
        let set = Surface::of(mat, card).name();
        let name = ["Bark", "Foliage", "Accent", "FoliageCards"][Surface::of(mat, card) as usize];
        let [albedo, normal, orm] = ["base_color", "normal", "orm"].map(|k| self.texture(&format!("{set}_{k}.png")));
        let mut m = json!({
            "name": name,
            "pbrMetallicRoughness": {
                "baseColorTexture": { "index": albedo },
                "metallicRoughnessTexture": { "index": orm },
                "metallicFactor": 0.0,
            },
            "normalTexture": { "index": normal },
            "occlusionTexture": { "index": orm },
            "doubleSided": mat != 0,
        });
        if card {
            m["alphaMode"] = json!("MASK");
            m["alphaCutoff"] = json!(ALPHA_CUTOFF);
        }
        let has_mask = !card || self.asset.lods.as_ref().is_some_and(|l| l.lod_card_sss.is_some());
        let through = match mat {
            1 if has_mask => sylva_core::LEAF_THROUGH,
            2 => Vec3::splat(self.asset.accent_through()),
            _ => Vec3::ZERO,
        };
        if through != Vec3::ZERO {
            let mask = self.texture(&format!("{set}_transmission.png"));
            m["extensions"] = json!({ "KHR_materials_diffuse_transmission": {
                "diffuseTransmissionFactor": PASSING,
                "diffuseTransmissionTexture": { "index": mask },
                "diffuseTransmissionColorTexture": { "index": mask },
            } });
            // For importers that set up their own leaf material: light passed, as a multiple of the base colour.
            m["extras"] = json!({ "sylva_leaf_through": through.to_array() });
            if !self.used.contains(&"KHR_materials_diffuse_transmission") {
                self.used.push("KHR_materials_diffuse_transmission");
            }
        }
        let i = self.push("materials", m);
        self.materials.push(((mat, card), i));
        i
    }

    fn scene(&mut self, asset: &GeneratedAsset, nodes: Vec<usize>) {
        let mut sylva = json!({ "manifest": "manifest.json", "collision": self.collision.capsules });
        if let Some(level) = self.collision.mesh {
            sylva["collision_mesh"] = json!(level);
        }
        if let Some(i) = self.impostor {
            sylva["impostor"] = json!(i);
        }
        if !asset.wind.is_still() {
            sylva["wind"] = json!(asset.wind.flat());
        }
        self.root = json!({
            "asset": { "version": "2.0", "generator": concat!("Sylva ", env!("CARGO_PKG_VERSION")) },
            "scene": 0,
            "scenes": [{ "name": asset.display_name, "nodes": nodes, "extras": { "sylva": sylva } }],
            "samplers": [{ "magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497 }],
        });
    }

    fn write(mut self, dir: &Path, name: &str) -> Result<Vec<PathBuf>> {
        let bin_name = format!("{name}.bin");
        self.root["buffers"] = json!([{ "uri": bin_name, "byteLength": self.bin.len() }]);
        for (k, v) in std::mem::take(&mut self.lists) {
            self.root[k] = v;
        }
        if !self.used.is_empty() {
            self.root["extensionsUsed"] = json!(self.used);
        }
        if !self.required.is_empty() {
            self.root["extensionsRequired"] = json!(self.required);
        }
        let (gltf, bin) = (dir.join(format!("{name}.gltf")), dir.join(&bin_name));
        std::fs::write(&bin, &self.bin).with_context(|| bin.display().to_string())?;
        std::fs::write(&gltf, serde_json::to_vec(&self.root)?).with_context(|| gltf.display().to_string())?;
        Ok(vec![gltf, bin])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The brightened texture times the smaller colour is the old texture times the old colour, to within 8-bit rounding.
    #[test]
    fn gain_keeps_the_product() {
        let mut img = ImageBuf::new(16, 16);
        for i in 0..256u32 {
            img.set_rgba(i % 16, i / 16, i as u8 / 3, i as u8 / 4, i as u8 / 5, 255);
        }
        let g = Vec3::new(2.5, 1.0, 4.0);
        let out = brighten(&img, g);
        for (a, b) in img.data.as_chunks::<4>().0.iter().zip(out.data.as_chunks::<4>().0) {
            for c in 0..3 {
                let (was, is) = (srgb_eotf(a[c] as f32 / 255.0), srgb_eotf(b[c] as f32 / 255.0) / g[c]);
                assert!((was - is).abs() < 0.004, "{was} {is}");
            }
        }
    }
}
