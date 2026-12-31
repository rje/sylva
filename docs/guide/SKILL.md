---
name: sylva
description: Make 3D plants, trees, flowers, grass, rocks and other natural things for games with the `sylva` command, match them to photos, and give them an art style. Use when someone wants a plant or natural prop as a model (glTF, USD), a set of them, or existing ones restyled.
---

# Sylva

Sylva turns text files (recipes) into finished plant models with textures, detail levels, wind and engine exports. You write or change the text and look at the pictures it draws.

Before you begin, run `sylva guide start` and read it: it holds the way of working, the commands and which other topic to read for your task. Then read the topic itself:

- a plant of your own, or one from a photo: `sylva guide plant` and `sylva guide photo`
- leaves, bark: `sylva guide leaf`, `sylva guide bark`
- an art style for any plant: `sylva guide look`
- graphs, blocks and formulas: `sylva guide blocks` (long; search it)
- getting it into an engine: `sylva guide export`

Rules that matter:

1. Look for a built-in plant first (`sylva list-species`), and start from the one that is built most like yours.
2. Change one thing at a time, draw it with `sylva watch FILE --once`, and open the picture each time.
3. Hold it beside a photo with `sylva compare FILE PHOTO`. Read colours with `sylva colour PHOTO x,y`; never type them from a colour picker.
4. Say plainly what still differs from the photo when you hand it over.

If `sylva` is not installed, get it from the releases of https://github.com/rje/sylva.
