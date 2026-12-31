//! Indexed mesh buffers & assembled plant output shared by `sylva-usd` and `sylva-render`.

use crate::ir::{OrganInstanceTable, PlantGraph};
use crate::recipe::Season;
use crate::texture::{ImageBuf, TextureSet};
use crate::wind::{Address, Stem, WindTable};
use glam::{Vec2, Vec3, Vec4};

/// Share of the open sky's light that reaches a surface facing `n`, given what was measured there.
pub fn open_to_sky(sky: Vec4, n: Vec3) -> f32 {
    (sky.w + sky.truncate().dot(n)).max(0.0)
}

#[derive(Clone, Debug, Default)]
pub struct MeshData {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    /// Per-vertex linear color tint (for subtle AO, bark darkening, moss, leaf tip/vein variation).
    pub colors: Vec<Vec3>,
    /// Wind weight in `[0, 1]`: 0 = rigid root, 1 = flexible twig tip/leaf tip.
    pub wind_weights: Vec<f32>,
    /// Which limb carries the vertex in the wind, and where on it. On a prototype in its own space, for `Placed::vertex`. Empty until worked out.
    pub wind: Vec<Address>,
    /// Material tag: 0 = bark/wood, 1 = foliage (opaque leaf/needle), 2 = flower/cone/fruit/fungi accent.
    pub mat_ids: Vec<u8>,
    /// Structural `UsdSkel` primary bone index per vertex (optional; empty on unskinned prototypes).
    pub bone_ids: Vec<u16>,
    /// Secondary `UsdSkel` bone index per vertex for smooth 2-influence blending.
    pub bone_ids2: Vec<u16>,
    /// Primary influence weight in `[0.5, 1.0]` (`w1 = 1.0 - w0`, summing strictly to 1.0).
    pub bone_weights2: Vec<f32>,
    /// Share of the open sky's light that arrives here: `w + xyz · normal`, see [`open_to_sky`]. Empty where it was not measured.
    /// On a prototype this is relative to the instance's own value, and the two multiply.
    pub sky: Vec<Vec4>,
    /// Triangle indices (CCW winding).
    pub indices: Vec<u32>,
}

impl MeshData {
    /// Area of the parts of one material that are open sheets, with their mean colour, and area of all its parts. What closes round itself faces every way, and its
    /// faces cancel out; those of a sheet add up.
    fn sheets(&self, mat: u8) -> (f32, Vec3, f32) {
        fn root(up: &mut [u32], mut x: u32) -> u32 {
            while up[x as usize] != x {
                up[x as usize] = up[up[x as usize] as usize];
                x = up[x as usize];
            }
            x
        }
        let tris: Vec<[u32; 3]> = self.indices.as_chunks::<3>().0.iter().filter(|t| self.mat_ids[t[0] as usize] == mat).copied().collect();
        if tris.is_empty() {
            return (0.0, Vec3::ZERO, 0.0);
        }
        // Points at one place are one point, however often the surface is cut there.
        let mut place = std::collections::HashMap::new();
        let mut up: Vec<u32> = (0..self.positions.len() as u32).collect();
        for &i in tris.iter().flatten() {
            let first = *place.entry(self.positions[i as usize].to_array().map(f32::to_bits)).or_insert(i);
            let (a, b) = (root(&mut up, first), root(&mut up, i));
            up[b as usize] = a;
        }
        for t in &tris {
            let a = root(&mut up, t[0]);
            for &o in &t[1..] {
                let b = root(&mut up, o);
                up[b as usize] = a;
            }
        }
        let mut parts = std::collections::HashMap::<u32, (Vec3, f32, Vec3)>::new();
        for t in &tris {
            let [a, b, c] = t.map(|i| self.positions[i as usize]);
            let face = (b - a).cross(c - a) * 0.5;
            let part = parts.entry(root(&mut up, t[0])).or_default();
            part.0 += face;
            part.1 += face.length();
            part.2 += t.iter().map(|i| self.colors[*i as usize]).sum::<Vec3>() * (face.length() / 3.0);
        }
        let thin = parts.values().filter(|p| p.0.length() > 0.4 * p.1).fold((0.0, Vec3::ZERO), |(a, c), p| (a + p.1, c + p.2));
        (thin.0, thin.1 / thin.0.max(1e-12), parts.values().map(|p| p.1).sum())
    }

    /// Compute orthogonal vertex tangents (`xyz` = tangent direction, `w` = bitangent sign)
    /// from positions, normals, and UVs for game-engine / OpenUSD `primvars:tangents`.
    pub fn compute_tangents(&self) -> Vec<Vec4> {
        let n = self.positions.len();
        if n == 0 {
            return Vec::new();
        }
        let mut tan1 = vec![Vec3::ZERO; n];
        let mut tan2 = vec![Vec3::ZERO; n];
        for tri in self.indices.as_chunks::<3>().0 {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 >= n || i1 >= n || i2 >= n {
                continue;
            }
            let p0 = self.positions[i0];
            let p1 = self.positions[i1];
            let p2 = self.positions[i2];
            let w0 = self.uvs.get(i0).copied().unwrap_or(Vec2::ZERO);
            let w1 = self.uvs.get(i1).copied().unwrap_or(Vec2::ZERO);
            let w2 = self.uvs.get(i2).copied().unwrap_or(Vec2::ZERO);
            let e1 = p1 - p0;
            let e2 = p2 - p0;
            let du1 = w1.x - w0.x;
            let dv1 = w1.y - w0.y;
            let du2 = w2.x - w0.x;
            let dv2 = w2.y - w0.y;
            let det = du1 * dv2 - du2 * dv1;
            if det.abs() < 1e-8 {
                continue;
            }
            let r = 1.0 / det;
            let sdir = (e1 * dv2 - e2 * dv1) * r;
            let tdir = (e2 * du1 - e1 * du2) * r;
            tan1[i0] += sdir;
            tan1[i1] += sdir;
            tan1[i2] += sdir;
            tan2[i0] += tdir;
            tan2[i1] += tdir;
            tan2[i2] += tdir;
        }
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let nrm = self.normals.get(i).copied().unwrap_or(Vec3::Y).normalize_or(Vec3::Y);
            let t = tan1[i];
            let ortho = (t - nrm * nrm.dot(t)).normalize_or(
                if nrm.y.abs() < 0.9 { nrm.cross(Vec3::Y) } else { nrm.cross(Vec3::X) }.normalize_or(Vec3::X),
            );
            let w = if nrm.cross(t).dot(tan2[i]) < 0.0 { -1.0 } else { 1.0 };
            out.push(Vec4::new(ortho.x, ortho.y, ortho.z, w));
        }
        out
    }
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub fn append(&mut self, other: &MeshData) {
        if other.is_empty() {
            return;
        }
        let base = self.positions.len() as u32;
        self.positions.extend_from_slice(&other.positions);
        self.normals.extend_from_slice(&other.normals);
        self.uvs.extend_from_slice(&other.uvs);
        self.colors.extend_from_slice(&other.colors);
        self.wind_weights.extend_from_slice(&other.wind_weights);
        self.mat_ids.extend_from_slice(&other.mat_ids);
        if !self.wind.is_empty() || !other.wind.is_empty() {
            self.wind.resize(base as usize, Address::STILL);
            self.wind.extend_from_slice(&other.wind);
            self.wind.resize(self.positions.len(), Address::STILL);
        }
        if !self.sky.is_empty() || !other.sky.is_empty() {
            self.sky.resize(base as usize, Vec4::W);
            self.sky.extend_from_slice(&other.sky);
            self.sky.resize(self.positions.len(), Vec4::W);
        }
        if !self.bone_ids.is_empty() || !other.bone_ids.is_empty() {
            if self.bone_ids.len() < base as usize {
                self.bone_ids.resize(base as usize, 0);
            }
            if other.bone_ids.len() == other.positions.len() {
                self.bone_ids.extend_from_slice(&other.bone_ids);
            } else {
                self.bone_ids.resize(self.positions.len(), 0);
            }
        }
        if !self.bone_ids2.is_empty() || !other.bone_ids2.is_empty() {
            if self.bone_ids2.len() < base as usize {
                self.bone_ids2.resize(base as usize, 0);
                self.bone_weights2.resize(base as usize, 1.0);
            }
            if other.bone_ids2.len() == other.positions.len() {
                self.bone_ids2.extend_from_slice(&other.bone_ids2);
                self.bone_weights2.extend_from_slice(&other.bone_weights2);
            } else {
                self.bone_ids2.resize(self.positions.len(), 0);
                self.bone_weights2.resize(self.positions.len(), 1.0);
            }
        }
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        if self.positions.is_empty() {
            return (Vec3::ZERO, Vec3::ZERO);
        }
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for &p in &self.positions {
            min = min.min(p);
            max = max.max(p);
        }
        (min, max)
    }

    pub fn recompute_normals(&mut self) {
        let mut acc = vec![Vec3::ZERO; self.positions.len()];
        for tri in self.indices.as_chunks::<3>().0 {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            let e1 = self.positions[i1] - self.positions[i0];
            let e2 = self.positions[i2] - self.positions[i0];
            let n = e1.cross(e2);
            acc[i0] += n;
            acc[i1] += n;
            acc[i2] += n;
        }
        for (dst, n) in self.normals.iter_mut().zip(acc) {
            *dst = n.normalize_or(Vec3::Y);
        }
    }

    pub fn recompute_bounds_expand(&self, min: &mut Vec3, max: &mut Vec3) {
        for &p in &self.positions {
            *min = min.min(p);
            *max = max.max(p);
        }
    }

    /// Split a mixed-material mesh into separate single-material meshes (bark vs foliage).
    pub fn split_by_material(&self, target_mat: u8) -> MeshData {
        let mut out = MeshData::default();
        let mut remap = vec![u32::MAX; self.positions.len()];
        for tri in self.indices.as_chunks::<3>().0 {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            let mat = self.mat_ids.get(i0).copied().unwrap_or(0);
            if mat != target_mat {
                continue;
            }
            for &old_i in &[i0, i1, i2] {
                if remap[old_i] == u32::MAX {
                    let new_i = out.positions.len() as u32;
                    remap[old_i] = new_i;
                    out.positions.push(self.positions[old_i]);
                    out.normals.push(self.normals[old_i]);
                    out.uvs.push(self.uvs[old_i]);
                    out.colors.push(self.colors.get(old_i).copied().unwrap_or(Vec3::ONE));
                    out.wind_weights.push(self.wind_weights.get(old_i).copied().unwrap_or(0.0));
                    out.mat_ids.push(self.mat_ids.get(old_i).copied().unwrap_or(target_mat));
                    if let Some(wind) = self.wind.get(old_i) {
                        out.wind.push(*wind);
                    }
                    if let Some(sky) = self.sky.get(old_i) {
                        out.sky.push(*sky);
                    }
                    if !self.bone_ids.is_empty() {
                        out.bone_ids.push(self.bone_ids.get(old_i).copied().unwrap_or(0));
                    }
                    if !self.bone_ids2.is_empty() {
                        out.bone_ids2.push(self.bone_ids2.get(old_i).copied().unwrap_or(0));
                        out.bone_weights2.push(self.bone_weights2.get(old_i).copied().unwrap_or(1.0));
                    }
                }
                out.indices.push(remap[old_i]);
            }
        }
        out
    }
}

#[derive(Clone, Debug, Default)]
pub struct BuildTimingsMs {
    pub growth: f32,
    pub pipe_model: f32,
    pub bark_mesh: f32,
    pub prototypes: f32,
    pub textures: f32,
    /// Sum of the stages above: growing and meshing the instanced plant.
    pub total: f32,
    /// LOD chain, card atlas and impostor bake. Not part of `total`.
    pub lods: f32,
}

/// Alpha below which a cutout is empty. At one half, a blend of two mips shows either the one or the other; at any other
/// value there are sizes at which it shows what is in both, and thin twigs would swell by up to 70 % there.
pub const ALPHA_CUTOFF: f32 = 0.5;

/// Largest fraction of the viewport height at which LOD0, LOD1, LOD2, LOD3 and the impostor should be used.
/// `sylva lodcheck` measures every representation at exactly these sizes.
pub const LOD_SCREEN_SIZES: [f32; 5] = [1.0, 0.5, 0.25, 0.12, 0.06];

/// One triangle-budget-solved discrete LOD mesh (`LOD0`..`LOD3`).
#[derive(Clone, Debug)]
pub struct LodLevel {
    pub name: String,
    pub target_tris: usize,
    pub occ_threshold: f32,
    pub mesh: MeshData,
}

/// Light a leaf passes, as a multiple of what it reflects, for red, green and blue. Green leaves pass about as much as they reflect, and
/// little blue. The renderer, the baker and the exporters share it.
pub const LEAF_THROUGH: Vec3 = Vec3::new(0.8, 1.0, 0.4);

/// The same for petals, whose own colour passes unchanged.
pub const PETAL_THROUGH: f32 = 0.6;

/// What a surface's point colours are measured against. Very dark references are lifted, or the ratio would explode.
pub fn tint_reference(base: Vec3) -> Vec3 {
    base.max(Vec3::splat(0.025))
}

/// Ellipsoidal canopy model shared by every representation (instances, cards, impostor).
///
/// One smooth function of position gives canopy sky-visibility and sun transmittance, so lighting does
/// not jump when a plant changes LOD and an impostor can shadow itself without a shadow map.
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct CrownField {
    pub center: [f32; 3],
    pub half: [f32; 3],
    /// Beer-Lambert extinction inside the crown, per metre.
    pub extinction: f32,
}

impl CrownField {
    /// Fit to the organ cloud; `None` for plants without an instanced canopy.
    pub fn measure(asset: &GeneratedAsset) -> Option<Self> {
        let org = &asset.graph.organs;
        if org.len() < 32 {
            return None;
        }
        let axis = |f: fn(&Vec3) -> f32| {
            let mut v: Vec<f32> = org.position.iter().map(f).collect();
            v.sort_unstable_by(f32::total_cmp);
            let k = v.len() / 40;
            (v[k], v[v.len() - 1 - k])
        };
        let (x, y, z) = (axis(|p| p.x), axis(|p| p.y), axis(|p| p.z));
        let mean_scale = org.scale.iter().map(|s| s.y).sum::<f32>() / org.len() as f32;
        let reach = asset
            .prototypes
            .iter()
            .map(|p| {
                let (lo, hi) = p.foliage.bounds();
                (hi - lo).length()
            })
            .sum::<f32>()
            / asset.prototypes.len().max(1) as f32
            * mean_scale
            * 0.35;
        let lo = Vec3::new(x.0, y.0, z.0) - Vec3::splat(reach);
        let hi = Vec3::new(x.1, y.1, z.1) + Vec3::splat(reach);
        let half = ((hi - lo) * 0.5).max(Vec3::splat(0.05));
        let area: Vec<f32> = asset
            .prototypes
            .iter()
            .map(|p| {
                let m = &p.foliage;
                m.indices
                    .as_chunks::<3>().0.iter()
                    .map(|t| {
                        let q = [0, 1, 2].map(|k| m.positions[t[k] as usize]);
                        (q[1] - q[0]).cross(q[2] - q[0]).length() * 0.5
                    })
                    .sum()
            })
            .collect();
        let total: f32 = (0..org.len())
            .map(|i| area.get(org.proto_id[i].0 as usize).copied().unwrap_or(0.0) * org.scale[i].x * org.scale[i].y)
            .sum();
        let volume = 4.0 / 3.0 * std::f32::consts::PI * half.x * half.y * half.z;
        // Mean projection 0.5 x clumping 0.5: leaves overlap their neighbours on the same twig.
        let extinction = (total * 0.25 / volume).clamp(0.05, 2.5);
        Some(Self { center: ((lo + hi) * 0.5).to_array(), half: half.to_array(), extinction })
    }

    /// Sky visibility at `p`: 1 outside the crown, falling towards its core.
    pub fn ambient(&self, p: Vec3) -> f32 {
        let r = ((p - Vec3::from_array(self.center)) / Vec3::from_array(self.half)).length().min(1.0);
        0.38 + 0.62 * r * r
    }
}

/// Metadata describing a baked impostor atlas so external engines can relight & project it accurately.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct ImpostorMeta {
    pub projection: String,
    pub grid_size: u32,
    pub atlas_width: u32,
    pub atlas_height: u32,
    pub radius_m: f32,
    pub height_m: f32,
    pub center_y_m: f32,
    /// Centre of the impostor's bounding sphere in object space.
    #[serde(default)]
    pub center_m: [f32; 3],
    pub bounds_min_y_m: f32,
    pub half_extent_m: f32,
    pub cell_pad_fraction: f32,
    #[serde(default)]
    pub alpha_cutoff: f32,
    /// The sun map holds minus to plus this much.
    #[serde(default)]
    pub sun_range: f32,
    /// The deepest mip level in which tiles stay apart.
    #[serde(default)]
    pub max_level: u32,
    /// How much of the impostor's shade comes from testing its depth map towards the sun (1), rather than from the smooth
    /// sun map (0). Solid shapes need the first, leafy crowns the second.
    #[serde(default)]
    pub depth_shadow: f32,
    #[serde(default)]
    pub depth_shadow_winter: f32,
    /// Crown model for analytic self-shadowing (all zero for plants without a canopy).
    #[serde(default)]
    pub crown: CrownField,
    pub normal_space: String,
    pub albedo_lighting: String,
    pub octahedral_mapping: String,
    pub tile_angles_deg: Vec<[f32; 2]>,
    pub tile_view_dirs: Vec<[f32; 3]>,
}

/// Complete fallback LOD chain + baked octahedral impostor atlas (+ optional alpha-card LOD atlas).
#[derive(Clone, Debug, Default)]
pub struct LodSet {
    pub levels: Vec<LodLevel>,
    pub impostor_mesh: MeshData,
    pub impostor_atlas: Option<ImageBuf>,
    pub impostor_normal: Option<ImageBuf>,
    pub impostor_atlas_spring: Option<ImageBuf>,
    pub impostor_atlas_autumn: Option<ImageBuf>,
    pub impostor_atlas_winter: Option<ImageBuf>,
    pub impostor_normal_winter: Option<ImageBuf>,
    pub impostor_normal_os: Option<ImageBuf>,
    pub impostor_depth: Option<ImageBuf>,
    pub impostor_depth_winter: Option<ImageBuf>,
    pub impostor_orm: Option<ImageBuf>,
    pub impostor_orm_winter: Option<ImageBuf>,
    pub impostor_sss: Option<ImageBuf>,
    /// Sunlight reaching each texel: `a + rgb · direction to the sun`, every channel stored as `0.5 + 0.25 * value`.
    pub impostor_sun: Option<ImageBuf>,
    pub impostor_sun_winter: Option<ImageBuf>,
    pub impostor_meta: ImpostorMeta,
    pub lod_card_albedo: Option<ImageBuf>,
    pub lod_card_normal: Option<ImageBuf>,
    pub lod_card_orm: Option<ImageBuf>,
    /// Light transmission mask of the card atlas (0 on wood, blade thickness on leaves).
    pub lod_card_sss: Option<ImageBuf>,
    pub uses_alpha_cards: bool,
}

#[derive(Clone, Debug)]
pub struct PrototypeMesh {
    pub name: String,
    /// Woody micro-twigs & petioles inside this prototype (material 0).
    pub wood: MeshData,
    /// Opaque 3D leaves / needles / fronds inside this prototype (material 1).
    pub foliage: MeshData,
    /// Optional cones / berries / fruit / flowers (material 2).
    pub accent: MeshData,
    /// Set where the whole part bends along a line: fronds, shoots, small plants.
    pub stem: Option<Stem>,
}

impl PrototypeMesh {
    pub fn triangle_count(&self) -> usize {
        self.wood.triangle_count() + self.foliage.triangle_count() + self.accent.triangle_count()
    }
}

/// Complete generated Nanite-ready foliage asset before USD serialization or GPU upload.
#[derive(Clone, Debug)]
pub struct GeneratedAsset {
    pub species_id: String,
    pub display_name: String,
    pub seed: u64,
    pub season: Season,
    pub graph: PlantGraph,
    /// Macro trunk, root flare, boughs, branches, culms, or stipes (100% opaque).
    pub skeleton_mesh: MeshData,
    /// Simplified proxy hull / low-poly silhouette for `purpose = "proxy"`.
    pub proxy_mesh: MeshData,
    /// Reusable multi-order opaque 3D twig/shoot/spray/frond prototypes.
    pub prototypes: Vec<PrototypeMesh>,
    /// Procedural PBR bark + leaf venation texture maps.
    pub textures: TextureSet,
    /// Base leaf/bark linear colors for material shaders.
    pub bark_tint: Vec3,
    pub bark_upper_tint: Vec3,
    pub leaf_tint: Vec3,
    pub leaf_sss_tint: Vec3,
    pub bark_roughness: f32,
    pub leaf_roughness: f32,
    pub timings: BuildTimingsMs,
    /// Optional severed deadwood / fallen debris from `prune_plane` edits.
    pub debris_mesh: MeshData,
    /// Optional budget-solved LOD0-LOD3 chain & octahedral impostor (generated in Phase 3).
    pub lods: Option<LodSet>,
    /// The limbs that `MeshData::wind` speaks of.
    pub wind: WindTable,
    /// How its look wants it lit.
    pub light: Option<crate::LookLight>,
}

impl GeneratedAsset {
    /// Light the accent material passes, against what it reflects: [`PETAL_THROUGH`] on plants where a good part of it is thin sheets,
    /// such as petals, and 0 where it is fruit, cones or caps. On a plant with both, what is solid stands in its own shadow.
    pub fn accent_through(&self) -> f32 {
        if self.petal_color().is_some() { PETAL_THROUGH } else { 0.0 }
    }

    /// Mean point colour of the thin sheets in the accent material, if there are enough of them to count as petals.
    pub fn petal_color(&self) -> Option<Vec3> {
        const THIN: f32 = 0.05;
        let (mut sheets, mut color, mut all) = (0.0, Vec3::ZERO, 0.0);
        for m in self.prototypes.iter().map(|p| &p.accent).chain([&self.skeleton_mesh]) {
            let (thin, own, area) = m.sheets(2);
            color += own * thin;
            sheets += thin;
            all += area;
        }
        (sheets > THIN * all).then(|| color / sheets)
    }

    /// From the lowest point to the highest, everything included.
    pub fn drawn_height(&self) -> f32 {
        let (lo, hi) = self.drawn_bounds();
        hi.y - lo.y
    }

    /// The exact box around the plant at full detail, everything it is made of included.
    pub fn drawn_bounds(&self) -> (Vec3, Vec3) {
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        self.skeleton_mesh.recompute_bounds_expand(&mut lo, &mut hi);
        let org = &self.graph.organs;
        let parts: Vec<Vec<(&MeshData, [Vec3; 8])>> = self
            .prototypes
            .iter()
            .map(|p| {
                let used = [&p.wood, &p.foliage, &p.accent].into_iter().filter(|m| !m.positions.is_empty());
                used.map(|m| {
                    let (a, b) = m.bounds();
                    (m, std::array::from_fn(|i| Vec3::new([a.x, b.x][i & 1], [a.y, b.y][i >> 1 & 1], [a.z, b.z][i >> 2])))
                })
                .collect()
            })
            .collect();
        for i in 0..org.len() {
            let Some(parts) = parts.get(org.proto_id[i].0 as usize) else { continue };
            let m = org.matrix(i);
            for (mesh, corners) in parts {
                // Only a twig whose own box sticks out can move the bounds.
                if corners.iter().map(|c| m.transform_point3(*c)).all(|c| c.cmpge(lo).all() && c.cmple(hi).all()) {
                    continue;
                }
                for p in &mesh.positions {
                    let p = m.transform_point3(*p);
                    (lo, hi) = (lo.min(p), hi.max(p));
                }
            }
        }
        if lo.is_finite() { (lo, hi) } else { (Vec3::ZERO, Vec3::ZERO) }
    }

    pub fn organs(&self) -> &OrganInstanceTable {
        &self.graph.organs
    }

    pub fn unique_triangles(&self) -> usize {
        self.skeleton_mesh.triangle_count()
            + self.prototypes.iter().map(|p| p.triangle_count()).sum::<usize>()
    }

    pub fn effective_triangles(&self) -> usize {
        let mut total = self.skeleton_mesh.triangle_count();
        for &pid in &self.graph.organs.proto_id {
            if let Some(p) = self.prototypes.get(pid.0 as usize) {
                total += p.triangle_count();
            }
        }
        total
    }
}
