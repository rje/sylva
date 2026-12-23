pub mod conifer;
pub mod decurrent;
pub mod edits;
pub mod excurrent;
pub mod palubicki;
mod parts;
pub mod pipe_model;
pub mod skeleton;
pub mod voxel_light;
pub mod weber_penn;

use sylva_core::{
    GrowthSolver, LineageId, PlantGraph, PrototypeSpec, ProtoId, Season, SpeciesRecipe,
};

/// Size of a tree of this age as a share of the recipe's: fast at first, slower later.
pub(crate) fn grown(age: f32) -> f32 {
    if age < 0.25 { age * 2.05 } else { 0.35 + 0.65 * age }
}

/// Twig length of a tree that has reached `grown`, as a share of the recipe's.
pub(crate) fn twig_share(grown: f32) -> f32 {
    (grown * 1.6).sqrt().clamp(0.18, 1.0)
}

/// Build a deterministic `PlantGraph` from a `SpeciesRecipe` and seed.
pub fn grow_plant(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season) -> PlantGraph {
    // Only the newer solvers know what a sapling looks like.
    let least = if matches!(recipe.solver, GrowthSolver::Excurrent | GrowthSolver::Decurrent) { 0.01 } else { 0.2 };
    let age = age.clamp(least, 1.5);
    let mut graph = match recipe.solver {
        GrowthSolver::PalubickiSelfOrg => palubicki::grow_broadleaf(recipe, seed, age, season),
        GrowthSolver::ConiferWhorled => conifer::grow_conifer(recipe, seed, age, season),
        GrowthSolver::WeberPenn => weber_penn::grow_weber_penn(recipe, seed, age, season),
        // These two place their own twigs and set their own thickness.
        GrowthSolver::Excurrent => return finish(excurrent::grow(recipe, seed, age), recipe),
        GrowthSolver::Decurrent => return finish(decurrent::grow(recipe, seed, age), recipe),
        // Specialized non-tree solvers are built directly in `sylva_mesh::families`.
        _ => {
            return PlantGraph {
                species_id: recipe.id.clone(),
                species_seed: seed,
                ..Default::default()
            };
        }
    };

    // Populate Synthetic Silviculture prototype descriptor buckets
    let proto_count = recipe.foliage.prototype_count.clamp(4, 32);
    let root_lineage = LineageId::root(seed);
    graph.prototypes.clear();
    for i in 0..proto_count {
        let frac = if proto_count > 1 {
            i as f32 / (proto_count - 1) as f32
        } else {
            0.5
        };
        let mut r = root_lineage.child(i as u32, 0x517C_C1B7_2722_0A95).rng(7);
        graph.prototypes.push(PrototypeSpec {
            id: ProtoId(i),
            name: format!("Twig_{i:02}"),
            light_exposure: frac,
            vigor: r.range(0.45, 1.0),
            droop: r.range(0.0, 1.0),
            seed: root_lineage.child(i as u32, 0xD6E8_FEB8_6659_FD93).0,
            kind: Default::default(),
        });
    }

    // Apply Pipe Model radius scaling & organic tip/base clamping
    pipe_model::apply_pipe_model(&mut graph, recipe);

    // Scatter foliage/shoot prototype instances onto terminal branches
    match recipe.solver {
        GrowthSolver::PalubickiSelfOrg | GrowthSolver::WeberPenn => {
            palubicki::populate_broadleaf_organs(&mut graph, recipe, seed, season);
        }
        GrowthSolver::ConiferWhorled => {
            conifer::populate_conifer_organs(&mut graph, recipe, seed, season);
        }
        _ => {}
    }

    // Quantile-balance `organ.proto_id` evenly across active prototypes so every module gets ~5-10% share
    // (eliminating 70x skew on Twig_00/Twig_01 while preserving deterministic spatial coherence!).
    if !graph.organs.is_empty() && graph.prototypes.len() > 1 {
        let p_n = graph.prototypes.len();
        let o_n = graph.organs.len();
        let mut order: Vec<usize> = (0..o_n).collect();
        order.sort_by(|&a, &b| {
            graph.organs.occlusion_rank[a]
                .partial_cmp(&graph.organs.occlusion_rank[b])
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| graph.organs.lineage[a].0.cmp(&graph.organs.lineage[b].0))
        });
        for (rank, &oi) in order.iter().enumerate() {
            let base = (rank * p_n) / o_n;
            let jitter = ((graph.organs.lineage[oi].0.wrapping_mul(0x9E37_79B9) >> 29) as isize) % 3 - 1;
            let bucket = (base as isize + jitter).clamp(0, (p_n - 1) as isize) as u16;
            graph.organs.proto_id[oi] = ProtoId(bucket);
        }
    }

    // Prune any unreferenced prototypes & densely remap `organ.proto_id` (0 unused protos in USD!)
    if !graph.organs.is_empty() && !graph.prototypes.is_empty() {
        let mut used = vec![false; graph.prototypes.len()];
        for &pid in &graph.organs.proto_id {
            if let Some(u) = used.get_mut(pid.0 as usize) {
                *u = true;
            }
        }
        let mut remap = vec![ProtoId(0); graph.prototypes.len()];
        let mut kept = Vec::with_capacity(graph.prototypes.len());
        for (old_idx, mut spec) in graph.prototypes.drain(..).enumerate() {
            if used[old_idx] {
                let new_id = ProtoId(kept.len() as u16);
                remap[old_idx] = new_id;
                spec.id = new_id;
                spec.name = format!("Twig_{:02}", kept.len());
                kept.push(spec);
            }
        }
        if !kept.is_empty() {
            for pid in &mut graph.organs.proto_id {
                if let Some(&ni) = remap.get(pid.0 as usize) {
                    *pid = ni;
                }
            }
            graph.prototypes = kept;
        }
    }

    finish(graph, recipe)
}

/// The steps every tree shares once it has branches and twigs.
fn finish(mut graph: PlantGraph, recipe: &SpeciesRecipe) -> PlantGraph {
    // Compute bounds BEFORE declarative `[[edits]]` so PrunePlane / ForceVolume cut at true tree height!
    graph.recompute_bounds();
    graph.unpruned_height = graph.height();
    edits::apply_edits(&mut graph, recipe);

    // Recompute final bounds after edits, then build `UsdSkel` rig
    graph.recompute_bounds();
    // Normalize organ `occlusion_rank` smoothly across [0.05, 0.98] by crown radius & light exposure
    // so inner shaded foliage is pruned FIRST during LOD solving and diagnostic light slices show rich contrast!
    if !graph.organs.is_empty() {
        let bmin = graph.bounds_min;
        let bmax = graph.bounds_max;
        let center = (bmin + bmax) * 0.5;
        let half = ((bmax - bmin) * 0.5).max(glam::Vec3::splat(0.25));
        for i in 0..graph.organs.len() {
            let p = graph.organs.position[i];
            let norm_r = ((p - center) / half).length().clamp(0.0, 1.25) / 1.25;
            let prev = graph.organs.occlusion_rank[i].clamp(0.0, 1.0);
            graph.organs.occlusion_rank[i] = (norm_r * 0.65 + prev * 0.35).clamp(0.05, 0.98);
        }
    }
    skeleton::build_skeleton_rig(&mut graph, recipe);
    graph
}

/// Deterministic helper: orthonormal basis around unit axis `dir`.
#[inline]
/// Orient a twig along `aim` with its upper side (`+Z`) turned towards the sky and out of the crown.
pub fn orient_twig(aim: glam::Vec3, outward: glam::Vec3, roll: f32) -> glam::Quat {
    let light = glam::Vec3::Y + outward * 0.45;
    let z = (light - aim * light.dot(aim)).normalize_or(aim.any_orthonormal_vector());
    let q = glam::Quat::from_mat3(&glam::Mat3::from_cols(aim.cross(z), aim, z));
    glam::Quat::from_axis_angle(aim, roll) * q
}

pub fn ortho_basis(dir: glam::Vec3) -> (glam::Vec3, glam::Vec3) {
    let ref_v = if dir.y.abs() < 0.9 {
        glam::Vec3::Y
    } else {
        glam::Vec3::X
    };
    let u = dir.cross(ref_v).normalize_or(glam::Vec3::X);
    let v = dir.cross(u).normalize_or(glam::Vec3::Z);
    (u, v)
}

/// Append natural exposed root tendrils radiating from the trunk base into the ground.
pub fn add_exposed_roots(graph: &mut PlantGraph, recipe: &SpeciesRecipe, root_lineage: LineageId, age: f32) {
    let count = recipe.growth.exposed_roots;
    if count == 0 {
        return;
    }
    let trunk_r = recipe.growth.trunk_radius * (0.45 + 0.55 * age);
    let mut rng = root_lineage.rng(0x9007);
    let mut ang_cursor = rng.range(0.0, std::f32::consts::TAU);
    for i in 0..count {
        // Asymmetric organic spacing & varied surface-riding lengths (kills flat Y=0 chopped skirts!)
        let step_a = (std::f32::consts::TAU / count as f32) * rng.range(0.58, 1.42);
        ang_cursor += step_a;
        let base_ang = ang_cursor;
        let dir_h = glam::Vec3::new(base_ang.cos(), 0.0, base_ang.sin());
        let is_broad = matches!(
            recipe.id.as_str(),
            "english_oak" | "weeping_willow" | "olive_tree" | "japanese_maple"
        );
        let len_mul = if is_broad {
            rng.range(2.3, 4.0)
        } else {
            rng.range(1.7, 2.9)
        };
        let len = (trunk_r * len_mul).max(0.55);
        let flare_scale = (recipe.growth.root_flare / 0.65).clamp(0.45, 1.22);
        let start_y = trunk_r * rng.range(1.15, 1.75) * flare_scale;
        let steps = 16;
        let mut pts = Vec::with_capacity(steps);
        let mut rads = Vec::with_capacity(steps);
        let mut ups = Vec::with_capacity(steps);
        let mut r_rng = root_lineage.child(i, 0x7001).rng(3);
        let root_r0 = trunk_r * r_rng.range(0.28, 0.46) * flare_scale.sqrt();
        let side = glam::Vec3::new(-dir_h.z, 0.0, dir_h.x);
        let phase = r_rng.range(-1.4, 1.4);
        let sway_amp = trunk_r * r_rng.range(0.36, 0.85);
        let kink_freq = r_rng.range(3.8, 7.2);

        // Sweep sinuous buttress visibly along soil surface (t=0..0.78), then dip cleanly below Y=0!
        for s in 0..steps {
            let t = s as f32 / (steps - 1) as f32;
            let out_dist = trunk_r * 0.55 + t.powf(0.88) * len;
            let wiggle = side * ((t * kink_freq + phase).sin() * sway_amp * t);
            let knob = ((t * 9.5 + phase).cos() * 0.045 * (1.0 - t)).max(-0.015);
            // Roots enter the soil while still thick: the axis sinks steadily past y = 0, so the visible part
            // narrows to a point where a round root meets flat ground, with no thin free-floating tips.
            let r_t = (root_r0 * (1.0 - t).powf(0.75) * (1.0 + knob * 1.1)).max(root_r0 * 0.42).max(0.035);
            let ride = 0.35 - 1.75 * t.powf(1.4);
            let y = ride * r_t + (start_y - 0.35 * root_r0) * (1.0 - t).powf(3.2) + knob * trunk_r;
            let p = dir_h * out_dist + wiggle + glam::Vec3::Y * y;
            pts.push(p);
            rads.push(r_t);
            ups.push(glam::Vec3::Y);
        }

        let main_root_id = graph.branches.push_branch(
            root_lineage.child(i, 0x7002),
            Some(sylva_core::BranchId(0)),
            0.0,
            1,
            sylva_core::BranchRole::Root,
            age,
            0.5,
            0.2,
            &pts,
            &rads,
            &ups,
        );

        // Short flanking secondary root spur on alternating roots for organic asymmetry
        if i % 2 == 0 {
            let fork_i = 5usize;
            let fp = pts[fork_i];
            let fr0 = (rads[fork_i] * 0.72).max(0.022);
            let spur_sign = if (i / 2) % 2 == 0 { 1.0f32 } else { -1.0f32 };
            let spur_ang = base_ang + spur_sign * r_rng.range(0.45, 0.78);
            let s_dir = glam::Vec3::new(spur_ang.cos(), 0.0, spur_ang.sin());
            let s_side = glam::Vec3::new(-s_dir.z, 0.0, s_dir.x);
            let s_len = (len * r_rng.range(0.32, 0.48)).max(0.28);
            let mut s_pts = Vec::with_capacity(8);
            let mut s_rads = Vec::with_capacity(8);
            let mut s_ups = Vec::with_capacity(8);
            for k in 0..8 {
                let u = k as f32 / 7.0;
                let w = s_side * ((u * 4.5 + phase).sin() * fr0 * 1.2 * u);
                let sr = (fr0 * (1.0 - u * 0.5)).max(0.035);
                let sy = fp.y * (1.0 - u).powi(2) + sr * (0.2 * u - 1.6 * u * u);
                s_pts.push(glam::Vec3::new(fp.x, 0.0, fp.z) + s_dir * (s_len * u) + w + glam::Vec3::Y * sy);
                s_rads.push(sr);
                s_ups.push(glam::Vec3::Y);
            }
            graph.branches.push_branch(
                root_lineage.child(i, 0x7003),
                Some(main_root_id),
                fork_i as f32 / (steps - 1) as f32,
                2,
                sylva_core::BranchRole::Root,
                age * 0.8,
                0.35,
                0.15,
                &s_pts,
                &s_rads,
                &s_ups,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sylva_core::{BarkParams, BarkStyle, FoliageParams, GrowthParams, LeafShape};

    fn test_recipe(solver: GrowthSolver) -> SpeciesRecipe {
        SpeciesRecipe {
            id: "test".into(),
            display_name: "Test".into(),
            family: "broadleaf".into(),
            solver,
            default_seed: 42,
            age: 1.0,
            season: Season::Summer,
            style: Default::default(),
            target: Default::default(),
            growth: GrowthParams {
                height: 12.0, crown_radius: 5.0, crown_base: 0.3, trunk_radius: 0.45,
                pipe_exponent: 2.25, root_flare: 0.4, flare_lobes: 6, apical_dominance: 0.5,
                phototropism: 0.35, gravitropism: 0.12, gnarl: 0.4, branch_angle_deg: 46.0,
                branch_angle_var_deg: 12.0, epochs: 8, max_branches: 160, max_order: 4,
                self_prune_light: 0.2, trunk_lean: [0.0; 3], pendulous_whips: 0.0,
                whip_length: 3.0, exposed_roots: 4,
            },
            bark: BarkParams {
                style: BarkStyle::FurrowedOak, base_color: [0.2, 0.16, 0.12],
                crevice_color: [0.07, 0.06, 0.04], upper_color: [0.23, 0.19, 0.15],
                upper_transition_t: 0.5, roughness: 0.9, displacement_amp: 0.02,
                displacement_freq: 10.0, base_moss: 0.2,
            },
            foliage: FoliageParams {
                leaf_shape: LeafShape::OakLobed, deciduous: true, prototype_count: 12,
                leaves_per_prototype: 24, leaf_length: 0.14, leaf_width: 0.09,
                twig_length: 1.1, twig_color: None, canopy_density: 1.0, summer_color: [0.18, 0.32, 0.09],
                spring_color: [0.35, 0.5, 0.15], autumn_color: [0.55, 0.28, 0.08],
                sss_color: [0.4, 0.6, 0.15], roughness: 0.45, cone_chance: 0.0,
            },
            conifer: None,
            variant: None,
            accent_color: None,
            accent_roughness: 0.72,
            variation: 1.0,
            individuals: Default::default(),
            authored_seed: None,
            edits: vec![],
        }
    }

    #[test]
    fn voxel_light_attenuates_under_shadow() {
        let mut g = voxel_light::VoxelLightGrid::new(
            24,
            glam::Vec3::new(-4.0, 0.0, -4.0),
            glam::Vec3::new(4.0, 8.0, 4.0),
        );
        let clear = g.light_at(glam::Vec3::new(0.0, 4.0, 0.0));
        g.deposit_shadow(glam::Vec3::new(0.0, 5.5, 0.0), 1.5);
        let shaded = g.light_at(glam::Vec3::new(0.0, 4.0, 0.0));
        assert!(shaded < clear);
        assert!((clear - 1.0).abs() < 1e-4);
    }

    #[test]
    fn pipe_model_trunk_tapers_monotonically() {
        let r = test_recipe(GrowthSolver::PalubickiSelfOrg);
        let g = grow_plant(&r, 123, 1.0, Season::Summer);
        let trunk_rads = g.branches.radii(sylva_core::BranchId(0));
        assert!(trunk_rads.len() >= 4);
        assert!(trunk_rads[0] > *trunk_rads.last().unwrap());
    }

    #[test]
    fn growth_is_deterministic_across_seeds_and_runs() {
        let r = test_recipe(GrowthSolver::PalubickiSelfOrg);
        let a = grow_plant(&r, 77, 1.0, Season::Summer);
        let b = grow_plant(&r, 77, 1.0, Season::Summer);
        assert_eq!(a.branches.pos.len(), b.branches.pos.len());
        assert_eq!(a.organs.len(), b.organs.len());
        for (p, q) in a.branches.pos.iter().zip(b.branches.pos.iter()) {
            assert_eq!(
                (p.x.to_bits(), p.y.to_bits(), p.z.to_bits()),
                (q.x.to_bits(), q.y.to_bits(), q.z.to_bits())
            );
        }
    }

    #[test]
    fn all_child_branches_attach_tightly_to_parent() {
        let r = test_recipe(GrowthSolver::PalubickiSelfOrg);
        for seed in [42u64, 4201, 4218, 4302, 4974] {
            let g = grow_plant(&r, seed, 1.0, Season::Winter);
            for i in 1..g.branches.len() {
                let bid = sylva_core::BranchId(i as u32);
                if g.branches.role[i] == sylva_core::BranchRole::Root {
                    continue;
                }
                let Some(parent) = g.branches.parent[i] else { continue };
                let (expected, _, _) = g.branches.sample(parent, g.branches.parent_t[i]);
                let actual = g.branches.points(bid)[0];
                let gap = (actual - expected).length();
                assert!(
                    gap < 0.08,
                    "seed {seed} branch {i} detached from parent {:?} by {gap:.3}m!",
                    parent
                );
            }
        }
    }

    #[test]
    fn skeleton_rig_has_bounded_bones_and_valid_physics() {
        let r = test_recipe(GrowthSolver::PalubickiSelfOrg);
        let g = grow_plant(&r, 4201, 1.0, Season::Summer);
        assert!(g.skeleton.len() >= 12 && g.skeleton.len() <= 96, "bone count = {}", g.skeleton.len());
        assert_eq!(g.skeleton.parents[0], -1);
        assert!(g.skeleton.mass_kg[0] > 0.0);
        assert!(g.skeleton.wind_area_m2[0] > 0.0);
    }

    #[test]
    fn prune_plane_edit_reduces_foliage_and_marks_dead() {
        let mut r = test_recipe(GrowthSolver::PalubickiSelfOrg);
        let full = grow_plant(&r, 4201, 1.0, Season::Summer);
        r.edits.push(sylva_core::EditOp::PrunePlane {
            lineage: "0".into(),
            t: 0.55,
            plane_normal: [0.0, 1.0, 0.0],
            spawn_regrowth: true,
            emit_debris: false,
        });
        let pruned = grow_plant(&r, 4201, 1.0, Season::Summer);
        assert!(pruned.organs.len() < full.organs.len());
        assert!(pruned.branches.dead.iter().any(|&d| d));
    }

    #[test]
    fn prune_plane_at_mid_height_preserves_lower_canopy_and_regrowth() {
        let mut r = test_recipe(GrowthSolver::PalubickiSelfOrg);
        let full = grow_plant(&r, 4201, 1.0, Season::Summer);
        let pre_h = full.height();
        let cut_y = full.bounds_min.y + pre_h * 0.62;
        r.edits.push(sylva_core::EditOp::PrunePlane {
            lineage: "0".into(),
            t: 0.62,
            plane_normal: [0.0, 1.0, 0.0],
            spawn_regrowth: true,
            emit_debris: true,
        });
        let pruned = grow_plant(&r, 4201, 1.0, Season::Summer);
        assert!(
            pruned.organs.len() >= 48 && pruned.organs.len() < full.organs.len(),
            "expected lower canopy + regrowth preserved (between 48 and {}), got {}",
            full.organs.len(),
            pruned.organs.len()
        );
        assert!(
            pruned.skeleton.len() > 16,
            "expected rich surviving skeleton (>16 bones), got {}",
            pruned.skeleton.len()
        );
        assert!(
            pruned.branches.severed.iter().any(|&s| s),
            "expected at least one branch marked severed by PrunePlane"
        );
        let mut max_alive_y = 0.0f32;
        for i in 1..pruned.branches.len() {
            if !pruned.branches.severed[i] && pruned.branches.role[i] != sylva_core::BranchRole::Root {
                for &p in pruned.branches.points(sylva_core::BranchId(i as u32)) {
                    max_alive_y = max_alive_y.max(p.y);
                }
            }
        }
        assert!(
            max_alive_y <= cut_y + 0.35,
            "surviving branch poked above prune plane: max_alive_y={max_alive_y:.2} > cut_y+0.35={:.2}",
            cut_y + 0.35
        );
    }
}
