# Working with Sylva

Sylva grows plants, and things such as rocks and walls, from text files called recipes. You write the text; Sylva makes the model, the pictures, the detail levels, the wind and the export.
Making, drawing, checking and exporting work with the `sylva` program alone, and no window opens. Only the import scripts for engines are a download of their own (`sylva guide export`).

Lengths are in metres, angles in degrees, and colours are linear RGB from 0 to 1, which is **not** what a colour picker shows. `sylva colour` reads the right numbers off a picture.

## The loop

1. **Look for what you need.** There are over 500 plants, some under another name.

       sylva list-species                       # name, group, full name; --json for programs
       sylva find heart leaves                  # plants whose recipes say so; also `pod`, `spire`, `prickl`, or a block or input
       sylva render english_oak                 # draws renders/out/english_oak_sheet.png

2. **Start from the plant that is built most like yours.** How it grows matters more than how it looks: leaves, bark, colours and sizes are easy to change.

       sylva new downy_oak --from english_oak   # writes downy_oak.toml, with comments

3. **Change one thing, draw it, and look at the picture.** Really open it: no number says whether a plant looks right.

       sylva watch downy_oak.toml --once                      # draws downy_oak.png and stops
       sylva watch downy_oak.toml --once --view leaf_0.5m     # one view, larger

   Views: `sheet` (the default: several in one picture), `plant`, `above`, `below`, `leaf_0.5m`, `leaf_3m`, `bark_0.5m`, `bark_3m`, `fork_3m`. Small plants have no bark views.

4. **Hold it beside a photo**, from afar and from close by.

       sylva compare downy_oak.toml photo.jpg
       sylva compare downy_oak.toml leaf.jpg --view leaf_0.5m --crop 0.3,0.2,0.7,0.8

5. **Look at other individuals and seasons**, then check and export.

       sylva render --seeds downy_oak.toml
       sylva render --seasons downy_oak.toml
       sylva verify downy_oak.toml --gates 4
       sylva build downy_oak.toml --gltf --tex-res 2048

A good order of work: height and width, then the way it grows, then leaves, then colours and bark, flowers and fruit last. Stop when the picture is good enough for its use, not when it is perfect.

## What to read

| You want to | Read |
|---|---|
| make a plant of your own | `sylva guide plant`, then `sylva guide photo` |
| match a photo | `sylva guide photo` |
| shape a leaf, or make a bark | `sylva guide leaf`, `sylva guide bark` |
| give every plant an art style | `sylva guide look` |
| write a graph: every block, every input, every word of a formula | `sylva guide blocks` |
| see how something is done | `sylva recipe <plant>` prints any built-in recipe |
| use a ready-made part: leaf pictures, barks, twigs, bunches, cones | `sylva shared` lists them, `sylva shared <name>` prints one |
| many plants at once, ground cover, ages, stumps, snow | `sylva guide variants` |
| bring it into an engine | `sylva guide export` |

`sylva guide` lists all topics, `sylva help <command>` all options of a command.

## Three things that cost most time

- **`[individuals]` wins over the fields of the same name.** A change that does nothing is nearly always this. Change or remove the range together with the value.
- **A mistake is reported with its line and the names that are allowed there.** With `--once` the command also ends with an error, so check that before you look at an old picture.
- **TOML belongs to the last `[table]` above it.** A value of `[nodes]` cannot stand below `[nodes.stem]`.
