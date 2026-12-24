# Architecture

How the code is laid out, and which decisions it rests on.

## From recipe to files

```mermaid
flowchart LR
    R["Recipe (TOML), seed, age, season"] --> G["sylva-growth: limbs and places for parts"]
    G --> M["sylva-mesh: trunk, parts, textures"]
    M --> L["sylva-mesh: detail levels, impostor"]
    L --> U["sylva-usd"]
    L --> T["sylva-gltf"]
    L --> K["sylva-ktx"]
    L --> P["sylva-render: pictures, studio"]
```

## Crates

| Crate | |
|---|---|
| `sylva-core` | Recipe, random numbers, `PlantGraph`, meshes, collision capsules, the wind model |
| `sylva-growth` | Trees: limbs, thickness, light. For other plants the first rough skeleton |
| `sylva-mesh` | Bark, leaves, parts, textures, detail levels, impostor, stored light. Builders of ferns, palms, grasses, herbs, shrubs, vines, succulents and fungi |
| `sylva-species` | The built-in recipes, compiled into the program |
| `sylva-usd`, `sylva-gltf`, `sylva-ktx` | One export format each. `sylva-usd` also writes the manifest |
| `sylva-render` | Preview with `wgpu`, and the measurements of detail levels |
| `sylva-verify` | The checks of [the scorecard](GOAL.md#7-scorecard) |
| `sylva-cli` | The `sylva` command, with the server for AI agents |
| `sylva-studio` | The window, with `egui` |
| `sylva-py` | Python module, built on its own with `maturin`; `python/sylva_usdview` is a panel for `usdview`. Neither was tried in December 2026 |

`recipes/` holds the built-in recipes, `engines/` importers for Blender, Unreal, Unity and Bevy, `quality/` limits, reference data, reviews and the log, `tools/` helpers.

No crate here contains C or C++. Dependencies: `glam`, `rayon`, `serde`, `toml`, `image`, `clap`, `openusd` (a Rust implementation), `wgpu`, `egui`.

## The plant in between

`PlantGraph` (`sylva-core/src/ir.rs`) is what growth hands to meshing. Its tables are arrays by column, linked by number:

- **branches**: parent, place on the parent, order, role, points and radii of the centre line;
- **organs**: one row for each placed part, with its place, the part it is a copy of and the branch that carries it;
- **prototypes**: what the different parts are;
- **skeleton**: bones, for USD.

`GeneratedAsset` adds the meshes, textures and detail levels, and is what exporters and the preview read.

## Decisions

**Random numbers come from descent.** A branch or part makes its own from the seed and its place in the tree, not from one shared sequence. So the number of threads does
not matter, and cutting one branch does not reshuffle the others. Gate 3 compares the files of two runs.

**Parts are stored once.** A tree has a few dozen different twigs at most, placed thousands of times. Trunk and limbs are made for each plant.

**Two products.** The full plant is for engines that handle its triangles. Detail levels are for the others and are matched to the full plant, not to each other.
[Performance](08-performance.md) explains how they are made.

**Edits are part of the recipe.** Cuts, guide lines and shaping volumes stand in the recipe as `[[edits]]` and are applied at each run.

**Wind is a formula.** Each vertex names the limb that carries it. Nothing is simulated or stored over time. See section 12 of [the contract](05-delivery-contract.md).
