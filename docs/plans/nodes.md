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

So Pattern, Measure, Mix and Vary are not four pieces of code but one: a named formula. Studio still draws them as blocks.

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

**Coat.** A second skin `deep`* metres above a surface, `where` a field says so, thinning to its rim. *From:* snow, moss cushions, `peel`.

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

A recipe with `[nodes]` is built by the graph; all others as today. A species moves when its pictures are as good or better, and only then its old builder goes. For 1.x both exist.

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

Results go below, with what was missing.
