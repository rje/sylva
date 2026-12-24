//! Gate 12, first half: a plant whose recipe gets random text for id, display name and file name stays the same plant, and its files
//! differ in those names only.

use crate::{Status, freeze, generate, repeat};
use anyhow::{Context, Result};
use openusd::sdf::{self, AbstractData};
use openusd::usdc::CrateData;
use openusd::vt::Value;
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use sylva_core::SpeciesRecipe;
use sylva_mesh::MeshOptions;

const SECOND_USER: &str = "not checked yet: a second user for every code path";

type Files = BTreeMap<PathBuf, Vec<u8>>;

struct Renamed {
    recipe: SpeciesRecipe,
    /// Name of the recipe file, without its ending.
    file: String,
    /// Each new text with the one it replaced.
    back: Vec<(String, String)>,
}

impl Renamed {
    fn restore(&self, text: &str) -> String {
        self.back.iter().fold(text.to_owned(), |t, (new, old)| t.replace(new, old))
    }
}

/// The id as the USD exporter writes it for the root prim.
fn prim(id: &str) -> String {
    let s: String = id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    s[..1].to_ascii_uppercase() + &s[1..]
}

/// The text is the same in every run, so that a failure can be repeated. It has no vowels: code that looks for "fern" or "oak" in a name
/// must not find it by chance.
fn rename(r: &SpeciesRecipe) -> Renamed {
    let word = |what: &str| -> String {
        let hash = Sha256::digest(format!("{what} of {}", r.id));
        hash.iter().take(12).map(|b| char::from(b"bcdfghjklmnpqrst"[usize::from(b % 16)])).collect()
    };
    let (id, title, file) = (word("id"), format!("{} {}", word("first name"), word("last name")), word("file"));
    let back = vec![
        (id.clone(), r.id.clone()),
        (prim(&id), prim(&r.id)),
        (title.clone(), r.display_name.clone()),
        (file.clone(), r.id.clone()),
    ];
    Renamed { recipe: SpeciesRecipe { id, display_name: title, ..r.clone() }, file, back }
}

/// Prints a value of a USD file. Dictionaries have no order of their own.
fn print(v: &Value) -> String {
    match v {
        Value::Dictionary(d) => format!("{:?}", d.iter().map(|(k, v)| (k, print(v))).collect::<BTreeMap<_, _>>()),
        _ => format!("{v:?}"),
    }
}

/// Names are compressed inside a `.usdc` file, so its values are compared one by one. Returns the first that differs.
fn usd_difference(a: &[u8], b: &[u8], new: &Renamed) -> Result<Option<String>> {
    let (a, b) = (CrateData::open(a.to_vec(), true)?, CrateData::open(b.to_vec(), true)?);
    let (ours, theirs) = (a.spec_paths(), b.spec_paths());
    let count = theirs.len();
    let theirs: BTreeMap<String, sdf::Path> = theirs.into_iter().map(|p| (new.restore(p.as_str()), p)).collect();
    for p in &ours {
        let Some(q) = theirs.get(p.as_str()) else { return Ok(Some(format!("no {p}"))) };
        let fields = a.list_fields(p);
        if a.spec_type(p) != b.spec_type(q) || fields != b.list_fields(q) {
            return Ok(Some(format!("type or fields of {p}")));
        }
        for f in fields.unwrap_or_default() {
            let (x, y) = (a.field(p, &f)?, b.field(q, &f)?);
            if x != y && print(&x) != new.restore(&print(&y)) {
                return Ok(Some(format!("{f} of {p}")));
            }
        }
    }
    Ok((count != ours.len()).then(|| format!("{count} prims and attributes, was {}", ours.len())))
}

/// What one file of the renamed plant says differently, apart from the names.
fn difference(file: &Path, a: &[u8], b: &[u8], new: &Renamed) -> Result<Option<String>> {
    if a == b {
        return Ok(None);
    }
    if file.extension().is_some_and(|e| e == "usdc") {
        return usd_difference(a, b, new).with_context(|| format!("read {}", file.display()));
    }
    let (Ok(a), Ok(b)) = (std::str::from_utf8(a), std::str::from_utf8(b)) else { return Ok(Some("other bytes".into())) };
    let b = new.restore(b);
    if a == b {
        return Ok(None);
    }
    let line = a.lines().zip(b.lines()).find(|(a, b)| a != b).filter(|(a, b)| a.len().max(b.len()) < 120);
    Ok(Some(line.map_or("other text".into(), |(a, b)| format!("{}  ->  {}", a.trim(), b.trim()))))
}

fn differences(was: &Files, now: &Files, new: &Renamed) -> Result<Vec<String>> {
    let mut now: BTreeMap<PathBuf, &Vec<u8>> = now.iter().map(|(f, b)| (new.restore(&f.display().to_string()).into(), b)).collect();
    let mut out = Vec::new();
    for (file, a) in was {
        let found = match now.remove(file) {
            Some(b) => difference(file, a, b, new)?,
            None => Some("not written".into()),
        };
        out.extend(found.map(|d| format!("{}: {d}", file.display())));
    }
    out.extend(now.keys().map(|f| format!("{}: only written after renaming", f.display())));
    Ok(out)
}

/// The shape's hash and the exported files, without levels of detail and impostor. Those take most of the time.
fn make(r: &SpeciesRecipe, dir: &Path) -> Result<(String, Files)> {
    let asset = generate(r, MeshOptions { draft: false, texture_res: 64, lods: false });
    let opts = sylva_usd::ExportOptions { target: r.target, ..Default::default() };
    sylva_usd::export_asset_with_options(&asset, r, dir, opts)?;
    sylva_gltf::export(&asset, &sylva_core::collision::capsules(&asset.graph), None, dir)?;
    let files = repeat::contents(dir)?;
    std::fs::remove_dir_all(dir)?;
    Ok((freeze::shape(asset), files))
}

/// All that `sylva build` writes for a recipe in a file of this name.
fn build(r: &SpeciesRecipe, file: &str, dir: &Path) -> Result<Files> {
    std::fs::create_dir_all(dir)?;
    let recipe = dir.join(format!("{file}.toml"));
    std::fs::write(&recipe, r.to_toml()?)?;
    let files = repeat::export(recipe.to_str().context("path is not UTF-8")?, 4, &dir.join("out"))?;
    std::fs::remove_dir_all(dir)?;
    Ok(files)
}

/// What renaming changes. `full` also compares the levels of detail and the impostor, from `sylva build`.
fn check(r: &SpeciesRecipe, new: &Renamed, full: bool, dir: &Path) -> Result<Vec<String>> {
    let (shape, files) = make(r, dir)?;
    // Or the renamed plant would be handed the textures just made, whatever its name does to them.
    sylva_mesh::textures::forget();
    let (new_shape, new_files) = make(&new.recipe, dir)?;
    let mut out = Vec::new();
    if shape != new_shape {
        out.push("the plant itself: mesh, bones, placed parts or textures".to_string());
    }
    out.extend(differences(&files, &new_files, new)?);
    if full {
        let more = differences(&build(r, &r.id, dir)?, &build(&new.recipe, &new.file, dir)?, new)?;
        out.extend(more.into_iter().map(|d| format!("sylva build, {d}")));
    }
    Ok(out)
}

pub fn run(recipes: &[SpeciesRecipe]) -> Result<(Status, String, Vec<String>)> {
    let tmp = std::env::temp_dir().join(format!("sylva_rename_{}", std::process::id()));
    // One plant of every solver is built in full.
    let full = |r: &SpeciesRecipe| recipes.iter().find(|o| o.solver == r.solver).is_some_and(|o| o.id == r.id);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    let look = |r: &SpeciesRecipe| check(r, &rename(r), full(r), &tmp.join(&r.id)).with_context(|| format!("rename {}", r.id));
    let rows: Vec<Vec<String>> = pool.install(|| recipes.par_iter().map(look).collect::<Result<_>>())?;
    let _ = std::fs::remove_dir_all(&tmp);
    let mut details = Vec::new();
    for (r, found) in recipes.iter().zip(&rows).filter(|(_, found)| !found.is_empty()) {
        details.push(format!("{:<22}{} differences", r.id, found.len()));
        details.extend(found.iter().take(6).map(|d| format!("    {d}")));
    }
    let changed = rows.iter().filter(|found| !found.is_empty()).count();
    let measured = format!(
        "a new name changes {changed} of {} species ({} compared with levels of detail and impostor); {SECOND_USER}",
        recipes.len(),
        recipes.iter().filter(|&r| full(r)).count()
    );
    // Never a pass: half of the gate is missing.
    Ok((if changed > 0 { Status::Fail } else { Status::Missing }, measured, details))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_name_is_let_through_and_a_new_age_is_not() {
        let r = sylva_species::load_builtin("echeveria_rosette").unwrap();
        let dir = std::env::temp_dir().join(format!("sylva_rename_test_{}", std::process::id()));
        let mut new = rename(&r);
        assert_eq!(check(&r, &new, false, &dir).unwrap(), Vec::<String>::new());
        new.recipe.age *= 0.9;
        let found = check(&r, &new, false, &dir).unwrap();
        assert!(found[0].starts_with("the plant itself"), "{found:?}");
        for part in ["manifest.json: ", "recipe.toml: ", ".usdc: ", ".bin: "] {
            assert!(found.iter().any(|d| d.contains(part)), "{part} missing in {found:?}");
        }
    }

    /// Where code may name a species: `docs/plans/parts.md`, section 2.6. The line has to contain the second text.
    const ALLOWED: [(&str, &str); 10] = [
        // The registry.
        ("sylva-species/src/lib.rs", ""),
        // Plants to test with, and the one that the studio opens first.
        ("sylva-verify/src/selftest.rs", "const SPECIES"),
        ("sylva-cli/src/review.rs", ""),
        ("sylva-cli/src/main.rs", "load_from_path_or_id(\"sword_fern\")"),
        ("sylva-studio/src/main.rs", "default_value = \"english_oak\""),
        // The studio asks whether another plant was opened, not which.
        ("sylva-studio/src/main.rs", "|&s| s == recipe.id)"),
        ("sylva-studio/src/main.rs", "|&s| s == self.recipe.id)"),
        ("sylva-studio/src/main.rs", "!= Some(self.recipe.id.as_str())"),
        ("sylva-studio/src/main.rs", "let sp_changed = prev.id != state.recipe.id;"),
        ("sylva-studio/src/main.rs", "let sp_changed = next.id != state.recipe.id;"),
    ];

    /// Lines that go in steps 10 to 16 of docs/plans/parts.md: words of `variant` that are ids too. This may only get smaller.
    const LATER: (&str, usize) = ("sylva-mesh/src/families.rs", 7);

    /// A source file without its tests, which come last. Comments are left empty, so that line numbers stay right.
    fn code(text: &str) -> String {
        let end = text.find("\n#[cfg(test)]\nmod ").map_or(text.len(), |n| n + 1);
        text[..end].lines().map(|l| if l.trim_start().starts_with("//") { "\n".into() } else { format!("{l}\n") }).collect()
    }

    fn is_word(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }

    /// Where `word` stands in `text`, but not as a part of a longer word.
    fn find(text: &str, word: &str) -> Vec<usize> {
        let whole = |&i: &usize| !text[..i].ends_with(is_word) && !text[i + word.len()..].starts_with(is_word);
        text.match_indices(word).map(|(i, _)| i).filter(whole).collect()
    }

    /// `text` without the calls at its start that only turn a name into another kind of string.
    fn after_calls(text: &str) -> &str {
        let mut rest = text.trim_start();
        let calls = [".as_str()", ".clone()", ".to_lowercase()", ".to_ascii_lowercase()"];
        while let Some(r) = calls.iter().find_map(|c| rest.strip_prefix(c)) {
            rest = r.trim_start();
        }
        rest
    }

    /// Whether the name between `from` and `to` is compared with something, matched, or searched.
    fn compared(text: &str, from: usize, to: usize) -> bool {
        let mut before = &text[..from];
        while let Some(owner) = before.strip_suffix('.') {
            before = owner.trim_end().trim_end_matches(is_word);
        }
        before = before.trim_end_matches(['&', '*']).trim_end();
        before = before.strip_suffix("Some(").unwrap_or(before).trim_end();
        let after = after_calls(&text[to..]);
        ["==", "!=", ".contains(", ".starts_with(", ".ends_with("].iter().any(|s| after.starts_with(s))
            || ["==", "!=", "match", "matches!(", ".contains("].iter().any(|s| before.ends_with(s))
    }

    /// Lines, counted from 1, that name a species of the registry or ask for a species' name.
    fn named(text: &str) -> Vec<usize> {
        let text = code(text);
        let mut at: Vec<usize> = sylva_species::list_builtin_ids().iter().flat_map(|id| find(&text, &format!("\"{id}\""))).collect();
        for name in ["species_id", "recipe.id"] {
            for i in find(&text, name) {
                let end = i + name.len();
                if compared(&text, i, end) {
                    at.push(i);
                }
                // `let id = asset.species_id.as_str();`: the same goes for `id`, down to the end of the function.
                let line = &text[text[..i].rfind('\n').map_or(0, |n| n + 1)..i];
                let alias = line.trim_start().strip_prefix("let ").and_then(|l| l.split_once(" = ")).map(|(alias, _)| alias);
                if let Some(alias) = alias.filter(|a| a.chars().all(is_word) && after_calls(&text[end..]).starts_with(';')) {
                    let body = &text[..text[end..].find("\n}\n").map_or(text.len(), |n| end + n)];
                    let uses = find(body, alias).into_iter().filter(|&j| j > end && !body[..j].ends_with('.'));
                    at.extend(uses.filter(|&j| compared(body, j, j + alias.len())));
                }
            }
        }
        let mut lines: Vec<usize> = at.into_iter().map(|i| text[..i].matches('\n').count() + 1).collect();
        lines.sort_unstable();
        lines.dedup();
        lines
    }

    #[test]
    fn finds_code_that_asks_for_a_name() {
        let text = r#"
fn a(recipe: &Recipe, asset: &Asset) {
    if recipe.id == "white_willow" {}
    // recipe.id == "white_willow"
    let is_static = matches!(
        asset.species_id.as_str(),
        "old_stump"
    );
    match asset
        .species_id
        .as_str() {}
    let id = asset.species_id.as_str();
    let near = other.id == 3 || id.contains("palm");
    if variant == "agave" {}
    let file = format!("{}.usda", asset.species_id);
    let graph = Graph { species_id: recipe.id.clone(), seed };
    let same = self.species_idx == 1;
}
fn b(id: &str) {
    if id.contains("palm") {}
    known.contains(&recipe.id);
}

#[cfg(test)]
mod tests {
    const ID: &str = "agave";
}
"#;
        assert_eq!(named(text), [3, 6, 10, 13, 14, 21]);
    }

    /// First half of gate 12 for code whose effect no export shows, such as the cameras of preview sheets.
    #[test]
    fn no_code_names_a_species() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let (mut list, mut total) = (String::new(), 0);
        let folders = std::fs::read_dir(crates).unwrap().map(|e| e.unwrap().path().join("src"));
        let mut sources: Vec<PathBuf> = folders.filter(|p| p.is_dir()).collect();
        sources.sort();
        assert!(sources.len() > 10, "sources not found in {}", crates.display());
        for src in sources {
            for (file, bytes) in repeat::contents(&src).unwrap() {
                let file = src.strip_prefix(crates).unwrap().join(file).display().to_string();
                if !file.ends_with(".rs") {
                    continue;
                }
                let text = String::from_utf8(bytes).unwrap();
                let lines: Vec<&str> = text.lines().collect();
                let allowed = |line: &str| ALLOWED.iter().any(|(f, part)| *f == file && line.contains(part));
                let found: Vec<usize> = named(&text).into_iter().filter(|n| !allowed(lines[n - 1])).collect();
                let known = if file == LATER.0 { LATER.1 } else { 0 };
                assert!(found.len() >= known, "{file} names fewer species than LATER says: lower it to {}", found.len());
                if found.len() > known {
                    list += &format!("\ncrates/{file}: {}\n", found.len());
                    list.extend(found.iter().map(|n| format!("{n:>6}  {}\n", lines[n - 1].trim())));
                    total += found.len();
                }
            }
        }
        assert!(total == 0, "{total} lines still name a species. What replaces each: docs/plans/parts.md, section 2.\n{list}");
    }
}
