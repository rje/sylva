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
| `herb` | [HerbForm](#herbform) |  | Herbs with upright stems, each ending in a head, a spike or an ear. |
| `forb` | [ForbForm](#forbform) |  | Soft plants put together from named leaves and flowers. |
| `crown` | [CrownParams](#crownparams) |  | Shape of an `excurrent` tree's crown. |
| `cushion` | [CushionParams](#cushionparams) |  | Domes of moss shoots. |
| `funnel` | [FunnelParams](#funnelparams) |  | Funnel-shaped mushrooms. |
| `cane` | [CaneForm](#caneform) |  | A stand of jointed culms. |
| `tussock` | [TussockForm](#tussockform) |  | A fountain of long blades with plumes. |
| `fern` | [FernForm](#fernform) |  | Fronds divided two or three times, and how they stand. |
| `broadleaf` | [BroadleafForm](#broadleafform) |  | How a broadleaf tree differs from an oak. |
| `shrub` | [ShrubParams](#shrubparams) |  | A shrub: its stems, shoots, leaves and flowers. |
| `vine` | [VineForm](#vineform) |  | Climbers: stems, how they hold on, leaves and flowers. |
| `rosette` | [RosetteParams](#rosetteparams) |  | `foliage.leaf_length` and `leaf_width` are those of the longest leaf of a grown plant, `growth.height` is its height without flowers, and `growth.crown_radius` how far its offsets reach |
| `assembly` | [AssemblyForm](#assemblyform) |  | A plant put together from described parts. |
| `nodes` | NodeGraph |  | A plant or thing built by a graph of general operations. |
| `palm` | [PalmForm](#palmform) |  |  |
| `foliage` | [FoliageParams](#foliageparams) |  |  |
| `conifer` | [ConiferParams](#coniferparams) |  |  |
| `variant` | text |  |  |
| `static` | true or false |  | Never moves: exported without bones, wind and seasonal tint. |
| `wind` | [WindParams](#windparams) |  | Suggested motion for engines with a simple wind shader, passed on in the manifest. |
| `lod` | [LodParams](#lodparams) |  |  |
| `accent_color` | 3 numbers |  | Colour of what stands out, as the builder understands it: the plumes of a tussock, the spines and teeth of a rosette, the ripe ears of a herb, the open flowers of a climber. Builders whose tables name their own colours do not read it. |
| `accent_scan` | text |  | Name of a built-in scan for the accent material, laid out for the plant that uses it. |
| `accent_roughness` | number | `0.72` | Roughness of flowers, fruit, spines and mushroom flesh. |
| `variation` | number | `1.0` | How far individuals (seeds) stray from this recipe's proportions: 0 = clones, 1 = natural stand. |
| `individuals` | named tables of 2 numbers |  | Ranges that individuals are drawn from, by trait: growth and leaf sizes, or counts and sizes the plant's builder knows (`arm_count`, `cone_length`…). Lengths are in metres. These replace `variation` for the traits they name. |
| `authored_seed` | whole number |  | The seed whose plant is exactly this recipe, with no individual variation. Filled in on load with `default_seed`, and kept when tools later change `default_seed`. |
| `edits` | list of [EditOp](#editop) |  |  |

### GrowthSolver

- `"palubicki_self_org"`
- `"conifer_whorled"`
- `"excurrent"`: One leader, tiers of boughs, hanging twigs (spruce, fir, larch).
- `"decurrent"`: A short trunk dissolving into a spreading crown (oak, lime).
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
| `crown_base` | number |  | Fraction of trunk height before main crown limbs begin. |
| `trunk_radius` | number |  | Trunk base radius in meters (overridden/blended by Pipe Model). |
| `pipe_exponent` | number | `2.25` | Pipe model exponent (typically 2.1 - 2.4). |
| `root_flare` | number | `0.42` | Root buttress flare multiplier (0 = none, 0.55 = classic oak). |
| `flare_lobes` | whole number | `6` | Number of harmonic buttress flutes around the base. |
| `apical_dominance` | number | `0.56` | Apical dominance lambda for Extended Borchert-Honda (higher = taller leader). |
| `phototropism` | number | `0.35` | Upward light-seeking bias. |
| `gravitropism` | number | `0.12` | Gravity pull (+ = upward anti-gravity, - = downward weeping). |
| `gnarl` | number | `0.38` | Trunk/limb crookedness and organic gnarl. |
| `branch_angle_deg` | number | `44.0` | Lateral fork angle from parent in degrees. |
| `branch_angle_var_deg` | number | `14.0` | Variation around fork angle in degrees. |
| `epochs` | whole number | `10` | Number of self-organizing growth epochs. |
| `max_branches` | whole number | `420` | Target maximum branch count for growth budget. |
| `max_order` | whole number | `4` | Maximum branch hierarchy order. |
| `self_prune_light` | number | `0.22` | Light threshold below which interior buds abort (creates natural sky holes). |
| `trunk_lean` | 3 numbers |  | Slight lean vector (e.g., willow leaning over water). |
| `pendulous_whips` | number |  | Adds drooping whip shoots (weeping willow, pendulous silver birch). |
| `whip_length` | number | `3.6` | Average whip length in meters when `pendulous_whips > 0`. |
| `exposed_roots` | whole number | `5` | Exposed root tendrils flaring out at base. |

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

### HerbForm

Herbs with upright stems, each ending in a head, a spike or an ear.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `stems` | number | `5.0` | `stem_count`: flowering stems of a grown plant. |
| `shoots` | number | `0.0` | `shoot_count`: leafy shoots without flowers. Grasses have them only while they are leafy. |
| `shoot_length` | number | `0.15` | Length of a leafy shoot in metres. |
| `lean` | number | `0.25` | Lean of the outermost stems of a tuft in radians. |
| `bristles` | number | `0.0` | Stiff hairs per square centimetre of stem. |
| `seasons` | [[HerbStage](#herbstage); 4] | `["leafy", "bloom", "ripe", "dead"]` | Spring, summer, autumn and winter. |
| `winter_color` | 3 numbers |  | Leaves in winter, if they differ from the summer's. |
| `dry_color` | 3 numbers | `[0.36, 0.26, 0.12]` | Stems and flowers once dry. |
| `leaf` | [HerbLeaf](#herbleaf) |  | Leaves; their length and width are in `[foliage]`. |
| `head` | [HerbHead](#herbhead) |  | A head: a disc of tiny florets with rays around it and green bracts behind |
| `spike` | [HerbSpike](#herbspike) |  | A spike of flowers in whorls |
| `ear` | [HerbEar](#herbear) |  | An ear: spikelets in two ranks |

### ForbForm

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `seasons` | [[HerbStage](#herbstage); 4] | `["leafy", "bloom", "ripe", "dead"]` | Spring, summer, autumn and winter. |
| `dry_color` | 3 numbers | `[0.36, 0.26, 0.12]` | Colour of dry leaves and stems, and how dry they are when the fruit is ripe. |
| `ripe_dry` | number | `0.4` | After `dry_color`. |
| `foot` | number | `0.05` | `foot_radius`: radius of the ground that the shoots and stems stand on. |
| `lee` | number | `0.0` | How far all stems and shoots lean the same way, 0 to 1. |
| `runners` | 2 numbers | `[0.0, 0.001]` | Creeping stems on the ground: how many, and their radius. |
| `veins` | 3 numbers | `[5.2, 1.0, 1.0]` | Side veins drawn on the leaves: pairs, how much they lean forward, and their strength. |
| `leaf` | named tables of [ForbLeaf](#forbleaf) |  | A leaf |
| `bloom` | named tables of [ForbBloom](#forbbloom) |  | A flower, bud or fruit, with its foot at the origin. |
| `tuft` | list of [ForbTuft](#forbtuft) |  | Shoots whose leaves all come from the ground. |
| `stem` | list of [ForbStem](#forbstem) |  | Stems of one kind. |

### CrownParams

The crown of an `excurrent` tree. Rings and limbs per ring, the bluntness of the top and the lift of the limbs' ends are in `conifer`. A `tiered` crown uses none of the other fields.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `habit` | [CrownHabit](#crownhabit) | `"tiered"` |  |
| `rise` | 2 numbers | `[10.0, 50.0]` | Angle above level at which the lowest and the highest limbs of a full-grown tree leave the trunk, in degrees. |
| `widest` | number | `0.35` | Where the crown is widest, as a share of its own height. |
| `bare_when_young` | number | `0.05` | Share of a young tree's trunk that has no limbs; `conifer.bare_lower_fraction` is that of a full-grown one. |
| `cushion` | number | `0.30` | Radius of a cushion of foliage in an `open` crown, as a share of the length of the limb that carries it. |
| `needles` | [NeedleForm](#needleform) |  | Needles and scale leaves of conifer twigs |

### CushionParams

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `domes` | whole number | `4` | The most domes that a grown cushion has merged from. |
| `spacing` | number | `0.0044` | Distance between neighbouring shoots in metres. |
| `leaves` | whole number | `26` | Leaves on the part of a shoot that shows. |
| `splay` | number | `0.95` | How far the lowest leaves lean away from the shoot, in radians. |
| `curl` | number | `0.7` | How far a leaf bends outward over its length, in radians. |
| `channel` | number | `1.4` | How steeply the leaf margins are raised: 0 is a flat leaf, 1 a right-angled channel, more is nearly a tube. |
| `tip_color` | 3 numbers | `[0.52, 0.61, 0.32]` | Colour of the leaf points; the rest of the leaf has the season's. |
| `capsules` | number | `0.0` | Spore capsules on a grown cushion; `individuals` may give a range. |
| `stalk_length` | number | `0.013` | Length of a capsule's stalk in metres. |
| `capsule_length` | number | `0.00175` | Length of a capsule in metres. |

### FunnelParams

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `count` | [whole number; 2] | `[4, 8]` | Fewest and most mushrooms in a group. |
| `cap_diameter` | number | `0.055` | Width of a grown cap in metres; `individuals` may give a range. |
| `stem_diameter` | number | `0.012` | Thickness of a grown stem in metres; `individuals` may give a range. |
| `hollow` | number | `1.0` | Depth of the hollow in a grown cap: 0 is flat, 1 a funnel. |
| `wave` | number | `1.0` | How strongly the rim of a grown cap is waved and lobed: 0 is a plain circle. |
| `ridge_spacing` | number | `0.0013` | Distance between neighbouring ridges in metres. A ridge forks where the cap widens beyond that. |
| `ridge_height` | number | `0.0010` | Height of the ridges in metres. |
| `ridge_run` | number | `0.45` | How far the ridges run down the stem, as a share of its length. |
| `ridge_color` | 3 numbers | `[0.86, 0.52, 0.14]` | Colour of the ridges. |
| `foot_color` | 3 numbers | `[0.72, 0.58, 0.28]` | Colour of the stem's foot. |

### CaneForm

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `culms` | whole number | `16` | Culms of a grown stand. |
| `internode` | number | `0.38` | Length of the longest internode of a grown culm, in metres. |
| `branches` | whole number | `2` | Branches at a joint; the first is the strongest. |
| `branch_length` | number | `1.5` | Length of the longest leafy branches, in metres. |
| `nod` | number | `1.1` | How far the top of a culm bends over, in radians. |
| `groove` | number | `0.13` | Depth of the hollow that runs up a culm above each branched joint, as a share of its radius. |
| `bloom` | number | `0.75` | Strength of the white ring under the joints of young culms, 0 to 1. |
| `color` | 3 numbers | `[0.075, 0.150, 0.040]` | Colour of grown culms, and of this year's. |
| `fresh_color` | 3 numbers | `[0.047, 0.130, 0.046]` | After `color`. |
| `aged` | number | `0.25` | Share of the culms that are old and have changed colour. |
| `aged_color` | 3 numbers | `[0.34, 0.27, 0.075]` | Colour of old culms. |
| `sheaths` | whole number | `4` | Joints from the ground up that may still wear their dry sheath. |
| `sheath_color` | 3 numbers | `[0.44, 0.34, 0.19]` | Colour of dry sheaths, and of the ground under the blotches of fresh ones. |
| `blotches` | number | `0.7` | How much of the sheaths of new shoots is covered by dark blotches, 0 to 1. |

### TussockForm

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `shoots` | whole number | `420` | Leafy shoots of a grown clump, with nine blades each. |
| `base` | number | `0.3` | Radius of the ground that the shoots stand on, as a share of `growth.crown_radius`. |
| `weep` | number | `1.0` | How far the blades bend over: 1 weeps to the ground, 0.5 stands up. |
| `dead` | number | `0.15` | Share of the shoots that are dry and hang round the foot. |
| `canes` | whole number | `26` | Canes with plumes on a grown clump. |
| `plume_length` | number | `0.65` | Length of a plume in metres. |
| `plume_open` | number | `0.46` | How far the plume's branches stand off its axis when fully open, in radians. |
| `nod` | number | `0.25` | How far a cane and its plume lean over at the top, in radians. |

### FernForm

Lengths are in metres, angles in radians. A frond is a bare stalk and a blade; the blade's side branches are its pinnae, and theirs are the pinnules.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `stand` | [FernStand](#fernstand) | `"colony"` |  |
| `fronds` | number | `16.0` | Living fronds of a grown plant. |
| `skirt` | number | `0.0` | Dead fronds that hang around the trunk. |
| `croziers` | number | `0.5` | Fronds still rolled up: a crown's number in spring, a colony's share of its fronds in spring. |
| `rise` | number | `1.42` | How steeply a frond leaves its foot. |
| `nod` | number | `0.9` | How far it bends back where the blade begins. |
| `droop` | number | `0.5` | How far it arches over between foot and tip. |
| `stalk` | number | `0.4` | Bare stalk, as a share of the frond. |
| `stalk_radius` | number | `0.0028` | Radius of the stalk near its foot. |
| `stalk_color` | 3 numbers | `[0.16, 0.20, 0.05]` | After `stalk_radius`. |
| `rachis_color` | 3 numbers | `[0.16, 0.20, 0.05]` | Midribs of the blade. |
| `hair_color` | 3 numbers | `[0.30, 0.17, 0.06]` | Hairs on young fronds and on the feet of old ones. |
| `pinna` | number | `0.5` | Longest pinna, as a share of the blade. |
| `widest` | number | `0.0` | Where along the blade the pinnae are longest, 0 to 1. |
| `foot` | number | `1.0` | Length of the lowest pinnae, as a share of the longest. |
| `tip` | number | `1.05` | How long the blade stays wide on its way to the tip: 1 tapers evenly, more is blunter. |
| `lowest` | number | `0.2` | How much the lowest pinnae outgrow the others. |
| `spacing` | number | `0.25` | Distance between pinnae, as a share of their length. |
| `lean` | number | `0.45` | How far pinnae and pinnules lean toward the tip. |
| `pinna_tip` | number | `1.5` | The same as `tip`, for a pinna. |
| `pinnule` | 2 numbers | `[0.14, 0.25]` | Pinnule length as a share of its pinna: on short pinnae, and on the longest. |
| `divided_from` | number | `0.042` | Pinnules longer than this carry leaflets of their own; shorter ones are lobed. |
| `leaflet` | 2 numbers | `[0.024, 0.0055]` | Length and width of the largest leaflet without lobes. Lobes are as wide. |

### BroadleafForm

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `crown` | [CrownForm](#crownform) |  | Lengths are shares of the tree's height or of its crown's radius. |
| `twig` | [TwigForm](#twigform) |  | Slender or hanging twigs with leaves all along them; if absent, crooked ones with leaves bunched at their ends. |
| `leaf` | [LeafForm](#leafform) |  | The leaves of `twig`. |
| `fruit` | list of [FruitForm](#fruitform) |  | Flowers and fruit of `twig`. |

### ShrubParams

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `habit` | [ShrubHabit](#shrubhabit) | `"mound"` |  |
| `canes` | [ShrubCanes](#shrubcanes) |  | Canes from one root |
| `cone` | number | `0.0` | 0: the mound is a dome; 1: a cone. |
| `stems` | number | `5.0` | Stems that rise from the ground, for each plant. |
| `base` | number | `0.10` | Radius of the patch of ground they rise from, in metres. |
| `fork` | number | `0.60` | Distance from a fork to the shoots it feeds, relative to how far those spread: small for narrow, late forks. |
| `shreds` | number | `0.0` | How far old bark hangs off in strips, 0 to 1. |
| `clipped` | [ClippedRow](#clippedrow) |  | Clipped to a box instead of growing into a mound. |
| `heaps` | whole number | `22` | Heaps of foliage that make up a mound. |
| `apart` | number | `0.3` | 0: they merge into one mass; 1: they stand apart with gaps between them. |
| `uneven` | number | `0.6` | How unevenly far they reach, 0 to 1. |
| `tall` | number | `1.0` | Height of a heap over its width. |
| `spacing` | number | `0.10` | Distance between neighbouring shoots on the crown's surface, in metres. |
| `upright` | number | `0.45` | How far shoots turn from the crown's surface to the sky, 0 to 1. |
| `inside` | number | `0.2` | Share of the shoots that stand inside the crown. |
| `shoot_radius` | number | `0.0025` | Radius of a shoot at its foot, in metres. |
| `side_shoots` | whole number | `5` | Side shoots of one twig. |
| `internode` | number | `0.012` | Distance between neighbouring leaf pairs or tufts, in metres. |
| `leaves` | [LeafOrder](#leaforder) | `"opposite"` | After `internode`. |
| `leaf` | [LeafForm](#leafform) |  |  |
| `fresh_color` | 3 numbers | `[0.24, 0.32, 0.08]` | Colour of the newest leaves. |
| `flush` | 4 numbers | `[0.8, 0.3, 0.0, 0.0]` | How much new growth shows in spring, summer, autumn and winter, 0 to 1. |
| `winter_droop` | number | `0.0` | How far the leaves of a rosette hang in winter, in radians. |
| `flowers` | [ShrubFlowers](#shrubflowers) |  |  |
| `spray` | [ShrubSpray](#shrubspray) |  | Leaves along a shoot |
| `compound` | [CompoundLeaf](#compoundleaf) |  | A leaf made of leaflets |
| `ribbed` | [RibbedBlade](#ribbedblade) |  | A blade built from the strips between its side veins: it can have holes beside the midrib, be cut from the edge, or carry coloured veins and blotches |
| `aged_color` | 3 numbers |  | Colour that the oldest leaves of a shoot turn to, some more than others. |
| `leafy` | 4 numbers | `[1.0; 4]` | Share of the leaves that are on the plant in spring, summer, autumn and winter. |
| `old_wood` | number | `5.0` | Wood this many times as thick as a shoot has the colour of old bark. |
| `bears` | list of [ShrubBears](#shrubbears) |  | Flowers or fruits that a shrub bears in some seasons |

### VineForm

What sets one vine apart from another. Leaf and flower sizes in metres can also be drawn per plant: `individuals` takes `petiole_length`, `whole_leaf_length`, `chain_length`, `flower_length`, `pod_length` and `fruit_diameter`.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `support` | true or false | `true` | Adds a plain wall, as a part of its own, for the vine to hang on. Off for games that bring their own. |
| `habit` | [VineHabit](#vinehabit) | `"cling"` | After `support`. |
| `stems` | whole number | `6` | Stems that rise from the ground. |
| `cover` | number | `1.0` | How thickly leaves cover the plant; 1 hides nearly all of the wall behind a creeper. |
| `lobing` | number | `0.5` | Depth of the bays between the lobes of an undivided leaf, 0 to 1. |
| `pale_veins` | number | `0.2` | How much of a pale colour the veins of an undivided leaf have, 0 to 1. |
| `petiole` | number | `0.04` | Length of the stalk of an undivided leaf, in metres. |
| `rootlets` | number | `0.0` | Fur of clinging rootlets on old stems, 0 to 1. |
| `bushy_shoots` | whole number | `0` | Stiff shoots with unlobed leaves and round flower heads that a grown creeper bears at its top. |
| `berry` | number | `0.0075` | Diameter of the berries on those shoots, in metres. |
| `leaflets` | [whole number; 2] | `[9, 13]` | Fewest and most leaflets of a divided leaf; always an odd number. |
| `whole_leaf` | number | `0.26` | Length of a divided leaf with its stalk, in metres. `foliage.leaf_length` is that of a leaflet. |
| `twist` | number | `1.6` | Turns per metre of twining stems, counter-clockwise seen from above; below 0 clockwise. |
| `chains` | number | `0.0` | Hanging flower chains per metre of branch. |
| `summer_chains` | number | `0.0` | Share of the chains that open once more in summer. |
| `chain` | number | `0.24` | Length of a flower chain, of a flower and of a pod, in metres. |
| `flower` | number | `0.0235` | After `chain`. |
| `pod` | number | `0.125` | After `chain`. |
| `bud_color` | 3 numbers | `[0.24, 0.05, 0.36]` | Colour of closed flower buds. Open flowers have `accent_color`, paler above and deeper below. |

### RosetteParams

`foliage.leaf_length` and `leaf_width` are those of the longest leaf of a grown plant, `growth.height` is its height without flowers, and `growth.crown_radius` how far its offsets reach. Pairs hold a value for the youngest leaf, in the middle, and one for the oldest, at the rim. Angles are in degrees.  `[individuals]` may name `leaf_count`, `offset_count`, `tooth_length`, `tooth_spacing`, `end_spine_length`, `flower_stalk_length`, `flowers_per_stalk` and `flower_length`.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `leaves` | number | `40.0` | Leaves of a grown plant. |
| `matures` | number | `2.0` | How early a leaf is full-grown: 1 = evenly toward the rim, higher = sooner. |
| `rise` | 2 numbers | `[85.0, 5.0]` | Angle above the horizon at which a leaf leaves the stem. |
| `upright` | number | `1.0` | Below 1 more leaves lie low, above 1 more stand upright. |
| `curl` | 2 numbers | `[0.0, 0.0]` | How far a leaf curves upward over its length; negative sags. |
| `hollow` | 2 numbers | `[90.0, 40.0]` | How far the cross-section of a leaf closes: 0 = flat, 180 = half a pipe. |
| `size` | 3 numbers | `[0.6, 1.0, 0.9]` | Length of the youngest, a full-grown and the oldest leaf, as shares of the longest. |
| `bud_width` | number | `1.0` | Width of the youngest leaves in relation to their length, against 1 at the rim. |
| `outline` | list of 2 numbers | `[[0.0, 0.7], [0.5, 1.0], [0.9, 0.35], [1.0, 0.03]]` | Width along a leaf: place from foot to tip, share of its full width. |
| `thickness` | list of 2 numbers | `[[0.0, 0.4], [0.5, 0.2], [1.0, 0.04]]` | Thickness along a leaf: place from foot to tip, share of its full width. |
| `edge` | number | `0.8` | How sharp the margins are: 0.5 = round, 1 = an edge. |
| `keel` | number | `0.3` | How far the lower side is drawn out into a keel toward the tip, 0 to 1. |
| `uneven` | number | `0.5` | How much leaves differ from a perfect spiral, 0 to 1. |
| `bud_color` | 3 numbers | `[0.25, 0.40, 0.30]` | Colour of the youngest leaves. |
| `old_color` | 3 numbers | `[0.22, 0.30, 0.20]` | Colour of the oldest living leaves. |
| `edge_color` | 3 numbers | `[0.30, 0.36, 0.30]` | Colour of the margins, and how strongly it shows, 0 to 1. Sun and cold of autumn and winter bring it out. |
| `blush` | number | `0.3` | After `edge_color`. |
| `tip_color` | 3 numbers | `[0.20, 0.12, 0.08]` | Colour of the last bit of a leaf, and where that begins. |
| `tip_from` | number | `0.98` | After `tip_color`. |
| `foot` | number | `1.0` | Brightness of a leaf's foot. |
| `bloom` | number | `0.5` | Powdery wax: how much its rubbed and thick patches show, 0 to 1. |
| `fibres` | number | `0.0` | Fibres along the leaf and pale bands across it, 0 to 1. |
| `prints` | list of 2 numbers |  | Outlines of neighbours pressed into a leaf in the bud: how much further out the neighbour stood, as a share of the leaf's length, and how far beside it, in half widths. |
| `dry` | whole number | `0` | Dry leaves left below the living ones. |
| `teeth` | [ToothParams](#toothparams) |  | Hooked teeth along the margins, in `accent_color`. |
| `end_spine` | number | `0.0` | Length in metres of the spine that ends a leaf, in `accent_color`; 0 = none. |
| `seedling` | [SeedlingParams](#seedlingparams) |  | What sets the smallest plant apart from a grown one; ages between are in between. |
| `offsets` | [OffsetParams](#offsetparams) |  | Small rosettes round a grown plant. |
| `flowers` | [FlowerStalkParams](#flowerstalkparams) |  | Stalks bent over at the top, with hanging bells in `accent_color`. |

### AssemblyForm

The first part is the plant itself. It stands at the origin and grows straight up.  Lengths are in metres, angles in degrees. A part grows from its foot along its own axis, and its upper side is the one that faces the axis of the part it grows on. `[individuals]` may name `<part>_length`, `<part>_width` and `<part>_count`.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `veins` | [VeinStyle](#veinstyle) |  | Pattern of the leaves' texture. |
| `seedling` | number |  | Size of the smallest plant against a grown one; ages between are in between. |
| `part` | list of [PartForm](#partform) |  |  |

### PalmForm

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `blade` | [PalmBlade](#palmblade) | `"feather"` |  |
| `leaves` | number | `30.0` | Green leaves in a grown crown: `green_fronds`. |
| `petiole_length` | number | `0.8` | Bare stalk of a leaf in metres: `petiole_length`. |
| `blade_length` | number | `3.2` | Leaf without its stalk in metres: `blade_length`. |
| `blade_width` | number | `1.1` | Width of a fan in metres: `blade_width`. |
| `leaflet_pairs` | number | `80.0` | Pairs of leaflets along a feather: `leaflet_pairs`. |
| `leaflet_fold` | number | `0.2` | How far leaflets are folded along their midrib: above 0 like a V, below 0 like a roof. |
| `droop` | number | `0.4` | How far leaflets, or the ends of a fan's segments, hang: 0 = stiff, 1 = limp. |
| `bristly` | number | `0.0` | 0 = leaflets evenly spaced in one plane, 1 = in groups that point different ways. |
| `thorns` | number | `0.0` | Longest spine in metres: the lowest leaflets of a feather, or teeth along the stalk of a fan. 0 = none. |
| `threads` | number | `0.0` | White threads that hang from the splits of a fan; old plants keep few. |
| `rise_deg` | 2 numbers | `[80.0, -30.0]` | Angle above the horizon at which the youngest and the oldest green leaves leave the trunk, in degrees. |
| `sag` | number | `1.0` | How far a level leaf bends down under its own weight, in radians. |
| `stalk_width` | 2 numbers | `[0.14, 0.045]` | Width of a leaf's stalk in metres, where it clasps the trunk and halfway to the blade. |
| `stalk_color` | [3 numbers; 2] | `[[0.20, 0.17, 0.06], [0.19, 0.21, 0.06]]` | Colour of the stalk, at its foot and further on. |
| `crown_depth` | number | `0.6` | Height of trunk that carries the green leaves, in metres. |
| `dead_leaves` | number | `2.0` | Dry leaves that still hang. |
| `skirt_length` | number | `0.3` | Height of trunk that the dry leaves hang from, in metres: `skirt_length`. |
| `boot_share` | number | `0.0` | Share of the trunk, from the crown down, that still wears the stubs of old leaves: `boot_share`. |
| `boot_size` | 2 numbers | `[0.15, 0.15]` | Width and length of a stub in metres. |
| `boot_split` | true or false | `false` | Whether stubs split in two as the trunk thickens. |
| `fibre` | number | `0.0` | Pieces of brown fibre around the leaf bases. |
| `ring_spacing` | number | `0.07` | Distance between leaf scars on the bare trunk, in metres. |
| `taper` | number | `0.8` | Thickness of the trunk under the crown, as a share of that lower down. |
| `foot` | number | `1.3` | Thickness of the trunk at the ground, as a multiple of that above the swelling. |
| `foot_height` | number | `0.4` | Height of that swelling in metres. |
| `fruit` | [PalmFruit](#palmfruit) |  | The branched clusters that bear flowers and then fruit. |

### FoliageParams

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `leaf_shape` | [LeafShape](#leafshape) | `"oak_lobed"` |  |
| `scan` | text |  | Scanned leaves from `sylva-mesh/surfaces` to use in place of the drawn `leaf_shape`. |
| `deciduous` | true or false | `false` | Whether this species sheds leaves in winter (false for evergreen conifers). |
| `prototype_count` | whole number | `0` | Number of unique Synthetic Silviculture twig/spray prototypes (16..24 recommended). |
| `leaves_per_prototype` | whole number | `0` | Leaves or needle clusters per twig prototype; for `excurrent` trees, needles per metre of shoot. |
| `leaf_length` | number | `0.08` | Individual leaf/needle length in meters. |
| `leaf_width` | number | `0.04` | Individual leaf width in meters. |
| `twig_length` | number | `0.30` | Prototype twig overall length in meters. |
| `twig_color` | 3 numbers |  | Bark of the youngest wood; the upper bark colour if absent. |
| `canopy_density` | number | `1.0` | Instance density multiplier across terminal sockets. |
| `summer_color` | 3 numbers | `[0.22, 0.36, 0.14]` | Base summer foliage RGB. |
| `spring_color` | 3 numbers | `[0.28, 0.44, 0.16]` | Spring fresh-shoot RGB. |
| `autumn_color` | 3 numbers | `[0.42, 0.24, 0.08]` | Autumn senescence RGB. |
| `sss_color` | 3 numbers | `[0.36, 0.52, 0.18]` | Backlit subsurface scattering tint RGB. |
| `roughness` | number | `0.52` | After `sss_color`. |
| `cone_chance` | number | `0.0` | Optional cone count ratio on conifer shoots (0 = none). |

### ConiferParams

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `whorl_tiers` | whole number |  | Number of vertical whorl tiers along the live crown. |
| `branches_per_whorl` | whole number |  | Branches per whorl (base count, jittered ±1). |
| `crown_shape` | number |  | Envelope shape exponent: 1.0 = cone (spruce), 0.35 = flat-topped umbrella (scots pine). |
| `droop_deg` | number |  | Downward droop angle of mid/lower whorls (degrees). |
| `tip_upturn` | number |  | Phototropic upward curl at limb tips. |
| `bare_lower_fraction` | number |  | Fraction of lower trunk with bare dead-branch stubs. |
| `dead_stub_count` | whole number |  | Number of short deadwood stub branches along bare lower bole. |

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

### HerbStage

What the plant is doing in a season.

- `"leafy"`: Leaves, no flowers.
- `"bud"`: Flowers still closed.
- `"bloom"`
- `"ripe"`: Spent or ripe; the flowers have lost their colour and the stems are drying.
- `"dead"`: Standing dead.
- `"cut"`: Mown down to stubs.

### HerbLeaf

Leaves; their length and width are in `[foliage]`.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `kind` | [HerbLeafKind](#herbleafkind) | `"broad"` |  |
| `count` | number | `14.0` | `leaf_count`: leaves on a stem, or on a leafy shoot if `narrow`. Grasses have one at each of four joints. |
| `stalk` | number | `0.04` | `petiole_length`: stalk of the largest leaf in metres. |
| `heart` | number | `0.3` | Shape of the base of a broad leaf, from tapered (0) to heart-shaped (1). |
| `teeth` | whole number | `14` | Teeth along each side of a broad leaf. |

### HerbHead

A head: a disc of tiny florets with rays around it and green bracts behind. The rays take `accent_color`.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `diameter` | number | `0.05` | `head_diameter`: from ray tip to ray tip in metres. |
| `ray_length` | number | `0.017` | `ray_length` in metres. |
| `rays` | number | `22.0` | `ray_count`. |
| `florets` | whole number | `300` | After `rays`. |
| `bract_length` | number | `0.008` | `bract_length` in metres. |
| `bracts` | whole number | `30` | After `bract_length`. |
| `disc_color` | 3 numbers | `[0.70, 0.40, 0.02]` | Open florets. |
| `eye_color` | 3 numbers | `[0.42, 0.36, 0.03]` | Florets that are still closed, in the middle. |
| `anther_color` | 3 numbers | `[0.62, 0.33, 0.02]` | The dark or yellow column that stands in an open floret. |
| `tilt` | 3 numbers | `[0.1, 0.35, 0.3]` | Angle in radians between the stem and the way the head faces: in bud, in bloom and when ripe. |

### HerbSpike

A spike of flowers in whorls. The open flowers take `accent_color`.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `length` | number | `0.05` | `spike_length` in metres. |
| `spacing` | number | `0.008` | Distance between two whorls in metres. |
| `gap` | number | `0.016` | Bare stem between the lowest whorl and the next in metres. |
| `flowers` | number | `10.0` | Flowers in a full whorl. |
| `calyx_length` | number | `0.006` | Length of the tube each flower sits in, in metres. |
| `calyx_color` | 3 numbers | `[0.10, 0.062, 0.25]` | After `calyx_length`. |
| `open` | number | `0.25` | Share of the flowers open at one time. |

### HerbEar

An ear: spikelets in two ranks. It takes `accent_color` when ripe.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `length` | number | `0.08` | `spike_length`: without the awns, in metres. |
| `spikelets` | whole number | `18` | After `length`. |
| `florets` | number | `4.0` | `florets_per_spikelet`. |
| `scale` | 2 numbers | `[0.011, 0.0044]` | Length and width of a spikelet's scale in metres. |
| `awn` | number | `0.04` | `awn_length` in metres; 0 for none. |
| `nod` | number | `1.6` | How far a ripe ear may nod, in radians. |

### ForbLeaf

A leaf. Shapes are shares of the blade's length and of its half width.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `size` | 2 numbers | `[1.0, 1.0]` | Length and width relative to `foliage.leaf_length` and `foliage.leaf_width`. |
| `outline` | list of 3 numbers | `see the source` | The edge from foot to tip: [along the midrib, along the edge, half width]. The edge may start behind the stalk. |
| `teeth` | [LeafTeeth](#leafteeth) |  | Teeth or lobes. A negative `lean` points them back to the foot. |
| `leaflets` | list of 3 numbers |  | Leaflets: [place on the common stalk, angle from it, size as a share of the leaf]. None for a single blade. |
| `again` | list of 3 numbers |  | Divides every leaflet once more in the same way: [place on its stalk, angle, size as a share of the leaflet]. |
| `stalk` | number | `0.0` | `petiole_length`: the stalk below the blade, and its radius. |
| `stalk_radius` | number | `0.001` | After `stalk`. |
| `stalk_color` | 3 numbers |  | After `stalk`. |
| `stalk_bend` | number | `0.0` | How far the stalk, and then the blade, turn down along their length, and how late along it. |
| `bend` | number | `40.0` | After `stalk_bend`. |
| `late` | number | `1.0` | After `stalk_bend`. |
| `hinge` | number | `0.0` | How far the blade turns down where it meets the stalk. |
| `fold` | number | `12.0` | How far the halves rise from the midrib, and how far they curl up (or, if negative, down) toward the edge. |
| `cup` | number | `0.0` | After `fold`. |
| `wave` | 2 numbers | `[0.0, 0.0]` | Ripples along the edge: how many, and their height as a share of the half width. |
| `pucker` | 3 numbers | `[0.0, 0.5, 0.0]` | Pads between the side veins: pairs of veins, how far they lean forward, and height as a share of the half width. |
| `strands` | 2 numbers | `[0.0, 0.0]` | Strong veins that run from foot to tip: how many on each half, and their depth as a share of the half width. |
| `twist` | number | `10.0` | Turn about the midrib by the tip, to either side. |
| `dry_tips` | number | `0.3` | Share of the leaves whose tips have dried. 0 for fleshy ones. |
| `torn` | whole number | `0` | Tears from the edge to near the midrib. |
| `rolled` | true or false | `false` | Rolled up into a wire as thick as the leaf is wide. |
| `color` | 3 numbers |  | After `rolled`. |
| `rib_color` | 3 numbers | `[0.35, 0.42, 0.22]` | Colour of the midrib, and its strength along the leaf's foot and tip. |
| `rib` | 2 numbers | `[0.4, 0.1]` | After `rib_color`. |
| `mark` | 3 numbers | `[0.0; 3]` | A pale mark across the blade: place along it, width, and strength. It bends to a V. |
| `grid` | 2 whole numbers | `[12, 3]` | Points along the blade, and across each half. |

### ForbBloom

A flower, bud or fruit, with its foot at the origin.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `petals` | list of [ForbPetals](#forbpetals) |  | Petals, sepals, rays or bracts of one kind |
| `solid` | list of [ForbSolid](#forbsolid) |  | A round body: a cup, a pod, a fruit or a spike. |
| `florets` | list of [ForbFlorets](#forbflorets) |  | Many slender parts on a dome: florets, stamens, bristles or hairs. |
| `bell` | list of [ForbBell](#forbbell) |  | A hollow tube with an open, lobed mouth. |

### ForbTuft

Shoots whose leaves all come from the ground.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `leaf` | text |  | Name in `[forb.leaf]`. |
| `count` | number | `1.0` | `shoot_count` for the first kind. |
| `stages` | list of [HerbStage](#herbstage) |  | The stages in which they are there, such as `["leafy"]` for a bulb that flowers without leaves. Empty: all. |
| `leaves` | number | `8.0` | `leaves_per_shoot` for the first kind. |
| `order` | [ForbOrder](#forborder) | `"spiral"` | After `leaves`. |
| `rise` | 2 numbers | `[15.0, 60.0]` | Angle above the horizon of the outermost and the innermost leaf. |
| `scale` | 2 numbers | `[1.0, 0.6]` | Relative size of the outermost and the innermost leaf. |
| `radius` | number | `0.004` | Distance of the outermost leaves from the middle of the shoot. |
| `ring` | 2 numbers | `[0.0, 1.0]` | Ring of the ground that the shoots stand in, as shares of `foot`. |
| `lean` | 2 numbers | `[0.0, 0.0]` | Lean of shoots in the middle and at the rim. |
| `dry` | number | `0.0` | Dead already, 0 to 1. |
| `variants` | whole number | `5` | After `dry`. |

### ForbStem

Stems of one kind.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `count` | number | `5.0` | `stem_count` for the first kind. |
| `stages` | list of [HerbStage](#herbstage) |  | The stages in which they stand. Empty: all but `leafy`, and that too with `always`. |
| `height` | 2 numbers | `[0.75, 1.0]` | Height as a share of `growth.height`: least and most. |
| `radius` | 2 numbers | `[1.0, 0.5]` | Radius of the foot relative to `growth.trunk_radius`, and of the tip relative to the foot. |
| `color` | 3 numbers |  | After `radius`. |
| `tip_color` | 3 numbers |  | Colour of the part that bows over, toward its tip. |
| `file` | number | `0.0` | They stand in single file along a line that winds inward through this angle, the first of `height` at its outer end and the second in the middle. 0 for a scattered stand. |
| `old_color` | 3 numbers |  | Colours at the two ends of the file: the oldest, in the middle, and the youngest. |
| `young_color` | 3 numbers |  | After `old_color`. |
| `ring` | 2 numbers | `[0.0, 1.0]` | Ring of the ground that they stand in, as shares of `foot`. |
| `lean` | 2 numbers | `[2.0, 12.0]` | Lean of those in the middle and at the rim. |
| `bow` | number | `10.0` | How far a stem bows over, and the part of it that does so. |
| `bow_span` | 2 numbers | `[0.0, 1.0]` | After `bow`. |
| `crooked` | number | `0.02` | How far they stray sideways, as a share of the height. |
| `joint` | number | `0.0` | Swelling at the leaf joints as a share of the radius, and its colour. |
| `joint_color` | 3 numbers |  | After `joint`. |
| `leaves` | list of [ForbLeaves](#forbleaves) |  | Leaves on a stem |
| `branches` | [ForbBranches](#forbbranches) |  | Side branches of a stem |
| `head` | list of [ForbHead](#forbhead) |  | Flowers on a stem |
| `always` | true or false | `false` | They stay when the plant has no flowers. |
| `variants` | whole number | `5` | How many different ones are built. |

### CrownHabit

- `"tiered"`: Rings of boughs that rise near the top and sag with age, twigs hanging from them (spruce, fir).
- `"open"`: Rings of limbs when young; later a few crooked limbs, each holding up cushions of foliage (pine, cedar).
- `"columnar"`: Thin limbs that run up beside the trunk, covered in upright tufts (columnar cypress, juniper).

### NeedleForm

Needles and scale leaves of conifer twigs. The defaults are those of a spruce, a pine or a cypress, as the leaf shape says.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `flat` | number | `0.0` | 0 = all round the shoot, 1 = combed into two flat ranks; for scale leaves, shoots that fork in one plane. |
| `opposite` | true or false | `false` | Needles and side shoots stand in opposite pairs, each pair a quarter turn from the last unless they are combed flat. |
| `under` | 3 numbers |  | Colour of the underside of needles whose two sides differ. |
| `bundle` | whole number | `0` | Needles that spring from one point; 0 = one, or two on a pine. |
| `gap` | number | `0.01` | Distance between those points along the shoot (m); not used by pines. |
| `spur` | number | `0.0` | Length of the spurs that carry them (m); 0 = they ring the shoot itself. |
| `cone` | [ConeForm](#coneform) | `"hanging"` | After `spur`. |
| `cones_from` | number | `0.62` | Height in the crown from which cones grow, as a share. |

### FernStand

- `"colony"`: Fronds rise one by one from stems that creep under the ground, `growth.trunk_radius` thick (bracken).
- `"crown"`: Fronds spread from the top of a trunk, which a young plant does not have yet (tree ferns).

### CrownForm

Lengths are shares of the tree's height or of its crown's radius.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `fork` | number | `0.62` | Height at which the trunk first forks, as a share of `growth.crown_base`. |
| `trunks` | [whole number; 2] | `[1, 1]` | Fewest and most trunks that rise from one foot, spreading apart; `limbs` counts those of all of them. |
| `part` | number | `0.02` | Height at which they part, as a share of the plant's; 0 = in the ground, so that each has a foot of its own. |
| `leader` | number | `0.0` | Share of the height up to which one leading stem runs through the crown; 0 = the trunk dissolves into limbs. |
| `taper` | number | `0.0` | How much thinner than the area rule the stem gets on its way to the top. |
| `limbs` | [whole number; 2] | `[5, 7]` | Fewest and most main limbs. |
| `limb_gap` | [whole number; 2] | `[1, 2]` | Fewest and most steps of the stem between two limbs, where it has no `leader`. |
| `limb_rise` | 2 numbers | `[0.30, 1.1]` | Slope of the lowest limb where it leaves the stem, and how much steeper the topmost is. |
| `limb_reach` | 2 numbers | `[0.42, 0.60]` | Least and most length of the lowest limb. |
| `limb_taper` | number | `0.35` | How much shorter than that the topmost limb is. |
| `limb_lift` | number | `0.05` | Lift at every step: more of it keeps limbs steep for longer. |
| `limb_hold` | number | `0.20` | A limb that points lower than this rises again. |
| `arch` | number | `0.0` | How far limbs and branches bend over toward the rim of the crown. |
| `level` | number | `0.0` | How level outer branches and twigs lie: 0 = as they grow, 1 = flat. |
| `belt` | number | `0.36` | Height of the widest part of the crown, as a share of its depth. |
| `dome` | number | `0.42` | Roundness: below 0.5 the crown is a full dome, above it a cone or spindle. |
| `billows` | whole number | `26` | The crown is heaped up from this many billows of foliage. |
| `billow_size` | 2 numbers | `[0.17, 0.36]` | Least and most radius of a billow. |
| `billow_flat` | number | `1.0` | Height of a billow against its width: well below 1 the foliage lies in tiers. |
| `gaps` | number | `0.0` | Share of the billows that are missing and leave sky between the others. |
| `inner` | number | `0.16` | Foliage inside the crown, against that in its billows. |
| `skirt` | 2 numbers | `[1.6, 1.05]` | Lowest leafy wood in units of `growth.crown_base`: beside the stem, and how much lower at the rim. |
| `tip_radius` | number | `0.0065` | Radius of the thinnest branches (m). |
| `strands` | whole number | `0` | Strands of wood that wind up round the lower trunk, as on old olives. |
| `strand_twist` | number | `1.6` | Turn of the strands between the ground and the fork, in radians. |
| `props` | [PropForm](#propform) |  | Roots in the air that prop up trunk and limbs. |
| `legs` | [LegForm](#legform) |  | A trunk that stands on several legs with air between them. |
| `bowl` | number | `0.0` | Hollows the crown from above: 0 = a dome, near 1 = a thin layer of foliage lying in a bowl, highest at the rim and open in the middle. |

### TwigForm

Twigs with leaves along them. `foliage.leaves_per_prototype` counts leaves per metre of shoot.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `hanging` | number | `0.0` | Share of the twigs of a grown tree that are whips, hanging straight down. |
| `whip` | number | `3.0` | Length of the longest whips, in units of `foliage.twig_length`. |
| `clear` | 2 numbers | `[0.3, 1.5]` | Least and most height above the ground at which a long whip ends (m). |
| `whip_shoots` | whole number | `3` | Side shoots of a whip. |
| `shoots` | whole number | `5` | Side shoots of an ordinary twig. |
| `shoot_length` | 2 numbers | `[0.25, 0.5]` | Least and most length of a side shoot as a share of its twig or, on whips, of `foliage.twig_length`. |
| `radius` | 2 numbers | `[0.0035, 0.0012]` | Radius at the foot and at the tip (m). |
| `wander` | number | `0.12` | How much shoots wander from a straight line. |
| `opposite` | true or false | `false` | Leaves and side shoots stand in opposite pairs, otherwise one by one. |
| `leaf_angle` | number | `50.0` | Angle between leaf and shoot in degrees. |
| `leaf_hang` | number | `0.2` | 0 = leaves are held out from the shoot, 1 = they dangle. |
| `flat` | number | `0.5` | 0 = leaves and side shoots all round the shoot, 1 = all in one plane. |
| `bunched` | number | `0.0` | 0 = leaves stand all along the shoot, 1 = crowded in a rosette at its end. |
| `cluster` | whole number | `1` | Leaves that spring from one point, on short spurs; 1 = single leaves (or pairs, if `opposite`). |
| `spring_leaves` | number | `1.0` | Share of the summer's leaves that is out while the tree flowers in spring. |
| `thorns` | [ThornForm](#thornform) |  | Sharp spines on the shoots. |

### LeafForm

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `outline` | [LeafOutline](#leafoutline) | `"curve" { curve: "sine", power: 0.75, base: 1.0, gain: 0.0 }` |  |
| `divided` | [LeafDivision](#leafdivision) |  | For leaves made of leaflets. |
| `teeth` | [LeafTeeth](#leafteeth) |  | Saw teeth along the edge. |
| `petiole` | number | `0.008` | Usual length of the stalk in metres; `individuals.petiole_length` overrides it. |
| `petiole_color` | 3 numbers |  | Colour of the stalk; if absent, that of the leaf mixed with the twig's. |
| `under` | 3 numbers |  | Colour of the lower side, for leaves whose two sides differ. In autumn both sides turn alike. |
| `fold` | 2 numbers | `[0.05, 0.35]` | Least and most angle at which the halves rise from the midrib, as a slope. |
| `sag` | 2 numbers | `[0.0, 0.25]` | Least and most sinking of the tip, as a share of the length. |
| `veins` | 3 numbers | `[5.2, 1.0, 1.0]` | Side veins drawn on the leaf: pairs, how much they lean forward, and their strength (0 = hidden). |

### FruitForm

One kind of flower or fruit. It is there in the seasons that have a colour.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `kind` | [FruitKind](#fruitkind) |  |  |
| `length` | number |  | Length and width of one catkin, seed with its wing, fruit or petal (m). `individuals.fruit_length` may give a range for the first `[[broadleaf.fruit]]`; its width follows. |
| `width` | number |  | After `length`. |
| `count` | [whole number; 2] |  | Fewest and most in a bunch. |
| `stalk` | number |  | Length of the stalk (m). |
| `hold` | [FruitHold](#fruithold) |  | If absent, a spray for blossom and loose for everything else. |
| `upright` | true or false |  | It stands up instead of hanging down. |
| `every` | number | `5.0` | Bunches per metre of shoot, besides the one at its end. |
| `wood` | 2 numbers |  | They spring from old wood instead of twigs: the radius of its thinnest and thickest part, as shares of the trunk's. Each bunch hangs straight down on one `stalk`, or if it is flowers with petals stands out from the bark, and `every` counts them per metre of that wood. |
| `chance` | number | `0.75` | How likely each of those bunches is. |
| `everywhere` | number |  | Share of the ordinary twigs that bear too; a quarter of all twigs bear anyway. |
| `flat` | number | `1.0` | Thickness against width: well below 1 for pods and winged seeds. |
| `bend` | number |  | How far a fruit is bent sideways, as a share of its length. |
| `neck` | number |  | How far a fruit narrows toward its stalk: 0 = round, 0.8 = a pear. |
| `tip` | number |  | Length of the nipple at its far end, as a share of the fruit's length: about 0.1 on a lemon. |
| `furrow` | number |  | Depth of the furrow down one side, as on a peach, as a share of the radius. |
| `blush` | 3 numbers |  | Colour of the side that ripened in the sun. On a flower, that of the feet of its petals. |
| `cap` | (number, 3 numbers) |  | The cup of an acorn: its share of the length, and its colour. |
| `spines` | (whole number, number) |  | Bristles or spines that cover a fruit, and their length (m). Also the stamens of powder-puff flowers. |
| `stout` | number |  | Width of those spines at their foot, as a share of their length: 0 = thin bristles, about 0.6 = the cones on a durian. |
| `petals` | whole number | `4` | Petals of a blossom. |
| `cup` | number |  | 0 = petals spread flat, 1 = they stand up in a cup. |
| `tube` | number |  | Share of a blossom's length that is one closed tube, with its petals as lobes round the mouth: 0 = separate petals, about 0.75 = the bells of an empress tree. `length` is then the whole bell's, `width` that of its mouth. |
| `center` | 3 numbers |  | Colour of a blossom's middle, and of the inside of its tube. |
| `spring` | 3 numbers |  | After `center`. |
| `summer` | 3 numbers |  | After `center`. |
| `autumn` | 3 numbers |  | After `center`. |
| `winter` | 3 numbers |  | After `center`. |

### ShrubHabit

How the shoots are set out.

- `"mound"`: Over the surface of a mound of heaps, or of a clipped box.
- `"canes"`: Along canes that rise from the ground and arch, or trail over it, as `canes` describes.
- `"patch"`: Side by side from the ground: a carpet of small stems, each a shoot as tall as the plant.

### ShrubCanes

Canes from one root. Angles in degrees.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `lean` | 2 numbers | `[5.0, 25.0]` | Least and most angle from upright at the foot. |
| `bend` | 2 numbers | `[20.0, 60.0]` | How far a cane has turned over at its tip. |
| `late` | number | `1.5` | Where it bends: 1 evenly, above 1 toward the tip. |
| `shortest` | number | `0.6` | Height of the lowest cane as a share of the tallest. |
| `bare` | number | `0.15` | Share of the cane without shoots, from the foot. |
| `taper` | number | `0.35` | Radius at the tip as a share of that at the foot. |
| `wander` | number | `0.3` | Crookedness, 0 to 1. |
| `rods` | whole number | `0` | Rods that branch off a cane, their angle, and how many times over they branch. |
| `rod_angle` | number | `25.0` | After `rods`. |
| `rod_orders` | whole number | `1` | After `rods`. |
| `shoot_angle` | number | `50.0` | Angle between a cane and its shoots; 0 hides none of the cane. |
| `prickles` | 2 numbers | `[0.0, 0.05]` | Length of prickles and the distance between them, in metres; 0 for none. |
| `prickle_color` | 3 numbers | `[0.30, 0.16, 0.08]` | After `prickles`. |
| `rings` | number | `0.0` | Distance between the pale rings that fallen leaves left, in metres; 0 for none. |
| `trail` | true or false | `false` | Canes lie on the ground and run outward. |
| `skirt` | whole number | `0` | Leaves in a low heap round the foot. |
| `roots` | 2 numbers | `[0.0, 0.0]` | Longest aerial root that hangs from a cane, in metres, and how many there are on a metre of it. |
| `ribbon` | 2 numbers | `[1.0, 0.0]` | Width of a flat stem over its thickness, and its turns per metre. |

### ClippedRow

A shrub clipped to a box: a piece of hedge that can stand end to end with others. It is `2 * growth.crown_radius` thick.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `length` | number |  | Length of the piece in metres. |
| `plants_per_metre` | number |  | Plants along each metre. |

### LeafOrder

How leaves sit on a shoot.

- `"opposite"`: Pairs along the shoot (box, privet).
- `"rosette"`: A ring at the shoot's end, bare wood below (rhododendron).
- `"tufted"`: Tight tufts at every node (sagebrush).
- `"spray"`: All along a shoot and its side shoots, as `spray` describes: alternate, opposite or in whorls.
- `"scaly"`: Pressed flat in rows, so that a shoot is a square green cord (heather).
- `"stalked"`: One large leaf on a long stalk of `foliage.twig_length`. The first parts are the plant's youngest, smallest leaves.

### ShrubFlowers

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `form` | [FlowerForm](#flowerform) | `"truss"` |  |
| `share` | number | `0.4` | Share of the crown's outer shoots that flower. |
| `seasons` | [[FlowerStage](#flowerstage); 4] | `["none"; 4]` | Spring, summer, autumn, winter. |
| `seed_color` | 3 numbers | `[0.19, 0.11, 0.055]` | Colour of ripe fruit and dry stalks. |

### ShrubSpray

Leaves along a shoot. Angles in degrees.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `per_node` | whole number | `1` | Leaves at each node: 1 alternate, 2 opposite, 3 in whorls. |
| `open` | 2 numbers | `[45.0, 75.0]` | Least and most angle between a leaf and its shoot. |
| `flat` | number | `0.0` | 0: leaves and side shoots stand all round; 1: they lie in one plane. |
| `hang` | number | `0.2` | How far leaves hang, 0 to 1. |
| `crowd` | number | `0.0` | Leaves crowd toward the tip of a shoot: 0 evenly spread. |
| `bare` | number | `0.15` | Share of a shoot without leaves, from its foot. |
| `side_angle` | number | `42.0` | Angle and relative length of the side shoots. |
| `side_length` | number | `0.5` | After `side_angle`. |
| `thorns` | true or false | `false` | Side shoots end in a thorn. |

### CompoundLeaf

A leaf made of leaflets. `foliage.leaf_length` and `leaf_width` are those of one leaflet.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `palmate` | true or false |  | Leaflets spread from one point instead of standing in pairs. |
| `leaflets` | [whole number; 2] |  | Fewest and most leaflets. An odd number ends in a single one. |
| `stalk` | number |  | Length of the common stalk with the axis between the leaflets, in metres. |
| `wing` | number |  | Width of the wings along the axis, in metres. |

### RibbedBlade

A blade built from the strips between its side veins: it can have holes beside the midrib, be cut from the edge, or carry coloured veins and blotches. It replaces `leaf.outline`.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `ribs` | whole number | `6` | Side veins on each half. |
| `heart` | number | `0.0` | How far the foot reaches back beside the stalk, as a share of the length. |
| `holes` | number | `0.0` | Width of the holes and of the cuts between ribs, as a share of a strip. Young leaves have neither. |
| `cuts` | number | `0.0` | After `holes`. |
| `pillow` | number | `0.03` | How far strips bulge between the ribs. |
| `vein_color` | 3 numbers |  | After `pillow`. |
| `blotch` | number | `0.0` | Share of the blade with streaks of `blotch_color`. |
| `blotch_color` | 3 numbers | `[0.5, 0.5, 0.1]` | After `blotch`. |

### ShrubBears

Flowers or fruits that a shrub bears in some seasons. Lengths in metres.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `kind` | [BearKind](#bearkind) | `"flower"` |  |
| `place` | [BearPlace](#bearplace) | `"tips"` |  |
| `head` | [BearHead](#bearhead) | `"cluster"` |  |
| `seasons` | list of [Season](#season) |  |  |
| `share` | number | `0.4` | Share of the outer shoots, or of the canes, that bear them. |
| `heads` | whole number | `1` | Heads on one shoot, and flowers or fruits in one head. |
| `count` | whole number | `1` | After `heads`. |
| `size` | 2 numbers | `[0.05, 0.05]` | Length and width of a head. |
| `stalk` | number | `0.0` | Length of the stalk of a head, and of the stalk of one flower or fruit in a cluster. |
| `foot_stalk` | number | `0.0` | After `stalk`. |
| `spread` | number | `66.0` | How far the outermost of a cluster lean away from its middle, in degrees. |
| `hang` | true or false | `false` | Heads hang straight down instead of going on in the direction of their shoot. |
| `length` | number | `0.01` | Length and width of one flower or fruit. The width of a flower is that between the tips of its petals. |
| `width` | number | `0.01` | After `length`. |
| `petals` | whole number | `5` | After `length`. |
| `petal_width` | number | `0.8` | Width of a petal over its length. |
| `open` | number | `75.0` | Angle of the petals from the flower's axis: 0 closed, 90 flat. In degrees. |
| `rings` | whole number | `1` | Rings of petals; a filled flower has several. |
| `stamens` | whole number | `0` | Stamens and their length. |
| `stamen` | number | `0.005` | After `stamens`. |
| `sepals` | whole number | `0` | Leafy scales at the foot of a flower or round a fruit, and their length. |
| `sepal` | number | `0.005` | After `sepals`. |
| `ribs` | whole number | `0` | Grooves from top to bottom of a fruit, or the ribs of a lantern. |
| `drupelets` | whole number | `0` | Small globes that make up one fruit. |
| `twist` | number | `0.0` | Turns of a pod about its own length. |
| `color` | 3 numbers | `[0.8, 0.78, 0.7]` | After `twist`. |
| `other_color` | 3 numbers |  | Flowers or fruits of one head range from `color` to this one. |
| `inner_color` | 3 numbers |  | Colour in the throat of a flower, or at the tip of a fruit. |
| `center_color` | 3 numbers | `[0.60, 0.42, 0.06]` | Colour of the centre and the stamens' ends. |
| `stalk_color` | 3 numbers | `[0.16, 0.22, 0.06]` | After `center_color`. |

### VineHabit

- `"cling"`: Creeps over the surface and holds on to it, with undivided leaves in one layer.
- `"twine"`: Woody stems wind round each other and spread in tiers along the wall, with divided leaves.

### ToothParams

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `spacing` | number |  | Metres from one tooth to the next. |
| `length` | number |  | Metres. |

### SeedlingParams

What sets the smallest plant apart from a grown one; ages between are in between.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `length` | number | `0.25` | Length of its leaves, against 1 when grown. |
| `width` | number | `1.0` | Width of its leaves in relation to their length, against 1 when grown. |
| `leaves` | number | `0.25` | Number of its leaves, against 1 when grown. |
| `curl` | number | `0.0` | Added to `curl` of its oldest leaves, in degrees. |

### OffsetParams

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `count` | number |  |  |
| `size` | 2 numbers |  | Smallest and largest, against the plant itself. |
| `leaves` | number |  | Share of the plant's number of leaves. |

### FlowerStalkParams

Stalks bent over at the top, with hanging bells in `accent_color`.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `seasons` | list of [Season](#season) |  |  |
| `stalks` | whole number |  | Most stalks on one plant; each has at least one. |
| `length` | number |  | Metres. |
| `flowers` | number |  | After `length`. |
| `flower_length` | number |  | Metres. |
| `stalk_color` | 3 numbers |  | After `flower_length`. |
| `mouth_color` | 3 numbers |  | Colour of the mouth of a flower. |

### VeinStyle

- `"plain"`: Smooth skin with a little wax; hardly lets light through.
- `"along"`: Parallel lines from foot to tip; on a round leaf, spokes from the middle.
- `"across"`: Many fine parallel side veins from the midrib to the margin.
- `"net"`: A midrib with side veins and a net between them.

### PartForm

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `name` | text |  |  |
| `shape` | [PartShape](#partshape) | `"point"` |  |
| `material` | [PartMaterial](#partmaterial) | `"leaf"` |  |
| `variants` | whole number | `4` | Models made of this part and shared by all places where it grows. 0 = every one is its own, which limbs need. |
| `length` | number | `0.1` | After `variants`. |
| `width` | number | `0.05` | Full width, or diameter. |
| `uneven` | number | `0.3` | How much single parts stray in size and bend, 0 to 1. |
| `stretch` | true or false | `false` | Its length is what makes the plant as tall as `growth.height`. |
| `level` | 2 numbers |  | Its length is such that its tip ends at this share of `growth.height`: above the middle of the plant, and at `growth.crown_radius`. |
| `outline` | list of 2 numbers | `[[0.0, 1.0], [1.0, 1.0]]` | Place from foot to tip, share of the full width. |
| `profile` | list of 2 numbers |  | `turned`: distance from the axis as a share of half the width, and height as a share of the length. Runs from the axis at the foot, round the outside, to the axis again; the outside lies to its right. |
| `thickness` | list of 2 numbers | `[[0.0, 0.04]]` | `blade`: place from foot to tip, share of the full width. `paddle`: the first value is the midrib's thickness. |
| `curl` | 2 numbers | `[0.0; 2]` | Bend over its length for the youngest and the oldest: positive toward the upper side, negative sags. |
| `curl_at` | 2 numbers | `[0.0, 1.0]` | The shares of the length between which it bends. |
| `seek` | number | `0.0` | How strongly an own stem turns up (positive) or down on its way. |
| `wiggle` | number | `0.0` | Crookedness of a stem. |
| `hollow` | 2 numbers | `[0.0; 2]` | Blades and paddles: how far the cross-section closes, for the youngest and the oldest. 0 = flat. |
| `foot_hollow` | number |  | The same at the foot of a blade, where it may clasp what it grows on. |
| `flat` | number | `1.0` | Thickness from upper to lower side against the width. |
| `foot_flat` | number |  | The same at the foot of a turned part, where it may be rounder. |
| `sides` | whole number | `12` | After `foot_flat`. |
| `rings` | whole number | `12` | After `foot_flat`. |
| `facets` | true or false | `false` | Sharp edges and plane faces. |
| `coil` | [CoilForm](#coilform) |  | A spring round the part's axis. |
| `ribs` | [RibForm](#ribform) |  |  |
| `joints` | [JointForm](#jointform) |  | Narrow places at which a stem's segments meet. |
| `lobes` | [LobeForm](#lobeform) |  |  |
| `notch` | 2 numbers |  | A slit from the edge toward the middle of a round leaf: its angle, and its depth as a share of the radius. |
| `wave` | 2 numbers | `[0.0; 2]` | Waves round the rim or along a margin, and their height as a share of the width. |
| `lumps` | 2 numbers | `[0.0, 3.0]` | Lumps and dents: their height as a share of the width, and how many fit round it. |
| `furrows` | 2 numbers | `[0.0; 2]` | Relief of the recipe's bark style: its depth, and its turn per metre of length. |
| `fit` | number |  | Parts beside each other on the ground share it out: each fills the cell between its neighbours, less a gap this wide. |
| `ragged` | number | `0.0` | Jagged end of broken wood or a torn rim, as a share of the width. |
| `cuts` | [CutForm](#cutform) |  | Splits from the margin toward the midrib. |
| `teeth` | 2 numbers | `[0.0; 2]` | Teeth along each edge of a paddle: how many, and how deep, as a share of half its width. |
| `color` | 3 numbers | `[0.2, 0.3, 0.1]` | After `teeth`. |
| `old_color` | 3 numbers |  | Colour of the oldest, against `color` of the youngest. |
| `foot_color` | 3 numbers |  | Colour at the foot, and up to which share of the length. |
| `foot_to` | number | `0.3` | After `foot_color`. |
| `tip_color` | 3 numbers |  | Colour at the tip, and from which share of the length. |
| `tip_from` | number | `0.8` | After `tip_color`. |
| `edge_color` | 3 numbers |  | Colour of the margins, and of the rim of a turned part. |
| `edge` | number | `0.12` | After `edge_color`. |
| `under_color` | 3 numbers |  | Colour of the lower side; on a coil, of its inner side. |
| `valley_color` | 3 numbers |  | Colour in the valleys between ribs and in dents. |
| `top_color` | 3 numbers |  | Colour of what faces the sky, in patches: how much of it they cover. |
| `top` | 2 numbers | `[0.5; 2]` | For the youngest and the oldest. |
| `bands` | [BandForm](#bandform) |  |  |
| `mottle` | number | `0.15` | Blotches of lighter and darker colour, 0 to 1. |
| `tile` | number | `0.5` | Size of one tile of the bark's texture. |
| `grows` | list of [GrowthForm](#growthform) |  | Parts that grow on another part |

### PalmBlade

- `"feather"`: Two rows of leaflets along a midrib.
- `"fan"`: A round pleated blade, split into segments at the rim.

### PalmFruit

The branched clusters that bear flowers and then fruit.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `clusters` | number | `4.0` | Clusters on a grown palm: `cluster_count`. |
| `length` | number | `1.0` | Length of a cluster's main stalk in metres: `inflorescence_length`. |
| `bare` | number | `0.4` | Share of the main stalk that is bare. |
| `rise_deg` | number | `40.0` | Angle above the horizon at which clusters leave the trunk, in degrees, and how far their weight bends them, in radians. |
| `sag` | number | `1.6` | After `rise_deg`. |
| `branches` | number | `0.0` | Branches of the main stalk, and their length in metres. 0 = the strands sit on the main stalk. |
| `branch_length` | number | `0.5` | After `branches`. |
| `strands` | number | `40.0` | Strands of a cluster, and their length in metres. |
| `strand_length` | number | `0.35` | After `strands`. |
| `stalk_color` | 3 numbers | `[0.36, 0.26, 0.08]` | Colour of stalk and strands once the fruit is set. Flowers have the recipe's accent colour. |
| `count` | number | `200.0` | Fruits in a cluster. If there are fewer than strands, each hangs on a strand of its own in a tight bunch. |
| `size` | 2 numbers | `[0.015, 0.012]` | Length and width of a fruit in metres. |
| `edges` | number | `0.0` | Height of the three keels of a fruit, as a share of its width. 0 = round. |
| `colors` | [3 numbers; 2] | `[[0.20, 0.24, 0.05], [0.22, 0.05, 0.02]]` | Colour of unripe and of ripe fruit. |
| `flower_seasons` | list of [Season](#season) | `["spring"]` | After `colors`. |
| `fruit_seasons` | list of [Season](#season) | `["summer", "autumn"]` | Seasons with fruit. It ripens from the first to the last; with all four, every stage is there at once. |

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

### ImpostorUse

- `"auto"`: For plants of 2.5 m and up.
- `"always"`
- `"never"`

### HerbLeafKind

- `"broad"`: Toothed blades on stalks, in a spiral up the stem.
- `"narrow"`: Narrow, blunt and rolled at the edges, in crossed pairs on leafy shoots: a low cushion on a woody base that lives for years, with bare flower stalks fanning out of it.
- `"grass"`: Grass blades, each on a sheath that starts at a joint of the stem.

### LeafTeeth

Saw teeth along the edge.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `count` | whole number |  | Large teeth on each side of the leaf, or of each lobe. |
| `depth` | number |  | Depth as a share of the half width. |
| `lean` | number |  | How far a tooth points forward: 0 = straight out, 1 = its tip lies over the next notch. |
| `double` | true or false |  | A small tooth sits on the back of each large one. |

### ForbPetals

Petals, sepals, rays or bracts of one kind. Pairs of numbers go from the outermost to the innermost.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `count` | number | `5.0` |  |
| `at` | list of number |  | Directions, if they are not spread evenly: 0 is the upper side of a flower that faces sideways. |
| `spiral` | true or false | `false` | They wind inward in a spiral rather than stand in one ring. |
| `size` | 2 numbers | `[0.02, 0.012]` | After `spiral`. |
| `scale` | 2 numbers | `[1.0, 1.0]` | Relative sizes of the outermost and the innermost, and how much each strays. |
| `vary` | number | `0.06` | After `scale`. |
| `shape` | list of 2 numbers | `[[0.0, 0.25], [0.3, 0.75], [0.65, 1.0], [0.9, 0.7], [1.0, 0.0]]` | Half width from foot to tip: [along, share]. |
| `radius` | 2 numbers | `[0.001, 0.001]` | Distance from the axis and height along it, of the feet. |
| `height` | 2 numbers | `[0.0, 0.0]` | After `radius`. |
| `rise` | 2 numbers | `[25.0, 25.0]` | Angle above the flower's plane at the foot, and how far they turn down toward the tip (up if negative). |
| `bend` | 2 numbers | `[20.0, 20.0]` | After `rise`. |
| `late` | number | `1.0` | After `rise`. |
| `cup` | number | `15.0` | How far they curl up toward the edges: angle at the edge. |
| `ruffle` | number | `0.0` | Ripples near the tip as a share of the half width. |
| `twist` | number | `6.0` | After `ruffle`. |
| `cut` | 2 numbers | `[1.0, 0.0]` | Points that the end is cut into, and how deep, as a share of the length. |
| `color` | 3 numbers | `[0.8, 0.8, 0.8]` | After `cut`. |
| `foot_color` | 3 numbers |  | Colour of the foot, and how far up it reaches. |
| `foot` | number | `0.25` | After `foot_color`. |
| `edge_color` | 3 numbers |  | Colour of the edge and the tip. |
| `spots` | [ForbSpots](#forbspots) |  | Dark dots on both faces, as on many lilies. |
| `leafy` | true or false | `false` | Drawn as a leaf, with its veins and its colour in autumn, instead of as a petal. |
| `grid` | 2 whole numbers | `[7, 5]` | After `leafy`. |

### ForbSolid

A round body: a cup, a pod, a fruit or a spike.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `profile` | list of 2 numbers | `[[0.001, 0.0], [0.002, 0.002], [0.001, 0.004]]` | [Radius, height along the axis] from foot to top. |
| `sides` | whole number | `8` | After `profile`. |
| `ribs` | 2 numbers | `[0.0, 0.0]` | Ribs around it, and their height as a share of the radius. |
| `rough` | number | `0.0` | Roughness of its surface as a share of the radius. |
| `color` | 3 numbers | `[0.12, 0.2, 0.05]` | After `rough`. |
| `top_color` | 3 numbers |  | After `rough`. |
| `ring` | 2 numbers | `[1.0, 0.0]` | This many in a ring of this radius; 1 stands on the axis. |

### ForbFlorets

Many slender parts on a dome: florets, stamens, bristles or hairs.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `count` | number | `30.0` |  |
| `core` | 2 numbers | `[0.004, 0.001]` | Radius and height of the dome that they stand on, and the height of its foot. |
| `height` | number | `0.0` | After `core`. |
| `from` | number | `0.0` | Part of the dome that carries them: angles from its top. 90 is the rim, and 180 all round a ball. |
| `to` | number | `90.0` | After `from`. |
| `fan` | number | `0.3` | How far they fan out: 0 all along the axis, 1 straight off the dome. |
| `droop` | number | `0.0` | How far they hang under their own weight, as a share of their length. |
| `length` | 2 numbers | `[0.003, 0.003]` | Length of the innermost and the outermost, and thickness. |
| `width` | number | `0.0008` | After `length`. |
| `shape` | 3 numbers | `[0.8, 0.8, 1.0]` | Width at foot, middle and tip as shares of `width`. The tip may be a knob. |
| `color` | 3 numbers | `[0.7, 0.45, 0.02]` | After `shape`. |
| `tip_color` | 3 numbers |  | After `shape`. |
| `eye_color` | 3 numbers |  | Colour of the innermost. |
| `plume` | 2 numbers | `[0.0, 0.0]` | Hairs that spread from each tip, and their length. |
| `sides` | whole number | `4` | After `plume`. |

### ForbBell

A hollow tube with an open, lobed mouth.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `length` | number | `0.02` |  |
| `profile` | list of 2 numbers | `[[0.002, 0.0], [0.004, 0.2], [0.005, 0.7], [0.006, 1.0]]` | [Radius, share of the length] from foot to mouth. |
| `lobes` | whole number | `5` | Lobes at the mouth, their share of the length, and how far their tips curl back. |
| `cut` | number | `0.2` | After `lobes`. |
| `curl` | number | `40.0` | After `lobes`. |
| `slant` | number | `0.0` | The mouth is cut off at this angle. |
| `color` | 3 numbers | `[0.3, 0.2, 0.7]` | After `slant`. |
| `foot_color` | 3 numbers |  | After `slant`. |
| `inner_color` | 3 numbers |  | After `slant`. |
| `grid` | 2 whole numbers | `[10, 20]` | After `slant`. |

### ForbOrder

How leaves or flowers stand around a stem.

- `"spiral"`
- `"opposite"`: Pairs, each at right angles to the last.
- `"ranks"`: Two rows on opposite sides.
- `"ring"`: All at one height.

### ForbLeaves

Leaves on a stem. Pairs of numbers go from the lowest to the highest.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `leaf` | text |  | Name in `[forb.leaf]`, or "none" for bare joints. |
| `count` | number | `8.0` | `leaf_count`: how many on a stem. |
| `order` | [ForbOrder](#forborder) | `"spiral"` | After `count`. |
| `span` | 2 numbers | `[0.05, 0.9]` | The part of the stem that carries them, as shares of its length. |
| `rise` | 2 numbers | `[20.0, 45.0]` | Angle above the horizon. |
| `scale` | 3 numbers | `[0.8, 1.0, 0.4]` | Size at the lowest, the middle and the highest. |
| `sheath` | number | `0.0` | How far up to the next leaf its sheath wraps the stem. |
| `kept` | number | `1.0` | Share of them still on a dead stem. Their sheaths stay. |
| `one_sided` | number | `0.0` | How far they all turn to the side that the stem leans to, 0 to 1. |
| `on_branches` | number | `0.0` | Side branches carry them too: this many each. |

### ForbBranches

Side branches of a stem. Pairs of numbers go from the lowest to the highest.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `count` | number | `4.0` |  |
| `span` | 2 numbers | `[0.4, 0.85]` |  |
| `angle` | number | `40.0` | Angle from the stem at the foot, and how far they turn upright again. |
| `lift` | number | `25.0` | After `angle`. |
| `length` | 2 numbers | `[0.4, 0.2]` | Length as a share of the stem's. |
| `again` | number | `0.0` | Branches on every branch. |

### ForbHead

Flowers on a stem. Pairs of numbers go from the lowest to the highest.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `kind` | [ForbHeadKind](#forbheadkind) | `"single"` |  |
| `count` | number | `12.0` | `flower_count`: flowers, or side branches of a panicle. |
| `length` | number | `0.1` | `spike_length`: the part of the stem that carries them. |
| `below` | number | `0.0` | Bare stem above them. |
| `order` | [ForbOrder](#forborder) | `"spiral"` | After `below`. |
| `one_sided` | number | `0.0` | How far they all turn to one side, 0 to 1: the side that the stem leans to. |
| `stalk` | 2 numbers | `[0.01, 0.01]` | Stalks of the flowers or side branches: length, radius, angle from the stem, and how far they bend down. |
| `stalk_radius` | number | `0.0006` | After `stalk`. |
| `stalk_color` | 3 numbers |  | After `stalk`. |
| `angle` | 2 numbers | `[50.0, 40.0]` | After `stalk`. |
| `droop` | number | `0.0` | After `stalk`. |
| `nod` | true or false | `false` | A single flower hangs by `droop` when it is open too, not only as a bud. |
| `face` | number | `0.0` | How far the flowers turn to face the side that the stem leans to, 0 to 1. |
| `stray` | number | `8.0` | How far each strays from the way it should face. |
| `grains` | number | `300.0` | Flowers per metre of a panicle's branch. |
| `open` | text |  | Names in `[forb.bloom]`: open flowers, those above and those below them. |
| `bud` | text |  | After `open`. |
| `fruit` | text |  | After `open`. |
| `shown` | 2 numbers | `[0.0, 1.0]` | Up to the first share of the way all are in fruit, from the second one on all are in bud. For a single flower: shares of the stems. |
| `scale` | 2 numbers | `[1.0, 1.0]` | Relative size of the lowest and the highest. |
| `fit` | number | `0.0` | Radius of the stem that a single flower is drawn for; it grows and shrinks with the stem. 0 if it does not. |
| `on_branches` | true or false | `true` | Side branches carry this too. |

### ConeForm

- `"hanging"`: Long cones of thin scales that hang (spruce).
- `"upright"`: The same, standing on the boughs (fir, larch).
- `"ball"`: Round ones made of a few shields, or berries.
- `"berry"`: Many small smooth berries all along the shoots, on the outside of the crown too (junipers with scale leaves).

### PropForm

Roots that leave the wood above the ground and grow down into it. Lengths in metres.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `stilts` | whole number | `0` | Roots that arch out from the trunk like stilts. |
| `stilt_from` | 2 numbers | `[0.8, 2.0]` | Least and most height at which they leave the trunk. |
| `stilt_reach` | 2 numbers | `[1.0, 2.5]` | Least and most distance from the trunk at which they enter the ground. |
| `stilt_radius` | number | `0.05` | After `stilt_reach`. |
| `hanging` | whole number | `0` | Roots that hang down from the limbs. |
| `rooted` | number | `0.7` | Share of those that have reached the ground and thickened into pillars. |
| `hanging_radius` | 2 numbers | `[0.015, 0.08]` | Radius of a loose root and of the stoutest pillar. |

### LegForm

Legs that stand in a ring, lean or wind round the empty middle, and run together into one trunk. Lengths in metres.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `count` | whole number | `5` |  |
| `lanes` | whole number | `1` | Ribs of wood side by side in each leg: 1 = a round leg, 3 = a flat strap. |
| `radius` | number | `0.15` | Radius of a rib. |
| `join` | number | `3.0` | Height at which the legs come together. |
| `top` | number | `3.5` | Height up to which they can be followed as ridges on the trunk. |
| `ring` | 2 numbers | `[0.7, 0.3]` | Radius of the ring of legs on the ground, and from `join` upwards. |
| `belly` | number | `0.0` | How far the ring bulges out half way up. |
| `arch` | number | `1.5` | How late a leg turns in towards the trunk: 1 = a straight line, 2 = an arch. |
| `turn` | number | `0.0` | Turn round the middle between ground and `join`, in degrees. |
| `shoulder` | number | `0.4` | Radius with which limbs leave the trunk, as a share of the trunk's. |

### ThornForm

Sharp spines on the shoots.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `length` | 2 numbers |  | Least and most length (m). |
| `every` | number |  | Thorns, or pairs of them, per metre of shoot. |
| `pairs` | true or false |  | After `every`. |
| `tip` | true or false |  | A shoot ends in a thorn. |
| `color` | 3 numbers |  | After `tip`. |

### LeafOutline

The edge of a leaf. Lengths are shares of the leaf's own: 0 at the foot of the blade, 1 at its tip.

- `"curve"`: Half width `sin(πt)^power · (base + gain·t)`, scaled to a widest point of 1.
- `"rows"`: Points of the edge from foot to tip: [along the midrib, along the edge, half width]. A smooth line joins them.
- `"lobes"`: Lobes that radiate from the stalk, from left to right: [angle in degrees, length, width]. Neighbours are joined for the share `web` of their length.

### LeafDivision

Leaflets of a compound leaf. `foliage.leaf_length` is then the whole leaf without its stalk, and the `outline` that of one leaflet.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `fingers` | true or false | `false` | Leaflets spread like fingers from the end of the stalk; otherwise they stand in pairs along it. |
| `pairs` | [whole number; 2] | `[4, 5]` | Fewest and most pairs of leaflets, or of side stalks if the leaf is divided twice. With `fingers`, the number of leaflets. |
| `end` | true or false | `true` | A single leaflet closes the end of the leaf. |
| `twice` | [whole number; 2] | `[0, 0]` | Fewest and most pairs of leaflets on each side stalk; `[0, 0]` = divided once. |
| `side` | number | `0.35` | Length of the longest side stalk as a share of the leaf's. |
| `leaflet` | 2 numbers | `[0.07, 0.03]` | Usual length and width of a leaflet in metres; `individuals.leaflet_length` and `leaflet_width` override it. |
| `angle` | number | `62.0` | Angle between leaflet or side stalk and the leaf's stalk, in degrees. With `fingers`, that of the outermost ones. |
| `droop` | number | `0.15` | How far leaflets hang: 0 = level, 1 = steeply down. |
| `taper` | number | `0.2` | How much smaller the leaflets nearest the foot are. |

### FruitKind

- `"catkin"`: Tassels of tiny flowers or seeds.
- `"key"`: Pairs of winged seeds.
- `"drupe"`: Fleshy fruit with a stone.
- `"blossom"`: Flowers with `petals` petals.
- `"pea"`: Flowers of the pea family: a broad standard folded back above a boat of wings and keel, in a cup of the colour `center`.

### FruitHold

How the flowers or fruit of one bunch are held.

- `"spray"`: One after another along a common stalk.
- `"umbel"`: Each on its own stalk from one point, spreading like the ribs of an umbrella.
- `"panicle"`: A cone of side stalks round a common one.
- `"loose"`: Each hangs on its own stalk.

### FlowerForm

- `"truss"`: A dome of funnel-shaped flowers on the shoot's end.
- `"panicle"`: A tall stalk with many tiny heads.

### FlowerStage

What flowering shoots carry in a season.

- `"none"`
- `"bud"`: Closed buds, some of them just opening.
- `"open"`
- `"seed"`: Ripe or empty fruit.

### BearKind

What a flower or fruit is.

- `"flower"`: Petals round a centre, with or without a tube below them.
- `"bell"`: A small closed urn or bell.
- `"lipped"`: A curved tube with two lips and long stamens.
- `"pea"`: A pea flower.
- `"berry"`: A round or egg-shaped fruit, a nut or a capsule.
- `"catkin"`
- `"pod"`: A flat pod.
- `"bristle"`: A thin bristle: a style, or a long needle.
- `"lantern"`: A hanging paper lantern on ribs.

### BearPlace

Where flowers and fruit sit.

- `"tips"`: On the ends of a shoot and its side shoots.
- `"nodes"`: Beside leaves, or on bare wood, along a shoot and its side shoots.
- `"canes"`: On the end of a cane.
- `"ground"`: On the ground beside the canes.

### BearHead

How the flowers or fruits of one head stand.

- `"cluster"`: Each on a stalk from one point.
- `"plate"`: A flat or slightly domed plate on branched stalks.
- `"ball"`
- `"cone"`: Wide below, narrowing to its tip.
- `"spike"`: Close along one stalk.

### PartShape

- `"point"`: Nothing to see: a place from which others grow.
- `"stem"`: A round stem of `width`, narrowed along its length by `outline`.
- `"turned"`: `profile` turned about the axis: caps, cups, pads, fruits, round leaves.
- `"blade"`: A thick, closed leaf with `outline`, `thickness` and `hollow`.
- `"paddle"`: A thin leaf on a midrib, which `cuts` may split along its side veins.
- `"scan"`: A scanned leaf, see `foliage.scan`.

### PartMaterial

- `"bark"`
- `"leaf"`
- `"flesh"`: Flowers, fruit, spines, fungi.

### CoilForm

A spring round the part's axis.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `turns` | 2 numbers |  |  |
| `width` | 2 numbers |  | Width of the coil at its foot and at its top. |
| `free` | number |  | Share of the length, at the end, that reaches out sideways instead. |

### RibForm

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `count` | 2 numbers |  |  |
| `depth` | number |  | Depth of the valleys as a share of the radius. |
| `sharp` | number |  | 1 = V-shaped valleys, below 1 broad ribs with narrow gaps, above 1 thin wings. |
| `from` | number |  | Shares of the way along the outline between which there are ribs. |
| `to` | number | `1.0` | After `from`. |
| `fork` | number | `2.0` | Share from which a rib is split in two; above 1 never. |

### JointForm

Narrow places at which a stem's segments meet.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `every` | 2 numbers |  | Length of a segment, least and most. |
| `depth` | number |  | How deep the waist is, as a share of the radius; negative makes a raised ring. |
| `wide` | number |  | Share of a segment that the waist takes up. |

### LobeForm

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `count` | 2 numbers |  | A single one leaves a gap toward the bearer: a half-round shelf. As many as there are ribs: one on each rib. |
| `depth` | number |  | How far the gaps reach toward the middle, as a share of the radius. |
| `gap` | number |  | Width of a gap, as a share of a lobe. |
| `lift` | number |  | How far lobes bend up along the axis, as a share of the width. |

### CutForm

Splits from the margin toward the midrib.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `count` | 2 numbers |  | On each side: fewest and most, the youngest and the oldest leaf differ in `depth`. |
| `depth` | 2 numbers |  | Depth for the youngest and the oldest, as a share of the way to the midrib. |
| `gap` | number |  | Share of a strip's width that is lost at the margin. |
| `round` | number |  | How round the ends of the strips are, 0 to 1. |
| `droop` | number |  | How far single strips hang down, for the oldest. |
| `slant` | 2 numbers | `[70.0, 50.0]` | Angle between midrib and side veins, at the foot and at the tip. Above 90 they point back. |

### BandForm

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `count` | number |  |  |
| `color` | 3 numbers |  |  |
| `wide` | number |  | Share of a band's distance that it covers. |
| `uneven` | number |  | How ragged and faint they are in places, 0 to 1. |
| `fade` | number |  | How far they have faded on the oldest, 0 to 1. |

### GrowthForm

Parts that grow on another part. Pairs hold a value for the youngest, at `to`, and one for the oldest, at `from`.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `part` | text |  |  |
| `arrange` | [Arrange](#arrange) | `"along"` |  |
| `count` | list of 2 numbers | `[[1.0, 1.0]]` | Fewest and most, for each generation of a part that grows on its own kind; the last goes for all later ones. |
| `spacing` | number | `0.0` | Distance between them. `along`: takes the place of `count` when it is set. |
| `rows` | whole number | `1` | After `spacing`. |
| `from` | number | `0.0` | Shares of the length, or of the way along the outline, between which they grow. |
| `to` | number | `1.0` | After `from`. |
| `young_from` | number |  | `from` on the smallest plant; ages between are in between. A young conifer bears limbs down to the ground, an old one lost them. |
| `keep` | number | `0.0` | How far they keep their grown size on a young plant: 0 = they shrink with it, 1 = full size from the start, as the leaves of plants whose trunk grows up under them. |
| `reach` | 2 numbers | `[0.0; 2]` | `ground`: distance from the foot. |
| `turn` | number | `137.507_77` | After `reach`. |
| `lean` | 2 numbers | `[0.0; 2]` | Angle away from the axis, or from the surface's own direction. |
| `ease` | number | `1.0` | Below 1 more of them lean like the oldest, above 1 more like the youngest. |
| `roll` | 2 numbers | `[0.0; 2]` | Turn about their own axis, least and most, to either side. |
| `size` | 2 numbers | `[1.0; 2]` | After `roll`. |
| `shrink` | number | `1.0` | Size of each further generation against the one before. |
| `inherit` | true or false | `true` | A small bearer bears small ones. |
| `jitter` | number | `0.3` | How irregular place, angle and size are, 0 to 1. |
| `sink` | number | `0.3` | How deep the foot is sunk in, as a share of the bearer's radius. |
| `raise` | 2 numbers | `[0.0; 2]` | Distance from the surface, least and most, in metres. |
| `flat` | true or false | `false` | They lie in the bearer's own plane, side by side with it. |
| `upright` | number | `0.0` | Turns their axis toward the sky, 0 to 1. |
| `rise` | 2 numbers |  | Angle above the horizon, least and most, in place of `lean`. |
| `compass` | whole number | `0` | They point in only so many directions of the compass. |
| `clear` | number | `0.0` | No two come closer than this share of their size. |
| `generations` | [whole number; 2] | `[0, 99]` | Generations of the bearer that bear them. |
| `ends` | true or false | `false` | Only where nothing named before them grows. |
| `facing` | number | `-2.0` | Only where the surface faces the sky at least this much, -1 to 1. |
| `bare` | number | `0.0` | Leaves out this share, in patches as wide as `patch`. |
| `patch` | number | `0.1` | After `bare`. |
| `seasons` | list of [Season](#season) |  | After `bare`. |
| `chance` | number | `1.0` | Share of the bearers that have them. |
| `age` | number | `0.0` | Age from which they grow. |
| `bake` | true or false | `false` | Part of the bearer's model, rather than placed one by one. |

### ForbSpots

Dots on a petal.

| Field | Takes | Default | Meaning |
|---|---|---|---|
| `count` | number |  | How many on each petal. |
| `size` | number |  | Radius (m). |
| `from` | number |  | Where they begin and end along the petal, and how far they reach to the side: 1 = to the edge. |
| `to` | number |  | After `from`. |
| `reach` | number |  | After `from`. |
| `long` | number | `1.0` | How much longer than wide they are; streaks above about 4. |
| `color` | 3 numbers |  | After `long`. |

### ForbHeadKind

- `"single"`: One at the end.
- `"raceme"`: Along the stem, each on a stalk of its own.
- `"umbel"`: On stalks from one point.
- `"panicle"`: Along side branches that leave the stem.

### LeafCurve

- `"sine"`

### Arrange

- `"along"`: One after the other along the axis, each `turn` further round: 137.5 is a spiral, 180 a flat fan, 0 a row.
- `"tip"`: At the tip, going on in the same direction.
- `"whorl"`: Rings of `count`, evenly round, at `rows` heights. A count of 0 on a lobed part puts one in the middle of each lobe.
- `"rim"`: Round the edge of a flat part, in its plane.
- `"faces"`: In a diagonal grid on both faces of a flat part, `spacing` apart.
- `"crests"`: In a row on every rib, `spacing` apart.
- `"margins"`: Along both margins, `spacing` apart.
- `"surface"`: Evenly over the surface, by `count` or `spacing`.
- `"ground"`: Evenly over the ground, up to `reach` from the foot.
