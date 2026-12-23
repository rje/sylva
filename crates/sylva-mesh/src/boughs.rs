//! Whole-bough cards for the coarser LODs.
//!
//! A card per twig is right up close, but a big conifer carries nearly twenty thousand twigs. Dropping most of them and
//! inflating the rest loses the shape and piles up layers. Instead the branch hierarchy is cut into groups of
//! neighbouring twigs, a few typical groups are baked from the real twigs, and every group is drawn with the most similar
//! one, fitted to its own place, heading and proportions.

use crate::cards::{cluster, eigen_sym, instance_tint, outer};
use glam::{Mat3, Mat4, Vec3};
use std::collections::BTreeMap;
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
}

/// One group as drawn.
pub struct Placed {
    pub template: usize,
    pub xf: Mat4,
    pub tint: Vec3,
    /// The organ whose bones the group follows.
    pub lead: usize,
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

/// Cut the hierarchy into groups of about `size` organs that hang on the same wood.
fn cut(asset: &GeneratedAsset, size: usize) -> Vec<Bunch> {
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
    let mut groups = Vec::new();
    let mut stack = roots;
    while let Some(b) = stack.pop() {
        // What sits directly on this branch, and side branches too small to stand alone, in order along it.
        let mut along: Vec<(f32, Bunch)> = own[b].iter().map(|&i| (org.host_t[i], Bunch { organs: vec![i], wood: Vec::new() })).collect();
        for &k in &kids[b] {
            let below = all_below(k);
            if below.organs.len() * 5 > size * 7 {
                stack.push(k);
            } else if below.organs.len() * 2 > size {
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

/// The frame a group is matched in: x across, y along its length and outward, z out of its flat side and upward.
fn measure(asset: &GeneratedAsset, samples: &[Vec<Vec3>], bunch: Bunch) -> Option<Group> {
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
    let frame = Mat3::from_cols(y.cross(z), y, z);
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
        crate::prototypes::add_micro_tube(&mut m, &pts, at(0).2, at(steps - 1).2, asset.bark_tint, 5);
    }
    m
}

/// Group the twigs of every level whose budget cannot hold two cards for each of them.
/// `cards[l]` is how many cards level `l` can draw.
pub fn plan(asset: &GeneratedAsset, cards: [usize; 4]) -> Plan {
    let org = &asset.graph.organs;
    let mut plan = Plan::default();
    if asset.graph.branches.len() < 2 {
        return plan;
    }
    let samples: Vec<Vec<Vec3>> = asset
        .prototypes
        .iter()
        .map(|p| {
            let m = if p.foliage.is_empty() { &p.wood } else { &p.foliage };
            m.positions.iter().step_by((m.positions.len() / 48).max(1)).copied().collect()
        })
        .collect();
    for (level, &avail) in cards.iter().enumerate() {
        if org.len() * 2 <= avail {
            continue;
        }
        let count = (avail / 3).max(MIN_GROUPS);
        let mut size = org.len().div_ceil(count).max(2);
        let mut groups = cut(asset, size);
        // Uneven branching leaves more groups than asked for.
        while groups.len() * 3 > avail && size < org.len() {
            size += (size / 5).max(1);
            groups = cut(asset, size);
        }
        let groups: Vec<Group> = groups.into_iter().filter_map(|g| measure(asset, &samples, g)).collect();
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
            });
        }
        plan.levels[level] = groups
            .iter()
            .zip(&assign)
            .map(|(g, c)| {
                let fit = g.half / groups[typical[c]].half;
                Placed {
                    template: first + slot[c],
                    xf: Mat4::from_translation(g.center) * Mat4::from_mat3(g.frame) * Mat4::from_scale(fit),
                    tint: g.organs.iter().map(|&i| instance_tint(org.seasonal_tint[i])).sum::<Vec3>() / g.organs.len() as f32,
                    lead: g.organs[0],
                }
            })
            .collect();
    }
    plan
}
