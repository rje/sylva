# Sylva

Sylva grows plants for games. You describe a species in a text file, and it makes the plant: geometry, textures, detail levels, an impostor, collision and wind data.
It writes OpenUSD and glTF. It is written in Rust, without C or C++ of its own.

**Version 1.6.1** ([changes](CHANGELOG.md)). 548 plants and 15 stones, corals and other natural things are built in. Six of them have had most of the work; most of the others are first versions. Some of the project's own checks fail; [what has been checked](#what-has-been-checked) says which.

**[Grow a plant in the browser](https://rje.github.io/sylva/grow.html)** · **[Project page and gallery of all plants](https://rje.github.io/sylva/)** · **[Downloads for Windows, Mac and Linux](https://github.com/rje/sylva/releases)**

    sylva render english_oak                        # a picture
    sylva new downy_oak --from english_oak          # a recipe of your own
    sylva watch downy_oak.toml                      # draws it each time you save
    sylva build downy_oak.toml --gltf               # export for engines and Blender

To build it yourself: `cargo build --release`.

**[The guide](docs/guide.md)** goes from installing to a plant in an engine.

## What it does

- **Recipes.** Trees, shrubs, ferns, palms, vines, grasses, herbs, succulents, fungi, deadwood and fantasy plants, each a commented TOML file. `sylva list-species` shows the built-in ones.
- **Stones and more.** A boulder, cliff, arch, basalt columns, river stones, scree, a drystone wall, corals, driftwood: made by the same nodes, each seed another one.
- **Places.** `sylva scene` draws plants, stones and a ground together, from one short file.
- **Individuals.** Every seed gives another plant of the species. The same recipe, seed and version give the same files.
- **Full plants without cut-outs.** Leaves are geometry, stored once and placed many times. Made for Nanite, close pictures and offline rendering.
- **Detail levels for other engines.** LOD0 to LOD3, partly with cut-out cards, and an impostor for tall plants.
- **Exports.** USD, glTF, PNG and block-compressed KTX2 textures, and a manifest with everything a program needs. [The delivery contract](docs/05-delivery-contract.md) describes them.
- **Art styles.** One small file restyles any plant: `--look painted_anime`, `low_poly`, `inked_cartoon`, `watercolour`, or [one of your own](docs/looks.md).
- **Photos.** `sylva compare` puts a photo beside your plant, `sylva colour` reads true colours off it.
- **Packs.** `sylva pack temperate` builds the plants of a biome in several ages and seeds, with hints for scattering them. Later runs build only what changed.
- **Tools.** The `sylva` command, which people, scripts and [AI agents](docs/agents.md) drive alike, and a window (`sylva-studio`).

## What has been checked

`sylva verify` runs the checks of [the scorecard](docs/GOAL.md#7-scorecard); [the log](quality/LOG.md) has the results. Rows that name 1.2.0 were measured on 30 December 2026, the others with version 1.1 or older, before all plants became graphs:

| | |
|---|---|
| Blender 5.1.1 | With 1.2.0: spruce, sword fern, sequoia and fuchsia come in with the right size and outline; with 1.2.4 also açaí, prickly pear, common reed, lavender, english ivy and crystal tree. Before that, all 60 main plants drawn and compared by eye with Sylva's pictures: practically the same. The far level of pampas grass shows a black disc. Detail levels of oak, spruce, fern and saguaro: 0.83 to 1.28 times the brightness, depending on the side |
| Unreal 5.7.4 | All 60 main plants drawn and compared by eye with Sylva's pictures: they match. 19 of them, the ones most at risk first, were also measured with 1.0.1. With materials, Nanite, collision and a far stand-in. Your project needs Nanite Foliage and Virtual Shadow Maps switched on. Plants sway; conifers and a few trees with very many small leaves only up to about their own height away. No detail levels |
| Bevy 0.20.1 | Five of the six main plants look as in Sylva (the oak only as detail level 0); the spruce has not been run. Changes of level have not been looked at, and plants stand still |
| Unity 6000.7.1 (URP) | 24 plants, with all their detail levels. Detail level 0 looks as in Sylva; the far ones keep shape and colour but are up to 1.5 times too bright in direct sun, and those of bamboo, birch and grass get thin. Plants sway at every detail level, seven species compared with Sylva in motion |
| glTF | No errors from the Khronos validator, which does not know the extensions used |
| Clean copy | A fresh clone of 1.0.0 builds in 4 minutes; drawing, making a new species and exporting by the steps above work. The test suite passes in the working copy of 1.6.1: 211 tests |
| USD | `usdchecker` is run by hand, not for every version |
| Geometry (gate 4) | 530 of 533 species clean, one plant of each. The other 3 are listed as known flaws, as are four that fail on 1 of 36 plants. Measured for 1.1.0. With 1.2.0, ten species are clean on 36 plants each, and [the known flaws](quality/KNOWN_FLAWS.md) say which of them were checked again |
| Repeatable (gate 3) | The six main species: two runs, 260 files, identical. With 1.2.0: oak, spruce and fuchsia, 146 files, identical |
| Speed | The 60 main plants export in 6.4 minutes on a laptop, with every detail level and compressed 2K textures. Measured with 1.1; with smaller textures and next to 1.1, 1.3.2 needs 5.5% less computing for all 60 and the same time. The agave needs 40% more |
| The program alone (31 December 2026) | An AI agent that had only the `sylva` program and five photos made a southern catalpa that is easily recognised, and a style after two Japanese woodblock prints for five plants. What it stumbled over is fixed in 1.4.0 |
| A piece of landscape (31 December 2026) | A second agent with 1.4.0 alone built 20 m of oak wood in one file: 457 placed things of 32 kinds, 117 MB, at most 2.4 million triangles drawn. Sylva made the plants, rocks and ground; the agent's own scripts placed them, merged the file and drew the pictures. It was opened in no other viewer |
| The guide (gates 10 and 17) | An AI agent that knew only the guide made ten plants drawn at random. All ten passed the geometry check and were exported |
| Names (gate 12) | Six plants exported under another name: the same but for the name |
| Detail levels (gate 6) | From 5 views, the six main plants hold, and so do birch, bamboo, rosemary, reed, hazel and agave. From all 85 views, fly agaric and saguaro hold; fern, spruce, grass and the oak's last levels are up to 25% too dark in some with the sun behind them |
| Wind (gate 15) | At a glance, 7 of the 60 main plants keep every limit (1.3.3, 30 December 2026), as many as with 1.1; over all 60 the limits are broken 91 times, with 1.1 100 times. In the six exemplars roots, stretch and joints hold, but leaves of oak and spruce shift by up to 1.5 pixels when the level changes (limit 1). Palms are weakest |
| Close-ups (gate 20) | Fails. Fresh reviewer agents named a fault that a second one confirmed in 2 of 18 pictures (commit c7f6702): spruce needles right at the camera, and an edge on the saguaro. An earlier batch passed (5e00e7a); the two between them failed as well |

What is wrong and shipped anyway: [quality/KNOWN_FLAWS.md](quality/KNOWN_FLAWS.md).

## Documents

| | |
|---|---|
| [Guide](docs/guide.md) | From nothing to a plant in your engine |
| [For AI agents](docs/agents.md) | The commands, and what works well |
| [Fields](docs/fields.md) | Every field of a recipe, with its default |
| [Delivery contract](docs/05-delivery-contract.md) | Every file, field and formula of an export |
| [Studio](docs/06-interactive-studio-ui.md) | What the window can and cannot do |
| [Architecture](docs/02-system-architecture.md) | How the code is laid out |
| [Families](docs/03-foliage-taxonomy.md) | Which builder makes which plants |
| [USD](docs/04-usd-and-nanite-pipeline.md) | How the USD files are put together, and why |
| [Performance](docs/08-performance.md) | What plants cost in engines; time and memory to make them |
| [Changelog](CHANGELOG.md) | What each version brought, and what is wrong with it |
| [Goal and scorecard](docs/GOAL.md) | What Sylva is meant to become |
| [Research](docs/01-competitive-and-research-deepdive.md) | Background reading, comparisons not checked |

## License

MIT or Apache 2.0, as you like. The scanned surfaces inside are in the public domain; [quality/SOURCES.md](quality/SOURCES.md) lists them.
