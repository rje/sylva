# Species definitions

What a plant must look like, measured, before anyone writes a recipe for it. Same photo and trait format as `quality/references`; a file moves there when
its recipe is started. Photos are linked, never committed. Check a file with `python3 tools/species/check.py <id> ...`.

```toml
species = "Fagus sylvatica"       # fantasy plants: "invented"
genus = "Fagus"
name = "European beech"
biome = "temperate"               # temperate, boreal, dry, tropical, wetland, garden, fantasy
layer = "canopy"                  # canopy, shrub, ground
tree = true                       # woody and over 5 m tall when grown, or a palm
habitat = "Closed forest on well-drained soil, often in pure stands."
spacing_m = [6.0, 12.0]           # usual distance between grown plants

[look]
habit = "..."                     # whole outline, open-grown and in a stand, and how age changes it (not just its size)
branching = "..."                 # angles, order, how limbs taper, what the young shoots do
bark = "..."                      # sapling, grown, old; "none" where there is none
leaves = "..."                    # outline, edge, veins, thickness, upper and lower side, how they sit on the shoot
flowers_fruit = "..."
seasons = "..."                   # by month, northern hemisphere, or "evergreen" and what still changes
recognise = ["...", "..."]        # 3 to 5 things without which people would name another plant
confused_with = "..."             # the likeliest wrong answer and what tells them apart

[build]
closest = "english_oak"           # the existing recipe that comes nearest, or "none"
parts = ["trunk", "leaf"]         # trunk, stem, leaf, leaflet, needle, frond, flower, fruit, cone, spine, cap, plume, root, tendril, pad, thallus
hard = "..."                      # what Sylva is likely to get wrong or cannot do yet

[[photo]]                         # at least 5; a "whole" and a "leaf" among them, "bark" for trees, plus others that suit
shows = "whole"                   # whole, bark, leaf, branching, season, detail
page = "https://..."
file = "https://..."
license = "CC BY-SA 4.0"
author = "..."
sha256 = "..."
width = 1280
height = 1920
note = "What this photo shows that matters, from looking at it."

[[trait]]                         # at least 5; "height" and the main leaf or flower size among them. SI units.
name = "height"
unit = "m"                        # m, deg, count, per_m, ratio
min = 25.0
max = 40.0
source = "https://..."
quote = "The words on that page the numbers come from. Say so if you converted units or picked between sources."

[[surface]]                       # optional: public domain (CC0) scans or photos good enough to make the leaf or bark surface from
part = "leaf"
page = "https://..."
license = "CC0 1.0"
note = "..."
```

Fantasy plants have no published sizes: `source = "brief"` and `quote` gives the reason for the range. They have no photos; `[[photo]]` may show real plants or
materials the design borrows from. Under `[look]` they add `logic` (how it lives, and why it has that shape), `glow` (which parts, colour, strength, pattern), `wind` and `scale`
(next to a person 1.8 m tall).
