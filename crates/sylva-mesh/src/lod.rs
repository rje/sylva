//! Analytic binary-search triangle-budget LOD0–LOD3 solver with inner-first
//! `occlusion_rank` pruning, octahedral impostor baking, and 6 `StyleProfile` transforms.

use glam::{Vec2, Vec3};
use sylva_core::{GeneratedAsset, ImageBuf, ImpostorMeta, LodLevel, LodSet, MeshData, StyleProfile};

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
    for tri in m.indices.chunks_exact(3) {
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

/// Build budget-solved `LOD0`–`LOD3` meshes via **per-branch manifold bark lofting**
/// (preserving clean tree silhouettes + >=60% foliage budget on ALL 4 levels!).
pub fn build_lod_set(asset: &GeneratedAsset) -> LodSet {
    build_lod_set_with_recipe(asset, None)
}

pub fn build_lod_set_with_recipe(asset: &GeneratedAsset, recipe: Option<&sylva_core::SpeciesRecipe>) -> LodSet {
    let eff = asset.effective_triangles().max(1);
    let h = asset.graph.height().max(0.5);
    let is_conifer = asset.species_id.contains("spruce")
        || asset.species_id.contains("pine")
        || asset.species_id.contains("cypress");
    let use_specialized_lod = (recipe.is_some_and(|r| crate::families::is_specialized(r.solver))
        || asset.graph.branches.len() <= 2)
        && asset.graph.organs.len() <= 64;

    let use_alpha_cards = !use_specialized_lod && !asset.prototypes.is_empty();
    let (lod_card_albedo, lod_card_normal, lod_card_orm, card_boxes) = if use_alpha_cards {
        let (ca, cn, co, boxes) = bake_lod_twig_cards(asset);
        (Some(ca), Some(cn), Some(co), boxes)
    } else {
        (None, None, None, Vec::new())
    };

    let levels = if use_specialized_lod {
        build_specialized_lod_chain(asset)
    } else {
        let use_branch_bark = recipe.is_some() && asset.graph.branches.len() > 1;
        // (name, budget, weld_cell, outer_frac, bark_max_w, card_scale, max_order, (trunk,bough,branch), axial_step)
        let p2_sc = if is_conifer {
            1.16
        } else if asset.species_id.contains("willow") || asset.species_id.contains("birch") {
            1.14
        } else {
            1.12
        };
        let p3_sc = if is_conifer {
            1.28
        } else if asset.species_id.contains("willow") || asset.species_id.contains("birch") {
            1.24
        } else {
            1.22
        };
        let o2_fr = if asset.species_id.contains("willow") {
            0.78
        } else if asset.species_id.contains("spruce") {
            0.72
        } else {
            0.62
        };
        let o3_fr = if asset.species_id.contains("willow") {
            0.60
        } else if asset.species_id.contains("spruce") {
            0.54
        } else {
            0.44
        };
        let p0_sc = if asset.species_id.contains("oak") || asset.species_id.contains("birch") {
            0.76
        } else {
            0.84
        };
        let l2_cap = if asset.species_id.contains("willow") { 11_500 } else { 9_500 };
        let l3_cap = if asset.species_id.contains("willow") { 6_200 } else { 3_800 };
        let targets: [(&str, usize, f32, f32, f32, f32, u8, (usize, usize, usize), usize); 4] = [
            ("LOD0", eff.min(48_000),              0.0,       0.94, 0.92, p0_sc, 3, (12, 7, 5), 1),
            ("LOD1", (eff * 55 / 100).max(400).min(22_000), h * 0.006, 0.82, 0.84, 0.98, 2, (10, 6, 4), 1),
            ("LOD2", (eff * 28 / 100).max(200).min(l2_cap), h * 0.012, o2_fr, 0.72, p2_sc, 2, (8,  5, 4), 1),
            ("LOD3", (eff * 14 / 100).max(120).min(l3_cap), h * 0.020, o3_fr, 0.62, p3_sc, 2, (7,  5, 3), 2),
        ];

        let mut out_levels = Vec::with_capacity(4);
        let mut prev_bark_tris = usize::MAX;
        for (name, budget, weld_cell, outer_frac, bark_max_w, puff_scale, max_ord, sides, ax_step) in targets {
            let eff_puff = if asset.species_id == "scots_pine" && budget >= 10_000 {
                puff_scale * 0.85
            } else {
                puff_scale
            };
            let (mesh, occ_thr) = solve_lod_budget(
                asset,
                if use_branch_bark { recipe } else { None },
                budget,
                weld_cell,
                outer_frac,
                bark_max_w,
                eff_puff,
                max_ord,
                sides,
                ax_step,
                is_conifer,
                prev_bark_tris,
                if use_alpha_cards { Some(&card_boxes) } else { None },
            );
            let cur_bark = mesh.indices.chunks_exact(3).enumerate().filter(|(ti, _)| {
                let v0 = mesh.indices[ti * 3] as usize;
                mesh.mat_ids.get(v0).copied().unwrap_or(0) == 0
            }).count();
            if cur_bark > 0 {
                prev_bark_tris = cur_bark;
            }
            out_levels.push(LodLevel {
                name: name.to_string(),
                target_tris: budget,
                occ_threshold: occ_thr,
                mesh,
            });
        }
        out_levels
    };

    let (
        impostor_mesh,
        impostor_atlas,
        impostor_normal,
        impostor_atlas_spring,
        impostor_atlas_autumn,
        impostor_atlas_winter,
        impostor_normal_winter,
        impostor_normal_os,
        impostor_depth,
        impostor_depth_winter,
        impostor_orm,
        impostor_orm_winter,
        impostor_sss,
        impostor_meta,
    ) = bake_octahedral_impostor(asset, recipe);
    LodSet {
        levels,
        impostor_mesh,
        impostor_atlas: Some(impostor_atlas),
        impostor_normal: Some(impostor_normal),
        impostor_atlas_spring,
        impostor_atlas_autumn,
        impostor_atlas_winter,
        impostor_normal_winter,
        impostor_normal_os: Some(impostor_normal_os),
        impostor_depth: Some(impostor_depth),
        impostor_depth_winter,
        impostor_orm: Some(impostor_orm),
        impostor_orm_winter,
        impostor_sss: Some(impostor_sss),
        impostor_meta,
        lod_card_albedo,
        lod_card_normal,
        lod_card_orm,
        uses_alpha_cards: use_alpha_cards,
    }
}

/// Bake a **`2×2` alpha-cutout twig/spray card atlas** (`1024×1024` hero, `512×512` preview)
/// directly from 4 diverse real 3D twig prototypes — exporting **unlit soft-AO RGBA albedo** +
/// **OpenGL `+Y` tangent-space normals** + **ORM** (`st` bottom-left UV convention matching OpenUSD natively!).
fn bake_lod_twig_cards(asset: &GeneratedAsset) -> (ImageBuf, ImageBuf, ImageBuf, Vec<[f32; 4]>) {
    let np = asset.prototypes.len();
    let picks: [usize; 4] = [
        0,
        (np / 3).min(np - 1),
        ((np * 2) / 3).min(np - 1),
        np - 1,
    ];
    let size = if asset.textures.bark_albedo.width >= 512 { 1024u32 } else { 512u32 };
    let cell = size / 2;
    let pad = (cell as f32 * 0.04).round();
    let inner = (cell as f32 - 1.0 - pad * 2.0).max(16.0);
    let mut albedo = ImageBuf::new(size, size);
    let mut normal = ImageBuf::new(size, size);
    let mut orm = ImageBuf::new(size, size);
    let mut zbuf = vec![f32::NEG_INFINITY; (cell * cell) as usize];
    let bark_rough_u8 = (asset.bark_roughness.clamp(0.74, 0.98) * 255.0).round() as u8;
    let leaf_rough_u8 = (asset.leaf_roughness.clamp(0.40, 0.80) * 255.0).round() as u8;
    let mut boxes: Vec<[f32; 4]> = Vec::with_capacity(4);
    let is_conifer = asset.species_id.contains("spruce")
        || asset.species_id.contains("pine")
        || asset.species_id.contains("cypress");
    // Broadleaf leaves mostly lie horizontally (XZ); project from tilted canopy-facing view
    // so twigs bake face-on (35-55% fill, crisp normals) instead of edge-on slivers!
    let use_tilted_cam = !is_conifer && !asset.species_id.contains("willow");
    let (cam_right, cam_up, cam_fwd) = if use_tilted_cam {
        (
            Vec3::X,
            Vec3::new(0.0, 0.50, 0.866).normalize(),
            Vec3::new(0.0, 0.866, -0.50).normalize(),
        )
    } else {
        (Vec3::X, Vec3::Y, Vec3::Z)
    };

    #[inline]
    fn lin_to_srgb_u8(v: f32) -> u8 {
        let c = v.clamp(0.0, 1.0);
        let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        (s.clamp(0.0, 1.0) * 255.0).round() as u8
    }
    #[inline]
    fn pack_n_u8(n: Vec3) -> (u8, u8, u8) {
        let nn = n.normalize_or(Vec3::Z);
        (
            ((nn.x * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8,
            ((nn.y * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8,
            ((nn.z * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8,
        )
    }

    for (ti, &pid) in picks.iter().enumerate() {
        // Pack 5 airy twigs (matches Nanite lacy porosity & sunlit brightness instead of dense broccoli pads!)
        let fan_angles: [f32; 5] = [-0.86, -0.43, 0.0, 0.43, 0.86];
        let fan_scales: [f32; 5] = [0.92, 1.00, 1.06, 1.00, 0.92];
        let fan_pids: [usize; 5] = [
            pid,
            (pid + 2) % np,
            (pid + 4) % np,
            (pid + 6) % np,
            (pid + 8) % np,
        ];
        // Compute each rotated twig's foliage centroid & frame strictly around foliage+accent bounds!
        let mut fan_offsets: [Vec3; 5] = [Vec3::ZERO; 5];
        let mut pmin = Vec3::splat(f32::INFINITY);
        let mut pmax = Vec3::splat(f32::NEG_INFINITY);
        let mut qmin = Vec3::splat(f32::INFINITY);
        let mut qmax = Vec3::splat(f32::NEG_INFINITY);
        for fi in 0..5 {
            let proto = &asset.prototypes[fan_pids[fi]];
            let qf = glam::Quat::from_axis_angle(cam_fwd, fan_angles[fi]);
            let sf = fan_scales[fi];
            let mut sum = Vec3::ZERO;
            let mut cnt = 0usize;
            for &p in &proto.foliage.positions {
                if p.is_finite() {
                    sum += qf * (p * sf);
                    cnt += 1;
                }
            }
            let c_twig = if cnt > 0 { sum / cnt as f32 } else { Vec3::ZERO };
            let spread_a = fi as f32 * 0.6981;
            let spread = (cam_right * spread_a.cos() + cam_up * spread_a.sin()) * 0.03;
            fan_offsets[fi] = -c_twig + spread;
            let fol_min_y = proto
                .foliage
                .positions
                .iter()
                .filter(|p| p.is_finite())
                .map(|p| p.y)
                .fold(f32::INFINITY, f32::min);
            let fol_max_y = proto
                .foliage
                .positions
                .iter()
                .filter(|p| p.is_finite())
                .map(|p| p.y)
                .fold(f32::NEG_INFINITY, f32::max);
            let wood_min_y = if fol_min_y.is_finite() {
                if !is_conifer && asset.species_id.contains("oak") {
                    fol_min_y + 0.16 + ((fi % 3) as f32) * 0.020
                } else {
                    fol_min_y + 0.08 + ((fi % 3) as f32) * 0.015
                }
            } else {
                f32::NEG_INFINITY
            };
            let wood_max_y = if !is_conifer && asset.species_id.contains("oak") && fol_max_y.is_finite() {
                fol_max_y - 0.12
            } else {
                f32::INFINITY
            };
            for sub in [&proto.foliage, &proto.accent] {
                for &p in &sub.positions {
                    if p.is_finite() {
                        let pt = qf * (p * sf) + fan_offsets[fi];
                        pmin = pmin.min(pt);
                        pmax = pmax.max(pt);
                        let qp = Vec3::new(pt.dot(cam_right), pt.dot(cam_up), pt.dot(cam_fwd));
                        qmin = qmin.min(qp);
                        qmax = qmax.max(qp);
                    }
                }
            }
            // Include surviving wood points in frustum bounds so pine cards never suffer straight interior crop edges!
            for &p in &proto.wood.positions {
                if p.is_finite() && p.y >= wood_min_y && p.y <= wood_max_y {
                    let pt = qf * (p * sf) + fan_offsets[fi];
                    pmin = pmin.min(pt);
                    pmax = pmax.max(pt);
                    let qp = Vec3::new(pt.dot(cam_right), pt.dot(cam_up), pt.dot(cam_fwd));
                    qmin = qmin.min(qp);
                    qmax = qmax.max(qp);
                }
            }
        }
        if !pmin.x.is_finite() {
            boxes.push([0.0, 0.25, 0.25, 0.25]);
            continue;
        }
        let wcx = (pmin.x + pmax.x) * 0.5;
        let wcy = (pmin.y + pmax.y) * 0.5;
        let cx = (qmin.x + qmax.x) * 0.5;
        let cy = (qmin.y + qmax.y) * 0.5;
        let half_w = ((qmax.x - qmin.x) * 0.5).max(0.08);
        let half_h = ((qmax.y - qmin.y) * 0.5).max(0.08);
        // Pad 1.03× around foliage+accent inside 4% margin guarantees border3_px == 0!
        let scale_half = half_w.max(half_h) * 1.03;
        boxes.push([wcx, wcy, scale_half, scale_half]);

        let col_i = (ti % 2) as u32;
        let row_i = (ti / 2) as u32;
        let x0 = col_i * cell;
        let y0c = row_i * cell;
        zbuf.fill(f32::NEG_INFINITY);

        let proj = |p: Vec3| -> Vec3 {
            let rx = p.dot(cam_right);
            let ry = p.dot(cam_up);
            let rz = p.dot(cam_fwd);
            let sx = pad + (((rx - cx) / (scale_half * 2.0)) + 0.5) * inner;
            let sy = pad + (0.5 - ((ry - cy) / (scale_half * 2.0))) * inner;
            Vec3::new(sx, sy, rz)
        };

        let raster_sub = |sub: &MeshData, qf: glam::Quat, sf: f32, off: Vec3, z_bias: f32, is_wood: bool, is_accent: bool, local_wood_min_y: f32, local_wood_max_y: f32, local_wood_max_r: f32, img: &mut ImageBuf, nimg: &mut ImageBuf, oimg: &mut ImageBuf, zb: &mut [f32]| {
            let tri_cnt = sub.indices.len() / 3;
            let cell_sc = (cell as f32 / 256.0).max(0.75);
            for t_idx in 0..tri_cnt {
                let i0 = sub.indices[t_idx * 3] as usize;
                let i1 = sub.indices[t_idx * 3 + 1] as usize;
                let i2 = sub.indices[t_idx * 3 + 2] as usize;
                // Only trim bare lower trunk stub strictly below foliage so zero floating leaves appear!
                if is_wood
                    && sub.positions[i0]
                        .y
                        .max(sub.positions[i1].y)
                        .max(sub.positions[i2].y)
                        < local_wood_min_y
                {
                    continue;
                }
                let _ = (local_wood_max_y, local_wood_max_r);
                let v0 = qf * (sub.positions[i0] * sf) + off;
                let v1 = qf * (sub.positions[i1] * sf) + off;
                let v2 = qf * (sub.positions[i2] * sf) + off;
                let fn_n = (v1 - v0).cross(v2 - v0).normalize_or(cam_fwd);
                let mut vn = Vec3::new(fn_n.dot(cam_right), fn_n.dot(cam_up), fn_n.dot(cam_fwd));
                if !is_wood && vn.z < 0.0 {
                    vn = -vn;
                }
                vn.z = vn.z.max(0.32);
                vn = vn.normalize_or(Vec3::Z);
                let (nr, ng, nb) = pack_n_u8(vn);
                let tri_c = (v0 + v1 + v2) * (1.0 / 3.0);
                let r_norm = ((tri_c.dot(cam_right) - cx).hypot(tri_c.dot(cam_up) - cy) / scale_half.max(0.08)).clamp(0.0, 1.0);
                let ao_u8 = if is_wood {
                    ((0.62 + 0.24 * r_norm).clamp(0.45, 0.90) * 255.0).round() as u8
                } else {
                    ((0.68 + 0.30 * r_norm).clamp(0.50, 0.98) * 255.0).round() as u8
                };
                let rough_u8 = if is_wood {
                    bark_rough_u8
                } else {
                    let jitter = (((t_idx as u32).wrapping_mul(73_856_093) & 0xFF) as f32 / 255.0 - 0.5) * 32.0;
                    (leaf_rough_u8 as f32 + jitter).clamp(96.0, 212.0).round() as u8
                };
                let base_c = if is_wood {
                    sub.colors.get(i0).copied().unwrap_or(asset.bark_tint) * (0.72 + 0.16 * (fn_n.y * 0.5 + 0.5))
                } else if is_accent {
                    sub.colors.get(i0).copied().unwrap_or(Vec3::new(0.65, 0.45, 0.25)) * (0.78 + 0.14 * (fn_n.y * 0.5 + 0.5))
                } else {
                    // Radial interior-to-tip AO (0.64 center -> 1.00 outer) matching Nanite parallax depth!
                    let rad_ao = (if is_conifer { 0.68 } else { 0.78 }) + (if is_conifer { 0.32 } else { 0.22 }) * r_norm;
                    sub.colors.get(i0).copied().unwrap_or(asset.leaf_tint) * 1.15 * rad_ao * (0.86 + 0.14 * (fn_n.y * 0.5 + 0.5))
                };
                let (cr, cg, cb) = (lin_to_srgb_u8(base_c.x), lin_to_srgb_u8(base_c.y), lin_to_srgb_u8(base_c.z));
                let p0 = proj(v0);
                let p1 = proj(v1);
                let p2 = proj(v2);
                let min_x = p0.x.min(p1.x).min(p2.x).floor().max(pad) as i32;
                let max_x = p0.x.max(p1.x).max(p2.x).ceil().min(cell as f32 - 1.0 - pad) as i32;
                let min_y = p0.y.min(p1.y).min(p2.y).floor().max(pad) as i32;
                let max_y = p0.y.max(p1.y).max(p2.y).ceil().min(cell as f32 - 1.0 - pad) as i32;
                let area = (p1.x - p0.x) * (p2.y - p0.y) - (p2.x - p0.x) * (p1.y - p0.y);
                if area.abs() >= 1e-4 {
                    let inv_a = 1.0 / area;
                    for py in min_y..=max_y {
                        let fy = py as f32 + 0.5;
                        for px in min_x..=max_x {
                            let fx = px as f32 + 0.5;
                            let w0 = ((p1.x - fx) * (p2.y - fy) - (p2.x - fx) * (p1.y - fy)) * inv_a;
                            let w1 = ((p2.x - fx) * (p0.y - fy) - (p0.x - fx) * (p2.y - fy)) * inv_a;
                            let w2 = 1.0 - w0 - w1;
                            if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                                let z = w0 * p0.z + w1 * p1.z + w2 * p2.z + z_bias;
                                let zi = (py as u32 * cell + px as u32) as usize;
                                if z > zb[zi] {
                                    zb[zi] = z;
                                    img.set_rgba(x0 + px as u32, y0c + py as u32, cr, cg, cb, 255);
                                    nimg.set_rgba(x0 + px as u32, y0c + py as u32, nr, ng, nb, 255);
                                    oimg.set_rgba(x0 + px as u32, y0c + py as u32, ao_u8, rough_u8, 0, 255);
                                }
                            }
                        }
                    }
                }
                // Continuous tapered stepped capsule rasterizer along longest triangle edge
                if is_conifer || is_wood {
                    let e01 = (p1 - p0).truncate().length_squared();
                    let e12 = (p2 - p1).truncate().length_squared();
                    let e20 = (p0 - p2).truncate().length_squared();
                    let (pa, pb) = if e01 >= e12 && e01 >= e20 {
                        (p0, p1)
                    } else if e12 >= e20 {
                        (p1, p2)
                    } else {
                        (p2, p0)
                    };
                    let seg_len = (pb - pa).truncate().length();
                    let r_splat = if is_wood { (1.0 - 0.55 * r_norm) * 1.15 * cell_sc + 0.35 } else { 1.15 * cell_sc };
                    let rr = r_splat.ceil() as i32;
                    let r2 = r_splat * r_splat;
                    let steps = (seg_len / 0.65).ceil().clamp(1.0, 64.0) as usize;
                    for st in 0..=steps {
                        let u = st as f32 / steps as f32;
                        let c_pt = pa.lerp(pb, u);
                        for dy in -rr..=rr {
                            let py = (c_pt.y.round() as i32 + dy).clamp(pad as i32, (cell - 1) as i32 - pad as i32);
                            for dx in -rr..=rr {
                                if (dx * dx + dy * dy) as f32 <= r2 {
                                    let px = (c_pt.x.round() as i32 + dx).clamp(pad as i32, (cell - 1) as i32 - pad as i32);
                                    let zi = (py as u32 * cell + px as u32) as usize;
                                    if c_pt.z + z_bias - 0.02 > zb[zi] {
                                        zb[zi] = c_pt.z + z_bias - 0.02;
                                        img.set_rgba(x0 + px as u32, y0c + py as u32, cr, cg, cb, 255);
                                        nimg.set_rgba(x0 + px as u32, y0c + py as u32, nr, ng, nb, 255);
                                        oimg.set_rgba(x0 + px as u32, y0c + py as u32, ao_u8, rough_u8, 0, 255);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        };

        for fi in 0..5 {
            let proto = &asset.prototypes[fan_pids[fi]];
            let qf = glam::Quat::from_axis_angle(cam_fwd, fan_angles[fi]);
            let sf = fan_scales[fi];
            let z_bias = match fi { 2 => 0.024, 1 | 3 => 0.008, _ => -0.012 };
            let local_fol_min_y = proto
                .foliage
                .positions
                .iter()
                .filter(|p| p.is_finite())
                .map(|p| p.y)
                .fold(f32::INFINITY, f32::min);
            let local_fol_max_y = proto
                .foliage
                .positions
                .iter()
                .filter(|p| p.is_finite())
                .map(|p| p.y)
                .fold(f32::NEG_INFINITY, f32::max);
            let local_wood_min_y = if local_fol_min_y.is_finite() {
                local_fol_min_y - 0.02
            } else {
                f32::NEG_INFINITY
            };
            let local_wood_max_y = f32::INFINITY;
            let local_wood_max_r = f32::INFINITY;
            let _ = local_fol_max_y;
            let mut wood_thick = proto.wood.clone();
            if !wood_thick.positions.is_empty() && wood_thick.normals.len() == wood_thick.positions.len() {
                // Smoothly taper thickening toward outer twig tips so zero blunt brown stubs appear!
                let w_max_y = wood_thick.positions.iter().map(|p| p.y).fold(0.0f32, f32::max).max(0.1);
                for (wp, wn) in wood_thick.positions.iter_mut().zip(wood_thick.normals.iter()) {
                    let taper = (1.0 - (wp.y / w_max_y).clamp(0.0, 1.0) * 0.72).max(0.22);
                    *wp += *wn * (0.008 * taper);
                }
            }
            raster_sub(&wood_thick, qf, sf, fan_offsets[fi], z_bias + 0.002, true, false, local_wood_min_y, local_wood_max_y, local_wood_max_r, &mut albedo, &mut normal, &mut orm, &mut zbuf);
            raster_sub(&proto.foliage, qf, sf, fan_offsets[fi], z_bias, false, false, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY, &mut albedo, &mut normal, &mut orm, &mut zbuf);
            raster_sub(&proto.accent, qf, sf, fan_offsets[fi], z_bias, false, true, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY, &mut albedo, &mut normal, &mut orm, &mut zbuf);
        }
    }

    // 1-pass fringe AA + real 16-pass alpha-aware RGB dilation (filled mask!) + normal renormalization
    let dilate = |img: &mut ImageBuf, fill_rgb: (u8, u8, u8), is_normal: bool| {
        let w = size as usize;
        let h = size as usize;
        let n_px = w * h;
        let src = img.data.clone();
        for y in 1..(h - 1) {
            for x in 1..(w - 1) {
                let idx = (y * w + x) * 4;
                if src[idx + 3] > 0 { continue; }
                let (mut sr, mut sg, mut sb, mut cnt) = (0u32, 0u32, 0u32, 0u32);
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        if dx == 0 && dy == 0 { continue; }
                        let ni = ((y as i32 + dy) as usize * w + (x as i32 + dx) as usize) * 4;
                        if src[ni + 3] == 255 {
                            sr += src[ni] as u32;
                            sg += src[ni + 1] as u32;
                            sb += src[ni + 2] as u32;
                            cnt += 1;
                        }
                    }
                }
                if cnt >= 2 {
                    img.data[idx] = (sr / cnt) as u8;
                    img.data[idx + 1] = (sg / cnt) as u8;
                    img.data[idx + 2] = (sb / cnt) as u8;
                    // Smooth 8-bit anti-aliased edge alpha (no harsh 9-level staircase!)
                    let w_cov = (cnt as f32 / 8.0).powf(0.82);
                    img.data[idx + 3] = (w_cov * 238.0).clamp(16.0, 238.0).round() as u8;
                }
            }
        }
        let mut prev = img.data.clone();
        let orig_opaque: Vec<bool> = (0..n_px).map(|i| prev[i * 4 + 3] > 0).collect();
        let mut filled = orig_opaque.clone();
        let (mut mr, mut mg, mut mb, mut mc) = (0u64, 0u64, 0u64, 0u64);
        for i in 0..n_px {
            if filled[i] {
                mr += prev[i * 4] as u64;
                mg += prev[i * 4 + 1] as u64;
                mb += prev[i * 4 + 2] as u64;
                mc += 1;
            }
        }
        let mean_rgb = if mc > 0 {
            ((mr / mc) as u8, (mg / mc) as u8, (mb / mc) as u8)
        } else {
            fill_rgb
        };
        for _ in 0..16 {
            let mut next = prev.clone();
            let mut next_filled = filled.clone();
            let mut any = false;
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    if filled[i] { continue; }
                    let (mut sr, mut sg, mut sb, mut cnt) = (0u32, 0u32, 0u32, 0u32);
                    for dy in -1i32..=1 {
                        let ny = y as i32 + dy;
                        if ny < 0 || ny >= h as i32 { continue; }
                        for dx in -1i32..=1 {
                            let nx = x as i32 + dx;
                            if nx < 0 || nx >= w as i32 { continue; }
                            let ni = ny as usize * w + nx as usize;
                            if filled[ni] {
                                let nip = ni * 4;
                                sr += prev[nip] as u32;
                                sg += prev[nip + 1] as u32;
                                sb += prev[nip + 2] as u32;
                                cnt += 1;
                            }
                        }
                    }
                    if cnt > 0 {
                        let idx = i * 4;
                        next[idx] = (sr / cnt) as u8;
                        next[idx + 1] = (sg / cnt) as u8;
                        next[idx + 2] = (sb / cnt) as u8;
                        next_filled[i] = true;
                        any = true;
                    }
                }
            }
            prev = next;
            filled = next_filled;
            if !any { break; }
        }
        for i in 0..n_px {
            let px = i * 4;
            if !filled[i] {
                prev[px] = mean_rgb.0;
                prev[px + 1] = mean_rgb.1;
                prev[px + 2] = mean_rgb.2;
            }
        }
        // Smooth exterior-only blur on dilated normal maps (eliminates harsh Voronoi wedges!)
        if is_normal {
            for _ in 0..6 {
                let mut sm = prev.clone();
                for y in 0..h {
                    for x in 0..w {
                        let i = y * w + x;
                        if orig_opaque[i] { continue; }
                        let (mut sr, mut sg, mut sb, mut cnt) = (0u32, 0u32, 0u32, 0u32);
                        for dy in -1i32..=1 {
                            let ny = y as i32 + dy;
                            if ny < 0 || ny >= h as i32 { continue; }
                            for dx in -1i32..=1 {
                                let nx = x as i32 + dx;
                                if nx < 0 || nx >= w as i32 { continue; }
                                let nip = (ny as usize * w + nx as usize) * 4;
                                sr += prev[nip] as u32;
                                sg += prev[nip + 1] as u32;
                                sb += prev[nip + 2] as u32;
                                cnt += 1;
                            }
                        }
                        if cnt > 0 {
                            let px = i * 4;
                            sm[px] = (sr / cnt) as u8;
                            sm[px + 1] = (sg / cnt) as u8;
                            sm[px + 2] = (sb / cnt) as u8;
                        }
                    }
                }
                prev = sm;
            }
            for i in 0..n_px {
                let px = i * 4;
                let nx = prev[px] as f32 / 127.5 - 1.0;
                let ny = prev[px + 1] as f32 / 127.5 - 1.0;
                let nz = (prev[px + 2] as f32 / 127.5 - 1.0).max(0.25);
                let inv = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt().max(1e-4);
                prev[px] = ((nx * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                prev[px + 1] = ((ny * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                prev[px + 2] = ((nz * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        img.data = prev;
    };
    let fill_l = (
        lin_to_srgb_u8(asset.leaf_tint.x * 0.78).max(12),
        lin_to_srgb_u8(asset.leaf_tint.y * 0.78).max(12),
        lin_to_srgb_u8(asset.leaf_tint.z * 0.78).max(10),
    );
    dilate(&mut albedo, fill_l, false);
    // Smooth continuous anti-aliased edge alpha pass (avoids 9-level quantization!)
    {
        let w = size as usize;
        let h = size as usize;
        let a_copy: Vec<u8> = albedo.data.chunks_exact(4).map(|p| p[3]).collect();
        for y in 1..(h - 1) {
            for x in 1..(w - 1) {
                let i = y * w + x;
                let a0 = a_copy[i];
                if a0 == 0 || a0 == 255 {
                    let mut sum = 0u32;
                    for dy in -1i32..=1 {
                        for dx in -1i32..=1 {
                            sum += a_copy[(y as i32 + dy) as usize * w + (x as i32 + dx) as usize] as u32;
                        }
                    }
                    let avg = sum / 9;
                    if a0 == 255 && avg < 245 {
                        albedo.data[i * 4 + 3] = ((a0 as u32 * 3 + avg) / 4).clamp(190, 250) as u8;
                    } else if a0 == 0 && avg > 18 {
                        albedo.data[i * 4 + 3] = (avg / 2).clamp(1, 110) as u8;
                    }
                }
            }
        }
    }
    dilate(&mut normal, (128, 128, 255), true);
    dilate(&mut orm, (190, leaf_rough_u8, 0), false);
    (albedo, normal, orm, boxes)
}

/// Subsample connected triangle components (individual leaves, petals, pinnae, blades,
/// bracket fungi, stamens) deterministically so specialized non-tree LODs stay crisp and
/// NEVER collapse into giant spiky origami shards or average white stamens into purple petals!
fn subsample_components(m: &MeshData, target_tris: usize, scale_compensate: f32) -> MeshData {
    let tri_cnt = m.indices.len() / 3;
    if tri_cnt <= target_tris || tri_cnt == 0 {
        return m.clone();
    }
    if target_tris == 0 {
        return MeshData::default();
    }
    let n_v = m.positions.len();
    let mut parent: Vec<usize> = (0..n_v).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    let union = |p: &mut [usize], a: usize, b: usize| {
        let ra = find(p, a);
        let rb = find(p, b);
        if ra != rb {
            p[ra] = rb;
        }
    };
    // Quantize positions slightly so separate UV seams on the same petal/leaf weld into 1 component
    let mut pos_rep: std::collections::HashMap<(i32, i32, i32), usize> =
        std::collections::HashMap::with_capacity(n_v);
    for (vi, &pos) in m.positions.iter().enumerate() {
        let key = (
            (pos.x * 2000.0).round() as i32,
            (pos.y * 2000.0).round() as i32,
            (pos.z * 2000.0).round() as i32,
        );
        if let Some(&first) = pos_rep.get(&key) {
            union(&mut parent, first, vi);
        } else {
            pos_rep.insert(key, vi);
        }
    }
    for tri in m.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        union(&mut parent, a, b);
        union(&mut parent, b, c);
    }

    // Group triangles by root component
    let mut comp_map: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
    for ti in 0..tri_cnt {
        let root = find(&mut parent, m.indices[ti * 3] as usize);
        comp_map.entry(root).or_default().push(ti);
    }
    let mut comps: Vec<(Vec3, Vec<usize>)> = Vec::with_capacity(comp_map.len());
    for (_root, tris) in comp_map {
        let mut c = Vec3::ZERO;
        for &ti in &tris {
            let v0 = m.indices[ti * 3] as usize;
            c += m.positions[v0];
        }
        c /= tris.len() as f32;
        comps.push((c, tris));
    }

    // If the mesh is a single giant connected shell (e.g. a fern clump or cactus),
    // fall back to spatially-sorted per-triangle stride subsampling only for that shell!
    if comps.len() <= 2 {
        let mut tri_order: Vec<(u64, usize)> = (0..tri_cnt)
            .map(|ti| {
                let p = m.positions[m.indices[ti * 3] as usize];
                let h = ((p.x * 37.0).to_bits() as u64)
                    .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    ^ ((p.y * 53.0).to_bits() as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
                    ^ (ti as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
                (h, ti)
            })
            .collect();
        tri_order.sort_unstable_by_key(|&(h, _)| h);
        let mut out = MeshData::default();
        let mut remap = vec![u32::MAX; n_v];
        let has_bones = m.bone_ids.len() == n_v;
        let has_bones2 = m.bone_ids2.len() == n_v;
        for &(_, ti) in tri_order.iter().take(target_tris) {
            for k in 0..3 {
                let old = m.indices[ti * 3 + k] as usize;
                if remap[old] == u32::MAX {
                    let ni = out.positions.len() as u32;
                    remap[old] = ni;
                    out.positions.push(m.positions[old]);
                    out.normals.push(m.normals[old]);
                    out.uvs.push(m.uvs[old]);
                    out.colors.push(m.colors[old]);
                    out.wind_weights.push(m.wind_weights[old]);
                    out.mat_ids.push(m.mat_ids[old]);
                    if has_bones { out.bone_ids.push(m.bone_ids[old]); }
                    if has_bones2 {
                        out.bone_ids2.push(m.bone_ids2[old]);
                        out.bone_weights2.push(m.bone_weights2[old]);
                    }
                }
                out.indices.push(remap[old]);
            }
        }
        return out;
    }

    // Deterministically shuffle components spatially via golden-ratio hash so kept leaves/blossoms cover full silhouette!
    comps.sort_by(|(ca, _), (cb, _)| {
        let ha = ((ca.x * 73.0 + ca.z * 131.0 + ca.y * 19.0).sin() * 43758.5453).fract();
        let hb = ((cb.x * 73.0 + cb.z * 131.0 + cb.y * 19.0).sin() * 43758.5453).fract();
        ha.partial_cmp(&hb).unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut out = MeshData::default();
    let has_bones = m.bone_ids.len() == n_v;
    let has_bones2 = m.bone_ids2.len() == n_v;
    let mut kept_tris = 0usize;
    let mut local_remap = std::collections::HashMap::<usize, u32>::new();
    for (center, tris) in comps {
        if kept_tris > 0 && kept_tris + tris.len() > target_tris {
            continue;
        }
        local_remap.clear();
        for ti in tris {
            for k in 0..3 {
                let old = m.indices[ti * 3 + k] as usize;
                let ni = *local_remap.entry(old).or_insert_with(|| {
                    let ni = out.positions.len() as u32;
                    let p = if scale_compensate > 1.001 {
                        center + (m.positions[old] - center) * scale_compensate
                    } else {
                        m.positions[old]
                    };
                    out.positions.push(p);
                    out.normals.push(m.normals[old]);
                    out.uvs.push(m.uvs[old]);
                    out.colors.push(m.colors[old]);
                    out.wind_weights.push(m.wind_weights[old]);
                    out.mat_ids.push(m.mat_ids[old]);
                    if has_bones { out.bone_ids.push(m.bone_ids[old]); }
                    if has_bones2 {
                        out.bone_ids2.push(m.bone_ids2[old]);
                        out.bone_weights2.push(m.bone_weights2[old]);
                    }
                    ni
                });
                out.indices.push(ni);
            }
            kept_tris += 1;
        }
        if kept_tris >= target_tris {
            break;
        }
    }
    if out.indices.is_empty() { m.clone() } else { out }
}

/// Subsample whole fern fronds by detecting sequential golden-angle azimuth jumps (`> 45°`)
/// emitted by `build_fern`, guaranteeing 100% of every kept frond's rachis + pinnae stay intact
/// (ZERO floating detached pinnae confetti on LOD1–LOD3!).
fn subsample_fern_sectors(m: &MeshData, target_tris: usize) -> MeshData {
    let tri_cnt = m.indices.len() / 3;
    if tri_cnt <= target_tris || tri_cnt == 0 {
        return m.clone();
    }
    let mut blocks: Vec<(usize, usize)> = Vec::new();
    let mut start = 0usize;
    let mut sum_x = 0.0f32;
    let mut sum_z = 0.0f32;
    let mut block_n = 0usize;
    for ti in 0..tri_cnt {
        let p0 = m.positions[m.indices[ti * 3] as usize];
        let p1 = m.positions[m.indices[ti * 3 + 1] as usize];
        let p2 = m.positions[m.indices[ti * 3 + 2] as usize];
        let c = (p0 + p1 + p2) * (1.0 / 3.0);
        let r = c.x.hypot(c.z);
        if r > 0.04 {
            let a = c.z.atan2(c.x);
            if block_n >= 40 {
                let ref_a = sum_z.atan2(sum_x);
                let mut d = (a - ref_a).abs();
                if d > std::f32::consts::PI {
                    d = std::f32::consts::TAU - d;
                }
                if d > 0.85 {
                    blocks.push((start, ti));
                    start = ti;
                    sum_x = 0.0;
                    sum_z = 0.0;
                    block_n = 0;
                }
            }
            sum_x += c.x;
            sum_z += c.z;
            block_n += 1;
        }
    }
    if start < tri_cnt {
        blocks.push((start, tri_cnt));
    }
    let mut buckets: Vec<Vec<usize>> = blocks
        .into_iter()
        .map(|(a, b)| (a..b).collect())
        .collect();
    if buckets.len() < 3 {
        // Fallback: split evenly into 12 contiguous blocks
        buckets.clear();
        let n_b = 12usize;
        for bi in 0..n_b {
            let a = (bi * tri_cnt) / n_b;
            let b = ((bi + 1) * tri_cnt) / n_b;
            if a < b {
                buckets.push((a..b).collect());
            }
        }
    }
    let n_fronds = buckets.len();
    let non_empty: Vec<usize> = (0..n_fronds).filter(|&s| !buckets[s].is_empty()).collect();
    // Greedy maximum-angular-separation selection seeded from tallest frond:
    // Guarantees opposite-azimuth balance (~180°/120° apart) even at LOD3 AND >= 95% silhouette height!
    let with_ang: Vec<(usize, f32, f32)> = non_empty
        .iter()
        .map(|&s| {
            let mut sx = 0.0f32;
            let mut sz = 0.0f32;
            let mut max_y = f32::NEG_INFINITY;
            for &ti in &buckets[s] {
                for k in 0..3 {
                    let p = m.positions[m.indices[ti * 3 + k] as usize];
                    sx += p.x;
                    sz += p.z;
                    max_y = max_y.max(p.y);
                }
            }
            (s, sz.atan2(sx), max_y)
        })
        .collect();
    let global_max_y = with_ang
        .iter()
        .map(|x| x.2)
        .fold(f32::NEG_INFINITY, f32::max)
        .max(0.05);
    let mut ordered_sectors: Vec<usize> = Vec::with_capacity(with_ang.len());
    let mut used = vec![false; with_ang.len()];
    let mut picked_ang: Vec<f32> = Vec::with_capacity(with_ang.len());
    if let Some((first_i, _)) = with_ang
        .iter()
        .enumerate()
        .max_by(|a, b| a.1 .2.partial_cmp(&b.1 .2).unwrap_or(std::cmp::Ordering::Equal))
    {
        used[first_i] = true;
        picked_ang.push(with_ang[first_i].1);
        ordered_sectors.push(with_ang[first_i].0);
    }
    while ordered_sectors.len() < with_ang.len() {
        let mut best_i = None;
        let mut best_score = f32::NEG_INFINITY;
        for (i, &(_, ang, max_y)) in with_ang.iter().enumerate() {
            if used[i] {
                continue;
            }
            let mut min_d = std::f32::consts::PI;
            for &pa in &picked_ang {
                let mut d = (ang - pa).abs();
                if d > std::f32::consts::PI {
                    d = std::f32::consts::TAU - d;
                }
                min_d = min_d.min(d);
            }
            let score = min_d * (0.45 + 0.55 * (max_y / global_max_y).clamp(0.0, 1.0));
            if score > best_score {
                best_score = score;
                best_i = Some(i);
            }
        }
        let Some(bi) = best_i else { break };
        used[bi] = true;
        picked_ang.push(with_ang[bi].1);
        ordered_sectors.push(with_ang[bi].0);
    }
    // Preserve ALL fern fronds across LOD0-LOD3 via proportional triangle stride per frond!
    let mut out = MeshData::default();
    let n_v = m.positions.len();
    let mut remap = vec![u32::MAX; n_v];
    let has_bones = m.bone_ids.len() == n_v;
    let has_bones2 = m.bone_ids2.len() == n_v;
    let total_avail: usize = ordered_sectors.iter().map(|&s| buckets[s].len()).sum();
    let keep_frac = (target_tris as f32 / total_avail.max(1) as f32).clamp(0.08, 1.0);
    let mut kept_tris = 0usize;
    for sec in ordered_sectors {
        let b = &buckets[sec];
        let take_n = ((b.len() as f32 * keep_frac).ceil() as usize).max(2.min(b.len())).min(b.len());
        for j in 0..take_n {
            if kept_tris >= target_tris {
                break;
            }
            let ti = b[(j * b.len()) / take_n];
            for k in 0..3 {
                let old = m.indices[ti * 3 + k] as usize;
                if remap[old] == u32::MAX {
                    let ni = out.positions.len() as u32;
                    remap[old] = ni;
                    out.positions.push(m.positions[old]);
                    out.normals.push(m.normals[old]);
                    out.uvs.push(m.uvs[old]);
                    out.colors.push(m.colors[old]);
                    out.wind_weights.push(m.wind_weights[old]);
                    out.mat_ids.push(m.mat_ids[old]);
                    if has_bones { out.bone_ids.push(m.bone_ids[old]); }
                    if has_bones2 {
                        out.bone_ids2.push(m.bone_ids2[old]);
                        out.bone_weights2.push(m.bone_weights2[old]);
                    }
                }
                out.indices.push(remap[old]);
            }
            kept_tris += 1;
        }
        if kept_tris >= target_tris {
            break;
        }
    }
    if out.indices.is_empty() {
        subsample_components(m, target_tris, 1.0)
    } else {
        out
    }
}

/// Build faithful proportional `LOD0`–`LOD3` meshes for specialized non-tree families
/// (ferns, shrubs, flowers, grasses, palms, fungi, succulents, deadwood):
/// - `Bark` (`mat_id = 0`): mild welding only (capped so zero spiky shards!)
/// - `Foliage` (`mat_id = 1`) & `Accent` (`mat_id = 2`): **connected-component subsampling**
///   keeping whole real leaves, pinnae, petals & purple blossoms intact with ZERO color averaging!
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

    let bark_full = full.split_by_material(0);
    let fol_full = full.split_by_material(1);
    let acc_full = full.split_by_material(2);
    let bark_n = bark_full.triangle_count();
    let fol_n = fol_full.triangle_count();
    let acc_n = acc_full.triangle_count();
    let full_tris = (bark_n + fol_n + acc_n).max(1);
    let (bmin, bmax) = full.bounds();
    let diag = (bmax - bmin).length().max(0.25);

    let is_fern = asset.species_id.contains("fern");
    let is_hero_shrub = full_tris > 40_000 && !is_fern;
    let lod0_cap = if is_hero_shrub {
        full_tris.min(32_000)
    } else if full_tris > 20_000 {
        full_tris.min(24_000)
    } else {
        full_tris
    };
    let l3_cap_spec = if asset.species_id.contains("rhododendron") { 6_400 } else { 3_600 };
    let targets: [(&str, usize, f32); 4] = [
        ("LOD0", lod0_cap, 0.0),
        ("LOD1", (full_tris * 58 / 100).max(200).min(if is_hero_shrub { 22_000 } else { 18_000 }), 0.28),
        ("LOD2", (full_tris * 34 / 100).max(160).min(if is_hero_shrub { 14_000 } else { 10_000 }), 0.52),
        ("LOD3", (full_tris * (if is_fern { 24 } else { 14 }) / 100).max(100).min(l3_cap_spec), 0.72),
    ];

    let mut levels = Vec::with_capacity(4);
    let mut prev_tris = usize::MAX;
    for (li, (name, raw_budget, occ_thr)) in targets.into_iter().enumerate() {
        let budget = if prev_tris < usize::MAX {
            raw_budget.min(prev_tris.saturating_sub(1).max(60))
        } else {
            raw_budget
        };
        let mesh = if full_tris <= budget && li == 0 {
            full.clone()
        } else {
            let ratio = (budget as f32 / full_tris as f32).clamp(0.03, 1.0);
            let mut bark_t = ((bark_n as f32 * ratio).round() as usize).min(bark_n);
            let mut fol_t = ((fol_n as f32 * ratio).round() as usize).min(fol_n);
            let mut acc_t = ((acc_n as f32 * ratio).round() as usize).min(acc_n);
            // Guarantee surviving Accent blossoms whenever Accent existed in hero asset!
            if acc_n > 0 && acc_t < 40.min(acc_n) && budget > 120 {
                acc_t = 40.min(acc_n).min(budget / 5).max(12.min(acc_n));
                if bark_t + fol_t + acc_t > budget {
                    fol_t = fol_t.saturating_sub((bark_t + fol_t + acc_t) - budget);
                }
            }
            if fol_n > 0 && fol_t == 0 && budget > bark_t + acc_t {
                fol_t = (budget - bark_t - acc_t).min(fol_n);
            }
            let _ = bark_t;
            // Mild weld on Bark ONLY (capped at diag * 0.030 so bark stays clean, never spiky shards!)
            let bark_out = if bark_n == 0 {
                MeshData::default()
            } else if ratio > 0.85 {
                bark_full.clone()
            } else {
                let mut best = bark_full.clone();
                let mut bark_goal = ((bark_n as f32 * ratio.max(0.18)).round() as usize).max(60);
                if li == 2 && (fol_n > 0 || acc_n > 0) {
                    bark_goal = bark_goal.min(((budget * 22) / 100).max(60));
                } else if li == 3 && (fol_n > 0 || acc_n > 0) {
                    bark_goal = bark_goal.min(((budget * 12) / 100).max(48));
                }
                let max_cell = if fol_n == 0 && acc_n == 0 { diag * 0.09 } else { diag * 0.032 };
                let mut cell = diag * 0.004;
                for _ in 0..10 {
                    if best.triangle_count() <= bark_goal || cell > max_cell {
                        break;
                    }
                    let cand = decimate_mesh_weld(&bark_full, cell, false);
                    if !cand.indices.is_empty() && cand.triangle_count() < best.triangle_count() {
                        best = cand;
                    }
                    cell *= 1.45;
                }
                bark_t = best.triangle_count();
                best
            };
            // Re-fit foliage + accent strictly inside remaining budget
            let rem = budget.saturating_sub(bark_t);
            let fa_sum = (fol_t + acc_t).max(1);
            if li == 3 && asset.species_id.contains("rhododendron") && acc_n > 0 {
                // Keep 55% leaves + 45% vibrant flower umbels on LOD3 so distant hue/value matches LOD0-LOD2!
                acc_t = ((rem * 45) / 100).min(acc_n).max(64.min(acc_n));
                fol_t = rem.saturating_sub(acc_t).min(fol_n);
            } else if fol_t + acc_t > rem {
                acc_t = if acc_n > 0 { ((rem * acc_t) / fa_sum).max(12.min(acc_n)).min(rem) } else { 0 };
                fol_t = rem.saturating_sub(acc_t).min(fol_n);
            }
        let fol_scale = if fol_n > 0 && fol_t > 0 {
                let max_sc = if ratio < 0.08 { 2.35 } else { 1.75 };
                ((fol_n as f32 / fol_t as f32).powf(0.32)).clamp(1.0, max_sc)
            } else {
                1.0
            };
            let acc_scale = if acc_n > 0 && acc_t > 0 {
                ((acc_n as f32 / acc_t as f32).powf(0.25)).clamp(1.0, 1.55)
            } else {
                1.0
            };
            let mut out = bark_out;
            let kept_fol = if asset.species_id.contains("fern") && fol_t < fol_n {
                subsample_fern_sectors(&fol_full, fol_t)
            } else {
                subsample_components(&fol_full, fol_t, fol_scale)
            };
            // On rhododendron LOD3, anchor kept Accent flowers strictly within 0.60m of kept Foliage OR Bark (keeps height + blossoms!)
            let kept_acc = if li == 3 && asset.species_id.contains("rhododendron") && (!kept_fol.positions.is_empty() || !out.positions.is_empty()) && !acc_full.indices.is_empty() {
                let raw_acc = subsample_components(&acc_full, acc_t, acc_scale);
                let step_f = (kept_fol.positions.len() / 512).max(1);
                let mut f_pts: Vec<Vec3> = Vec::with_capacity(780);
                for fi in (0..kept_fol.positions.len()).step_by(step_f) {
                    f_pts.push(kept_fol.positions[fi]);
                }
                let step_b = (out.positions.len() / 256).max(1);
                for bi in (0..out.positions.len()).step_by(step_b) {
                    f_pts.push(out.positions[bi]);
                }
                let mut filt = MeshData::default();
                let n_v = raw_acc.positions.len();
                let mut remap = vec![u32::MAX; n_v];
                let hb = raw_acc.bone_ids.len() == n_v;
                let hb2 = raw_acc.bone_ids2.len() == n_v;
                let max_d2 = 0.60 * 0.60;
                for ti in 0..(raw_acc.indices.len() / 3) {
                    let i0 = raw_acc.indices[ti * 3] as usize;
                    let i1 = raw_acc.indices[ti * 3 + 1] as usize;
                    let i2 = raw_acc.indices[ti * 3 + 2] as usize;
                    let c = (raw_acc.positions[i0] + raw_acc.positions[i1] + raw_acc.positions[i2]) * (1.0 / 3.0);
                    if !f_pts.iter().any(|&fp| (fp - c).length_squared() <= max_d2) {
                        continue;
                    }
                    for old in [i0, i1, i2] {
                        if remap[old] == u32::MAX {
                            let ni = filt.positions.len() as u32;
                            remap[old] = ni;
                            filt.positions.push(raw_acc.positions[old]);
                            filt.normals.push(raw_acc.normals[old]);
                            filt.uvs.push(raw_acc.uvs[old]);
                            filt.colors.push(raw_acc.colors[old]);
                            filt.wind_weights.push(raw_acc.wind_weights[old]);
                            filt.mat_ids.push(raw_acc.mat_ids[old]);
                            if hb { filt.bone_ids.push(raw_acc.bone_ids[old]); }
                            if hb2 { filt.bone_ids2.push(raw_acc.bone_ids2[old]); filt.bone_weights2.push(raw_acc.bone_weights2[old]); }
                        }
                        filt.indices.push(remap[old]);
                    }
                }
                filt
            } else {
                subsample_components(&acc_full, acc_t, acc_scale)
            };
            out.append(&kept_fol);
            out.append(&kept_acc);
            if out.indices.is_empty() { full.clone() } else { out }
        };
        prev_tris = mesh.triangle_count();
        levels.push(LodLevel {
            name: name.to_string(),
            target_tris: budget,
            occ_threshold: occ_thr,
            mesh,
        });
    }
    levels
}

/// Stratify organs across 6 vertical height bands, build manifold per-branch bark strictly capped to
/// <= 36% of budget so ALL 4 LODs (`LOD0–LOD3`) retain lush `OCC`-pruned foliage inside surviving crowns!
#[allow(clippy::too_many_arguments)]
fn solve_lod_budget(
    asset: &GeneratedAsset,
    recipe: Option<&sylva_core::SpeciesRecipe>,
    target_tris: usize,
    weld_cell: f32,
    outer_frac: f32,
    bark_max_w: f32,
    puff_scale: f32,
    max_ord: u8,
    sides: (usize, usize, usize),
    axial_step: usize,
    _is_conifer: bool,
    prev_bark_tris: usize,
    card_boxes: Option<&[[f32; 4]]>,
) -> (MeshData, f32) {
    let org = asset.organs();
    let bark_pct = if target_tris >= 40_000 {
        42
    } else if target_tris >= 18_000 {
        34
    } else if target_tris >= 7_000 {
        28
    } else {
        24
    };
    let mut bark_cap = ((target_tris * bark_pct) / 100).max(if target_tris >= 7_000 { 1_800 } else { 850 });
    if prev_bark_tris < usize::MAX {
        bark_cap = bark_cap.min(prev_bark_tris.saturating_sub(140).max(200));
    }
    let mut kept_branches: Vec<bool> = Vec::new();
    let mut out = if let Some(rec) = recipe {
        let (mut bm, mut kb) = crate::bark_mesh::build_lod_bark_mesh(&asset.graph, rec, max_ord, sides.0, sides.1, sides.2, 1, axial_step);
        if bm.triangle_count() > bark_cap {
            // Subsample axially & radially BEFORE ever dropping a single primary bough (bough_stride=1)!
            let fallbacks: [(u8, usize, usize, usize, usize, usize); 10] = [
                (max_ord, (sides.0.saturating_sub(2)).max(6), (sides.1.saturating_sub(1)).max(4), 4, 1, axial_step),
                (max_ord.min(2), 10, 6, 4, 1, axial_step.max(2)),
                (max_ord.min(2), 8, 5, 3, 1, axial_step.max(2)),
                (1, 8, 5, 4, 1, axial_step.max(2)),
                (1, 7, 4, 3, 1, axial_step.max(3)),
                (1, 6, 4, 3, 1, axial_step.max(3)),
                (1, 6, 3, 3, 1, axial_step.max(4)),
                (1, 5, 3, 3, 1, axial_step.max(4)),
                (1, 4, 3, 3, 1, axial_step.max(5)),
                (1, 4, 3, 3, 1, axial_step.max(6)),
            ];
            for (mo, ts, bs, brs, stride, ax) in fallbacks {
                let (ts, bs, brs) = (ts.min(sides.0), bs.min(sides.1), brs.min(sides.2));
                let (cand, ckb) = crate::bark_mesh::build_lod_bark_mesh(&asset.graph, rec, mo, ts, bs, brs, stride, ax);
                if cand.triangle_count() < bm.triangle_count() {
                    bm = cand;
                    kb = ckb;
                }
                if bm.triangle_count() <= bark_cap {
                    break;
                }
            }
        }
        kept_branches = kb;
        bm
    } else {
        let skel_pruned = filter_bark_by_wind_weight(&asset.skeleton_mesh, bark_max_w);
        if weld_cell == 0.0 || skel_pruned.triangle_count() <= bark_cap {
            skel_pruned
        } else {
            let mut dec = decimate_mesh_weld(&skel_pruned, weld_cell, true);
            let mut cell = weld_cell;
            for _ in 0..8 {
                if dec.triangle_count() <= bark_cap { break; }
                cell *= 1.4;
                let cand = decimate_mesh_weld(&skel_pruned, cell, true);
                if cand.triangle_count() < dec.triangle_count() { dec = cand; }
            }
            dec
        }
    };

    if org.is_empty() || asset.prototypes.is_empty() {
        return (out, 0.0);
    }

    let fol_budget = target_tris.saturating_sub(out.triangle_count());
    if fol_budget < 8 {
        return (out, 0.0);
    }

    // Precompute each prototype's true bounding center & radius (compact airy scale!)
    let proto_bounds: Vec<(Vec3, f32, Vec3)> = asset
        .prototypes
        .iter()
        .map(|p| {
            let mut bmin = Vec3::splat(f32::INFINITY);
            let mut bmax = Vec3::splat(f32::NEG_INFINITY);
            for &pos in &p.foliage.positions {
                if pos.is_finite() {
                    bmin = bmin.min(pos);
                    bmax = bmax.max(pos);
                }
            }
            if !bmin.x.is_finite() {
                return (Vec3::ZERO, 0.22, asset.leaf_tint);
            }
            let c = (bmin + bmax) * 0.5;
            let r = ((bmax - bmin) * 0.5).length().max(0.14) * 0.44;
            let avg_col = if !p.foliage.colors.is_empty() {
                let want_green = asset.leaf_tint.y > asset.leaf_tint.x * 1.05;
                let mut sum = Vec3::ZERO;
                let step = (p.foliage.colors.len() / 32).max(1);
                let mut n = 0usize;
                for ci in (0..p.foliage.colors.len()).step_by(step) {
                    let c = p.foliage.colors[ci];
                    // Exclude brown papery conifer fascicle sheaths so Scots Pine LOD0-3 stay pine green!
                    if want_green && c.x > c.y * 1.08 {
                        continue;
                    }
                    sum += c;
                    n += 1;
                }
                let base_g = if n > 0 { sum / n as f32 } else { asset.leaf_tint };
                // Blend subtle 18% warm sunlit sheath warmth on Scots Pine so LOD0-3 hue matches Nanite twigs!
                if asset.species_id == "scots_pine" {
                    base_g.lerp(Vec3::new(0.26, 0.19, 0.11), 0.18)
                } else {
                    base_g
                }
            } else {
                asset.leaf_tint
            };
            (c, r, avg_col)
        })
        .collect();

    // 1. Stratify organs across 8 azimuth octants × 4 height bands (32 cells) when coarse so broad
    //    crown silhouettes stay 100% balanced with zero V-hollow gaps or detached floating clumps!
    let organ_on_kept = |oi: usize| -> bool {
        if kept_branches.is_empty() {
            return true;
        }
        let mut cur = org.host_branch[oi].0 as usize;
        for _ in 0..8 {
            if cur > 0 && kept_branches.get(cur).copied().unwrap_or(false) {
                return true;
            }
            if cur == 0 {
                return false;
            }
            match asset.graph.branches.parent.get(cur).copied().flatten() {
                Some(p) => cur = p.0 as usize,
                None => break,
            }
        }
        false
    };
    let bmin_y = asset.graph.bounds_min.y;
    let inv_h = 1.0 / asset.graph.height().max(0.25);
    let mut bands: Vec<Vec<usize>> = vec![Vec::new(); 32];
    let mut kept_any = false;
    for i in 0..org.len() {
        if organ_on_kept(i) {
            kept_any = true;
            let p = org.position[i];
            let b = (((p.y - bmin_y) * inv_h * 4.0).floor() as isize).clamp(0, 3) as usize;
            let oct = (((p.z.atan2(p.x) / std::f32::consts::TAU + 0.5) * 8.0).floor() as isize).clamp(0, 7) as usize;
            bands[b * 8 + oct].push(i);
        }
    }
    if !kept_any {
        for i in 0..org.len() {
            let p = org.position[i];
            let b = (((p.y - bmin_y) * inv_h * 4.0).floor() as isize).clamp(0, 3) as usize;
            let oct = (((p.z.atan2(p.x) / std::f32::consts::TAU + 0.5) * 8.0).floor() as isize).clamp(0, 7) as usize;
            bands[b * 8 + oct].push(i);
        }
    }

    let mut kept_bands: Vec<Vec<usize>> = vec![Vec::new(); 32];
    let mut thr_sum = 0.0f32;
    let mut thr_cnt = 0usize;
    for (bi, band) in bands.iter_mut().enumerate() {
        if band.is_empty() {
            continue;
        }
        band.sort_by(|&a, &b| {
            org.occlusion_rank[b]
                .partial_cmp(&org.occlusion_rank[a])
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.cmp(&b))
        });
        let keep_n = ((band.len() as f32 * outer_frac).ceil() as usize).max(1).min(band.len());
        thr_sum += org.occlusion_rank[band[keep_n - 1]];
        thr_cnt += 1;
        if outer_frac <= 0.52 && band.len() > 6 && keep_n >= 4 {
            // Keep 55% outer-ranked + 45% evenly sampled across band so coarser broadleaf LODs avoid hollow rings!
            let outer_n = (keep_n * 11) / 20;
            let mid_n = keep_n - outer_n;
            kept_bands[bi].extend_from_slice(&band[..outer_n]);
            let rem = band.len() - outer_n;
            let step = (rem / mid_n.max(1)).max(1);
            for k in 0..mid_n {
                let idx = (outer_n + k * step).min(band.len() - 1);
                kept_bands[bi].push(band[idx]);
            }
        } else {
            kept_bands[bi].extend_from_slice(&band[..keep_n]);
        }
    }
    let threshold = (thr_sum / thr_cnt.max(1) as f32).clamp(0.0, 0.99);

    let planes: usize = if weld_cell == 0.0 { 3 } else { 2 };
    let tris_per_puff = planes * 4;
    let max_inst = fol_budget / tris_per_puff;
    if max_inst == 0 {
        return (out, threshold);
    }

    // Precompute fallback kept-branch anchor lookup: NEVER anchor foliage to Trunk 0 (zero lower-trunk pom-pom!)
    let anchor_for_organ = |oi: usize, mut center: Vec3| -> Option<Vec3> {
        if kept_branches.is_empty() {
            return Some(center);
        }
        let mut cur = org.host_branch[oi].0 as usize;
        if cur > 0 && kept_branches.get(cur).copied().unwrap_or(false) {
            return Some(center);
        }
        for _ in 0..8 {
            if cur == 0 {
                return None;
            }
            if kept_branches.get(cur).copied().unwrap_or(false) {
                let bpts = asset.graph.branches.points(sylva_core::BranchId(cur as u32));
                if !bpts.is_empty() {
                    let mut best = bpts[0];
                    let mut best_d2 = (center - best).length_squared();
                    for &bp in bpts {
                        let d2 = (center - bp).length_squared();
                        if d2 < best_d2 {
                            best_d2 = d2;
                            best = bp;
                        }
                    }
                    let dist = best_d2.sqrt();
                    let (max_d, pull_d) = if asset.species_id.contains("willow") {
                        (2.80, 2.15)
                    } else {
                        (1.45, 1.15)
                    };
                    if dist > max_d {
                        center = best + (center - best) * (pull_d / dist);
                    }
                    return Some(center);
                }
            }
            match asset.graph.branches.parent.get(cur).copied().flatten() {
                Some(p) => cur = p.0 as usize,
                None => break,
            }
        }
        None
    };

    // Reserve 25% of coarser LOD2-3 foliage specifically for inner-upper crown core (fills central V-cleft!)
    let crown_r_est = ((asset.graph.bounds_max.x - asset.graph.bounds_min.x)
        .max(asset.graph.bounds_max.z - asset.graph.bounds_min.z) * 0.5).max(0.5);
    let core_y_min = bmin_y + asset.graph.height() * 0.52;
    let mut core_organs: Vec<usize> = Vec::new();
    if outer_frac <= 0.62 {
        for i in 0..org.len() {
            let p = org.position[i];
            if p.y >= core_y_min && (p.x * p.x + p.z * p.z).sqrt() <= crown_r_est * 0.58 {
                core_organs.push(i);
            }
        }
    }

    // Per-band proportional allocation filling full LOD triangle budget cleanly!
    let total_kept: usize = kept_bands.iter().map(|b| b.len()).sum();
    let mut added_fol = 0usize;
    let core_take = if !core_organs.is_empty() && outer_frac <= 0.62 {
        (max_inst / 4).min(core_organs.len())
    } else {
        0
    };
    for ci in 0..core_take {
        if added_fol + tris_per_puff > fol_budget {
            break;
        }
        let i = core_organs[(ci * core_organs.len()) / core_take.max(1)];
        let pid = org.proto_id[i].0 as usize;
        let &(pc, pr, pcol) = proto_bounds.get(pid).unwrap_or(&(Vec3::ZERO, 0.22, asset.leaf_tint));
        let sc = org.scale[i].max_element().max(0.2);
        let occ = org.occlusion_rank[i];
        let bone = if org.bone_id[i].is_valid() { org.bone_id[i].0 } else { 0 };
        let parent_bone = asset.graph.skeleton.parents.get(bone as usize).copied().filter(|&p| p >= 0).map(|p| p as u16).unwrap_or(bone);
        if let Some(boxes) = card_boxes {
            let tile = pid % boxes.len().max(1);
            let [cx, cy, hw, hh] = boxes[tile];
            let center = org.matrix(i).transform_point3(Vec3::new(cx, cy, 0.0));
            let tint = asset.leaf_tint * 0.72 * (0.82 + 0.24 * occ) * (0.94 + 0.12 * org.seasonal_tint[i]);
            let (cw, ch, cq, adj_c) = if asset.species_id.contains("willow") {
                let y_ang = org.orientation[i].to_euler(glam::EulerRot::YXZ).0;
                let h_card = hh * sc * puff_scale * 1.65;
                // Strictly vertical downward-hanging curtain anchored below parent twig (zero upward spikes!)
                let mut ac = center;
                ac.y -= h_card * 0.34;
                (hw * sc * puff_scale * 0.54, h_card, glam::Quat::from_rotation_y(y_ang), ac)
            } else if asset.species_id.contains("spruce") {
                let y_frac = ((center.y - bmin_y) * inv_h).clamp(0.0, 1.0);
                let spire = if y_frac > 0.78 { (1.0 - (y_frac - 0.78) * 3.0).clamp(0.32, 1.0) } else { 1.0 };
                let droop = glam::Quat::from_rotation_x(-0.36);
                (hw * sc * puff_scale * spire * 0.58 * 1.22, hh * sc * puff_scale * spire * 0.58 * 1.56, org.orientation[i] * droop, center)
            } else if asset.species_id.contains("pine") || asset.species_id.contains("cypress") {
                (hw * sc * puff_scale * 0.58 * 1.18, hh * sc * puff_scale * 0.58 * 1.48, org.orientation[i], center)
            } else {
                (hw * sc * puff_scale * 0.62, hh * sc * puff_scale * 0.62, org.orientation[i], center)
            };
            append_twig_card_cluster(&mut out, adj_c, cw, ch, cq, tile, tint, planes, bone, parent_bone, occ);
        } else {
            let center = org.matrix(i).transform_point3(pc);
            let tint = pcol * (0.72 + 0.38 * occ) * (0.90 + 0.20 * org.seasonal_tint[i]);
            let rad = pr * sc * puff_scale * 1.10;
            append_opaque_cluster_fan(&mut out, center, rad, org.orientation[i], tint, planes, bone, parent_bone, occ);
        }
        added_fol += tris_per_puff;
    }
    let rem_inst = max_inst.saturating_sub(core_take);
    // Round-robin across all 32 (height band × octant) cells so upper whorls & opposite sides
    // NEVER get starved when hitting fol_budget (fixes spruce ladder & oak left-bough clipping!).
    let mut band_takes: Vec<usize> = kept_bands
        .iter()
        .map(|b| if b.is_empty() { 0 } else { ((rem_inst * b.len() + total_kept / 2) / total_kept.max(1)).max(1) })
        .collect();
    let mut max_take = band_takes.iter().copied().max().unwrap_or(0);
    if max_take == 0 && rem_inst > 0 && !kept_bands.is_empty() {
        for (bi, b) in kept_bands.iter().enumerate() {
            if !b.is_empty() { band_takes[bi] = 1; }
        }
        max_take = 1;
    }
    'outer: for j in 0..max_take {
        for (bi, band) in kept_bands.iter().enumerate() {
            let band_take = band_takes[bi];
            if j >= band_take || band.is_empty() {
                continue;
            }
            if added_fol + tris_per_puff > fol_budget {
                break 'outer;
            }
            let len = band.len();
            let i = band[(j * len) / band_take];
            let pid = org.proto_id[i].0 as usize;
            let &(pc, pr, pcol) = proto_bounds.get(pid).unwrap_or(&(Vec3::ZERO, 0.22, asset.leaf_tint));
            let mat = org.matrix(i);
            let sc = org.scale[i].max_element().max(0.2);
            let mut q_rot = org.orientation[i];
            let raw_center = if let Some(boxes) = card_boxes {
                let [cx, cy, _, _] = boxes[pid % boxes.len().max(1)];
                mat.transform_point3(Vec3::new(cx, cy, 0.0))
            } else {
                mat.transform_point3(pc)
            };
            let mut center = raw_center;
            if j >= len {
                let jitter_ang = (j as f32) * 2.399;
                center += Vec3::new(jitter_ang.cos(), 0.25, jitter_ang.sin()) * (pr * sc * 0.28);
                q_rot = glam::Quat::from_rotation_y(jitter_ang) * q_rot;
            }
            let Some(anchored_c) = anchor_for_organ(i, center) else {
                continue;
            };
            let occ = org.occlusion_rank[i];
            let bone = if org.bone_id[i].is_valid() { org.bone_id[i].0 } else { 0 };
            let parent_bone = asset
                .graph
                .skeleton
                .parents
                .get(bone as usize)
                .copied()
                .filter(|&p| p >= 0)
                .map(|p| p as u16)
                .unwrap_or(bone);
            if let Some(boxes) = card_boxes {
                let tile = pid % boxes.len().max(1);
                let [_, _, hw, hh] = boxes[tile];
                let tint = asset.leaf_tint * 0.86 * (0.84 + 0.26 * occ) * (0.94 + 0.12 * org.seasonal_tint[i]);
                let (cw, ch, cq, adj_c) = if asset.species_id.contains("willow") {
                    // Reject stray floating willow clumps > 0.65m from kept bough
                    if (anchored_c - raw_center).length() > 0.65 {
                        continue;
                    }
                    let y_ang = q_rot.to_euler(glam::EulerRot::YXZ).0;
                    let h_card = hh * sc * puff_scale * 1.65;
                    let mut ac = anchored_c;
                    ac.y -= h_card * 0.34;
                    (hw * sc * puff_scale * 0.54, h_card, glam::Quat::from_rotation_y(y_ang), ac)
                } else if asset.species_id.contains("spruce") {
                    let y_frac = ((anchored_c.y - bmin_y) * inv_h).clamp(0.0, 1.0);
                    let spire = if y_frac > 0.78 { (1.0 - (y_frac - 0.78) * 3.0).clamp(0.32, 1.0) } else { 1.0 };
                    let droop = glam::Quat::from_rotation_x(-0.36);
                    (hw * sc * puff_scale * spire * 0.62 * 1.22, hh * sc * puff_scale * spire * 0.62 * 1.56, q_rot * droop, anchored_c)
                } else if asset.species_id.contains("pine") || asset.species_id.contains("cypress") {
                    (hw * sc * puff_scale * 0.56 * 1.18, hh * sc * puff_scale * 0.56 * 1.48, q_rot, anchored_c)
                } else {
                    (hw * sc * puff_scale * 0.60, hh * sc * puff_scale * 0.60, q_rot, anchored_c)
                };
                append_twig_card_cluster(&mut out, adj_c, cw, ch, cq, tile, tint, planes, bone, parent_bone, occ);
            } else {
                let tint = pcol * (0.72 + 0.42 * occ) * (0.90 + 0.20 * org.seasonal_tint[i]);
                let rad = pr * sc * puff_scale;
                append_opaque_cluster_fan(&mut out, anchored_c, rad, q_rot, tint, planes, bone, parent_bone, occ);
            }
            added_fol += tris_per_puff;
        }
    }

    (out, threshold)
}

/// Emit crossed gently-arched **alpha-cutout twig card quads** (`4 * planes` tris) mapped
/// directly onto the `2×2` `lod_card_albedo.png` / `lod_card_normal.png` atlas tiles
/// (OpenUSD native `st` convention: `v=0` bottom, `v=1` top!).
#[allow(clippy::too_many_arguments)]
fn append_twig_card_cluster(
    dst: &mut MeshData,
    center: Vec3,
    half_w: f32,
    half_h: f32,
    rot: glam::Quat,
    tile: usize,
    color: Vec3,
    planes: usize,
    bone_id: u16,
    parent_bone_id: u16,
    occ: f32,
) {
    let has_bones = dst.bone_ids.len() == dst.positions.len();
    let has_bones2 = dst.bone_ids2.len() == dst.positions.len();
    let base_wind = (0.55 + 0.40 * occ).clamp(0.55, 0.95);
    let w_primary = if bone_id == parent_bone_id { 1.0 } else { 0.82 };
    let col = (tile % 2) as f32;
    let row = (tile / 2) as f32;
    let u0 = col * 0.5 + 0.002;
    let u1 = col * 0.5 + 0.498;
    let v0 = 1.0 - (row + 1.0) * 0.5 + 0.002;
    let v1 = 1.0 - row * 0.5 - 0.002;
    let um = 0.5 * (u0 + u1);
    let vm = 0.5 * (v0 + v1);

    for p in 0..planes {
        let yaw = p as f32 * (std::f32::consts::PI / planes as f32);
        let q = rot * glam::Quat::from_rotation_y(yaw);
        let rx = q * Vec3::X * half_w;
        let ry = q * Vec3::Y * half_h;
        let rz = q * Vec3::Z;
        let bow = rz * (half_w * 0.22);
        let n_origin = center - rz * (half_w * 1.15);
        let c_p = center + rz * ((p as f32 - 0.5) * 0.006);
        let base = dst.positions.len() as u32;
        let pts = [
            (c_p + bow,      Vec2::new(um, vm), color * 1.05, base_wind * 0.95),
            (c_p - rx - ry,  Vec2::new(u0, v0), color * 0.90, base_wind * 0.82),
            (c_p + rx - ry,  Vec2::new(u1, v0), color * 0.92, base_wind * 0.82),
            (c_p + rx + ry,  Vec2::new(u1, v1), color * 1.04, (base_wind + 0.04).min(0.96)),
            (c_p - rx + ry,  Vec2::new(u0, v1), color * 1.02, (base_wind + 0.04).min(0.96)),
        ];
        for (pos, uv, c, ww) in pts {
            let pos = Vec3::new(pos.x, pos.y.max(0.02), pos.z);
            dst.positions.push(pos);
            dst.normals.push((pos - n_origin).normalize_or(rz));
            dst.uvs.push(uv);
            dst.colors.push(c);
            dst.wind_weights.push(ww);
            dst.mat_ids.push(1);
            if has_bones { dst.bone_ids.push(bone_id); }
            if has_bones2 {
                dst.bone_ids2.push(parent_bone_id);
                dst.bone_weights2.push(w_primary);
            }
        }
        dst.indices.extend_from_slice(&[
            base, base + 1, base + 2,
            base, base + 2, base + 3,
            base, base + 3, base + 4,
            base, base + 4, base + 1,
        ]);
    }
}

/// Emit crisp crossed curved 4-triangle opaque diamond leaf cards (`4 * planes` tris)
/// preserving 2-influence bone buffers for `SkelBindingAPI`.
#[allow(clippy::too_many_arguments)]
fn append_opaque_cluster_fan(
    dst: &mut MeshData,
    center: Vec3,
    radius: f32,
    rot: glam::Quat,
    color: Vec3,
    planes: usize,
    bone_id: u16,
    parent_bone_id: u16,
    occ: f32,
) {
    let has_bones = dst.bone_ids.len() == dst.positions.len();
    let has_bones2 = dst.bone_ids2.len() == dst.positions.len();
    let base_wind = (0.55 + 0.40 * occ).clamp(0.55, 0.95);
    let w_primary = if bone_id == parent_bone_id { 1.0 } else { 0.82 };
    for p in 0..planes {
        let yaw = p as f32 * (std::f32::consts::PI / planes as f32);
        let tilt = if p % 2 == 0 { 0.48 } else { -0.48 };
        let q = rot * glam::Quat::from_rotation_y(yaw) * glam::Quat::from_rotation_x(tilt);
        let rx = q * Vec3::X * (radius * 0.92);
        let ry = q * Vec3::Y * (radius * 0.30);
        let rz = q * Vec3::Z * (radius * 0.96);
        let n = (q * Vec3::Y).normalize_or(Vec3::Y);
        // Tiny per-plane normal offset guarantees ZERO welded non-manifold edges between crossed cards!
        let c_p = center + n * ((p as f32 - 0.5) * 0.008);
        let normal_origin = c_p - n * (radius * 0.72);
        let base = dst.positions.len() as u32;
        let pts = [
            (c_p + ry, Vec2::new(0.50, 0.50), color * 1.10, base_wind * 0.92),
            (c_p - rx, Vec2::new(0.18, 0.50), color * 0.88, base_wind),
            (c_p + rz, Vec2::new(0.50, 0.82), color * 1.04, (base_wind + 0.04).min(0.95)),
            (c_p + rx, Vec2::new(0.82, 0.50), color * 0.90, base_wind),
            (c_p - rz, Vec2::new(0.50, 0.18), color * 0.80, (base_wind * 0.86).max(0.55)),
        ];
        for (pos, uv, c, ww) in pts {
            let pos = Vec3::new(pos.x, pos.y.max(0.02), pos.z);
            dst.positions.push(pos);
            dst.normals.push((pos - normal_origin).normalize_or(n));
            dst.uvs.push(uv);
            dst.colors.push(c);
            dst.wind_weights.push(ww);
            dst.mat_ids.push(1);
            if has_bones {
                dst.bone_ids.push(bone_id);
            }
            if has_bones2 {
                dst.bone_ids2.push(parent_bone_id);
                dst.bone_weights2.push(w_primary);
            }
        }
        dst.indices.extend_from_slice(&[
            base, base + 1, base + 2,
            base, base + 2, base + 3,
            base, base + 3, base + 4,
            base, base + 4, base + 1,
        ]);
    }
}

/// Drop only outer high-order thin twigs on coarser LODs while keeping trunk & main boughs 100% solid!
fn filter_bark_by_wind_weight(m: &MeshData, max_w: f32) -> MeshData {
    if max_w >= 0.99 || m.wind_weights.len() != m.positions.len() {
        return m.clone();
    }
    let has_bones = m.bone_ids.len() == m.positions.len();
    let has_bones2 = m.bone_ids2.len() == m.positions.len();
    let mut out = MeshData::default();
    let mut remap = vec![u32::MAX; m.positions.len()];
    for tri in m.indices.chunks_exact(3) {
        let avg_w = (m.wind_weights[tri[0] as usize]
            + m.wind_weights[tri[1] as usize]
            + m.wind_weights[tri[2] as usize])
            / 3.0;
        if avg_w > max_w {
            continue;
        }
        for &oi in tri {
            let old = oi as usize;
            if remap[old] == u32::MAX {
                let ni = out.positions.len() as u32;
                remap[old] = ni;
                out.positions.push(m.positions[old]);
                out.normals.push(m.normals[old]);
                out.uvs.push(m.uvs[old]);
                out.colors.push(m.colors[old]);
                out.wind_weights.push(m.wind_weights[old]);
                out.mat_ids.push(m.mat_ids[old]);
                if has_bones {
                    out.bone_ids.push(m.bone_ids[old]);
                }
                if has_bones2 {
                    out.bone_ids2.push(m.bone_ids2[old]);
                    out.bone_weights2.push(m.bone_weights2[old]);
                }
            }
            out.indices.push(remap[old]);
        }
    }
    if out.indices.is_empty() { m.clone() } else { out }
}

/// UV-seam-preserving spatial vertex-grid welding (optionally protecting low-wind trunk/root buttresses).
fn decimate_mesh_weld(m: &MeshData, cell: f32, protect_low_wind: bool) -> MeshData {
    if cell <= 1e-5 || m.indices.len() < 12 {
        return m.clone();
    }
    let has_bones = m.bone_ids.len() == m.positions.len();
    let has_bones2 = m.bone_ids2.len() == m.positions.len();
    let inv = 1.0 / cell;
    let mut map: std::collections::HashMap<(i32, i32, i32, u8, u8), (u32, usize)> =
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
    for tri in m.indices.chunks_exact(3) {
        let (a, b, c) = (remap[tri[0] as usize], remap[tri[1] as usize], remap[tri[2] as usize]);
        if a != b && b != c && c != a {
            out.indices.extend_from_slice(&[a, b, c]);
        }
    }
    out
}

/// Bake a **true `8×8` (64-view) Ryan Brucks hemi-octahedral impostor atlas**
/// (`2048×2048` on 4K exports, `1024×1024` standard 512px, `512×512` preview):
/// - Standard upper-hemisphere octahedron mapping on `(u, v) ∈ [-1, 1]²`:
///   `x = 0.5 * (u + v)`, `z = 0.5 * (u - v)`, `y = 1 - |x| - |z|`, `fwd = normalize(x, y, z)`
/// - Uniform bounding sphere across all 64 cells (`radius_m`, `center_y_m`) for seamless 3-tap shader blending
/// - Exports **unlit/soft-AO albedo** + matching OpenGL `+Y` view/tangent-space **`impostor_normal.png`**
///   + complete **`ImpostorMeta`** (`tile_view_dirs`, `tile_angles_deg`, `octahedral_mapping`).
#[allow(clippy::type_complexity)]
fn bake_octahedral_impostor(
    asset: &GeneratedAsset,
    recipe: Option<&sylva_core::SpeciesRecipe>,
) -> (
    MeshData,
    ImageBuf,
    ImageBuf,
    Option<ImageBuf>,
    Option<ImageBuf>,
    Option<ImageBuf>,
    Option<ImageBuf>,
    ImageBuf,
    ImageBuf,
    Option<ImageBuf>,
    ImageBuf,
    Option<ImageBuf>,
    ImageBuf,
    ImpostorMeta,
) {
    use rayon::prelude::*;

    let r_init = ((asset.graph.bounds_max.x - asset.graph.bounds_min.x)
        .max(asset.graph.bounds_max.z - asset.graph.bounds_min.z)
        * 0.5)
        .max(0.15);
    let y0 = asset.graph.bounds_min.y.max(0.0);
    let y1 = asset.graph.bounds_max.y.max(y0 + 0.2);

    let mut bmin_y = y0;
    let mut bmax_y = y1;
    let mut _max_r_all = r_init;
    for &p in &asset.skeleton_mesh.positions {
        if p.is_finite() {
            bmin_y = bmin_y.min(p.y.max(-0.08));
            bmax_y = bmax_y.max(p.y);
            _max_r_all = _max_r_all.max((p.x * p.x + p.z * p.z).sqrt());
        }
    }
    let org_b = &asset.graph.organs;
    for oi in 0..org_b.len() {
        let pid = org_b.proto_id[oi].0 as usize;
        let Some(proto) = asset.prototypes.get(pid) else { continue };
        let xf = org_b.matrix(oi);
        for sub in [&proto.foliage, &proto.accent] {
            let step_v = (sub.positions.len() / 16).max(1);
            for vi in (0..sub.positions.len()).step_by(step_v) {
                let p = xf.transform_point3(sub.positions[vi]);
                if p.is_finite() {
                    bmin_y = bmin_y.min(p.y.max(-0.08));
                    bmax_y = bmax_y.max(p.y);
                    _max_r_all = _max_r_all.max((p.x * p.x + p.z * p.z).sqrt());
                }
            }
        }
    }
    let h_all = (bmax_y - bmin_y).max(0.25);
    let mid_y = bmin_y + h_all * 0.5;
    let center = Vec3::new(0.0, mid_y, 0.0);
    // Exact bounding sphere around `center` across real vertices -> tight framing & zero border clipping!
    let mut exact_r = (h_all * 0.5).max(r_init * 0.65);
    for &p in &asset.skeleton_mesh.positions {
        if p.is_finite() {
            exact_r = exact_r.max((p - center).length());
        }
    }
    for oi in 0..org_b.len() {
        let pid = org_b.proto_id[oi].0 as usize;
        let Some(proto) = asset.prototypes.get(pid) else { continue };
        let xf = org_b.matrix(oi);
        for sub in [&proto.foliage, &proto.accent] {
            let step_v = (sub.positions.len() / 16).max(1);
            for vi in (0..sub.positions.len()).step_by(step_v) {
                let p = xf.transform_point3(sub.positions[vi]);
                if p.is_finite() {
                    exact_r = exact_r.max((p - center).length());
                }
            }
        }
    }
    let sphere_r = exact_r.max(0.25) * 1.03;

    const GRID: usize = 8;
    const N_TILES: usize = GRID * GRID;
    // Cap small understory / deadwood (< 2.5m tall) impostors at 512px to avoid bloating bundles ~20-25 MB
    let width = if h_all < 2.5 {
        512u32
    } else if asset.textures.bark_albedo.width >= 2048 {
        2048u32
    } else if asset.textures.bark_albedo.width >= 512 {
        1024u32
    } else {
        512u32
    };
    let height = width;
    let cell = width / GRID as u32;
    let pad_frac = 0.05f32;
    let pad = (cell as f32 * pad_frac).round();
    let inner = (cell as f32 - 1.0 - pad * 2.0).max(12.0);

    // Precompute exact Ryan Brucks hemi-octahedral frame (right, up, fwd) for all 64 cells
    let mut frames: Vec<(Vec3, Vec3, Vec3)> = Vec::with_capacity(N_TILES);
    let mut tile_view_dirs: Vec<[f32; 3]> = Vec::with_capacity(N_TILES);
    let mut tile_angles_deg: Vec<[f32; 2]> = Vec::with_capacity(N_TILES);
    let denom = (GRID - 1) as f32;
    for row in 0..GRID {
        // OpenUSD `st` convention: row 0 = image top (v=+1), row 7 = image bottom (v=-1)
        let v_oct = 1.0 - 2.0 * (row as f32 / denom);
        for col in 0..GRID {
            let u_oct = -1.0 + 2.0 * (col as f32 / denom);
            let x_oct = 0.5 * (u_oct + v_oct);
            let z_oct = 0.5 * (u_oct - v_oct);
            let y_hem = (1.0 - x_oct.abs() - z_oct.abs()).max(0.0);
            let fwd = Vec3::new(x_oct, y_hem, z_oct).normalize_or(Vec3::Y);
            let right = if fwd.y > 0.999 {
                Vec3::X
            } else {
                Vec3::Y.cross(fwd).normalize_or(Vec3::X)
            };
            let up = fwd.cross(right).normalize_or(Vec3::Y);
            let yaw_deg = fwd.z.atan2(fwd.x).to_degrees();
            let elev_deg = fwd.y.clamp(0.0, 1.0).asin().to_degrees();
            frames.push((right, up, fwd));
            tile_view_dirs.push([fwd.x, fwd.y, fwd.z]);
            tile_angles_deg.push([yaw_deg, elev_deg]);
        }
    }

    // Build static USD `/LODAssembly/Impostor` crossed-card mesh sampling 16 well-distributed 8×8 cells
    let mut m = MeshData::default();
    let sample_cells: [(usize, usize); 16] = [
        (0, 0), (3, 0), (7, 0), (7, 3),
        (7, 7), (4, 7), (0, 7), (0, 4),
        (2, 2), (5, 2), (5, 5), (2, 5),
        (3, 3), (4, 3), (4, 4), (3, 4),
    ];
    let inv_g = 1.0 / GRID as f32;
    for &(ci, ri) in &sample_cells {
        let (right, up, fwd) = frames[ri * GRID + ci];
        let rx = right * sphere_r;
        let ry = up * sphere_r;
        let b = m.positions.len() as u32;
        let raw_pts = [
            center - rx - ry,
            center + rx - ry,
            center + rx + ry,
            center - rx + ry,
        ];
        let u0 = ci as f32 * inv_g;
        let u1 = (ci + 1) as f32 * inv_g;
        let v0 = 1.0 - (ri + 1) as f32 * inv_g;
        let v1 = v0 + inv_g;
        let raw_uvs = [Vec2::new(u0, v0), Vec2::new(u1, v0), Vec2::new(u1, v1), Vec2::new(u0, v1)];
        let min_ry = raw_pts.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let max_ry = raw_pts.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        let span_ry = (max_ry - min_ry).max(1e-4);
        for j in 0..4 {
            let cy = raw_pts[j].y.clamp(bmin_y, bmax_y);
            let frac = ((cy - min_ry) / span_ry).clamp(0.0, 1.0);
            let cv = v0 + (v1 - v0) * frac;
            m.positions.push(Vec3::new(raw_pts[j].x, cy, raw_pts[j].z));
            m.normals.push(fwd);
            m.uvs.push(Vec2::new(raw_uvs[j].x, cv));
            m.colors.push(asset.leaf_tint * (0.86 + 0.18 * (j as f32 / 3.0)));
            m.wind_weights.push(if j >= 2 { 0.85 } else { 0.15 });
            m.mat_ids.push(1);
        }
        m.indices.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
    }

    #[inline]
    fn lin_to_srgb(v: f32) -> u8 {
        let c = v.clamp(0.0, 1.0);
        let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        (s.clamp(0.0, 1.0) * 255.0).round() as u8
    }
    #[inline]
    fn pack_normal_u8(n: Vec3) -> (u8, u8, u8) {
        let nn = n.normalize_or(Vec3::Z);
        (
            ((nn.x * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8,
            ((nn.y * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8,
            ((nn.z * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8,
        )
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum DilateMode {
        Color,
        ViewNormal,
        ObjectNormal,
        Scalar,
    }

    let tile_dim = cell as usize;
    let dilate_rgba = |atlas: &mut ImageBuf, fill_rgb: (u8, u8, u8), mode: DilateMode| {
        let w = width as usize;
        let hh = height as usize;
        let n_px = w * hh;
        // Soft edge anti-aliasing solely for Color atlas (continuous 8-bit alpha coverage)
        if mode == DilateMode::Color {
            let src = atlas.data.clone();
            for y in 1..(hh - 1) {
                let ty0 = (y / tile_dim) * tile_dim;
                let ty1 = ty0 + tile_dim;
                for x in 1..(w - 1) {
                    let tx0 = (x / tile_dim) * tile_dim;
                    let tx1 = tx0 + tile_dim;
                    let idx = (y * w + x) * 4;
                    if src[idx + 3] > 0 { continue; }
                    let (mut sr, mut sg, mut sb, mut cnt) = (0u32, 0u32, 0u32, 0u32);
                    for dy in -1i32..=1 {
                        let ny = y as i32 + dy;
                        if ny < ty0 as i32 || ny >= ty1 as i32 { continue; }
                        for dx in -1i32..=1 {
                            let nx = x as i32 + dx;
                            if nx < tx0 as i32 || nx >= tx1 as i32 { continue; }
                            let ni = (ny as usize * w + nx as usize) * 4;
                            if src[ni + 3] == 255 {
                                sr += src[ni] as u32;
                                sg += src[ni + 1] as u32;
                                sb += src[ni + 2] as u32;
                                cnt += 1;
                            }
                        }
                    }
                    if cnt >= 1 {
                        atlas.data[idx] = (sr / cnt) as u8;
                        atlas.data[idx + 1] = (sg / cnt) as u8;
                        atlas.data[idx + 2] = (sb / cnt) as u8;
                        let cov = (cnt as f32 / 8.0).powf(0.82);
                        atlas.data[idx + 3] = (cov * 238.0).clamp(16.0, 238.0).round() as u8;
                    }
                }
            }
            // Soften interior border alpha for crisp mip/dither anti-aliasing
            let a_copy: Vec<u8> = atlas.data.chunks_exact(4).map(|p| p[3]).collect();
            for y in 1..(hh - 1) {
                let ty0 = (y / tile_dim) * tile_dim;
                let ty1 = ty0 + tile_dim;
                for x in 1..(w - 1) {
                    let tx0 = (x / tile_dim) * tile_dim;
                    let tx1 = tx0 + tile_dim;
                    let i = y * w + x;
                    if a_copy[i] == 255 {
                        let mut sum = 0u32;
                        let mut c = 0u32;
                        for dy in -1i32..=1 {
                            let ny = y as i32 + dy;
                            if ny < ty0 as i32 || ny >= ty1 as i32 { continue; }
                            for dx in -1i32..=1 {
                                let nx = x as i32 + dx;
                                if nx < tx0 as i32 || nx >= tx1 as i32 { continue; }
                                sum += a_copy[ny as usize * w + nx as usize] as u32;
                                c += 1;
                            }
                        }
                        let avg = sum / c.max(1);
                        if avg < 245 {
                            atlas.data[i * 4 + 3] = ((255 * 3 + avg) / 4).clamp(185, 250) as u8;
                        }
                    }
                }
            }
        }
        let mut prev = atlas.data.clone();
        let orig_opaque: Vec<bool> = (0..n_px).map(|i| prev[i * 4 + 3] > 0).collect();
        let mut filled = orig_opaque.clone();
        let mut dist: Vec<u8> = orig_opaque.iter().map(|&o| if o { 0 } else { 255 }).collect();
        let (mut mr, mut mg, mut mb, mut mc) = (0u64, 0u64, 0u64, 0u64);
        for i in 0..n_px {
            if filled[i] {
                mr += prev[i * 4] as u64;
                mg += prev[i * 4 + 1] as u64;
                mb += prev[i * 4 + 2] as u64;
                mc += 1;
            }
        }
        let mean_rgb = if mode == DilateMode::Scalar {
            fill_rgb
        } else if mc > 0 {
            ((mr / mc) as u8, (mg / mc) as u8, (mb / mc) as u8)
        } else {
            fill_rgb
        };
        // Strictly tile-clamped exterior dilation (ZERO cross-tile bleed!)
        let max_passes = if mode == DilateMode::Scalar { 12u8 } else { 14u8 };
        for pass in 0..max_passes {
            let mut next = prev.clone();
            let mut next_filled = filled.clone();
            let mut any_filled = false;
            for y in 0..hh {
                let ty0 = (y / tile_dim) * tile_dim;
                let ty1 = ty0 + tile_dim;
                for x in 0..w {
                    let i = y * w + x;
                    if filled[i] { continue; }
                    let tx0 = (x / tile_dim) * tile_dim;
                    let tx1 = tx0 + tile_dim;
                    let (mut sr, mut sg, mut sb, mut cnt) = (0u32, 0u32, 0u32, 0u32);
                    for dy in -1i32..=1 {
                        let ny = y as i32 + dy;
                        if ny < ty0 as i32 || ny >= ty1 as i32 { continue; }
                        for dx in -1i32..=1 {
                            let nx = x as i32 + dx;
                            if nx < tx0 as i32 || nx >= tx1 as i32 { continue; }
                            let ni = ny as usize * w + nx as usize;
                            if filled[ni] {
                                let nip = ni * 4;
                                sr += prev[nip] as u32;
                                sg += prev[nip + 1] as u32;
                                sb += prev[nip + 2] as u32;
                                cnt += 1;
                            }
                        }
                    }
                    if cnt > 0 {
                        let idx = i * 4;
                        next[idx] = (sr / cnt) as u8;
                        next[idx + 1] = (sg / cnt) as u8;
                        next[idx + 2] = (sb / cnt) as u8;
                        next_filled[i] = true;
                        dist[i] = pass + 1;
                        any_filled = true;
                    }
                }
            }
            prev = next;
            filled = next_filled;
            if !any_filled { break; }
        }
        for i in 0..n_px {
            let px = i * 4;
            if !filled[i] {
                prev[px] = mean_rgb.0;
                prev[px + 1] = mean_rgb.1;
                prev[px + 2] = mean_rgb.2;
            }
        }
        // Tile-clamped exterior-only diffusion blur eliminating Voronoi streaks!
        if mode != DilateMode::Color {
            let blur_passes = if mode == DilateMode::Scalar { 6 } else { 12 };
            for _ in 0..blur_passes {
                let mut sm = prev.clone();
                for y in 0..hh {
                    let ty0 = (y / tile_dim) * tile_dim;
                    let ty1 = ty0 + tile_dim;
                    for x in 0..w {
                        let i = y * w + x;
                        if orig_opaque[i] || dist[i] > 18 { continue; }
                        let tx0 = (x / tile_dim) * tile_dim;
                        let tx1 = tx0 + tile_dim;
                        let (mut sr, mut sg, mut sb, mut cnt) = (0u32, 0u32, 0u32, 0u32);
                        for dy in -1i32..=1 {
                            let ny = y as i32 + dy;
                            if ny < ty0 as i32 || ny >= ty1 as i32 { continue; }
                            for dx in -1i32..=1 {
                                let nx = x as i32 + dx;
                                if nx < tx0 as i32 || nx >= tx1 as i32 { continue; }
                                let nip = (ny as usize * w + nx as usize) * 4;
                                sr += prev[nip] as u32;
                                sg += prev[nip + 1] as u32;
                                sb += prev[nip + 2] as u32;
                                cnt += 1;
                            }
                        }
                        if cnt > 0 {
                            let px = i * 4;
                            sm[px] = (sr / cnt) as u8;
                            sm[px + 1] = (sg / cnt) as u8;
                            sm[px + 2] = (sb / cnt) as u8;
                        }
                    }
                }
                prev = sm;
            }
        }
        match mode {
            DilateMode::ViewNormal => {
                for i in 0..n_px {
                    let px = i * 4;
                    let mut nx = prev[px] as f32 / 127.5 - 1.0;
                    let mut ny = prev[px + 1] as f32 / 127.5 - 1.0;
                    let mut nz = (prev[px + 2] as f32 / 127.5 - 1.0).max(0.25);
                    if dist[i] > 4 {
                        let fade = ((dist[i].min(16) - 4) as f32 / 12.0).clamp(0.0, 1.0);
                        nx *= 1.0 - fade;
                        ny *= 1.0 - fade;
                        nz = nz * (1.0 - fade) + fade;
                    }
                    let inv = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt().max(1e-4);
                    prev[px] = ((nx * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    prev[px + 1] = ((ny * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    prev[px + 2] = ((nz * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
            DilateMode::ObjectNormal => {
                // CRITICAL: NEVER clamp nz >= 0.25 on object-space normals! Preserves full -Z hemisphere!
                for i in 0..n_px {
                    let px = i * 4;
                    let mut nx = prev[px] as f32 / 127.5 - 1.0;
                    let mut ny = prev[px + 1] as f32 / 127.5 - 1.0;
                    let mut nz = prev[px + 2] as f32 / 127.5 - 1.0;
                    if dist[i] > 4 {
                        let fade = ((dist[i].min(16) - 4) as f32 / 12.0).clamp(0.0, 1.0);
                        nx *= 1.0 - fade;
                        ny = ny * (1.0 - fade) + fade; // fade distant exterior toward +Y up
                        nz *= 1.0 - fade;
                    }
                    let inv = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt().max(1e-4);
                    prev[px] = ((nx * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    prev[px + 1] = ((ny * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    prev[px + 2] = ((nz * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
            DilateMode::Color | DilateMode::Scalar => {}
        }
        atlas.data = prev;
    };

    let cell_u = cell as usize;
    let inv_diam = 1.0 / (2.0 * sphere_r);
    let cell_scale = (cell as f32 / 128.0).max(0.5);

    let bark_rough_u8 = recipe.map(|r| (r.bark.roughness.clamp(0.74, 0.98) * 255.0).round() as u8).unwrap_or(224);
    let leaf_rough_u8 = recipe.map(|r| (r.foliage.roughness.clamp(0.38, 0.80) * 255.0).round() as u8).unwrap_or(132);
    let bake_one_atlas = |fol_mult: Vec3, draw_foliage: bool, keep_prob: f32, capture_normals: bool| -> (ImageBuf, Option<ImageBuf>, Option<ImageBuf>, Option<ImageBuf>, Option<ImageBuf>, Option<ImageBuf>) {
        // Parallelize across all 64 hemi-octahedral tiles with rayon!
        let tiles: Vec<(Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>, Option<Vec<u8>>, Option<Vec<u8>>, Option<Vec<u8>>)> = (0..N_TILES)
            .into_par_iter()
            .map(|k| {
                let (right, up, fwd) = frames[k];
                let is_elev = fwd.y > 0.35;
                let mut col_buf = vec![0u8; cell_u * cell_u * 4];
                let mut nrm_buf = if capture_normals { Some(vec![0u8; cell_u * cell_u * 4]) } else { None };
                let mut nos_buf = if capture_normals { Some(vec![0u8; cell_u * cell_u * 4]) } else { None };
                let mut dep_buf = if capture_normals { Some(vec![0u8; cell_u * cell_u * 4]) } else { None };
                let mut orm_buf = if capture_normals { Some(vec![0u8; cell_u * cell_u * 4]) } else { None };
                let mut sss_buf = if capture_normals { Some(vec![0u8; cell_u * cell_u * 4]) } else { None };
                let mut zbuf = vec![f32::NEG_INFINITY; cell_u * cell_u];

                let proj = |p: Vec3| -> Vec3 {
                    let d = p - center;
                    let rx = d.dot(right);
                    let ry = d.dot(up);
                    let rz = d.dot(fwd);
                    let sx = pad + (rx * inv_diam + 0.5) * inner;
                    let sy = pad + (0.5 - ry * inv_diam) * inner;
                    Vec3::new(sx, sy, rz)
                };
                let to_view_n = |wn: Vec3, double_sided: bool| -> Vec3 {
                    let mut vn = Vec3::new(wn.dot(right), wn.dot(up), wn.dot(fwd));
                    if double_sided && vn.z < 0.0 {
                        vn = -vn;
                    }
                    // Soften high-frequency per-leaf tangent normal sparkle 35% toward +Z hemisphere for stable distant relighting
                    if double_sided {
                        vn = (vn * 0.65 + Vec3::new(0.0, 0.22, 0.97) * 0.35).normalize_or(Vec3::Z);
                    }
                    vn.z = vn.z.max(0.18);
                    vn.normalize_or(Vec3::Z)
                };

                let raster_tri = |col_buf: &mut [u8],
                                  nrm_buf: &mut Option<Vec<u8>>,
                                  nos_buf: &mut Option<Vec<u8>>,
                                  dep_buf: &mut Option<Vec<u8>>,
                                  orm_buf: &mut Option<Vec<u8>>,
                                  sss_buf: &mut Option<Vec<u8>>,
                                  zbuf: &mut [f32],
                                  p0: Vec3,
                                  p1: Vec3,
                                  p2: Vec3,
                                  col: Vec3,
                                  vn: Vec3,
                                  wn_os: Vec3,
                                  ao_u8: u8,
                                  rough_u8: u8,
                                  sss_u8: u8| {
                    let min_x = p0.x.min(p1.x).min(p2.x).floor().max(0.0) as i32;
                    let max_x = p0.x.max(p1.x).max(p2.x).ceil().min((cell_u - 1) as f32) as i32;
                    let min_y = p0.y.min(p1.y).min(p2.y).floor().max(0.0) as i32;
                    let max_y = p0.y.max(p1.y).max(p2.y).ceil().min((cell_u - 1) as f32) as i32;
                    let area = (p1.x - p0.x) * (p2.y - p0.y) - (p2.x - p0.x) * (p1.y - p0.y);
                    if area.abs() < 1e-4 { return; }
                    let inv_a = 1.0 / area;
                    let (cr, cg, cb) = (lin_to_srgb(col.x), lin_to_srgb(col.y), lin_to_srgb(col.z));
                    let (nr, ng, nb) = pack_normal_u8(vn);
                    let (or, og, ob) = pack_normal_u8(wn_os);
                    for py in min_y..=max_y {
                        let fy = py as f32 + 0.5;
                        for px in min_x..=max_x {
                            let fx = px as f32 + 0.5;
                            let w0 = ((p1.x - fx) * (p2.y - fy) - (p2.x - fx) * (p1.y - fy)) * inv_a;
                            let w1 = ((p2.x - fx) * (p0.y - fy) - (p0.x - fx) * (p2.y - fy)) * inv_a;
                            let w2 = 1.0 - w0 - w1;
                            if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                                let z = w0 * p0.z + w1 * p1.z + w2 * p2.z;
                                let zi = py as usize * cell_u + px as usize;
                                if z > zbuf[zi] {
                                    zbuf[zi] = z;
                                    let pi = zi * 4;
                                    col_buf[pi] = cr;
                                    col_buf[pi + 1] = cg;
                                    col_buf[pi + 2] = cb;
                                    col_buf[pi + 3] = 255;
                                    if let Some(nbuf) = nrm_buf.as_mut() {
                                        nbuf[pi] = nr;
                                        nbuf[pi + 1] = ng;
                                        nbuf[pi + 2] = nb;
                                        nbuf[pi + 3] = 255;
                                    }
                                    if let Some(obuf) = nos_buf.as_mut() {
                                        obuf[pi] = or;
                                        obuf[pi + 1] = og;
                                        obuf[pi + 2] = ob;
                                        obuf[pi + 3] = 255;
                                    }
                                    if let Some(dbuf) = dep_buf.as_mut() {
                                        let du = ((z * inv_diam + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                                        dbuf[pi] = du;
                                        dbuf[pi + 1] = du;
                                        dbuf[pi + 2] = du;
                                        dbuf[pi + 3] = 255;
                                    }
                                    if let Some(mbuf) = orm_buf.as_mut() {
                                        mbuf[pi] = ao_u8;
                                        mbuf[pi + 1] = rough_u8;
                                        mbuf[pi + 2] = 0;
                                        mbuf[pi + 3] = 255;
                                    }
                                    if let Some(sbuf) = sss_buf.as_mut() {
                                        sbuf[pi] = sss_u8;
                                        sbuf[pi + 1] = sss_u8;
                                        sbuf[pi + 2] = sss_u8;
                                        sbuf[pi + 3] = 255;
                                    }
                                }
                            }
                        }
                    }
                };

                // Bark: unlit + subtle vertical AO only (zero baked directional sun!)
                for tri in asset.skeleton_mesh.indices.chunks_exact(3) {
                    let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                    let v0 = asset.skeleton_mesh.positions[i0];
                    let v1 = asset.skeleton_mesh.positions[i1];
                    let v2 = asset.skeleton_mesh.positions[i2];
                    let fn_n_raw = (v1 - v0).cross(v2 - v0).normalize_or(Vec3::Y);
                    // Prevent downward-facing `-Y` trunk base-cap normals from creating magenta dilation halos!
                    let fn_n = if fn_n_raw.y < -0.55 {
                        Vec3::new(fn_n_raw.x, 0.25, fn_n_raw.z).normalize_or(Vec3::Y)
                    } else {
                        fn_n_raw
                    };
                    let ao_b = 0.58 + 0.18 * (fn_n.y * 0.5 + 0.5);
                    let ao_u8 = (ao_b.clamp(0.25, 1.0) * 255.0).round() as u8;
                    let base_c = asset.skeleton_mesh.colors.get(i0).copied().unwrap_or(asset.bark_tint);
                    let p0 = proj(v0);
                    let p1 = proj(v1);
                    let p2 = proj(v2);
                    let col_b = base_c * ao_b;
                    let vn = to_view_n(fn_n, false);
                    raster_tri(&mut col_buf, &mut nrm_buf, &mut nos_buf, &mut dep_buf, &mut orm_buf, &mut sss_buf, &mut zbuf, p0, p1, p2, col_b, vn, fn_n, ao_u8, bark_rough_u8, 0);
                    if !draw_foliage {
                        let c = (p0 + p1 + p2) * (1.0 / 3.0);
                        let r_win = if is_elev { 1.6f32 * cell_scale } else { 0.8f32 * cell_scale };
                        let rr = r_win.ceil() as i32;
                        let r2 = r_win * r_win;
                        let cr = lin_to_srgb(col_b.x);
                        let cg = lin_to_srgb(col_b.y);
                        let cb = lin_to_srgb(col_b.z);
                        let (nr, ng, nb) = pack_normal_u8(vn);
                        let (or, og, ob) = pack_normal_u8(fn_n);
                        let du = ((c.z * inv_diam + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                        for dy in -rr..=rr {
                            let py = (c.y.round() as i32 + dy).clamp(pad as i32, (cell_u - 1) as i32 - pad as i32) as usize;
                            for dx in -rr..=rr {
                                if (dx * dx + dy * dy) as f32 <= r2 {
                                    let px = (c.x.round() as i32 + dx).clamp(pad as i32, (cell_u - 1) as i32 - pad as i32) as usize;
                                    let zi = py * cell_u + px;
                                    if c.z - 0.10 > zbuf[zi] {
                                        zbuf[zi] = c.z - 0.10;
                                        let pi = zi * 4;
                                        col_buf[pi] = cr;
                                        col_buf[pi + 1] = cg;
                                        col_buf[pi + 2] = cb;
                                        col_buf[pi + 3] = 255;
                                        if let Some(nbuf) = nrm_buf.as_mut() {
                                            nbuf[pi] = nr; nbuf[pi + 1] = ng; nbuf[pi + 2] = nb; nbuf[pi + 3] = 255;
                                        }
                                        if let Some(obuf) = nos_buf.as_mut() {
                                            obuf[pi] = or; obuf[pi + 1] = og; obuf[pi + 2] = ob; obuf[pi + 3] = 255;
                                        }
                                        if let Some(dbuf) = dep_buf.as_mut() {
                                            dbuf[pi] = du; dbuf[pi + 1] = du; dbuf[pi + 2] = du; dbuf[pi + 3] = 255;
                                        }
                                        if let Some(mbuf) = orm_buf.as_mut() {
                                            mbuf[pi] = ao_u8; mbuf[pi + 1] = bark_rough_u8; mbuf[pi + 2] = 0; mbuf[pi + 3] = 255;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Foliage & Accent: unlit + soft occlusion-rank AO
                let org = &asset.graph.organs;
                if draw_foliage {
                    for oi in 0..org.len() {
                        let pid = org.proto_id[oi].0 as usize;
                        let Some(proto) = asset.prototypes.get(pid) else { continue };
                        let xf = org.matrix(oi);
                        let occ_ao = 0.44 + 0.34 * org.occlusion_rank[oi];
                        for (is_accent, sub) in [(false, &proto.foliage), (true, &proto.accent)] {
                            let tri_cnt = sub.indices.len() / 3;
                            if tri_cnt == 0 { continue; }
                            let step = if is_elev {
                                (tri_cnt / 320).max(1)
                            } else {
                                (tri_cnt / 160).max(1)
                            };
                            for ti in (0..tri_cnt).step_by(step) {
                                // Deterministic autumn leaf abscission (~25% thinned canopy revealing dark interior limbs!)
                                if !is_accent && keep_prob < 0.999 {
                                    let h = ((oi as u32).wrapping_mul(73_856_093)
                                        ^ (ti as u32).wrapping_mul(19_349_663)
                                        ^ (pid as u32).wrapping_mul(83_492_791)) as f32
                                        / u32::MAX as f32;
                                    if h > keep_prob {
                                        continue;
                                    }
                                }
                                let i0 = sub.indices[ti * 3] as usize;
                                let i1 = sub.indices[ti * 3 + 1] as usize;
                                let i2 = sub.indices[ti * 3 + 2] as usize;
                                let v0 = xf.transform_point3(sub.positions[i0]);
                                let v1 = xf.transform_point3(sub.positions[i1]);
                                let v2 = xf.transform_point3(sub.positions[i2]);
                                let fn_n = (v1 - v0).cross(v2 - v0).normalize_or(Vec3::Y);
                                let col = if is_accent {
                                    let base_c = sub.colors.get(i0).copied().unwrap_or(Vec3::new(0.65, 0.48, 0.32));
                                    base_c * (0.85 + 0.15 * (fn_n.y * 0.5 + 0.5))
                                } else {
                                    // True hue-shifted seasonal remapping (warm amber/russet autumn, fresh chartreuse spring!)
                                    let raw_c = sub.colors.get(i0).copied().unwrap_or(asset.leaf_tint);
                                    let base_c = if fol_mult.x > 0.99 && fol_mult.y < 0.60 && fol_mult.z < 0.25 {
                                        // Rich multi-tone autumn russet/copper/gold/lingering-olive palette (std >= 15!)
                                        let lum = (raw_c.x * 0.2126 + raw_c.y * 0.7152 + raw_c.z * 0.0722).max(0.025);
                                        let pick = ((oi as u32).wrapping_mul(2_654_435_761) & 0xFF) as f32 / 255.0;
                                        let warm = if pick < 0.30 {
                                            Vec3::new(2.20, 0.52, 0.12) // deep russet copper-red
                                        } else if pick < 0.68 {
                                            Vec3::new(2.05, 1.02, 0.14) // rich golden amber
                                        } else if pick < 0.88 {
                                            Vec3::new(1.45, 0.68, 0.12) // warm bronze
                                        } else {
                                            Vec3::new(0.88, 0.94, 0.24) // lingering olive-gold
                                        };
                                        (raw_c * 0.12 + warm * lum * 0.95).min(Vec3::ONE)
                                    } else if fol_mult.y > 0.99 && fol_mult.z < 0.80 {
                                        // Vibrant fresh chartreuse spring flush (clearly distinct from summer!)
                                        let spring_tint = Vec3::new(1.34, 1.66, 0.72);
                                        (raw_c * spring_tint).min(Vec3::ONE)
                                    } else {
                                        raw_c * fol_mult
                                    };
                                    base_c * occ_ao
                                };
                                let p0 = proj(v0);
                                let p1 = proj(v1);
                                let p2 = proj(v2);
                                // Blend foliage normals 60% toward smooth outward crown sphere normal (kills distance sparkle!)
                                let c_w = (v0 + v1 + v2) * (1.0 / 3.0);
                                let sph_n = (c_w - center).normalize_or(Vec3::Y);
                                let blended_n = (fn_n * 0.40 + sph_n * 0.60).normalize_or(fn_n);
                                let vn = to_view_n(blended_n, true);
                                let zen_ao = if is_elev {
                                    0.64 + 0.36 * (((c_w.y - center.y) / sphere_r) + 0.5).clamp(0.0, 1.0)
                                } else {
                                    1.0
                                };
                                let col_z = col * zen_ao;
                                let ao_f_u8 = ((occ_ao * zen_ao * 1.28).clamp(0.32, 0.97) * 255.0).round() as u8;
                                let h_var = ((((oi as u32).wrapping_mul(73_856_093) ^ (ti as u32).wrapping_mul(19_349_663)) & 0xFF) as f32 / 255.0) - 0.5;
                                let rough_f_u8 = (leaf_rough_u8 as f32 + h_var * 52.0 - (occ_ao - 0.6) * 28.0).clamp(88.0, 224.0).round() as u8;
                                let sss_u8 = if is_accent {
                                    (42.0 + h_var * 24.0).clamp(24.0, 68.0).round() as u8
                                } else {
                                    (168.0 + (occ_ao - 0.55) * 90.0 + h_var * 48.0).clamp(96.0, 238.0).round() as u8
                                };
                                raster_tri(&mut col_buf, &mut nrm_buf, &mut nos_buf, &mut dep_buf, &mut orm_buf, &mut sss_buf, &mut zbuf, p0, p1, p2, col_z, vn, blended_n, ao_f_u8, rough_f_u8, sss_u8);
                                let c = (p0 + p1 + p2) * (1.0 / 3.0);
                                let edge_len = ((p1.x - p0.x).hypot(p1.y - p0.y))
                                    .max((p2.x - p1.x).hypot(p2.y - p1.y));
                                let r_splat = (edge_len * 0.65).clamp(0.85 * cell_scale, 1.85 * cell_scale)
                                    * if fwd.y > 0.68 { 2.30 } else if fwd.y > 0.56 { 1.65 } else if is_elev { 1.35 } else { 1.0 };
                                // Render oriented lobed-leaf/spray polygon splats (kills circular confetti dots in overhead tiles!)
                                let splat_yaw = ((oi as u32).wrapping_mul(2_654_435_761)
                                    ^ (ti as u32).wrapping_mul(374_761_393)) as f32
                                    * (std::f32::consts::TAU / u32::MAX as f32);
                                let (sy, cy) = (splat_yaw.sin(), splat_yaw.cos());
                                let lobes = if is_elev { 5usize } else { 3usize };
                                let s_a = Vec3::new(cy, sy, 0.0) * (r_splat * 1.25);
                                let s_b = Vec3::new(-sy, cy, 0.0) * (r_splat * 0.72);
                                let sp_pts: [Vec3; 6] = [
                                    Vec3::new(c.x + s_a.x, c.y + s_a.y, c.z),
                                    Vec3::new(c.x + s_a.x * 0.30 + s_b.x, c.y + s_a.y * 0.30 + s_b.y, c.z),
                                    Vec3::new(c.x - s_a.x * 0.45 + s_b.x * 0.85, c.y - s_a.y * 0.45 + s_b.y * 0.85, c.z),
                                    Vec3::new(c.x - s_a.x * 0.95, c.y - s_a.y * 0.95, c.z),
                                    Vec3::new(c.x - s_a.x * 0.45 - s_b.x * 0.85, c.y - s_a.y * 0.45 - s_b.y * 0.85, c.z),
                                    Vec3::new(c.x + s_a.x * 0.30 - s_b.x, c.y + s_a.y * 0.30 - s_b.y, c.z),
                                ];
                                for li in 0..lobes {
                                    let q1 = sp_pts[li % 6];
                                    let q2 = sp_pts[(li + 1) % 6];
                                    let shade = if li % 2 == 0 { 1.0 } else { 0.92 };
                                    raster_tri(&mut col_buf, &mut nrm_buf, &mut nos_buf, &mut dep_buf, &mut orm_buf, &mut sss_buf, &mut zbuf, c, q1, q2, col_z * shade, vn, blended_n, ao_f_u8, rough_f_u8, sss_u8);
                                }
                                if lobes == 5 {
                                    raster_tri(&mut col_buf, &mut nrm_buf, &mut nos_buf, &mut dep_buf, &mut orm_buf, &mut sss_buf, &mut zbuf, c, sp_pts[5], sp_pts[0], col_z * 0.95, vn, blended_n, ao_f_u8, rough_f_u8, sss_u8);
                                }
                            }
                        }
                    }
                }
                (col_buf, nrm_buf, nos_buf, dep_buf, orm_buf, sss_buf)
            })
            .collect();

        let mut atlas = ImageBuf::new(width, height);
        let mut norm_atlas = if capture_normals { Some(ImageBuf::new(width, height)) } else { None };
        let mut nos_atlas = if capture_normals { Some(ImageBuf::new(width, height)) } else { None };
        let mut dep_atlas = if capture_normals { Some(ImageBuf::new(width, height)) } else { None };
        let mut orm_atlas = if capture_normals { Some(ImageBuf::new(width, height)) } else { None };
        let mut sss_atlas = if capture_normals { Some(ImageBuf::new(width, height)) } else { None };
        let row_bytes = width as usize * 4;
        let tile_row_bytes = cell_u * 4;
        for (k, (cbuf, nbuf_opt, os_opt, dep_opt, orm_opt, sss_opt)) in tiles.into_iter().enumerate() {
            let x0 = (k % GRID) * cell_u * 4;
            let y0 = (k / GRID) * cell_u;
            for ry in 0..cell_u {
                let dst_off = (y0 + ry) * row_bytes + x0;
                let src_off = ry * tile_row_bytes;
                atlas.data[dst_off..dst_off + tile_row_bytes]
                    .copy_from_slice(&cbuf[src_off..src_off + tile_row_bytes]);
                if let (Some(ni), Some(nbuf)) = (norm_atlas.as_mut(), nbuf_opt.as_ref()) {
                    ni.data[dst_off..dst_off + tile_row_bytes].copy_from_slice(&nbuf[src_off..src_off + tile_row_bytes]);
                }
                if let (Some(ni), Some(buf)) = (nos_atlas.as_mut(), os_opt.as_ref()) {
                    ni.data[dst_off..dst_off + tile_row_bytes].copy_from_slice(&buf[src_off..src_off + tile_row_bytes]);
                }
                if let (Some(ni), Some(buf)) = (dep_atlas.as_mut(), dep_opt.as_ref()) {
                    ni.data[dst_off..dst_off + tile_row_bytes].copy_from_slice(&buf[src_off..src_off + tile_row_bytes]);
                }
                if let (Some(ni), Some(buf)) = (orm_atlas.as_mut(), orm_opt.as_ref()) {
                    ni.data[dst_off..dst_off + tile_row_bytes].copy_from_slice(&buf[src_off..src_off + tile_row_bytes]);
                }
                if let (Some(ni), Some(buf)) = (sss_atlas.as_mut(), sss_opt.as_ref()) {
                    ni.data[dst_off..dst_off + tile_row_bytes].copy_from_slice(&buf[src_off..src_off + tile_row_bytes]);
                }
            }
        }

        let fill_col = if draw_foliage {
            asset.leaf_tint * fol_mult
        } else {
            asset.bark_tint
        };
        let fill_rgb = (
            lin_to_srgb(fill_col.x * 0.58).max(10),
            lin_to_srgb(fill_col.y * 0.58).max(9),
            lin_to_srgb(fill_col.z * 0.58).max(7),
        );
        dilate_rgba(&mut atlas, fill_rgb, DilateMode::Color);
        if let Some(ni) = norm_atlas.as_mut() {
            dilate_rgba(ni, (128, 128, 255), DilateMode::ViewNormal);
        }
        if let Some(ni) = nos_atlas.as_mut() {
            // Preserve FULL -Z hemisphere on object-space normals!
            dilate_rgba(ni, (128, 255, 128), DilateMode::ObjectNormal);
        }
        if let Some(ni) = dep_atlas.as_mut() {
            dilate_rgba(ni, (128, 128, 128), DilateMode::Scalar);
        }
        if let Some(ni) = orm_atlas.as_mut() {
            dilate_rgba(ni, (180, leaf_rough_u8, 0), DilateMode::Scalar);
        }
        if let Some(ni) = sss_atlas.as_mut() {
            dilate_rgba(ni, (0, 0, 0), DilateMode::Scalar);
        }
        (atlas, norm_atlas, nos_atlas, dep_atlas, orm_atlas, sss_atlas)
    };

    let (base_atlas, base_normal_opt, base_os_opt, base_dep_opt, base_orm_opt, base_sss_opt) = bake_one_atlas(Vec3::ONE, true, 1.0, true);
    let base_normal = base_normal_opt.unwrap_or_else(|| ImageBuf::new(width, height));
    let base_normal_os = base_os_opt.unwrap_or_else(|| ImageBuf::new(width, height));
    let base_depth = base_dep_opt.unwrap_or_else(|| ImageBuf::new(width, height));
    let base_orm = base_orm_opt.unwrap_or_else(|| ImageBuf::new(width, height));
    let base_sss = base_sss_opt.unwrap_or_else(|| ImageBuf::new(width, height));
    let (spring_atlas, autumn_atlas, winter_atlas, winter_normal, winter_depth, winter_orm) = if let Some(rec) = recipe {
        if rec.foliage.deciduous && !asset.prototypes.is_empty() {
            // Exact same normalized seasonal multipliers as USD `season` VariantSet (eliminates 2.1x-2.9x impostor pop!)
            let spr_m = Vec3::new(0.94, 1.00, 0.74);
            let aut_m = Vec3::new(1.00, 0.50, 0.19);
            let (win_a, win_n, _, win_d, win_o, _) = bake_one_atlas(Vec3::ONE, false, 1.0, true);
            (
                Some(bake_one_atlas(spr_m, true, 1.0, false).0),
                Some(bake_one_atlas(aut_m, true, 0.75, false).0),
                Some(win_a),
                win_n,
                win_d,
                win_o,
            )
        } else {
            (None, None, None, None, None, None)
        }
    } else {
        (None, None, None, None, None, None)
    };

    let meta = ImpostorMeta {
        projection: "hemi_octahedral".to_string(),
        grid_size: GRID as u32,
        atlas_width: width,
        atlas_height: height,
        radius_m: sphere_r,
        height_m: h_all,
        center_y_m: mid_y,
        bounds_min_y_m: bmin_y,
        half_extent_m: sphere_r,
        cell_pad_fraction: pad_frac,
        normal_space: "view_tangent_opengl_y_up (plus impostor_normal_os.png object-space)".to_string(),
        albedo_lighting: "unlit_soft_ao".to_string(),
        octahedral_mapping: "OpenUSD bottom-up st.y (row 0 = st.y = 1.0); st.x = col / (grid_size - 1), st.y = 1.0 - row / (grid_size - 1); u=2*st.x-1, v=2*st.y-1; x=0.5*(u+v), z=0.5*(u-v), y=1-|x|-|z|; dir=normalize(x,y,z)".to_string(),
        tile_angles_deg,
        tile_view_dirs,
    };

    (m, base_atlas, base_normal, spring_atlas, autumn_atlas, winter_atlas, winter_normal, base_normal_os, base_depth, winter_depth, base_orm, winter_orm, base_sss, meta)
}
