# Every block of a graph

This is the whole language of `[nodes]`: every block, every input, and everything a formula may say. Lengths are in metres, angles in degrees, colours are linear RGB from 0 to 1.

The parts: how a graph works; what a formula may say; the blocks (lines and points, shapes from lines, changing shapes, solids, arranging and finishing, values); complete examples.
In the tables an empty default means that the input does nothing unless you give it.

## How a graph works

A graph is the table `[nodes]` of a recipe: a set of named entries. Their order does not matter.

- **A block** is a table with an `op`, which says what it does. The other keys are its inputs. Most blocks make a *thing*: points, lines, surfaces, solids, copies, or several of these at once. Six make a *value*.
- **A wire** is `"@name"` in an input: the thing that the block `name` makes. The inputs marked with **@** below take wires. `of`, `cut`, `within`, the `from` of `grow` and the `what` of `copy` may take several, as `["@a", "@b"]`; the others use only the first.
- **A named value** is a number, a formula or a list: `long = "0.4 * height"`. Formulas use it by its name, without `@`.
- **The block `out`** is the result. Every graph needs one, and so does every group.
- **A group** is a table without `op`: a small graph inside the graph, with blocks and values of its own. `[nodes.foil]` is a group called `foil`. `copy` runs it, or a wire takes it as it is. It can use all names of the groups around it; names inside it are not seen from outside.
- **A shared group** starts from a part that comes with the program: `shared = "netted_leaf"` in a group. What stands beside that comes on top: a number, one input of a block, or a whole block with its own `op`. `sylva shared` lists them, `sylva shared netted_leaf` prints one. Files of your own lie in a folder `shared` next to the recipe.
- **`when`** can be given to every block that makes a thing. If it is 0 or less, the block makes nothing. It cannot differ from place to place.

Any number in an input may be written in one of these ways:

| Written | Means |
|---|---|
| `0.3`, `true` | A number; `true` is 1 and `false` is 0 |
| `"0.3 * height"` | A formula |
| `[2, 4]` | One number between the two, drawn once for the plant or group. The same as `draw(2, 4)` |
| `[0.1, 0.2, 0.03]` | A colour, a place or a direction. Each part may be a formula |
| `[[0, 0], [0.4, 1], [1, 0]]` | Values along `t`, eased between them; see `ramp` |

Some inputs take two separate values, not a range: `apart` of `copy`; `size` and `piece` of `voronoi`; `panels`, `section` and `high` of `sweep`; `squeeze`; `uv`; `fit` of the value blocks. The tables say so.

**Directions.** Y is up. A `line` with `rise = 0` runs along +Z, and with `rise = 90` straight up. A thing grows from its origin along its own +Y, and its upper side looks to -Z. A line has an upper side too, which decides how a sheet lies: for `rise = 0` it is up, for `rise = 90` it is -Z.

**The solver decides how `out` is read.** With `solver = "decurrent"` or `"excurrent"` (trees) `out` must hold a `sweep` with `join = true`, which is the wood; without one the plant cannot be built. All other solvers (`herbaceous`, `shrub`, `vine`, `palm`, `fern`, `grass`, `succulent`, `fungi`, `deadwood`, `prop`) must not use `join`: such a sweep has no surface there.

**Wind** needs nothing: what is swept along a line bends along it, and what stands on it goes along. See `part` for exceptions.

## What a formula may say

A formula is a text such as `"0.02 * (1 - t) + rand(0, 0.01)"`. Every value has three parts, so it can also be a colour or a place; a plain number has three equal parts. `.x`, `.y` and `.z` after a name, a call or a bracket take one part.

**Operators**, the strongest first. There is no `>=`, `<=`, `==`, `not` or `%`, and numbers are written without an exponent (`0.001`, not `1e-3`).

| Operator | |
|---|---|
| `a ^ b` | Power. Of a number below 0 only whole powers exist; others give 0. `-2 ^ 2` is -4 |
| `-a` | |
| `a * b`, `a / b` | Colours part by part. Dividing by 0 gives a huge number, no error |
| `a + b`, `a - b` | |
| `a < b`, `a > b` | 1 if true, 0 if not. So `(t > 0.5) * 3` is 3 on the upper half |
| `a and b` | 1 if both are above 0 |
| `a or b` | 1 if one of them is above 0 |

**Variables** are about the place or thing that the formula is worked out for. A variable that has no meaning there is 0, without a warning.

| Variable | Means | Has a value |
|---|---|---|
| `t` | How far along the line or surface, from 0 to 1 | on lines, swept surfaces, sheets, and points on them |
| `a` | How far round, in turns, from 0 to 1 | on surfaces of `sweep` and `revolve`, on bark, on points round a line |
| `u` | Metres round; on a sheet metres from the middle, below 0 on the left; in a picture across it | on surfaces, in pictures |
| `v` | Metres along; in a picture up from its foot | on surfaces, points on lines, in pictures |
| `x`, `y`, `z` | The place, as seen from inside the group | nearly everywhere; not in pictures that repeat |
| `nx`, `ny`, `nz` | Which way the surface faces. `ny` is 1 on top, -1 below | on finished surfaces, and points on them or round a line |
| `i`, `n` | Which one, counted from 0, and how many there are | for points, lines and copies, and on surfaces of several lines |
| `k` | The number of the line or panel; in `points` a helper value of your own; in `rows` the member | see the blocks |
| `panel`, `q` | Which panel round a sweep, and how far across it, 0 to 1. On a sheet `q` is 0 at the left edge, 0.5 in the middle, 1 at the right. On the bark of a tree `q` is how near the foot of another limb is, 0 to 1 | on surfaces |
| `band`, `p` | Which band along a sweep, and how far along it | on sweeps |
| `p` | On a line that starts at a point: how far along its bearer that point stands. In `reach` and `grow`: 0 for a line that feeds one end, 1 for the one that feeds most | on such lines |
| `side` | 0 on the outer or upper side, 1 on the inner or lower. In a sheet with `cuts` -1 left, 1 right | on surfaces |
| `level` | 0 for the trunk or first line, 1 for what leaves it, and so on | in `reach` and `grow`, on bark |
| `r` | Thickness of the line (a radius), or distance of the surface from its middle line | on lines with a thickness, their points, surfaces |
| `way` | Direction in which the line or limb runs on, as a vector; `way.y` is its upward part | on points on lines, on bark, in `grow` |

`wayx`, `wayy` and `wayz` are the three parts of `way` by another name. Inside a group that is copied, the `i`, `t` and so on of the copy are *not* known: hand them in by `with`.

**Functions**

| Function | Gives |
|---|---|
| `min(a, b, ...)`, `max(a, b, ...)` | The smallest or largest of 2 to 9 |
| `clamp(x)`, `clamp(x, low, high)` | `x` held between 0 and 1, or between the two |
| `mix(a, b, by)` | `a` where `by` is 0, `b` where it is 1. Not held to that range |
| `smooth(x)`, `smooth(from, to, x)` | 0 to 1 with a soft start and end. `from` may be larger than `to`: then it falls |
| `abs(x)`, `floor(x)`, `round(x)`, `fract(x)` | Part by part. `fract` is what is left above the next lower whole number |
| `sqrt(x)`, `exp(x)` | The root of less than 0 is 0 |
| `sin(x)`, `cos(x)`, `atan2(y, x)` | In radians: one turn is 6.2832 |
| `wave(x)` | A sine that takes turns: `wave(5 * a)` makes five waves round a stem, from -1 to 1 |
| `length(v)`, `length(x, y)`, `length(x, y, z)` | Length of a vector, or of two or three numbers |
| `rgb(a, b, c)` | A colour, place or direction |
| `rand(low, high)` | Random, another one for each element |
| `draw(low, high)` | Random, one for the whole run of a group |
| `noise(x)`, `noise(x, y)`, `noise(x, y, z)` | Lumps of several sizes, 0 to 1, mostly near 0.5. The largest are about 1 wide: `noise(8 * x, 8 * y, 8 * z)` makes lumps of 1/8 m |
| `ridged(x, y, z)` | Sharp crests between round hollows, 0 to 1. Takes one to three values as well |
| `ring(a, along, lumps)` | Noise that closes after a turn: `ring(a, 5 * v, 7)` has 7 lumps round |
| `cells(x, y, z)` | Cells about 1 wide. `.x` is the distance to the middle of the nearest, `.y` to its border, `.z` a number from 0 to 1 that only this cell has |
| `cells(x, y)` | The same, flat |
| `cells(x, y, turns, tall)` | Flat, for things that are drawn out: `tall` says how many times higher than wide a cell really is, so that borders are equally wide all round. After `turns` cells along `x` they start again; 0 for never |
| `flakes(x, y)` | Ragged flakes that overlap, one to a unit. `.x` is how high the topmost stands, `.y` how near its rim is, `.z` its own number |
| `hull(x, y, z, faces)` | A stone with flat faces, 1 across: 0 on its skin, more inside. 12 faces if not said, at least 4 |
| `hash(x)`, `hash(x, y, z)` | One random number from 0 to 1 for each whole number. `hash(i)` is the same wherever it is asked with the same block and input |
| `rows(s, n, width)` | For `n` members in a row of unequal width: how far, from 0 to 1, the place `s` (0 to `n`) lies. `width` is a formula of `k`, the number of the member |
| `edge(x, z)` | Only in a group copied to points of `voronoi`: metres to the edge of the room that the piece has, more than 0 inside |

Patterns leave out detail that is too fine for the picture or grid they are drawn on.

**`rand` and `draw`.** `draw` gives one number for each run of the group it stands in: once per plant at the top, once per different piece in a group. `rand` gives another number to each element: each point, each line of a `line` block, each corner of a sweep, each row of a sheet. Every call written down draws its own number. A *named* value keeps it: with `s = "rand(0.8, 1.2)"` both `size = "s"` and `with = { big = "s" }` of a copy see the same number. In a `solid`, in pictures and in inputs that are asked once (`steps`, `cell`, `when`), `rand` is one number for all.

**Names that every group knows**

| Name | |
|---|---|
| `height`, `crown_radius`, `trunk_radius` | From `[growth]`, for this seed |
| `age` | 1 is grown up |
| `spring`, `summer`, `autumn`, `winter`, `dead` | 1 or 0 |
| `base`, `crevice`, `upper_bark` | The colours `base_color`, `crevice_color` and `upper_color` of `[bark]` |
| `leaf` | The leaf colour of the season, from `[foliage]` |
| `accent` | `accent_color` |
| `sky`, `north` | The way up and a level direction (-Z of the plant), seen from inside the group. See `copy` for when copies share a piece |
| `under` | In a group copied onto a surface: the colour of that surface there. Elsewhere `base` |
| every name in `[individuals]` | A number drawn for this seed |

**Names you cannot use for your own values**: all variables in the table above, `way`, and the names that every group knows, except those of `[individuals]`. The latter are not refused, but at the top of the graph the one in `[individuals]` wins and your line does nothing. Function names may be used. Things may be called what you like, but a group called `leaf` hides the colour `leaf` and is refused as a circle: call it `foil`. An underscore helps: `side_`. Names consist of letters, digits and `_`, and do not begin with a digit.

## Lines and points

### line
Walks from a start in steps and turns on the way. One line, or several, or some from every point.

| Input | Default | What it does |
|---|---|---|
| `length` | 1 | Metres. Known: `i`, `n`, `rand`; with `from` all that the point knows |
| `steps` | 16 | Number of straight pieces, 1 to 4000 |
| `rise` | 0 | Degrees above level at each step; 90 is up. A formula of `t` bends the line |
| `veer` | 0 | Degrees round the upright axis, from +Z toward +X |
| `way` | | A direction for each step, in place of `rise` and `veer`. A vector twice as long makes a step twice as long |
| `toward` | 0 | A direction that pulls the line, such as `"-sky"`. Only with `pull` |
| `pull` | | How strongly it turns that way over the whole length. 1 is a clear bend |
| `start` | 0 | Where it begins; with `from` an offset from the point |
| `shift` | 0 | Moves each place by a vector afterwards, by `t` |
| `thick` | 0 | Its radius in metres, by `t`, `x`, `y`, `z`. `sweep` uses it |
| `count` | 1 | How many lines, or how many from every point |
| `from` | | **@** Points to start from. The line knows what its point knows: `r` is the thickness of the bearer there, `v` how many metres along it, `p` the same from 0 to 1. `i` counts the lines, and `t` is its own |
| `wide` | | Makes the whole line larger or smaller, so that its greatest `z` is this. For outlines |
| `high` | | The same, so that its highest place is so far above its start |
| `until` | | Makes it longer or shorter (4 times at most), so that its end comes to this height in the plant. `x`, `y`, `z` are the end's place in the plant, `r` its distance from the middle |
| `low` | | The least height at each place, by `t`. From a deeper foot it climbs there gently |
| `stop` | | The line ends at the first place where this is above 0. Knows `t`, `x`, `y`, `z` |
| `twist` | | Degrees by which its upper side is turned round it at each place |

    stem = { op = "line", length = "height", rise = "90 - 30 * t * t", steps = 20, thick = "0.01 * (1 - 0.8 * t)" }

### curve
A line through given places.

| Input | Default | What it does |
|---|---|---|
| `through` | needed | A list of places `[[x, y, z], ...]`, at least two; each number may be a formula. Straight between them |
| `steps` | | If given, a smooth curve in so many even steps (2 to 4000). Sharp corners stay sharp |
| `thick` | 0 | Radius in metres, by `t` |

    cap = { op = "curve", through = [[0, 0.05, 0], [0, 0.04, 0.03], [0, 0, 0.05]], steps = 12 }

### project
Lines drawn on a surface, such as gills under a cap. The surface must be one of `sweep`, `revolve` or a `sheet` with `columns`; on others nothing is drawn.

| Input | Default | What it does |
|---|---|---|
| `on` | needed | **@** The surface |
| `along` | 0 | Where along the surface, 0 to 1, for each place `t` of the new line |
| `round` | 0 | Where round it, in turns; across a sheet from the left edge (0) to nearly 1 at the right. 1 is 0 again |
| `side` | 0 | 1 is the inner side of a `revolve` with `thick` |
| `steps` | 16 | Pieces of each line |
| `count` | 1 | How many lines; `i` and `n` tell them apart |
| `thick` | 0 | Radius in metres |

    ribs = { op = "project", on = "@bell", count = 40, round = "i / n", along = "mix(0.2, 0.98, t)", thick = 0.001 }

### reach
Wood that runs from feet to goals and forks on the way. Every goal gets a line, from the nearest foot. For shrubs and clusters.

| Input | Default | What it does |
|---|---|---|
| `from` | needed | **@** Points: the feet. A line sets out the way its foot faces |
| `to` | needed | **@** Points: the goals. A line arrives the way its goal faces |
| `thick` | 0.005 | Radius. Knows `n` (goals still to be fed), `p` (0 at the tips, 1 at the stoutest foot), `level`, `i`, `x`, `y`, `z` |
| `split` | 0.35 | How early lines part, 0 to 1. More parts earlier |
| `crook` | 0.3 | How crooked they are |
| `step` | 0.035 | The shortest distance between two places of a line, in metres |
| `low` | | The least height, for example `"r"` to stay above the ground. Knows `r` and what `thick` knows |

    wood = { op = "reach", from = "@feet", to = "@tips", thick = "0.002 * 10 ^ p" }

### grow
Lines that go on from others step by step, toward the nearest goals, until those are reached. For crowns of trees. The result holds the given lines as well.

| Input | Default | What it does |
|---|---|---|
| `from` | needed | **@** One or more things with lines. All but the first line must start on another one: make them with `from` points on it |
| `to` | needed | **@** Points: the goals |
| `step` | 0.3 | Metres of one step |
| `see` | 10 steps | A goal draws lines that are nearer than this, in metres |
| `near` | 1.7 steps | A goal is reached at this distance |
| `toward` | 0 | A vector added to each step's direction (which is about 1 long), such as `"0.1 * sky"` |
| `flat` | 0 | Share of the upward or downward part that is taken out, 0 to 1. For level tiers |
| `crook` | 0.2 | How much each step strays |
| `where` | 1 | A step is only made to places where this is above 0 |
| `sprout` | 1 | Where on the given lines new ones may leave: above 0. Knows their `t`, `x`, `y`, `z` |
| `thick` | 0.01 | Radius. Knows `n` (ends fed through this place), `p` (0 at the tips, 1 at the foot), `level`, `t`, `i`, `x`, `y`, `z` |
| `shoulder` | 0 | A limb is at its foot at least this share as thick as its bearer, though no more than twice its own thickness |
| `ease` | 0 | The most a line may get thinner, in metres per metre. 0 for no limit |
| `keep` | 0 | Above 0: given lines stay whole and are not taken over by a stouter side branch |

`toward`, `flat`, `crook` and `where` know `x`, `y`, `z` and `way`. There are at most 220 rounds, and three lines go on from one place.

    branches = { op = "grow", from = "@stem", to = "@light", step = 0.25, sprout = "t > 0.3", thick = "0.004 * 25 ^ p" }

### points
Places to put things or start lines. What it does depends on `on` and on which other inputs there are.

| Input | Default | What it does |
|---|---|---|
| `on` | | **@** The line, surface or bark to stand on. Without it points stand free |
| `at` | | A table that says where. Free: `{ x, y, z }`. On something: `{ t, a }`, and on surfaces `side`. An entry `k` is worked out first and the others may use it |
| `count` | 1 | How many; on lines, how many on each. There `v` is the length of the line |
| `spacing` | 0.1 | On lines: metres to the next one, by `t` and `v`. On surfaces and bark: no two are closer than this |
| `from` | 0 | With `spacing` on a line: where the first one stands, 0 to 1 |
| `apart` | 0 | Free points only: a radius. Two points keep both radii between them; each tries 60 times, and the last try counts. `v` is the number of the try, so `(1 + 0.02 * v)` widens the search |
| `where` | 1 | Points where this is 0 or less are left out |
| `face` | | A direction for them to face, in place of the usual one |

| Case | Where they stand and how they face |
|---|---|
| no `on` | At `at`, facing up |
| on a line, `at` with `t` only (default 1, the end) | In the middle of the line, facing its upper side. A line of `grow` gives them its `n`: the ends fed there |
| on a line, a plain `sheet` or a surface of several lines, `at` with `a` | Beside it at its thickness `thick`, facing outward. `a = 0` is its upper side |
| on a `sweep` or `revolve` of one line, or a `sheet` with `columns`, `at` with `a` | On the surface itself, facing outward. Here `a` is that of the surface: 0 looks to +Z and 0.25 to +X on an upright one |
| on a surface or solid, `spacing` | Evenly all over it |
| on a surface or solid, only `count` | So many anywhere on it. If it was made of several lines they all stand at the ends of these: use `spacing` |
| on the bark of a tree, no `at` | All over trunk and limbs, by `spacing` or `count`. They know `t`, `a`, `v`, `r`, `level`, `way`, `nx`, `ny`, `nz` |

    seats = { op = "points", on = "@stem", count = 9, at = { t = "0.2 + 0.8 * i / n", a = "0.382 * i" } }
    free = { op = "points", count = 20, apart = 0.05, at = { x = "rand(-1, 1)", z = "rand(-1, 1)" } }

### voronoi
Points that share a face among them, as stones do in a wall. The face stands upright in X and Y, with its foot at `y = 0` and its middle at `x = 0`, and looks to +Z. `copy` a group to them: in it X and Z lie in the face, Y points out of the wall, and `edge(x, z)` is the distance to the edge of its room.

| Input | Default | What it does |
|---|---|---|
| `size` | `[1, 1]` | Two values: width and height of the face |
| `piece` | `[0.3, 0.2]` | Two values: about how wide and high a piece is. Each may use `rand`, `x` and `y` |
| `gap` | 0.01 | Metres between pieces |
| `depth` | 0 | How far each stands out, in metres. Knows `x`, `y`, `i`, `rand` |

A point's `r` is the root of the area of its room.

    rooms = { op = "voronoi", size = [2, 1], piece = ["rand(0.2, 0.4)", 0.15] }
    wall = { op = "copy", what = "@brick", at = "@rooms" }
    brick = { op = "solid", low = [-0.4, -0.1, -0.4], high = [0.4, 0.1, 0.4], cell = 0.02, inside = "min(edge(x, z), 0.06 - abs(y))" }

## Shapes from lines

### sweep
Carries a round section, or one of your own, along each line: stems, stalks, trunks, thick leaves.

| Input | Default | What it does |
|---|---|---|
| `line` | needed | **@** The lines |
| `radius` | the line's `thick` | Metres, by `t`, `a`, `v`, `x`, `y`, `z`. `r` is the line's thickness, so `"r * (1 + 0.1 * wave(5 * a))"` works |
| `sides` | 12 | Corners round it, at least 3. Knows `r` at the foot |
| `rings` | | Number of rows along it. Without `rings` and `step` there is one at each place of the line |
| `pace` | | With `rings`: where row `t` stands, from 0 to 1. `"t ^ 2"` crowds them at the foot |
| `step` | | Metres between rows, in place of `rings` |
| `angle` | `a` | Where round it each corner stands, in turns. For twisted or bunched corners |
| `panels` | `[1, 0]` | Two values: how many panels round it, each with its own `panel` (also `k`) and `q`, and how long a band is in metres, with its own `band` and `p`. The bands also set the rows |
| `section` | | Two values `[sideways, upward]` in metres, in place of `radius`. With `panels = 2` it is a leaf with two sides: `k` 0 and 1, `q` across each |
| `dome` | 0 | Metres at the end that are rounded off |
| `open` | 0 | Above 0: no lids at the ends |
| `join` | 0 | Trees only. Above 0: all lines get one common bark. The next inputs belong to it |
| `soft` | by thickness | With `join`: width in metres of the seam where a limb leaves its bearer; 0 for none. Knows `r` and `level` of the limb and the height `y` |
| `high` | chosen by itself | With `join`: up to which height, in metres, trunk and limbs are made as one solid. Two values: a second one makes another such stretch round the lowest limb. `y` is the height of the lowest limb, `r` the thickness of the trunk |

With `join`, `radius` shapes the trunk alone, by `y`, `r` and `a`, and limbs are as thick as their lines. `sides` above 24 gives the trunk more corners. `rings`, `section` and so on do nothing there.

    stalk = { op = "sweep", line = "@stem", radius = "0.006 * (1 - 0.6 * t)", sides = 8 }
    thick_leaf = { op = "sweep", line = "@stem", panels = 2, sides = 8, section = ["0.04 * sin(3.14 * t) * (1 - 2 * q) * (1 - 2 * k)", "0.006 * sin(3.14 * q) * (2 * k - 1)"] }

### revolve
Turns an outline round the upright axis: caps, cups, fruit, bells. Only `z` (distance from the axis) and `y` of the line count, and each place of the line is a row.

| Input | Default | What it does |
|---|---|---|
| `line` | needed | **@** The outline. Draw it from the axis outward |
| `radius` | 1 | A factor on the distance from the axis, by `a`, `t`, `r` (that distance) |
| `angle` | `a` | Where round it each corner stands, in turns |
| `sides` | 12 | Corners round it |
| `panels` | 1 | Panels round it, each with its own `panel` and `q` |
| `thick` | | Metres of wall, to the right of the way the outline runs: below one that runs outward. Below 0 to the other side. `side` is 1 on the inner surface. Knows `t` and `r` |
| `open` | 0 | Above 0: no lids |

    bell = { op = "revolve", line = "@cap", sides = 24, thick = "0.002 + 0.003 * (1 - t)", radius = "1 + 0.05 * wave(6 * a)" }

A cup or a trumpet, whose outline runs up and outward, needs `thick` below 0. Then the inside of the cup has `side = 1`, for a throat of another colour.

### sheet
A thin blade along each line: leaves, petals, scales. It has no thickness. There are three kinds: the plain one has only a middle and two edges; `columns` gives it a surface that can wave; `cuts` splits it into strips.

| Input | Default | What it does |
|---|---|---|
| `line` | needed | **@** The middle line |
| `left`, `right` | 0 | Metres from the line to each edge, by `t`. With `right` alone it is a strip on one side of the line (plain kind) |
| `fold` | 0 | Degrees by which both halves are folded up. Knows `t`, `q`, `u` |
| `across` | | A direction to spread to, in place of the line's own sides. Plain kind only |
| `back` | 0 | Above 0: a lower side as well, so many metres below. Not with `cuts` |
| `columns` | 4 with `cuts` | Columns on either side of the line, up to 64, or a list of where they stand from 0 (line) to 1 (edge), such as `[0, 0.3, 1]`. With a list `cuts` does nothing |
| `rings` | one at each step of the line; 40 with `cuts` | With `columns` or `cuts`: rows along it. A toothed edge needs several for each tooth |
| `pace` | | With `columns`: where row `t` stands, 0 to 1. For rows right at the teeth |
| `ahead` | 0 | With `columns` or `cuts`: metres by which a place is moved along the line, by `t`, `q`, `u`. For heart-shaped feet and slanting teeth |
| `lift` | 0 | With `columns` or `cuts`: metres upward, by `t`, `q`, `u`. For waves |
| `cuts` | | Strips on each side, as in a torn banana leaf. With `scan = "oak_leaves"` the number of lobes |
| `cut` | 0.5 | How deep it is split, 0 to 1 (0.97 at most). Knows `t`, `side`, `rand` |
| `gap` | 0.1 | How far the splits open, 0 to 1 |
| `tips` | 0 | How much the ends of the strips are rounded, 0 to 1 |
| `droop` | 0 | Degrees by which strips hang |
| `scan` | | A word: the traced outline of a real leaf. `"grass_blades"` and `"fern_leaflets"` follow the line; `left` and `right` are then their widest half widths. `"oak_leaves"` is a whole flat leaf, as long as the first line and as wide as `left` and `right` together. They belong to the picture of the same name; see `image` |
| `ear` | 0 | With a scan that has one: metres that the lobe at its foot stands out |
| `mirror` | 0 | Above 0: the scan the other way round |

    wavy = { op = "sheet", line = "@stem", left = 0.03, right = 0.03, columns = 4, lift = "0.004 * sin(40 * t) * abs(2 * q - 1)" }
    torn = { op = "sheet", line = "@stem", left = 0.1, right = 0.1, cuts = 7, cut = "rand(0.4, 0.9)", gap = 0.2, droop = 40 }

## Changing shapes

### bend
Lays a thing that stands upright along a line. Its height becomes the way along; what is longer than the line goes on straight.

| Input | Default | What it does |
|---|---|---|
| `what` | needed | **@** A thing that stands on the origin along Y |
| `along` | needed | **@** The line; only the first counts |

    bowed = { op = "bend", what = "@stalk", along = "@arch" }

### fit
Makes lines or points as wide and high as asked. For canes and crowns whose final size is hard to foresee.

| Input | Default | What it does |
|---|---|---|
| `what` | needed | **@** Lines or points, without any surface |
| `wide` | as it is | How far the farthest place is to be from the upright axis, in metres |
| `high` | as it is | How high the highest place is to be |
| `squeeze` | `[0, no limit]` | Two values: the least and most factor outward. Where less would be needed, only the far ends come in |
| `low` | | The least height of a line once it has left the ground. Knows `t`, `r`, `x`, `y`, `z` |
| `stop` | | A line ends at the first place where this is above 0. Knows the same |

    sized = { op = "fit", what = "@canes", wide = "crown_radius", high = "height", low = "r" }

### displace
Moves the surface: ribs, bumps, ragged rims.

| Input | Default | What it does |
|---|---|---|
| `what` | needed | **@** The surface, solid or bark. A solid becomes a surface |
| `by` | 0 | Metres outward. Knows all that the surface knows: `t`, `a`, `u`, `v`, `q`, `side`, `r`, `x` to `nz` |
| `along` | the way it faces | A vector to move along, not made 1 long |
| `lift` | 0 | Metres straight up as well |

On bark only `by` is allowed. Its formula also knows `level`, and `v` is metres along the limb. Several `displace` blocks add up.

    ribbed = { op = "displace", what = "@stalk", by = "0.0006 * wave(3 * a)" }

### coat
A layer on a surface, closed on all sides: snow, moss, icing. Only the layer; `merge` it with the thing.

| Input | Default | What it does |
|---|---|---|
| `what` | needed | **@** The thing, with the copies it carries |
| `deep` | 0.05 | Thickness in metres |
| `where` | what faces up | A share of that thickness, 0 to 1; it thins out toward 0 |

    snow = { op = "coat", what = "@stalk", deep = 0.004, where = "smooth(0.2, 0.7, ny)" }

## Solids

A solid is a grid of cells that know how deep inside they are. It may have holes and overhangs. When it is painted, displaced or shown it becomes a surface that knows only `x`, `y`, `z`, `nx`, `ny` and `nz`. Half the `cell` takes eight times as long.

### solid
A shape from a formula.

| Input | Default | What it does |
|---|---|---|
| `inside` | 0 | Above 0 inside, below 0 outside; best about the metres to the skin. Knows `x`, `y`, `z`. `min` of two keeps what both have, `max` joins them, `min(a, -1 * b)` takes `b` away |
| `low`, `high` | `[-1, -1, -1]`, `[1, 1, 1]` | Two corners of the box that is looked at. What reaches beyond is cut off flat |
| `cell` | 0.05 | Metres. At most 60 million cells |

    egg = { op = "solid", low = [-0.2, -0.3, -0.2], high = [0.2, 0.3, 0.2], cell = 0.01, inside = "0.15 - length(x, 0.7 * y, z)" }

### wear
Rounds a solid off as weather does: what stands out goes first.

| Input | Default | What it does |
|---|---|---|
| `what` | needed | **@** A solid, not a surface |
| `steps` | 10 | How long. One step reaches one cell, so a finer grid needs more |
| `soft` | 1 | How soft it is at each place, 0 to 1. Knows `x`, `y`, `z` |
| `hollows` | 0.2 | How fast hollows fill up, compared with edges |

    pebble = { op = "wear", what = "@egg", steps = 20, soft = "noise(9 * x, 9 * y, 9 * z)" }

### blend
Joins solids or closed surfaces into one solid, and cuts others out of it.

| Input | Default | What it does |
|---|---|---|
| `of` | needed | **@** What is joined, one or several |
| `cut` | | **@** What is taken away |
| `within` | | **@** Only what lies inside these is kept |
| `soft` | 0 | Metres over which they melt together, also at cuts |
| `cell` | longest side / 80 | Metres |

    holed = { op = "blend", of = ["@egg", "@pebble"], cut = "@stalk", soft = 0.02 }

### fracture
Breaks a solid or closed surface into pieces with flat faces between them. Each piece is a copy with a point in its middle.

| Input | Default | What it does |
|---|---|---|
| `what` | needed | **@** What is broken |
| `size` | longest side / 4 | About how large pieces are, in metres; three numbers for each direction. At most 4000 pieces |
| `gap` | 0 | Metres between them |
| `at` | | **@** Points: one piece round each, in place of `size` |
| `cell` | longest side / 80 | Metres |

    shards = { op = "fracture", what = "@egg", size = [0.1, 0.3, 0.1], gap = 0.005 }

### settle
Lets copies fall one after the other, the lowest first, until they rest on the ground (`y = 0`), on something, or on each other.

| Input | Default | What it does |
|---|---|---|
| `what` | needed | **@** A thing with copies, from `copy` or `fracture` |
| `on` | | **@** What they fall on, besides the ground |
| `sink` | 0 | Metres that each sinks in afterwards. Knows `i`, `x`, `y`, `z`, `rand` |
| `tip` | 1 | 0: they fall straight down and do not tip or slide |
| `grip` | 0.6 | How steep a slope must be before they slide on it |
| `cell` | mean width / 16 | How finely they feel each other, in metres |

    heap = { op = "settle", what = "@shards", grip = 0.8 }

## Arranging and finishing

### copy
Puts things at points. If `what` is a group, `copy` runs it.

| Input | Default | What it does |
|---|---|---|
| `what` | needed | **@** The thing or group, or several to `pick` from |
| `at` | needed | **@** Points |
| `size` | 1 | A factor. Three numbers stretch it along its own X, Y and Z, but only with `fuse` or on a tree; elsewhere the first counts for all |
| `turn` | 0 | Degrees round its own Y, the way the point faces. First |
| `lean` | 0 | Degrees that Y then leans toward its own Z. On a point of a line, Z runs along the line |
| `roll` | 0 | Degrees round its own Z after that |
| `upright` | 0 | Share by which it is then turned toward the sky, 0 to 1 |
| `spin` | 0 | Degrees round its own Y at last |
| `frame` | the way the point faces | A direction for its Y to start from, such as `"way"` |
| `sink` | 0 | Metres that it is pushed back against the way the point faces. Below 0 outward |
| `where` | 1 | No copy at points where this is 0 or less |
| `pick` | 0 | Which of several in `what`, from 0: `"floor(rand(0, 3))"` |
| `with` | | A table of values handed to the group: `{ stage = "rand(0, 1)", k_ = "i" }`. They win over values of the same name in the group, which are then only defaults |
| `variants` | see below | How many different pieces are made for copies that are handed the same values, 1 to 64 |
| `apart` | | Two values `[reach, share]`: `reach` is how large one is in metres, and at a `share` of 1 they just touch. Copies without room draw again up to ten times, then stay away. Holds between all copies of that name in the plant |
| `plumb` | 0 | Above 0: hangs straight however its bearer leans. `frame` then counts as seen from the whole plant, so down is `[0, -1, 0]`: `frame = [0, -1, 0], plumb = true` for a pod or catkin that is drawn along +Y |
| `tint` | 0 | -1 to 1: from a little darker and cooler to lighter and warmer |
| `fuse` | 0 | Above 0: becomes part of the surface that carries it. For many tiny things. On bark it sits on the finished bark |

All formulas know what the point knows: `i`, `n`, `t`, `a`, `v`, `r`, `x`, `y`, `z`, `rand`.

**How many different ones?** With neither `with` nor `variants` all copies are the same piece, whatever `draw` stands in the group. With `with` alone every copy is made on its own. `variants = 5` makes five to choose from, for each set of handed values. Pieces are stored once and placed often, so use it for all that is many. A group that uses `sky` is only right for every copy if each has its own piece: give `with`, not `variants`.

**Leaves on a stem.** With points round a line, `turn = 180, lean = L - 90` leans a leaf `L` degrees from the way the stem runs, with its upper side toward the tip.

A group may copy itself, for limbs on limbs, if something ends it: hand in `deep = "deep + 1"` and let a `count` become 0. Twelve deep is the limit.

    leaves = { op = "copy", what = "@foil", at = "@seats", turn = 180, lean = -40, size = "rand(0.8, 1.1)", variants = 4 }

### merge
Several things as one.

| Input | Default | What it does |
|---|---|---|
| `of` | needed | **@** One or several |
| `fuse` | 0 | Above 0: copies become part of one surface too. `paint` and `displace` need that, for they leave copies alone |

    both = { op = "merge", of = ["@stalk", "@leaves"] }

### part
Says what a thing is called and how it moves.

| Input | Default | What it does |
|---|---|---|
| `what` | needed | **@** The thing |
| `called` | the block's name | A word: its name in the export. Or a list of words to `pick` from. On lines for the bark of a tree some have a meaning: `"dead"` dead wood, `"root"` a root, `"wall"` a root that stands as an upright wall, `"limb"` a limb although it goes into the ground, as a stilt does |
| `pick` | 0 | Which word of the list, from 0 |
| `still` | 0 | Above 0: it does not bend in the wind, nor does what it carries |
| `limbs` | 0 | Above 0: each line of the swept surface sways on its own, as the canes of a shrub do |

    canes_ = { op = "part", what = "@stalk", called = "stems", limbs = true }

### paint
Colour, material and pictures. It has three uses:

1. **Colour on the corners** of a surface: `colour` and `to`. The colour is as fine as the surface has corners.
2. **A picture that repeats**, painted from formulas over a square: `tile`, usually in a group of its own without `what`. Nothing needs to refer to it. A plant has one for each material; the first in the alphabet counts. Without one you get a plain one.
3. **A picture of its own for the whole wooden surface**, which does not repeat: `picture = true` with `what`. For rocks and logs.

| Input | Default | What it does |
|---|---|---|
| `what` | | **@** The surface. Not needed for a picture that repeats |
| `to` | as it was; sheets start as leaf, all else as wood | A word: `"wood"`, `"leaf"` (light passes through) or `"flesh"` (petals, fruit, spines, mushrooms) |
| `colour` | corners as they were; in pictures 0.5 | On corners it knows all that the surface knows. In a picture that repeats only `u` and `v` have a value, in a `picture` only `x`, `y`, `z`, `nx`, `ny`, `nz` |
| `uv` | | Two values: where on the picture each corner lies, 0 to 1 across and up. A sweep starts with `a` and the same scale along, a sheet with the leaf from edge to edge and foot to tip |
| `tile` | 0 | Above 0: a picture that repeats, so many metres wide. `u` and `v` run from 0 to this number. With a `what` that has no `uv`, the picture is also laid on it at this size from the side each face looks to. For bark use the same number as `tile` in `[bark]`, for leaves and flesh 1 |
| `picture` | 0 | `true` for use 3. Wood only |
| `relief` | 0 | In pictures: metres that a spot stands out. It makes light and shade, not shape |
| `rough` | from the recipe | In pictures: 0.05 to 1. Low shines |
| `through` | 0.75 | In pictures of leaves and flesh: how much light passes, 0 to 1 |
| `open` | from `relief` | In pictures: how much of the sky a spot sees, 0 to 1. Low for furrows |
| `slope` | from `relief` | In pictures: which way a spot faces, `(across, up, out)`, such as an `image` with `give = "slope"` |
| `tint` | 1 | With `tile` or `picture` together with `what` and `colour`: a factor on the corners, for what differs from piece to piece |
| `flat` | 0 | Above 0: plane faces with sharp edges |

Good to know:

- **Corners and picture are multiplied.** What you see is the picture times the corner's colour, divided by `base` on wood, by `leaf` on leaves and by 0.5 on flesh. So a leaf whose corners are `leaf` shows the picture as painted, and the picture of flesh should be a grey round 0.5.
- **Leaves must be copied.** A surface painted `"leaf"` that lies in the `out` of the plant itself, and carries nothing, is drawn with the picture of the wood. Put it in a group and `copy` it to a point.
- **On the bark of a tree** only `colour` counts. It knows `a`, `v`, `t`, `r`, `level`, `y` and `q`. The picture of the bark lies over it.
- Patterns in a picture repeat with it by themselves. A formula that uses `u` or `v` in other ways must come out alike at both edges. The picture of the wood may be moved sideways, unless `slope` is given.

    green = { op = "paint", what = "@stalk", to = "leaf", colour = "leaf * mix(1.4, 1, t)" }

## Values

These six blocks make a value that may differ from place to place. Use them by name in any formula, without `@`: `spots = { op = "pattern", frequency = 9 }`, then `colour = "base * spots"`. They take no `when`. Inputs marked "a word" take one of the listed words and no formula.

### pattern
The patterns of the formulas, with their own inputs.

| Input | Default | What it does |
|---|---|---|
| `kind` | `"noise"` | A word: `"noise"`, `"ridged"`, `"ring"`, `"cells"`, `"hull"`, `"hash"`, `"flakes"`. See the functions of the same names |
| `at` | `[x, y, z]` | The place that is asked: three values or one vector. In a picture `["u", "v", 0]`; for `"ring"` `["a", along, lumps]` |
| `frequency` | 1 | Factor on the place, one or three numbers. More is finer |
| `offset` | 0 | Added after that |
| `faces` | 12 | For `"hull"`: how many flat faces |
| `give` | `"middle"`; for cells and flakes `"all"` | A word: `"middle"` or `"height"` the first part, `"border"` or `"rim"` the second, `"number"` the third, `"all"` all three |
| `fit` | | Two values that become 0 and 1, softly. The second may be the smaller |

Cells are always in space here. For flat ones use `cells(x, y)`.

    crack = { op = "pattern", kind = "cells", frequency = 4, give = "border", fit = [0.08, 0.02] }

### measure
Asks the place itself, or how it lies to another thing.

| Input | Default | What it does |
|---|---|---|
| `what` | `"height"` | A word, see below |
| `to` | | **@** The other thing; needed for the last three words |
| `within` | 0.1 | For `"hollow"`: how wide a hollow counts, in metres |
| `fit` | | Two values that become 0 and 1, softly |

| Word | Gives |
|---|---|
| `"height"`, `"up"`, `"along"`, `"length"`, `"round"`, `"radius"`, `"number"` | `y`, `ny`, `t`, `v`, `a`, `r`, `i` |
| `"distance"` | Metres to the thing: below 0 inside a solid. For lines, points and surfaces it is to the nearest place or corner |
| `"hollow"` | 0 on open ground to 1 in a narrow crack. `to` must be a solid, best the one that is painted |
| `"inside"` | How many closed surfaces of the thing lie round the place |

    dirt = { op = "measure", what = "hollow", to = "@pebble", within = 0.05 }

### image
A scanned picture that comes with the program. It is 1 wide and 1 high and repeats.

| Input | Default | What it does |
|---|---|---|
| `of` | needed | A word: `"oak_bark"`, `"spruce_bark"`, `"saguaro_skin"`, `"oak_leaves"`, `"grass_blades"`, `"fern_leaflets"`, `"fly_agaric"` |
| `at` | `[u, v, 0]` | Where on it: across and up |
| `give` | `"colour"` | A word: `"colour"`, `"slope"` (for the `slope` of `paint`) or `"height"` (0 to 1; only the two barks and `"saguaro_skin"` have it) |

    photo = { op = "image", of = "oak_bark", at = ["2 * u", "2 * v", 0] }

### ramp
Values at places, and what lies between them. For outlines, colours along a leaf, seasons.

| Input | Default | What it does |
|---|---|---|
| `by` | `t` | What it goes by |
| `keys` | needed | A list of pairs `[place, value]`, places rising and plain numbers. A value may be a formula or a colour. Before the first and after the last it stays level |
| `join` | `"eased"` | A word: `"eased"` is level at each value, `"curve"` one smooth curve that never goes beyond a value, `"straight"` |

`[[0, 1], [1, 3]]` in place of a number is a ramp along `t`, eased.

    outline = { op = "ramp", join = "curve", keys = [[0, 0.1], [0.3, 1], [1, 0]] }

### random
A random number.

| Input | Default | What it does |
|---|---|---|
| `low`, `high` | 0, 1 | The two ends |
| `per` | `"copy"` | A word: `"copy"` is `rand`, another for each element; `"group"` is `draw`, one for each run of the group |

    grown = { op = "random", low = 0.7, high = 1.2 }

### mix
Goes from one value to another.

| Input | Default | What it does |
|---|---|---|
| `a`, `b` | 0, 1 | The two values, numbers or colours |
| `by` | 0.5 | 0 gives `a`, 1 gives `b` |

    ripe = { op = "mix", a = "leaf", b = "accent", by = "smooth(0.4, 0.9, t)" }

## Complete examples

Each is a whole `[nodes]`, to put in place of that of a recipe made with `sylva new`. The first line says which `solver` it was drawn with. Take out names in `[individuals]` that the graph does not use.

**Leaf with a toothed outline** (`herbaceous`). The teeth are a saw, `fract(teeth * t)`, that takes off up to a quarter of the width. `rings` has eight rows for each tooth.

```toml
[nodes]
one = { op = "points" }
out = { op = "copy", what = "@foil", at = "@one", turn = 180 }

[nodes.foil]
long = 0.12
wide = 0.035          # half the width
teeth = 9             # on each side
mid = { op = "line", length = "long", rise = "85 - 45 * t" }
shape = { op = "ramp", keys = [[0, 0], [0.35, 1], [0.7, 0.6], [1, 0]], join = "curve" }
half_ = "wide * shape * (1 - 0.25 * fract(teeth * t))"
blade = { op = "sheet", line = "@mid", left = "half_", right = "half_", columns = 3, rings = 72, fold = 15 }
out = { op = "paint", what = "@blade", to = "leaf", colour = "leaf * mix(1.5, 1, smooth(0, 0.15, abs(2 * q - 1)))" }
```

**Twig with leaves** (`herbaceous`, `height = 0.3`). 0.382 of a turn from leaf to leaf is how most plants do it.

```toml
[nodes]
line_ = { op = "line", length = "height", rise = "80 - 30 * t", thick = "0.003 * (1 - 0.7 * t)" }
rod = { op = "sweep", line = "@line_", sides = 6 }
wood = { op = "paint", what = "@rod", to = "wood", colour = "base" }
places = { op = "points", on = "@line_", count = 12, at = { t = "0.15 + 0.85 * i / (n - 1)", a = "0.382 * i" } }
leaves = { op = "copy", what = "@foil", at = "@places", turn = 180, lean = -40, upright = 0.2, size = "rand(0.8, 1.1) * (1 - 0.4 * t)", variants = 4 }
out = { op = "merge", of = ["@wood", "@leaves"] }

[nodes.foil]
long = "draw(0.06, 0.075)"
mid = { op = "line", length = "long", rise = "90 - 45 * t", steps = 12 }
half_ = "0.28 * long * sin(3.1416 * t) ^ 0.8"
blade = { op = "sheet", line = "@mid", left = "half_", right = "half_", fold = 12 }
out = { op = "paint", what = "@blade", to = "leaf", colour = "leaf * draw(0.85, 1.15)" }
```

**Bark with relief and painted colour** (`decurrent`, `height = 6`, `trunk_radius = 0.18`). One value, `ridge`, moves the bark and colours it, so that furrows are dark.

```toml
[nodes]
stem = { op = "line", length = "height", rise = 90, steps = 24, thick = "trunk_radius * (1 - 0.9 * t)", shift = "rgb(0.02 * sin(5 * t), 0, 0) * height" }
limbs_at = { op = "points", on = "@stem", count = 9, at = { t = "0.35 + 0.6 * i / n", a = "0.382 * i" } }
limbs = { op = "line", from = "@limbs_at", way = "rgb(nx, 0.5 + t, nz)", length = "0.4 * height * (1.2 - p)", thick = "0.45 * r * (1 - 0.85 * t)" }
wood = { op = "merge", of = ["@stem", "@limbs"] }
skin = { op = "sweep", line = "@wood", join = true, radius = "r * (1 + 0.5 * exp(-y / 0.3))", soft = "0.5 * r" }
ridge = "ridged(14 * a, 1.2 * v) * smooth(0.02, 0.08, r)"
raised = { op = "displace", what = "@skin", by = "0.12 * r * (ridge - 0.5)" }
out = { op = "paint", what = "@raised", colour = "mix(crevice, base, smooth(0.2, 0.6, ridge)) * (0.8 + 0.4 * noise(3 * x, 3 * y, 3 * z))" }
```

**A picture of bark that repeats.** Put it below the graph above, or below any other whose wood should wear it.

```toml
[nodes.bark_picture]
bent = "u + 0.06 * (noise(3 * u, 3 * v) - 0.5)"
plates = "cells(9 * bent, 3 * v, 0, 3)"
high = "smooth(0.02, 0.25, plates.y) * (0.75 + 0.25 * noise(30 * u, 20 * v))"

[nodes.bark_picture.out]
op = "paint"
tile = 1
colour = "mix(crevice, base * (0.8 + 0.4 * plates.z), high)"
relief = "0.015 * (high - 0.5)"
rough = "0.95 - 0.1 * high"
```

**A picture of a leaf that repeats.** `u` runs across the leaf, with the middle at 0.5, and `v` from foot to tip. Put it below the graph of the leaf or the twig.

```toml
[nodes.leaf_picture]
side_ = "abs(2 * u - 1)"
veins = "smooth(0.75, 0.95, abs(2 * fract(8 * (v - 0.35 * side_)) - 1))"
middle = "1 - smooth(0.02, 0.06, side_)"
vein = "max(middle, 0.6 * veins)"

[nodes.leaf_picture.out]
op = "paint"
to = "leaf"
tile = 1
colour = "leaf * mix(0.9 + 0.2 * noise(6 * u, 6 * v), rgb(1.7, 1.6, 1.5), vein)"
relief = "-0.004 * vein"
rough = 0.5
through = "0.8 - 0.4 * vein"
open = 1
```

**Flower of petals** (`herbaceous`, `height = 0.3`). Points without `at` all stand at the origin; `turn` spreads the petals and `lean` opens them.

```toml
[nodes]
stalk = { op = "line", length = "height", rise = 90, thick = 0.002 }
green = { op = "sweep", line = "@stalk", sides = 6 }
stem = { op = "paint", what = "@green", to = "leaf", colour = "1.3 * leaf" }
top = { op = "points", on = "@stalk", at = { t = 1 }, face = "sky - 0.6 * north" }
head = { op = "copy", what = "@bloom", at = "@top" }
out = { op = "merge", of = ["@stem", "@head"] }

[nodes.bloom]
many = 8
ring_ = { op = "points", count = "many" }
petals = { op = "copy", what = "@petal", at = "@ring_", turn = "360 * i / n + rand(-4, 4)", lean = "60 + rand(-6, 6)", variants = 3 }
dome = { op = "curve", through = [[0, 0, 0], [0, 0.002, 0.007], [0, 0.007, 0.005], [0, 0.009, 0]], steps = 10 }
ball = { op = "revolve", line = "@dome", sides = 16 }
eye = { op = "paint", what = "@ball", to = "flesh", colour = "rgb(0.6, 0.35, 0.03) * (0.7 + 0.6 * hash(40 * a, 40 * t))" }
out = { op = "merge", of = ["@petals", "@eye"] }

[nodes.petal]
long = "draw(0.032, 0.036)"
mid = { op = "line", length = "long", rise = "100 - 40 * t", steps = 10 }
half_ = "0.011 * sin(3.1416 * t ^ 1.4) ^ 0.7 + 0.001"
blade = { op = "sheet", line = "@mid", left = "half_", right = "half_", columns = 2, fold = 10 }
out = { op = "paint", what = "@blade", to = "flesh", colour = "mix(rgb(0.75, 0.6, 0.2), accent, smooth(0.05, 0.4, t))" }
```

**Rock from a solid** (`prop`). A stone with 14 flat faces, a little lumpy, worn, with moss on what faces up. This is a whole file: what
`[growth]` and `[bark]` say about a trunk has to be there, but does not show on a stone.

```toml
recipe_version = 6
id = "mossy_stone"
display_name = "Mossy Stone"
family = "prop"
solver = "prop"
default_seed = 1
static = true
[growth]
height = 1.0
crown_radius = 1.0
trunk_radius = 0.3
[bark]
base_color = [0.20, 0.19, 0.17]
crevice_color = [0.05, 0.045, 0.04]
upper_color = [0.20, 0.19, 0.17]
roughness = 0.9
[nodes]
block = { op = "solid", low = [-0.6, -0.1, -0.5], high = [0.6, 0.8, 0.5], cell = 0.02, inside = "hull(x, y - 0.3, z / 0.8, 14) + 0.05 * (noise(4 * x, 4 * y, 4 * z) - 0.5)" }
stone = { op = "wear", what = "@block", steps = 6 }
moss = "smooth(0.5, 0.8, ny + 0.6 * (noise(5 * x, 5 * y, 5 * z) - 0.5))"
grain = "noise(60 * x, 60 * y, 60 * z)"
out = { op = "paint", what = "@stone", picture = true, colour = "mix(rgb(0.2, 0.19, 0.17) * (0.7 + 0.6 * grain), rgb(0.04, 0.07, 0.015), moss)", relief = "0.004 * (grain - 0.5) + 0.01 * moss", rough = 0.9 }
```

One `picture` covers the whole stone and is `--tex-res` wide, so a boulder of 2 m looks soft from half a metre. Linear colours to start from, which are
darker than they look on a screen: granite `0.18, 0.17, 0.16`, wet soil `0.05, 0.035, 0.022`, dry leaf litter `0.16, 0.10, 0.055`, moss `0.04, 0.07, 0.015`.
