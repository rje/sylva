//! Whorled conifer solver generating iconic Norway Spruce (conical drooping spire)
//! and Scots Pine (tall bare reddish bole + flat-topped umbrella crown).

use crate::ortho_basis;
use glam::Vec3;
use sylva_core::{
    BoneId, BranchId, BranchRole, ConiferParams, LineageId, PlantGraph, ProtoId, Season,
    SpeciesRecipe,
};

pub fn grow_conifer(recipe: &SpeciesRecipe, seed: u64, age: f32, _season: Season) -> PlantGraph {
    let mut graph = PlantGraph {
        species_id: recipe.id.clone(),
        species_seed: seed,
        ..Default::default()
    };
    let root_lin = LineageId::root(seed);
    let mut rng = root_lin.rng(0xC041);

    let g = &recipe.growth;
    let cp = recipe.conifer.clone().unwrap_or(ConiferParams {
        whorl_tiers: 18,
        branches_per_whorl: 5,
        crown_shape: 1.0,
        droop_deg: 28.0,
        tip_upturn: 0.42,
        bare_lower_fraction: 0.14,
        dead_stub_count: 8,
    });

    let target_h = g.height * (0.42 + 0.58 * age);
    let crown_r = g.crown_radius * (0.42 + 0.58 * age);
    let lean = Vec3::from_array(g.trunk_lean);

    // 1. Tall central monopodial leader
    let trunk_segs = 20usize;
    let mut tpts = Vec::with_capacity(trunk_segs);
    let mut trads = Vec::with_capacity(trunk_segs);
    let mut tups = Vec::with_capacity(trunk_segs);
    let mut cur = Vec3::ZERO;
    let mut dir = (Vec3::Y + lean * 0.25).normalize();
    let dl = target_h / (trunk_segs - 1) as f32;
    let is_umbrella_trunk = cp.crown_shape < 0.6;
    for s in 0..trunk_segs {
        let t = s as f32 / (trunk_segs - 1) as f32;
        tpts.push(cur);
        // Taper the leader to a shoot instead of a blunt post.
        let tip = 1.0 - ((t - 0.80) / 0.20).clamp(0.0, 1.0) * 0.85;
        trads.push((g.trunk_radius * (1.0 - t * 0.90) * tip).max(0.008));
        tups.push(Vec3::Z);
        let wobble_amp = if is_umbrella_trunk && t > 0.25 {
            g.gnarl * (0.20 + 0.24 * (t - 0.25) / 0.75)
        } else {
            g.gnarl * 0.08
        };
        let sweep = if is_umbrella_trunk && t > 0.25 {
            Vec3::new((t * 3.8).sin() * 0.14, 0.0, (t * 2.9).cos() * 0.10)
        } else {
            Vec3::ZERO
        };
        let wobble = Vec3::new(rng.signed(), 0.0, rng.signed()) * wobble_amp + sweep;
        dir = (dir + wobble + Vec3::Y * if is_umbrella_trunk && t > 0.25 { 0.20 } else { 0.30 }).normalize();
        cur += dir * dl;
    }

    let trunk_id = graph.branches.push_branch(
        root_lin.child(0, 100),
        None,
        0.0,
        0,
        BranchRole::Trunk,
        age,
        1.0,
        1.0,
        &tpts,
        &trads,
        &tups,
    );

    crate::add_exposed_roots(&mut graph, recipe, root_lin, age);

    // 2. Deadwood stubs on bare lower bole (strictly below 55% of bare height for Scots Pine!)
    let bare_top = cp.bare_lower_fraction.clamp(0.05, 0.72);
    let stub_max_t = (bare_top * 0.55).max(0.15);
    for si in 0..cp.dead_stub_count {
        let t = rng.range(0.14, stub_max_t);
        let (p0, _, pr) = graph.branches.sample(trunk_id, t);
        let az = rng.range(0.0, std::f32::consts::TAU);
        let rad = Vec3::new(az.cos(), 0.0, az.sin());
        let stub_dir = (rad * 0.88 - Vec3::Y * rng.range(0.22, 0.58)).normalize();
        let stub_len = rng.range(0.14, 0.30);
        let spts = vec![
            p0 + rad * (pr * 0.25),
            p0 + rad * (pr * 0.25) + stub_dir * (stub_len * 0.50),
            p0 + rad * (pr * 0.25) + stub_dir * stub_len + Vec3::Y * rng.range(-0.06, 0.03),
        ];
        let srads = vec![(pr * 0.14).max(0.012), (pr * 0.08).max(0.006), 0.0025];
        let sups = vec![Vec3::Y; 3];
        let sbid = graph.branches.push_branch(
            root_lin.child(si + 1, 0xDEAD),
            Some(trunk_id),
            t,
            1,
            BranchRole::Deadwood,
            age,
            0.0,
            0.1,
            &spts,
            &srads,
            &sups,
        );
        graph.branches.dead[sbid.0 as usize] = true;
    }

    // 3. Tiered nodal whorls along live crown
    let is_umbrella = cp.crown_shape < 0.6;
    let is_cypress = cp.droop_deg < 0.0;
    let tiers = cp.whorl_tiers.max(4);
    let mut az_acc = rng.range(0.0, std::f32::consts::TAU);

    for ti in 0..tiers {
        let tf = ti as f32 / (tiers - 1).max(1) as f32; // 0 = bottom of crown, 1 = apex
        let top_t = if is_cypress { 0.995 } else { 0.985 };
        let trunk_t = (bare_top + (top_t - bare_top) * tf + rng.range(-0.012, 0.012))
            .clamp(bare_top, 0.995);

        // Crown radius envelope:
        // - droop_deg < 0.0 -> Italian Cypress tapered Mediterranean flame silhouette
        // - crown_shape ~= 1.0 -> Norway Spruce wide conical bottom tapering linearly to spire
        // - crown_shape ~= 0.35 -> Scots Pine irregular flat-topped umbrella cloud pads
        let env = if is_cypress {
            // Iconic Mediterranean fusiform flame: widest ~2.4m around 28-38% height, tapering continuously to sharp spire (ZERO pom-pom gap!)
            let belly = (tf * std::f32::consts::PI).sin().powf(0.58);
            let spire = (1.0 - tf * 0.90).powf(0.70);
            ((0.34 + 0.92 * belly) * spire).max(0.06)
        } else if is_umbrella {
            // Wide asymmetric flat-topped Scots Pine umbrella canopy
            if tf < 0.25 {
                0.78 + tf * 1.15
            } else {
                (1.26 - (tf - 0.50).abs() * 0.45).max(0.76)
            }
        } else {
            // Tighter upper 20% spire taper for classic alpine Norway Spruce apex
            let base_env = ((1.0 - tf * 0.96).powf(cp.crown_shape)).max(0.04);
            if tf > 0.78 {
                let st = (tf - 0.78) / 0.22;
                base_env * (1.0 - st * 0.48).max(0.28)
            } else {
                base_env
            }
        };

        let tier_branches = ((cp.branches_per_whorl as f32) + rng.range(-1.0, 1.0))
            .round()
            .clamp(2.0, 7.0) as u32;
        az_acc += 0.92 + rng.range(-0.34, 0.34); // Asymmetric organic whorl jitter (zero trident symmetry!)

        for bi in 0..tier_branches {
            let az = az_acc + (bi as f32 / tier_branches as f32) * std::f32::consts::TAU
                + rng.range(-0.22, 0.22);
            let radial = Vec3::new(az.cos(), 0.0, az.sin());
            let flute_asym = if is_cypress {
                let billow = 1.0 + (tf * 14.0).sin() * 0.16;
                (0.80 + 0.30 * ((az * 3.0 + tf * 5.2).sin() * 0.5 + 0.5)) * billow
            } else {
                1.0
            };
            let blen = if is_umbrella {
                // Balanced asymmetric mature Scots Pine boughs (avoid extreme goalpost outliers like SEED 9018)
                crown_r * env * flute_asym * rng.range(0.76, 1.18)
            } else {
                crown_r * env * flute_asym * rng.range(0.84, 1.20)
            };
            let blin = root_lin.child(ti * 10 + bi + 100, 0xC050);
            let mut brng = blin.rng(5);
            // Tighter vertical whorl grouping for Norway Spruce tiered layers (clear dark shadow gaps between tiers!)
            let t_jit = if !is_umbrella && !is_cypress { 0.004 } else { 0.010 };
            // Spruce also carries shorter branches between its whorls; without them the crown is a stack of plates.
            let between = !is_umbrella && !is_cypress && bi > 0 && brng.chance(0.42);
            let spread = if between { (top_t - bare_top) / tiers as f32 * brng.range(0.25, 0.75) } else { 0.0 };
            let blen = if between { blen * brng.range(0.58, 0.88) } else { blen };
            let actual_t = (trunk_t + spread + brng.range(-t_jit, t_jit)).clamp(bare_top, 0.99);
            let (p0_b, _, pr_b) = graph.branches.sample(trunk_id, actual_t);

            // Launch outward horizontally before parabolic droop (or clean outward exit -> Tuscan flame ascent for cypress!)
            let droop = if is_cypress {
                let up_deg = 26.0 + tf * 22.0;
                -up_deg.to_radians()
            } else {
                cp.droop_deg.to_radians() * (0.58 - tf * 0.44)
            };
            let mut cur_p = if is_cypress {
                p0_b + radial * (pr_b * 0.72)
            } else {
                p0_b
            };
            let vert_y = if is_cypress {
                -droop.sin()
            } else if is_umbrella {
                -droop.sin().max(0.08)
            } else {
                // Spruce: launch gently horizontal (never plunging downward onto soil!)
                -droop.sin().clamp(-0.08, 0.14)
            };
            let mut cur_d = if is_cypress {
                // Launch outward past bare bole wall before bending steeply upward (ZERO trunk-piercing shards!)
                (radial * 0.82 + Vec3::Y * 0.57).normalize()
            } else {
                (radial * droop.cos() + Vec3::Y * vert_y).normalize()
            };
            if is_umbrella {
                // Organic gently-arching mature Scots Pine umbrella boughs (zero V-funnel, zero 90° sticks!)
                let up_bias = brng.range(0.08, 0.22) + tf * 0.10;
                cur_d = (radial * 0.96 + Vec3::Y * up_bias).normalize();
            }

            let segs = if is_umbrella { 9usize } else { 10usize };
            let dl = blen / (segs - 1) as f32;
            let mut bpts = Vec::with_capacity(segs);
            let mut brads = Vec::with_capacity(segs);
            let mut bups = Vec::with_capacity(segs);
            let start_r = (0.036 + 0.068 * env * (1.0 - tf * 0.42)).min(g.trunk_radius * if is_cypress { 0.30 } else { 0.44 });

            for s in 0..segs {
                let st = s as f32 / (segs - 1) as f32;
                let min_bough_y = if !is_umbrella && !is_cypress { 1.65 } else { 0.38 };
                cur_p.y = cur_p.y.max(min_bough_y);
                bpts.push(cur_p);
                brads.push((start_r * (1.0 - st * 0.76)).max(0.009));
                bups.push(Vec3::Y);
                if s + 1 < segs {
                    let gnarl = brng.unit_vec3() * (g.gnarl * if is_umbrella { 0.38 } else { 0.10 });
                    let sag_to_upturn = if is_umbrella {
                        // Gently arch upward off trunk then level outward into broad mature Scots Pine cloud pads
                        Vec3::Y * (if st < 0.45 { 0.05 } else { -0.05 })
                    } else if is_cypress {
                        // Launch outward for segs 0..2, then bend smoothly upward into fastigiate Tuscan flame
                        if s < 2 {
                            Vec3::Y * 0.14
                        } else {
                            Vec3::Y * (0.48 + 0.52 * st + 0.18 * tf)
                        }
                    } else if st < 0.52 {
                        // Gentle alpine spruce bow creating clean tier bays without dragging limbs into dirt!
                        -Vec3::Y * (0.14 * (1.0 - tf * 0.75) * (1.0 - st * 0.65))
                    } else {
                        // Signature upturned sweeping alpine Norway Spruce bough tips
                        Vec3::Y * cp.tip_upturn * (0.95 + 1.35 * (st - 0.52))
                    };
                    cur_d = (cur_d + gnarl + sag_to_upturn * 0.36).normalize();
                    cur_p += cur_d * dl;
                }
            }

            let bid = graph.branches.push_branch(
                blin,
                Some(trunk_id),
                actual_t,
                1,
                BranchRole::Bough,
                age,
                1.0 - 0.3 * tf,
                (0.45 + 0.55 * tf).clamp(0.15, 1.0),
                &bpts,
                &brads,
                &bups,
            );

            // Secondary lateral sub-branches (create lush layered spruce skirts, pine pads & fastigiate cypress)
            let sub_pairs = if is_umbrella {
                brng.range_u32(3, 5)
            } else if is_cypress {
                brng.range_u32(2, 3)
            } else {
                ((2.0 + 3.0 * env).round() as u32).clamp(1, 5)
            };
            for sp in 0..sub_pairs {
                // Start lateral twigs past inner bole (and even farther out on lowest 2 spruce tiers for clean BL cutaway!)
                let frac_lo = if is_umbrella {
                    0.28
                } else if !is_cypress {
                    // Keep lower spruce boughs clothed in needles (ZERO naked tentacle arms!)
                    0.28
                } else {
                    0.36
                };
                let frac = frac_lo + (0.92 - frac_lo) * (sp as f32 / sub_pairs.max(1) as f32);
                let (lp, ltan, lrad) = graph.branches.sample(bid, frac);
                let (u, _v) = ortho_basis(ltan);
                let side_base = Vec3::new(-ltan.z, 0.0, ltan.x).normalize_or(u);

                for side in [-1.0f32, 1.0f32] {
                    let slin = blin.child(sp * 2 + if side < 0.0 { 0 } else { 1 }, 0xC060);
                    let mut srng = slin.rng(9);
                    let slen = blen * (0.40 - 0.18 * frac) * srng.range(0.75, 1.22);
                    if slen < 0.16 {
                        continue;
                    }
                    let sdir = if is_cypress {
                        // Steeply ascending fastigiate cypress shoots (ZERO horizontal barbed-wire twigs!)
                        (ltan * 0.45 + side_base * (side * srng.range(0.24, 0.42)) + Vec3::Y * (0.85 + 0.25 * tf)).normalize()
                    } else if is_umbrella {
                        // Natural forward-and-upward Scots Pine secondary twigs (ZERO 90° T-intersections!)
                        (ltan * 0.72 + side_base * (side * srng.range(0.38, 0.62)) + Vec3::Y * srng.range(0.18, 0.34)).normalize()
                    } else {
                        (ltan * 0.65 + side_base * (side * srng.range(0.52, 0.80)) - Vec3::Y * (0.28 * (1.0 - tf * 0.7))).normalize()
                    };
                    let s_segs = 4usize;
                    let sdl = slen / (s_segs - 1) as f32;
                    let mut spts = Vec::with_capacity(s_segs);
                    let mut srads = Vec::with_capacity(s_segs);
                    let mut sups = Vec::with_capacity(s_segs);
                    let mut sp_cur = lp;
                    let mut sd_cur = sdir;
                    for k in 0..s_segs {
                        let kt = k as f32 / (s_segs - 1) as f32;
                        let min_y_tw = if !is_umbrella && !is_cypress { 1.50 } else { 0.38 };
                        sp_cur.y = sp_cur.y.max(min_y_tw);
                        spts.push(sp_cur);
                        srads.push((lrad * 0.55 * (1.0 - kt * 0.68)).max(0.005));
                        sups.push(Vec3::Y);
                        if k + 1 < s_segs {
                            let y_lift = if is_cypress {
                                0.32
                            } else if is_umbrella {
                                0.08
                            } else {
                                -0.10 + kt * 0.28
                            };
                            sd_cur = (sd_cur
                                + srng.unit_vec3() * (g.gnarl * 0.14)
                                + Vec3::Y * y_lift)
                            .normalize();
                            sp_cur += sd_cur * sdl;
                        }
                    }
                    graph.branches.push_branch(
                        slin,
                        Some(bid),
                        frac,
                        2,
                        BranchRole::Twig,
                        age * 0.65,
                        0.75,
                        (0.35 + 0.65 * tf).clamp(0.15, 1.0),
                        &spts,
                        &srads,
                        &sups,
                    );
                }
            }
        }
    }

    // Terminal upright apex spray cluster for fastigiate cypress so silhouette tapers cleanly to a living flame tip!
    if is_cypress {
        let (apex_p, apex_t, apex_r) = graph.branches.sample(trunk_id, 0.995);
        for ai in 0..3u32 {
            let az = ai as f32 * (std::f32::consts::TAU / 3.0) + rng.range(-0.2, 0.2);
            let rad = Vec3::new(az.cos(), 0.0, az.sin()) * 0.16;
            let adir = (apex_t + rad + Vec3::Y * 0.45).normalize();
            let alen = rng.range(0.35, 0.55);
            let apts = [apex_p, apex_p + adir * (alen * 0.55), apex_p + adir * alen];
            let arads = [(apex_r * 0.65).max(0.010), 0.006, 0.003];
            graph.branches.push_branch(
                root_lin.child(9000 + ai, 0xC099),
                Some(trunk_id),
                0.995,
                2,
                BranchRole::Twig,
                age * 0.5,
                0.95,
                1.0,
                &apts,
                &arads,
                &[Vec3::Z; 3],
            );
        }
    }

    graph
}

/// Scatter opaque 3D needle spray prototypes along conifer twigs and bough tips.
pub fn populate_conifer_organs(
    graph: &mut PlantGraph,
    recipe: &SpeciesRecipe,
    seed: u64,
    season: Season,
) {
    let density = recipe.foliage.effective_density(season);
    if density <= 0.01 || graph.prototypes.is_empty() {
        return;
    }
    let proto_count = graph.prototypes.len();
    let twig_scale = recipe.foliage.twig_length.clamp(0.35, 2.2);
    let root_lin = LineageId::root(seed);
    let is_umbrella = recipe.conifer.as_ref().map(|c| c.crown_shape < 0.6).unwrap_or(false);

    let bcount = graph.branches.len();
    for i in 0..bcount {
        let bid = BranchId(i as u32);
        let order = graph.branches.order[i];
        let is_leader = i == 0 && !is_umbrella;
        if graph.branches.dead[i] || (order == 0 && !is_leader) || graph.branches.role[i] == BranchRole::Root {
            continue;
        }
        let lin = graph.branches.lineage[i];
        let mut rng = lin.rng(0xC077);
        let light = graph.branches.light_score[i];

        // Scots pine concentrates lush sprays on outer terminal pads (leaving inner red limbs clean!);
        // spruce arranges dense layered sweeps along outer whorls
        let (t_start, count) = if is_leader {
            // Clothe the top of the leader so the crown ends in a living spire.
            (0.90, 14)
        } else if order == 1 {
            if is_umbrella {
                (0.76f32, ((3.2 * density).round() as usize).max(2))
            } else {
                (0.26f32, ((5.4 * density).round() as usize).max(3))
            }
        } else {
            (if is_umbrella { 0.48 } else { 0.20 }, ((if is_umbrella { 5.2 } else { 4.0 } * density).round() as usize).max(2))
        };

        for s in 0..count {
            let t = (t_start + (1.0 - t_start) * (s as f32 / count.max(1) as f32) + rng.range(-0.04, 0.04))
                .clamp(0.08, 1.0);
            let (pos, tan, _) = graph.branches.sample(bid, t);

            let aim = if is_leader {
                let a = s as f32 * 2.399_963;
                let k = 0.9 * (1.0 - s as f32 / count as f32);
                (Vec3::Y + Vec3::new(a.cos(), 0.0, a.sin()) * k).normalize()
            } else if is_umbrella {
                (tan * 0.52 + Vec3::Y * 0.58 + rng.unit_vec3() * 0.25).normalize()
            } else {
                (tan * 0.78 - Vec3::Y * 0.18 + Vec3::Y * (0.28 * t) + rng.unit_vec3() * 0.18).normalize()
            };
            let outward = Vec3::new(pos.x, 0.0, pos.z).normalize_or_zero();
            let orient = crate::orient_twig(aim, outward, rng.range(-0.35, 0.35));

            let sc = twig_scale * rng.range(0.80, 1.24) * (0.78 + 0.30 * light) 
                * if is_umbrella {
                    1.0
                } else {
                    // Shorter shoots towards the apex: the crown narrows to a spire instead of a brush.
                    let h = (pos.y / graph.branches.points(BranchId(0)).last().map_or(1.0, |p| p.y.max(0.1))).clamp(0.0, 1.0);
                    1.0 - 0.62 * ((h - 0.62) / 0.38).clamp(0.0, 1.0)
                };
            let scale = Vec3::new(sc, sc * rng.range(0.92, 1.15), sc);

            let bucket = ((light * (proto_count - 1) as f32) + rng.range(-2.5, 2.5))
                .round()
                .clamp(0.0, (proto_count - 1) as f32) as u16;
            let occ_rank = (0.5 * light + 0.5 * t).clamp(0.0, 1.0);
            let phase = root_lin.child(i as u32 * 17 + s as u32, 0xBEEF).rng(1).next_f32()
                * std::f32::consts::TAU;

            graph.organs.push(
                lin.child(s as u32, 0xC088),
                ProtoId(bucket),
                bid,
                t,
                pos,
                orient,
                scale,
                0.85,
                rng.range(0.0, 1.0),
                phase,
                occ_rank,
                BoneId::INVALID,
            );
        }
    }
}
