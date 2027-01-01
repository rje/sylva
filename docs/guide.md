# Guide: from nothing to a plant in your engine

The `sylva` commands work in any folder, and `sylva guide` prints these texts without the repository. Paths such as `engines/` and `packs/` are folders of the repository. Lengths are in metres, angles in degrees, colours are linear RGB from 0 to 1.

| Step | |
|---|---|
| 1 | [Install](#1-install) |
| 2 | [First picture](#2-first-picture) |
| 3 | [A species of your own](#3-a-species-of-your-own): the steps, [which plant to start from](#which-plant-to-start-from), [typical mistakes](#typical-mistakes) |
| 4 | [Look for mistakes](#4-look-for-mistakes) |
| 5 | [Export](#5-export) |
| 6 | [Blender](#6-blender), [Unreal](#7-unreal), [Unity](#8-unity), [others](#9-other-engines) |
| 10 | [Detail levels](#10-detail-levels) |
| 11 | [Wind](#11-wind) |
| 12 | [Seeds, ages, seasons](#12-seeds-ages-seasons), [packs](#packs-many-plants-from-one-file) |
| 13 | [Sylva Studio](#13-sylva-studio) |
| 14 | [Letting an AI agent do it](#14-letting-an-ai-agent-do-it) |
| 15 | [Known limits](#15-known-limits) |

## 1. Install

**Download.** The releases page of the repository has the `sylva` program for Windows and Linux (x86-64) and for both kinds of Mac. Unpack it and put it on your path.
Drawing pictures needs a graphics card that Metal, Vulkan or DirectX 12 can use; exporting plants does not. The programs are not signed: a Mac refuses one that a browser
downloaded until you run `xattr -d com.apple.quarantine sylva`, and Windows asks before the first start. `SHA256SUMS` lies beside the downloads. The window, `sylva-studio`, is not among them.

**Or build it** with the current stable [Rust](https://rustup.rs):

    git clone <address of this repository> sylva
    cd sylva
    cargo build --release
    alias sylva="$PWD/target/release/sylva"

Nothing else has to be fetched: recipes and scanned surfaces are inside the program.

Before you install anything you can [grow plants in the browser](https://rje.github.io/sylva/grow.html), and change the text of their recipes there.

## 2. First picture

    sylva list-species                       # 548 plants and 15 stones, corals and the like; --family shrub shows one group, --json is for programs
    sylva render english_oak

The picture is `renders/out/english_oak_sheet.png`: the plant from the front and from higher up, its foot, and a close view. One command draws one kind of sheet;
`sylva render --help` lists the others, such as
`--seasons`, `--seeds` and `--lods`. `sylva views english_oak` draws the ten fixed views that every species is judged by, from half a metre to 300 m.

## 3. A species of your own

No Rust is needed: a species is one text file. Start from the plant that is *built* most like yours: how it grows matters more than how it looks, because leaves, bark,
colours and sizes are easy to change. [The map below](#which-plant-to-start-from) helps to choose.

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

A good order: sizes, then the way it grows, then leaves, then colours and bark, then flowers and fruit. Look at the picture after each. What to change first:

| Field | What it does |
|---|---|
| `[growth] height`, `crown_radius`, `trunk_radius` | Size of the grown plant |
| `[foliage] leaf_length`, `leaf_width` | Size of a leaf |
| `[foliage] summer_color`, `spring_color`, `autumn_color`, `sss_color` | Colours of leaves; `sss_color` is light through the leaf |
| `[foliage] deciduous` | `true`: leaves take their autumn colour. When they fall, `leafy` in `[nodes]` says |
| `[bark] base_color`, `crevice_color`, `upper_color` | The bark. On soft plants `upper_color` is the colour of the stems |
| `[individuals]` | Ranges that each seed draws its own sizes from. **They win over the fields above**: see the first of the typical mistakes |

The graph in `[nodes]` sets the form.

Useful while working:

    sylva watch downy_oak.toml --view leaf_0.5m      # one view, larger; also plant, bark_0.5m, fork_3m, above ...
    sylva watch downy_oak.toml --season autumn --seed 7
    sylva watch downy_oak.toml --once                # draws once and stops, for scripts
    sylva render --seeds downy_oak.toml              # four individuals
    sylva render --seasons downy_oak.toml            # the four seasons
    sylva watch downy_oak.toml --view plant --size 1400   # for grasses and small flowers: the sheet puts a figure beside them and shows little of them

Herbs, grasses and shrubs draw in seconds; a spruce or a palm with divided leaves takes minutes. `watch` writes its picture beside the recipe, `render` to `renders/out`.

### Completion and checks in your editor

[recipe.schema.json](recipe.schema.json) is a JSON Schema of the recipe, made from the same comments as [fields.md](fields.md). In VS Code with the extension
"Even Better TOML", or any editor that uses Taplo, put this in the first line of your recipe, with the path to the file:

    #:schema ./recipe.schema.json

`sylva schema --out recipe.schema.json` writes the schema of the Sylva that you have.

A recipe may say `recipe_version`; without it, it counts as version 1. When a later Sylva renames or moves a field, it raises the version and upgrades older recipes
as it reads them, so yours go on working. A recipe from a newer Sylva than yours is refused with a message that says so.

### Which plant to start from

**First look whether it is there already**, perhaps under another name: `sylva list-species` prints name, group and full name with the Latin one.
`sylva find heart leaves` or `sylva find pod` shows plants whose recipes speak of that.
A near relative of your plant is the best start, better than the general advice below.

Look at a candidate with `sylva render <name>`, and read its recipe with `sylva recipe <name>`. Fields that a recipe leaves out have defaults. [fields.md](fields.md)
lists every field with its type, its default and what it does. Sylva Studio, the window that has to be built from source, shows them all too. Every plant is built by its graph, in `[nodes]`.

| Your plant | Start from |
|---|---|
| Broadleaf tree with a round crown | `european_beech`, `common_ash` (leaves of leaflets), `empress_tree` (huge leaves, stout limbs, flower heads) |
| ... with hanging twigs | `silver_birch`, `weeping_willow` |
| ... on stilt roots or legs, or with pillar roots | `red_mangrove`, `twisted_hollow_tree`, `banyan_fig` |
| Conifer with rings of boughs | `silver_fir`, `norway_spruce` (scanned bark), `european_larch` (tufts of needles) |
| Pine with cushions of foliage; slim column | `scots_pine`; `italian_cypress` |
| Shrub, a mound of foliage | `common_hazel`, `european_holly` (evergreen) |
| Arching, prickly or upright canes | `dog_rose`, `forsythia`, `ocotillo` |
| Carpet of low woody stems | `bilberry` |
| Stems that creep over the ground | `golden_pothos`, `pumpkin_vine` |
| Clipped hedge | `boxwood_hedge` |
| Climber on a wall | `english_ivy` (clings), `wisteria_vine` (winds, flower chains) |
| Herb or flower | `oxeye_daisy` (one flower on a stem), `foxglove` (a spire) |
| Reed, rush, cattail, cereal | `common_reed`, `broadleaf_cattail`, `wheat_clump` |
| Huge leaves on thick stalks | `taro`, `lobster_claw_heliconia` |
| Mat with flowers on short stems | `white_clover`, `wood_anemone` |
| Low grass; big tussock | `meadow_grass`; `pampas_grass` |
| Bamboo; moss cushion | `giant_bamboo`; `forest_moss_cushion` |
| Fern with divided fronds | `lady_fern`, `bracken_fern` (divided once more), `tree_fern` (on a trunk) |
| Fern with simple leaflets, in a funnel | `sword_fern` |
| Fern with undivided fronds | `harts_tongue_fern`, `staghorn_fern` (forked) |
| Palm with one trunk | `coconut_palm`, `date_palm` (feathers), `fan_palm` |
| ... in a clump, or with leaves divided twice | `areca_palm` |
| Pea, bean, vetch: thin branched stems, leaves of leaflets, pods | `garden_pea` |
| Grass with a dense spike, millet, timothy | `pearl_millet` |
| Rosette of thick leaves | `agave`, `echeveria_rosette`, `aloe_vera` |
| Cactus, pads on pads, forked limbs with tufts | `golden_barrel_cactus`, `prickly_pear`, `joshua_tree` |
| Clump of cactus columns | `tree_euphorbia`, with the spines of `golden_barrel_cactus` |
| Bromeliad: a funnel of stiff leaves round a flower or fruit | `tank_bromeliad` |
| Log, dead trunk | `fallen_log`, `weathered_snag` |
| Mushroom with stem and cap | `porcini`, `common_morel` |
| Shelf fungus, fantasy | `giant_glowcap`, `shelf_fungus_tower`, `twisted_hollow_tree` |


#### Broadleaf trees: `solver = "decurrent"`

Branches grow toward points, so you shape the crown and the branches follow. In the order of the graph:

- **Values at the top** say how big a tree of this age is: `tall`, `wide`, `foot` (thickness at the ground), `share` (how large its twigs are). `base_` is the height of the lowest leaves, `belt` that of the widest place, `fork` where limbs may leave the trunk.
- **The crown** is a heap of balls. `billow` counts them, `billow_size` and `bulge` make them uneven, `missing` leaves some out. `billows` are the points in them, `light` keeps those that branches should reach.
  `billow_up` is where a ball stands between the lowest (about -0.7) and the highest (1), and `billow_out` how far out it may stand there: this is the outline. Its last exponent makes the shape: near 0.4 a full dome, near 1 a cone, and larger below than above
  a tree that is widest at the foot. The crown comes out up to a tenth narrower than `crown_radius`; `sylva watch` prints how wide it really is.
- **The wood**: `stem` is the trunk and `limbs` the first boughs, drawn as lines. `branches` is a `grow`: from those lines toward the `light`, a `step` at a time, crooked by `crook`, thicker the more ends hang on it. **Its `where` and `sprout` say where branches may grow at all, and what lies outside gets none, without a word.** Limbs of your own, lower or further out than the old ones, stay bare until you widen both. `roots` run from the foot into the ground.
- **The twigs**: `ends` and `sides` are the places, `twigs` puts the group `twig` there. In it stand `leaves_at` (how many leaves, how bunched), `buds` and what the tree bears. `foil` is one leaf, or the groups of a leaf of leaflets.
- **More wood**: stilts (`red_mangrove`), hanging roots (`banyan_fig`), trunks split into legs (`twisted_hollow_tree`) and hanging shoots (`weeping_willow`) are lines of their own that join the same `bark`.

`english_oak` wears scanned oak leaves (`scan = "oak_leaves"` in its `foil`, and the same scan in `[nodes.leaf_picture]`): take it for oaks.

#### Conifers: `solver = "excurrent"`

- **Rings of boughs** (`silver_fir`): `boughs_at` sets rings on the `stem`, `between_at` weaker boughs among them. `tiers` is the number of rings, `reach_` how far a bough goes, `rise_`, `sag_` and `lift_` how it stands, hangs and turns up at the end.
  `sprays`, `uppers`, `tassels` and `cones` are what sits on them. Fewer rings on a tall tree leave it in tiers with air between.
- **Cushions** (`scots_pine`): a few `limbs`, points in the form of cushions at their ends (`seats_`), and a `grow` that brings wood to them. `bare_` is the bare share of the trunk, `widest` the height of the widest place.
- **A column** (`italian_cypress`): steep `limbs`, and `arms` from them that end at the skin of the column.
- `spray`, `tip`, `tassel` and `cone_twig` are the twigs, `needle` one needle, `cone` one cone. The size of the cones stands in `[individuals]`: `cone_length` and `cone_width`, in metres, each a range.

#### Shrubs

Shrubs are graphs with `solver = "shrub"`, which only says that they are woody. They share four layouts; start from the one that is closest.

- **A mound** (`common_hazel`, `european_holly`, `rhododendron`): `ends` are the places where shoots stand, spread over a heap of balls. `limbs` is a `reach`: wood that runs from the `feet` to all of them and forks on the way.
  `spacing` in the points decides how dense and how heavy the shrub is.
- **Canes** (`dog_rose`, `forsythia`, `bramble`): `canes` are lines with a lean and a bend, `rods` grow from them, and `fit` makes all of them together as wide as `crown_radius`. Thorns are copies along the canes.
- **A carpet** (`bilberry`): shoots side by side, held by runners under the ground. **A clipped hedge** (`boxwood_hedge`): shoots inside the faces of a box, one metre long, to be set in a row.
- **Creeping stems** (`golden_pothos`, `pumpkin_vine`): lines over the ground.

`[nodes.shoot]` is a shoot with its leaves, `[nodes.foil]` one leaf, and `flower`, `fruit`, `catkin`, `pod` and so on are what it bears. When they show stands in `flowering` and in the `when` of their points; `leafy` is the share
of leaves in each season.

#### Climbers: `solver = "vine"`

Graphs as well. They grow on a wall that Sylva makes itself, not on your geometry; `support = 0` in `[nodes]` leaves the wall out of the export.

- **Clinging** (`english_ivy`): `stems_` creep up the wall, `branches` and `twigs_` leave them to both sides, and `sprays` of leaves stand on all of them. `apart` in the sprays decides how dense the cover is. `[nodes.blade]` is the lobed leaf.
- **Winding** (`wisteria_vine`, `honeysuckle`, `rangoon_creeper`): `trunks` wind round each other, with the turns per metre in `wind_`; `limbs` run along the wall at the heights in `level_at`. Shoots, flower chains and pods hang on them.

#### Herbs, flowers, reeds and everything else, as a graph: `[nodes]`

Shrubs, climbers, herbs, flowers, reeds, cereals, cacti, mushrooms, palms, ferns, grasses, vines on a pole, logs, water plants and fantasy are graphs of general operations. Studio draws them and lets you edit them (the Graph tab); the file is the same graph.
A graph is a set of named blocks. `@name` in an input is a wire from that block, and the block called `out` is the plant. This is a whole plant, a tuft of leaves on a short stem:

```toml
[nodes]
stem_line = { op = "line", length = "height * 0.5", rise = 90 }
stem = { op = "sweep", line = "@stem_line", radius = "0.006 * (1 - 0.6 * t)" }
places = { op = "points", on = "@stem_line", count = 9, at = { t = "0.2 + 0.8 * i / n", a = "i * 0.382" } }
leaves = { op = "copy", what = "@frond", at = "@places", turn = 180, lean = "mix(-20, -65, i / n)", size = "rand(0.8, 1.1)", variants = 4 }
painted = { op = "paint", what = "@stem", colour = "leaf * 1.3", to = "leaf" }
out = { op = "merge", of = ["@painted", "@leaves"] }

[nodes.frond]
long = "draw(0.08, 0.10)"
rib = { op = "line", length = "long", rise = "90 - 40 * t", steps = 10 }
blade = { op = "sheet", line = "@rib", left = "0.25 * long * sin(3.14 * t) ^ 0.7", right = "0.25 * long * sin(3.14 * t) ^ 0.7", fold = 20 }
out = { op = "paint", what = "@blade", colour = "leaf", to = "leaf" }
```

- **Blocks that make or change a shape.** `line`, `curve`, `project` (a line drawn on a surface), `reach` (wood from feet to goals, forking on the way), `points`; `sweep` (a cross-section carried along a line), `revolve`, `sheet`, `solid`; `displace`, `bend`,
  `fit` (lines made as wide and high as asked), `wear`, `voronoi`; `copy`, `merge`, `part` (its name in the export), `paint`. Names and meaning are close to Houdini's.
- **Solid things**, such as rocks and walls (`solver = "prop"`): `solid` is a shape given by a formula that is above 0 inside. `blend` melts those in `of` together over `soft` metres, takes away `cut`, or keeps only what is `within`.
  `fracture` breaks one into pieces of about `size` with a `gap` between. `settle` lets the copies in `what` fall on the ground or `on` something, until they rest. `coat` lays a layer `deep` where the formula `where` says, such as snow on what faces up. `cell` is how fine the result is.
  They take skins as well as solids, and what they make can go into the next one. Fifteen are built in: `sylva list-species --family rock`, `--family coral`, and driftwood. Their shared group `stone_skin` gives any solid the surface of weathered stone, with moss, lichen, stains and beds to taste. [Blocks](blocks.md) ends with a whole stone to start from.
- **Blocks that make a value.** `pattern`, `measure`, `ramp`, `random`, `mix`, `image` (a scan: `of` is its name, `give` is `"colour"`, `"slope"` or `"height"`). Any formula uses them by name, without `@`.
- **A table without `op` is a group**, a part of the graph that `copy` runs. `variants` is how many different ones are made and shared; without it copies that are handed different values by `with` differ, and all others are one piece. `with = { stage = "rand(0, 1)" }`
  hands values in. `apart = [reach, share]` leaves out copies that come too close to one of the same kind, anywhere on the plant: `reach` is how large one is, and at a `share` of 1 they just touch.
  `sink` pushes a copy back along the way it faces; one that should start in the middle of a line needs no `sink`, only points without `a`. A group may copy itself, for limbs on limbs, as long as something ends it: hand in `deep = "deep + 1"` and let the `count` become 0.
- **Shared groups** are parts of graphs that many recipes use: the picture of a leaf with netted veins, a forking twig with leaves, a bunch of fruit, a cone, a stone wall. `sylva shared` lists all 44, `sylva shared netted_leaf` prints one.
  A group starts from one with `shared`, and what stands beside that comes on top: a named number, one input of a block, or a whole block with its own `op`.

  ```toml
  [nodes.leaf_picture]
  shared = "netted_leaf"
  veins = 9                # one of the numbers at the top of the shared group

  [nodes.leaf_picture.out]
  open = 1                 # one input of its block `out`
  ```

  Your own go into a folder `shared` next to your recipe, one file for each, `shared/my_leaf.toml`; a shared group may start from another one. A file there with the name of a built-in one is taken instead of it.
  The `recipe.toml` in an export has everything filled in, so it needs no other file.
- **Lines from points.** `line` with `from = "@places"` starts one line at every point, and with `way` it heads where a formula says. `p` is then how far along its bearer it stands, from 0 to 1, `v` the same in metres, and `r` how thick the bearer is there.
- **Any number may be a formula.** It can use the place (`t` along, `a` round in turns, `x y z`, `r`, `nx ny nz`, `way` for the direction of a line), which one (`i` of `n`, `rand(lo, hi)` for each, `draw(lo, hi)` once per group or plant), and what
  every group knows: `height`, `trunk_radius`, `crown_radius`, `age`, `spring summer autumn winter` and `dead` (1 or 0), the recipe's colours `base crevice upper_bark leaf accent`, `sky` (the way up, seen from inside the group), and every
  name in `[individuals]`.
- **Directions.** A thing grows along its own Y, and its upper side looks to −Z. `rise = 90` is straight up. A copy on a line stands out from it; `turn = 180, lean = L - 90` leans it by `L` degrees from the way along.
- **Material.** `to` in `paint` is `wood`, `leaf` or `flesh`. 
- **The bark of a tree.** A `sweep` with `join = true` makes one skin of trunk, limbs and roots. `displace` it with `by` (metres outward) and `paint` it with `colour`: the formulas may use `a` and `v` (round and along the limb), `r`, `level` (0 is the trunk), `y` and `q` (how near the foot of another limb is). `radius` shapes the trunk alone, such as its swollen foot or hollows (`wave(5 * a)` makes five); limbs are as thick as their lines. `soft` is how wide the seam is where a limb leaves another (0 for none), `high` how many metres up trunk and limbs are one solid. `part` with `called = "wall"` makes roots upright walls. `[nodes.bark]` of any tree is an example.
- **Things on bark.** `points` with `on = "@bark"` and a `spacing` stand all over it; `where = "(r > 0.05) * (y > 1)"` chooses stout wood above the ground. A copy there with `fuse = true` becomes part of the bark. Its `way` points along the limb, `nx ny nz` outward, and inside the group `under` is the colour of the bark there. `paper_birch` makes its curls so.
- **Pictures.** `paint` with `tile = 1` and no `what` draws the picture of the bark, with `to = "leaf"` that of the leaf, or with `to = "flesh"` that of flowers and fruits, from formulas over a square `u v`: `colour`, `rough`, `relief` in metres, `open` (how much sky a spot sees, 0 to 1), and `through` for the light a leaf lets pass.
  Patterns repeat with the picture by themselves. The shared groups `plated_bark` and `netted_leaf` show how; `english_oak` uses two scans. `[bark] tile` then says how many metres the picture covers.
  What differs from leaf to leaf then goes into `tint`. One picture for each of the three; `agave` paints the marks that its leaves leave on each other in the bud.
- **Wind** needs nothing: what is swept along a line bends along it, and what sits on it goes along. `part` with `still = true` keeps a thing from bending, and with `limbs = true` every line of a skin sways on its own, as the canes of a shrub do.

**Herbs and flowers** share one layout; `oxeye_daisy` is a good one to read, and to change by a few numbers.

- `[nodes]` places the plant: `shoots` (leaves from the ground) and `stems`, with their counts, and the values that follow the season: `bare` (leaves only), `budding`, `fruiting`, `dried` (0 to 1) and `gone`. To let it flower
  in another season, change those lines. `foot` is the radius of the ground it stands on.
- `[nodes.<name>_leaf]` is a leaf: `long` and `wide` give its size, `shape` its outline, `tooth` and `cut_` its teeth, `droop_` its bend.
- `[nodes.stem]` is a stem with its `leaves`, `branches` and `head`; `[nodes.<flower>]` is a flower, bud or fruit, from `petals`, `body` (cups, pods, spikes) and `florets` (stamens, hairs, the disc of a daisy).
- Petals are in metres, not in shares: a daisy's is 0.0175 long.

[The reference](blocks.md) has every block, every input and everything a formula may say. An unknown operation, input or name is refused, with the closest known one. Good ones to read: `amanita_mushroom` (written by hand,
with comments), `papaya`, `golden_barrel_cactus`, `joshua_tree` (limbs that copy themselves).

Mistakes: a group called `leaf` hides the colour `leaf` and is refused as a circle: choose another name. Many small things without `variants` make the plant slow and large; `fuse = true` puts tiny ones (stamens, spines) into the model that carries them. `growth.height` only counts where a formula says `height`.
Up to version 1.1 such plants were written in `[assembly]` or `[forb]`. Those tables are gone; a recipe of your own that has one still builds with 1.1.

#### Ferns, grasses, palms

- Ferns with divided fronds: the group `frond` has a `pinna` (a side branch) with a `leaflet`; in `bracken_fern` a long pinna carries smaller ones of its own. `coil` is a frond still rolled up.
- Grasses: `shoot` carries `blade`s that wear one of eight scanned pictures; `meadow_grass` also has a flowering `stem` with its joints and spikelets. A sword fern does not follow `height` exactly and lies flatter the larger
  it is: 0.7 gave 0.81 m, 1.6 gave 2.05 m. For another grass or a cereal start from the graph of `common_oat` or `blue_grama`.
- Cereals with awned ears: `wheat_clump` and `barley` (`straw`, `blade`, `spikelet`, `awn`). A low bushy cushion with flower stalks: `lavender`. One big head full of florets: `sunflower`.
- Palms with one trunk: `trunk` with its leaf scars, `frond` (a feather of `leaflet`s or a fan of `pleat`s), `boot` (the foot of an old leaf), `rag` (fibre) and `cluster` (flowers, fruit). How many leaves, how long and how much of the trunk wears old feet stands in the values at the top and in `[individuals]`.

### Leaf outlines

[Make a leaf](guide/leaf.md) and [make a bark](guide/bark.md) go through both from the outline to the picture, and [match a photo](guide/photo.md) shows how to work from a photograph.

A leaf is a `sheet` along a line, and its half width at each place from foot to tip is a ramp. This is much like a birch:

    shape = { op = "ramp", by = "t", keys = [[0, 0.2], [0.24, 1], [0.58, 0.55], [1, 0]] }

Saw teeth and lobes are part of the same formula: see `[nodes.foil]` in `silver_birch` (teeth), `sugar_maple` (lobes) and `common_ash` (leaflets).

### Typical mistakes

- **A changed value does nothing.** `[individuals]` has a range for it. For counts and sizes that only the graph knows, such as `stem_count`, `petiole_length` or `<part>_length`, the
  recipe's own seed takes the middle of the range. `height`, `crown_radius`, `trunk_radius`, `leaf_length` and `leaf_width` keep their values for
  the recipe's own seed, and other seeds draw from the range. Change or remove the range together with the value.
- **The height is not quite the one you set.** Leaves, flowers and bent stems reach above or stay below it, often by 10 to 25%. The sheet prints the real one as `H=`: correct `height` by it.
- **A range does nothing.** A name in `[individuals]` that no formula of the graph uses has no effect; `watch`, `render` and `verify` warn about it.
- **A misspelt field** is refused, with its line and all names that are allowed there: a quick way to look them up.
- **A scan covers your leaves or bark.** Write a `[nodes.leaf_picture]` or `[nodes.bark_picture]` of your own in place of the one that has an `image`.
- **Sizes in centimetres.** Everything is in metres: a leaf of 5 cm is `0.05`.
- **Colours too bright.** They are linear, not what a colour picker shows. A leaf in summer is about `[0.07, 0.15, 0.035]`; hardly anything in nature is above 0.8.
- **TOML tables.** Every line belongs to the last `[table]` above it, so a value of `[nodes]` cannot stand below `[nodes.stem]`.
- **The plant is heavy.** `watch` prints the triangles stored and the parts placed. Compare them with those of the plant you started from.
- **Only one season was looked at.** Flowers, fruit and bare twigs come and go: `sylva render --seasons <file>`.

If `watch` says `these values cannot be grown`, the file is well formed, but a builder stopped on it: take back the last change.

## 4. Look for mistakes

    sylva verify downy_oak.toml --gates 4            # inverted, thin, open or loose pieces, on 36 plants
    sylva lodcheck downy_oak.toml                    # each detail level against the full plant

The line that counts is `4  Geometry  PASS` or `FAIL`. The 36 plants are the grown plant
from many seeds and a few young ones. A small plant takes seconds, a palm two minutes. The table shows, for the worst of them:

| Column | What it means | Usual cause |
|---|---|---|
| inverted | triangles that face the wrong way | stems that fork at a narrow angle, or a bend tighter than the stem is thick |
| degenerate, non-manifold, open edges | triangles without area, edges shared by more than two triangles, holes | parts that run through each other at the same points |
| floating | pieces that touch nothing; "twigs off the bark" are placed parts further than a centimetre from the wood or the part they grow on (a millimetre on plants under a metre) | a leaf stalk that is too short, spines that stand on their pad instead of in it: a `sink` of a millimetre or two helps |
| feet | limbs whose foot shows beside the trunk | a limb thicker than the trunk there |
| kinks | limbs that bend tighter than they are thick | much `crook`, or a lot of noise in the `way` of thick limbs |

Under the table stands which part it is, how far off and where. To find the cause, take one part at a time out of the last `merge` of the graph, or give it `when = 0`, and run `verify` again.

A few are forgiven, because nobody sees them in a game: up to 0.1% inverted triangles and five loose pieces. Hundreds, or pieces that are centimetres away, do show: look there in a close view. Many built-in species have a few
faults too, and some many: `golden_barrel_cactus`, `dog_rose` and most shrubs. `lodcheck` is strict as well. The numbers only find what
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
| `--plant-only` | Exports in seconds: only the plant at full detail, for Unreal with Nanite. No detail levels, far stand-in or stored shade, which other engines need |
| `--levels-only` | Only glTF with the detail levels and the pictures it uses: no full plant, no OpenUSD. A bracken fern takes 5 MB instead of 170 |
| `--target ue5.7` | Adds the attributes of Unreal's Nanite assemblies. Not tested in an engine |
| `--reference` | Also Sylva's own pictures, for the import checks below |
| `--check` | Runs `usdchecker`, if it is installed |

[The delivery contract](05-delivery-contract.md) describes every file, field and formula for people who write an importer.

**The importers are not in the program.** Blender opens the glTF and Unreal the USD by themselves, but wind, detail levels and some material settings need the scripts in the folder `engines` of the source, which is a download of its own:
<https://github.com/rje/sylva/archive/refs/heads/main.zip>. The paths below mean that folder.

## 6. Blender

Tested with Blender 5.1.1. Build with `--gltf`, then run this in Blender's Python console:

```python
import sys
sys.path.append("/path/to/sylva/engines/blender")
import sylva_import
sylva_import.load("/path/to/sylva/out/downy_oak/downy_oak_full.gltf")
```

File > Import > glTF works too, but leaves out the light that passes through leaves and the shade of colour of each twig. The full plant of a large tree has tens of
millions of triangles, drawn as instances. Use `downy_oak.gltf` if that is too much; from some sides its levels come out up to 1.28 times too bright in Blender.

To compare the import with Sylva's pictures, build with `--gltf --reference` and run:

    blender -b --factory-startup -P engines/blender/check_import.py -- out/downy_oak full

## 7. Unreal

Tested with Unreal 5.7.4 on a Mac. All six main plants (oak, spruce, saguaro, sword fern, meadow grass, fly agaric) were brought in and photographed there; oak, spruce, fern and grass sway in
the wind. In your project, switch on

- the plugins *Python Editor Script Plugin*, *Editor Scripting Utilities* and *USD Importer*,
- Nanite Foliage (`r.Nanite.Foliage=True`), before you import, or conifers look thin from some metres away,
- Virtual Shadow Maps (`r.Shadow.Virtual.Enable=1`), or trees taller than about 100 m, seen whole, have no shadows.

The importer warns in the log when one of the last two is off; it changes no settings. Then, in the editor's Python console:

```python
import sys
sys.path.append("/path/to/sylva/engines/unreal")
import sylva_import
plant = sylva_import.load("/path/to/sylva/out/downy_oak")   # saves it in the project
sylva_import.place("/path/to/sylva/out/downy_oak")          # the same, and puts one in the open level
```

`load` saves everything below `/Game/Sylva/<species>_<seed>` and returns a Blueprint to drag into levels: Nanite meshes, placed parts as instances, materials, capsules for
collision where there is thick wood, wind, and for tall plants a flat stand-in for the distance. The folder on disk is not needed afterwards. Loading a plant again renews it, also where it
already stands. The detail levels LOD0 to LOD3 are not brought in.

    python3 engines/unreal/check.py out/downy_oak

does this without a window, in a project of its own, and compares pictures (build with `--gltf --reference`). `UE_ROOT` names another editor than the one in `/Users/Shared/Epic Games/UE_5.7`.

**Many plants in one project**, ready to open:

    python3 engines/unreal/pack.py add --sylva target/release/sylva english_oak silver_birch downy_oak.toml
    python3 engines/unreal/pack.py map

`add` exports each plant with 2K textures, imports it, measures it as `check.py` does, and deletes the export again. The project is `target/unreal/SylvaPlants`; `PLANTS.txt` in it says for
each plant whether it `works`, is `flawed` (usable, and what it misses) or `fails`. Plants that are already in are skipped, so a stopped batch can be started again, and `add` stops by itself
below 13 GB of free disk. `map` puts all of them in rows on one map, each with its name.

**With Nanite Foliage** conifers, trees over 100 m and trees with very many small leaves on a twig (willow, olive, Japanese maple) are full at any distance, but sway only up to about their own height away, because Unreal does not move voxels with a material. If you would rather have them sway and be thinner, load them with `sylva_import.load(folder, unreal.NaniteShapePreservation.PRESERVE_AREA)`. Leafy plants, palms and grasses sway at any distance. The flat stand-in does not move.

## 8. Unity

A package imports the glTF export as two prefabs: the detail levels with the impostor in an LODGroup, for nearly everything, and the whole plant with its twigs drawn instanced, for close-ups
only: it is far too heavy for a scene. 24 plants were compared in Unity 6000.7.1 with URP and look as in Sylva; the far levels are somewhat too bright in the sun. [engines/unity/README.md](../engines/unity/README.md) has the steps and what is missing.

## 9. Other engines

`engines/bevy` holds a crate for Bevy 0.20, tried with five of the six main plants on a software renderer; [its README](../engines/bevy/README.md) says how to use it. Elsewhere, start with `downy_oak.gltf`: it needs no extension. `downy_oak_full.gltf` needs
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
nothing has to be simulated. `static = true` above the first table of a recipe is for things that never move, such as logs. Section 12 of the contract describes the data, `crates/sylva-render/src/wind.wgsl` is a working shader, and Sylva Studio shows the motion.

| Engine | |
|---|---|
| Unreal | The importer builds the motion into the materials. `sylva_import.wind(speed=9)` sets it for the open level; a game sets speed (m/s), direction and clock in the parameter collection `MPC_Sylva_Wind`. A material of your own gets the same motion from the function `MF_Sylva_Wind` |
| Unity | Every plant sways at every detail level, with its shadow. Without setting anything there is a light wind along x. For your own, add a *Sylva Wind* component to an object: the wind blows along its blue arrow, at `speed` metres per second. Scripts may change both at any time |
| Bevy | Plants stand still |
| Blender and others | Plants stand still. Port the shader |

The older `wind_sway_recommended` and vertex weights are still written for engines that have a simple sway; parts can then come apart at the joints. `[wind]` in the recipe sets only those
older numbers. In a strong wind the oak's top may move too far: 2.2 m at 15 m/s.

## 12. Seeds, ages, seasons

    sylva build downy_oak.toml --gltf --seed 12 --out out/downy_oak_12
    sylva build downy_oak.toml --gltf --age 0.4 --out out/downy_oak_young
    sylva build downy_oak.toml --gltf --season autumn --out out/downy_oak_autumn

Each seed is another individual. The same recipe, seed and version give the same files. `--age` goes from 0.25 to 1.5, where 1 is grown up; young plants are mostly smaller
versions of the old ones. Always give `--out`, or the next build overwrites the last. The USD file can switch its season; glTF holds the one it was built in.

### Stump, felled, dead, snowy

    sylva render silver_birch --state stump
    sylva build silver_birch --state felled --seed 7      # to out/silver_birch_felled

| `--state` | What you get | For |
|---|---|---|
| `stump` | What stays in the ground after the saw: roots, bark, a cut face with growth rings and heartwood | trees and palms |
| `felled` | The tree from the same cut up, lying beside the place it stood | trees and palms |
| `dead` | Woody plants: bare, with bleached bark and a third of the twigs gone. Soft plants, palms, ferns: standing, dry and brown | all |
| `snowy` | The plant in its winter look with snow on what faces up | all |

**The stump and the felled tree of one seed and age belong together**: put both files at the same place and the tree lies next to its own stump. To fell a tree in a game, swap the living one for
these two. They do not move in the wind. A recipe can hold the state too, as `state = "dead"` in its first lines. `[broadleaf.bark]` and `[conifer.bark]`, and for a palm `[bark]`, take `wood_color` and `heart_color` for the cut face.

Limits: a felled tree is laid down as it stood, so its crown is not crushed on the lower side and rests on its branches. Snow lies on the plant, not on the ground, and always in the same depth. The USD file
of a plant in a state holds one season, its own.

### Ground cover: squares that fit together

    sylva render white_clover --patch 2                  # a square of 2 by 2 metres
    sylva build meadow_grass --patch 2 --seed 1          # to out/meadow_grass_patch
    sylva build meadow_grass --patch 2 --seed 2 --out out/grass_2

Every plant that is not a tree can fill a square. **Squares of one recipe and size fit beside each other whatever their seeds**, in any order, so three or four seeds are enough to cover a hill.
Lay them on a grid as wide as the square and do not turn them. The plants along the edges stand in the same places in all of them, so no gap and no doubled plant shows where two meet.

The square is made of a few different whole plants, placed many times. Each bends in the wind on its own. For a mixed meadow lay squares of two or three species over each other. A recipe can hold
all this too:

    [patch]
    size = 2.0       # metres
    spacing = 0.2    # least distance between plants; without it they touch
    plants = 5       # how many different ones

Two to four metres is a good size: smaller squares repeat sooner, larger ones cannot follow a slope. The far levels are cards over the whole square. There is no impostor: past the last level let the
engine drop the squares one by one over some distance, as foliage tools do, so that no edge shows. In a pack, `patch = 2.0` makes squares, one for each seed.

### Packs: many plants from one file

    sylva pack temperate --gltf                      # a built-in pack, to out/packs/temperate
    sylva pack my_wood.toml --gltf --out out/wood    # your own

The built-in packs are `temperate`, `boreal`, `dry`, `tropical`, `wetland`, `garden` and `fantasy`: the 60 species that 1.0 is made of, by where they grow. To change one, copy its file
from [packs](../packs) and give the copy's path. A pack file looks like this:

```toml
title = "My wood"
season = "autumn"              # for all plants; without it each recipe's own

[[plants]]
species = "silver_birch"       # a built-in id
ages = [0.4, 1.0]              # without it the recipe's own age
variants = 3                   # three seeds, counted up from the recipe's own; with two ages, six plants
layer = "canopy"               # canopy, shrub or ground
density_per_ha = 40            # all variants together, on 10,000 square metres
spacing_m = [3.0, 8.0]         # least and most distance between two of them
habitat = "Clearings and heaths in full sun."

[[plants]]
species = "downy_oak.toml"     # or a recipe file, as seen from this file
seeds = [12, 77]               # in place of variants
season = "summer"
states = ["living", "stump"]   # one of each for every seed; see the section above
density_per_100m2 = 0.2        # in place of density_per_ha
```

Only `title` and `species` have to be there, and a word that Sylva does not know is an error. Every plant gets a folder of its own, such as `silver_birch_seed7713_age040_autumn`, with the
same files that `sylva build` writes. `pack.json` beside them lists all plants with size, files, layer, density, spacing and habitat, for the tool that scatters them;
[section 15 of the contract](05-delivery-contract.md#15-packs) describes it. Sylva scatters nothing itself.
**In the built-in packs all densities are estimates**, and so is each value marked so in the files.

Run the command again after a change. Only plants whose recipe, seed, age, season or flags changed are built, and those with a missing or altered file. A new version of Sylva
builds everything again. The folder of such a plant is replaced as a whole, so keep nothing of your own in it. Plants that you took out of the pack are named, and stay on disk until you delete them. If a plant cannot be built, the others still are;
the command then ends with an error that names it. A stopped run goes on where it was.

The first run of the pack `boreal`, 25 plants with 2048 pixel textures and glTF, took 2 minutes and 3.8 GB on a laptop with ten cores; the second run took 4 seconds. The other built-in packs have not been built from end to end.

`--tex-res` (2048 if absent), `--gltf`, `--levels-only`, `--ktx2`, `--usdz`, `--reference` and `--target` mean the same as for `build`.

### A place from many exports

Sylva makes the single things; placing them, and putting them into one file, is up to your engine or a script. What an AI agent learned when it built 20 m of oak wood:

- **Export with `sylva pack my_wood.toml --levels-only --tex-res 1024`.** One folder per plant, and nothing that a scene does not need. In one glTF file, let the nodes of a plant share its meshes.
- **Small plants:** `LOD0` of a flower, a moss cushion or a mushroom can have 30,000 triangles, half as many as an oak. Put those down in hundreds from `LOD2` on, and read `lods` in the manifest first.
- **Ground:** a `sheet` with `columns` and `rings`, raised with `displace` and `lift`, is a good ground (`solver = "prop"`). It has at most 64 columns to a side. Sylva does not tell how high it is at a place: read that from the mesh.
- **Slopes:** nothing follows the ground by itself. Keep it flat under a long log, and use no wide squares of ground cover there.
- **Old trees in a wood:** each grows as if it stood alone. Turn neighbours until their crowns share the least room.
- **Saplings:** the youngest age, 0.25, is a young tree and not a sapling: an oak is 10 m tall then. Scaled down it looks like a small old tree.
- **Look at the whole** from eye level too: [`sylva scene`](guide/scene.md) draws plants, stones and a ground together (`sylva guide scene`), and your engine shows the rest.

### Art styles

    sylva render english_oak --look painted_anime

One small file restyles any plant: its colours, its shapes and how light falls on it. Four come with Sylva, and [looks](looks.md) shows how to write one (`sylva guide look`).

## 13. Sylva Studio

    cargo run --release -p sylva-studio -- --species english_oak
    cargo run --release -p sylva-studio -- --recipe downy_oak.toml --photos ~/Pictures/downy_oak

A window with sliders, every field of the recipe, undo, wind, detail levels, six seeds beside each other, and a photo beside the plant.
[What it can and cannot do](06-interactive-studio-ui.md).

## 14. Letting an AI agent do it

The program brings its own instructions: `sylva guide start` is where an agent begins, and `sylva guide skill` prints a skill file for it.
Every command works without a window and reports mistakes as text. [Sylva for AI agents](agents.md) has the commands and what works well.

## 15. Known limits

- A recipe combines the forms in [the map](#which-plant-to-start-from). They are all graphs, so most plants can be made without Rust. Rust is needed for a new operation,
  such as a climber on your own geometry.
- A recipe cannot bring its own leaf picture or scan. It can use the scans inside the program: `oak_leaves`, `grass_blades`, `fern_leaflets`, `oak_bark`, `spruce_bark`,
  `saguaro_skin` and `fly_agaric`, each as `of` in an `image`. All other leaves and bark are drawn by formula and look simpler from close by.
- Most built-in plants are first versions, made in one night. Expect flaws, also in one that you start from.
- Far detail levels and impostors differ visibly from the full plant on some species: speckled, ragged or too bright.
- Growing conditions such as wind-swept, browsed or pollarded do not exist, nor do burnt, broken or harvested plants. The states there are have limits of their own: see [section 12](#stump-felled-dead-snowy).
- Packs share no texture atlases, and no engine importer reads `pack.json` yet: import its folders one by one.
- A tree at `--tex-res 4096` takes over 100 MB on disk.
- Tested in engines: Blender and Unreal with the 60 main plants, Unity and Bevy with a few. Nothing else. See section 13 of the contract.
