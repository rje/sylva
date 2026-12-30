# Nodes: the design

Status: draft of 28 December 2026. Nothing here is a promise until section 9 says it was tried.

## 1. What we want

One small set of general operations that makes every plant we have, and rocks, walls and other things of a landscape, from text files. Procedural patterns feed shape, placement and growth, not only colour.

Rules that decide arguments:

1. **No operation is named after, or knows about, a plant or a prop.** "Spines" is a copy of a sweep at points.
2. **A new look must not need Rust.** If it does, an operation is missing or too narrow. Write down which.
3. **Options are a smell.** Before adding an option, try a formula (section 3). An operation with more than about twelve inputs is two operations.
4. **The file is the graph.** Studio draws and edits the same text.
5. **Same file, seed and version: same bytes**, on any machine and any number of threads.

## 2. Two kinds of value

### Thing

What an operation makes or changes. It has up to five layers, any of them empty:

| Layer | Holds |
|---|---|
| points | place, outward direction, upward direction, size |
| lines | places in order, thickness, which line it leaves and where |
| surface | triangles with a **chart**: for every corner `u` (metres round), `v` (metres along), `a` (turns round), `t` (share along) |
| solid | a signed distance as a formula in space, and a box. Not yet triangles |
| copies | another thing, and where each copy stands |

Every point, line, corner and copy can carry named numbers and colours ("facts"). An operation passes on facts that it does not know. **Who holds whom** is one of them: points know the line or surface they lie on, copies know their point. Wind, collision and detail levels need nothing else, so a graph never mentions them.

An operation asks for layers, not for kinds of thing: Sweep needs lines, Push a surface, Copy points. If the layer is missing, the error names the block, the layer and the blocks that could make it.

### Field

A value at every place. All numbers of all operations are fields; a constant is the simplest one.

## 3. Formulas

Any number may be written in one of four ways:

```toml
radius = 0.25                                    # a constant
height = [5.2, 10.6]                             # a range: every plant draws one
width  = [[0, 1], [0.6, 0.8], [1, 0]]            # keys along t, joined smoothly
radius = "0.25 * (1 - 0.2 * ribs(a, 21))"        # a formula
```

A formula is evaluated wherever the operation needs the number: for every corner, point or copy. It can use:

- **Where:** `t a u v` on a surface or line, `x y z` in space, `nx ny nz` the way the surface faces.
- **Which:** `i` of `n`, and `rand(lo, hi)`, another number for every element.
- **The whole:** `age`, `season`, and values handed in by a Copy (section 5).
- **Facts** of the thing by name, and **other blocks**: `@relief`, `@scan.height`.
- **Patterns:** `noise ridged cells cracks bands ribs` and so on. They take coordinates, so what they are stretched along is up to the formula.
- **Plain maths:** `+ - * / ^ min max clamp mix smooth step abs sin cos floor fract`.

### Values are blocks too

Changed on 29 December. Patterns, masks and random values decide how a thing looks, and while they were only formulas no graph showed them: the boulder was three blocks and 17 formulas. They are blocks now, and any formula can use one by its name:

```toml
cracks = { op = "pattern", kind = "cells", frequency = 0.9, give = "border" }
hollow = { op = "measure", what = "hollow", to = "@stone", within = 0.09 }
damp   = { op = "ramp", by = "height_", keys = [[0, 0.55], [0.35, 1]] }
long   = { op = "random", low = 1.7, high = 2.1, per = "group" }
speck  = { op = "mix", a = "base", b = "rgb(0.03, 0.03, 0.03)", by = "crystal > 0.86" }
```

| Block | Inputs |
|---|---|
| **pattern** | `kind` (noise, ridged, ring, cells, hull, hash), `at` (the place, if not told otherwise), `frequency`, `offset`, `faces`, `give` (middle, border, number, all), `fit` |
| **measure** | `what` (height, up, along, length, round, radius, number; with a thing in `to` also distance and hollow), `within`, `fit` |
| **ramp** | `by` (the share along, if not told otherwise), `keys` |
| **random** | `low`, `high`, `per` (copy or group) |
| **mix** | `a`, `b`, `by` |

`fit = [from, to]` turns what lies between the two into 0 to 1. A value block is exactly the formula it stands for, so moving one out of a formula of its own changes nothing. Plain arithmetic stays a formula.

A value may not be called what already means something in a formula (`p`, `t`, `age`): it would silently never be read.

### One field, several readers

A field is asked with a **cell**: the distance between samples. Patterns leave out what is finer than two cells. That gives the split between geometry and texture:

- a mesh with 1 cm corners asks for the field at 1 cm;
- the normal map holds the field at texel size **minus** the field at 1 cm, so nothing is shaded twice;
- colour, roughness and moss read the same field at texel size.

### Tile or own picture

A formula knows what it reads. That decides where it is stored:

| It reads | Stored as |
|---|---|
| only `u v` and pictures | a tile that repeats |
| anything that differs between places (`t y ny age`, facts) | on the corners of the mesh |
| `x y z` patterns finer than the mesh | a picture of its own for that thing |

A picture of its own costs one texel per spot of surface: at 4096 by 4096 about 1 mm for a 2 m boulder and 6 mm for a cliff of 20 by 15 m. Large things therefore take a tile for what is fine and corners for what is slow.

## 4. The operations

Names follow Houdini where the meaning is the same: curve, project, points, sweep, revolve, copy, merge, ramp. The text below is from before the trials; what exists, with its inputs, is the table `OPS` in `crates/sylva-core/src/form_nodes.rs`. Renamed since: Fill is **solid**, Push **displace**, Pack **voronoi**, Path **curve**, Trace **project**, Join **merge**. Sweep's `profile` is an operation of its own, **revolve**. Names for the export and `still` moved from Copy to **part**. Split will be called **fracture**, because Houdini's Split is something else.

*From* is the code that moves in. Inputs marked * must be given.

### Make

**Line.** A curve found by walking: start, heading, `length`*, and how it turns on the way (`turn` up or down, `veer` sideways, both formulas of `t`, in degrees over the whole length). Constant turn is an arc, strong turn a coil, a late turn a hooked tip, noise a crooked branch. Or `through`, a list of places. `thick` goes along as a fact. *From:* `arch`, `curve`, `midrib`, `hang`, `path`, `bow`, croziers.

**Points.** Places on a thing. Two ways only:
- `at = { t = …, a = … }` with a `count` or `spacing`: formulas of `i`. Spirals, rings, rows, two ranks and rib crests are all this.
- `spread`: evenly at a `spacing` over a surface, along lines, in a solid or on the ground, no two closer. `where` thins them out.

Points lie on the triangles as drawn, not on the ideal shape. They face along the surface. *From:* `areoles`, `seats`, `scatter`, `even_spread`, `find_place`, `free_spot`.

**Picture.** A scan with its real size. Gives `.colour .height .normal` as fields and its traced outlines as lines. *From:* `surfaces.rs`.

### Shape

**Sweep.** Carries a closed cross-section along `line`*. `radius`* is a formula of `t` and `a`: ribs, flutes, bulbs and wrinkles are all in it. `flat` presses it. With `profile`, a line of [out, up] places that may turn back on itself, it goes round the axis instead: caps, cups, fruit, pots. Closes its ends (`round`, `point`, `flat`, `open`). `sides` and `rings`, or `cell`, set how fine it is. It never folds over: where it bends more tightly than it is thick, the inner side is drawn in. *From:* `shell`, `add_tube`, `uncross`, `unfold`, `Solid::sweep` and about 16 others.

**Sheet.** A thin leaf of material: a `line`* with `left` and `right` widths as formulas of `t`, raised by `fold`, waved by `wave`, or a closed outline filled with triangles that follow the lines in it. `thick` gives it a second side. *From:* `lamina`, `paddle`, `leaf_outline`, `leaf_mesh`.

**Fill.** Makes a solid wherever `inside`* is above zero, within a `box`. Overhangs, arches and holes come by themselves. *New.*

**Blend.** Joins solids, or takes one out of another (`cut`), or keeps what they share. `soft` is the radius of the seam. Sweeps and lines with thickness can join in: they become solids. *From:* `collar_sdf`.

**Push.** Moves a surface by `by`* metres along its normal, or along `along`. On a solid it changes the distance instead. Keeps faces from turning over. *From:* bark relief, `lumps`, `crease`.

**Bend.** Moves a finished thing so that its own line follows another: curling, sagging, twisting, leaning. *From:* `withered` fronds, `wilt`.

**Split.** Takes a thing apart along lines, between `cells`, or where a field is high, and draws the faces inside. The pieces stay in place until something moves them. *From:* `CutForm`, `saw`, ragged ends.

**Coat.** A second skin `deep`* metres above a surface, `where` a field says so, thinning to its rim. *From:* snow, moss cushions.

### Arrange

**Copy.** Puts `what`* at `at`*. `size`, `turn`, `lean`, `sink` and `aim` are formulas per copy. See section 5 for variants. *From:* `Plant::place` and every loop around it.

**Branch.** New lines from points on lines, for `levels` rounds, each round with its own formulas of `level`. *From:* spruce boughs, pinnae, panicles, veins.

**Thicken.** Gives lines a thickness from what they carry: at a fork the powers of the parts add up to the whole. *From:* `pipe_model`.

### Processes

These run a loop until something settles. They share one shape: a state, a step, a number of steps, and a stop. Each must stop, give the same result on any number of threads, and show its state halfway for Studio.

| Process | What contends | From |
|---|---|---|
| **Crown** | shoots for light and room | `decurrent`, `excurrent`, `palubicki` |
| **Reach** | lines for the nearest goal, round obstacles | ivy, `colonise`, `fork` |
| **Settle** | things for a place to rest without cutting through | `lay`, `clear`, `find_place` |
| **Wear** | edges and soft layers against weather | new |
| **Pack** | pieces for room in a wall or floor | `fit` |
| **Flow** | water for the way down | later |
| **Drape** | cloth against its weight | later |

**Wear** works on a solid's grid: in each step, places that stick out lose more than hollows, `soft` places lose more than hard ones. Little wear chips edges, much makes cobbles.

**Pack** fills a face or a line with cells of given `size` that touch with an even `gap`, larger ones lower down if asked. It gives one outline and one point per cell; Copy, Fill or Sweep makes the stone.

### Finish

**Paint.** `colour rough through relief` as fields, and which `material` it goes to. Decides between tile, corners and own picture (section 3). `relief` may be the field that also went into Push; the part the mesh already has is taken out.

**Choose** is not a block in the file. Every block has `when`, a formula: `when = "spring and age > 0.5"`. A Copy may take a list for `what` and a formula for `pick`.

## 5. Copies are calls

`what` is not made once and stamped. It is a part of the graph that Copy runs with values of its own:

```toml
[ring]
op = "copy"
what = "@mushroom"
at = "@places"
variants = 6
with = { stage = "rand(0.15, 1)" }
```

Inside `@mushroom` every formula can say `stage`. This is what makes groups work: **a group is a part of a graph with inputs.** `variants` is how many different ones are made and shared, which decides memory and draw calls; without it every place gets its own.

Values are handed inwards only. A group cannot see who called it, except by what it is given.

## 6. Running a graph

1. Read, resolve names, refuse loops. Unknown keys are errors, with the closest known one.
2. Run from the outputs backwards, so blocks nobody uses cost nothing. Independent blocks run side by side.
3. Remember results by a hash of the block, its inputs and the values it was handed. In Studio a changed colour redoes only Paint.
4. **Random numbers** come from the seed, the block's name and the element's number. Adding a block or another copy never changes the others. `rand` is told apart by its place in the formula.
5. The outputs become a `GeneratedAsset`: surfaces with facts go to the body, copies to prototypes and organs, "who holds whom" to the limbs. Everything after that stays as it is: levels, impostor, wind, collision, export.

## 7. Living beside the old recipes

A recipe with `[nodes]` is built by the graph; all others as today. A species moves when its pictures are as good or better, and only then its old builder goes. For 1.x both exist. (Changed on 29 December: the builder for `[assembly]` went at once, since a program turned all its 116 recipes into graphs.)

## 8. How it is tested

- **Operations:** closed surfaces stay closed, no face turned over, points lie on triangles, equal results on 1 and 8 threads. The same tests run for every operation on the same awkward inputs (tight bends, zero widths, single points).
- **Formulas:** `cell` really removes what is finer; the tile's edges meet.
- **By eye:** the plants of section 9 in the fixed views, old and new side by side.

## 9. Trials

| Trial | Shows | Must not need |
|---|---|---|
| Saguaro | Sweep with ribs, points on crests, one field for skin and spines | anything about cacti |
| Fly agaric | groups with a stage, profile sweeps, a field that places things | anything about fungi |
| Sword fern | Sheets by the thousand, copies of copies, bends | anything about ferns |
| Boulder | Fill, Wear, own picture | code for rock |
| Cliff | Fill with layers, scale, tile and corners together | code for cliffs |
| Drystone wall | Pack, many variants | code for walls |

All six are built, with thirteen operations: Line, Path, Trace, Sweep, Sheet, Push, Paint, Fill, Wear, Points, Pack, Copy, Join (names as they were then). None knows what it is making. The graphs are in `recipes/` (plants) and `docs/plans/nodes/`; the operations are in `crates/sylva-mesh/src/nodes/`.

### The three plants beside their old builders

Judged by eye in the fixed views and on four seeds each: as good. Then measured with `sylva verify`, which found what the eye had missed: too few rings of scales on a quarter of the fly agarics, fern stalks and leaflets a tenth too thin, and mushrooms that swung in the wind. All three are corrected. Measured with `sylva speed` at 2048 px on a laptop, one run each:

| | Triangles, old | new | Geometry, old | new | Levels and impostor, old | new |
|---|---:|---:|---:|---:|---:|---:|
| Saguaro | 75K | 78K | 0.01 s | 0.12 s | 4.6 s | 4.6 s |
| Fly agaric | 152K | 193K | 0.33 s | 0.48 s | 3.6 s | 4.0 s |
| Sword fern | 369K | 395K | 0.34 s | 0.50 s | 5.0 s | 4.4 s |

A run differs from the next by up to a third in the last two columns, so only the geometry step is really slower, by 0.1 to 0.2 s.

Traits inside the published ranges, of 100 seeds: saguaro 98, fly agaric 96, sword fern 95. Geometry is clean and two processes give the same files. Wind was looked at on one seed only; the fern's stretch there is 4.9% (4.5% before) and the limit is 5%, so a check of all 24 seeds may find one over it. Seasons and young plants look as before.

The three builders are gone: 1,213 lines of Rust that knew three plants, for operations that know none.

### The three props

| | Triangles | Geometry | Textures | Levels and impostor |
|---|---:|---:|---:|---:|
| Boulder | 89K | 0.4 s | 3.3 s | 3.6 s |
| Cliff | 361K | 2.9 s | 3.3 s | 6.5 s |
| Drystone wall | 678K | 2.7 s | 2.4 s | 13.9 s |

Fill, Wear and Pack were the only operations they added. The boulder and the wall look right. The cliff has the right structure but is too even and blocky, and its picture is too coarse from close by: it needs the tile **and** the corners, which one picture per graph does not allow.

### What the trials changed

- **`panels` on Sweep** cuts a surface into strips round and bands along. Ribs, texture seams and rows of points all needed the same cut.
- **`fuse` on Copy** joins the copies' surface to the one body, while what they carry stays shared. Arms of a cactus need it.
- **Copies handed equal values share one piece.** `variants` counts per distinct set of values.
- **`k`** says which strip, line or cell an element belongs to; **`face`** on Points says which way they look.
- **`tint` on Paint** puts what changes slowly on the corners. A tile then holds only what is fine.
- **Part** names a thing in an export, and can keep it from bending in the wind.
- **Named values are worked out once per place**, and how fast a value changes is carried along with it. Colour, roughness and relief are then worked out together and slopes come from the texels beside. That last step alone brought one view of the boulder from 16 s to 3 s.

- **Line became three:** Line walks, Path goes through given places, Trace draws on a surface. One operation with 16 inputs did all of it before.
- **Mistakes are named when a recipe is read:** unknown operations, inputs and names (with the closest known one), formulas that make no sense, blocks that need each other in a circle.

The other builders were not touched: a sample of 16 other species, and the three graphs after the split of Line come out the same, by `sylva freeze`.

### Studio

The Graph tab shows the recipe's graph and changes it: wires are drawn from a dot to an input, a chosen block's inputs are typed on the left, groups open with a double click. A change that cannot be built is refused with the reason, and the plant stays as it was. The file stays the graph; Studio works out where the cards stand each time. Species with builders of their own still show their steps there.

### 116 plants by a program

Everything that was written part by part (`[assembly]`: cacti, mushrooms, palms, vines, water plants, deadwood, fantasy) was turned into graphs by a program, and compared old beside new, all 116 from afar and 9 from close by. They look alike in kind;
numbers drawn at random differ, so every seed gives another plant. What was missing for them, and is there now:

- **Bend**, and on Copy `spin`, `upright`, `frame` (the way a copy stands), `apart` (keep clear of each other, across the whole plant). Copy has 17 inputs now, which is too many.
- **Branch is not needed as an operation:** a group that copies itself does it.
- **Sheet** can be split from its edges (`cuts`), and hang and wave across (`columns`).
- **Line** can bend toward something (`toward`, `pull`) and end at a height (`until`).
- **Wind for stems on stems** follows from the graph: what sways and carries something becomes a limb.
- **Shared pieces are shared by the whole plant**, not only within one block. Without that a cashew tree had thousands of pieces and never finished.

Triangles and times are about those of the old builder: of 26 plants measured beside it, most have between two thirds and one and a half times as many triangles. The graphs that the program wrote are correct but wordy; one written by hand, such as the fly agaric's, reads better.

### 156 herbs, flowers, reeds and cereals

The second program turned everything written as `[forb]` into graphs, compared old beside new, all 156 from afar, and ten in winter, spring and autumn and at two younger ages. No new operation was needed. What the engine got for them:

- **`way`** in formulas: the direction of a line at a place, so that a flower can look along its stalk or away from it.
- **`dead`** in formulas: 1 for a plant that died.
- **Sheet:** `pace` (where its rows stand, for teeth) and `columns` as a list of places. Points can stand on a broad sheet, for spots on petals.
- **`[foliage] side_veins`** says how the picture of a leaf shows its side veins, in place of a field of the old builder.
- **Leaves from one foot bend together** in the wind when they rise steeply; what lies on the ground stays there.

Triangles and times are again about those of the old builder (32 plants measured). A name handed to a group also reaches the groups inside it: a branch handed its `long` to its leaves until it was renamed. That is easy to get wrong by hand, and still open.

### Agave, echeveria, bamboo, moss cushion, chanterelle

Written by hand, six plants from four builders, and compared old beside new in two seasons. What was missing:

- **A second picture.** `paint` with `tile` and `to = "leaf"` paints the leaf's picture, as it did the bark's: the marks that agave leaves press into each other are formulas now. `through` says how much light passes.
- **A whole power of a negative number** is not 0 any more: `(1 - 3) ^ 2` is 4. Notches in some petals were wrong for that reason.
- **Solids whose parts touch along an edge** are filled there, so that no edge has four faces.

A moss cushion is domes as one solid, with shoots spread evenly over its skin: the graph has 180 lines, the builder had 246 of code. A joint of bamboo is eight rows of the sweep, found with two ramps, one the inverse of the other. That is the least readable part so far.

### Lady fern, bracken, tree fern

Written by hand from one shared `frond`, compared old beside new (all in summer and spring, lady fern in autumn, bracken in winter). No new operation was needed.

- **Division is a group that copies itself.** A bracken's long side branch carries smaller ones of the same group; a value handed along ends it at the second.
- **A frond that is still rolled up** is a line whose rise turns through 612 degrees, with copies on both flanks. Bracken's side coils are the coil again, smaller.
- **The tree fern's trunk** is a displaced sweep with copies of root mats, old frond feet and wool.

| | Triangles before | after | Geometry before | after |
|---|---:|---:|---:|---:|
| Lady fern | 466K | 403K | 0.52 s | 0.70 s |
| Bracken | 874K | 820K | 1.52 s | 2.47 s |
| Tree fern | 1105K | 1131K | 1.89 s | 2.73 s |

The geometry is slower by a third to two thirds, one run each. Wind and detail levels of the three have not been checked since.

### Meadow grass, pampas grass

Written by hand; no new operation. Meadow grass is one of the six main plants: its flower heads were compared close up, old beside new, as well as the whole plant. It stores 29K triangles against 18K, since last year's shoots are drawn from their own set of six; pampas grass 152K against 147K. Times are the same.

One thing is easy to get wrong: on a line, what was built upright needs `lean = 90` to go on along it, while a leaflet, built level, needs none.

### Palms with one trunk

Coconut, date, oil, sago and fan palm come from one set of blocks, filled in by a program, and were compared old beside new: whole plant, crown, trunk and leaf close up, spring, autumn and a young plant. No new operation was needed. Geometry is clean on 36 plants each.

- **The trunk** is a sweep whose rows crowd at the leaf scars, displaced into rings; each ring takes its own part of the bark picture.
- **A fan** is a copy of one pleat around its hub. **A feather** is a copy of one leaflet along both flanks of a line.
- **What sits firmly on the trunk** (old leaf feet, fibre, fruit stalks) is merged and marked `still`. Without that every foot swayed by itself, and the sago palm stretched by 29%.
- **The axis** that collision and sway use now follows the plant's trunk, where it has one.

| | Triangles before | after | Geometry before | after |
|---|---:|---:|---:|---:|
| Coconut palm | 214K | 212K | 0.31 s | 0.44 s |
| Date palm | 165K | 140K | 0.27 s | 0.44 s |
| Fan palm | 174K | 184K | 0.26 s | 0.57 s |
| Oil palm | 302K | 325K | 0.43 s | 0.68 s |
| Sago palm | 96K | 99K | 0.32 s | 0.31 s |

One run each. The faults in the wind are the old ones: leaflets of the fan palm stretch (26%, before 23%), fronds of the coconut palm come 8 pixels loose.

### Wheat, barley, lavender, sunflower

The last four herbs with a builder of their own. Compared old beside new in all seasons, at a younger age and close by. Geometry is clean on 36 plants each. Four things came out on the way:

- **`length()` of a direction** measured only its first part. Fixed.
- **`points` on a skin with only a `count`** ignored the count, and on a swept skin put every point at the end of its line. Now they scatter over it.
- **`hash()` gives other numbers in another formula**, as `rand()` does. Two blocks that need the same number take it from one named value, or better, one stands on the other: the lavender's shoots are points on its branches.
- **A part that keeps still** no longer lends its line to what it is merged with. Lavender's whole foot swung along its first branch.

| | Triangles before | after | Geometry before | after |
|---|---:|---:|---:|---:|
| Sunflower | 53K | 53K | 0.11 s | 0.12 s |
| Lavender | 18K | 18K | 0.03 s | 0.05 s |
| Wheat | 36K | 37K | 0.11 s | 0.11 s |
| Barley | 37K | 32K | 0.21 s | 0.10 s |

One run each.

### Shrubs

All 64 shrubs, compared old beside new in summer; twelve of them also in the other seasons and at a third of their age. Two operations are new, and both serve more than shrubs:

- **Reach** runs wood from feet to goals and forks on the way. A mound is a heap of balls with points spread over it, and one reach. It was planned for ivy, but shrubs needed it first.
- **Fit** makes lines as wide and high as asked, like Match Size in Houdini. Canes bend as they like, and then the whole plant gets its width.
- **Lines start at points** (`from`) and head where a formula says (`way`), so side canes need no operation of their own.
- **`part` with `limbs`** lets every cane sway on its own. Thorns, rings and loose bark go with the cane they sit on.

Runners in the ground and stems that creep over it keep still now; before, pumpkin and pothos slid by up to 285 pixels in a strong wind. Hydrangeas show their florets, which used to hide inside the core of the flower head.

| | Triangles before | after | Geometry before | after |
|---|---:|---:|---:|---:|
| Hazel | 87K | 82K | 0.06 s | 0.10 s |
| Dog rose | 75K | 96K | 0.05 s | 0.27 s |
| Bramble | 187K | 250K | 0.09 s | 0.46 s |
| Rhododendron | 111K | 102K | 0.10 s | 0.15 s |
| Boxwood hedge | 63K | 64K | 0.02 s | 0.09 s |
| Monstera | 18K | 33K | 0.03 s | 0.03 s |

One run each. Most of the time of a plant goes into its detail levels (3 to 10 s), so the slower geometry hardly shows.

### Climbers

Ivy, wisteria, honeysuckle and Rangoon creeper, compared old beside new in three seasons and at a third of their age. No operation was added. Formulas got `atan2`, the angle of a direction. The builders of shrubs and climbers, about 4,000 lines, are deleted.

A body that is told to keep still (a wall, stems tied to it, runners in the ground) now does. Before, it swayed along the plant's axis, wall and all. Shoots on it sway from where they stand.

| | Triangles before | after | Geometry before | after |
|---|---:|---:|---:|---:|
| English ivy | 76K | 97K | 0.03 s | 0.20 s |
| Wisteria | 62K | 74K | 0.06 s | 0.10 s |
| Honeysuckle | 55K | 76K | 0.05 s | 0.09 s |

### Trees

All 170, compared old beside new in summer, and a sample also from close by, in winter, in spring and at a third of their age. With them every plant is a graph. With the growth solvers and twig builders about 8,400 lines of Rust are gone.

- **Grow** is the one new operation: from given lines toward points, a step at a time, each step to the points nearest to it. It is the space colonisation that the tree solver had inside, and what Houdini artists build from a loop. Wood gets thicker by the ends that hang on it, so Thicken is not needed, and the crown is points in a heap of balls, so neither is Crown.
- **`keep`** lets a given line go on as itself. Without it the trunk of a pine would turn into its strongest branch.
- **Spruces need no process.** Rings of boughs are points on a line and lines from points.
- **Lines and a `sweep` with `join`** hand the tree's skeleton to the bark, wind and detail levels that trees had before.
- **`displace` and `paint` on such a sweep** say how its bark stands out and what colour it has. The skin of a tree is made last, so the formulas go along and are asked place by place: `a` round the limb, `v` metres along it, `t`, its radius `r`, `level` (0 on the trunk) and `q`, how near another limb's foot is. Relief that the mesh is too coarse for is cut off. Large forms of the trunk belong in `radius` of the sweep, which is not cut and leaves limbs alone: it may differ all round (`a`), and `r` is what the line says.
- **A value given to a group no longer leaks** into groups that it calls, if they have a value of their own by that name.

| | Triangles after | Geometry after |
|---|---:|---:|
| Silver birch | 548K | 0.40 s |
| Norway spruce | 1,902K | 1.16 s |
| Scots pine | 817K | 0.45 s |
| English oak | 662K | 0.56 s |
| Italian cypress | 601K | 0.23 s |

One run each.

### Still open

- Copy has 18 inputs. It stays one operation: Houdini's has as many, and to split it would mean three blocks where one does. They fall into four groups: what and where (`what`, `at`, `where`, `apart`), how it stands (`frame`, `upright`, `plumb`, `turn`, `lean`, `roll`, `spin`, `size`, `sink`), what differs (`with`, `variants`, `pick`, `tint`) and `fuse`.
- One picture each for wood, leaves and flesh; more need more materials in the engines.
- Not built, as nothing has asked for them: the processes Flow and Drape. Thicken and Crown turned out not to be needed.
- Reach goes straight to its goals; it does not go round obstacles.
- The pile of stones takes seconds, because `settle` tries many places for each stone.

### Shared groups (30 December)

A part of a graph that several recipes use is a file of its own in `recipes/shared`, and a recipe takes it with `shared = "netted_leaf"`, as an HDA is used in Houdini. What the recipe says beside that comes on top: a number that the group names, one input of a block, or a whole block.
A shared group may be built on another (`budding_twig` on `forking_twig`), and a folder `shared` next to a recipe holds one's own.

Before, the recipes had copied these parts from one another. Now the 533 recipes start 2,200 of their groups from 44 shared ones, 2 of the 9.7 MB of text are gone, and a repair to the picture of a leaf reaches all 343 plants that use it.
Every plant was grown from its old and its new recipe and compared: no point lies more than 0.05 mm from where it was, no picture differs by more than 1 of 255. The four climbers have new stones in their wall, as that is now a group with its own random numbers.

It showed one fault: a copy asked for a piece of its own when a value was handed around that a group further in defines for itself, though nothing depended on it. The red raspberry has 4% fewer triangles without it.

What stays in the recipes is what differs between species: outlines, colours, counts, and how leaves stand.

### Beside version 1.1 (30 December)

Every plant was built with 1.1 and as a graph. The graphs had twice the placed triangles (7.6 against 15 billion for all together), nearly all of it in conifers: a needle was a closed strip of 8 to 16 triangles, where 1.1 had 3 or 4. The median plant was even (1.06). Needles are now a folded strip in the light and a sliver in the shade, and `sheet` leaves out corners inside a leaf that do not change its surface.
Now it is 9.7 billion, the median plant is even (1.02), and what is stored grew by 3%. The rest is mostly shrubs that have more twigs and look better for it.

The work to build them, in processor instructions for one plant each: 4,012 billion with 1.1, 2,751 billion as graphs in 1.2.0 and 1,962 billion in 1.2.1. At first it was far more. Every one of these was a loop that went over everything again for each piece: joining small skins, points that do not even ask to keep apart, looking for the cane that carries a leaf, the length of a stem for every corner on it, and reading the same formula from its text for each of a thousand twigs.

Built twice, 10 of 532 plants differed: pieces shared by groups that run side by side took the sky of whichever came first. The way of the sky, rounded to fourteen, is now part of what they share. `upright` counts as asking for the sky.

The bark picture of 50 plants, redwoods among them, had a hard seam at the upper edge of each tile. A pattern repeats after a whole number of cells, and that number was guessed from how fast its coordinate changes; bending the coordinate with noise made the guess far too high. Now it is read from the formula: how far the coordinate runs over one tile, without what comes back. No check looked for seams. A picture of the redwood beside the old one showed them.

A full export of 20 of the 60 main plants, with 2K textures and KTX2, is 5% less work than with 1.1 (5.0 against 5.2 trillion instructions, both released builds). The fifth more that was given here for trees came from a slower build; the oak is even, the maple 7% less, the spruce 6% more.
What had stood out was the ivy, at over twice the time: its wall counted as a stout body. Such a body may now have at most 64 pieces.

**What a program had lost.** The 116 converted plants, drawn in rows of three (1.1, 1.2.0, now), showed what no test had: `sink` at the tip of a stem was gone in 87 recipes, `apart` counted within one block only, a pull toward the sky that 1.1 ignored was obeyed, and `sink` goes along the way a copy faces, which put the limbs of the crystal tree beside their bearer. All are repaired.

Still open: the wind of the converted plants is about as good as in 1.1, better for some and worse for others; `forest_moss_cushion` and `weeping_fig` take over twice the work, a tenth of a second each.
