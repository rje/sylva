//! Recipes written for an older Sylva are upgraded when they are read, and there is a JSON Schema for editors and other tools.

use crate::SpeciesRecipe;
use serde::de::Error;
use toml::Table;

/// One upgrade: from the version that is its place in the list plus 1 to the next one.
type Step = fn(&mut Table);

/// To rename, move or remove a field: change it in the code and in `recipes/`, and add a step here that does the same to a recipe's
/// tables. A new field with a default needs no step.
const STEPS: &[Step] = &[drop_growth_settings, drop_picture_settings, drop_relief_settings, drop_foot_settings, drop_collar_settings];

/// Every plant is a graph now, which says itself how trunks and twigs grow.
fn drop_growth_settings(recipe: &mut Table) {
    let gone = [
        ("growth", &[
            "crown_base", "pipe_exponent", "apical_dominance", "phototropism", "gravitropism",
            "gnarl", "branch_angle_deg", "branch_angle_var_deg", "epochs", "max_branches",
            "max_order", "self_prune_light", "trunk_lean", "pendulous_whips", "whip_length",
            "exposed_roots",
        ][..]),
        ("foliage", &["prototype_count", "leaves_per_prototype", "twig_length", "twig_color", "canopy_density", "cone_chance"]),
    ];
    for (table, names) in gone {
        if let Some(t) = recipe.get_mut(table).and_then(toml::Value::as_table_mut) {
            names.iter().for_each(|n| drop(t.remove(*n)));
        }
    }
}

/// The graph paints bark and leaves. Weathering is the one thing left of `ridges`.
fn drop_picture_settings(recipe: &mut Table) {
    if let Some(bark) = recipe.get_mut("bark").and_then(toml::Value::as_table_mut) {
        bark.remove("blocks");
        if let Some(weather) = bark.remove("ridges").and_then(|r| r.get("weather").cloned()) {
            bark.insert("weather".into(), weather);
        }
    }
    if let Some(foliage) = recipe.get_mut("foliage").and_then(toml::Value::as_table_mut) {
        ["leaf_shape", "veins", "side_veins"].iter().for_each(|n| drop(foliage.remove(*n)));
    }
}

/// The graph says how bark stands out and how its colour changes over the tree.
fn drop_relief_settings(recipe: &mut Table) {
    if let Some(bark) = recipe.get_mut("bark").and_then(toml::Value::as_table_mut) {
        ["style", "displacement_amp", "displacement_freq", "weather", "upper_transition_t", "base_moss"].iter().for_each(|n| drop(bark.remove(*n)));
    }
}

/// And how limbs flow into the trunk, what stands round it and what comes off its bark, and which scans it uses.
fn drop_collar_settings(recipe: &mut Table) {
    recipe.remove("collar");
    recipe.remove("accent_scan");
    for (table, name) in [("bark", "peel"), ("bark", "scan"), ("foliage", "scan")] {
        if let Some(t) = recipe.get_mut(table).and_then(toml::Value::as_table_mut) {
            t.remove(name);
        }
    }
}

/// So does it for the foot of a trunk.
fn drop_foot_settings(recipe: &mut Table) {
    for (table, names) in [("growth", &["root_flare", "flare_lobes"][..]), ("collar", &["flutes", "flare", "flare_decay", "seamless"])] {
        if let Some(t) = recipe.get_mut(table).and_then(toml::Value::as_table_mut) {
            names.iter().for_each(|n| drop(t.remove(*n)));
        }
    }
}

/// The version of the recipes that this code writes.
pub const RECIPE_VERSION: u32 = STEPS.len() as u32 + 1;

/// The tables of an older recipe, upgraded. Nothing for one of today's, which is better read from its text: errors then name the line.
pub(crate) fn upgraded(text: &str) -> Result<Option<Table>, toml::de::Error> {
    upgrade(text, STEPS)
}

fn upgrade(text: &str, steps: &[Step]) -> Result<Option<Table>, toml::de::Error> {
    let newest = steps.len() + 1;
    if newest == 1 && !text.contains("recipe_version") {
        return Ok(None);
    }
    let mut table: Table = toml::from_str(text)?;
    let version = match table.get("recipe_version") {
        None => 1,
        Some(v) => v.as_integer().and_then(|v| usize::try_from(v).ok()).filter(|v| *v > 0).ok_or_else(|| Error::custom("recipe_version is a whole number from 1"))?,
    };
    if version > newest {
        return Err(Error::custom(format!("this recipe has version {version}, and this Sylva reads up to {newest}: it needs a newer Sylva")));
    }
    if version == newest {
        return Ok(None);
    }
    for step in &steps[version - 1..] {
        step(&mut table);
    }
    table.insert("recipe_version".into(), (newest as i64).into());
    Ok(Some(table))
}

impl SpeciesRecipe {
    /// A JSON Schema (draft 7, which most editors know) of the whole recipe, with the comments of the source as descriptions.
    pub fn schema() -> schemars::Schema {
        let mut s = schemars::generate::SchemaSettings::draft07().into_generator().into_root_schema_for::<Self>();
        s.insert("title".into(), "Sylva recipe".into());
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_settings_go_and_weathering_stays() {
        let mut t: Table = toml::from_str("bark = { style = \"ridged\", blocks = 9, ridges = { across = 12, weather = 0.2 } }\nfoliage = { leaf_shape = \"oak_lobed\", veins = \"net\", leaf_length = 0.1 }").unwrap();
        drop_picture_settings(&mut t);
        assert_eq!(t, toml::from_str("bark = { style = \"ridged\", weather = 0.2 }\nfoliage = { leaf_length = 0.1 }").unwrap());
    }

    #[test]
    fn relief_settings_go() {
        let mut t: Table = toml::from_str("bark = { style = \"ridged\", displacement_amp = 0.1, weather = 0.2, base_moss = 0.1, tile = 2.0 }").unwrap();
        drop_relief_settings(&mut t);
        assert_eq!(t, toml::from_str("bark = { tile = 2.0 }").unwrap());
    }

    #[test]
    fn foot_settings_go() {
        let mut t: Table = toml::from_str("growth = { height = 9.0, root_flare = 0.5 }\ncollar = { flare = 0.2, seamless = 1.0, acute = true }").unwrap();
        drop_foot_settings(&mut t);
        assert_eq!(t, toml::from_str("growth = { height = 9.0 }\ncollar = { acute = true }").unwrap());
    }

    #[test]
    fn collar_and_peel_go() {
        let mut t: Table = toml::from_str("bark = { tile = 2.0, peel = [{ per_m2 = 3.0 }] }\ncollar = { acute = true }").unwrap();
        drop_collar_settings(&mut t);
        assert_eq!(t, toml::from_str("bark = { tile = 2.0 }").unwrap());
    }

    #[test]
    fn an_old_recipe_takes_every_step_and_a_new_one_none() {
        let steps: [Step; 2] = [
            |t| {
                if let Some(tall) = t.remove("tall") {
                    t.insert("height".into(), tall);
                }
            },
            |t| {
                let cm = t.get("height").and_then(toml::Value::as_float).unwrap_or(0.0) * 100.0;
                t.insert("height".into(), cm.into());
            },
        ];
        let read = |text: &str| upgrade(text, &steps).unwrap().map(|t| (t["height"].as_float().unwrap(), t["recipe_version"].as_integer().unwrap()));
        assert_eq!(read("tall = 2.0"), Some((200.0, 3)), "without a version it is the first");
        assert_eq!(read("recipe_version = 2\nheight = 2.0"), Some((200.0, 3)));
        assert_eq!(read("recipe_version = 3\nheight = 200.0"), None);
        for (bad, says) in [("recipe_version = 4", "newer Sylva"), ("recipe_version = 0", "whole number"), ("recipe_version = \"2\"", "whole number")] {
            assert!(upgrade(bad, &steps).unwrap_err().to_string().contains(says), "{bad}");
        }
    }

    #[test]
    fn todays_code_refuses_tomorrows_recipe() {
        let text = include_str!("../../../recipes/english_oak.toml");
        let now = format!("recipe_version = {RECIPE_VERSION}");
        let next = text.replacen(&now, &format!("recipe_version = {}", RECIPE_VERSION + 1), 1);
        assert!(SpeciesRecipe::from_toml(&next).unwrap_err().to_string().contains("newer Sylva"));
        // One of the first version still says how trunks grow.
        let first = text.replacen(&now, "recipe_version = 1", 1).replacen("[growth]", "[growth]\ngnarl = 0.4\ncrown_base = 0.3", 1);
        assert_eq!(SpeciesRecipe::from_toml(&first).unwrap().to_toml().unwrap(), SpeciesRecipe::from_toml(text).unwrap().to_toml().unwrap());
    }
}
