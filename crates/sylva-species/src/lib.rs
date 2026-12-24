//! Built-in species recipe catalog — 34 curated recipes spanning all 11 botanical families.

use anyhow::{Context, Result};
use std::path::Path;
use sylva_core::SpeciesRecipe;

pub const BUILTIN_RECIPES: &[(&str, &str)] = &[
    // 1. Broadleaf Trees
    ("english_oak", include_str!("../../../recipes/english_oak.toml")),
    ("silver_birch", include_str!("../../../recipes/silver_birch.toml")),
    ("weeping_willow", include_str!("../../../recipes/weeping_willow.toml")),
    ("japanese_maple", include_str!("../../../recipes/japanese_maple.toml")),
    ("olive_tree", include_str!("../../../recipes/olive_tree.toml")),
    // 2. Conifers & Needled Trees
    ("scots_pine", include_str!("../../../recipes/scots_pine.toml")),
    ("norway_spruce", include_str!("../../../recipes/norway_spruce.toml")),
    ("italian_cypress", include_str!("../../../recipes/italian_cypress.toml")),
    // 3. Palms & Cycads
    ("coconut_palm", include_str!("../../../recipes/coconut_palm.toml")),
    ("date_palm", include_str!("../../../recipes/date_palm.toml")),
    ("fan_palm", include_str!("../../../recipes/fan_palm.toml")),
    // 4. Ferns & Frond Plants
    ("sword_fern", include_str!("../../../recipes/sword_fern.toml")),
    ("bracken_fern", include_str!("../../../recipes/bracken_fern.toml")),
    ("tree_fern", include_str!("../../../recipes/tree_fern.toml")),
    // 5. Shrubs, Bushes & Hedges
    ("boxwood_hedge", include_str!("../../../recipes/boxwood_hedge.toml")),
    ("rhododendron", include_str!("../../../recipes/rhododendron.toml")),
    ("sagebrush", include_str!("../../../recipes/sagebrush.toml")),
    // 6. Vines, Ivies & Creepers
    ("english_ivy", include_str!("../../../recipes/english_ivy.toml")),
    ("wisteria_vine", include_str!("../../../recipes/wisteria_vine.toml")),
    // 7. Grasses, Reeds & Bamboo
    ("meadow_grass", include_str!("../../../recipes/meadow_grass.toml")),
    ("pampas_grass", include_str!("../../../recipes/pampas_grass.toml")),
    ("giant_bamboo", include_str!("../../../recipes/giant_bamboo.toml")),
    // 8. Herbaceous, Wildflowers & Crops
    ("sunflower", include_str!("../../../recipes/sunflower.toml")),
    ("lavender", include_str!("../../../recipes/lavender.toml")),
    ("wheat_clump", include_str!("../../../recipes/wheat_clump.toml")),
    // 9. Succulents & Cacti
    ("echeveria_rosette", include_str!("../../../recipes/echeveria_rosette.toml")),
    ("agave", include_str!("../../../recipes/agave.toml")),
    ("saguaro_cactus", include_str!("../../../recipes/saguaro_cactus.toml")),
    // 10. Fungi, Moss & Epiphytes
    ("amanita_mushroom", include_str!("../../../recipes/amanita_mushroom.toml")),
    ("chanterelle_cluster", include_str!("../../../recipes/chanterelle_cluster.toml")),
    ("forest_moss_cushion", include_str!("../../../recipes/forest_moss_cushion.toml")),
    // 11. Deadwood, Exposed Roots & Debris
    ("weathered_snag", include_str!("../../../recipes/weathered_snag.toml")),
    ("fallen_log", include_str!("../../../recipes/fallen_log.toml")),
    ("forest_floor_debris", include_str!("../../../recipes/forest_floor_debris.toml")),
];

/// One representative flagship species from each of the 11 botanical families.
pub const GALLERY_SPECIES: &[&str] = &[
    "english_oak",
    "norway_spruce",
    "coconut_palm",
    "sword_fern",
    "rhododendron",
    "wisteria_vine",
    "giant_bamboo",
    "sunflower",
    "saguaro_cactus",
    "amanita_mushroom",
    "weathered_snag",
];

pub fn list_builtin_ids() -> Vec<&'static str> {
    BUILTIN_RECIPES.iter().map(|(id, _)| *id).collect()
}

pub fn load_builtin(id: &str) -> Result<SpeciesRecipe> {
    let (_, src) = BUILTIN_RECIPES
        .iter()
        .find(|(k, _)| *k == id)
        .with_context(|| format!("Unknown built-in species '{id}'"))?;
    SpeciesRecipe::from_toml(src).with_context(|| format!("Failed to parse built-in '{id}'"))
}

pub fn load_all_builtin() -> Result<Vec<SpeciesRecipe>> {
    BUILTIN_RECIPES
        .iter()
        .map(|(id, src)| {
            SpeciesRecipe::from_toml(src).with_context(|| format!("Failed to parse '{id}'"))
        })
        .collect()
}

pub fn load_from_path_or_id(spec: &str) -> Result<SpeciesRecipe> {
    let p = Path::new(spec);
    if p.exists() {
        let text = std::fs::read_to_string(p)
            .with_context(|| format!("Failed to read recipe {}", p.display()))?;
        return SpeciesRecipe::from_toml(&text)
            .with_context(|| format!("Failed to parse recipe {}", p.display()));
    }
    load_builtin(spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_34_recipes_parse_and_cover_11_families() {
        let all = load_all_builtin().expect("all recipes parse");
        assert_eq!(all.len(), 34, "Expected 34 built-in recipes, got {}", all.len());
        let mut fams = std::collections::BTreeSet::new();
        for r in &all {
            fams.insert(r.family.as_str());
        }
        assert_eq!(fams.len(), 11, "Expected 11 families, got {:?}", fams);
        let fl = load_builtin("fallen_log").expect("fallen_log parses");
        assert_eq!(
            fl.accent_color,
            Some([0.64, 0.48, 0.30]),
            "fallen_log accent_color must sit in top-level TOML table"
        );
    }

    #[test]
    fn collar_tables_survive_an_export() {
        let mut shaped = Vec::new();
        for r in load_all_builtin().unwrap() {
            let back = SpeciesRecipe::from_toml(&r.to_toml().unwrap()).unwrap();
            assert_eq!(back.collar, r.collar, "{}", r.id);
            if r.collar != Default::default() {
                shaped.push(r.id);
            }
        }
        shaped.sort();
        let trees = ["english_oak", "italian_cypress", "japanese_maple", "olive_tree", "scots_pine", "silver_birch", "weeping_willow"];
        assert_eq!(shaped, trees);
    }

    #[test]
    fn english_oak_documented_edits_parse_cleanly() {
        let base = include_str!("../../../recipes/english_oak.toml");
        let snippet = format!(
            "{base}
[[edits]]
op = \"prune_plane\"
lineage = \"0\"
t = 0.62
plane_normal = [0.0, 1.0, 0.0]
spawn_regrowth = true
emit_debris = true

[[edits]]
op = \"force_volume\"
kind = \"topiary_sdf\"
center = [0.0, 5.0, 0.0]
half_extents = [3.5, 3.5, 3.5]

[[edits]]
op = \"guide_spline\"
target_role = \"bough\"
points = [[0.0, 3.0, 0.0], [3.5, 6.5, 0.0]]
strength = 0.6
"
        );
        let parsed = SpeciesRecipe::from_toml(&snippet).expect("documented [[edits]] must parse cleanly");
        assert_eq!(parsed.edits.len(), 3);
    }

    /// The recipes took these over from tables in the code; the numbers must be the same to the last bit.
    #[test]
    fn export_fields_hold_what_the_code_used_to_say() {
        for r in load_all_builtin().unwrap() {
            let id = r.id.as_str();
            assert_eq!(r.is_static, matches!(id, "weathered_snag" | "fallen_log" | "forest_floor_debris"), "{id}");
            assert_eq!(r.is_tree(), matches!(r.family.as_str(), "broadleaf" | "conifer"), "{id}");
            let wind: [f32; 3] = match r.family.as_str() {
                "broadleaf" | "conifer" => [0.18, 0.45, 0.35],
                "palm" => [0.28, 0.55, 0.45],
                "grass" | "herbaceous" => [0.12, 1.35, 0.55],
                "fern" => [0.10, 0.95, 0.30],
                "shrub" | "vine" => [0.08, 0.85, 0.28],
                _ => [0.0; 3],
            };
            assert_eq!([r.wind.sway, r.wind.rate, r.wind.gust].map(f32::to_bits), wind.map(f32::to_bits), "{id}");
            let small = matches!(r.family.as_str(), "fern" | "fungi" | "grass" | "herbaceous" | "shrub" | "vine");
            for height in [2.4, 2.5, 30.0] {
                assert_eq!(sylva_core::impostor_recommended(&r, height), height >= 2.5 && !small, "{id} at {height} m");
            }
            // An exported recipe says the same.
            let back = SpeciesRecipe::from_toml(&r.to_toml().unwrap()).unwrap();
            assert_eq!((back.is_static, back.wind, back.lod), (r.is_static, r.wind, r.lod), "{id}");
        }
    }
}
