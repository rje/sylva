//! Does anything stand between a point and the light? Rays against the plant itself, or against the cards that stand in for it.

use crate::raster::{round_down, round_up, MipTex};
use glam::{Affine3A, Vec2, Vec3, Vec3A};
use rayon::prelude::*;
use sylva_core::{GeneratedAsset, MeshData};

const LEAF: usize = 4;

struct Node {
    lo: Vec3A,
    hi: Vec3A,
    /// First item of a leaf, or the second child of a branch; the first child comes right after it.
    at: u32,
    count: u32,
    /// Along which a branch was split; the first child has the lower part.
    axis: u32,
}

/// A tree of boxes, and the order its leaves list the items in.
#[derive(Default)]
struct Tree {
    nodes: Vec<Node>,
    order: Vec<u32>,
}

impl Tree {
    fn new(boxes: &[(Vec3A, Vec3A)]) -> Self {
        let mut t = Self { nodes: Vec::with_capacity(boxes.len()), order: (0..boxes.len() as u32).collect() };
        if !boxes.is_empty() {
            t.split(boxes, 0, boxes.len(), 0);
        }
        t
    }

    /// Splits where rays will meet the fewest boxes: the surface of each side times what is in it, tried at `BINS` places along each axis.
    fn split(&mut self, boxes: &[(Vec3A, Vec3A)], from: usize, to: usize, depth: usize) {
        const BINS: usize = 16;
        const NONE: (Vec3A, Vec3A) = (Vec3A::INFINITY, Vec3A::NEG_INFINITY);
        let join = |a: (Vec3A, Vec3A), b: (Vec3A, Vec3A)| (a.0.min(b.0), a.1.max(b.1));
        let items = &mut self.order[from..to];
        let (lo, hi) = items.iter().fold(NONE, |a, i| join(a, boxes[*i as usize]));
        let me = self.nodes.len();
        self.nodes.push(Node { lo, hi, at: from as u32, count: (to - from) as u32, axis: 0 });
        if to - from <= LEAF {
            return;
        }
        let mid = |i: u32| boxes[i as usize].0 + boxes[i as usize].1;
        let (a, b) = items.iter().fold(NONE, |(l, h), i| (l.min(mid(*i)), h.max(mid(*i))));
        let per = Vec3A::splat(BINS as f32) / (b - a).max(Vec3A::splat(1e-20));
        let bin = |i: u32, axis: usize| (((mid(i) - a) * per)[axis] as usize).min(BINS - 1);
        let mut best = (f32::INFINITY, 0, 0);
        // Beyond this depth halves keep the tree within the stack of a search.
        if depth < 36 {
            let mut bins = [[(NONE, 0u32); BINS]; 3];
            for i in items.iter() {
                let at = ((mid(*i) - a) * per).to_array();
                for (axis, row) in bins.iter_mut().enumerate() {
                    let b = &mut row[(at[axis] as usize).min(BINS - 1)];
                    *b = (join(b.0, boxes[*i as usize]), b.1 + 1);
                }
            }
            for (axis, row) in bins.iter().enumerate() {
                let cost = |((lo, hi), n): ((Vec3A, Vec3A), u32)| if n == 0 { 0.0 } else { let d = hi - lo; (d.x * d.y + d.y * d.z + d.z * d.x) * n as f32 };
                let mut right = [0.0; BINS];
                let mut sum = (NONE, 0);
                for k in (1..BINS).rev() {
                    sum = (join(sum.0, row[k].0), sum.1 + row[k].1);
                    right[k] = cost(sum);
                }
                sum = (NONE, 0);
                for k in 1..BINS {
                    sum = (join(sum.0, row[k - 1].0), sum.1 + row[k - 1].1);
                    let both = cost(sum) + right[k];
                    if sum.1 > 0 && (sum.1 as usize) < items.len() && both < best.0 {
                        best = (both, axis, k);
                    }
                }
            }
        }
        let (axis, half) = if best.0.is_finite() {
            let (_, axis, k) = best;
            let mut left = 0;
            for i in 0..items.len() {
                if bin(items[i], axis) < k {
                    items.swap(left, i);
                    left += 1;
                }
            }
            (axis, left)
        } else {
            let (axis, half) = ((b - a).max_position(), items.len() / 2);
            // Ties go by number, so the tree is the same on every run.
            items.select_nth_unstable_by(half, |x, y| mid(*x)[axis].total_cmp(&mid(*y)[axis]).then(x.cmp(y)));
            (axis, half)
        };
        self.split(boxes, from, from + half, depth + 1);
        self.nodes[me].at = self.nodes.len() as u32;
        self.nodes[me].count = 0;
        self.nodes[me].axis = axis as u32;
        self.split(boxes, from + half, to, depth + 1);
    }

    /// Whether `hit` holds for any item whose box the ray passes before `most` times `dir`.
    fn any(&self, from: Vec3A, dir: Vec3A, most: f32, mut hit: impl FnMut(u32) -> bool) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv = dir.recip();
        let mut stack = [0u32; 64];
        let mut n = 1;
        while n > 0 {
            n -= 1;
            let i = stack[n];
            let node = &self.nodes[i as usize];
            let (a, b) = ((node.lo - from) * inv, (node.hi - from) * inv);
            if a.min(b).max_element().max(0.0) > a.max(b).min_element().min(most) {
                continue;
            }
            if node.count > 0 {
                if self.order[node.at as usize..(node.at + node.count) as usize].iter().any(|k| hit(*k)) {
                    return true;
                }
            } else {
                // The nearer half first: what blocks a ray mostly stands close by.
                let up = dir[node.axis as usize] >= 0.0;
                stack[n] = if up { node.at } else { i + 1 };
                stack[n + 1] = if up { i + 1 } else { node.at };
                n += 2;
            }
        }
        false
    }
}

/// Triangles as a corner and two edges.
pub(crate) struct Solid<'a> {
    tree: Tree,
    tris: Vec<[Vec3A; 3]>,
    /// The same triangles by their corners, to move each corner only once.
    corners: (Vec<Vec3A>, Vec<[u32; 3]>),
    /// Cards let light through where their texture is empty: a coordinate and two edges for each triangle, the texture, and the least alpha that blocks.
    holes: Option<(Vec<[Vec2; 3]>, &'a MipTex, f32)>,
}

impl<'a> Solid<'a> {
    pub fn cut_out(mesh: &MeshData, tex: &'a MipTex, cut: f32) -> Self {
        let uvs = mesh.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| mesh.uvs[i as usize]));
        Self { holes: Some((uvs.map(|t| [t[0], t[1] - t[0], t[2] - t[0]]).collect(), tex, cut)), ..Self::new(&[mesh]) }
    }

    pub fn new(meshes: &[&MeshData]) -> Self {
        let mut tris = Vec::new();
        let mut corners = (Vec::new(), Vec::new());
        for m in meshes {
            let first = corners.0.len() as u32;
            corners.0.extend(m.positions.iter().map(|p| Vec3A::from(*p)));
            corners.1.extend(m.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| i + first)));
            tris.extend(m.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| Vec3A::from(m.positions[i as usize]))));
        }
        let boxes: Vec<_> = tris.iter().map(|t| (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]))).collect();
        let tris = tris.iter().map(|t| [t[0], t[1] - t[0], t[2] - t[0]]).collect();
        Self { tree: Tree::new(&boxes), tris, corners, holes: None }
    }

    #[cfg(test)]
    pub fn blocks(&self, from: Vec3A, dir: Vec3A) -> bool {
        self.within(from, dir, f32::INFINITY)
    }

    /// Whether anything stands in the way before `most` times `dir`.
    fn within(&self, from: Vec3A, dir: Vec3A, most: f32) -> bool {
        self.tree.any(from, dir, most, |k| {
            // Möller and Trumbore.
            let [a, e1, e2] = self.tris[k as usize];
            let p = dir.cross(e2);
            let inv = 1.0 / e1.dot(p);
            let s = from - a;
            let u = s.dot(p) * inv;
            let q = s.cross(e1);
            let v = dir.dot(q) * inv;
            let t = e2.dot(q) * inv;
            u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0 && t < most && self.holes.as_ref().is_none_or(|(uvs, tex, cut)| {
                let [at, eu, ev] = uvs[k as usize];
                tex.alpha(at + eu * u + ev * v, 0.0) >= *cut
            })
        })
    }
}

/// What blocked a ray last: a placed part, the body, or nothing yet.
const BODY: u32 = u32::MAX - 1;
pub(crate) const NOBODY: u32 = u32::MAX;

/// The whole plant at full detail, each part stored once.
pub(crate) struct Scene {
    body: Solid<'static>,
    parts: Vec<Solid<'static>>,
    placed: Vec<(usize, Affine3A)>,
    tree: Tree,
}

impl Scene {
    #[cfg(test)]
    pub fn of(m: &MeshData) -> Self {
        Self { body: Solid::new(&[m]), parts: vec![], placed: vec![], tree: Tree::default() }
    }

    /// `leaves`: with leaves, flowers and fruit, or bare.
    pub fn new(asset: &GeneratedAsset, leaves: bool) -> Self {
        let parts: Vec<Solid> = asset.prototypes.par_iter().map(|p| Solid::new(&[&p.wood, &p.foliage, &p.accent][..if leaves { 3 } else { 1 }])).collect();
        let org = &asset.graph.organs;
        let (mut placed, mut boxes) = (Vec::new(), Vec::new());
        for i in 0..org.len() {
            let k = org.proto_id[i].0 as usize;
            let Some(root) = parts.get(k).and_then(|p| p.tree.nodes.first()) else { continue };
            let xf = Affine3A::from_mat4(org.matrix(i));
            let corner = |c: usize| xf.transform_point3a(Vec3A::new([root.lo.x, root.hi.x][c & 1], [root.lo.y, root.hi.y][c >> 1 & 1], [root.lo.z, root.hi.z][c >> 2]));
            boxes.push((0..8).fold((Vec3A::INFINITY, Vec3A::NEG_INFINITY), |(l, h), c| (l.min(corner(c)), h.max(corner(c)))));
            placed.push((k, xf.inverse()));
        }
        Self { body: Solid::new(&[&asset.skeleton_mesh]), parts, tree: Tree::new(&boxes), placed }
    }

    #[cfg(test)]
    pub fn blocks(&self, from: Vec3, dir: Vec3) -> bool {
        self.within(from.into(), dir.into(), f32::INFINITY)
    }

    /// As `blocks`, but asks first what blocked the last ray this way, for one of a point close by: mostly it is in the way again.
    /// `last` starts as `NOBODY`.
    pub fn blocks_again(&self, from: Vec3, dir: Vec3, last: &mut u32) -> bool {
        let (from, dir) = (Vec3A::from(from), Vec3A::from(dir));
        let part = |i: u32| {
            let (k, back) = &self.placed[i as usize];
            self.parts[*k].within(back.transform_point3a(from), back.transform_vector3a(dir), f32::INFINITY)
        };
        let before = *last;
        if before < BODY && part(before) || before == BODY && self.body.within(from, dir, f32::INFINITY) {
            return true;
        }
        if before != BODY && self.body.within(from, dir, f32::INFINITY) {
            *last = BODY;
            return true;
        }
        self.tree.any(from, dir, f32::INFINITY, |i| {
            let hit = i != before && part(i);
            if hit {
                *last = i;
            }
            hit
        })
    }

    fn within(&self, from: Vec3A, dir: Vec3A, most: f32) -> bool {
        self.body.within(from, dir, most)
            || self.tree.any(from, dir, most, |i| {
                let (k, back) = &self.placed[i as usize];
                self.parts[*k].within(back.transform_point3a(from), back.transform_vector3a(dir), most)
            })
    }
}

/// What can stand in the light.
pub(crate) trait Caster: Sync {
    fn within(&self, from: Vec3A, dir: Vec3A, most: f32) -> bool;
    fn cast(&self, onto: &mut SunMap);
}

impl Caster for Solid<'_> {
    fn within(&self, from: Vec3A, dir: Vec3A, most: f32) -> bool {
        self.within(from, dir, most)
    }

    fn cast(&self, onto: &mut SunMap) {
        onto.draw(self, &Affine3A::IDENTITY);
    }
}

impl Caster for Scene {
    fn within(&self, from: Vec3A, dir: Vec3A, most: f32) -> bool {
        self.within(from, dir, most)
    }

    fn cast(&self, onto: &mut SunMap) {
        self.body.cast(onto);
        for (k, back) in &self.placed {
            onto.draw(&self.parts[*k], &back.inverse());
        }
    }
}

/// The height of the surface nearest one sun, over a square that holds the whole plant.
pub(crate) struct SunMap {
    sun: Vec3,
    /// From the world to a column, a row and a height toward the sun.
    to_px: Affine3A,
    high: Vec<f32>,
}

impl SunMap {
    fn draw(&mut self, s: &Solid, place: &Affine3A) {
        let xf = self.to_px * *place;
        // Points of the grid stand in the middle of its squares.
        let moved: Vec<Vec3A> = s.corners.0.iter().map(|p| xf.transform_point3a(*p) - Vec3A::new(0.5, 0.5, 0.0)).collect();
        let last = Vec3A::splat(SunMaps::PX as f32 - 1.0);
        for (k, t) in s.corners.1.iter().enumerate() {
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
                    let (at, z) = (&mut self.high[y * SunMaps::PX + x], a.z + e1.z * u + e2.z * v);
                    if z > *at && s.holes.as_ref().is_none_or(|(uvs, tex, cut)| tex.alpha(uvs[k][0] + uvs[k][1] * u + uvs[k][2] * v, 0.0) >= *cut) {
                        *at = z;
                    }
                }
            }
        }
    }
}

/// Tells for a few suns, and for any number of points, whether anything stands in the light.
///
/// What is far in front of a point is looked up in a map of the surfaces nearest the sun. Only the last bit of the way is
/// searched ray by ray, where a map would mistake a surface for its own shadow.
pub(crate) struct SunMaps<'a> {
    casters: Vec<&'a dyn Caster>,
    maps: Vec<SunMap>,
    near: f32,
}

impl<'a> SunMaps<'a> {
    const PX: usize = 1024;

    pub fn new(center: Vec3, radius: f32, suns: &[Vec3], casters: Vec<&'a dyn Caster>) -> Self {
        let half = Self::PX as f32 * 0.5;
        let maps = suns
            .par_iter()
            .map(|&sun| {
                let (x, y) = sun.any_orthonormal_pair();
                let turn = glam::Mat3::from_cols(x * (half / radius), y * (half / radius), sun).transpose();
                let to_px = Affine3A::from_mat3_translation(turn, Vec3::new(half, half, 0.0) - turn * center);
                let mut map = SunMap { sun, to_px, high: vec![f32::NEG_INFINITY; Self::PX * Self::PX] };
                casters.iter().for_each(|c| c.cast(&mut map));
                map
            })
            .collect();
        Self { casters, maps, near: 4.0 * radius / half }
    }

    pub fn blocks(&self, from: Vec3, sun: Vec3) -> bool {
        let map = self.maps.iter().find(|m| m.sun == sun).expect("a map for every sun");
        let at = map.to_px.transform_point3(from);
        let side = 0.0..Self::PX as f32;
        let mapped = side.contains(&at.x) && side.contains(&at.y);
        if mapped && map.high[at.y as usize * Self::PX + at.x as usize] > at.z + self.near {
            return true;
        }
        let most = if mapped { self.near } else { f32::INFINITY };
        self.casters.iter().any(|c| c.within(from.into(), sun.into(), most))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sylva_core::ImageBuf;

    fn directions() -> impl Iterator<Item = Vec3> {
        (0..64).map(|i| {
            let (y, a) = (1.0 - (i as f32 + 0.5) / 32.0, i as f32 * 2.3999632);
            let r = (1.0 - y * y).sqrt();
            Vec3::new(r * a.cos(), y, r * a.sin())
        })
    }

    #[test]
    fn the_tree_finds_what_a_plain_search_finds() {
        let mut m = MeshData::default();
        for i in 0..300u32 {
            let f = |k: u32| ((i * 7 + k) as f32 * 12.9898).sin() * 43.7;
            let p = Vec3::new(f(0).fract(), f(1).fract(), f(2).fract());
            m.positions.extend([p, p + Vec3::new(f(3).fract(), f(4).fract(), 0.0) * 0.2, p + Vec3::new(0.0, f(5).fract(), f(6).fract()) * 0.2]);
            m.indices.extend([i * 3, i * 3 + 1, i * 3 + 2]);
        }
        let s = Solid::new(&[&m]);
        let plain = Solid { tree: Tree { nodes: vec![Node { lo: Vec3A::splat(-9.0), hi: Vec3A::splat(9.0), at: 0, count: 300, axis: 0 }], order: (0..300).collect() }, tris: s.tris.clone(), corners: s.corners.clone(), holes: None };
        let mut hits = 0;
        for i in 0..40 {
            for d in directions() {
                let from = Vec3A::splat(i as f32 * 0.02 - 0.4);
                assert_eq!(s.blocks(from, d.into()), plain.blocks(from, d.into()));
                hits += s.blocks(from, d.into()) as u32;
            }
        }
        assert!(hits > 100);
    }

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
        let suns: Vec<Vec3> = directions().step_by(9).collect();
        let maps = SunMaps::new(Vec3::ZERO, 1.0, &suns, vec![&s]);
        let (mut dark, mut wrong, mut all) = (0, 0, 0);
        for (i, sun) in (0..400).flat_map(|i| suns.iter().map(move |s| (i, s))) {
            // Just off the middle of a triangle, as when it is lit.
            let [a, b, c] = [0, 1, 2].map(|k| m.positions[i * 3 + k]);
            let n = (b - a).cross(c - a).normalize_or_zero();
            let from = (a + b + c) / 3.0 + n * (0.0005 * n.dot(*sun).signum());
            let truth = s.blocks(from.into(), (*sun).into());
            (dark, wrong, all) = (dark + truth as u32, wrong + (truth != maps.blocks(from, *sun)) as u32, all + 1);
        }
        assert!(dark > all / 5 && dark < all * 4 / 5, "{dark} of {all}");
        // They may differ within half a step of the grid from an edge.
        assert!(wrong * 100 < all * 3, "{wrong} of {all}");
    }

    #[test]
    fn a_card_blocks_only_where_it_is_painted() {
        // A square card, its left half empty.
        let mut img = ImageBuf::new(64, 64);
        for (i, p) in img.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            *p = [90, 90, 90, if i % 64 < 32 { 0 } else { 255 }];
        }
        let tex = MipTex::colour(&img);
        let mut m = MeshData::default();
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            m.positions.push(Vec3::new(x, y, 0.0));
            m.uvs.push(Vec2::new(x, y));
        }
        m.indices = vec![0, 1, 2, 0, 2, 3];
        let card = Solid::cut_out(&m, &tex, 0.5);
        for (x, hit) in [(0.1, false), (0.4, false), (0.6, true), (0.9, true), (1.1, false)] {
            for y in [0.2, 0.8] {
                assert_eq!(card.blocks(Vec3A::new(x, y, 1.0), Vec3A::NEG_Z), hit, "{x} {y}");
            }
        }
    }
}
