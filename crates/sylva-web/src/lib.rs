//! Sylva for a web page, through plain exports: `room` for a text, `grow` or `recipe` to work on it, then `out` and `size` for the answer.
//!
//! What `grow` answers is a header in JSON, its length in front as 4 bytes, and then the numbers it points to, ready to hand to the graphics
//! card. An answer stays until the next call.

use glam::{Vec3, Vec4};
use serde_json::json;
use std::sync::Mutex;
use sylva_core::{CrownField, GeneratedAsset, ImageBuf, MeshData, PrototypeMesh, Season, SpeciesRecipe};
use sylva_mesh::MeshOptions;

static OUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Bytes of a corner: place (3 floats), texture (2 floats), direction (4 x 16 bits), colour against the picture's own (4 x 16 bits).
const CORNER: usize = 36;
/// Bytes of a placed part: its matrix by rows of 4, its colour, and how open to the sky it stands.
const PLACED: usize = 64;
/// The coarsest version of all parts together is about this many triangles.
const FEWEST: usize = 3_000_000;
/// Colours are stored as a share of this.
const MOST: f32 = 4.5;

/// Space for a text of `n` bytes. The next `grow` or `recipe` takes it over.
#[unsafe(no_mangle)]
pub extern "C" fn room(n: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; n].into_boxed_slice()).cast()
}

#[unsafe(no_mangle)]
pub extern "C" fn out() -> *const u8 {
    OUT.lock().unwrap().as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn size() -> usize {
    OUT.lock().unwrap().len()
}

/// # Safety
/// `text` comes from `room(n)` and has been filled.
unsafe fn take(text: *mut u8, n: usize) -> String {
    let bytes = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(text, n)) };
    String::from_utf8_lossy(&bytes).into_owned()
}

fn answer(what: Result<Vec<u8>, String>) -> i32 {
    let (bytes, code) = match what {
        Ok(bytes) => (bytes, 1),
        Err(why) => (why.into_bytes(), 0),
    };
    *OUT.lock().unwrap() = bytes;
    code
}

/// The text of a built-in recipe. 1 if there is one, or 0 with the reason in the answer.
///
/// # Safety
/// See `take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn recipe(id: *mut u8, n: usize) -> i32 {
    let id = unsafe { take(id, n) };
    answer(sylva_species::BUILTIN_RECIPES.iter().find(|(k, _)| *k == id).map(|(_, text)| text.as_bytes().to_vec()).ok_or(format!("no plant is called {id}")))
}

/// Grows a plant from a built-in recipe's name or from the text of one. A seed of -1, an `age` below 0 and a `season`
/// beyond 3 leave it to the recipe. 1 if it grew, or 0 with the reason in the answer.
///
/// # Safety
/// See `take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn grow(text: *mut u8, n: usize, seed: f64, age: f32, season: u32, pixels: u32) -> i32 {
    std::panic::set_hook(Box::new(|why| {
        if let Ok(mut out) = OUT.try_lock() {
            *out = why.to_string().into_bytes();
        }
    }));
    let text = unsafe { take(text, n) };
    answer(grown(&text, if seed < 0.0 { None } else { Some(seed as u64) }, age, season, pixels).map(|a| packed(&a)))
}

pub fn grown(text: &str, seed: Option<u64>, age: f32, season: u32, pixels: u32) -> Result<GeneratedAsset, String> {
    let own = text.contains('\n');
    let recipe = if own { SpeciesRecipe::from_toml(text).map_err(|e| e.to_string()) } else { sylva_species::load_builtin(text).map_err(|e| format!("{e:#}")) }?;
    let seed = seed.unwrap_or(recipe.default_seed);
    let recipe = recipe.individual(seed);
    let age = if age < 0.0 { recipe.age } else { age };
    let season = [Season::Spring, Season::Summer, Season::Autumn, Season::Winter].get(season as usize).copied().unwrap_or(recipe.season);
    // One of their own may be wrong, and a mistake would end the whole program later on.
    if own && let Some(why) = sylva_mesh::graph_problem(&recipe, seed, age, season) {
        return Err(why);
    }
    Ok(sylva_mesh::plant(&recipe, seed, age, season, MeshOptions { texture_res: pixels.clamp(64, 2048), ..MeshOptions::HERO }.without_lods()))
}

/// One kind of corner data after the other, and where each begins.
#[derive(Default)]
struct Packed {
    bytes: Vec<u8>,
    draws: Vec<serde_json::Value>,
    pictures: serde_json::Map<String, serde_json::Value>,
}

impl Packed {
    fn floats(&mut self, all: &[f32]) {
        all.iter().for_each(|v| self.bytes.extend(v.to_le_bytes()));
    }

    /// `of` is the colour that stands for the picture as it is; `part` says which part this is and which of its levels. The body is none.
    fn mesh(&mut self, m: &MeshData, kind: u8, of: Vec3, crown: Option<CrownField>, part: Option<(usize, usize)>) {
        if m.indices.is_empty() {
            return;
        }
        let corners = self.bytes.len();
        for i in 0..m.positions.len() {
            let (p, uv) = (m.positions[i], m.uvs.get(i).copied().unwrap_or_default());
            self.floats(&[p.x, p.y, p.z, uv.x, uv.y]);
            let n = m.normals[i].normalize_or(Vec3::Y);
            let open = crown.map_or(1.0, |c| c.ambient(p));
            n.to_array().into_iter().chain([open]).for_each(|v| self.bytes.extend(((v * 32767.0) as i16).to_le_bytes()));
            let c = m.colors.get(i).copied().unwrap_or(of) / of;
            c.to_array().into_iter().chain([MOST]).for_each(|v| self.bytes.extend((((v / MOST).clamp(0.0, 1.0) * 65535.0) as u16).to_le_bytes()));
        }
        let indices = self.bytes.len();
        m.indices.iter().for_each(|i| self.bytes.extend(i.to_le_bytes()));
        self.draws.push(json!({ "kind": kind, "corners": corners, "cornerCount": m.positions.len(), "indices": indices, "indexCount": m.indices.len(), "part": part.map(|p| p.0), "level": part.map(|p| p.1) }));
    }

    fn picture(&mut self, name: &str, b: &ImageBuf) {
        self.pictures.insert(name.into(), json!({ "at": self.bytes.len(), "width": b.width, "height": b.height }));
        self.bytes.extend(&b.data);
    }
}

pub fn packed(a: &GeneratedAsset) -> Vec<u8> {
    let mut p = Packed::default();
    let crown = CrownField::measure(a);
    let of = [a.bark_tint.max(Vec3::splat(0.04)), a.leaf_tint.max(Vec3::splat(0.025)), Vec3::splat(sylva_core::ACCENT_REF)];
    for kind in 0..3u8 {
        p.mesh(&a.skeleton_mesh.split_by_material(kind), kind, of[kind as usize], crown, None);
    }
    let parts = a.organs();
    let (mut low, mut high) = a.skeleton_mesh.positions.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), p| (l.min(*p), h.max(*p)));
    // Every part in full, and then coarser and coarser. The page draws each as fine as its size in the picture calls for.
    let levels = sylva_mesh::lod::part_levels(a, FEWEST);
    let triangles = |m: &PrototypeMesh| m.wood.triangle_count() + m.foliage.triangle_count() + m.accent.triangle_count();
    let mut kinds = Vec::new();
    for k in 0..a.prototypes.len() {
        let (at, mut n) = (p.bytes.len(), 0);
        let (l, h) = [&a.prototypes[k].wood, &a.prototypes[k].foliage, &a.prototypes[k].accent].iter().flat_map(|m| &m.positions).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), p| (l.min(*p), h.max(*p)));
        if l.x > h.x {
            continue;
        }
        for i in (0..parts.len()).filter(|i| parts.proto_id[*i].0 as usize == k) {
            let m = parts.matrix(i);
            let open = parts.sky.get(i).map_or(crown.map_or(1.0, |c| c.ambient(parts.position[i])), |s| s.w);
            let rows: [Vec4; 3] = std::array::from_fn(|r| m.row(r));
            rows.iter().for_each(|r| p.floats(&r.to_array()));
            p.floats(&parts.colour(i).extend(open).to_array());
            n += 1;
            for c in 0..8 {
                let q = m.transform_point3(Vec3::new(if c & 1 == 0 { l.x } else { h.x }, if c & 2 == 0 { l.y } else { h.y }, if c & 4 == 0 { l.z } else { h.z }));
                (low, high) = (low.min(q), high.max(q));
            }
        }
        debug_assert_eq!(p.bytes.len(), at + n * PLACED);
        if n == 0 {
            continue;
        }
        for (level, all) in levels.iter().enumerate() {
            for (kind, m) in [&all[k].wood, &all[k].foliage, &all[k].accent].into_iter().enumerate() {
                p.mesh(m, kind as u8, of[kind], None, Some((kinds.len(), level)));
            }
        }
        kinds.push(json!({ "placed": at, "count": n, "middle": ((l + h) * 0.5).to_array(), "round": (h - l).length() * 0.5, "triangles": levels.iter().map(|all| triangles(&all[k])).collect::<Vec<_>>() }));
    }
    let t = &a.textures;
    for (name, b) in [("bark", &t.bark_albedo), ("bark_slope", &t.bark_normal), ("bark_orm", &t.bark_orm), ("leaf", &t.leaf_albedo), ("leaf_slope", &t.leaf_normal), ("leaf_orm", &t.leaf_orm), ("leaf_through", &t.leaf_sss), ("accent", &t.accent_albedo), ("accent_slope", &t.accent_normal), ("accent_orm", &t.accent_orm)] {
        p.picture(name, b);
    }
    let head = json!({
        "name": a.display_name, "seed": a.seed, "season": format!("{:?}", a.season).to_lowercase(), "low": low.to_array(), "high": high.to_array(), "draws": p.draws, "pictures": p.pictures, "kinds": kinds, "parts": parts.len(), "triangles": a.effective_triangles(),
        "corner": CORNER, "placed": PLACED, "most": MOST, "through": a.accent_through(),
    });
    let mut head = head.to_string().into_bytes();
    head.resize(head.len().next_multiple_of(4), b' ');
    let mut out = Vec::with_capacity(4 + head.len() + p.bytes.len());
    out.extend((head.len() as u32).to_le_bytes());
    out.extend(head);
    out.extend(p.bytes);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every number the header points to has to be there, and every corner that a triangle names.
    #[test]
    fn what_is_packed_can_be_unpacked() {
        for id in ["english_oak", "amanita_mushroom", "mossy_boulder"] {
            let b = packed(&grown(id, Some(3), -1.0, 9, 64).unwrap());
            let n = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
            let head: serde_json::Value = serde_json::from_slice(&b[4..4 + n]).unwrap();
            let body = &b[4 + n..];
            let of = |d: &serde_json::Value, k: &str| d[k].as_u64().unwrap() as usize;
            let draws = head["draws"].as_array().unwrap();
            assert!(!draws.is_empty() && head["triangles"].as_u64().unwrap() > 1000, "{id}");
            for d in draws {
                assert!(of(d, "corners") + of(d, "cornerCount") * CORNER <= of(d, "indices"));
                let at = of(d, "indices");
                let all = body[at..at + of(d, "indexCount") * 4].as_chunks::<4>().0;
                assert!(all.iter().all(|i| (u32::from_le_bytes(*i) as usize) < of(d, "cornerCount")), "{id}");
            }
            for (k, kind) in head["kinds"].as_array().unwrap().iter().enumerate() {
                assert!(of(kind, "placed") + of(kind, "count") * PLACED <= body.len());
                let counts: Vec<u64> = kind["triangles"].as_array().unwrap().iter().map(|n| n.as_u64().unwrap()).collect();
                assert!(counts.is_sorted_by(|a, b| a >= b), "{id}: {counts:?}");
                for (level, count) in counts.iter().enumerate() {
                    let drawn: usize = draws.iter().filter(|d| d["part"] == k && d["level"] == level).map(|d| of(d, "indexCount") / 3).sum();
                    assert_eq!(drawn as u64, *count, "{id}");
                }
            }
            for (name, t) in head["pictures"].as_object().unwrap() {
                assert!(of(t, "at") + of(t, "width") * of(t, "height") * 4 <= body.len(), "{id}: {name}");
            }
        }
    }

    #[test]
    fn a_wrong_recipe_says_what_is_wrong() {
        assert!(grown("no_such_plant", None, -1.0, 9, 64).unwrap_err().contains("no_such_plant"));
        let text = sylva_species::BUILTIN_RECIPES.iter().find(|r| r.0 == "amanita_mushroom").unwrap().1;
        assert!(grown(text, None, -1.0, 9, 64).is_ok());
        let wrong = text.replacen("op = \"", "op = \"x", 1);
        let why = grown(&wrong, None, -1.0, 9, 64).unwrap_err();
        assert!(!why.is_empty() && why.len() < 600, "{why}");
    }
}
