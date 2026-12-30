# Every field of a recipe

Made from the comments in `crates/sylva-core/src` by `tools/field_reference.py`; do not edit it by hand. [guide.md](guide.md) explains how to use them.

- Lengths are in metres and angles in degrees, unless a field says otherwise.
- A field without a default may be left out if it is a table or a list; the recipe's own top fields without one are needed.
- "After `x`" means that the field has no comment of its own; the comment of `x` above it often covers both.

### SpeciesRecipe

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `recipe_version` | whole number | `1` | The form of the recipe itself. An older one is upgraded when it is read; without this it counts as version 1. |
| `id` | text |  |  |
| `display_name` | text |  |  |
| `family` | text |  |  |
| `solver` | [GrowthSolver](#growthsolver) |  |  |
| `default_seed` | whole number | `42` |  |
| `age` | number | `1.0` |  |
| `season` | [Season](#season) |  |  |
| `state` | [PlantState](#plantstate) |  | `living`, `dead`, `stump`, `felled` or `snowy`. The last is always in winter. A stump and its felled tree need a trunk. |
| `patch` | [PatchParams](#patchparams) |  | Ground cover: a square full of these plants that fits beside itself. |
| `style` | [StyleProfile](#styleprofile) |  |  |
| `target` | [TargetProfile](#targetprofile) |  |  |
| `growth` | [GrowthParams](#growthparams) |  |  |
| `bark` | [BarkParams](#barkparams) |  |  |
| `collar` | [CollarParams](#collarparams) |  | Where roots and boughs grow out of the trunk of a tree. |
| `nodes` | NodeGraph |  | A plant or thing built by a graph of general operations. |
| `foliage` | [FoliageParams](#foliageparams) |  |  |
| `variant` | text |  |  |
| `static` | true or false |  | Never moves: exported without bones, wind and seasonal tint. |
| `wind` | [WindParams](#windparams) |  | Suggested motion for engines with a simple wind shader, passed on in the manifest. |
| `lod` | [LodParams](#lodparams) |  |  |
| `accent_color` | 3 numbers |  | Colour of what stands out, as the builder understands it: in a graph `accent`, on a climber the open flowers. Builders whose tables name their own colours do not read it. |
| `accent_scan` | text |  | Name of a built-in scan for the accent material, laid out for the plant that uses it. |
| `accent_roughness` | number | `0.72` | Roughness of flowers, fruit, spines and mushroom flesh. |
| `variation` | number | `1.0` | How far individuals (seeds) stray from this recipe's proportions: 0 = clones, 1 = natural stand. |
| `individuals` | named tables of 2 numbers |  | Ranges that individuals are drawn from, by trait: growth and leaf sizes, or counts and sizes the plant's builder knows (`arm_count`, `cone_length`…). Lengths are in metres. These replace `variation` for the traits they name. |
| `authored_seed` | whole number |  | The seed whose plant is exactly this recipe, with no individual variation. Filled in on load with `default_seed`, and kept when tools later change `default_seed`. |
| `edits` | list of [EditOp](#editop) |  |  |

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

### GrowthParams

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `height` | number |  | Total approximate mature height in meters. |
| `crown_radius` | number |  | Approximate crown horizontal radius in meters. |
| `trunk_radius` | number |  | Trunk base radius in meters. |
| `root_flare` | number | `0.42` | Root buttress flare multiplier (0 = none, 0.55 = classic oak). |
| `flare_lobes` | whole number | `6` | Number of harmonic buttress flutes around the base. |

### BarkParams

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `style` | [BarkStyle](#barkstyle) |  |  |
| `scan` | text |  | A scanned surface from `sylva-mesh/surfaces` to use in place of the drawn `style`. |
| `base_color` | 3 numbers |  | Base lower-trunk linear-ish RGB albedo (0..1). |
| `crevice_color` | 3 numbers |  | Secondary crevice / fissure RGB albedo. |
| `upper_color` | 3 numbers |  | Upper-trunk color (e.g. coppery red upper Scots Pine or crisp white Silver Birch). |
| `upper_transition_t` | number | `0.4` | Height fraction where color transitions from `base_color` to `upper_color`. |
| `roughness` | number | `0.88` | After `upper_transition_t`. |
| `displacement_amp` | number | `0.018` | Vertex displacement depth in meters for macro bark relief. |
| `displacement_freq` | number | `10.0` | Circumferential/longitudinal furrow frequency. |
| `blocks` | whole number | `13` | Blocks side by side across about two metres of bark, for the `blocky` style. |
| `tile` | number | `1.0` | Width of bark that one repeat of the texture covers, in metres. Thick trunks with coarse bark need more, or the repeats show. |
| `ridges` | [BarkRidges](#barkridges) |  | What the `ridged` style draws. |
| `base_moss` | number | `0.18` | Subtle base moss tint strength. |
| `wood_color` | 3 numbers | `[0.56, 0.39, 0.22]` | Young wood, on the cut face of a stump. |
| `heart_color` | 3 numbers | `[0.40, 0.235, 0.115]` | The old wood inside it. The same colour for trees whose heartwood does not show. |
| `peel` | list of [Peel](#peel) |  | Bark that comes off the wood in curls, strips or plates. |

### CollarParams

The sculpted base of a tree, where roots and boughs flow into the trunk, and the collars of its other branches.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `acute` | true or false | `false` | Every branch joins its parent with the slim collar of a sharp angle, whatever its angle is. |
| `boughs` | true or false | `true` | Whether boughs that leave the trunk low down are sculpted into its base. |
| `top` | [CollarTop](#collartop) |  | How far up the sculpted base reaches; if absent, just past the lowest boughs. |
| `whole_trunk` | true or false | `true` | Whether a trunk of up to 6.5 m may be sculpted in one piece. |
| `flutes` | [CollarFlutes](#collarflutes) |  | Twisted hollows running up the lower trunk. |
| `planks` | [Planks](#planks) |  | Makes the roots of `growth.exposed_roots` upright walls. |
| `knees` | [Knees](#knees) |  | Woody cones that stand up from the roots around the trunk. |
| `flare` | number |  | Swelling of the trunk at the ground, as a share of its radius; if absent, 0.22 of `growth.root_flare`. |
| `flare_decay` | number | `9.0` | How fast the swelling dies away up the trunk. |
| `seamless` | number | `0.0` | Above 0, the plain trunk takes over from the sculpted base without a step: it swells at the foot as the base does, and what limbs add to its width sets in over this many metres. It also stays whole where it bends over at the top. |
| `limbs_from` | number |  | Second-order limbs from this radius in metres up are sculpted into the base too. |
| `blend` | 4 numbers |  | Width of the blend between bough and trunk: share of the bough's radius, share of the trunk's, least and most in metres. |
| `second_order` | true or false | `false` | Whether second-order branches near the trunk are sculpted into the boughs they grow on. |
| `upper` | [CollarUpper](#collarupper) |  | A second sculpted piece round the boughs higher up. |

### FoliageParams

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `leaf_shape` | [LeafShape](#leafshape) | `"oak_lobed"` |  |
| `scan` | text |  | Scanned leaves from `sylva-mesh/surfaces` to use in place of the drawn `leaf_shape`. |
| `veins` | [VeinStyle](#veinstyle) |  | How the picture of a leaf shows its veins, for leaves that a node graph makes. |
| `side_veins` | 3 numbers |  | Side veins in the picture of a leaf: pairs, how much they lean forward, and their strength. On an ivy leaf the third is how pale the veins are, from 0 to 1. |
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

### BarkStyle

- `"furrowed_oak"`
- `"birch_lenticel"`
- `"willow_ridged"`
- `"scots_pine_plated"`
- `"spruce_scaly"`
- `"palm_ringed"`
- `"smooth_grey"`
- `"weathered_grey"`
- `"green_culm"`
- `"fibrous_fern"`
- `"cypress_fibrous"`
- `"ridged"`: Long ridges that run into one another, parted by furrows. `bark.ridges` says how many, how long and how frayed.
- `"succulent_skin"`: Waxy skin of cacti and other stem succulents: fine wrinkles, pale flecks and corky scars.
- `"mottled"`: Smooth bark that sheds thin plates and leaves a patchwork of base, crevice and paler colours (plane, eucalyptus).
- `"ribboned"`: Smooth bark shed in long upright ribbons, which leave streaks of base, crevice and paler colours (many gum trees).
- `"blocky"`: Thick bark cracked into small, nearly square blocks (pear, dogwood, persimmon, monkey puzzle).

### BarkRidges

The bark of the `ridged` style. The defaults make the soft, stringy bark of a redwood.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `across` | whole number | `15` | Ridges side by side in one repeat of the texture (`bark.tile`). |
| `along` | whole number | `1` | Ridges one above the other in one repeat: 1 = as long as the repeat is wide. |
| `furrow` | 2 numbers | `[0.16, 0.36]` | Width of the furrows, least and most, as a share of a ridge. |
| `depth` | number | `0.72` | Depth of the furrows [0..1]. |
| `weave` | number | `0.5` | How far ridges wander from side to side: 0 = straight. |
| `fray` | number | `0.7` | How far the ridges are split into strings [0..1]: 0 = smooth, 1 = shaggy. |
| `weather` | number | `0.5` | How much the bark weathers to grey, in streaks many metres long [0..1]. |

### Peel

One kind of loose bark.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `per_m2` | number | `5.0` | Pieces per square metre of all bark; those that fall on wood outside `wood` are left out. |
| `length` | 2 numbers | `[0.03, 0.12]` | How far a piece has come off, least and most, in metres. |
| `width` | 2 numbers | `[0.05, 0.2]` | Width of a piece across that way, least and most, in metres. |
| `curl` | 2 numbers | `[0.2, 0.8]` | How far it rolls up on the way to its end, least and most, in turns. |
| `along` | true or false | `false` | They come off down the stem instead of round it. |
| `hang` | number | `0.0` | How far they hang down of their own weight: 0 = not at all, 1 = the end hangs straight. |
| `taper` | number | `0.3` | How much narrower the loose end is, as a share. |
| `ragged` | number | `0.45` | How uneven that end is, as a share of the length. Long narrow pieces are less uneven. |
| `thickness` | number | `0.001` | Thickness in metres. |
| `wood` | 2 numbers | `[0.03, 9.0]` | Radius of the thinnest and of the thickest wood that sheds it, in metres. |
| `above` | number | `0.3` | Height above the ground from which it does, in metres. |
| `inner_color` | 3 numbers | `[0.45, 0.27, 0.16]` | Colour of the side that lay on the wood. |

### CollarTop

How far up the sculpted base of a tree reaches, in metres.

- `"fixed"`: Always the same height.
- `"radii"`: A number of trunk radii, but at least `min`.
- `"above_bough"`: Above the lowest bough, within `min`, `max` and a share of the trunk's height; `without_bough` if there is none.

### CollarFlutes

Twisted hollows running up the lower trunk.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `count` | whole number |  | Hollows around the trunk. |
| `twist` | number |  | Turn in radians per metre of height, shared between the hollows. |
| `depth` | number |  | Depth at the ground, as a share of the trunk's radius. |
| `top` | number |  | Height in metres at which they have faded out. |
| `fade` | number |  | Exponent of the fade: below 1 the hollows stay deep for longer. |

### Planks

Buttresses that are thin upright walls, as on many rainforest giants. All lengths are shares of the trunk's radius.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `height` | 2 numbers |  | Height at which a wall leaves the trunk, least and most. |
| `reach` | 2 numbers |  | How far a wall runs out from the trunk's face, least and most. |
| `thickness` | number |  | Thickness of a wall's crest. |

### Knees

Cones of wood that rise from the roots into the air: knees, breathing roots.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `count` | number | `20.0` | How many stand round a grown tree. Saplings have none. |
| `height` | 2 numbers | `[0.12, 0.7]` | Height, least and most, in metres. Most are low. |
| `width` | 2 numbers | `[0.35, 0.6]` | Width at the ground as a share of the height, least and most. |
| `knob` | number | `0.45` | Width of the round top as a share of the width at the ground. |
| `reach` | 2 numbers | `[0.3, 3.0]` | How far from the trunk they stand, least and most, in metres. |
| `rows` | whole number | `7` | Number of roots that they stand along. |
| `color` | 3 numbers |  | Colour, if it differs from the foot of the trunk. |

### CollarUpper

A second sculpted piece round the boughs above the base.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `below` | number |  | Takes in boughs from this far below the lowest one, in metres. |
| `above` | number |  | Takes in boughs up to this far above the lowest one, in metres. |
| `boughs` | whole number |  | The most boughs it takes in, counted from the lowest. |
| `blend` | 3 numbers | `[1.85, 0.11, 0.24]` | Width of the blend between bough and trunk: share of the bough's radius, least and most in metres. |
| `cell` | number | `0.028` | Size of the sculpting grid's cells in metres. |

### LeafShape

- `"oak_lobed"`
- `"birch_serrate"`
- `"willow_lanceolate"`
- `"pine_needle_fascicle"`
- `"spruce_needle_spray"`
- `"maple_palmate"`
- `"olive_narrow"`
- `"cypress_scale"`
- `"ivy_lobed"`
- `"rhododendron_oblong"`
- `"buxus_oval"`

### VeinStyle

- `"plain"`: Smooth skin with a little wax; hardly lets light through.
- `"along"`: Parallel lines from foot to tip; on a round leaf, spokes from the middle.
- `"across"`: Many fine parallel side veins from the midrib to the margin.
- `"net"`: A midrib with side veins and a net between them.

### ImpostorUse

- `"auto"`: For plants of 2.5 m and up.
- `"always"`
- `"never"`
