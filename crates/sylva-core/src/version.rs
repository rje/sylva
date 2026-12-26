//! Recipes written for an older Sylva are upgraded when they are read, and there is a JSON Schema for editors and other tools.

use crate::SpeciesRecipe;
use serde::de::Error;
use toml::Table;

/// One upgrade: from the version that is its place in the list plus 1 to the next one.
type Step = fn(&mut Table);

/// To rename, move or remove a field: change it in the code and in `recipes/`, and add a step here that does the same to a recipe's
/// tables. A new field with a default needs no step.
const STEPS: &[Step] = &[];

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
        let next = format!("recipe_version = {}\n{text}", RECIPE_VERSION + 1);
        assert!(SpeciesRecipe::from_toml(&next).unwrap_err().to_string().contains("newer Sylva"));
        let same = format!("recipe_version = {RECIPE_VERSION}\n{text}");
        assert_eq!(SpeciesRecipe::from_toml(&same).unwrap().to_toml().unwrap(), SpeciesRecipe::from_toml(text).unwrap().to_toml().unwrap());
    }
}
