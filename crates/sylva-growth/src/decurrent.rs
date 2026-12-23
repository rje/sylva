//! Trees whose trunk dissolves into a spreading crown: oaks, limes, old orchard trees.
//!
//! Space colonisation (Runions et al. 2007). The crown is a cloud of light, billowing and with gaps; branches grow
//! toward the light nearest to them and use it up. Forks, elbows and the dense outer shell of twigs follow from that.

use crate::parts::{place, Placed};
use glam::Vec3;
use std::collections::HashMap;
use std::f32::consts::TAU;
use sylva_core::{BranchId, BranchRole, LineageId, LineageRng, PlantGraph, SpeciesRecipe, TwigKind};

const MIX: [(TwigKind, f32); 2] = [(TwigKind::Spray, 0.8), (TwigKind::Fruiting, 0.2)];

struct Node {
    at: Vec3,
    dir: Vec3,
    parent: usize,
    kids: Vec<usize>,
    /// Living twig ends above this node.
    ends: f32,
}

pub fn grow(recipe: &SpeciesRecipe, seed: u64, age: f32) -> PlantGraph {
    let mut graph = PlantGraph { species_id: recipe.id.clone(), species_seed: seed, ..Default::default() };
    let root = LineageId::root(seed);
    let mut rng = root.rng(0xDEC0);
    let kinds = crate::parts::prototypes(&mut graph, recipe, root, &MIX);
    let g = &recipe.growth;
    let grown = crate::grown(age);
    // A stem must thicken faster than it lengthens to carry its own weight, so young ones are slender.
    let (height, spread, r_base) = (g.height * grown, g.crown_radius * grown, g.trunk_radius * grown.powf(1.3));
    let share = crate::twig_share(grown);
    graph.youth = 1.0 - share;
    let twig = recipe.foliage.twig_length * share;

    let step = (spread * 0.045).clamp(0.12 * share, 0.45);
    let light = light_cloud(recipe, &mut rng, height, spread, twig, grown);
    let mut nodes = colonise(recipe, &mut rng, height, spread, step, &light, crown_base(recipe, grown));

    // Children always follow their parent, so one pass back to front adds up the ends.
    for i in (1..nodes.len()).rev() {
        if nodes[i].kids.is_empty() {
            nodes[i].ends = 1.0;
        }
        let (p, e) = (nodes[i].parent, nodes[i].ends);
        nodes[p].ends += e;
    }
    // Area rule: thickness follows the ends a limb feeds, from a twig's own up to the trunk's.
    let r_tip = 0.0065 * share;
    let power = (r_base / r_tip).ln() / nodes[0].ends.max(2.0).ln();
    let radius = |n: &Node| (r_tip * n.ends.max(1.0).powf(power)).min(r_base);

    straighten(&mut nodes, &radius);

    // Follow the thickest child as the same branch; the others start branches of their own.
    let up_hint = |d: Vec3| if d.y.abs() < 0.9 { Vec3::Y } else { Vec3::Z };
    let mut queue = std::collections::VecDeque::from([(0usize, 1usize, None::<(BranchId, f32)>, 0u8)]);
    let mut slot = 0u32;
    while let Some((from, first, on, order)) = queue.pop_front() {
        let mut path = vec![from, first];
        while let Some(&next) = nodes[*path.last().unwrap()].kids.iter().max_by(|a, b| nodes[**a].ends.total_cmp(&nodes[**b].ends)) {
            path.push(next);
        }
        let mut pts: Vec<Vec3> = path.iter().map(|&i| nodes[i].at).collect();
        let mut rads: Vec<f32> = path.iter().map(|&i| radius(&nodes[i])).collect();
        rads[0] = if on.is_some() { rads[1] } else { r_base };
        if on.is_none() {
            // Flare at the foot.
            for (p, r) in pts.iter().zip(&mut rads) {
                *r *= 1.0 + g.root_flare * 0.45 * (-p.y / (r_base * 2.2)).exp();
            }
        }
        if let Some(r) = rads.last_mut() {
            *r *= 0.7;
        }
        if pts.len() == 2 {
            pts.insert(1, (pts[0] + pts[1]) * 0.5);
            rads.insert(1, (rads[0] + rads[1]) * 0.5);
            path.insert(1, usize::MAX);
        }
        slot += 1;
        let lin = root.child(slot, 0xB7);
        let role = match order {
            0 => BranchRole::Trunk,
            1 => BranchRole::Bough,
            2 => BranchRole::Branch,
            _ => BranchRole::Twig,
        };
        let ups: Vec<Vec3> = path.iter().map(|&i| nodes.get(i).map_or(Vec3::Y, |n| up_hint(n.dir))).collect();
        let sun = (pts.last().unwrap().y / height).clamp(0.0, 1.0);
        let id = graph.branches.push_branch(lin, on.map(|o| o.0), on.map_or(0.0, |o| o.1), order, role, age, 1.0, sun, &pts, &rads, &ups);
        if order == 0 && grown > 0.3 {
            crate::add_exposed_roots(&mut graph, recipe, root, age);
        }

        let last = path.len() - 1;
        for (k, &i) in path.iter().enumerate().skip(1) {
            let Some(node) = nodes.get(i) else { continue };
            let t = k as f32 / last as f32;
            for &kid in node.kids.iter().filter(|&&n| path.get(k + 1) != Some(&n)) {
                queue.push_back((i, kid, Some((id, t)), order.saturating_add(1)));
            }
            twigs(&mut graph, recipe, &kinds, lin, id, node, t, k as u32, [height, spread]);
        }
    }
    graph
}

/// Thick wood cannot turn as sharply as a shoot: moves corners inward until each bend is wider than the limb.
fn straighten(nodes: &mut [Node], radius: &impl Fn(&Node) -> f32) {
    let next: Vec<Option<usize>> = nodes.iter().map(|n| n.kids.iter().copied().max_by(|a, b| nodes[*a].ends.total_cmp(&nodes[*b].ends))).collect();
    for _ in 0..24 {
        let mut moved = false;
        for i in 1..nodes.len() {
            let Some(k) = next[i] else { continue };
            let (a, b) = (nodes[i].at - nodes[nodes[i].parent].at, nodes[k].at - nodes[i].at);
            let turn = a.normalize_or(Vec3::Y).distance(b.normalize_or(Vec3::Y));
            if turn * radius(&nodes[i]) * 2.4 > a.length().min(b.length()) {
                nodes[i].at += (b - a) * 0.2;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    for i in 1..nodes.len() {
        nodes[i].dir = (nodes[i].at - nodes[nodes[i].parent].at).normalize_or(nodes[i].dir);
    }
}

/// Leafy (in winter: bare) twigs on the thin outer wood.
#[allow(clippy::too_many_arguments)]
fn twigs(graph: &mut PlantGraph, recipe: &SpeciesRecipe, kinds: &crate::parts::Kinds, lin: LineageId, id: BranchId, node: &Node, t: f32, slot: u32, [height, spread]: [f32; 2]) {
    let mut r = lin.child(slot, 0x7D).rng(1);
    let end = node.kids.is_empty();
    // Full density at the ends, thinning out within a few forks.
    let want = if end { 1.0 + 1.2 * recipe.foliage.canopy_density } else { recipe.foliage.canopy_density * (3.0 / node.ends).min(1.0) };
    let want = 1.0 + (want - 1.0) * (1.0 - graph.youth);
    let count = want.floor() as u32 + u32::from(r.chance(want.fract()));
    if node.ends > 14.0 {
        return;
    }
    let out = Vec3::new(node.at.x, (node.at.y - height * 0.5) * 0.8, node.at.z).normalize_or(Vec3::Y);
    let spin = r.range(0.0, TAU);
    for k in 0..count {
        let aim = if end && k == 0 {
            (node.dir + out * 0.25 + r.unit_vec3() * 0.15).normalize_or(Vec3::Y)
        } else {
            let (u, v) = crate::ortho_basis(node.dir);
            let a = spin + k as f32 * 2.399_963;
            (node.dir * 0.45 + (u * a.cos() + v * a.sin()) * 0.8 + out * 0.35 + Vec3::Y * 0.15).normalize_or(Vec3::Y)
        };
        let kind = if r.chance(0.25) { TwigKind::Fruiting } else { TwigKind::Spray };
        let turn = crate::orient_twig(aim, out, r.range(-0.5, 0.5));
        let depth = Vec3::new(node.at.x, 0.0, node.at.z).length();
        let light = (0.4 * node.at.y / height + 0.6 * depth / spread).clamp(0.0, 1.0);
        let proto = kinds.of(kind).pick(light, &mut r);
        place(graph, Placed { proto, lineage: lin.child(slot * 8 + k, 0x7E), branch: id, t, turn, size: r.range(0.8, 1.2), light });
    }
}

/// Where the crown starts, as a share of the height. A young tree shows its stem; the low limbs of an old one have sunk.
fn crown_base(recipe: &SpeciesRecipe, grown: f32) -> f32 {
    recipe.growth.crown_base + 0.30 * (1.0 - grown.min(1.0).sqrt())
}

/// Points of light: billows heaped into a dome, mostly in their outer shells, with sky between them.
fn light_cloud(recipe: &SpeciesRecipe, rng: &mut LineageRng, height: f32, spread: f32, twig: f32, grown: f32) -> Vec<Vec3> {
    let g = &recipe.growth;
    let low = height * crown_base(recipe, grown);
    // Leave room for the twigs, so the finished tree has the height and width asked for.
    let (top, wide) = (height - twig * 0.75, spread - twig * 0.75);
    let half = (top - low) * 0.5;
    // The dome is widest low down.
    let belt = low + (top - low) * 0.36;
    let mut billows: Vec<(Vec3, f32)> = Vec::new();
    let n = 26;
    for i in 0..n {
        // Evenly spread directions over the dome, low ones included: the outer limbs hang almost to the ground.
        let y = 1.0 - 1.72 * (i as f32 + 0.5) / n as f32;
        let a = i as f32 * 2.399_963 + rng.range(-0.35, 0.35);
        let s = (1.0 - y * y).max(0.0).powf(0.42);
        let size = rng.range(0.17, 0.36);
        let far = 1.0 - size * 0.95;
        let bulge = rng.range(0.74, 1.0);
        let c = Vec3::new(a.cos() * s * wide * far * bulge, belt + y * far * bulge * if y > 0.0 { top - belt } else { belt - low }, a.sin() * s * wide * far * bulge);
        billows.push((c, size * wide.min(half * 1.25)));
    }
    // A young crown is a few separate sprays with sky between them, not yet a dome.
    let gaps = 0.45 * (1.0 - crate::twig_share(grown));
    billows.retain(|_| !rng.chance(gaps));
    let area: f32 = billows.iter().map(|b| b.1 * b.1).sum();
    // Leaves live in the crown's outer shell, so their number goes with its area.
    let total = g.max_branches as f32 * 3.0 * grown.min(1.0).powf(1.9);
    let mut out = Vec::new();
    // Some light reaches the inside, so limbs fork on their way out instead of running bare to the surface.
    let middle = belt;
    for _ in 0..(total * 0.16) as usize {
        let p = Vec3::Y * middle + rng.unit_vec3() * rng.next_f32().powf(0.45) * 0.72 * Vec3::new(wide, half, wide);
        if p.y > low {
            out.push(p);
        }
    }
    for (c, r) in &billows {
        let count = (total * r * r / area) as usize;
        for _ in 0..count {
            let p = *c + rng.unit_vec3() * (r * rng.next_f32().powf(0.28));
            let flat = Vec3::new(p.x, 0.0, p.z).length();
            // Leaves hang low at the rim of the crown, not beside the bole.
            if p.y > skirt(crown_base(recipe, grown), height, spread, p) && p.y < top && flat < wide {
                out.push(p);
            }
        }
    }
    out
}

/// Lowest height at which leafy wood grows: down near the ground at the rim of the crown, well up beside the bole.
fn skirt(base: f32, height: f32, spread: f32, p: Vec3) -> f32 {
    height * base * (1.6 - 1.05 * (p.x.hypot(p.z) / spread).min(1.0))
}

fn colonise(recipe: &SpeciesRecipe, rng: &mut LineageRng, height: f32, spread: f32, step: f32, light: &[Vec3], base: f32) -> Vec<Node> {
    let g = &recipe.growth;
    let mut nodes = vec![Node { at: Vec3::ZERO, dir: Vec3::Y, parent: 0, kids: vec![], ends: 0.0 }];
    let add = |nodes: &mut Vec<Node>, parent: usize, at: Vec3| {
        let dir = (at - nodes[parent].at).normalize_or(Vec3::Y);
        let id = nodes.len();
        nodes[parent].kids.push(id);
        nodes.push(Node { at, dir, parent, kids: vec![], ends: 0.0 });
        id
    };

    // A short trunk that splits low into a few heavy limbs, each heading for its own part of the crown.
    let fork = height * g.crown_base * 0.62;
    let lean = Vec3::new(g.trunk_lean[0], 0.0, g.trunk_lean[2]);
    let mut dir = Vec3::Y;
    let mut top = 0;
    while nodes[top].at.y < fork {
        dir = (dir + lean * 0.12 + rng.unit_vec3() * (0.10 * g.gnarl) + Vec3::Y * 0.1).normalize();
        let at = nodes[top].at + dir * step;
        top = add(&mut nodes, top, at);
    }
    let limbs = 5 + rng.range_u32(0, 2);
    let spin = rng.range(0.0, TAU);
    let mut from = top;
    for i in 0..limbs {
        // The leader carries on upward; limbs leave it one after another, the lowest ones nearly level.
        let k = i as f32 / limbs as f32;
        let a = spin + i as f32 * 2.399_963 + rng.range(-0.3, 0.3);
        let level = Vec3::new(a.cos(), 0.0, a.sin());
        let mut d = (level + Vec3::Y * (0.30 + 1.1 * k + rng.range(-0.1, 0.15))).normalize();
        let mut limb = from;
        let len = spread * rng.range(0.42, 0.60) * (1.0 - 0.35 * k);
        let mut bend = Vec3::ZERO;
        for s in 0..(len / step) as usize {
            // Elbows: every few steps the limb changes its mind.
            if s % 4 == 0 {
                bend = rng.unit_vec3() * (0.95 * g.gnarl);
            }
            d = (d + bend * 0.45 + level * 0.12 + Vec3::Y * 0.05).normalize();
            // However crooked, a main limb holds itself up.
            // It springs back up from a dip rather than running on level.
            d = d.with_y(d.y + (0.20 - d.y).max(0.0) * rng.range(0.45, 1.1)).normalize();
            let at = nodes[limb].at + d * step;
            limb = add(&mut nodes, limb, at);
        }
        for _ in 0..rng.range_u32(1, 2) {
            dir = (dir + rng.unit_vec3() * (0.55 * g.gnarl) + Vec3::Y * 0.25).normalize();
            let at = nodes[from].at + dir * step;
            from = add(&mut nodes, from, at);
        }
    }

    // Each point of light remembers the nearest node; only new nodes can change that.
    let (see, eat) = (spread * 0.42, step * 1.7);
    let mut near: Vec<(usize, f32)> = light
        .iter()
        .map(|p| nodes.iter().enumerate().map(|(i, n)| (i, n.at.distance_squared(*p))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap())
        .collect();
    let mut alive: Vec<usize> = (0..light.len()).filter(|&i| near[i].1 > eat * eat).collect();
    for round in 0..220 {
        // Reach further when nothing close is left, so no part of the crown stays empty.
        let reach = see * (1.0 + round as f32 * 0.02);
        let mut pull: HashMap<usize, Vec3> = HashMap::new();
        let mut order = Vec::new();
        for &i in &alive {
            let (n, d2) = near[i];
            // The bole stays clean.
            if n >= top && d2 < reach * reach {
                *pull.entry(n).or_insert_with(|| {
                    order.push(n);
                    Vec3::ZERO
                }) += (light[i] - nodes[n].at).normalize_or_zero();
            }
        }
        let before = nodes.len();
        for n in order {
            let want = pull[&n].normalize_or(nodes[n].dir);
            let rise = Vec3::Y * (g.phototropism * 0.25 - 0.05);
            let d = (want + nodes[n].dir * 0.45 + rise + rng.unit_vec3() * (0.62 * g.gnarl)).normalize_or(want);
            // Wood never doubles back on itself: the sharpest turn is square.
            let back = d.dot(nodes[n].dir);
            let d = if back < 0.0 { (d - nodes[n].dir * back).normalize_or(nodes[n].dir) } else { d };
            let at = nodes[n].at + d * (step * rng.range(0.8, 1.2));
            // A node pulled both ways at once would grow the same shoot again and again.
            if nodes[n].kids.len() < 3 && at.y > skirt(base, height, spread, at) && nodes[n].kids.iter().all(|&k| nodes[k].at.distance(at) > step * 0.55) {
                add(&mut nodes, n, at);
            }
        }
        if nodes.len() == before {
            break;
        }
        alive.retain(|&i| {
            for (k, n) in nodes.iter().enumerate().skip(before) {
                let d2 = n.at.distance_squared(light[i]);
                if d2 < near[i].1 {
                    near[i] = (k, d2);
                }
            }
            near[i].1 > eat * eat
        });
    }
    nodes
}
