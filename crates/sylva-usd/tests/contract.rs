//! Old readers must keep working: what each importer takes from an export is listed in `readers/*.toml` and looked for in real exports.

use image::{ImageDecoder, ImageFormat, ImageReader};
use openusd::gf;
use openusd::sdf::{self, AbstractData, ListOp, SpecType};
use openusd::usda;
use openusd::usdc::{CrateData, CrateWriter};
use openusd::vt::{Value as Usd, ValueKind};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::path::Path;
use std::sync::{Arc, LazyLock};
use sylva_core::TargetProfile;
use sylva_mesh::MeshOptions;
use sylva_usd::{ExportOptions, export_asset_with_options};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reader {
    /// Flags of `sylva build` that it uses.
    #[serde(default)]
    flags: Vec<String>,
    /// The manifest field that names the stage, for readers that open all of it.
    stage: Option<String>,
    #[serde(default)]
    field: Vec<Field>,
    #[serde(default)]
    image: Vec<Images>,
    #[serde(default)]
    prim: Vec<Prim>,
    #[serde(default)]
    mesh: Vec<Mesh>,
}

/// A value in a JSON file. In `at`, `*` stands for every entry of a list and `*name` for those that have `name`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Field {
    file: String,
    at: String,
    is: Is,
    #[serde(default)]
    one_of: Vec<Value>,
    min: Option<f64>,
    max: Option<f64>,
    #[serde(default)]
    starts_with: String,
    #[serde(default)]
    contains: String,
    lacks: Option<String>,
    /// The list that an index points into.
    #[serde(default)]
    into: String,
    /// `at` has to match something.
    #[serde(default)]
    some: bool,
    #[serde(default)]
    when: When,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Is {
    Text,
    Bool,
    Whole,
    Number,
    Three,
    /// Names a file, seen from the one it stands in.
    File,
    Index,
}

/// Pictures in `textures/`, all of one size.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Images {
    png: Vec<String>,
    #[serde(default)]
    alpha: bool,
    #[serde(default)]
    when: When,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Prim {
    file: String,
    path: String,
    r#type: String,
    #[serde(default)]
    when: When,
}

/// Meshes at `under/group/part`. A group must have one at least, and none that the reader does not look for.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Mesh {
    file: String,
    under: String,
    /// `*` for all there are.
    groups: Vec<String>,
    parts: Vec<String>,
    /// The file or a group's meshes may be missing.
    #[serde(default)]
    may_lack: bool,
    attribute: Vec<Attribute>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Attribute {
    name: String,
    is: Shape,
    per: Per,
    min: Option<f64>,
    max: Option<f64>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Shape {
    Int,
    Float,
    Float2,
    Float3,
    Float4,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Per {
    Vertex,
    Face,
    /// Holds indices of vertices.
    Corner,
}

/// What a plant has to have for a need to hold.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case")]
enum When {
    #[default]
    Always,
    /// Leaves in its levels of detail, as cards or not.
    Leafy,
    Cards,
    NoCards,
    OpaqueLeaves,
    /// Blossoms, fruit or fungi anywhere.
    Accent,
    /// The same in its levels of detail.
    AccentMesh,
    /// Pictures from `--reference`.
    Reference,
}

/// Files of an export by their path in it.
type Folder = BTreeMap<String, Arc<Vec<u8>>>;

static READERS: LazyLock<BTreeMap<&str, Reader>> = LazyLock::new(|| {
    let files = [
        ("mage", include_str!("readers/mage-2026-12.toml")),
        ("unreal", include_str!("readers/unreal-2.0.toml")),
        ("blender", include_str!("readers/blender-2.0.toml")),
    ];
    files.into_iter().map(|(name, text)| (name, toml::from_str::<Reader>(text).unwrap_or_else(|e| panic!("{name}: {e}")))).collect()
});

/// An oak with cards, a fern too small for them, a fungus, and dead wood. The first two are young and thin, which spares minutes.
static PLANTS: LazyLock<BTreeMap<&str, Folder>> = LazyLock::new(|| {
    let plants = [("english_oak", true), ("sword_fern", true), ("amanita_mushroom", false), ("weathered_snag", false)];
    std::thread::scope(|s| {
        let running = plants.map(|(id, young)| (id, s.spawn(move || export(id, young))));
        running.into_iter().map(|(id, plant)| (id, plant.join().expect(id))).collect()
    })
});

/// The folder that `sylva build <id> --target standard --force-impostor --tex-res 128 --gltf` writes.
fn export(id: &str, young: bool) -> Folder {
    let mut recipe = sylva_species::load_builtin(id).unwrap();
    recipe.target = TargetProfile::Nanite;
    if young {
        recipe.age = 0.25;
        recipe.foliage.canopy_density = 0.3;
    }
    let (seed, season) = (recipe.default_seed, recipe.season);
    let one = recipe.individual(seed);
    let graph = sylva_growth::grow_plant(&one, seed, one.age, season);
    let asset = sylva_mesh::mesh_plant(graph, &one, season, MeshOptions::hero_with_tex(128), 0.0);
    let dir = std::env::temp_dir().join(format!("sylva_contract_{}_{id}", std::process::id()));
    let opts = ExportOptions { target: recipe.target, write_usdz: false, include_impostor: true, ue_external_refs: false };
    export_asset_with_options(&asset, &recipe, &dir, opts).unwrap();
    let impostor = sylva_core::impostor(&asset, &recipe);
    sylva_gltf::export(&asset, &sylva_core::collision::capsules(&asset.graph), impostor.as_ref(), &dir).unwrap();
    let mut files = Folder::new();
    read(&dir, "", &mut files);
    std::fs::remove_dir_all(&dir).unwrap();
    files
}

fn read(dir: &Path, under: &str, out: &mut Folder) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = format!("{under}{}", path.file_name().unwrap().to_str().unwrap());
        if path.is_dir() {
            read(&path, &format!("{name}/"), out);
        } else {
            out.insert(name, Arc::new(std::fs::read(&path).unwrap()));
        }
    }
}

fn document(f: &Folder, file: &str) -> Result<Value, String> {
    let bytes = f.get(file).ok_or_else(|| format!("no {file}"))?;
    serde_json::from_slice(bytes).map_err(|e| format!("{file}: {e}"))
}

fn layer(f: &Folder, file: &str) -> Result<Box<dyn AbstractData>, String> {
    let bytes = f.get(file).ok_or_else(|| format!("no {file}"))?;
    let data: Box<dyn AbstractData> = if file.ends_with(".usda") {
        let text = std::str::from_utf8(bytes).map_err(|e| format!("{file}: {e}"))?;
        Box::new(usda::parse(text).map_err(|e| format!("{file}: {e}"))?)
    } else {
        Box::new(CrateData::open(bytes.to_vec(), true).map_err(|e| format!("{file}: {e}"))?)
    };
    Ok(data)
}

fn value(data: &dyn AbstractData, at: &str, field: &str) -> Option<Usd> {
    Some(data.try_field(&sdf::Path::new(at).ok()?, field).ok()??.into_owned())
}

fn children(data: &dyn AbstractData, prim: &str) -> Vec<String> {
    match value(data, prim, "primChildren") {
        Some(Usd::TokenVec(names)) => names.iter().map(|n| n.as_str().to_owned()).collect(),
        _ => Vec::new(),
    }
}

/// `name` as the file `from` means it.
fn beside(from: &str, name: &str) -> String {
    let mut at: Vec<&str> = from.split('/').collect();
    at.pop();
    for step in name.split('/') {
        match step {
            "." => {}
            ".." => {
                at.pop();
            }
            _ => at.push(step),
        }
    }
    at.join("/")
}

/// Puts in the manifest fields that readers build names from.
fn fill(f: &Folder, text: &str) -> String {
    let manifest = document(f, "manifest.json").unwrap_or_default();
    ["species_id", "tint_primvar"]
        .iter()
        .fold(text.to_owned(), |t, key| t.replace(&format!("{{{key}}}"), manifest[*key].as_str().unwrap_or("")))
}

fn facts(f: &Folder) -> BTreeSet<When> {
    let lods = layer(f, "layers/lod_meshes.usdc").ok();
    let part = |name: &str| {
        lods.as_ref().is_some_and(|d| (0..4).any(|l| value(&**d, &format!("/LODAssembly/LOD{l}/{name}.points"), "default").is_some()))
    };
    let leafy = part("Foliage");
    let cards = leafy && f.contains_key("textures/lod_card_albedo.png");
    let accent = document(f, "manifest.json").is_ok_and(|m| m["has_accent"] == true);
    [
        (When::Always, true),
        (When::Leafy, leafy),
        (When::Cards, cards),
        (When::NoCards, !cards),
        (When::OpaqueLeaves, leafy && !cards),
        (When::Accent, accent),
        (When::AccentMesh, part("Accent")),
        (When::Reference, f.contains_key("reference/views.json")),
    ]
    .into_iter()
    .filter_map(|(when, holds)| holds.then_some(when))
    .collect()
}

/// Everything the reader would trip over. Many of these it would not even report.
fn problems(reader: &Reader, f: &Folder) -> Vec<String> {
    let (facts, mut bad) = (facts(f), Vec::new());
    reader.field.iter().filter(|r| facts.contains(&r.when)).for_each(|r| check_field(f, r, &mut bad));
    reader.image.iter().filter(|r| facts.contains(&r.when)).for_each(|r| check_images(f, r, &mut bad));
    reader.prim.iter().filter(|r| facts.contains(&r.when)).for_each(|r| {
        let found = layer(f, &r.file).ok().and_then(|d| value(&*d, &r.path, "typeName"));
        if !matches!(found, Some(Usd::Token(t)) if t.as_str() == r.r#type) {
            bad.push(format!("{} has no {} {}", r.file, r.r#type, r.path));
        }
    });
    reader.mesh.iter().for_each(|r| check_meshes(f, r, &mut bad));
    if let Some(at) = &reader.stage {
        let manifest = document(f, "manifest.json").unwrap_or_default();
        let root = manifest.pointer(at).and_then(Value::as_str).unwrap_or("");
        follow(f, root, &mut BTreeSet::new(), &mut bad);
    }
    bad
}

/// Everything at `path`, by name. `None` where a name on the way is missing.
fn find<'a>(v: &'a Value, path: &[&str], name: &str, out: &mut Vec<(String, Option<&'a Value>)>) {
    let Some((key, rest)) = path.split_first() else {
        out.push((name.to_owned(), Some(v)));
        return;
    };
    if let Some(with) = key.strip_prefix('*') {
        for (i, item) in v.as_array().into_iter().flatten().enumerate() {
            if with.is_empty() || item.get(with).is_some() {
                find(item, rest, &format!("{name}/{i}"), out);
            }
        }
    } else if let Some(next) = v.get(*key) {
        find(next, rest, &format!("{name}/{key}"), out);
    } else {
        out.push((format!("{name}/{key}"), None));
    }
}

fn check_field(f: &Folder, rule: &Field, bad: &mut Vec<String>) {
    let file = fill(f, &rule.file);
    let doc = match document(f, &file) {
        Ok(doc) => doc,
        Err(e) => return bad.push(e),
    };
    let (path, mut found) = (rule.at.split('/').skip(1).collect::<Vec<_>>(), Vec::new());
    find(&doc, &path, "", &mut found);
    if rule.some && found.is_empty() {
        bad.push(format!("{file} has nothing at {}", rule.at));
    }
    for (at, v) in found {
        match v {
            None => bad.push(format!("{file} has no {at}")),
            Some(v) if !fits(f, &file, &doc, rule, v) => bad.push(format!("{file}: {at} is {v}, which is not the {:?} it was", rule.is)),
            Some(_) => {}
        }
    }
}

fn fits(f: &Folder, file: &str, doc: &Value, rule: &Field, v: &Value) -> bool {
    let number = |v: &Value| v.as_f64().is_some_and(|n| rule.min.is_none_or(|m| n >= m) && rule.max.is_none_or(|m| n <= m));
    let kind = match rule.is {
        Is::Text => v.is_string(),
        Is::Bool => v.is_boolean(),
        Is::Whole => v.is_u64() && number(v),
        Is::Number => number(v),
        Is::Three => v.as_array().is_some_and(|a| a.len() == 3 && a.iter().all(number)),
        Is::File => v.as_str().is_some_and(|name| f.contains_key(&beside(file, name))),
        Is::Index => v.as_u64().and_then(|i| doc.pointer(&rule.into)?.get(i as usize)).is_some(),
    };
    let text = v.as_str().unwrap_or("");
    kind && (rule.one_of.is_empty() || rule.one_of.contains(v))
        && text.starts_with(&rule.starts_with)
        && text.contains(&rule.contains)
        && rule.lacks.as_ref().is_none_or(|l| !text.contains(l))
}

fn check_images(f: &Folder, rule: &Images, bad: &mut Vec<String>) {
    let mut sizes = BTreeSet::new();
    for name in &rule.png {
        let Some(bytes) = f.get(&format!("textures/{name}.png")) else {
            bad.push(format!("no {name}.png"));
            continue;
        };
        let head = ImageReader::with_format(Cursor::new(bytes.as_slice()), ImageFormat::Png).into_decoder();
        match head.map(|d| (d.dimensions(), d.color_type().has_alpha())) {
            Ok((_, false)) if rule.alpha => bad.push(format!("{name}.png has no alpha")),
            Ok((size, _)) => {
                sizes.insert(size);
            }
            Err(e) => bad.push(format!("{name}.png: {e}")),
        }
    }
    if sizes.len() > 1 {
        bad.push(format!("{} differ in size: {sizes:?}", rule.png.join(" and ")));
    }
}

fn check_meshes(f: &Folder, rule: &Mesh, bad: &mut Vec<String>) {
    if rule.may_lack && !f.contains_key(&rule.file) {
        return;
    }
    let data = match layer(f, &rule.file) {
        Ok(data) => data,
        Err(e) => return bad.push(e),
    };
    let all = rule.groups.iter().any(|g| g == "*");
    for group in if all { children(&*data, &rule.under) } else { rule.groups.clone() } {
        let group = format!("{}/{group}", rule.under);
        let mut meshes = children(&*data, &group);
        meshes.retain(|m| value(&*data, &format!("{group}/{m}.points"), "default").is_some());
        if meshes.is_empty() && !rule.may_lack {
            bad.push(format!("{} has no mesh in {group}", rule.file));
        }
        for mesh in meshes {
            let prim = format!("{group}/{mesh}");
            if rule.parts.contains(&mesh) {
                check_attributes(f, &*data, &prim, &rule.attribute, bad);
            } else {
                bad.push(format!("{prim} would be left out"));
            }
        }
    }
}

/// Kind, length, and the smallest and largest number. Those two are infinite if any number is not finite.
fn measure(v: &Usd) -> Option<(Shape, usize, f64, f64)> {
    fn range(v: impl Iterator<Item = f64>) -> (f64, f64) {
        const NONE: (f64, f64) = (f64::NEG_INFINITY, f64::INFINITY);
        v.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| if x.is_finite() { (lo.min(x), hi.max(x)) } else { NONE })
    }
    let (shape, len, (lo, hi)) = match v {
        Usd::IntVec(v) => (Shape::Int, v.len(), range(v.iter().map(|x| f64::from(*x)))),
        Usd::FloatVec(v) => (Shape::Float, v.len(), range(v.iter().map(|x| f64::from(*x)))),
        Usd::Vec2fVec(v) => (Shape::Float2, v.len(), range(v.iter().flat_map(|p| [p.x, p.y].map(f64::from)))),
        Usd::Vec3fVec(v) => (Shape::Float3, v.len(), range(v.iter().flat_map(|p| [p.x, p.y, p.z].map(f64::from)))),
        Usd::Vec4fVec(v) => (Shape::Float4, v.len(), range(v.iter().flat_map(|p| [p.x, p.y, p.z, p.w].map(f64::from)))),
        _ => return None,
    };
    Some((shape, len, lo, hi))
}

fn check_attributes(f: &Folder, data: &dyn AbstractData, prim: &str, rules: &[Attribute], bad: &mut Vec<String>) {
    let get = |name: &str| value(data, &format!("{prim}.{name}"), "default").as_ref().and_then(measure);
    let len = |name: &str| get(name).map_or(0, |m| m.1);
    let (vertices, faces) = (len("points"), len("faceVertexCounts"));
    for rule in rules {
        let name = fill(f, &rule.name);
        let Some((shape, len, lo, hi)) = get(&name) else {
            bad.push(format!("{prim} has no {name}"));
            continue;
        };
        let want = match rule.per {
            Per::Vertex => vertices,
            Per::Face => faces,
            Per::Corner => 3 * faces,
        };
        if shape != rule.is || len != want {
            bad.push(format!("{prim}: {name} has {len} {shape:?}, not {want} {:?}", rule.is));
        }
        let indices = rule.per != Per::Corner || (lo >= 0.0 && hi < vertices as f64);
        if !(lo.is_finite() && hi.is_finite() && indices && rule.min.is_none_or(|m| lo >= m) && rule.max.is_none_or(|m| hi <= m)) {
            bad.push(format!("{prim}: {name} goes from {lo} to {hi}"));
        }
    }
}

/// Every layer and texture that `file` leads to must be there.
fn follow(f: &Folder, file: &str, seen: &mut BTreeSet<String>, bad: &mut Vec<String>) {
    if !seen.insert(file.to_owned()) {
        return;
    }
    if !f.contains_key(file) {
        return bad.push(format!("the stage lacks {file}"));
    }
    if !file.ends_with(".usda") && !file.ends_with(".usdc") {
        return;
    }
    let data = match layer(f, file) {
        Ok(data) => data,
        Err(e) => return bad.push(e),
    };
    for path in data.spec_paths() {
        let at = path.as_str();
        let mut names = Vec::new();
        if data.field_kind(&path, "default").ok().flatten() == Some(ValueKind::AssetPath)
            && let Some(Usd::AssetPath(a)) = value(&*data, at, "default")
        {
            names.push(a.as_str().to_owned());
        }
        if let Some(Usd::ReferenceListOp(l)) = value(&*data, at, "references") {
            names.extend(l.iter().map(|r| r.asset_path.clone()));
        }
        if let Some(Usd::PayloadListOp(l)) = value(&*data, at, "payload") {
            names.extend(l.iter().map(|p| p.asset_path.clone()));
        }
        names.iter().filter(|n| !n.is_empty()).for_each(|n| follow(f, &beside(file, n), seen, bad));
    }
}

/// Triangles on the Nanite path under a material with a cut-out, each part counted once.
fn masked_triangles(f: &Folder) -> usize {
    let (geo, parts) = (layer(f, "layers/geo_nanite.usdc").unwrap(), layer(f, "layers/prototypes.usdc").ok());
    let mut cut = BTreeSet::new();
    for file in f.keys().filter(|k| k.starts_with("layers/mtl")) {
        let looks = layer(f, file).unwrap();
        for path in looks.spec_paths() {
            let at = path.as_str();
            if at.ends_with(".inputs:opacityThreshold") && matches!(value(&*looks, at, "default"), Some(Usd::Float(t)) if t > 0.0) {
                cut.extend(at.split('/').nth(2).map(str::to_owned));
            }
        }
    }
    let triangles = |data: &dyn AbstractData, prim: &str| match value(data, &format!("{prim}.faceVertexCounts"), "default") {
        Some(Usd::IntVec(v)) => v.len(),
        _ => 0,
    };
    let count = |at: &sdf::Path| {
        let prim = at.as_str().strip_suffix(".material:binding")?;
        let Some(Usd::PathListOp(to)) = value(&*geo, at.as_str(), "targetPaths") else { return None };
        to.iter().any(|m| m.name().is_some_and(|n| cut.contains(n))).then(|| {
            let part = prim.strip_prefix("/Assembly/CanopyInstancer").zip(parts.as_ref());
            triangles(&*geo, prim) + part.map_or(0, |(p, d)| triangles(&**d, p))
        })
    };
    geo.spec_paths().iter().filter_map(count).sum()
}

fn with(f: &Folder, file: &str, bytes: Vec<u8>) -> Folder {
    let mut f = f.clone();
    f.insert(file.to_owned(), Arc::new(bytes));
    f
}

fn without(f: &Folder, file: &str) -> Folder {
    let mut f = f.clone();
    f.remove(file).unwrap();
    f
}

fn edit_json(f: &Folder, file: &str, edit: impl FnOnce(&mut Value)) -> Folder {
    let mut doc = document(f, file).unwrap();
    edit(&mut doc);
    with(f, file, serde_json::to_vec(&doc).unwrap())
}

/// For `.usdc` only.
fn edit_layer(f: &Folder, file: &str, edit: impl FnOnce(&mut sdf::Data)) -> Folder {
    let mut data = sdf::Data::from_abstract(&*layer(f, file).unwrap()).unwrap();
    edit(&mut data);
    let mut out = Cursor::new(Vec::new());
    CrateWriter::write(&data, &mut out).unwrap();
    with(f, file, out.into_inner())
}

fn path(at: &str) -> sdf::Path {
    sdf::Path::new(at).unwrap()
}

/// Adds `name` to the children that a prim lists.
fn list(data: &mut sdf::Data, prim: &str, field: &str, name: &str) {
    match data.spec_mut(&path(prim)).unwrap().get_mut(field) {
        Some(Usd::TokenVec(names)) => names.push(name.into()),
        other => panic!("{prim} has {other:?} for {field}"),
    }
}

#[track_caller]
fn caught(reader: &str, f: &Folder, word: &str) {
    let bad = problems(&READERS[reader], f);
    assert!(bad.iter().any(|b| b.contains(word)), "{reader} does not notice {word}: {bad:?}");
}

const LODS: &str = "layers/lod_meshes.usdc";

#[test]
fn todays_exports_have_what_readers_need() {
    for (id, f) in PLANTS.iter() {
        for (name, reader) in READERS.iter() {
            assert_eq!(problems(reader, f), Vec::<String>::new(), "{id} for {name}");
        }
    }
}

/// The plants must not all grow into one kind, or needs go unchecked unnoticed.
#[test]
fn the_plants_cover_every_need() {
    let has: BTreeSet<When> = PLANTS.values().flat_map(facts).collect();
    let mut need = BTreeSet::new();
    for r in READERS.values() {
        need.extend(r.field.iter().map(|x| x.when).chain(r.image.iter().map(|x| x.when)).chain(r.prim.iter().map(|x| x.when)));
    }
    assert_eq!(need.difference(&has).collect::<Vec<_>>(), [&When::Reference], "only `--reference` needs a graphics card");
}

#[test]
fn older_and_newer_exports_pass() {
    for (id, f) in PLANTS.iter() {
        let older = edit_json(f, "manifest.json", |m| m["schema_version"] = json!("2.0"));
        let mut newer = edit_json(f, "manifest.json", |m| {
            m["schema_version"] = json!("2.9");
            m["not_yet_known"] = json!({ "list": [1, "two", null] });
        });
        newer = edit_json(&newer, "impostor_meta.json", |m| m["not_yet_known"] = json!(0.5));
        newer = edit_json(&newer, &format!("{id}.gltf"), |m| m["scenes"][0]["extras"]["not_yet_known"] = json!([1]));
        newer = with(&newer, "textures/ktx2/not_yet_known.ktx2", vec![0; 16]);
        for (name, reader) in READERS.iter() {
            assert_eq!(problems(reader, &older), Vec::<String>::new(), "older {id} for {name}");
            assert_eq!(problems(reader, &newer), Vec::<String>::new(), "newer {id} for {name}");
        }
    }
    let more = edit_layer(&PLANTS["weathered_snag"], LODS, |d| {
        let (prim, name) = ("/LODAssembly/LOD0/Bark", "primvars:sylva:not_yet_known");
        list(d, prim, "propertyChildren", name);
        let spec = d.create_spec(path(&format!("{prim}.{name}")), SpecType::Attribute);
        spec.add("typeName", Usd::Token("float4[]".into()));
        spec.add("default", Usd::Vec4fVec(vec![gf::vec4f(0.0, 0.0, 0.0, 1.0)]));
    });
    assert_eq!(problems(&READERS["mage"], &more), Vec::<String>::new());
}

/// Each listed field in turn gets another name, and then another type.
#[test]
fn a_changed_field_is_noticed() {
    let plants: Vec<_> = PLANTS.values().map(|f| (f, facts(f))).collect();
    for (name, reader) in READERS.iter() {
        for rule in reader.field.iter().filter(|r| !r.at.contains('*')) {
            let Some((f, _)) = plants.iter().find(|(_, facts)| facts.contains(&rule.when)) else { continue };
            let (file, (up, key)) = (fill(f, &rule.file), rule.at.rsplit_once('/').unwrap());
            let renamed = edit_json(f, &file, |doc| {
                let fields = doc.pointer_mut(up).unwrap().as_object_mut().unwrap();
                let v = fields.remove(key).unwrap();
                fields.insert(format!("{key}_new"), v);
            });
            let retyped = edit_json(f, &file, |doc| {
                let v = &mut doc.pointer_mut(up).unwrap()[key];
                *v = if v.is_string() { json!(1) } else { json!(v.to_string()) };
            });
            for (fault, f) in [("renamed", renamed), ("retyped", retyped)] {
                let mut bad = Vec::new();
                check_field(&f, rule, &mut bad);
                assert!(!bad.is_empty(), "{name} does not notice that {file} has {} {fault}", rule.at);
            }
        }
    }
}

#[test]
fn a_changed_value_is_noticed() {
    let [oak, fungus, snag] = ["english_oak", "amanita_mushroom", "weathered_snag"].map(|id| &PLANTS[id]);
    let sizes = edit_json(oak, "manifest.json", |m| drop(m["lod_max_screen_height_fraction"].as_object_mut().unwrap().remove("LOD2")));
    caught("mage", &sizes, "/LOD2");
    let prose =
        edit_json(oak, "impostor_meta.json", |m| m["normal_space"] = json!(m["normal_space"].as_str().unwrap().replace("4x-2", "2x-1")));
    caught("mage", &prose, "/normal_space");
    caught("mage", &edit_json(oak, "manifest.json", |m| m["lod_foliage_mode"] = json!("cards")), "/lod_foliage_mode");
    caught("mage", &edit_json(oak, "manifest.json", |m| m["tint_primvar"] = json!("sylva:tone")), "primvars:sylva:tone");
    caught("mage", &edit_json(fungus, "manifest.json", |m| m["has_accent"] = json!(false)), "/has_accent");
    caught("unreal", &edit_json(snag, "manifest.json", |m| m["schema_version"] = json!("3.0")), "/schema_version");
    caught("unreal", &edit_json(snag, "manifest.json", |m| m["tint_reference"]["bark"][1] = json!(0.0)), "/tint_reference/bark");

    let gltf = "english_oak.gltf";
    let through = edit_json(oak, gltf, |m| {
        for material in m["materials"].as_array_mut().unwrap() {
            material.as_object_mut().unwrap().remove("extras");
        }
    });
    caught("blender", &through, "/extras");
    caught("blender", &edit_json(oak, gltf, |m| m["textures"][0]["source"] = json!(99)), "/textures/0/source");
    caught("blender", &without(oak, "english_oak_full.bin"), "/buffers/0/uri");
}

#[test]
fn a_changed_picture_is_noticed() {
    let plants: Vec<_> = PLANTS.values().map(|f| (f, facts(f))).collect();
    for (name, reader) in READERS.iter() {
        for rule in &reader.image {
            let (f, _) = plants.iter().find(|(_, facts)| facts.contains(&rule.when)).unwrap();
            for png in &rule.png {
                let mut bad = Vec::new();
                check_images(&without(f, &format!("textures/{png}.png")), rule, &mut bad);
                assert!(!bad.is_empty(), "{name} does not notice that {png}.png is missing");
            }
            if let [_, second, ..] = &rule.png[..] {
                let file = format!("textures/{second}.png");
                let whole = image::load_from_memory(&f[&file]).unwrap();
                let mut half = Cursor::new(Vec::new());
                whole.thumbnail_exact(whole.width() / 2, whole.height() / 2).write_to(&mut half, ImageFormat::Png).unwrap();
                let mut bad = Vec::new();
                check_images(&with(f, &file, half.into_inner()), rule, &mut bad);
                assert!(
                    bad.iter().any(|b| b.contains("differ in size")),
                    "{name} does not notice that {second}.png is half as large: {bad:?}"
                );
            }
        }
    }
    let oak = &PLANTS["english_oak"];
    let opaque = image::load_from_memory(&oak["textures/impostor_atlas.png"]).unwrap().to_rgb8();
    let mut out = Cursor::new(Vec::new());
    opaque.write_to(&mut out, ImageFormat::Png).unwrap();
    caught("mage", &with(oak, "textures/impostor_atlas.png", out.into_inner()), "has no alpha");
    // No list names this one, only the bark's material.
    caught("unreal", &without(oak, "textures/bark_height.png"), "bark_height.png");
}

#[test]
fn a_changed_mesh_is_noticed() {
    let snag = &PLANTS["weathered_snag"];
    let bark = "/LODAssembly/LOD0/Bark";
    for rule in &READERS["mage"].mesh[0].attribute {
        let name = fill(snag, &rule.name);
        let at = path(&format!("{bark}.{name}"));
        let short = edit_layer(snag, LODS, |d| match d.spec_mut(&at).unwrap().get_mut("default").unwrap() {
            Usd::IntVec(v) => v.truncate(v.len() - 1),
            Usd::FloatVec(v) => v.truncate(v.len() - 1),
            Usd::Vec2fVec(v) => v.truncate(v.len() - 1),
            Usd::Vec3fVec(v) => v.truncate(v.len() - 1),
            Usd::Vec4fVec(v) => v.truncate(v.len() - 1),
            other => panic!("{name} holds {other:?}"),
        });
        // With one point or face less it is all the others that do not fit.
        caught("mage", &short, if rule.name == "points" || rule.name == "faceVertexCounts" { bark } else { &name });
    }
    let petals = edit_layer(snag, LODS, |d| {
        list(d, "/LODAssembly/LOD0", "primChildren", "Petals");
        d.create_spec(path("/LODAssembly/LOD0/Petals"), SpecType::Prim).add("propertyChildren", Usd::TokenVec(vec!["points".into()]));
        d.create_spec(path("/LODAssembly/LOD0/Petals.points"), SpecType::Attribute)
            .add("default", Usd::Vec3fVec(vec![gf::vec3f(0.0, 0.0, 0.0)]));
    });
    caught("mage", &petals, "Petals would be left out");
    let empty = edit_layer(snag, LODS, |d| d.spec_mut(&path("/LODAssembly/LOD3")).unwrap().add("primChildren", Usd::TokenVec(Vec::new())));
    caught("mage", &empty, "no mesh in /LODAssembly/LOD3");
}

#[test]
fn masked_triangles_are_counted() {
    let told = |f: &Folder| document(f, "manifest.json").unwrap()["nanite_alpha_masked_triangles"].as_u64().unwrap() as usize;
    for (id, f) in PLANTS.iter() {
        assert_eq!(told(f), masked_triangles(f), "{id}");
    }
    let fungus = &PLANTS["amanita_mushroom"];
    let masked = edit_layer(fungus, "layers/geo_nanite.usdc", |d| {
        let at = d.spec_paths().into_iter().find(|p| p.as_str().ends_with(".material:binding")).unwrap();
        d.spec_mut(&at).unwrap().add("targetPaths", Usd::PathListOp(ListOp::explicit([path("/Assembly/Looks/LodCards")])));
    });
    assert!(masked_triangles(&masked) > told(fungus));
}

/// The command line lives in a crate that depends on this one, so its source is read instead.
#[test]
fn the_flags_they_use_exist() {
    let main = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../sylva-cli/src/main.rs")).unwrap();
    let build = main.split("\n    Build {").nth(1).and_then(|rest| rest.split("\n    },").next()).unwrap();
    let lines: Vec<&str> = build.lines().map(str::trim).collect();
    assert!(lines.contains(&"species: String,"));
    for flag in READERS.values().flat_map(|r| &r.flags) {
        let name = format!("{}:", flag.trim_start_matches('-').replace('-', "_"));
        assert!(lines.windows(2).any(|l| l[0].starts_with("#[arg(long") && l[1].starts_with(&name)), "`sylva build` has no {flag}");
    }
    assert_eq!(TargetProfile::parse("standard"), Some(TargetProfile::Nanite));
}

/// What the export says of its impostor: the same in both files, and true.
fn impostor_faults(id: &str, f: &Folder) -> Vec<String> {
    let [manifest, meta, gltf] = ["manifest.json", "impostor_meta.json", &format!("{id}.gltf")].map(|n| document(f, n).unwrap());
    let (block, mut bad) = (&manifest["impostor"], Vec::new());
    let mut check = |ok: bool, what: &str| {
        if !ok {
            bad.push(what.to_owned());
        }
    };
    check(block.is_object() && *block == gltf["scenes"][0]["extras"]["sylva"]["impostor"], "the two blocks differ");
    let levels = gltf["scenes"][0]["extras"]["sylva"].clone();
    check(
        block["takes_over_below"].as_f64().is_some_and(|v| v == f64::from(sylva_core::LOD_SCREEN_SIZES[4])),
        &format!("takes_over_below against {levels}"),
    );
    check(block["sun_range"] == meta["sun_range"] && block["center_m"].is_array(), "sun_range or centre");
    let (r, at) = (block["radius_m"].as_f64().unwrap(), |k: &str, i: usize| manifest[k][i].as_f64().unwrap());
    let inside = (0..3).all(|i| {
        let c = block["center_m"][i].as_f64().unwrap();
        at("bounds_min", i) >= c - r * 1.001 && at("bounds_max", i) <= c + r * 1.001
    });
    check(inside, "the plant sticks out of the sphere");
    let seasons = block["maps"].as_object().unwrap();
    let listed: Vec<&str> = manifest["season_maps"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    check(listed == seasons.keys().map(String::as_str).collect::<Vec<_>>(), "season_maps");
    for (season, maps) in seasons {
        for (what, file) in maps["png"].as_object().unwrap() {
            check(f.contains_key(file.as_str().unwrap()), &format!("{season} {what} is not there"));
        }
    }
    bad
}

#[test]
fn both_files_tell_the_same_of_the_impostor() {
    for (id, f) in PLANTS.iter() {
        assert_eq!(impostor_faults(id, f), Vec::<String>::new(), "{id}");
    }
    let (id, f) = ("amanita_mushroom", &PLANTS["amanita_mushroom"]);
    let faults: [(Folder, &str); 4] = [
        (edit_json(f, "manifest.json", |m| m["impostor"]["cutoff"] = json!(0.4)), "blocks"),
        (edit_json(f, "impostor_meta.json", |m| m["sun_range"] = json!(1.0)), "sun_range"),
        (edit_json(f, "manifest.json", |m| m["bounds_max"][1] = json!(9.0)), "sphere"),
        (without(f, "textures/impostor_sun.png"), "sun is not there"),
    ];
    for (f, word) in faults {
        assert!(impostor_faults(id, &f).iter().any(|b| b.contains(word)), "{word} went unnoticed");
    }
}

/// Wherever a file holds light measured inside the plant, the manifest says how to read it.
#[test]
fn stored_light_is_explained() {
    for (id, f) in PLANTS.iter() {
        let has = [format!("{id}.gltf"), format!("{id}_full.gltf")].iter().any(|n| f[n].windows(12).any(|w| w == b"\"TEXCOORD_1\""));
        assert_eq!(has, document(f, "manifest.json").unwrap()["sky"].is_object(), "{id}");
    }
}

/// The colour shift of each placed part is baked into cards and impostor, so the full plant has to bring it along.
#[test]
fn placed_parts_have_their_own_shade() {
    for (id, f) in PLANTS.iter() {
        let doc = document(f, &format!("{id}_full.gltf")).unwrap();
        let placed: Vec<&Value> =
            doc["nodes"].as_array().unwrap().iter().map(|n| &n["extensions"]["EXT_mesh_gpu_instancing"]["attributes"]).filter(|a| !a.is_null()).collect();
        assert!(placed.iter().all(|a| a["_TINT"].is_u64()), "{id}");
        assert_eq!(!placed.is_empty(), document(f, "manifest.json").unwrap()["instance_tint"].is_object(), "{id}");
    }
}
