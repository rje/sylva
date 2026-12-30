//! Reusable plant parts, and the assembly that places them.

use rayon::prelude::*;
use glam::{Quat, Vec3};
use sylva_core::wind::Stem;
use sylva_core::{BoneId, BranchId, BranchRole, Hold, Limbs, LineageId, MeshData, PlantGraph, ProtoId, PrototypeMesh, PrototypeSpec, SpeciesRecipe};

/// Where a tube bends more tightly than it is thick, its loops cross on the inside of the bend and the skin there turns inside
/// out. Draws the points that cross in toward the middle, as a crease, and those before and after them a little less.
/// `loops` holds `sides` points for each of `middle`, which stays where it is, and so does every loop far from a crossing.
pub fn uncross(loops: &mut [Vec3], middle: &[Vec3]) {
    /// Least progress of every line along the tube, as a share of the middle's.
    const AHEAD: f32 = 0.4;
    /// How much of its thickness the tube may win back over a length of one radius. Steeper, and the skin folds there.
    const EASE: f32 = 0.6;
    let n = middle.len();
    if n < 2 {
        return;
    }
    let sides = loops.len() / n;
    let out: Vec<Vec3> = loops.iter().enumerate().map(|(j, p)| p - middle[j / sides]).collect();
    // The share of its distance from the middle that each point keeps.
    let mut keep = vec![1.0f32; loops.len()];
    let steps: Vec<(Vec3, f32)> = middle.windows(2).map(|w| (w[1] - w[0], w[0].distance(w[1]))).collect();
    for _ in 0..20 {
        let mut crossed = false;
        for (i, &(step, long)) in steps.iter().enumerate().filter(|(_, s)| s.1 > 1e-7) {
            for a in i * sides..(i + 1) * sides {
                let b = a + sides;
                // How far the line falls behind the middle's, from the one loop to the next.
                let behind = (out[a] * keep[a] - out[b] * keep[b]).dot(step) / long;
                let room = long * (1.0 - AHEAD);
                if behind > room {
                    let less = room * 0.98 / behind;
                    keep[a] *= less;
                    keep[b] *= less;
                    crossed = true;
                }
            }
        }
        if !crossed {
            break;
        }
        let mut ease = |from: usize, to: usize, long: f32| {
            for k in 0..sides {
                let r = out[to * sides + k].length().max(1e-6);
                keep[to * sides + k] = keep[to * sides + k].min(keep[from * sides + k] + EASE * long / r);
            }
        };
        (1..n).for_each(|i| ease(i - 1, i, steps[i - 1].1));
        (0..n - 1).rev().for_each(|i| ease(i + 1, i, steps[i].1));
    }
    for (j, &k) in keep.iter().enumerate().filter(|(_, k)| **k < 1.0) {
        loops[j] = middle[j / sides] + out[j] * k;
    }
}

/// Draws a skin in toward `plain` where it is so steep that it folds over, as at sharp corners of an outline, where bumps push the
/// points of one loop past those of the next. The skin is the one that `shell` makes of loops of `sides` points and two `ends`;
/// `plain` holds the same points on a shape without folds. `pace` says how much of its distance from there a folded point keeps
/// each time, and how much more its neighbours may keep than it does.
pub fn unfold(points: &mut [Vec3], plain: &[Vec3], sides: usize, ends: [Vec3; 2], pace: [f32; 2]) {
    let poles = points.len();
    let last = poles - sides;
    let mut faces: Vec<[usize; 3]> = Vec::with_capacity(2 * poles);
    for s in 0..sides {
        let t = (s + 1) % sides;
        faces.extend([[poles, t, s], [poles + 1, last + s, last + t]]);
        for r in (0..last).step_by(sides) {
            faces.extend([[r + s, r + t, r + sides + t], [r + s, r + sides + t, r + sides + s]]);
        }
    }
    let folded = |at: &[Vec3]| -> Vec<bool> {
        let at = |i: usize| if i < poles { at[i] } else { ends[i - poles] };
        let ways: Vec<Vec3> = faces.iter().map(|t| (at(t[1]) - at(t[0])).cross(at(t[2]) - at(t[0]))).collect();
        let mut out = vec![Vec3::ZERO; poles + 2];
        faces.iter().zip(&ways).for_each(|(t, n)| t.iter().for_each(|&i| out[i] += n));
        out.iter_mut().for_each(|n| *n = n.normalize_or_zero());
        // Or so thin that it would be dropped later, and leave a hole.
        let thin = |t: &[usize; 3], n: &Vec3| n.length() < 1e-3 * at(t[0]).distance_squared(at(t[1])).max(at(t[1]).distance_squared(at(t[2]))).max(at(t[2]).distance_squared(at(t[0])));
        faces.iter().zip(&ways).map(|(t, n)| n.normalize_or_zero().dot(t.iter().map(|&i| out[i]).sum()) < -0.3 || thin(t, n)).collect()
    };
    let mut bad = folded(points);
    if !bad.contains(&true) {
        return;
    }
    // Some shapes fold back of themselves; nothing here can help those faces.
    let own = folded(plain);
    let full = points.to_vec();
    let mut keep = vec![1.0f32; poles];
    for _ in 0..120 {
        let mut low: Vec<usize> = (0..faces.len()).filter(|&f| bad[f] && !own[f]).flat_map(|f| faces[f]).filter(|&i| i < poles).collect();
        if low.is_empty() {
            return;
        }
        low.sort_unstable();
        low.dedup();
        low.iter().for_each(|&i| keep[i] *= pace[0]);
        // A single low point would be a pit with folds of its own.
        while let Some(i) = low.pop() {
            let (r, s) = (i / sides, i % sides);
            let beside = [Some(r * sides + (s + 1) % sides), Some(r * sides + (s + sides - 1) % sides), i.checked_sub(sides), Some(i + sides).filter(|&k| k < poles)];
            for k in beside.into_iter().flatten() {
                if keep[k] > keep[i] + pace[1] {
                    keep[k] = keep[i] + pace[1];
                    low.push(k);
                }
            }
            points[i] = plain[i].lerp(full[i], keep[i]);
        }
        bad = folded(points);
    }
}

/// How a shoot bends: along a line up its middle, as stiff as one of its leaves.
pub fn fan(wood: &MeshData, foliage: &MeshData) -> Stem {
    let all = || foliage.positions.iter().chain(&wood.positions);
    let middle = all().sum::<Vec3>().normalize_or(Vec3::Y);
    let reach = all().fold(0.01f32, |r, p| r.max(p.length()));
    let at = |i: usize| i as f32 / 8.0;
    Stem {
        line: (0..=8).map(|i| middle * (reach * at(i))).collect(),
        radius: (0..=8).map(|i| reach * 0.004 * (1.0 - 0.8 * at(i))).collect(),
        leaves: Vec::new(),
        fan: true,
    }
}

/// The place on a line nearest to `p`, as `BranchTable::sample` counts, and how far off it is.
pub fn along_line(pts: &[Vec3], p: Vec3) -> (f32, f32) {
    let mut best = (0.0, f32::INFINITY);
    for (i, w) in pts.windows(2).enumerate() {
        let way = w[1] - w[0];
        let f = ((p - w[0]).dot(way) / way.length_squared().max(1e-12)).clamp(0.0, 1.0);
        let d = p.distance(w[0] + way * f);
        if d < best.1 {
            best = ((i as f32 + f) / (pts.len() - 1) as f32, d);
        }
    }
    best
}

/// A plant made of one solid body and many placed parts.
pub struct Plant {
    pub lineage: LineageId,
    pub body: MeshData,
    pub protos: Vec<PrototypeMesh>,
    pub graph: PlantGraph,
    age: f32,
    canes: Vec<Cane>,
    /// For each placed part: the point where a cane bears it, if one does.
    borne: Vec<Option<Vec3>>,
}

/// Wood of the body that may sway on its own.
struct Cane {
    pts: Vec<Vec3>,
    radii: Vec<f32>,
    /// Its vertices.
    skin: std::ops::Range<usize>,
}

/// A cane shorter than this share of the plant goes with the one that it grows from.
const SWAYS: f32 = 0.22;

impl Plant {
    pub fn new(recipe: &SpeciesRecipe, seed: u64, age: f32) -> Self {
        let graph = PlantGraph { species_id: recipe.id.clone(), species_seed: seed, ..Default::default() };
        Self { lineage: LineageId::root(seed), body: MeshData::default(), protos: Vec::new(), graph, age, canes: Vec::new(), borne: Vec::new() }
    }

    pub fn part(&mut self, name: &str, wood: MeshData, foliage: MeshData, accent: MeshData) -> ProtoId {
        let id = ProtoId(self.protos.len() as u16);
        let name = format!("{name}_{:02}", id.0);
        self.graph.prototypes.push(PrototypeSpec {
            id,
            name: name.clone(),
            light_exposure: 1.0,
            vigor: 1.0,
            droop: 0.1,
            seed: self.graph.species_seed + u64::from(id.0),
        });
        self.protos.push(PrototypeMesh { name, wood, foliage, accent, stem: None });
        id
    }

    /// A part that bends along a line in the wind.
    pub fn stem(&mut self, name: &str, stem: Stem, wood: MeshData, foliage: MeshData, accent: MeshData) -> ProtoId {
        let id = self.part(name, wood, foliage, accent);
        self.protos[id.0 as usize].stem = Some(stem);
        id
    }

    /// These vertices of the body are wood along `path`, foot first, which sways in the wind.
    pub fn cane(&mut self, path: impl IntoIterator<Item = (Vec3, f32)>, skin: std::ops::Range<usize>) {
        let (pts, radii) = path.into_iter().unzip();
        self.canes.push(Cane { pts, radii, skin });
    }

    /// The part placed last is borne by a cane at this point, or lies on the ground.
    pub fn borne(&mut self, by: Option<Vec3>) {
        if let Some(b) = self.borne.last_mut() {
            *b = by;
        }
    }

    /// `tint` in -1..1 shifts the colour a little; `phase` offsets the part's sway.
    pub fn place(&mut self, part: ProtoId, at: Vec3, turn: Quat, scale: f32, tint: f32, phase: f32) {
        self.borne.push(Some(at));
        let n = self.graph.organs.len() as u32;
        self.graph.organs.push(
            self.lineage.child(n + 10, 0x9A27),
            part,
            BranchId(0),
            0.0,
            at,
            turn.normalize(),
            Vec3::splat(scale),
            self.age,
            0.5 + 0.5 * tint,
            phase,
            1.0,
            BoneId(1),
        );
    }

    /// With the line of a trunk, if it has one: collision and sway then follow it.
    pub fn finish_on(mut self, radius: f32, trunk: Option<&Stem>) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        let mut grow = |p: Vec3| (lo, hi) = (lo.min(p), hi.max(p));
        self.body.positions.iter().for_each(|&p| grow(p));
        let (organs, protos) = (&self.graph.organs, &self.protos);
        let reach = (0..organs.len()).into_par_iter().map(|i| {
            let (m, p) = (organs.matrix(i), &protos[organs.proto_id[i].0 as usize]);
            let all = [&p.wood, &p.foliage, &p.accent].into_iter().flat_map(|part| &part.positions);
            all.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), &v| (lo.min(m.transform_point3(v)), hi.max(m.transform_point3(v))))
        });
        let (low, high) = reach.reduce(|| (Vec3::INFINITY, Vec3::NEG_INFINITY), |a, b| (a.0.min(b.0), a.1.max(b.1)));
        // Without parts these are empty and change nothing.
        (lo, hi) = (lo.min(low), hi.max(high));
        (self.graph.bounds_min, self.graph.bounds_max) = (lo, hi);
        let h = hi.y.max(0.05);
        if !self.canes.is_empty() {
            self.graph.limbs = self.limbs(h);
        }
        let (mut line, mut radii) = (vec![Vec3::ZERO, Vec3::Y * (h * 0.5), Vec3::Y * h], vec![radius, radius * 0.6, radius * 0.3]);
        // A trunk stands on the ground, carries most of the height, and is not a thin stem beside it.
        let stands = |t: &&Stem| t.line.len() > 6 && t.line[0].y < 0.05 * h && t.line[t.line.len() - 1].y > 0.4 * h && t.radius[0] > 0.5 * radius;
        if let Some(t) = trunk.filter(stands) {
            let above = t.line.iter().position(|p| p.y > 0.0).unwrap_or(1).max(1) - 1;
            let pick = |k: usize| above + (t.line.len() - 1 - above) * k / 6;
            line = (0..=6).map(|k| t.line[pick(k)].with_y(t.line[pick(k)].y.max(0.0))).collect();
            radii = (0..=6).map(|k| t.radius[pick(k)]).collect();
        }
        let up = vec![Vec3::Z; line.len()];
        self.graph.branches.push_branch(self.lineage.child(0, 1), None, 0.0, 0, BranchRole::Trunk, self.age, 1.0, 1.0, &line, &radii, &up);
        (self.graph, self.body, self.protos)
    }

    /// Which cane grows from which, and what each one bears.
    fn limbs(&self, height: f32) -> Option<Limbs> {
        let canes = &self.canes;
        // The cane that passes nearest to a point, with the place on it. Not by its very foot, where others start as well.
        let boxes: Vec<(Vec3, Vec3)> = canes.iter().map(|c| c.pts.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), &p| (lo.min(p), hi.max(p)))).collect();
        let nearest = |p: Vec3, foot: Option<usize>| {
            let mut best: Option<(usize, (f32, f32))> = None;
            for (i, c) in canes.iter().enumerate().filter(|(i, _)| foot != Some(*i)) {
                // One whose box is farther off than the best so far cannot be nearer.
                if best.is_some_and(|(_, (_, off))| p.distance(p.clamp(boxes[i].0, boxes[i].1)) > off * 1.0001) {
                    continue;
                }
                let (t, off) = along_line(&c.pts, p);
                if (foot.is_none() || t > 1e-3) && best.is_none_or(|b| off < b.1.1) {
                    best = Some((i, (t, off)));
                }
            }
            best
        };
        let mut on: Vec<Option<(usize, f32)>> = (0..canes.len())
            .into_par_iter()
            .map(|i| {
                let (foot, r) = (canes[i].pts[0], canes[i].radii[0]);
                let (j, (t, off)) = nearest(foot, Some(i)).filter(|_| foot.y > 0.01)?;
                (off <= 0.5 * r + *canes[j].radii.first()? + 1e-3).then_some((j, t))
            })
            .collect();
        let long = |c: &Cane| c.pts.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>() > SWAYS * height;
        // The bearer goes first. Of a ring of canes that bear each other, one stands on its own.
        let mut limbs = Limbs::default();
        let mut seat: Vec<Option<(BranchId, f32)>> = vec![None; canes.len()];
        let mut done = vec![false; canes.len()];
        while let Some(start) = done.iter().position(|d| !d) {
            let mut chain = vec![start];
            while let Some((j, _)) = on[chain[chain.len() - 1]].filter(|(j, _)| !done[*j]) {
                if chain.contains(&j) {
                    on[chain[chain.len() - 1]] = None;
                    break;
                }
                chain.push(j);
            }
            for i in chain.into_iter().rev() {
                done[i] = true;
                let c = &canes[i];
                // A bearer that does not sway itself hands on its own place.
                let under = on[i].and_then(|(j, t)| seat[j].map(|(b, own)| (b, if own.is_nan() { t } else { own })));
                seat[i] = if long(c) {
                    let order = under.map_or(0, |(b, _)| limbs.branches.order[b.0 as usize] + 1);
                    let lineage = self.lineage.child(i as u32, 0x11B);
                    let (by, t, ups) = (under.map(|u| u.0), under.map_or(0.0, |u| u.1), vec![Vec3::Z; c.pts.len()]);
                    Some((limbs.branches.push_branch(lineage, by, t, order, BranchRole::Bough, self.age, 1.0, 1.0, &c.pts, &c.radii, &ups), f32::NAN))
                } else {
                    under
                };
            }
        }
        if limbs.branches.is_empty() {
            return None;
        }
        let place = |i: usize, t: f32| seat[i].map(|(b, own)| (b, if own.is_nan() { t } else { own }));
        limbs.body = vec![None; self.body.positions.len()];
        for (i, c) in canes.iter().enumerate() {
            for v in c.skin.clone() {
                limbs.body[v] = place(i, along_line(&c.pts, self.body.positions[v]).0);
            }
        }
        // Thorns, rings and loose bark go with the cane that they sit on.
        let mut taken = vec![false; self.body.positions.len()];
        canes.iter().for_each(|c| taken[c.skin.clone()].fill(true));
        for piece in loose(&self.body, &taken) {
            let at = |v: &u32| self.body.positions[*v as usize];
            let middle = piece.iter().map(at).sum::<Vec3>() / piece.len() as f32;
            let Some((i, (t, _))) = nearest(middle, None) else { continue };
            let off = piece.iter().map(|v| along_line(&canes[i].pts, at(v)).1).fold(f32::INFINITY, f32::min);
            if off < canes[i].radii[0] + 0.02 {
                piece.iter().for_each(|v| limbs.body[*v as usize] = place(i, t));
            }
        }
        let holds = self.borne.par_iter().map(|p| p.and_then(|p| nearest(p, None)).and_then(|(i, (t, _))| place(i, t)));
        limbs.organs = holds.map(|h| (h.map(|h| h.0), h.map_or(0.0, |h| h.1), Hold::Twig)).collect::<Vec<_>>();
        Some(limbs)
    }
}

/// The connected pieces of a surface, without the corners that are `taken`.
fn loose(m: &MeshData, taken: &[bool]) -> Vec<Vec<u32>> {
    let free: Vec<bool> = taken.iter().map(|t| !t).collect();
    if !free.contains(&true) {
        return Vec::new();
    }
    let mut up: Vec<u32> = (0..free.len() as u32).collect();
    fn top(up: &mut [u32], mut v: u32) -> u32 {
        while up[v as usize] != v {
            up[v as usize] = up[up[v as usize] as usize];
            v = up[v as usize];
        }
        v
    }
    for t in m.indices.as_chunks::<3>().0.iter().filter(|t| free[t[0] as usize]) {
        for k in [t[1], t[2]] {
            let (a, b) = (top(&mut up, t[0]), top(&mut up, k));
            up[a.max(b) as usize] = a.min(b);
        }
    }
    let mut pieces: std::collections::BTreeMap<u32, Vec<u32>> = std::collections::BTreeMap::new();
    for v in (0..free.len() as u32).filter(|v| free[*v as usize]) {
        pieces.entry(top(&mut up, v)).or_default().push(v);
    }
    pieces.into_values().collect()
}
