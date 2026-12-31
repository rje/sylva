# Making a leaf

A leaf has two halves in a recipe. **The shape** is real geometry: a `sheet` along a line, in the group that the plant copies (most trees call it `foil`). **The picture** on it, with veins and blotches, is the group
`leaf_picture`. Nothing is cut out of a picture: the outline is the shape's.

Look at it with `sylva watch my_plant.toml --once --view leaf_0.5m`.

## The quick way

Two ready-made leaves cover most plants: `stalked_leaf` (a smooth edge) and `toothed_leaf`. `sylva shared toothed_leaf` prints everything that can be set. For a leaf wider than a hand give its `blade` more `columns`, such as `columns = 3` in a table `[….blade]`: with one, side veins become zigzags. This is a birch-like leaf:

```toml
[nodes.foil]
shared = "toothed_leaf"
teeth = 8                       # on each side
cut = 0.22                      # how deep they are
droop = 16                      # degrees that it bends down over its length
shape = { op = "ramp", join = "curve", keys = [[0, 0], [0.12, 0.86], [0.24, 1], [0.58, 0.42], [1, 0]] }
```

`shape` is half the outline: at each share of the length from foot (0) to tip (1), how wide the leaf is beside its widest place. Lay a photo of a leaf flat, take six to eight places along the midrib and write the
half width at each, divided by the largest. That is the whole trick, and it works for every simple leaf. Length and width stand in `[foliage] leaf_length` and `leaf_width`, and in `[individuals]` if they are there.

## The free way

A leaf is any group with a `sheet`:

```toml
[nodes.foil]
long = "leaf_length * draw(0.85, 1.1)"
half = "0.5 * leaf_width"
rib = { op = "line", length = "long", rise = "20 - 40 * t", steps = 12 }
shape = { op = "ramp", by = "t", join = "curve", keys = [[0, 0.1], [0.3, 1], [0.7, 0.6], [1, 0]] }
tooth = "1 - 0.25 * fract(9 * t)"
blade = { op = "sheet", line = "@rib", left = "half * shape * tooth", right = "half * shape * tooth", fold = 15, rings = 40 }
out = { op = "paint", what = "@blade", colour = "leaf * draw(0.85, 1.15)", to = "leaf" }
```

- **Teeth and lobes** are part of the width: multiply by something that rises and falls with `t`. Fine teeth need enough `rings`: at least four for each tooth.
- **Lobes** as of a maple or an oak: print `sylva recipe sugar_maple` or `sylva recipe english_oak` and look at `[nodes.foil]`.
- **Leaflets** are copies of a small leaf along a stalk: see `[nodes.foil]` in `common_ash`, `[nodes.frond]` in `lady_fern`, `coconut_palm` for a feather and `fan_palm` for a fan.
- **Bend and curl**: `rise` of the line bends it along its length, `fold` lifts both halves like an open book, and the `droop` and `lift` inputs of `sheet` bend it across. A leaf that is quite flat looks cut from paper.
- **Needles** are the shared groups `flat_needle` and `pale_needle`.

## The picture

```toml
[nodes.leaf_picture]
shared = "netted_leaf"          # a midrib, side veins and a net between
veins = 7                       # side veins on each side
strong = 0.8                    # how strong they show, 0 for none
matt = 0.3                      # 0.2 glossy, 0.5 dull
```

| Picture | For |
|---|---|
| `netted_leaf` | most broad leaves |
| `fanned_leaf` | veins that fan out into lobes: maple, plane, ivy |
| `feathered_leaf` | fine veins side by side from a stout midrib: banana, ginger |
| `ribbed_leaf` | veins from foot to tip: grass, lily, bamboo |
| `needle_leaf` | needles |
| `plain_leaf` | thick or waxy leaves without veins |

The picture is drawn with the colour `leaf`, which is `[foliage] summer_color`; the other seasons change that. What differs from one leaf to the next does not belong in the picture but in `colour` of the shape's `paint`, or in `tint` of
the copy that places it.

A recipe that has `op = "image"` in its `leaf_picture` wears a scan. Replace the whole group when you want a leaf of your own.
