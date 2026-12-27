//! Remembers what every species comes out as, so that a change meant to move code can prove that it moved nothing else. Gate 3 can't: it compares
//! runs of one and the same build.

use crate::{generate_as, inputs::hex, repeat::export};
use anyhow::{Context, Result};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;
use std::process::Command;
use sylva_core::recipe::EditOp;
use sylva_core::{GeneratedAsset, MeshData, Season, SpeciesRecipe};
use sylva_mesh::MeshOptions;

/// Name of a file or case, and the hash of what came out.
type Hashes = BTreeMap<String, String>;

#[derive(Serialize, Deserialize, PartialEq, Debug)]
pub struct Frozen {
    pub commit: String,
    /// Compiler and machine. The last bit of `sin` or `powf` may differ on another, so nothing can be said there.
    pub made_with: String,
    pub species: BTreeMap<String, Hashes>,
}

fn said(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd).args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn made_with() -> String {
    format!("{}, {} {}", said("rustc", &["-V"]), std::env::consts::OS, std::env::consts::ARCH)
}

struct Text<'a>(&'a mut Sha256);

impl Write for Text<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.update(s);
        Ok(())
    }
}

/// Every bit of the plant except its names and how long it took. Lists that hold millions of numbers go in as bytes; the rest goes in as debug text,
/// which prints floats exactly and can't forget a field that is added later.
pub fn shape(mut a: GeneratedAsset) -> String {
    let mut h = Sha256::new();
    let mut mesh = |m: &mut MeshData| {
        let m = std::mem::take(m);
        let floats = m.positions.iter().chain(&m.normals).chain(&m.colors).flat_map(|v| v.to_array());
        let floats = floats.chain(m.uvs.iter().flat_map(|v| v.to_array())).chain(m.sky.iter().flat_map(|v| v.to_array()));
        let mut bytes: Vec<u8> = floats.chain(m.wind_weights).chain(m.bone_weights2).flat_map(f32::to_le_bytes).collect();
        bytes.extend(m.indices.iter().flat_map(|i| i.to_le_bytes()));
        bytes.extend(m.bone_ids.iter().chain(&m.bone_ids2).flat_map(|i| i.to_le_bytes()));
        bytes.extend(m.mat_ids);
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(bytes);
    };
    [&mut a.skeleton_mesh, &mut a.proxy_mesh, &mut a.debris_mesh].into_iter().for_each(&mut mesh);
    for p in &mut a.prototypes {
        [&mut p.wood, &mut p.foliage, &mut p.accent].into_iter().for_each(&mut mesh);
    }
    let t = &mut a.textures;
    for i in [
        &mut t.bark_albedo,
        &mut t.bark_normal,
        &mut t.bark_orm,
        &mut t.bark_height,
        &mut t.leaf_albedo,
        &mut t.leaf_normal,
        &mut t.leaf_orm,
        &mut t.leaf_sss,
        &mut t.accent_albedo,
        &mut t.accent_normal,
        &mut t.accent_orm,
    ] {
        h.update(i.width.to_le_bytes());
        h.update(std::mem::take(&mut i.data));
    }
    a.timings = Default::default();
    (a.species_id, a.display_name, a.graph.species_id) = Default::default();
    write!(Text(&mut h), "{a:?}").expect("hashing does not fail");
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Shapes an export does not reach: other seeds, ages and seasons, the draft, and a cut trunk.
fn shapes(r: &SpeciesRecipe) -> Hashes {
    let hero = MeshOptions { draft: false, texture_res: 64, lods: false, impostor: Some(true) };
    let case = |name: &str, seed: u64, age: Option<f32>, season: Season, opts: MeshOptions, cut: bool| {
        let mut r = r.clone();
        r.age = age.unwrap_or(r.age);
        if cut {
            r.edits.push(EditOp::PrunePlane {
                lineage: "0".into(),
                t: 0.62,
                plane_normal: [0.0, 1.0, 0.0],
                spawn_regrowth: true,
                emit_debris: true,
            });
        }
        (name.to_string(), shape(generate_as(&r, r.default_seed + seed, season, opts)))
    };
    let s = r.season;
    BTreeMap::from([
        case("seed +1", 1, None, s, hero, false),
        case("seed +2", 2, None, s, hero, false),
        case("seed +3", 3, None, s, hero, false),
        case("age 0.05", 0, Some(0.05), s, hero, false),
        case("age 0.3", 0, Some(0.3), s, hero, false),
        case("age 1.4", 0, Some(1.4), s, hero, false),
        case("spring", 0, None, Season::Spring, hero, false),
        case("autumn", 0, None, Season::Autumn, hero, false),
        case("winter", 0, None, Season::Winter, hero, false),
        case("draft", 0, None, s, MeshOptions { draft: true, ..hero }, false),
        case("cut trunk", 0, None, s, hero, true),
        case("seed +1, age 0.3, winter", 1, Some(0.3), Season::Winter, hero, false),
    ])
}

pub fn freeze(recipes: &[SpeciesRecipe]) -> Result<Frozen> {
    let tmp = std::env::temp_dir().join(format!("sylva_freeze_{}", std::process::id()));
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    let species = pool.install(|| {
        recipes
            .par_iter()
            .map(|r| {
                let mut all = shapes(r);
                all.extend(export(&r.id, 4, &tmp.join(&r.id))?.into_iter().map(|(f, b)| (f.display().to_string(), hex(&b))));
                Ok((r.id.clone(), all))
            })
            .collect::<Result<_>>()
    });
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(Frozen { commit: said("git", &["describe", "--always", "--dirty"]), made_with: made_with(), species: species? })
}

/// What came out differently, and what may: a recipe's own text.
pub fn changes(old: &Hashes, new: &Hashes) -> (Vec<String>, bool) {
    let names: std::collections::BTreeSet<_> = old.keys().chain(new.keys()).collect();
    let (text, rest): (Vec<_>, Vec<_>) =
        names.into_iter().filter(|n| old.get(*n) != new.get(*n)).cloned().partition(|n| n == "recipe.toml");
    (rest, !text.is_empty())
}

/// Compares with what was frozen. Returns whether nothing changed.
pub fn check(recipes: &[SpeciesRecipe], path: &Path) -> Result<bool> {
    let old: Frozen = serde_json::from_slice(&std::fs::read(path).with_context(|| format!("read {}", path.display()))?)?;
    anyhow::ensure!(old.made_with == made_with(), "cannot compare: frozen with {}, this is {}", old.made_with, made_with());
    let new = freeze(recipes)?;
    let mut same = true;
    for (id, now) in &new.species {
        let Some(then) = old.species.get(id) else {
            println!("{id:<22}not frozen yet");
            same = false;
            continue;
        };
        let (diff, text) = changes(then, now);
        if !diff.is_empty() {
            println!("{id:<22}{} of {} changed: {}", diff.len(), now.len(), diff[..diff.len().min(6)].join(", "));
            same = false;
        } else if text {
            println!("{id:<22}same plant, the recipe's text changed");
        }
    }
    println!("{} species compared with {}: {}", new.species.len(), old.commit, if same { "nothing changed" } else { "CHANGED" });
    Ok(same)
}

/// Freezes these species and keeps the rest of the file, unless it was made elsewhere.
pub fn save(recipes: &[SpeciesRecipe], path: &Path) -> Result<()> {
    let mut new = freeze(recipes)?;
    if let Some(old) =
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<Frozen>(&b).ok()).filter(|o| o.made_with == new.made_with)
    {
        for (id, h) in old.species {
            new.species.entry(id).or_insert(h);
        }
    }
    std::fs::write(path, serde_json::to_string_pretty(&new)? + "\n")?;
    println!("{} species frozen in {}", recipes.len(), path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gate 12, as far as the plant itself goes: no code may know a plant by its names. `variant` counts as a name only where no builder is chosen by it.
    #[test]
    fn names_change_no_plant() {
        let hero = MeshOptions { draft: false, texture_res: 64, lods: false, impostor: Some(true) };
        let odd: Vec<_> = sylva_species::load_kinds()
            .unwrap()
            .into_par_iter()
            .filter(|r| {
                let mut other = r.clone();
                (other.id, other.display_name) = ("qx7_vobl".into(), "Zug (Plim drofa)".into());
                other.variant = other.variant.filter(|_| SpeciesRecipe { variant: None, ..r.clone() }.unbuildable().is_some());
                shape(generate_as(r, r.default_seed, r.season, hero)) != shape(generate_as(&other, r.default_seed, r.season, hero))
            })
            .map(|r| r.id)
            .collect();
        assert!(odd.is_empty(), "these come out differently under another name: {odd:?}");
    }

    #[test]
    fn one_bit_shows_and_a_name_does_not() {
        let r = sylva_species::load_builtin("echeveria_rosette").unwrap();
        let make = || generate_as(&r, 7, r.season, MeshOptions { draft: false, texture_res: 64, lods: false, impostor: Some(true) });
        let was = shape(make());
        let mut named = make();
        (named.species_id, named.graph.species_id, named.display_name) = ("x".into(), "y".into(), "z".into());
        named.timings.total += 1.0;
        assert_eq!(was, shape(named));
        let mut moved = make();
        let y = &mut moved.prototypes[0].foliage.positions[5].y;
        *y = f32::from_bits(y.to_bits() ^ 1);
        assert_ne!(was, shape(moved));
        let mut turned = make();
        turned.graph.organs.wind_phase[0] += 1e-3;
        assert_ne!(was, shape(turned));
    }

    #[test]
    fn a_recipe_may_be_reworded() {
        let h = |t: &str, m: &str| Hashes::from([("recipe.toml".into(), t.into()), ("layers/geom.usdc".into(), m.into())]);
        assert_eq!(changes(&h("a", "b"), &h("c", "b")), (vec![], true));
        assert_eq!(changes(&h("a", "b"), &h("a", "c")), (vec!["layers/geom.usdc".to_string()], false));
        assert_eq!(changes(&h("a", "b"), &Hashes::new()).0.len(), 1);
    }
}
