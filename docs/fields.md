# Every field of a recipe

<!-- Made from the comments in crates/sylva-core/src by tools/field_reference.py; do not edit it by hand. -->
[The guide](guide.md) explains how to use them.

- Lengths are in metres and angles in degrees, unless a field says otherwise.
- A field without a default may be left out if it is a table or a list; the recipe's own top fields without one are needed.
- "After `x`" means that the field has no comment of its own; the comment of `x` above it often covers both.

### SpeciesRecipe

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `recipe_version` | whole number | `1` | The form of the recipe itself. An older one is upgraded when it is read; without this it counts as version 1. |
| `id` | text |  | Name of the files, in small letters, digits and `_`. |
| `display_name` | text |  | Name for people, usually with the Latin one. |
| `family` | text |  | Group in `sylva list-species`, such as `broadleaf`, `fern` or `herbaceous`. It builds nothing. |
| `solver` | [GrowthSolver](#growthsolver) |  | `decurrent` or `excurrent` for trees, whose graph has a `sweep` with `join = true`; `prop` for things that do not grow; any other for the rest. |
| `default_seed` | whole number | `42` | The individual that is drawn when no `--seed` is given. |
| `age` | number | `1.0` | 1 is grown up, 0.3 a young plant but no sapling (an oak is 10 m tall), above 1 an old one. |
| `season` | [Season](#season) |  | `spring`, `summer`, `autumn` or `winter`: the season it is drawn in when no `--season` is given. |
| `state` | [PlantState](#plantstate) |  | `living`, `dead`, `stump`, `felled` or `snowy`. The last is always in winter. A stump and its felled tree need a trunk. |
| `patch` | [PatchParams](#patchparams) |  | Ground cover: a square full of these plants that fits beside itself. |
| `style` | [StyleProfile](#styleprofile) |  |  |
| `target` | [TargetProfile](#targetprofile) |  |  |
| `look` | [Look](#look) |  | An art style: the name of a look that comes with Sylva, a look file as seen from this one, or the look itself. |
| `growth` | [GrowthParams](#growthparams) |  | How large it gets. The graph reads these as `height`, `crown_radius` and `trunk_radius`. |
| `bark` | [BarkParams](#barkparams) |  | Colours and size of the bark picture. The graph reads the colours as `base`, `crevice` and `upper_bark`. |
| `nodes` | NodeGraph |  | A plant or thing built by a graph of general operations. |
| `foliage` | [FoliageParams](#foliageparams) |  | Colours and sizes of leaves. The graph reads the colour of the season as `leaf`. |
| `variant` | text |  |  |
| `static` | true or false |  | Never moves: exported without bones, wind and seasonal tint. |
| `wind` | [WindParams](#windparams) |  | Suggested motion for engines with a simple wind shader, passed on in the manifest. |
| `lod` | [LodParams](#lodparams) |  | How detail levels and the far stand-in are made. Seldom needed. |
| `accent_color` | 3 numbers |  | Colour of what stands out, as the builder understands it: in a graph `accent`, on a climber the open flowers. Builders whose tables name their own colours do not read it. |
| `accent_roughness` | number | `0.72` | Roughness of flowers, fruit, spines and mushroom flesh. |
| `variation` | number | `1.0` | How far individuals (seeds) stray from this recipe's proportions: 0 = clones, 1 = natural stand. |
| `individuals` | named tables of 2 numbers |  | Ranges that individuals are drawn from, by trait: growth and leaf sizes, or counts and sizes the plant's builder knows (`arm_count`, `cone_length`…). Lengths are in metres. These replace `variation` for the traits they name. |
| `authored_seed` | whole number |  | The seed whose plant is exactly this recipe, with no individual variation. Filled in on load with `default_seed`, and kept when tools later change `default_seed`. |
| `edits` | list of [EditOp](#editop) |  | Changes made by hand in Studio, such as a limb cut off. |

### GrowthSolver

- `"decurrent"`: A tree with a trunk that parts into a spreading crown.
- `"excurrent"`: A tree with one leader.
- `"palm"`
- `"fern"`
- `"shrub"`
- `"vine"`
- `"grass"`
- `"herbaceous"`
- `"succulent"`
- `"fungi"`
- `"deadwood"`
- `"prop"`: Not a plant: stones, walls and other things.

### Season

- `"spring"`
- `"summer"`
- `"autumn"`
- `"winter"`

### PlantState

What a game needs of a plant beside the living one.

- `"living"`
- `"dead"`: Long dead: wood without leaves, soft plants dry and brown.
- `"stump"`: What the saw leaves standing. Only for plants with a trunk.
- `"felled"`: The rest of the same tree, lying beside its stump.
- `"snowy"`: In winter, with snow on everything that faces up.

### PatchParams

A square of ground cover. Squares of all seeds fit beside each other in any order, all turned the same way.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `size` | number | `2.0` | Side of the square (m). |
| `spacing` | number |  | Least distance from plant to plant (m). Without it they touch their neighbours. |
| `plants` | whole number | `5` | How many different plants it is made of. Each adds its triangles to the files once. |

### StyleProfile

- `"nanite_realistic"`
- `"realtime_cards"`
- `"stylized_painterly"`
- `"toon"`
- `"low_poly"`
- `"voxel"`

### TargetProfile

- `"nanite"`
- `"lod"`
- `"ue57"`

### Look

A look by its name, or read. Once a recipe is loaded it is always read.

- `"named"`
- `"read"`

### GrowthParams

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `height` | number |  | Total approximate mature height in meters. |
| `crown_radius` | number |  | Approximate crown horizontal radius in meters. |
| `trunk_radius` | number |  | Trunk base radius in meters. |

### BarkParams

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `base_color` | 3 numbers |  | Base lower-trunk linear-ish RGB albedo (0..1). |
| `crevice_color` | 3 numbers |  | Secondary crevice / fissure RGB albedo. |
| `upper_color` | 3 numbers |  | Upper-trunk color (e.g. coppery red upper Scots Pine or crisp white Silver Birch). |
| `roughness` | number | `0.88` | After `upper_color`. |
| `tile` | number | `1.0` | Width of bark that one repeat of the texture covers, in metres. Thick trunks with coarse bark need more, or the repeats show. |
| `wood_color` | 3 numbers | `[0.56, 0.39, 0.22]` | Young wood, on the cut face of a stump. |
| `heart_color` | 3 numbers | `[0.40, 0.235, 0.115]` | The old wood inside it. The same colour for trees whose heartwood does not show. |

### FoliageParams

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `deciduous` | true or false | `false` | Whether this species sheds leaves in winter (false for evergreen conifers). |
| `leaf_length` | number | `0.08` | Individual leaf/needle length in meters. |
| `leaf_width` | number | `0.04` | Individual leaf width in meters. |
| `canopy_density` | number | `1.0` | Share of its twigs that a tree keeps, from 0.1 to 1. |
| `summer_color` | 3 numbers | `[0.22, 0.36, 0.14]` | Base summer foliage RGB. |
| `spring_color` | 3 numbers | `[0.28, 0.44, 0.16]` | Spring fresh-shoot RGB. |
| `autumn_color` | 3 numbers | `[0.42, 0.24, 0.08]` | Autumn senescence RGB. |
| `sss_color` | 3 numbers | `[0.36, 0.52, 0.18]` | Backlit subsurface scattering tint RGB. |
| `roughness` | number | `0.52` | After `sss_color`. |

### WindParams

Suggested motion for engines with a simple wind shader, passed on in the manifest.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `sway` | number | `0.08` | How far the plant swings, in metres. |
| `rate` | number | `0.70` | Swings per second. |
| `gust` | number | `0.25` | Strength of gusts, 0 to 1. |

### LodParams

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `impostor` | [ImpostorUse](#impostoruse) |  | Whether a picture of the plant replaces it in the distance. |

### EditOp

- `"prune_plane"`
- `"guide_spline"`
- `"force_volume"`

### ImpostorUse

- `"auto"`: For plants of 2.5 m and up.
- `"always"`
- `"never"`
