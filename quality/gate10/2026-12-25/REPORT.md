# Ten new plants from the guide alone

Program: target/release/sylva. Work order as in docs/guide.md, sections 3 to 5. "Picture round" = one change of the recipe followed by looking at the picture; "geometry round" = one run of `verify --gates 4` on the recipe itself.

Built-in recipes exist for four of the ten plants under other names: `harts_tongue_fern`, `yellow_iris`, `chickpea_plant`, `common_morel`.
I did not open, render or copy any of these four, because that would not have tested the guide. The guide does not say how to notice that a plant is already there (`list-species` does).

## Plants

### 1. okra - from `upland_cotton`
First thought was `common_hollyhock`; dropped before the first picture because cotton already has lobed leaves and capsules.
Picture rounds 3. Geometry rounds 1: PASS, no plant with defects (all columns 0). Exported: yes (gltf, full gltf, usda, 15 textures; 17 MB).
Recognisable: yes. Upright ribbed pods, pale yellow flower with a dark eye, five-lobed toothed leaves.
Still wrong: pods and leaves are placed independently, so pods do not sit in the leaf axils; the rib is drawn only along the middle lobe, not into each lobe; very regular single stem.

### 2. hart_tongue_fern - from `primrose` (as the map says)
Picture rounds 2. Geometry rounds 1: PASS, no plant with defects. Exported: yes (14 MB).
Recognisable: yes. Glossy wavy straps with heart-shaped foot, dark stalks, a few rolled young fronds.
Still wrong: no spore stripes on the underside (the guide says there is no colour for the underside in [forb]); wavy edge is a little angular from close by.

### 3. greater_stitchwort - from `common_flax`
Picture rounds 2. Geometry rounds 1: PASS, no plant with defects. Exported: yes (24 MB).
Recognisable: yes. White flowers with five deeply split petals, narrow paired leaves, weak stems.
Still wrong: `cut` on petals only makes pointed teeth, so each petal had to be drawn as two half petals; all flowers are about the same size.

### 4. timothy_grass - from `pearl_millet`
Picture rounds 1. Geometry rounds 1: PASS, no plant with defects. Exported: yes (57 MB).
Recognisable: yes. Tight cylindrical spikes on thin stems, flat leaves.
Still wrong: heavy (212,000 triangles stored); the sheet hardly shows the spikes, because the plant is small beside the 1.8 m figure and the close-up looks at the foot.

### 5. fishtail_palm - from `areca_palm`
Picture rounds 2. Geometry rounds 1: PASS, no plant with defects (653,616 triangles; took 2 minutes). Exported: yes (108 MB, impostor included).
Recognisable: yes. Clump of ringed stems, leaves divided twice into wedge-shaped torn leaflets, hanging fruit mops.
Still wrong: leaflets are symmetrical (real ones are lopsided); no brown fibre at the leaf feet; heavy.

### 6. yellow_flag_iris - from `bearded_iris`
Picture rounds 2. Geometry rounds 1: PASS, no plant with defects. Exported: yes (23 MB).
Recognisable: yes. Yellow falls with brown marks, small standards, tall sword leaves.
Still wrong: the marks are separate dashes instead of joined veins; buds are too yellow and too smooth.

### 7. lentil - from `garden_pea`
Picture rounds 1 for the look, 1 more to check after the geometry repair.
Geometry rounds 4: FAIL, FAIL, FAIL, PASS.
 1. FAIL, 28 floating, "24 of 36 plants have defects" (`Stem_00: 1 loose, largest 288 triangles`).
 2. Deeper `sink`, more rings, feet deeper in the ground: same FAIL, 28 floating, 24 of 36.
 3. Stems and side shoots from `material = "leaf"` to `"bark"`: FAIL, 205 floating, 24 of 36 (`205 of 581 twigs off the bark, worst by 30.0 mm`).
 4. `bake = true` for flowers and pods on their stalks: PASS, no plant with defects.
 Between 2 and 3 I needed seven test copies of the recipe with one thing changed in each to find the cause; nothing in the guide led to it.
Exported: yes, twice: the first time by mistake while round 3 was failing, then again after the pass (that one counts).
Recognisable: yes. Low bush, leaves of many small leaflets ending in a thread, tiny pale flowers, short flat pods.
Still wrong: the bush looks a bit too dense and vetch-like (lentil is a vetch).

### 8. chickpea - from my own `mine/lentil.toml` (`--from` takes a file, as `new --help` says; the guide does not mention it)
Picture rounds 2. Geometry rounds 2: PASS both times, no plant with defects (the second run after a leaf was added at the stem tips). It inherited the two repairs of the lentil. Exported: yes (32 MB).
Recognisable: yes. Toothed leaflets with one at the end, puffed pods with a beak, single pink-purple flowers.
Still wrong: no sticky hairs; flower is a simple fan, a keel is missing; a few stem ends are still rather straight.

### 9. serbian_spruce - from `norway_spruce`
Picture rounds 1 real one. Before it I drew the unchanged start plant twice by mistake: my own editing script failed, not Sylva.
Geometry rounds 1: PASS, no plant with defects (565,396 triangles; 82 seconds). Exported: yes (134 MB, impostor included).
Recognisable: yes. Very slim spire, short boughs that sag and turn up, two-coloured flat needles, small purple-brown cones.
Still wrong: a little gappy between the rings of boughs near the middle; lowest boughs lie on the ground.
Slow: one sheet took 145 s, and that of the start plant 300 s and 333 s.

### 10. morel - from `porcini`
Picture rounds 3. Geometry rounds 2 (after picture rounds 2 and 3): PASS both times, no plant with defects. Exported: yes (8 MB).
Recognisable: yes. Pale stem, egg-shaped honeycomb cap.
Still wrong: from close by the honeycomb is visibly made of round cups that cut into each other, with lens-shaped slivers between, and not one skin with ridges.

## Limits of this test

- The first seven plant entries were written together after the seventh plant, not one by one, and the last two together at the end.
- I judged the pictures myself, from what I know of the plants. I did not lay them beside photos and did not look up sizes on the web.
- I only checked that the exported files exist and that both glTF files parse as JSON. Nothing was opened in an engine. The `textures` folders were deleted afterwards, so the glTF files in `mine/out` now miss their pictures.
- I looked at other seasons only for okra and lentil, and at other seeds or ages for none; `verify` covers their geometry, not their look.
- I got much further by copying from recipes of related plants than from the guide's text. The guide says to read them, so this is the intended way, but the choice of the right one is what decides.
- `timothy_grass_plant.png` and `okra_plant.png` are extra pictures (`--view plant`). For timothy the sheet alone does not show the spikes well enough to recognise it.

## Problems with the guide

### Wrong
1. **Section 12, "Stump, felled, dead, snowy" and "Ground cover"**: `sylva render silver_birch --state stump` and `sylva render white_clover --patch 2` fail with a usage error. `render` takes no plain name; both need `--species`. (`build` does take one.)
2. **Section 3, map, "Fern with undivided fronds: primrose"**: `list-species` holds `harts_tongue_fern` and `bird_nest_fern`, which are the obvious starts now. The map is older than the list.
3. **Section 3, map, "Palm: `[palm]`"**: only 5 built-in palms use `[palm]`. Eight others (areca, acai, betel, nikau, nipa, royal, sago starch, walking) are `[assembly]`. A palm in a clump, or with leaves divided twice, cannot be made the way the map says; `areca_palm` was the right start and is not in the map.

### Missing, cost me the most
4. **Section 4, "floating" in assemblies.** The lentil failed three times and the table led me the wrong way (it says short stalks, `hang`, spines that do not reach in; I deepened `sink`, nothing changed). What was needed:
   - Side stems that are models of their own (`variants = 0`), grow on such stems and bear leaves must have `material = "bark"`. With `"leaf"` nearly every stem counts as loose (28 pieces, 24 of 36 plants) although nothing is loose to the eye. The built-in `cucumber_vine` fails in the same way (18 floating, 23 of 36), so this may be a fault of the check and not of the recipe.
   - A part that grows on a shared, placed part (a pod on its stalk) needs `bake = true`. Otherwise its distance is measured to the bark, and the length of the stalk counts as a gap (`205 of 581 twigs off the bark, worst by 30.0 mm`).
   - `material = "bark"` stems do not turn yellow in autumn, so the repair has a price. That is not said either.
5. **A list of starts by build, not only by look.** 533 plants, and `list-species` gives family and name only. I had to search the recipe files to learn which use `[assembly]`, `[forb]` or `[palm]`. Wanted in the map: bushy herb with feathered leaves and pods (`garden_pea`), leaves divided twice (`heavenly_bamboo`, `maidenhair_fern`), tall herb with lobed leaves (`upland_cotton`), dense spike (`pearl_millet`), real mushrooms (`porcini`, `parasol_mushroom`; the map names only fantasy ones), palm in a clump (`areca_palm`). A column "builder" in `list-species` would do most of it.
6. **"Your plant may already be there."** Nothing tells a new user to search `list-species` first, by English and Latin name. Four of my ten existed under another name.
7. **Which names `[individuals]` may hold.** Lists exist only as scattered hints in fields.md. `cone_length` and `cone_width` are the only way to size a spruce's cones, and no table shows them for conifers. A table per builder is needed.
8. **`accent_color`** has an empty description in fields.md and is not in the guide. On a conifer it seems to be the colour of the cones (I learned it from a comment in `black_spruce`); on a `[forb]` I could not see that it does anything.
9. **How to look at a small part of a plant.** The sheet puts plants from about 0.9 m beside a figure 1.8 m tall and picks its close-up itself: for timothy it chose the foot, and the spikes were never shown. `--view plant --size 1400` was what I needed; it should be recommended for judging. `leaf_0.5m` of the palm stood inside a leaf. There is no way to aim the camera at a flower.

### Missing or unclear, smaller
10. Section 4: the `verify` output ends with a scorecard of 21 gates, "NOT RUN" and "1 of 11 gates due now pass", which reads like a failure. The guide should say: look at the line `4 Geometry PASS`. The column `kinks` is not in the table. What the 36 plants are (seeds, ages, seasons) is not said.
11. The guide names views `bark_0.5m` and `fork_3m`; herbs do not have them. The error message does list the right ones.
12. Time: nothing on how long things take. Herbs draw in 2 to 6 s, a spruce in 2.5 to 5.5 minutes per sheet, `verify` of the palm in 2 minutes (machine with 4 cores under load).
13. Where files go: `watch` writes beside the recipe, `render` to `renders/out`, `build` to `out/<id>`. Only the last and the first example are mentioned; `new` into a subfolder needs `--out`, which is in the help and not in the guide.
14. `new --from` accepts a recipe file of one's own (help only). The copy keeps the description of the old plant in its comments, so my chickpea starts with a text about garden peas.
15. Opposite signs: in `[forb]` a positive `bend` turns a leaf or petal down, in `[assembly]` a positive `curl` turns it up. Worth a line under "Typical mistakes".
16. `cut` on `[forb]` petals makes pointed teeth only. A round, deep notch (stitchwort, chickweed, campion) needs two half petals side by side, by `at`. A tip for this would help.
17. `bake = true` seems to have no effect when the bearer has `variants = 0`: the morel's 115 pits were still placed one by one (351 parts). Not said.
18. `fit` (cells that share out a surface) works "on the ground" by its description. The same on a part's surface would have made a proper morel; the guide does not say that a joined honeycomb is impossible.
19. Fruit of a `[forb]` keeps its summer colour in the `dead` stage: the okra still has fresh green pods in winter. The guide should say that a second bloom for dry fruit is needed, or how to do it.
20. The map's last column names Rust files (`form_forb.rs`). A user of the program cannot use them; links to the sections of fields.md would help. In fields.md many fields only say "After `x`" (`late`, `grid`, `rings`, `sides`), which explains nothing, and one default is "see the source".
21. The number of parts differs between `watch` ("18 parts placed") and the sheet ("PARTS:6"): one counts places, the other models. Not explained.
22. `watch` does not warn about a name in `[individuals]` that does nothing (the guide is right that `render` and `verify` do). As `watch` is the main tool, the mistake goes unseen until the check.
23. `sylva list-species | head` ends in a panic message (broken pipe). Harmless, but it looks like a crash.

### What worked well
- `new`, `watch --once` and `build` did what the guide says, at the first try, every time.
- The error for a misspelt field, and the one for a leaf name that does not exist, matched the guide and led straight to the fix.
- The `[forb]` part and the paragraph on leaf outlines were enough to draw lobed, heart-shaped and strap leaves without trial and error.
- The advice on `[individuals]`, on linear colours and on `H=` saved me from the mistakes it describes.
