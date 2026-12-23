//! The runtime shader's light model on the CPU, and how the baker uses it to make every LOD as bright as the plant.

use crate::impostor::cell_frame;
use crate::raster::{plant_visibility, BakeMaterial, GBuffer, OrthoView};
use glam::{Mat4, Vec2, Vec3, Vec4};
use rayon::prelude::*;
use std::collections::BTreeMap;
use sylva_core::{CrownField, GeneratedAsset};

pub(crate) fn luma(c: Vec3) -> f32 {
    c.x * 0.2126 + c.y * 0.7152 + c.z * 0.0722
}

/// Mean of max(n·sun, 0) over surfaces whose directions average to `n`. A length of 1 means they all agree,
/// 0.5 that they fill the hemisphere around `n`, 0 that they point everywhere.
pub(crate) fn mean_sun(n: Vec3, sun: Vec3) -> f32 {
    let c = n.length().min(1.0);
    let x = n.dot(sun) / n.length().max(1e-4);
    let half = 0.25 * (1.0 + x);
    if c > 0.5 { half + (x.max(0.0) - half) * (2.0 * c - 1.0) } else { 0.25 + (half - 0.25) * 2.0 * c }
}

/// A lit surface as the runtime shader sees it.
pub(crate) struct Lit {
    pub albedo: Vec3,
    /// May be shorter than 1 where the surfaces under a texel disagree.
    pub normal: Vec3,
    pub ao: f32,
    pub rough: f32,
    pub sss: f32,
    pub foliage: f32,
    /// Share of the sun that arrives.
    pub sun: f32,
    /// Share of the sky seen from here, deep in the crown or at its edge.
    pub sky: f32,
}

/// Light sent towards the camera, by how it got there: reflected, through the blade, and as highlights. The first two grow
/// with albedo, the last does not.
#[derive(Clone, Copy, Default)]
pub(crate) struct Sent {
    pub reflected: Vec3,
    pub through: Vec3,
    pub shine: Vec3,
}

impl Sent {
    pub fn total(&self) -> Vec3 {
        self.reflected + self.through + self.shine
    }
    pub fn lumas(&self) -> Vec3 {
        Vec3::new(luma(self.reflected), luma(self.through), luma(self.shine))
    }
    pub fn add(&mut self, o: &Sent, k: f32) {
        self.reflected += o.reflected * k;
        self.through += o.through * k;
        self.shine += o.shine * k;
    }
}

/// The sky as a matte surface facing `y` sees it.
fn sky_light(y: f32) -> Vec3 {
    Vec3::new(0.09, 0.09, 0.07).lerp(Vec3::new(0.21, 0.29, 0.42), y * 0.5 + 0.5)
}

/// What `shade` in the runtime shader sends towards `view`: the metallic-roughness material of glTF, with leaves that pass light.
pub(crate) fn shade(s: &Lit, view: Vec3, to_sun: Vec3) -> Sent {
    let sun = Vec3::new(1.0, 0.93, 0.80) * (2.8 * 0.92 * s.sun);
    let open = s.ao * s.sky;
    let n = s.normal;
    let agree = n.length().min(1.0);
    let dir = n / n.length().max(1e-4);
    // Where a texel stands for surfaces facing every way, its mean direction says nothing about the angle they are seen at.
    let nv = 0.5 + (dir.dot(view).abs().max(1e-3) - 0.5) * agree;

    let a2 = (s.rough.max(0.05).powi(4) + 2.0 * (1.0 - agree) / agree.max(0.05)).min(1.0);
    let h = (to_sun + view).normalize();
    let (nl, nh) = (dir.dot(to_sun).max(0.0), dir.dot(h).max(0.0));
    let lobe = nh * nh * (a2 - 1.0) + 1.0;
    let vis = 0.5 / (nl * (nv * nv * (1.0 - a2) + a2).sqrt() + nv * (nl * nl * (1.0 - a2) + a2).sqrt()).max(1e-4);
    let fresnel = 0.04 + 0.96 * (1.0 - view.dot(h).max(0.0)).powi(5);
    let glint = sun * (a2 / (lobe * lobe) * vis * fresnel * nl);

    let r = Vec4::new(1.0, 0.0425, 1.04, -0.04) + Vec4::new(-1.0, -0.0275, -0.572, 0.022) * s.rough;
    let a004 = (r.x * r.x).min((-9.28 * nv).exp2()) * r.x + r.y;
    let skin = 0.04 * (-1.04 * a004 + r.z) + 1.04 * a004 + r.w;
    let mirrored = (2.0 * dir.dot(view) * dir - view).y * (1.5 - 0.5 * s.rough) * agree;
    let gloss = sky_light(mirrored).max(Vec3::ZERO) * (skin * open);

    let reflected = s.albedo * (1.0 - skin) * (sky_light(n.y) * open + sun * mean_sun(n, to_sun));
    let through = if s.foliage > 0.5 {
        s.albedo * sylva_core::LEAF_THROUGH * s.sss * (sky_light(-n.y) * open + sun * mean_sun(-n, to_sun))
    } else {
        Vec3::ZERO
    };
    Sent { reflected, through, shine: glint + gloss }
}

/// How much more a surface must reflect, and how much more it must let through relative to that, to match `want` in every
/// view. `got` holds what it sends now, split as [`shade`] does.
pub(crate) fn solve_light(want: &[f32], got: &[Vec3], through_range: (f32, f32)) -> (f32, f32) {
    let (mut a, mut b, mut c, mut p, mut q) = (0.0f32, 0.0, 0.0, 0.0, 0.0);
    for (w, g) in want.iter().zip(got) {
        // Relative error counts, so that dim views matter as much as bright ones.
        let k = 1.0 / w.max(1e-5).powi(2);
        let t = w - g.z;
        a += g.x * g.x * k;
        b += g.x * g.y * k;
        c += g.y * g.y * k;
        p += g.x * t * k;
        q += g.y * t * k;
    }
    let det = a * c - b * b;
    let through = if det > 1e-4 * a * c && a * c > 0.0 {
        let (k, kt) = ((p * c - q * b) / det, (a * q - b * p) / det);
        if k > 1e-3 { (kt / k).clamp(through_range.0, through_range.1) } else { through_range.1 }
    } else {
        1.0f32.clamp(through_range.0, through_range.1)
    };
    (((p + through * q) / (a + 2.0 * through * b + through * through * c).max(1e-9)), through)
}

/// How many times more light leaves can pass before their masks, stored up to 1, run out. `masks` are those of the leaves.
pub(crate) fn headroom(masks: impl Iterator<Item = f32>) -> f32 {
    let mut m: Vec<f32> = masks.filter(|m| *m > 0.05).collect();
    if m.is_empty() {
        return 1.0;
    }
    let k = m.len() * 9 / 10;
    1.0 / m.select_nth_unstable_by(k, f32::total_cmp).1.min(1.0)
}

/// The tint that, with `through` times the transmission, brings `got` to `want` in every colour channel.
pub(crate) fn solve_tint(want: &[Vec3], got: &[Sent], through: f32) -> Vec3 {
    let channel = |c: usize| {
        let (w, g): (Vec<f32>, Vec<Vec3>) = want.iter().zip(got).map(|(w, g)| (w[c], Vec3::new(g.reflected[c], g.through[c], g.shine[c]))).unzip();
        solve_light(&w, &g, (through, through)).0
    };
    Vec3::new(channel(0), channel(1), channel(2))
}

/// A tint that may differ between surfaces that face up and surfaces that face sideways.
#[derive(Clone, Copy)]
pub(crate) struct Tint {
    base: Vec3,
    up: Vec3,
}

impl Tint {
    /// Solves for the tint that brings `got` to `want` in every colour channel, with `through` times the transmission.
    /// `got_up` is the light of the same thing with every colour scaled by how far its surface faces up or down.
    ///
    /// Seen from above a plant shows other cards than from the side, and one tint cannot suit both.
    pub fn solve(want: &[Vec3], got: &[Sent], got_up: &[Sent], through: f32) -> Self {
        let mut out = Self { base: Vec3::ONE, up: Vec3::ZERO };
        for c in 0..3 {
            // The slope is held back a little, so that it only moves for a clear gain.
            let hold = 0.02 * want.len() as f32;
            let (mut a, mut b, mut d, mut p, mut q) = (0.0f32, 0.0, hold, 0.0, 0.0);
            for ((w, g), u) in want.iter().zip(got).zip(got_up) {
                let k = 1.0 / w[c].max(1e-5);
                let (x, y, t) = ((g.reflected[c] + through * g.through[c]) * k, (u.reflected[c] + through * u.through[c]) * k, (w[c] - g.shine[c]) * k);
                (a, b, d, p, q) = (a + x * x, b + x * y, d + y * y, p + x * t, q + y * t);
            }
            let det = (a * d - b * b).max(1e-9);
            (out.base[c], out.up[c]) = ((p * d - q * b) / det, (a * q - b * p) / det);
        }
        out
    }

    pub fn at(&self, normal: Vec3) -> Vec3 {
        (self.base + self.up * normal.y.abs()).clamp(Vec3::splat(0.6), Vec3::splat(1.6))
    }

    /// Colours scaled by how far each surface faces up or down, for [`Tint::solve`].
    pub fn upward(m: &sylva_core::MeshData) -> sylva_core::MeshData {
        let mut m = m.clone();
        m.colors.iter_mut().zip(&m.normals).for_each(|(c, n)| *c *= n.y.abs());
        m
    }
}

/// Directions to look from, as cells of the impostor grid: three level views and one from well above.
pub(crate) const VIEWS: [(usize, usize); 4] = [(7, 3), (3, 0), (0, 4), (3, 2)];
/// Suns to look under, as azimuth from +X towards +Z and elevation in degrees: morning, forenoon, and noon on either side.
const SUNS: [(f32, f32); 6] = [(60.0, 45.0), (130.0, 15.0), (250.0, 15.0), (330.0, 45.0), (200.0, 68.0), (20.0, 68.0)];
/// (index into `VIEWS`, index into `SUNS`): every view under every sun.
pub(crate) const LOOKS: [(usize, usize); 24] = {
    let (mut out, mut i) = ([(0, 0); 24], 0);
    while i < out.len() {
        out[i] = (i / SUNS.len(), i % SUNS.len());
        i += 1;
    }
    out
};

pub(crate) fn sun_dir(i: usize) -> Vec3 {
    let ((sa, ca), (se, ce)) = (SUNS[i].0.to_radians().sin_cos(), SUNS[i].1.to_radians().sin_cos());
    Vec3::new(ca * ce, se, sa * ce)
}

fn frame_of(fwd: Vec3) -> (Vec3, Vec3, Vec3) {
    let right = Vec3::Y.cross(fwd).normalize_or(Vec3::X);
    (right, fwd.cross(right), fwd)
}

const SHADOW_PX: usize = 1024;
/// How far a point steps off its surface before it looks for the sun, as a share of the frame's radius.
const STEP: f32 = 0.002;

/// The frame a plant is measured in.
pub(crate) struct Stage {
    pub center: Vec3,
    pub radius: f32,
    pub crown: Option<CrownField>,
    /// A plant that is all body, such as a cactus: its wood is tinted along with its cards.
    pub all_body: bool,
}

impl Stage {
    fn frame(&self, (right, up, fwd): (Vec3, Vec3, Vec3), px: usize) -> GBuffer {
        GBuffer::new(px, px, 1, OrthoView { center: self.center, right, up, fwd, half: Vec2::splat(self.radius) })
    }

    /// Mean light towards the camera in every look, split as [`shade`] does. Light from wood all counts as the last part,
    /// the one that does not change with the leaves.
    fn measure(&self, px: usize, view: &(dyn Fn(&mut GBuffer) + Sync), shadows: &[Vec<f32>]) -> Vec<Sent> {
        let views: Vec<GBuffer> = VIEWS
            .par_iter()
            .map(|&v| {
                let mut gb = self.frame(cell_frame(v.0, v.1), px);
                view(&mut gb);
                gb
            })
            .collect();
        LOOKS
            .par_iter()
            .map(|&(v, s)| {
                let (gb, (sx, sy, sun)) = (&views[v], frame_of(sun_dir(s)));
                let (mut sum, mut n) = (Sent::default(), 0.0f32);
                for (i, p) in gb.px.iter().enumerate().filter(|p| p.1.z.is_finite()) {
                    let at = |i: usize| ((i as f32 + 0.5) / px as f32 * 2.0 - 1.0) * self.radius;
                    let q = gb.view.right * at(i % px) - gb.view.up * at(i / px) + gb.view.fwd * p.z;
                    let sky = self.crown.map_or(1.0, |c| c.ambient(q + self.center));
                    let q = q + p.surface * (STEP * self.radius * p.surface.dot(sun).signum());
                    let texel = |v: f32| ((v / self.radius * 0.5 + 0.5) * SHADOW_PX as f32).clamp(0.0, SHADOW_PX as f32 - 1.0) as usize;
                    let near = shadows[s][texel(-q.dot(sy)) * SHADOW_PX + texel(q.dot(sx))];
                    let sun_in = if near > q.dot(sun) + STEP * self.radius { 0.0 } else { 1.0 };
                    let lit = Lit { albedo: p.albedo, normal: p.normal, ao: p.ao, rough: p.rough, sss: p.sss, foliage: p.foliage, sun: sun_in, sky };
                    let light = shade(&lit, gb.view.fwd, sun);
                    sum.add(&if self.all_body || p.foliage > 0.5 { light } else { Sent { shine: light.total(), ..Default::default() } }, 1.0);
                    n += 1.0;
                }
                let mut mean = Sent::default();
                mean.add(&sum, 1.0 / n.max(1.0));
                mean
            })
            .collect()
    }

    /// Light from the plant itself, every twig in full. `mats` are wood, leaves, flowers and fruit.
    pub fn plant(&self, asset: &GeneratedAsset, mats: [&BakeMaterial; 3], foliage: bool) -> Vec<Vec3> {
        const PX: usize = 256;
        let org = &asset.graph.organs;
        let draw = |gb: &mut GBuffer| {
            let v = gb.view;
            // Find the visible triangles first, then shade only those.
            let mut parts: BTreeMap<(u32, u8), Vec<u32>> = BTreeMap::new();
            for s in plant_visibility(asset, self.center, self.radius, (v.right, v.up, v.fwd), PX, foliage).iter().filter(|s| s.z.is_finite()) {
                parts.entry((s.organ, s.part)).or_default().push(s.triangle);
            }
            for ((organ, part), mut tris) in parts {
                tris.sort_unstable();
                tris.dedup();
                if organ == u32::MAX {
                    gb.draw(&asset.skeleton_mesh, Some(&tris), Mat4::IDENTITY, Vec3::ONE, mats[0]);
                    continue;
                }
                let i = organ as usize;
                let p = &asset.prototypes[org.proto_id[i].0 as usize];
                let tint = crate::cards::instance_tint(org.seasonal_tint[i]);
                gb.draw([&p.wood, &p.foliage, &p.accent][part as usize], Some(&tris), org.matrix(i), tint, mats[part as usize]);
            }
        };
        // One at a time: each is already drawn in parallel.
        let shadows: Vec<Vec<f32>> = (0..SUNS.len())
            .map(|s| plant_visibility(asset, self.center, self.radius, frame_of(sun_dir(s)), SHADOW_PX, foliage).iter().map(|s| s.z).collect())
            .collect();
        self.measure(PX, &draw, &shadows).iter().map(Sent::total).collect()
    }

    /// How far each sun reaches into anything that can be drawn.
    pub fn shadows(&self, draw: &(dyn Fn(&mut GBuffer) + Sync)) -> Vec<Vec<f32>> {
        (0..SUNS.len())
            .into_par_iter()
            .map(|s| {
                let mut gb = self.frame(frame_of(sun_dir(s)), SHADOW_PX);
                draw(&mut gb);
                gb.px.iter().map(|p| p.z).collect()
            })
            .collect()
    }

    /// Light from anything that can be drawn, seen at `px` pixels.
    pub fn stand_in(&self, px: usize, draw: &(dyn Fn(&mut GBuffer) + Sync), shadows: &[Vec<f32>]) -> Vec<Sent> {
        self.measure(px, draw, shadows)
    }
}
