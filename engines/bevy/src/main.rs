//! Imports a plant's glTF into Bevy and compares it with Sylva's own pictures.
//!
//!     cargo run --release --manifest-path engines/bevy/Cargo.toml -- out/english_oak [levels|full] [plain]
//!
//! The folder comes from `sylva build <species> --gltf --reference`. Passes when height is within 1%, coverage within
//! 10% and brightness within 15% of Sylva's, in every view. Nothing is adjusted after the import. `plain` leaves out
//! `SylvaPlugin`, to see what Bevy makes of the file by itself.

use std::{
    f32::consts::PI,
    path::Path,
    process::ExitCode,
    sync::{Arc, Mutex},
    time::Duration,
};

use bevy::{
    asset::{AssetPlugin, LoadState, RecursiveDependencyLoadState, RenderAssetUsages},
    camera::{CompositingSpace, Exposure, Hdr, RenderTarget, visibility::VisibilityRange},
    gltf::Gltf,
    light::{
        cascade::Cascade, CascadeShadowConfig, CascadeShadowConfigBuilder, Cascades, DirectionalLightShadowMap,
        EnvironmentMapLight, GlobalAmbientLight, SimulationLightSystems,
    },
    log::{Level, LogPlugin},
    platform::collections::HashMap,
    prelude::*,
    render::{
        RenderApp, RenderPlugin,
        gpu_readback::{Readback, ReadbackComplete},
        pipelined_rendering::PipelinedRenderingPlugin,
        render_resource::{
            Extent3d, PipelineCache, PollType, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
            TextureViewDimension,
        },
        renderer::RenderDevice,
        view::{DebandDither, Msaa, Tonemapping},
    },
    window::ExitCondition,
};
use half::f16;
use serde_json::{Value, json};
use sylva_bevy::{SylvaMaterial, SylvaPlugin};

/// Bevy draws this many pixels for one of Sylva's along each side, which itself drew four.
const FINER: usize = 4;
const LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];

type Error = Box<dyn std::error::Error>;
/// Red, green, blue and coverage, the colours multiplied by coverage.
type Picture = Vec<[f64; 4]>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    let Some(folder) = args.first().filter(|_| words.iter().all(|w| ["levels", "full", "plain"].contains(w))) else {
        eprintln!("usage: sylva_bevy <folder from sylva build --gltf --reference> [levels|full] [plain]");
        return ExitCode::from(2);
    };
    let kind = if words.contains(&"full") { "full" } else { "levels" };
    match check(Path::new(folder), kind, words.contains(&"plain")) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            println!("IMPORT FAIL {folder} {kind}: {error}");
            ExitCode::FAILURE
        }
    }
}

fn check(folder: &Path, kind: &str, plain: bool) -> Result<bool, Error> {
    let folder = folder.canonicalize()?;
    let reference = folder.join("reference");
    let doc = read_json(&reference.join("views.json"))?;
    let manifest = read_json(&folder.join("manifest.json"))?;
    let want_height = number(&manifest["height_m"])?;
    let bounds = ["bounds_min", "bounds_max"].map(|b| vector(&manifest[b]));
    let [low, high] = bounds;
    let plant = Plant { low: low?, high: high? };
    let size = number(&doc["size"])? as usize;
    let fov = (number(&doc["fov_y_deg"])? as f32).to_radians();
    let name =
        format!("{}{}", doc["species_id"].as_str().ok_or("no species_id")?, if kind == "full" { "_full" } else { "" });
    let outputs = format!("bevy_{kind}{}", if plain { "_plain" } else { "" });

    let mut studio = Studio::new(&folder, size, fov, &doc["light"], plain)?;
    studio.load(&format!("{name}.gltf"))?;
    let height = studio.height();

    // A card's transparent corners stick out of the plant, so levels are compared by their outline in the pictures below.
    let mut pass = kind == "levels" || (height / want_height - 1.0).abs() <= 0.01;
    let (mut views, mut lines) = (Vec::new(), Vec::new());
    for (k, view) in doc["views"].as_array().ok_or("no views")?.iter().enumerate() {
        studio.look(vector(&view["eye"])?, vector(&view["target"])?, plant);
        let mut measure = |part: &str, sun: bool, unlit: bool| -> Result<Option<Measured>, Error> {
            // Folders from before `_color` was added lack it.
            let Some(file) = view["images"][format!("{kind}{part}")].as_str() else { return Ok(None) };
            studio.light(sun, unlit);
            let theirs = studio.draw()?;
            save(&theirs, size, &reference.join(format!("{outputs}{part}_{k}.png")))?;
            Ok(Some(Measured::new(&sylva_picture(&reference.join(file), size)?, &theirs, size)))
        };
        let lit = measure("", true, false)?.ok_or("no picture in full light")?;
        let sky = measure("_sky", false, false)?.ok_or("no picture without the sun")?;
        let color = measure("_color", false, true)?.map(|m| m.brightness());

        let sun = Measured { light: [0, 1].map(|i| [0, 1, 2].map(|c| lit.light[i][c] - sky.light[i][c])), ..lit };
        let (outline, coverage, brightness) =
            (lit.rows[1] / lit.rows[0], lit.cover[1] / lit.cover[0], lit.brightness());
        let (sun, sky) = (sun.brightness(), sky.brightness());
        pass &= (outline - 1.0).abs() <= 0.01 && (coverage - 1.0).abs() <= 0.10 && (brightness - 1.0).abs() <= 0.15;
        lines.push(format!(
            "outline {outline:.3} coverage {coverage:.3} brightness {brightness:.3} (sun {sun:.2}, sky {sky:.2}, colour {:.2})",
            color.unwrap_or(f64::NAN)
        ));
        views.push(json!({
            "outline": outline, "coverage": coverage, "brightness": brightness, "sun": sun, "sky": sky, "color": color,
            "rgb": ([0, 1, 2].map(|c| lit.light[1][c] / lit.light[0][c])),
        }));
    }
    let result = json!({
        "file": format!("{name}.gltf"), "plugin": !plain, "height_m": [want_height, height], "views": views, "pass": pass,
    });
    std::fs::write(reference.join(format!("{outputs}.json")), serde_json::to_vec_pretty(&result)?)?;
    let verdict = if pass { "PASS" } else { "FAIL" };
    println!("IMPORT {verdict} {name}: height {height:.3} of {want_height:.3} m; {}", lines.join("; "));
    Ok(pass)
}

/// What is compared, first Sylva's and then Bevy's.
#[derive(Clone, Copy)]
struct Measured {
    /// Rows between the highest and the lowest one with the plant in it.
    rows: [f64; 2],
    cover: [f64; 2],
    /// Mean scene light of the plant.
    light: [[f64; 3]; 2],
}

impl Measured {
    fn new(ours: &Picture, theirs: &Picture, size: usize) -> Self {
        let pictures = [ours, theirs];
        let cover = pictures.map(|p| p.iter().map(|px| px[3]).sum::<f64>());
        let rows = pictures.map(|p| {
            let drawn = |row: &[[f64; 4]]| row.iter().any(|px| px[3] > 0.05);
            let first = p.chunks(size).position(drawn).unwrap_or(0);
            let last = p.chunks(size).rposition(drawn).unwrap_or(0);
            (last - first) as f64
        });
        let light = [0, 1].map(|i| [0, 1, 2].map(|c| pictures[i].iter().map(|px| px[c]).sum::<f64>() / cover[i]));
        Self { rows, cover, light }
    }

    /// Bevy's as a share of Sylva's.
    fn brightness(&self) -> f64 {
        let [ours, theirs] = self.light.map(|light| (0..3).map(|c| light[c] * LUMA[c]).sum::<f64>());
        theirs / ours
    }
}

/// Undoes Sylva's tone curve.
fn scene_light(display: f64) -> f64 {
    let y = display.min(0.995).powf(2.2);
    let (a, b) = (2.43 * y - 2.51, 0.59 * y - 0.03);
    (-b - (b * b - 0.56 * a * y).max(0.0).sqrt()) / (2.0 * a) / 0.92
}

fn tone_curve(light: f64) -> f64 {
    let x = light * 0.92;
    ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0).powf(1.0 / 2.2)
}

/// Sylva multiplies by coverage after the tone curve, Bevy's pictures are multiplied as scene light.
fn sylva_picture(path: &Path, size: usize) -> Result<Picture, Error> {
    let image = image::open(path)?.to_rgba8();
    if image.width() as usize != size || image.height() as usize != size {
        return Err(format!("{} is not {size} pixels wide and high", path.display()).into());
    }
    let undo = |px: &image::Rgba<u8>| {
        let [r, g, b, a] = px.0.map(|v| f64::from(v) / 255.0);
        let light = |v: f64| scene_light((v / a.max(1.0 / 255.0)).min(1.0)) * a;
        [light(r), light(g), light(b), a]
    };
    Ok(image.pixels().map(undo).collect())
}

/// Only for looking at: the same curve as in Sylva's pictures.
fn save(picture: &Picture, size: usize, path: &Path) -> Result<(), Error> {
    let shown = |px: &[f64; 4]| {
        let show = |v: f64| tone_curve(v / px[3].max(1e-6)) * px[3];
        [show(px[0]), show(px[1]), show(px[2]), px[3]].map(|v| (v * 255.0).round() as u8)
    };
    let bytes = picture.iter().flat_map(shown).collect();
    image::RgbaImage::from_raw(size as u32, size as u32, bytes).ok_or("wrong picture size")?.save(path)?;
    Ok(())
}

/// The box around the plant.
#[derive(Resource, Clone, Copy)]
struct Plant {
    low: Vec3,
    high: Vec3,
}

const SHADOW_PIXELS: usize = 8192;

/// Sylva's shadow map is as wide and high as the plant. Bevy's covers all that the camera sees, and is many times as coarse
/// for a tall, thin plant. That is a matter of the scene, not of the import, so both get the same one here.
fn fit_shadows(plant: Option<Res<Plant>>, mut suns: Query<(&GlobalTransform, &mut Cascades)>) {
    let Some(plant) = plant else { return };
    let (middle, half) = ((plant.low + plant.high) * 0.5, (plant.high - plant.low) * 0.5);
    let deep = half.length() * 1.1 + 0.02;
    for (place, mut cascades) in &mut suns {
        let turn = place.rotation();
        let across = |axis: Vec3| (turn * axis).abs().dot(half) * 1.06 + 0.01;
        let (w, h) = (across(Vec3::X), across(Vec3::Y));
        let world_from_cascade = Mat4::from_rotation_translation(turn, middle + turn * Vec3::Z * deep);
        // 1 at the sunny end, 0 at the other.
        let clip_from_cascade = Mat4::from_cols(
            Vec4::X / w,
            Vec4::Y / h,
            Vec4::Z / (2.0 * deep),
            Vec4::new(0.0, 0.0, 1.0, 1.0),
        );
        for cascade in cascades.cascades.values_mut().flatten() {
            *cascade = Cascade {
                world_from_cascade,
                clip_from_cascade,
                clip_from_world: clip_from_cascade * world_from_cascade.inverse(),
                texel_size: 2.0 * w.max(h) / SHADOW_PIXELS as f32,
            };
        }
    }
}

type Latest = Arc<Mutex<Option<Vec<u8>>>>;

/// Bevy without a window, with a camera, a sun and a sky.
struct Studio {
    app: App,
    size: usize,
    camera: Entity,
    sun: Entity,
    illuminance: f32,
    to_sun: Vec3,
    plain: bool,
    latest: Latest,
}

impl Studio {
    fn new(folder: &Path, size: usize, fov: f32, light: &Value, plain: bool) -> Result<Self, Error> {
        let (sun, to_sun) = (vector(&light["sun"])?, vector(&light["to_sun"])?);
        let (up, down) = (vector(&light["sky_up"])?, vector(&light["sky_down"])?);
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
                .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
                .set(AssetPlugin { file_path: folder.to_string_lossy().into_owned(), ..default() })
                .set(LogPlugin {
                    level: Level::WARN,
                    // It warns of every vertex attribute it does not know, which are those for wind.
                    filter: "wgpu=error,naga=warn,bevy_gltf=error".into(),
                    ..default()
                })
                // Then a frame is finished when `update` returns.
                .disable::<PipelinedRenderingPlugin>(),
        );
        if !plain {
            app.add_plugins(SylvaPlugin { fov_y: fov });
        }
        // The sky below is all the light there is besides the sun.
        app.insert_resource(GlobalAmbientLight::NONE);
        app.insert_resource(DirectionalLightShadowMap { size: SHADOW_PIXELS });
        app.add_systems(
            PostUpdate,
            fit_shadows
                .after(SimulationLightSystems::UpdateDirectionalLightCascades)
                .before(SimulationLightSystems::UpdateLightFrusta),
        );
        app.finish();
        app.cleanup();

        let world = app.world_mut();
        let mut images = world.resource_mut::<Assets<Image>>();
        let side = (size * FINER) as u32;
        let mut target = Image::new_target_texture(side, side, TextureFormat::Rgba16Float, None);
        target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let target = images.add(target);
        // Light reflected by a white matte surface facing `y` upwards: what Bevy wants of the first map. For the
        // second, Sylva looks up the same sky, a little steeper for smooth surfaces.
        let sky = |y: f32| down.lerp(up, (y * 0.5 + 0.5).clamp(0.0, 1.0));
        let diffuse_map = images.add(cube(32, 1, |y, _| sky(y)));
        let specular_map = images.add(cube(256, 5, |y, rough| sky(y * (1.5 - 0.5 * rough))));

        let camera = world
            .spawn((
                (
                    Camera3d::default(),
                    Camera { clear_color: ClearColorConfig::Custom(Color::NONE), ..default() },
                    RenderTarget::from(target.clone()),
                    Projection::Perspective(PerspectiveProjection { fov, ..default() }),
                ),
                // Scene light as it is: exposure 1, no tone curve, no gamma.
                (Hdr, CompositingSpace::Linear, Tonemapping::None, DebandDither::Disabled, Msaa::Off),
                Exposure { ev100: -(1.2f32.log2()) },
                EnvironmentMapLight { diffuse_map, specular_map, intensity: 1.0, ..default() },
            ))
            .id();
        // A white matte surface reflects 1/pi of the illuminance.
        let illuminance = PI * sun.max_element();
        let color = sun / sun.max_element();
        let sun = world
            .spawn(DirectionalLight {
                illuminance,
                color: Color::linear_rgb(color.x, color.y, color.z),
                shadow_maps_enabled: true,
                ..default()
            })
            .id();
        let latest = Latest::default();
        let store = latest.clone();
        world.spawn(Readback::texture(target)).observe(move |event: On<ReadbackComplete>| {
            *store.lock().unwrap() = Some(event.data.clone());
        });
        Ok(Self { app, size, camera, sun, illuminance, to_sun, plain, latest })
    }

    fn update(&mut self) {
        self.app.update();
        let device = self.app.world().resource::<RenderDevice>();
        device.wgpu_device().poll(PollType::Wait { submission_index: None, timeout: None }).expect("the GPU stopped");
    }

    fn load(&mut self, file: &str) -> Result<(), Error> {
        let server = self.app.world().resource::<AssetServer>().clone();
        let plant: Handle<Gltf> =
            if self.plain { server.load(file.to_owned()) } else { sylva_bevy::load(&server, file.to_owned()) };
        while !server.is_loaded_with_dependencies(&plant) {
            self.update();
            if let LoadState::Failed(error) = server.load_state(&plant) {
                return Err(format!("Bevy cannot load {file}: {error}").into());
            }
            if let Some(RecursiveDependencyLoadState::Failed(error)) =
                server.get_recursive_dependency_load_state(&plant)
            {
                return Err(format!("Bevy cannot load what {file} needs: {error}").into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let world = self.app.world_mut();
        let scene = world.resource::<Assets<Gltf>>().get(&plant).and_then(|g| g.scenes.first().cloned());
        world.spawn(WorldAssetRoot(scene.ok_or("the file has no scene")?));
        for _ in 0..100 {
            self.update();
            let world = self.app.world_mut();
            if world.query::<&Mesh3d>().iter(world).next().is_none() {
                continue;
            }
            // Sylva's pictures show the most detailed level, however far away the camera is.
            let ranges: Vec<_> =
                world.query::<(Entity, &VisibilityRange)>().iter(world).map(|(e, r)| (e, r.start_margin.end)).collect();
            for (entity, start) in ranges {
                if start > 0.0 {
                    world.despawn(entity);
                } else {
                    world.entity_mut(entity).remove::<VisibilityRange>();
                }
            }
            self.update();
            return Ok(());
        }
        Err("the scene was never spawned".into())
    }

    /// From the lowest to the highest vertex.
    fn height(&mut self) -> f64 {
        let world = self.app.world_mut();
        let mut placed = world.query::<(&Mesh3d, &GlobalTransform)>();
        let meshes = world.resource::<Assets<Mesh>>();
        let mut points: HashMap<AssetId<Mesh>, Vec<Vec3>> = HashMap::default();
        let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
        for (mesh, place) in placed.iter(world) {
            let points = points.entry(mesh.id()).or_insert_with(|| {
                let positions = meshes.get(mesh.id()).and_then(|m| m.attribute(Mesh::ATTRIBUTE_POSITION));
                positions.and_then(|p| p.as_float3()).unwrap_or_default().iter().map(|p| Vec3::from(*p)).collect()
            });
            let place = place.affine();
            for point in points {
                let y = place.transform_point3(*point).y;
                (low, high) = (low.min(y), high.max(y));
            }
        }
        f64::from(high - low)
    }

    /// Points the camera at the plant.
    fn look(&mut self, eye: Vec3, target: Vec3, plant: Plant) {
        let size = plant.high - plant.low;
        let radius = size.length() * 0.5;
        let distance = eye.distance(target);
        let (near, far) = ((distance - radius * 1.5).max(distance * 0.02), distance + radius * 1.5);
        let world = self.app.world_mut();
        world.insert_resource(plant);
        let mut camera = world.entity_mut(self.camera);
        camera.insert(Transform::from_translation(eye).looking_at(target, Vec3::Y));
        if let Some(mut projection) = camera.get_mut::<Projection>()
            && let Projection::Perspective(lens) = &mut *projection
        {
            (lens.near, lens.far) = (near, far);
        }
        let shadows: CascadeShadowConfig =
            CascadeShadowConfigBuilder { num_cascades: 1, minimum_distance: near, maximum_distance: far, ..default() }
                .build();
        let mut sun = world.entity_mut(self.sun);
        sun.insert((shadows, Transform::default().looking_to(-self.to_sun, Vec3::Y)));
        if let Some(mut light) = sun.get_mut::<DirectionalLight>() {
            // In metres: half a pixel of the shadow map. The usual 2 cm are more than a blade of grass is wide.
            light.shadow_depth_bias = size.min_element() / SHADOW_PIXELS as f32;
        }
    }

    fn light(&mut self, sun: bool, unlit: bool) {
        let world = self.app.world_mut();
        if let Some(mut light) = world.get_mut::<DirectionalLight>(self.sun) {
            light.illuminance = if sun { self.illuminance } else { 0.0 };
            light.shadow_maps_enabled = sun;
        }
        for (_, material) in world.resource_mut::<Assets<StandardMaterial>>().iter_mut() {
            material.unlit = unlit;
        }
        if let Some(mut materials) = world.get_resource_mut::<Assets<SylvaMaterial>>() {
            for (_, material) in materials.iter_mut() {
                material.base.unlit = unlit;
            }
        }
    }

    /// Draws until all shaders are compiled and three pictures in a row are the same.
    fn draw(&mut self) -> Result<Picture, Error> {
        let (mut before, mut same) = (Vec::new(), 0);
        for frame in 0..4000 {
            self.update();
            let renderer = self.app.sub_app(RenderApp).world();
            let compiling = renderer.resource::<PipelineCache>().waiting_pipelines().next().is_some();
            let Some(now) = self.latest.lock().unwrap().take() else { continue };
            // A picture takes a few frames to get back here, so the first ones show how it was before.
            same = if frame > 8 && !compiling && now == before { same + 1 } else { 0 };
            before = now;
            if same >= 2 {
                let picture = average(&before, self.size);
                if picture.iter().any(|px| px[3] > 0.0) {
                    return Ok(picture);
                }
            }
            if compiling || same > 0 {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        Err("Bevy draws nothing, or never the same twice".into())
    }
}

/// Turns the bytes of a picture with half floats into one with `size` by `size` pixels.
fn average(bytes: &[u8], size: usize) -> Picture {
    let side = size * FINER;
    // Rows may be padded.
    let stride = bytes.len() / side;
    let mut picture = vec![[0.0; 4]; size * size];
    for (y, row) in bytes.chunks_exact(stride).enumerate() {
        for (x, px) in row[..side * 8].chunks_exact(8).enumerate() {
            let sum = &mut picture[y / FINER * size + x / FINER];
            for (c, sum) in sum.iter_mut().enumerate() {
                *sum += f64::from(f16::from_le_bytes([px[c * 2], px[c * 2 + 1]]).to_f32()) / (FINER * FINER) as f64;
            }
        }
    }
    picture
}

/// A cube map that depends only on how far up a direction points, and on roughness, which grows from level to level.
fn cube(side: u32, levels: u32, color: impl Fn(f32, f32) -> Vec3) -> Image {
    let mut data = Vec::new();
    for face in 0..6 {
        for level in 0..levels {
            let n = side >> level;
            let rough = level as f32 / (levels - 1).max(1) as f32;
            for row in 0..n {
                for column in 0..n {
                    let [u, v] = [column, row].map(|i| (i as f32 + 0.5) / n as f32 * 2.0 - 1.0);
                    let length = (1.0 + u * u + v * v).sqrt();
                    // Faces come in the order +x, -x, +y, -y, +z, -z, and rows from the top.
                    let y = match face {
                        2 => 1.0,
                        3 => -1.0,
                        _ => -v,
                    } / length;
                    let c = color(y, rough);
                    data.extend([c.x, c.y, c.z, 1.0].into_iter().flat_map(|v| f16::from_f32(v).to_le_bytes()));
                }
            }
        }
    }
    let size = Extent3d { width: side, height: side, depth_or_array_layers: 6 };
    let mut image =
        Image::new_uninit(size, TextureDimension::D2, TextureFormat::Rgba16Float, RenderAssetUsages::default());
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = levels;
    image.texture_view_descriptor =
        Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::Cube), ..default() });
    image
}

fn read_json(path: &Path) -> Result<Value, Error> {
    let text = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(serde_json::from_slice(&text)?)
}

fn number(value: &Value) -> Result<f64, Error> {
    value.as_f64().ok_or_else(|| format!("{value} is not a number").into())
}

fn vector(value: &Value) -> Result<Vec3, Error> {
    Ok(Vec3::new(number(&value[0])? as f32, number(&value[1])? as f32, number(&value[2])? as f32))
}
