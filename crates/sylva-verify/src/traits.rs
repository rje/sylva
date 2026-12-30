//! Gate 5: do plants grown from many seeds have the sizes and counts that botanists publish?
//!
//! Everything is measured on the finished mesh, never read from the recipe. Lengths follow the curve of a part, as if it were
//! pressed flat. A plant has one value per trait: the median over its parts, unless the trait says otherwise.

use crate::geometry::weld;
use crate::{Status, generate_as};
use anyhow::{Context, Result};
use glam::{Mat3, Vec2, Vec3};
use rayon::prelude::*;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use sylva_core::{GeneratedAsset, MeshData, PrototypeMesh, Season, SpeciesRecipe};
use sylva_mesh::MeshOptions;

#[derive(Clone, Debug, Deserialize)]
pub struct TraitLimits {
    pub seeds: u64,
    /// Seeds that must fall inside every range.
    pub inside_min: u64,
    /// The middle 90% of seeds spans at least this share of each range.
    pub spread_min: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Trait {
    pub name: String,
    pub min: f32,
    pub max: f32,
}

impl Trait {
    pub fn contains(&self, v: f32) -> bool {
        v >= self.min && v <= self.max
    }
}

#[derive(Deserialize)]
struct Reference {
    #[serde(rename = "trait", default)]
    traits: Vec<Trait>,
}

/// The published ranges for a species, or nothing if no reference file exists yet.
pub fn ranges(dir: &Path, id: &str) -> Result<Option<Vec<Trait>>> {
    let path = dir.join(format!("{id}.toml"));
    if !path.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let r: Reference = toml::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
    Ok(Some(r.traits))
}

// ------------------------------------------------------------------------------------------------- pieces of a mesh

/// A connected piece of a mesh, its points in the order they were made.
pub struct Piece {
    pub pts: Vec<Vec3>,
    pub uv: Vec<Vec2>,
    pub tris: Vec<[Vec3; 3]>,
}

pub fn pieces(m: &MeshData) -> Vec<Piece> {
    let id = weld(&m.positions);
    let mut parent: Vec<u32> = (0..id.len() as u32).collect();
    fn root(p: &mut [u32], mut i: u32) -> u32 {
        while p[i as usize] != i {
            p[i as usize] = p[p[i as usize] as usize];
            i = p[i as usize];
        }
        i
    }
    let tris = m.indices.as_chunks::<3>().0;
    for t in tris {
        let [a, b, c] = t.map(|i| root(&mut parent, id[i as usize]));
        let low = a.min(b).min(c);
        for r in [a, b, c] {
            parent[r as usize] = low;
        }
    }
    let mut out: BTreeMap<u32, Piece> = BTreeMap::new();
    for (i, w) in id.iter().enumerate() {
        let p = out.entry(root(&mut parent, *w)).or_insert_with(|| Piece { pts: Vec::new(), uv: Vec::new(), tris: Vec::new() });
        p.pts.push(m.positions[i]);
        p.uv.push(m.uvs[i]);
    }
    for t in tris {
        out.get_mut(&root(&mut parent, id[t[0] as usize])).unwrap().tris.push(t.map(|i| m.positions[i as usize]));
    }
    out.into_values().filter(|p| !p.tris.is_empty()).collect()
}

impl Piece {
    fn centre(&self) -> Vec3 {
        self.pts.iter().sum::<Vec3>() / self.pts.len() as f32
    }

    /// Cross-sections, in order: runs of points that share the coordinate along the piece.
    fn rows(&self) -> Vec<Vec<Vec3>> {
        let mut rows: Vec<Vec<Vec3>> = Vec::new();
        let mut last = f32::NAN;
        for (p, uv) in self.pts.iter().zip(&self.uv) {
            if uv.y == last { rows.last_mut().unwrap().push(*p) } else { rows.push(vec![*p]) }
            last = uv.y;
        }
        // The middle points of a tube's end caps come after its rings and lie inside them.
        while rows.len() > 2 && rows[rows.len() - 1].len() == 1 && {
            let p = rows[rows.len() - 1][0];
            rows[..rows.len() - 1].iter().any(|r| r.len() > 3 && middle(r).distance(p) < 0.2 * r[0].distance(middle(r)).max(1e-5))
        } {
            rows.pop();
        }
        rows
    }

    /// The middle line of a tube or blade.
    fn line(&self) -> Vec<Vec3> {
        self.rows()
            .iter()
            .map(|r| middle(r))
            .collect()
    }

    /// The midrib of a leaf: points halfway across it, from base to tip.
    fn midrib(&self) -> Vec<Vec3> {
        let mut v: Vec<(f32, Vec3)> = self.pts.iter().zip(&self.uv).filter(|(_, uv)| (uv.x - 0.5).abs() < 1e-4).map(|(p, uv)| (uv.y, *p)).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v.into_iter().map(|v| v.1).collect()
    }

    /// Extents along the piece's own three axes, longest first.
    fn extents(&self) -> [f32; 3] {
        let axes = self.axes();
        let mut e = axes.map(|a| {
            let (lo, hi) = self.pts.iter().map(|p| p.dot(a)).fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
            hi - lo
        });
        e.sort_by(|a, b| b.total_cmp(a));
        e
    }

    /// Principal axes, longest first.
    fn axes(&self) -> [Vec3; 3] {
        principal(&self.pts)
    }
}

/// Triangles of one cactus spine: three sides in two lengths. The hairs of the cushion have one.
const SPINE: usize = 12;

fn mean(p: &[Vec3]) -> Vec3 {
    p.iter().sum::<Vec3>() / p.len().max(1) as f32
}

/// The middle of one cross-section.
fn middle(row: &[Vec3]) -> Vec3 {
    match row.len() {
        1 | 2 => mean(row),
        3 => row[1],
        // A ring closes on a copy of its first point.
        n => mean(&row[..n - 1]),
    }
}

fn length(line: &[Vec3]) -> f32 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

fn principal(pts: &[Vec3]) -> [Vec3; 3] {
    let c = mean(pts);
    let mut m = Mat3::ZERO;
    for p in pts {
        let d = *p - c;
        m += Mat3::from_cols(d * d.x, d * d.y, d * d.z);
    }
    // Power iteration is plenty for shapes that are longer than wide.
    let mut a = m * Vec3::new(0.61, 0.53, 0.59);
    for _ in 0..60 {
        a = (m * a).normalize_or(Vec3::Y);
    }
    let (x, z) = (a.any_orthonormal_vector(), a.cross(a.any_orthonormal_vector()));
    let (xx, zz, xz) = (x.dot(m * x), z.dot(m * z), x.dot(m * z));
    let t = 0.5 * (2.0 * xz).atan2(xx - zz);
    let b = x * t.cos() + z * t.sin();
    [a, b, a.cross(b)]
}

pub fn median(mut v: Vec<f32>) -> Option<f32> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f32::total_cmp);
    Some(0.5 * (v[(v.len() - 1) / 2] + v[v.len() / 2]))
}

/// How often a series rises and falls again by at least `step`.
fn peaks(v: &[f32], step: f32) -> usize {
    let (mut lo, mut hi, mut up, mut n) = (f32::MAX, f32::MIN, false, 0);
    for &x in v {
        if up {
            hi = hi.max(x);
            if x < hi - step {
                (up, lo, n) = (false, x, n + 1);
            }
        } else {
            lo = lo.min(x);
            if x > lo + step {
                (up, hi) = (true, x);
            }
        }
    }
    n
}

// ------------------------------------------------------------------------------------------------- the whole plant

fn placed(a: &GeneratedAsset) -> impl ParallelIterator<Item = (usize, &PrototypeMesh, glam::Mat4)> {
    (0..a.graph.organs.len()).into_par_iter().map(|i| (i, &a.prototypes[a.graph.organs.proto_id[i].0 as usize], a.graph.organs.matrix(i)))
}

/// Furthest the plant reaches along `dir`; `leaves` leaves out its trunk and limbs.
fn reach(a: &GeneratedAsset, dir: Vec3, leaves: bool) -> f32 {
    let most = |m: &MeshData, d: Vec3| m.positions.iter().map(|p| p.dot(d)).fold(f32::MIN, f32::max);
    let wood = if leaves { f32::MIN } else { most(&a.skeleton_mesh, dir) };
    // Every placed part of a kind is looked at along its own axes, so sizes are worked out once for a fan of directions.
    placed(a)
        .map(|(_, p, xf)| {
            let d = xf.transpose().transform_vector3(dir);
            [&p.wood, &p.foliage, &p.accent].into_iter().filter(|m| !m.is_empty()).map(|m| most(m, d)).fold(f32::MIN, f32::max) + xf.w_axis.truncate().dot(dir)
        })
        .reduce(|| wood, f32::max)
}

fn height(a: &GeneratedAsset) -> f32 {
    reach(a, Vec3::Y, false)
}

/// Loops where the wood crosses a level, as points on the ground plan.
fn section(m: &MeshData, y: f32) -> Vec<Vec<Vec2>> {
    let id = weld(&m.positions);
    let mut parent: HashMap<(u32, u32), (u32, u32)> = HashMap::new();
    let mut at: HashMap<(u32, u32), Vec2> = HashMap::new();
    fn root(p: &mut HashMap<(u32, u32), (u32, u32)>, k: (u32, u32)) -> (u32, u32) {
        let up = *p.entry(k).or_insert(k);
        if up == k {
            return k;
        }
        let r = root(p, up);
        p.insert(k, r);
        r
    }
    for t in m.indices.as_chunks::<3>().0 {
        let mut cut = Vec::new();
        for k in 0..3 {
            let (i, j) = (id[t[k] as usize], id[t[(k + 1) % 3] as usize]);
            let (p, q) = (m.positions[i as usize], m.positions[j as usize]);
            if (p.y > y) != (q.y > y) {
                let x = p.lerp(q, (y - p.y) / (q.y - p.y));
                let key = (i.min(j), i.max(j));
                at.insert(key, Vec2::new(x.x, x.z));
                cut.push(key);
            }
        }
        if let [a, b] = cut[..] {
            let (a, b) = (root(&mut parent, a), root(&mut parent, b));
            parent.insert(a.max(b), a.min(b));
        }
    }
    let mut loops: BTreeMap<(u32, u32), Vec<Vec2>> = BTreeMap::new();
    let mut keys: Vec<_> = at.keys().copied().collect();
    keys.sort_unstable();
    for k in keys {
        loops.entry(root(&mut parent, k)).or_default().push(at[&k]);
    }
    loops.into_values().collect()
}

/// The outline a tape pulled tight around the points would take.
fn hull(pts: &[Vec2]) -> Vec<Vec2> {
    let mut p = pts.to_vec();
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let half = |it: &mut dyn Iterator<Item = Vec2>| {
        let mut h: Vec<Vec2> = Vec::new();
        for q in it {
            while h.len() > 1 && (h[h.len() - 1] - h[h.len() - 2]).perp_dot(q - h[h.len() - 1]) <= 0.0 {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
        h
    };
    let mut out = half(&mut p.iter().copied());
    out.extend(half(&mut p.iter().rev().copied()));
    out
}

fn around(h: &[Vec2]) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
    (0..h.len()).map(|i| (h[i], h[(i + 1) % h.len()]))
}

/// The stem's outline at a level. A bough cut lengthwise can be longer, but never as large.
fn stem_at(a: &GeneratedAsset, y: f32) -> Option<Vec<Vec2>> {
    let area = |l: &Vec<Vec2>| around(&hull(l)).map(|(p, q)| p.perp_dot(q)).sum::<f32>();
    section(&a.skeleton_mesh, y).into_iter().max_by(|a, b| area(a).total_cmp(&area(b)))
}

const BREAST_HEIGHT: f32 = 1.3;

fn trunk_diameter(a: &GeneratedAsset) -> Option<f32> {
    stem_at(a, BREAST_HEIGHT).map(|l| around(&hull(&l)).map(|(p, q)| p.distance(q)).sum::<f32>() / std::f32::consts::PI)
}

fn ribs(a: &GeneratedAsset) -> Option<f32> {
    let mut l = stem_at(a, height(a) * 0.5)?;
    let c = l.iter().sum::<Vec2>() / l.len() as f32;
    l.sort_by(|a, b| (*a - c).to_angle().total_cmp(&(*b - c).to_angle()));
    let r: Vec<f32> = l.iter().map(|p| p.distance(c)).collect();
    // Start in the deepest groove, so that no rib is cut in two.
    let low = (0..r.len()).min_by(|&i, &j| r[i].total_cmp(&r[j]))?;
    let ring: Vec<f32> = (0..=r.len()).map(|i| r[(low + i) % r.len()]).collect();
    Some(peaks(&ring, 0.03 * r.iter().sum::<f32>() / r.len() as f32) as f32)
}

/// Height at which each arm leaves the trunk.
fn arms(a: &GeneratedAsset) -> Vec<f32> {
    let all = pieces(&a.skeleton_mesh);
    let foot = |p: &Piece| p.pts.iter().map(|q| q.y).fold(f32::MAX, f32::min);
    let Some(trunk) = (0..all.len()).min_by(|&i, &j| foot(&all[i]).total_cmp(&foot(&all[j]))) else { return Vec::new() };
    all.iter()
        .enumerate()
        .filter(|(i, _)| *i != trunk)
        .map(|(_, p)| {
            // The end buried in the trunk lies nearest its axis.
            let mut q: Vec<Vec3> = p.pts.clone();
            q.sort_by(|a, b| a.with_y(0.0).length().total_cmp(&b.with_y(0.0).length()));
            mean(&q[..(q.len() / 50).max(3).min(q.len())]).y
        })
        .collect()
}

// ------------------------------------------------------------------------------------------------- its parts

/// Median over the placed parts whose name begins with `name` of whatever `measure` finds in one, times the part's scale if it is a length.
fn over_parts(a: &GeneratedAsset, name: &str, is_length: bool, measure: impl Fn(&PrototypeMesh) -> Option<f32> + Sync) -> Option<f32> {
    let each: Vec<Option<f32>> = a.prototypes.par_iter().map(|p| if p.name.starts_with(name) { measure(p) } else { None }).collect();
    let org = &a.graph.organs;
    median((0..org.len()).filter_map(|i| Some(each[org.proto_id[i].0 as usize]? * if is_length { org.scale[i].x } else { 1.0 })).collect())
}

fn over_pieces(m: &MeshData, keep: impl Fn(&Piece) -> bool, f: impl Fn(&Piece) -> f32) -> Option<f32> {
    median(pieces(m).iter().filter(|p| keep(p)).map(f).collect())
}

/// Length of a needle from foot to tip, and its width at its broadest cross-section.
fn needle(p: &Piece) -> (f32, f32) {
    let end = |v: f32| mean(&p.pts.iter().zip(&p.uv).filter(|(_, uv)| (uv.y - v).abs() < 1e-3).map(|(q, _)| *q).collect::<Vec<_>>());
    let (foot, tip) = (end(0.0), end(1.0));
    let (len, d) = (foot.distance(tip), (tip - foot).normalize_or(Vec3::Y));
    let across = |t: f32| {
        let mut cut: Vec<Vec3> = Vec::new();
        for tri in &p.tris {
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                let (x, y) = ((a - foot).dot(d) - t * len, (b - foot).dot(d) - t * len);
                if x * y <= 0.0 && (x - y).abs() > 1e-9 {
                    cut.push(a.lerp(b, x / (x - y)));
                }
            }
        }
        cut.iter().flat_map(|a| cut.iter().map(move |b| a.distance(*b))).fold(0.0, f32::max)
    };
    (len, (0..20).map(|i| across(0.01 + 0.98 * i as f32 / 19.0)).fold(0.0, f32::max))
}

/// A grass blade, not the collar at its foot.
fn is_blade(p: &Piece) -> bool {
    p.rows().len() > 3
}

fn is_leaf(p: &Piece) -> bool {
    // A stalk is textured with a single point of the leaf's picture.
    p.uv.iter().any(|uv| uv.x < 0.4) && p.midrib().len() > 2
}

/// Points of a leaf's margin on one side, in order from base to tip: (share of the way to the tip, distance from the midrib).
/// The order follows the edge itself. A lobe that points forward passes the same height three times.
fn margin(p: &Piece, right: bool) -> Vec<(f32, f32)> {
    let rib = p.midrib();
    let (base, tip) = (rib[0], rib[rib.len() - 1]);
    let along = (tip - base).normalize_or(Vec3::Y);
    let flat = |q: Vec3| (q - base) - along * (q - base).dot(along);
    let across: Vec3 = p.pts.iter().zip(&p.uv).map(|(q, uv)| flat(*q) * (uv.x - 0.5)).sum::<Vec3>().normalize_or(Vec3::X);
    let key = |q: Vec3| q.to_array().map(f32::to_bits);
    let uv: BTreeMap<[u32; 3], (Vec2, Vec3)> = p.pts.iter().zip(&p.uv).map(|(q, uv)| (key(*q), (*uv, *q))).collect();
    let on_side = |k: &[u32; 3]| if right { uv[k].0.x > 0.5001 } else { uv[k].0.x < 0.4999 };
    // Edges that belong to one triangle only.
    let mut seen: BTreeMap<[[u32; 3]; 2], usize> = BTreeMap::new();
    for t in &p.tris {
        for i in 0..3 {
            let mut e = [key(t[i]), key(t[(i + 1) % 3])];
            e.sort();
            *seen.entry(e).or_default() += 1;
        }
    }
    let mut next: BTreeMap<[u32; 3], Vec<[u32; 3]>> = BTreeMap::new();
    for ([a, b], _) in seen.iter().filter(|(_, n)| **n == 1) {
        next.entry(*a).or_default().push(*b);
        next.entry(*b).or_default().push(*a);
    }
    let mut at = key(base);
    let mut walk = vec![at];
    while let Some(to) = next.get(&at).and_then(|n| n.iter().find(|k| !walk.contains(k) && on_side(k))) {
        at = *to;
        walk.push(at);
    }
    walk[1..].iter().map(|k| (uv[k].0.y, flat(uv[k].1).dot(across).abs())).collect()
}

fn leaf_width(p: &Piece) -> f32 {
    [false, true].map(|r| margin(p, r).iter().map(|e| e.1).fold(0.0, f32::max)).iter().sum()
}

fn lobes(p: &Piece) -> f32 {
    let half = leaf_width(p) * 0.5;
    [false, true]
        .map(|r| {
            // The ears at the base and the lobe at the tip are not counted.
            let e: Vec<f32> = margin(p, r).into_iter().filter(|e| (0.09..0.90).contains(&e.0)).map(|e| e.1).chain([0.0]).collect();
            peaks(&e, half * 0.10) as f32
        })
        .iter()
        .sum::<f32>()
        * 0.5
}

/// Cones, each a core with its scales: (length, width).
fn cones(m: &MeshData) -> Vec<(f32, f32)> {
    let all = pieces(m);
    let cores: Vec<(Vec3, Vec3, f32)> = all.iter().filter(|p| p.tris.len() > 20).map(|p| (p.centre(), p.axes()[0], p.extents()[0])).collect();
    let mut pts = vec![Vec::<Vec3>::new(); cores.len()];
    for p in &all {
        let c = p.centre();
        let off = |k: &(Vec3, Vec3, f32)| {
            let d = c - k.0;
            (d - k.1 * d.dot(k.1).clamp(-k.2 * 0.5, k.2 * 0.5)).length()
        };
        if let Some(i) = (0..cores.len()).min_by(|&i, &j| off(&cores[i]).total_cmp(&off(&cores[j]))) {
            pts[i].extend(&p.pts);
        }
    }
    cores
        .iter()
        .zip(pts)
        .map(|((c, axis, _), pts)| {
            let (lo, hi) = pts.iter().map(|p| (*p - *c).dot(*axis)).fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
            let x = axis.any_orthonormal_vector();
            let across = |d: Vec3| {
                let (lo, hi) = pts.iter().map(|p| p.dot(d)).fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
                hi - lo
            };
            (hi - lo, 0.5 * (across(x) + across(axis.cross(x))))
        })
        .collect()
}

/// Nuts in a fruiting twig, without their cups.
fn nuts(m: &MeshData) -> Vec<Piece> {
    pieces(m).into_iter().filter(|p| p.tris.len() > 40 && p.extents()[0] > 1.3 * p.extents()[1]).collect()
}

fn acorn_stalk(p: &PrototypeMesh) -> Option<f32> {
    let wood = pieces(&p.wood);
    let near = |w: &Piece, at: Vec3| -> f32 { w.line().iter().map(|q| q.distance(at)).fold(f32::MAX, f32::min) };
    let mut out: Vec<f32> = Vec::new();
    for n in nuts(&p.accent) {
        let at = n.centre();
        out.extend(wood.iter().min_by(|a, b| near(a, at).total_cmp(&near(b, at))).map(|w| length(&w.line())));
    }
    median(out)
}

/// The largest piece of a mesh.
fn main_piece(m: &MeshData) -> Option<Piece> {
    let size = |p: &Piece| p.pts.iter().map(|q| q.distance(p.pts[0])).fold(0.0, f32::max);
    pieces(m).into_iter().max_by(|a, b| size(a).total_cmp(&size(b)))
}

/// Leaflets of a frond with their foot's place along it, 0 to 1.
fn leaflets(p: &PrototypeMesh) -> Option<Vec<(f32, Piece)>> {
    let stalk = main_piece(&p.wood)?.line();
    let total = length(&stalk);
    let place = |at: Vec3| {
        let i = (0..stalk.len()).min_by(|&i, &j| stalk[i].distance(at).total_cmp(&stalk[j].distance(at))).unwrap();
        length(&stalk[..=i]) / total
    };
    Some(pieces(&p.foliage).into_iter().filter(|l| l.rows().len() > 3).map(|l| (place(l.line()[0]), l)).collect())
}

/// Leaflets from the middle of the blade, which keys describe.
fn middle_leaflets(p: &PrototypeMesh) -> Option<Vec<Piece>> {
    Some(leaflets(p)?.into_iter().filter(|l| (0.40..0.70).contains(&l.0)).map(|l| l.1).collect())
}

/// Half widths of a blade's rows to the left and right of the middle.
fn halves(p: &Piece) -> Vec<(f32, f32)> {
    p.rows().iter().filter(|r| r.len() == 3).map(|r| (r[0].distance(r[1]), r[2].distance(r[1]))).collect()
}

fn blade_width(p: &Piece) -> f32 {
    halves(p).iter().map(|h| h.0 + h.1).fold(0.0, f32::max)
}

/// The thumb at a leaflet's base: how much further one side reaches there than the other.
fn auricle(p: &Piece) -> f32 {
    let h = halves(p);
    h[..(h.len() / 4).max(2).min(h.len())].iter().map(|h| (h.0 - h.1).abs()).fold(0.0, f32::max)
}

/// Flowering stems: where the head begins, as a point on the stem's line, and its branches' feet.
struct Head {
    stem: Vec<Vec3>,
    /// Index into `stem` and foot of each branch, lowest first.
    feet: Vec<(usize, Vec3)>,
    joints: usize,
}

fn head(p: &PrototypeMesh) -> Option<Head> {
    let stem = main_piece(&p.wood)?.line();
    let reach = length(&stem);
    let at = |q: Vec3| (0..stem.len()).min_by(|&i, &j| stem[i].distance(q).total_cmp(&stem[j].distance(q))).unwrap();
    let (mut feet, mut joints) = (Vec::new(), 0);
    for w in pieces(&p.wood) {
        let l = w.line();
        let r = w.rows()[0].iter().map(|q| q.distance(l[0])).fold(0.0, f32::max);
        if length(&l) < 0.01 && length(&stem[..=at(l[0])]) < reach * 0.7 {
            joints += 1;
        } else if r < 0.0005 && length(&l) < reach * 0.5 {
            feet.push((at(l[0]), l[0]));
        }
    }
    feet.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
    Some(Head { stem, feet, joints })
}

fn head_length(p: &PrototypeMesh) -> Option<f32> {
    let h = head(p)?;
    let foot = h.feet.first()?.1;
    let above: Vec<Vec3> = std::iter::once(foot).chain(h.stem.iter().copied().filter(|q| q.y > foot.y)).collect();
    // The last spikelet stands on the stem's tip.
    let end = *above.last()?;
    let top = p.accent.positions.iter().map(|q| (*q - end).dot((end - above[above.len().max(2) - 2]).normalize_or(Vec3::Y))).fold(0.0, f32::max);
    Some(length(&above) + top)
}

fn lowest_branches(p: &PrototypeMesh) -> Option<f32> {
    let h = head(p)?;
    let foot = h.feet.first()?.1;
    Some(h.feet.iter().filter(|f| f.1.distance(foot) < 0.002).count() as f32)
}

/// Florets in runs that belong to one spikelet: each starts a little further along than the last.
fn spikelets(m: &MeshData) -> Vec<Vec<Piece>> {
    let mut out: Vec<Vec<Piece>> = Vec::new();
    for p in pieces(m) {
        match out.last_mut() {
            Some(s) if s.last().unwrap().pts[0].distance(p.pts[0]) < 0.0035 => s.push(p),
            _ => out.push(vec![p]),
        }
    }
    out
}

fn spikelet_extents(m: &MeshData, k: usize) -> Option<f32> {
    median(
        spikelets(m)
            .into_iter()
            .map(|s| Piece { pts: s.iter().flat_map(|p| p.pts.clone()).collect(), uv: Vec::new(), tris: Vec::new() }.extents()[k])
            .collect(),
    )
}

/// The widest mushroom of the group: keys describe grown ones.
struct Mushroom {
    stem: Piece,
    cap: f32,
    rest: Vec<Piece>,
}

fn across(p: &[Vec3]) -> f32 {
    let w = |d: Vec3| {
        let (lo, hi) = p.iter().map(|q| q.dot(d)).fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
        hi - lo
    };
    0.5 * (w(Vec3::X) + w(Vec3::Z))
}

fn mushroom(a: &GeneratedAsset) -> Option<Mushroom> {
    let org = &a.graph.organs;
    let grown = |i: usize| (&a.prototypes[org.proto_id[i].0 as usize], org.scale[i].x);
    let wide = |i: usize| across(&grown(i).0.accent.positions) * grown(i).1;
    let largest = (0..org.len()).filter(|&i| grown(i).0.name.starts_with("Mushroom")).max_by(|&i, &j| wide(i).total_cmp(&wide(j)))?;
    let (p, scale) = grown(largest);
    let mut all = pieces(&p.accent);
    all.iter_mut().flat_map(|p| &mut p.pts).for_each(|q| *q *= scale);
    let cap = (0..all.len()).max_by(|&i, &j| across(&all[i].pts).total_cmp(&across(&all[j].pts)))?;
    let cap = across(&all.remove(cap).pts);
    let tall = |p: &Piece| p.pts.iter().map(|q| q.y).fold(f32::MIN, f32::max) - p.pts.iter().map(|q| q.y).fold(f32::MAX, f32::min);
    let stem = (0..all.len()).max_by(|&i, &j| tall(&all[i]).total_cmp(&tall(&all[j])))?;
    let stem = all.remove(stem);
    Some(Mushroom { stem, cap, rest: all })
}

impl Mushroom {
    fn top(&self) -> f32 {
        self.stem.pts.iter().map(|p| p.y).fold(f32::MIN, f32::max)
    }

    /// Width of the stem at every level that has a ring of points: (height, width).
    fn widths(&self) -> Vec<(f32, f32)> {
        self.stem.rows().iter().filter(|r| r.len() > 3).map(|r| (mean(r).y, across(r))).collect()
    }

    fn gill_depth(&self) -> Option<f32> {
        // Sheets of two edges that hang under the cap.
        median(self.rest.iter().filter(|p| p.rows().len() > 3 && p.rows().iter().all(|r| r.len() == 2)).map(|p| p.rows().iter().map(|r| r[0].distance(r[1])).fold(0.0, f32::max)).collect())
    }

    /// Rings of scales round the bulb: levels at which scales crowd, below the middle of the stem.
    fn rings(&self) -> f32 {
        let mut y: Vec<f32> = self.rest.iter().filter(|p| p.rows().iter().all(|r| r.len() != 2) && p.extents()[0] < self.cap * 0.2).map(|p| p.centre().y).filter(|y| *y < self.top() * 0.5).collect();
        y.sort_by(f32::total_cmp);
        let gap = self.top() * 0.025;
        (y.windows(2).filter(|w| w[1] - w[0] > gap).count() + usize::from(!y.is_empty())) as f32
    }
}

/// Height at which the plant puts out its first arms.
fn first_arms(r: &SpeciesRecipe, seed: u64) -> Option<f32> {
    let grown = |age: f32| generate_as(&SpeciesRecipe { age, ..r.clone() }, seed, Season::Summer, options());
    if arms(&grown(r.age)).is_empty() {
        return None;
    }
    let (mut young, mut old) = (0.05, r.age);
    for _ in 0..6 {
        let mid = 0.5 * (young + old);
        if arms(&grown(mid)).is_empty() { young = mid } else { old = mid }
    }
    Some(height(&grown(old)))
}

fn options() -> MeshOptions {
    MeshOptions::hero_with_tex(64).without_lods()
}

/// One trait of one plant. `None` means the plant has nothing that could be measured.
pub fn measure(name: &str, a: &GeneratedAsset, r: &SpeciesRecipe, seed: u64) -> Option<f32> {
    let has = |part: &str| a.prototypes.iter().any(|p| p.name.starts_with(part));
    let twig = |f: fn(&PrototypeMesh) -> Option<f32>| over_parts(a, "Twig", true, f);
    let frond = |f: fn(&PrototypeMesh) -> Option<f32>| over_parts(a, "Frond", true, f);
    let stem = |is_length: bool, f: fn(&PrototypeMesh) -> Option<f32>| over_parts(a, "FloweringStem", is_length, f);
    match name {
        "height" | "clump_height" => Some(height(a)),
        "stem_height" if has("Mushroom") => mushroom(a).map(|m| m.top()),
        "stem_height" => Some(height(a)),
        "crown_width" => {
            const WAYS: usize = 8;
            let r: Vec<f32> = (0..WAYS * 2).map(|k| reach(a, ground(k as f32 * std::f32::consts::PI / WAYS as f32), true)).collect();
            Some((0..WAYS).map(|k| r[k] + r[k + WAYS]).sum::<f32>() / WAYS as f32)
        }
        "stem_diameter" if has("Mushroom") => {
            let m = mushroom(a)?;
            let mid = m.top() * 0.5;
            m.widths().into_iter().min_by(|a, b| (a.0 - mid).abs().total_cmp(&(b.0 - mid).abs())).map(|w| w.1)
        }
        "trunk_diameter" | "stem_diameter" => trunk_diameter(a),
        "leaf_length" => twig(|p| over_pieces(&p.foliage, is_leaf, |l| length(&l.midrib()))),
        "leaf_width" => twig(|p| over_pieces(&p.foliage, is_leaf, leaf_width)),
        "lobes_per_side" => over_parts(a, "Twig", false, |p| over_pieces(&p.foliage, is_leaf, lobes)),
        "petiole_length" => twig(|p| over_pieces(&p.foliage, |l| !is_leaf(l), |l| l.extents()[0])),
        "acorn_length" => twig(|p| median(nuts(&p.accent).iter().map(|n| n.extents()[0]).collect())),
        "acorn_stalk_length" => twig(acorn_stalk),
        "needle_length" | "needle_width" => {
            let long = name == "needle_length";
            // Every seventh needle is plenty: a twig carries thousands.
            over_parts(a, "", true, move |p| median(pieces(&p.foliage).iter().step_by(7).map(|n| if long { needle(n).0 } else { needle(n).1 }).collect()))
        }
        "cone_length" => over_parts(a, "", true, |p| median(cones(&p.accent).iter().map(|c| c.0).collect())),
        "cone_width" => over_parts(a, "", true, |p| median(cones(&p.accent).iter().map(|c| c.1).collect())),
        "rib_count" => ribs(a),
        "spine_length" => over_parts(a, "SpinesPrime", true, |p| over_pieces(&p.accent, |s| s.tris.len() == SPINE, |s| s.extents()[0])),
        "spines_per_areole" => over_parts(a, "SpinesPrime", false, |p| Some(pieces(&p.accent).iter().filter(|s| s.tris.len() == SPINE).count() as f32)),
        "arm_count" => Some(arms(a).len() as f32),
        "arm_start_height" => median(arms(a)),
        "plant_height_at_first_arms" => first_arms(r, seed),
        "frond_length" => frond(|p| main_piece(&p.wood).map(|s| length(&s.line()))),
        "frond_width" => frond(|p| {
            // Leaflets stand out from both sides of the midrib.
            let mut l: Vec<f32> = leaflets(p)?.iter().map(|l| length(&l.1.line())).collect();
            l.sort_by(f32::total_cmp);
            Some(2.0 * l[l.len() * 9 / 10])
        }),
        "fronds_per_clump" => {
            let org = &a.graph.organs;
            Some((0..org.len()).filter(|&i| a.prototypes[org.proto_id[i].0 as usize].name.starts_with("Frond")).count() as f32)
        }
        "pinna_length" => frond(|p| median(middle_leaflets(p)?.iter().map(|l| length(&l.line())).collect())),
        "pinna_width" => frond(|p| {
            median(
                middle_leaflets(p)?
                    .iter()
                    .map(|l| {
                        // Clear of the thumb at the base.
                        let h = halves(l);
                        h[h.len() / 4..].iter().map(|h| h.0 + h.1).fold(0.0, f32::max)
                    })
                    .collect(),
            )
        }),
        "pinna_auricle_length" => frond(|p| median(middle_leaflets(p)?.iter().map(auricle).collect())),
        "stipe_diameter" => frond(|p| {
            let s = main_piece(&p.wood)?;
            let (rows, line) = (s.rows(), s.line());
            // Halfway up the bare stalk.
            let k = rows.len() / 9;
            Some(2.0 * rows[k].iter().map(|q| q.distance(line[k])).fold(0.0, f32::max))
        }),
        "blade_length" => over_parts(a, "Shoot", true, |p| over_pieces(&p.foliage, is_blade, |b| length(&b.line()))),
        "blade_width" => over_parts(a, "Shoot", true, |p| over_pieces(&p.foliage, is_blade, blade_width)),
        "flag_blade_length" => stem(true, |p| pieces(&p.foliage).into_iter().filter(is_blade).max_by(|a, b| a.pts[0].y.total_cmp(&b.pts[0].y)).map(|b| length(&b.line()))),
        "nodes_per_stem" => stem(false, |p| head(p).map(|h| h.joints as f32)),
        "panicle_length" => stem(true, head_length),
        "panicle_branches_lowest_node" => stem(false, lowest_branches),
        "spikelet_length" => stem(true, |p| spikelet_extents(&p.accent, 0)),
        "spikelet_width" => stem(true, |p| spikelet_extents(&p.accent, 1)),
        "florets_per_spikelet" => stem(false, |p| median(spikelets(&p.accent).iter().map(|s| s.len() as f32).collect())),
        // The membrane is much wider than high; the claws beside it are longer than wide.
        "ligule_length" => over_parts(a, "Shoot", true, |p| over_pieces(&p.foliage, |c| !is_blade(c) && c.uv.len() == 6, |c| c.extents()[1])),
        "auricle_length" => over_parts(a, "Shoot", true, |p| over_pieces(&p.foliage, |c| !is_blade(c) && c.uv.len() != 6, |c| c.extents()[0])),
        "cap_diameter" => mushroom(a).map(|m| m.cap),
        "stem_bulb_diameter" => {
            let m = mushroom(a)?;
            m.widths().into_iter().filter(|w| w.0 < m.top() * 0.4).map(|w| w.1).reduce(f32::max)
        }
        "gill_depth" => mushroom(a)?.gill_depth(),
        "volva_rings" => mushroom(a).map(|m| m.rings()),
        _ => None,
    }
}

/// A direction on the ground plan.
fn ground(angle: f32) -> Vec3 {
    Vec3::new(angle.cos(), 0.0, angle.sin())
}

// ------------------------------------------------------------------------------------------------- the verdict

/// What a sample of plants says about one trait.
pub struct Row {
    pub name: String,
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    pub outside: usize,
    pub missing: usize,
    /// Span of the middle 90%, as a share of the published range.
    pub spread: f32,
}

/// Judges values[seed][trait]. Returns the rows and how many plants fall inside every range.
pub fn judge(traits: &[Trait], values: &[Vec<Option<f32>>]) -> (Vec<Row>, usize) {
    let inside = |t: &Trait, v: Option<f32>| v.is_some_and(|v| t.contains(v));
    let rows = traits
        .iter()
        .enumerate()
        .map(|(k, t)| {
            let mut v: Vec<f32> = values.iter().filter_map(|s| s[k]).collect();
            v.sort_by(f32::total_cmp);
            let at = |q: f32| if v.is_empty() { f32::NAN } else { v[((v.len() - 1) as f32 * q).round() as usize] };
            Row {
                name: t.name.clone(),
                low: at(0.05),
                mid: at(0.5),
                high: at(0.95),
                outside: v.iter().filter(|v| !inside(t, Some(**v))).count(),
                missing: values.len() - v.len(),
                spread: if v.is_empty() { 0.0 } else { (at(0.95) - at(0.05)) / (t.max - t.min) },
            }
        })
        .collect();
    (rows, values.iter().filter(|s| traits.iter().zip(*s).all(|(t, v)| inside(t, *v))).count())
}

pub fn passes(rows: &[Row], inside: usize, lim: &TraitLimits) -> bool {
    inside as u64 >= lim.inside_min && rows.iter().all(|r| r.spread >= lim.spread_min)
}

/// Gives scanned leaves, which share one picture, texture coordinates of their own, as drawn leaves have.
fn lay_out_leaves(a: &mut GeneratedAsset, r: &SpeciesRecipe) {
    fn scan(g: &sylva_core::NodeGraph) -> Option<&str> {
        g.values().find_map(|n| match (n, sylva_core::form_nodes::op_of(n)) {
            (_, Some(("image", t))) => t.get("of").and_then(|n| if let sylva_core::NodeInput::Text(t) = n { Some(t.as_str()) } else { None }).filter(|n| sylva_mesh::surfaces::has_leaves(n)),
            (sylva_core::NodeInput::Table(t), None) => scan(t),
            _ => None,
        })
    }
    let Some(name) = r.nodes.as_ref().and_then(scan) else { return };
    let mut known = std::collections::HashMap::new();
    for uv in a.prototypes.iter_mut().flat_map(|p| &mut p.foliage.uvs) {
        *uv = *known.entry([uv.x.to_bits(), uv.y.to_bits()]).or_insert_with(|| sylva_mesh::surfaces::on_leaf(name, *uv).unwrap_or(*uv));
    }
}

pub fn sample(r: &SpeciesRecipe, traits: &[Trait], seeds: u64) -> Vec<Vec<Option<f32>>> {
    (0..seeds)
        .into_par_iter()
        .map(|k| {
            let seed = sylva_core::splitmix64(r.default_seed ^ (k << 32)) >> 16;
            let mut a = generate_as(r, seed, Season::Summer, options());
            lay_out_leaves(&mut a, r);
            traits.iter().map(|t| measure(&t.name, &a, r, seed)).collect()
        })
        .collect()
}

pub fn run(recipes: &[SpeciesRecipe], lim: &TraitLimits, references: &Path) -> Result<(Status, String, Vec<String>)> {
    let (mut good, mut judged, mut details) = (0, 0, Vec::new());
    for r in recipes {
        let Some(traits) = ranges(references, &r.id)? else {
            details.push(format!("{:<22}MISSING: no published ranges in quality/references", r.id));
            continue;
        };
        judged += 1;
        let values = sample(r, &traits, lim.seeds);
        let (rows, inside) = judge(&traits, &values);
        if std::env::var_os("SYLVA_TRAITS").is_some() {
            for (k, v) in values.iter().enumerate() {
                let out: Vec<String> = traits.iter().zip(v).filter(|(t, v)| !v.is_some_and(|v| t.contains(v))).map(|(t, v)| format!("{} {v:?}", t.name)).collect();
                if !out.is_empty() {
                    details.push(format!("    plant {k}: {}", out.join(", ")));
                }
            }
        }
        let ok = passes(&rows, inside, lim);
        good += usize::from(ok);
        details.push(format!("{:<22}{inside} of {} seeds inside every range{}", r.id, lim.seeds, if ok { "" } else { "  <-" }));
        for (t, row) in traits.iter().zip(&rows) {
            let n = |v: f32| if t.max >= 1.0 { format!("{v:.2}") } else { format!("{v:.4}") };
            let mut notes = Vec::new();
            if row.missing > 0 {
                notes.push(format!("{} not modelled", row.missing));
            }
            if row.outside > 0 {
                notes.push(format!("{} outside", row.outside));
            }
            if row.spread < lim.spread_min {
                notes.push("too alike".into());
            }
            details.push(format!("    {:<28}{:>9} {:>9} {:>9}   published {} to {}   spread {:.2}  {}", row.name, n(row.low), n(row.mid), n(row.high), n(t.min), n(t.max), row.spread, notes.join(", ")));
        }
    }
    Ok((Status::of(good == recipes.len()), format!("{good} of {} species inside their ranges ({judged} have ranges)", recipes.len()), details))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(pts: &[(f32, f32)], tris: &[[usize; 3]]) -> Piece {
        let at = |&(x, y): &(f32, f32)| Vec3::new(x, y * 0.02, 0.0);
        Piece { pts: pts.iter().map(at).collect(), uv: pts.iter().map(|p| Vec2::new(0.5, p.1)).collect(), tris: tris.iter().map(|t| t.map(|i| at(&pts[i]))).collect() }
    }

    /// Lobes that point forward, with many points on their edges, count once each.
    #[test]
    fn hooked_lobes_count_once() {
        let half = |sign: f32| {
            let mut v = vec![Vec2::new(sign * 0.05, 0.02)];
            for z in [0.2, 0.4, 0.6] {
                // Out along the lower edge to a tip that lies further up, and back under it.
                v.extend((0..=8).map(|i| Vec2::new(sign * (0.05 + 0.03 * i as f32), z + 0.02 * i as f32)));
                v.extend((0..=8).map(|i| Vec2::new(sign * (0.28 - 0.028 * i as f32), z + 0.17 - 0.01 * i as f32)));
            }
            v
        };
        let rib: Vec<Vec2> = (0..=10).map(|i| Vec2::new(0.0, i as f32 / 10.0)).collect();
        let (mut pts, mut uv, mut tris) = (Vec::new(), Vec::new(), Vec::new());
        let at = |q: Vec2| Vec3::new(q.x * 0.1, 0.0, q.y * 0.1);
        for q in &rib {
            pts.push(at(*q));
            uv.push(Vec2::new(0.5, q.y));
        }
        for sign in [-1.0, 1.0] {
            let edge = half(sign);
            for q in &edge {
                pts.push(at(*q));
                uv.push(Vec2::new(0.5 + q.x, q.y));
            }
            // Every point of the edge is joined to the nearest point of the midrib.
            let ring: Vec<Vec2> = [rib[0]].into_iter().chain(edge).chain([rib[10]]).collect();
            let foot = |q: Vec2| ((q.y * 10.0).round() as usize).min(10);
            let mut reached = 0;
            for w in ring.windows(2) {
                tris.push([at(w[0]), at(w[1]), at(rib[reached])]);
                while reached < foot(w[1]) {
                    tris.push([at(w[1]), at(rib[reached + 1]), at(rib[reached])]);
                    reached += 1;
                }
            }
        }
        tris.retain(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]);
        let leaf = Piece { pts, uv, tris };
        assert_eq!(lobes(&leaf), 3.0);
    }

    #[test]
    fn a_needle_is_as_wide_as_its_broadest_section() {
        // A plain sliver is widest at its foot; one with shoulders at opposite ends is not measured from shoulder to shoulder.
        let (len, wide) = needle(&flat(&[(-0.001, 0.0), (0.001, 0.0), (0.0, 1.0)], &[[0, 1, 2]]));
        assert!((len - 0.02).abs() < 1e-5 && (wide - 0.002).abs() < 5e-5, "{len} {wide}");
        let (_, wide) = needle(&flat(&[(0.0, 0.0), (0.001, 0.2), (0.0, 1.0), (-0.001, 0.8)], &[[0, 1, 2], [0, 2, 3]]));
        assert!((wide - 0.00125).abs() < 5e-5, "{wide}");
    }
}
