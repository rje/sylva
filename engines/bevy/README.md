# Sylva plants in Bevy

`sylva_bevy` loads the glTF files of `sylva build <species> --gltf` into Bevy 0.20 so that they look as they do in Sylva,
and checks that they do. It is a crate of its own, outside Sylva's workspace.

It needs Rust 1.97.1, as Bevy 0.20.1 does.

**Checked** on 27 December 2026 with [the check below](#the-check): five of the six main plants pass. Outline, coverage and height are
within 0.1% (`full`). Brightness against Sylva's pictures, three views each:

| | Full plant | Detail level 0 |
|---|---|---|
| english_oak | not run | 1.03 to 1.06 |
| saguaro_cactus | 1.00 to 1.07 | 0.95 to 1.05 |
| sword_fern | 1.04 to 1.09 | 1.02 to 1.04 |
| meadow_grass | 1.05 to 1.09 | 0.89 to 1.03 |
| amanita_mushroom | 0.99 to 1.02 | 0.98 to 1.02 |
| norway_spruce | not run | not run |

## Using it

```rust
use bevy::prelude::*;

App::new().add_plugins((DefaultPlugins, sylva_bevy::SylvaPlugin::default())).add_systems(Startup, plant).run();

fn plant(mut commands: Commands, server: Res<AssetServer>) {
    commands.spawn(WorldAssetRoot(sylva_bevy::load_scene(&server, "english_oak/english_oak_full.gltf")));
}
```

Load with `sylva_bevy::load` or `load_scene`, not with `AssetServer::load`: see the first row below. If your camera's
field of view is not Bevy's 45 degrees, say so in `SylvaPlugin { fov_y }`, because it decides where levels change.

## What Bevy reads by itself

| In our files | Bevy 0.20.1 | Without this crate |
|---|---|---|
| `EXT_mesh_gpu_instancing` | No | `<species>_full.gltf` **does not load**, because it says that it needs the extension. With `GltfLoaderSettings::validate = false` it loads, but each kind of twig appears once, at the origin: a trunk with a tuft at its foot |
| `MSFT_lod` | No | `<species>.gltf` shows its most detailed level at any distance. The others are in the file's `Gltf::nodes`, but nothing draws them |
| `KHR_materials_diffuse_transmission` | No | No light shines through leaves: too dark against the sun. `StandardMaterial::diffuse_transmission` is no way out: it takes from what the leaf reflects, has no colour of its own, and its sky light ignores occlusion |
| `TEXCOORD_1`, the open sky per vertex | Only as texture coordinates (`Mesh::ATTRIBUTE_UV_1`) | It has no effect: the inside of a crown is as bright as its outside |
| `_SKY`, the open sky per twig | No, as part of the instancing | The same |
| `KHR_materials_specular` | Yes. Its textures need Bevy's feature `pbr_specular_textures` | Nothing is missing. Sylva does not write it at present |
| `_WIND_WEIGHT` | Only if registered: `GltfPlugin::default().add_custom_vertex_attribute("_WIND_WEIGHT", ...)` | A warning per mesh. Plants stand still, with this crate too |
| `_WIND_PHASE` | No, as part of the instancing | Plants stand still, with this crate too |
| Colours, normal maps, occlusion, roughness, cut-out leaves, leaves seen from behind | Yes | |

Some of Bevy's defaults also hurt small plants:

- `DirectionalLight::shadow_depth_bias` is 2 cm. A fern loses most of the shadows within it. The check uses half a pixel of
  the shadow map. In your own scene set it as low as goes without specks.
- Bevy moves every shadow lookup 1.8 shadow pixels off the surface, and past a spine or needle that lies close by. The shader here
  moves it only as far as the surface is tilted to the sun.
- On the back of a mesh with tangents Bevy looks up the shadow on the wrong side of the leaf, so that sunlit leaves seen
  from behind shade themselves. The shader here turns that normal; other materials keep the fault.

## The loader step

`src/lib.rs` adds a `GltfExtensionHandler` to Bevy's loader. It touches only files whose `asset.generator` starts with
`Sylva `.

- **Twigs.** Each node with instancing gets one child entity per twig and material. They share meshes and materials, so
  Bevy draws them together, but each is an entity: 481 for the example of meadow grass, and more for
  trees.
- **Levels.** Every level is spawned with a `VisibilityRange`. `MSFT_screencoverage` holds shares of the picture's
  height; they become distances for `fov_y` and a plant of its original size. The simplest level never disappears, since
  the glTF has no picture for farther away. If you scale a plant, scale its ranges.
- **Light.** `SylvaMaterial` is `ExtendedMaterial<StandardMaterial, SylvaExtension>`, drawn by `src/sylva.wesl`. It
  multiplies sky light by the open sky of the vertex and of the twig, and adds the light that falls on the other side of
  a leaf, times its colour, `extras.sylva_leaf_through` and the mask in the texture's alpha channel. A `MeshTag` leads
  each twig to its open sky, so do not use that component on these entities for something else.
- **Far away.** Bevy makes no mip levels for PNG textures, so far leaves come out too bright, and flicker. `add_mips` makes the ones
  that Sylva draws with, once per texture after loading. Where a pixel of a card stands for leaves that face different ways, the
  shader lights their average.

To change a material, look for `MeshMaterial3d<SylvaMaterial>` and its `base`, not for `StandardMaterial`.

## The check

```sh
target/release/sylva build sword_fern --gltf --reference --out out/sword_fern
cargo run --release --manifest-path engines/bevy/Cargo.toml -- out/sword_fern levels
cargo run --release --manifest-path engines/bevy/Cargo.toml -- out/sword_fern full
cargo run --release --manifest-path engines/bevy/Cargo.toml -- out/sword_fern full plain
```

It loads the file, sets camera, sun and sky from `reference/views.json`, draws without a window, and compares with Sylva's
pictures. Measurements, limits and the output line are those of `engines/blender/check_import.py`: outline and height
within 1%, coverage within 10%, brightness within 15%. Height is not judged for `levels`, where the clear corners of
cards stick out. The exit code is 0 only if everything passes. `plain` leaves the plugin out and shows what a Bevy user
gets without it.

It writes `reference/bevy_<kind>.json`, and `reference/bevy_<kind>*_<view>.png` to look at.

- Bevy draws 2048 by 2048 pixels without its own smoothing, and 4 by 4 of them are averaged. Sylva does the same.
- Exposure is 1 and there is no tone curve, so half floats of scene light are read back. Sylva's curve is undone.
- The sun's illuminance is pi times `sun`, because a matte white surface reflects 1/pi of it. The sky is an
  `EnvironmentMapLight` with two cube maps made from `sky_up` and `sky_down`.
- `sky` leaves out the sun, `colour` all light. Folders without `_color` pictures show `NaN` there, which is not judged.

## Not checked

- **Changes of level.** The check draws the most detailed level only. That `VisibilityRange` picks the others at the right distance
  has not been looked at.
- **A real graphics card.** All runs were on a software renderer (Vulkan lavapipe), without a window.
- **`levels plain`** did not finish within 100 seconds the one time it was tried.
- Bevy's matte light is Burley's and Sylva's is Lambert's. The difference is small and stays.
- The check fits the shadow map to the plant, as Sylva does. In a scene Bevy's covers all that the camera sees and is coarser, so fine
  shadows are weaker there.
