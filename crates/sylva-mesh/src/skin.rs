//! Distant bodies: a simple surface with everything small on it (warts, gills, spines, ribs) baked into its texture.
//!
//! Small parts cannot be thinned out for a distant level: fewer and larger warts are shards. Seen from there they are part
//! of the surface, so each patch of the simple surface gets a straight-on picture of what really sits in a thin layer around it.

use crate::light::Stage;
use crate::raster::{dilate_tile, linear_to_srgb_u8, unorm_u8, BakeMaterial, GBuffer, OrthoView, Piece};
use glam::{Mat3, Mat4, Vec2, Vec3, Vec4};
use rayon::prelude::*;
use sylva_core::quick::HashMap;
use sylva_core::{GeneratedAsset, ImageBuf, MeshData};

/// Depth of the layer that is baked, as a share of the plant's radius.
pub(crate) const LAYER: f32 = 0.04;
const PAD: usize = 4;
/// Triangles in one run.
const RUN: usize = 64;

/// A patch of surface that one straight-on picture can hold.
struct Chart {
    shell: usize,
    tris: Vec<u32>,
    view: OrthoView,
    /// Texels relative to the first shell.
    density: f32,
    px: (usize, usize),
    at: (usize, usize),
}

pub(crate) struct Skins {
    pub albedo: ImageBuf,
    pub normal: ImageBuf,
    pub orm: ImageBuf,
    pub sss: ImageBuf,
    /// The shells, cut along the patches and mapped to the texture.
    pub meshes: Vec<MeshData>,
}

/// Bake what `asset` shows around each of `shells` into one square texture. `density` holds the texels per metre each shell
/// needs, relative to the others. None when they fall into more patches than the texture can hold: then they are no solid body.
pub(crate) fn bake(asset: &GeneratedAsset, mats: [&BakeMaterial; 3], shells: &[MeshData], density: &[f32], stage: &Stage, size: usize) -> Option<Skins> {
    let layer = LAYER * stage.radius;
    let mut charts: Vec<Chart> = shells.iter().zip(density).enumerate().flat_map(|(i, (m, d))| cut(m, i, *d)).collect();
    if !pack_best(&mut charts, size) {
        return None;
    }

    let org = &asset.graph.organs;
    let reach: Vec<f32> = asset
        .prototypes
        .iter()
        .map(|p| [&p.wood, &p.foliage, &p.accent].iter().flat_map(|m| &m.positions).fold(0.0f32, |r, q| r.max(q.length())))
        .collect();
    let plain = BakeMaterial {
        albedo: None, normal: None, orm: None, sss: None, tint_ref: Vec3::ONE, tint_range: (0.0, 1.0), alpha_cut: 0.0,
        is_foliage: false, through: 0.0, two_sided: false, default_rough: 0.5,
    };
    // The body in runs of triangles, each with the box round it, so that a patch need not draw what lies elsewhere.
    let body = &asset.skeleton_mesh;
    let runs: Vec<(Vec3, Vec3)> = body
        .indices
        .chunks(3 * RUN)
        .map(|c| c.iter().map(|i| body.positions[*i as usize]).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p))))
        .collect();
    let tiles: Vec<_> = charts
        .par_iter()
        .map(|c| {
            let shell = &shells[c.shell];
            // The simple surface first: where it is, its smooth normal, and (as a colour) the normal of each face.
            let mut flat = MeshData::default();
            for &t in &c.tris {
                let ix = corners(shell, t);
                let face = face_normal(shell, t).normalize_or(c.view.fwd);
                for i in ix {
                    flat.indices.push(flat.positions.len() as u32);
                    flat.positions.push(shell.positions[i]);
                    flat.normals.push(shell.normals[i]);
                    flat.uvs.push(Vec2::ZERO);
                    flat.colors.push(face);
                }
            }
            const SS: usize = 3;
            let mut base = GBuffer::new(c.px.0, c.px.1, SS, c.view);
            base.draw(&flat, None, Mat4::IDENTITY, Vec3::ONE, &plain);
            let mut gb = GBuffer::new(c.px.0, c.px.1, SS, c.view);
            gb.layer = Some((base.px.iter().map(|p| p.z).collect(), layer));
            gb.sky = Some(Vec4::W);
            let half = c.view.half + Vec2::splat(layer);
            let near: Vec<u32> = (0..runs.len())
                .filter(|&k| {
                    let (mid, ext) = ((runs[k].0 + runs[k].1) * 0.5 - c.view.center, (runs[k].1 - runs[k].0) * 0.5);
                    mid.dot(c.view.right).abs() <= half.x + ext.dot(c.view.right.abs()) && mid.dot(c.view.up).abs() <= half.y + ext.dot(c.view.up.abs())
                })
                .flat_map(|k| (k * RUN) as u32..((k + 1) * RUN).min(body.triangle_count()) as u32)
                .collect();
            gb.draw_body(body, Some(&near), [mats[0], mats[2]]);
            let mut pieces = Vec::new();
            for i in 0..org.len() {
                let Some(p) = asset.prototypes.get(org.proto_id[i].0 as usize) else { continue };
                let r = reach[org.proto_id[i].0 as usize] * org.scale[i].max_element();
                let d = org.position[i] - c.view.center;
                if d.dot(c.view.right).abs() > half.x + r || d.dot(c.view.up).abs() > half.y + r {
                    continue;
                }
                let tint = crate::cards::instance_tint(org.seasonal_tint[i]);
                let sky = Some(org.sky.get(i).copied().unwrap_or(Vec4::W));
                pieces.extend([&p.wood, &p.foliage, &p.accent].into_iter().zip(mats).filter(|m| !m.0.is_empty()).map(|(mesh, mat)| Piece { mesh, xf: org.matrix(i), tint, mat, sky }));
            }
            gb.draw_many(&pieces);
            (base, gb.resolve())
        })
        .collect();

    let blank = |c: [u8; 4]| {
        let mut b = ImageBuf::new(size as u32, size as u32);
        b.data.as_chunks_mut::<4>().0.fill(c);
        b
    };
    let mut out = Skins { albedo: blank([128, 128, 128, 255]), normal: blank([128, 128, 255, 255]), orm: blank([255, 200, 0, 255]), sss: blank([0, 0, 0, 255]), meshes: Vec::new() };
    for (c, (base, tile)) in charts.iter().zip(&tiles) {
        let (w, h) = c.px;
        let rect = (c.at.0 - PAD, c.at.1 - PAD, w + 2 * PAD, h + 2 * PAD);
        let mut covered = vec![false; rect.2 * rect.3];
        let v = &c.view;
        for y in 0..h {
            for x in 0..w {
                let Some(p) = &tile[y * w + x] else { continue };
                // The frame the runtime will build here, from the middle of the texel or any corner that is on the surface.
                let ss = base.ss;
                let Some(s) = (0..ss * ss)
                    .map(|k| (k + ss * ss / 2) % (ss * ss))
                    .map(|k| &base.px[(y * ss + k / ss) * base.w + x * ss + k % ss])
                    .find(|s| s.z.is_finite())
                else {
                    continue;
                };
                let face = s.albedo;
                let along = |d: Vec3| (d - v.fwd * (face.dot(d) / face.dot(v.fwd).max(0.05))).normalize_or(d);
                let frame = Mat3::from_cols(along(v.right), along(v.up), s.normal);
                let mut n = if frame.determinant().abs() > 1e-3 { (frame.inverse() * p.normal).normalize_or(Vec3::Z) } else { Vec3::Z };
                n.z = n.z.max(0.05);
                let n = n.normalize() * p.coherence * 0.5 + 0.5;
                let i = ((c.at.1 + y) * size + c.at.0 + x) * 4;
                for (k, a) in p.albedo.to_array().into_iter().enumerate() {
                    out.albedo.data[i + k] = linear_to_srgb_u8(a);
                }
                out.normal.data[i..i + 3].copy_from_slice(&n.to_array().map(unorm_u8));
                out.orm.data[i..i + 3].copy_from_slice(&[unorm_u8(p.ao), unorm_u8(p.rough), 0]);
                out.sss.data[i..i + 3].fill(unorm_u8(p.sss * p.thin));
                covered[(y + PAD) * rect.2 + x + PAD] = true;
            }
        }
        for img in [&mut out.albedo, &mut out.normal, &mut out.orm, &mut out.sss] {
            dilate_tile(img, &mut covered.clone(), rect);
        }
    }

    let tint = crate::cards::leaf_ref(asset);
    out.meshes = shells.iter().enumerate().map(|(i, m)| unwrap(m, charts.iter().filter(|c| c.shell == i), size, tint)).collect();
    Some(out)
}

/// Cuts a surface into patches and lays them out in one square picture, all at one scale. With each triangle comes whether it lies
/// at the edge of its patch.
pub(crate) fn lay_out(m: &MeshData, size: usize) -> Option<(MeshData, Vec<([u32; 3], bool)>)> {
    let mut charts = cut(m, 0, 1.0);
    if !pack_best(&mut charts, size) {
        return None;
    }
    let mut out = unwrap(m, charts.iter(), size, Vec3::ONE);
    // `unwrap` goes through the same patches in the same order.
    let from = charts.iter().flat_map(|c| &c.tris).flat_map(|&t| corners(m, t));
    for (k, i) in from.enumerate() {
        let j = out.indices[k] as usize;
        (out.colors[j], out.mat_ids[j]) = (m.colors[i], m.mat_ids[i]);
    }
    let mut beside: HashMap<(u32, u32), u32> = HashMap::default();
    let tris = out.indices.as_chunks::<3>().0;
    let edges = |t: &[u32; 3]| [0, 1, 2].map(|k| (t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3])));
    tris.iter().flat_map(edges).for_each(|e| *beside.entry(e).or_default() += 1);
    let laid = tris.iter().map(|t| (*t, edges(t).iter().any(|e| beside[e] < 2))).collect();
    Some((out, laid))
}

/// Put `right` beside `left`, both square: UVs of the first go to the left half, of the second to the right.
pub(crate) fn beside(left: &ImageBuf, right: &ImageBuf) -> ImageBuf {
    assert_eq!((left.width, left.height), (right.width, right.height));
    let mut out = ImageBuf::new(left.width * 2, left.height);
    let row = left.width as usize * 4;
    for (dst, (a, b)) in out.data.chunks_exact_mut(row * 2).zip(left.data.chunks_exact(row).zip(right.data.chunks_exact(row))) {
        dst[..row].copy_from_slice(a);
        dst[row..].copy_from_slice(b);
    }
    out
}

fn corners(m: &MeshData, t: u32) -> [usize; 3] {
    [0, 1, 2].map(|k| m.indices[t as usize * 3 + k] as usize)
}

fn face_normal(m: &MeshData, t: u32) -> Vec3 {
    let [a, b, c] = corners(m, t).map(|i| m.positions[i]);
    (b - a).cross(c - a)
}

/// Cut a surface into patches that each face one way.
fn cut(m: &MeshData, shell: usize, density: f32) -> Vec<Chart> {
    let n = m.indices.len() / 3;
    let key = |p: Vec3| p.to_array().map(|v| (v * 1e5).round() as i64);
    let mut edges: HashMap<[[i64; 3]; 2], Vec<u32>> = HashMap::default();
    for t in 0..n as u32 {
        let p = corners(m, t).map(|i| key(m.positions[i]));
        for k in 0..3 {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            edges.entry([a.min(b), a.max(b)]).or_default().push(t);
        }
    }
    let mut next = vec![Vec::new(); n];
    for tris in edges.values() {
        for &a in tris {
            next[a as usize].extend(tris.iter().copied().filter(|&b| b != a));
        }
    }
    for l in &mut next {
        l.sort_unstable();
        l.dedup();
    }
    let face: Vec<Vec3> = (0..n as u32).map(|t| face_normal(m, t)).collect();
    // Ribs and dents should not split a patch, so the way it faces comes from the surroundings.
    let mut broad = face.clone();
    for _ in 0..6 {
        broad = (0..n).map(|t| broad[t] + next[t].iter().map(|&b| broad[b as usize]).sum::<Vec3>() * 0.5).collect();
        for b in &mut broad {
            *b *= 0.5;
        }
    }
    const WAYS: [Vec3; 6] = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];
    let way: Vec<usize> = (0..n)
        .map(|t| {
            let (f, b) = (face[t].normalize_or(Vec3::Y), broad[t].normalize_or(Vec3::Y));
            let best = |s: &dyn Fn(Vec3) -> f32| (0..6).max_by(|&i, &j| s(WAYS[i]).total_cmp(&s(WAYS[j]))).unwrap();
            let w = best(&|d| d.dot(b));
            if WAYS[w].dot(f) > 0.3 { w } else { best(&|d| d.dot(f)) }
        })
        .collect();
    let mut done = vec![false; n];
    let mut out = Vec::new();
    for seed in 0..n {
        if done[seed] {
            continue;
        }
        done[seed] = true;
        let (mut tris, mut at) = (vec![seed as u32], 0);
        while at < tris.len() {
            for &b in &next[tris[at] as usize] {
                if !done[b as usize] && way[b as usize] == way[seed] {
                    done[b as usize] = true;
                    tris.push(b);
                }
            }
            at += 1;
        }
        let fwd = WAYS[way[seed]];
        let (right, up) = crate::cards::basis(fwd);
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for p in tris.iter().flat_map(|&t| corners(m, t)).map(|i| m.positions[i]) {
            let q = Vec3::new(p.dot(right), p.dot(up), p.dot(fwd));
            (lo, hi) = (lo.min(q), hi.max(q));
        }
        let c = (lo + hi) * 0.5;
        let half = ((hi - lo) * 0.5).truncate().max(Vec2::splat(1e-5));
        out.push(Chart { shell, tris, view: OrthoView { center: right * c.x + up * c.y + fwd * c.z, right, up, fwd, half }, density, px: (0, 0), at: (0, 0) });
    }
    out
}

/// Fill the texture as well as rows of tiles can. False when they do not fit however small they are.
fn pack_best(charts: &mut [Chart], size: usize) -> bool {
    let mut order: Vec<usize> = (0..charts.len()).collect();
    order.sort_by(|&a, &b| {
        let h = |i: usize| charts[i].view.half.y * charts[i].density;
        h(b).total_cmp(&h(a)).then(a.cmp(&b))
    });
    let mut pack = |scale: f32| {
        let (mut x, mut y, mut shelf) = (0, 0, 0);
        for &i in &order {
            let c = &mut charts[i];
            let px = |half: f32| ((half * 2.0 * scale * c.density).ceil() as usize).clamp(2, size - 2 * PAD);
            let (w, h) = (px(c.view.half.x), px(c.view.half.y));
            if x + w + 2 * PAD > size {
                (x, y, shelf) = (0, y + shelf, 0);
            }
            if y + h + 2 * PAD > size {
                return false;
            }
            (c.px, c.at) = ((w, h), (x + PAD, y + PAD));
            x += w + 2 * PAD;
            shelf = shelf.max(h + 2 * PAD);
        }
        true
    };
    let (mut lo, mut hi) = (0.01f32, 1e6f32);
    for _ in 0..30 {
        let mid = (lo * hi).sqrt();
        if pack(mid) { lo = mid } else { hi = mid }
    }
    pack(lo)
}

/// `m` with its own vertices for every patch, mapped to the texture.
fn unwrap<'a>(m: &MeshData, charts: impl Iterator<Item = &'a Chart>, size: usize, tint: Vec3) -> MeshData {
    let mut out = MeshData::default();
    let n = m.positions.len();
    for c in charts {
        let mut at: HashMap<usize, u32> = HashMap::default();
        for i in c.tris.iter().flat_map(|&t| corners(m, t)) {
            let id = *at.entry(i).or_insert_with(|| {
                let d = m.positions[i] - c.view.center;
                let q = Vec2::new(d.dot(c.view.right), d.dot(c.view.up)) / c.view.half * 0.5 + 0.5;
                let px = Vec2::new(c.at.0 as f32 + q.x * c.px.0 as f32, c.at.1 as f32 + (1.0 - q.y) * c.px.1 as f32) / size as f32;
                out.positions.push(m.positions[i]);
                out.normals.push(m.normals[i]);
                out.uvs.push(Vec2::new(px.x, 1.0 - px.y));
                out.colors.push(tint);
                out.wind_weights.push(m.wind_weights.get(i).copied().unwrap_or(0.0));
                out.mat_ids.push(1);
                if m.wind.len() == n {
                    out.wind.push(m.wind[i]);
                }
                if m.bone_ids.len() == n {
                    out.bone_ids.push(m.bone_ids[i]);
                }
                if m.bone_ids2.len() == n && m.bone_weights2.len() == n {
                    out.bone_ids2.push(m.bone_ids2[i]);
                    out.bone_weights2.push(m.bone_weights2[i]);
                }
                out.positions.len() as u32 - 1
            });
            out.indices.push(id);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An upright box, two triangles to a side.
    fn block() -> MeshData {
        let mut m = MeshData::default();
        for (n, u) in [(Vec3::X, Vec3::Y), (Vec3::NEG_X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::NEG_Y, Vec3::Z), (Vec3::Z, Vec3::Y), (Vec3::NEG_Z, Vec3::Y)] {
            let r = u.cross(n);
            let at = m.positions.len() as u32;
            for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                m.positions.push(n + r * a + u * b);
                m.normals.push(n);
                m.uvs.push(Vec2::ZERO);
                m.colors.push(Vec3::ONE);
                m.wind_weights.push(0.0);
                m.mat_ids.push(0);
            }
            m.indices.extend([0, 1, 2, 0, 2, 3].map(|i| at + i));
        }
        m
    }

    #[test]
    fn patches_cover_the_surface_without_overlapping() {
        let m = block();
        let mut charts = cut(&m, 0, 1.0);
        assert_eq!(charts.len(), 6);
        assert_eq!(charts.iter().map(|c| c.tris.len()).sum::<usize>(), 12);
        const SIZE: usize = 128;
        pack_best(&mut charts, SIZE);
        let mut used = vec![false; SIZE * SIZE];
        for c in &charts {
            for y in c.at.1 - PAD..c.at.1 + c.px.1 + PAD {
                for x in c.at.0 - PAD..c.at.0 + c.px.0 + PAD {
                    assert!(!std::mem::replace(&mut used[y * SIZE + x], true), "two patches share a texel");
                }
            }
        }
        let out = unwrap(&m, charts.iter(), SIZE, Vec3::ONE);
        assert_eq!(out.indices.len(), m.indices.len());
        assert!(out.uvs.iter().all(|uv| uv.min_element() >= 0.0 && uv.max_element() <= 1.0));
        // Every face still looks the way it did.
        for t in 0..12 {
            assert!(face_normal(&out, t).normalize().dot(out.normals[corners(&out, t)[0]]) > 0.99);
        }
    }
}
