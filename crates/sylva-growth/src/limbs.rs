//! `excurrent` trees whose boughs are not a spruce's: open crowns of a few crooked limbs that hold up cushions of
//! foliage, and columns of thin limbs running up beside the trunk.

use crate::parts::{place, radius_along, Kinds, Placed};
use glam::{Quat, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};
use sylva_core::{BranchId, BranchRole, ConiferParams, CrownHabit, LineageId, LineageRng, PlantGraph, SpeciesRecipe, TwigKind};

const OPEN: [(TwigKind, f32); 3] = [(TwigKind::Spray, 0.72), (TwigKind::Fruiting, 0.18), (TwigKind::Tip, 0.10)];
const COLUMN: [(TwigKind, f32); 2] = [(TwigKind::Spray, 0.80), (TwigKind::Fruiting, 0.20)];
const GOLDEN: f32 = 2.399_963;

struct Tree<'a> {
    recipe: &'a SpeciesRecipe,
    c: ConiferParams,
    kinds: Kinds,
    trunk: BranchId,
    height: f32,
    spread: f32,
    /// Share of the trunk below the crown.
    base: f32,
    /// 0 on a young tree, 1 once its crown has its final shape.
    old: f32,
    /// Twig length as a share of the recipe's.
    share: f32,
    /// This tree's own widest place and unevenness.
    widest: f32,
    lumps: [(f32, f32); 4],
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Direction at `yaw` round the trunk and `rise` above level, both in radians.
fn heading(yaw: f32, rise: f32) -> Vec3 {
    Vec3::new(yaw.cos() * rise.cos(), rise.sin(), yaw.sin() * rise.cos())
}

pub fn grow(recipe: &SpeciesRecipe, seed: u64, age: f32) -> PlantGraph {
    let mut graph = PlantGraph { species_id: recipe.id.clone(), species_seed: seed, ..Default::default() };
    let root = LineageId::root(seed);
    let mut rng = root.rng(0xE8C1);
    let (g, crown) = (&recipe.growth, &recipe.crown);
    let columnar = crown.habit == CrownHabit::Columnar;
    let c = recipe.conifer.clone().unwrap_or(ConiferParams {
        whorl_tiers: 10, branches_per_whorl: 3, crown_shape: 0.5, droop_deg: 0.0, tip_upturn: 0.4,
        bare_lower_fraction: 0.4, dead_stub_count: 0,
    });
    let grown = crate::grown(age);
    let mature = grown.min(1.0);
    let old = ((grown - 0.35) / 0.60).clamp(0.0, 1.0);
    let old = old * old * (3.0 - 2.0 * old);
    let height = g.height * grown;
    let spread = g.crown_radius * grown * mature.powf(if columnar { -0.25 } else { -0.12 });
    let share = crate::twig_share(grown);
    graph.youth = 1.0 - share;
    let kinds = crate::parts::prototypes(&mut graph, recipe, root, if columnar { &COLUMN } else { &OPEN });
    let base = lerp(crown.bare_when_young, c.bare_lower_fraction, old).clamp(0.01, 0.85);

    // The bole is nearly straight. Inside an old open crown the leader has given way now and then, and wanders.
    let segs = 36;
    let lean = Vec3::new(g.trunk_lean[0], 0.0, g.trunk_lean[2]);
    let ph: [f32; 4] = std::array::from_fn(|_| rng.range(0.0, TAU));
    let wander = if columnar { 0.0 } else { 0.045 * g.gnarl * height * old };
    let top = height - recipe.foliage.twig_length * share * 0.8;
    let axis = |t: f32| {
        let up = ((t - base) / (1.0 - base)).max(0.0);
        let wave = |rate: f32, k: usize, t: f32| (t * rate + ph[k]).sin() - ph[k].sin();
        let sway = Vec3::new(wave(5.0, 0, t), 0.0, wave(4.0, 1, t)) * (0.011 * g.gnarl * height);
        let bends = Vec3::new(wave(7.0, 2, up), 0.0, wave(6.0, 3, up)) * (wander * up);
        Vec3::Y * (t * top) + lean * (height * 0.25 * t * (1.6 - t)) + sway + bends
    };
    let pts: Vec<Vec3> = (0..=segs).map(|i| axis(i as f32 / segs as f32)).collect();
    let r0 = g.trunk_radius * grown.powf(1.12);
    let rads: Vec<f32> = (0..=segs)
        .map(|i| {
            let t = i as f32 / segs as f32;
            let flare = 1.0 + g.root_flare * 0.45 * (-t * height * 1.6).exp();
            (r0 * (1.0 - t).powf(0.74) * flare).max(0.0062f32.min(r0 * 0.6))
        })
        .collect();
    let trunk = graph.branches.push_branch(root.child(0, 1), None, 0.0, 0, BranchRole::Trunk, age, 1.0, 1.0, &pts, &rads, &[Vec3::Z; 37]);
    if grown > 0.3 {
        crate::add_exposed_roots(&mut graph, recipe, root, age);
    }

    let widest = (crown.widest * rng.range(0.75, 1.3)).clamp(0.05, 0.9);
    let uneven = if columnar { 0.075 } else { 0.10 };
    let lumps = std::array::from_fn(|_| (rng.range(0.0, TAU), rng.range(0.3, 1.0) * uneven));
    let tree = Tree { recipe, c, kinds, trunk, height, spread, base, old, share, widest, lumps };
    if columnar {
        tree.column(&mut graph, root, &mut rng, mature);
    } else {
        tree.open(&mut graph, root, &mut rng, mature);
    }
    graph
}

/// A shoot on its way from the trunk to the foliage.
struct Node {
    at: Vec3,
    parent: usize,
    kids: Vec<usize>,
    /// Length of wood from the trunk to here.
    way: f32,
    /// Shoot ends above this node.
    ends: f32,
    /// Where the foliage here faces, if this is a place for a twig.
    face: Option<Vec3>,
}

struct Nodes(Vec<Node>);

impl Nodes {
    fn add(&mut self, parent: usize, at: Vec3, face: Option<Vec3>) -> usize {
        let id = self.0.len();
        let way = self.0[parent].way + self.0[parent].at.distance(at);
        self.0[parent].kids.push(id);
        self.0.push(Node { at, parent, kids: Vec::new(), way, ends: 0.0, face });
        id
    }

    /// The child that feeds the most ends.
    fn main(&self, i: usize) -> Option<usize> {
        self.0[i].kids.iter().copied().max_by(|a, b| self.0[*a].ends.total_cmp(&self.0[*b].ends))
    }
}

struct Limb {
    at: f32,
    yaw: f32,
    /// 0 at the bottom of the crown, 1 at the top.
    up: f32,
    len: f32,
    rise: f32,
}

impl Tree<'_> {
    /// Distance from the trunk to the crown's edge, `up` the crown and `yaw` round it; `low` is its share at the very bottom.
    fn edge(&self, up: f32, yaw: f32, low: f32) -> f32 {
        let (up, w) = (up.clamp(0.0, 1.0), self.widest);
        let full = if up < w {
            low + (1.0 - low) * (up / w * FRAC_PI_2).sin()
        } else {
            (1.0 - ((up - w) / (1.0 - w)).powi(2)).max(0.0).powf(self.c.crown_shape)
        };
        // Bulges and hollows, each a different number of times round the tree.
        let mut lumps = 0.0;
        for (i, (turn, deep)) in self.lumps.iter().enumerate() {
            lumps += deep * ((i + 1) as f32 * yaw + up * (8.0 + 4.0 * i as f32) + turn).sin();
        }
        self.spread * full * (1.0 + lumps)
    }

    // ------------------------------------------------------------------------------------------ open crowns

    fn open(&self, graph: &mut PlantGraph, root: LineageId, rng: &mut LineageRng, mature: f32) {
        let (old, rise) = (self.old, self.recipe.crown.rise);
        let tiers = ((self.c.whorl_tiers as f32 * mature.powf(0.25)).round() as u32).max(5);
        let gap = (0.97 - self.base) / tiers as f32;
        let mut turn = rng.range(0.0, TAU);
        for tier in 0..tiers {
            // Young trees show their years as even rings; on old ones the rings can no longer be read.
            let k = (tier as f32 + rng.range(-0.4, 0.4) * old).max(0.0) / tiers as f32;
            let t = self.base + (0.97 - self.base) * k.powf(0.95);
            let around = (lerp(5.0, self.c.branches_per_whorl as f32, old) + rng.range(-1.0, 1.0)).round().max(2.0) as u32;
            let luck = 1.0 + rng.range(-0.18, 0.12) * old;
            turn += 0.9 + rng.range(-0.4, 0.4);
            for b in 0..around {
                let lin = root.child(tier * 32 + b, 0xB1);
                let mut r = lin.rng(1);
                if r.chance(0.12 * old) && tier > 0 && tier + 1 < tiers {
                    continue;
                }
                let at = (t + r.range(-0.45, 0.45) * gap * old).clamp(self.base, 0.985);
                let yaw = turn + b as f32 / around as f32 * TAU + r.range(-0.2, 0.2) * (1.0 + 2.0 * old);
                let up = (at - self.base) / (1.0 - self.base);
                let cone = self.spread * (1.0 - up).powf(0.8);
                let edge = lerp(cone, self.edge(up, yaw, 0.70), old) * luck * lerp(1.0, r.range(0.62, 1.04), 0.4 + 0.6 * old);
                let len = edge + 0.015 * self.height * (1.0 - old);
                let steep = (lerp(rise[0], rise[1], up) + r.range(-13.0, 13.0) + 18.0 * (1.0 - old) * (1.0 - up)).to_radians();
                // No limb outgrows the top: it is the light above them that they share.
                let room = (self.height * 0.975 - self.height * at - 0.12 * len * old).max(0.05);
                let limb = Limb { at, yaw, up, len, rise: steep.min(room.atan2(len) * 1.25) };
                self.limb(graph, lin, &mut r, limb);
            }
        }
        // The last shoots of the leader.
        let tip = self.kinds.of(TwigKind::Tip);
        let (proto, turn) = (tip.pick(1.0, rng), Quat::from_rotation_y(rng.range(0.0, TAU)));
        place(graph, Placed { proto, lineage: root.child(1, 0x11), branch: self.trunk, t: 1.0, turn, size: 0.9, light: 1.0 });
        for i in 0..6 {
            let aim = heading(i as f32 * GOLDEN, rng.range(0.5, 1.0));
            let proto = self.kinds.of(TwigKind::Spray).pick(1.0, rng);
            let turn = crate::orient_twig(aim, Vec3::ZERO, rng.range(-0.3, 0.3));
            let t = 0.94 + 0.009 * i as f32;
            place(graph, Placed { proto, lineage: root.child(i, 0x12), branch: self.trunk, t, turn, size: 0.8, light: 1.0 });
        }
    }

    /// One limb: its own crooked line, then forks to every place where foliage sits.
    fn limb(&self, graph: &mut PlantGraph, lin: LineageId, r: &mut LineageRng, l: Limb) {
        let (old, gnarl, twig) = (self.old, self.recipe.growth.gnarl, self.recipe.foliage.twig_length * self.share);
        let (p0, _, pr) = graph.branches.sample(self.trunk, l.at);
        let n = ((l.len / 0.32).ceil() as usize).clamp(4, 16);
        let step = (l.len * 1.06 + pr) / n as f32;
        let mut nodes = Nodes(vec![Node { at: p0, parent: 0, kids: Vec::new(), way: 0.0, ends: 0.0, face: None }]);
        let (mut p, mut yaw, mut bend) = (p0, l.yaw, (0.0f32, 0.0f32));
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32;
            // Elbows: a crooked limb keeps a new direction for a while.
            if i % 3 == 0 {
                bend = (r.signed() * 0.34 * gnarl * old, r.signed() * 0.55 * gnarl * old);
            }
            let rise = l.rise * (1.0 - 0.35 * t * old) + bend.1 + self.c.tip_upturn * ((t - 0.45).max(0.0) / 0.55).powf(1.5);
            yaw += bend.0 + (l.yaw - yaw) * 0.18;
            p += heading(yaw, rise) * step;
            // A sapling's lowest limbs rest on the ground.
            p.y = p.y.max(0.2 * self.share * self.share);
            nodes.add(i, p, None);
        }

        let out = Vec3::new(l.yaw.cos(), 0.0, l.yaw.sin());
        let seats = self.cushions(&nodes, r, &l, out, twig);
        let bare = lerp(0.12, 0.42, old);
        fork(&mut nodes, &seats, ((bare * n as f32).ceil() as usize).min(n), r);
        for i in (0..nodes.0.len()).rev() {
            if nodes.0[i].kids.is_empty() {
                nodes.0[i].ends = 1.0;
            }
            let (parent, ends) = (nodes.0[i].parent, nodes.0[i].ends);
            if i > 0 {
                nodes.0[parent].ends += ends;
            }
        }

        // Thickness follows the ends a limb feeds, from a shoot's own up to that of a limb this long.
        let thin = 0.0035 * self.share + 0.0005;
        let thick = (0.014 * l.len.powf(1.25) * (0.75 + 0.25 * old)).min(pr * 0.72).max(thin * 1.05);
        let power = (thick / thin).ln() / nodes.0[0].ends.max(2.0).ln();
        let radius = |n: &Node| (thin * n.ends.max(1.0).powf(power)).min(thick);

        let mut queue = std::collections::VecDeque::from([(0usize, 1usize, self.trunk, l.at, 1u8)]);
        let mut slot = 0u32;
        while let Some((from, first, on, on_t, order)) = queue.pop_front() {
            let mut path = vec![from, first];
            while let Some(next) = nodes.main(path[path.len() - 1]) {
                path.push(next);
            }
            let mut pts: Vec<Vec3> = path.iter().map(|&i| nodes.0[i].at).collect();
            let mut rads: Vec<f32> = path.iter().map(|&i| radius(&nodes.0[i])).collect();
            // The foot stays inside the wood that it grows from.
            rads[0] = rads[1].min(graph.branches.sample(on, on_t).2 * 0.8);
            if pts.len() == 2 {
                pts.insert(1, (pts[0] + pts[1]) * 0.5);
                rads.insert(1, rads[0]);
                path.insert(1, usize::MAX);
            }
            let role = match order {
                1 => BranchRole::Bough,
                2 => BranchRole::Branch,
                _ => BranchRole::Twig,
            };
            slot += 1;
            let own = lin.child(slot, 0xB7);
            let (ups, light) = (vec![Vec3::Y; pts.len()], 0.7 + 0.3 * l.up);
            let id = graph.branches.push_branch(own, Some(on), on_t, order, role, 1.0 - l.up, 1.0, light, &pts, &rads, &ups);
            let last = path.len() - 1;
            for (k, &i) in path.iter().enumerate().skip(1) {
                let Some(node) = nodes.0.get(i) else { continue };
                let t = k as f32 / last as f32;
                for &kid in node.kids.iter().filter(|&&kid| path.get(k + 1) != Some(&kid)) {
                    queue.push_back((i, kid, id, t, order.saturating_add(1)));
                }
                let along = (node.at - nodes.0[node.parent].at).normalize_or(out);
                if let Some(face) = node.face {
                    self.tuft(graph, own.child(k as u32, 0x5B), id, t, along, face);
                } else if i <= n && i as f32 / n as f32 > lerp(0.12, 0.62, old) {
                    // Side shoots of the limb itself.
                    let flat = Vec3::new(-along.z, 0.0, along.x).normalize_or(out);
                    for (s, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                        let face = (flat * side + Vec3::Y * 0.2).normalize();
                        self.tuft(graph, own.child((k * 2 + s) as u32, 0x5C), id, t, along * 1.4, face);
                    }
                    if k == last {
                        self.tuft(graph, own.child(0, 0x5F), id, t, along * 1.8, along);
                    }
                }
            }
        }
    }

    /// Places for twigs: over the tops of cushions at the limb's end and to both sides of it.
    fn cushions(&self, nodes: &Nodes, r: &mut LineageRng, l: &Limb, out: Vec3, twig: f32) -> Vec<(Vec3, Vec3)> {
        let n = nodes.0.len() - 1;
        let at = |t: f32| nodes.0[(t * n as f32) as usize].at;
        let size = (self.recipe.crown.cushion * l.len).min(1.6);
        let mut cushions = Vec::new();
        if l.len > twig * 1.6 {
            cushions.push((at(0.92) + Vec3::Y * (0.05 * size), size * r.range(0.90, 1.15)));
            let flat = Vec3::new(-out.z, 0.0, out.x);
            let mut side = if r.chance(0.5) { 1.0 } else { -1.0 };
            for _ in 0..(l.len / 1.5).round().min(4.0) as u32 {
                let t = r.range(0.48, 0.86);
                side = -side;
                let aside = side * r.range(0.16, 0.34) * (1.15 - 0.4 * t);
                let shift = flat * aside + out * r.range(0.0, 0.12) + Vec3::Y * r.range(0.0, 0.16);
                cushions.push((at(t) + shift * l.len, size * r.range(0.60, 1.0)));
            }
        }
        let gap = 0.62 * twig / self.recipe.foliage.canopy_density.max(0.05).sqrt();
        let mut seats = Vec::new();
        for (middle, wide) in cushions {
            let count = ((4.7 * wide * wide / (gap * gap)) as u32).max(3);
            let (tall, spin) = (wide * r.range(0.50, 0.85), r.range(0.0, TAU));
            for i in 0..count {
                // From the top down to just below the rim; the underside stays bare.
                let y = 1.0 - 1.2 * (i as f32 + 0.5) / count as f32;
                let (q, a) = ((1.0 - y * y).max(0.0).sqrt(), spin + i as f32 * GOLDEN);
                let d = Vec3::new(a.cos() * q, y, a.sin() * q);
                let face = (d * Vec3::new(1.0, 1.6, 1.0)).normalize_or(Vec3::Y);
                seats.push((middle + d * Vec3::new(wide, tall, wide) * r.range(0.72, 1.05), face));
            }
        }
        seats
    }

    /// A twig growing on from its shoot, out of its cushion and up to the light.
    fn tuft(&self, graph: &mut PlantGraph, lin: LineageId, branch: BranchId, t: f32, along: Vec3, face: Vec3) {
        let mut r = lin.rng(1);
        let aim = (along * 0.45 + face * 0.6 + Vec3::Y * 0.4 + r.unit_vec3() * 0.15).normalize_or(Vec3::Y);
        let light = (0.35 + 0.65 * face.y).clamp(0.1, 1.0);
        let fruit = self.old > 0.5 && r.chance(self.recipe.foliage.cone_chance * 0.4);
        let proto = self.kinds.of(if fruit { TwigKind::Fruiting } else { TwigKind::Spray }).pick(light, &mut r);
        let turn = crate::orient_twig(aim, Vec3::ZERO, r.range(-0.4, 0.4));
        place(graph, Placed { proto, lineage: lin, branch, t, turn, size: r.range(0.8, 1.2), light });
    }

    // ------------------------------------------------------------------------------------------ columns

    /// The trunk's place at height `y`.
    fn middle(&self, graph: &PlantGraph, y: f32) -> Vec3 {
        let top = graph.branches.points(self.trunk).last().map_or(self.height, |p| p.y);
        graph.branches.sample(self.trunk, (y / top).clamp(0.0, 1.0)).0.with_y(y)
    }

    fn column(&self, graph: &mut PlantGraph, root: LineageId, rng: &mut LineageRng, mature: f32) {
        let tiers = ((self.c.whorl_tiers as f32 * mature.powf(0.6)).round() as u32).max(8);
        let around = self.c.branches_per_whorl.max(2);
        let mut turn = rng.range(0.0, TAU);
        for i in 0..tiers * around {
            let lin = root.child(i, 0xB2);
            let mut r = lin.rng(1);
            // Never in rings: each limb a golden angle on from the last.
            turn += GOLDEN;
            let at = (self.base + (0.965 - self.base) * (i as f32 + r.next_f32()) / (tiers * around) as f32).min(0.97);
            let turn = turn + r.range(-0.3, 0.3);
            self.upright(graph, lin, &mut r, at, turn);
        }
        let proto = self.kinds.of(TwigKind::Spray).pick(1.0, rng);
        let turn = Quat::from_rotation_y(rng.range(0.0, TAU));
        place(graph, Placed { proto, lineage: root.child(1, 0x11), branch: self.trunk, t: 1.0, turn, size: 1.0, light: 1.0 });
    }

    /// A thin limb that leaves the trunk, turns up beside it, and carries short branches ending in tufts at the column's skin.
    fn upright(&self, graph: &mut PlantGraph, lin: LineageId, r: &mut LineageRng, at: f32, yaw: f32) {
        let (p0, _, pr) = graph.branches.sample(self.trunk, at);
        let (share, h) = (self.share, self.height);
        let up = |y: f32| y / h;
        let rise = self.recipe.crown.rise;
        let angle = (lerp(rise[0], rise[1], at) + r.range(-4.0, 4.0)).clamp(20.0, 86.0).to_radians();
        let inside = r.range(0.35, 0.72);
        // It bends most at its foot, so the angle there and the reach give its length.
        let tall = (angle.tan() * self.edge(up(p0.y).max(0.12), yaw, 0.60) * inside * 2.2 * r.range(0.8, 1.2)).max(0.45 * share);
        let tall = tall.min((h * 0.99 - p0.y) * r.range(0.75, 1.0)).max(0.10 * share);
        let n = 8;
        let (mut pts, mut way) = (vec![p0], yaw);
        for i in 1..=n {
            let s = i as f32 / n as f32;
            let y = p0.y + tall * s;
            way += r.signed() * (0.10 + 0.3 * self.recipe.growth.gnarl);
            let off = self.edge(up(y).min(0.985), way, 0.60) * inside * (1.0 - (1.0 - s).powf(2.2));
            pts.push(self.middle(graph, y) + Vec3::new(way.cos(), 0.0, way.sin()) * off);
        }
        let r0 = (0.0075 * tall).max(0.0032 * share).min(pr * 0.6);
        let rads = radius_along(n + 1, r0, r0.min(0.0028), 0.9);
        let (on, ups) = (Some(self.trunk), vec![Vec3::Y; n + 1]);
        let limb = graph.branches.push_branch(lin, on, at, 1, BranchRole::Bough, 1.0 - at, 1.0, 0.6, &pts, &rads, &ups);

        let density = self.recipe.foliage.canopy_density.max(0.05);
        let count = ((tall / (0.30 * share) * density).round() as u32).max(2);
        for k in 0..count {
            let t = 0.08 + 0.88 * (k as f32 + r.range(0.1, 0.9)) / count as f32;
            let (foot, _, thick) = graph.branches.sample(limb, t);
            let side = way + r.range(-1.25, 1.25);
            // The lowest reach out over the ground and hide the foot. At the top they stop at different heights below the leader.
            let low = (1.0 - foot.y / (0.6 * share)).max(0.0);
            let room = self.recipe.foliage.twig_length * share * r.range(1.0, 2.6);
            let y = (foot.y + lerp(r.range(0.16, 0.34), r.range(-0.30, 0.0), low) * share).max(0.05 * share).min((h - room).max(foot.y));
            // Leave room for the tufts, so that the finished column has the width asked for.
            let off = (self.edge(up(y), side, 0.60) * r.range(0.78, 1.0) - 0.16 * share).max(0.02 * share);
            let out = Vec3::new(side.cos(), 0.0, side.sin());
            let end = self.middle(graph, y) + out * off;
            let line = [foot, (foot + end) * 0.5 - Vec3::Y * (0.03 * share).min(foot.distance(end) * 0.15), end];
            let own = lin.child(k, 0xB3);
            let r1 = (0.0034 * share).min(thick * 0.9);
            let (rads, ups) = ([r1, r1 * 0.85, r1 * 0.6], [Vec3::Y; 3]);
            let id = graph.branches.push_branch(own, Some(limb), t, 2, BranchRole::Branch, 1.0 - at, 1.0, 0.8, &line, &rads, &ups);
            for z in 0..5u32 {
                let s = 1.0 - 0.17 * z as f32;
                let a = side + z as f32 * GOLDEN;
                // The outermost two tufts make the skin of the column. Those behind only close the gaps.
                let light = [1.0, 0.9, 0.42, 0.28, 0.16][z as usize];
                let lean = if z == 0 { out } else { (out + Vec3::new(a.cos(), 0.0, a.sin())).normalize_or(out) };
                let aim = (Vec3::Y + lean * (r.range(0.15, 0.50) + 1.2 * low)).normalize();
                self.upright_twig(graph, own.child(z, 0x5D), r, id, s, aim, out, light);
            }
        }
        let tip = (pts[n] - pts[n - 1]).normalize_or(Vec3::Y);
        self.upright_twig(graph, lin.child(0, 0x5E), r, limb, 1.0, tip, Vec3::new(way.cos(), 0.0, way.sin()), 0.8);
    }

    #[allow(clippy::too_many_arguments)]
    fn upright_twig(
        &self, graph: &mut PlantGraph, lineage: LineageId, r: &mut LineageRng, branch: BranchId, t: f32, aim: Vec3, out: Vec3, light: f32,
    ) {
        let shows = light < 0.95 || self.recipe.crown.needles.cone == sylva_core::ConeForm::Berry;
        let fruit = self.old > 0.3 && shows && r.chance(self.recipe.foliage.cone_chance * 0.5);
        let proto = self.kinds.of(if fruit { TwigKind::Fruiting } else { TwigKind::Spray }).pick(light, r);
        let turn = crate::orient_twig(aim, out, r.range(-0.6, 0.6));
        place(graph, Placed { proto, lineage, branch, t, turn, size: r.range(0.75, 1.1), light });
    }
}

/// Joins every seat to the limb by the shortest way that does not make a long detour from the trunk (Cuntz et al. 2010).
fn fork(nodes: &mut Nodes, seats: &[(Vec3, Vec3)], from: usize, r: &mut LineageRng) {
    const DETOUR: f32 = 0.35;
    let mut near: Vec<(f32, usize)> = vec![(f32::MAX, from); seats.len()];
    let mut waiting: Vec<usize> = (0..seats.len()).collect();
    let offer = |nodes: &Nodes, near: &mut [(f32, usize)], waiting: &[usize], node: usize| {
        for &i in waiting {
            let cost = seats[i].0.distance(nodes.0[node].at) + DETOUR * nodes.0[node].way;
            if cost < near[i].0 {
                near[i] = (cost, node);
            }
        }
    };
    for node in from..nodes.0.len() {
        offer(nodes, &mut near, &waiting, node);
    }
    while let Some(pick) = (0..waiting.len()).min_by(|&a, &b| near[waiting[a]].0.total_cmp(&near[waiting[b]].0)) {
        let i = waiting.swap_remove(pick);
        let ((seat, face), mut on) = (seats[i], near[i].1);
        // Nothing grows back the way it came: it leaves from further down instead.
        while on > from {
            let (at, before) = (nodes.0[on].at, nodes.0[nodes.0[on].parent].at);
            let to = (seat - at).normalize_or_zero();
            // At an elbow both the wood that leads here and the wood that goes on have a say.
            let on_from_here = nodes.0[on].kids.first().map_or(1.0, |&k| (nodes.0[k].at - at).normalize_or_zero().dot(to));
            let turn = (at - before).normalize_or_zero().dot(to).min(on_from_here);
            if turn > -0.35 || before.distance(seat) < 0.03 {
                break;
            }
            on = nodes.0[on].parent;
        }
        let foot = nodes.0[on].at;
        let len = foot.distance(seat);
        if len < 0.03 {
            continue;
        }
        if len > 0.22 {
            // Longer shoots sag a little before they turn up.
            on = nodes.add(on, (foot + seat) * 0.5 - Vec3::Y * (0.10 * len) + r.unit_vec3() * (0.07 * len), None);
        }
        let new = nodes.add(on, seat, Some(face));
        offer(nodes, &mut near, &waiting, new);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shoots_do_not_turn_back() {
        for (text, ages) in [(include_str!("../../../recipes/swiss_stone_pine.toml"), [0.15, 0.4, 1.0]), (include_str!("../../../recipes/common_juniper.toml"), [0.15, 0.4, 1.0])] {
            let recipe = SpeciesRecipe::from_toml(text).unwrap();
            for age in ages {
                let b = crate::grow_plant(&recipe, recipe.default_seed, age, sylva_core::Season::Summer).branches;
                for i in 1..b.len() {
                    for w in b.points(BranchId(i as u32)).windows(3) {
                        let turn = (w[1] - w[0]).normalize_or_zero().dot((w[2] - w[1]).normalize_or_zero());
                        assert!(turn > -0.75, "{} at age {age}: branch {i} turns back at {:.2}", recipe.id, w[1]);
                    }
                }
            }
        }
    }

    #[test]
    fn every_seat_hangs_on_the_limb() {
        let mut nodes = Nodes(vec![Node { at: Vec3::ZERO, parent: 0, kids: Vec::new(), way: 0.0, ends: 0.0, face: None }]);
        for i in 0..4 {
            nodes.add(i, Vec3::X * (i + 1) as f32, None);
        }
        let seat = |i: u32| (Vec3::new(2.0 + 0.07 * i as f32, 0.6, (i as f32 * GOLDEN).sin()), Vec3::Y);
        let seats: Vec<(Vec3, Vec3)> = (0..30).map(seat).collect();
        fork(&mut nodes, &seats, 2, &mut LineageRng::new(7));
        assert_eq!(nodes.0.iter().filter(|n| n.face.is_some()).count(), seats.len());
        for (i, n) in nodes.0.iter().enumerate().skip(1) {
            assert!(n.parent < i && nodes.0[n.parent].kids.contains(&i));
            assert!(i <= 4 || n.parent >= 2, "node {i} grows from the bare part of the limb");
        }
    }
}
