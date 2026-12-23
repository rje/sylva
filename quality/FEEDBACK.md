# Feedback from use in games

What came back from projects that use the exports, and the step of the plan (GOAL.md, section 6) that takes it up.

| From | Says | Step |
|---|---|---|
| MAGE, 23 December 2026, plants of d92f21b | Spruce fuller and ferns finer than before | |
| | The sun map's scale (`4x-2`) is only stated in text. Wants a number in the impostor's JSON, such as `sun_range: 2.0` | 5 |
| | Low plants (fern, bracken, rhododendron, lavender, moss) arrive without shade inside the plant. Wants sky visibility per vertex | 5 |
| | Leaf colours are too bright for physically based light; it scales them to a mean of 0.05 to 0.12 on import | 5 |
| | The last level of bracken is mostly stems | 8 |
| | Wants woodland undergrowth most: blueberry, brambles, young spruce and birch, ground ivy, dead twigs, leaf litter; then two or three meadow flowers | 10 |
| | Wants spruces with a bare lower trunk, as in dense woods; now players walk through needles | 8 |

## Why artists' models win (third review, 120 of 120)
All three reviewers name the same thing: our plants are too perfect. Theirs have crooked and kinked limbs, broken stubs, dead twigs, gaps in the crown,
leaflets that each curl their own way, blotches and browning. Ours have straight smooth limbs, repeated clean leaves, identical acorns, even crowns.
- **Deferred by the user on 23 December 2026: wear and damage.** Do not start it before they ask. When built, once for all species: crooked growth, dead twigs and stubs, gaps, blemished and varied leaves.
- The comparison itself: `island_tree_02` stands on a disc of scanned ground, which most oak answers mention. Cut off from the fourth review on.

## Which plant is more believable (fourth review, 40 answers)
Ours chosen: fern 10 of 10, young spruce 9 of 10 against a fir and 3 of 10 against a pine, young oak 6 of 10 (5 of 5 close up, 1 of 5 whole).
What lost, for step 8 or when the user asks:
- **Young oak:** leaves far too large for the crown, which becomes a ball that hides trunk and branches; foliage hangs to the ground.
- **Young spruce:** a bare gap in the stem below the leader, with a tuft on top that looks like another plant; a visible step where the leader starts.

## Unreal import test, 23 December 2026
- Unreal's test pictures show a few white specks in crowns, single pixels up to a thousand times too bright (scene colour). The export is not the cause: least roughness of the oak 0.5, all normals and
  tangents of length 1. Probably noise of a single captured frame. Look again in a normal viewport before release.

## Found while writing the contract tests, 23 December 2026
- `sylva:tint` stops at 4.0; the dead snag's brightest bark needs about 4.75 and comes out up to 16% too dark in MAGE, and the fern touches the limit too.
- `has_accent` is true for a young oak although no detail level holds an acorn, so engines load three textures for nothing.
- `bone_count` is 0 for the dead snag while `cost_nanite.bones` is 4. No reader uses either.
- `engines/unreal/sylva_import.py` takes every texture that does not end in `_albedo` or `_normal` for a linear mask, also `impostor_atlas*` and `*_base_color`. Its materials do not use them yet.

## Recipe sizes against sources, for step 8
Each definition in `quality/species/` lists its recipe's mismatches under `build.hard` ("Recipe ..."). The large ones: moss leaves ten times too long and wide; echeveria leaf twice too long, over three
times too wide, rosette 0.56 m across instead of 0.10 to 0.15; lavender leaf twice too long, about three times too wide; sagebrush leaf 0.09 m instead of 0.005 to 0.05; wisteria leaflet 0.13 m
instead of 0.03 to 0.10; box hedge 2.3 m wide instead of up to 0.6; too short: agave, rhododendron, pampas grass.

## Found while writing the delivery contract, 23 December 2026
- **Seasons, before more species:** the impostor map called `summer` holds whatever season was built, so `--season autumn` makes no summer picture and USD colours the leaves twice. USD and the impostor
  recolour by different rules, so colours would jump at the switch.
- The colour of light through leaves is only in glTF's extras; USD uses another. `UsdPreviewSurface` ignores the tint.
- `orm_channels` says blue is metallic; in the packed KTX2 surfaces blue is transmission, as their own `channels` say.
- Files of an earlier build stay in a reused folder. The manifest names the glTF files only if this build wrote them.
- `lod_triangles.Impostor` is 6 (three crossed quads in USD), `cost_traditional` counts the 2 of one quad that turns to the camera.
- Opaque skins of simplified plants count as masked triangles in `cost_traditional`.
