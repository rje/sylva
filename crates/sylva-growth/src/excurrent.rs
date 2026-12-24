//! Trees with one leader that outlives every branch: spruces, firs, larches.
//!
//! Each year adds a ring of boughs near the top. A bough's angle records its age: young ones rise, middle-aged ones
//! are level, old ones sag under their own weight and lift again at the tip, and shoots hang from them.

use crate::parts::{place, radius_along, Placed};
use glam::{Quat, Vec3};
use std::f32::consts::TAU;
use sylva_core::{BranchId, BranchRole, ConiferParams, CrownHabit, LineageId, LineageRng, PlantGraph, SpeciesRecipe, TwigKind};

/// How many of the prototypes show each kind of twig, in the order they are stored.
const MIX: [(TwigKind, f32); 4] = [(TwigKind::Spray, 0.45), (TwigKind::Hanging, 0.30), (TwigKind::Tip, 0.10), (TwigKind::Fruiting, 0.15)];

pub fn grow(recipe: &SpeciesRecipe, seed: u64, age: f32) -> PlantGraph {
    if recipe.crown.habit != CrownHabit::Tiered {
        return crate::limbs::grow(recipe, seed, age);
    }
    let mut graph = PlantGraph { species_id: recipe.id.clone(), species_seed: seed, ..Default::default() };
    let root = LineageId::root(seed);
    let mut rng = root.rng(0xE8C0);
    let g = &recipe.growth;
    let c = recipe.conifer.clone().unwrap_or(ConiferParams {
        whorl_tiers: 30, branches_per_whorl: 5, crown_shape: 1.0, droop_deg: 24.0, tip_upturn: 0.6, bare_lower_fraction: 0.05, dead_stub_count: 6,
    });
    let grown = crate::grown(age);
    // Young trees are wider for their height, with fewer rings of shorter, livelier boughs.
    let (height, spread) = (g.height * grown, g.crown_radius * grown.min(1.0).powf(-0.25) * grown);
    let mature = grown.min(1.0).sqrt();
    let share = crate::twig_share(grown);
    graph.youth = 1.0 - share;

    let kinds = crate::parts::prototypes(&mut graph, recipe, root, &MIX);

    // The leader: straight, with a slight lean that rights itself.
    let segs = 28;
    let lean = Vec3::new(g.trunk_lean[0], 0.0, g.trunk_lean[2]);
    let (px, pz) = (rng.range(0.0, TAU), rng.range(0.0, TAU));
    let axis = |t: f32| {
        let sway = Vec3::new((t * 5.0 + px).sin() - px.sin(), 0.0, (t * 4.0 + pz).sin() - pz.sin()) * (0.010 * g.gnarl * height);
        Vec3::Y * (t * height) + lean * (height * 0.25 * t * (1.6 - t)) + sway
    };
    let r0 = g.trunk_radius * grown.powf(1.12);
    // Young trees are plain cones; old ones round off.
    let taper = c.crown_shape + (0.95 - c.crown_shape).max(0.0) * (1.0 - mature);
    let pts: Vec<Vec3> = (0..=segs).map(|i| axis(i as f32 / segs as f32)).collect();
    let rads: Vec<f32> = (0..=segs)
        .map(|i| {
            let t = i as f32 / segs as f32;
            let flare = 1.0 + g.root_flare * 0.45 * (-t * height * 1.6).exp();
            (r0 * (1.0 - t).powf(0.86) * flare).max(0.0068f32.min(r0 * 0.6))
        })
        .collect();
    let trunk = graph.branches.push_branch(root.child(0, 1), None, 0.0, 0, BranchRole::Trunk, age, 1.0, 1.0, &pts, &rads, &vec![Vec3::Z; segs + 1]);
    if grown > 0.3 {
        crate::add_exposed_roots(&mut graph, recipe, root, age);
    }

    let base_t = c.bare_lower_fraction.clamp(0.0, 0.8);
    let tiers = (c.whorl_tiers as f32 * grown.min(1.0).powf(0.6)).round().max(5.0) as u32;
    let mut turn = rng.range(0.0, TAU);
    // No tree grows evenly: one side gets more light, and good and poor years leave the outline ragged.
    let (sunny, lopsided, ragged) = (rng.range(0.0, TAU), rng.range(0.02, 0.14) + 0.16 * (1.0 - mature), rng.range(0.03, 0.12) + 0.10 * (1.0 - mature));
    // Some boughs were browsed, broken or never grew; on a young tree every gap shows.
    let missing = 0.04 + 0.16 * (1.0 - mature);
    let mut luck = 0.0f32;
    for tier in 0..tiers {
        // Years get shorter toward the top of an old tree, and no two are alike.
        let k = (tier as f32 + rng.range(-0.38, 0.38)).max(0.0) / tiers as f32;
        let t = base_t + (0.992 - base_t) * k.powf(0.94);
        let in_tier = (c.branches_per_whorl as f32 + rng.range(-1.2, 1.2)).round().max(2.0) as u32;
        // A few weaker boughs stand between the rings.
        let between = if k < 0.9 { rng.range_u32(2, 4) } else { 0 };
        turn += 0.9 + rng.range(-0.4, 0.4);
        luck = luck * 0.55 + rng.signed() * ragged;
        for b in 0..in_tier + between {
            let lin = root.child(tier * 32 + b, 0xB0);
            let mut r = lin.rng(1);
            if r.chance(missing) && k < 0.85 {
                continue;
            }
            let weak = b >= in_tier;
            let at = if weak { t + (0.992 - base_t) / tiers as f32 * r.range(0.25, 0.8) } else { t + r.range(-0.22, 0.22) * (0.992 - base_t) / tiers as f32 }.min(0.985);
            let az = turn + if weak { r.range(0.0, TAU) } else { b as f32 / in_tier as f32 * TAU + r.range(-0.25, 0.25) };
            let up = (at - base_t) / (1.0 - base_t);
            // A cone with slightly hollow sides, full almost to the ground.
            let reach = spread * (1.0 - up).powf(taper) * (0.86 + 0.14 * (up * 8.0).min(1.0)) * (1.0 + luck) * (1.0 + lopsided * (az - sunny).cos()) + 0.012 * height * (1.0 - 0.75 * up.powi(6));
            // A bough that sags or rises has to be longer to reach as far.
            let len = reach * 1.12 * r.range(0.74 - 0.21 * (1.0 - mature), 1.06) * if weak { r.range(0.45, 0.75) } else { 1.0 };
            bough(&mut graph, recipe, &c, &kinds, trunk, lin, &mut r, Bough { at, az, up, len, weak, mature, share });
        }
    }

    // The leading shoot, and dead stubs below the living crown.
    let tip = kinds.of(TwigKind::Tip);
    place(&mut graph, Placed { proto: tip.pick(1.0, &mut rng), lineage: root.child(1, 0x11), branch: trunk, t: 1.0, turn: Quat::from_rotation_y(rng.range(0.0, TAU)), size: 0.85, light: 1.0 });
    for i in 0..(c.dead_stub_count as f32 * grown).round() as u32 {
        let lin = root.child(i, 0xDEAD);
        let mut r = lin.rng(1);
        let t = r.range(0.035, base_t.max(0.08) + 0.12);
        let (p, _, pr) = graph.branches.sample(trunk, t);
        let az = r.range(0.0, TAU);
        let d = Vec3::new(az.cos(), r.range(-0.45, 0.05), az.sin()).normalize();
        let l = r.range(0.15, 0.6);
        let stub = [p, p + d * (pr + l * 0.5), p + (d - Vec3::Y * 0.1) * (pr + l)];
        let id = graph.branches.push_branch(lin, Some(trunk), t, 1, BranchRole::Deadwood, age, 0.0, 0.1, &stub, &[0.02, 0.015, 0.008], &[Vec3::Y; 3]);
        graph.branches.dead[id.0 as usize] = true;
    }
    graph
}

struct Bough {
    at: f32,
    az: f32,
    /// 0 at the bottom of the crown, 1 at the top.
    up: f32,
    len: f32,
    weak: bool,
    /// 1 on a full-grown tree.
    mature: f32,
    /// Twig length as a share of the recipe's.
    share: f32,
}

#[allow(clippy::too_many_arguments)]
fn bough(graph: &mut PlantGraph, recipe: &SpeciesRecipe, c: &ConiferParams, kinds: &crate::parts::Kinds, trunk: BranchId, lin: LineageId, r: &mut LineageRng, b: Bough) {
    let (p0, _, pr) = graph.branches.sample(trunk, b.at);
    let out = Vec3::new(b.az.cos(), 0.0, b.az.sin());
    let old = (1.0 - b.up).powf(1.3) * b.mature;
    // The lowest boughs of a sapling are level already, long before they are old enough to hang.
    let level = (1.0 - b.up).powf(1.3) * (0.45 + 0.55 * b.mature);
    // Angle above level where the bough leaves the trunk, then what its own weight and its tip do to it.
    let rise = (52.0 - (52.0 + c.droop_deg * 0.55) * level.powf(0.75) + r.range(-7.0, 7.0)).to_radians();
    let sag = c.droop_deg.to_radians() * old * r.range(0.8, 1.3);
    let lift = c.tip_upturn * (0.35 + 0.65 * old);
    let n = ((b.len / 0.32).ceil() as usize).clamp(4, 14);
    let step = (b.len + pr) / n as f32;
    let (mut p, mut yaw) = (p0, b.az);
    let mut pts = vec![p];
    for i in 0..n {
        let t = (i as f32 + 0.5) / n as f32;
        let el = rise - sag * (t * 2.2).min(1.0) + lift * ((t - 0.45).max(0.0) / 0.55).powi(2);
        yaw += r.signed() * (0.30 + 0.9 * (1.0 - b.mature)) * recipe.growth.gnarl;
        p += Vec3::new(yaw.cos() * el.cos(), el.sin(), yaw.sin() * el.cos()) * step;
        // Old boughs come to rest on the ground rather than in it.
        p.y = p.y.max((0.25 + 0.1 * t) * b.share * b.share);
        pts.push(p);
    }
    let r0 = ((0.0012 + 0.0058 * b.len.powf(1.12)) * if b.weak { 0.8 } else { 1.0 }).min(pr * 0.62);
    let rads = radius_along(n + 1, r0, r0.min(0.0030), 0.8);
    let light = 0.70 + 0.30 * b.up;
    let id = graph.branches.push_branch(lin, Some(trunk), b.at, 1, BranchRole::Bough, 1.0 - b.up, 1.0, light, &pts, &rads, &vec![Vec3::Y; n + 1]);

    let twig = recipe.foliage.twig_length * b.share;
    let density = recipe.foliage.canopy_density.max(0.05);
    // Side sprays: longest a third of the way out, in a flat fan. The shaded inner part of the bough is bare.
    let bare = (0.06 + 0.10 * old).min(0.35 / b.len.max(0.8));
    let gap = 0.20 * b.share / density;
    let live = b.len * (1.0 - bare);
    let pairs = (live / gap).round().max(1.0) as u32;
    let put = |graph: &mut PlantGraph, kind, slot: u32, t: f32, turn: Quat, size: f32, r: &mut LineageRng| {
        // Light falls off toward the trunk; what hangs below a bough is in its shade.
        let light = if kind == TwigKind::Hanging { 0.20 + 0.45 * t } else { light * (0.70 + 0.30 * t * t) };
        let proto = kinds.of(kind).pick(light, r);
        place(graph, Placed { proto, lineage: lin.child(slot, 0x5A), branch: id, t, turn, size, light });
    };
    for i in 0..pairs {
        let u = (i as f32 + 0.5) / pairs as f32;
        let t0 = bare + (1.0 - bare) * u;
        for side in [-1.0f32, 1.0] {
            let t = (t0 + side * 0.22 / pairs as f32 + r.range(-0.1, 0.1) / pairs as f32).clamp(0.03, 0.985);
            let (_, tan, _) = graph.branches.sample(id, t);
            let flat = Vec3::new(-tan.z, 0.0, tan.x).normalize_or(out);
            // Length left to the bough's own outline, so the fan narrows to its tip.
            let want = (b.len * (1.0 - t) * 0.62 + 0.24 * b.share).min(b.len * 0.42 + 0.16 * b.share).min(twig * 1.25) * r.range(0.82, 1.15);
            let aim = (tan * 0.72 + flat * side * r.range(0.70, 0.95) - Vec3::Y * (0.10 + 0.42 * old) * r.range(0.6, 1.3)).normalize();
            put(graph, TwigKind::Spray, i * 4 + u32::from(side > 0.0), t, crate::orient_twig(aim, Vec3::ZERO, r.range(-0.25, 0.25)), want / twig, r);
        }
        // Short shoots on the upper side, which hide the wood from above.
        if t0 > 0.12 && r.chance(0.75) {
            let t = (t0 + r.range(-0.3, 0.3) / pairs as f32).clamp(0.03, 0.97);
            let (_, tan, _) = graph.branches.sample(id, t);
            let flat = Vec3::new(-tan.z, 0.0, tan.x).normalize_or(out);
            let aim = (tan + flat * r.range(-0.40, 0.40) + Vec3::Y * r.range(0.12, 0.34)).normalize();
            put(graph, TwigKind::Spray, i * 4 + 0x4000, t, crate::orient_twig(aim, Vec3::ZERO, r.range(-0.4, 0.4)), (0.26 * b.share + 0.05 * b.len) * r.range(0.8, 1.2) / twig, r);
        }
        // Shoots hanging under the bough, longer on older ones.
        let hang = (0.35 + 0.60 * old) * b.mature;
        if r.chance(hang) {
            let t = (t0 + r.range(-0.3, 0.3) / pairs as f32).clamp(0.03, 0.95);
            let swing = Quat::from_rotation_y(r.range(0.0, TAU)) * Quat::from_rotation_x(std::f32::consts::PI - r.range(0.02, 0.30));
            put(graph, TwigKind::Hanging, i * 4 + 2, t, swing, ((0.45 + 0.75 * old) * r.range(0.7, 1.3)).min(0.35 + 0.25 * b.len), r);
        }
        // Cones ripen in the sunlit top, near the ends of the boughs.
        if b.mature > 0.6 && b.up > recipe.crown.needles.cones_from && t0 > 0.45 && r.chance(recipe.foliage.cone_chance * 0.6) {
            let down = if recipe.crown.needles.cone == sylva_core::ConeForm::Upright { 0.0 } else { std::f32::consts::PI };
            let turn = Quat::from_rotation_y(r.range(0.0, TAU)) * Quat::from_rotation_x(down - r.range(0.0, 0.2));
            put(graph, TwigKind::Fruiting, i * 4 + 3, t0, turn, 1.0, r);
        }
    }
    let (_, tan, _) = graph.branches.sample(id, 1.0);
    put(graph, TwigKind::Spray, 0xFFFF, 1.0, crate::orient_twig(tan, Vec3::ZERO, 0.0), (0.30 * b.share + 0.10 * b.len).min(twig) / twig, r);
}
