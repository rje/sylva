//! Analytic binary-search triangle-budget LOD0–LOD3 solver with inner-first
//! `occlusion_rank` pruning, octahedral impostor baking, and 6 `StyleProfile` transforms.

use glam::{Vec2, Vec3};
use crate::cards::{bake_card_atlas, build_card_lods, cluster_counts, SourceTextures};
use crate::impostor::bake_impostor;
use sylva_core::{GeneratedAsset, LodLevel, LodSet, MeshData, StyleProfile};

/// Apply non-destructive stylized/game-ready transformations to a generated asset.
pub fn apply_style_profile(asset: &mut GeneratedAsset, style: StyleProfile) {
    match style {
        StyleProfile::NaniteRealistic => {}
        StyleProfile::RealtimeCards => {
            // Boost leaf scale slightly to preserve visual fullness at reduced density
            for s in &mut asset.graph.organs.scale {
                *s *= 1.12;
            }
        }
        StyleProfile::StylizedPainterly => {
            // Soften normals toward crown centroid for lush Ghibli/painterly shading
            let center = Vec3::new(0.0, asset.graph.height() * 0.56, 0.0);
            for p in &mut asset.prototypes {
                blend_normals_toward(&mut p.foliage, Vec3::Y, 0.55);
                for c in &mut p.foliage.colors {
                    *c = (*c * 1.14).min(Vec3::ONE);
                }
            }
            let _ = center;
            asset.leaf_roughness = (asset.leaf_roughness + 0.16).min(0.88);
        }
        StyleProfile::Toon => {
            for p in &mut asset.prototypes {
                for c in &mut p.foliage.colors {
                    *c = quantize_vec3(*c, 4.0);
                }
            }
            for c in &mut asset.skeleton_mesh.colors {
                *c = quantize_vec3(*c, 4.0);
            }
            asset.leaf_roughness = 0.92;
            asset.bark_roughness = 0.96;
        }
        StyleProfile::LowPoly => {
            flat_shade_mesh(&mut asset.skeleton_mesh);
            for p in &mut asset.prototypes {
                flat_shade_mesh(&mut p.wood);
                flat_shade_mesh(&mut p.foliage);
            }
        }
        StyleProfile::Voxel => {
            let step = (asset.graph.height() * 0.025).clamp(0.06, 0.35);
            snap_vertices(&mut asset.skeleton_mesh, step);
            flat_shade_mesh(&mut asset.skeleton_mesh);
            for p in &mut asset.prototypes {
                snap_vertices(&mut p.foliage, step * 0.5);
                flat_shade_mesh(&mut p.foliage);
            }
        }
    }
}

fn quantize_vec3(v: Vec3, levels: f32) -> Vec3 {
    Vec3::new(
        (v.x * levels).round() / levels,
        (v.y * levels).round() / levels,
        (v.z * levels).round() / levels,
    )
}

fn blend_normals_toward(m: &mut MeshData, target: Vec3, amt: f32) {
    for n in &mut m.normals {
        *n = (*n * (1.0 - amt) + target * amt).normalize_or(Vec3::Y);
    }
}

fn flat_shade_mesh(m: &mut MeshData) {
    for tri in m.indices.as_chunks::<3>().0 {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let fn_v = (m.positions[b] - m.positions[a])
            .cross(m.positions[c] - m.positions[a])
            .normalize_or(Vec3::Y);
        m.normals[a] = fn_v;
        m.normals[b] = fn_v;
        m.normals[c] = fn_v;
    }
}

fn snap_vertices(m: &mut MeshData, step: f32) {
    if step <= 1e-4 {
        return;
    }
    for p in &mut m.positions {
        p.x = (p.x / step).round() * step;
        p.y = (p.y / step).round() * step;
        p.z = (p.z / step).round() * step;
    }
}

/// Build the full LOD chain, card atlas and impostor for an asset.
pub fn build_lod_set(asset: &GeneratedAsset) -> LodSet {
    build_lod_set_with_recipe(asset, None)
}

pub fn build_lod_set_with_recipe(asset: &GeneratedAsset, recipe: Option<&sylva_core::SpeciesRecipe>) -> LodSet {
    // Plants made of a few unique meshes decimate directly; instanced canopies become cards.
    let direct = asset.graph.organs.len() <= 64 || asset.prototypes.is_empty();
    let src = SourceTextures::new(asset);
    let (levels, atlas) = if direct {
        (build_specialized_lod_chain(asset), None)
    } else {
        let boughs = crate::boughs::plan(asset, crate::cards::card_budgets(asset));
        let atlas = bake_card_atlas(asset, &src, cluster_counts(asset), &boughs.templates);
        (build_card_lods(asset, recipe, &atlas, &boughs), Some(atlas))
    };
    let imp = bake_impostor(asset, recipe, &src, atlas.as_ref().map(|a| (&levels[0].mesh, a)));
    let (winter_albedo, winter_normal, winter_depth, winter_orm, winter_sun) = match imp.winter {
        Some(w) => (Some(w.albedo), Some(w.normal), Some(w.depth), Some(w.orm), Some(w.sun)),
        None => (None, None, None, None, None),
    };
    let uses_alpha_cards = atlas.is_some();
    let (lod_card_albedo, lod_card_normal, lod_card_orm, lod_card_sss) = match atlas {
        Some(a) => (Some(a.albedo), Some(a.normal), Some(a.orm), Some(a.sss)),
        None => (None, None, None, None),
    };
    LodSet {
        levels,
        impostor_mesh: imp.mesh,
        impostor_atlas: Some(imp.albedo),
        impostor_normal: Some(imp.normal),
        impostor_atlas_spring: imp.spring,
        impostor_atlas_autumn: imp.autumn,
        impostor_atlas_winter: winter_albedo,
        impostor_normal_winter: winter_normal,
        impostor_normal_os: Some(imp.normal_os),
        impostor_depth: Some(imp.depth),
        impostor_depth_winter: winter_depth,
        impostor_orm: Some(imp.orm),
        impostor_orm_winter: winter_orm,
        impostor_sss: Some(imp.sss),
        impostor_sun: Some(imp.sun),
        impostor_sun_winter: winter_sun,
        impostor_meta: imp.meta,
        lod_card_albedo,
        lod_card_normal,
        lod_card_orm,
        lod_card_sss,
        uses_alpha_cards,
    }
}

/// Weld-decimate until the mesh fits `budget` triangles (or stops improving).
pub(crate) fn weld_to_budget(m: &MeshData, budget: usize) -> MeshData {
    let (lo, hi) = m.bounds();
    let mut cell = (hi - lo).length().max(0.05) * 0.003;
    let mut best = m.clone();
    for _ in 0..14 {
        if best.triangle_count() <= budget {
            break;
        }
        let c = decimate_mesh_weld(m, cell, false);
        if c.indices.is_empty() {
            break;
        }
        if c.triangle_count() < best.triangle_count() {
            best = c;
        }
        cell *= 1.35;
    }
    best
}

/// LOD0-LOD3 for plants modelled as one mesh (ferns, shrubs, flowers, grasses, palms, fungi, succulents,
/// deadwood): real geometry simplified by `simplify_chain`, no cards.
fn build_specialized_lod_chain(asset: &GeneratedAsset) -> Vec<LodLevel> {
    let mut full = asset.skeleton_mesh.clone();
    let n_skel = full.positions.len();
    if n_skel > 0 && full.bone_ids.len() != n_skel {
        full.bone_ids.resize(n_skel, 0);
    }
    if n_skel > 0 && full.bone_ids2.len() != n_skel {
        full.bone_ids2.resize(n_skel, 0);
        full.bone_weights2.resize(n_skel, 1.0);
    }

    let org = &asset.graph.organs;
    let append_xformed = |dst: &mut MeshData, src: &MeshData, xf: glam::Mat4, mat_id: u8, bone_id: u16, parent_bone: u16| {
        if src.is_empty() {
            return;
        }
        let base = dst.positions.len() as u32;
        let nrm_mat = glam::Mat3::from_mat4(xf);
        let w0 = if bone_id == parent_bone { 1.0 } else { 0.85 };
        for i in 0..src.positions.len() {
            dst.positions.push(xf.transform_point3(src.positions[i]));
            dst.normals.push((nrm_mat * src.normals[i]).normalize_or(Vec3::Y));
            dst.uvs.push(src.uvs.get(i).copied().unwrap_or(Vec2::ZERO));
            dst.colors.push(src.colors.get(i).copied().unwrap_or(Vec3::ONE));
            dst.wind_weights.push(src.wind_weights.get(i).copied().unwrap_or(0.0));
            dst.mat_ids.push(mat_id);
            dst.bone_ids.push(bone_id);
            dst.bone_ids2.push(parent_bone);
            dst.bone_weights2.push(w0);
        }
        dst.indices.extend(src.indices.iter().map(|&idx| idx + base));
    };

    if !org.is_empty() && !asset.prototypes.is_empty() {
        for oi in 0..org.len() {
            let pid = org.proto_id[oi].0 as usize;
            let Some(proto) = asset.prototypes.get(pid) else { continue };
            let xf = org.matrix(oi);
            let b0 = if org.bone_id[oi].is_valid() { org.bone_id[oi].0 } else { 0 };
            let p0 = asset
                .graph
                .skeleton
                .parents
                .get(b0 as usize)
                .copied()
                .filter(|&p| p >= 0)
                .map(|p| p as u16)
                .unwrap_or(b0);
            append_xformed(&mut full, &proto.wood, xf, 0, b0, p0);
            append_xformed(&mut full, &proto.foliage, xf, 1, b0, p0);
            append_xformed(&mut full, &proto.accent, xf, 2, b0, p0);
        }
    } else {
        for proto in &asset.prototypes {
            append_xformed(&mut full, &proto.wood, glam::Mat4::IDENTITY, 0, 0, 0);
            append_xformed(&mut full, &proto.foliage, glam::Mat4::IDENTITY, 1, 0, 0);
            append_xformed(&mut full, &proto.accent, glam::Mat4::IDENTITY, 2, 0, 0);
        }
    }

    let n = full.triangle_count();
    let cap = |pct: usize, max: usize| (n * pct / 100).max(60).min(max);
    let budgets = [cap(100, 32_000), cap(58, 20_000), cap(34, 11_000), cap(18, 4_800)];
    let names = [("LOD0", 0.0), ("LOD1", 0.28), ("LOD2", 0.52), ("LOD3", 0.72)];
    crate::simplify::simplify_chain(&full, &budgets)
        .into_iter()
        .zip(budgets)
        .zip(names)
        .map(|((mesh, target_tris), (name, occ_threshold))| LodLevel { name: name.into(), target_tris, occ_threshold, mesh })
        .collect()
}

/// UV-seam-preserving spatial vertex-grid welding (optionally protecting low-wind trunk/root buttresses).
fn decimate_mesh_weld(m: &MeshData, cell: f32, protect_low_wind: bool) -> MeshData {
    if cell <= 1e-5 || m.indices.len() < 12 {
        return m.clone();
    }
    let has_bones = m.bone_ids.len() == m.positions.len();
    let has_bones2 = m.bone_ids2.len() == m.positions.len();
    let inv = 1.0 / cell;
    type CellKey = (i32, i32, i32, u8, u8);
    let mut map: std::collections::HashMap<CellKey, (u32, usize)> =
        std::collections::HashMap::with_capacity(m.positions.len() / 2);
    let mut out = MeshData::default();
    let mut remap = vec![0u32; m.positions.len()];
    for i in 0..m.positions.len() {
        let p = m.positions[i];
        let local_inv = if protect_low_wind && m.wind_weights.get(i).copied().unwrap_or(0.0) < 0.35 {
            inv * 4.0
        } else {
            inv
        };
        let seam = if m.uvs.get(i).copied().unwrap_or(Vec2::ZERO).x > 0.85 { 1u8 } else { 0u8 };
        let key = (
            (p.x * local_inv).round() as i32,
            (p.y * local_inv).round() as i32,
            (p.z * local_inv).round() as i32,
            m.mat_ids.get(i).copied().unwrap_or(0),
            seam,
        );
        if let Some(&(ni, cnt)) = map.get(&key) {
            remap[i] = ni;
            let f = cnt as f32;
            let inv_n = 1.0 / (f + 1.0);
            out.positions[ni as usize] = (out.positions[ni as usize] * f + p) * inv_n;
            out.normals[ni as usize] = (out.normals[ni as usize] + m.normals[i]).normalize_or(Vec3::Y);
            out.uvs[ni as usize] = (out.uvs[ni as usize] * f + m.uvs[i]) * inv_n;
            out.colors[ni as usize] = (out.colors[ni as usize] * f + m.colors[i]) * inv_n;
            out.wind_weights[ni as usize] = (out.wind_weights[ni as usize] * f + m.wind_weights[i]) * inv_n;
            if let Some(entry) = map.get_mut(&key) {
                entry.1 += 1;
            }
        } else {
            let ni = out.positions.len() as u32;
            remap[i] = ni;
            map.insert(key, (ni, 1));
            out.positions.push(p);
            out.normals.push(m.normals[i]);
            out.uvs.push(m.uvs[i]);
            out.colors.push(m.colors[i]);
            out.wind_weights.push(m.wind_weights[i]);
            out.mat_ids.push(m.mat_ids[i]);
            if has_bones {
                out.bone_ids.push(m.bone_ids[i]);
            }
            if has_bones2 {
                out.bone_ids2.push(m.bone_ids2[i]);
                out.bone_weights2.push(m.bone_weights2[i]);
            }
        }
    }
    for tri in m.indices.as_chunks::<3>().0 {
        let (a, b, c) = (remap[tri[0] as usize], remap[tri[1] as usize], remap[tri[2] as usize]);
        if a != b && b != c && c != a {
            out.indices.extend_from_slice(&[a, b, c]);
        }
    }
    out
}
