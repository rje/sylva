//! Loads Sylva's glTF files into Bevy so that plants look as they do in Sylva.
//!
//! ```no_run
//! use bevy::prelude::*;
//!
//! App::new().add_plugins((DefaultPlugins, sylva_bevy::SylvaPlugin::default())).add_systems(Startup, plant).run();
//!
//! fn plant(mut commands: Commands, server: Res<AssetServer>) {
//!     commands.spawn(WorldAssetRoot(sylva_bevy::load_scene(&server, "english_oak/english_oak.gltf")));
//! }
//! ```
//!
//! Bevy 0.20 skips four things in these files. A handler for its glTF loader adds them, and leaves the files of other
//! programs alone:
//!
//! * `EXT_mesh_gpu_instancing`: one entity per twig. Bevy draws those that share a mesh together.
//! * `MSFT_lod`: the simpler levels, each with a [`VisibilityRange`].
//! * `KHR_materials_diffuse_transmission`: light that shines through leaves ([`SylvaMaterial`]).
//! * `TEXCOORD_1` and `_SKY`: how much of the sky the plant itself hides ([`SylvaMaterial`]).

use bevy::{
    asset::{AssetPath, LoadContext, LoadState, embedded_asset},
    camera::{primitives::Aabb, visibility::VisibilityRange},
    ecs::world::EntityWorldMut,
    gltf::{
        Gltf, GltfAssetLabel, GltfLoaderSettings, GltfMaterial,
        extensions::{ErasedGltfExtensionHandler, GltfExtensionHandler, GltfExtensionHandlers},
        gltf,
    },
    image::ImageFilterMode,
    material::OpaqueRendererMethod,
    mesh::{MeshTag, MeshVertexAttribute},
    pbr::{ExtendedMaterial, MaterialExtension, gltf::standard_material_from_gltf_material},
    platform::collections::HashMap,
    prelude::*,
    render::{
        render_resource::{AsBindGroup, TextureFormat},
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
    tasks::ConditionalSendFuture,
    world_serialization::WorldAsset,
};
use sylva_core::ImageBuf;

/// What the plants are drawn with. The first part is Bevy's own material.
pub type SylvaMaterial = ExtendedMaterial<StandardMaterial, SylvaExtension>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct SylvaExtension {
    /// Colour of the light that shines through, relative to the leaf's own. The last number is 1 for leaves, else 0.
    #[uniform(100)]
    pub through: Vec4,
    /// Its alpha channel says how much light each spot lets through.
    #[texture(101)]
    #[sampler(102)]
    pub through_texture: Option<Handle<Image>>,
    /// Open sky around each twig and its own shade of colour, found by its [`MeshTag`].
    #[storage(103, read_only)]
    pub twig_sky: Handle<ShaderBuffer>,
}

impl MaterialExtension for SylvaExtension {
    fn fragment_shader() -> ShaderRef {
        "embedded://sylva_bevy/sylva.wesl".into()
    }
}

/// Add it after `DefaultPlugins`.
#[derive(Debug, Clone, Copy)]
pub struct SylvaPlugin {
    /// Vertical field of view in radians of the camera the levels are chosen for. The files say which share of the
    /// picture's height a level is made for, and Bevy wants distances.
    pub fov_y: f32,
}

impl Default for SylvaPlugin {
    fn default() -> Self {
        Self { fov_y: PerspectiveProjection::default().fov }
    }
}

impl Plugin for SylvaPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "sylva.wesl");
        app.add_plugins(MaterialPlugin::<SylvaMaterial>::default()).add_systems(PreUpdate, add_mips);
        let handler = Handler { fov_y: self.fov_y, ..default() };
        let handlers = app.world_mut().resource_mut::<GltfExtensionHandlers>();
        handlers.0.write_blocking().push(Box::new(handler));
    }
}

/// Bevy makes no mip levels for PNG textures: far away it picks one leaf of ten at random, which is too bright and flickers.
/// These are the levels that Sylva draws with. They take a moment for each plant, on all cores.
fn add_mips(
    mut events: MessageReader<AssetEvent<SylvaMaterial>>,
    mut waiting: Local<Vec<AssetId<SylvaMaterial>>>,
    mut ready: Local<Vec<AssetId<SylvaMaterial>>>,
    mut materials: ResMut<Assets<SylvaMaterial>>,
    mut images: ResMut<Assets<Image>>,
    server: Res<AssetServer>,
) {
    // Changing a material makes Bevy bind its new textures, which by now are on the GPU. In one frame, either could come first.
    for id in ready.drain(..) {
        if let Some(mut material) = materials.get_mut(id) {
            let _ = &mut *material;
        }
    }
    waiting.extend(events.read().filter_map(|e| if let AssetEvent::Added { id } = e { Some(*id) } else { None }));
    let mut wanted: Vec<AssetId<Image>> = Vec::new();
    // A material can be there before its textures.
    waiting.retain(|id| {
        let Some(material) = materials.get(*id) else { return false };
        let base = &material.base;
        let textures: Vec<_> = [
            &base.base_color_texture,
            &base.normal_map_texture,
            &base.metallic_roughness_texture,
            &base.occlusion_texture,
            &material.extension.through_texture,
        ]
        .into_iter()
        .flatten()
        .map(Handle::id)
        .collect();
        if textures.iter().any(|t| !images.contains(*t) && !matches!(server.load_state(*t), LoadState::Failed(_))) {
            return true;
        }
        for texture in textures {
            if !wanted.contains(&texture) {
                wanted.push(texture);
            }
        }
        ready.push(*id);
        false
    });
    let plain: Vec<_> = wanted.into_iter().filter_map(|id| Some((id, unmipped(images.get(id)?)?))).collect();
    let made: Vec<_> = std::thread::scope(|threads| {
        let jobs: Vec<_> = plain.into_iter().map(|(id, (buf, color))| (id, threads.spawn(move || buf.mips(color)))).collect();
        jobs.into_iter().filter_map(|(id, job)| Some((id, job.join().ok()?))).collect()
    });
    for (id, levels) in made {
        let Some(mut image) = images.get_mut(id) else { continue };
        image.texture_descriptor.mip_level_count = levels.len() as u32;
        image.data = Some(levels.into_iter().flat_map(|level| level.data).collect());
        let sampler = image.sampler.get_or_init_descriptor();
        sampler.set_filter(ImageFilterMode::Linear);
        sampler.set_anisotropic_filter(8);
    }
}

/// The pixels of a texture without mip levels, and whether they are colours.
fn unmipped(image: &Image) -> Option<(ImageBuf, bool)> {
    let about = &image.texture_descriptor;
    let color = match about.format {
        TextureFormat::Rgba8UnormSrgb => true,
        TextureFormat::Rgba8Unorm => false,
        _ => return None,
    };
    let single = about.mip_level_count == 1 && about.size.depth_or_array_layers == 1;
    let data = image.data.clone().filter(|_| single)?;
    Some((ImageBuf { width: about.size.width, height: about.size.height, data }, color))
}

/// Starts to load a Sylva file. The loader refuses files that need an extension it does not know, even if a handler
/// does, unless it is told not to check.
pub fn load<'a>(server: &AssetServer, path: impl Into<AssetPath<'a>>) -> Handle<Gltf> {
    server.load_builder().with_settings(|s: &mut GltfLoaderSettings| s.validate = false).load(path)
}

/// Like [`load`], but the plant itself, ready for a `WorldAssetRoot`.
pub fn load_scene(server: &AssetServer, path: impl Into<AssetPath<'static>>) -> Handle<WorldAsset> {
    let path = GltfAssetLabel::Scene(0).from_asset(path);
    server.load_builder().with_settings(|s: &mut GltfLoaderSettings| s.validate = false).load(path)
}

const TWIG_SKY: &str = "SylvaTwigSky";
/// Beyond any view. The simplest level never disappears.
const FAR: f32 = 1.0e6;

/// A mesh and its material, by their labels.
#[derive(Clone, Debug)]
struct Part {
    mesh: String,
    material: String,
    bounds: Aabb,
}

/// A level of detail, drawn from `near` to `far` metres away.
#[derive(Clone, Debug)]
struct Level {
    parts: Vec<Part>,
    near: f32,
    far: f32,
}

/// Bevy copies it for each file it loads, so it can remember things about that file.
#[derive(Clone, Default)]
struct Handler {
    fov_y: f32,
    /// Whether Sylva wrote the file.
    ours: bool,
    /// Whether twigs still have to be read. Only one hook sees the file's buffers.
    unread: bool,
    textures: Vec<Handle<Image>>,
    /// By node: all levels, the first being the node's own.
    levels: HashMap<usize, Vec<Level>>,
    /// By node: where its twigs are, and their entry in the table of open sky.
    twigs: HashMap<usize, Vec<(Transform, u32)>>,
}

impl GltfExtensionHandler for Handler {
    fn dyn_clone(&self) -> Box<dyn ErasedGltfExtensionHandler> {
        Box::new(self.clone())
    }

    fn on_root(&mut self, context: &mut LoadContext<'_>, file: &gltf::Gltf, _: &GltfLoaderSettings) {
        self.ours = file.as_json().asset.generator.as_deref().is_some_and(|g| g.starts_with("Sylva "));
        if !self.ours {
            return;
        }
        self.unread = file.nodes().any(|n| n.extension_value(INSTANCING).is_some());
        if !self.unread {
            context.add_labeled_asset(TWIG_SKY, ShaderBuffer::from(vec![OPEN, Vec4::ONE]));
        }
        self.levels = file.nodes().filter_map(|n| Some((n.index(), levels(file, &n, self.fov_y)?))).collect();
    }

    fn on_texture(&mut self, _: &gltf::Texture, texture: Handle<Image>) {
        self.textures.push(texture);
    }

    fn on_material(
        &mut self,
        context: &mut LoadContext<'_>,
        source: &gltf::Material,
        _: Handle<GltfMaterial>,
        material: &GltfMaterial,
        label: &str,
    ) {
        if !self.ours {
            return;
        }
        let leaf = source.extension_value("KHR_materials_diffuse_transmission");
        let texture = leaf.and_then(|l| l["diffuseTransmissionTexture"]["index"].as_u64());
        let color = extras(source.extras()).and_then(|e| numbers(&e["sylva_leaf_through"]));
        let through = match (leaf, color.as_deref()) {
            (Some(_), Some(&[r, g, b])) => Vec4::new(r, g, b, 1.0),
            (Some(_), _) => Vec4::ONE,
            (None, _) => Vec4::ZERO,
        };
        let material = SylvaMaterial {
            base: StandardMaterial {
                // Light that shines through is added after lighting, which deferred rendering has no place for.
                opaque_render_method: OpaqueRendererMethod::Forward,
                ..standard_material_from_gltf_material(material)
            },
            extension: SylvaExtension {
                through,
                through_texture: texture.and_then(|i| self.textures.get(i as usize).cloned()),
                twig_sky: context.get_label_handle(TWIG_SKY),
            },
        };
        context.add_labeled_asset(ours(label), material);
    }

    fn on_gltf_primitive(
        &mut self,
        context: &mut LoadContext<'_>,
        file: &gltf::Gltf,
        _: &gltf::Mesh,
        _: &gltf::Primitive,
        buffers: &[Vec<u8>],
        _: &HashMap<Box<str>, MeshVertexAttribute>,
        _: bool,
        _: bool,
        _: &mut Option<Mesh>,
    ) -> impl ConditionalSendFuture<Output = ()> {
        if std::mem::take(&mut self.unread) {
            let mut sky = vec![OPEN, Vec4::ONE];
            for node in file.nodes() {
                let Some(extension) = node.extension_value(INSTANCING) else { continue };
                match twigs(file, buffers, &extension["attributes"], &mut sky) {
                    Some(twigs) => _ = self.twigs.insert(node.index(), twigs),
                    None => error!("{}: the twigs of node {} cannot be read", context.path(), node.index()),
                }
            }
            context.add_labeled_asset(TWIG_SKY, ShaderBuffer::from(sky));
        }
        async {}
    }

    fn on_spawn_mesh_and_material(
        &mut self,
        context: &mut LoadContext<'_>,
        _: &gltf::Primitive,
        _: &gltf::Mesh,
        _: &gltf::Material,
        entity: &mut EntityWorldMut,
        label: &str,
    ) {
        if self.ours {
            let material = context.get_label_handle::<SylvaMaterial>(ours(label));
            // Bevy's own handler ran first.
            entity.remove::<MeshMaterial3d<StandardMaterial>>().insert(MeshMaterial3d(material));
        }
    }

    fn on_gltf_node(&mut self, context: &mut LoadContext<'_>, node: &gltf::Node, entity: &mut EntityWorldMut) {
        let id = entity.id();
        let children = entity.get::<Children>().map(|c| c.to_vec()).unwrap_or_default();
        if let Some(twigs) = self.twigs.get(&node.index()) {
            entity.world_scope(|world| {
                for child in children {
                    let part = world.entity(child);
                    let (Some(mesh), Some(material), Some(bounds)) = (
                        part.get::<Mesh3d>().cloned(),
                        part.get::<MeshMaterial3d<SylvaMaterial>>().cloned(),
                        part.get::<Aabb>().copied(),
                    ) else {
                        continue;
                    };
                    let name = part.get::<Name>().cloned().unwrap_or_else(|| Name::new("Twig"));
                    world.despawn(child);
                    for (place, tag) in twigs {
                        let looks = (mesh.clone(), material.clone(), bounds, name.clone());
                        world.spawn((looks, *place, MeshTag::new(*tag), ChildOf(id)));
                    }
                }
            });
        } else if let Some([own, others @ ..]) = self.levels.get(&node.index()).map(Vec::as_slice) {
            let mut simpler = Vec::new();
            for (i, level) in others.iter().enumerate() {
                for part in &level.parts {
                    simpler.push((
                        Mesh3d(context.get_label_handle(part.mesh.clone())),
                        MeshMaterial3d(context.get_label_handle::<SylvaMaterial>(ours(&part.material))),
                        part.bounds,
                        Name::new(format!("LOD{}", i + 1)),
                        VisibilityRange::abrupt(level.near, level.far),
                    ));
                }
            }
            entity.world_scope(|world| {
                for child in children {
                    world.entity_mut(child).insert(VisibilityRange::abrupt(own.near, own.far));
                }
                for part in simpler {
                    world.spawn((part, Transform::IDENTITY, ChildOf(id)));
                }
            });
        }
    }
}

const INSTANCING: &str = "EXT_mesh_gpu_instancing";
const OPEN: Vec4 = Vec4::W;

fn ours(material: &str) -> String {
    format!("{material}/sylva")
}

fn numbers(list: &serde_json::Value) -> Option<Vec<f32>> {
    list.as_array()?.iter().map(|v| v.as_f64().map(|v| v as f32)).collect()
}

fn extras(raw: &gltf::json::Extras) -> Option<serde_json::Value> {
    serde_json::from_str(raw.as_ref()?.get()).ok()
}

/// The levels of a node with `MSFT_lod`, from the most detailed one on.
fn levels(file: &gltf::Gltf, node: &gltf::Node, fov_y: f32) -> Option<Vec<Level>> {
    let ids = numbers(&node.extension_value("MSFT_lod")?["ids"])?;
    let shares = numbers(&extras(node.extras())?["MSFT_screencoverage"])?;
    let others = ids.iter().filter_map(|id| file.nodes().nth(*id as usize));
    let meshes: Vec<gltf::Mesh> = std::iter::once(node.clone()).chain(others).filter_map(|n| n.mesh()).collect();

    let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for bounds in meshes.first()?.primitives().map(|p| p.bounding_box()) {
        (low, high) = (low.min(bounds.min.into()), high.max(bounds.max.into()));
    }
    // From this far away the plant fills the height of the picture.
    let whole = (high - low).max_element() / (2.0 * (fov_y * 0.5).tan());
    let last = meshes.len() - 1;
    let ends: Vec<f32> = (0..=last)
        .map(|i| shares.get(i).filter(|s| i < last && **s > 0.0).map_or(FAR, |share| whole / share))
        .collect();
    let level = |(i, mesh): (usize, &gltf::Mesh)| Level {
        parts: mesh.primitives().map(|p| part(mesh, &p)).collect(),
        near: if i == 0 { 0.0 } else { ends[i - 1] },
        far: ends[i],
    };
    Some(meshes.iter().enumerate().map(level).collect())
}

fn part(mesh: &gltf::Mesh, primitive: &gltf::Primitive) -> Part {
    let material = match primitive.material().index() {
        Some(index) => GltfAssetLabel::Material { index, is_scale_inverted: false },
        None => GltfAssetLabel::DefaultMaterial,
    };
    let bounds = primitive.bounding_box();
    Part {
        mesh: GltfAssetLabel::Primitive { mesh: mesh.index(), primitive: primitive.index() }.to_string(),
        material: material.to_string(),
        bounds: Aabb::from_min_max(bounds.min.into(), bounds.max.into()),
    }
}

/// Places the twigs of a node and adds the sky they see and their colour to the table.
fn twigs(
    file: &gltf::Gltf,
    buffers: &[Vec<u8>],
    attributes: &serde_json::Value,
    sky: &mut Vec<Vec4>,
) -> Option<Vec<(Transform, u32)>> {
    let places: Vec<[f32; 3]> = read(file, buffers, &attributes["TRANSLATION"])?;
    let turns: Vec<[f32; 4]> = read(file, buffers, &attributes["ROTATION"])?;
    let sizes: Vec<[f32; 3]> = read(file, buffers, &attributes["SCALE"])?;
    let seen: Option<Vec<[f32; 4]>> = read(file, buffers, &attributes["_SKY"]);
    let tints: Option<Vec<[f32; 4]>> = read(file, buffers, &attributes["_TINT"]);
    let twig = |(i, ((place, turn), size)): (usize, ((&[f32; 3], &[f32; 4]), &[f32; 3]))| {
        let rotation = Quat::from_array(*turn).normalize();
        let tag = sky.len() / 2;
        // Turned with the twig, so that it stays right when the whole plant is turned.
        let open = |&[x, y, z, w]: &[f32; 4]| (rotation.inverse() * Vec3::new(x, y, z)).extend(w);
        sky.push(seen.as_ref().and_then(|s| s.get(i)).map_or(OPEN, open));
        sky.push(tints.as_ref().and_then(|t| t.get(i)).map_or(Vec4::ONE, |t| Vec4::from_array(*t)));
        let place = Transform { translation: (*place).into(), rotation, scale: (*size).into() };
        (place, tag as u32)
    };
    Some(places.iter().zip(&turns).zip(&sizes).enumerate().map(twig).collect())
}

/// The numbers of an accessor, given by its index. Only plain floats, which is what Sylva writes.
fn read<T: gltf::accessor::Item>(file: &gltf::Gltf, buffers: &[Vec<u8>], index: &serde_json::Value) -> Option<Vec<T>> {
    let accessor = file.accessors().nth(index.as_u64()? as usize)?;
    if accessor.data_type() != gltf::accessor::DataType::F32 || accessor.size() != size_of::<T>() {
        return None;
    }
    let values = gltf::accessor::Iter::<T>::new(accessor, |b| buffers.get(b.index()).map(Vec::as_slice))?;
    Some(values.collect())
}
