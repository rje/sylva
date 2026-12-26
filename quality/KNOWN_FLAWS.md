# Known flaws

What is wrong, shipped anyway, and why that is all right for now. One line each. A flaw leaves this list when it is fixed.

## Main plants
- **English oak, wind:** in the most extreme pose a leaf card at LOD1 comes 41 mm off its limb, about one pixel where LOD1 takes over, and the change from one level to the next moves some leaves by 2.1 pixels (limit 1). The simplified bark has fewer rings than the leaves follow. Skipped test: `wind_faults_planted_in_real_plants_are_caught`.
- **Norway spruce, light:** lit from behind, the light stored in its needles is up to 31% off (limit 25%). Skipped test: `stored_light_matches_rays_where_a_camera_looks`.
- **Norway spruce, detail levels:** the boughs of LOD1 and LOD2 are ragged and lose their drooping layers.
- **Saguaro, detail levels:** the far levels look speckled.
- **Impostors:** up to 32% too bright seen from above.

## Other plants
- **Limbs with a visible foot on the far side of the trunk:** `world_tree` (1.5 m, 15 of 36 plants), `twisted_hollow_tree` (15 mm, 1 of 36), `live_oak` (6 cm, 2 of 36), `jacaranda` (7 cm, 1 of 36), `olive_tree` (3 cm, 1 of 36).
- **Baobab:** the top of the trunk ends in a flat cut. **Kapok:** has no plank roots.
- **Silk floss tree** stands still in the wind.
- **Tufts in the wind:** feet of `lavender` stalks part from the wood by 1 mm; cards of `lemongrass`, `turmeric` and `barley` at far levels come loose from their neighbours in the most extreme pose. Not judged by eye.
- **Silver birch:** one of the checked seeds keeps a small fault in its bark.
- **Geometry, 14 of 533 species** (one plant of each, 26 December 2026). Loose parts: `forest_floor_debris`, `crystal_tree`, `cashew_tree`, `hardy_fuchsia` (its flowers), `ember_tree`, `honey_fungus`, `alien_carpet`,
  `velvet_shank`, `golden_barrel_cactus`. Limbs with a visible foot: `twisted_hollow_tree`, `world_tree`, `live_oak`. Edges shared by three faces: `mountain_avens`.
- **`scots_pine`, `italian_cypress`:** in some seeds the foot of one thin twig ends 10 to 17 mm behind its branch. It does not show in a close picture.
- **Detail levels, seen on a sample of ten** (26 December 2026): `english_ivy` 0.62 to 1.38 of the full plant's brightness when light grazes the wall; `giant_bamboo` LOD3 0.78; `silver_birch` LOD3 thin from above
  (coverage 0.84). Impostors: `agave` 1.17, `common_hazel` 0.84, `common_reed` 0.83. **Meadow grass** LOD2 covers 1.14 of the full plant from one side (limit 1.12).
- **Wind, seen on a sample of 13:** leaflets of the `fan_palm` stretch by 23% and those of the `coconut_palm` by 6.5% in the most extreme pose; some fronds of the coconut palm come 8 pixels loose. **Norway spruce:** 1.5 pixels at a change of level.
- **The wind check itself** compares stems that merely touch or cross, in `rosemary`, `rhododendron`, `grey_willow` and `banana_plant`, and reports tens of pixels there. What part of that is real is not known.
