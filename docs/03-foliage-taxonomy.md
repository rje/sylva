# Families

Which builder makes which plants. `family` in a recipe is a label for people; `solver`, and for most plants `variant`, choose the code.

| `solver` | Makes | Built-in examples |
|---|---|---|
| `decurrent` | Trees whose trunk dissolves into a crown | oak, birch, willow, olive, maple |
| `excurrent` | Trees with one leader | spruce, pine, cypress |
| `palm` | Palms, with feather or fan leaves | coconut, date, fan palm |
| `fern` | Ferns, with or without a trunk | sword fern, bracken, tree fern |
| `shrub` | Shrubs and clipped hedges | boxwood, rhododendron, sagebrush |
| `vine` | Climbers on a wall | ivy, wisteria |
| `grass` | Grasses, tussocks and canes | meadow grass, pampas, bamboo |
| `herbaceous` | Flowers and crops | sunflower, lavender, wheat |
| `succulent` | Cacti and rosettes | saguaro, agave, echeveria |
| `fungi` | Mushrooms and moss cushions | fly agaric, chanterelle, moss |
| `deadwood` | Logs, snags, litter | fallen log, snag, forest floor |

`palubicki_self_org`, `conifer_whorled` and `weber_penn` are older tree builders that no built-in recipe used on 24 December 2026. `weber_penn` is not the published method of that name:
it runs `palubicki_self_org` with fewer steps.

The recipe closest to your plant shows which tables and fields its builder reads. `[individuals]` names further sizes that only one builder knows, such as `acorn_length`.

## What limits it

- A form that no builder makes needs Rust.
- Climbers grow on a wall that Sylva makes itself, not on your geometry.
- Fungi and moss stand alone. They are not put onto logs or trunks.
- Deadwood is older code and simpler than the rest.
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
