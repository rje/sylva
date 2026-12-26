//! Squares of ground cover.

use glam::Vec2;
use sylva_core::{GeneratedAsset, PlantState, Season, SpeciesRecipe};
use sylva_mesh::MeshOptions;

const SIZE: f32 = 1.0;

fn recipe(id: &str) -> SpeciesRecipe {
    sylva_species::load_builtin(id).unwrap().as_patch(SIZE).unwrap()
}

fn square(r: &SpeciesRecipe, seed: u64, lods: bool) -> GeneratedAsset {
    let opts = MeshOptions::hero_with_tex(64);
    sylva_verify::generate_as(r, seed, Season::Summer, if lods { opts } else { opts.without_lods() })
}

fn places(a: &GeneratedAsset) -> Vec<Vec2> {
    a.graph.organs.position.iter().map(|p| Vec2::new(p.x, p.z)).collect()
}

#[test]
fn squares_fit_beside_each_other() {
    for id in ["meadow_grass", "white_clover", "common_bluebell"] {
        let r = recipe(id);
        let [a, b] = [1, 2].map(|k| square(&r, r.default_seed + k, false));
        let (pa, pb) = (places(&a), places(&b));
        assert!(pa.len() > 8 && pa != pb, "{id}: {} plants", pa.len());
        assert!(pa.iter().all(|p| p.abs().max_element() <= 0.5 * SIZE), "{id}: a plant outside its square");
        let nearest = |from: &[Vec2], to: &[Vec2]| from.iter().flat_map(|p| to.iter().map(move |q| p.distance(*q))).filter(|d| *d > 1e-6).fold(f32::MAX, f32::min);
        let within = nearest(&pa, &pa);
        for step in [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y, Vec2::ONE] {
            let beside: Vec<Vec2> = pb.iter().map(|q| *q + step * SIZE).collect();
            assert!(nearest(&pa, &beside) > 0.95 * within.min(nearest(&pb, &pb)), "{id}: crowded at the edge");
        }
        // The same textures, so that no colour changes at the edge.
        assert!(a.textures.leaf_albedo.data == b.textures.leaf_albedo.data, "{id}");
        assert!(a.drawn_bounds().0.y > -0.1, "{id}: {} m under the ground", -a.drawn_bounds().0.y);
    }
}

#[test]
fn far_levels_are_cards_over_the_whole_square() {
    let a = square(&recipe("white_clover"), 5, true);
    let l = a.lods.as_ref().unwrap();
    assert!(l.uses_alpha_cards && l.impostor_atlas.is_none() && l.levels.len() == 4);
    let (lo, hi) = a.drawn_bounds();
    for level in &l.levels {
        assert!(level.mesh.triangle_count() < a.effective_triangles() / 20, "{}: {}", level.name, level.mesh.triangle_count());
        // Cards have an empty margin.
        let (l, h) = level.mesh.bounds();
        assert!((l - lo).abs().max((h - hi).abs()).max_element() < 0.1, "{}: from {l} to {h}, plant from {lo} to {hi}", level.name);
        // No plant is left out: that would be a hole in the ground cover.
        let m = &level.mesh;
        // Two triangles together: the middle of a card stays where it is when the card grows.
        let drawn: Vec<Vec2> = m.indices.chunks(6).map(|t| t.iter().map(|&i| m.positions[i as usize]).sum::<glam::Vec3>() / t.len() as f32).map(|p| Vec2::new(p.x, p.z)).collect();
        for p in places(&a) {
            assert!(drawn.iter().any(|q| q.distance(p) < 0.06), "{}: nothing drawn near {p}", level.name);
        }
    }
    // The width sets the distance: at the size of LOD0 the square is as wide as the picture is high.
    assert!((a.graph.lod_sizes()[0] - a.graph.height() / SIZE).abs() < 1e-6);
}

#[test]
fn it_bends_plant_by_plant_and_only_ground_cover_can_be_asked_for() {
    let a = square(&recipe("meadow_grass"), 5, false);
    assert!(!a.wind.is_still() && a.wind.rows.len() >= a.graph.organs.len());
    assert!(sylva_species::load_builtin("silver_birch").unwrap().as_patch(2.0).is_err());
    assert!(sylva_species::load_builtin("meadow_grass").unwrap().as_patch(0.0).is_err());
    // Snow and death come to every plant of it.
    let snowy = sylva_species::load_builtin("meadow_grass").unwrap().in_state(PlantState::Snowy).unwrap().as_patch(SIZE).unwrap();
    let snow = sylva_verify::generate_as(&snowy, 5, Season::Winter, MeshOptions::hero_with_tex(64).without_lods());
    assert!(snow.prototypes.iter().all(|p| !p.accent.is_empty()));
}
