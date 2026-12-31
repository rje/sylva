# Sylva for AI agents

Sylva is made to be driven by a program: plants are text files, every command works without a window, pictures come back as files, and the same recipe, seed and version always give the same plant.
An agent with a shell needs nothing but the `sylva` command. **The instructions are in the program**, so they always fit its version:

    sylva guide start         # how to work, and what to read next
    sylva guide               # all topics: photos, leaves, bark, art styles, every block of a graph, export
    sylva guide skill         # a skill file, for agents that load skills

To install the skill for Claude Code, for example:

    mkdir -p ~/.claude/skills/sylva && sylva guide skill > ~/.claude/skills/sylva/SKILL.md

People then only have to ask: *"Make a downy oak like the one in this photo, about 15 m tall. Show it to me in autumn, then export it for Unreal."*

## Who does what

Sylva grows the plant, draws it, and makes textures, detail levels, wind and exports. The agent looks at the photos, writes the recipe or the art style, and judges the pictures. Four commands exist for that:

| | |
|---|---|
| `sylva watch FILE --once` | draws the recipe and stops |
| `sylva compare FILE photo.jpg` | the photo and the plant beside each other, in the same shape and size |
| `sylva colour photo.jpg 0.4,0.6` | the colour at a place, linear, ready to paste |
| `sylva views PLANT --look FILE` | the same plant in an art style |

`sylva help <command>` lists all options. A mistake in a recipe is reported with its line and the names that are allowed there, and `--once` then ends with an error.
`manifest.json` in an export says everything a program needs to know about it; [the delivery contract](05-delivery-contract.md) explains it.

## How far it can be trusted

An agent that was given only the guide of version 1.0 made ten plants drawn at random. All ten passed the geometry check and were exported. That says that the steps work, not that the plants were beautiful:
let a person look before you ship one.
