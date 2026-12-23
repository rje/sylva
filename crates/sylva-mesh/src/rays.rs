//! Does anything stand between a point and the light? Rays against the plant itself, or against the cards that stand in for it.

use crate::raster::MipTex;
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
            t.split(boxes, 0, boxes.len());
        }
        t
    }

    fn split(&mut self, boxes: &[(Vec3A, Vec3A)], from: usize, to: usize) {
        let none = (Vec3A::INFINITY, Vec3A::NEG_INFINITY);
        let items = &mut self.order[from..to];
        let (lo, hi) = items.iter().fold(none, |(l, h), i| (l.min(boxes[*i as usize].0), h.max(boxes[*i as usize].1)));
        let me = self.nodes.len();
        self.nodes.push(Node { lo, hi, at: from as u32, count: (to - from) as u32 });
        if to - from <= LEAF {
            return;
        }
        let mid = |i: u32| boxes[i as usize].0 + boxes[i as usize].1;
        let (a, b) = items.iter().fold(none, |(l, h), i| (l.min(mid(*i)), h.max(mid(*i))));
        let axis = (b - a).max_position();
        let half = items.len() / 2;
        // Ties go by number, so the tree is the same on every run.
        items.select_nth_unstable_by(half, |x, y| mid(*x)[axis].total_cmp(&mid(*y)[axis]).then(x.cmp(y)));
        self.split(boxes, from, from + half);
        self.nodes[me].at = self.nodes.len() as u32;
        self.nodes[me].count = 0;
        self.split(boxes, from + half, to);
    }

    /// Whether `hit` holds for any item whose box the ray passes.
    fn any(&self, from: Vec3A, dir: Vec3A, mut hit: impl FnMut(u32) -> bool) -> bool {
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
            if a.min(b).max_element().max(0.0) > a.max(b).min_element() {
                continue;
            }
            if node.count > 0 {
                if self.order[node.at as usize..(node.at + node.count) as usize].iter().any(|k| hit(*k)) {
                    return true;
                }
            } else {
                stack[n] = node.at;
                stack[n + 1] = i + 1;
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
        for m in meshes {
            tris.extend(m.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| Vec3A::from(m.positions[i as usize]))));
        }
        let boxes: Vec<_> = tris.iter().map(|t| (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]))).collect();
        let tris = tris.iter().map(|t| [t[0], t[1] - t[0], t[2] - t[0]]).collect();
        Self { tree: Tree::new(&boxes), tris, holes: None }
    }

    pub fn blocks(&self, from: Vec3A, dir: Vec3A) -> bool {
        self.tree.any(from, dir, |k| {
            // Möller and Trumbore.
            let [a, e1, e2] = self.tris[k as usize];
            let p = dir.cross(e2);
            let inv = 1.0 / e1.dot(p);
            let s = from - a;
            let u = s.dot(p) * inv;
            let q = s.cross(e1);
            let v = dir.dot(q) * inv;
            u >= 0.0 && v >= 0.0 && u + v <= 1.0 && e2.dot(q) * inv > 0.0 && self.holes.as_ref().is_none_or(|(uvs, tex, cut)| {
                let [at, eu, ev] = uvs[k as usize];
                tex.alpha(at + eu * u + ev * v, 0.0) >= *cut
            })
        })
    }
}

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

    pub fn blocks(&self, from: Vec3, dir: Vec3) -> bool {
        let (from, dir) = (Vec3A::from(from), Vec3A::from(dir));
        self.body.blocks(from, dir)
            || self.tree.any(from, dir, |i| {
                let (k, back) = &self.placed[i as usize];
                self.parts[*k].blocks(back.transform_point3a(from), back.transform_vector3a(dir))
            })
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
        let plain = Solid { tree: Tree { nodes: vec![Node { lo: Vec3A::splat(-9.0), hi: Vec3A::splat(9.0), at: 0, count: 300 }], order: (0..300).collect() }, tris: s.tris.clone(), holes: None };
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
