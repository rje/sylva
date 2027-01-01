//! Analytic binary-search triangle-budget LOD0–LOD3 solver with inner-first
//! `occlusion_rank` pruning, octahedral impostor baking, and 6 `StyleProfile` transforms.

use glam::{Mat4, Vec2, Vec3, Vec4};
use crate::cards::{bake_card_atlas, build_card_lods, cluster_counts, CardAtlas, SourceTextures, CARD_ALPHA_CUTOFF};
use crate::light::{luma, solve_light, Sent, Stage, Texels, Tint, FINE_PX, PLANT_PX};
use crate::shadow::{Caster, Shadows};
use rayon::prelude::*;
use crate::raster::{BakeMaterial, GBuffer, MipTex};
use crate::regions::Glows;
use crate::impostor::bake_impostor;
use sylva_core::wind::{Address, Placed};
use sylva_core::{PrototypeMesh, GeneratedAsset, LodLevel, LodSet, MeshData, StyleProfile};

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

/// Placed triangles that are quick to draw, and enough for any picture of a whole plant.
const ENOUGH: usize = 10_000_000;

/// The parts as they look from where the whole plant fills a picture. A leaf is smaller than a pixel there and needs a few triangles, not sixty.
/// They serve to measure the plant, never to be exported.
pub(crate) fn coarse_parts(asset: &GeneratedAsset) -> std::borrow::Cow<'_, [PrototypeMesh]> {
    coarse_to(asset, ENOUGH)
}

/// Triangles of all parts where they stand.
fn placed_triangles(asset: &GeneratedAsset, parts: &[PrototypeMesh]) -> usize {
    asset.graph.organs.proto_id.iter().filter_map(|k| parts.get(k.0 as usize)).map(PrototypeMesh::triangle_count).sum()
}

/// All parts in full, and then ever coarser, each time a quarter of the triangles, until all that stand on the plant have about `fewest`.
/// A part of a quarter as many looks the same at twice the distance.
pub fn part_levels(asset: &GeneratedAsset, fewest: usize) -> Vec<Vec<PrototypeMesh>> {
    let mut levels = vec![asset.prototypes.clone()];
    let placed = placed_triangles(asset, &asset.prototypes);
    // In full, a part is meant for a picture that has about as many pixels on it as it has triangles.
    let pixel = |p: &PrototypeMesh| {
        let all = || [&p.wood, &p.foliage, &p.accent].into_iter().flat_map(|m| &m.positions);
        let (l, h) = all().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), p| (l.min(*p), h.max(*p)));
        (h - l).length() / ((p.wood.triangle_count() + p.foliage.triangle_count() + p.accent.triangle_count()).max(1) as f32).sqrt()
    };
    let shares: Vec<usize> = (1..5).map(|level| 4usize.pow(level)).take_while(|share| placed / share * 4 > fewest).collect();
    for (parts, share) in coarse(asset, &shares.iter().map(|s| (1, *s)).collect::<Vec<_>>()).into_iter().zip(shares) {
        // In numbers of 64 bits: a web page has only 32, and there are hundreds of millions of triangles.
        let most = (placed_triangles(asset, &parts) as u64 * share as u64).div_ceil(placed as u64) as usize;
        levels.push(parts.par_iter().zip(&asset.prototypes).map(|(p, full)| {
            let few = |m: &MeshData| thin_each(m, most, pixel(full) * (share as f32).sqrt());
            PrototypeMesh { wood: few(&p.wood), foliage: few(&p.foliage), accent: few(&p.accent), ..p.clone() }
        }).collect());
    }
    levels
}

fn coarse_to(asset: &GeneratedAsset, most: usize) -> std::borrow::Cow<'_, [PrototypeMesh]> {
    let placed = placed_triangles(asset, &asset.prototypes);
    if placed < most {
        return std::borrow::Cow::Borrowed(&asset.prototypes);
    }
    std::borrow::Cow::Owned(coarse(asset, &[(most, placed)]).remove(0))
}

/// All parts with these shares of their triangles, the largest share first. Leaves keep their place and their area.
fn coarse(asset: &GeneratedAsset, shares: &[(usize, usize)]) -> Vec<Vec<PrototypeMesh>> {
    let each = |m: &MeshData| -> Vec<MeshData> {
        if m.triangle_count() < 200 {
            return vec![m.clone(); shares.len()];
        }
        // A needle has two sides, often of different colours, so at least two triangles.
        let least = 2 * crate::cards::leaf_components(m).len();
        let mut all = crate::simplify::simplify_chain(m, &shares.iter().map(|(a, b)| ((m.triangle_count() as u64 * *a as u64 / *b as u64) as usize).max(least)).collect::<Vec<_>>());
        // With their round edges leaves lose area. Each grows about its middle until all together have as much as before.
        let before = area(m);
        for few in &mut all {
            let pieces = crate::cards::leaf_components(few);
            let after = pieces.iter().map(|p| p.2).sum::<f32>();
            let k = (before / after.max(1e-12)).sqrt().clamp(1.0, 1.3);
            for (tris, mid, _) in &pieces {
                let mut own: Vec<u32> = tris.iter().flat_map(|t| few.indices[*t as usize * 3..][..3].iter().copied()).collect();
                own.sort_unstable();
                own.dedup();
                own.iter().for_each(|i| few.positions[*i as usize] = *mid + (few.positions[*i as usize] - *mid) * k);
            }
        }
        all
    };
    let parts: Vec<Vec<PrototypeMesh>> = asset.prototypes.par_iter().map(|p| {
        let (wood, foliage, accent) = (each(&p.wood), each(&p.foliage), each(&p.accent));
        wood.into_iter().zip(foliage).zip(accent).map(|((wood, foliage), accent)| PrototypeMesh { wood, foliage, accent, ..p.clone() }).collect()
    }).collect();
    (0..shares.len()).map(|k| parts.iter().map(|p| p[k].clone()).collect()).collect()
}

fn area(m: &MeshData) -> f32 {
    let of = |t: &[u32; 3]| t.map(|i| m.positions[i as usize]);
    m.indices.as_chunks::<3>().0.iter().map(of).map(|[a, b, c]| (b - a).cross(c - a).length() * 0.5).sum()
}

/// The same for pictures that show the whole plant and nothing closer. A conifer has a hundred million needles, each a fraction of a pixel.
fn far_parts<'a>(asset: &GeneratedAsset, parts: &'a [PrototypeMesh]) -> std::borrow::Cow<'a, [PrototypeMesh]> {
    let placed = placed_triangles(asset, parts);
    if placed <= 2 * ENOUGH {
        return std::borrow::Cow::Borrowed(parts);
    }
    // The finest picture taken of the plant has pixels of this size.
    let (lo, hi) = asset.drawn_bounds();
    let pixel = (hi - lo).max_element() / FINE_PX as f32;
    std::borrow::Cow::Owned(parts.par_iter().map(|p| PrototypeMesh { foliage: thin(&p.foliage, placed.div_ceil(2 * ENOUGH), pixel), ..p.clone() }).collect())
}

/// Keeps one needle in up to `most`, that many times as wide. While they stay narrower than a pixel, a picture shows the same: as much
/// of each pixel is covered on average.
fn thin(m: &MeshData, most: usize, pixel: f32) -> MeshData {
    let needles = crate::cards::leaf_components(m);
    let widest: f32 = needles.iter().step_by(needles.len() / 50 + 1).map(|n| piece_shape(m, &n.0).3).fold(0.0, f32::max);
    let k = most.min((pixel / widest.max(1e-9)) as usize);
    if k < 2 { m.clone() } else { thinned(m, &needles, |_| k) }
}

/// The same where wide pieces lie among the needles, such as the stem they stand on: each counts by its own width.
fn thin_each(m: &MeshData, most: usize, pixel: f32) -> MeshData {
    let pieces = crate::cards::leaf_components(m);
    // By powers of two, so that pieces of nearly the same width are thinned alike.
    let fits = |n: &[u32]| most.min((pixel / piece_shape(m, n).3.max(1e-9)) as usize).min(pieces.len()).max(1).next_power_of_two();
    if most < 2 { m.clone() } else { thinned(m, &pieces, fits) }
}

/// The corners of a piece, which way it is longest, its middle, and how wide it is across that.
fn piece_shape(m: &MeshData, tris: &[u32]) -> (Vec<usize>, Vec3, Vec3, f32) {
    let corners: Vec<usize> = tris.iter().flat_map(|t| m.indices[*t as usize * 3..][..3].iter().map(|i| *i as usize)).collect();
    let edges = corners.chunks(3).flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]);
    let long = edges.map(|(a, b)| m.positions[b] - m.positions[a]).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())).unwrap_or(Vec3::Y).normalize_or(Vec3::Y);
    let mid = corners.iter().map(|i| m.positions[*i]).sum::<Vec3>() / corners.len().max(1) as f32;
    let wide = 2.0 * corners.iter().map(|i| (m.positions[*i] - mid).reject_from_normalized(long).length()).fold(0.0, f32::max);
    (corners, long, mid, wide)
}

/// Of every `k(piece)` pieces one is left. Along its longest edge it keeps its length.
fn thinned(m: &MeshData, pieces: &[(Vec<u32>, Vec3, f32)], k: impl Fn(&[u32]) -> usize) -> MeshData {
    let mut out = MeshData::default();
    for (i, n) in pieces.iter().enumerate() {
        let k = k(&n.0);
        if i % k != 0 {
            continue;
        }
        let (corners, long, mid, _) = piece_shape(m, &n.0);
        for i in corners {
            let off = m.positions[i] - mid;
            let along = off.project_onto_normalized(long);
            out.indices.push(out.positions.len() as u32);
            out.positions.push(mid + along + (off - along) * k as f32);
            out.normals.push(m.normals[i]);
            out.uvs.push(m.uvs[i]);
            out.colors.extend(m.colors.get(i));
            out.sky.extend(m.sky.get(i));
            out.mat_ids.extend(m.mat_ids.get(i));
        }
    }
    out
}

/// Build the full LOD chain, card atlas and impostor for an asset.
pub(crate) fn build_lod_set(asset: &GeneratedAsset, recipe: Option<&sylva_core::SpeciesRecipe>, sky: &crate::sky::Measured, impostor: bool) -> LodSet {
    // Plants made of a few unique meshes decimate directly; instanced canopies become cards.
    let patch = asset.graph.patch.is_some();
    // More blades than the nearest level has triangles for would mostly vanish, so those become cards too.
    // The same holds for a rosette of a hundred big leaves, whose spines may go: cards break such leaves into pieces.
    let solo = asset.graph.branches.len() <= 1 && !patch;
    let direct = asset.prototypes.is_empty()
        || (asset.graph.organs.len() <= 64 && !patch && 2 * crate::cards::blade_count(asset) <= DIRECT_MAX[0])
        || (solo && crate::cards::main_blades(asset) <= FEW_BLADES)
        || asset.prototypes.iter().any(crate::restyle::is_lump);
    let src = SourceTextures::new(asset);
    let bounds = crate::impostor::measure_bounds(asset);
    let stage = Stage { center: bounds.center, radius: bounds.radius, all_body: is_all_body(asset, &bounds) };
    let coarse = coarse_parts(asset);
    let far = far_parts(asset, &coarse);
    let dark = stage.shade(&Caster::plant(asset, &far, true));
    let shine = stage.plant(asset, &far, &dark, [&src.bark(asset), &src.leaf(asset), &src.accent()], true);
    let tall = [0.0, asset.graph.height().max(0.1)];
    let (glows, fine) = {
        let (bark, leaf, accent) = (src.bark(asset), src.leaf(asset), src.accent());
        let mats = [&bark, &leaf, &accent];
        let glows = crate::regions::measure(&stage, tall, PLANT_PX, &stage.draw_plant(asset, &far, PLANT_PX, mats, true), &dark, &|_| true);
        (glows, stage.texels(FINE_PX, &stage.draw_plant(asset, &far, FINE_PX, mats, true), &dark, &|_| true))
    };
    let (mut levels, mut atlas) = if direct {
        let mut levels = build_specialized_lod_chain(asset);
        if !sky.carried() {
            levels.iter_mut().for_each(|l| sky.onto(&mut l.mesh, false));
        }
        (levels, None)
    } else {
        let cards = crate::cards::card_budgets(asset, stage.all_body);
        let boughs = if stage.all_body { crate::boughs::plan_rows(asset, cards) } else { crate::boughs::plan(asset, cards) };
        let mut atlas = bake_card_atlas(asset, &coarse, &src, cluster_counts(asset), &boughs);
        let mut levels = build_card_lods(asset, &far, recipe, &atlas, &boughs, stage.all_body);
        levels.iter_mut().for_each(|l| sky.onto(&mut l.mesh, true));
        match_light(asset, &src, &mut atlas, &stage, &shine, (&glows, &fine), &mut levels);
        (levels, Some(atlas))
    };
    skin_far_levels(asset, &src, &stage, &shine, (&glows, &fine), &mut levels, &mut atlas);
    let uses_alpha_cards = atlas.is_some();
    // A square card cannot stand for a carpet: from low down it is nearly all air, and its neighbours cover its edges.
    if patch || !impostor {
        let [lod_card_albedo, lod_card_normal, lod_card_orm, lod_card_sss] = atlas.map_or_else(Default::default, |a| [a.albedo, a.normal, a.orm, a.sss].map(Some));
        return LodSet { levels, lod_card_albedo, lod_card_normal, lod_card_orm, lod_card_sss, uses_alpha_cards, ..Default::default() };
    }
    // The other seasons are the picture of this one in other colours, and those are the look's.
    let seen = recipe.and_then(|r| Some(r.look()?.seen(r)));
    let imp = bake_impostor(asset, &far, seen.as_ref().or(recipe), &src, atlas.as_ref().filter(|_| !direct).map(|a| (&levels[0].mesh, a)), bounds, &shine, (&glows, &fine));
    let (winter_albedo, winter_normal, winter_depth, winter_orm, winter_sun) = match imp.winter {
        Some(w) => (Some(w.albedo), Some(w.normal), Some(w.depth), Some(w.orm), Some(w.sun)),
        None => (None, None, None, None, None),
    };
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

/// Whether the plant is one stout body, like a cactus, that everything else merely grows on: most of what one sees of it from the
/// side is body, or would be without its spines. The canes of a shrub and the trunk of a palm reach as far, but do not fill the plant.
/// The bricks of a wall that a climber covers do, but are a crowd of pieces.
fn is_all_body(asset: &GeneratedAsset, bounds: &crate::impostor::Bounds) -> bool {
    const FILLS: f32 = 0.9;
    const PIECES: usize = 64;
    let body = &asset.skeleton_mesh;
    let few = || crate::carry::pieces(body).into_iter().enumerate().filter(|(i, first)| *i as u32 == *first).count() <= PIECES;
    asset.graph.branches.len() <= 1 && !body.is_empty() && crate::cards::body_share(asset, bounds.center, bounds.radius) > FILLS && few()
}

/// Give the two far levels of a plant that is mostly solid a baked skin in place of its small parts.
#[allow(clippy::too_many_arguments)]
fn skin_far_levels(asset: &GeneratedAsset, src: &SourceTextures, stage: &Stage, shine: &[Vec3], aims: (&Glows, &Texels), levels: &mut [LodLevel], atlas: &mut Option<CardAtlas>) {
    const FAR: [usize; 2] = [2, 3];
    let mut whole = if atlas.is_some() {
        // Cards on a body without branches are only what grows on its skin.
        if !stage.all_body || asset.skeleton_mesh.is_empty() {
            return;
        }
        asset.skeleton_mesh.clone()
    } else {
        // Leaves keep their own texture, and a level has only one.
        if levels.iter().any(|l| l.mesh.mat_ids.contains(&1)) || asset.prototypes.iter().any(crate::restyle::is_lump) {
            return;
        }
        let full = whole_mesh(asset);
        let body = crate::simplify::body(&full, crate::skin::LAYER * stage.radius);
        if body.is_empty() || body.triangle_count() * 4 > full.triangle_count() * 3 {
            return;
        }
        body
    };
    // The skin's texture already has its shade.
    whole.sky = Vec::new();
    // Cards that stand off the skin have their part of the budget.
    let room = |l: usize| {
        let cards = levels[l].mesh.mat_ids.iter().filter(|m| **m == 1).count() / 2;
        levels[l].target_tris.saturating_sub(cards).max(levels[l].target_tris / 4)
    };
    let shells = crate::simplify::simplify_chain(&whole, &FAR.map(room));
    let size = atlas.as_ref().map_or(1024, |a| a.albedo.width as usize);
    let (bark, leaf, accent) = (src.bark(asset), src.leaf(asset), src.accent());
    let Some(mut skins) = crate::skin::bake(asset, [&bark, &leaf, &accent], &shells, &FAR.map(|l| asset.graph.lod_sizes()[l]), stage, size) else { return };
    let tex = [MipTex::colour(&skins.albedo), MipTex::new(&skins.normal), MipTex::new(&skins.orm), MipTex::new(&skins.sss)];
    let mat = BakeMaterial { albedo: Some(&tex[0]), normal: Some(&tex[1]), orm: Some(&tex[2]), sss: Some(&tex[3]), alpha_cut: CARD_ALPHA_CUTOFF, tint_range: (0.0, 4.2), ..leaf };
    // What stands off the skin stays: it catches the light where the skin already lies in shade.
    let own = atlas.as_ref().map(|a| [MipTex::colour(&a.albedo), MipTex::new(&a.normal), MipTex::new(&a.orm), MipTex::new(&a.sss)]);
    let on_skin = own.as_ref().map(|t| {
        let card = BakeMaterial { albedo: Some(&t[0]), normal: Some(&t[1]), orm: Some(&t[2]), sss: Some(&t[3]), alpha_cut: CARD_ALPHA_CUTOFF, tint_range: (0.0, 4.2), two_sided: true, ..src.leaf(asset) };
        (levels.iter().map(|l| l.mesh.split_by_material(1)).collect::<Vec<_>>(), card)
    });
    let height = asset.graph.height().max(0.1);
    for (l, mesh) in FAR.into_iter().zip(&mut skins.meshes) {
        let px = (2.0 * stage.radius / height * asset.graph.lod_sizes()[l] * 2160.0).clamp(128.0, 1024.0) as usize;
        let light = |skin: &MeshData, cards: Option<&MeshData>| {
            let draw = |gb: &mut crate::raster::GBuffer| {
                gb.draw(skin, None, Mat4::IDENTITY, Vec3::ONE, &mat);
                if let (Some(cards), Some((_, card))) = (cards, &on_skin) {
                    gb.draw(cards, None, Mat4::IDENTITY, Vec3::ONE, card);
                }
            };
            let casters: Vec<_> = std::iter::once(Caster::solid(skin)).chain(cards.zip(on_skin.as_ref()).map(|(m, (_, card))| Caster::cut_out(m, card.albedo.unwrap(), CARD_ALPHA_CUTOFF))).collect();
            stage.measure(px, &draw, &stage.shade(&casters))
        };
        let cards = on_skin.as_ref().map(|c| &c.0[l]);
        let (got, got_up) = light(mesh, cards);
        let tint = Tint::solve(shine, &got, &got_up, 1.0);
        let far = &mut levels[l].mesh;
        for (c, n) in mesh.colors.iter_mut().zip(&mesh.normals).chain(far.colors.iter_mut().zip(&far.normals)) {
            *c *= tint.at(*n);
        }
        // The cards that stand off the skin are the level's own; its wood is about to be replaced.
        let mut parts = vec![std::mem::take(mesh)];
        parts.extend(on_skin.as_ref().map(|_| far.split_by_material(1)));
        let draw = |gb: &mut GBuffer, parts: &[MeshData]| {
            gb.draw(&parts[0], None, Mat4::IDENTITY, Vec3::ONE, &mat);
            if let (Some(cards), Some((_, card))) = (parts.get(1), &on_skin) {
                gb.draw(cards, None, Mat4::IDENTITY, Vec3::ONE, card);
            }
        };
        let dark = {
            let cards = parts.get(1).zip(on_skin.as_ref()).map(|(m, (_, card))| Caster::cut_out(m, card.albedo.unwrap(), CARD_ALPHA_CUTOFF));
            stage.shade(&std::iter::once(Caster::solid(&parts[0])).chain(cards).collect::<Vec<_>>())
        };
        fit_regions(stage, height, aims, px as f32, &mut parts, true, &draw, &dark);
        if on_skin.is_some() {
            *far = parts.pop().unwrap();
        }
        *mesh = parts.pop().unwrap();
    }
    if let Some(a) = atlas {
        for (img, skin) in [(&mut a.albedo, &skins.albedo), (&mut a.normal, &skins.normal), (&mut a.orm, &skins.orm), (&mut a.sss, &skins.sss)] {
            *img = crate::skin::beside(img, skin);
        }
        for q in a.protos.iter_mut().flat_map(|p| p.sets.iter_mut().flatten()) {
            q.uv_min.x *= 0.5;
            q.uv_max.x *= 0.5;
        }
        for (uv, _) in levels.iter_mut().flat_map(|l| l.mesh.uvs.iter_mut().zip(&l.mesh.mat_ids)).filter(|(_, m)| **m == 1) {
            uv.x *= 0.5;
        }
        for uv in skins.meshes.iter_mut().flat_map(|m| &mut m.uvs) {
            uv.x = 0.5 + uv.x * 0.5;
        }
    } else {
        *atlas = Some(CardAtlas { albedo: skins.albedo, normal: skins.normal, orm: skins.orm, sss: skins.sss, protos: Vec::new() });
    }
    for (l, mut mesh) in FAR.into_iter().zip(skins.meshes) {
        mesh.append(&levels[l].mesh.split_by_material(1));
        levels[l].mesh = mesh;
    }
}

/// Card normals pulled this far towards the way the card faces.
fn flatten(normal: &sylva_core::ImageBuf, share: f32) -> sylva_core::ImageBuf {
    let mut out = normal.clone();
    for p in out.data.as_chunks_mut::<4>().0 {
        for (c, to) in p[..3].iter_mut().zip([127.5, 127.5, 255.0]) {
            *c = (*c as f32 + (to - *c as f32) * share).round() as u8;
        }
    }
    out
}

/// Make every level send out as much light as the plant itself, wherever the sun stands: solve how flat the card normals
/// are, how much light the cards let through, and a tint for each level.
///
/// Matching the cards twig by twig is not enough. The leaves one sees of a plant face the viewer, and against the light
/// they show their shaded side; a card keeps the leaves it was drawn with. From most sides that evens the light out: too
/// dark with the sun behind the camera, too bright against it. Flatter normals give the contrast back.
#[allow(clippy::too_many_arguments)]
fn match_light(asset: &GeneratedAsset, src: &SourceTextures, atlas: &mut CardAtlas, stage: &Stage, shine: &[Vec3], aims: (&Glows, &Texels), levels: &mut [LodLevel]) {
    const FLATNESS: [f32; 5] = [0.0, 0.2, 0.35, 0.5, 0.65];
    let height = asset.graph.height().max(0.1);
    let bright: Vec<f32> = shine.iter().map(|c| luma(*c)).collect();
    let miss = |sent: &[Vec<Sent>], through: f32| -> f32 {
        sent.iter()
            .map(|got| {
                let got: Vec<Vec3> = got.iter().map(Sent::lumas).collect();
                let k = solve_light(&bright, &got, (through, through)).0;
                bright.iter().zip(&got).map(|(w, g)| ((k * (g.x + through * g.y) + g.z) / w.max(1e-5) - 1.0).powi(2)).sum::<f32>()
            })
            .sum()
    };
    let (flat, through, sent, sent_up) = {
        let tex = [MipTex::colour(&atlas.albedo), MipTex::new(&atlas.orm), MipTex::new(&atlas.sss)];
        let (bark, accent) = (src.bark(asset), src.accent());
        let parts: Vec<_> = levels.iter().map(|l| (no_cards(&l.mesh), l.mesh.split_by_material(1))).collect();
        let draw = |gb: &mut crate::raster::GBuffer, (wood, cards): &(MeshData, MeshData), normal: Option<&MipTex>| {
            gb.draw_body(wood, None, [&bark, &accent]);
            let card = BakeMaterial {
                tint_range: (0.0, 4.2), albedo: Some(&tex[0]), normal, orm: Some(&tex[1]), sss: Some(&tex[2]), alpha_cut: CARD_ALPHA_CUTOFF, two_sided: true, ..src.leaf(asset)
            };
            gb.draw(cards, None, Mat4::IDENTITY, Vec3::ONE, &card);
        };
        let shadows: Vec<_> = parts.par_iter().map(|(wood, cards)| stage.shade(&[Caster::solid(wood), Caster::cut_out(cards, &tex[0], CARD_ALPHA_CUTOFF)])).collect();
        let light = |flat: f32, which: std::ops::Range<usize>, parts: &[(MeshData, MeshData)]| -> (Vec<Vec<Sent>>, Vec<Vec<Sent>>) {
            let normal = MipTex::new(&flatten(&atlas.normal, flat));
            which
                    .into_par_iter()
                    .map(|li| {
                        // Normals and alpha change with the mip, so look at the size the level is drawn at.
                        let px = (2.0 * stage.radius / height * asset.graph.lod_sizes()[li] * 2160.0).clamp(128.0, 1024.0) as usize;
                        stage.measure(px, &|gb| draw(gb, &parts[li], Some(&normal)), &shadows[li])
                    })
                    .unzip()
        };
        let masks = atlas.sss.data.as_chunks::<4>().0.iter().zip(atlas.albedo.data.as_chunks::<4>().0).filter(|(_, a)| a[3] >= 128);
        let most = crate::light::headroom(masks.map(|(m, _)| m[0] as f32 / 255.0));
        let (_, flat, through) = FLATNESS
            .par_iter()
            .map(|&flat| {
                // One level tells for all: they share these normals.
                let (sent, _) = light(flat, 2..3, &parts);
                // All levels share one texture, so they share one transmission.
                let leafy = sent.iter().flatten().any(|g| g.through.y > 1e-6);
                let through = if leafy { (0..=26).map(|i| 0.3 + 0.05 * i as f32).filter(|t| *t <= most.max(0.3)).min_by(|a, b| miss(&sent, *a).total_cmp(&miss(&sent, *b))).unwrap() } else { 1.0 };
                (miss(&sent, through), flat, through)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
        let (sent, sent_up) = light(flat, 0..parts.len(), &parts);
        (flat, through, sent, sent_up)
    };
    atlas.normal = flatten(&atlas.normal, flat);
    for v in atlas.sss.data.as_chunks_mut::<4>().0.iter_mut().flat_map(|p| &mut p[..3]) {
        *v = (*v as f32 * through).round().min(255.0) as u8;
    }
    for ((level, got), got_up) in levels.iter_mut().zip(&sent).zip(&sent_up) {
        // What is not tinted sends the rest of the light, so the tint answers only for its own share.
        let share = got.iter().map(|g| 1.0 - luma(g.shine) / luma(g.total()).max(1e-6)).sum::<f32>() / got.len() as f32;
        let tint = Tint::solve(shine, got, got_up, through);
        for ((c, m), n) in level.mesh.colors.iter_mut().zip(&level.mesh.mat_ids).zip(&level.mesh.normals) {
            if *m == 1 || stage.all_body {
                *c *= Vec3::ONE + (tint.at(*n) - 1.0) * (share * 2.0).min(1.0);
            }
        }
    }

    // Now region by region.
    let tex = [MipTex::colour(&atlas.albedo), MipTex::new(&atlas.normal), MipTex::new(&atlas.orm), MipTex::new(&atlas.sss)];
    let (bark, accent) = (src.bark(asset), src.accent());
    let card = BakeMaterial { tint_range: (0.0, 4.2), albedo: Some(&tex[0]), normal: Some(&tex[1]), orm: Some(&tex[2]), sss: Some(&tex[3]), alpha_cut: CARD_ALPHA_CUTOFF, two_sided: true, ..src.leaf(asset) };
    let draw = |gb: &mut GBuffer, parts: &[MeshData]| {
        gb.draw_body(&parts[0], None, [&bark, &accent]);
        gb.draw(&parts[1], None, Mat4::IDENTITY, Vec3::ONE, &card);
    };
    levels.par_iter_mut().enumerate().for_each(|(li, level)| {
        let across = 2.0 * stage.radius / height * asset.graph.lod_sizes()[li] * 2160.0;
        let mut parts = [no_cards(&level.mesh), level.mesh.split_by_material(1)];
        let dark = stage.shade(&[Caster::solid(&parts[0]), Caster::cut_out(&parts[1], &tex[0], CARD_ALPHA_CUTOFF)]);
        fit_regions(stage, height, aims, across, &mut parts, stage.all_body, &draw, &dark);
        let [mut mesh, cards] = parts;
        mesh.append(&cards);
        level.mesh = mesh;
    });
}

/// Fits the light of `parts`, wood first, to the plant's region by region. Each round measures what the last one did, and
/// the round that comes closest counts. On screen the level is seen half of `across` pixels wide.
#[allow(clippy::too_many_arguments)]
fn fit_regions(stage: &Stage, height: f32, (glows, plant): (&Glows, &Texels), across: f32, parts: &mut [MeshData], wood_too: bool, draw: &(dyn Fn(&mut GBuffer, &[MeshData]) + Sync), dark: &Shadows) {
    const ROUNDS: usize = 1;
    let px = across.clamp(128.0, 1024.0) as usize;
    let tall = [0.0, height];
    let mut best: Option<(f32, Vec<MeshData>)> = None;
    for round in 0..=ROUNDS {
        let got = crate::regions::measure(stage, tall, px, &|gb| draw(gb, parts), dark, &|p| wood_too || p.foliage > 0.5);
        let off = crate::regions::off(glows, &got);
        if std::env::var_os("SYLVA_LOD_LIGHT").is_some() {
            eprintln!("  {px} px, round {round}: off by {:.1}%", off * 100.0);
        }
        if best.as_ref().is_none_or(|b| off < b.0) {
            best = Some((off, parts.to_vec()));
        }
        if round < ROUNDS {
            let fit = crate::regions::Fit::solve(glows, &got);
            parts.iter_mut().for_each(|m| fit.onto(stage, tall, m, |mat| wood_too || mat == 1));
        }
    }
    parts.clone_from_slice(&best.unwrap().1);
    // Close by, a pixel shows hardly more of the plant than of the level.
    let whole = across < 1.5 * FINE_PX as f32;
    let gain = stage.texels(px, &|gb| draw(gb, parts), dark, &|p| wood_too || p.foliage > 0.5).gain(plant, px / 2, whole);
    if std::env::var_os("SYLVA_LOD_LIGHT").is_some() {
        eprintln!("  {px} px: {:.3} times the light to look as bright, {:.3} where it faces up", gain.x, gain.x + gain.y);
    }
    for m in parts.iter_mut() {
        for ((c, _), n) in m.colors.iter_mut().zip(&m.mat_ids).zip(&m.normals).filter(|((_, mat), _)| wood_too || **mat == 1) {
            *c = (*c * (gain.x + gain.y * n.y.abs())).min(Vec3::splat(4.2));
        }
    }
}

/// What a level draws without cards.
pub(crate) fn no_cards(mesh: &MeshData) -> MeshData {
    let (mut out, other) = (mesh.split_by_material(0), mesh.split_by_material(2));
    if !other.is_empty() {
        out.append(&other);
    }
    out
}

/// The plant as one mesh, each part with its material.
pub(crate) fn whole_mesh(asset: &GeneratedAsset) -> MeshData {
    let n = if asset.prototypes.is_empty() { 0 } else { asset.graph.organs.len() };
    let mut full = body_with(asset, &(0..n).collect::<Vec<_>>());
    if n == 0 {
        for proto in &asset.prototypes {
            for (mat, m) in [&proto.wood, &proto.foliage, &proto.accent].into_iter().enumerate() {
                append_placed(&mut full, m, Mat4::IDENTITY, Vec3::ONE, Placed::default(), mat as u8, [0; 2]);
            }
        }
        full.sky.resize(full.positions.len(), Vec4::W);
    }
    full
}

/// The plant's body with some of its placed parts joined on.
pub(crate) fn body_with(asset: &GeneratedAsset, organs: &[usize]) -> MeshData {
    body_of(asset, &asset.prototypes, organs)
}

/// The same with these shapes for its parts.
fn body_of(asset: &GeneratedAsset, prototypes: &[PrototypeMesh], organs: &[usize]) -> MeshData {
    let mut full = asset.skeleton_mesh.clone();
    let n_skel = full.positions.len();
    full.wind.resize(n_skel, Address::STILL);
    if n_skel > 0 && full.bone_ids.len() != n_skel {
        full.bone_ids.resize(n_skel, 0);
    }
    if n_skel > 0 && full.bone_ids2.len() != n_skel {
        full.bone_ids2.resize(n_skel, 0);
        full.bone_weights2.resize(n_skel, 1.0);
    }
    full.sky.resize(n_skel, Vec4::W);
    let org = &asset.graph.organs;
    for &oi in organs {
        let Some(proto) = prototypes.get(org.proto_id[oi].0 as usize) else { continue };
        let tint = org.colour(oi);
        let b0 = if org.bone_id[oi].is_valid() { org.bone_id[oi].0 } else { 0 };
        let p0 = asset.graph.skeleton.parents.get(b0 as usize).copied().filter(|&p| p >= 0).map_or(b0, |p| p as u16);
        for (mat, m) in [&proto.wood, &proto.foliage, &proto.accent].into_iter().enumerate() {
            append_placed(&mut full, m, org.matrix(oi), tint, asset.wind.organ(oi), mat as u8, [b0, p0]);
            // What a corner of the part gets and what the part gets multiply, as in the shader.
            let open = org.sky.get(oi).copied().unwrap_or(Vec4::W);
            full.sky.extend((0..m.positions.len()).map(|i| open * m.sky.get(i).map_or(1.0, |s| s.w)));
        }
    }
    full
}

/// Big pieces that no branch carries, such as the wall that a climber grows on. No card can stand for them.
pub(crate) fn big_pieces(asset: &GeneratedAsset) -> Vec<bool> {
    const BIG: f32 = 0.4;
    let long = |p: &sylva_core::PrototypeMesh| {
        if !p.foliage.is_empty() || p.stem.is_some() {
            return 0.0;
        }
        let ends = [&p.wood, &p.accent].into_iter().filter(|m| !m.is_empty()).map(|m| m.bounds());
        ends.fold(0.0, |far: f32, (lo, hi)| far.max((hi - lo).max_element()))
    };
    let long: Vec<f32> = asset.prototypes.iter().map(long).collect();
    let org = &asset.graph.organs;
    let free = |i: usize| org.host_branch[i].0 as usize >= asset.graph.branches.len();
    let big = |i: usize| free(i) && long.get(org.proto_id[i].0 as usize).is_some_and(|l| l * org.scale[i].max_element() > BIG * asset.graph.height());
    (0..org.len()).map(big).collect()
}

/// The body with those pieces.
pub(crate) fn firm_body(asset: &GeneratedAsset) -> std::borrow::Cow<'_, MeshData> {
    let own: Vec<usize> = big_pieces(asset).into_iter().enumerate().filter(|b| b.1).map(|b| b.0).collect();
    if own.is_empty() { std::borrow::Cow::Borrowed(&asset.skeleton_mesh) } else { std::borrow::Cow::Owned(body_with(asset, &own)) }
}

fn append_placed(dst: &mut MeshData, src: &MeshData, xf: Mat4, tint: Vec3, how: Placed, mat_id: u8, bones: [u16; 2]) {
    let base = dst.positions.len() as u32;
    let nrm_mat = glam::Mat3::from_mat4(xf);
    for i in 0..src.positions.len() {
        dst.positions.push(xf.transform_point3(src.positions[i]));
        dst.normals.push((nrm_mat * src.normals[i]).normalize_or(Vec3::Y));
        dst.uvs.push(src.uvs.get(i).copied().unwrap_or(Vec2::ZERO));
        dst.colors.push(src.colors.get(i).copied().unwrap_or(Vec3::ONE) * tint);
        dst.wind_weights.push(src.wind_weights.get(i).copied().unwrap_or(0.0));
        dst.wind.push(how.vertex(src.wind.get(i).copied().unwrap_or_default()));
        dst.mat_ids.push(mat_id);
        dst.bone_ids.push(bones[0]);
        dst.bone_ids2.push(bones[1]);
        dst.bone_weights2.push(if bones[0] == bones[1] { 1.0 } else { 0.85 });
    }
    dst.indices.extend(src.indices.iter().map(|&idx| idx + base));
}

/// Triangles at most for each level of a plant that is simplified as one mesh.
const DIRECT_MAX: [usize; 4] = [32_000, 20_000, 11_000, 4_800];
/// Up to this many blades that matter, each still has a dozen triangles in the farthest of these levels.
const FEW_BLADES: usize = 400;

/// LOD0-LOD3 for plants modelled as one mesh (ferns, shrubs, flowers, grasses, palms, fungi, succulents,
/// deadwood): real geometry simplified by `simplify_chain`, no cards.
fn build_specialized_lod_chain(asset: &GeneratedAsset) -> Vec<LodLevel> {
    let full = whole_mesh(asset);
    let n = full.triangle_count();
    let cap = |pct: usize, max: usize| (n * pct / 100).max(60).min(max);
    // A thick part, such as a bracket on a log, falls into shards with fewer triangles than this.
    const EACH: usize = 60;
    let parts = asset.graph.organs.len();
    let last = if parts > 64 { DIRECT_MAX[3].max(EACH * crate::cards::main_blades(asset)).min(DIRECT_MAX[2] * 4 / 5) } else { DIRECT_MAX[3] };
    let budgets = [cap(100, DIRECT_MAX[0]), cap(58, DIRECT_MAX[1]), cap(34, DIRECT_MAX[2]), cap(18, last)];
    let names = [("LOD0", 0.0), ("LOD1", 0.28), ("LOD2", 0.52), ("LOD3", 0.72)];
    if asset.prototypes.iter().any(crate::restyle::is_lump) {
        // Leaves on lumps are all outside, and all are seen.
        return [cap(100, 60_000), cap(100, 30_000), cap(100, 14_000), cap(100, 8_000)]
            .into_par_iter()
            .zip(names)
            .map(|(target_tris, (name, occ_threshold))| {
                let all: Vec<usize> = (0..parts).collect();
                let few = body_of(asset, &crate::restyle::coarser(asset, target_tris), &all);
                LodLevel { name: name.into(), target_tris, occ_threshold, mesh: crate::simplify::simplify_chain(&few, &[target_tris]).remove(0) }
            })
            .collect();
    }
    crate::simplify::simplify_chain(&full, &budgets)
        .into_iter()
        .zip(budgets)
        .zip(names)
        .map(|((mesh, target_tris), (name, occ_threshold))| LodLevel { name: name.into(), target_tris, occ_threshold, mesh })
        .collect()
}


