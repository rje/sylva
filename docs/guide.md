# Guide: from nothing to a plant in your engine

Every command here is run from Sylva's own folder. Lengths are in metres, angles in degrees, colours are linear RGB from 0 to 1.

| Step | |
|---|---|
| 1 | [Install](#1-install) |
| 2 | [First picture](#2-first-picture) |
| 3 | [A species of your own](#3-a-species-of-your-own) |
| 4 | [Look for mistakes](#4-look-for-mistakes) |
| 5 | [Export](#5-export) |
| 6 | [Blender](#6-blender), [Unreal](#7-unreal), [Unity](#8-unity), [others](#9-other-engines) |
| 10 | [Detail levels](#10-detail-levels) |
| 11 | [Wind](#11-wind) |
| 12 | [Seeds, ages, seasons](#12-seeds-ages-seasons) |
| 13 | [Sylva Studio](#13-sylva-studio) |
| 14 | [Letting an AI agent do it](#14-letting-an-ai-agent-do-it) |
| 15 | [Known limits](#15-known-limits) |

## 1. Install

You need the current stable [Rust](https://rustup.rs) and a graphics card that Metal, Vulkan or DirectX 12 can use. Sylva has only been run on macOS with Apple silicon.

    git clone <address of this repository> sylva
    cd sylva
    cargo build --release
    alias sylva="$PWD/target/release/sylva"

Nothing else has to be fetched: recipes and scanned surfaces are inside the program.

## 2. First picture

    sylva list-species
    sylva render --species english_oak

The picture is in `renders/out/`: the plant from the front, from close by, its bark, and another season. `sylva render --help` lists other sheets, such as
`--seasons`, `--seeds` and `--lods`. `sylva views english_oak` draws the ten fixed views that every species is judged by, from half a metre to 300 m.

## 3. A species of your own

Start from the plant that is built most like yours: how it grows matters more than how it looks, because leaves, bark and sizes are easy to change.

    sylva new downy_oak --from english_oak
    sylva watch downy_oak.toml

`new` writes `downy_oak.toml` with its own id and seed, and all the comments that explain the fields. `watch` draws `downy_oak.png` and draws it again each time you
save the file. Open the picture in a viewer that follows changes (Preview on a Mac does when it gets the focus; editors with a picture tab do at once).

If the file has a mistake, `watch` says where and keeps the last good picture:

```
TOML parse error at line 42, column 1
   |
42 | hieght = 12.0
   | ^^^^^^
unknown field `hieght`, expected one of `height`, `crown_radius`, ...
```

What to change first:

| Field | What it does |
|---|---|
| `[growth] height`, `crown_radius`, `trunk_radius` | Size of the grown plant |
| `[growth] crown_base` | Where the crown starts, as a share of the height |
| `[growth] branch_angle_deg`, `gnarl` | How the branches leave the trunk, and how crooked they are |
| `[foliage] leaf_shape`, `leaf_length`, `leaf_width` | The leaves |
| `[foliage] summer_color`, `autumn_color`, `sss_color` | Colours; `sss_color` is light through the leaf |
| `[foliage] scan`, `[bark] scan` | A scanned surface in place of the drawn one. Remove the line to use shape, style and colours alone |
| `[bark] style`, `base_color` | The bark |
| `[individuals]` | Ranges that other seeds draw their sizes from |

**`[individuals]` wins.** If it names `height`, then `[growth] height` holds only for the recipe's own seed. Change both.

Which fields do something depends on the `solver`. The comments name most values that a field takes; an unknown one is refused with the list of known ones where
the field is a fixed choice.

Useful while working:

    sylva watch downy_oak.toml --view leaf_0.5m      # one view, larger; also plant, bark_0.5m, fork_3m, above ...
    sylva watch downy_oak.toml --season autumn --seed 7
    sylva watch downy_oak.toml --once                # draws once and stops, for scripts
    sylva render --seeds downy_oak.toml              # four individuals

## 4. Look for mistakes

    sylva verify downy_oak.toml --gates 4            # inverted, thin, open or loose pieces, on 36 plants
    sylva lodcheck downy_oak.toml                    # each detail level against the full plant

Do not expect zero: many built-in species have a few such faults too, and `lodcheck` is strict. Compare with the species you started from. The numbers only find what
can be measured. Look at the pictures, and beside a photo.

## 5. Export

    sylva build downy_oak.toml --gltf --tex-res 2048

writes `out/downy_oak/`:

| For | File |
|---|---|
| Unreal, usdview, USD tools | `downy_oak.usda` |
| Blender, Unity, most others: every twig placed | `downy_oak_full.gltf` |
| the same: four detail levels | `downy_oak.gltf` |
| everything a program needs to know | `manifest.json` |

| Flag | |
|---|---|
| `--tex-res` | Bark texture size; 4096 if absent, which is slow and large |
| `--ktx2` | Also block-compressed textures with mip levels, in `textures/ktx2`. The glTF and USD files keep using the PNGs; your importer has to choose these, through the manifest |
| `--usdz` | Also one file with everything for USD |
| `--target ue5.7` | Adds the attributes of Unreal's Nanite assemblies. Not tested in an engine |
| `--reference` | Also Sylva's own pictures, for the import checks below |
| `--check` | Runs `usdchecker`, if it is installed |

[The delivery contract](05-delivery-contract.md) describes every file, field and formula for people who write an importer.

## 6. Blender

Tested with Blender 5.1.1. Build with `--gltf`, then run this in Blender's Python console:

```python
import sys
sys.path.append("/path/to/sylva/engines/blender")
import sylva_import
sylva_import.load("/path/to/sylva/out/downy_oak/downy_oak_full.gltf")
```

File > Import > glTF works too, but leaves out the light that passes through leaves and the shade of colour of each twig. The full plant of a large tree has tens of
millions of triangles, drawn as instances. Use `downy_oak.gltf` if that is too much; its levels came out up to 1.35 times too bright in Blender.

To compare the import with Sylva's pictures, build with `--gltf --reference` and run:

    blender -b --factory-startup -P engines/blender/check_import.py -- out/downy_oak full

## 7. Unreal

Tested with Unreal 5.7.4, with four of the built-in plants. Switch on the plugins *Python Editor Script Plugin*, *Editor Scripting Utilities* and *USD Importer*. For
full crowns in the distance also set `r.Nanite.Foliage=1` in the project. Then, in the editor's Python console:

```python
import sys
sys.path.append("/path/to/sylva/engines/unreal")
import sylva_import
sylva_import.place("/path/to/sylva/out/downy_oak")
```

This puts the full plant into the open level with Nanite and Sylva's materials. The plant stays tied to the folder on disk. Collision, detail levels and the impostor
are not brought in.

`python3 engines/unreal/check.py out/downy_oak` does the same without a window, in a project of its own, and compares pictures (build with `--gltf --reference`).

## 8. Unity

**Written but never run**: no editor was at hand. [engines/unity/README.md](../engines/unity/README.md) has the steps for Unity 6000.4 with URP.

## 9. Other engines

`engines/bevy` holds a crate for Bevy 0.20 that has not been compiled yet. Elsewhere, start with `downy_oak.gltf`: it needs no extension. `downy_oak_full.gltf` needs
`EXT_mesh_gpu_instancing`, and a reader without it must refuse the file.

## 10. Detail levels

There are two ways to draw a plant, and an engine should use one of them:

- **The full plant**, for Nanite and for close pictures. No cut-outs: every leaf is geometry, stored once and placed many times.
- **LOD0 to LOD3 and the impostor**, for everything else. Each is made for a size on the screen: LOD0 down to half the picture's height, LOD1 to 25%, LOD2 to 12%,
  LOD3 to 6%, then the impostor, a picture of the plant from 64 sides.

The impostor is made for plants of 2.5 m and more, unless `[lod] impostor` in the recipe says `"always"` or `"never"`. It needs a shader; section 10 of the contract has it.

    sylva render --lods english_oak                       # all of them beside each other
    sylva lodcheck english_oak --pictures renders/pairs   # the full plant beside each level

## 11. Wind

Every vertex says which limb carries it and where on that limb it sits, and a table in the manifest says how each limb bends. The motion is a formula of time, so
nothing has to be simulated. Section 12 of the contract describes the data, `crates/sylva-render/src/wind.wgsl` is a working shader, and Sylva Studio shows the motion.

**No engine shader is shipped yet**: with the importers above, plants stand still. The older `wind_sway_recommended` and vertex weights are still written for engines
that have a simple sway; parts can then come apart at the joints. `[wind]` in the recipe sets only those older numbers.

## 12. Seeds, ages, seasons

    sylva build downy_oak.toml --gltf --seed 12 --out out/downy_oak_12
    sylva build downy_oak.toml --gltf --age 0.4 --out out/downy_oak_young
    sylva build downy_oak.toml --gltf --season autumn --out out/downy_oak_autumn

Each seed is another individual. The same recipe, seed and version give the same files. `--age` goes from 0.25 to 1.5, where 1 is grown up; young plants are mostly smaller
versions of the old ones. Always give `--out`, or the next build overwrites the last. The USD file can switch its season; glTF holds the one it was built in.

## 13. Sylva Studio

    cargo run --release -p sylva-studio -- --species english_oak
    cargo run --release -p sylva-studio -- --recipe downy_oak.toml --photos ~/Pictures/downy_oak

A window with sliders, every field of the recipe, undo, wind, detail levels, six seeds beside each other, and a photo beside the plant.
[What it can and cannot do](06-interactive-studio-ui.md).

## 14. Letting an AI agent do it

`sylva mcp <folder>` is a server for the Model Context Protocol. The agent can list species, read and write recipes, look at pictures, compare, check and export. It
reads and writes only in that folder, starts no other program and uses no network. An agent that reads its servers from JSON takes an entry like this:

```json
{ "mcpServers": { "sylva": { "command": "/path/to/sylva/target/release/sylva", "args": ["mcp", "/path/to/my-plants"] } } }
```

## 15. Known limits

- A recipe picks from the builders, leaf shapes and bark styles that exist. A plant with an unusual form needs Rust. There is no way to bring your own leaf picture or scan
  through a recipe alone.
- Leaves and bark of six species come from scans. The others are drawn by formula and look simpler from close by.
- Far detail levels and impostors differ visibly from the full plant on some species: speckled, ragged or too bright.
- Growing conditions such as wind-swept, browsed or pollarded do not exist, nor do game states such as stump, felled or burnt.
- No packs of many plants in one go, no shared texture atlases, no scattering data.
- A tree at `--tex-res 4096` takes over 100 MB on disk.
- Tested in engines: Blender and, in part, Unreal. Nothing else. See section 13 of the contract.
