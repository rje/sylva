# Making a bark

Bark has three parts. Set them in this order.

1. **Its picture**, `[nodes.bark_picture]`: a tile that repeats over trunk and limbs, with cracks, plates and flakes. It decides what kind of bark it is.
2. **Its colours**, `[bark] base_color`, `crevice_color`, `upper_color`: the ridges, the cracks, and the young wood higher up.
3. **Its big relief**, `[nodes.bark]`: buttresses, bulges, furrows that are deep enough to show in the outline.

Look at it with `sylva watch my_tree.toml --once --view bark_0.5m` and `--view bark_3m`, and beside a photo with `sylva compare my_tree.toml bark.jpg --view bark_0.5m`.

## The picture

Start from the ready-made one that is most like the photo:

| Name | What it looks like |
|---|---|
| `furrowed_bark` | thick ridges between furrows that wander and join: old oak, ash, black locust |
| `plated_bark` | upright plates with chipped edges, reddish where flakes dropped: pine |
| `scaly_bark` | thin papery scales that lap over one another: spruce |
| `braided_bark` | upright ridges braided with each other: willow, tulip tree |
| `shredded_bark`, `stringy_bark` | long strips and threads: cedar, juniper, some eucalypts |
| `papery_bark` | a smooth white sheet with short dark marks: birch |
| `patchy_bark` | plates that drop off and leave pale spots: plane, lacebark |
| `smooth_bark` | smooth with soft blotches and pores: beech, young trees, shrubs |
| `fibrous_bark` | bare palm wood |
| `green_stem` | herbs and green shoots |

```toml
[nodes.bark_picture]
shared = "plated_bark"
```

`sylva shared plated_bark` prints it. Any of its named values, and any input of its `out`, can be written again below `shared` and then counts instead:

```toml
[nodes.bark_picture]
shared = "plated_bark"
plates = "cells(9 * bent_u, 3 * bent_v, 0, 2.33)"     # larger, taller plates
fresh = 0                                             # no red where flakes dropped

[nodes.bark_picture.out]
relief = "0.03 * (high - 0.5)"                        # metres: half as deep again
```

`[bark] tile` is how many metres one picture covers. If the pattern has the right form but the wrong size, change only that one: at half the number everything in it is half as large. Leave `tile = 1` in the picture's `out` as it is; that one only says over which square its formulas run.

## One of your own

A picture is a `paint` without `what`, with formulas over a square `u v` from 0 to 1. It repeats without a seam by itself.

```toml
[nodes.bark_picture]
bent_u = "u + 0.06 * (noise(6 * u, 5 * v) - 0.5) + 0.03 * (noise(24 * u, 16 * v) - 0.5)"
bent_v = "v + 0.06 * (noise(7 * u, 6 * v) - 0.5)"
crack = "cells(16 * bent_u, 6 * bent_v).y"            # how far the edge of a plate is: 0 on it
ridge = "smooth(0.02, 0.25, crack)"                   # 0 in the crack, 1 on the plate
grain = "noise(80 * u, 20 * v)"

[nodes.bark_picture.out]
op = "paint"
tile = 1
colour = "mix(crevice, base * (0.8 + 0.4 * grain), ridge)"
relief = "0.012 * ridge + 0.002 * grain"              # metres
rough = "0.9 - 0.1 * ridge"
open = "0.3 + 0.7 * ridge"                            # cracks see less sky, so they are darker
```

- More cells across than up (`16 * bent_u, 6 * bent_v`) makes tall plates; the other way round makes plates that lie.
- `bent_u` and `bent_v` are the square, bent a little by `noise`. Without that every crack is a straight line.
- Use the names `base`, `crevice` and `upper_bark` for colours, so that `[bark]` still sets them.
- Let colour, `rough`, `open` and `relief` read the same value. That is what makes it look like one material.

## The big relief

In most trees `[nodes.bark]` starts with `swell`, a relief round the trunk, and `crag`, that of its foot. In `radius` stands how the trunk widens towards the ground. Formulas there may use `a` (round the limb, 0 to 1), `v` (along it),
`y` (height in metres), `r` (its thickness) and `level` (0 is the trunk). `wave(5 * a)` makes five ribs. `sylva recipe giant_sequoia` has deep furrows and `sylva recipe twisted_hollow_tree` hollows.

## Typical mistakes

- **A new colour does nothing**: the picture is a scan (`op = "image"`). Replace the group.
- **It looks stretched or tiny**: `[bark] tile`. **It lies in black shadow**: walk to the sunny side with `--turn 270`, or use `--light overcast`. Check from three metres as well as from half a metre.
- **It looks painted on**: too little `relief`, or `open` is missing.
- **It looks like plastic**: `rough` below 0.6. Dry bark is 0.8 to 0.95.
