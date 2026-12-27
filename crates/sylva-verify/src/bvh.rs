//! Triangle tree and exact contact tests, used to find parts that touch nothing.

use glam::Vec3;

pub type Tri = [Vec3; 3];

struct Node {
    lo: Vec3,
    hi: Vec3,
    /// Leaf: first triangle. Inner node: right child (the left child follows the node).
    link: u32,
    count: u32,
}

pub struct Bvh {
    nodes: Vec<Node>,
    order: Vec<u32>,
}

fn bounds(t: &Tri) -> (Vec3, Vec3) {
    (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]))
}

impl Bvh {
    pub fn new(tris: &[Tri]) -> Self {
        let mut b = Bvh { nodes: Vec::new(), order: (0..tris.len() as u32).collect() };
        if !tris.is_empty() {
            let mid: Vec<Vec3> = tris.iter().map(|t| (t[0] + t[1] + t[2]) / 3.0).collect();
            b.build(tris, &mid, 0, tris.len());
        }
        b
    }

    fn build(&mut self, tris: &[Tri], mid: &[Vec3], from: usize, to: usize) {
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for &i in &self.order[from..to] {
            let (a, b) = bounds(&tris[i as usize]);
            lo = lo.min(a);
            hi = hi.max(b);
        }
        let at = self.nodes.len();
        self.nodes.push(Node { lo, hi, link: from as u32, count: (to - from) as u32 });
        if to - from <= 4 {
            return;
        }
        let size = hi - lo;
        let axis = if size.x >= size.y && size.x >= size.z { 0 } else if size.y >= size.z { 1 } else { 2 };
        let half = (to - from) / 2;
        self.order[from..to].select_nth_unstable_by(half, |&a, &b| {
            mid[a as usize][axis].total_cmp(&mid[b as usize][axis]).then(a.cmp(&b))
        });
        self.build(tris, mid, from, from + half);
        self.nodes[at].link = self.nodes.len() as u32;
        self.nodes[at].count = 0;
        self.build(tris, mid, from + half, to);
    }

    /// Calls `f` with each triangle whose box overlaps `lo..hi`, until `f` returns true.
    pub fn any(&self, lo: Vec3, hi: Vec3, mut f: impl FnMut(usize) -> bool) -> bool {
        let mut stack = vec![0u32];
        if self.nodes.is_empty() {
            return false;
        }
        while let Some(at) = stack.pop() {
            let n = &self.nodes[at as usize];
            if n.lo.cmpgt(hi).any() || n.hi.cmplt(lo).any() {
                continue;
            }
            if n.count == 0 {
                stack.push(n.link);
                stack.push(at + 1);
            } else if self.order[n.link as usize..(n.link + n.count) as usize].iter().any(|&i| f(i as usize)) {
                return true;
            }
        }
        false
    }

    /// Whether `p` lies inside the closed shapes made of the triangles that `keep` accepts.
    ///
    /// Counts surfaces crossed on the way out, entering as -1 and leaving as +1, so shapes may overlap.
    /// Two of three directions must agree, because a ray can pass exactly through an edge.
    pub fn inside(&self, tris: &[Tri], p: Vec3, keep: impl Fn(usize) -> bool) -> bool {
        let Some(root) = self.nodes.first() else { return false };
        let votes = [Vec3::X, Vec3::Y, Vec3::Z].into_iter().filter(|&dir| {
            let far = p + dir * ((root.hi - p).dot(dir).max(0.0) + 1.0);
            let mut count = 0;
            self.any(p, far, |i| {
                if keep(i) && crosses(p, far, &tris[i]) {
                    let t = &tris[i];
                    count += if (t[1] - t[0]).cross(t[2] - t[0]).dot(dir) > 0.0 { 1 } else { -1 };
                }
                false
            });
            count > 0
        });
        votes.count() >= 2
    }

    /// Nearest triangle to `p`: its index, the closest point and the distance.
    pub fn nearest(&self, tris: &[Tri], p: Vec3) -> Option<(usize, Vec3, f32)> {
        self.nearest_of(tris, p, |_| true)
    }

    /// Like `nearest`, among the triangles that `keep` accepts.
    pub fn nearest_of(&self, tris: &[Tri], p: Vec3, keep: impl Fn(usize) -> bool) -> Option<(usize, Vec3, f32)> {
        self.nearest_by(tris, p, f32::INFINITY, |i| keep(i).then_some(0.0))
    }

    /// The triangle with the smallest sum of its distance and what `extra` adds, which is None for those that do not count.
    /// Boxes farther away than `reach` are not opened: without it, a search that finds nothing goes through the whole tree.
    pub fn nearest_by(&self, tris: &[Tri], p: Vec3, reach: f32, extra: impl Fn(usize) -> Option<f32>) -> Option<(usize, Vec3, f32)> {
        let mut best: Option<(usize, Vec3, f32)> = None;
        let gap = |n: &Node| (n.lo - p).max(p - n.hi).max(Vec3::ZERO).length();
        let mut stack = if self.nodes.is_empty() { vec![] } else { vec![0u32] };
        while let Some(at) = stack.pop() {
            let n = &self.nodes[at as usize];
            if gap(n) > reach || best.is_some_and(|b| gap(n) >= b.2) {
                continue;
            }
            if n.count == 0 {
                let (l, r) = (at + 1, n.link);
                let near_left = gap(&self.nodes[l as usize]) <= gap(&self.nodes[r as usize]);
                stack.extend(if near_left { [r, l] } else { [l, r] });
                continue;
            }
            for &i in &self.order[n.link as usize..(n.link + n.count) as usize] {
                let Some(more) = extra(i as usize) else { continue };
                let q = closest_on_triangle(p, &tris[i as usize]);
                let d = q.distance(p) + more;
                if best.is_none_or(|b| d < b.2) {
                    best = Some((i as usize, q, d));
                }
            }
        }
        best
    }
}

pub fn closest_on_triangle(p: Vec3, t: &Tri) -> Vec3 {
    let [a, b, c] = *t;
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 >= d3 && d5 >= d6 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let k = 1.0 / (va + vb + vc);
    a + ab * (vb * k) + ac * (vc * k)
}

fn crosses(p: Vec3, q: Vec3, t: &Tri) -> bool {
    let (d, e1, e2) = (q - p, t[1] - t[0], t[2] - t[0]);
    let h = d.cross(e2);
    let det = e1.dot(h);
    if det.abs() < 1e-20 {
        return false;
    }
    let s = p - t[0];
    let u = s.dot(h) / det;
    let k = s.cross(e1);
    let v = d.dot(k) / det;
    let w = e2.dot(k) / det;
    u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&w)
}

fn segment_gap(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> f32 {
    let (d1, d2, r) = (q1 - p1, q2 - p2, p1 - p2);
    let (a, e, f) = (d1.length_squared().max(1e-20), d2.length_squared().max(1e-20), d2.dot(r));
    let (c, b) = (d1.dot(r), d1.dot(d2));
    let den = a * e - b * b;
    let mut s = if den > 1e-20 { ((b * f - c * e) / den).clamp(0.0, 1.0) } else { 0.0 };
    let t = ((b * s + f) / e).clamp(0.0, 1.0);
    s = ((b * t - c) / a).clamp(0.0, 1.0);
    (p1 + d1 * s).distance(p2 + d2 * t)
}

/// True when two triangles cross or come within `tol` of each other.
pub fn touch(a: &Tri, b: &Tri, tol: f32) -> bool {
    let (la, ha) = bounds(a);
    let (lb, hb) = bounds(b);
    if (la - tol).cmpgt(hb).any() || (ha + tol).cmplt(lb).any() {
        return false;
    }
    let edges = [(0, 1), (1, 2), (2, 0)];
    a.iter().any(|&p| closest_on_triangle(p, b).distance(p) <= tol)
        || b.iter().any(|&p| closest_on_triangle(p, a).distance(p) <= tol)
        || edges.iter().any(|&(i, j)| crosses(a[i], a[j], b) || crosses(b[i], b[j], a))
        || edges.iter().any(|&(i, j)| edges.iter().any(|&(k, l)| segment_gap(a[i], a[j], b[k], b[l]) <= tol))
}
