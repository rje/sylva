# Sylva

Sylva grows plants for games. You describe a species in a text file, and it makes the plant: geometry, textures, detail levels, an impostor, collision and wind data.
It writes OpenUSD and glTF. It is written in Rust, without C or C++ of its own.

**Not finished.** 533 species are built in. Six of them have had most of the work; 144 are first versions made in one night. Several of the project's own checks fail; [what has been checked](#what-has-been-checked) says which.

    cargo build --release
    target/release/sylva render --species english_oak              # a picture
    target/release/sylva new downy_oak --from english_oak          # a recipe of your own
    target/release/sylva watch downy_oak.toml                      # draws it each time you save
    target/release/sylva build downy_oak.toml --gltf               # export for engines and Blender

**[The guide](docs/guide.md)** goes from installing to a plant in an engine.

## What it does

- **Recipes.** Trees, shrubs, ferns, palms, vines, grasses, herbs, succulents, fungi, deadwood and fantasy plants, each a commented TOML file. `sylva list-species` shows the built-in ones.
- **Individuals.** Every seed gives another plant of the species. The same recipe, seed and version give the same files.
- **Full plants without cut-outs.** Leaves are geometry, stored once and placed many times. Made for Nanite, close pictures and offline rendering.
- **Detail levels for other engines.** LOD0 to LOD3, partly with cut-out cards, and an impostor for tall plants.
- **Exports.** USD, glTF, PNG and block-compressed KTX2 textures, and a manifest with everything a program needs. [The delivery contract](docs/05-delivery-contract.md) describes them.
- **Packs.** `sylva pack temperate` builds the plants of a biome in several ages and seeds, with hints for scattering them. Later runs build only what changed.
- **Tools.** The `sylva` command, a window (`sylva-studio`) and a server for AI agents (`sylva mcp`).

## What has been checked

`sylva verify` runs the checks of [the scorecard](docs/GOAL.md#7-scorecard); [the log](quality/LOG.md) has the results. As of 24 December 2026:

| | |
|---|---|
| Blender 5.1.1 | Full plants of six species look as in Sylva. Detail levels of four of them come out too bright |
| Unreal 5.7.4 | Full plants of six species, with materials, Nanite, collision and a far stand-in; oak, spruce, fern and grass sway. Five pass the import check; the spruce's crown covers 18% too little. No detail levels |
| Unity, Bevy | Importers are written. Neither has ever been run |
| glTF | No errors from the Khronos validator, which does not know the extensions used |
| USD | `usdchecker` is run by hand, not for every version |
| Geometry (gate 4) | 71 of 178 species had no fault, 24 December 2026. Most faults are too small to see |
| Detail levels (gate 6) | Fails. The owner has looked at the pictures and accepted them for now |
| Wind (gate 15) | Fails for grass, oak and spruce |
| Close-ups (gate 20) | Fails. The owner has looked at the pictures and accepted them for now |

What is wrong and shipped anyway: [quality/KNOWN_FLAWS.md](quality/KNOWN_FLAWS.md).

## Documents

| | |
|---|---|
| [Guide](docs/guide.md) | From nothing to a plant in your engine |
| [Fields](docs/fields.md) | Every field of a recipe, with its default |
| [Delivery contract](docs/05-delivery-contract.md) | Every file, field and formula of an export |
| [Studio](docs/06-interactive-studio-ui.md) | What the window can and cannot do |
| [Architecture](docs/02-system-architecture.md) | How the code is laid out |
| [Families](docs/03-foliage-taxonomy.md) | Which builder makes which plants |
| [USD](docs/04-usd-and-nanite-pipeline.md) | How the USD files are put together, and why |
| [Performance](docs/08-performance.md) | What plants cost in engines; time and memory to make them |
| [Goal and scorecard](docs/GOAL.md) | What Sylva is meant to become |
| [Research](docs/01-competitive-and-research-deepdive.md) | Background reading, comparisons not checked |

## License

MIT or Apache 2.0, as you like. The scanned surfaces inside are in the public domain; [quality/SOURCES.md](quality/SOURCES.md) lists them.
