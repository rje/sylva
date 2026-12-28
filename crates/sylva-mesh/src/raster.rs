//! Small orthographic software rasteriser used to bake twig cards and impostors.
//!
//! It shades exactly what the runtime materials shade (texture x vertex tint, normal map, ORM, SSS)
//! into a supersampled G-buffer, so baked representations match the source geometry by construction.
//!
//! UV convention everywhere in Sylva: `v` points **up** (OpenUSD `st`), so image row = `(1 - v) * height`.

use glam::{Affine3A, Mat3, Mat4, Vec2, Vec3, Vec4};
use rayon::prelude::*;
use crate::visible::{Part, View};
use sylva_core::{GeneratedAsset, ImageBuf, MeshData, PrototypeMesh};

/// sRGB byte -> linear lookup.
fn srgb_lut() -> &'static [f32; 256] {
    static LUT: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0.0f32; 256];
        for (i, v) in t.iter_mut().enumerate() {
            let c = i as f32 / 255.0;
            *v = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        }
        t
    })
}

#[inline]
pub fn srgb_to_linear(v: u8) -> f32 {
    srgb_lut()[v as usize]
}

#[inline]
pub fn linear_to_srgb_u8(v: f32) -> u8 {
    // A step of the table is a fifth of a level where the curve is steepest.
    const STEPS: usize = 1 << 14;
    static LUT: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let lut = LUT.get_or_init(|| {
        (0..=STEPS)
            .map(|i| {
                let c = i as f32 / STEPS as f32;
                let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
                (s * 255.0 + 0.5) as u8
            })
            .collect()
    });
    lut[(v.clamp(0.0, 1.0) * STEPS as f32 + 0.5) as usize]
}

#[inline]
pub fn unorm_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[inline]
pub fn pack_normal_u8(n: Vec3) -> [u8; 3] {
    let n = n.normalize_or(Vec3::Z);
    [unorm_u8(n.x * 0.5 + 0.5), unorm_u8(n.y * 0.5 + 0.5), unorm_u8(n.z * 0.5 + 0.5)]
}

/// Mip-mapped texture sampled with repeat addressing.
pub struct MipTex {
    levels: Vec<ImageBuf>,
    /// Tells textures apart, for whoever keeps copies of them.
    id: u64,
    /// Alpha by itself, which is read far more often than colour.
    planes: std::sync::OnceLock<Vec<(u32, u32, Vec<u8>)>>,
}

fn next_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl MipTex {
    /// Normals, roughness and other plain numbers.
    pub fn new(img: &ImageBuf) -> Self {
        Self { levels: img.mips(false), id: next_id(), planes: Default::default() }
    }

    /// Colour, with or without a cutout.
    pub fn colour(img: &ImageBuf) -> Self {
        Self { levels: img.mips(true), id: next_id(), planes: Default::default() }
    }

    /// Only to see what a cutout covers: it has no colour.
    pub fn cutout(img: &ImageBuf) -> Self {
        Self { levels: img.mips_of_cutout(), id: next_id(), planes: Default::default() }
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    /// Width, height and alpha of each level.
    pub fn planes(&self) -> &[(u32, u32, Vec<u8>)] {
        self.planes.get_or_init(|| self.levels.iter().map(|l| (l.width, l.height, l.data.as_chunks::<4>().0.iter().map(|p| p[3]).collect())).collect())
    }

    pub fn texel_count(&self) -> f32 {
        (self.levels[0].width * self.levels[0].height) as f32
    }

    #[inline]
    fn texel(&self, uv: Vec2, lod: f32) -> [u8; 4] {
        let l = (lod.max(0.0) + 0.5) as usize;
        let img = &self.levels[l.min(self.levels.len() - 1)];
        let u = uv.x - uv.x.floor();
        let v = uv.y - uv.y.floor();
        let x = ((u * img.width as f32) as u32).min(img.width - 1);
        let y = (((1.0 - v) * img.height as f32) as u32).min(img.height - 1);
        let i = ((y * img.width + x) * 4) as usize;
        [img.data[i], img.data[i + 1], img.data[i + 2], img.data[i + 3]]
    }

    #[inline]
    pub fn color(&self, uv: Vec2, lod: f32) -> Vec3 {
        let t = self.texel(uv, lod);
        let l = srgb_lut();
        Vec3::new(l[t[0] as usize], l[t[1] as usize], l[t[2] as usize])
    }

    /// Trilinear alpha, as a GPU filters it. Thin cutout features depend on this.
    pub fn alpha(&self, uv: Vec2, lod: f32) -> f32 {
        let planes = self.planes();
        let lod = lod.clamp(0.0, (planes.len() - 1) as f32);
        let l0 = lod as usize;
        let (u, v) = (uv.x - uv.x.floor(), 1.0 - (uv.y - uv.y.floor()));
        let bilinear = |l: usize| {
            let (w, h, a) = &planes[l.min(planes.len() - 1)];
            let (w, h) = (*w as usize, *h as usize);
            // Half a texel up and one back, so that nothing is negative.
            let (x, y) = (u * w as f32 + 0.5, v * h as f32 + 0.5);
            let (ix, iy) = (x as usize, y as usize);
            let (fx, fy) = (x - ix as f32, y - iy as f32);
            // The texels before and after, going round at the edges.
            let round = |i: usize, n: usize| (if i == 0 { n - 1 } else { (i - 1).min(n - 1) }, if i >= n { 0 } else { i });
            let ((x0, x1), (y0, y1)) = (round(ix, w), round(iy, h));
            let [p, q, r, s] = [a[y0 * w + x0], a[y0 * w + x1], a[y1 * w + x0], a[y1 * w + x1]];
            if p == q && q == r && r == s {
                return f32::from(p);
            }
            let [p, q, r, s] = [p, q, r, s].map(f32::from);
            (p * (1.0 - fx) + q * fx) * (1.0 - fy) + (r * (1.0 - fx) + s * fx) * fy
        };
        if lod == l0 as f32 {
            return bilinear(l0) / 255.0;
        }
        let (a, b) = (bilinear(l0), bilinear(l0 + 1));
        (a + (b - a) * (lod - l0 as f32)) / 255.0
    }

    #[inline]
    pub fn data(&self, uv: Vec2, lod: f32) -> Vec3 {
        let t = self.texel(uv, lod);
        Vec3::new(t[0] as f32, t[1] as f32, t[2] as f32) * (1.0 / 255.0)
    }
}

/// Material inputs, mirroring `shader.wgsl`: `albedo = texture * clamp(vertex_colour / tint_ref)`.
pub struct BakeMaterial<'a> {
    /// `None` shades with vertex colour alone (flowers, cones, fruit).
    pub albedo: Option<&'a MipTex>,
    pub normal: Option<&'a MipTex>,
    pub orm: Option<&'a MipTex>,
    pub sss: Option<&'a MipTex>,
    pub tint_ref: Vec3,
    pub tint_range: (f32, f32),
    pub alpha_cut: f32,
    pub is_foliage: bool,
    /// Light passed where there is no `sss` map, against what is reflected.
    pub through: f32,
    pub two_sided: bool,
    pub default_rough: f32,
}

#[derive(Clone, Copy)]
pub struct GSample {
    /// Distance along the view's forward axis (towards the camera). `-inf` = empty.
    pub z: f32,
    pub albedo: Vec3,
    /// Source-space (object) normal facing the camera.
    pub normal: Vec3,
    /// The mesh's own normal: bumps in the texture do not move the surface.
    pub surface: Vec3,
    /// A two-sided surface seen from behind: both normals are the mesh's turned round.
    pub turned: bool,
    pub ao: f32,
    /// Share of the open sky's light on the side that is seen, and on the other.
    pub sky: [f32; 2],
    pub rough: f32,
    pub sss: f32,
    pub foliage: f32,
    /// 1 on what passes light: leaves and petals.
    pub thin: f32,
}

const EMPTY: GSample = GSample {
    z: f32::NEG_INFINITY,
    albedo: Vec3::ZERO,
    normal: Vec3::ZERO,
    surface: Vec3::ZERO,
    turned: false,
    ao: 1.0,
    sky: [1.0; 2],
    rough: 0.8,
    sss: 0.0,
    foliage: 0.0,
    thin: 0.0,
};

/// Orthographic view: `fwd` points from the object towards the camera.
#[derive(Clone, Copy)]
pub struct OrthoView {
    pub center: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub fwd: Vec3,
    pub half: Vec2,
}

/// Rounded up. Quicker than `f32::ceil`, which processors without an instruction for it work out in software.
#[inline]
pub(crate) fn round_up(x: f32) -> i32 {
    let i = x as i32;
    i + i32::from(x > i as f32)
}

/// Rounded down.
#[inline]
pub(crate) fn round_down(x: f32) -> i32 {
    let i = x as i32;
    i - i32::from(x < i as f32)
}

/// How a triangle squeezes its texture on the picture.
struct Squeeze {
    lod: f32,
    taps: f32,
    long: Vec2,
}

impl Squeeze {
    fn of([duv1, duv2]: [Vec2; 2], s: &[Vec3; 3], inv: f32, texels: Option<f32>) -> Self {
        // As a GPU does with anisotropic filtering: the mip follows the direction in which the texture is squeezed
        // least, unless the other is squeezed over eight times as much.
        let per_px = |d: fn(Vec3) -> f32| (duv1 * d(s[2] - s[0]) - duv2 * d(s[1] - s[0])) * inv;
        let (du, dv) = (per_px(|e| e.y), per_px(|e| e.x));
        let (sum, det2) = (du.length_squared() + dv.length_squared(), du.perp_dot(dv).powi(2));
        let major = 0.5 * (sum + (sum * sum - 4.0 * det2).max(0.0).sqrt());
        let minor = (det2 / major.max(1e-20)).max(major / 64.0);
        let lod = texels.map_or(0.0, |n| 0.5 * (minor * n).max(1e-9).log2());
        // Along the other direction it averages several samples (placed as EXT_texture_filter_anisotropic suggests), which can take thin things below the cutoff.
        // Where a texel lies between pixels nothing is squeezed, and one sample will do.
        let taps = if lod > -1.0 { (major / minor.max(1e-20)).sqrt().ceil().clamp(1.0, 8.0) } else { 1.0 };
        let across = du.x * du.y + dv.x * dv.y;
        let long = if across.abs() > 1e-20 {
            Vec2::new(major - du.y * du.y - dv.y * dv.y, across).normalize_or_zero()
        } else if du.x.hypot(dv.x) > du.y.hypot(dv.y) {
            Vec2::X
        } else {
            Vec2::Y
        } * major.sqrt();
        Self { lod, taps, long }
    }

    /// Whether the texture at `st` is at least `cut` opaque.
    fn holds(&self, tex: &MipTex, st: Vec2, cut: f32) -> bool {
        let (n, need) = (self.taps as usize, self.taps * cut);
        let mut sum = 0.0;
        // Once the samples left cannot change the answer, they are not read.
        for k in 0..n {
            sum += tex.alpha(st + self.long * ((k as f32 + 1.0) / (self.taps + 1.0) - 0.5), self.lod);
            if sum >= need {
                return true;
            }
            if sum + ((n - 1 - k) as f32) < need {
                return false;
            }
        }
        false
    }
}

/// A mesh in its place, for [`GBuffer::draw_many`].
pub struct Piece<'a> {
    pub mesh: &'a MeshData,
    pub xf: Mat4,
    pub tint: Vec3,
    pub mat: &'a BakeMaterial<'a>,
    /// Its share of the sky, if it has one of its own.
    pub sky: Option<Vec4>,
}

/// What holds for all of a triangle, to work out the looks of any point on it.
struct Surface {
    s: [Vec3; 3],
    inv: f32,
    uv: [Vec2; 3],
    ns: [Vec3; 3],
    cs: [Vec3; 3],
    tan: Vec3,
    bit: Vec3,
    lod: f32,
    back: bool,
    skies: Option<(Vec4, [Vec4; 3])>,
}

impl Surface {
    #[allow(clippy::too_many_arguments)]
    fn new(mesh: &MeshData, ix: [usize; 3], s: [Vec3; 3], xf: &Mat4, nrm: &Mat3, tint: Vec3, texels: Option<f32>, sky: Option<Vec4>) -> Self {
        let area = (s[1].x - s[0].x) * (s[2].y - s[0].y) - (s[2].x - s[0].x) * (s[1].y - s[0].y);
        let inv = 1.0 / area;
        let uv = ix.map(|i| mesh.uvs[i]);
        let (duv1, duv2) = (uv[1] - uv[0], uv[2] - uv[0]);
        let det = duv1.x * duv2.y - duv2.x * duv1.y;
        let w = ix.map(|i| xf.transform_point3(mesh.positions[i]));
        let (e1, e2) = (w[1] - w[0], w[2] - w[0]);
        let (tan, bit) = if det.abs() > 1e-12 {
            let r = 1.0 / det;
            (((e1 * duv2.y - e2 * duv1.y) * r).normalize_or_zero(), ((e2 * duv1.x - e1 * duv2.x) * r).normalize_or_zero())
        } else {
            (Vec3::ZERO, Vec3::ZERO)
        };
        Self {
            inv,
            tan,
            bit,
            lod: Squeeze::of([duv1, duv2], &s, inv, texels).lod,
            ns: ix.map(|i| (*nrm * mesh.normals[i]).normalize_or(Vec3::Y)),
            cs: ix.map(|i| mesh.colors.get(i).copied().unwrap_or(Vec3::ONE) * tint),
            skies: sky.map(|inst| (inst, ix.map(|i| mesh.sky.get(i).copied().unwrap_or(Vec4::W)))),
            back: area > 0.0,
            s,
            uv,
        }
    }

    fn look(&self, at: Vec2, z: f32, mat: &BakeMaterial) -> GSample {
        let (s, uv) = (&self.s, &self.uv);
        let b0 = ((s[1].x - at.x) * (s[2].y - at.y) - (s[2].x - at.x) * (s[1].y - at.y)) * self.inv;
        let b1 = ((s[2].x - at.x) * (s[0].y - at.y) - (s[0].x - at.x) * (s[2].y - at.y)) * self.inv;
        let b2 = 1.0 - b0 - b1;
        let st = uv[0] * b0 + uv[1] * b1 + uv[2] * b2;
        let vcol = self.cs[0] * b0 + self.cs[1] * b1 + self.cs[2] * b2;
        let albedo = mat.albedo.map_or(vcol, |tex| tex.color(st, self.lod) * (vcol / mat.tint_ref).clamp(Vec3::splat(mat.tint_range.0), Vec3::splat(mat.tint_range.1)));
        let mut n = (self.ns[0] * b0 + self.ns[1] * b1 + self.ns[2] * b2).normalize_or(Vec3::Y);
        // As on a GPU, the winding decides which side is seen. Normals can be bent past the edge of a leaf.
        let turned = mat.two_sided && self.back;
        if turned {
            n = -n;
        }
        let surface = n;
        if let Some(nt) = mat.normal {
            let m = nt.data(st, self.lod) * 2.0 - Vec3::ONE;
            // A short map normal means the texel holds surfaces that disagree; keep that.
            n = (self.tan * m.x + self.bit * m.y + n * m.z.max(0.05)).normalize_or(n) * m.length().min(1.0);
        }
        let orm = mat.orm.map_or(Vec3::new(1.0, mat.default_rough, 0.0), |o| o.data(st, self.lod));
        let sky = self.skies.map_or([1.0; 2], |(inst, s)| {
            let own = s[0] * b0 + s[1] * b1 + s[2] * b2;
            [surface, -surface].map(|n| (sylva_core::open_to_sky(own, n) * sylva_core::open_to_sky(inst, n)).min(1.0))
        });
        GSample {
            z,
            sky,
            albedo,
            normal: n,
            surface,
            turned,
            ao: orm.x,
            rough: orm.y,
            sss: mat.sss.map_or(mat.through, |t| t.data(st, self.lod).x),
            foliage: if mat.is_foliage { 1.0 } else { 0.0 },
            thin: if mat.is_foliage || mat.through > 0.0 { 1.0 } else { 0.0 },
        }
    }
}

/// Only which pixels of a square view are covered: a `GBuffer` without looks. What covers a pixel first settles it, so
/// that many layers cost little more than one.
#[derive(Clone)]
pub struct Cover {
    side: usize,
    /// Only every so many-th row and column is drawn and kept.
    every: usize,
    kept: usize,
    to_px: Affine3A,
    /// Depth of what stands in the way; `DONE` where the pixel is covered.
    depth: Vec<f32>,
}

const DONE: f32 = f32::MAX;

impl Cover {
    pub fn new(side: usize, view: OrthoView) -> Self {
        Self::sparse(side, 1, view)
    }

    /// Of a view `side` wide only every `every`-th pixel each way, each covered or not just as if all of them were drawn.
    pub fn sparse(side: usize, every: usize, view: OrthoView) -> Self {
        let kept = side.div_ceil(every);
        let to_px = GBuffer { w: side, h: side, ss: 1, view, every: 1, px: Vec::new(), layer: None, sky: None }.projection();
        Self { side, every, kept, to_px, depth: vec![f32::NEG_INFINITY; kept * kept] }
    }

    /// Number of pixels kept.
    pub fn pixels(&self) -> usize {
        self.depth.len()
    }

    /// Number of covered pixels.
    pub fn count(&self) -> usize {
        self.depth.iter().filter(|z| **z == DONE).count()
    }

    /// Draws many solid meshes at once, each at its place.
    pub fn draw_many(&mut self, all: &[(&MeshData, Mat4)]) {
        let places: Vec<[Affine3A; 1]> = all.iter().map(|a| [Affine3A::from_mat4(a.1)]).collect();
        let parts: Vec<Part> = all.iter().zip(&places).map(|((m, _), places)| Part { positions: &m.positions, uvs: &[], indices: &m.indices, places, holes: None }).collect();
        match crate::visible::draw(&parts, &View { to_px: self.to_px, size: [self.kept as u32; 2], every: self.every as u32, layer: None }) {
            Some(seen) => self.depth.iter_mut().zip(seen).filter(|(d, f)| f.part != u32::MAX && f.z > **d).for_each(|(d, _)| *d = DONE),
            None => all.iter().for_each(|(m, xf)| self.draw_at(m, *xf, None, false)),
        }
    }

    /// Draws `mesh`, cut out by the alpha of `tex`. With `hide` it covers nothing itself, but hides what lies behind it.
    pub fn draw(&mut self, mesh: &MeshData, tex: Option<(&MipTex, f32)>, hide: bool) {
        self.draw_at(mesh, Mat4::IDENTITY, tex, hide);
    }

    pub fn draw_at(&mut self, mesh: &MeshData, xf: Mat4, tex: Option<(&MipTex, f32)>, hide: bool) {
        let part = Part { positions: &mesh.positions, uvs: &mesh.uvs, indices: &mesh.indices, places: &[Affine3A::from_mat4(xf)], holes: tex };
        if let Some(seen) = crate::visible::draw(&[part], &View { to_px: self.to_px, size: [self.kept as u32; 2], every: self.every as u32, layer: None }) {
            for (d, f) in self.depth.iter_mut().zip(seen).filter(|(d, f)| f.part != u32::MAX && f.z > **d) {
                *d = if hide { f.z } else { DONE };
            }
            return;
        }
        let size = self.side as f32;
        let to_px = self.to_px * Affine3A::from_mat4(xf);
        let moved: Vec<Vec3> = mesh.positions.iter().map(|p| Vec3::from(to_px.transform_point3a((*p).into()))).collect();
        for ix in mesh.indices.as_chunks::<3>().0 {
            let s = ix.map(|i| moved[i as usize]);
            let (lo, hi) = (s[0].min(s[1]).min(s[2]), s[0].max(s[1]).max(s[2]));
            if hi.x < 0.0 || hi.y < 0.0 || lo.x >= size || lo.y >= size {
                continue;
            }
            let area = (s[1].x - s[0].x) * (s[2].y - s[0].y) - (s[2].x - s[0].x) * (s[1].y - s[0].y);
            if area.abs() < 1e-7 {
                continue;
            }
            let (x0, x1) = (round_up((lo.x - 0.5).max(0.0)), round_down((hi.x - 0.5).min(size - 1.0)));
            let (y0, y1) = (round_up((lo.y - 0.5).max(0.0)), round_down((hi.y - 0.5).min(size - 1.0)));
            let every = self.every as i32;
            let (x0, y0) = ((x0 + every - 1) / every * every, (y0 + every - 1) / every * every);
            if x1 < x0 || y1 < y0 {
                continue;
            }
            let inv = 1.0 / area;
            let uv = ix.map(|i| mesh.uvs[i as usize]);
            let squeeze = tex.map(|(t, _)| Squeeze::of([uv[1] - uv[0], uv[2] - uv[0]], &s, inv, Some(t.texel_count())));
            for py in (y0..=y1).step_by(self.every) {
                let fy = py as f32 + 0.5;
                for px in (x0..=x1).step_by(self.every) {
                    let i = py as usize / self.every * self.kept + px as usize / self.every;
                    if self.depth[i] == DONE {
                        continue;
                    }
                    let fx = px as f32 + 0.5;
                    let b0 = ((s[1].x - fx) * (s[2].y - fy) - (s[2].x - fx) * (s[1].y - fy)) * inv;
                    let b1 = ((s[2].x - fx) * (s[0].y - fy) - (s[0].x - fx) * (s[2].y - fy)) * inv;
                    let b2 = 1.0 - b0 - b1;
                    if b0 < 0.0 || b1 < 0.0 || b2 < 0.0 {
                        continue;
                    }
                    let z = b0 * s[0].z + b1 * s[1].z + b2 * s[2].z;
                    if z <= self.depth[i] {
                        continue;
                    }
                    if let (Some((t, cut)), Some(q)) = (tex, &squeeze) && !q.holds(t, uv[0] * b0 + uv[1] * b1 + uv[2] * b2, cut) {
                        continue;
                    }
                    self.depth[i] = if hide { z } else { DONE };
                }
            }
        }
    }
}

pub struct GBuffer {
    pub w: usize,
    pub h: usize,
    pub ss: usize,
    pub view: OrthoView,
    /// Only every so many-th row and column is drawn and kept.
    pub every: usize,
    pub px: Vec<GSample>,
    /// Only what lies this close to a given depth is drawn: one depth for each pixel, and the distance allowed.
    pub layer: Option<(Vec<f32>, f32)>,
    /// What the instance drawn next sees of the sky. `None` leaves the sky out, for parts drawn on their own.
    pub sky: Option<Vec4>,
}

/// One resolved output pixel.
#[derive(Clone, Copy)]
pub struct Resolved {
    pub coverage: f32,
    pub albedo: Vec3,
    pub normal: Vec3,
    /// Length of the averaged unit normals: 1 = flat, towards 0 = needles pointing everywhere.
    /// A single texel normal over-states diffuse light by exactly this factor.
    pub coherence: f32,
    pub z: f32,
    pub ao: f32,
    pub rough: f32,
    pub sss: f32,
    pub foliage: f32,
    /// 1 on what passes light: leaves and petals.
    pub thin: f32,
}

impl GBuffer {
    pub fn new(w: usize, h: usize, ss: usize, view: OrthoView) -> Self {
        Self { w: w * ss, h: h * ss, ss, view, every: 1, px: vec![EMPTY; w * h * ss * ss], layer: None, sky: None }
    }

    /// A square view `w` wide of which only every `every`-th texel each way is wanted, drawn just as if all of them were.
    pub fn sparse(w: usize, every: usize, view: OrthoView) -> Self {
        let kept = w.div_ceil(every);
        Self { w, h: w, ss: 1, view, every, px: vec![EMPTY; kept * kept], layer: None, sky: None }
    }

    /// World to (pixel x, pixel y, depth).
    fn projection(&self) -> Affine3A {
        let (v, w, h) = (&self.view, self.w as f32, self.h as f32);
        let (x, y) = (v.right * (0.5 * w / v.half.x), v.up * (-0.5 * h / v.half.y));
        let turn = Mat3::from_cols(x, y, v.fwd).transpose();
        Affine3A::from_mat3_translation(turn, Vec3::new(w * 0.5, h * 0.5, 0.0) - turn * v.center)
    }

    /// Rasterise `mesh` (optionally only the listed triangle ids) under `xf`.
    /// A body: bark, and what the accent material covers of it, such as snow or a sawn face.
    pub fn draw_body(&mut self, mesh: &MeshData, tris: Option<&[u32]>, [bark, accent]: [&BakeMaterial; 2]) {
        if !mesh.mat_ids.contains(&2) {
            return self.draw(mesh, tris, Mat4::IDENTITY, Vec3::ONE, bark);
        }
        let all: Vec<u32> = tris.map_or_else(|| (0..mesh.triangle_count() as u32).collect(), <[u32]>::to_vec);
        let (cover, wood): (Vec<u32>, Vec<u32>) = all.into_iter().partition(|t| mesh.mat_ids[mesh.indices[*t as usize * 3] as usize] == 2);
        self.draw(mesh, Some(&wood), Mat4::IDENTITY, Vec3::ONE, bark);
        self.draw(mesh, Some(&cover), Mat4::IDENTITY, Vec3::ONE, accent);
    }

    /// Finds what is in front first and works out its looks afterwards, once for each pixel, however many layers there are.
    pub fn draw(&mut self, mesh: &MeshData, tris: Option<&[u32]>, xf: Mat4, tint: Vec3, mat: &BakeMaterial) {
        let to_px = self.projection() * Affine3A::from_mat4(xf);
        let count = tris.map_or(mesh.indices.len() / 3, <[u32]>::len);
        let (wf, hf) = (self.w as f32, self.h as f32);
        let kept = self.w.div_ceil(self.every);
        let every = self.every as i32;
        // Corners are shared: all are moved at once if all are needed.
        let place = |p: &Vec3| Vec3::from(to_px.transform_point3a((*p).into()));
        let moved: Vec<Vec3> = if tris.is_none() { mesh.positions.iter().map(place).collect() } else { Vec::new() };
        let corners = |t: usize| [mesh.indices[t * 3] as usize, mesh.indices[t * 3 + 1] as usize, mesh.indices[t * 3 + 2] as usize];
        let texels = mat.albedo.map(MipTex::texel_count);
        // The triangle in front, by pixel, and the pixels in the order they were first hit.
        thread_local!(static FRONT: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) });
        FRONT.with(|f| {
            let front = &mut *f.borrow_mut();
            if front.len() < self.px.len() {
                front.resize(self.px.len(), u32::MAX);
            }
            let mut hit: Vec<u32> = Vec::new();
            let fast = {
                // Of a few triangles only their own corners are sent.
                let own = tris.map(|l| {
                    let all: Vec<usize> = l.iter().flat_map(|t| corners(*t as usize)).collect();
                    let uvs: Vec<Vec2> = all.iter().map(|i| mesh.uvs[*i]).collect();
                    (all.iter().map(|i| mesh.positions[*i]).collect::<Vec<Vec3>>(), uvs, (0..all.len() as u32).collect::<Vec<u32>>())
                });
                let (positions, uvs, indices) = own.as_ref().map_or((&mesh.positions, &mesh.uvs, &mesh.indices), |o| (&o.0, &o.1, &o.2));
                let part = Part { positions, uvs, indices, places: &[Affine3A::from_mat4(xf)], holes: mat.albedo.filter(|_| mat.alpha_cut > 0.0).map(|t| (t, mat.alpha_cut)) };
                crate::visible::draw(&[part], &View { to_px: self.projection(), size: [kept as u32, (self.px.len() / kept) as u32], every: self.every as u32, layer: self.layer.as_ref().map(|l| (&l.0[..], l.1)) })
            };
            for (i, f) in fast.iter().flatten().enumerate() {
                if f.part != u32::MAX && f.z > self.px[i].z {
                    self.px[i].z = f.z;
                    front[i] = tris.map_or(f.triangle, |l| l[f.triangle as usize]);
                    hit.push(i as u32);
                }
            }
            for k in 0..if fast.is_some() { 0 } else { count } {
                let t = tris.map_or(k, |l| l[k] as usize);
                let ix = corners(t);
                // Most needles cover no pixel centre, so nothing else is worked out until one is known to be covered.
                let s = if tris.is_none() { ix.map(|i| moved[i]) } else { ix.map(|i| place(&mesh.positions[i])) };
                let (lo, hi) = (s[0].min(s[1]).min(s[2]), s[0].max(s[1]).max(s[2]));
                if hi.x < 0.0 || hi.y < 0.0 || lo.x >= wf || lo.y >= hf {
                    continue;
                }
                let area = (s[1].x - s[0].x) * (s[2].y - s[0].y) - (s[2].x - s[0].x) * (s[1].y - s[0].y);
                if area.abs() < 1e-7 {
                    continue;
                }
                let (x0, x1) = (round_up((lo.x - 0.5).max(0.0)), round_down((hi.x - 0.5).min(wf - 1.0)));
                let (y0, y1) = (round_up((lo.y - 0.5).max(0.0)), round_down((hi.y - 0.5).min(hf - 1.0)));
                let (x0, y0) = ((x0 + every - 1) / every * every, (y0 + every - 1) / every * every);
                if x1 < x0 || y1 < y0 {
                    continue;
                }
                let inv = 1.0 / area;
                let holes = mat.albedo.filter(|_| mat.alpha_cut > 0.0).map(|tex| {
                    let uv = ix.map(|i| mesh.uvs[i]);
                    (tex, uv, Squeeze::of([uv[1] - uv[0], uv[2] - uv[0]], &s, inv, texels))
                });
                // How the weights of the first two corners change along a row.
                let (d0, d1) = ((s[1].y - s[2].y) * inv, (s[2].y - s[0].y) * inv);
                for py in (y0..=y1).step_by(self.every) {
                    let fy = py as f32 + 0.5;
                    let at0 = ((s[1].x - 0.5) * (s[2].y - fy) - (s[2].x - 0.5) * (s[1].y - fy)) * inv;
                    let at1 = ((s[2].x - 0.5) * (s[0].y - fy) - (s[0].x - 0.5) * (s[2].y - fy)) * inv;
                    for px in (x0..=x1).step_by(self.every) {
                        let (b0, b1) = (at0 + d0 * px as f32, at1 + d1 * px as f32);
                        let b2 = 1.0 - b0 - b1;
                        if b0 < 0.0 || b1 < 0.0 || b2 < 0.0 {
                            continue;
                        }
                        let z = b0 * s[0].z + b1 * s[1].z + b2 * s[2].z;
                        let i = py as usize / self.every * kept + px as usize / self.every;
                        if z <= self.px[i].z || self.layer.as_ref().is_some_and(|(at, reach)| (z - at[i]).abs() > *reach) {
                            continue;
                        }
                        if let Some((tex, uv, squeeze)) = &holes
                            && !squeeze.holds(tex, uv[0] * b0 + uv[1] * b1 + uv[2] * b2, mat.alpha_cut)
                        {
                            continue;
                        }
                        self.px[i].z = z;
                        if front[i] == u32::MAX {
                            hit.push(i as u32);
                        }
                        front[i] = t as u32;
                    }
                }
            }

            let hit = hit.into_iter().map(|i| (i, std::mem::replace(&mut front[i as usize], u32::MAX))).collect();
            self.paint(hit, mesh, xf, tint, mat);
        });
    }

    /// Works out the looks of pixels whose height is known, each given with the triangle that it shows.
    pub fn paint(&mut self, mut hit: Vec<(u32, u32)>, mesh: &MeshData, xf: Mat4, tint: Vec3, mat: &BakeMaterial) {
        let kept = self.w.div_ceil(self.every);
        let to_px = self.projection() * Affine3A::from_mat4(xf);
        let nrm = Mat3::from_mat4(xf).inverse().transpose();
        let texels = mat.albedo.map(|t| t.texel_count() * (self.ss * self.ss) as f32);
        // Samples of one pixel that show the same triangle share its looks, as on a GPU that smooths edges. Neighbours mostly show the
        // same one too, so what holds for all of it is kept.
        hit.sort_unstable();
        let ss = self.ss;
        // For every pixel of a row, the samples worked out so far.
        let mut done: Vec<Vec<(u32, u32)>> = vec![Vec::new(); if ss > 1 { kept / ss } else { 0 }];
        let mut row = usize::MAX;
        let mut last: Option<(u32, Surface)> = None;
        for (i, t) in hit {
            let i = i as usize;
            let (x, y) = (i % kept, i / kept);
            let z = self.px[i].z;
            if ss > 1 {
                if y / ss != row {
                    row = y / ss;
                    done.iter_mut().for_each(Vec::clear);
                }
                if let Some((_, k)) = done[x / ss].iter().find(|d| d.0 == t) {
                    self.px[i] = GSample { z, ..self.px[*k as usize] };
                    continue;
                }
                done[x / ss].push((t, i as u32));
            }
            if last.as_ref().is_none_or(|l| l.0 != t) {
                let ix = mesh.indices[t as usize * 3..][..3].try_into().map(|c: [u32; 3]| c.map(|i| i as usize)).unwrap();
                let s = ix.map(|i| Vec3::from(to_px.transform_point3a(mesh.positions[i].into())));
                last = Some((t, Surface::new(mesh, ix, s, &xf, &nrm, tint, texels, self.sky)));
            }
            let middle = Vec2::new((x * self.every) as f32 + 0.5, (y * self.every) as f32 + 0.5);
            self.px[i] = last.as_ref().unwrap().1.look(middle, z, mat);
        }
    }

    /// Draws many solid meshes at once.
    pub fn draw_many(&mut self, all: &[Piece]) {
        let kept = self.w.div_ceil(self.every);
        // Copies of the same mesh are one thing to a GPU.
        let mut kinds: Vec<(Vec<usize>, Vec<Affine3A>)> = Vec::new();
        let mut known = std::collections::HashMap::new();
        for (i, p) in all.iter().enumerate() {
            let k = *known.entry(std::ptr::from_ref(p.mesh)).or_insert_with(|| {
                kinds.push(Default::default());
                kinds.len() - 1
            });
            kinds[k].0.push(i);
            kinds[k].1.push(Affine3A::from_mat4(p.xf));
        }
        let solid = all.iter().all(|a| a.mat.albedo.is_none() || a.mat.alpha_cut <= 0.0);
        let parts: Vec<Part> = kinds.iter().map(|(which, places)| (all[which[0]].mesh, places)).map(|(m, places)| Part { positions: &m.positions, uvs: &[], indices: &m.indices, places, holes: None }).collect();
        let view = View { to_px: self.projection(), size: [kept as u32, (self.px.len() / kept) as u32], every: self.every as u32, layer: self.layer.as_ref().map(|l| (&l.0[..], l.1)) };
        let sky = self.sky;
        if let Some(seen) = Some(()).filter(|()| solid).and_then(|()| crate::visible::draw(&parts, &view)) {
            let mut hits = vec![Vec::new(); all.len()];
            for (i, f) in seen.iter().enumerate() {
                if f.part != u32::MAX && self.raise(i, f.z) {
                    hits[kinds[f.part as usize].0[f.place as usize]].push((i as u32, f.triangle));
                }
            }
            for (p, hit) in all.iter().zip(hits).filter(|h| !h.1.is_empty()) {
                self.sky = p.sky.or(sky);
                self.paint(hit, p.mesh, p.xf, p.tint, p.mat);
            }
        } else {
            for p in all {
                self.sky = p.sky.or(sky);
                self.draw(p.mesh, None, p.xf, p.tint, p.mat);
            }
        }
        self.sky = sky;
    }

    /// Puts in what is in front of everything so far, and tells whether it is.
    pub fn raise(&mut self, i: usize, z: f32) -> bool {
        let front = z > self.px[i].z;
        if front {
            self.px[i].z = z;
        }
        front
    }

    /// Which of the pixels of the whole view is the `i`-th of those kept.
    pub fn whole(&self, i: usize) -> usize {
        let kept = self.w.div_ceil(self.every);
        i / kept * self.every * self.w + i % kept * self.every
    }

    /// Darken samples that sit behind nearby geometry (leaf-on-leaf occlusion a flat card cannot cast itself).
    pub fn apply_cavity_ao(&mut self, radius_m: f32, strength: f32) {
        let rx = (radius_m / (2.0 * self.view.half.x) * self.w as f32).max(1.5);
        let ry = (radius_m / (2.0 * self.view.half.y) * self.h as f32).max(1.5);
        let dirs: Vec<(i32, i32)> = (0..12)
            .map(|k| {
                let r = ((k as f32 + 0.5) / 12.0).sqrt();
                let a = k as f32 * 2.399_963;
                ((a.cos() * r * rx).round() as i32, (a.sin() * r * ry).round() as i32)
            })
            .collect();
        let z: Vec<f32> = self.px.iter().map(|p| p.z).collect();
        let (w, h) = (self.w as i32, self.h as i32);
        // Once for each pixel, at the sample nearest to its middle that shows something.
        let ss = self.ss as i32;
        let mut order: Vec<(i32, i32)> = (0..ss * ss).map(|k| (k % ss, k / ss)).collect();
        order.sort_by_key(|(x, y)| (2 * x + 1 - ss).pow(2) + (2 * y + 1 - ss).pow(2));
        for by in (0..h).step_by(self.ss) {
            for bx in (0..w).step_by(self.ss) {
                let Some((x, y)) = order.iter().map(|(x, y)| (bx + x, by + y)).find(|(x, y)| z[(y * w + x) as usize].is_finite()) else { continue };
                let i = (y * w + x) as usize;
                let mut occ = 0.0;
                for &(dx, dy) in &dirs {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= w || ny >= h {
                        continue;
                    }
                    let zn = z[(ny * w + nx) as usize];
                    if zn.is_finite() {
                        occ += ((zn - z[i]) / radius_m).clamp(0.0, 1.0);
                    }
                }
                for (dx, dy) in &order {
                    self.px[((by + dy) * w + bx + dx) as usize].ao *= 1.0 - strength * (occ / dirs.len() as f32);
                }
            }
        }
    }

    /// Box-resolve supersamples. Attributes average over covered samples only, so edges never pick up background.
    pub fn resolve(&self) -> Vec<Option<Resolved>> {
        let (w, h, ss) = (self.w / self.ss, self.h / self.ss, self.ss);
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let mut acc = Resolved {
                    coverage: 0.0, albedo: Vec3::ZERO, normal: Vec3::ZERO, coherence: 1.0, z: 0.0,
                    ao: 0.0, rough: 0.0, sss: 0.0, foliage: 0.0, thin: 0.0,
                };
                let mut n = 0.0f32;
                for sy in 0..ss {
                    for sx in 0..ss {
                        let p = &self.px[(y * ss + sy) * self.w + x * ss + sx];
                        if p.z.is_finite() {
                            n += 1.0;
                            acc.albedo += p.albedo;
                            acc.normal += p.normal;
                            acc.z += p.z;
                            acc.ao += p.ao * p.sky[0];
                            acc.rough += p.rough;
                            acc.sss += p.sss;
                            acc.foliage += p.foliage;
                            acc.thin += p.thin;
                        }
                    }
                }
                if n == 0.0 {
                    out.push(None);
                    continue;
                }
                let k = 1.0 / n;
                out.push(Some(Resolved {
                    coverage: n / (ss * ss) as f32,
                    albedo: acc.albedo * k,
                    normal: acc.normal.normalize_or(self.view.fwd),
                    coherence: (acc.normal * k).length().min(1.0),
                    z: acc.z * k,
                    ao: acc.ao * k,
                    rough: acc.rough * k,
                    sss: acc.sss * k,
                    foliage: acc.foliage * k,
                    thin: acc.thin * k,
                }));
            }
        }
        out
    }
}

/// What one pixel sees of a plant.
#[derive(Clone, Copy)]
pub struct Seen {
    /// Distance along the view's forward axis; `-inf` where nothing is seen.
    pub z: f32,
    /// Row in the organ table, or `u32::MAX` for the trunk.
    pub organ: u32,
    /// 0 = wood, 1 = leaves, 2 = flowers and fruit.
    pub part: u8,
    pub triangle: u32,
}

const NOTHING: Seen = Seen { z: f32::NEG_INFINITY, organ: u32::MAX, part: 0, triangle: 0 };

/// The nearest triangle in every pixel of a square frame around the whole plant, every twig in full.
///
/// Only pixel centres count, which is right on average however thin the needles are. Nothing but position is worked out,
/// so this runs several times faster than [`GBuffer::draw`].
pub fn plant_visibility(asset: &GeneratedAsset, parts: &[PrototypeMesh], center: Vec3, r: f32, frame: (Vec3, Vec3, Vec3), px: usize, foliage: bool) -> Vec<Seen> {
    let org = &asset.graph.organs;
    let (right, up, dir) = frame;
    let k = 0.5 * px as f32 / r;
    let turn = Mat3::from_cols(right * k, up * -k, dir).transpose();
    let to_px = Affine3A::from_mat3_translation(turn, Vec3::new(px as f32 * 0.5, px as f32 * 0.5, 0.0) - turn * center);
    let reach: Vec<f32> = parts
        .iter()
        .map(|p| [&p.wood, &p.foliage, &p.accent].iter().flat_map(|m| &m.positions).map(|q| q.length_squared()).fold(0.0, f32::max).sqrt())
        .collect();
    let draw = |seen: &mut [Seen], at: &mut Vec<Vec3>, m: &MeshData, xf: Affine3A, organ: u32, part: u8| {
        at.clear();
        at.extend(m.positions.iter().map(|p| Vec3::from(xf.transform_point3a((*p).into())) - Vec3::new(0.5, 0.5, 0.0)));
        let top = Vec2::splat(px as f32 - 1.0);
        for (triangle, t) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = t.map(|i| at[i as usize]);
            let [pa, pb, pc] = [a, b, c].map(Vec3::truncate);
            let (lo, hi) = (pa.min(pb).min(pc).max(Vec2::ZERO), pa.max(pb).max(pc).min(top));
            let (x0, x1, y0, y1) = (round_up(lo.x), round_down(hi.x), round_up(lo.y), round_down(hi.y));
            if x1 < x0 || y1 < y0 {
                continue;
            }
            let area = (pb - pa).perp_dot(pc - pa);
            let side = area.signum();
            for y in y0 as usize..=y1 as usize {
                for x in x0 as usize..=x1 as usize {
                    let q = Vec2::new(x as f32, y as f32);
                    let (wc, wa, wb) = ((pb - pa).perp_dot(q - pa), (pc - pb).perp_dot(q - pb), (pa - pc).perp_dot(q - pc));
                    if wc * side >= 0.0 && wa * side >= 0.0 && wb * side >= 0.0 && area != 0.0 {
                        let z = (a.z * wa + b.z * wb + c.z * wc) / area;
                        let s = &mut seen[y * px + x];
                        if z > s.z {
                            *s = Seen { z, organ, part, triangle: triangle as u32 };
                        }
                    }
                }
            }
        }
    };
    // Every copy of a part goes to the GPU at once.
    let mut which: Vec<Vec<u32>> = vec![Vec::new(); parts.len()];
    org.proto_id.iter().enumerate().for_each(|(i, k)| if let Some(w) = which.get_mut(k.0 as usize) { w.push(i as u32) });
    let places: Vec<Vec<Affine3A>> = which.iter().map(|w| w.iter().map(|i| Affine3A::from_mat4(org.matrix(*i as usize))).collect()).collect();
    let body = &asset.skeleton_mesh;
    let mut all = vec![Part { positions: &body.positions, uvs: &[], indices: &body.indices, places: &[Affine3A::IDENTITY], holes: None }];
    for (p, places) in parts.iter().zip(&places) {
        all.extend([&p.wood, &p.foliage, &p.accent][..if foliage { 3 } else { 1 }].iter().map(|m| Part { positions: &m.positions, uvs: &[], indices: &m.indices, places, holes: None }));
    }
    if let Some(seen) = crate::visible::draw(&all, &View { to_px, size: [px as u32; 2], every: 1, layer: None }) {
        let kinds = if foliage { 3 } else { 1 };
        return seen
            .into_iter()
            .map(|f| match f.part {
                u32::MAX => NOTHING,
                0 => Seen { z: f.z, organ: u32::MAX, part: 0, triangle: f.triangle },
                k => Seen { z: f.z, organ: which[(k as usize - 1) / kinds][f.place as usize], part: ((k as usize - 1) % kinds) as u8, triangle: f.triangle },
            })
            .collect();
    }
    const PARTS: usize = 8;
    (0..PARTS)
        .into_par_iter()
        .map(|slice| {
            let (mut seen, mut at) = (vec![NOTHING; px * px], Vec::new());
            if slice == 0 {
                draw(&mut seen, &mut at, &asset.skeleton_mesh, to_px, u32::MAX, 0);
            }
            for i in (slice..org.len()).step_by(PARTS) {
                let id = org.proto_id[i].0 as usize;
                let Some(p) = parts.get(id) else { continue };
                let margin = reach[id] * org.scale[i].max_element() * k;
                let q = to_px.transform_point3(org.position[i]);
                if q.x < -margin || q.y < -margin || q.x > px as f32 + margin || q.y > px as f32 + margin {
                    continue;
                }
                let xf = to_px * Affine3A::from_mat4(org.matrix(i));
                draw(&mut seen, &mut at, &p.wood, xf, i as u32, 0);
                if foliage {
                    draw(&mut seen, &mut at, &p.foliage, xf, i as u32, 1);
                    draw(&mut seen, &mut at, &p.accent, xf, i as u32, 2);
                }
            }
            seen
        })
        .reduce_with(|mut a, b| {
            a.iter_mut().zip(b).for_each(|(x, y)| {
                if y.z > x.z {
                    *x = y;
                }
            });
            a
        })
        .unwrap_or_default()
}

/// Share of a square frame that the whole plant covers.
pub fn plant_coverage(asset: &GeneratedAsset, parts: &[PrototypeMesh], center: Vec3, r: f32, dir: Vec3, px: usize, foliage: bool) -> f32 {
    let (right, up) = crate::cards::basis(dir);
    let seen = plant_visibility(asset, parts, center, r, (right, up, dir), px, foliage);
    seen.iter().filter(|s| s.z.is_finite()).count() as f32 / (px * px) as f32
}

/// Flood colours of covered pixels outwards inside one tile so mips and bilinear taps never see background.
/// `alpha` is left untouched. `rect` = (x, y, w, h) in pixels.
pub fn dilate_tile(img: &mut ImageBuf, covered: &mut [bool], rect: (usize, usize, usize, usize)) {
    let (x0, y0, w, h) = rect;
    let stride = img.width as usize;
    // Push-pull: average down until every texel is filled, then fill holes back up.
    let mut levels: Vec<(usize, usize, Vec<[f32; 4]>)> = Vec::new();
    let mut base = vec![[0.0f32; 4]; w * h];
    for y in 0..h {
        for x in 0..w {
            if covered[y * w + x] {
                let i = ((y0 + y) * stride + x0 + x) * 4;
                base[y * w + x] = [img.data[i] as f32, img.data[i + 1] as f32, img.data[i + 2] as f32, 1.0];
            }
        }
    }
    levels.push((w, h, base));
    while levels.last().is_some_and(|l| l.0 > 1 || l.1 > 1) {
        let (pw, ph, prev) = levels.last().unwrap();
        let (nw, nh) = (pw.div_ceil(2), ph.div_ceil(2));
        let mut next = vec![[0.0f32; 4]; nw * nh];
        for y in 0..*ph {
            for x in 0..*pw {
                let s = prev[y * pw + x];
                if s[3] > 0.0 {
                    let d = &mut next[(y / 2) * nw + x / 2];
                    for c in 0..3 {
                        d[c] += s[c];
                    }
                    d[3] += 1.0;
                }
            }
        }
        for d in &mut next {
            if d[3] > 0.0 {
                let k = 1.0 / d[3];
                *d = [d[0] * k, d[1] * k, d[2] * k, 1.0];
            }
        }
        levels.push((nw, nh, next));
    }
    for li in (0..levels.len() - 1).rev() {
        let (cw, _, coarse) = levels[li + 1].clone();
        let (lw, lh, fine) = &mut levels[li];
        for y in 0..*lh {
            for x in 0..*lw {
                if fine[y * *lw + x][3] == 0.0 {
                    fine[y * *lw + x] = coarse[(y / 2) * cw + x / 2];
                }
            }
        }
    }
    for y in 0..h {
        for x in 0..w {
            if !covered[y * w + x] {
                let s = levels[0].2[y * w + x];
                let i = ((y0 + y) * stride + x0 + x) * 4;
                for (v, c) in img.data[i..i + 3].iter_mut().zip(s) {
                    *v = c.round() as u8;
                }
                covered[y * w + x] = true;
            }
        }
    }
}
