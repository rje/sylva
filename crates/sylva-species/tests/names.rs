//! No code may depend on which species it builds: that belongs in the recipe.

use std::path::Path;

/// Files and the lines in them that may name a species.
const ALLOWED: [(&str, &str); 6] = [
    // The registry.
    ("sylva-species/src/lib.rs", ""),
    // Plants to test with, and those opened when none is named.
    ("sylva-verify/src/selftest.rs", "const SPECIES"),
    ("sylva-cli/src/review.rs", ""),
    ("sylva-cli/src/main.rs", "load_from_path_or_id(\"sword_fern\")"),
    ("sylva-studio/src/main.rs", "default_value = \"english_oak\""),
    // The studio asks whether another plant was opened, not which.
    ("sylva-studio/src/main.rs", "recipe.id"),
];
/// Words of `variant` that are ids too; they go in steps 10 to 16 of docs/plans/parts.md. Only ever lower this.
const LATER: (&str, usize) = ("sylva-mesh/src/families.rs", 7);

#[test]
fn no_code_names_a_species() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let ids: Vec<String> = sylva_species::list_builtin_ids().iter().map(|id| format!("\"{id}\"")).collect();
    let asks = |l: &str| ["species_id", "recipe.id"].iter().any(|n| l.contains(n)) && ["==", "!=", ".contains(", "_with("].iter().any(|c| l.contains(c));
    let mut left = Vec::new();
    for source in std::fs::read_dir(crates).unwrap().map(|e| e.unwrap().path().join("src")).filter(|p| p.is_dir()) {
        for file in std::fs::read_dir(source).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "rs")) {
            let name = file.strip_prefix(crates).unwrap().display().to_string();
            let text = std::fs::read_to_string(&file).unwrap();
            // Tests come last in a file and may name what they like.
            let code = text.split("\n#[cfg(test)]\nmod ").next().unwrap();
            let named = code.lines().enumerate().filter(|(_, l)| !l.trim_start().starts_with("//") && (asks(l) || ids.iter().any(|id| l.contains(id))));
            let found: Vec<String> = named
                .filter(|(_, l)| !ALLOWED.iter().any(|(f, part)| *f == name && l.contains(part)))
                .map(|(i, l)| format!("{name}:{}: {}", i + 1, l.trim()))
                .collect();
            if name == LATER.0 {
                assert_eq!(found.len(), LATER.1, "{found:#?}");
            } else {
                left.extend(found);
            }
        }
    }
    assert!(left.is_empty(), "{left:#?}");
}
