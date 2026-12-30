//! Whole-bough cards for the coarser LODs.
//!
//! A card per twig is right up close, but a big conifer carries nearly twenty thousand twigs. Dropping most of them and
//! inflating the rest loses the shape and piles up layers. Instead the branch hierarchy is cut into groups of
//! neighbouring twigs, a few typical groups are baked from the real twigs, and every group is drawn with the most similar
//! one, fitted to its own place, heading and proportions.

use crate::cards::{cluster, eigen_sym, instance_tint, outer};
use glam::{Mat3, Mat4, Vec3};
use rayon::prelude::*;
use std::collections::BTreeMap;
use sylva_core::wind::Address;
use sylva_core::{BranchId, GeneratedAsset, MeshData};

/// Typical groups baked per level.
const TEMPLATES: usize = 10;
/// Fewest groups a level is cut into, however large the plant: fewer would show as separate slabs.
const MIN_GROUPS: usize = 90;

/// A group of twigs to be baked: prototype indices with their place in the group's own frame.
pub struct Template {
    pub parts: Vec<(usize, Mat4)>,
    /// The thin branches the twigs hang on, which coarse bark meshes leave out.
    pub wood: MeshData,
    /// The level it is drawn at.
    pub level: usize,
    /// Cards it is drawn with: its flat side, then its long side, then across it.
    pub cards: usize,
    /// Spines or hairs with gaps between them, not leaves.
    pub sparse: bool,
}

/// One group as drawn.
pub struct Placed {
    pub template: usize,
    pub xf: Mat4,
    pub tint: Vec3,
    /// The organ whose bones the group follows.
    pub lead: usize,
    /// What carries it in the wind.
    pub held: Address,
}

#[derive(Default)]
pub struct Plan {
    pub templates: Vec<Template>,
    /// Groups for LOD0..LOD3; empty where twig cards fit the budget.
    pub levels: [Vec<Placed>; 4],
}

/// Organs that hang together, and the stretches of branch between them.
#[derive(Default)]
struct Bunch {
    organs: Vec<usize>,
    wood: Vec<(BranchId, f32, f32)>,
}

struct Group {
    organs: Vec<usize>,
    wood: Vec<(BranchId, f32, f32)>,
    frame: Mat3,
    center: Vec3,
    half: Vec3,
}

/// Cut the hierarchy into groups of about `size` organs that hang on the same wood and that one card can follow in the wind: all on
/// one limb of those that still move by themselves at this level, and not too far apart on it.
fn cut(asset: &GeneratedAsset, size: usize, level: usize, metres: f32) -> Vec<Bunch> {
    let (org, br) = (&asset.graph.organs, &asset.graph.branches);
    let n = br.len();
    let mut own: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, b) in org.host_branch.iter().enumerate() {
        own[(b.0 as usize).min(n - 1)].push(i);
    }
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut roots = Vec::new();
    for (b, parent) in br.parent.iter().enumerate() {
        match *parent {
            Some(p) if (p.0 as usize) < n && p.0 as usize != b => kids[p.0 as usize].push(b),
            _ => roots.push(b),
        }
    }
    let all_below = |b: usize| {
        let (mut out, mut stack) = (Bunch::default(), vec![b]);
        while let Some(x) = stack.pop() {
            out.organs.extend(&own[x]);
            out.wood.push((BranchId(x as u32), 0.0, 1.0));
            stack.extend(&kids[x]);
        }
        out
    };
    let on = |a: (u32, f32)| asset.wind.holder(a.0, a.1, asset.graph.lod_sizes()[level]);
    let held: Vec<(u32, f32)> = (0..org.len()).map(|i| asset.wind.organ(i)).map(|p| on((p.row, p.g))).collect();
    // Its leaves are farther out than its foot.
    let reach: Vec<f32> = asset.prototypes.iter().map(|p| [&p.foliage, &p.wood, &p.accent].into_iter().flat_map(|m| &m.positions).fold(0.0, |far: f32, p| far.max(p.length()))).collect();
    let out = |i: usize| org.position[i] + org.matrix(i).transform_vector3(Vec3::Y).normalize_or_zero() * reach[org.proto_id[i].0 as usize] * org.scale[i].max_element();
    let one = |v: &[usize]| {
        let Some(row) = v.first().map(|&i| held[i].0) else { return true };
        let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |(l, h), &i| (l.min(held[i].1), h.max(held[i].1)));
        // Held at the middle instead of its own place, a twig turns a little too far or not far enough, and more so the farther out it is.
        let near = |&i: &usize| {
            let Some(r) = asset.wind.rows.get(row as usize) else { return true };
            let foot = r.at(held[i].1);
            (held[i].1 - 0.5 * (lo + hi)).abs() * r.limit() * org.position[i].distance(foot).max(out(i).distance(foot)) <= metres
        };
        v.iter().all(|&i| held[i].0 == row) && hi - lo <= asset.wind.span(row, metres) && v.iter().all(near)
    };
    let mut groups = Vec::new();
    let mut stack = roots;
    while let Some(b) = stack.pop() {
        let tip = asset.wind.wood(BranchId(b as u32), 1.0);
        let home = on((tip.row, tip.g)).0;
        // What sits directly on this branch, and side branches too small to stand alone, in order along it.
        let mut along: Vec<(f32, Bunch)> = own[b].iter().map(|&i| (org.host_t[i], Bunch { organs: vec![i], wood: Vec::new() })).collect();
        for &k in &kids[b] {
            let below = all_below(k);
            if below.organs.len() * 5 > size * 7 || !one(&below.organs) {
                stack.push(k);
            } else if below.organs.len() * 2 > size || below.organs.first().is_some_and(|&i| held[i].0 != home) {
                groups.push(below);
            } else if !below.organs.is_empty() {
                along.push((br.parent_t[k], below));
            }
        }
        along.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.organs[0].cmp(&b.1.organs[0])));
        let total: usize = along.iter().map(|a| a.1.organs.len()).sum();
        let runs = ((total as f32 / size as f32).round() as usize).max(1);
        let (mut run, mut from) = (Bunch::default(), 0.0f32);
        let last = along.len().saturating_sub(1);
        for (k, (t, items)) in along.into_iter().enumerate() {
            if !run.organs.is_empty() && !one(&[&run.organs[..], &items.organs].concat()) {
                run.wood.push((BranchId(b as u32), from, t));
                from = t;
                groups.push(std::mem::take(&mut run));
            }
            run.organs.extend(items.organs);
            run.wood.extend(items.wood);
            if run.organs.len() * runs >= total || k == last {
                run.wood.push((BranchId(b as u32), from, t));
                from = t;
                groups.push(std::mem::take(&mut run));
            }
        }
    }
    groups
}

/// The same for a plant whose branches are not on record, such as a shrub: neighbours in space, on one limb if the plant has any.
fn cut_in_place(asset: &GeneratedAsset, size: usize, level: usize, metres: f32) -> Vec<Bunch> {
    let org = &asset.graph.organs;
    let hold = |i: usize| {
        let p = asset.wind.organ(i);
        asset.wind.holder(p.row, p.g, asset.graph.lod_sizes()[level])
    };
    let held: Vec<(u32, f32)> = (0..org.len()).map(hold).collect();
    // Once nothing else helps, limbs that hang side by side share their cards.
    let any = metres >= asset.graph.height();
    let mut limbs: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    let big = crate::lod::big_pieces(asset);
    for (i, h) in held.iter().enumerate().filter(|(i, _)| !big[*i]) {
        limbs.entry(if any { 0 } else { h.0 }).or_default().push(i);
    }
    let mut todo: Vec<Vec<usize>> = limbs.into_values().collect();
    let mut out = Vec::new();
    while let Some(mut own) = todo.pop() {
        let far = own.iter().fold((f32::MAX, f32::MIN), |(l, h), &i| (l.min(held[i].1), h.max(held[i].1)));
        if own.len() < 2 || (own.len() <= size && (any || far.1 - far.0 <= asset.wind.span(held[own[0]].0, metres))) {
            out.push(Bunch { organs: own, wood: Vec::new() });
            continue;
        }
        let (lo, hi) = own.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), &i| (l.min(org.position[i]), h.max(org.position[i])));
        let axis = (hi - lo).max_position();
        own.sort_by(|&a, &b| org.position[a][axis].total_cmp(&org.position[b][axis]).then(a.cmp(&b)));
        let half = own.split_off(own.len() / 2);
        todo.extend([own, half]);
    }
    out
}

/// The frame a group is matched in: x across, y along its length and outward, z out of its flat side and upward.
/// `frame` sets it when the group has a natural one.
fn fit(asset: &GeneratedAsset, samples: &[Vec<Vec3>], bunch: Bunch, frame: Option<Mat3>) -> Option<Group> {
    let Bunch { organs, wood } = bunch;
    let org = &asset.graph.organs;
    let pts: Vec<Vec3> = organs
        .iter()
        .flat_map(|&i| {
            let xf = org.matrix(i);
            samples[org.proto_id[i].0 as usize].iter().map(move |p| xf.transform_point3(*p))
        })
        .collect();
    if pts.is_empty() {
        return None;
    }
    let mean = pts.iter().copied().sum::<Vec3>() / pts.len() as f32;
    let cov = pts.iter().fold(Mat3::ZERO, |m, p| m + outer(*p - mean, 1.0));
    let axes = eigen_sym(cov);
    let out = Vec3::new(mean.x, 0.0, mean.z);
    let mut y = axes[2].normalize_or(Vec3::X);
    if y.dot(out) < 0.0 {
        y = -y;
    }
    let mut z = (axes[0] - y * axes[0].dot(y)).normalize_or(y.any_orthonormal_vector());
    if z.y < 0.0 {
        z = -z;
    }
    let frame = frame.unwrap_or(Mat3::from_cols(y.cross(z), y, z));
    let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for p in &pts {
        let q = frame.transpose() * *p;
        (lo, hi) = (lo.min(q), hi.max(q));
    }
    Some(Group { organs, wood, frame, center: frame * ((lo + hi) * 0.5), half: ((hi - lo) * 0.5).max(Vec3::splat(0.01)) })
}

/// Stretches of branch as thin tubes. The trunk is left out: every level draws it.
fn tubes(asset: &GeneratedAsset, wood: &[(BranchId, f32, f32)], xf: Mat4) -> MeshData {
    let (mut m, br) = (MeshData::default(), &asset.graph.branches);
    for &(b, from, to) in wood {
        if br.order[b.0 as usize] == 0 || br.severed[b.0 as usize] || to - from < 0.01 {
            continue;
        }
        let steps = (br.points(b).len()).clamp(3, 7);
        let at = |k: usize| br.sample(b, from + (to - from) * k as f32 / (steps - 1) as f32);
        let pts: Vec<Vec3> = (0..steps).map(|k| xf.transform_point3(at(k).0)).collect();
        add_micro_tube(&mut m, &pts, at(0).2, at(steps - 1).2, asset.bark_tint, 5);
    }
    m
}

/// Cards per group for LOD0..LOD3. One holds up while there are thousands of groups turned every way. Crossing them costs
/// overdraw and makes the crown too dark against the light, so only the levels with few groups do it.
const CARDS_PER_GROUP: [usize; 4] = [1, 1, 2, 2];
/// The same for rows on a body: a fin along the row, one flat against the body, and one across for views along the body.
const CARDS_PER_ROW: [usize; 4] = [3, 3, 3, 3];
/// Fewest parts in a stretch of a row, for each level.
const ROW: [usize; 4] = [2, 4, 8, 20];

/// The rows that small parts stand in on a body, such as the spines along the ribs of a cactus.
fn rows(asset: &GeneratedAsset) -> Vec<Vec<usize>> {
    let at = &asset.graph.organs.position;
    let n = at.len();
    // Each part's nearest neighbour, and the nearest on the opposite side of it.
    let sides: Vec<[usize; 2]> = (0..n)
        .into_par_iter()
        .map(|i| {
            let nearest = |ok: &dyn Fn(Vec3) -> bool| {
                let near = (0..n).filter(|&j| j != i && at[j] != at[i] && ok((at[j] - at[i]).normalize_or_zero()));
                near.min_by(|&a, &b| at[a].distance_squared(at[i]).total_cmp(&at[b].distance_squared(at[i]))).unwrap_or(usize::MAX)
            };
            let first = nearest(&|_| true);
            if first == usize::MAX {
                return [first; 2];
            }
            let away = (at[first] - at[i]).normalize_or_zero();
            [first, nearest(&|d| d.dot(away) < -0.7)]
        })
        .collect();
    let next = |i: usize, from: usize| sides[i].into_iter().find(|&j| j != from && j != usize::MAX && sides[j].contains(&i));
    let mut seen = vec![false; n];
    let mut out = Vec::new();
    for i in 0..n {
        if seen[i] {
            continue;
        }
        seen[i] = true;
        let mut row = std::collections::VecDeque::from([i]);
        for forward in [true, false] {
            let (mut last, mut from) = (i, usize::MAX);
            while let Some(j) = next(last, from).filter(|&j| !seen[j]) {
                seen[j] = true;
                if forward { row.push_back(j) } else { row.push_front(j) }
                (from, last) = (last, j);
            }
        }
        out.push(row.into());
    }
    out
}

/// Stretches of rows for a plant that is all body, each on a card that stands on edge: what sticks out catches the light where
/// the skin behind it already lies in shade.
pub fn plan_rows(asset: &GeneratedAsset, cards: [usize; 4]) -> Plan {
    let (org, mut plan) = (&asset.graph.organs, Plan::default());
    let samples = sample(asset);
    let rows = rows(asset);
    let reach: Vec<f32> = samples.iter().map(|s| s.iter().map(|p| p.length()).fold(0.0, f32::max)).collect();
    // A stretch ends where the row has bent away from a straight line by more than its parts would hide.
    let stretches = |size: usize| {
        let mut out: Vec<&[usize]> = Vec::new();
        for row in &rows {
            let mut from = 0;
            for to in 1..=row.len() {
                let bent = || {
                    let (a, b) = (org.position[row[from]], org.position[row[to]]);
                    let along = (b - a).normalize_or_zero();
                    row[from..to].iter().any(|&i| {
                        let v = org.position[i] - a;
                        (v - along * v.dot(along)).length()
                    } > 0.5 * reach[org.proto_id[i].0 as usize] * org.scale[i].max_element())
                };
                if to == row.len() || to - from == size || bent() {
                    out.push(&row[from..to]);
                    from = to;
                }
            }
        }
        out
    };
    for (level, &avail) in cards.iter().enumerate() {
        let (mut size, most) = (ROW[level], avail / CARDS_PER_ROW[level]);
        let mut all = stretches(size);
        while all.len() > most && size < ROW[3] {
            size += 1;
            all = stretches(size);
        }
        // What is still too much is thinned evenly.
        let n = all.len();
        let groups = all.into_iter().enumerate().filter(|(i, _)| n <= most || (*i as f64 * 0.618_034).fract() * (n as f64) < most as f64).filter_map(|(_, organs)| {
            let mean = |f: &dyn Fn(usize) -> Vec3| organs.iter().map(|&i| f(i)).sum::<Vec3>() / organs.len() as f32;
            let out = mean(&|i| org.matrix(i).y_axis.truncate().normalize_or_zero()).normalize_or(Vec3::Y);
            let along = org.position[organs[organs.len() - 1]] - org.position[organs[0]];
            let along = (along - out * along.dot(out)).normalize_or(out.any_orthonormal_vector());
            let frame = Mat3::from_cols(out, along, out.cross(along));
            fit(asset, &samples, Bunch { organs: organs.to_vec(), wood: Vec::new() }, Some(frame))
        });
        place(asset, groups.collect(), level, CARDS_PER_ROW[level], true, &mut plan);
    }
    plan
}

/// Some points of each prototype.
fn sample(asset: &GeneratedAsset) -> Vec<Vec<Vec3>> {
    asset
        .prototypes
        .iter()
        .map(|p| {
            let m = [&p.foliage, &p.wood, &p.accent].into_iter().find(|m| !m.is_empty()).unwrap_or(&p.wood);
            m.positions.iter().step_by((m.positions.len() / 48).max(1)).copied().collect()
        })
        .collect()
}

/// Group the twigs of every level whose budget cannot hold two cards for each of them.
/// `cards[l]` is how many cards level `l` can draw.
pub fn plan(asset: &GeneratedAsset, cards: [usize; 4]) -> Plan {
    let org = &asset.graph.organs;
    let mut plan = Plan::default();
    // Fronds and blades follow their own stems, and a carpet has to stay whole.
    let stems = asset.graph.limbs.is_none() && asset.prototypes.iter().any(|p| p.stem.is_some());
    let branched = asset.graph.branches.len() > 1;
    if !branched && (stems || asset.graph.patch.is_some()) {
        return plan;
    }
    let cut = if branched { cut } else { cut_in_place };
    let samples = sample(asset);
    for (level, &avail) in cards.iter().enumerate() {
        if org.len() * 2 <= avail {
            continue;
        }
        let count = (avail / 3).max(MIN_GROUPS);
        let mut size = org.len().div_ceil(count).max(2);
        // Two groups side by side may stray in opposite ways.
        let mut metres = 0.7 * crate::cards::stray(level, &asset.graph);
        let mut groups = cut(asset, size, level, metres);
        // Uneven branching leaves more groups than asked for. Too few cards are worse than cards that stray a little in the wind.
        while groups.len() * 3 > avail && metres < asset.graph.height() {
            if size < org.len() {
                size += (size / 5).max(1);
            } else {
                metres *= 1.5;
            }
            groups = cut(asset, size, level, metres);
        }
        let groups: Vec<Group> = groups.into_iter().filter_map(|g| fit(asset, &samples, g, None)).collect();
        place(asset, groups, level, CARDS_PER_GROUP[level], false, &mut plan);
    }
    plan
}

/// A card moves as one, with the middle of its twigs on the limb that carries most of them.
fn held(asset: &GeneratedAsset, organs: &[usize], level: usize) -> Address {
    let mut rows: BTreeMap<u32, (f32, f32, f32)> = BTreeMap::new();
    for p in organs.iter().map(|&i| asset.wind.organ(i)) {
        let (row, g) = asset.wind.holder(p.row, p.g, asset.graph.lod_sizes()[level]);
        let r = rows.entry(row).or_default();
        *r = (r.0 + 1.0, r.1 + g, r.2 + p.foot + 0.5 * p.gain);
    }
    let most = rows.iter().max_by(|a, b| a.1.0.total_cmp(&b.1.0));
    most.map_or(Address::STILL, |(row, (n, g, twig))| Address::new(*row, g / n, twig / n))
}

/// Bakes a few typical groups for a level and draws every group with the most similar one.
fn place(asset: &GeneratedAsset, groups: Vec<Group>, level: usize, cards: usize, sparse: bool, plan: &mut Plan) {
    let org = &asset.graph.organs;
    if groups.is_empty() {
        return;
    }
    {
        let shape: Vec<(Vec3, f32)> = groups.iter().map(|g| (Vec3::new(g.half.x.ln(), g.half.y.ln(), g.half.z.ln()), g.organs.len() as f32)).collect();
        let (centres, assign) = cluster(&shape, TEMPLATES.min(groups.len()));
        let mut typical: BTreeMap<usize, usize> = BTreeMap::new();
        for (i, &c) in assign.iter().enumerate() {
            let d = |k: usize| shape[k].0.distance_squared(centres[c]);
            typical.entry(c).and_modify(|best| if d(i) < d(*best) { *best = i }).or_insert(i);
        }
        let first = plan.templates.len();
        let slot: BTreeMap<usize, usize> = typical.keys().enumerate().map(|(k, c)| (*c, k)).collect();
        for g in typical.values().map(|&i| &groups[i]) {
            let back = Mat4::from_mat3(g.frame.transpose()) * Mat4::from_translation(-g.center);
            plan.templates.push(Template {
                parts: g.organs.iter().map(|&i| (org.proto_id[i].0 as usize, back * org.matrix(i))).collect(),
                wood: tubes(asset, &g.wood, back),
                level,
                cards,
                sparse,
            });
        }
        plan.levels[level] = groups
            .iter()
            .zip(&assign)
            .map(|(g, c)| {
                let stretch = g.half / groups[typical[c]].half;
                Placed {
                    template: first + slot[c],
                    xf: Mat4::from_translation(g.center) * Mat4::from_mat3(g.frame) * Mat4::from_scale(stretch),
                    tint: g.organs.iter().map(|&i| instance_tint(org.seasonal_tint[i])).sum::<Vec3>() / g.organs.len() as f32,
                    lead: g.organs[0],
                    held: held(asset, &g.organs, level),
                }
            })
            .collect();
    }
}
fn add_micro_tube(m: &mut MeshData, pts: &[Vec3], r0: f32, r1: f32, color: Vec3, sides: usize) {
    if pts.len() < 2 {
        return;
    }
    let sides = if r0 < 0.01 { sides.min(3) } else { sides }.max(3);
    let frames = crate::bark_mesh::compute_rmf_frames(pts, Vec3::Z);
    let base = m.positions.len();
    let stride = sides + 1;
    let r_avg = ((r0 + r1) * 0.5).max(0.002);
    let v_scale = 1.0 / (std::f32::consts::TAU * r_avg).max(0.42);
    let mut acc_len = 0.0f32;
    for (ri, &p) in pts.iter().enumerate() {
        if ri > 0 {
            acc_len += (p - pts[ri - 1]).length();
        }
        let t = ri as f32 / (pts.len() - 1).max(1) as f32;
        let r = r0 + (r1 - r0) * t;
        let (_tan, rv, sv) = frames[ri];
        let v_uv = acc_len * v_scale;
        for si in 0..=sides {
            let a = (si as f32 / sides as f32) * std::f32::consts::TAU;
            let n = (rv * a.cos() + sv * a.sin()).normalize_or(Vec3::X);
            m.positions.push(p + n * r);
            m.normals.push(n);
            m.uvs.push(glam::Vec2::new(si as f32 / sides as f32, v_uv));
            m.colors.push(color);
            m.wind_weights.push(0.55 + 0.45 * t);
            m.mat_ids.push(0);
        }
    }
    for ri in 0..(pts.len() - 1) {
        for si in 0..sides {
            let a = (base + ri * stride + si) as u32;
            let b = a + 1;
            let c = a + stride as u32;
            let d = c + 1;
            m.indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    // Watertight base & tip center-pole caps (0 open edges on Twig_XX/Wood!)
    let b_center = m.positions.len() as u32;
    let b_n = -frames[0].0;
    m.positions.push(pts[0]);
    m.normals.push(b_n);
    m.uvs.push(glam::Vec2::new(0.5, 0.0));
    m.colors.push(color * 0.8);
    m.wind_weights.push(0.55);
    m.mat_ids.push(0);
    for si in 0..sides {
        let a = (base + si) as u32;
        let b = (base + si + 1) as u32;
        m.indices.extend_from_slice(&[b_center, b, a]);
    }
    let last_ri = pts.len() - 1;
    let t_center = m.positions.len() as u32;
    let t_n = frames[last_ri].0;
    m.positions.push(pts[last_ri]);
    m.normals.push(t_n);
    m.uvs.push(glam::Vec2::new(0.5, 1.0));
    m.colors.push(color * 0.85);
    m.wind_weights.push(1.0);
    m.mat_ids.push(0);
    let top_ring = base + last_ri * stride;
    for si in 0..sides {
        let a = (top_ring + si) as u32;
        let b = (top_ring + si + 1) as u32;
        m.indices.extend_from_slice(&[t_center, a, b]);
    }
}

