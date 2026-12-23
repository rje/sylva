# Import test in MAGE

How to do for MAGE what `engines/blender/check_import.py` does for Blender (gate 13). `/Users/rje/src/rust/mage` is only
read; all work happens in a copy. Read on 2026-12-23 at commit `e588cc9`, with a clean working tree. **Nothing here has
been compiled or run.** Paths without a leading `/` are in MAGE.

## In short

- `mage-bake flora` runs `sylva build`, imports the folder and writes one `.magepak` per plant.
- No existing program draws a plant with a given camera and light. The nearest is `mage-ctl models`
  (`crates/mage-ctl/src/model_sheet.rs`). The test adds one example program to the copy, given [below](#the-program).
- MAGE's sun and sky have fixed colours (`crates/mage-render-world/src/shaders/shared/light.wgsl:10`, `:20`). The
  renderer can load changed shaders while running (`crates/mage-render-world/src/reload.rs:34`), so the program replaces
  them without a change to the engine.
- Expect coverage and outline to pass and brightness to be the hard part: see [Expected differences](#expected-differences).

## 1. Copy

`docs/GOAL.md` line 78 says that MAGE has uncommitted work, so copy the working tree and note its state.

```sh
S=<scratch folder>
git --no-optional-locks -C /Users/rje/src/rust/mage rev-parse HEAD > $S/mage-state.txt
git --no-optional-locks -C /Users/rje/src/rust/mage status --short >> $S/mage-state.txt
git --no-optional-locks -C /Users/rje/src/rust/mage diff | shasum -a 256 >> $S/mage-state.txt
rsync -a --exclude /target --exclude /assets_cache --exclude /captures --exclude /dist --exclude /.git --exclude /.mage \
  --exclude '/models/baked/*.magepak' /Users/rje/src/rust/mage/ $S/mage/
```

That leaves about 60 MB of about 6 GB. `games/` has to come along: it holds members of the workspace, and they include
`models/*.json` and `models/baked/catalog.json`. No dependency lies outside the repository.

## 2. Bake

`docs/GOAL.md` line 52 places the plant list in `games/wilds/assets/flora.json`. It is now `models/flora.json`.

`$S/six.json`, without `levels`, so that MAGE keeps Sylva's own (`FloraEntry`, `crates/mage-bake/src/sylva_import.rs:25`):

```json
[
  {"archetype": "english_oak", "species": "english_oak"},
  {"archetype": "norway_spruce", "species": "norway_spruce"},
  {"archetype": "saguaro_cactus", "species": "saguaro_cactus"},
  {"archetype": "sword_fern", "species": "sword_fern"},
  {"archetype": "meadow_grass", "species": "meadow_grass"},
  {"archetype": "amanita_mushroom", "species": "amanita_mushroom"}
]
```

The importer calls `sylva build <species> --target standard --force-impostor --tex-res N --out <dir>/<archetype>`
(`sylva_import.rs:449`). A small script adds the reference pictures, so that they show the very plant that is imported:

```sh
printf '#!/bin/sh\nexec /Users/rje/src/rust/sylva/target/release/sylva "$@" --reference\n' > $S/sylva-ref
chmod +x $S/sylva-ref
cd $S/mage
export CARGO_TARGET_DIR=$S/mage-target
cargo run --release --locked -p mage-bake -- flora $S/six.json --out-dir $S/paks --sylva $S/sylva-ref --keep-exports $S/exports
```

`--sylva` is read in `crates/mage-bake/src/main.rs:44`, `--keep-exports` in `:299`. The plants pass "no manual step" if
this ends without an error and writes six files.

## 3. Draw and compare

Save the program as `$S/mage/crates/mage-bake/examples/sylva_check.rs`. `mage-bake` already depends on all it needs.

```sh
for p in english_oak norway_spruce saguaro_cactus sword_fern meadow_grass amanita_mushroom; do
  cargo run --release --locked -p mage-bake --example sylva_check -- $S/paks/$p.magepak $S/exports/$p
done
cargo run --release --locked -p mage-ctl -- models $S/paks/sword_fern.magepak   # to look at a plant in MAGE's own light
```

It prints the `IMPORT PASS|FAIL` line of the Blender check, and writes `reference/mage.json` and `reference/mage_<view>.png`
into the export. Those pictures hold scene light divided by 8, so they look dark.

Then bake and check again with the settings of games, taken from `models/flora.json`: trees have
`"levels": [[1.0, 60000], ...]`, and the fern has 1024 pixels, 2694 triangles and `picture_below`. That shows what
thinning costs. Report it, but judge the import by the first run. Remove `$S/mage-target` afterwards.

What the program does, and why:

| Step | Reason |
|---|---|
| Keeps only the first level and drops the impostor | Sylva's `levels` pictures show LOD0. MAGE chooses by the share of the view height (`crates/mage-render-world/src/frame.rs:63`) |
| Lowers `wind_sway` to 0.04 | The vertex shader bends plants above 0.05, even at time 0 (`primitives.wgsl:81`). 0 would not do: cut-out materials then get 1 (`crates/mage-render-world/src/material.rs:163`) |
| Turns off all effects but shadows | No terrain, grass, sky, bloom, occlusion on screen or bounced light |
| Sets `sun_elevation_deg` 44 and `sun_azimuth_deg` 138 from `to_sun` | `sun_direction` in `crates/mage-scene/src/lib.rs:241` |
| Replaces `daylight()`, `sky_light()` and `cloud_shadow()` | Sylva's `sun` times pi, because `fs_prim` divides by it; Sylva's sky divided by 0.9, because `fs_prim` multiplies by it (`primitives.wgsl:284`) |
| Replaces the end of `fs_composite` | No tone curve, tint, vignette or dither. Alpha says whether a pixel differs from the background (`frame.rs:789`) |
| Enlarges small plants and moves the camera away as much | Leaves within 1.5 m of the camera dissolve (`primitives.wgsl:189`). The picture stays the same, except for the shadow offset below |
| Draws 1536 by 1536 and averages 3 by 3 | The High level draws at most 3.7 million pixels (`crates/mage-render-world/src/quality.rs:82`) |

It stops with a message if one of the replaced lines is no longer there exactly once. All five were on that day.

Height is printed, not judged: LOD0 is made of cards for some plants, and their clear corners stick out. The outline,
within 1%, stands for it, as in the Blender check.

## What the importer takes

From `import_sylva` (`crates/mage-bake/src/sylva_import.rs:288`):

- `manifest.json`: names, `lod_foliage_mode`, `lod_alpha_threshold`, `lod_max_screen_height_fraction`, `tint_primvar`,
  `impostor_recommended`, `has_accent`, wind amplitude (`:58`).
- `impostor_meta.json` (`:76`).
- `layers/lod_meshes.usdc`: `/LODAssembly/LOD0..3/{Bark,Foliage,Accent}` with points, normals, tangents, `st`,
  `sylva:tint`, `sylva:windWeight` (`:177`, `:296`).
- `textures/`: albedo, normal, ORM and SSS of bark, leaves or cards, accents and impostor (`:341`).

It ignores the glTF files, **the full plant with its placed twigs** (`geo_nanite.usdc`), the skeleton, collision,
`*_transmission`, `bark_height`, winter pictures, and the manifest's height and bounds. So only `levels` can be compared,
not `full`. The open sky per vertex is not in the USD at all; MAGE computes its own shade.

## Expected differences

These are in the engine or its importer, not in the test:

1. Leaves whose mean brightness exceeds 0.12 are darkened to that (`crates/mage-bake/src/leaves.rs:13`). The `colour`
   figure shows it alone, together with the next one.
2. Plants below 3 m get shade computed anew (`leaves.rs:17`), stored with the vertices.
3. Occlusion also dims the sun (`primitives.wgsl:278`).
4. Leaf shadows ignore the nearest 0.27 m (`primitives.wgsl:264`). A plant smaller than that hardly shades itself.
5. Light through leaves follows another formula (`diffuse_sun`, `light.wgsl:52`).

If brightness fails, `sun`, `sky` and `colour` say which of them it is. If the engine then needs a change, make it in the
copy, keep it as a patch file against the noted commit, and report **PASS WITH PATCH** (`docs/GOAL.md` line 78). Do not
move the limits.

Gate 13 also asks for a whole biome pack. That is not part of step 6, and not covered here.

## Unsure

- Whether the program compiles. Its calls were compared with the signatures; it was only parsed by `rustfmt`.
- Whether `sylva build --target standard --reference` writes `levels` pictures for all six. The examples at hand came
  from `--gltf --reference`.
- Whether the mean light of leaves stays below 8. Brighter pixels are cut off.
- Whether four frames are enough for all shadow cascades. If two runs differ, draw more.

## The program

```rust
//! Compares a plant baked from Sylva with Sylva's own pictures, in Sylva's light.
//!
//!     cargo run --release -p mage-bake --example sylva_check -- <plant.magepak> <export folder>

use std::path::{Path, PathBuf};

use mage_assets::PakAsset;
use mage_gpu::{GpuContext, OffscreenTarget};
use mage_math::WorldPos;
use mage_render_world::{QualityLevel, RenderFeatures, WorldRenderer};
use mage_scene::{AtmosphereParams, CameraState, ExtractedScene, WeatherKind, WeatherParams};
use mage_world::HeightSampler;
use serde_json::{Value, json};

/// Pixels drawn for one of Sylva's, along each side. More than 3 exceed what the High level draws.
const FINER: usize = 3;
/// Scene light is stored in 8 bits, divided by this.
const RANGE: f64 = 8.0;
const LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];

type Error = Box<dyn std::error::Error>;
type Picture = Vec<[f64; 4]>;

struct Floor;

impl HeightSampler for Floor {
    fn height_at(&self, _: f64, _: f64) -> f64 {
        0.0
    }
    fn sea_level(&self) -> f64 {
        -100.0
    }
    fn biome_at(&self, _: f64, _: f64, _: f64, _: f32) -> &'static str {
        "floor"
    }
}

fn vector(v: &Value) -> [f64; 3] {
    [0, 1, 2].map(|i| v[i].as_f64().expect("a number"))
}

/// MAGE's shaders with Sylva's light and without the finishing of pictures, in a folder of their own.
fn shaders(light: &Value, bare_color: bool) -> Result<PathBuf, Error> {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mage-render-world/src/shaders");
    let to = std::env::temp_dir().join(format!("sylva-check-{}-{bare_color}", std::process::id()));
    std::fs::create_dir_all(to.join("shared"))?;
    for part in ["", "shared"] {
        for file in std::fs::read_dir(from.join(part))? {
            let file = file?.path();
            if file.extension().is_some_and(|e| e == "wgsl") {
                std::fs::copy(&file, to.join(part).join(file.file_name().ok_or("no name")?))?;
            }
        }
    }
    let vec3 = |key: &str| {
        let [r, g, b] = vector(&light[key]);
        format!("vec3<f32>({r:?}, {g:?}, {b:?})")
    };
    let edit = |file: &str, old: &str, new: &str| -> Result<(), Error> {
        let text = std::fs::read_to_string(to.join(file))?;
        if text.matches(old).count() != 1 {
            return Err(format!("{file} has changed: look for {old:?}").into());
        }
        Ok(std::fs::write(to.join(file), text.replace(old, new))?)
    };
    // `sun` is what a white matte surface reflects, and the shader divides by pi.
    edit(
        "shared/light.wgsl",
        "    return Daylight(dir, sun, overcast);",
        &format!("    return Daylight(dir, {} * 3.14159265 * frame.sun_dir.w, 0.0);", vec3("sun")),
    )?;
    // `fs_prim` weighs the sky with 0.9.
    edit(
        "shared/light.wgsl",
        "    return mix(clear, gray, overcast) * frame.fog_params.z;",
        &format!("    return mix({}, {}, n.y * 0.5 + 0.5) / 0.9;", vec3("sky_down"), vec3("sky_up")),
    )?;
    edit(
        "shared/cover.wgsl",
        "    return mix(1.0, 0.5, thick * smoothstep(-0.02, 0.20, sun_dir.y));",
        "    return 1.0;",
    )?;
    // Scene light as it is, and as alpha whether anything was drawn over the background (`record_scene`).
    edit(
        "postprocess.wgsl",
        "    return vec4<f32>(col, 1.0);",
        &format!(
            "    let raw = textureLoad(t_src, vec2<i32>(in.pos.xy), 0).rgb;
    let drawn = any(abs(raw - vec3<f32>(0.12, 0.16, 0.24)) > vec3<f32>(0.0005));
    return select(vec4<f32>(0.0), vec4<f32>(raw / {RANGE:?}, 1.0), drawn);"
        ),
    )?;
    if bare_color {
        edit(
            "primitives.wgsl",
            "    return vec4<f32>(lit, final_alpha);",
            "    return vec4<f32>(albedo, final_alpha);",
        )?;
    }
    Ok(to)
}

/// Undoes Sylva's tone curve.
fn scene_light(display: f64) -> f64 {
    let y = display.min(0.995).powf(2.2);
    let (a, b) = (2.43 * y - 2.51, 0.59 * y - 0.03);
    (-b - (b * b - 0.56 * a * y).max(0.0).sqrt()) / (2.0 * a) / 0.92
}

fn sylva_picture(path: &Path) -> Result<Picture, Error> {
    let undo = |px: &image::Rgba<u8>| {
        let [r, g, b, a] = px.0.map(|v| f64::from(v) / 255.0);
        let light = |v: f64| scene_light((v / a.max(1.0 / 255.0)).min(1.0)) * a;
        [light(r), light(g), light(b), a]
    };
    Ok(image::open(path)?.to_rgba8().pixels().map(undo).collect())
}

fn mage_picture(bytes: &[u8], size: usize) -> Picture {
    let linear = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let mut picture = vec![[0.0; 4]; size * size];
    for (i, px) in bytes.chunks_exact(4).enumerate() {
        let (x, y) = (i % (size * FINER) / FINER, i / (size * FINER) / FINER);
        let light = [linear(px[0]) * RANGE, linear(px[1]) * RANGE, linear(px[2]) * RANGE, f64::from(px[3]) / 255.0];
        for (sum, v) in picture[y * size + x].iter_mut().zip(light) {
            *sum += v / (FINER * FINER) as f64;
        }
    }
    picture
}

/// Rows with the plant in it, coverage, and mean scene light.
fn measure(picture: &Picture, size: usize) -> (f64, f64, [f64; 3]) {
    let drawn = |row: &[[f64; 4]]| row.iter().any(|px| px[3] > 0.05);
    let first = picture.chunks(size).position(drawn).unwrap_or(0);
    let last = picture.chunks(size).rposition(drawn).unwrap_or(0);
    let cover: f64 = picture.iter().map(|px| px[3]).sum();
    let light = [0, 1, 2].map(|c| picture.iter().map(|px| px[c]).sum::<f64>() / cover);
    ((last - first) as f64, cover, light)
}

fn main() -> Result<(), Error> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [pak_path, export] = args.as_slice() else { return Err("usage: sylva_check <plant.magepak> <export>".into()) };
    let reference = export.join("reference");
    let doc: Value = serde_json::from_slice(&std::fs::read(reference.join("views.json"))?)?;
    let manifest: Value = serde_json::from_slice(&std::fs::read(export.join("manifest.json"))?)?;
    let size = doc["size"].as_u64().ok_or("no size")? as usize;
    let fov = doc["fov_y_deg"].as_f64().ok_or("no field of view")? as f32;
    let side = (size * FINER) as u32;

    let mut pak = PakAsset::from_bytes(&std::fs::read(pak_path)?).map_err(|e| e.to_string())?;
    let bounds = pak.catalog.local_bounds;
    let (height, want_height) = (bounds.max.y - bounds.min.y, manifest["height_m"].as_f64().ok_or("no height")?);
    // Sylva's pictures show the most detailed level.
    pak.lods.truncate(1);
    pak.lod_screen_sizes = vec![1.0];
    pak.impostor = None;
    // Wind bends plants even at time 0. Below 0.05 `vs_prim` leaves them alone, and 0 would mean 1 for cut-out leaves.
    for material in &mut pak.materials {
        material.wind_sway = material.wind_sway.min(0.04);
    }

    let gpu = GpuContext::new_headless_blocking().map_err(|e| e.to_string())?;
    let target = OffscreenTarget::new(&gpu.device, side, side);
    let studio = |bare_color: bool| -> Result<_, Error> {
        let mut renderer = WorldRenderer::new(&gpu, target.color_format);
        renderer.set_quality(&gpu, QualityLevel::High);
        renderer.set_features(RenderFeatures { csm: true, ..RenderFeatures::none() });
        let dir = shaders(&doc["light"], bare_color)?;
        let result = renderer.reload_shaders_from_dir(&gpu, &dir);
        std::fs::remove_dir_all(&dir)?;
        if !result.errors.is_empty() {
            return Err(format!("{:?}", result.errors).into());
        }
        let mesh = renderer.register_pak_mesh(&gpu, &pak.catalog.archetype, &pak);
        Ok((renderer, mesh))
    };
    let (mut lit, mut bare) = (studio(false)?, studio(true)?);

    let to_sun = vector(&doc["light"]["to_sun"]);
    let atmosphere = |sun: f32| AtmosphereParams {
        // `sun_direction` in mage-scene, the other way round.
        sun_elevation_deg: to_sun[1].asin().to_degrees() as f32,
        sun_azimuth_deg: to_sun[0].atan2(-to_sun[2]).to_degrees() as f32,
        sun_intensity: sun,
        ambient_intensity: 1.0,
        exposure: 1.0,
        fog_density: 0.0,
        ..AtmosphereParams::noon()
    };
    let half = |i: usize| {
        manifest["bounds_max"][i].as_f64().unwrap_or(0.0) - manifest["bounds_min"][i].as_f64().unwrap_or(0.0)
    };
    let radius = (half(0).powi(2) + half(1).powi(2) + half(2).powi(2)).sqrt() * 0.5;

    let mut pass = true;
    let (mut views, mut lines) = (Vec::new(), Vec::new());
    for (k, view) in doc["views"].as_array().ok_or("no views")?.iter().enumerate() {
        let (eye, at) = (vector(&view["eye"]), vector(&view["target"]));
        let distance = (0..3).map(|i| (eye[i] - at[i]).powi(2)).sum::<f64>().sqrt();
        // Leaves within 1.5 m of the camera dissolve. A larger plant from farther away looks the same.
        let scale = (1.6 / (distance - radius).max(0.05)).max(1.0);
        let place = |p: [f64; 3]| WorldPos::new(p[0] * scale, p[1] * scale, p[2] * scale);
        let camera = CameraState::look_at(place(eye), place(at), fov, 1.0);
        let compare = |part: &str,
                       sun: f32,
                       studio: &mut (WorldRenderer, _)|
         -> Result<Option<[(f64, f64, [f64; 3]); 2]>, Error> {
            let Some(file) = view["images"][format!("levels{part}")].as_str() else { return Ok(None) };
            let (renderer, mesh) = studio;
            let mut scene = ExtractedScene::from_camera(&camera, atmosphere(sun));
            scene.weather = WeatherParams {
                cloud_coverage: 0.0,
                wind_strength: 0.0,
                ..WeatherParams::from_kind(WeatherKind::Clear)
            };
            renderer.sync_terrain(&gpu, place(eye), &Floor, &[], WorldPos::ZERO);
            scene.push_world_instance(None, WorldPos::ZERO, [scale as f32; 3], 0.0, [1.0; 4], *mesh);
            // Shadows settle over a few frames.
            for _ in 0..4 {
                renderer.render_offscreen(&gpu, &target, &scene);
            }
            let bytes = target.readback_rgba(&gpu).map_err(|e| e.to_string())?;
            let out = reference.join(format!("mage{part}_{k}.png"));
            mage_gpu::save_rgba_png(&out, side, side, &bytes).map_err(|e| e.to_string())?;
            Ok(Some([
                measure(&sylva_picture(&reference.join(file))?, size),
                measure(&mage_picture(&bytes, size), size),
            ]))
        };
        let ratio = |ours: [f64; 3], theirs: [f64; 3]| {
            let luma = |light: [f64; 3]| (0..3).map(|c| light[c] * LUMA[c]).sum::<f64>();
            luma(theirs) / luma(ours)
        };
        let [ours, theirs] = compare("", 1.0, &mut lit)?.ok_or("no picture")?;
        let [ours_sky, theirs_sky] = compare("_sky", 0.0, &mut lit)?.ok_or("no picture without the sun")?;
        let color = compare("_color", 0.0, &mut bare)?.map(|[a, b]| ratio(a.2, b.2));
        let less = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let (outline, coverage, brightness) = (theirs.0 / ours.0, theirs.1 / ours.1, ratio(ours.2, theirs.2));
        let (sun, sky) =
            (ratio(less(ours.2, ours_sky.2), less(theirs.2, theirs_sky.2)), ratio(ours_sky.2, theirs_sky.2));
        pass &= (outline - 1.0).abs() <= 0.01 && (coverage - 1.0).abs() <= 0.10 && (brightness - 1.0).abs() <= 0.15;
        lines.push(format!(
            "outline {outline:.3} coverage {coverage:.3} brightness {brightness:.3} (sun {sun:.2}, sky {sky:.2}, colour {:.2})",
            color.unwrap_or(f64::NAN)
        ));
        views.push(json!({
            "outline": outline, "coverage": coverage, "brightness": brightness, "sun": sun, "sky": sky, "color": color,
            "scale": scale, "rgb": [0, 1, 2].map(|c| theirs.2[c] / ours.2[c]),
        }));
    }
    let name = &pak.catalog.archetype;
    let result = json!({ "file": pak_path, "height_m": [want_height, height], "views": views, "pass": pass });
    std::fs::write(reference.join("mage.json"), serde_json::to_vec_pretty(&result)?)?;
    let verdict = if pass { "PASS" } else { "FAIL" };
    println!("IMPORT {verdict} {name}: height {height:.3} of {want_height:.3} m; {}", lines.join("; "));
    std::process::exit(i32::from(!pass));
}
```
