//! Trees whose trunk dissolves into a spreading crown: oaks, limes, old orchard trees.
//!
//! Space colonisation (Runions et al. 2007). The crown is a cloud of light, billowing and with gaps; branches grow
//! toward the light nearest to them and use it up. Forks, elbows and the dense outer shell of twigs follow from that.

use crate::parts::{place, Placed};
use glam::Vec3;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use sylva_core::{BranchId, BranchRole, LineageId, LineageRng, PlantGraph, SpeciesRecipe, TwigKind};

const MIX: [(TwigKind, f32); 2] = [(TwigKind::Spray, 0.8), (TwigKind::Fruiting, 0.2)];
/// With whips. They need the most shapes, because each shape has its own length.
const WEEPING: [(TwigKind, f32); 3] = [(TwigKind::Hanging, 0.6), (TwigKind::Spray, 0.25), (TwigKind::Fruiting, 0.15)];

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
    let weeping = recipe.broadleaf.twig.as_ref().is_some_and(|t| t.hanging > 0.0);
    let kinds = crate::parts::prototypes(&mut graph, recipe, root, if weeping { &WEEPING } else { &MIX });
    let (g, form) = (&recipe.growth, &recipe.broadleaf.crown);
    let grown = crate::grown(age);
    // A stem must thicken faster than it lengthens to carry its own weight, so young ones are slender.
    let (height, spread, mut r_base) = (g.height * grown, g.crown_radius * grown, g.trunk_radius * grown.powf(1.3));
    let share = crate::twig_share(grown);
    graph.youth = 1.0 - share;
    let twig = recipe.foliage.twig_length * share;

    let step = (spread * 0.045).clamp(0.12 * share, 0.45f32.max(spread * 0.02));
    let light = light_cloud(recipe, &mut rng, height, spread, twig, grown);
    let (mut nodes, trunks) = colonise(recipe, &mut rng, height, spread, step, &light, crown_base(recipe, grown));
    // Several trunks share a low foot, not a bole as stout as a single trunk's.
    r_base *= if trunks > 1 { 0.84 } else { 1.0 };

    // Children always follow their parent, so one pass back to front adds up the ends.
    for i in (1..nodes.len()).rev() {
        if nodes[i].kids.is_empty() {
            nodes[i].ends = 1.0;
        }
        let (p, e) = (nodes[i].parent, nodes[i].ends);
        nodes[p].ends += e;
    }
    // Area rule: thickness follows the ends a limb feeds, from a twig's own up to the trunk's.
    let r_tip = form.tip_radius * share;
    let power = (r_base / r_tip).ln() / nodes[0].ends.max(2.0).ln();
    let radius = |n: &Node| (r_tip * n.ends.max(1.0).powf(power)).min(r_base);

    straighten(&mut nodes, &radius);

    // Legs are one trunk below the lowest limb. Where that leaves low, they join sooner.
    let mut fork = nodes[0].kids[0];
    while let [next] = nodes[fork].kids[..] {
        fork = next;
    }
    let fork = nodes[fork].at.y;
    let legs_of = form.legs.as_ref().map(|l| {
        let share = (fork * 0.94 / (l.top.max(l.join * 1.01) * grown.min(1.0))).min(1.0);
        sylva_core::LegForm { join: l.join * share, top: l.top * share, ..l.clone() }
    });

    // Follow the thickest child as the same branch; the others start branches of their own.
    let up_hint = |d: Vec3| if d.y.abs() < 0.9 { Vec3::Y } else { Vec3::Z };
    let mut queue = std::collections::VecDeque::from([(0usize, 1usize, None::<(BranchId, f32)>, 0u8)]);
    let mut slot = 0u32;
    let mut shelf: Option<(Vec3, f32)> = None;
    while let Some((from, first, on, order)) = queue.pop_front() {
        let mut path = vec![from, first];
        while let Some(&next) = nodes[*path.last().unwrap()].kids.iter().max_by(|a, b| nodes[**a].ends.total_cmp(&nodes[**b].ends)) {
            path.push(next);
        }
        let mut pts: Vec<Vec3> = path.iter().map(|&i| nodes[i].at).collect();
        let mut rads: Vec<f32> = path.iter().map(|&i| radius(&nodes[i])).collect();
        rads[0] = if on.is_some() { rads[1] } else { r_base };
        // Trunks that part in the ground each have a foot of their own.
        let own_foot = nodes[0].at.y < 0.0 && order == 1 && pts[0].y < 0.0;
        if own_foot {
            let (thick, depth) = (rads[1], pts[0].y);
            for (p, r) in pts.iter().zip(&mut rads) {
                // Under the ground they narrow again to where they join.
                *r *= 1.0 + g.root_flare * 0.6 * if p.y > 0.0 { (-p.y / (thick * 1.6)).exp() } else { 1.0 - p.y / depth };
            }
        }
        if on.is_none() {
            // Flare at the foot.
            for (p, r) in pts.iter().zip(&mut rads) {
                *r *= (1.0 - form.taper * (p.y / height).clamp(0.0, 1.0)) * (1.0 + g.root_flare * 0.45 * (-p.y.max(0.0) / (r_base * 2.2)).exp());
            }
        }
        if on.is_none() && let Some(form) = &legs_of {
            // The trunk itself is the first leg, up to where the legs meet.
            let (scale, start) = (grown.min(1.0), leg_start(root));
            for (p, r) in pts.iter_mut().zip(&mut rads) {
                let s = p.y / (form.join * scale);
                // It comes in to the middle while the ring of legs hides it, and only then grows as wide as the ring, before the
                // other legs sink into it. Doing both at once, its wide end would stand askew and stick out as a ledge.
                let away = 1.0 - smooth((s - 0.93) / 0.12);
                let wide = smooth((s - 1.0) / 0.08);
                let leg = leg_radius(form, scale, p.y);
                let room = leg + form.ring[1] * scale * wide + *r * smooth((s - form.top.max(form.join) / form.join) * 3.0 + 0.3);
                *p += leg_offset(form, scale, start, p.y) * away;
                *r = lerp(leg, *r, smooth((s - 0.8) * 2.5)).min(room);
            }
        }
        if let Some(form) = &legs_of && order < 2 {
            // The trunk flows into its limbs, however thin the shoots they feed.
            // Further up the trunk is thin itself, and a limb is never stouter than what carries it. A thin one starts at twice its
            // own size at most, or it would stand on a cone.
            let mut wide = on.filter(|_| order > 0).map_or(0.0, |(on, t)| (r_base * form.shoulder).min(graph.branches.sample(on, t).2 * 0.84).min(rads[1] * 2.0));
            for k in 1..rads.len() {
                if order == 0 && pts[k].y > fork.min(form.join * grown.min(1.0) * 1.3) {
                    wide = f32::max(wide, rads[k - 1]);
                }
                wide -= pts[k].distance(pts[k - 1]) * 0.22;
                rads[k] = rads[k].max(wide);
            }
            if order == 1 {
                rads[0] = rads[1];
            }
        }
        if order == 1 && let Some((top, wide)) = shelf && pts[0].distance(top) < wide * 0.5 && rads[1] > wide * 0.1 {
            // Its main limbs leave it stout and slim down on their way out.
            let mut least = (wide * 0.4).min(rads[1] * 2.0);
            for k in 1..rads.len() {
                least -= pts[k].distance(pts[k - 1]) * 0.2;
                rads[k] = rads[k].max(least);
            }
            rads[0] = rads[1];
        }
        if order == 0 && legs_of.is_none() {
            // A stout trunk that breaks up into limbs all at once is rounded off below that place, or it would end in a rim.
            shelf = (1..rads.len()).find(|&k| rads[k] < 0.6 * rads[k - 1] && pts[k].y > 0.3).map(|k| (pts[k - 1], rads[k - 1]));
            if let Some((top, wide)) = shelf {
                pts.iter().zip(&mut rads).filter(|(p, _)| p.y <= top.y).for_each(|(p, r)| *r *= 1.0 - 0.2 * smooth(1.0 - (top.y - p.y) / (wide * 2.2)));
            }
            // Where many limbs leave together a stout bole would end in a shelf; it has shoulders instead.
            for k in 1..rads.len() {
                rads[k] = rads[k].max(rads[k - 1] - 0.62 * pts[k].distance(pts[k - 1]));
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
            strands(&mut graph, recipe, root, r_base, age);
            if let Some(form) = &legs_of {
                let axis: Vec<Vec3> = path.iter().filter_map(|&i| nodes.get(i)).map(|n| n.at).collect();
                legs(&mut graph, form, root, &axis, grown.min(1.0), age);
            }
        }

        let last = path.len() - 1;
        for (k, &i) in path.iter().enumerate().skip(1) {
            let Some(node) = nodes.get(i) else { continue };
            let t = k as f32 / last as f32;
            for &kid in node.kids.iter().filter(|&&n| path.get(k + 1) != Some(&n)) {
                queue.push_back((i, kid, Some((id, t)), order.saturating_add(1)));
            }
            twigs(&mut graph, recipe, &kinds, lin, id, node, t, k as u32, [height, spread, grown]);
        }
    }
    if grown > 0.5 {
        crate::parts::pendants(&mut graph, recipe, root, r_base);
    }
    if let Some(form) = &form.props && grown > 0.3 {
        props(&mut graph, form, root, r_base, height, grown.min(1.0));
    }
    graph
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn leg_start(root: LineageId) -> f32 {
    root.rng(0x1E60).range(0.0, TAU)
}

/// Where the leg that starts at the angle `start` stands at height `y`, from the middle of the ring.
fn leg_offset(form: &sylva_core::LegForm, scale: f32, start: f32, y: f32) -> Vec3 {
    let s = (y / (form.join * scale)).clamp(0.0, 1.0);
    let ring = form.ring[1] + (form.ring[0] - form.ring[1]) * (1.0 - s.powf(form.arch)) + form.belly * (s * PI).sin();
    let a = start + form.turn.to_radians() * s;
    Vec3::new(a.cos(), 0.0, a.sin()) * (ring * scale)
}

/// Legs are stoutest at the ground and thin out as ridges of the trunk.
fn leg_radius(form: &sylva_core::LegForm, scale: f32, y: f32) -> f32 {
    form.radius * scale * (1.0 + 0.4 * (1.0 - y / (form.join * scale)).clamp(0.0, 1.0).powi(3)) * (1.0 - 0.45 * leg_ridge(form, scale, y))
}

/// How far up the stretch of trunk on which legs can be followed as ridges height `y` is: 0 where they join, 1 where they end.
fn leg_ridge(form: &sylva_core::LegForm, scale: f32, y: f32) -> f32 {
    let (join, top) = (form.join * scale, form.top.max(form.join * 1.01) * scale);
    ((y - join) / (top - join)).clamp(0.0, 1.0)
}

/// The legs beside the first one, which is the trunk itself. Each runs from the trunk down into the ground.
fn legs(graph: &mut PlantGraph, form: &sylva_core::LegForm, root: LineageId, axis: &[Vec3], scale: f32, age: f32) {
    let start = leg_start(root);
    let (join, high) = (form.join * scale, axis.last().map_or(0.0, |p| p.y));
    let top = (form.top * scale).min(high * 0.95);
    // The piece of the trunk that passes height `y`, and how far along it.
    let level = |y: f32| {
        let k = axis.iter().position(|p| p.y > y).unwrap_or(axis.len() - 1).max(1);
        (k, ((y - axis[k - 1].y) / (axis[k].y - axis[k - 1].y).max(1e-4)).clamp(0.0, 1.0))
    };
    let middle = |y: f32| {
        let (k, u) = level(y);
        axis[k - 1].lerp(axis[k], u)
    };
    let steps = 28;
    for i in 0..form.count {
        let mut r = root.child(i, 0x1E61).rng(1);
        let at = start + (i as f32 + if i > 0 { r.range(-0.12, 0.12) } else { 0.0 }) / form.count as f32 * TAU;
        let (wave, stout) = (r.range(0.0, TAU), r.range(0.85, 1.15));
        for lane in 0..form.lanes {
            let aside = lane as f32 - (form.lanes - 1) as f32 * 0.5;
            // The trunk is the middle rib of the first leg; without a middle one, its first.
            if i == 0 && (aside == 0.0 || form.lanes.is_multiple_of(2) && lane == 0) {
                continue;
            }
            let (mut pts, mut rads) = (Vec::with_capacity(steps), Vec::with_capacity(steps));
            for k in 0..steps {
                let y = top - (top + form.radius * scale * 1.5) * (k as f32 / (steps - 1) as f32);
                let above = y.max(0.0);
                let out = leg_offset(form, scale, at, above);
                let away = out.normalize_or(Vec3::X);
                let thick = leg_radius(form, scale, above) * stout;
                // At its upper end a ridge sinks into the trunk.
                let sink = 1.0 - smooth(leg_ridge(form, scale, y) * 1.4 - 0.4);
                let sway = (above / join * 4.0 + wave).sin() * 0.25 * form.radius * scale;
                let side = Vec3::new(-away.z, 0.0, away.x) * (aside * thick * 1.45 + sway);
                pts.push(middle(above).with_y(y) + out * sink + side);
                rads.push(thick);
            }
            let (piece, u) = level(top);
            let t = ((piece - 1) as f32 + u) / (axis.len() - 1) as f32;
            graph.branches.push_branch(root.child(i * 8 + lane, 0x1E62), Some(BranchId(0)), t, 1, BranchRole::Bough, age, 0.5, 0.2, &pts, &rads, &vec![Vec3::X; steps]);
        }
    }
}

/// Roots that arch out of the trunk like stilts, and others that hang from the limbs until they reach the ground.
fn props(graph: &mut PlantGraph, form: &sylva_core::PropForm, root: LineageId, bole: f32, height: f32, grown: f32) {
    let own = graph.branches.len();
    let trunk = BranchId(0);
    let top = graph.branches.points(trunk).last().map_or(0.0, |p| p.y);
    let mut turn = root.rng(0x5711).range(0.0, TAU);
    for i in 0..form.stilts {
        let mut r = root.child(i, 0x5712).rng(1);
        turn += 2.399_963 + r.range(-0.4, 0.4);
        let from = (r.range(form.stilt_from[0], form.stilt_from[1]) * grown).min(top * 0.9);
        let reach = bole + r.range(form.stilt_reach[0], form.stilt_reach[1]) * grown * (0.55 + 0.45 * from / (form.stilt_from[1] * grown).max(0.01));
        let thick = form.stilt_radius * grown * r.range(0.7, 1.2);
        // One root, then sometimes a second that leaves it on its way down.
        let mut on = (trunk, (from / top.max(0.01)).clamp(0.0, 1.0));
        let (mut foot, mut high, mut way, mut far, mut wide) = (along_trunk(graph, from), from, turn, reach, thick);
        for part in 0..3u32 {
            let (out, n) = (Vec3::new(way.cos(), 0.0, way.sin()), 11);
            let aside = Vec3::new(-out.z, 0.0, out.x) * r.range(-0.25, 0.25) * far;
            let arch = r.range(0.25, 0.8);
            let pts: Vec<Vec3> = (0..=n).map(|k| {
                let s = k as f32 / n as f32;
                // Rises a little, bends over, and goes steeply into the ground.
                let y = high * (1.0 + arch * s - (1.0 + arch) * s.powf(2.3)) - 0.35 * grown * s.powi(8);
                Vec3::new(foot.x, 0.0, foot.z) + out * (far * s.powf(0.85)) + aside * (s * s) + Vec3::Y * y
            }).collect();
            let rads: Vec<f32> = (0..=n).map(|k| wide * (1.0 - 0.35 * (k as f32 / n as f32))).collect();
            let id = graph.branches.push_branch(root.child(i * 4 + part, 0x5713), Some(on.0), on.1, 1 + part as u8, BranchRole::Bough, 1.0, 0.5, 0.2, &pts, &rads, &vec![Vec3::Y; pts.len()]);
            let t = r.range(0.45, 0.65);
            foot = graph.branches.sample(id, t).0;
            on = (id, t);
            high = foot.y;
            way += r.range(0.4, 0.9) * if r.chance(0.5) { 1.0 } else { -1.0 };
            far *= r.range(0.45, 0.7);
            wide *= 0.72;
            if high < 0.4 * grown || !r.chance(0.6) {
                break;
            }
        }
    }
    // Places on the limbs, well clear of the trunk and of one another.
    let mut spots = Vec::new();
    for b in 1..own {
        let id = BranchId(b as u32);
        if matches!(graph.branches.role[b], BranchRole::Bough | BranchRole::Branch) {
            let (pts, rads) = (graph.branches.points(id), graph.branches.radii(id));
            for k in 1..pts.len().saturating_sub(1) {
                let away = pts[k].x.hypot(pts[k].z);
                if rads[k] > 0.03 && away > bole * 2.2 && pts[k].y < height * 0.75 {
                    spots.push((id, k as f32 / (pts.len() - 1) as f32, pts[k], rads[k]));
                }
            }
        }
    }
    let mut taken: Vec<Vec3> = Vec::new();
    let mut r = root.rng(0x5714);
    for i in 0..form.hanging {
        if spots.is_empty() {
            break;
        }
        let near = (0..12).map(|_| spots[r.range_u32(0, spots.len() as u32 - 1) as usize]).find(|s| taken.iter().all(|t| t.with_y(0.0).distance(s.2.with_y(0.0)) > bole * 0.8));
        let Some((id, t, at, limb)) = near else { continue };
        taken.push(at);
        let down = r.chance(form.rooted);
        let thick = if down { lerp(form.hanging_radius[0], form.hanging_radius[1], r.next_f32().powi(2)) } else { form.hanging_radius[0] };
        let end = if down { -0.3 } else { at.y * r.range(0.25, 0.75) };
        let n = 12;
        let (px, pz, loose) = (r.range(0.0, TAU), r.range(0.0, TAU), 0.05 * (at.y - end) / n as f32);
        let mut p = at;
        let pts: Vec<Vec3> = (0..=n).map(|k| {
            let s = k as f32 / n as f32;
            if k > 0 {
                p = Vec3::new(p.x + (s * 9.0 + px).sin() * loose, at.y + (end - at.y) * s, p.z + (s * 7.0 + pz).cos() * loose);
            }
            p
        }).collect();
        // Pillars are stoutest at the ground. None starts thicker than the limb it hangs from.
        let rads: Vec<f32> = (0..=n).map(|k| k as f32 / n as f32).map(|s| if down { thick * (0.75 + 0.55 * s.powi(3)) } else { thick * (1.0 - 0.6 * s) }.min(limb * (0.9 + 0.3 * s))).collect();
        graph.branches.push_branch(root.child(i, 0x5715), Some(id), t, 2, BranchRole::Branch, 1.0, 0.5, 0.2, &pts, &rads, &vec![Vec3::X; n + 1]);
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Strands of living wood that wind up the lower trunk and run together with it again at the fork.
fn strands(graph: &mut PlantGraph, recipe: &SpeciesRecipe, root: LineageId, bole: f32, age: f32) {
    let form = &recipe.broadleaf.crown;
    let fork = recipe.growth.height * crate::grown(age) * recipe.growth.crown_base * form.fork;
    let top = graph.branches.points(BranchId(0)).last().map_or(0.0, |p| p.y).min(fork);
    if form.strands == 0 || top < bole * 2.0 {
        return;
    }
    let mut turn = root.rng(0x57A4).range(0.0, TAU);
    for i in 0..form.strands {
        let mut r = root.child(i, 0x57A5).rng(1);
        turn += TAU / form.strands as f32 * r.range(0.7, 1.3);
        let (thick, twist, tall) = (bole * r.range(0.30, 0.52), form.strand_twist * r.range(0.7, 1.3), top * r.range(0.75, 1.0));
        let knot = r.range(0.2, 0.8);
        let steps = 16;
        let (mut pts, mut rads) = (Vec::with_capacity(steps), Vec::with_capacity(steps));
        for s in 0..steps {
            let t = s as f32 / (steps - 1) as f32;
            let y = tall * t - bole * 0.3 * (1.0 - t);
            let (sin, cos) = (turn + twist * t + 0.25 * (t * 7.0 + i as f32).sin()).sin_cos();
            // Splayed at the ground, hugging the trunk higher up, and inside it at the end.
            let out = bole * (0.86 + 0.30 * (1.0 - t).powi(3) - 0.56 * t.powi(3));
            let middle = along_trunk(graph, y.max(0.0));
            pts.push(Vec3::new(middle.x + cos * out, y, middle.z + sin * out));
            rads.push(thick * (1.0 - 0.35 * t) * (1.0 + 0.28 * (-((t - knot) * 9.0).powi(2)).exp()));
        }
        let (lin, on, ups) = (root.child(i, 0x57A6), Some(BranchId(0)), vec![Vec3::X; steps]);
        graph.branches.push_branch(lin, on, 0.0, 1, BranchRole::Root, age, 0.5, 0.2, &pts, &rads, &ups);
    }
}

/// The middle of the trunk at a height.
fn along_trunk(graph: &PlantGraph, y: f32) -> Vec3 {
    let pts = graph.branches.points(BranchId(0));
    let k = pts.iter().position(|p| p.y > y).unwrap_or(pts.len() - 1).max(1);
    let (a, b) = (pts[k - 1], pts[k]);
    a.lerp(b, ((y - a.y) / (b.y - a.y).max(1e-4)).clamp(0.0, 1.0))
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
fn twigs(graph: &mut PlantGraph, recipe: &SpeciesRecipe, kinds: &crate::parts::Kinds, lin: LineageId, id: BranchId, node: &Node, t: f32, slot: u32, [height, spread, grown]: [f32; 3]) {
    let mut r = lin.child(slot, 0x7D).rng(1);
    let level = recipe.broadleaf.crown.level;
    // Young trees hold their twigs up; they begin to weep as they grow.
    let whips = recipe.broadleaf.twig.as_ref().map(|w| (w, w.hanging * ((grown - 0.15) / 0.6).clamp(0.0, 1.0))).filter(|w| w.1 > 0.0);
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
    let depth = Vec3::new(node.at.x, 0.0, node.at.z).length();
    let light = (0.4 * node.at.y / height + 0.6 * depth / spread).clamp(0.0, 1.0);
    for k in 0..count {
        if let Some((form, share)) = whips && r.chance(share) {
            let twig = recipe.foliage.twig_length * (1.0 - graph.youth);
            let longest = twig * form.whip;
            let drop = (longest * r.range(0.55, 1.1)).min(node.at.y - r.range(form.clear[0], form.clear[1]));
            if drop < longest * 0.15 {
                continue;
            }
            let (proto, grew) = kinds.of(TwigKind::Hanging).nearest(form.whip_light(twig, drop));
            // It leaves the branch the way the branch grows, more or less, and falls from there.
            let ahead = (node.dir.with_y(0.0) + out.with_y(0.0) * 0.4 + r.unit_vec3().with_y(0.0) * 0.9).normalize_or(Vec3::X);
            let aim = (ahead * r.range(0.0, 0.10) - Vec3::Y).normalize();
            let size = (drop / form.whip_length(twig, grew)).clamp(0.7, 1.2);
            let turn = crate::orient_twig(aim, ahead, 0.0);
            place(graph, Placed { proto, lineage: lin.child(slot * 8 + k, 0x7E), branch: id, t, turn, size, light });
            continue;
        }
        let aim = if end && k == 0 {
            (node.dir + out * 0.25 + r.unit_vec3() * 0.15).normalize_or(Vec3::Y)
        } else {
            let (u, v) = crate::ortho_basis(node.dir);
            let a = spin + k as f32 * 2.399_963;
            (node.dir * 0.45 + (u * a.cos() + v * a.sin()) * 0.8 + out * 0.35 + Vec3::Y * 0.15).normalize_or(Vec3::Y)
        };
        let aim = if level > 0.0 { aim.with_y(aim.y * (1.0 - level)).normalize_or(aim) } else { aim };
        let kind = if r.chance(0.25) { TwigKind::Fruiting } else { TwigKind::Spray };
        let turn = crate::orient_twig(aim, if level > 0.0 { out * (1.0 - level) } else { out }, r.range(-0.5, 0.5) * (1.0 - level));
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
    let (g, form) = (&recipe.growth, &recipe.broadleaf.crown);
    let low = height * crown_base(recipe, grown);
    // Leave room for the twigs, so the finished tree has the height and width asked for.
    let (top, wide) = (height - twig * 0.75, spread - twig * 0.75);
    let half = (top - low) * 0.5;
    // The dome is widest low down.
    let belt = low + (top - low) * form.belt;
    let mut billows: Vec<(Vec3, f32)> = Vec::new();
    let n = form.billows;
    for i in 0..n {
        // Evenly spread directions over the dome, low ones included: the outer limbs hang almost to the ground.
        let y = 1.0 - 1.72 * (i as f32 + 0.5) / n as f32;
        let a = i as f32 * 2.399_963 + rng.range(-0.35, 0.35);
        let s = (1.0 - y * y).max(0.0).powf(form.dome);
        let size = rng.range(form.billow_size[0], form.billow_size[1]);
        let far = 1.0 - size * 0.95;
        // The billows of a column are small against its height and reach up to its top.
        let tall = 1.0 - size * 0.95 * form.billow_flat * (2.1 * wide / half).min(1.0);
        let bulge = rng.range(0.74, 1.0);
        let c = Vec3::new(a.cos() * s * wide * far * bulge, belt + y * tall * bulge * if y > 0.0 { top - belt } else { belt - low }, a.sin() * s * wide * far * bulge);
        billows.push((c, size * wide.min(half * 1.25)));
    }
    // A young crown is a few separate sprays with sky between them, not yet a dome.
    let gaps = 0.45 * (1.0 - crate::twig_share(grown)) + form.gaps;
    billows.retain(|_| !rng.chance(gaps));
    let area: f32 = billows.iter().map(|b| b.1 * b.1).sum();
    // Leaves live in the crown's outer shell, so their number goes with its area.
    let total = g.max_branches as f32 * 3.0 * grown.min(1.0).powf(1.9);
    let mut out = Vec::new();
    // Some light reaches the inside, so limbs fork on their way out instead of running bare to the surface.
    let middle = belt;
    for _ in 0..(total * form.inner) as usize {
        let p = Vec3::Y * middle + rng.unit_vec3() * rng.next_f32().powf(0.45) * 0.72 * Vec3::new(wide, half, wide);
        if p.y > low {
            out.push(p);
        }
    }
    for (c, r) in &billows {
        let count = (total * r * r / area) as usize;
        for _ in 0..count {
            let p = *c + rng.unit_vec3() * (r * rng.next_f32().powf(0.28)) * Vec3::new(1.0, form.billow_flat, 1.0);
            let flat = Vec3::new(p.x, 0.0, p.z).length();
            // Leaves hang low at the rim of the crown, not beside the bole.
            let p = if form.bowl > 0.0 {
                // A layer that follows the bowl, with nothing over the middle.
                let out = (flat / wide).min(1.0);
                if out < 0.6 * form.bowl {
                    continue;
                }
                p.with_y(low + (top - low) * form.bowl * out * out + (p.y - low) * (1.0 - form.bowl))
            } else {
                p
            };
            if p.y > skirt(form.skirt, crown_base(recipe, grown), height, spread, p) && p.y < top && flat < wide {
                out.push(p);
            }
        }
    }
    out
}

/// Lowest height at which leafy wood grows: down near the ground at the rim of the crown, well up beside the bole.
fn skirt([inner, drop]: [f32; 2], base: f32, height: f32, spread: f32, p: Vec3) -> f32 {
    height * base * (inner - drop * (p.x.hypot(p.z) / spread).min(1.0))
}

fn colonise(recipe: &SpeciesRecipe, rng: &mut LineageRng, height: f32, spread: f32, step: f32, light: &[Vec3], base: f32) -> (Vec<Node>, u32) {
    let (g, form) = (&recipe.growth, &recipe.broadleaf.crown);
    let mut nodes = vec![Node { at: Vec3::ZERO, dir: Vec3::Y, parent: 0, kids: vec![], ends: 0.0 }];
    let add = |nodes: &mut Vec<Node>, parent: usize, at: Vec3| {
        let dir = (at - nodes[parent].at).normalize_or(Vec3::Y);
        let id = nodes.len();
        nodes[parent].kids.push(id);
        nodes.push(Node { at, dir, parent, kids: vec![], ends: 0.0 });
        id
    };

    // A short trunk that splits low into a few heavy limbs, each heading for its own part of the crown.
    let fork = height * g.crown_base * form.fork;
    let lean = Vec3::new(g.trunk_lean[0], 0.0, g.trunk_lean[2]);
    let mut dir = Vec3::Y;
    let mut top = 0;
    let trunks = if form.trunks[1] > 1 { rng.range_u32(form.trunks[0].max(1), form.trunks[1]) } else { 1 };
    // They part where the foot is still wide enough to hide where each one starts, or in the ground.
    let sunk = trunks > 1 && form.part <= 0.0;
    if sunk {
        nodes[0].at.y = -(1.8 * g.trunk_radius * height / g.height).max(step * 1.3);
    }
    let foot = if sunk { nodes[0].at.y + step * 0.3 } else if trunks > 1 { (height * form.part).max(step * 0.5).max(0.5 * g.trunk_radius * height / g.height).min(fork) } else { fork };
    while nodes[top].at.y < foot {
        dir = (dir + lean * 0.12 + rng.unit_vec3() * (0.10 * g.gnarl) + Vec3::Y * 0.1).normalize();
        let at = nodes[top].at + dir * step;
        top = add(&mut nodes, top, at);
    }
    let limbs = form.limbs[0] + rng.range_u32(0, form.limbs[1].saturating_sub(form.limbs[0]));
    let spin = rng.range(0.0, TAU);
    // Several trunks lean away from each other and then rise side by side. Each is a node, a heading and the side it is on.
    let mut stems = vec![(top, dir, 0.0)];
    let mut bole = top;
    if trunks > 1 {
        stems.clear();
        for j in 0..trunks {
            let a = spin + j as f32 * TAU / trunks as f32 + rng.range(-0.35, 0.35);
            let (out, wide) = (Vec3::new(a.cos(), 0.0, a.sin()), rng.range(0.45, 0.85));
            let (mut at, mut d) = (top, (Vec3::Y + out * wide).normalize());
            let tall = fork * rng.range(0.8, 1.15);
            while nodes[at].at.y < tall {
                let rise = nodes[at].at.y.max(0.0) / fork;
                d = (d * 0.6 + Vec3::Y * 0.4 + out * (0.4 * wide * (1.0 - rise).max(0.15)) + rng.unit_vec3() * (0.16 * g.gnarl)).normalize();
                let next = nodes[at].at + d * step;
                at = add(&mut nodes, at, next);
            }
            stems.push((at, d, a));
        }
        bole = nodes.len();
    }
    let limbs = if trunks > 1 { limbs.max(2 * trunks).next_multiple_of(trunks) } else { limbs };
    let tops: Vec<usize> = stems.iter().map(|s| s.0).collect();
    // Steps of a leading stem from one limb to the next.
    let climb = ((height * form.leader - fork) / (step * (limbs / trunks) as f32)).max(0.0);
    for i in 0..limbs {
        let stem = (i % trunks) as usize;
        let (mut from, mut dir, side) = stems[stem];
        let i = i / trunks;
        let limbs = limbs / trunks;
        // The leader carries on upward; limbs leave it one after another, the lowest ones nearly level.
        let k = i as f32 / limbs as f32;
        // Limbs of one trunk among several keep to its own side.
        let a = if trunks > 1 { side + (i as f32 * 2.4).sin() * 1.4 + rng.range(-0.3, 0.3) } else { spin + i as f32 * 2.399_963 + rng.range(-0.3, 0.3) };
        let level = Vec3::new(a.cos(), 0.0, a.sin());
        let mut d = (level + Vec3::Y * (form.limb_rise[0] + form.limb_rise[1] * k + rng.range(-0.1, 0.15))).normalize();
        let mut limb = from;
        let len = spread * rng.range(form.limb_reach[0], form.limb_reach[1]) * (1.0 - form.limb_taper * k);
        let steps = (len / step) as usize;
        let mut bend = Vec3::ZERO;
        for s in 0..steps {
            // Elbows: every few steps the limb changes its mind.
            if s % 4 == 0 {
                bend = rng.unit_vec3() * (0.95 * g.gnarl);
            }
            d = (d + bend * 0.45 + level * 0.12 + Vec3::Y * (form.limb_lift - form.arch * 0.12 * s as f32 / steps as f32)).normalize();
            // However crooked, a main limb holds itself up.
            // It springs back up from a dip rather than running on level.
            d = d.with_y(d.y + (form.limb_hold - d.y).max(0.0) * rng.range(0.45, 1.1)).normalize();
            let at = nodes[limb].at + d * step;
            limb = add(&mut nodes, limb, at);
        }
        let gap = if climb > 0.0 {
            ((i + 1) as f32 * climb) as u32 - (i as f32 * climb) as u32
        } else {
            rng.range_u32(form.limb_gap[0], form.limb_gap[1])
        };
        for _ in 0..gap {
            dir = (dir + rng.unit_vec3() * (0.55 * g.gnarl) + Vec3::Y * 0.25).normalize();
            let at = nodes[from].at + dir * step;
            from = add(&mut nodes, from, at);
        }
        stems[stem] = (from, dir, side);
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
            if (n >= bole || tops.contains(&n)) && d2 < reach * reach {
                *pull.entry(n).or_insert_with(|| {
                    order.push(n);
                    Vec3::ZERO
                }) += (light[i] - nodes[n].at).normalize_or_zero();
            }
        }
        let before = nodes.len();
        for n in order {
            let want = pull[&n].normalize_or(nodes[n].dir);
            let rim = (nodes[n].at.x.hypot(nodes[n].at.z) / spread).min(1.0);
            let rise = Vec3::Y * (g.phototropism * 0.25 - 0.05 - form.arch * rim);
            let d = (want + nodes[n].dir * 0.45 + rise + rng.unit_vec3() * (0.62 * g.gnarl)).normalize_or(want);
            let d = if form.level > 0.0 { d.with_y(d.y * (1.0 - form.level * rim)).normalize_or(d) } else { d };
            // Wood never doubles back on itself: the sharpest turn is square.
            let back = d.dot(nodes[n].dir);
            let d = if back < 0.0 { (d - nodes[n].dir * back).normalize_or(nodes[n].dir) } else { d };
            let at = nodes[n].at + d * (step * rng.range(0.8, 1.2));
            // A node pulled both ways at once would grow the same shoot again and again.
            if nodes[n].kids.len() < 3 && at.y > skirt(form.skirt, base, height, spread, at) && nodes[n].kids.iter().all(|&k| nodes[k].at.distance(at) > step * 0.55) {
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
    (nodes, trunks)
}
