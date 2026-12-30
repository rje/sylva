//! Hard shadows of the sun, as an engine finds them: in a map of the surfaces nearest to it.

use crate::raster::{MipTex, round_down, round_up};
use crate::visible::{Part, View};
use glam::{Affine3A, Vec2, Vec3, Vec3A};
use rayon::prelude::*;
use sylva_core::{GeneratedAsset, MeshData, PrototypeMesh};

/// Something that stands in the light: a mesh, where it is placed, and the texture that says where it has holes.
pub(crate) struct Caster<'a> {
    pub mesh: &'a MeshData,
    pub place: Affine3A,
    pub holes: Option<(&'a MipTex, f32)>,
}

impl<'a> Caster<'a> {
    pub fn solid(mesh: &'a MeshData) -> Self {
        Self { mesh, place: Affine3A::IDENTITY, holes: None }
    }

    pub fn cut_out(mesh: &'a MeshData, tex: &'a MipTex, cut: f32) -> Self {
        Self { mesh, place: Affine3A::IDENTITY, holes: Some((tex, cut)) }
    }

    /// The whole plant, with or without what is not wood.
    pub fn plant(asset: &'a GeneratedAsset, parts: &'a [PrototypeMesh], leaves: bool) -> Vec<Self> {
        let org = &asset.graph.organs;
        let mut out = vec![Self::solid(&asset.skeleton_mesh)];
        for i in 0..org.len() {
            let Some(p) = parts.get(org.proto_id[i].0 as usize) else { continue };
            let place = Affine3A::from_mat4(org.matrix(i));
            out.extend([&p.wood, &p.foliage, &p.accent][..if leaves { 3 } else { 1 }].iter().filter(|m| !m.is_empty()).map(|mesh| Self { mesh, place, holes: None }));
        }
        out
    }
}

struct Map {
    sun: Vec3,
    /// From the world to a column, a row and a height toward the sun.
    to_px: Affine3A,
    high: Vec<f32>,
}

/// One map for each of a few suns, over a square that holds the whole plant.
pub(crate) struct Shadows {
    maps: Vec<Map>,
    texel: f32,
}

impl Shadows {
    const PX: usize = 1024;

    pub fn new(center: Vec3, radius: f32, suns: &[Vec3], casters: &[Caster]) -> Self {
        let half = Self::PX as f32 * 0.5;
        // The same mesh in many places is one thing to a GPU.
        let mut kinds: Vec<(&Caster, Vec<Affine3A>)> = Vec::new();
        let mut known = std::collections::HashMap::new();
        for c in casters {
            let k = *known.entry(std::ptr::from_ref(c.mesh)).or_insert_with(|| {
                kinds.push((c, Vec::new()));
                kinds.len() - 1
            });
            kinds[k].1.push(c.place);
        }
        let maps = suns
            .par_iter()
            .map(|&sun| {
                let (x, y) = sun.any_orthonormal_pair();
                let turn = glam::Mat3::from_cols(x * (half / radius), y * (half / radius), sun).transpose();
                let mut map = Map { sun, to_px: Affine3A::from_mat3_translation(turn, Vec3::new(half, half, 0.0) - turn * center), high: vec![f32::NEG_INFINITY; Self::PX * Self::PX] };
                let parts: Vec<Part> = kinds.iter().map(|(c, places)| Part { positions: &c.mesh.positions, uvs: &c.mesh.uvs, indices: &c.mesh.indices, places, holes: c.holes }).collect();
                if let Some(seen) = crate::visible::draw(&parts, &View { to_px: map.to_px, size: [Self::PX as u32; 2], every: 1, layer: None }) {
                    map.high.iter_mut().zip(seen).filter(|s| s.1.part != u32::MAX).for_each(|(h, f)| *h = f.z);
                    return map;
                }
                let mut moved = Vec::new();
                casters.iter().for_each(|c| map.draw(c, &mut moved));
                map
            })
            .collect();
        Self { maps, texel: radius / half }
    }

    /// The share of light from this sun, one of those the maps were made for, that reaches a surface facing `n` or the opposite: all or nothing.
    pub fn sun_on(&self, p: Vec3, n: Vec3, sun: Vec3) -> f32 {
        self.on(self.maps.iter().position(|m| m.sun == sun).expect("a map for every sun"), p, n)
    }

    /// Toward the `k`-th sun.
    pub fn sun(&self, k: usize) -> Vec3 {
        self.maps[k].sun
    }

    /// The same for the `k`-th sun.
    pub fn on(&self, k: usize, p: Vec3, n: Vec3) -> f32 {
        let map = &self.maps[k];
        let at = map.to_px.transform_point3(p);
        if !(0.0..Self::PX as f32).contains(&at.x) || !(0.0..Self::PX as f32).contains(&at.y) {
            return 1.0;
        }
        // The map knows the height in the middle of its texel. There the surface itself is this much higher than at the point.
        let turn = map.to_px.matrix3;
        let facing = turn * Vec3A::from(n);
        let (dx, dy) = (at.x.floor() + 0.5 - at.x, at.y.floor() + 0.5 - at.y);
        let steep = if facing.z.abs() > 1e-3 { -(facing.x * dx + facing.y * dy) * self.texel * self.texel / facing.z } else { 0.0 };
        let own = at.z + steep.clamp(-2.0 * self.texel, 2.0 * self.texel) + 0.15 * self.texel;
        let dark = map.high[at.y as usize * Self::PX + at.x as usize] > own;
        f32::from(!dark)
    }
}

impl Map {
    fn draw(&mut self, s: &Caster, moved: &mut Vec<Vec3A>) {
        let xf = self.to_px * s.place;
        // Points of the grid stand in the middle of its squares.
        moved.clear();
        moved.extend(s.mesh.positions.iter().map(|p| xf.transform_point3a(Vec3A::from(*p)) - Vec3A::new(0.5, 0.5, 0.0)));
        let last = Vec3A::splat(Shadows::PX as f32 - 1.0);
        for t in s.mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| moved[i as usize]);
            let (lo, hi) = (a.min(b).min(c).max(Vec3A::ZERO), a.max(b).max(c).min(last));
            let (x0, x1, y0, y1) = (round_up(lo.x), round_down(hi.x), round_up(lo.y), round_down(hi.y));
            // Most needles cover no point of the grid.
            if x1 < x0 || y1 < y0 {
                continue;
            }
            let (e1, e2) = (b - a, c - a);
            let area = e1.x * e2.y - e2.x * e1.y;
            if area.abs() < 1e-9 {
                continue;
            }
            for y in y0 as usize..=y1 as usize {
                for x in x0 as usize..=x1 as usize {
                    let (dx, dy) = (x as f32 - a.x, y as f32 - a.y);
                    let (u, v) = ((dx * e2.y - e2.x * dy) / area, (e1.x * dy - dx * e1.y) / area);
                    if u < 0.0 || v < 0.0 || u + v > 1.0 {
                        continue;
                    }
                    let (at, z) = (&mut self.high[y * Shadows::PX + x], a.z + e1.z * u + e2.z * v);
                    if z > *at && s.holes.is_none_or(|(tex, cut)| {
                        let [q, r, s]: [Vec2; 3] = t.map(|i| s.mesh.uvs[i as usize]);
                        tex.alpha(q + (r - q) * u + (s - q) * v, 0.0) >= cut
                    }) {
                        *at = z;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rays::Solid;
    use sylva_core::ImageBuf;

    #[test]
    fn maps_of_the_sun_agree_with_rays() {
        let mut m = MeshData::default();
        for i in 0..400u32 {
            let f = |k: u32| (((i * 7 + k) as f32 * 12.9898).sin() * 43.7).rem_euclid(1.0) - 0.5;
            let p = Vec3::new(f(0), f(1), f(2));
            m.positions.extend([p, p + Vec3::new(f(3), f(4), 0.0) * 0.3, p + Vec3::new(0.0, f(5), f(6)) * 0.3]);
            m.indices.extend([i * 3, i * 3 + 1, i * 3 + 2]);
        }
        let s = Solid::new(&[&m]);
        let suns = [Vec3::new(0.3, 0.9, 0.1), Vec3::new(-0.8, 0.4, 0.3), Vec3::new(0.2, 0.5, -0.9)].map(Vec3::normalize);
        let maps = Shadows::new(Vec3::ZERO, 1.0, &suns, &[Caster::solid(&m)]);
        let (mut dark, mut wrong, mut all) = (0, 0, 0);
        for (i, sun) in (0..400).flat_map(|i| suns.iter().map(move |s| (i, s))) {
            let [a, b, c] = [0, 1, 2].map(|k| m.positions[i * 3 + k]);
            let n = (b - a).cross(c - a).normalize_or_zero();
            // What the sun only grazes gets no light to speak of, shaded or not.
            if n.dot(*sun).abs() < 0.2 {
                continue;
            }
            let from = (a + b + c) / 3.0;
            let truth = s.blocks((from + n * (0.0005 * n.dot(*sun).signum())).into(), (*sun).into());
            (dark, wrong, all) = (dark + truth as u32, wrong + (truth != (maps.sun_on(from, n, *sun) < 0.5)) as u32, all + 1);
        }
        assert!(dark > all / 5 && dark < all * 4 / 5, "{dark} of {all}");
        // They may differ within a step of the grid from an edge.
        assert!(wrong * 100 < all * 3, "{wrong} of {all}");
    }

    #[test]
    fn a_card_shades_only_where_it_is_painted() {
        // A square card, its left half empty.
        let mut img = ImageBuf::new(64, 64);
        for (i, p) in img.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            *p = [90, 90, 90, if i % 64 < 32 { 0 } else { 255 }];
        }
        let tex = MipTex::colour(&img);
        let mut m = MeshData::default();
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            m.positions.push(Vec3::new(x, 0.5, -y));
            m.uvs.push(Vec2::new(x, y));
        }
        m.indices = vec![0, 1, 2, 0, 2, 3];
        let maps = Shadows::new(Vec3::ZERO, 2.0, &[Vec3::Y], &[Caster::cut_out(&m, &tex, 0.5)]);
        for (x, lit) in [(0.1, true), (0.4, true), (0.6, false), (0.9, false), (1.1, true)] {
            assert_eq!(maps.sun_on(Vec3::new(x, 0.0, -0.3), Vec3::Y, Vec3::Y) > 0.5, lit, "{x}");
        }
    }
}
