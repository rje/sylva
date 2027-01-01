# Known flaws

What is wrong, shipped anyway, and why that is all right for now. One line each. A flaw leaves this list when it is fixed.

## In the browser
- Tried in Firefox on a Mac only, not in Chrome, Safari or on a phone. 141 of the 563 recipes were grown in WebAssembly, all without a fault; five were looked at.
- `umbrella_thorn` needs 1.2 GB of memory there, more than a phone gives a page. Very large trees have up to 29 million triangles, which is too many for a phone to turn smoothly.
- `basalt_columns` took 32 seconds in Firefox, and 9 in Node on the same Mac; `slate_outcrop` 11 and `limestone_cliff` 5 in Node. A browser gives it one thread.
- Close up, leaves of large trees are visibly simplified, and needles are wider and fewer than in an export. Nothing moves in the wind.

## Main plants
- **English oak, Norway spruce, wind:** when the detail level changes, some leaves move by up to 1.5 pixels (oak) and 1.1 (spruce) in the most extreme pose (limit 1). Skipped test: `wind_faults_planted_in_real_plants_are_caught`.
- **Common reed, wind:** blades stretch by 5.3% in the most extreme pose (limit 5%).
- **Norway spruce, light:** lit from behind, the light stored in its needles is up to 31% off (limit 25%). Skipped test: `stored_light_matches_rays_where_a_camera_looks`.
- **Norway spruce, detail levels:** the boughs of LOD1 and LOD2 are ragged and lose their drooping layers. Against the sun some of their cards flash pale grey as a whole.
- **Norway spruce, close up:** needles within a few centimetres of the camera show that they are made of a few flat faces, and the bark of thin twigs is stretched along them. **Saguaro, close up:** where one rib stands in front of the next with bark on the one and green skin on the other, the edge reads as a seam. Gate 20 is red for these two.
- **Saguaro, detail levels:** the far levels look speckled.
- **Impostors:** up to 32% too bright seen from above.
- **Main plants, detail levels from all 85 views** (gate 6, 27 December 2026; brightness limit 0.90 to 1.10): too dark with the sun behind them, `sword_fern` in 5 to 11 views (worst 0.85), `norway_spruce` in 8 to 35 (0.81), the oak's LOD3 in 2 (0.88). Impostors, worst view: fern 0.76, spruce 0.75, meadow grass 0.81. Fly agaric and saguaro hold. No change of level jumps out in the camera moves.

## Other plants
- **Limbs with a visible foot on the far side of the trunk:** `world_tree` (76 cm on a trunk 22 m thick, 90 m up, 4 of 36 plants), `twisted_hollow_tree` (44 mm, 5 of 36), `pacific_madrone` (3 cm, 1 of 36), `live_oak` (6 cm, 2 of 36), `jacaranda` (7 cm, 1 of 36), `olive_tree` (3 cm, 1 of 36), `baobab` (20 cm), `rain_tree` (7 cm) and `kauri_tree` (2 cm; 2 of 36 each). Close up the last three look like ordinary forks.
- **World tree, detail levels:** LOD1 covers 0.84 of the full plant (limit 0.88) and is a little dark (0.89, limit 0.90).
- **Giant sequoia:** one limb bends a little tighter than it is thick (0.97 of its radius), in 3 of 36 plants. **Coast redwood:** the impostor has a colour or brightness just outside the limit (luma 0.90).
- **Silk floss tree** stands still in the wind.
- **Tufts in the wind:** `lavender` stretches by up to 8% at the limit (1.1: 4%) and changes by up to 17 pixels between levels, though 18 of 24 plants keep every limit (1.1: 1 of 24); `acai_palm` stretches by up to 14% (1.1: 23%); farthest away, the feet of `nipa_palm` slide by 26 mm in that pose (1.1: 0.3); stems of `common_poppy` that touch can part by 137 pixels (1.1: 5) because they only cross and are not joined; cards of `lemongrass`, `turmeric` and `barley` at far levels come loose from their neighbours in the most extreme pose. Not judged by eye.
- **Wind limits of the 60 main plants, next to 1.1** (one plant each, 1.3.3; the plants of a seed differ between the two): roots 4 over the limit (1.1: 4), stretch 19 (18), joints 38 (37), detail levels 25 (29), impostors 5 (12). Clearly worse than in 1.1, all in the most extreme pose: `wisteria_vine` shifts by 9 pixels where LOD1 takes over (1.1: 0.8); its stretch is 8.2% since 1.3.4 (7.6%). `bilberry` (24 pixels at LOD2) and `tank_bromeliad` (joints, 51 pixels) are reported too, but there the check compares two neighbouring shoots or two leaves that cross; for the bilberry that is likely, not proven.
- **How far plants move,** next to 1.1 (all 533, 30 December 2026, 1.3.2): 13 travel less than half as far, five more than twice. In several of the 13 it is 1.1 that was wrong: wall climbers swung with their wall, the clipped hedge as one block, flat bearberry, pothos and pumpkin by half the plant's height. Black alder moves as the birches do; holly, thyme, saxaul, bilberry and crowberry as other shrubs and trees do. The traveller's palm and lavender cotton may be a little stiff. The percentages that follow are of very short edges: the worst found are 1.5 mm for the banana, the cherry and the apple tree (24% there, of a 6 mm edge), 1.7 for lavender and 0.1 for the traveller's palm. In the most extreme pose the leaves of `banana_plant` stretch by 7% and those of `travellers_palm` by 9% (1.1: 4%); `sago_starch_palm` (7%, was 36%), `royal_palm`, `snake_plant`, `tank_bromeliad` and `bird_of_paradise` stretch less than in 1.1.
- **Stout plants in the wind:** titan arum stands still since 1.2.0 (its tip travelled 14 pixels in 1.1), because its foot is too thick to sway by a pixel.
- **Silver birch:** one of the checked seeds keeps a small fault in its bark.
- **Geometry.** The 278 plants that became graphs on 29 December 2026 were checked that day, 36 plants each: 270 are clean (about a hundred of them were checked before the last small changes). The others:
  `forest_floor_debris`: leaves lie on leaves, and the check looks for what holds each one only at its foot; to the eye it is fine. `spore_shrub` (417, in 3 of 36): stalks that end short of what carries them.
  `soybean`: 37 of some thousand hairs on the pods stand clear of them. `singing_reeds`: 96 open edges in very young plants. Some triangles inside out in very young plants: `banana_plant` (23), `tinder_fungus` (61) and `bladder_wrack` (14).
  Not a graph: `live_oak`, a joint that looks natural close up.
- **Shrubs as graphs** (29 December 2026, 36 plants each): 61 of 64 have clean geometry. `monkey_ladder_liana`: 1% of its shoots stand up to 2 cm off the flat stem. `monstera`: 10 triangles inside out in 2 of 36 very young plants. `creosote_bush`: one bad edge in 1 of 36.
  The monstera has cuts but no holes beside the midrib. Detail levels, ten shrubs and two creepers, one plant each: `boxwood_hedge` is up to 1.2 times too bright from LOD2 on, `bilberry` LOD3 covers 0.80 of the full plant, `common_hazel` LOD3 is at 1.11;
  the detail levels of `rangoon_creeper` are up to 1.8 times too bright under a high sun, as before; impostors of `golden_pothos` and `bearberry` are a little off. Wind: `bilberry` shifts by 32 pixels where LOD2 takes over, `crowberry` by 12; some joints of `dog_rose` and `heather` show tens of pixels, as before.
- **Climbers as graphs** (29 December 2026): `rangoon_creeper` has one bad edge in 1 of 36 plants; the other three are clean. Wind, one plant each: ivy passes; shoots of `honeysuckle` stretch by 20%, those of `rangoon_creeper` by 15% in extreme wind, and flowers of `wisteria_vine` come up to 6 pixels loose.
- **Eastern red cedar:** in 14 of 36 plants two thin limbs bend more tightly than they are thick.
- **Trees as graphs** (29 December 2026). All 170 were compared by eye with the old ones; geometry was checked on 15 of them, 36 plants each: 11 are clean. In `english_yew` (2 of 36), `banyan_fig` (4) and `twisted_hollow_tree` (7) the foot of one branch shows by 1 to 5 cm;
  in `red_mangrove` (17) one stilt root bends tighter than it is thick. Wind, six trees, one plant each: some twigs of `italian_cypress` part by 31 pixels and of `norway_spruce` by 10 in the most extreme pose, `red_mangrove` stretches by 15%. Impostors of `norway_spruce` (0.87) and `italian_cypress` (0.72) are dark from high above.
- **Detail levels, seen on a sample of ten** (26 December 2026): `english_ivy` 0.62 to 1.38 of the full plant's brightness when light grazes the wall; `silver_birch` LOD3 1.20 from the side under a high sun, and thin from above
  (coverage 0.84). Impostors: `bracken_fern` 0.83 and `fan_palm` 0.88, each in 2 of 5 views; `agave` 1.17, `common_hazel` 0.84, `common_reed` 0.83. **Meadow grass** LOD2 covers 1.14 of the full plant from one side (limit 1.12).
- **Wind, seen on a sample of 13:** leaflets of the `fan_palm` stretch by 5% (1.3.4) and those of the `coconut_palm` by 6% in the most extreme pose; some fronds of the coconut palm come 8 pixels loose, some of the oil palm 4. The `date_palm` shifts by 3.6 pixels where LOD3 takes over.
  `pampas_grass` shifts by 22 pixels there. `lady_fern` stretches by 7%, `bracken_fern` by 9%, `tree_fern` by 13%. Palms, ferns and grasses were measured on 29 December 2026 as graphs, one plant each; `tree_fern` and `sago_palm` hardly move.
- **Ferns in the wind, on all 24 seeds** (30 December 2026): in the most extreme pose some short edge of `bracken_fern` stretches to 2.6 times over its length (3.1 times in 1.1) and its feet slide by 2 cm in the soil, as in 1.1; a frond of `sword_fern` stretches by 5.6% at its far levels (limit 5%; 59% in 1.1). The figures for one plant each, above, are kinder than that.
- **The wind check itself** compares stems that merely touch or cross, in `rosemary`, `rhododendron`, `grey_willow`, `tank_bromeliad` and `banana_plant`, and reports tens of pixels there. What part of that is real is not known.
- **Pampas grass in Blender:** the far level shows a black disc under the leaves (brightness 0.73).
- **Unity** (28 December 2026, 24 species): LOD1 to LOD3, at the sizes where they take over, are up to 1.5 times too bright in direct sun (`saguaro_cactus` LOD2 1.49, `norway_spruce` LOD3 1.41). Cut-outs get thin: `giant_bamboo` covers 0.85 of the
  plant at LOD0 and 0.60 at LOD2, `silver_birch` 0.73 at LOD1, `meadow_grass` 0.63 at LOD3. The full `norway_spruce` is 1.27 times too bright. Swaying plants write no motion vectors, so temporal
  anti-aliasing may smear them. Wind on Vulkan, OpenGL ES and Direct3D compiles but has not been run.
- **Unreal, wind:** plants with needles stand still beyond about their own height, because they are voxels there and Unreal 5.7 moves those only with bones. Without Nanite Foliage in the project they keep swaying but look thin. The same goes for the willow, olive and Japanese maple, which are leafy trees and would better sway.
- **World tree in Unreal** brings 6792 collision capsules, one or more for each hanging root.
- **Pale undersides from afar:** leaves have a sheet for each side, and engines cannot tell from far away which lies in front. Where the underside is much paler (`olive_tree`, `weeping_willow`) the crown looks a little paler than in Sylva.
- **The 15 plants of 1.5.1** are first versions: looked at with two seeds, young, and in all but spring; exported to glTF, but not opened in an engine, and their wind was not measured.
  `virginia_creeper` has no berries. `bull_kelp` is 8 to 9 m, real ones reach 36. `sea_lettuce` is stiff and hardly lets light through. `male_fern` has nearly the same triangles in all its levels, like the lady fern. Water plants stand without water.

## Looks (1.4)
- **Clumped looks** (`painted_anime`, `low_poly`, `inked_cartoon`) take away what is special about hanging crowns (willow), climbers on a wall (ivy: gaps between the clumps) and tree yuccas (Joshua tree).
- **Detail levels with a look:** on leafy clumps LOD2 and LOD3 show their round cores. The far stand-in is softer than the near levels, and pink blossom comes out greyer in it.
- **Small plants:** the horizon behind them is a hard line in Sylva's own pictures. Exports are not concerned.
- **In a scene:** clouds stay soft and round in `low_poly`. In `inked_cartoon` ferns and flowers near by get more ink than leaf.
- **Speed and wind with a look** were not measured. The look's light was tried in Sylva's own renderer only, not in an engine.

## Stones and other props (1.5)
- **First versions**, each looked at from one side with two seeds. Their sizes are typical, not measured. None was opened in an engine.
- `driftwood`: root stubs look like horns. `limestone_cliff` and `sandstone_arch` have a flat cut side. `river_stones` and `scree`: some stones stand balanced on others.

## Places (found with 1.4.0)
- **Small plants are heavy near by:** `LOD0` of a wood anemone, a porcini or a moss cushion has about 32,000 triangles, and the levels of a lady fern hardly differ.
- **No saplings:** the youngest oak is 10 m tall. **Seasons disagree:** in `summer` the rowan has ripe fruit while foxglove and bramble flower.
- **Debris and logs do not follow a slope.** The loose bark and leaves of `fallen_log` lie on a flat disc.
