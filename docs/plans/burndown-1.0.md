# Burndown to 1.0

Evening of 27 December 2026. One line each: what, and when it is done. Something that is still wrong when its time is up goes to `quality/KNOWN_FLAWS.md`, and the next line starts.

| | Item | Done when | Time |
|---|---|---|---|
| [x] | 1. Unreal: conifers thin and dark | Done: voxels for needles, both pass | 60 min |
| [x] | 2. Unreal: the other main plants | Done: 60 drawn; world tree and stone pine listed | runs beside the rest |
| [x] | 3. Wind: palms, meadow grass, oak and spruce | Measured; what misses is listed in KNOWN_FLAWS. Frame strips dropped by the owner | 60 min |
| [x] | 4. Close-ups: spruce needles, saguaro edge | Not fixed: listed in KNOWN_FLAWS after seven batches | 45 min |
| [x] | 5. Detail levels from all 85 views, six exemplars | Measured from all 85 views; what misses is listed | 45 min |
| [x] | 6. Detail levels in Blender: oak, spruce, fern, saguaro | Done: 0.83 to 1.28, pass | 20 min |
| [ ] | 7. Docs: speed table, README, guide, contract | README corrected. Open: speed table and the guide's old timings, schema version in GOAL.md | 30 min |
| [ ] | 8. Final acceptance from a fresh clone, all 60 plants, each gate once | Partly run, see the end of `quality/LOG.md`. Open: gates 1, 12 and 13 with the glTF validator, 4 on all plants, 15 on all 60; final report | 90 min |
| [x] | 9. Release 1.0, project page, changelog page, atlas | Done: four downloads, the one for Apple silicon started and built a birch | 30 min |

Shipped as known flaws: plants stand still in Unity and Bevy; the full spruce and saguaro are too dark in Unity's sun; the world tree's first far level is thin; pampas grass has a black disc
far away in Blender; no engine has drawn the compressed textures.
