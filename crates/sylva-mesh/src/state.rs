//! What a game needs beside the living plant: a dead one, a stump with the felled rest of its tree, and one under snow.
//!
//! Bark is finished after it is drawn, on the plant as it grew. The distance levels draw it anew and finish it the same way.

use crate::bark_mesh::build_proxy_mesh;
use glam::{IVec3, Quat, Vec2, Vec3};
use sylva_core::quick::HashMap;
use std::sync::Arc;
use sylva_core::wind::{Address, WindTable};
use sylva_core::{BoneId, BranchId, BranchRole, BranchTable, GeneratedAsset, GrowthSolver, MeshData, PlantGraph, PlantState, PrototypeMesh, SawCut, SkeletonRig, SpeciesRecipe, Standing};

const SNOW: Vec3 = Vec3::new(0.80, 0.84, 0.90);
const STRAW: Vec3 = Vec3::new(0.36, 0.26, 0.13);

/// The recipe a builder gets in place of `r`, where the state is known to it as a season.
pub(crate) fn recipe(r: &SpeciesRecipe) -> Option<SpeciesRecipe> {
    (r.state == PlantState::Dead && !is_woody(r)).then(|| {
        let mut r = r.clone();
        // The leaf texture is painted in these colours. A tint alone cannot turn deep green into straw.
        let f = &mut r.foliage;
        let brown = (STRAW * (light(Vec3::from_array(f.summer_color)) / 0.1).clamp(0.6, 1.2)).to_array();
        (f.spring_color, f.summer_color, f.autumn_color) = (brown, brown, brown);
        r
    })
}

fn is_woody(r: &SpeciesRecipe) -> bool {
    r.is_tree() || matches!(r.solver, GrowthSolver::Shrub | GrowthSolver::Vine)
}

/// Takes the leaves, flowers and fruit off a dead tree or shrub, and some of its twigs.
pub(crate) fn strip(graph: &mut PlantGraph, prototypes: &mut Vec<PrototypeMesh>, r: &SpeciesRecipe) {
    const LOST: f32 = 0.35;
    if r.state != PlantState::Dead || !is_woody(r) {
        return;
    }
    for p in prototypes.iter_mut() {
        (p.foliage, p.accent) = Default::default();
    }
    let organs = &mut graph.organs;
    let share = |i: usize| (organs.lineage[i].0.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f32 / (1u64 << 24) as f32;
    let limb = |i: usize| graph.limbs.as_ref().is_some_and(|l| l.organs[i].2 != sylva_core::Hold::Twig);
    let keep: Vec<usize> = (0..organs.len()).filter(|&i| !prototypes[organs.proto_id[i].0 as usize].wood.is_empty() && (limb(i) || share(i) > LOST)).collect();
    organs.keep(&keep);
    if let Some(l) = &mut graph.limbs {
        l.organs = keep.iter().map(|&i| l.organs[i]).collect();
    }
    let mut place = 0u16;
    let new: Vec<u16> = prototypes.iter().map(|p| (place, place += !p.wood.is_empty() as u16).0).collect();
    graph.organs.proto_id.iter_mut().for_each(|id| id.0 = new[id.0 as usize]);
    if graph.prototypes.len() == prototypes.len() {
        let mut i = 0;
        graph.prototypes.retain(|_| (!prototypes[i].wood.is_empty(), i += 1).0);
        graph.prototypes.iter_mut().zip(0..).for_each(|(p, i)| p.id.0 = i);
    }
    prototypes.retain(|p| !p.wood.is_empty());
}

/// Puts a finished plant into its recipe's state.
pub(crate) fn apply(asset: &mut GeneratedAsset, r: &SpeciesRecipe) {
    match r.state {
        PlantState::Living => {}
        PlantState::Dead => {
            if is_woody(r) {
                asset.skeleton_mesh = asset.skeleton_mesh.split_by_material(0);
                asset.skeleton_mesh = bark(std::mem::take(&mut asset.skeleton_mesh), &asset.graph, r, true);
                for p in &mut asset.prototypes {
                    bleach(&mut p.wood, r);
                }
            } else {
                dry(asset, r);
            }
        }
        PlantState::Stump | PlantState::Felled => cut(asset, r),
        PlantState::Snowy => {
            asset.skeleton_mesh = bark(std::mem::take(&mut asset.skeleton_mesh), &asset.graph, r, true);
            let organs = &asset.graph.organs;
            let mut up = vec![Vec3::ZERO; asset.prototypes.len()];
            for i in 0..organs.len() {
                up[organs.proto_id[i].0 as usize] += organs.orientation[i].inverse() * Vec3::Y;
            }
            for (p, up) in asset.prototypes.iter_mut().zip(up) {
                let snow = drape(p, up.normalize_or(Vec3::Y));
                p.accent.append(&snow);
            }
        }
    }
}

/// Finishes bark that was drawn on the plant as it grew: `graph.standing` where there is one. `fine`: for the full plant.
pub(crate) fn bark(mut m: MeshData, graph: &PlantGraph, r: &SpeciesRecipe, fine: bool) -> MeshData {
    match r.state {
        PlantState::Living => {}
        PlantState::Dead => bleach(&mut m, r),
        PlantState::Stump | PlantState::Felled => {
            if let Some(s) = &graph.standing {
                m = saw(&m, s, r, fine);
            }
        }
        PlantState::Snowy => {
            let snow = cover(&m, 0.03f32.min(0.03 * graph.height()));
            m.append(&snow);
        }
    }
    m
}

fn light(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// Bark that has stood in sun and rain for years.
fn bleach(m: &mut MeshData, r: &SpeciesRecipe) {
    const GREY: Vec3 = Vec3::new(0.33, 0.305, 0.275);
    let base = light(Vec3::from_array(r.bark.base_color)).max(0.01);
    let grey = GREY * (0.6 + 0.4 * base / light(GREY)).min(1.6);
    for (c, mat) in m.colors.iter_mut().zip(&m.mat_ids) {
        if *mat == 0 {
            *c = c.lerp(grey * (light(*c) / base).clamp(0.4, 1.6), 0.8);
        }
    }
}

/// Turns a soft plant brown.
fn dry(asset: &mut GeneratedAsset, r: &SpeciesRecipe) {
    let has_bark = r.solver == GrowthSolver::Palm;
    let tints = [asset.bark_tint, asset.leaf_tint];
    let brown = |m: &mut MeshData| {
        for (c, mat) in m.colors.iter_mut().zip(&m.mat_ids) {
            let base = tints.get(*mat as usize).map_or(0.4, |t| light(*t).max(0.02));
            let tone = (light(*c) / base).clamp(0.35, 1.5);
            *c = c.lerp(STRAW * tone, if *mat == 2 { 0.7 } else { 0.88 });
        }
    };
    if has_bark { bleach(&mut asset.skeleton_mesh, r) } else { brown(&mut asset.skeleton_mesh) }
    for p in &mut asset.prototypes {
        [&mut p.wood, &mut p.foliage, &mut p.accent].into_iter().for_each(brown);
    }
    asset.leaf_sss_tint = STRAW * 0.6;
}

/// Everything a mesh stores for one point.
#[derive(Clone, Copy)]
struct Point {
    at: Vec3,
    normal: Vec3,
    uv: Vec2,
    color: Vec3,
    sway: f32,
    wind: Address,
    mat: u8,
    bones: [u16; 2],
    weight: f32,
}

impl Point {
    fn of(m: &MeshData, i: usize) -> Self {
        Self {
            at: m.positions[i],
            normal: m.normals[i],
            uv: m.uvs[i],
            color: m.colors[i],
            sway: m.wind_weights[i],
            wind: m.wind.get(i).copied().unwrap_or(Address::STILL),
            mat: m.mat_ids[i],
            bones: [m.bone_ids.get(i).copied().unwrap_or(0), m.bone_ids2.get(i).copied().unwrap_or(0)],
            weight: m.bone_weights2.get(i).copied().unwrap_or(1.0),
        }
    }

    /// `like`: the mesh that says which of the optional values are kept.
    fn push(self, m: &mut MeshData, like: &MeshData) -> u32 {
        m.positions.push(self.at);
        m.normals.push(self.normal);
        m.uvs.push(self.uv);
        m.colors.push(self.color);
        m.wind_weights.push(self.sway);
        m.mat_ids.push(self.mat);
        if !like.wind.is_empty() {
            m.wind.push(self.wind);
        }
        if !like.bone_ids.is_empty() {
            m.bone_ids.push(self.bones[0]);
        }
        if !like.bone_ids2.is_empty() {
            m.bone_ids2.push(self.bones[1]);
            m.bone_weights2.push(self.weight);
        }
        m.positions.len() as u32 - 1
    }
}

/// Saws the trunk through and keeps one part.
fn cut(asset: &mut GeneratedAsset, r: &SpeciesRecipe) {
    let trunk = BranchId(0);
    let grown = &asset.graph;
    let (pts, radii) = (grown.branches.points(trunk), grown.branches.radii(trunk));
    if pts.len() < 2 {
        return;
    }
    // Stilt roots carry some trunks above the ground.
    let foot = pts[0].y.max(0.0);
    let girth = radii[radii.len() / 8];
    let height = foot + (0.2 + 0.6 * girth).clamp(0.2, 0.9).min(0.2 * grown.height());
    let k = pts.windows(2).position(|w| w[1].y >= height).unwrap_or(0);
    let f = ((height - pts[k].y) / (pts[k + 1].y - pts[k].y).max(1e-4)).clamp(0.0, 1.0);
    let at = pts[k].lerp(pts[k + 1], f);
    // Nobody saws quite level.
    let lean = Quat::from_rotation_y((asset.seed % 628) as f32 * 0.01) * Vec3::X * 0.045;
    let mut saw_cut = SawCut { at, normal: (Vec3::Y + lean).normalize(), laid: None };
    if r.state == PlantState::Felled {
        saw_cut.laid = Some(lay(&asset.skeleton_mesh, grown, &saw_cut, girth));
    }
    let upright = asset.graph.clone();
    let g = &mut asset.graph;
    let above = |p: Vec3| (p - at).dot(saw_cut.normal) > 0.0;
    let hosts: Vec<bool> = g.organs.host_branch.iter().zip(&g.organs.position).map(|(b, p)| {
        above(*p) || upright.branches.point_range.get(b.0 as usize).is_some_and(|r| !r.is_empty() && above(upright.branches.pos[r.start as usize]))
    }).collect();
    g.branches = trim(&g.branches, &saw_cut);
    let mut keep = Vec::new();
    // The point of each placed part that is farthest from its foot.
    let tips: Vec<Vec3> = asset.prototypes.iter().map(|p| {
        [&p.wood, &p.foliage, &p.accent].into_iter().flat_map(|m| &m.positions).copied().fold(Vec3::ZERO, |a, b| if b.length_squared() > a.length_squared() { b } else { a })
    }).collect();
    if let Some((turn, to)) = saw_cut.laid {
        #[allow(clippy::needless_range_loop)] // several lists share the index
        for i in 0..g.organs.len() {
            let p = turn * (g.organs.position[i] - at) + to;
            let way = turn * g.organs.orientation[i];
            // What would reach into the ground, such as the frond of a palm, lies on it.
            let tip = way * (tips.get(g.organs.proto_id[i].0 as usize).copied().unwrap_or(Vec3::ZERO) * g.organs.scale[i]);
            let reach = tip.length().max(1e-4);
            let up = ((0.03 - p.y) / reach).clamp(-1.0, 0.0);
            let raise = if tip.y / reach < up {
                let level = Vec3::new(tip.x, 0.0, tip.z).normalize_or(Vec3::X);
                Quat::from_rotation_arc(tip / reach, level * (1.0 - up * up).sqrt() + Vec3::Y * up)
            } else {
                Quat::IDENTITY
            };
            g.organs.position[i] = p;
            g.organs.orientation[i] = raise * way;
            if hosts[i] && p.y > 0.0 {
                keep.push(i);
            }
        }
    }
    if saw_cut.laid.is_none() {
        // What stands below the saw stays on or beside the stump.
        let root = |i: usize| upright.branches.role.get(g.organs.host_branch[i].0 as usize) == Some(&BranchRole::Root);
        keep.extend((0..g.organs.len()).filter(|&i| !above(g.organs.position[i]) && (!hosts[i] || root(i))));
    }
    g.organs.keep(&keep);
    g.organs.bone_id.fill(BoneId::INVALID);
    if let Some(l) = &mut g.limbs {
        l.branches = trim(&l.branches, &saw_cut);
        l.organs = keep.iter().map(|&i| l.organs[i]).collect();
    }
    if keep.is_empty() {
        g.prototypes.clear();
        asset.prototypes.clear();
    }
    g.skeleton = SkeletonRig::default();
    g.details.clear();
    g.standing = Some(Arc::new(Standing { graph: upright, cut: saw_cut }));
    asset.wind = WindTable::default();
    for m in asset.prototypes.iter_mut().flat_map(|p| [&mut p.wood, &mut p.foliage, &mut p.accent]) {
        m.wind.fill(Address::STILL);
    }
    let whole = std::mem::take(&mut asset.skeleton_mesh);
    asset.skeleton_mesh = bark(whole, &asset.graph, r, true);
    // The rig is gone.
    let m = &mut asset.skeleton_mesh;
    m.wind = vec![Address::STILL; m.positions.len()];
    (m.bone_ids, m.bone_ids2, m.bone_weights2) = Default::default();
    asset.graph.recompute_bounds();
    let (lo, hi) = asset.drawn_bounds();
    (asset.graph.bounds_min, asset.graph.bounds_max) = (lo, hi);
    asset.graph.unpruned_height = asset.graph.height();
    asset.proxy_mesh = build_proxy_mesh(&asset.graph, r);
    asset.debris_mesh = MeshData::default();
}

/// How the felled part lies: along +X beside its stump, on its butt and on the limbs under it.
fn lay(body: &MeshData, g: &PlantGraph, cut: &SawCut, girth: f32) -> (Quat, Vec3) {
    let trunk = BranchId(0);
    let axis = (g.branches.sample(trunk, 0.7).0 - cut.at).normalize_or(Vec3::Y);
    let from_axis = |p: Vec3| (p - cut.at).reject_from(axis).length();
    let mut spread: Vec<f32> = g.organs.position.iter().map(|p| from_axis(*p)).collect();
    spread.sort_by(f32::total_cmp);
    let wide = spread.get(spread.len() * 6 / 10).copied().unwrap_or(0.0);
    let along = g.organs.position.iter().map(|p| (*p - cut.at).dot(axis)).sum::<f32>() / g.organs.len().max(1) as f32;
    // Its lower limbs bend and break until they carry it.
    let lift = (0.35 * wide / along.max(0.5)).min(0.17);
    let to = Vec3::new((1.0 - lift * lift).sqrt(), lift, 0.0);
    let (pts, radii) = (g.branches.points(trunk), g.branches.radii(trunk));
    let stem: Vec<(Vec3, f32)> = pts.iter().zip(radii).take(pts.len() * 9 / 10).filter(|(p, _)| (**p - cut.at).dot(cut.normal) > 0.0).map(|(p, r)| (*p - cut.at, *r)).collect();
    let low = |turn: Quat| stem.iter().map(|(p, r)| (turn * *p).y - r).fold(f32::INFINITY, f32::min);
    // A crooked trunk rolls until its butt comes to the ground.
    let level = Quat::from_rotation_arc(axis, to);
    let turn = (0..24).map(|k| Quat::from_axis_angle(to, k as f32 * std::f32::consts::TAU / 24.0) * level).max_by(|a, b| low(*a).total_cmp(&low(*b))).unwrap_or(level);
    let near = |s: f32, limit: f32| move |p: &&Vec3| { let d = (**p - cut.at).dot(cut.normal); (0.0..s).contains(&d) && from_axis(**p) < limit };
    let limit = 6.0 * girth + 0.1;
    let stump = body.positions.iter().filter(near(0.08, limit)).map(|p| from_axis(*p)).fold(girth, f32::max);
    let butt = body.positions.iter().filter(near(1.0, limit)).map(|p| (turn * (*p - cut.at)).y).fold(-girth, f32::min);
    let lowest = low(turn).min(butt);
    (turn, Vec3::new(stump + 0.25, -lowest - 0.02, 0.0))
}

/// Which branches go with the felled part from end to end: those that leave the trunk above the cut, though their tips may hang below it.
fn upper(b: &BranchTable, cut: &SawCut) -> Vec<bool> {
    let mut out = vec![false; b.len()];
    for i in 1..b.len() {
        let foot = b.points(BranchId(i as u32)).first();
        out[i] = b.role[i] != BranchRole::Root
            && (b.parent[i].is_some_and(|p| out[p.0 as usize]) || foot.is_some_and(|p| (*p - cut.at).dot(cut.normal) > 0.0));
    }
    out
}

/// The branches of one side of the cut. The others are marked as severed.
fn trim(b: &BranchTable, cut: &SawCut) -> BranchTable {
    let mut out = b.clone();
    (out.pos, out.radius, out.up_hint, out.arc_len) = Default::default();
    let side = |p: Vec3| (p - cut.at).dot(cut.normal) * if cut.laid.is_some() { 1.0 } else { -1.0 };
    let place = |p: Vec3| cut.laid.map_or(p, |(q, t)| q * (p - cut.at) + t);
    // Where the points of each branch went: how many were cut off its foot, and how many are left.
    let mut left: Vec<(f32, usize)> = vec![(0.0, 0); b.len()];
    let upper = upper(b, cut);
    for i in 0..b.len() {
        let side = |p: Vec3| if upper[i] { if cut.laid.is_some() { 1.0 } else { -1.0 } } else { side(p) };
        let id = BranchId(i as u32);
        let (pts, radii, ups) = (b.points(id), b.radii(id), b.up_hints(id));
        let start = out.pos.len() as u32;
        let mut add = |p: Vec3, r: f32, up: Vec3| {
            let arc = if out.pos.len() as u32 > start { out.arc_len[out.pos.len() - 1] + out.pos[out.pos.len() - 1].distance(place(p)) } else { 0.0 };
            out.pos.push(place(p));
            out.radius.push(r);
            out.up_hint.push(cut.laid.map_or(up, |(q, _)| q * up));
            out.arc_len.push(arc);
        };
        let gone = b.severed[i] || (cut.laid.is_some() && b.role[i] == BranchRole::Root);
        let mut foot = 0.0;
        for k in 0..if gone { 0 } else { pts.len() } {
            let here = side(pts[k]);
            if k > 0 && (here > 0.0) != (side(pts[k - 1]) > 0.0) {
                let f = side(pts[k - 1]) / (side(pts[k - 1]) - here);
                if here > 0.0 {
                    foot = (k - 1) as f32 + f;
                }
                add(pts[k - 1].lerp(pts[k], f), radii[k - 1] + (radii[k] - radii[k - 1]) * f, ups[k]);
                // A branch that goes on across the cut and back is another piece.
                if here <= 0.0 {
                    break;
                }
            }
            if here > 0.0 {
                add(pts[k], radii[k], ups[k]);
            }
        }
        let n = out.pos.len() as u32 - start;
        out.point_range[i] = start..out.pos.len() as u32;
        out.severed[i] = n < 2;
        left[i] = (foot, n as usize);
        if let Some(p) = b.parent[i] {
            let (foot, n) = left[p.0 as usize];
            let k = b.parent_t[i] * (b.points(p).len().max(2) - 1) as f32;
            out.parent_t[i] = ((k - foot.floor()) / (n.max(2) - 1) as f32).clamp(0.0, 1.0);
        }
    }
    out
}

/// One side of a cut mesh, with the face the saw leaves.
fn saw(m: &MeshData, Standing { graph, cut }: &Standing, r: &SpeciesRecipe, fine: bool) -> MeshData {
    let out_of = if cut.laid.is_some() { -cut.normal } else { cut.normal };
    // Limbs from higher up that hang below the cut go with the rest of their tree.
    let b = &graph.branches;
    let lower = |p: Vec3| (p - cut.at).dot(cut.normal) < 0.05;
    let hanging: Vec<(Vec3, Vec3, f32)> = upper(b, cut).iter().enumerate().filter(|(_, u)| **u).flat_map(|(i, _)| {
        let id = BranchId(i as u32);
        b.points(id).windows(2).zip(b.radii(id)).map(|(w, r)| (w[0], w[1], 1.5 * r + 0.02))
    }).filter(|(p, q, _)| lower(*p) || lower(*q)).collect();
    let hangs = |p: Vec3| hanging.iter().any(|(a, b, r)| {
        let f = ((p - *a).dot(*b - *a) / a.distance_squared(*b).max(1e-9)).clamp(0.0, 1.0);
        p.distance_squared(a.lerp(*b, f)) < r * r
    });
    let inside: Vec<f32> = m.positions.iter().map(|p| {
        let above = (*p - cut.at).dot(cut.normal);
        let above = if above < 0.0 && hangs(*p) { 1.0 } else { above };
        let d = if cut.laid.is_some() { above } else { -above };
        if d.abs() < 1e-6 { 1e-6 } else { d }
    }).collect();
    let mut out = MeshData::default();
    let mut kept = vec![u32::MAX; m.positions.len()];
    let mut split: HashMap<(u32, u32), u32> = HashMap::default();
    let mut edges: Vec<[Vec3; 2]> = Vec::new();
    for t in m.indices.as_chunks::<3>().0 {
        let within = t.map(|i| inside[i as usize] > 0.0);
        if within == [false; 3] {
            continue;
        }
        let mut keep = |out: &mut MeshData, i: u32| {
            let k = &mut kept[i as usize];
            if *k == u32::MAX {
                *k = Point::of(m, i as usize).push(out, m);
            }
            *k
        };
        if within == [true; 3] {
            let t = t.map(|i| keep(&mut out, i));
            out.indices.extend(t);
            continue;
        }
        let mut between = |out: &mut MeshData, a: u32, b: u32| {
            let (a, b) = (a.min(b), a.max(b));
            *split.entry((a, b)).or_insert_with(|| {
                let f = inside[a as usize] / (inside[a as usize] - inside[b as usize]);
                let [p, q] = [a, b].map(|i| Point::of(m, i as usize));
                let near = if f < 0.5 { p } else { q };
                let mid = Point { at: p.at.lerp(q.at, f), normal: p.normal.lerp(q.normal, f).normalize_or(p.normal), uv: p.uv.lerp(q.uv, f), color: p.color.lerp(q.color, f), ..near };
                mid.push(out, m)
            })
        };
        // Turned so that the corner that is alone on its side comes first.
        let lone = (0..3).find(|&k| within[k] != within[(k + 1) % 3] && within[k] != within[(k + 2) % 3]).unwrap();
        let [a, b, c] = [t[lone], t[(lone + 1) % 3], t[(lone + 2) % 3]];
        let (ab, ca) = (between(&mut out, a, b), between(&mut out, c, a));
        let [p, q] = [ab, ca].map(|i| out.positions[i as usize]);
        if within[lone] {
            let a = keep(&mut out, a);
            out.indices.extend([a, ab, ca]);
            edges.push([q, p]);
        } else {
            let (b, c) = (keep(&mut out, b), keep(&mut out, c));
            out.indices.extend([ab, b, c, ab, c, ca]);
            edges.push([p, q]);
        }
    }
    for outline in outlines(&edges, out_of) {
        face(&mut out, m, &outline, out_of, r, fine);
    }
    if let Some((turn, to)) = cut.laid {
        for (p, n) in out.positions.iter_mut().zip(&mut out.normals) {
            (*p, *n) = (turn * (*p - cut.at) + to, turn * *n);
        }
        // What the ground hides.
        const DEEP: f32 = -0.05;
        let shown: Vec<u32> = out.indices.as_chunks::<3>().0.iter().filter(|t| t.iter().any(|i| out.positions[*i as usize].y > DEEP)).flatten().copied().collect();
        out.indices = shown;
        let mut parts = MeshData::default();
        let mut place = vec![u32::MAX; out.positions.len()];
        for i in &out.indices {
            let k = &mut place[*i as usize];
            if *k == u32::MAX {
                *k = Point::of(&out, *i as usize).push(&mut parts, m);
            }
            parts.indices.push(*k);
        }
        out = parts;
    }
    out
}

/// Joins cut edges into outlines that run left-handed round what they enclose, seen from the tip of `out_of`. One within another,
/// such as the foot of a limb inside its trunk, is left out.
fn outlines(edges: &[[Vec3; 2]], out_of: Vec3) -> Vec<Vec<Vec3>> {
    let key = |p: Vec3| -> IVec3 { (p * 5e3).round().as_ivec3() };
    let mut next: HashMap<IVec3, Vec<usize>> = HashMap::default();
    for (i, e) in edges.iter().enumerate() {
        if key(e[0]) != key(e[1]) {
            next.entry(key(e[0])).or_default().push(i);
        }
    }
    let mut used = vec![false; edges.len()];
    let mut found: Vec<(f32, Vec<Vec3>)> = Vec::new();
    for first in 0..edges.len() {
        let (mut line, mut at) = (Vec::new(), first);
        while !std::mem::replace(&mut used[at], true) {
            line.push(edges[at][0]);
            let Some(i) = next.get(&key(edges[at][1])).and_then(|l| l.iter().copied().find(|i| !used[*i])) else { break };
            at = i;
        }
        let area = (1..line.len().max(1) - 1 + (line.is_empty() as usize)).map(|i| (line[i] - line[0]).cross(line[i + 1] - line[0]).dot(out_of) * 0.5).sum::<f32>();
        if line.len() > 2 && area > 2e-5 {
            found.push((area, line));
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut kept: Vec<Vec<Vec3>> = Vec::new();
    for (_, line) in found {
        let middle = line.iter().sum::<Vec3>() / line.len() as f32;
        if !kept.iter().any(|k| reach(k, middle, line[0] - middle, out_of, true).is_some()) {
            kept.push(line);
        }
    }
    kept
}

/// How far the outline lies from `from` in the direction `way`, nearest crossing first. With `around` only if `from` is inside.
fn reach(line: &[Vec3], from: Vec3, way: Vec3, out_of: Vec3, around: bool) -> Option<f32> {
    let u = way.reject_from(out_of).normalize_or(out_of.any_orthonormal_vector());
    let v = out_of.cross(u);
    let flat = |p: Vec3| Vec2::new((p - from).dot(u), (p - from).dot(v));
    let (mut best, mut crossings) = (f32::INFINITY, 0);
    for i in 0..line.len() {
        let (a, b) = (flat(line[i]), flat(line[(i + 1) % line.len()]));
        if (a.y > 0.0) != (b.y > 0.0) {
            let x = a.x + (b.x - a.x) * a.y / (a.y - b.y);
            if x > 0.0 {
                crossings += 1;
                best = best.min(x);
            }
        }
    }
    (best.is_finite() && (!around || crossings % 2 == 1)).then_some(best)
}

/// The sawn face within `line`: bark, young wood, heartwood and a ring for each few years.
fn face(m: &mut MeshData, like: &MeshData, line: &[Vec3], out_of: Vec3, r: &SpeciesRecipe, fine: bool) {
    // Palms are bundles of fibres and have no rings.
    let rings = r.solver != GrowthSolver::Palm;
    let sides: usize = if fine { 72 } else { 12 };
    // By area, so that a side with many points does not pull the middle to itself.
    let (mut middle, mut area) = (Vec3::ZERO, 0.0);
    for i in 1..line.len() - 1 {
        let a = (line[i] - line[0]).cross(line[i + 1] - line[0]).dot(out_of);
        (middle, area) = (middle + (line[0] + line[i] + line[i + 1]) / 3.0 * a, area + a);
    }
    let middle = middle / area;
    let u = (line[0] - middle).reject_from(out_of).normalize_or(out_of.any_orthonormal_vector());
    let v = out_of.cross(u);
    let way = |k: usize| Quat::from_axis_angle(out_of, std::f32::consts::TAU * k as f32 / sides as f32) * u;
    let mean = (area * 0.5 / std::f32::consts::PI).sqrt();
    let edge: Vec<f32> = (0..sides).map(|k| reach(line, middle, way(k), out_of, false).unwrap_or(mean)).collect();
    // Bark is furrowed, the wood under it is not.
    let edge: Vec<f32> = (0..sides).map(|k| {
        let near = [sides - 2, sides - 1, 0, 1, 2].map(|d| edge[(k + d) % sides]);
        (near.iter().sum::<f32>() / 5.0).min(near[2])
    }).collect();
    let round = edge.iter().fold(f32::INFINITY, |a, b| a.min(*b));
    let bark = (0.06 * mean + 0.002).min(0.03).min(0.4 * round);
    let radius = |k: usize, f: f32| f * (round + (edge[k] - round) * f * f - bark);
    let mut push = |p: Vec3, color: Vec3| {
        let uv = Vec2::new((p - middle).dot(u), (p - middle).dot(v)) * 1.5 + 0.5;
        Point { at: p, normal: out_of, uv, color, sway: 0.0, wind: Address::STILL, mat: 2, bones: [0; 2], weight: 1.0 }.push(m, like)
    };
    let rind = Vec3::from_array(r.bark.crevice_color) * 0.8;
    let [wood, heart] = [r.bark.wood_color, r.bark.heart_color].map(Vec3::from_array);
    let noise = |k: usize, salt: f32| (((k as f32 + 1.0) * 12.9898 + salt * 78.233).sin() * 43_758.547).fract();
    let tone = |f: f32, k: usize| {
        let old = ((0.72 - f) / 0.08).clamp(0.0, 1.0);
        let c = wood.lerp(heart, if rings { old } else { 0.0 });
        c * if rings { 1.0 + 0.05 * noise(k, 3.0) } else { 0.8 + 0.35 * noise(k * 31 + (f * 97.0) as usize, 1.0).abs() }
    };
    let mut loops: Vec<Vec<u32>> = vec![(0..sides).map(|k| push(middle + way(k) * radius(k, 1.0), rind)).collect()];
    let mut add = |f: f32, shade: f32| loops.push((0..sides).map(|k| push(middle + way(k) * radius(k, f), tone(f, k) * shade)).collect());
    let count = if fine { (mean / 0.004).clamp(6.0, 36.0) as usize } else { 3 };
    let mut f = 1.0;
    for i in 0..count {
        let width = (1.0 + 0.45 * noise(i, 7.0)) / count as f32;
        let inner = (f - width).max(0.02);
        // Dark late wood on the outside of each ring, then lighter towards the middle.
        add(f, if rings { 0.62 } else { 1.0 });
        if fine {
            add(f - (f - inner) * 0.3, 0.92);
        }
        add(inner, 1.06);
        f = inner;
        if f <= 0.021 {
            break;
        }
    }
    let pith = push(middle, heart * 0.7);
    let rim: Vec<u32> = line.iter().map(|p| push(*p, rind)).collect();
    for w in loops.windows(2) {
        for k in 0..sides {
            let n = (k + 1) % sides;
            m.indices.extend([w[0][k], w[0][n], w[1][n], w[0][k], w[1][n], w[1][k]]);
        }
    }
    let last = &loops[loops.len() - 1];
    for k in 0..sides {
        m.indices.extend([pith, last[k], last[(k + 1) % sides]]);
    }
    // The rim has its own number of points. Both loops start in the direction of `u`.
    let turn = |p: Vec3| { let a = (p - middle).dot(v).atan2((p - middle).dot(u)); if a < -1e-4 { a + std::f32::consts::TAU } else { a } };
    let (n, mut i, mut k) = (rim.len(), 0, 0);
    let at = |i: usize| if i == n { std::f32::consts::TAU } else { turn(line[i]) };
    while i < n || k < sides {
        let inner = (k + 1) as f32 / sides as f32 * std::f32::consts::TAU;
        if k == sides || (i < n && at(i + 1) <= inner) {
            m.indices.extend([rim[i], rim[(i + 1) % n], loops[0][k % sides]]);
            i += 1;
        } else {
            m.indices.extend([loops[0][k], rim[i % n], loops[0][(k + 1) % sides]]);
            k += 1;
        }
    }
}

/// Snow on the parts of a body that face up: a second skin, `deep` above it at the most.
fn cover(m: &MeshData, deep: f32) -> MeshData {
    let mut out = MeshData::default();
    let lies: Vec<f32> = m.normals.iter().map(|n| ((n.y - 0.3) / 0.5).clamp(0.0, 1.0)).map(|x| x * x * (3.0 - 2.0 * x)).collect();
    let mut place = vec![u32::MAX; m.positions.len()];
    for t in m.indices.as_chunks::<3>().0 {
        if t.iter().all(|i| lies[*i as usize] == 0.0) || t.iter().any(|i| m.positions[*i as usize].y < 0.0) {
            continue;
        }
        for i in t.map(|i| i as usize) {
            if place[i] == u32::MAX {
                let p = Point::of(m, i);
                let at = p.at + Vec3::Y * deep * lies[i] - p.normal * 0.003 * (1.0 - lies[i]);
                place[i] = Point { at, color: SNOW, uv: Vec2::new(at.x, at.z) * 1.5, mat: 2, ..p }.push(&mut out, m);
            }
            out.indices.push(place[i]);
        }
    }
    out.recompute_normals();
    out
}

/// Snow on a placed part that turns `up` to the sky, on average: pads that lie on whatever is highest and bridge narrow gaps.
fn drape(p: &PrototypeMesh, up: Vec3) -> MeshData {
    let u = up.any_orthonormal_vector();
    let v = up.cross(u);
    let meshes = [&p.wood, &p.foliage, &p.accent];
    let flat = |q: Vec3| Vec3::new(q.dot(u), q.dot(v), q.dot(up));
    let (lo, hi) = meshes.iter().flat_map(|m| &m.positions).map(|q| flat(*q)).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), q| (l.min(q), h.max(q)));
    let wide = (hi - lo).truncate().max_element();
    if !wide.is_finite() || wide < 0.02 {
        return MeshData::default();
    }
    let cell = (wide / 56.0).clamp(0.004, 0.03);
    let (nx, ny) = (((hi.x - lo.x) / cell) as usize + 3, ((hi.y - lo.y) / cell) as usize + 3);
    let of = |q: Vec3| (((q.x - lo.x) / cell) as usize + 1) + (((q.y - lo.y) / cell) as usize + 1) * nx;
    // The highest point over each cell, and the vertex that carries it.
    let mut top: Vec<Option<(f32, usize, u32)>> = vec![None; nx * ny];
    for (mi, m) in meshes.iter().enumerate() {
        for t in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| flat(m.positions[i as usize]));
            let n = ((a.distance(b).max(b.distance(c)).max(c.distance(a))) / (0.6 * cell)).ceil().clamp(1.0, 64.0) as usize;
            for i in 0..=n {
                for j in 0..=n - i {
                    let (s, w) = (i as f32 / n as f32, j as f32 / n as f32);
                    let q = a + (b - a) * s + (c - a) * w;
                    let slot = &mut top[of(q)];
                    if slot.is_none_or(|(h, ..)| q.z > h) {
                        *slot = Some((q.z, mi, t[0]));
                    }
                }
            }
        }
    }
    let around = |i: usize| [i - 1, i + 1, i - nx, i + nx, i - nx - 1, i - nx + 1, i + nx - 1, i + nx + 1];
    let inner = |i: usize| !i.is_multiple_of(nx) && i % nx < nx - 1 && i / nx > 0 && i / nx < ny - 1;
    // Fill narrow gaps, then drop what is too narrow to hold snow.
    let filled: Vec<_> = (0..top.len()).map(|i| top[i].or_else(|| {
        let near: Vec<_> = if inner(i) { around(i).into_iter().filter_map(|k| top[k]).collect() } else { Vec::new() };
        (near.len() >= 4).then(|| (near.iter().map(|n| n.0).sum::<f32>() / near.len() as f32, near[0].1, near[0].2))
    })).collect();
    let joined = |a: Option<(f32, usize, u32)>, b: Option<(f32, usize, u32)>| a.zip(b).is_some_and(|(a, b)| (a.0 - b.0).abs() < 2.5 * cell);
    let holds: Vec<Option<(f32, usize, u32)>> = (0..top.len()).map(|i| filled[i].filter(|_| inner(i) && around(i).into_iter().filter(|k| joined(filled[i], filled[*k])).count() >= 3)).collect();
    let mut height: Vec<f32> = holds.iter().map(|h| h.map_or(0.0, |h| h.0)).collect();
    for _ in 0..3 {
        let old = height.clone();
        for i in (0..height.len()).filter(|&i| holds[i].is_some()) {
            let near: Vec<f32> = around(i).into_iter().filter(|k| joined(holds[i], holds[*k])).map(|k| old[k]).collect();
            height[i] = (old[i] + near.iter().sum::<f32>()) / (1 + near.len()) as f32;
        }
    }
    // Cells to the nearest edge.
    let mut depth = vec![0u8; height.len()];
    for d in 1..5u8 {
        let old = depth.clone();
        for i in (0..height.len()).filter(|&i| holds[i].is_some()) {
            if old[i] == d - 1 && around(i)[..4].iter().all(|k| joined(holds[i], holds[*k]) && old[*k] >= d - 1) {
                depth[i] = d;
            }
        }
    }
    let mut out = MeshData::default();
    let mut corners: HashMap<(usize, i32), u32> = HashMap::default();
    let like = meshes.into_iter().find(|m| !m.is_empty()).unwrap_or(meshes[1]);
    for i in (0..height.len()).filter(|&i| holds[i].is_some()) {
        let (x, y) = (i % nx, i / nx);
        let mut quad = [0u32; 4];
        for (q, [dx, dy]) in quad.iter_mut().zip([[0, 0], [1, 0], [1, 1], [0, 1]]) {
            let cells = [[x + dx - 1, y + dy - 1], [x + dx, y + dy - 1], [x + dx - 1, y + dy], [x + dx, y + dy]].map(|[a, b]| a + b * nx);
            let near: Vec<usize> = cells.into_iter().filter(|k| *k == i || joined(holds[i], holds[*k])).collect();
            let mean = near.iter().map(|k| height[*k]).sum::<f32>() / near.len() as f32;
            let thick = if near.len() < 4 { -0.35 * cell } else {
                let d = near.iter().map(|k| depth[*k] as f32).sum::<f32>() / 4.0;
                0.4 * cell + 0.022 * (1.0 - (-(d + 0.5) * cell / 0.02).exp())
            };
            let h = mean + thick;
            let id = (x + dx) + (y + dy) * (nx + 1);
            *q = *corners.entry((id, (h / cell).round() as i32)).or_insert_with(|| {
                let (_, mi, vertex) = holds[i].unwrap();
                let at = u * (lo.x + (x + dx - 1) as f32 * cell) + v * (lo.y + (y + dy - 1) as f32 * cell) + up * h;
                Point { at, normal: up, color: SNOW, uv: Vec2::new((x + dx) as f32, (y + dy) as f32) * cell * 1.5, mat: 2, ..Point::of(meshes[mi], vertex as usize) }.push(&mut out, like)
            });
        }
        out.indices.extend([quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]]);
    }
    // Snow does not flutter by itself, and moves with what carries it.
    out.recompute_normals();
    out
}
