//! Does anything stand between a point and the light? Rays against the plant itself, or against the cards that stand in for it.

use glam::{Affine3A, Vec3, Vec3A};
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
pub(crate) struct Solid {
    tree: Tree,
    tris: Vec<[Vec3A; 3]>,
}

impl Solid {
    pub fn new(meshes: &[&MeshData]) -> Self {
        let mut tris = Vec::new();
        for m in meshes {
            tris.extend(m.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| Vec3A::from(m.positions[i as usize]))));
        }
        let boxes: Vec<_> = tris.iter().map(|t| (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]))).collect();
        let tris = tris.iter().map(|t| [t[0], t[1] - t[0], t[2] - t[0]]).collect();
        Self { tree: Tree::new(&boxes), tris }
    }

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
            u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0 && t < most
        })
    }
}

/// The whole plant at full detail, each part stored once.
pub(crate) struct Scene {
    body: Solid,
    parts: Vec<Solid>,
    placed: Vec<(usize, Affine3A)>,
    tree: Tree,
}

impl Scene {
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
        self.within(from.into(), dir.into(), f32::INFINITY)
    }

    fn within(&self, from: Vec3A, dir: Vec3A, most: f32) -> bool {
        self.body.within(from, dir, most)
            || self.tree.any(from, dir, most, |i| {
                let (k, back) = &self.placed[i as usize];
                self.parts[*k].within(back.transform_point3a(from), back.transform_vector3a(dir), most)
            })
    }
}

mod tests {
    use super::*;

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
        let plain = Solid { tree: Tree { nodes: vec![Node { lo: Vec3A::splat(-9.0), hi: Vec3A::splat(9.0), at: 0, count: 300, axis: 0 }], order: (0..300).collect() }, tris: s.tris.clone() };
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
}
