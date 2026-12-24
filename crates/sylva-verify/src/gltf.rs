//! First part of gate 13: the Khronos validator on the glTF files of every species that is due, and our own check of the three
//! extensions it does not know. The engine parts are not here yet, so the gate cannot pass.

use crate::{Status, inputs, repeat};
use anyhow::{Context, Result};
use rayon::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use sylva_core::SpeciesRecipe;

const SCRIPT: &str = "tools/gltf/validate.mjs";
const LEVELS: &str = "MSFT_lod";
const INSTANCES: &str = "EXT_mesh_gpu_instancing";
const LIGHT: &str = "KHR_materials_diffuse_transmission";
const ENGINES: &str = "import into Blender: MISSING";
/// How far a rotation's length may be from 1.
const ROTATION_SLACK: f32 = 0.001;

/// The validator, unpacked afresh from the checked archive. Its folder goes away with it.
pub struct Tool {
    dir: PathBuf,
}

impl Drop for Tool {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn works(c: &mut Command) -> bool {
    c.output().is_ok_and(|o| o.status.success())
}

/// What `validate.mjs --json` prints for a file.
#[derive(Deserialize)]
struct Said {
    file: PathBuf,
    validator: String,
    errors: usize,
    warnings: usize,
    messages: Vec<Message>,
}

#[derive(Deserialize)]
struct Message {
    code: String,
    /// 0 error, 1 warning, 2 information, 3 hint.
    severity: u8,
    pointer: String,
    message: String,
}

pub struct Report {
    pub file: String,
    pub validator: String,
    /// The file is clean when there are none.
    pub faults: Vec<String>,
    /// Code, how often, and the first one.
    pub notes: Vec<(String, usize, String)>,
}

impl Tool {
    /// The tool, or why it cannot be used.
    pub fn open(quality: &Path, store: &Path) -> Result<Self, String> {
        let all = inputs::list(quality, store).map_err(|e| format!("{e:#}"))?;
        let archive = all.into_iter().find(|i| i.local.parent().is_some_and(|p| p.ends_with("tools/gltf-validator")));
        let archive = archive.ok_or("quality/inputs.toml does not list gltf-validator")?;
        let at = archive.local.display();
        match archive.state() {
            inputs::State::Ready => {}
            inputs::State::Absent => return Err(format!("{at} is absent, run `sylva verify --setup`")),
            inputs::State::WrongHash => return Err(format!("{at} does not match its hash")),
        }
        if !works(Command::new("node").arg("--version")) {
            return Err("node is not installed".into());
        }
        let tool = Self { dir: std::env::temp_dir().join(format!("sylva_gltf_{}", std::process::id())) };
        let _ = std::fs::remove_dir_all(&tool.dir);
        std::fs::create_dir_all(&tool.dir).map_err(|e| format!("{}: {e}", tool.dir.display()))?;
        if !works(Command::new("tar").arg("-xzf").arg(&archive.local).arg("-C").arg(&tool.dir)) {
            return Err(format!("could not unpack {at}"));
        }
        Ok(tool)
    }

    /// Builds a species. Returns the folder, and the files with levels and with every twig.
    fn export(&self, id: &str) -> Result<(PathBuf, [PathBuf; 2])> {
        let dir = self.dir.join(id);
        repeat::build(id, 4, &dir)?;
        let files = [dir.join(format!("{id}.gltf")), dir.join(format!("{id}_full.gltf"))];
        Ok((dir, files))
    }

    pub fn judge(&self, files: &[PathBuf]) -> Result<Vec<Report>> {
        let out = Command::new("node").arg(SCRIPT).arg("--json").arg(self.dir.join("package")).args(files).output().context("run node")?;
        let said: Vec<Said> = String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        let trouble = String::from_utf8_lossy(&out.stderr).lines().find(|l| l.contains("Error")).unwrap_or("").to_owned();
        let one = |f: &PathBuf| {
            let mut r = Report {
                file: f.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                validator: String::new(),
                faults: Vec::new(),
                notes: Vec::new(),
            };
            if let Some(s) = said.iter().find(|s| s.file == *f) {
                r.validator = s.validator.clone();
                let mut groups: BTreeMap<(bool, &str), (usize, String)> = BTreeMap::new();
                let known = |m: &Message| {
                    m.code == "UNSUPPORTED_EXTENSION" && [LEVELS, INSTANCES, LIGHT].iter().any(|e| m.message.ends_with(&format!("'{e}'.")))
                };
                for m in s.messages.iter().filter(|m| m.severity < 2 || !known(m)) {
                    groups.entry((m.severity < 2, m.code.as_str())).or_insert_with(|| (0, format!("{} {}", m.pointer, m.message))).0 += 1;
                }
                for ((fault, code), (n, first)) in groups {
                    if fault {
                        r.faults.push(format!("{code} x{n}: {first}"));
                    } else {
                        r.notes.push((code.to_owned(), n, first));
                    }
                }
                if r.faults.is_empty() && s.errors + s.warnings > 0 {
                    r.faults.push(format!("{} errors and {} warnings without a message", s.errors, s.warnings));
                }
            } else {
                r.faults.push(format!("no report from the validator. {trouble}"));
            }
            let dir = f.parent().unwrap_or(Path::new("."));
            match std::fs::read(f).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
                Some(doc) => {
                    let bin = std::fs::read(dir.join(doc["buffers"][0]["uri"].as_str().unwrap_or("?"))).unwrap_or_default();
                    r.faults.extend(extensions(&doc, &bin, !r.file.ends_with("_full.gltf"), &|uri| dir.join(uri).is_file()));
                }
                None => r.faults.push("cannot be read as JSON".into()),
            }
            r
        };
        Ok(files.iter().map(one).collect())
    }
}

/// A glTF index. One that is absent points past every list, where `Value` answers null.
fn index(v: &Value) -> usize {
    v.as_u64().map_or(usize::MAX, |i| i as usize)
}

/// Where an accessor's data starts in the buffer, and how many elements it has.
fn place(doc: &Value, accessor: &Value) -> Option<(usize, usize)> {
    let view = &doc["bufferViews"][index(&accessor["bufferView"])];
    let offset = |v: &Value| v["byteOffset"].as_u64().unwrap_or(0) as usize;
    Some((offset(view) + offset(accessor), accessor["count"].as_u64()? as usize))
}

/// Faults in the extensions the validator does not know. `levels`: the file must have levels of detail.
fn extensions(doc: &Value, bin: &[u8], levels: bool, exists: &dyn Fn(&str) -> bool) -> Vec<String> {
    let list = |k: &str| doc[k].as_array().map(Vec::as_slice).unwrap_or_default();
    let name = |v: &Value| v["name"].as_str().unwrap_or("?").to_owned();
    let nodes = list("nodes");
    let drawn: Vec<usize> = list("scenes")
        .iter()
        .map(|s| &s["nodes"])
        .chain(nodes.iter().map(|n| &n["children"]))
        .filter_map(Value::as_array)
        .flatten()
        .map(index)
        .collect();
    let mut faults = Vec::new();
    if levels && nodes.iter().all(|n| n["extensions"][LEVELS].is_null()) {
        faults.push("no levels of detail".to_owned());
    }
    for (i, node) in nodes.iter().enumerate() {
        let (at, lod, placed) = (name(node), &node["extensions"][LEVELS], &node["extensions"][INSTANCES]);
        if !lod.is_null() {
            let ids: Vec<usize> = lod["ids"].as_array().into_iter().flatten().map(index).collect();
            for &id in &ids {
                if nodes.get(id).is_none_or(|n| n["mesh"].is_null()) {
                    faults.push(format!("{at}: level node {id} does not exist or is empty"));
                }
                if id == i || drawn.contains(&id) {
                    faults.push(format!("{at}: level node {id} is also in the scene"));
                }
            }
            let sizes: Vec<f64> =
                node["extras"]["MSFT_screencoverage"].as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
            if ids.is_empty() || sizes.len() != ids.len() + 1 {
                faults.push(format!("{at}: {} screen sizes for {} levels", sizes.len(), ids.len() + 1));
            }
            if sizes.windows(2).any(|w| w[1] >= w[0]) || sizes.last().is_some_and(|&s| s <= 0.0) {
                faults.push(format!("{at}: screen sizes do not fall, {sizes:?}"));
            }
        }
        if !placed.is_null() {
            let mut counts = Vec::new();
            for (key, id) in placed["attributes"].as_object().into_iter().flatten() {
                let a = &doc["accessors"][index(id)];
                let want = match key.as_str() {
                    "TRANSLATION" | "SCALE" => "VEC3",
                    "ROTATION" | "_SKY" | "_TINT" | "_WIND" => "VEC4",
                    _ => "SCALAR",
                };
                if a["type"] != want || a["componentType"] != 5126 {
                    faults.push(format!("{at}: instance {key} is not {want} of floats"));
                }
                counts.push(a["count"].as_u64().unwrap_or(0));
            }
            if counts.iter().min() != counts.iter().max() || counts.first().is_none_or(|&c| c == 0) {
                faults.push(format!("{at}: instance attributes of unequal length or empty, {counts:?}"));
            }
            let turns = &doc["accessors"][index(&placed["attributes"]["ROTATION"])];
            if !turns.is_null() {
                let bytes = place(doc, turns).and_then(|(start, n)| bin.get(start..start.checked_add(n.checked_mul(16)?)?));
                let off = |q: &[u8; 16]| {
                    let l = q.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b).powi(2)).sum::<f32>().sqrt();
                    l.is_nan() || (l - 1.0).abs() > ROTATION_SLACK
                };
                match bytes.map(|b| b.as_chunks::<16>().0.iter().filter(|q| off(q)).count()) {
                    Some(0) => {}
                    Some(n) => faults.push(format!("{at}: {n} rotations not of length 1")),
                    None => faults.push(format!("{at}: rotations lie outside the buffer")),
                }
            }
        }
    }
    for m in list("materials").iter().filter(|m| !m["extensions"][LIGHT].is_null()) {
        for key in ["diffuseTransmissionTexture", "diffuseTransmissionColorTexture"] {
            let texture = &doc["textures"][index(&m["extensions"][LIGHT][key]["index"])];
            if !doc["images"][index(&texture["source"])]["uri"].as_str().is_some_and(exists) {
                faults.push(format!("{}: no picture for {key}", name(m)));
            }
        }
    }
    faults
}

pub fn run(due: &[SpeciesRecipe]) -> Result<(Status, String, Vec<String>)> {
    let tool = match Tool::open("quality".as_ref(), "target/inputs".as_ref()) {
        Ok(t) => t,
        Err(why) => return Ok((Status::Missing, format!("glTF files not checked: {why}; {ENGINES}"), Vec::new())),
    };
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    let look = |r: &SpeciesRecipe| -> Result<Vec<Report>> {
        let (dir, files) = tool.export(&r.id)?;
        let reports = tool.judge(&files)?;
        std::fs::remove_dir_all(dir)?;
        Ok(reports)
    };
    let reports: Vec<Report> = pool.install(|| due.par_iter().map(look).collect::<Result<Vec<_>>>())?.into_iter().flatten().collect();
    let clean = reports.iter().filter(|r| r.faults.is_empty()).count();
    let mut details: Vec<String> = reports.iter().flat_map(|r| r.faults.iter().map(move |f| format!("{}: {f}", r.file))).collect();
    let mut notes: BTreeMap<&str, (usize, usize, String)> = BTreeMap::new();
    for r in &reports {
        for (code, n, first) in &r.notes {
            let sum = notes.entry(code).or_insert_with(|| (0, 0, format!("{} {first}", r.file)));
            (sum.0, sum.1) = (sum.0 + n, sum.1 + 1);
        }
    }
    details.extend(notes.into_iter().map(|(code, (n, files, first))| format!("note {code} x{n} in {files} files, e.g. {first}")));
    let version = reports.iter().map(|r| r.validator.as_str()).find(|v| !v.is_empty()).unwrap_or("?");
    let measured = format!(
        "glTF files clean {clean} of {} (validator {version}; it does not know {LEVELS}, {INSTANCES} and {LIGHT}, which our own check covers); {ENGINES}",
        reports.len()
    );
    // Never a pass: the engine parts are missing.
    Ok((if clean < reports.len() { Status::Fail } else { Status::Missing }, measured, details))
}

/// A `.gltf` and its `.bin`.
#[derive(Clone, PartialEq)]
struct Plant {
    doc: Value,
    bin: Vec<u8>,
}

/// Changes a file past the limit or, if the flag is false, up to it. `None` if the file has nothing to change.
type Damage = fn(&mut Plant, bool) -> Option<()>;

const KTX2: &str = "planted.ktx2";

fn attribute(doc: &Value, name: &str) -> usize {
    index(&doc["meshes"][0]["primitives"][0]["attributes"][name])
}

fn lod(doc: &mut Value) -> Option<&mut Value> {
    doc["nodes"].as_array_mut()?.iter_mut().find(|n| !n["extensions"][LEVELS].is_null())
}

fn instance(doc: &Value, name: &str) -> Option<usize> {
    doc["nodes"].as_array()?.iter().map(|n| index(&n["extensions"][INSTANCES]["attributes"][name])).find(|&i| i != usize::MAX)
}

/// Makes the first vector of an accessor longer.
fn stretch(doc: &Value, bin: &mut [u8], accessor: usize, n: usize, k: f32) -> Option<()> {
    let start = place(doc, &doc["accessors"][accessor])?.0;
    for b in bin.get_mut(start..start + 4 * n)?.as_chunks_mut::<4>().0 {
        *b = (f32::from_le_bytes(*b) * k).to_le_bytes();
    }
    Some(())
}

fn index_past_the_end(p: &mut Plant, bad: bool) -> Option<()> {
    let points = p.doc["accessors"][attribute(&p.doc, "POSITION")]["count"].as_u64()? as u32;
    let start = place(&p.doc, &p.doc["accessors"][index(&p.doc["meshes"][0]["primitives"][0]["indices"])])?.0;
    p.bin.get_mut(start..start + 4)?.copy_from_slice(&(if bad { points } else { points - 1 }).to_le_bytes());
    Some(())
}

fn long_normal(p: &mut Plant, bad: bool) -> Option<()> {
    stretch(&p.doc, &mut p.bin, attribute(&p.doc, "NORMAL"), 3, if bad { 1.1 } else { 1.0 })
}

fn short_buffer(p: &mut Plant, bad: bool) -> Option<()> {
    p.bin.truncate(p.bin.len().checked_sub(if bad { 4 } else { 0 })?);
    Some(())
}

fn wrong_max(p: &mut Plant, bad: bool) -> Option<()> {
    let at = attribute(&p.doc, "POSITION");
    let max = &mut p.doc["accessors"][at]["max"][0];
    if bad {
        *max = json!(max.as_f64()? + 0.01);
    }
    Some(())
}

fn absent_picture(p: &mut Plant, bad: bool) -> Option<()> {
    if bad {
        p.doc["images"].as_array_mut()?.first_mut()?["uri"] = json!("textures/absent.png");
    }
    Some(())
}

/// Naming a KTX2 file as a texture is a warning. Naming it in `extras` is what we do.
fn ktx2_texture(p: &mut Plant, bad: bool) -> Option<()> {
    if bad {
        let images = p.doc["images"].as_array_mut()?;
        images.push(json!({ "uri": KTX2 }));
        let source = images.len() - 1;
        p.doc["textures"].as_array_mut()?.first_mut()?["extensions"] = json!({ "KHR_texture_basisu": { "source": source } });
        p.doc["extensionsUsed"].as_array_mut()?.push(json!("KHR_texture_basisu"));
    } else {
        p.doc["scenes"][0]["extras"]["sylva"]["impostor"] = json!({ "maps": { "summer": { "ktx2": { "colour": KTX2 } } } });
    }
    Some(())
}

fn no_levels(p: &mut Plant, bad: bool) -> Option<()> {
    if bad {
        lod(&mut p.doc)?.as_object_mut()?.remove("extensions");
    }
    Some(())
}

fn absent_level(p: &mut Plant, bad: bool) -> Option<()> {
    let n = p.doc["nodes"].as_array()?.len();
    if bad {
        *lod(&mut p.doc)?["extensions"][LEVELS]["ids"].as_array_mut()?.last_mut()? = json!(n);
    }
    Some(())
}

fn drawn_level(p: &mut Plant, bad: bool) -> Option<()> {
    let id = lod(&mut p.doc)?["extensions"][LEVELS]["ids"][0].clone();
    if bad {
        p.doc["scenes"][0]["nodes"].as_array_mut()?.push(id);
    }
    Some(())
}

fn few_sizes(p: &mut Plant, bad: bool) -> Option<()> {
    let sizes = lod(&mut p.doc)?["extras"]["MSFT_screencoverage"].as_array_mut()?;
    sizes.truncate(sizes.len() - usize::from(bad));
    Some(())
}

/// Two levels that change at the same size, or nearly.
fn equal_sizes(p: &mut Plant, bad: bool) -> Option<()> {
    let sizes = lod(&mut p.doc)?["extras"]["MSFT_screencoverage"].as_array_mut()?;
    sizes[1] = json!(sizes[0].as_f64()? * if bad { 1.0 } else { 0.999 });
    Some(())
}

fn short_attribute(p: &mut Plant, bad: bool) -> Option<()> {
    let at = instance(&p.doc, "TRANSLATION")?;
    let count = &mut p.doc["accessors"][at]["count"];
    *count = json!(count.as_u64()?.checked_sub(u64::from(bad))?);
    Some(())
}

fn wrong_type(p: &mut Plant, bad: bool) -> Option<()> {
    let at = instance(&p.doc, "SCALE")?;
    if bad {
        p.doc["accessors"][at]["type"] = json!("VEC2");
    }
    Some(())
}

fn long_rotation(p: &mut Plant, bad: bool) -> Option<()> {
    stretch(&p.doc, &mut p.bin, instance(&p.doc, "ROTATION")?, 4, 1.0 + ROTATION_SLACK * if bad { 1.5 } else { 0.5 })
}

fn no_leaf_light(p: &mut Plant, bad: bool) -> Option<()> {
    let m = p.doc["materials"].as_array_mut()?.iter_mut().find(|m| !m["extensions"][LIGHT].is_null())?;
    if bad {
        m["extensions"][LIGHT]["diffuseTransmissionTexture"]["index"] = json!(9999);
    }
    Some(())
}

/// In the file with levels or the full one; the fault; what the report has to say; how to plant it. The validator's codes have no spaces.
const FAULTS: [(bool, &str, &str, Damage); 15] = [
    (true, "index past the last vertex", "ACCESSOR_INDEX_OOB", index_past_the_end),
    (true, "normal of length 1.1", "ACCESSOR_VECTOR3_NON_UNIT", long_normal),
    (true, "buffer cut short", "BUFFER_BYTE_LENGTH_MISMATCH", short_buffer),
    (true, "wrong largest position", "ACCESSOR_MAX_MISMATCH", wrong_max),
    (true, "texture file missing", "IO_ERROR", absent_picture),
    (true, "KTX2 as a texture", "IMAGE_UNRECOGNIZED_FORMAT", ktx2_texture),
    (true, "levels gone", "no levels of detail", no_levels),
    (true, "level that does not exist", "does not exist", absent_level),
    (true, "level drawn by the scene too", "is also in the scene", drawn_level),
    (true, "one screen size too few", "screen sizes for", few_sizes),
    (true, "two equal screen sizes", "screen sizes do not fall", equal_sizes),
    (true, "leaf light without a texture", "no picture for", no_leaf_light),
    (false, "instance attribute one short", "of unequal length", short_attribute),
    (false, "instance attribute of the wrong type", "is not VEC3 of floats", wrong_type),
    (false, "rotation too long", "rotations not of length 1", long_rotation),
];

/// Breaks copies of a species' real files, one fault each. Returns whether each was judged rightly.
pub fn planted(tool: &Tool, id: &str) -> Result<Vec<(bool, String)>> {
    let (dir, whole) = tool.export(id)?;
    std::fs::write(dir.join(KTX2), b"\xABKTX 20\xBB\r\n\x1A\n")?;
    let read = |f: &Path| -> Result<Plant> {
        Ok(Plant { doc: serde_json::from_slice(&std::fs::read(f)?)?, bin: std::fs::read(f.with_extension("bin"))? })
    };
    let originals = [read(&whole[0])?, read(&whole[1])?];
    let mut files = whole.to_vec();
    let mut cases = vec![("export as it is", ""); 2];
    let mut out = Vec::new();
    for (k, (levels, what, says, damage)) in FAULTS.into_iter().enumerate() {
        let original = &originals[usize::from(!levels)];
        for bad in [true, false] {
            let mut p = original.clone();
            if damage(&mut p, bad).is_none() {
                out.push((false, format!("{what} could not be planted")));
                continue;
            }
            if p == *original {
                // The good twin of many faults is the export itself, which is judged once.
                if bad {
                    out.push((false, format!("{what} changed nothing")));
                }
                continue;
            }
            let file = dir.join(format!("{k}_{bad}{}.gltf", if levels { "" } else { "_full" }));
            if p.bin != original.bin {
                let bin_file = file.with_extension("bin");
                p.doc["buffers"][0]["uri"] = json!(bin_file.file_name().unwrap_or_default().to_string_lossy());
                std::fs::write(bin_file, p.bin)?;
            }
            std::fs::write(&file, serde_json::to_vec(&p.doc)?)?;
            files.push(file);
            cases.push((what, if bad { says } else { "" }));
        }
    }
    for ((what, says), r) in cases.into_iter().zip(tool.judge(&files)?) {
        let right = if says.is_empty() { r.faults.is_empty() } else { r.faults.iter().any(|f| f.contains(says)) };
        out.push((
            right,
            format!(
                "{what}, {}: {:?}",
                if says.is_empty() { "inside the limit was reported" } else { "past the limit was missed" },
                r.faults
            ),
        ));
    }
    std::fs::remove_dir_all(dir)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faults_in_extensions_are_seen() {
        let numbers = [0.0f32, 1.0, 2.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let bin: Vec<u8> = numbers.iter().flat_map(|v| v.to_le_bytes()).collect();
        let doc = json!({
            "scenes": [{ "nodes": [0, 2] }],
            "nodes": [
                { "name": "LOD0", "mesh": 0, "extensions": { "MSFT_lod": { "ids": [1] } }, "extras": { "MSFT_screencoverage": [0.5, 0.25] } },
                { "name": "LOD1", "mesh": 0 },
                { "name": "Twig", "mesh": 0, "extensions": { "EXT_mesh_gpu_instancing": { "attributes": { "TRANSLATION": 0, "ROTATION": 1, "SCALE": 2 } } } },
            ],
            "bufferViews": [{ "byteOffset": 0 }, { "byteOffset": 12 }, { "byteOffset": 28 }],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 1, "type": "VEC3" },
                { "bufferView": 1, "componentType": 5126, "count": 1, "type": "VEC4" },
                { "bufferView": 2, "componentType": 5126, "count": 1, "type": "VEC3" },
            ],
            "materials": [{ "name": "Leaf", "extensions": { "KHR_materials_diffuse_transmission": {
                "diffuseTransmissionTexture": { "index": 0 }, "diffuseTransmissionColorTexture": { "index": 0 } } } }],
            "textures": [{ "source": 0 }],
            "images": [{ "uri": "leaf.png" }],
        });
        let whole = Plant { doc, bin };
        let look = |p: &Plant| extensions(&p.doc, &p.bin, true, &|uri| uri == "leaf.png");
        assert_eq!(look(&whole), Vec::<String>::new());
        for (_, what, says, damage) in FAULTS.into_iter().filter(|f| f.2.contains(' ')) {
            for bad in [true, false] {
                let mut p = whole.clone();
                damage(&mut p, bad).expect(what);
                let faults = look(&p);
                assert!(if bad { faults.iter().any(|f| f.contains(says)) } else { faults.is_empty() }, "{what}, bad = {bad}: {faults:?}");
            }
        }
    }

    #[test]
    fn a_missing_or_changed_archive_is_named() {
        let dir = std::env::temp_dir().join(format!("sylva_no_validator_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("references")).unwrap();
        let entry = "model = []\n[[tool]]\nname = \"gltf-validator\"\nfiles = [{ path = \"v.tgz\", url = \"\", sha256 = \"00\" }]\n";
        std::fs::write(dir.join("inputs.toml"), entry).unwrap();
        let why = || Tool::open(&dir, &dir).err().unwrap();
        assert!(why().contains("is absent"), "{}", why());
        std::fs::create_dir_all(dir.join("tools/gltf-validator")).unwrap();
        std::fs::write(dir.join("tools/gltf-validator/v.tgz"), "leaf").unwrap();
        assert!(why().contains("does not match its hash"), "{}", why());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
