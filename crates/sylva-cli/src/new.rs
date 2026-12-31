//! `sylva new`: a recipe of one's own, copied from an existing one with its comments.

use anyhow::{Context, Result, ensure};
use std::path::Path;
use sylva_core::SpeciesRecipe;
use sylva_species::BUILTIN_RECIPES;

/// The text of a recipe file or of a built-in recipe.
pub fn text_of(recipe: &str) -> Result<String> {
    if Path::new(recipe).exists() {
        return std::fs::read_to_string(recipe).with_context(|| format!("cannot read {recipe}"));
    }
    let found = BUILTIN_RECIPES.iter().find(|(id, _)| *id == recipe);
    Ok(found.with_context(|| format!("no built-in species and no file is called '{recipe}'; `sylva list-species` shows them"))?.1.to_string())
}

/// What the opening lines of a recipe say about its plant.
fn about(text: &str) -> String {
    let said: Vec<&str> = text.lines().take_while(|l| l.starts_with('#')).map(|l| l.trim_start_matches('#').trim()).collect();
    let said = said.join(" ");
    let ends = [" Lengths in metres", " Units:", " Sizes come from", " The parts and what grows"].iter().filter_map(|e| said.find(e)).min();
    said[..ends.unwrap_or(said.len())].trim_start_matches("Sylva Species Recipe — ").to_string()
}

/// The built-in plants whose recipes have all `words`: those first that say so in their opening lines. Each with the first line of the graph that does.
pub fn find(words: &[String]) -> Vec<(&'static str, String, Option<&'static str>)> {
    let words: Vec<String> = words.iter().flat_map(|w| w.split_whitespace()).map(|w| w.to_lowercase()).collect();
    let mut found = Vec::new();
    for (id, text) in BUILTIN_RECIPES {
        let (low, head) = (text.to_lowercase(), format!("{id} {}", about(text)).to_lowercase());
        if words.iter().all(|w| low.contains(w.as_str())) {
            let missing = words.iter().filter(|w| !head.contains(w.as_str())).count();
            let line = text.lines().skip_while(|l| l.starts_with('#')).map(str::trim).filter(|l| l.len() < 200).find(|l| words.iter().any(|w| !head.contains(w.as_str()) && l.to_lowercase().contains(w.as_str())));
            found.push((missing, *id, about(text), line));
        }
    }
    found.sort_by_key(|f| (f.0, f.1));
    found.into_iter().map(|(_, id, about, line)| (id, about, line)).collect()
}

/// File names and USD names are made from it.
pub fn is_good_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_lowercase()) && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// `text` as the recipe of a new species: its own id, name and seed, everything else and all comments as they were.
pub fn derive(text: &str, id: &str, display_name: Option<&str>) -> Result<String> {
    ensure!(is_good_id(id), "'{id}' cannot be a name: use small letters, digits and _, and start with a letter");
    ensure!(!BUILTIN_RECIPES.iter().any(|(b, _)| *b == id), "'{id}' is a built-in species; choose another name");
    let from = SpeciesRecipe::from_toml(text)?;
    let words: Vec<String> = id.split('_').filter(|w| !w.is_empty()).map(|w| w[..1].to_uppercase() + &w[1..]).collect();
    let name = display_name.map_or_else(|| words.join(" "), str::to_string);
    let seed = id.bytes().fold(from.default_seed, |h, b| sylva_core::splitmix64(h ^ u64::from(b))) % 99_999;
    let mut own = vec![("id", format!("{id:?}")), ("display_name", toml::Value::from(name.as_str()).to_string()), ("default_seed", seed.to_string())];
    let mut out = vec![format!("# {name}, started from {}. Lengths in metres, angles in degrees, colours linear RGB from 0 to 1.", from.id)];
    let mut top = true;
    // The opening lines tell about the old plant.
    for line in text.lines().skip_while(|l| l.starts_with('#')) {
        if top && line.trim_start().starts_with('[') {
            top = false;
            // What the source left to its default goes in front of the first table.
            out.extend(own.drain(..).map(|(key, value)| format!("{key} = {value}")));
        }
        let key = line.split('=').next().unwrap_or("").trim();
        // It would tie the new plant to the old one's seed.
        if top && key == "authored_seed" {
            continue;
        }
        match own.iter().position(|(k, _)| top && *k == key) {
            Some(i) => {
                let (key, value) = own.remove(i);
                let comment = comment_of(line).map_or(String::new(), |c| format!("  {c}"));
                out.push(format!("{key} = {value}{comment}"));
            }
            // Nor does its reader have the folders of the repository.
            None => out.push(match line.find("quality/").filter(|_| line.starts_with('#')) {
                Some(at) => line[..at].rfind(',').map_or(String::new(), |c| format!("{}.", &line[..c])),
                None => line.to_string(),
            }),
        }
    }
    let made = out.join("\n") + "\n";
    let read = SpeciesRecipe::from_toml(&made).context("the copy is not a recipe any more")?;
    ensure!(read.id == id && read.default_seed == seed, "the source recipe is written in a way that cannot be copied");
    Ok(made)
}

/// The comment at the end of a line, if a `#` stands outside quotes.
fn comment_of(line: &str) -> Option<&str> {
    let mut quoted = false;
    line.char_indices().find(|&(_, c)| {
        quoted ^= c == '"';
        c == '#' && !quoted
    }).map(|(i, _)| &line[i..])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every built-in recipe can be the start of a new one, and only its names and seed change.
    #[test]
    fn a_new_recipe_keeps_everything_but_names_and_seed() {
        for (from, text) in BUILTIN_RECIPES {
            let made = derive(text, "my_plant_2", None).unwrap();
            let (mut a, b) = (SpeciesRecipe::from_toml(text).unwrap(), SpeciesRecipe::from_toml(&made).unwrap());
            assert_ne!(a.default_seed, b.default_seed, "{from}");
            assert_eq!(b.display_name, "My Plant 2");
            (a.id, a.display_name) = (b.id.clone(), b.display_name.clone());
            (a.default_seed, a.authored_seed) = (b.default_seed, b.authored_seed);
            assert_eq!(a.to_toml().unwrap(), b.to_toml().unwrap(), "{from}");
            let comments = |t: &str| t.lines().skip_while(|l| l.starts_with('#')).filter(|l| l.contains('#')).count();
            assert!(comments(&made) >= comments(text), "{from} lost comments");
        }
        let oak = BUILTIN_RECIPES[0].1;
        for bad in ["", "My Oak", "../oak", "1oak", "english_oak"] {
            assert!(derive(oak, bad, None).is_err(), "{bad}");
        }
        assert!(derive(oak, "quoted", Some("The \"Old\" Oak # 1")).unwrap().contains("Old"));
    }
}
