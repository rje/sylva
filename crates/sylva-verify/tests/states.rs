//! Stump, felled, dead and snowy plants.

use glam::{IVec3, Vec3};
use std::collections::HashMap;
use sylva_core::{GeneratedAsset, MeshData, PlantState, Season};
use sylva_mesh::MeshOptions;

fn plant(id: &str, state: PlantState, lods: bool) -> GeneratedAsset {
    let r = sylva_species::load_builtin(id).unwrap().in_state(state).unwrap();
    let opts = MeshOptions::hero_with_tex(64);
    sylva_verify::generate_as(&r, r.default_seed, Season::Summer, if lods { opts } else { opts.without_lods() })
}

/// Places of edges that have a triangle on one side only.
fn open_edges(m: &MeshData) -> Vec<Vec3> {
    let key = |i: u32| -> IVec3 { (m.positions[i as usize] * 5e3).round().as_ivec3() };
    let mut sides: HashMap<[[i32; 3]; 2], (i32, Vec3)> = HashMap::new();
    for t in m.indices.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (key(t[k]).to_array(), key(t[(k + 1) % 3]).to_array());
            if a != b {
                sides.entry([a.min(b), a.max(b)]).or_insert((0, m.positions[t[k] as usize])).0 += if a < b { 1 } else { -1 };
            }
        }
    }
    sides.into_values().filter(|(n, _)| *n != 0).map(|(_, p)| p).collect()
}

#[test]
fn a_stump_has_a_closed_face_and_nothing_above_it() {
    for id in ["japanese_maple", "norway_spruce", "coconut_palm"] {
        let a = plant(id, PlantState::Stump, true);
        let (_, hi) = a.drawn_bounds();
        assert!((0.15..1.6).contains(&hi.y), "{id}: {} m high", hi.y);
        assert!(a.graph.organs.is_empty() && a.wind.is_still(), "{id}");
        let m = &a.skeleton_mesh;
        let cut = a.graph.standing.as_ref().unwrap().cut;
        let face: Vec<usize> = (0..m.positions.len()).filter(|&i| m.mat_ids[i] == 2).collect();
        assert!(face.len() > 200, "{id}: no face");
        for &i in &face {
            assert!((m.positions[i] - cut.at).dot(cut.normal).abs() < 1e-3 && m.normals[i].dot(cut.normal) > 0.99, "{id}: the face is not flat");
        }
        let near = open_edges(m).iter().filter(|p| (**p - cut.at).dot(cut.normal).abs() < 0.02).count();
        assert_eq!(near, 0, "{id}: open edges round the cut");
        // The tips of low limbs went with their tree.
        let body = m.positions.iter().map(|p| Vec3::new(p.x - cut.at.x, 0.0, p.z - cut.at.z).length()).fold(0.0, f32::max);
        assert!(body < 1.5, "{id}: something lies {body} m from the stump");
        for l in &a.lods.as_ref().unwrap().levels {
            let (lo, top) = l.mesh.bounds();
            assert!((top.y - hi.y).abs() < 0.06 && lo.y > -1.5, "{id} {}: from {} to {} m, not {}", l.name, lo.y, top.y, hi.y);
            // The far levels carry the face in their baked skin.
            assert!(l.mesh.mat_ids.contains(&2) || matches!(&*l.name, "LOD2" | "LOD3"), "{id} {}: no face", l.name);
        }
    }
}

#[test]
fn a_felled_tree_lies_beside_its_stump() {
    for id in ["silver_birch", "coconut_palm"] {
        let [living, stump, felled] = [PlantState::Living, PlantState::Stump, PlantState::Felled].map(|s| plant(id, s, s == PlantState::Felled));
        let (lo, hi) = felled.drawn_bounds();
        let tall = living.drawn_height();
        assert!(hi.y < 0.7 * tall && hi.x > 0.75 * tall && lo.y > -1.5, "{id}: from {lo} to {hi}, {tall} m tall");
        assert!(lo.y < 0.2, "{id} hovers at {}", lo.y);
        // Both faces are the same cut.
        let area = |a: &GeneratedAsset| {
            let f = a.skeleton_mesh.split_by_material(2);
            f.indices.as_chunks::<3>().0.iter().map(|t| { let [p, q, r] = t.map(|i| f.positions[i as usize]); (q - p).cross(r - p).length() * 0.5 }).sum::<f32>()
        };
        let (a, b) = (area(&stump), area(&felled));
        assert!(a > 0.005 && (a / b - 1.0).abs() < 0.15, "{id}: {a} and {b} m² of sawn wood");
        assert!(felled.wind.is_still() && !felled.graph.organs.is_empty(), "{id}");
        for l in &felled.lods.as_ref().unwrap().levels {
            let (_, far) = l.mesh.bounds();
            assert!((far.x / hi.x - 1.0).abs() < 0.1 && (far.y / hi.y - 1.0).abs() < 0.25, "{id} {}: to {far}, not {hi}", l.name);
        }
    }
}

#[test]
fn a_dead_plant_has_no_fresh_leaves() {
    for id in ["silver_birch", "norway_spruce", "common_hazel"] {
        let (living, dead) = (plant(id, PlantState::Living, false), plant(id, PlantState::Dead, false));
        assert!(dead.prototypes.iter().all(|p| p.foliage.is_empty() && p.accent.is_empty() && !p.wood.is_empty()), "{id}");
        let (n, all) = (dead.graph.organs.len(), living.graph.organs.len());
        assert!(n > all / 4 && n < all, "{id}: {n} of {all} twigs");
        assert!(dead.graph.organs.proto_id.iter().all(|p| (p.0 as usize) < dead.prototypes.len()), "{id}");
        assert!(!dead.wind.is_still(), "{id}");
    }
    // Green is what a dead soft plant has least of.
    for id in ["sword_fern", "meadow_grass", "coconut_palm", "sunflower"] {
        let green = |s| {
            let a = plant(id, s, false);
            let c: Vec3 = a.prototypes.iter().flat_map(|p| &p.foliage.colors).chain(&a.skeleton_mesh.split_by_material(1).colors).sum();
            c.y / c.x
        };
        let (living, dead) = (green(PlantState::Living), green(PlantState::Dead));
        assert!(living > 1.05 && dead < 0.95, "{id}: green over red {living} living, {dead} dead");
    }
}

#[test]
fn snow_lies_on_top() {
    for id in ["silver_birch", "norway_spruce", "boxwood_hedge"] {
        let (bare, snowy) = (plant(id, PlantState::Living, false), plant(id, PlantState::Snowy, false));
        assert_eq!(snowy.season, Season::Winter);
        assert_ne!(bare.season, Season::Winter);
        let org = &snowy.graph.organs;
        let (mut up, mut all) = (0.0, 0.0);
        for i in 0..org.len() {
            let snow = &snowy.prototypes[org.proto_id[i].0 as usize].accent;
            for t in snow.indices.as_chunks::<3>().0.iter().filter(|t| snow.colors[t[0] as usize].min_element() > 0.75) {
                let [a, b, c] = t.map(|k| org.matrix(i).transform_point3(snow.positions[k as usize]));
                let n = (b - a).cross(c - a);
                (up, all) = (up + n.y, all + n.length());
            }
        }
        assert!(all > 0.0 && up / all > 0.3, "{id}: {up} of {all} faces up");
        for m in snowy.prototypes.iter().map(|p| &p.accent) {
            assert_eq!(m.wind.len(), m.positions.len(), "{id}: snow must move with its twig");
        }
    }
}

#[test]
fn only_a_trunk_can_be_cut() {
    for (id, ok) in [("english_oak", true), ("date_palm", true), ("lavender", false), ("sword_fern", false)] {
        let r = sylva_species::load_builtin(id).unwrap();
        assert_eq!(r.clone().in_state(PlantState::Stump).is_ok(), ok, "{id}");
        assert!(r.in_state(PlantState::Dead).is_ok(), "{id}");
    }
    assert!(PlantState::parse("burnt").unwrap_err().contains("felled"));
}

/// A stalk that stands turned is bent along its own line, not along that line as it lies in the plant.
#[test]
fn turned_stalks_lie_on_the_line_they_bend_along() {
    let mut seen = 0;
    for id in ["white_water_lily", "papaya"] {
        let r = sylva_species::load_builtin(id).unwrap();
        let g = sylva_verify::generate_as(&r, r.default_seed, r.season, sylva_mesh::MeshOptions::hero_with_tex(64).without_lods());
        let held = &g.graph.limbs.as_ref().unwrap().organs;
        for k in (0..held.len()).filter(|&k| held[k].2 == sylva_core::Hold::Limb) {
            let p = &g.prototypes[g.graph.organs.proto_id[k].0 as usize];
            let line = &p.stem.as_ref().unwrap().line;
            let foot = [&p.wood, &p.foliage, &p.accent].into_iter().flat_map(|m| &m.positions).map(|v| v.distance(line[0])).fold(f32::MAX, f32::min);
            assert!(foot < 0.1, "{id}: {} starts {foot} m from its line", p.name);
            seen += 1;
        }
    }
    assert!(seen > 10);
}

/// The smallest textures leave room for every card, also on a climber with hundreds of them.
#[test]
fn small_textures_have_room_for_all_cards() {
    let r = sylva_species::load_builtin("runner_bean").unwrap();
    let g = sylva_verify::generate_as(&r, r.default_seed, r.season, MeshOptions::hero_with_tex(64));
    assert_eq!(g.lods.unwrap().levels.len(), 4);
}
