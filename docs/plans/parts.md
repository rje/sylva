# Plan: plants from parts

Step 7 of `docs/GOAL.md`, section 6. It serves gates 10 and 12 and requirements D1 to D3 in `quality/requirements.toml`.

**Goal.** No code outside recipes, the species registry and tests depends on a species' name. `families.rs` becomes reusable parts that recipes combine. A new species
needs a recipe and nothing else.

Written on 23 December 2026 from reading the code; nothing was built or run for it. Line numbers are of that day's working tree, which others were editing. Search for the
quoted text if a number is off.

## 1. Decisions

1. **A recipe is a body plus an ordered list of parts.** The list is `[[part]]`, not `[part.<name>]`: the old builders draw random numbers and append triangles in a fixed
   order, and a TOML table does not keep one.
2. **Two phases.** Phase A moves code and numbers and changes no output byte. Phase B merges builders that do the same job twice; that must change bytes, one family at a time.
3. **Freeze first.** Gate 3 compares three runs of the *same* build. Nothing today notices that a refactoring changed a plant. Step 1 adds that check.
4. **Not every number becomes a field.** The family builders hold about 2,900 decimal literals. A number moves to the recipe only if another species would need another value,
   or if two variants already differ in it. Mesh resolution, shading constants and seam offsets stay in code. Every field has a default, so recipes stay short.
5. **Formulas stay in code, numbers move.** Rewriting `sqrt(u) * scale * 0.145` as `scale * 0.145 * sqrt(u)` changes the last bit. No formula is tidied in phase A.
6. **A part kind needs two users.** Gate 12 says that no code path serves only one recipe. The six exemplar builders and five of the twelve bark styles fail that today.
   Section 7 (step 20) gives the way out.

## 2. Every place that depends on a species

Totals, outside the registry and tests:

| What is tested | Places | Where |
|---|---|---|
| Species id | 79 lines | `sylva-render` 52, `collar_sdf.rs` 15, `sylva-usd` 7, `bark_mesh.rs` 2, `families.rs` 2, `recipe.rs` 1 |
| `variant` | 26 lines, plus "else" arms that catch everything unknown | `families.rs` |
| `family` string | 6 that change behaviour, 2 that only sort or filter | `recipe.rs`, `sylva-usd`, studio, CLI |
| `solver`, where it stands for a plant group | 20 places | section 2.4 |
| Leaf shape, bark style | 58 and 57 lines | section 2.5: species under another name |

By reading, renaming a recipe changes the exported files of **11 species** today: `english_oak`, `silver_birch`, `weeping_willow`, `japanese_maple`, `olive_tree`, `scots_pine`,
`italian_cypress`, `sagebrush`, `weathered_snag`, `fallen_log`, `forest_floor_debris`.

The preview tests match *parts* of a name, so planned plants would be caught by accident: `grey_willow` and `white_willow` as weeping willow, `bald_cypress` as cypress,
`stone_pine`, `mountain_pine` and `swiss_stone_pine` as pine, `cotton_grass`, `feather_grass` and `marram_grass` as grass, `staghorn_fern` and `maidenhair_fern` as fern, `sphagnum_moss`,
`star_moss` and `moss_campion` as moss, `travellers_palm` as palm.

### 2.1 Species id

| Place | What it does | Replaced by |
|---|---|---|
| `sylva-core/src/recipe.rs:564` | No impostor for `fallen_log` | Nothing. Impostors need 2.5 m of height and the log has 0.72 m. Delete |
| `sylva-usd/src/lib.rs:94, 608, 2112, 2424, 2477, 2727, 2913` | The three deadwood ids export without skeleton, wind and seasonal tint | `static = true` at the top of the recipe |
| `sylva-mesh/src/families.rs:1045` | `sagebrush` gets three-toothed leaves and its own twigs; its `variant` says `bush`, so the id test is the one that works | Leaf outline of its `[[part]]`. Until then `variant = "sagebrush"` |
| `families.rs:3730` | Deadwood bones weigh at least 8 kg | Nothing. The next condition, `trunk_radius >= 0.08`, already holds for all three (0.18 to 0.50). Delete |
| `sylva-mesh/src/bark_mesh.rs:494, 669` | `italian_cypress`: branch collars always use the shape for sharp angles | `[collar] acute = true` |
| `sylva-mesh/src/collar_sdf.rs:553` | `olive_tree`: three twisted hollows up to 2.8 m, 0.055 of the trunk radius deep | `[collar] flutes = { count = 3, twist = 1.35, depth = 0.055, top = 2.8, fade = 0.8 }` |
| `collar_sdf.rs:728` | `italian_cypress`: low boughs stay out of the sculpted base | `[collar] boughs = false` |
| `collar_sdf.rs:732` | `japanese_maple`, `olive_tree`: base reaches 2.2 m above the lowest bough, at least 4 m, at most 0.96 of the trunk; else 3.8 m | `[collar] top = { above_bough = 2.2, min = 4.0, max_share = 0.96, without_bough = 3.8 }` |
| `collar_sdf.rs:739` | `italian_cypress`: base reaches 4.2 trunk radii, at least 1.1 m | `[collar] top = { radii = 4.2, min = 1.1 }` |
| `collar_sdf.rs:742` | `scots_pine`, `weeping_willow`: base reaches 3.8 m | `[collar] top = { fixed = 3.8 }` |
| `collar_sdf.rs:745` | `silver_birch`: lowest bough + 1.25 m, between 3.6 and 5.5 m; else 3.6 m | `[collar] top = { above_bough = 1.25, min = 3.6, max = 5.5, without_bough = 3.6 }` |
| `collar_sdf.rs:770` | `italian_cypress`: the whole trunk is never sculpted in one piece | `[collar] whole_trunk = false` |
| `collar_sdf.rs:890, 895` | `silver_birch`: root flare `0.52 * exp(-7.5 f)` instead of `root_flare * 0.22 * exp(-9 f)` | `[collar] flare = 0.52, flare_decay = 7.5` |
| `collar_sdf.rs:973` | `italian_cypress`: no bough collars | Same field as line 728 |
| `collar_sdf.rs:978` | `olive_tree`: second-order limbs of 45 mm and up join the base | `[collar] limbs_from = 0.045` |
| `collar_sdf.rs:1017` | `japanese_maple`: narrower blend in the crotch | `[collar] blend = [1.18, 0.11, 0.085, 0.165]` |
| `collar_sdf.rs:1086` | Maple, olive, oak, willow, birch: second-order branches join the boughs' collars | `[collar] second_order = true` |
| `collar_sdf.rs:1175, 1176` | `silver_birch`, `scots_pine`: a second sculpted piece higher up | `[collar] upper = { below = 0.55, above = 4.4, boughs = 12 }`; pine 0.4, 7.5, 18 |
| `sylva-render/src/lib.rs:58, 59` | Wall and litter cameras: ivy, wisteria, debris | Measured: the plant is flat on one side, or much wider than tall |
| `render lib.rs:137–140` | Hides foliage to show the trunk: spruce, willow, cypress, maple | Measured: share of the trunk that foliage covers |
| `render lib.rs:142–150` | Plant group for camera and caption: mushroom, chanterelle, moss, sunflower, lavender, wheat, echeveria, agave, hedge, rhododendron, sagebrush, ivy, wisteria | The kinds of parts in the recipe |
| `render lib.rs:176, 183, 189, 196, 216, 223` | Trunk cameras for willow, maple, spruce, log, oak, birch | One rule: aim at the base, distance from trunk radius |
| `render lib.rs:236–241, 266, 268` | Captions: chanterelle, grass, saguaro, log, debris, lavender and wheat, fern, pine | Caption from part kinds |
| `render lib.rs:420` | Short name for `amanita_mushroom` | Shorten any long id |
| `render lib.rs:461–463, 467` | Conifer caption; willow close-up distance | Leaf form `needle` or `scale`; bounds |
| `render lib.rs:508, 510, 524, 531, 538, 545, 552, 559, 566, 573` | Detail cameras: palms, coconut, ferns, saguaro, sunflower, bamboo, mushrooms, rosettes and moss, snag, log | One rule: aim at the largest prototype instance nearest the camera |
| `render lib.rs:588–602` (8 lines) | Captions for the same | Caption from part kinds |

Also in `sylva-render`: line 449 prints "34 CURATED SPECIES", and the other gallery badges state numbers that nobody counts. Count them or drop them.

### 2.2 `variant` (all in `sylva-mesh/src/families.rs`; the field is `recipe.rs:155`)

| Line | What it does | Replaced by |
|---|---|---|
| 30, 31, 32, 33 | Sends `rosette`, `saguaro`, `amanita`, `meadow` to `fern.rs`, `cactus.rs`, `mushroom.rs`, `grass.rs` | The parts those four files are made of (section 3) |
| 120 | `hedge`: 8 shoot prototypes, 1,300 of them scattered over a clipped box | `twig` part placed with `rule = "box"` |
| 243, 244, 552, 553 | `fan`, `date`, else coconut: trunk, crown and fruit | `stem`, `frond`, `fruit`, `fibre` parts |
| 808, 809 | `tree_fern`, `bracken`, else a plain fern no recipe reaches | `stem` and `frond` parts |
| 1043, 1044, 1045 | `hedge`, `rhododendron`, `sagebrush`: stems, leaves, flowers | `stem`, `leaf`, `head` parts |
| 1332 | `wisteria`, else ivy | `host`, `stem`, `leaf`, `head` parts |
| 1676 | `bamboo`, else a grass clump | `stem` with nodes |
| 1785, 1796, 1814, 1820 | `pampas`: 130 dead blades, 160 blades, their width, 7 plumes. The other arms (65, 240, narrow blades) are not reached by any recipe | `leaf` with form `strap`, and `head` |
| 1875, 2003, 2046 | `sunflower`, `lavender`, else wheat | `stem`, `leaf`, `head` parts |
| 2128 | `agave`, else echeveria | One `leaf` part, form `fleshy` (section 5.1) |
| 2197 | `moss`, else chanterelle | `cushion`; `cap` |
| 2417, 2742 | `fallen_log`, `debris`, else snag | `log`, `cap`, and placement `scatter` |

The "else" arms after 552, 809, 1332, 2046, 2128, 2197 and 2742 give a misspelt variant another species' body without a word. Parts end that: an unknown kind is an error.

### 2.3 `family`

| Place | What it does | Replaced by |
|---|---|---|
| `sylva-core/src/recipe.rs:561` | No impostor for fern, fungi, grass, herbaceous, shrub, vine | `[lod] impostor = "auto"`, `"always"` or `"never"`. `auto` keeps the height rule; the recipes of those families say `never` |
| `sylva-usd/src/lib.rs:579–586` | Wind strength, rate and gust by family | `[wind] sway, rate, gust`. All 34 recipes get today's numbers |
| `sylva-studio/src/main.rs:521, 1542` | Trees need 12 bones, others 4 | Whether the body is a tree |
| `sylva-studio/src/main.rs:528, 1565` | Deadwood may have no prototypes | `static` |
| `sylva-cli/src/main.rs:374, 377` | Sorts and filters the list | Stays. `family` is a label |

`sylva-usd/src/lib.rs:615` writes the family into the manifest as a label, which is fine.

### 2.4 `solver` used as a plant group

| Place | What it does | Replaced by |
|---|---|---|
| `families.rs:18` and `sylva-mesh/src/lib.rs:185, 192` | Tree or not; which skins may have triangles turned | Tree or not follows from the body. Line 192 only needs "built from parts" |
| `families.rs:56–83, 120, 238` | Picks the builder | The part list |
| `families.rs:3756` | Textures of 128 instead of 256 pixels for five groups in previews | `[surface] preview_res` |
| `sylva-mesh/src/lib.rs:179, 237–239` | Oak and spruce twigs; fewer leaves on young oaks | `twig` part; `[twig] leaves_follow_age` |
| `prototypes.rs:215, 216` | `Vine` hangs blossoms in a cluster of 14. Not reached: vines never use this file | Delete |
| `textures.rs:869, 870, 930` | Veins: none for succulents and fungi, parallel for grass and palm, 17 steep pairs for ferns | `[foliage] veins` (section 4.2) |
| `sylva-growth/src/lib.rs:29, 31–37, 74–80` | Lowest age; growth engine; who places twigs | A property of the engine, not a list of names |
| `pipe_model.rs:15`, `skeleton.rs:64, 142` | Thinnest twig, trunk bones and bough bones for `conifer_whorled` | `[growth] thinnest`, `[rig] trunk_bones` |
| `recipe.rs:216–220` | Trees vary fully, others at 0.55 | Whether the body is a tree |
| `sylva-usd/src/lib.rs:589–603` | Writes the solver's name to the manifest | The body's name. Changes the manifest, so it goes last (step 17) |
| `sylva-studio/src/main.rs:990, 1033, 1720, 2156–2161, 2313, 2344` | Which sliders and node names to show | Sliders for the parts the recipe has |

Two number ranges do the same job in disguise. In `conifer.rs:43, 116, 117, 399`, `crown_shape < 0.6` *means* Scots pine and `droop_deg < 0` *means* Italian cypress. The third way
through that file was spruce's, and spruce has its own engine now. `recipe.rs:253` even keeps individuals from crossing the 0.6 line. `palubicki.rs:115, 143, 200, 258, 288` switches whole
rules at `pendulous_whips > 0.5` and `apical_dominance <= 0.5`. They become `[crown] habit = "umbrella"`, `"column"`, `"cone"` or `"weeping"`.

### 2.5 Species under another name: leaf shapes, bark styles, scans

| Place | What it does | Replaced by |
|---|---|---|
| `leaf_mesh.rs:23–35, 53–101` | 11 leaf shapes, all named after a plant | Outline data (4.1) |
| `prototypes.rs:25, 33–46, 54, 94–148` | Twig colour and thickness, node counts and leaf placing per shape | `twig` part |
| `prototypes.rs:171, 195, 197` | Oak shape means acorns; spruce shape means a spruce cone | `fruit` and `cone` parts |
| `prototypes.rs:226, 291–307` | Blossom petals (no built-in recipe reaches them); leaf direction per shape | `flower` part; `[twig] arrangement` |
| `textures.rs:865–867, 908` | Needle and palm-shaped veins | `[foliage] veins` |
| `families.rs:141, 1216, 1234, 1443, 1459, 1493, 1532, 1536, 1897, 1949, 1972, 3070` | Borrowed shapes: box leaves as wisteria petals, birch leaves on the sunflower, willow leaves as bracts | An outline per part |
| `textures.rs:235–413, 497–508, 610–611, 624–626, 642–704, 721, 745, 766, 772` | 12 bark styles | Bark data (4.4) |
| `noise.rs:260–287` | Relief per style | `[bark.relief]` |
| `collar_sdf.rs:470, 534, 545, 569, 608` and `bark_mesh.rs:777, 785, 1172` | Birch: black diamonds at the foot, dark scars under forks | `[bark.foot]`, `[bark.fork_scar]` |
| `bark_mesh.rs:717, 722` | Palm rings and bamboo nodes | `[bark.rings]` |
| `families.rs:2453, 2786, 3120` | Oak or grey relief on deadwood, whatever the recipe says | The recipe's own bark |
| `surfaces.rs:31–48, 50–69, 148` | Seven built-in scans by name | A list of scans in a file (4.5) |
| `surfaces.rs:392` | `grass_blades` is laid out as strips | `layout` in that file |
| `mushroom.rs`, `cactus.rs` (constants) | Skin colour and picture layout of the fly agaric scan; strips and cushions of the saguaro scan | Same |
| `sylva-verify/src/traits.rs:601, 704` and `has("Mushroom")` in `measure` | Finds caps and fronds by prototype name | The part's kind, kept on `PrototypeSpec`. Prototype names go into the export, the kind must not |
| `sylva-studio/src/main.rs:1732–1742, 2041–2070` | Menus of shapes and solvers | Menus of presets |

### 2.6 Allowed

Registry: `sylva-species/src/lib.rs:9–67`. Tests: `sylva-species/src/lib.rs:115`, `sylva-mesh/src/sky.rs:563`, `sylva-mesh/src/lib.rs:370–427`, `sylva-verify/src/lods.rs:166`,
`selftest.rs:17`, the `spike_oak` tests in `sylva-usd`. Default choice: `sylva-studio/src/main.rs:58`.

Better moved to `quality/gates.toml`, though they only pick test plants: `sylva-cli/src/review.rs:19, 226, 266, 267, 304, 333` and `sylva-cli/src/main.rs:295`.

## 3. The parts

### 3.1 Shape of a part

```toml
[[part]]
name = "hips"                # names the prototype and its random numbers
on = "canes"                 # "ground" (default) or an earlier part
place = { rule = "tips", share = 0.6 }
when = { seasons = ["autumn", "winter"], age = [0.4, 1.5] }
[part.fruit]                 # exactly one kind
```

In `sylva-core`: `pub struct Part { name, on, place, when, stream, stem: Option<Stem>, leaf: Option<Leaf>, … }`. Loading rejects a part that has no kind or two. An enum with a `kind` tag would
read better, but `serde` cannot combine it with shared fields *and* `deny_unknown_fields`, and spelling mistakes must stay errors.

**Random numbers.** `stream = "shared"` draws from the recipe's one stream (`0xF411`), in list order. That keeps today's plants. The default, `"own"`, starts a stream from the part's
name, as `Plant` in `parts.rs` does, so adding a part never changes its neighbours. New recipes must use `own`; `shared` goes when step 8 of the goal rebuilds a family.

**Values.** A field takes a number or `{ trait = "arm_count", usual = 3 }`, which reads `[individuals]` as `recipe.own()` does. Names in `[individuals]` must not change: `recipe.rs` turns the
name's letters into the random draw.

**Placement rules**, all found in the code:

| `rule` | Used by | Fields |
|---|---|---|
| `spiral` | Rosettes, palm crowns, fern clumps, sunflower disc | `count, angle, reach, lift, tilt` |
| `whorl` | Conifer boughs, rhododendron, lavender | `per_ring, rings, spacing` |
| `pairs` | Leaflets, wheat ears, box | `count, from, to, forward` |
| `along` | Leaves on stems, bamboo twigs, wisteria flowers | `count, from, to, angle` |
| `tips` | Trusses, plumes, cones, acorns | `share` |
| `scatter` | Grass blades, stems of a clump, litter | `count, radius, spacing` |
| `box` | Hedge | `count, faces` |
| `surface` | Spines on ribs, moss on logs, ivy on its wall | `spacing, side` |
| `level`, `two_ranks` | New: floating leaves; travellers palm | `height`; `count` |

### 3.2 The kinds

Sixteen come from what the code builds now. Three are new. The names follow the list in `quality/species/README.md`.

| Kind | Data fields | Taken from |
|---|---|---|
| `stem` | `count, height, radius, taper, lean, curve, nod, sides`; `nodes {count, bulge, sheath}`; `rings {count, depth}`; `boots {around, per_m, relief}`; `flare {amount, decay}`; `clip` | Palm trunks 238–520 and 536–790, tree fern 797, bamboo 1676, shrubs 1027, vines 1317, herb stalks 1860, `grass.rs` culms |
| `column` | `ribs, rib_depth, split_from, waist, dome, cork_height`; `arms {count, from, bend, neck}` | `cactus.rs` |
| `twig` | A prototype made of other parts: `length, colour, radius, droop, nodes, arrangement` | `prototypes.rs`, `twigs.rs`, hedge shoots at 120 |
| `leaf` | `form` = `flat`, `strap`, `fleshy`, `needle`, `scale`; `length, width, outline, stalk, curl, fold, veins, colour`; for fleshy `thickness, cup, tip_spine, teeth`; for strap `crease, collar {ligule, auricle}`; for needles `per_bundle, bundle, flat` | `leaf_mesh.rs`, `build_fleshy_leaf` 3647, `add_blade_strip` 3550, `grass.rs`, `twigs.rs` |
| `frond` | `length, rise, bend, late, stalk {length, radius, scales}`; `cut` = `pinnate`, `bipinnate`, `fan`; `pairs, leaflet` (a `leaf`), `profile, fused, dead_share, stages, unrolling` | Palms 238–530, ferns 797, `fern.rs` |
| `flower` | `rings` of petals `{count, outline, length, width, tilt, cup, colour}`; `tube`; `stamens {count, length, tip}`; `centre` | Rhododendron 1972, wisteria 1532, sunflower 1949, cactus flower in `cactus.rs` |
| `head` | `form` = `raceme`, `spike`, `truss`, `disc`, `ear`, `panicle`, `plume`, `catkin`; `axis {length, droop}, whorls, per_whorl, taper`; `item` (a `flower`, `fruit` or bristles) | Wisteria 1500, lavender 2003, wheat 2046, pampas 1820, sunflower disc 1875, `grass.rs` panicle, oak catkins in `twigs.rs:457` |
| `fruit` | `profile` (points of a turned shape), `length, width, stalk, cup, bunch {count, reach}, colour` | Coconuts and dates 243–300, acorns in `twigs.rs`, moss capsules 2197 |
| `cone` | `length, width, scales, spiral, tip, open` | `build_cone`, `twigs.rs` |
| `spine` | `pad, radial, central, length, curve, stages` | `cactus.rs`; agave tips and teeth 2160 |
| `cap` | `diameter, profile, curl, thickness, under` = `gills` or `folds`, `gill_count, gill_depth, ring, volva, warts, stage`; `stem` | `mushroom.rs`, chanterelle 2296, bracket fungi 2662 and 3327 |
| `cushion` | `lobes, height, tufts, tuft {length, leaves}, stalks` | Moss 2197–2290, moss pads 2417 |
| `root` | `count, reach, radius, flare`; new: `habit` = `buttress`, `aerial`, `prop`, `knee` | Rootlets on palms, tree fern, ivy, snag |
| `fibre` | `count, length, radius, sag, colour` | Tree fern 797, dead thatch 1785, date and fan trunks |
| `log` | `length, radius, crown` = `broken` or `sawn`, `hollow, splinters, stubs, displaced, rings` | Snag 3081, log 2417, stump 2742 |
| `host` | `width, height, courses` | The stone wall behind vines, 1335. A prop, marked so exporters can leave it out |
| `pad` (new) | `length, width, thickness, chain, spine` | Prickly pear |
| `tendril` (new) | `length, coils, radius` | Climbers, pumpkin |
| `thallus` (new) | `forks, angle, length, radius, tips` | Lichens |

The tree engines (`decurrent`, `excurrent`, `palubicki_self_org`, `conifer_whorled`) stay in `sylva-growth` as bodies. `weber_penn` is `palubicki_self_org` with fewer rounds and no recipe
uses it; the goal says to make it real or remove it. Remove it.

These are new on old kinds: `leaf.leaflets` (compound leaves), `leaf.tears` (banana), holes in an outline picture (monstera), `flower.rings[].petals` with one outline each (orchids),
`root.habit`, and the two placement rules above.

### 3.3 Check: the 34 recipes

All 34 can be written this way.

| Recipes | Body and parts |
|---|---|
| `english_oak` | decurrent; twig (leaf, fruit, catkins in spring) |
| `norway_spruce` | excurrent; twig (needles, cone) |
| `silver_birch`, `weeping_willow`, `japanese_maple`, `olive_tree` | palubicki; twig (leaf). None has flowers or fruit today |
| `scots_pine`, `italian_cypress` | conifer; twig (needles or scales, cone) |
| `coconut_palm`, `date_palm`, `fan_palm` | stem, root, frond, fruit, fibre |
| `tree_fern`, `bracken_fern`, `sword_fern` | stem or none, frond, fibre |
| `boxwood_hedge`, `rhododendron`, `sagebrush` | stem, twig (leaf), head |
| `english_ivy`, `wisteria_vine` | host, stem, root, leaf, head |
| `meadow_grass`, `pampas_grass`, `giant_bamboo`, `wheat_clump` | stem, leaf (strap), head |
| `sunflower`, `lavender` | stem, leaf, head |
| `echeveria_rosette`, `agave` | leaf (fleshy) |
| `saguaro_cactus` | column, spine, flower, fruit |
| `amanita_mushroom`, `chanterelle_cluster` | cap |
| `forest_moss_cushion` | cushion |
| `weathered_snag`, `fallen_log`, `forest_floor_debris` | log, root, cap, cushion, leaf, twig, cone, fruit |

What only just fits: the three deadwood pieces hold a third of all numbers in `families.rs` (917 of about 2,900) for things that do not count as species. Most of those numbers should stay in the
`log` kind.

### 3.4 Check: 71 planned species

All 29 plants still to make for 1.0, and 42 from version 2.

| Result | Species |
|---|---|
| **Shapes the code can already build, somewhere: 46** | 1.0 (16): european_beech, common_hazel, common_hawthorn, silver_fir, common_juniper, bilberry, stone_pine, rosemary, black_alder, grey_willow, red_osier_dogwood, common_reed, apple_tree, yoshino_cherry, sphagnum_moss, tank_bromeliad. Later (30): sycamore_maple, small_leaved_linden, wych_elm, sweet_chestnut, european_hornbeam, wild_cherry, white_willow, black_poplar, quaking_aspen, river_birch, southern_magnolia, sweet_orange, european_larch, douglas_fir, mountain_pine, sea_buckthorn, oleander, garden_privet, common_lilac, japanese_camellia, broadleaf_cattail, soft_rush, marram_grass, maize, asian_rice, oxeye_daisy, cornflower, foxglove, golden_barrel_cactus, aloe_vera |
| **Need a new kind or field above: 17** | 1.0 (8): prickly_pear (pad), reindeer_lichen (thallus), dog_rose (leaflets), banana_plant (tears), monstera (holes, aerial roots), moth_orchid (petals one by one, aerial roots), bald_cypress (knees), white_water_lily (level). Later (9): common_ash, jacaranda, common_walnut (leaflets), red_mangrove (prop roots), golden_pothos (aerial roots), travellers_palm (two ranks), maidenhair_fern (forked frond), pumpkin_vine (tendril), staghorn_fern (outline picture) |
| **Right shape, but no glow or see-through skin: 2** | lantern_bush, giant_glowcap, both for 1.0 |
| **Cannot be written: 6** | 1.0 (3): banyan_fig, world_tree, twisted_hollow_tree. Later (3): crystal_tree, alien_umbrella_tree, ember_tree |

Why the six fail:
- `banyan_fig`, `world_tree`, `twisted_hollow_tree`: the trunk is several strands that part and fuse, some with air between them. Every tree engine makes one tube with a flare.
  This is one new body (`strands`) in `sylva-growth` and `collar_sdf.rs`, and it unlocks all three.
- `crystal_tree` needs straight six-sided rods, `alien_umbrella_tree` skins stretched between ribs, `ember_tree` hollow limbs. Each is work for one plant; leave them to version 2.
- Nine of the fourteen fantasy definitions that exist so far name glow among the hard parts. That is one field on the material (`glow`, with colour and mask) and work in the exporters, not a part. It needs its own step before the fantasy biome.

The other definitions in `quality/species/` were not written yet. When they arrive, compare their `parts` and `hard` lines with this table.

## 4. Leaves, veins, flowers and bark as data

### 4.1 Leaf outline

Five ways to give an outline. The first three reproduce today's shapes.

```toml
outline = { curve = "sine", power = 0.75, base = 1.0, gain = -0.15, rows = 7 }          # sin(πt)^power · (base + gain·t): willow
outline = { rows = [[0.04, -0.06, 0.34], [0.10, 0.02, 0.62], …] }                      # along the midrib, along the edge, half width: ivy, oak
outline = { lobes = [[-78, 0.62, 0.20], [-39, 0.90, 0.24], [0, 1.0, 0.26], …] }        # degrees, length, width: maple
outline = { mask = "leaves/monstera.png" }                                             # black and white picture, traced on load; may have holes
outline = { scan = "oak_leaves" }                                                      # traced outlines that come with a scan
```

`teeth = { count = 8, depth = 0.10, lean = 0.45 }` puts teeth on a curve (birch). Presets carry today's shapes under neutral names: `lobed`, `serrate`, `lanceolate`, `narrow`, `oval`,
`oblong`, `palmate`, `ivy`, plus the forms `needle_bundle`, `needle_spray` and `scale_spray`. A recipe names a preset, writes its own, or changes one field of a preset.

Details that decide whether the bytes match:
- Box uses `0.94 + 0.08·(1 − t)`. That is not `1.02 − 0.08·t` in floating point. Give the curve `from = "tip"`.
- Oak's rows are sums such as `z - 0.048` in 32-bit floats. Print the computed rows with Rust's shortest exact form and write those, not the decimals you would work out by hand.
- Draft builds use fewer rows (`rows_draft`), and draft oak a different curve.
- `build_opaque_leaf` scales length, width, curl and fold per shape (`leaf_mesh.rs:24–33`). Those factors belong to the preset.

### 4.2 Veins

`textures.rs:850–985` already has five patterns. The recipe names one and gives its numbers:

```toml
[foliage]
veins = { pattern = "pinnate", pairs = 5.2, steep = 1.0 }     # fern leaflets: 17.0 and 0.34
# others: "none" · "parallel", ribs = 11 · "needle" · "palmate", angles = [-1.361, -0.681, 0.0, 0.681, 1.361], base = [0.5, 0.08]
```

The code tests them in this order: none, parallel, needle, palmate, pinnate. So a succulent with an oak leaf has no veins today, and the recipes must say so: `none` for all succulents and fungi,
`parallel` for all grasses and palms. Wheat and lavender count as `herbaceous`, so they get pinnate veins; wrong for wheat, but it stays until step 8 of the goal reaches it.

For real leaves this is not enough: vein pairs should end in the teeth or lobes. In phase B the pattern takes its ends from the outline. An own picture (`veins = { picture = "…" }`) covers the rest.

### 4.3 Flowers

A flower is a list of petal rings from the outside in, each with an outline as in 4.1, then stamens and a centre. A `head` repeats a flower, a fruit or bristles along an axis. Together they cover the
rhododendron truss (7 flowers of 5 petals and 4 stamens), wisteria (42 racemes of 38 flowers with two petals), sunflower (260 florets, 24 bracts, 2 × 18 petals), lavender (10 whorls of 4), wheat
(11 × 2 grains with awns), pampas (7 plumes of 320 bristles), the meadow grass panicle and the saguaro flower (3 × 13 petals, 70 stamens). Season comes from the part's `when`.

### 4.4 Bark

Two layers of work.

**Phase A: named patterns, open numbers.** The twelve styles are ten drawing functions in `textures.rs:235–418`. They get neutral names and keep their code: `furrows`, `plates`, `scales`, `lenticels`,
`braided`, `smooth`, `fibres` (three styles share it), `rings`, `skin`, `culm`. Around them, seven `match style` tables become fields of the preset:

| Table | Field |
|---|---|
| `textures.rs:496` normal strength, 1.4 to 9.2 | `normal` |
| 609 shade in cracks; 623 roughness | `cavity`, `rough` (three and four formulas, chosen by name) |
| 640–740 colours | `tones` = `two_layer`, `paper`, `plates`, `skin`, `weathered`, `plain`, `cork` |
| 721 warm tone in cracks | `warm` |
| 745 bleached ridges; 766 moss; 772 lichen | `bleach`, `moss`, `lichen` |
| `noise.rs:260` relief of the mesh | `relief` |
| Birch foot and fork scars | `foot`, `fork_scar` |

The cell counts of each pattern (furrows `13 × 3`, plates `13 × 6` and `30 × 13`, and so on) become `cells`. They must be whole numbers or the texture shows a seam.

**Phase B: a stack.** `layers = [{ kind = "cells", … }, { kind = "flakes", … }, { kind = "lenticels", … }, { kind = "rings", … }, { kind = "grain", … }, { kind = "patches", … }]`, combined by height. New barks (beech, cherry, plane)
use it from the start. Old patterns move over when their species is rebuilt. A stack that reproduces all ten functions bit for bit is not worth trying.

Three recipes (`english_oak`, `norway_spruce`, `saguaro_cactus`) use a scan, so their drawn patterns are never baked for them. `furrows` still serves `fallen_log`; `scales` and `skin` serve nobody.

### 4.5 Scans

`crates/sylva-mesh/surfaces/surfaces.toml` lists every scan: files, size of the area in metres, `kind` (bark, leaf, accent), `layout` (tile, strips, traced leaves, parts of a mushroom) and the regions
that `mushroom.rs` and `cactus.rs` hold as constants. `surfaces.rs` reads that list. A recipe may also name a folder next to it with the same file inside. Then gate 10's agent can add a scan without Rust.

## 5. Two recipes in the new format

### 5.1 An existing one: `echeveria_rosette`

`variant` is gone, everything else above `[[part]]` stays as it is. Every number below is in `families.rs:2114–2180` and `3647–3700` today.

```toml
id = "echeveria_rosette"
display_name = "Echeveria Rosette (Echeveria elegans)"
family = "succulent"
default_seed = 8011
accent_color = [0.72, 0.24, 0.34]

[growth]                       # unchanged: height 0.22, crown_radius 0.28, crown_base 0.0, trunk_radius 0.04, exposed_roots 0
[bark]                         # unchanged, with pattern = "smooth" for style = "smooth_grey"
[foliage]                      # unchanged, plus:
veins = { pattern = "none" }

[wind]
sway = 0.0
rate = 0.0
gust = 0.0

[[part]]
name = "rosette"
stream = "shared"
[part.place]                   # u runs from 0 in the bud to 1 at the rim; lengths are shares of the plant's radius
rule = "spiral"
count = 52
angle = 2.3999632              # radians between one leaf and the next
reach = 0.145                  # · sqrt(u)
lift = 0.13                    # · (1 - u)
rim_lift = { from = 0.75, by = 0.01 }          # metres
tilt = { base = 0.22, gain = 1.28 }            # radians
[part.leaf]
form = "fleshy"
length = { base = 0.35, gain = 0.65, power = 0.75 }
width = 0.44                   # of the leaf's length
thickness = 0.14               # of the plant's radius
cup = 0.08
outline = { curve = "sine", power = 0.55, base = 0.65, gain = 0.55 }
colour = { from = [0.16, 0.34, 0.30], to = [0.56, 0.24, 0.34], power = 1.4, amount = 0.52, shade = [0.68, 0.36], jitter = [0.90, 1.10] }
tip_colour = { colour = [0.86, 0.34, 0.42], from = 0.86, power = 1.2, amount = 0.72 }
```

`agave` is the same part with other values: count 36, reach 0.12, lift 0.24, no `rim_lift`, tilt gain 1.05, width 0.22, thickness 0.045, `outline = { curve = "taper", power = 1.25, least = 0.03 }`, colour from the
season with jitter 0.88 to 1.12, no `tip_colour`, and `tip_spine = { length = 0.068, radius = 0.006 }`, `teeth = { pairs = 5, length = 0.014, radius = 0.0038 }`. One code path, two recipes.

Writing it out shows two faults to fix in step 8 of the goal, not here: the echeveria ignores its own `summer_color`, and `growth.height` does nothing for either plant.

### 5.2 A planned one: `dog_rose`

Its definition does not exist yet, so **these sizes are placeholders** that show the format. Take the real ranges from `quality/species/dog_rose.toml`.

```toml
id = "dog_rose"
display_name = "Dog Rose (Rosa canina)"
family = "shrub"
default_seed = 6101

[growth]
height = 2.2
crown_radius = 1.4
crown_base = 0.0
trunk_radius = 0.012

[individuals]
height = [1.5, 3.0]
leaflet_length = [0.018, 0.035]
flower_width = [0.040, 0.055]
hip_length = [0.014, 0.022]

[bark]
pattern = "culm"
base_color = [0.16, 0.15, 0.08]
crevice_color = [0.09, 0.07, 0.04]
upper_color = [0.17, 0.24, 0.08]

[foliage]
deciduous = true
leaf_length = 0.09
leaf_width = 0.07
twig_length = 0.35
summer_color = [0.07, 0.17, 0.05]
spring_color = [0.14, 0.28, 0.07]
autumn_color = [0.36, 0.22, 0.05]
sss_color = [0.30, 0.48, 0.12]
veins = { pattern = "pinnate", pairs = 7.0, steep = 0.8 }

[wind]
sway = 0.08
rate = 0.85
gust = 0.28

[[part]]
name = "canes"
place = { rule = "scatter", count = 14, radius = 0.25 }
[part.stem]
height = 1.0                                  # of growth.height
radius = 0.007
taper = 0.35
curve = { rise = 1.1, bend = 1.5, late = 0.6 } # upright first, then arching over
sides = 8

[[part]]
name = "prickles"
on = "canes"
place = { rule = "along", count = 45, from = 0.03, to = 0.85, angle = 2.4 }
[part.spine]
central = 1
length = 0.007
curve = 0.9                                   # hooked downward
pad = 0.6                                     # wide foot

[[part]]
name = "shoots"
on = "canes"
place = { rule = "along", count = 11, from = 0.25, to = 1.0, angle = 2.4 }
[part.twig]
length = 0.35
radius = [0.003, 0.0012]
prototypes = 8
arrangement = "alternate"

[[part]]
name = "leaves"
on = "shoots"
when = { seasons = ["spring", "summer", "autumn"] }
place = { rule = "along", count = 9, from = 0.1, to = 1.0, angle = 2.4 }
[part.leaf]
form = "flat"
length = { trait = "leaflet_length", usual = 0.026 }
width = 0.62
outline = { preset = "oval", teeth = { count = 14, depth = 0.05, lean = 0.6 } }
leaflets = { pairs = 3, end = true, stalk = 0.02, spacing = 0.02 }
fold = 0.25

[[part]]
name = "flowers"
on = "shoots"
when = { seasons = ["summer"], age = [0.4, 1.5] }
place = { rule = "tips", share = 0.7 }
[part.flower]
width = { trait = "flower_width", usual = 0.047 }
rings = [{ count = 5, outline = { preset = "oval", notch = 0.12 }, tilt = 75, cup = 0.2, colour = [0.82, 0.55, 0.60], centre_colour = [0.90, 0.86, 0.80] }]
stamens = { count = 60, length = 0.009, tip = [0.78, 0.55, 0.10] }

[[part]]
name = "hips"
on = "shoots"
when = { seasons = ["autumn", "winter"], age = [0.4, 1.5] }
place = { rule = "tips", share = 0.7 }
[part.fruit]
length = { trait = "hip_length", usual = 0.018 }
width = 0.62
profile = [[0.0, 0.10], [0.15, 0.62], [0.45, 1.0], [0.80, 0.70], [1.0, 0.28]]
stalk = { length = 0.018, radius = 0.0011 }
colour = [0.62, 0.07, 0.03]
```

New compared with today's shrubs: `leaflets`, the petal `notch`, and prickles on a stem (the code only puts spines on cactus ribs).

## 6. Before you start

- **Freeze a committed state.** The working tree held uncommitted work when this was written. Steps 2 to 6 of the goal still change the six exemplars on purpose. Whoever changes a plant on
  purpose re-freezes that plant in the same commit and says so in `quality/LOG.md`.
- One commit per step. If a step needs a re-freeze that this plan does not announce, stop: the step is wrong.
- `recipe.toml` is one of the exported files, so it changes whenever a recipe does. The frozen list keeps it apart.
- New fields: `#[serde(default, skip_serializing_if = …)]`, or every species' `recipe.toml` and the recipes built by hand in `sylva-usd/src/lib.rs:3270, 3416` and `sylva-growth/src/lib.rs:222` break.
- Every field that reaches a texture must be in `cache_key` (`textures.rs:39`). Step 9 replaces its hand-kept list.

## 7. Steps

"Same" means `sylva freeze --check` reports no change on all 34 species.

### Phase A: same bytes

**Step 1. The freeze check.** Start here; it touches no generator code.
- New file `crates/sylva-verify/src/freeze.rs`, new command in `sylva-cli/src/main.rs`: `sylva freeze [species…]` writes `quality/frozen.json`, `sylva freeze --check [species…]` compares and exits with an
  error on a difference. `sha2` is already a dependency of `sylva-verify`, with `inputs::hex` to print hashes.
- *Files:* make `export` in `repeat.rs` public and use it with 10 threads. One hash per exported file, so a difference names the file. `recipe.toml` goes under its own key, `recipe`, which `--check` reports but does not fail.
- *Shapes:* the export covers one seed in one season. Twelve more cases run inside the process through `generate_as(recipe, seed, season, opts)` with 64-pixel textures and no detail levels: seeds `default_seed + 1, + 2, + 3`;
  ages 0.05, 0.3 and 1.4; spring, autumn and winter; one draft build; one with `EditOp::PrunePlane { lineage: "0", t: 0.62, plane_normal: [0, 1, 0], spawn_regrowth: true, emit_debris: true }`; and seed `+ 1` in winter at age 0.3.
- Hash for a shape: positions, normals, uvs, colours, wind weights, material ids and indices of the skeleton, proxy, debris and every prototype mesh, as little-endian bytes; prototype names; all columns of the placed organs;
  branch points and radii; bones; the eleven textures; tints and roughness. Leave out `timings`, `species_id` and `display_name`.
- The file also records the commit, `rustc -V` and the machine type. `--check` on another compiler or machine says "cannot compare" instead of failing: `sin` and `powf` differ in the last bit.
- Tests: the same recipe twice gives the same hash; moving one vertex by one bit changes it; a changed `recipe.toml` alone passes.
- Done when `sylva freeze` followed by `sylva freeze --check` is clean, and a one-digit change in `families.rs:2136` is reported for `echeveria_rosette` and nothing else.

**Step 2. The rename check (gate 12, first half).** `sylva verify --gates 12` gives each recipe random text for id, display name and file name, then compares with the original. Meshes and textures: the shape hash of step 1, which
leaves names out. Exported files: replace the names and compare; read `.usdc` files back with `openusd::usdc::read_file`, since names are compressed inside. Add a test that searches the crates' sources
for registry ids and for `species_id` or `recipe.id` next to `==`, `match` or `contains`, with the list of section 2.6 as exceptions. *Same.* The gate should fail for the 11 species of section 2; if it names others, this plan's table has a hole: fix the table first.

**Step 3. Remove what none of the 34 recipes reaches.** Less code to move. By reading: the plain fern (else arm after `families.rs:809`), the non-pampas numbers at 1785, 1796 and 1814, the spruce and oak arms in `prototypes.rs` (34, 39, 54, 94, 110, 148, 171, 195–197, 291), the vine numbers in its blossoms (215, 216),
the spruce way through `conifer.rs`, `weber_penn.rs`, and the two redundant id tests (`recipe.rs:564`, `families.rs:3730`). *Same.* Prove each with a `panic!` in the arm and a full freeze check before deleting it. A user's own recipe could
still reach the spruce and oak arms, for instance spruce needles on a `palubicki_self_org` tree; loading such a recipe must then say so. The plain blossoms at 213 are also unreached, since no tree recipe has an `accent_color`, but they
stay until the `flower` part exists.

**Step 4. Fields for export behaviour.** `static`, `[wind]`, `[lod] impostor`. `sylva-usd`, `recipe.rs:558`, studio 521 to 528 and 1542 to 1565. *Same.*

**Step 5. The `[collar]` table.** All 15 tests in `collar_sdf.rs` and the 2 in `bark_mesh.rs`, one field per commit, the defaults being what an unnamed tree gets today. `sagebrush` gets `variant = "sagebrush"`. *Same.*
After this the rename check passes for all 34 exports.

**Step 6. Preview sheets.** One camera rule and captions from the plant's form replace 52 name tests. Exported files: *same*. The preview pictures **change**, which is the point: hand-placed cameras per species cannot serve new
species. Look at all 34 sheets once. Until step 8 gives plants their part kinds, take the caption from `family`.

**Step 7. Presets for leaves and veins.** `outline`, `veins` and the per-shape factors as data; `leaf_shape = "oak_lobed"` stays readable as the name of a preset. Start with ivy (a plain table), then willow, olive, box, the default oval, birch, oak, maple, then the
three needle forms. *Same.* A unit test compares every preset's rows bit for bit with the old function; delete the old function afterwards.

**Step 8. The part list.** `Part`, `Place`, `When` in `sylva-core`; a loop in `sylva-mesh/src/assemble.rs` that runs the list with one shared stream and three meshes as `build_specialized` does. Carry the kind on `PrototypeSpec` and use it in `traits.rs:601, 704`.
First user: `echeveria_rosette` and `agave` as in section 5.1, the smallest builder (2 random draws, 74 decimals). *Same.*

**Step 9. The texture key.** Hash the serialised `bark`, `foliage` and accent fields instead of the list in `cache_key`. *Same* files; only the lookup in memory changes.

**Steps 10 to 16. One family each.** Two commits per family: first move the code into functions per part with the same order of draws, then turn numbers into fields and delete the `variant` tests.

| Step | Family | Random calls in the code | Decimals | Watch |
|---|---|---|---|---|
| 10 | Ferns (bracken, tree fern) | 20 | 254 | |
| 11 | Palms | 25 | 232 | Built twice: 238–530 with prototypes, 536–796 as one mesh for drafts. The freeze's draft case covers the second. Keeps its 48 to 52 bones |
| 12 | Shrubs | 29 | 241 | Hedge: the shoots at 120–230 use their own streams, and `continue` at 211 skips draws when pruned |
| 13 | Herbs (sunflower, lavender, wheat) | 29 | 304 | |
| 14 | Grasses (bamboo, pampas) | 38 | 215 | |
| 15 | Chanterelle and moss | 16 | 281 | |
| 16 | Vines, then deadwood | 54 and 57 | 401 and 917 | The wall is drawn before the vine and takes draws from its stream. Deadwood last: most numbers for least gain |

*Same*, each. After step 16 `families.rs` is empty and `variant` is gone. Old recipes that still have `variant` get the matching parts on load, and `recipe.version = 2` marks the new format.

**Step 17. Exemplars and bark.**
- `fern.rs`, `cactus.rs`, `mushroom.rs`, `grass.rs` and `twigs.rs` read `[[part]]` instead of constants. They already use own streams, so they move part by part. *Same.*
- Bark patterns and their tables (4.4), birch foot and scars, `[crown] habit`. *Same.*
- `surfaces.toml` (4.5). *Same.*
- Last, the manifest's `solver` becomes `body`. `manifest.json` **changes** in all 34, and only there: `palm` or `succulent` would no longer say anything true. Raise `schema_version` and re-freeze.

**Step 18. Studio and checks.** Sliders and node names from the part list; test plants from `quality/gates.toml`. *Same.*

### Phase B: bytes change, with a reason

**Step 19. New kinds and fields.** `pad`, `tendril`, `thallus`, `leaflets`, `tears`, outline pictures with holes, single petals, root habits, `level`, `two_ranks`, bark layers. The 34 stay the *same*: nothing uses these yet. Each comes
with a small test recipe in `crates/sylva-verify/tests/recipes/`.

**Step 20. A second user for every path (gate 12, second half).** A check lists every kind, form, pattern and body with the recipes that use it, and fails on fewer than two. After phase A these have one user:
`decurrent`, `excurrent`, `column`, `cushion`, the grass panicle, gills on a `cap`, habits `umbrella` and `column`, patterns `plates`, `lenticels`, `braided`, `scales`, `skin`.
A test recipe would satisfy the letter of the gate but prove little. Real second users prove it, and most are due for 1.0 anyway:

| Path | Second user |
|---|---|
| `decurrent` | european_beech |
| `excurrent`, `scales` | silver_fir |
| `column`, `skin`, `spine` | golden_barrel_cactus |
| `cap` with gills | giant_glowcap (without glow) |
| `cushion` | sphagnum_moss |
| Panicle | common_reed |
| `umbrella`, `plates` | stone_pine |
| `column` habit | common_juniper |
| `lenticels` | yoshino_cherry |
| `braided` | grey_willow |

This pulls ten new species ahead of step 8 of the goal. **That is a decision for the owner of the goal.** The alternative is to let gate 12's second half wait until step 10 and say so in the scorecard.
Do not draw these ten for gate 10's fresh agent.

**Step 21. Merge the duplicates**, together with step 8 of the goal, which rebuilds these plants anyway. Each merge **changes** its species because two pieces of code for one job never give the same bits.

| Merge | Changes |
|---|---|
| Old ferns and palms use the frond of `fern.rs` | bracken_fern, tree_fern, three palms |
| Bamboo, pampas and wheat use the culm and blade of `grass.rs` | giant_bamboo, pampas_grass, wheat_clump |
| `palubicki` and `conifer_whorled` trees use the two newer engines and `twigs.rs` | silver_birch, weeping_willow, japanese_maple, olive_tree, scots_pine, italian_cypress |
| `build_cone` goes, `twigs.rs` cones stay | scots_pine, italian_cypress |
| Chanterelle uses the cap of `mushroom.rs` | chanterelle_cluster |
| `stream = "shared"` goes | All rebuilt species |

**Order against the goal's list.** Steps 1 to 6 can start now; only step 5 touches a file others are editing (`collar_sdf.rs`). Steps 7 to 19 come once the exemplars stop changing. Step 21 is step 8 of the goal.

## 8. Risks

1. **One stream, many parts.** A draw moved, added or skipped shifts everything after it in that plant. Worst where draws sit inside an `if` or a loop that ends early: hedge, vines, deadwood. Counting draws helps: log the count
   per part before and after a move.
2. **Last bits.** Reordered sums, `a - b*t` against `a + (-b)*t` with a different grouping, `powf(1.0)`, a constant folded in 64 bits, a decimal read by TOML as 64 bits and rounded to 32. Compare bits with the old literal, not with a tolerance.
3. **The freeze looks at too little.** It covers 13 cases per species. An arm that only opens at one age or seed can break unseen. Step 3's `panic!` trick finds such arms; add a case when one turns up.
4. **Moving target.** Others change exemplars, exporters and detail levels at the same time, and every such change alters many hashes. Without the rule in section 6 the frozen file becomes noise that people re-freeze without looking.
5. **`[individuals]` names are random seeds.** Renaming `rib_count` to `ribs` changes every saguaro except the authored one. The freeze's extra seeds catch it.
6. **Too many knobs.** With 2,900 numbers exposed, a fresh agent (gate 10) drowns. Presets, defaults and the rule in decision 4 decide whether gate 10 can pass, more than the refactoring does.
7. **A general form that fits no plant well.** Fronds are the test: palm and fern differ in more than numbers (stiff pleats, unrolling tips). If one kind needs a switch per user, split it.
8. **Gate 12 passes on paper.** Fields such as `[collar] upper` describe what one birch needed. In step 21, ask of each field whether a second tree uses it; if not, derive it from the trunk or drop it.
9. **Old recipe files.** Users' recipes with `variant`, `leaf_shape` or `style` must still load and give the same plant. Keep one old copy of each of the 34 recipes as a test.
