//! Loads a Poly Haven model from target/inputs/models as an asset that Sylva's own renderer can draw, so a comparison shows
//! the plants and not two renderers.

use anyhow::{Context, Result, ensure};
use glam::{Quat, Vec2, Vec3};
use serde_json::Value;
use std::path::Path;
use sylva_core::mesh::{LodLevel, LodSet};
use sylva_core::texture::ACCENT_REF;
use sylva_core::{BoneId, BranchId, BranchTable, GeneratedAsset, ImageBuf, LineageId, MeshData, OrganInstanceTable, ProtoId, PrototypeMesh};

struct Gltf {
    json: Value,
    bin: Vec<u8>,
}

impl Gltf {
    /// The floats, or whole numbers as floats, of an accessor.
    fn read(&self, accessor: &Value) -> Result<Vec<f64>> {
        let a = &self.json["accessors"][accessor.as_u64().context("accessor")? as usize];
        let view = &self.json["bufferViews"][a["bufferView"].as_u64().context("view")? as usize];
        let n = |v: &Value| v.as_u64().unwrap_or(0) as usize;
        ensure!(view["byteStride"].is_null(), "interleaved buffers are not handled");
        let start = n(&view["byteOffset"]) + n(&a["byteOffset"]);
        let wide = match a["type"].as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            other => anyhow::bail!("accessor of type {other:?}"),
        } * n(&a["count"]);
        let bytes = &self.bin[start..];
        Ok(match n(&a["componentType"]) {
            5126 => bytes.as_chunks::<4>().0[..wide].iter().map(|b| f64::from(f32::from_le_bytes(*b))).collect(),
            5125 => bytes.as_chunks::<4>().0[..wide].iter().map(|b| f64::from(u32::from_le_bytes(*b))).collect(),
            5123 => bytes.as_chunks::<2>().0[..wide].iter().map(|b| f64::from(u16::from_le_bytes(*b))).collect(),
            other => anyhow::bail!("component type {other}"),
        })
    }
}

fn texture(path: &Path) -> Result<ImageBuf> {
    let img = image::open(path).with_context(|| path.display().to_string())?.to_rgba8();
    Ok(ImageBuf { width: img.width(), height: img.height(), data: img.into_raw() })
}

/// How many plants a model file holds.
pub fn count(name: &str) -> Result<usize> {
    let dir = Path::new("target/inputs/models").join(name);
    let json: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(format!("{name}_2k.gltf"))).context("run `sylva verify --setup`")?)?;
    Ok(json["nodes"].as_array().context("nodes")?.len())
}

/// Plant `which` of the model `name`. `like` is the Sylva plant it is compared with: it lends the light that leaves let
/// through, which Poly Haven does not measure, and everything that is not drawn.
pub fn load(name: &str, which: usize, like: &GeneratedAsset) -> Result<GeneratedAsset> {
    let dir = Path::new("target/inputs/models").join(name);
    let json: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(format!("{name}_2k.gltf")))?)?;
    let bin = std::fs::read(dir.join(json["buffers"][0]["uri"].as_str().context("buffer")?))?;
    let g = Gltf { json, bin };
    let mesh = &g.json["meshes"][g.json["nodes"][which]["mesh"].as_u64().context("mesh")? as usize];
    let mut out = like.clone();
    out.skeleton_mesh = MeshData::default();
    out.debris_mesh = MeshData::default();
    out.bark_tint = Vec3::ONE;
    out.leaf_tint = Vec3::ONE;
    let (mut all, mut set) = (MeshData::default(), LodSet { uses_alpha_cards: true, ..Default::default() });
    let parts = mesh["primitives"].as_array().context("primitives")?;
    let leafy = |p: &Value| -> String { g.json["materials"][p["material"].as_u64().unwrap_or(0) as usize]["name"].as_str().unwrap_or("").to_string() };
    for part in parts {
        let material = leafy(part);
        // Leaves are cut out by their mask, the first wood is bark, and further wood takes the third material.
        let tag = if parts.len() == 1 || ["leaves", "twig", "twigs"].iter().any(|k| material.ends_with(k)) { 1u8 } else if material.ends_with("branches") && parts.len() == 3 { 2 } else { 0 };
        let map = |kind: &str| dir.join("textures").join(format!("{material}_{kind}_2k.jpg"));
        let (mut albedo, normal, orm) = (texture(&map("diff"))?, texture(&map("nor_gl"))?, texture(&map("arm"))?);
        let mask = dir.join("textures").join(format!("{material}_alpha_2k.png"));
        if mask.exists() {
            let mask = image::open(&mask)?.to_luma8();
            ensure!((mask.width(), mask.height()) == (albedo.width, albedo.height), "mask of another size");
            albedo.data.as_chunks_mut::<4>().0.iter_mut().zip(mask.as_raw()).for_each(|(p, m)| p[3] = *m);
        }
        let t = &mut out.textures;
        match tag {
            0 => (t.bark_albedo, t.bark_normal, t.bark_orm) = (albedo, normal, orm),
            1 => {
                let sss = &like.textures.leaf_sss.data;
                let mean = (sss.iter().step_by(4).map(|v| u64::from(*v)).sum::<u64>() / (sss.len() as u64 / 4).max(1)) as u8;
                set.lod_card_sss = Some(ImageBuf { width: 1, height: 1, data: vec![mean, mean, mean, 255] });
                (set.lod_card_albedo, set.lod_card_normal, set.lod_card_orm) = (Some(albedo), Some(normal), Some(orm));
            }
            _ => (t.accent_albedo, t.accent_normal, t.accent_orm) = (albedo, normal, orm),
        }
        let from = all.positions.len() as u32;
        let at = &part["attributes"];
        let vec3 = |v: Vec<f64>| v.as_chunks::<3>().0.iter().map(|p| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)).collect::<Vec<_>>();
        let p = vec3(g.read(&at["POSITION"])?);
        all.normals.extend(vec3(g.read(&at["NORMAL"])?));
        // glTF counts v downwards, Sylva upwards.
        all.uvs.extend(g.read(&at["TEXCOORD_0"])?.as_chunks::<2>().0.iter().map(|u| Vec2::new(u[0] as f32, 1.0 - u[1] as f32)));
        all.colors.resize(all.colors.len() + p.len(), Vec3::splat(if tag == 2 { ACCENT_REF } else { 1.0 }));
        all.wind_weights.resize(all.wind_weights.len() + p.len(), 0.0);
        all.mat_ids.resize(all.mat_ids.len() + p.len(), tag);
        all.positions.extend(p);
        all.indices.extend(g.read(&part["indices"])?.iter().map(|&i| i as u32 + from));
    }
    // One scan comes with a disc of its own ground, which would tell reviewers whose tree it is. Cut it off at the foot of the trunk.
    if name == "island_tree_02" {
        let foot = 0.07;
        let kept: Vec<u32> = all.indices.as_chunks::<3>().0.iter().filter(|t| t.iter().any(|&i| all.positions[i as usize].y > foot)).flatten().copied().collect();
        all.indices = kept;
        all.positions.iter_mut().for_each(|p| p.y = (p.y - foot).max(-0.05));
    }
    // Stand it on the ground where its trunk is.
    let low = all.positions.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    let foot: Vec<&Vec3> = all.positions.iter().filter(|p| p.y < low + 0.05).collect();
    let foot = foot.iter().copied().sum::<Vec3>() / foot.len() as f32;
    all.positions.iter_mut().for_each(|p| *p -= Vec3::new(foot.x, low.max(-0.03), foot.z));
    let (lo, hi) = all.bounds();
    (out.graph.bounds_min, out.graph.bounds_max) = (lo.with_y(0.0), hi);
    // The renderer dims the inside of a crown from where its leaves are; tell it, as for Sylva's own plants.
    out.graph.organs = OrganInstanceTable::default();
    if like.organs().len() >= 32 && sylva_core::CrownField::measure(like).is_some() {
        let leaves: Vec<Vec3> = all.positions.iter().zip(&all.mat_ids).filter(|(_, m)| **m == 1).map(|(p, _)| *p).collect();
        for p in leaves.iter().step_by(leaves.len() / 400 + 1) {
            out.graph.organs.push(LineageId::root(1), ProtoId(0), BranchId(0), 0.0, *p, Quat::IDENTITY, Vec3::ONE, 1.0, 0.5, 0.0, 1.0, BoneId(0));
        }
    }
    let blade = MeshData { positions: vec![Vec3::ZERO, Vec3::X * 0.01, Vec3::Y * 0.01], normals: vec![Vec3::Z; 3], uvs: vec![Vec2::ZERO; 3], colors: vec![Vec3::ONE; 3], wind_weights: vec![0.0; 3], mat_ids: vec![1; 3], indices: vec![0, 1, 2], ..Default::default() };
    out.prototypes = vec![PrototypeMesh { name: "blade".into(), wood: MeshData::default(), foliage: blade, accent: MeshData::default(), stem: None }];
    out.graph.branches = BranchTable::default();
    set.levels.push(LodLevel { name: name.into(), target_tris: all.triangle_count(), occ_threshold: 0.0, mesh: all });
    out.lods = Some(set);
    Ok(out)
}
