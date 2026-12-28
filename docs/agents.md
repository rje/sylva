# Sylva for AI agents

Sylva is made to be driven by a program: plants are text files, every command works without a window, pictures come back as files, and the same recipe, seed and
version always give the same plant. An agent with a shell needs nothing but the `sylva` command.

## The commands

    sylva list-species --json                                   # what there is
    sylva new downy_oak --from english_oak                      # writes downy_oak.toml
    sylva watch downy_oak.toml --once                           # draws downy_oak.png and stops
    sylva watch downy_oak.toml --once --view leaf_0.5m          # one view, larger
    sylva build downy_oak.toml --gltf --tex-res 2048            # writes out/downy_oak/

People then only have to ask, for example: *"Make a downy oak, about 15 m tall and more open than the English oak. Show it to me in autumn, then export it for Unreal."*

`sylva help` lists every command, and `sylva help <command>` its options. `watch` without `--once` runs until it is stopped. A mistake in the recipe is reported with its line and the names that are allowed there.
`manifest.json` in the export says everything a program needs to know about it; [the delivery contract](05-delivery-contract.md) explains it.

## What works well

1. **Look for the plant first.** There are 533, some under another name. A near relative is the best start.
2. **Choose by how it is built**, not by how it looks. Leaves, bark, colours and sizes are easy to change; the way it grows is not.
   [The map in the guide](guide.md#which-plant-to-start-from) says which plant to start from.
3. **Change one thing, then look at the picture.** Sizes first, then growth, leaves, colours, and flowers last. No number says whether a plant looks right.
4. **Mind `[individuals]`.** Its ranges win over the fields of the same name. This is the most common reason why a change does nothing.
5. **Compare with photographs**, from a distance and from close by.
6. **Look at more than one seed**: `sylva render --seeds downy_oak.toml`.

[The guide](guide.md) has all of this at length, and [the field reference](fields.md) lists every field with its default. For editors and validators there is a
[JSON Schema](recipe.schema.json).

## How far it can be trusted

An agent that was given only the guide made ten plants drawn at random. All ten passed the geometry check and were exported. That says that the steps work, not that the plants were beautiful:
let a person look before you ship one.
