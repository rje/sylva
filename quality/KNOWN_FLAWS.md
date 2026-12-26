# Known flaws

What is wrong, shipped anyway, and why that is all right for now. One line each. A flaw leaves this list when it is fixed.

## Main plants
- **English oak, wind:** in the most extreme pose a leaf card at LOD1 comes 41 mm off its limb, about one pixel where LOD1 takes over, and the change from one level to the next moves some leaves by 2.1 pixels (limit 1). The simplified bark has fewer rings than the leaves follow. Skipped test: `wind_faults_planted_in_real_plants_are_caught`.
- **Norway spruce, light:** lit from behind, the light stored in its needles is up to 31% off (limit 25%). Skipped test: `stored_light_matches_rays_where_a_camera_looks`.
- **Norway spruce, detail levels:** the boughs of LOD1 and LOD2 are ragged and lose their drooping layers.
- **Saguaro, detail levels:** the far levels look speckled.
- **Impostors:** up to 32% too bright seen from above.

## Other plants
- **Limbs with a visible foot on the far side of the trunk:** `world_tree` (1.8 m), `twisted_hollow_tree` (47 cm), `red_mangrove` (44 cm), `sweet_chestnut` (12 cm), `jacaranda` (7 cm).
- **Baobab:** the top of the trunk ends in a flat cut. **Kapok:** has no plank roots.
- **Lavender** stands still in the wind.
- **Silver birch:** one of the checked seeds keeps a small fault in its bark.
- **Geometry, 14 of 533 species** (one plant of each, 26 December 2026). Loose parts: `forest_floor_debris`, `crystal_tree`, `cashew_tree`, `hardy_fuchsia` (its flowers), `ember_tree`, `honey_fungus`, `alien_carpet`,
  `velvet_shank`, `golden_barrel_cactus`. Limbs with a visible foot: `red_mangrove`, `twisted_hollow_tree`, `world_tree`, `live_oak`. Edges shared by three faces: `mountain_avens`.
- **`scots_pine`, `italian_cypress`:** in some seeds the foot of one thin twig ends 10 to 17 mm behind its branch. It does not show in a close picture.
