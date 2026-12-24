# Sylva Studio

A window for looking at plants and changing their recipes.

    cargo run --release -p sylva-studio -- --species english_oak
    cargo run --release -p sylva-studio -- --recipe downy_oak.toml

## What it can do

| | |
|---|---|
| **Quick** | Species, seed, age, season, density and the main sliders |
| **Graph** | The steps from root to leaf, with the main numbers of each |
| **All fields** | Every field of the recipe, with a search. *Edit as text* opens the whole recipe for tables that are not set yet, and says what is wrong if it cannot be read |
| **Undo, redo** | Cmd+Z and Cmd+Shift+Z, for every change to the recipe, 40 steps |
| **While dragging** | A simple draft; the finished plant follows on release, in a second or many, by species |
| **Level of detail** | The full plant, LOD0 to LOD3 or the impostor, and a button that goes to the distance where each takes over. Drafts have none |
| **Wind** | Calm, breeze, gust and storm, by the same formula as the exported data. The impostor stands still |
| **Photo** | A reference photo beside the plant, from `target/inputs/photos/<species>` or a folder given with `--photos`. Nothing is downloaded |
| **Measured** | Triangles, parts, bones, sizes and times of the plant on screen, counted on its meshes. No marks and no limits: those are in `sylva verify` |
| **Overlays** | Triangle density, parts, branch order, light |
| **Leaf Lab** | One part alone, turned by hand |
| **Edits** | Cuts, shaping volumes and guide lines as a list |
| **Seeds** | Six at a time, as small drawings of branches and leaf places |
| **Export** | USD, with `usdchecker` if it is installed. For glTF and KTX2 use `sylva build` |
| **Save** | Keeps the comments of the file. If a change cannot be written into the old text, it says that the comments were lost |

`--snapshot picture.png --mode quick|graph|fields|leaf_lab|sculpt|seed_carousel|usd_export` draws the window into a file, with `--level` and `--wind`.

`--mcp` is an older server for AI agents. It edits one recipe in memory and may write anywhere on the disk. Use [`sylva mcp`](guide.md#14-letting-an-ai-agent-do-it).

## What is missing

- Sliders that know the builder. Angle, apical, gravitropism and taper belong to older tree builders and change nothing on today's trees.
- Two plants side by side. `sylva mcp` and `sylva lodcheck --pictures` make such pictures.
- Picking a branch in the picture; drawing guide lines, volumes or cuts by hand. Cuts have a height slider only.
- Curves over the length of a branch. The four curve widgets each set one number.
- Panels that can be moved, file dialogs, dropping files onto the window.
- glTF and KTX2 export, packs of seeds.
- Working against geometry of your own, such as a wall.
- A preview that keeps up while dragging, for every species: nobody has measured it.
