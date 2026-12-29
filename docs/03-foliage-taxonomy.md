# Families

Which builder makes which plants. `family` in a recipe is a label for people. For trees `solver` chooses the code. For all others a table does, whatever the solver: first `[nodes]`, then
`[forb]`, then `[herb]`; without them `solver` and, for some, `variant`. [The guide](guide.md#which-plant-to-start-from) says what to start from and which fields matter.

| `solver` or table | Makes | Built-in examples |
|---|---|---|
| `[forb]` | Soft plants from named leaves, stems and flowers: herbs, reeds, cereals | oxeye daisy, foxglove, common reed |
| `[nodes]` | A graph of general operations: 119 plants, among them cacti, succulents, palms in clumps, climbers, water plants, deadwood, fungi, fantasy | saguaro, prickly pear, joshua tree, fallen log, fly agaric, giant glowcap |
| `decurrent` | Trees whose trunk dissolves into a crown | oak, birch, willow, olive, maple |
| `excurrent` | Trees with one leader | spruce, pine, cypress |
| `palm` | Palms, with feather or fan leaves | coconut, date, fan palm |
| `fern` | Ferns, with or without a trunk | bracken, tree fern |
| `shrub` | Mounds, canes, creeping stems, low carpets, clipped hedges | common hazel, dog rose, golden pothos, bilberry, boxwood |
| `vine` | Climbers on a wall | ivy, wisteria |
| `grass` | Meadow grass, tussocks and canes | meadow grass, pampas, bamboo |
| `[herb]` | An older builder for three crops | sunflower, lavender, wheat |
| `succulent` | Rosettes | agave, echeveria |
| `fungi` | Mushrooms and moss cushions | chanterelle, moss |

`palubicki_self_org` and `conifer_whorled` are older tree builders that no built-in recipe used on 24 December 2026.

The recipe closest to your plant shows which tables and fields its builder reads. `[individuals]` names further sizes that only one builder knows, such as `acorn_length`.

## What limits it

- A way of growing that no builder knows needs Rust.
- Climbers grow on a wall that Sylva makes itself, not on your geometry.
- Fungi and moss cannot be put onto another plant's trunk; they can be parts of the same graph.
- Age changes the structure of trees; for other plants it is mostly size.

## Styles

`style` in the recipe, or `--style`, changes the finished plant. These are simple changes, not art styles worked out for each plant, and nobody has judged how they look:

| Style | Change |
|---|---|
| `nanite_realistic` | None, the default |
| `realtime_cards` | Leaves 12% larger |
| `stylized_painterly` | Leaves lighter, with normals turned upward |
| `toon` | Colours in steps |
| `low_poly` | Flat shading. The triangle count stays the same |
| `voxel` | Points moved to a grid |
