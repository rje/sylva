//! The runtime shader's light model on the CPU, and how the baker uses it to make every LOD as bright as the plant.

use crate::impostor::cell_frame;
use crate::raster::{plant_visibility, BakeMaterial, GBuffer, GSample, OrthoView};
use crate::shadow::{Caster, Shadows};
use glam::{Mat4, Vec2, Vec3, Vec4};
use rayon::prelude::*;
use std::collections::BTreeMap;
use sylva_core::{GeneratedAsset, PrototypeMesh};

pub(crate) fn luma(c: Vec3) -> f32 {
    c.x * 0.2126 + c.y * 0.7152 + c.z * 0.0722
}

/// Mean of max(n·sun, 0) over surfaces whose directions average to `n`. A length of 1 means they all agree,
/// 0.5 that they fill the hemisphere around `n`, 0 that they point everywhere.
pub(crate) fn mean_sun(n: Vec3, sun: Vec3) -> f32 {
    mean_facing(n.length().min(1.0), n.dot(sun) / n.length().max(1e-4))
}

/// The same for a mean `c` long at an angle to the sun whose cosine is `x`.
fn mean_facing(c: f32, x: f32) -> f32 {
    let half = 0.25 * (1.0 + x);
    if c > 0.5 { half + (x.max(0.0) - half) * (2.0 * c - 1.0) } else { 0.25 + (half - 0.25) * 2.0 * c }
}

/// What a screen shows of light, 0 to 1, as the runtime's tone curve has it, and how steeply that rises.
pub(crate) fn shown(light: f32) -> (f32, f32) {
    let curve = |l: f32| {
        let x = l.max(1e-5) * 0.92;
        ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0).powf(1.0 / 2.2)
    };
    let e = 1e-3 + light * 0.02;
    (curve(light), (curve(light + e) - curve(light)) / e)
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
    /// Share of the open sky's light on the side that is seen, and on the other.
    pub sky: [f32; 2],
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
pub(crate) fn sky_light(y: f32) -> Vec3 {
    Vec3::new(0.09, 0.09, 0.07).lerp(Vec3::new(0.21, 0.29, 0.42), y * 0.5 + 0.5)
}

/// The light of the full sun.
const SUN: Vec3 = Vec3::new(2.576, 2.39568, 2.0608);

/// What `shade` in the runtime shader sends towards `view`: the metallic-roughness material of glTF, with leaves that pass light.
pub(crate) fn shade(s: &Lit, view: Vec3, to_sun: Vec3) -> Sent {
    Seen::new(s, view).under(to_sun, s.sun)
}

/// The share of light that a surface seen at an angle of cosine `nv` mirrors before it reaches the colour.
fn skin(rough: f32, nv: f32) -> f32 {
    let r = Vec4::new(1.0, 0.0425, 1.04, -0.04) + Vec4::new(-1.0, -0.0275, -0.572, 0.022) * rough;
    let a004 = (r.x * r.x).min((-9.28 * nv).exp2()) * r.x + r.y;
    0.04 * (-1.04 * a004 + r.z) + 1.04 * a004 + r.w
}

/// A surface seen from one side, with all that no sun changes worked out once.
pub(crate) struct Seen {
    view: Vec3,
    normal: Vec3,
    /// How long the normal is, at least a little.
    long: f32,
    nv: f32,
    a2: f32,
    /// The part of the highlight's masking that hangs on the view alone.
    mask: f32,
    /// Colour of what is reflected and of what comes through, and the sky's light on either side.
    front: Vec3,
    back: Vec3,
    sky: [Vec3; 2],
    gloss: Vec3,
}

impl Seen {
    pub fn new(s: &Lit, view: Vec3) -> Self {
        let [open, behind] = s.sky.map(|v| s.ao * v);
        let n = s.normal;
        let (agree, long) = (n.length().min(1.0), n.length().max(1e-4));
        let dir = n / long;
        // Where a texel stands for surfaces facing every way, its mean direction says nothing about the angle they are seen at.
        let nv = 0.5 + (dir.dot(view).abs().max(1e-3) - 0.5) * agree;
        let a2 = (s.rough.max(0.05).powi(4) + 2.0 * (1.0 - agree) / agree.max(0.05)).min(1.0);

        let skin = skin(s.rough, nv);
        let mirrored = (2.0 * dir.dot(view) * dir - view).y * (1.5 - 0.5 * s.rough) * agree;
        let tint = if s.foliage > 0.5 { sylva_core::LEAF_THROUGH } else { Vec3::ONE };
        Self {
            view,
            normal: n,
            long,
            nv,
            a2,
            mask: (nv * nv * (1.0 - a2) + a2).sqrt(),
            front: s.albedo * (1.0 - skin),
            back: s.albedo * tint * s.sss,
            sky: [sky_light(n.y) * open, sky_light(-n.y) * behind],
            gloss: sky_light(mirrored).max(Vec3::ZERO) * (skin * open),
        }
    }

    /// What [`shade`] sends but for the highlights.
    pub fn body(s: &Lit, view: Vec3, to_sun: Vec3) -> Vec3 {
        let n = s.normal;
        let (agree, long) = (n.length().min(1.0), n.length().max(1e-4));
        let nv = 0.5 + ((n / long).dot(view).abs().max(1e-3) - 0.5) * agree;
        let tint = if s.foliage > 0.5 { sylva_core::LEAF_THROUGH } else { Vec3::ONE };
        let open = s.sky.map(|v| s.ao * v);
        let [mut front, mut back] = [sky_light(n.y) * open[0], sky_light(-n.y) * open[1]];
        if s.sun > 0.0 {
            let x = n.dot(to_sun) / long;
            let sun = SUN * s.sun;
            (front, back) = (front + sun * mean_facing(agree, x), back + sun * mean_facing(agree, -x));
        }
        s.albedo * ((1.0 - skin(s.rough, nv)) * front + tint * s.sss * back)
    }

    /// Under a sun of which `share` arrives.
    pub fn under(&self, to_sun: Vec3, share: f32) -> Sent {
        if share == 0.0 {
            return Sent { reflected: self.front * self.sky[0], through: self.back * self.sky[1], shine: self.gloss };
        }
        let sun = SUN * share;
        let (nv, a2) = (self.nv, self.a2);
        let (c, x) = (self.long.min(1.0), self.normal.dot(to_sun) / self.long);
        let mut shine = self.gloss;
        // No highlight on the side away from the sun.
        if x > 0.0 {
            let h = (to_sun + self.view).normalize();
            let nh = (self.normal.dot(h) / self.long).max(0.0);
            let lobe = nh * nh * (a2 - 1.0) + 1.0;
            let vis = 0.5 / (x * self.mask + nv * (x * x * (1.0 - a2) + a2).sqrt()).max(1e-4);
            let fresnel = 0.04 + 0.96 * (1.0 - self.view.dot(h).max(0.0)).powi(5);
            shine += sun * (a2 / (lobe * lobe) * vis * fresnel * x);
        }
        let reflected = self.front * (self.sky[0] + sun * mean_facing(c, x));
        let through = self.back * (self.sky[1] + sun * mean_facing(c, -x));
        Sent { reflected, through, shine }
    }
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

/// Views, as cells of the impostor grid, and suns that tell how bright a thing looks on a screen: level and from high up, each
/// with a low and a high sun, and halfway between.
pub(crate) const SCREEN: [((usize, usize), [usize; 2]); 3] = [((7, 3), [1, 5]), ((5, 6), [0, 3]), ((3, 5), [2, 4])];
/// Size the plant is drawn at for that.
pub(crate) const FINE_PX: usize = 1024;

fn both([a, b]: [(f32, f32); 2]) -> (f32, f32) {
    (a.0 + b.0, a.1 + b.1)
}

/// What a screen shows of one pixel, times the number of its samples. Given are their sum and that number.
fn mean_of((sum, n): (f32, f32)) -> f32 {
    shown(sum / n.max(1.0)).0 * n
}

/// The same for a pixel that shows many more points than the ones given, which come in two halves. Few points overstate the contrast, twice as
/// much with half of them, so the difference between half and all is taken off once more.
pub(crate) fn mean_shown(halves: [(f32, f32); 2]) -> f32 {
    2.0 * mean_of(both(halves)) - mean_of(halves[0]) - mean_of(halves[1])
}

/// The light of every texel, look by look. See [`Stage::texels`].
pub(crate) struct Texels {
    px: usize,
    /// From what can be changed, the part of that from surfaces facing up or down, and from the rest.
    looks: Vec<Vec<[f32; 3]>>,
}

impl Texels {
    /// Mean brightness on a screen where the view is `wide` pixels across, look by look, with `gain.x` times the light of what can be changed
    /// and `gain.y` more of what faces up or down. `whole` stands for the plant itself, of which a pixel shows far more than the few texels here.
    pub fn shown(&self, wide: usize, gain: Vec2, whole: bool) -> Vec<f32> {
        let one = |texels: &Vec<[f32; 3]>| {
            let mut pixels = vec![[(0.0f32, 0.0f32); 2]; wide * wide];
            for (i, t) in texels.iter().enumerate().filter(|(_, t)| !t[0].is_nan()) {
                let (x, y) = (i % self.px, i / self.px);
                let p = &mut pixels[y * wide / self.px * wide + x * wide / self.px][(x + y) % 2];
                (p.0, p.1) = (p.0 + t[0] * gain.x + t[1] * gain.y + t[2], p.1 + 1.0);
            }
            pixels.iter().map(|p| if whole { mean_shown(*p) } else { mean_of(both(*p)) }).sum::<f32>() / pixels.iter().map(|p| both(*p).1).sum::<f32>().max(1.0)
        };
        self.looks.par_iter().map(one).collect()
    }

    /// How much more light a level must send to look as bright as the plant, and how much more again what faces up or down.
    ///
    /// Equal light is not enough. A far level has fewer samples in a pixel than the plant has leaves, so its pixels differ more, and
    /// a screen shows an uneven surface darker than an even one of the same light. For `whole` see [`Self::shown`].
    pub fn gain(&self, plant: &Texels, wide: usize, whole: bool) -> Vec2 {
        const STEP: f32 = 0.05;
        let want = plant.shown(wide, Vec2::X, whole);
        let off = |gain: Vec2| -> Vec<f32> { self.shown(wide, gain, false).iter().zip(&want).map(|(g, w)| g / w.max(1e-3) - 1.0).collect() };
        let mut gain = Vec2::X;
        for _ in 0..3 {
            let (now, x, y) = (off(gain), off(gain + Vec2::X * STEP), off(gain + Vec2::Y * STEP));
            // Held back a little, so that they only move for a clear gain.
            let mut a = [[0.02, 0.0, 0.02 * (1.0 - gain.x)], [0.0, 0.02, -0.02 * gain.y]];
            for ((o, x), y) in now.iter().zip(x).zip(y) {
                let row = [(x - o) / STEP, (y - o) / STEP, -o];
                a.iter_mut().zip(row).for_each(|(a, r)| a.iter_mut().zip(row).for_each(|(a, c)| *a += r * c));
            }
            let [x, y] = crate::regions::eliminate(a);
            gain.x = (gain.x + x).clamp(0.8, 1.35);
            gain.y = (gain.x + gain.y + y).clamp(0.8, 1.35) - gain.x;
        }
        gain
    }
}

/// Size the plant itself is drawn at to be measured.
pub(crate) const PLANT_PX: usize = 256;

/// The frame a plant is measured in.
pub(crate) struct Stage {
    pub center: Vec3,
    pub radius: f32,
    /// A plant that is all body, such as a cactus: its wood is tinted along with its cards.
    pub all_body: bool,
}

impl Stage {
    fn frame(&self, (right, up, fwd): (Vec3, Vec3, Vec3), px: usize, every: usize) -> GBuffer {
        let mut gb = GBuffer::sparse(px, every, OrthoView { center: self.center, right, up, fwd, half: Vec2::splat(self.radius) });
        gb.sky = Some(Vec4::W);
        gb
    }

    /// Mean light towards the camera in every look, split as [`shade`] does. Light from wood all counts as the last part,
    /// the one that does not change with the leaves. The second is the same with every colour that can change scaled by how far its
    /// surface faces up or down, for [`Tint::solve`].
    pub fn measure(&self, px: usize, view: &(dyn Fn(&mut GBuffer) + Sync), dark: &Shadows) -> (Vec<Sent>, Vec<Sent>) {
        // Drawn at full size, or its textures would be read too coarsely. For the mean a part of its texels is enough.
        let step = (px / crate::regions::WIDE).max(1);
        let views: Vec<GBuffer> = VIEWS
            .par_iter()
            .map(|&v| {
                let mut gb = self.frame(cell_frame(v.0, v.1), px, step);
                view(&mut gb);
                gb
            })
            .collect();
        LOOKS
            .par_iter()
            .map(|&(v, s)| {
                let (gb, sun) = (&views[v], sun_dir(s));
                let (mut sum, mut up, mut n) = (Sent::default(), Sent::default(), 0.0f32);
                let wide = px.div_ceil(step);
                for (i, p) in gb.px.iter().enumerate().filter(|p| p.1.z.is_finite()) {
                    let at = |i: usize| (((i * step) as f32 + 0.5) / px as f32 * 2.0 - 1.0) * self.radius;
                    let q = self.center + gb.view.right * at(i % wide) - gb.view.up * at(i / wide) + gb.view.fwd * p.z;
                    let sun_in = dark.sun_on(q, p.surface, sun);
                    let lit = Lit { albedo: p.albedo, normal: p.normal, ao: p.ao, rough: p.rough, sss: p.sss, foliage: p.foliage, sun: sun_in, sky: p.sky };
                    let light = shade(&lit, gb.view.fwd, sun);
                    let light = if self.all_body || p.foliage > 0.5 { light } else { Sent { shine: light.total(), ..Default::default() } };
                    let y = p.surface.y.abs();
                    sum.add(&light, 1.0);
                    up.add(&Sent { reflected: light.reflected * y, through: light.through * y, ..light }, 1.0);
                    n += 1.0;
                }
                let mean = |s: Sent| {
                    let mut m = Sent::default();
                    m.add(&s, 1.0 / n.max(1.0));
                    m
                };
                (mean(sum), mean(up))
            })
            .unzip()
    }

    /// Light towards the camera from every texel of a few looks: from what can be changed, and from the rest. NaN where nothing is.
    pub fn texels(&self, px: usize, draw: &(dyn Fn(&mut GBuffer) + Sync), dark: &Shadows, changes: &(dyn Fn(&GSample) -> bool + Sync)) -> Texels {
        let looks = SCREEN
            .par_iter()
            .flat_map(|&(view, suns)| {
                let mut gb = self.frame(cell_frame(view.0, view.1), px, 1);
                draw(&mut gb);
                suns.map(|s| {
                    let sun = sun_dir(s);
                    let texel = |(i, p): (usize, &GSample)| {
                        if !p.z.is_finite() {
                            return [f32::NAN; 3];
                        }
                        let at = |i: usize| ((i as f32 + 0.5) / px as f32 * 2.0 - 1.0) * self.radius;
                        let q = self.center + gb.view.right * at(i % px) - gb.view.up * at(i / px) + gb.view.fwd * p.z;
                        let sun_in = dark.sun_on(q, p.surface, sun);
                        let light = shade(&Lit { albedo: p.albedo, normal: p.normal, ao: p.ao, rough: p.rough, sss: p.sss, foliage: p.foliage, sun: sun_in, sky: p.sky }, gb.view.fwd, sun);
                        let (own, shine) = (luma(light.reflected + light.through), luma(light.shine));
                        if changes(p) { [own, own * p.surface.y.abs(), shine] } else { [0.0, 0.0, own + shine] }
                    };
                    gb.px.par_iter().enumerate().map(texel).collect::<Vec<_>>()
                })
            })
            .collect();
        Texels { px, looks }
    }

    /// The shade of these things under each of the suns.
    pub fn shade(&self, casters: &[Caster]) -> Shadows {
        Shadows::new(self.center, self.radius, &std::array::from_fn::<_, { SUNS.len() }, _>(sun_dir), casters)
    }

    /// Light from the plant itself, every twig in full. `mats` are wood, leaves, flowers and fruit.
    pub fn plant(&self, asset: &GeneratedAsset, parts: &[PrototypeMesh], dark: &Shadows, mats: [&BakeMaterial; 3], foliage: bool) -> Vec<Vec3> {
        self.measure(PLANT_PX, &self.draw_plant(asset, parts, PLANT_PX, mats, foliage), dark).0.iter().map(Sent::total).collect()
    }

    /// Draws the plant itself into a frame `px` wide.
    pub fn draw_plant<'a>(&'a self, asset: &'a GeneratedAsset, parts: &'a [PrototypeMesh], px: usize, mats: [&'a BakeMaterial<'a>; 3], foliage: bool) -> impl Fn(&mut GBuffer) + Sync + 'a {
        let org = &asset.graph.organs;
        move |gb: &mut GBuffer| {
            let v = gb.view;
            // What is in front says which triangle each pixel shows, so nothing has to be drawn again.
            let front = plant_visibility(asset, parts, self.center, self.radius, (v.right, v.up, v.fwd), px, foliage);
            let mut seen: BTreeMap<(u32, u8), Vec<(u32, u32)>> = BTreeMap::new();
            for i in 0..gb.px.len() {
                let s = &front[gb.whole(i)];
                if s.z.is_finite() && gb.raise(i, s.z) {
                    seen.entry((s.organ, s.part)).or_default().push((i as u32, s.triangle));
                }
            }
            for ((organ, part), hit) in seen {
                // Measured with the leaves on, so it says nothing about the bare tree.
                gb.sky = foliage.then(|| org.sky.get(organ as usize).copied().unwrap_or(Vec4::W));
                if organ == u32::MAX {
                    let body = &asset.skeleton_mesh;
                    let (cover, wood) = hit.into_iter().partition(|(_, t)| body.mat_ids.get(body.indices[*t as usize * 3] as usize) == Some(&2));
                    gb.paint(wood, body, Mat4::IDENTITY, Vec3::ONE, mats[0]);
                    gb.paint(cover, body, Mat4::IDENTITY, Vec3::ONE, mats[2]);
                    continue;
                }
                let i = organ as usize;
                let p = &parts[org.proto_id[i].0 as usize];
                let tint = crate::cards::instance_tint(org.seasonal_tint[i]);
                gb.paint(hit, [&p.wood, &p.foliage, &p.accent][part as usize], org.matrix(i), tint, mats[part as usize]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_samples_of_a_plant_stand_for_many() {
        // Leaves at random, half of them lit. A pixel holds four samples here; with very many it would show their mean.
        let at = |i: usize| if sylva_core::splitmix64(i as u64).is_multiple_of(2) { 0.4 } else { 0.1 };
        let plant = Texels { px: 256, looks: vec![(0..256 * 256).map(|i| [at(i), 0.0, 0.0]).collect()] };
        let [few, many] = [false, true].map(|whole| shown(0.25).0 - plant.shown(128, Vec2::X, whole)[0]);
        assert!(few > 0.01 && many.abs() < 0.3 * few, "{few} {many}");
    }

    #[test]
    fn an_uneven_surface_needs_more_light_to_look_as_bright() {
        // The same light on average: once in every texel, once twice as much in every other column.
        let of = |f: &dyn Fn(usize) -> f32| Texels { px: 16, looks: vec![(0..256).map(|i| [f(i % 16), 0.0, 0.0]).collect()] };
        let (even, rough) = (of(&|_| 0.3), of(&|x| if x % 2 == 0 { 0.6 } else { 0.0 }));
        // With a pixel for each texel it shows; two texels in a pixel even out.
        assert!(rough.gain(&even, 16, false).x > 1.1, "{}", rough.gain(&even, 16, false));
        assert!((rough.gain(&even, 8, false) - Vec2::X).length() < 0.01, "{}", rough.gain(&even, 8, false));
    }
}
