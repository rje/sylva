//! Alpha-card foliage LODs derived from the real twig prototypes ("billboard clouds").
//!
//! Every prototype is split into spatial leaf clusters, each cluster is baked onto its own best-fit
//! plane, and every organ instance places *its own* prototype's cards with *its own* transform. The
//! canopy therefore keeps the source silhouette, density and colour instead of re-imagining them.
//!
//! Nothing here looks at species names: cluster counts come from the triangle budget, plane counts
//! from measured leaf planarity, and card size from measured projected coverage.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use crate::light::{shade, solve_light, Lit};
use crate::raster::{Piece, dilate_tile, linear_to_srgb_u8, unorm_u8, BakeMaterial, Cover, GBuffer, MipTex, OrthoView};
use crate::boughs::Plan;
use glam::{Mat3, Mat4, Vec2, Vec3};
use rayon::prelude::*;
use crate::carry::Way;
use sylva_core::wind::Address;
use sylva_core::{GeneratedAsset, ImageBuf, LodLevel, MeshData, PrototypeMesh, SpeciesRecipe};

/// Alpha-test threshold the cards are authored for.
pub const CARD_ALPHA_CUTOFF: f32 = sylva_core::ALPHA_CUTOFF;

/// One baked card in prototype space.
#[derive(Clone, Copy, Debug)]
pub struct CardQuad {
    pub center: Vec3,
    /// Half-extent vectors along the card's u and v axes.
    pub ax: Vec3,
    pub ay: Vec3,
    pub normal: Vec3,
    pub uv_min: Vec2,
    pub uv_max: Vec2,
    /// How much larger the card is than what it shows, to make up for coverage.
    pub grown: f32,
}

/// Card sets for one prototype, from finest to coarsest.
#[derive(Clone, Debug, Default)]
pub struct ProtoCards {
    pub sets: [Vec<CardQuad>; 3],
}

pub struct CardAtlas {
    pub albedo: ImageBuf,
    pub normal: ImageBuf,
    pub orm: ImageBuf,
    pub sss: ImageBuf,
    /// One entry per prototype, then one per bough template.
    pub protos: Vec<ProtoCards>,
}

/// Materials of the source geometry, shared by the card, winter-twig and small-plant bakes.
pub struct SourceTextures {
    pub bark_a: MipTex,
    pub bark_n: MipTex,
    pub bark_o: MipTex,
    pub leaf_a: MipTex,
    pub leaf_n: MipTex,
    pub leaf_o: MipTex,
    pub leaf_s: MipTex,
    accent_a: MipTex,
    accent_n: MipTex,
    accent_o: MipTex,
    accent_through: f32,
}

impl SourceTextures {
    pub fn new(asset: &GeneratedAsset) -> Self {
        let t = &asset.textures;
        Self {
            bark_a: MipTex::colour(&t.bark_albedo),
            bark_n: MipTex::new(&t.bark_normal),
            bark_o: MipTex::new(&t.bark_orm),
            leaf_a: MipTex::colour(&t.leaf_albedo),
            leaf_n: MipTex::new(&t.leaf_normal),
            leaf_o: MipTex::new(&t.leaf_orm),
            leaf_s: MipTex::new(&t.leaf_sss),
            accent_a: MipTex::colour(&t.accent_albedo),
            accent_n: MipTex::new(&t.accent_normal),
            accent_o: MipTex::new(&t.accent_orm),
            accent_through: asset.accent_through(),
        }
    }

    pub fn bark(&self, asset: &GeneratedAsset) -> BakeMaterial<'_> {
        BakeMaterial {
            albedo: Some(&self.bark_a),
            normal: Some(&self.bark_n),
            orm: Some(&self.bark_o),
            sss: None,
            tint_ref: asset.bark_tint.max(Vec3::splat(0.04)),
            tint_range: (0.025, 4.5),
            alpha_cut: 0.0,
            is_foliage: false,
            through: 0.0,
            two_sided: false,
            default_rough: asset.bark_roughness,
        }
    }

    pub fn leaf(&self, asset: &GeneratedAsset) -> BakeMaterial<'_> {
        BakeMaterial {
            albedo: Some(&self.leaf_a),
            normal: Some(&self.leaf_n),
            orm: Some(&self.leaf_o),
            sss: Some(&self.leaf_s),
            tint_ref: leaf_ref(asset),
            tint_range: (0.2, 4.2),
            alpha_cut: 0.0,
            is_foliage: true,
            through: 0.0,
            two_sided: true,
            default_rough: asset.leaf_roughness,
        }
    }

    pub fn accent(&self) -> BakeMaterial<'_> {
        BakeMaterial {
            albedo: Some(&self.accent_a),
            normal: Some(&self.accent_n),
            orm: Some(&self.accent_o),
            sss: None,
            tint_ref: Vec3::splat(sylva_core::ACCENT_REF),
            tint_range: (0.0, 4.0),
            alpha_cut: 0.0,
            is_foliage: false,
            through: self.accent_through,
            two_sided: true,
            default_rough: 0.75,
        }
    }
}

/// Vertex-colour reference that makes a card's tint ratio exactly 1.
pub fn leaf_ref(asset: &GeneratedAsset) -> Vec3 {
    asset.leaf_tint.max(Vec3::splat(0.025))
}

pub(crate) use sylva_core::instance_tint;

/// Eigenvectors (columns, ascending eigenvalue) of a symmetric 3x3 matrix by Jacobi rotation.
pub(crate) fn eigen_sym(m: Mat3) -> [Vec3; 3] {
    let mut a = m.to_cols_array_2d();
    let mut v = Mat3::IDENTITY.to_cols_array_2d();
    for _ in 0..12 {
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-12 {
                continue;
            }
            let th = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = th.signum() / (th.abs() + (th * th + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in a.iter_mut() {
                let (x, y) = (row[p], row[q]);
                row[p] = c * x - s * y;
                row[q] = s * x + c * y;
            }
            let (ps, qs) = (a[p], a[q]);
            a[p] = std::array::from_fn(|k| c * ps[k] - s * qs[k]);
            a[q] = std::array::from_fn(|k| s * ps[k] + c * qs[k]);
            for row in &mut v {
                let (x, y) = (row[p], row[q]);
                row[p] = c * x - s * y;
                row[q] = s * x + c * y;
            }
        }
    }
    let mut e: Vec<(f32, Vec3)> = (0..3).map(|i| (a[i][i], Vec3::new(v[0][i], v[1][i], v[2][i]))).collect();
    e.sort_by(|x, y| x.0.total_cmp(&y.0));
    [e[0].1, e[1].1, e[2].1]
}

pub(crate) fn outer(v: Vec3, w: f32) -> Mat3 {
    Mat3::from_cols(v * v.x * w, v * v.y * w, v * v.z * w)
}

/// Connected leaf blades of a foliage mesh: (triangle ids, area-weighted centroid, area).
pub(crate) fn leaf_components(m: &MeshData) -> Vec<(Vec<u32>, Vec3, f32)> {
    let mut parent: Vec<u32> = (0..m.positions.len() as u32).collect();
    fn find(p: &mut [u32], mut x: u32) -> u32 {
        while p[x as usize] != x {
            p[x as usize] = p[p[x as usize] as usize];
            x = p[x as usize];
        }
        x
    }
    for t in m.indices.as_chunks::<3>().0 {
        let a = find(&mut parent, t[0]);
        for &o in &t[1..] {
            let b = find(&mut parent, o);
            parent[b as usize] = a;
        }
    }
    let mut slot = vec![u32::MAX; m.positions.len()];
    let mut out: Vec<(Vec<u32>, Vec3, f32)> = Vec::new();
    for (ti, t) in m.indices.as_chunks::<3>().0.iter().enumerate() {
        let r = find(&mut parent, t[0]) as usize;
        if slot[r] == u32::MAX {
            slot[r] = out.len() as u32;
            out.push((Vec::new(), Vec3::ZERO, 0.0));
        }
        let p = [0, 1, 2].map(|k| m.positions[t[k] as usize]);
        let a = (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5;
        let c = &mut out[slot[r] as usize];
        c.0.push(ti as u32);
        c.1 += (p[0] + p[1] + p[2]) * (a / 3.0);
        c.2 += a;
    }
    for c in &mut out {
        c.1 /= c.2.max(1e-12);
    }
    out
}

/// How many separate blades and flower parts the plant has.
pub(crate) fn blade_count(asset: &GeneratedAsset) -> usize {
    let each: Vec<usize> = asset.prototypes.iter().map(|p| leaf_components(&p.foliage).len() + leaf_components(&p.accent).len()).collect();
    asset.graph.organs.proto_id.iter().filter_map(|i| each.get(i.0 as usize)).sum()
}

/// How many of the largest blades and flower parts make up nearly all of what the plant shows. Spines, hairs and the
/// small teeth along a leaf do not count.
pub(crate) fn main_blades(asset: &GeneratedAsset) -> usize {
    const NEARLY_ALL: f64 = 0.95;
    let each: Vec<Vec<f32>> = asset.prototypes.iter().map(|p| [&p.foliage, &p.accent].iter().flat_map(|m| leaf_components(m)).map(|c| c.2).collect()).collect();
    let org = &asset.graph.organs;
    let mut areas: Vec<f32> = (0..org.len())
        .filter_map(|i| each.get(org.proto_id[i].0 as usize).map(|areas| (areas, org.scale[i])))
        .flat_map(|(areas, s)| areas.iter().map(move |a| a * (s.x * s.y * s.z).abs().powf(2.0 / 3.0)))
        .collect();
    areas.sort_unstable_by(|a, b| b.total_cmp(a));
    let total: f64 = areas.iter().map(|a| f64::from(*a)).sum();
    let mut sum = 0.0;
    areas.iter().take_while(|a| { let more = sum < total * NEARLY_ALL; sum += f64::from(**a); more }).count()
}

/// Deterministic k-means over component centroids. Returns cluster centres and an assignment.
pub(crate) fn cluster(points: &[(Vec3, f32)], k: usize) -> (Vec<Vec3>, Vec<usize>) {
    let k = k.clamp(1, points.len().max(1));
    if points.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let mean = points.iter().map(|p| p.0).sum::<Vec3>() / points.len() as f32;
    let far = |c: &[Vec3]| {
        let mut best = (0usize, -1.0f32);
        for (i, p) in points.iter().enumerate() {
            let d = c.iter().map(|q| q.distance_squared(p.0)).fold(f32::INFINITY, f32::min);
            if d > best.1 {
                best = (i, d);
            }
        }
        points[best.0].0
    };
    let mut centres = vec![far(&[mean])];
    while centres.len() < k {
        let n = far(&centres);
        centres.push(n);
    }
    let nearest = |c: &[Vec3], p: Vec3| {
        let mut b = (0usize, f32::INFINITY);
        for (i, q) in c.iter().enumerate() {
            let d = q.distance_squared(p);
            if d < b.1 {
                b = (i, d);
            }
        }
        b.0
    };
    for _ in 0..8 {
        let mut acc = vec![(Vec3::ZERO, 0.0f32); centres.len()];
        for p in points {
            let a = &mut acc[nearest(&centres, p.0)];
            a.0 += p.0 * p.1;
            a.1 += p.1;
        }
        for (c, a) in centres.iter_mut().zip(&acc) {
            if a.1 > 0.0 {
                *c = a.0 / a.1;
            }
        }
    }
    let assign = points.iter().map(|p| nearest(&centres, p.0)).collect();
    (centres, assign)
}

/// What a set of cards stands for: one twig, or a group of them.
struct Subject<'a> {
    asset: &'a GeneratedAsset,
    parts: Vec<(usize, Mat4)>,
    branches: Option<&'a MeshData>,
    center: Vec3,
    /// Radius of a frame that holds it from every side.
    radius: f32,
}

impl<'a> Subject<'a> {
    fn new(asset: &'a GeneratedAsset, parts: Vec<(usize, Mat4)>, branches: Option<&'a MeshData>) -> Self {
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for (pi, xf) in &parts {
            let p = &asset.prototypes[*pi];
            // A bare winter twig is all wood.
            let m = main_mesh(p);
            let step = if parts.len() == 1 { 1 } else { (m.positions.len() / 400).max(1) };
            for q in m.positions.iter().step_by(step) {
                let q = xf.transform_point3(*q);
                (lo, hi) = (lo.min(q), hi.max(q));
            }
        }
        if lo.x > hi.x {
            (lo, hi) = (Vec3::ZERO, Vec3::ZERO);
        }
        Self { asset, parts, branches, center: (lo + hi) * 0.5, radius: (hi - lo).length() * 0.6 }
    }

    fn is_empty(&self) -> bool {
        self.radius <= 0.0
    }

    /// Its meshes, each with its place: wood, leaves, or flowers and fruit. `parts` stand in for the prototypes.
    fn meshes<'b>(&'b self, parts: &'b [PrototypeMesh]) -> Vec<(&'b MeshData, Mat4, usize)> {
        let placed = self.parts.iter().flat_map(|(pi, xf)| {
            let p = &parts[*pi];
            [(&p.wood, *xf, 0), (&p.foliage, *xf, 1), (&p.accent, *xf, 2)]
        });
        self.branches.map(|b| (b, Mat4::IDENTITY, 0)).into_iter().chain(placed).filter(|m| !m.0.is_empty()).collect()
    }

    fn draw(&self, gb: &mut GBuffer, parts: &[PrototypeMesh], mats: [&BakeMaterial; 3]) {
        gb.draw_many(&self.meshes(parts).into_iter().map(|(mesh, xf, k)| Piece { mesh, xf, tint: Vec3::ONE, mat: mats[k], sky: None }).collect::<Vec<_>>());
    }

    /// Only which pixels it covers.
    fn cover(&self, seen: &mut Cover, parts: &[PrototypeMesh]) {
        seen.draw_many(&self.meshes(parts).into_iter().map(|(m, xf, _)| (m, xf)).collect::<Vec<_>>());
    }
}

/// Light let through by a card that shows spines or hairs. It passes between them and shines on their sides, so
/// the card is lit from behind too. `match_light` sets the final amount.
const SPARSE: f32 = 0.25;

/// What decides how large a part is. A bare winter twig is all wood, and a cluster of spines all accent.
fn main_mesh(p: &PrototypeMesh) -> &MeshData {
    [&p.foliage, &p.wood, &p.accent].into_iter().find(|m| !m.is_empty()).unwrap_or(&p.foliage)
}

/// The cards of a group: its flat side, then its long side, then across it.
fn plan_group(pi: usize, s: &Subject, level: usize, cards: usize) -> Vec<CardJob> {
    // Texels for the size each level is seen at.
    let density = [0.55, 0.30, 0.16, 0.10][level];
    let mut pts = Vec::new();
    for (k, xf) in &s.parts {
        let p = &s.asset.prototypes[*k];
        for m in [&p.foliage, &p.wood, main_mesh(p)] {
            pts.extend(m.positions.iter().step_by((m.positions.len() / 300).max(1)).map(|q| xf.transform_point3(*q)));
        }
    }
    [(Vec3::Z, Vec3::Y), (Vec3::X, Vec3::Y), (Vec3::Y, Vec3::X)][..cards]
        .iter()
        .map(|&(n, along)| CardJob {
            proto: pi, set: 2, whole: true, fol: Vec::new(), wood: Vec::new(), acc: Vec::new(),
            quad: fit_quad(&pts, n, Some(along)), density, px: (0, 0), at: (0, 0),
        })
        .collect()
}

/// A card to be baked: which triangles it shows and where its plane sits.
struct CardJob {
    proto: usize,
    set: usize,
    /// Shows everything in its subject, so the lists below are not used.
    whole: bool,
    fol: Vec<u32>,
    wood: Vec<u32>,
    acc: Vec<u32>,
    quad: CardQuad,
    /// Relative texel density.
    density: f32,
    px: (usize, usize),
    at: (usize, usize),
}

/// Fit one card with plane normal `n` whose v axis follows `along` as closely as possible.
fn fit_quad(pts: &[Vec3], n: Vec3, along: Option<Vec3>) -> CardQuad {
    let (r0, u0) = crate::cards::basis(n);
    let mut best: Option<(f32, CardQuad)> = None;
    let steps = if along.is_some() { 1 } else { 12 };
    for s in 0..steps {
        let up = if let Some(a) = along {
            (a - n * a.dot(n)).normalize_or(u0)
        } else {
            let ang = s as f32 / 12.0 * std::f32::consts::PI;
            r0 * ang.sin() + u0 * ang.cos()
        };
        let right = up.cross(n).normalize_or(r0);
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &p in pts {
            let q = Vec3::new(p.dot(right), p.dot(up), p.dot(n));
            lo = lo.min(q);
            hi = hi.max(q);
        }
        let half = ((hi - lo) * 0.5).max(Vec3::splat(0.004));
        let c = (hi + lo) * 0.5;
        let area = half.x * half.y;
        if best.as_ref().is_none_or(|b| area < b.0) {
            best = Some((
                area,
                CardQuad {
                    center: right * c.x + up * c.y + n * c.z,
                    ax: right * half.x,
                    ay: up * half.y,
                    normal: n,
                    uv_min: Vec2::ZERO,
                    uv_max: Vec2::ONE,
                    grown: 1.0,
                },
            ));
        }
    }
    best.unwrap().1
}

pub(crate) fn basis(n: Vec3) -> (Vec3, Vec3) {
    let r = if n.y.abs() < 0.95 { Vec3::Y.cross(n) } else { Vec3::X.cross(n) }.normalize_or(Vec3::X);
    (r, n.cross(r).normalize_or(Vec3::Y))
}

fn tri_centroid(m: &MeshData, t: usize) -> Vec3 {
    (0..3).map(|k| m.positions[m.indices[t * 3 + k] as usize]).sum::<Vec3>() / 3.0
}

fn tri_points(m: &MeshData, tris: &[u32], out: &mut Vec<Vec3>) {
    for &t in tris {
        for k in 0..3 {
            out.push(m.positions[m.indices[t as usize * 3 + k] as usize]);
        }
    }
}

/// Best-fit plane of a triangle soup: (normal, planarity in 0.5..1).
fn best_plane(m: &MeshData, tris: &[u32]) -> (Vec3, f32) {
    let mut mean = Vec3::ZERO;
    let mut area = 0.0f32;
    let mut faces = Vec::with_capacity(tris.len());
    for &t in tris {
        let p = [0, 1, 2].map(|k| m.positions[m.indices[t as usize * 3 + k] as usize]);
        let nn = (p[1] - p[0]).cross(p[2] - p[0]) * 0.5;
        let a = nn.length();
        let c = (p[0] + p[1] + p[2]) / 3.0;
        mean += c * a;
        area += a;
        faces.push((c, nn, a));
    }
    if area <= 0.0 {
        return (Vec3::Z, 1.0);
    }
    mean /= area;
    let (mut cov, mut ncov) = (Mat3::ZERO, Mat3::ZERO);
    for (c, nn, a) in &faces {
        cov += outer(*c - mean, *a);
        ncov += outer(nn.normalize_or_zero(), *a);
    }
    let ec = eigen_sym(cov);
    let en = eigen_sym(ncov);
    let mut best = (Vec3::Z, -1.0f32);
    for d in ec.into_iter().chain(en) {
        let s = faces.iter().map(|f| f.1.dot(d).abs()).sum::<f32>() / area;
        if s > best.1 {
            best = (d, s);
        }
    }
    (best.0.normalize_or(Vec3::Z), best.1)
}

/// Principal axis of a prototype (its twig direction).
fn long_axis(pts: &[Vec3]) -> Vec3 {
    let mean = pts.iter().copied().sum::<Vec3>() / pts.len().max(1) as f32;
    let mut c = Mat3::ZERO;
    for &p in pts {
        c += outer(p - mean, 1.0);
    }
    let a = eigen_sym(c)[2];
    if a.y < 0.0 { -a } else { a }
}

/// Narrow crossed cards for a stem, one pair for each stretch that is straight enough. Nothing for the stub of a twig.
fn stem_cards(wood: &MeshData, tris: &[u32], size: f32) -> Vec<(Vec<u32>, CardQuad)> {
    let mut out = Vec::new();
    let mut todo = vec![tris.to_vec()];
    while let Some(part) = todo.pop() {
        let mut p = Vec::new();
        tri_points(wood, &part, &mut p);
        if part.len() < 2 {
            continue;
        }
        let axis = long_axis(&p);
        let (lo, hi) = p.iter().map(|q| q.dot(axis)).fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
        if hi - lo < size * 0.12 {
            continue;
        }
        let (r, _) = basis(axis);
        let pair = [r, axis.cross(r)].map(|n| fit_quad(&p, n, Some(axis)));
        // A bent stem fills little of its card: halve it.
        let bend = pair.iter().map(|q| q.ax.length() / q.ay.length()).fold(0.0, f32::max);
        if bend > 0.08 && hi - lo > size * 0.25 {
            let mid = (lo + hi) * 0.5;
            let (a, b): (Vec<u32>, Vec<u32>) = part.iter().partition(|&&t| tri_centroid(wood, t as usize).dot(axis) < mid);
            // Long triangles can all have their middle on one side. Such a piece cannot be halved and stays one card.
            if !a.is_empty() && !b.is_empty() {
                todo.extend([a, b]);
                continue;
            }
        }
        out.extend(pair.map(|q| (part.clone(), q)));
    }
    out
}

fn plan_proto(pi: usize, proto: &PrototypeMesh, counts: [usize; 2]) -> Vec<CardJob> {
    let mut jobs = Vec::new();
    let comps = leaf_components(&proto.foliage);
    let size = {
        let all = [&proto.wood, &proto.foliage, &proto.accent].into_iter().flat_map(|m| &m.positions);
        let (lo, hi) = all.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), p| (l.min(*p), h.max(*p)));
        (hi - lo).length()
    };
    let pts: Vec<(Vec3, f32)> = comps.iter().map(|c| (c.1, c.2)).collect();
    let job = |set: usize, fol: Vec<u32>, wood: Vec<u32>, acc: Vec<u32>, quad: CardQuad, density: f32| CardJob {
        proto: pi, set, whole: false, fol, wood, acc, quad, density, px: (0, 0), at: (0, 0),
    };

    for (set, &k) in counts.iter().enumerate() {
        if k == 0 {
            continue;
        }
        let (centres, assign) = cluster(&pts, k);
        if centres.is_empty() {
            continue;
        }
        let mut fol = vec![Vec::new(); centres.len()];
        for (ci, c) in comps.iter().enumerate() {
            fol[assign[ci]].extend_from_slice(&c.0);
        }
        let split = |m: &MeshData| {
            let mut out = vec![Vec::new(); centres.len()];
            for t in 0..m.indices.len() / 3 {
                let c = tri_centroid(m, t);
                let mut b = (0usize, f32::INFINITY);
                for (i, q) in centres.iter().enumerate() {
                    let d = q.distance_squared(c);
                    if d < b.1 {
                        b = (i, d);
                    }
                }
                out[b.0].push(t as u32);
            }
            out
        };
        let (wood, acc) = (split(&proto.wood), split(&proto.accent));
        // Wood that no card of leaves shows, such as the long bare stem of a grass flower.
        let mut bare: Vec<u32> = Vec::new();
        for ((f, w), a) in fol.into_iter().zip(wood).zip(acc) {
            if f.is_empty() {
                continue;
            }
            let (n, planarity) = best_plane(&proto.foliage, &f);
            let mut p = Vec::new();
            tri_points(&proto.foliage, &f, &mut p);
            tri_points(&proto.accent, &a, &mut p);
            // The plane is that of the leaves, but a card must not look down the length of what it shows, or a seed head
            // standing beside a level leaf would be laid flat.
            let axis = long_axis(&p);
            let reach = |d: Vec3| p.iter().map(|q| q.dot(d)).fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
            let len = |d: Vec3| reach(d).1 - reach(d).0;
            let turned = len(n) > len(axis) * 0.5;
            let n = if turned { (n - axis * n.dot(axis)).normalize_or(basis(axis).0) } else { n };
            let q = fit_quad(&p, n, None);
            let shown = |t: u32| {
                let d = tri_centroid(&proto.wood, t as usize) - q.center;
                d.dot(q.ax).abs() <= q.ax.length_squared() && d.dot(q.ay).abs() <= q.ay.length_squared()
            };
            bare.extend(w.iter().filter(|&&t| !shown(t)));
            // A single card only stands in for leaves that really are coplanar; otherwise cross it.
            if planarity < 0.70 || turned {
                let long = if q.ay.length_squared() > q.ax.length_squared() { q.ay } else { q.ax }.normalize();
                let n2 = long.cross(n).normalize_or(Vec3::X);
                jobs.push(job(set, f.clone(), w.clone(), a.clone(), fit_quad(&p, n2, Some(long)), 1.0));
            }
            jobs.push(job(set, f, w, a, q, 1.0));
        }
        jobs.extend(stem_cards(&proto.wood, &bare, size).into_iter().map(|(w, q)| job(set, Vec::new(), w, Vec::new(), q, 1.0)));
    }

    // Coarsest set: whole twig on up to three orthogonal planes (most important first).
    let all = |m: &MeshData| (0..(m.indices.len() / 3) as u32).collect::<Vec<u32>>();
    let (f, w, a) = (all(&proto.foliage), all(&proto.wood), all(&proto.accent));
    let mut p = Vec::new();
    tri_points(&proto.foliage, &f, &mut p);
    tri_points(&proto.accent, &a, &mut p);
    if p.is_empty() {
        tri_points(&proto.wood, &w, &mut p);
    }
    if p.is_empty() {
        return jobs;
    }
    let axis = long_axis(&p);
    let (n, _) = best_plane(&proto.foliage, &f);
    let n0 = (n - axis * n.dot(axis)).normalize_or(basis(axis).0);
    let n1 = axis.cross(n0).normalize_or(Vec3::X);
    // The first two are bent as a stem is, so they show its end as well. A flat one there would hang far below an arched frond.
    let bent = proto.stem.as_ref().is_some_and(|s| !s.fan);
    for (nn, along) in [(n0, axis), (n1, axis), (axis, n0)].into_iter().take(if bent { 2 } else { 3 }) {
        jobs.push(job(2, f.clone(), w.clone(), a.clone(), fit_quad(&p, nn, Some(along)), 0.55));
    }
    // A plume or flower without leaves has cards around its head only: its stalk needs its own.
    if f.is_empty() && !a.is_empty() {
        let (lo, hi) = p.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), q| (l.min(*q), h.max(*q)));
        let bare: Vec<u32> = w.iter().copied().filter(|t| { let c = tri_centroid(&proto.wood, *t as usize); c.cmplt(lo).any() || c.cmpgt(hi).any() }).collect();
        jobs.extend(stem_cards(&proto.wood, &bare, size).into_iter().map(|(t, q)| job(2, Vec::new(), t, Vec::new(), q, 0.55)));
    }
    jobs
}

const PAD: usize = 4;


/// Shelf-pack jobs at `scale` texels per metre. Returns false when they do not fit.
fn pack(jobs: &mut [CardJob], order: &[usize], size: usize, scale: f32) -> bool {
    let (mut x, mut y, mut shelf) = (0usize, 0usize, 0usize);
    for &i in order {
        let j = &mut jobs[i];
        let s = scale * j.density;
        let w = ((j.quad.ax.length() * 2.0 * s).ceil() as usize).clamp(8, size - 2 * PAD);
        let h = ((j.quad.ay.length() * 2.0 * s).ceil() as usize).clamp(8, size - 2 * PAD);
        let (tw, th) = (w + 2 * PAD, h + 2 * PAD);
        if x + tw > size {
            x = 0;
            y += shelf;
            shelf = 0;
        }
        if y + th > size {
            return false;
        }
        j.px = (w, h);
        j.at = (x + PAD, y + PAD);
        x += tw;
        shelf = shelf.max(th);
    }
    true
}

/// Turn baked coverage into alpha so that testing at the cutoff keeps `boost` times the true covered area.
///
/// Texels are ranked by coverage plus a little neighbourhood coverage, so a boost thickens leaves and
/// needles from their edges instead of speckling empty space.
/// See [`Ranked::alpha`].
struct Ranked {
    mean: f32,
    key: Vec<f32>,
    sorted: Vec<f32>,
}

fn rank_coverage(cov: &[f32], w: usize, h: usize) -> Ranked {
    let mean = cov.iter().sum::<f32>() / cov.len().max(1) as f32;
    if mean <= 0.0 {
        return Ranked { mean, key: cov.to_vec(), sorted: Vec::new() };
    }
    let mut key = vec![0.0f32; cov.len()];
    for y in 0..h {
        for x in 0..w {
            let (mut sum, mut n) = (0.0, 0.0);
            for dy in -2i32..=2 {
                for dx in -2i32..=2 {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 {
                        let k = 1.0 / (1 + dx * dx + dy * dy) as f32;
                        sum += cov[ny as usize * w + nx as usize] * k;
                        n += k;
                    }
                }
            }
            key[y * w + x] = cov[y * w + x] + 0.35 * sum / n;
        }
    }
    let mut sorted = key.clone();
    sorted.sort_unstable_by(|a, b| b.total_cmp(a));
    Ranked { mean, key, sorted }
}

impl Ranked {
    /// The alpha that keeps `boost` times the area.
    fn alpha(&self, boost: f32) -> Vec<f32> {
        let n = self.sorted.len();
        if n == 0 {
            return self.key.clone();
        }
        let keep = ((self.mean * boost).min(0.92) * n as f32).round() as usize;
        let k = (CARD_ALPHA_CUTOFF + 0.01) / self.sorted[keep.clamp(1, n) - 1].max(0.02);
        self.key.iter().map(|c| (c * k).min(1.0)).collect()
    }
}

/// Bake the card atlas. `counts` are the leaf-cluster counts for the two finer sets (0 = skip the set).
pub fn bake_card_atlas(asset: &GeneratedAsset, coarse: &[PrototypeMesh], src: &SourceTextures, counts: [usize; 2], plan: &Plan) -> CardAtlas {
    let boughs = &plan.templates;
    let subjects: Vec<Subject> = (0..asset.prototypes.len())
        .map(|pi| Subject::new(asset, vec![(pi, Mat4::IDENTITY)], None))
        .chain(boughs.iter().map(|b| Subject::new(asset, b.parts.clone(), Some(&b.wood))))
        .collect();
    let mut size = match asset.textures.leaf_albedo.width {
        0..=256 => 512usize,
        257..=512 => 1024,
        513..=2048 => 2048,
        _ => 4096,
    };
    let mut jobs: Vec<CardJob> = asset
        .prototypes
        .par_iter()
        .enumerate()
        // Where every level draws groups, cards of single parts would only take up room.
        .filter(|_| plan.levels.iter().any(|l| l.is_empty()))
        .flat_map_iter(|(pi, p)| plan_proto(pi, p, counts))
        .collect();
    let twigs = asset.prototypes.len();
    jobs.par_extend(subjects[twigs..].par_iter().enumerate().flat_map_iter(|(k, s)| plan_group(twigs + k, s, boughs[k].level, boughs[k].cards)));
    let mut order: Vec<usize> = (0..jobs.len()).collect();
    order.sort_by(|&a, &b| {
        let h = |i: usize| jobs[i].quad.ay.length() * jobs[i].density;
        h(b).total_cmp(&h(a)).then(a.cmp(&b))
    });
    let (mut lo, mut hi) = (1.0f32, 4000.0f32);
    // With many cards a small atlas has no room for all of them, however small they are drawn.
    while !pack(&mut jobs, &order, size, lo) {
        size *= 2;
    }
    for _ in 0..18 {
        let mid = (lo * hi).sqrt();
        if pack(&mut jobs, &order, size, mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    pack(&mut jobs, &order, size, lo);

    let (bark, leaf, accent) = (src.bark(asset), src.leaf(asset), src.accent());
    let tiles: Vec<_> = jobs
        .par_iter()
        .map(|j| {
            let q = &j.quad;
            let view = OrthoView {
                center: q.center,
                right: q.ax.normalize(),
                up: q.ay.normalize(),
                fwd: q.normal,
                half: Vec2::new(q.ax.length(), q.ay.length()),
            };
            let mut gb = GBuffer::new(j.px.0, j.px.1, 3, view);
            if j.whole {
                subjects[j.proto].draw(&mut gb, &asset.prototypes, [&bark, &leaf, &accent]);
            } else {
                let proto = &asset.prototypes[j.proto];
                gb.draw(&proto.wood, Some(&j.wood), Mat4::IDENTITY, Vec3::ONE, &bark);
                gb.draw(&proto.foliage, Some(&j.fol), Mat4::IDENTITY, Vec3::ONE, &leaf);
                gb.draw(&proto.accent, Some(&j.acc), Mat4::IDENTITY, Vec3::ONE, &accent);
            }
            gb.apply_cavity_ao(q.ax.length().min(q.ay.length()) * 0.4, 0.75);
            gb.resolve()
        })
        .collect();

    let blank = |c: [u8; 4]| {
        let mut b = ImageBuf::new(size as u32, size as u32);
        for p in b.data.as_chunks_mut::<4>().0 {
            p.copy_from_slice(&c);
        }
        b
    };
    let fill = asset.leaf_tint;
    let mut albedo = blank([linear_to_srgb_u8(fill.x), linear_to_srgb_u8(fill.y), linear_to_srgb_u8(fill.z), 0]);
    let mut normal = blank([128, 128, 255, 255]);
    let mut orm = blank([255, unorm_u8(asset.leaf_roughness), 0, 255]);
    let mut sss = blank([0, 0, 0, 255]);
    let mut protos = vec![ProtoCards::default(); subjects.len()];
    for (j, tile) in jobs.iter_mut().zip(&tiles) {
        let (w, h) = j.px;
        let (r, u, n) = (j.quad.ax.normalize(), j.quad.ay.normalize(), j.quad.normal);
        let sparse = j.proto >= twigs && boughs[j.proto - twigs].sparse;
        // The dilated rectangle includes the padding so neighbouring tiles never bleed in.
        let rect = (j.at.0 - PAD, j.at.1 - PAD, w + 2 * PAD, h + 2 * PAD);
        let mut covered = vec![false; rect.2 * rect.3];
        for y in 0..h {
            for x in 0..w {
                let Some(p) = &tile[y * w + x] else { continue };
                let i = ((j.at.1 + y) * size + j.at.0 + x) * 4;
                // Leaves on one card cannot shadow each other at runtime, so that part is baked in.
                // `match_brightness` then scales each set to the twig's measured brightness.
                let c = p.albedo * p.ao.sqrt();
                albedo.data[i] = linear_to_srgb_u8(c.x);
                albedo.data[i + 1] = linear_to_srgb_u8(c.y);
                albedo.data[i + 2] = linear_to_srgb_u8(c.z);
                // The plain average of the leaves under the texel, not made unit length (see `mean_sun`).
                let nn = Vec3::new(p.normal.dot(r), p.normal.dot(u), p.normal.dot(n).max(0.05)) * p.coherence * 0.5 + 0.5;
                normal.data[i..i + 3].copy_from_slice(&[unorm_u8(nn.x), unorm_u8(nn.y), unorm_u8(nn.z)]);
                orm.data[i] = unorm_u8(p.ao);
                orm.data[i + 1] = unorm_u8(p.rough);
                orm.data[i + 2] = 0;
                sss.data[i..i + 3].fill(unorm_u8(if sparse { SPARSE } else { p.sss * p.thin }));
                covered[(y + PAD) * rect.2 + x + PAD] = true;
            }
        }
        for img in [&mut albedo, &mut normal, &mut orm, &mut sss] {
            dilate_tile(img, &mut covered.clone(), rect);
        }
        let s = 1.0 / size as f32;
        j.quad.uv_min = Vec2::new(j.at.0 as f32 * s, 1.0 - (j.at.1 + h) as f32 * s);
        j.quad.uv_max = Vec2::new((j.at.0 + w) as f32 * s, 1.0 - j.at.1 as f32 * s);
        protos[j.proto].sets[j.set].push(j.quad);
    }

    let mut atlas = CardAtlas { albedo, normal, orm, sss, protos };
    let cov: Vec<Vec<f32>> = tiles.iter().map(|t| t.iter().map(|p| p.map_or(0.0, |r| r.coverage)).collect()).collect();
    calibrate_coverage(&subjects, coarse, &mut atlas, &jobs, &cov);
    match_brightness(asset, &subjects, coarse, src, &mut atlas, &jobs);
    // The finer sets are made leaf by leaf. A part without leaves, such as a spike of flowers, is drawn whole in them.
    for p in &mut atlas.protos[..twigs] {
        for set in (0..2).filter(|&s| counts[s] > 0) {
            if p.sets[set].is_empty() {
                p.sets[set] = p.sets[2].clone();
            }
        }
    }
    atlas
}

/// Make every card set cover as much screen as the real twig, averaged over many directions.
///
/// Flat cards seen obliquely cover less than the 3D twig they replace. Alpha is widened first (keeps the
/// silhouette in place); whatever is still missing is made up by scaling the cards slightly.
fn calibrate_coverage(subjects: &[Subject], coarse: &[PrototypeMesh], atlas: &mut CardAtlas, jobs: &[CardJob], cov: &[Vec<f32>]) {
    const DIRS: usize = 10;
    let n = subjects.len();
    let measure = |pi: usize, draw: &dyn Fn(&mut Cover)| -> f32 {
        let (center, r) = (subjects[pi].center, subjects[pi].radius);
        let mut hit = 0usize;
        for d in 0..DIRS {
            let y = 1.0 - 2.0 * (d as f32 + 0.5) / DIRS as f32;
            let (sa, ca) = (d as f32 * 2.399_963).sin_cos();
            let s = (1.0 - y * y).sqrt();
            let fwd = Vec3::new(ca * s, y, sa * s);
            let (right, up) = basis(fwd);
            let mut seen = Cover::new(160, OrthoView { center, right, up, fwd, half: Vec2::splat(r) });
            draw(&mut seen);
            hit += seen.count();
        }
        hit.max(1) as f32
    };
    let truth: Vec<f32> = (0..n)
        .into_par_iter()
        .map(|pi| {
            if subjects[pi].is_empty() {
                return 0.0;
            }
            // Cards show the whole twig, so compare against the whole twig.
            measure(pi, &|seen| subjects[pi].cover(seen, coarse))
        })
        .collect();
    let mut boost = vec![[1.0f32; 3]; n];
    let size = atlas.albedo.width as usize;
    let ranked: Vec<Ranked> = jobs.par_iter().zip(cov).map(|(j, c)| rank_coverage(c, j.px.0, j.px.1)).collect();
    const ROUNDS: usize = 4;
    for round in 0..ROUNDS {
        let alphas: Vec<Vec<f32>> = jobs
            .par_iter()
            .zip(&ranked)
            .map(|(j, r)| r.alpha(boost[j.proto][j.set]))
            .collect();
        for (j, al) in jobs.iter().zip(&alphas) {
            for (i, a) in al.iter().enumerate() {
                let (x, y) = (j.at.0 + i % j.px.0, j.at.1 + i / j.px.0);
                atlas.albedo.data[(y * size + x) * 4 + 3] = unorm_u8(*a);
            }
        }
        let tex = MipTex::cutout(&atlas.albedo);
        let ratio: Vec<[f32; 3]> = (0..n)
            .into_par_iter()
            .map(|pi| {
                [0, 1, 2].map(|si| {
                    let set = &atlas.protos[pi].sets[si];
                    if set.is_empty() || truth[pi] <= 0.0 {
                        return 1.0;
                    }
                    let mut m = MeshData::default();
                    for q in set {
                        push_quad(&mut m, q, &Strips::one(), Mat4::IDENTITY, 1.0, Vec3::ONE, (0, 0, 1.0), |_, _| Address::STILL);
                    }
                    truth[pi] / measure(pi, &|seen| seen.draw(&m, Some((&tex, CARD_ALPHA_CUTOFF)), false))
                })
            })
            .collect();
        for pi in 0..n {
            for si in 0..3 {
                if round + 1 < ROUNDS {
                    boost[pi][si] = (boost[pi][si] * ratio[pi][si]).clamp(0.6, 3.0);
                } else {
                    let k = ratio[pi][si].sqrt().clamp(0.85, 1.30);
                    for q in &mut atlas.protos[pi].sets[si] {
                        q.ax *= k;
                        q.ay *= k;
                        q.grown *= k;
                    }
                }
            }
        }
    }
}

/// Mean light from whatever `draw` puts in front of the camera, with real shadows: seen from the sun's side, then against
/// the light, each split as [`shade`] does.
fn lit_brightness(center: Vec3, r: f32, res: usize, draw: &dyn Fn(&mut GBuffer)) -> [Vec3; 2] {
    // Shadow resolution stays fixed; only the viewed resolution changes.
    const N: usize = 160;
    let (mut sum, mut hits) = ([Vec3::ZERO; 2], [0.0f32; 2]);
    for k in 0..3 {
        let (s, c) = (k as f32 * 2.1).sin_cos();
        let sun = Vec3::new(s * 0.7, 0.75, c * 0.7).normalize();
        let (r0, u0) = basis(sun);
        let mut depth = GBuffer::new(N, N, 1, OrthoView { center, right: r0, up: u0, fwd: sun, half: Vec2::splat(r) });
        draw(&mut depth);
        for v in 0..2usize {
            let (s, c) = (k as f32 * 2.1 + 0.8 + v as f32 * 2.2).sin_cos();
            let fwd = Vec3::new(s, 0.25, c).normalize();
            let (right, up) = basis(fwd);
            let mut gb = GBuffer::new(res, res, 1, OrthoView { center, right, up, fwd, half: Vec2::splat(r) });
            draw(&mut gb);
            for (i, p) in gb.px.iter().enumerate() {
                if !p.z.is_finite() {
                    continue;
                }
                let sx = ((i % res) as f32 + 0.5) / res as f32 * 2.0 - 1.0;
                let sy = 1.0 - ((i / res) as f32 + 0.5) / res as f32 * 2.0;
                let q = right * (sx * r) + up * (sy * r) + fwd * p.z;
                let tx = (((q.dot(r0) / r * 0.5 + 0.5) * N as f32) as usize).min(N - 1);
                let ty = (((0.5 - q.dot(u0) / r * 0.5) * N as f32) as usize).min(N - 1);
                let lit = if depth.px[ty * N + tx].z > q.dot(sun) + r * 0.025 { 0.0 } else { 1.0 };
                let s = Lit { albedo: p.albedo, normal: p.normal, ao: p.ao, rough: p.rough, sss: p.sss, foliage: p.foliage, sun: lit, sky: [1.0; 2] };
                sum[v] += shade(&s, fwd, sun).lumas();
                hits[v] += 1.0;
            }
        }
    }
    [sum[0] / hits[0].max(1.0), sum[1] / hits[1].max(1.0)]
}

/// Scale each card tile's albedo so a lit card set is as bright as the lit 3D twig.
fn match_brightness(asset: &GeneratedAsset, subjects: &[Subject], coarse: &[PrototypeMesh], src: &SourceTextures, atlas: &mut CardAtlas, jobs: &[CardJob]) {
    let (bark, leaf, accent) = (src.bark(asset), src.leaf(asset), src.accent());
    let (ta, tn, to, ts) = (MipTex::colour(&atlas.albedo), MipTex::new(&atlas.normal), MipTex::new(&atlas.orm), MipTex::new(&atlas.sss));
    let card = BakeMaterial {
        albedo: Some(&ta), normal: Some(&tn), orm: Some(&to), sss: Some(&ts), alpha_cut: CARD_ALPHA_CUTOFF, tint_ref: Vec3::ONE, ..leaf
    };
    let masks = atlas.sss.data.as_chunks::<4>().0.iter().zip(atlas.albedo.data.as_chunks::<4>().0).filter(|(_, a)| a[3] >= 128);
    let most = crate::light::headroom(masks.map(|(m, _)| m[0] as f32 / 255.0)).clamp(0.6, 1.8);
    let gain: Vec<[(f32, f32); 3]> = (0..subjects.len())
        .into_par_iter()
        .map(|pi| {
            let s = &subjects[pi];
            if s.is_empty() {
                return [(1.0, 1.0); 3];
            }
            let (c, r) = (s.center, s.radius);
            let truth = lit_brightness(c, r, 160, &|gb| s.draw(gb, coarse, [&bark, &leaf, &accent]));
            [0, 1, 2].map(|si| {
                let set = &atlas.protos[pi].sets[si];
                if set.is_empty() {
                    return (1.0, 1.0);
                }
                let mut m = MeshData::default();
                for q in set {
                    push_quad(&mut m, q, &Strips::one(), Mat4::IDENTITY, 1.0, Vec3::ONE, (0, 0, 1.0), |_, _| Address::STILL);
                }
                let got = lit_brightness(c, r, 160, &|gb| gb.draw(&m, None, Mat4::IDENTITY, Vec3::ONE, &card));
                // Whole-twig cards also lose the shadows between clusters: measured at about 5 %.
                // Bigger cards shade each other more deeply than the twigs they stand for would.
                let deep = 0.04 * (s.parts.len() as f32).ln();
                let want = truth.map(|t| t.element_sum() * ([1.0, 0.98, 0.95][si] + deep));
                // Single twigs already agree from both sides.
                let range = if s.parts.len() > 1 { (0.6, most) } else { (1.0, 1.0) };
                let (k, through) = solve_light(&want, &got, range);
                (k.clamp(0.35, 1.45), through)
            })
        })
        .collect();
    let size = atlas.albedo.width as usize;
    let lut: Vec<f32> = (0..256).map(|v| crate::raster::srgb_to_linear(v as u8)).collect();
    for j in jobs {
        let (k, through) = gain[j.proto][j.set];
        for y in j.at.1 - PAD..j.at.1 + j.px.1 + PAD {
            for x in j.at.0 - PAD..j.at.0 + j.px.0 + PAD {
                let i = (y * size + x) * 4;
                for c in &mut atlas.albedo.data[i..i + 3] {
                    *c = linear_to_srgb_u8(lut[*c as usize] * k);
                }
                for c in &mut atlas.sss.data[i..i + 3] {
                    *c = (*c as f32 * through).round().min(255.0) as u8;
                }
            }
        }
    }
}

/// Fraction of a fixed frame covered by `mesh` over a few horizontal and elevated views.
fn tree_coverage(mesh: &MeshData, tex: &MipTex, center: Vec3, r: f32, px: usize, cards: bool) -> f32 {
    level_coverage(mesh, tex, center, r, px, cards, &SIDES)
}

/// `cards` counts only what the cards show, leaving out the body behind them.
fn level_coverage(mesh: &MeshData, tex: &MipTex, center: Vec3, r: f32, px: usize, cards: bool, views: &[Vec3]) -> f32 {
    let (bark, fol) = (crate::lod::no_cards(mesh), mesh.split_by_material(1));
    // A quarter of a million pixels say enough. In larger pictures the rest are left out, but those that count keep their real size.
    let every = px.div_ceil(500);
    let seen: Vec<(usize, usize)> = views
        .par_iter()
        .map(|fwd| {
            let fwd = fwd.normalize();
            let (right, up) = basis(fwd);
            let mut seen = Cover::sparse(px, every, OrthoView { center, right, up, fwd, half: Vec2::splat(r) });
            seen.draw(&bark, None, cards);
            seen.draw(&fol, Some((tex, CARD_ALPHA_CUTOFF)), false);
            (seen.count(), seen.pixels())
        })
        .collect();
    (seen.iter().map(|s| s.0).sum::<usize>() as f32 / seen[0].1 as f32).max(1e-6)
}

/// How much of what one sees of the plant from the side is its body, with everything else taken off.
pub(crate) fn body_share(asset: &GeneratedAsset, center: Vec3, r: f32) -> f32 {
    const PX: usize = 300;
    let seen = |fwd: &Vec3| {
        let fwd = fwd.normalize();
        let (right, up) = basis(fwd);
        let mut seen = Cover::new(PX, OrthoView { center, right, up, fwd, half: Vec2::splat(r) });
        seen.draw(&asset.skeleton_mesh, None, false);
        seen.count()
    };
    SIDES.iter().map(seen).sum::<usize>() as f32 / (PX * PX) as f32 / true_coverage(asset, &asset.prototypes, center, r, PX, false, &SIDES)
}

/// The same for the real plant.
fn true_coverage(asset: &GeneratedAsset, parts: &[PrototypeMesh], center: Vec3, r: f32, px: usize, cards: bool, views: &[Vec3]) -> f32 {
    (views.iter().map(|v| cover_plant(asset, parts, center, r, px, cards, v).into_iter().filter(|c| *c).count()).sum::<usize>() as f32 / (px * px) as f32).max(1e-6)
}

/// Which pixels of a square view the plant covers. With `cards` the body covers nothing, but hides what is behind it.
fn cover_plant(asset: &GeneratedAsset, parts: &[PrototypeMesh], center: Vec3, r: f32, px: usize, cards: bool, fwd: &Vec3) -> Vec<bool> {
    let fwd = fwd.normalize();
    let (right, up) = basis(fwd);
    let seen = crate::raster::plant_visibility(asset, parts, center, r, (right, up, fwd), px, true);
    seen.iter().map(|s| s.z.is_finite() && !(cards && s.organ == u32::MAX)).collect()
}

/// How two coverages, from the side and from above, answer to the sizes of the upright and the level cards, all as logarithms.
/// Leaves hide each other, so twice the area rarely shows twice as much; how much more it does show is learnt on the way.
struct Response {
    /// Change of (side, above) with each size.
    slope: glam::Mat2,
    last: Option<(Vec2, Vec2)>,
}

impl Default for Response {
    fn default() -> Self {
        Self { slope: glam::Mat2::from_diagonal(Vec2::splat(1.2)), last: None }
    }
}

impl Response {
    /// How to change the sizes `at`, where the coverages are `off`, to bring those to 0.
    fn next(&mut self, at: Vec2, off: Vec2) -> Vec2 {
        if let Some((a, o)) = self.last {
            let (step, miss) = (at - a, off - o - self.slope * (at - a));
            if step.length_squared() > 1e-6 {
                self.slope += glam::Mat2::from_cols(miss * step.x, miss * step.y) * (1.0 / step.length_squared());
            }
        }
        self.last = Some((at, off));
        // Damped least squares: what hardly answers is hardly moved.
        let turned = self.slope.transpose();
        let held = turned * self.slope + glam::Mat2::from_diagonal(Vec2::splat(0.01));
        (held.inverse() * (turned * -off)).clamp(Vec2::splat(-0.3), Vec2::splat(0.3))
    }
}

/// Directions a crown's coverage is matched from.
const SIDES: [Vec3; 3] = [Vec3::new(1.0, 0.08, 0.0), Vec3::new(-0.5885, 0.26, 0.8085), Vec3::new(-0.3073, 0.44, -0.9516)];
/// Views well above the horizon.
const ABOVE: [Vec3; 2] = [Vec3::new(0.4, 0.92, 0.0), Vec3::new(-0.3, 0.84, 0.45)];

/// A line across a card, from `lo` to `hi` of its half width, at `t` of its half length. The card is folded there.
#[derive(Clone, Copy, Debug)]
struct Rung {
    t: f32,
    lo: f32,
    hi: f32,
    /// Metres off the card's plane.
    lift: f32,
    /// Set on a card that follows a stem.
    held: Option<Address>,
}

/// The lines that cut a card into strips, whether they follow each other along its `ax`, and how much wider the card may get.
struct Strips(Vec<Rung>, bool, f32);

impl Strips {
    fn flat(cuts: usize, sideways: bool) -> Self {
        let at = |k: usize| Rung { t: k as f32 / cuts as f32 * 2.0 - 1.0, lo: -1.0, hi: 1.0, lift: 0.0, held: None };
        Self((0..=cuts).map(at).collect(), sideways, f32::INFINITY)
    }

    fn one() -> Self {
        Self::flat(1, false)
    }
}

/// Whether a card runs along the stem on its way `long`, half its length: beside the stem's whole line and close to the part it is level with.
fn follows(way: &Way, q: &CardQuad, long: Vec3) -> bool {
    let size = q.ax.length() + q.ay.length();
    way.beside(long) && [-1.0, 0.0, 1.0].into_iter().all(|t| {
        let p = q.center + long * t;
        way.level(p, long.normalize()).0.distance(p) <= size
    })
}

/// Into how many strips a card has to be cut to stay within `metres` of what carries it in the wind, and in which direction.
/// A twig's card turns as one.
fn cuts(way: &Way, q: &CardQuad, metres: f32) -> (usize, bool) {
    let run = |a: Vec3| {
        let ends = [q.center - a / q.grown, q.center + a / q.grown];
        let [from, to] = if follows(way, q, a / q.grown) { ends.map(|p| way.level(p, a).1.g) } else { ends.map(|p| way.at(p).g) };
        (to - from).abs()
    };
    let (x, y) = (run(q.ax), run(q.ay));
    let sideways = if follows(way, q, q.ax / q.grown) != follows(way, q, q.ay / q.grown) { follows(way, q, q.ax / q.grown) } else { x > y };
    (((if sideways { x } else { y } / way.span(metres)).ceil() as usize).max(1), sideways)
}

/// A card along a stem lies on it like a ribbon: folded as the stem is, and only as wide as what grows on it. Flat, its far corners
/// would be so far from the stem that they stretch when it bends.
fn ribbon(way: &Way, points: &[Vec3], q: &CardQuad, (cuts, sideways): (usize, bool), most: usize) -> Strips {
    /// Of the 5 % that gate 15 allows.
    const MOST: f32 = 0.042;
    let (long, wide) = if sideways { (q.ax / q.grown, q.ay / q.grown) } else { (q.ay / q.grown, q.ax / q.grown) };
    if !follows(way, q, long) {
        return Strips::flat(cuts, sideways);
    }
    let side = |p: Vec3| (p - q.center).dot(wide) / wide.length_squared();
    let mut strips = Strips::flat(cuts, sideways);
    for r in &mut strips.0 {
        let flat = q.center + long * r.t;
        let (on, held) = way.level(flat, long.normalize());
        (r.lo, r.hi, r.lift, r.held) = (side(on), side(on), (on - flat).dot(q.normal), Some(held));
    }
    let (mut lo, mut hi) = (0.0f32, 0.0f32);
    for p in points {
        let t = (*p - q.center).dot(long) / long.length_squared();
        if t.abs() <= 1.0 {
            let at = (t + 1.0) * 0.5 * cuts as f32;
            let k = (at as usize).min(cuts - 1);
            let off = side(*p) - (strips.0[k].lo + (strips.0[k + 1].lo - strips.0[k].lo) * (at - k as f32));
            (lo, hi) = (lo.min(off), hi.max(off));
        }
    }
    for r in &mut strips.0 {
        (r.lo, r.hi) = ((r.lo + lo).clamp(-1.0, 1.0), (r.hi + hi).clamp(-1.0, 1.0));
        if r.hi - r.lo < 0.1 {
            (r.lo, r.hi) = (-1.0, 1.0);
        }
    }
    // How much the edges of a strip stretch when the stem bends: as far as its ends turn apart, about the part of the stem between them.
    // Where the stem turns sharply that lies off the middle of a long strip. And a stem that rises and droops is level with the card
    // twice, so from one line to the next the card may change sides and leave out the arch.
    let strain = |w: &[Rung]| {
        let at = |r: &Rung, x: f32| q.center + long * r.t + wide * (x * q.grown) + q.normal * r.lift;
        let (a, b) = w[0].held.zip(w[1].held).map_or((0.0, 0.0), |(a, b)| (a.g, b.g));
        let on = way.on(0.5 * (a + b));
        let edge = |a: Vec3, b: Vec3| (0.5 * (a + b)).distance(on) / a.distance(b).max(1e-6);
        (a - b).abs() * sylva_core::wind::LIMB_LIMIT * edge(at(&w[0], w[0].lo), at(&w[1], w[1].lo)).max(edge(at(&w[0], w[0].hi), at(&w[1], w[1].hi)))
    };
    let worst = |s: &Strips| s.0.windows(2).map(strain).fold(1e-6, f32::max);
    if cuts < most && worst(&strips) > 0.036 {
        return ribbon(way, points, q, (cuts + 1, sideways), most);
    }
    // What still stretches too much is shared with the lines beside it. They then hold together, but move a little less like the stem.
    // A broad tuft on a short stem can do that well. A long frond would be seen to change its place from one level to the next.
    let gives = if (hi - lo) * wide.length() > 0.8 * long.length() { 0.03 } else { 0.08 };
    for _ in 0..40 {
        if worst(&strips) <= gives {
            break;
        }
        for k in 0..cuts {
            let much = 1.0 - gives / strain(&strips.0[k..k + 2]).max(gives);
            let [a, b] = [k, k + 1].map(|k| strips.0[k].held.map_or(0.0, |h| h.g));
            // A foot stays on what carries it.
            let share = if a < 0.02 { 0.0 } else if b < 0.02 { 1.0 } else { 0.5 };
            let set = |r: &mut Rung, g: f32| r.held = Some(Address::new(0, g, 0.0));
            set(&mut strips.0[k], a + (b - a) * much * share);
            set(&mut strips.0[k + 1], b - (b - a) * much * (1.0 - share));
        }
    }
    strips.2 = (MOST / worst(&strips)).max(1.0);
    strips
}

/// A card that does not follow its stem is held at each corner by the nearest place on it. Where the stem arches, those lie far apart,
/// and the card would stretch. Its corners then move closer together on the stem: about which place, and to what share.
fn eased(way: &Way, q: &CardQuad, Strips(rungs, sideways, _): &Strips, grow: f32) -> (f32, f32) {
    /// Of the 5 % that gate 15 allows.
    const MOST: f32 = 0.042;
    if !way.bends() {
        return (0.0, 1.0);
    }
    let at = |r: &Rung, side: f32| {
        let (x, y) = if *sideways { (r.t, side) } else { (side, r.t) };
        let p = q.center + (q.ax * x + q.ay * y) * grow;
        (p, way.at(p).g)
    };
    let lines: Vec<[(Vec3, f32); 2]> = rungs.iter().map(|r| [at(r, -1.0), at(r, 1.0)]).collect();
    let strain = |(a, g): (Vec3, f32), (b, h): (Vec3, f32)| {
        (g - h).abs() * sylva_core::wind::LIMB_LIMIT * (0.5 * (a + b)).distance(way.on(0.5 * (g + h))) / a.distance(b).max(1e-6)
    };
    let across = lines.iter().map(|l| strain(l[0], l[1]));
    let along = lines.windows(2).flat_map(|w| [(0, 0), (1, 1), (0, 1), (1, 0)].map(|(i, k)| strain(w[0][i], w[1][k])));
    let worst = across.chain(along).fold(0.0, f32::max);
    if worst <= MOST {
        return (0.0, 1.0);
    }
    let all = || lines.iter().flatten().map(|l| l.1);
    // A foot stays on what carries it.
    let foot = all().fold(1.0, f32::min);
    (if foot < 0.02 { foot } else { all().sum::<f32>() / (2 * lines.len()) as f32 }, MOST / worst)
}

/// How far a level's cards may stray from the real motion, in metres: 0.6 px at the size where the level takes over, of the 1 px that
/// gate 15 allows. The finest level is compared with the next at that one's size.
pub(crate) fn stray(level: usize, graph: &sylva_core::PlantGraph) -> f32 {
    0.6 * graph.height() / (1080.0 * graph.lod_sizes()[level.max(1)])
}

/// Append one card, two triangles to a strip. `held` says what carries a point, for a rung that does not know it.
#[allow(clippy::too_many_arguments)]
fn push_quad(m: &mut MeshData, q: &CardQuad, Strips(rungs, sideways, widest): &Strips, xf: Mat4, scale: f32, color: Vec3, bone: (u16, u16, f32), held: impl Fn(Vec3, Option<Address>) -> Address) {
    let b = m.positions.len() as u32;
    // A card along a stem keeps the stem's length. Longer, its end would swing about a tip far below it.
    let ribbon = rungs[0].held.is_some();
    let size = |a: Vec3, long: bool| if ribbon && long { a / q.grown } else { a * scale.min(*widest) };
    let (ax, ay) = (size(q.ax, *sideways), size(q.ay, !*sideways));
    let n = (Mat3::from_mat4(xf).inverse().transpose() * q.normal).normalize_or(Vec3::Y);
    for (line, r) in rungs.iter().enumerate() {
        for s in if line == 0 { [-1.0, 1.0] } else { [1.0, -1.0] } {
            let side = |s: f32| if s < 0.0 { r.lo } else { r.hi };
            let (x, y) = if *sideways { (r.t, side(-s)) } else { (side(s), r.t) };
            let p = q.center + ax * x + ay * y + q.normal * r.lift;
            m.positions.push(xf.transform_point3(p));
            m.normals.push(n);
            m.uvs.push(q.uv_min + (q.uv_max - q.uv_min) * (Vec2::new(x, y) * 0.5 + 0.5));
            m.colors.push(color);
            m.wind_weights.push((0.55 + 0.35 * p.length()).clamp(0.0, 1.0));
            m.wind.push(held(p, r.held));
            m.mat_ids.push(1);
            m.bone_ids.push(bone.0);
            m.bone_ids2.push(bone.1);
            m.bone_weights2.push(bone.2);
        }
    }
    for k in 0..rungs.len() as u32 - 1 {
        let (l0, r0) = if k == 0 { (b, b + 1) } else { (b + 2 * k + 1, b + 2 * k) };
        let (l1, r1) = (b + 2 * k + 3, b + 2 * k + 2);
        m.indices.extend_from_slice(&[l0, r0, r1, l0, r1, l1]);
    }
}

/// Triangle budgets for LOD0..LOD3.
pub fn lod_budgets(asset: &GeneratedAsset) -> [usize; 4] {
    // Big canopies legitimately need more cards; keep the range tight so budgets stay predictable.
    let k = (asset.graph.organs.len() as f32 / 2000.0).sqrt().clamp(0.8, 1.4);
    let eff = asset.effective_triangles().max(400);
    [48_000.0, 18_000.0, 8_000.0, 4_000.0].map(|b: f32| ((b * k) as usize).min(eff))
}

/// Share of each level's triangles that may go to bark.
const BARK_SHARE: [f32; 4] = [0.34, 0.32, 0.26, 0.22];

/// The same for a plant that is all body, such as a cactus.
pub(crate) const BODY_SHARE: f32 = 0.6;

/// Cards each level can draw beside its bark, or beside its body if the plant is all body.
pub fn card_budgets(asset: &GeneratedAsset, all_body: bool) -> [usize; 4] {
    let b = lod_budgets(asset);
    [0, 1, 2, 3].map(|l| (b[l] as f32 * (1.0 - if all_body { BODY_SHARE } else { BARK_SHARE[l] }) * 0.5) as usize)
}

/// Cluster counts per prototype affordable at LOD0 and LOD1.
pub fn cluster_counts(asset: &GeneratedAsset) -> [usize; 2] {
    let b = lod_budgets(asset);
    let n = asset.graph.organs.len().max(1);
    // Assume ~1.6 cards per cluster (some are crossed) and ~30% of the budget spent on bark.
    let k = |budget: usize| (budget as f32 * 0.7 / (n as f32 * 2.0 * 1.6)) as usize;
    let k0 = k(b[0]).clamp(2, 14);
    let k1 = k(b[1]);
    [k0, if k1 >= 3 { k1.min(k0) } else { 0 }]
}

/// Part of the crown, from its middle, that LOD0 is matched on.
const CLOSE: f32 = 0.4;

/// Build the LOD0..LOD3 meshes from baked cards plus tapered branch tubes.
pub fn build_card_lods(asset: &GeneratedAsset, parts: &[PrototypeMesh], recipe: Option<&SpeciesRecipe>, atlas: &CardAtlas, boughs: &Plan, all_body: bool) -> Vec<LodLevel> {
    let org = &asset.graph.organs;
    let n_all = org.len();
    let reference = leaf_ref(asset);
    // Interior organs go first when a level has to drop some; hashing keeps the thinning even.
    let mut order: Vec<usize> = (0..n_all).collect();
    let key = |i: usize| {
        let h = (org.lineage[i].0.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f32 / (1u64 << 24) as f32;
        org.occlusion_rank[i] * 0.45 + h * 0.55
    };
    // A coarser level draws a card for every bough. One twig of each stays, or leaves would appear where a finer level has none.
    let mut leads = vec![false; n_all];
    boughs.levels.iter().find(|l| !l.is_empty()).into_iter().flatten().for_each(|g| leads[g.lead] = true);
    order.sort_by(|&a, &b| leads[b].cmp(&leads[a]).then(key(b).total_cmp(&key(a))).then(a.cmp(&b)));
    let big = crate::lod::big_pieces(asset);
    order.retain(|&i| !big[i] || asset.graph.branches.len() > 1);
    let n_org = order.len();

    // (max branch order, sides trunk/bough/branch, axial step) from fine to coarse.
    type BarkCfg = (u8, [usize; 3], usize);
    const BARK: [BarkCfg; 8] = [
        (9, [18, 9, 4], 1),
        (3, [14, 7, 4], 1),
        (3, [12, 6, 3], 1),
        (2, [10, 6, 3], 1),
        (2, [8, 5, 3], 2),
        (2, [7, 4, 3], 3),
        (1, [6, 4, 3], 3),
        (1, [5, 3, 3], 4),
    ];
    let ways: Vec<_> = asset.prototypes.iter().map(Way::of).collect();
    let corners: Vec<Vec<Vec3>> =
        asset.prototypes.iter().map(|p| [&p.wood, &p.foliage, &p.accent].iter().flat_map(|m| m.positions.iter().copied()).collect()).collect();
    // Many placed parts share a shape: the k-th card of a prototype's set, cut into so many strips.
    let shapes: Mutex<HashMap<_, Arc<Strips>>> = Mutex::default();
    let folded = |(pi, set, k): (usize, usize, usize), q: &CardQuad, metres: f32| {
        let cut = cuts(&ways[pi], q, metres);
        let shape = || Arc::new(ribbon(&ways[pi], &corners[pi], q, cut, cut.0 + 4));
        shapes.lock().unwrap().entry((pi, set, k, cut.0)).or_insert_with(shape).clone()
    };
    let budgets = lod_budgets(asset);
    let mut levels: Vec<LodLevel> = Vec::with_capacity(4);
    let mut prev_bark = usize::MAX;
    // Of a plant without branches, the bark is drawn from the finished body.
    let branched = recipe.is_some() && asset.graph.branches.len() > 1;
    // A crown is matched as a whole. On a body, or on the stub that the fronds of a fern stand on, only what the cards show counts.
    let stub = asset.graph.limbs.is_none() && asset.prototypes.iter().any(|p| p.stem.is_some());
    let crown = branched || !(all_body || stub);
    let body = [0, 1, 2, 3].map(|l| (budgets[l] as f32 * if all_body { BODY_SHARE } else { BARK_SHARE[l] }) as usize);
    let bodies = if branched {
        Vec::new()
    } else {
        crate::simplify::simplify_chain(&crate::lod::firm_body(asset), &body)
    };
    let tex = MipTex::colour(&atlas.albedo);
    let (mut target, mut high, mut near, mut frame) = (1.0f32, 1.0f32, [1.0f32; 2], (Vec3::ZERO, 1.0f32));
    let mut kept = 1.0f32;
    for (li, &budget) in budgets.iter().enumerate() {
        let share = BARK_SHARE[li];
        let mut mesh = MeshData::default();
        if let (Some(r), true) = (recipe, branched) {
            let grown = asset.graph.standing.as_ref().map_or(&asset.graph, |s| &s.graph);
            let build = |c: &BarkCfg, min_r: f32| {
                let drawn = crate::bark_mesh::build_lod_bark_mesh(grown, r, &asset.wind, c.0, c.1, min_r, c.2).0;
                crate::state::bark(drawn, &asset.graph, r, false)
            };
            let fits = |t: usize| t as f32 <= budget as f32 * share && t <= prev_bark;
            for cfg in &BARK[li.min(BARK.len() - 1)..] {
                mesh = build(cfg, 0.0);
                if fits(mesh.triangle_count()) {
                    break;
                }
            }
            // Still too heavy (whorled conifers have hundreds of boughs): drop the thinnest wood first.
            let trunk_r = asset.graph.branches.radii(sylva_core::BranchId(0)).first().copied().unwrap_or(0.2);
            let mut min_r = trunk_r * 0.02;
            while !fits(mesh.triangle_count()) && min_r < trunk_r {
                mesh = build(&BARK[BARK.len() - 1], min_r);
                min_r *= 1.25;
            }
        } else {
            mesh = bodies[li].clone();
        }
        let n = mesh.positions.len();
        mesh.bone_ids.resize(n, 0);
        mesh.bone_ids2.resize(n, 0);
        mesh.bone_weights2.resize(n, 1.0);
        prev_bark = mesh.triangle_count();

        let metres = |i: usize| stray(li, &asset.graph) / org.scale[i].max_element().max(1e-3);
        // How the cards of every part are cut at this level, by set.
        let cut: [OnceLock<Vec<Vec<Arc<Strips>>>>; 3] = Default::default();
        let cut = |set: usize| {
            cut[set].get_or_init(|| {
                let of = |i: usize| {
                    let pi = org.proto_id[i].0 as usize;
                    let cards = atlas.protos.get(pi).map_or(&[][..], |p| &p.sets[set]);
                    cards.iter().enumerate().map(|(k, q)| folded((pi, set, k), q, metres(i))).collect()
                };
                (0..org.len()).into_par_iter().map(of).collect()
            })
        };
        // Pick the finest card set (and plane count) that fits, then thin organs and let the survivors grow.
        let avail = budget.saturating_sub(prev_bark) / 2;
        let count = |set: usize, planes: usize| -> usize {
            order.iter().map(|&i| cut(set)[i].iter().take(planes).map(|s| s.0.len() - 1).sum::<usize>()).sum()
        };
        let mut choice = (2usize, 1usize);
        for (set, planes) in [(0, usize::MAX), (1, usize::MAX), (2, 3), (2, 2)] {
            let c = count(set, planes);
            // Mild thinning beats dropping to a coarser card set, but a plant missing from ground cover is a hole.
            let thin = if asset.graph.patch.is_some() { 1.0 } else { 0.7 };
            // Finer cards than the level's own are better in shape and lie in fewer layers, if every part keeps them.
            if c > 0 && (c <= avail || set >= li.min(2) && c as f32 * thin <= avail as f32) {
                choice = (set, planes);
                break;
            }
        }
        let total = count(choice.0, choice.1).max(1);
        // What a level leaves out does not come back farther away, even where cheaper cards leave room for it.
        let frac = if asset.graph.patch.is_some() { 1.0 } else { (avail as f32 / total as f32).min(kept) };
        kept = frac;
        let keep = ((n_org as f32 * frac) as usize).min(n_org);
        let occ_thr = 1.0 - frac;
        let max_grow = [1.4f32, 1.9, 2.6, 3.4][li];
        // How far a card lies level, 0 to 1.
        let level = |q: &CardQuad, xf: Mat4| (Mat3::from_mat4(xf).inverse().transpose() * q.normal).normalize_or(Vec3::Y).y.powi(2);
        let add_cards = |mesh: &mut MeshData, organs: &[usize], set: usize, planes: usize, grow: f32, grow_level: f32| {
            let one = |mesh: &mut MeshData, oi: usize| {
                let pi = org.proto_id[oi].0 as usize;
                let Some(p) = atlas.protos.get(pi) else { return };
                let placed = asset.wind.organ(oi);
                let xf = org.matrix(oi);
                let b0 = if org.bone_id[oi].is_valid() { org.bone_id[oi].0 } else { 0 };
                let parent = asset.graph.skeleton.parents.get(b0 as usize).copied().unwrap_or(-1);
                let p0 = if parent >= 0 { parent as u16 } else { b0 };
                let bone = (b0, p0, if b0 == p0 { 1.0 } else { 0.85 });
                let color = reference * instance_tint(org.seasonal_tint[oi]);
                let cards = &p.sets[set];
                // With a single plane per twig, alternate which one so no view goes edge-on everywhere.
                let skip = if planes == 1 && cards.len() > 1 { (org.lineage[oi].0 >> 7) as usize % 2 } else { 0 };
                for (k, q) in cards.iter().enumerate().skip(skip).take(planes) {
                    let strips = &cut(set)[oi][k];
                    let grow = grow + (grow_level - grow) * level(q, xf);
                    let (about, share) = if strips.0[0].held.is_some() { (0.0, 1.0) } else { eased(&ways[pi], q, strips, grow) };
                    push_quad(mesh, q, strips, xf, grow, color, bone, |p, on| {
                        placed.vertex(on.unwrap_or_else(|| {
                            let at = ways[pi].at(p);
                            if share < 1.0 { Address { g: about + (at.g - about) * share, ..at } } else { at }
                        }))
                    });
                }
            };
            cut(set);
            let pieces: Vec<MeshData> = organs
                .par_chunks(256)
                .map(|c| {
                    let mut m = MeshData::default();
                    c.iter().for_each(|&oi| one(&mut m, oi));
                    m
                })
                .collect();
            pieces.iter().for_each(|m| mesh.append(m));
        };
        let one = Strips::one();
        let add_boughs = |mesh: &mut MeshData, grow: f32, grow_across: f32| {
            for g in &boughs.levels[li] {
                let b0 = if org.bone_id[g.lead].is_valid() { org.bone_id[g.lead].0 } else { 0 };
                let parent = asset.graph.skeleton.parents.get(b0 as usize).copied().unwrap_or(-1);
                let p0 = if parent >= 0 { parent as u16 } else { b0 };
                let bone = (b0, p0, if b0 == p0 { 1.0 } else { 0.85 });
                for (k, q) in atlas.protos[asset.prototypes.len() + g.template].sets[2].iter().enumerate() {
                    // On a body the third card lies across it. On a crown it depends on how each bough hangs.
                    let up = if crown { level(q, g.xf) } else if k == 2 { 1.0 } else { 0.0 };
                    push_quad(mesh, q, &one, g.xf, grow + (grow_across - grow) * up, reference * g.tint, bone, |_, _| g.held);
                }
            }
        };
        let grouped = !boughs.levels[li].is_empty();
        // Solve the growth factor so this level covers what the full-detail card canopy covers.
        let bark_only = mesh.clone();
        if li == 0 {
            let mut full = mesh.clone();
            add_cards(&mut full, &order, 0, usize::MAX, 1.0, 1.0);
            let (lo, hi) = full.bounds();
            frame = ((lo + hi) * 0.5, (hi - lo).length() * 0.5);
            // Each view is drawn once: as a whole, and its middle for the nearest level.
            const MIDDLE: usize = 440;
            const WHOLE: usize = (MIDDLE as f32 / CLOSE) as usize;
            let both = [&SIDES[..], &ABOVE].map(|views| {
                let sums = views.iter().fold((0, 0), |(whole, middle), v| {
                    let seen = cover_plant(asset, parts, frame.0, frame.1, WHOLE, !crown, v);
                    let from = (WHOLE - MIDDLE) / 2;
                    let count = |row: &[bool]| row.iter().filter(|c| **c).count();
                    (whole + count(&seen), middle + (from..from + MIDDLE).map(|y| count(&seen[y * WHOLE + from..][..MIDDLE])).sum::<usize>())
                });
                [(sums.0, WHOLE), (sums.1, MIDDLE)].map(|(n, px)| (n as f32 / (px * px) as f32).max(1e-6))
            });
            (target, high) = (both[0][0], both[1][0]);
            near = both.map(|b| b[1]);
        }
        // Texture minification changes alpha coverage, so solve at the size this level is actually seen: on a screen of
        // 1080 lines, with two samples across each.
        let height = asset.graph.height().max(0.1);
        // Up close only the middle of the crown is measured, which keeps the pixels their real size.
        let zoom = if li == 0 { CLOSE } else { 1.0 };
        let px = (2.0 * frame.1 * zoom / height * asset.graph.lod_sizes()[li] * 2160.0).clamp(96.0, 3600.0) as usize;
        let mut grow = if grouped { 1.0 } else { (1.0 / frac.max(0.05)).sqrt().min(max_grow) };
        for round in 0..4 {
            mesh = bark_only.clone();
            if grouped {
                add_boughs(&mut mesh, grow, grow);
            } else {
                add_cards(&mut mesh, &order[..keep], choice.0, choice.1, grow, grow);
            }
            // The boughs of a crown are matched below, from the side and from above at once.
            if round == 3 || (grouped && crown) {
                break;
            }
            // Boughs already have their true size; stretching them much would blur the outline.
            let max_grow = if grouped { 1.35 } else { max_grow };
            let r = match grouped {
                true => target / tree_coverage(&mesh, &tex, frame.0, frame.1, px, !crown),
                // One size has to serve views from the side and from above.
                false => {
                    let have = |views: &[Vec3]| level_coverage(&mesh, &tex, frame.0, frame.1 * zoom, px, !crown, views);
                    let want = if li == 0 { near } else { [target, high] };
                    (want[0] / have(&SIDES) * want[1] / have(&ABOVE)).sqrt()
                }
            };
            let next = (grow * r.powf(0.8)).clamp(0.8, max_grow);
            if (next - grow).abs() < 0.01 {
                break;
            }
            grow = next;
        }
        // What lies level is most of what one sees from above, and nearly nothing from the side.
        let (mut across, mut best, mut turn) = (grow, (f32::MAX, mesh.clone()), Response::default());
        for _ in 0..6 {
            let want = if li == 0 { near } else { [target, high] };
            let shows = |views: &[Vec3], want: f32| level_coverage(&mesh, &tex, frame.0, frame.1 * zoom, px, !crown, views) / want;
            let above = shows(&ABOVE, want[1]);
            let side = if crown || !grouped { shows(&SIDES, want[0]) } else { 1.0 };
            let off = (above - 1.0).abs().max((side - 1.0).abs());
            // Very thin things come and go with the size, so the last try need not be the best.
            // Two sizes far apart make odd leaves, so they have to earn it.
            let cost = off + 0.05 * (across / grow).ln().abs();
            if cost < best.0 {
                best = (cost, mesh);
            }
            if off < 0.03 {
                break;
            }
            let most = if grouped { [1.35, 1.9] } else { [max_grow, max_grow.max(1.9)] };
            let by = turn.next(Vec2::new(grow.ln(), across.ln()), Vec2::new(side.ln(), above.ln()));
            (grow, across) = ((grow * by.x.exp()).clamp(0.8, most[0]), (across * by.y.exp()).clamp(0.8, most[1]));
            mesh = bark_only.clone();
            if grouped {
                add_boughs(&mut mesh, grow, across);
            } else {
                add_cards(&mut mesh, &order[..keep], choice.0, choice.1, grow, across);
            }
        }
        mesh = best.1;
        // Rounding can leave a level one organ over budget; never exceed what we promise.
        if mesh.indices.len() / 3 > budget {
            mesh.indices.truncate(budget * 3);
        }
        levels.push(LodLevel { name: format!("LOD{li}"), target_tris: budget, occ_threshold: occ_thr, mesh });
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Silver birch, seed 3319 at age 0.82, never finished: a bent stem of long triangles was halved into nothing and itself.
    #[test]
    fn a_stem_that_cannot_be_halved_is_one_card() {
        let mut wood = MeshData::default();
        wood.positions = vec![Vec3::ZERO, Vec3::Y * 0.3, Vec3::Z * 0.3, Vec3::X];
        wood.indices = vec![0, 1, 3, 0, 2, 3];
        assert_eq!(stem_cards(&wood, &[0, 1], 1.0).len(), 2);
    }

    #[test]
    fn sizes_are_found_when_leaves_hide_each_other() {
        // Coverages that answer weakly to the sizes, each a little to the other one too.
        let shows = |s: Vec2| Vec2::new(0.07 + 0.5 * s.x + 0.1 * s.y, -0.09 + 0.1 * s.x + 0.3 * s.y);
        let (mut at, mut fit) = (Vec2::ZERO, Response::default());
        for _ in 0..6 {
            at += fit.next(at, shows(at));
        }
        assert!(shows(at).abs().max_element() < 0.02, "{at} {}", shows(at));
    }
}
