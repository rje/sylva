//! Lines with a common bark, as the skeleton of a tree. The bark, the wind and the detail levels need to know what grows from what.

use super::*;
use rayon::prelude::*;
use sylva_core::{BoneId, BranchId, BranchRole, LineageId, ProtoId, PrototypeSpec};

pub(super) fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, out: &Thing) -> (PlantGraph, Vec<PrototypeMesh>) {
    let root = LineageId::root(seed);
    let mut graph = PlantGraph { species_id: recipe.id.clone(), species_seed: seed, ..Default::default() };
    let top = out.wood.iter().flat_map(|l| &l.at).map(|p| p.y).fold(0.05, f32::max);
    let mut known: HashMap<u64, BranchId> = HashMap::new();
    // Lines that `grow` has taken up: where on the grown ones their places are now.
    let ids: std::collections::HashSet<u64> = out.wood.iter().map(|l| l.id).collect();
    let mut was: HashMap<u64, Vec<(f32, u64, f32)>> = HashMap::new();
    for l in &out.wood {
        l.was.iter().for_each(|&(id, t, now)| was.entry(id).or_default().push((t, l.id, now)));
    }
    was.values_mut().for_each(|v| v.sort_by(|a, b| a.0.total_cmp(&b.0)));
    let now = |(id, t): (u64, f32)| {
        if ids.contains(&id) {
            return Some((id, t));
        }
        let v = was.get(&id)?;
        let k = v.partition_point(|p| p.0 < t).min(v.len() - 1);
        let (a, b) = (v[k.saturating_sub(1)], v[k]);
        let f = if a.1 == b.1 && b.0 > a.0 { ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 1.0 };
        Some((b.1, if a.1 == b.1 { a.2 + (b.2 - a.2) * f } else { b.2 }))
    };
    // What carries others comes first.
    let mut left: Vec<&Line> = out.wood.iter().collect();
    while !left.is_empty() {
        let before = left.len();
        let ids: std::collections::HashSet<u64> = left.iter().map(|l| l.id).collect();
        left.retain(|l| {
            if l.on.and_then(now).is_some_and(|(id, _)| id != l.id && ids.contains(&id)) {
                return true;
            }
            let on = l.on.and_then(now).and_then(|(id, t)| known.get(&id).map(|b| (*b, t)));
            let (on, off) = on.map_or((None, Vec3::ZERO), |(b, t)| {
                let (t, off) = on_curve(graph.branches.points(b), t);
                (Some((b, t)), off)
            });
            let order = on.map_or(0, |(b, _)| graph.branches.order[b.0 as usize].saturating_add(1));
            let end = l.at[l.at.len() - 1].y;
            let dead = l.called.as_deref() == Some("dead");
            let wall = l.called.as_deref() == Some("wall");
            let root_ = wall || l.called.as_deref() == Some("root");
            // What goes down into the ground is a root, unless it is called a limb: a leg or a stilt that carries the tree.
            let limb = l.called.as_deref() == Some("limb");
            let role = match order {
                _ if dead => BranchRole::Deadwood,
                0 => BranchRole::Trunk,
                _ if root_ || (!limb && end < 0.0 && l.at[0].y > end) => BranchRole::Root,
                1 => BranchRole::Bough,
                2 => BranchRole::Branch,
                _ => BranchRole::Twig,
            };
            let light = if role == BranchRole::Root { 0.2 } else { (end / top).clamp(0.0, 1.0) };
            let mut at = l.at.clone();
            at[0] += off;
            let id = graph.branches.push_branch(root.child(known.len() as u32, 0xB7), on.map(|o| o.0), on.map_or(0.0, |o| o.1), order, role, age, 1.0, light, &at, &l.thick, &l.up);
            graph.branches.dead[id.0 as usize] = dead;
            graph.branches.wall[id.0 as usize] = wall;
            known.insert(l.id, id);
            false
        });
        if left.len() == before {
            break;
        }
    }

    let foot = graph.branches.radii(BranchId(0)).first().copied().unwrap_or(0.05);
    if !out.wood.is_empty() {
        let Bark { wide, relief, colour, soft, high, sides } = &out.bark;
        let usual = [Formula::Is(Vec3::ZERO), Formula::Is(Vec3::from_array(recipe.bark.base_color))];
        let says = Field::several(&[relief.clone().unwrap_or(usual[0].clone()), colour.clone().unwrap_or(usual[1].clone())]);
        let wide = wide.as_ref().map(Field::new);
        let mut look = sylva_core::WoodLook { says, wide, soft: soft.as_ref().map(Field::new), high: high.each_ref().map(|f| f.as_ref().map(Field::new)), deep: 0.0, sides: *sides };
        graph.wood = Some(Arc::new(look.clone()));
        let asked = crate::look::Look::of(&graph, recipe);
        let spots: Vec<_> = (0..400).map(|k| {
            let (turn, y) = (k as f32 * 2.399_963, k as f32 * 0.01);
            let out = Vec3::new(turn.cos(), 0.0, turn.sin());
            crate::look::Spot { at: out * foot + Vec3::Y * y, out, turn, along: y, t: y / top, radius: foot, level: 0, fork: 0.0, cell: 0.0 }
        }).collect();
        look.deep = asked.at(&spots).into_iter().map(|l| l.0.abs()).fold(0.0, f32::max);
        graph.wood = Some(Arc::new(look));
    }

    let mut parts: Vec<PrototypeMesh> = Vec::new();
    let mut add = |graph: &mut PlantGraph, name: &str, skin: &Skin| {
        let id = ProtoId(parts.len() as u16);
        let same = graph.prototypes.iter().filter(|p| p.name.rsplit_once('_').is_some_and(|n| n.0 == name)).count();
        graph.prototypes.push(PrototypeSpec { id, name: format!("{name}_{same:02}"), light_exposure: 0.5, vigor: 0.5, droop: 0.5, seed: root.child(u32::from(id.0), 0x7717).0 });
        let [wood, foliage, accent] = [0, 1, 2].map(|k| only(&skin.m, k));
        parts.push(PrototypeMesh { name: format!("{name}_{same:02}"), wood, foliage, accent, stem: None });
        id
    };
    let put = |graph: &mut PlantGraph, id: ProtoId, on: BranchId, t: f32, c: &Copied| {
        let lineage = root.child(graph.organs.len() as u32, 0x7E);
        let mut r = lineage.rng(0x9A);
        let wide = recipe.growth.crown_radius.max(0.05);
        let light = (0.4 * c.at.y / top + 0.6 * c.at.with_y(0.0).length() / wide).clamp(0.0, 1.0);
        graph.organs.push(
            lineage, id, on, t, c.at, c.turn.normalize(), c.size.max(Vec3::splat(0.05)), 0.75 + 0.25 * r.next_f32(), (0.5 + 0.5 * c.tint).clamp(0.0, 1.0),
            r.range(0.0, std::f32::consts::TAU), (0.6 * light + 0.4 * t).clamp(0.0, 1.0), BoneId::INVALID,
        );
    };
    let mut all = Vec::new();
    out.copies.iter().for_each(|c| c.spread(&mut all));
    let mut made: HashMap<*const Thing, ProtoId> = HashMap::new();
    let dense = recipe.foliage.canopy_density;
    for (i, c) in all.iter().enumerate() {
        if dense < 1.0 && root.child(i as u32, 0xDE).rng(1).next_f32() >= dense {
            continue;
        }
        let seat = c.seat.and_then(now).and_then(|(id, t)| known.get(&id).map(|b| (*b, t)));
        let (on, t, off) = match seat {
            Some((on, t)) => {
                let (t, off) = on_curve(graph.branches.points(on), t);
                (on, t, off)
            }
            None => match nearest(&graph, c.at) {
                Some((on, t)) => (on, t, Vec3::ZERO),
                None => continue,
            },
        };
        let c = &Copied { at: c.at + off, ..c.clone() };
        let id = *made.entry(Arc::as_ptr(&c.piece)).or_insert_with(|| add(&mut graph, &c.name, &c.piece.meshed()));
        put(&mut graph, id, on, t, c);
    }
    graph.set = out.set.par_iter().filter_map(|c| {
        let (id, t) = c.seat?;
        let l = out.wood.iter().find(|l| l.id == id)?;
        let (mid, way, _, radius) = l.at(&shape::run_of(&l.at), t);
        let mut mesh = c.moved().m;
        mesh.positions.iter_mut().for_each(|p| *p -= c.at);
        Some(sylva_core::SetPiece { mesh: Arc::new(mesh), mid, out: (c.at - mid).reject_from(way).try_normalize()?, radius, level: u8::from(l.on.is_some()) })
    }).collect();
    // What was made in place stands as firmly as the foot of the trunk.
    if !out.skin.m.indices.is_empty() && !graph.branches.is_empty() {
        let id = add(&mut graph, "Body", &out.skin);
        let whole = Copied { piece: Arc::new(Thing::default()), name: String::new(), at: Vec3::ZERO, turn: Quat::IDENTITY, size: Vec3::ONE, tint: 0.0, still: true, plumb: false, seat: None };
        put(&mut graph, id, BranchId(0), 0.0, &whole);
    }
    (graph, parts)
}

/// From a share of the length of the straight stretches between points to a share of the number of points, which is how branches
/// count, and how far the bark's smooth curve runs from there.
fn on_curve(pts: &[Vec3], t: f32) -> (f32, Vec3) {
    if pts.len() < 2 {
        return (t, Vec3::ZERO);
    }
    let run = shape::run_of(pts);
    let v = t.clamp(0.0, 1.0) * run[run.len() - 1];
    let k = run.partition_point(|r| *r < v).clamp(1, pts.len() - 1) - 1;
    let f = ((v - run[k]) / (run[k + 1] - run[k]).max(1e-9)).clamp(0.0, 1.0);
    ((k as f32 + f) / (pts.len() - 1) as f32, sylva_core::ir::curve_at(pts, k, f).0 - pts[k].lerp(pts[k + 1], f))
}

/// The branch that passes nearest to a place, and where.
fn nearest(graph: &PlantGraph, p: Vec3) -> Option<(BranchId, f32)> {
    let b = &graph.branches;
    let ids = (0..b.len() as u32).map(BranchId);
    ids.map(|id| (id, crate::parts::along_line(b.points(id), p))).min_by(|a, b| a.1.1.total_cmp(&b.1.1)).map(|(id, (t, _))| (id, t))
}
