//! Blind reviews (docs/GOAL.md, section 6): pictures and their order come from the commit, prompts from quality/prompts, and
//! every batch hides pictures with known faults. Reviewers get the pictures and the prompt, never the key.

use crate::yardstick;
use anyhow::{Context, Result, ensure};
use glam::Vec3;
use image::{RgbaImage, imageops};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use sylva_core::{GeneratedAsset, ImageBuf, LineageId, LineageRng, MeshData, SpeciesRecipe};
use sylva_mesh::MeshOptions;
use sylva_render::{Camera, RenderSceneSettings, Representation, SylvaRenderer};
use sylva_verify::views::{Light, fixed};

pub const TASKS: [&str; 6] = ["name", "variety", "defects", "closeup", "yardstick", "better"];
/// Sylva plants and the Poly Haven models they are compared with (gate 8).
const PAIRS: [(&str, &str); 4] = [("sword_fern", "fern_02"), ("norway_spruce", "fir_sapling"), ("norway_spruce", "pine_sapling_small"), ("english_oak", "island_tree_02")];
/// Pictures of each pair; three reviewers make 30 judgements.
const PER_PAIR: usize = 10;
/// A batch in which reviewers miss more of the planted faults than this is void.
const MISSED_MAX: f32 = 0.2;

struct Shoot<'a> {
    renderer: &'a SylvaRenderer,
    recipes: BTreeMap<String, SpeciesRecipe>,
}

impl Shoot<'_> {
    fn grow(&self, id: &str, seed: u64, tex: u32) -> GeneratedAsset {
        let r = &self.recipes[id];
        sylva_verify::generate_as(r, seed, r.season, MeshOptions::hero_with_tex(tex).without_lods())
    }

    fn view(&self, a: &GeneratedAsset, name: &str, turn: f32, light: Light, size: u32) -> Result<Option<RgbaImage>> {
        let Some(shot) = fixed(a, turn, light).into_iter().find(|s| s.name == name) else { return Ok(None) };
        Ok(Some(self.renderer.render_supersampled(&self.renderer.upload_asset(a), &shot.camera, size, size, 2, &shot.settings)?))
    }
}

impl Shoot<'_> {
    /// A plant grown just until it is about `height` tall.
    fn grow_to(&self, id: &str, seed: u64, height: f32) -> GeneratedAsset {
        let r = &self.recipes[id].individual(seed);
        let (mut young, mut old) = (0.01f32, r.age);
        for _ in 0..9 {
            let age = (young * old).sqrt();
            if sylva_growth::grow_plant(r, seed, age, r.season).height() < height { young = age } else { old = age }
        }
        let graph = sylva_growth::grow_plant(r, seed, old, r.season);
        sylva_mesh::mesh_plant(graph, r, r.season, MeshOptions::hero_with_tex(2048).without_lods(), 0.0)
    }

    /// The same framing for any plant, from its size alone: all of it, or the near side of its middle.
    fn framed(&self, a: &GeneratedAsset, turn: f32, near: bool, size: u32) -> Result<RgbaImage> {
        let (lo, hi) = drawn_bounds(a);
        let (centre, wide) = ((lo + hi) * 0.5, (hi - lo).max_element());
        let toward = Vec3::new(turn.cos(), 0.0, turn.sin());
        let far = wide * if near { 0.75 } else { 1.7 };
        let camera = Camera { eye: centre + toward * far + Vec3::Y * wide * 0.25, target: centre, fov_y_deg: 40.0 };
        let settings = RenderSceneSettings {
            sun_azimuth_deg: 90.0 - turn.to_degrees() + 35.0,
            show_mannequin: false,
            representation: if a.lods.is_some() { Representation::Lod(0) } else { Representation::Instanced },
            ..Default::default()
        };
        self.renderer.render_supersampled(&self.renderer.upload_asset(a), &camera, size, size, 2, &settings)
    }
}

/// The box around everything that is drawn. The graph's own bounds leave room for twigs, more than a sapling's.
fn drawn_bounds(a: &GeneratedAsset) -> (Vec3, Vec3) {
    if let Some(set) = &a.lods {
        return set.levels[0].mesh.bounds();
    }
    let (mut lo, mut hi) = if a.skeleton_mesh.is_empty() { (Vec3::MAX, Vec3::MIN) } else { a.skeleton_mesh.bounds() };
    let org = a.organs();
    for i in 0..org.len() {
        let Some(p) = a.prototypes.get(org.proto_id[i].0 as usize) else { continue };
        let m = org.matrix(i);
        for part in [&p.wood, &p.foliage, &p.accent] {
            for v in part.positions.iter().step_by(7) {
                let v = m.transform_point3(*v);
                (lo, hi) = (lo.min(v), hi.max(v));
            }
        }
    }
    (lo, hi)
}

/// Pictures drawn by the code of commit febed74 (see tools/old-views).
fn old_views(jobs: &[String], size: u32) -> Result<Vec<RgbaImage>> {
    let dir = std::env::temp_dir().join(format!("sylva_old_{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let done = std::process::Command::new("target/old-views/release/old-views").arg(&dir).arg(size.to_string()).args(jobs).status().context("build tools/old-views first")?;
    ensure!(done.success(), "old-views failed");
    let all = (0..jobs.len()).map(|i| Ok(image::open(dir.join(format!("{i}.png")))?.to_rgba8())).collect();
    std::fs::remove_dir_all(&dir)?;
    all
}

fn beside(images: &[RgbaImage], across: u32, gap: u32) -> RgbaImage {
    let (w, h) = (images[0].width(), images[0].height());
    let rows = (images.len() as u32).div_ceil(across);
    let mut out = RgbaImage::from_pixel(across * w + (across - 1) * gap, rows * h + (rows - 1) * gap, image::Rgba([255; 4]));
    for (i, p) in images.iter().enumerate() {
        imageops::replace(&mut out, p, i64::from(i as u32 % across * (w + gap)), i64::from(i as u32 / across * (h + gap)));
    }
    out
}

// ------------------------------------------------------------------------------------------------- planted faults

fn cut(m: &mut MeshData, lost: impl Fn(Vec3) -> bool) {
    let p = std::mem::take(&mut m.indices);
    m.indices = p.as_chunks::<3>().0.iter().filter(|t| !lost(t.iter().map(|&i| m.positions[i as usize]).sum::<Vec3>() / 3.0)).flatten().copied().collect();
}

fn flat(img: &mut ImageBuf, rgb: [u8; 3]) {
    img.data.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[..3].copy_from_slice(&rgb));
}

/// Damages a plant so that a careful reviewer must notice it in the view named by the second value.
fn plant_fault(a: &mut GeneratedAsset, kind: &str) -> &'static str {
    let (lo, hi) = (a.graph.bounds_min, a.graph.bounds_max);
    let height = hi.y - lo.y;
    match kind {
        "floating" => {
            // Some of the crown's top is lifted clear of the rest.
            let org = &mut a.graph.organs.position;
            org.iter_mut().filter(|p| p.y > lo.y + height * 0.86).for_each(|p| p.y += height * 0.09);
            "plant"
        }
        "torn" => {
            let trunk = a.graph.branches.points(sylva_core::BranchId(0)).iter().copied().min_by(|p, q| (p.y - 1.4).abs().total_cmp(&(q.y - 1.4).abs())).unwrap_or(Vec3::Y);
            cut(&mut a.skeleton_mesh, |p| (p.y - trunk.y).abs() < 0.22);
            a.graph.organs.scale.iter_mut().zip(&a.graph.organs.position).filter(|(_, p)| (p.y - trunk.y).abs() < 0.22).for_each(|(s, _)| *s = Vec3::ZERO);
            "bark_3m"
        }
        "untextured" => {
            let t = &mut a.textures;
            for img in [&mut t.leaf_albedo, &mut t.accent_albedo] {
                flat(img, [225, 225, 225]);
            }
            for m in a.prototypes.iter_mut().flat_map(|p| [&mut p.foliage, &mut p.accent]) {
                m.colors.fill(Vec3::splat(0.75));
            }
            "plant"
        }
        "tiling" => {
            let t = &mut a.textures;
            for img in [&mut t.bark_albedo, &mut t.bark_normal, &mut t.bark_orm] {
                let (w, h, was) = (img.width as usize, img.height as usize, img.data.clone());
                for (i, p) in img.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let from = (i / w % (h / 8)) * w + i % w % (w / 8);
                    p.copy_from_slice(&was[from * 4..from * 4 + 4]);
                }
            }
            "bark_3m"
        }
        "streaks" => {
            let t = &mut a.textures;
            for img in [&mut t.bark_albedo, &mut t.bark_normal, &mut t.bark_orm] {
                let w = img.width as usize;
                let row = img.data[..w * 4].to_vec();
                img.data.chunks_mut(w * 4).for_each(|r| r.copy_from_slice(&row));
            }
            "bark_3m"
        }
        _ => unreachable!("no such fault: {kind}"),
    }
}

// ------------------------------------------------------------------------------------------------- making a batch

/// One picture and what is known about it.
struct Item {
    image: RgbaImage,
    key: Value,
}

fn shuffle<T>(v: &mut [T], rng: &mut LineageRng) {
    for i in (1..v.len()).rev() {
        v.swap(i, (rng.next_f32() * (i + 1) as f32) as usize % (i + 1));
    }
}

fn photo(id: &str, wanted: &[&str], rng: &mut LineageRng) -> Result<RgbaImage> {
    let dir = Path::new("target/inputs/photos").join(id);
    let mut all: Vec<PathBuf> = std::fs::read_dir(&dir).with_context(|| format!("{}: run `sylva verify --setup`", dir.display()))?.map(|e| Ok(e?.path())).collect::<Result<_>>()?;
    all.sort();
    let named = |p: &PathBuf, w: &str| p.file_stem().is_some_and(|s| s.to_string_lossy().ends_with(w));
    let pick: Vec<&PathBuf> = wanted.iter().map(|w| all.iter().filter(|p| named(p, w)).collect::<Vec<_>>()).find(|v| !v.is_empty()).context("no photo")?;
    Ok(image::open(pick[(rng.next_f32() * pick.len() as f32) as usize % pick.len()])?.to_rgba8())
}

fn square(img: &RgbaImage, size: u32) -> RgbaImage {
    let side = img.width().min(img.height());
    let part = imageops::crop_imm(img, (img.width() - side) / 2, (img.height() - side) / 2, side, side).to_image();
    imageops::resize(&part, size, size, imageops::FilterType::Lanczos3)
}

pub fn make(out: &Path, exemplars: &[String], only: &[String], trial: bool) -> Result<()> {
    let git = |args: &[&str]| -> Result<String> { Ok(String::from_utf8(std::process::Command::new("git").args(args).output()?.stdout)?.trim().to_string()) };
    ensure!(trial || git(&["status", "--porcelain"])?.is_empty(), "commit first: the pictures are drawn from the commit's hash");
    let commit = git(&["rev-parse", "HEAD"])?;
    let root = LineageId::root(u64::from_str_radix(&commit[..15], 16)?);
    let renderer = SylvaRenderer::new_headless()?;
    let recipes = exemplars.iter().map(|id| Ok((id.clone(), sylva_species::load_builtin(id)?))).collect::<Result<_>>()?;
    let shoot = Shoot { renderer: &renderer, recipes };
    let mut key = json!({ "commit": commit, "trial": trial });
    for (n, task) in TASKS.into_iter().enumerate().filter(|(_, t)| only.is_empty() || only.iter().any(|o| o == t)) {
        let mut rng = root.child(n as u32, 0xB11D).rng(1);
        let mut seed = || u64::from(rng.range_u32(0, 0xFFFF));
        let seeds: Vec<u64> = (0..64).map(|_| seed()).collect();
        let mut items: Vec<Item> = Vec::new();
        match task {
            "name" => {
                for (i, id) in exemplars.iter().enumerate() {
                    let a = shoot.grow(id, seeds[i], 1024);
                    let image = shoot.view(&a, "plant", rng.range(0.0, TAU), Light::Front, 1100)?.context("no plant view")?;
                    items.push(Item { image, key: json!({ "species": id, "seed": seeds[i] }) });
                }
                // Photographs that anyone who knows plants can name.
                for id in ["english_oak", "saguaro_cactus", "amanita_mushroom"] {
                    items.push(Item { image: square(&photo(id, &["whole"], &mut rng)?, 1100), key: json!({ "species": id, "planted": "photo" }) });
                }
            }
            "variety" => {
                // Two more sheets with a known mistake: a plant shown twice, and a stranger among its look-alikes.
                let doubled = (rng.next_f32() * exemplars.len() as f32) as usize % exemplars.len();
                let mixed = (doubled + 1 + (rng.next_f32() * (exemplars.len() - 1) as f32) as usize) % exemplars.len();
                for (i, (at, fault)) in (0..exemplars.len()).map(|i| (i, "")).chain([(doubled, "same"), (mixed, "odd")]).enumerate() {
                    let id = &exemplars[at];
                    let mut own: Vec<u64> = (0..8).map(|k| seeds[(i * 8 + k) % 64]).collect();
                    let (p, q) = ((rng.next_f32() * 8.0) as usize % 8, (rng.next_f32() * 7.0) as usize % 7);
                    let q = (p + 1 + q) % 8;
                    if fault == "same" {
                        own[q] = own[p];
                    }
                    let mut cells = Vec::new();
                    for (k, s) in own.iter().enumerate() {
                        let other = &exemplars[(at + 1) % exemplars.len()];
                        let a = shoot.grow(if fault == "odd" && k == p { other } else { id }, *s, 512);
                        cells.push(shoot.view(&a, "plant", 0.6, Light::Front, 480)?.context("no plant view")?);
                    }
                    let truth = match fault {
                        "same" => json!({ "same": [p + 1, q + 1] }),
                        "odd" => json!({ "odd": p + 1 }),
                        _ => Value::Null,
                    };
                    items.push(Item { image: beside(&cells, 4, 6), key: json!({ "species": id, "seeds": own, "planted": truth }) });
                }
            }
            "defects" => {
                for (i, id) in exemplars.iter().enumerate() {
                    let a = shoot.grow(id, seeds[i], 2048);
                    for view in ["plant", "leaf_3m", "leaf_0.5m", "fork_3m", "below"] {
                        let turn = rng.range(0.0, TAU);
                        if let Some(image) = shoot.view(&a, view, turn, Light::Front, 1000)? {
                            items.push(Item { image, key: json!({ "species": id, "seed": seeds[i], "view": view, "turn": turn }) });
                        }
                    }
                }
                let trees = ["english_oak", "norway_spruce"];
                for (k, (kind, hosts)) in [("floating", &trees[..]), ("torn", &["saguaro_cactus", "english_oak"]), ("untextured", &["sword_fern", "english_oak", "meadow_grass"])].into_iter().enumerate() {
                    let id = hosts[(rng.next_f32() * hosts.len() as f32) as usize % hosts.len()];
                    let s = seeds[40 + k];
                    let mut a = shoot.grow(id, s, 2048);
                    let view = plant_fault(&mut a, kind);
                    let image = shoot.view(&a, view, rng.range(0.0, TAU), Light::Front, 1000)?.context("no view of the fault")?;
                    items.push(Item { image, key: json!({ "species": id, "seed": s, "view": view, "planted": kind }) });
                }
            }
            "yardstick" => {
                for (k, (id, model)) in PAIRS.into_iter().enumerate() {
                    for i in 0..PER_PAIR + usize::from(k == 0) * 2 {
                        let s = seeds[(k * PER_PAIR + i) % 64];
                        let (turns, near) = ([rng.range(0.0, TAU), rng.range(0.0, TAU)], i % 2 == 1);
                        let which = i % yardstick::count(model)?;
                        let mut a = shoot.grow_to(id, s, [0.45, 1.0, 1.0, 3.4][k]);
                        let theirs = yardstick::load(model, which, &a)?;
                        let fault = if i < PER_PAIR { Value::Null } else { json!("untextured") };
                        if !fault.is_null() {
                            plant_fault(&mut a, "untextured");
                        }
                        let (ours, theirs) = (shoot.framed(&a, turns[0], near, 900)?, shoot.framed(&theirs, turns[1], near, 900)?);
                        let left = rng.next_f32() < 0.5;
                        let image = beside(&if left { [theirs, ours] } else { [ours, theirs] }, 2, 12);
                        items.push(Item { image, key: json!({ "species": id, "against": model, "plant": which, "seed": s, "near": near, "artist": if left { "left" } else { "right" }, "planted": fault }) });
                    }
                }
            }
            "better" => {
                let views = ["plant", "leaf_0.5m"];
                let mut jobs: Vec<(&String, u64, &str, f32, Value)> = Vec::new();
                for (i, id) in exemplars.iter().enumerate() {
                    jobs.extend(views.map(|v| (id, seeds[i], v, rng.range(0.0, TAU), Value::Null)));
                }
                let old = old_views(&jobs.iter().map(|(id, s, v, t, _)| format!("{id}:{s}:{v}:{t}")).collect::<Vec<_>>(), 900)?;
                let mut pairs: Vec<_> = jobs.into_iter().zip(old).collect();
                for (k, kind) in ["untextured", "torn"].into_iter().enumerate() {
                    let id = exemplars.iter().find(|e| *e == ["sword_fern", "saguaro_cactus"][k]).context("exemplar")?;
                    let mut a = shoot.grow(id, seeds[40 + k], 2048);
                    let (turn, view) = (rng.range(0.0, TAU), plant_fault(&mut a, kind));
                    pairs.push(((id, seeds[40 + k], view, turn, json!(kind)), shoot.view(&a, view, turn, Light::Front, 900)?.context("view")?));
                }
                for ((id, s, view, turn, planted), worse) in pairs {
                    let new = shoot.view(&shoot.grow(id, s, 2048), view, turn, Light::Front, 900)?.context("view")?;
                    let left = rng.next_f32() < 0.5;
                    let image = beside(&if left { [new, worse] } else { [worse, new] }, 2, 12);
                    items.push(Item { image, key: json!({ "species": id, "seed": s, "view": view, "turn": turn, "new": if left { "left" } else { "right" }, "planted": planted }) });
                }
            }
            _ => {
                let mut add = |a: &GeneratedAsset, id: &str, s: u64, view: &str, planted: Value, rng: &mut LineageRng| -> Result<()> {
                    let turn = rng.range(0.0, TAU);
                    if let Some(image) = shoot.view(a, view, turn, Light::Front, 900)? {
                        let like: &[&str] = if view.starts_with("bark") { &["bark", "detail"] } else if view == "leaf_0.5m" { &["leaf", "detail"] } else { &["branching", "whole"] };
                        let photo = square(&photo(id, like, rng)?, 900);
                        items.push(Item { image: beside(&[image, photo], 2, 12), key: json!({ "species": id, "seed": s, "view": view, "turn": turn, "planted": planted }) });
                    }
                    Ok(())
                };
                for (i, id) in exemplars.iter().enumerate() {
                    let a = shoot.grow(id, seeds[i], 2048);
                    for view in ["leaf_0.5m", "leaf_3m", "bark_0.5m", "bark_3m"] {
                        add(&a, id, seeds[i], view, Value::Null, &mut rng)?;
                    }
                }
                for (k, kind) in ["tiling", "streaks"].into_iter().enumerate() {
                    let id = "english_oak";
                    let mut a = shoot.grow(id, seeds[40 + k], 2048);
                    let view = plant_fault(&mut a, kind);
                    add(&a, id, seeds[40 + k], view, json!(kind), &mut rng)?;
                }
            }
        }
        shuffle(&mut items, &mut rng);
        let dir = out.join(task);
        std::fs::create_dir_all(&dir)?;
        std::fs::create_dir_all(out.join("small").join(task))?;
        std::fs::copy(format!("quality/prompts/{task}.md"), dir.join("PROMPT.md"))?;
        let mut keys = Vec::new();
        for (i, mut item) in items.into_iter().enumerate() {
            let name = format!("{:02}", i + 1);
            let path = dir.join(format!("{name}.png"));
            image::DynamicImage::ImageRgba8(item.image.clone()).to_rgb8().save(&path)?;
            let (w, h) = item.image.dimensions();
            let k = 480.0 / w.max(h) as f32;
            let small = imageops::resize(&item.image, (w as f32 * k) as u32, (h as f32 * k) as u32, imageops::FilterType::Lanczos3);
            image::DynamicImage::ImageRgba8(small).to_rgb8().save(out.join("small").join(task).join(format!("{name}.jpg")))?;
            let old = LineageId::root(std::fs::read(&path)?.iter().fold(0u64, |h, b| sylva_core::splitmix64(h ^ u64::from(*b))));
            item.key["image"] = json!(name);
            item.key["hash"] = json!(format!("{:?}", old));
            keys.push(item.key);
        }
        println!("{task}: {} pictures", keys.len());
        key[task] = Value::Array(keys);
    }
    std::fs::write(out.join("key.json"), serde_json::to_string_pretty(&key)?)?;
    Ok(())
}

// ------------------------------------------------------------------------------------------------- reading the answers

/// Reads `answers/<task>_<reviewer>.json` in `dir` against its key.
pub fn score(dir: &Path) -> Result<()> {
    let read = |p: &Path| -> Result<Value> { serde_json::from_str(&std::fs::read_to_string(p).with_context(|| p.display().to_string())?).with_context(|| p.display().to_string()) };
    let key = read(&dir.join("key.json"))?;
    let names: BTreeMap<String, Vec<String>> = toml::from_str(&std::fs::read_to_string("quality/prompts/names.toml")?)?;
    if key["trial"] == true {
        println!("TRIAL: made from uncommitted code, so it decides nothing");
    }
    for task in TASKS {
        let Some(items) = key[task].as_array() else { continue };
        let mut sheets: Vec<PathBuf> = std::fs::read_dir(dir.join("answers"))?.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&format!("{task}_")))).collect();
        sheets.sort();
        let answers: Vec<Value> = sheets.iter().map(|p| read(p)).collect::<Result<_>>()?;
        println!("\n== {task}: {} reviewers", answers.len());
        let (mut planted, mut caught) = (0, 0);
        let mut right: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for item in items {
            let (image, species) = (item["image"].as_str().unwrap_or(""), item["species"].as_str().unwrap_or(""));
            let given: Vec<&Value> = answers.iter().filter_map(|a| a.as_array()?.iter().find(|x| x["image"].as_str() == Some(image))).collect();
            ensure!(given.len() == answers.len(), "{task} {image}: only {} of {} reviewers answered", given.len(), answers.len());
            let list = |v: &Value, k: &str| v[k].as_array().cloned().unwrap_or_default();
            let kinds = |v: &Value, k: &str| -> Vec<String> { list(v, k).iter().filter_map(|f| f["kind"].as_str().map(String::from)).collect() };
            let known = &item["planted"];
            let hits = given.iter().filter(|v| match task {
                "name" => names[species].iter().any(|n| v["name"].as_str().unwrap_or("").to_lowercase().contains(n)),
                "variety" => match (known["same"].as_array(), known["odd"].as_u64()) {
                    (Some(pair), _) => list(v, "same").iter().any(|s| s.as_array().is_some_and(|s| pair.iter().all(|p| s.contains(p)))),
                    (_, Some(odd)) => list(v, "odd").iter().any(|o| o.as_u64() == Some(odd)),
                    _ => list(v, "same").is_empty() && list(v, "odd").is_empty(),
                },
                "yardstick" => v["artist"] == item["artist"],
                "better" => v["better"] == item["new"],
                // A fault may be given another name, as long as it is seen.
                "defects" => kinds(v, "faults").is_empty() == known.is_null(),
                _ => known.as_str().map_or_else(|| kinds(v, "problems").is_empty(), |k| kinds(v, "problems").iter().any(|p| p == k)),
            }).count();
            if known.is_null() {
                let e = right.entry(item["against"].as_str().unwrap_or(species)).or_default();
                *e = (e.0 + hits, e.1 + given.len());
            } else {
                planted += given.len();
                caught += hits;
            }
            let what = if known.is_null() { String::new() } else { format!(" planted {known}") };
            println!("{image} {species:<18}{:<10}{hits}/{}{what}", item["view"].as_str().unwrap_or(""), given.len());
            for v in &given {
                match task {
                    "name" => println!("      {}", v["name"].as_str().unwrap_or("")),
                    "variety" if hits < given.len() => println!("      same {} odd {}: {}", v["same"], v["odd"], v["because"].as_str().unwrap_or("")),
                    "variety" => {}
                    "yardstick" | "better" => println!("      {} {}", v["artist"].as_str().or(v["better"].as_str()).unwrap_or(""), v["because"].as_str().unwrap_or("")),
                    _ => list(v, if task == "defects" { "faults" } else { "problems" }).iter().for_each(|f| println!("      {} {} {}: {}", f["kind"].as_str().unwrap_or(""), f["x"], f["y"], f["what"].as_str().unwrap_or(""))),
                }
            }
        }
        println!("-- {}", right.iter().map(|(s, (h, n))| format!("{s} {h}/{n}")).collect::<Vec<_>>().join(", "));
        if planted > 0 {
            let missed = 1.0 - caught as f32 / planted as f32;
            println!("-- planted faults seen {caught} of {planted}{}", if missed > MISSED_MAX { ": BATCH VOID" } else { "" });
        }
    }
    Ok(())
}
