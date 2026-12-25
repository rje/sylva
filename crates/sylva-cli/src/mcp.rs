//! `sylva mcp`: lets an AI agent make plants. Model Context Protocol over stdin and stdout, one JSON-RPC message per line.
//!
//! It reads and writes files only below the folder given at the start, runs no other program and uses no network.

use crate::export::{Order, write};
use crate::new;
use crate::watch::{self, Shot};
use anyhow::{Context, Result, anyhow, bail, ensure};
use image::{GenericImage, RgbaImage};
use serde_json::{Map, Value, json};
use std::io::{BufRead, Write};
use std::path::{Component, Path, PathBuf};
use sylva_core::{Season, SpeciesRecipe, TargetProfile};
use sylva_render::SylvaRenderer;
use sylva_verify::views::{Light, fixed};

/// Newest first. A client that asks for another one is offered the newest.
const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2024-11-05"];

const HELP: &str = "Sylva grows plants from recipes: text files (TOML) with sizes in metres and linear colours. \
Usual way: list_species, new_recipe from the closest species, read_recipe, write_recipe with your changes, render and look at the picture, \
compare with the version before, check, export. A recipe is named by a built-in id or by its file in the working folder. \
write_recipe keeps the version it replaces as <name>.previous.toml.";

/// Name, what it does, whether it only reads, arguments (name, type, required, what it means).
type Tool = (&'static str, &'static str, bool, &'static [(&'static str, &'static str, bool, &'static str)]);

const TOOLS: [Tool; 8] = [
    ("list_species", "Lists the built-in species and the recipe files in the working folder.", true, &[
        ("family", "string", false, "Only this family: broadleaf, conifer, palm, fern, shrub, vine, grass, herbaceous, succulent, fungi or deadwood"),
    ]),
    ("read_recipe", "Returns a recipe's text. Its comments explain the fields.", true, &[RECIPE]),
    ("new_recipe", "Makes <name>.toml in the working folder from an existing recipe, with its own id and seed.", false, &[
        ("name", "string", true, "Small letters, digits and _, such as downy_oak"),
        ("from", "string", true, "Built-in id or recipe file to start from"),
        ("display_name", "string", false, "Name for people"),
    ]),
    ("write_recipe", "Saves a recipe file. Refuses text that is not a valid recipe and says which line is wrong.", false, &[
        ("file", "string", true, "File in the working folder, ending in .toml"),
        ("text", "string", true, "The complete recipe"),
    ]),
    ("render", "Grows a plant and returns a picture of it. Takes seconds.", true, &[
        RECIPE, VIEW, SIZE,
        ("seed", "integer", false, "Another individual of the species"),
        ("age", "number", false, "0.25 to 1.5; 1 is grown up"),
        ("season", "string", false, "spring, summer, autumn or winter"),
        ("state", "string", false, "dead, stump, felled or snowy; stump and felled need a trunk"),
        ("patch", "number", false, "side in metres of a square of ground cover made of this plant; squares of all seeds fit together"),
        ("save_as", "string", false, "Also save the picture as this .png in the working folder"),
    ]),
    ("compare", "Shows two pictures or two recipes side by side, a on the left, and measures how much they differ.", true, &[
        ("a", "string", true, "A .png in the working folder, a recipe file or a built-in id"),
        ("b", "string", true, "The same kind of thing as a"),
        VIEW, SIZE,
    ]),
    ("check", "Looks for faults: inverted, degenerate, open or loose pieces of the mesh; or detail levels that do not match the plant.", true, &[
        RECIPE,
        ("what", "string", false, "geometry (default) or levels, which is much slower"),
        ("thorough", "boolean", false, "geometry of 36 plants of several ages instead of one"),
    ]),
    ("export", "Writes the plant for game engines and Blender: USD always, glTF and compressed textures if asked.", false, &[
        RECIPE,
        ("folder", "string", false, "Where to, in the working folder; export/<id> if absent"),
        ("target", "string", false, "standard, lod or ue5.7"),
        ("tex_res", "integer", false, "Bark texture size: 512, 1024 (default), 2048 or 4096"),
        ("gltf", "boolean", false, "Also glTF"),
        ("ktx2", "boolean", false, "Also block-compressed KTX2 textures"),
        ("usdz", "boolean", false, "Also one .usdz file"),
        ("seed", "integer", false, "Another individual of the species"),
        ("age", "number", false, "0.25 to 1.5; 1 is grown up"),
        ("season", "string", false, "spring, summer, autumn or winter"),
        ("state", "string", false, "dead, stump, felled or snowy; stump and felled need a trunk"),
        ("patch", "number", false, "side in metres of a square of ground cover made of this plant; squares of all seeds fit together"),
    ]),
];
const RECIPE: (&str, &str, bool, &str) = ("recipe", "string", true, "Built-in id, or recipe file in the working folder");
const VIEW: (&str, &str, bool, &str) =
    ("view", "string", false, "sheet (four pictures, not for compare), plant (default), above, below, leaf_0.5m, leaf_3m, bark_0.5m, bark_3m, fork_3m");
const SIZE: (&str, &str, bool, &str) = ("size", "integer", false, "Pixels, 128 to 1600; 800 if absent");

struct Server {
    root: PathBuf,
    /// Made with the first picture.
    renderer: Option<SylvaRenderer>,
}

/// The arguments of one call.
struct Args<'a>(&'a Map<String, Value>);

impl Args<'_> {
    fn get<T>(&self, name: &str, wanted: &str, read: impl Fn(&Value) -> Option<T>) -> Result<Option<T>> {
        self.0.get(name).filter(|v| !v.is_null()).map(|v| read(v).with_context(|| format!("{name} must be {wanted}, not {v}"))).transpose()
    }
    fn text(&self, name: &str) -> Result<Option<String>> {
        self.get(name, "a text", |v| v.as_str().map(str::to_string))
    }
    fn need(&self, name: &str) -> Result<String> {
        self.text(name)?.with_context(|| format!("{name} is missing"))
    }
    fn whole(&self, name: &str) -> Result<Option<u64>> {
        self.get(name, "a whole number", Value::as_u64)
    }
    fn yes(&self, name: &str) -> Result<bool> {
        Ok(self.get(name, "true or false", Value::as_bool)?.unwrap_or(false))
    }
    fn season(&self) -> Result<Option<Season>> {
        self.text("season")?.map(|s| crate::parse_season(&s)).transpose()
    }
    fn state(&self) -> Result<Option<sylva_core::PlantState>> {
        self.text("state")?.map(|s| sylva_core::PlantState::parse(&s).map_err(anyhow::Error::msg)).transpose()
    }
    fn age(&self) -> Result<Option<f32>> {
        Ok(self.get("age", "a number", Value::as_f64)?.map(|a| (a as f32).clamp(sylva_core::AGE_MIN, sylva_core::AGE_MAX)))
    }
    fn patch(&self) -> Result<Option<f32>> {
        Ok(self.get("patch", "a number", Value::as_f64)?.map(|m| m as f32))
    }
    fn shot(&self) -> Result<Shot> {
        let size = self.whole("size")?.unwrap_or(800);
        ensure!((128..=1600).contains(&size), "size must be from 128 to 1600");
        Ok(Shot {
            view: self.text("view")?.unwrap_or_else(|| "plant".into()),
            size: size as u32,
            tex_res: 1024,
            seed: self.whole("seed")?,
            age: self.age()?,
            season: self.season()?,
            state: self.state()?,
            patch: self.patch()?,
        })
    }
}

fn say(text: impl Into<String>) -> Value {
    json!({ "type": "text", "text": text.into() })
}

fn show(img: &RgbaImage) -> Result<Value> {
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png)?;
    Ok(json!({ "type": "image", "data": base64(png.get_ref()), "mimeType": "image/png" }))
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            out.push(if k <= c.len() { LETTERS[(n >> (18 - 6 * k)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

impl Server {
    /// A path in the working folder. Anything that leads out of it, also through a link, is refused.
    fn inside(&self, path: &str) -> Result<PathBuf> {
        let p = Path::new(path);
        let plain = p.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
        ensure!(plain && !path.trim().is_empty(), "'{path}' must be a path inside the working folder, without '..'");
        let full = self.root.join(p);
        let known = full.ancestors().find(|a| a.symlink_metadata().is_ok()).context("the working folder is gone")?;
        ensure!(known.canonicalize().is_ok_and(|k| k.starts_with(&self.root)), "'{path}' leads out of the working folder");
        Ok(full)
    }

    /// The text of a built-in recipe or of a file in the working folder. A file wins over a built-in of the same name.
    fn text(&self, recipe: &str) -> Result<String> {
        if sylva_species::list_builtin_ids().contains(&recipe) && !self.root.join(recipe).exists() {
            return new::text_of(recipe);
        }
        let file = self.inside(recipe)?;
        std::fs::read_to_string(&file).map_err(|_| anyhow!("'{recipe}' is neither a built-in species nor a file in the working folder; list_species shows both"))
    }

    fn recipe(&self, recipe: &str) -> Result<SpeciesRecipe> {
        let r = watch::parse(&self.text(recipe)?)?;
        // Export makes file names from it.
        ensure!(new::is_good_id(&r.id), "id = \"{}\": use small letters, digits and _, and start with a letter", r.id);
        Ok(r)
    }

    fn renderer(&mut self) -> Result<&SylvaRenderer> {
        if self.renderer.is_none() {
            self.renderer = Some(SylvaRenderer::new_headless()?);
        }
        self.renderer.as_ref().context("no renderer")
    }

    fn call(&mut self, tool: &Tool, args: &Args) -> Result<Vec<Value>> {
        if let Some(odd) = args.0.keys().find(|k| !tool.3.iter().any(|a| a.0 == k.as_str())) {
            bail!("{} has no argument '{odd}'", tool.0);
        }
        match tool.0 {
            "list_species" => self.list(args),
            "read_recipe" => Ok(vec![say(self.text(&args.need("recipe")?)?)]),
            "new_recipe" => {
                let (name, from) = (args.need("name")?, args.need("from")?);
                let text = new::derive(&self.text(&from)?, &name, args.text("display_name")?.as_deref())?;
                let file = self.inside(&format!("{name}.toml"))?;
                ensure!(!file.exists(), "{name}.toml exists already");
                std::fs::write(&file, &text)?;
                Ok(vec![say(format!("Wrote {name}.toml, a copy of {from} with its own id and seed.")), say(text)])
            }
            "write_recipe" => self.save(args),
            "render" => {
                let (r, shot) = (self.recipe(&args.need("recipe")?)?, args.shot()?);
                let save = args.text("save_as")?.map(|s| self.png(&s)).transpose()?;
                let asset = watch::grow(&r, &shot)?;
                let img = watch::draw(self.renderer()?, &asset, &shot)?;
                if let Some(p) = save {
                    img.save(p)?;
                }
                Ok(vec![say(facts(&r.id, &asset)), show(&img)?])
            }
            "compare" => self.compare(args),
            "check" => self.check(args),
            _ => self.export(args),
        }
    }

    fn png(&self, name: &str) -> Result<PathBuf> {
        ensure!(name.ends_with(".png"), "'{name}' must end in .png");
        let p = self.inside(name)?;
        std::fs::create_dir_all(p.parent().context("no folder")?)?;
        Ok(p)
    }

    fn list(&self, args: &Args) -> Result<Vec<Value>> {
        let family = args.text("family")?;
        let wanted = |r: &SpeciesRecipe| family.as_ref().is_none_or(|f| r.family.eq_ignore_ascii_case(f));
        let mut all = sylva_species::load_all_builtin()?;
        all.sort_by(|a, b| (&a.family, &a.id).cmp(&(&b.family, &b.id)));
        let row = |name: &str, r: &SpeciesRecipe| format!("{name} | {} | {} | {} m", r.family, r.display_name, r.growth.height);
        let mut out = vec!["Built-in: id | family | name | height".to_string()];
        out.extend(all.iter().filter(|r| wanted(r)).map(|r| row(&r.id, r)));
        out.push("\nFiles in the working folder:".into());
        let mut files: Vec<PathBuf> = std::fs::read_dir(&self.root)?.filter_map(|e| Some(e.ok()?.path())).collect();
        files.sort();
        for f in files.iter().filter(|f| f.extension().is_some_and(|e| e == "toml")) {
            let name = f.file_name().unwrap_or_default().to_string_lossy();
            match self.recipe(&name) {
                Ok(r) if wanted(&r) => out.push(row(&name, &r)),
                Ok(_) => {}
                Err(e) => out.push(format!("{name} | not a valid recipe: {}", e.to_string().lines().next().unwrap_or(""))),
            }
        }
        Ok(vec![say(out.join("\n"))])
    }

    fn save(&self, args: &Args) -> Result<Vec<Value>> {
        let (name, text) = (args.need("file")?, args.need("text")?);
        ensure!(name.ends_with(".toml"), "'{name}' must end in .toml");
        let file = self.inside(&name)?;
        let r = watch::parse(&text).context("nothing was saved")?;
        ensure!(new::is_good_id(&r.id), "nothing was saved: id must be small letters, digits and _, and start with a letter");
        std::fs::create_dir_all(file.parent().context("no folder")?)?;
        let mut said = format!("Saved {name}.");
        if file.exists() && std::fs::read_to_string(&file)? != text {
            let previous = format!("{}.previous.toml", name.trim_end_matches(".toml"));
            std::fs::copy(&file, self.inside(&previous)?)?;
            said += &format!(" The version before is {previous}.");
        }
        std::fs::write(&file, text)?;
        Ok(vec![say(said)])
    }

    fn compare(&mut self, args: &Args) -> Result<Vec<Value>> {
        let (a, b, shot) = (args.need("a")?, args.need("b")?, args.shot()?);
        let pictures = (a.ends_with(".png"), b.ends_with(".png"));
        ensure!(pictures.0 == pictures.1, "compare two pictures or two recipes, not one of each");
        let mut said = Vec::new();
        let (left, right) = if pictures.0 {
            let open = |p: &str| -> Result<RgbaImage> { Ok(image::open(self.inside(p)?).with_context(|| format!("cannot read {p}"))?.to_rgba8()) };
            (open(&a)?, open(&b)?)
        } else {
            let (one, two) = (watch::grow(&self.recipe(&a)?, &shot)?, watch::grow(&self.recipe(&b)?, &shot)?);
            said.push(say(format!("a, left: {}\nb, right: {}", facts(&a, &one), facts(&b, &two))));
            // One camera for both, so that differences in size show.
            let views = fixed(&one, 35f32.to_radians(), Light::Front);
            let v = views.iter().find(|v| v.name == shot.view).with_context(|| format!("there is no view '{}' to compare", shot.view))?;
            let gpu = self.renderer()?;
            let picture = |p| gpu.render_supersampled(&gpu.upload_asset(p), &v.camera, shot.size, shot.size, 2, &v.settings);
            (picture(&one)?, picture(&two)?)
        };
        if left.dimensions() == right.dimensions() {
            let apart: Vec<u8> = left.pixels().zip(right.pixels()).map(|(p, q)| (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap_or(0)).collect();
            let n = apart.len().max(1) as f32;
            said.push(say(format!(
                "{:.1}% of the pixels differ by more than 8 of 255; mean difference {:.2}",
                apart.iter().filter(|d| **d > 8).count() as f32 * 100.0 / n,
                apart.iter().map(|d| f32::from(*d)).sum::<f32>() / n
            )));
        } else {
            said.push(say(format!("The sizes differ: {:?} and {:?}", left.dimensions(), right.dimensions())));
        }
        let mut both = RgbaImage::from_pixel(left.width() + right.width() + 8, left.height().max(right.height()), image::Rgba([255; 4]));
        both.copy_from(&left, 0, 0)?;
        both.copy_from(&right, left.width() + 8, 0)?;
        said.push(show(&both)?);
        Ok(said)
    }

    fn check(&self, args: &Args) -> Result<Vec<Value>> {
        let r = self.recipe(&args.need("recipe")?)?;
        let gate = match args.text("what")?.as_deref() {
            None | Some("geometry") => 4,
            Some("levels") => 6,
            Some(other) => bail!("what must be geometry or levels, not '{other}'"),
        };
        let limits: sylva_verify::Limits = toml::from_str(include_str!("../../../quality/gates.toml"))?;
        // The level check answers only for species that are asked for by name.
        let named = gate == 6 || args.yes("thorough")?;
        let recipes = [r];
        let card = sylva_verify::run(&sylva_verify::Request { recipes: &recipes, named, glance: true, limits: &limits, gates: &[gate] })?;
        let g = &card[usize::from(gate) - 1];
        // Without `named` the gate has nobody to answer for, so the table is the answer.
        let verdict = if named { format!("{}: {}", g.name, if g.measured.is_empty() { g.status.label() } else { &g.measured }) } else { g.name.to_string() };
        Ok(vec![say(format!("{verdict}\n{}\nA clean table is not a finished plant: look at pictures too.", g.details.join("\n")))])
    }

    fn export(&self, args: &Args) -> Result<Vec<Value>> {
        let mut r = self.recipe(&args.need("recipe")?)?;
        r.age = args.age()?.unwrap_or(r.age);
        r.season = args.season()?.unwrap_or(r.season);
        crate::set_state(&mut r, args.state()?)?;
        crate::set_patch(&mut r, args.patch()?)?;
        if let Some(t) = args.text("target")? {
            r.target = TargetProfile::parse(&t).context("target must be standard, lod or ue5.7")?;
        }
        let tex_res = args.whole("tex_res")?.unwrap_or(1024);
        ensure!([512, 1024, 2048, 4096].contains(&tex_res), "tex_res must be 512, 1024, 2048 or 4096");
        let name = args.text("folder")?.unwrap_or_else(|| format!("export/{}", crate::folder_of(&r)));
        let dir = self.inside(&name)?;
        let order = Order { target: r.target, usdz: args.yes("usdz")?, gltf: args.yes("gltf")?, ktx2: args.yes("ktx2")?, impostor: None, ue_external_refs: false };
        let asset = crate::generate_hero(&r, args.whole("seed")?.unwrap_or(r.default_seed), r.age, r.season, tex_res as u32);
        write(&asset, &r, &order, &dir)?;
        let mut files = Vec::new();
        list_files(&dir, "", &mut files)?;
        Ok(vec![say(format!("{}\nIn {name}, start with manifest.json:\n{}", facts(&r.id, &asset), files.join("\n")))])
    }

    fn answer(&mut self, request: &Value) -> Result<Value, (i32, String)> {
        let params = &request["params"];
        match request["method"].as_str().unwrap_or("") {
            "initialize" => {
                let asked = params["protocolVersion"].as_str().unwrap_or("");
                Ok(json!({
                    "protocolVersion": VERSIONS.iter().find(|v| **v == asked).unwrap_or(&VERSIONS[0]),
                    "serverInfo": { "name": "sylva", "version": env!("CARGO_PKG_VERSION") },
                    "capabilities": { "tools": {} },
                    "instructions": HELP,
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": TOOLS.iter().map(describe).collect::<Vec<_>>() })),
            "tools/call" => {
                let name = params["name"].as_str().unwrap_or("");
                let tool = TOOLS.iter().find(|t| t.0 == name).ok_or_else(|| (-32602, format!("there is no tool '{name}'")))?;
                let none = Map::new();
                let args = Args(params["arguments"].as_object().unwrap_or(&none));
                let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.call(tool, &args)));
                let done = done.unwrap_or_else(|_| Err(anyhow!("these values cannot be grown")));
                Ok(match done {
                    Ok(content) => json!({ "content": content, "isError": false }),
                    Err(e) => json!({ "content": [say(format!("{e:#}"))], "isError": true }),
                })
            }
            other => Err((-32601, format!("there is no method '{other}'"))),
        }
    }
}

fn facts(name: &str, a: &sylva_core::GeneratedAsset) -> String {
    let c = a.nanite_cost();
    format!("{name}: {:.2} m tall, {} triangles stored, {} parts placed {} times", a.drawn_height(), c.stored_triangles, c.parts, c.instances)
}

fn describe(t: &Tool) -> Value {
    let fields: Map<String, Value> = t.3.iter().map(|a| (a.0.to_string(), json!({ "type": a.1, "description": a.3 }))).collect();
    let required: Vec<_> = t.3.iter().filter(|a| a.2).map(|a| a.0).collect();
    json!({
        "name": t.0,
        "description": t.1,
        "inputSchema": { "type": "object", "properties": fields, "required": required, "additionalProperties": false },
        "annotations": { "readOnlyHint": t.2, "openWorldHint": false },
    })
}

fn list_files(dir: &Path, under: &str, out: &mut Vec<String>) -> Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<std::io::Result<_>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = format!("{under}{}", e.file_name().to_string_lossy());
        if e.file_type()?.is_dir() {
            list_files(&e.path(), &format!("{name}/"), out)?;
        } else {
            out.push(format!("{name}  {} KB", e.metadata()?.len().div_ceil(1024)));
        }
    }
    Ok(())
}

/// Serves until the input ends.
pub fn serve(folder: &Path, input: impl BufRead, mut output: impl Write) -> Result<()> {
    let root = folder.canonicalize().with_context(|| format!("there is no folder {}", folder.display()))?;
    ensure!(root.is_dir(), "{} is not a folder", folder.display());
    let mut server = Server { root, renderer: None };
    for line in input.split(b'\n') {
        let line = line?;
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let failed = |id: &Value, code: i32, message: String| json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } });
        let reply = match serde_json::from_slice::<Value>(&line) {
            Err(e) => failed(&Value::Null, -32700, e.to_string()),
            Ok(r) if r["method"].is_null() && (!r["result"].is_null() || !r["error"].is_null()) => continue,
            Ok(r) if r["jsonrpc"] != "2.0" || !r["method"].is_string() => failed(&r["id"], -32600, "not a JSON-RPC 2.0 request".into()),
            // Notifications get no answer.
            Ok(r) if r.get("id").is_none() => continue,
            Ok(r) => match server.answer(&r) {
                Ok(result) => json!({ "jsonrpc": "2.0", "id": r["id"], "result": result }),
                Err((code, message)) => failed(&r["id"], code, message),
            },
        };
        writeln!(output, "{reply}")?;
        output.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard() {
        for (plain, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE=")] {
            assert_eq!(base64(plain.as_bytes()), coded);
        }
    }

    /// A session without pictures: what an agent does with recipes, and what it must not be able to do.
    #[test]
    fn a_session_stays_in_its_folder() {
        let top = std::env::temp_dir().join(format!("sylva_mcp_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        let dir = top.join("work");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(top.join("secret.toml"), "outside").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&top, dir.join("out")).unwrap();
        let call = |id: u32, tool: &str, args: Value| json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": tool, "arguments": args } }).to_string();
        let lines = [
            json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }).to_string(),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string(),
            call(1, "new_recipe", json!({ "name": "small_oak", "from": "english_oak" })),
            call(2, "read_recipe", json!({ "recipe": "small_oak.toml" })),
            call(3, "write_recipe", json!({ "file": "small_oak.toml", "text": "id = 3" })),
            call(4, "read_recipe", json!({ "recipe": "../secret.toml" })),
            call(5, "read_recipe", json!({ "recipe": "out/secret.toml" })),
            call(6, "write_recipe", json!({ "file": "/tmp/x.toml", "text": "" })),
            call(7, "render", json!({ "recipe": "small_oak.toml", "colour": "red" })),
            call(8, "no_such_tool", json!({})),
            "{ broken".to_string(),
        ];
        let mut said = Vec::new();
        serve(&dir, lines.join("\n").as_bytes(), &mut said).unwrap();
        let said: Vec<Value> = String::from_utf8(said).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(said.len(), 10, "one answer per request, none for the notification");
        assert_eq!(said[0]["result"]["protocolVersion"], "2025-06-18");
        let failed: Vec<bool> = said[1..8].iter().map(|r| r["result"]["isError"].as_bool().unwrap()).collect();
        assert_eq!(failed, [false, false, true, true, true, true, true], "{said:#?}");
        assert!(said[2]["result"]["content"][0]["text"].as_str().unwrap().contains("id = \"small_oak\""));
        assert_eq!(said[8]["error"]["code"], -32602);
        assert_eq!(said[9]["error"]["code"], -32700);
        let _ = std::fs::remove_dir_all(&top);
    }
}
