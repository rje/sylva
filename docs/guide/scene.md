# Draw a place

`sylva scene FILE` grows many plants, stones and a ground, puts them together and draws one picture. Use it to see whether things fit together, and how an art style looks on a whole landscape.

    sylva scene my_meadow.toml --out meadow.png
    sylva scene my_meadow.toml --look watercolour --out washed.png

It draws only. To take a place into an engine, export its plants with `sylva pack` and place them there.

## A scene file

```toml
look = "painted_anime"      # optional: one art style for all
season = "summer"           # optional: for all plants
size = [1600, 900]          # of the picture
clouds = 0.6                # 0 clear, 1 full

[camera]
eye = [0, 1.6, 0]           # x, metres above the ground there, z
to = [0, 2, -12]            # what it looks at, in metres
fov = 48

[sun]
from = 300                  # degrees from the viewer's side round to the right
high = 42

[[things]]
what = "english_oak"        # a built-in plant, or a recipe file beside this one
at = [[-9, -22, 40, 0.6]]   # x, z, and if wanted degrees round and a factor on the size

[[things]]
what = "meadow_grass"
seeds = [1, 2, 3]           # this many different ones
count = 3000                # places that are tried
within = [-9, -19, 11, -2]  # least x and z, most x and z
where = "smooth(0.4, 0.6, noise(0.3 * x, 0.3 * z))"   # how likely it stands there, 0 to 1
apart = 0.12                # metres between two of them
size = [0.4, 0.8]
```

The viewer stands at `eye` and looks toward smaller `z`; `x` grows to the right.

| Field of a thing | Without it | What it does |
|---|---|---|
| `age`, `seeds` | as in the recipe | How old, and which individuals |
| `patch` | one plant | A square of ground cover this many metres wide |
| `sink` | 0 | Metres it stands in the ground. Stones need some |
| `lean` | 0 | Share by which it leans with the slope: 0 for trees, 1 for a flat stone |

`where` is a formula as in a graph. It knows the place, `x`, `y`, `z`, and the way the ground faces there, `nx`, `ny`, `nz`: `ny > 0.8` keeps trees off steep slopes.

## A ground

`ground = "my_ground.toml"` names a recipe with `solver = "prop"`: a `sheet` that `displace` raises with `lift`. Everything stands at its height. Without one the ground is level, and nothing of it is drawn.

`scenes/meadow` in Sylva's repository is a whole example: an oak, boulders, ferns, flowers, a cliff, spruces and hills out to the horizon.

## What works

- **Begin small:** `--tex-res 256` and a low `count`. What takes time is growing each different plant once; a thousand copies cost little.
- **Put the eye low.** At 1.1 m, flowers and stones stand before the horizon. Most paintings of landscapes look from there.
- **Keep the grass off** what it would hide, with `where`.
- **Put flowers where you look:** a poppy of its true size is small 5 m away.
- Ink lines go round what you place by hand. What is strewn gets them only where it is large, since a thousand tufts would turn black.
- Shadows reach as far as `shadows` says, in metres. A smaller number makes them sharper.
