# Looks: one file that restyles any plant

A look is a small text file. It says how a plant's own colours are repainted, how its shapes are made simpler, and how light falls on it. Every rule is a formula of what the plant already is, so one file serves an oak
as well as a fern, and all plants of a game fit together.

    sylva looks                                          # the four that come with Sylva
    sylva render english_oak --look painted_anime
    sylva looks painted_anime > my_look.toml             # the best start for your own
    sylva watch my_oak.toml --look my_look.toml --once --view plant
    sylva build english_oak --look my_look.toml --gltf

`--look` works with `render`, `watch`, `views`, `compare` and `build`. In a pack file, `look = "my_look.toml"` in the first lines restyles all its plants. A recipe can hold one too, with the same line above its first table.

| Name | |
|---|---|
| `painted_anime` | the painted background of an animated film: soft clumps, warm tops over cool shade |
| `low_poly` | flat faces in clear colours, crowns of a few solid lumps |
| `inked_cartoon` | strong colours in two tones, an ink line round everything |
| `watercolour` | thin washes on white paper with a faint pencil line |

## The file

```toml
about = "One sentence on what it looks like."

[leaf]                      # leaves and needles; [bark] is wood and stems, [accent] flowers, fruit and caps
colour = "own * 1.2"        # the new colour, a formula
picture = "0.8 + 0.4 * noise(4 * u, 4 * v)"
detail = 0.2
relief = 0.0
rough = 1.0
through = 1.0

[shape]
lump = "0.12 * tall * (long < 0.04 * tall)"
lump_leaves = 300
leaf_size = "max(1, 0.036 * tall / long)"
leaf_share = "1 / (size * size)"

[light]
steps = 3
shade = [0.20, 0.36, 0.48]
sun = [1.45, 1.35, 1.05]
```

Everything may be left out; what is left out stays as the plant has it. An unknown name is refused, and so is a formula that makes no sense.

### Colour: `[leaf]`, `[bark]`, `[accent]`

| Field | Without it | What it does |
|---|---|---|
| `colour` | the plant's own | The new colour, linear RGB. See the names below |
| `picture` | none | Multiplies the surface's picture, for brush strokes and paper. `u` and `v` run from 0 to 1 across it, and it repeats |
| `detail` | 1 | How much of the picture's own detail stays: 0 is one plain colour |
| `relief` | 1 | How much of its bumps stays |
| `rough` | the plant's own | 1 is wholly dull. Most drawn styles want 1 |
| `through` | 1 | Times as much light passes through |

In `colour` you may say:

| Name | |
|---|---|
| `own` | the plant's own colour at that place |
| `light` | how bright that is, 0 to 1 |
| `high` | 0 at the foot of the plant, 1 at its top |
| `out` | 0 in the middle of the plant, 1 at its rim |
| `rand(a, b)` | another number for every part that is placed: a leaf, a clump, or a whole twig with all its flowers. So it cannot give each flower of a cherry a colour of its own; dots and flecks come from `picture` |

and all functions of formulas: `mix`, `rgb`, `smooth`, `max`, `min` and so on (`sylva guide blocks`).

The most useful pattern: **`own / max(light, 0.02)` is the hue alone.** Multiply it with a brightness of your choice.

    own / max(light, 0.02) * 0.9 * light ^ 0.55          # brighter, with less between light and dark: most drawn styles
    mix(light, own, 1.3)                                 # stronger colours; below 1 greyer ones. Put max(…, 0.001) round it
    mix(own, rgb(0.9, 0.5, 0.2), 0.3)                    # everything a third of the way to one colour
    … * mix(rgb(0.5, 0.8, 0.8), rgb(1.3, 1.2, 0.8), high)    # cool below, warm on top
    rgb(0.05, 0.05, 0.06)                                # one colour for everything, as in a silhouette

Always build on `own`. A look that sets one green makes a birch, a pine and an autumn maple the same.

### Shape: `[shape]`

Formulas may use `tall`, the height of the plant, and `long`, the length of its usual leaf or needle, both in metres. For a stone or another prop `long` is 0 in `facet`.

| Field | Without it | What it does |
|---|---|---|
| `leaf_size` | 1 | Times as large each leaf is |
| `leaf_share` | 1 | Share of the leaves that stay. May use `size`, which is what `leaf_size` came to |
| `leaf_wide` | 0 | The least width of a leaf beside its length, so that needles become blades that can cover something |
| `fruit_size`, `fruit_share` | 1 | The same for flowers and fruit |
| `lump` | 0 | Radius in metres of the clumps that leaves are gathered into. 0 leaves them on their twigs |
| `lump_leaves` | 0 | Leaves on the outside of each clump. 0 makes solid clumps |
| `soft` | 0 | How far leaves are lit as if the whole clump were one soft ball, 0 to 1 |
| `facet` | 0 | Size in metres of the flat faces that everything is made of. 0 leaves it smooth |

- Tie sizes to `tall`, never to metres: `0.036 * tall` is one leaf on 28 for a tree and for a herb.
- `max(1, 0.036 * tall / long)` makes leaves larger only where they are small beside the plant. Together with `leaf_share = "1 / (size * size)"` the crown stays as dense as it was.
- `(long < 0.04 * tall)` is 1 or 0. It keeps ferns, palms and flowers, whose leaves are their form, from becoming balls.

### Light: `[light]`

| Field | Without it | What it does |
|---|---|---|
| `steps` | 0 | Tones from shade to sun. 0 changes smoothly |
| `edge` | 0.2 | How soft the step between two tones is: 0 is hard, 1 as wide as the tone |
| `shade`, `sun` | | What a colour is multiplied by in full shade and in full sun. A blue shade and a warm sun do more for a painted style than anything else |
| `hollow` | 0.5 | How dark the inside of the plant gets |
| `cast` | 1 | How dark the plant's shadow on itself is |
| `line` | 0 | Width of the ink line, as a share of the picture's height |
| `line_gap` | 0.03 | A line is drawn where one thing stands this far before another, as a share of the plant's height. Higher gives fewer lines |
| `line_colour` | near black | |
| `sky` | | Two colours, at the horizon and above |
| `ground` | | |

## Making one from a picture

1. Find two or three pictures in the style. Name in words what makes it: how many tones, which colour shade has, how large the smallest shape is, whether leaves are drawn at all, lines or none.
2. Read colours: `sylva colour style.png` gives the main ones, `sylva colour style.png 0.3,0.4 0.3,0.6` a lit and a shaded place of the same tree. Shade divided by the colour in between is about `shade`, and light divided by it is about `sun`.
3. Start from the look above that is nearest, and set `[light]` first, then `[shape]`, then colours.
4. Draw it on plants that differ as much as possible: a broadleaf tree, a conifer, a fern or palm, something in flower, a grass or a mushroom. A look that was only tried on an oak fails on the pine.

       sylva views english_oak scots_pine yoshino_cherry sword_fern meadow_grass --only plant --size 600 --tex-res 512 --look my_look.toml --out looks_test

5. Hold it beside the picture: `sylva compare english_oak style.png --look my_look.toml --crop 0.1,0.2,0.5,0.8`.

## In an engine

An export holds shapes, colours and textures in the new style. **How light falls is up to your engine's shader**: without one you see the new shapes and colours in ordinary light, which already looks right for low poly.
The wishes stand in `manifest.json` as `look_light`, with the names above. In a pixel shader:

```hlsl
// n: normal, l: toward the sun, shadow: 0 to 1 from the shadow map, open: baked occlusion, 0 to 1
float tone = saturate(max(dot(n, l), 0.0) * 1.25 * lerp(1.0, open, 0.35 * hollow)) * lerp(1.0, shadow, cast);
tone = lerp(0.30 * (0.5 + 0.5 * n.y) * lerp(1.0, open, hollow), 1.0, tone);
if (steps > 0) {
    float s = tone * steps;
    float half_edge = max(0.5 * edge, 0.5 * fwidth(s));
    tone = saturate((floor(s) + smoothstep(1.0 - 2.0 * half_edge, 1.0, frac(s))) / steps);
}
float3 color = albedo * lerp(shade, sun, tone) * lerp(1.0, open, 0.5 * hollow);   // unlit output, no tone mapping
```

Leaves let light through: for them use `max(dot(n, l), 0.6 * through * max(dot(-n, l), 0.0))` in place of `max(dot(n, l), 0.0)`. Ink lines are a pass over the whole picture: draw one where the distance to the camera jumps by more than
`line_gap` times the plant's height between pixels that are `line` apart. Most engines have such an outline effect.

## Limits

- Crowns made of clumps lose what is special about hanging trees (willow), climbers on a wall and tree-like yuccas. Leave `lump` out for those, or give them a look file of their own.
- The far stand-in is baked from the restyled plant, but its light is smooth, so it is a little softer than the near levels.
