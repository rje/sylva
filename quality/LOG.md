# Work log

Newest last. Each entry: what changed, numbers before and after, what got worse.

## M1

**Lints and Python bindings.** Clippy warnings 100 → 0. `sylva-py` had not compiled for some time (workspace
error, PyO3 too old for Python 3.15, a missing export option); it now builds and has 4 tests. Exports of all
34 species, 938 files, are byte-identical before and after. Tests 21 → 27. Nothing got worse.

**`sylva verify`, gates 1–4.** First baseline of gate 4: 8 of 34 species clean. Every tree has twigs that miss
the bark, broadleaf trees have a few inverted triangles, and several families have open or loose parts. None of
this was reported before. The preview renderer did not show it either.

**Tree bark is now sound.** Trees with clean geometry: 0 → 8 of 8. All species: 8 → 16 of 34 under a stricter check.
- Forks on pine and spruce were sculpted on a grid with 12 cm cells, coarser than the boughs, so whole bough bases
  vanished and four pine boughs hung in the air. The grid now has a real resolution (3 cm there) and skips empty space.
- Twigs and child branches are placed on the curve the bark follows, not on the straight growth line.
- A hidden point inside the parent bent the start of every bough back on itself. It is now a straight lead-in.
- Hundreds of triangles per tree at branch bases were inside out. Pinched cells and folded creases are resolved.
- Geometry time, old and new builds run in turn: oak 47–51 → 32–44 ms, pine 15–16 → 19–21 ms, spruce 17–18 → 26–30 ms.
  Worse: pine and spruce take longer, and hero triangles rose (oak 436k → 468k, pine 199k → 230k, spruce 376k → 418k).

**Four exemplars rebuilt; light and distance views corrected.** Sword fern, meadow fescue, saguaro and fly agaric are
now modelled from their reference photos in modules of their own, on shared parts. Flower and fruit colours come from
exported textures; the preview used to paint them itself.
- The preview's shadow map never covered less than 5.5 m, with a bias of 4 to 12 cm, so small plants had almost no
  shadows on themselves and trees leaked light. It now fits the plant.
- Impostors looked up shadows in the nearest baked view, which put dark blotches on the wrong leaves. They now store
  how much sun reaches each texel for any sun direction (`impostor_sun.png`): 3 texture reads per pixel instead of 16.
- Card and impostor normals keep the plain average of the leaves under a texel, and light is computed from its length.
- Bad views out of 85, before -> after. Impostors: spruce 71 -> 28, fern 41 -> 10, oak 47 -> 51.
  Spruce LOD0 28 -> 7. Still failing: every impostor and most card levels.
- Species with clean geometry: 16 -> 18 of 34 (all six exemplars clean).
- Worse: fern 158k triangles, saguaro 8,258 placed parts and 5.2 ms against a 2 ms budget; echeveria looks pale now
  that the preview no longer recolours it.

**Oak and spruce regrown; one bark wrap for every woody plant.** Both trees have new growth models (`decurrent`,
`excurrent`), twigs modelled from photos, and proportions taken from open-grown trees.
- Every trunk, limb and root now has a single wrap, computed from its centre line and shared by sculpted forks, tubes and
  detail levels. Roots are unrolled from their crest. This removes the swirls and streaks where roots and forks leave the
  trunk. Relief scales with the thickness of the limb.
- Oak bark: furrows, cross cracks and flakes, in place of streaks. Spruce bark: lapping scales, weathered grey over
  red-brown. `bark_swatch` renders one square metre for comparison with a photo.
- The preview no longer lays a second, top-down bark projection over upward faces. No engine would, and it hid stretched
  coordinates. Its shadow map covers the whole plant at 4096 px, so there is no straight shadow edge on the ground.
- Pruning also cuts the trunk of a spreading tree, which used to stay as a bare pole.
- Tried and dropped: a green sleeve round each spruce shoot to save needles. It looked like plastic pipe at 0.5 m and
  saved 12% of the triangles, because the number of shoots is the cost.
- Geometry: the same 18 of 34 species clean, both new trees included. Time on a quiet machine: oak 28 ms, spruce 17 ms.
- Worse: drawn triangles, oak 46M and spruce 130M (goal for spruce: 12M). Gate 6 has not been rerun on the new trees.

**Costs split by engine type; coarse levels built from whole boughs.** One triangle count was standing in for two
different things. Nanite and traditional costs are now measured and reported apart (`docs/08-performance.md`).
- Spruce: needles share a foot in pairs, one triangle each, and there are fewer side shoots per twig. All parts in full
  129.9M -> 65.7M. Share of the crown's outline that is filled: 0.875 -> 0.863.
- Coarse levels use cards of whole boughs instead of a few inflated twigs. Spruce triangles, LOD0 to LOD3:
  67K, 25K, 10K, 4K (budgets) -> 25K, 13K, 7K, 2K.
- Levels and impostors are matched to the real plant's coverage. Bare twigs are matched too; they were skipped before.
- Gate 6, bad views of 85, LOD0 to LOD3 then impostor, before -> after:
  spruce 8 85 85 85 81 -> 12 19 52 56 32; oak 15 22 17 27 76 -> 9 19 34 36 68; grass 31 26 9 30 52 -> 30 25 10 29 12;
  fern 0 0 9 13 10 -> 0 0 8 14 68; saguaro 25 25 42 77 44 -> 24 21 39 74 64; fly agaric 0 0 3 34 31 -> 0 0 4 34 47.
  The spruce was measured just before a last change to single-twig card light, which its bough cards do not use.
- Worse: oak LOD2 and LOD3 (too dark against the light, too bright in winter), and the fern, saguaro and fly agaric
  impostors. LOD2 and LOD3 of the spruce look too yellow.
- The bake takes about 13 CPU-seconds for a spruce; the goal is 1 s elapsed on an idle machine.
- Found by the split: 864K of the spruce's 897K stored triangles are trunk and boughs.
- Tried and dropped: three crossed cards per group. Up to twice the layers and 20 to 30% too dark against the light.

**Guidance reviewed.** Every document was checked for limits with no source behind them. Deleted: the phased roadmap, the
scoring protocol with four critics, its 1,030-line log, the run command and the proposals file. Speed, triangle, part and
bone targets are gone from the README, docs, bench and studio; those figures are reported instead. Kept: everything about
how plants look, correct geometry, repeatability, the research papers, and the safety rules.

**Impostors: every view now aims for its own area.** The alpha solver measured the plant from one direction per height
and used that for the whole ring. A low fern covers far more from 25 degrees up than from 5, and a saguaro changes as one
walks around it. Coverage in five probe views, before -> after: fern 1.25 1.31 1.25 1.32 1.06 -> 0.94 0.98 0.94 0.99 1.01;
saguaro 0.80 0.80 0.80 0.91 0.81 -> 1.01 1.01 1.01 1.02 0.97; fly agaric 1.06 1.13 1.06 1.09 1.00 -> 0.91 0.96 0.91 0.91 0.99.

**The preview was wrong from far away, and the LODs were matched to the wrong light.** Gate 6 compares pictures, so its
reference has to be right. Bake and renderer were compared look by look in scene light until they agreed.
- Preview, three faults: distant plants were drawn with their normal maps off; the depth buffer could not tell the near
  side of a distant twig from its far side, so lit backs showed through; samples were tone-mapped before averaging.
- Baker: now uses the renderer's whole light model, low suns as well as high ones, sky light inside the crown and the
  surface's own normal for shadows. It usually agrees with the renderer within 3%, and within 8% in the worst of 14 looks at four plants.
- Every level and the impostor are matched to the plant itself. Three things are solved: a tint per level, how much light
  the cards let through, and how flat their normals are.
- Cactus bodies are simplified by edge collapse instead of welding, and normals are refitted to the simpler surface.
  Spines are sized by how many are visible, not by the outline alone.
- Gate 6, bad views of 85, LOD0 to LOD3 then impostor, before -> after:
  oak 9 19 34 36 68 -> 1 1 7 26 2; spruce 12 19 52 56 32 -> 6 27 37 44 9; saguaro 24 21 39 74 64 -> 13 26 46 39 31;
  fern 0 0 8 14 68 -> 0 0 0 0 0 (passes); grass 30 25 10 29 12 -> 11 14 1 0 10; fly agaric 0 0 4 34 47 -> 0 0 0 24 33.
  Part of this is the corrected reference; CHECK_CHANGES.md has the same plants under both renderers.
- Worse: spruce LOD1 and saguaro LOD1 and LOD2. Winter oak LOD3 covers too little from above (0.70).
- Tried and dropped: normals bent away from the crown's centre (spruce from above 0.87 -> 0.76), and keeping the upper
  side of leaves in card textures (spruce LOD3 from the front 0.87 -> 0.73).

**Far levels get baked skins; impostors shade themselves; tints work per colour channel.**
- The two far levels of solid plants (fly agaric, saguaro) no longer keep a few enlarged warts or spines. Each patch of a
  simple surface gets a picture of what really sits in a thin layer around it: colour, normals and occlusion. A test checks
  that patches cover the surface and never share texels.
- Impostors of plants without a crown mix the smooth sun map with a test of their depth map towards the sun; the baker
  picks the share (`depth_shadow`). Leafy crowns keep the smooth map: there the depth test was worse. The sun map now
  stores -2..2.
- Tints for levels and impostors are solved for red, green and blue, not brightness alone. The body of a plant without
  branches is tinted too.
- The simplifier weighs surfaces by how much they show, and pieces seen only from below no longer grow.
- Bad views out of 85 (LOD0, 1, 2, 3, impostor), last push -> now:
  fly agaric 0 0 0 24 33 -> 0 0 0 0 10; saguaro 13 26 46 39 31 -> 0 7 16 21 28; spruce 6 27 37 44 9 -> 7 27 40 45 5;
  oak 1 1 7 26 2 -> 1 1 7 26 8; meadow grass 11 14 1 0 10 -> 11 14 1 0 10; sword fern passes as before.
- Worse: the oak impostor (2 -> 8) and spruce LOD0, 2 and 3 (by 1 to 3 views). Saguaro LOD2 and 3 cover slightly less from above
  (.86 at worst) without their spines.
- Wrong guess: the saguaro is not too dark from above because spines are thinned out. With every spine in the skin it still
  is (.77 to .81 at worst). Open.
- Not checked: the other 28 species under gate 6, and how the skins look in Unreal, Unity or Blender.
- CI: gate 6 (sword fern) left the list of gates known to fail, because it passes.

**Every seed is its own plant, measured against botany (gate 5).**
- New check: 100 seeds per exemplar, 9 to 12 published traits each, measured on the finished mesh and never read from the
  recipe. First run: 0 of 6 species inside their ranges. Now 6 of 6 (100, 98, 98, 96, 100 and 99 seeds of 100 inside every range, at least 95 needed).
- The cause was structural: seeds changed height, spread and trunk, never leaves, needles, cones, spines, nodes, florets or gills. Recipes
  now have an `[individuals]` table of ranges and each seed draws its own values. Small leaves come in larger numbers,
  and taller conifers have more rings of boughs.
- Wrong before: spruce crowns too wide (14.6 m, published 7.6 to 12.2), up to 6 saguaro arms and arms starting up to 3 m, grass
  spikelets too short (10.8 mm, published 12 to 15.5), oak acorn stalks reported too long (that one was the check's
  mistake). Grass had no ligules or auricles; it does now.
- Gate 4 looks at 24 individuals of each exemplar instead of one. That showed faults the single seed hid, all fixed where the shape
  is made: oak limbs that doubled back or turned sharper than they are thick, gills hanging free under curled
  mushroom caps, veil scales above the stem's top, cactus arms folded over on themselves in the bend.
- **Regression, shipped in 40c82f3 and reported as passing:** ferns and grasses lost everything but their rootstock at LOD2 and
  LOD3. The rule for "a plant that is all body" also matched plants with a stub and no branches. The fern had been measured
  before that rule went in. CI caught it. Fixed, with a test; all six exemplars are now checked after every change.
- Gate 6, bad views of 85 before the last spruce and oak changes (LOD0, 1, 2, 3, impostor): fern 0 0 0 0 0; fly agaric 0 0 0 0 1; saguaro 0 5 15 19 24;
  oak 1 4 9 21 6; spruce 8 28 30 41 9; grass 18 17 0 4 9. Worse than last time: oak LOD1 and LOD2, spruce LOD0, LOD1 and impostor, grass LOD0,
  LOD1 and LOD3. Different plants: sizes changed.
- The scorecard now says MISSING for a check that is due and does not exist, and NOT DUE for later milestones.
- Repeatability: 34 of 34 species identical over three processes on 40c82f3; the six exemplars again on this commit.

## Blind review tool, young trees, broader spruce

- New: `sylva review <dir>` draws a batch of pictures from the commit's hash, and `--score` reads the answers. Six questions: name the
  plant, eight seeds, defects, close-ups beside photos, artist's model or ours, new or old version. Prompts are in `quality/prompts`.
- Trying it out showed three things at once. The spruce had become a thin dark column; it now has shorter outliers, a wider body and
  brighter needles, still inside the published width. A small tree was a shrunken old one with shrunken needles; young spruces and oaks
  now have fewer, shorter shoots with full-size leaves, a bare stem (oak) and rising boughs (spruce). And the fixed views' sun did not
  follow the camera, so many views meant to be lit from the front were lit from behind.
- Six exemplars: gates 1, 4 and 5 pass (spruce 96 or more of 100 seeds). Gate 6 at a glance fails, 15 of 30 rows, as before.
- Known and not fixed: `add_exposed_roots` picks broadleaf roots by a list of species names, which gate 12 forbids.

**First blind reviews, on commit eeadaf0.** Three reviewers a question, who saw only the pictures and the stored prompt.
Answers, order, hashes and small pictures are in `quality/reviews/eeadaf0`; every planted fault and control was caught.
- Pass: variety 6 of 6 species, names 18 of 18.
- Fail, yardstick: the artist's model was picked 120 times of 120 (limit 60 %). Reasons given: even, repeated shapes and
  one flat green against lopsided plants with blotched, curled leaves; the young oak is a solid ball of leaves; the
  spruce trunk has a visible step below the leader. Two reasons are not about our plants: the scanned tree brings a
  disc of real ground with it, and its textures are photographs.
- Fail, defects: torn seam where the oak's roots cross its trunk (confirmed on second look). The "hollow" stem end of the
  fly agaric was rejected on second look; it is closed.
- Fail, close-ups: 27 faults named by a majority over 18 close-ups. Most: oak roots, leaf outline, twig kinks, bark grain;
  spruce needles; saguaro ribs, skin and areoles; fern leaflets; fly agaric warts.
- New against the first version (febed74): all three prefer the new plant in 12 of 12 real pairs, controls 2 of 2.

## Shapes the reviewers faulted, and first plants in Unreal (23 December 2026)

- Reworked on the six exemplars, from the first blind review: oak lobes are round, twigs curve and carry buds, roots are
  steep buttresses in one skin with the trunk; spruce needles are full four-sided shapes all round the shoot; young trees
  are lopsided with gaps; saguaro has narrow ribs, woolly areoles and stout central spines; fern leaflets have teeth,
  veins and irregular spore dots; fly agaric warts are flat flakes; grass blades are ribbed.
- Oak bark up close was leathery. It now has upright fibres and hairline cracks.
- Bark smeared into streaks on the outside of every bend, because the texture was measured square to each straight piece
  of the branch. It is now measured in slanted cuts through the bend. Test: `texture_advances_evenly_round_the_outside_of_a_bend`,
  0.00 texture per metre before.
- Rings of bark that crossed inside a sharp bend are eased apart on every branch.
- **Unreal 5.7.4 runs here without a window, and showed three faults that `usdchecker` passes:** copies of twigs lost their
  rotation (`orientations` was written as `quatf[]`, the schema says `quath[]`), every part was drawn once more at the
  origin (parts lay outside the instancer), and the rough stand-in covered the plant. All fixed; the stand-in is gone.
  Test: `copies_of_parts_are_written_as_the_point_instancer_schema_says`. Export format is now `schema_version` 2.0.
- New: `engines/unreal/sylva_import.py`, which places a plant in Unreal with bark, leaf and accent materials and Nanite.
  Point colours need their reference to be used, so the manifest has a new `tint_reference`.
- Gates: 1 pass (208 of 208), 2 pass (40 tests), 4 pass on the six (18 of 34 in all, as before), 5 pass (95 to 100 of
  100 seeds). Gate 6 at a glance fails, 14 of 30 rows. Failing views of 30 (LOD0, 1, 2, 3, impostor): oak 0 0 0 4 1;
  spruce 2 4 0 4 2; saguaro 4 7 18 20 13; fern 0 0 0 0 0; grass 11 13 1 4 7; fly agaric 0 0 0 0 0.
- Worse: triangles if every part were drawn in full, oak 45.8M to 75.5M, spruce 65.7M to 77.1M (151M before trimming).
  Saguaro LODs seen from above.
- Hosted CI is gone at the owner's request. Tests and gates run on this machine before each push.

**Young broadleaves.** Their leaves were scaled so that a small crown had about three times the leaves per area of a grown
one: a solid ball. Now the number goes with the crown's area, and young stems are slender. Grown trees are unchanged (oak gates
4 and 5 as before). `sylva views --age` draws any age.

**Second blind review (d92f21b), and a second method: surfaces from scans.** 15 fresh reviewers and one second look; every
planted fault was caught. Gates 5 and 7 pass (18 of 18 names). Gate 8 fails: the artist's model was picked 120 of 120 times.
Gate 9 fails on one real slit in the saguaro's skin. Gate 20 fails with 29 majority faults. The words that came back most were
"plastic", "flat colour", "smeared" for ours, and "photographic" for the other. Drawing surfaces with noise has now failed twice,
so bark and leaves come from public-domain scans instead; growth and shape stay ours.
- Oak: bark from a scanned trunk, and six real leaves from a herbarium sheet with their veins, lobes and ears at the base. Traced
  meshes use about 63 triangles a leaf where the drawn ones used about 100, so the tree draws 56M triangles instead of 75M.
  Gate 4 clean, gate 5 99 of 100, lobes a side 4.5 to 6.25 (published 3 to 7).
- `tools/surfaces/prepare.py` makes the surfaces, `quality/SOURCES.md` lists the sources.
- Unreal: Nanite drops anything thinner than a pixel by default, which left the spruce bare. The importer now turns on voxels
  where the project allows "Nanite Foliage", and otherwise widens the triangles that remain. All six exemplars are drawn by 5.7.
- Worse: the program grows by 9 MB of pictures. Every oak has the same six leaf shapes, turned over, resized and bent.

**Four more exemplars from scans: fern, spruce, saguaro, fly agaric.** Public-domain sources only, listed in `quality/SOURCES.md`.
- Fern: ten real leaflets with their ears and teeth, darker greens, uneven fronds, spores on the scanned underside. Gate 4
  clean, gate 5 98 of 100, gate 6 at a glance no failing views.
- Spruce: scanned bark; needles of even width with a blunt pale tip, 1500 to the metre (counted on the reference photo, was
  585); uneven rings; the crown ends in a point. Gate 4 clean, gate 5 100 of 100.
- Saguaro: ribs now fork at the crest, as on real plants; before, new ribs wedged up out of the valleys, which made the slit
  that failed gate 9. Each rib is its own strip, so the skin is no longer stretched. Skin, cork, spots and spine cushions come
  from photos. Gate 4 clean, gate 5 98 of 100.
- Fly agaric: skin, stem and warts from photos; warts are angular scraps; the underside no longer shows through the rim of
  a young cap. Gate 4 clean, gate 5 99 of 100, gate 6 at a glance fails only on the impostor row.
- **Correction:** commit c027171 was recorded as passing all tests. It did not: `normals_follow_the_simpler_surface` failed.
  The fault was real. Thin triangles left by simplification stand on edge and were lit by their own meaningless direction;
  now they are lit like their neighbours. The test is unchanged.
- Tests are built optimised: the gate tests take 65 seconds instead of 540.
- Worse: spruce draws 99M triangles if every part were drawn in full (was 77M). Saguaro at a glance fails gate 6 on 7, 9, 17 and
  16 of 30 views (LOD0 to LOD3; was 4, 7, 18, 20), spruce on 0, 2, 0 and 6 (was 2, 4, 0, 4). Step 3 deals with both.

**Grass and oak, before the third blind review.**
- Grass: ribbed blades from a scan; joints are green and only a little swollen, not red-brown beads; stems change direction at
  each joint. Gate 4 clean, gate 5 100 of 100.
- Oak: low limbs spring back up instead of running on dead level; acorn cups have scales. Gate 4 clean, gate 5 98 of 100.
- Fly agaric: Unreal's picture showed gills hanging under the cap like icicles, because each short gill had its own bulge at the
  rim. All gill edges now lie on one surface that meets the rim. Gate 4 clean, gate 5 99 of 100.

**Third blind review (fae5f62).** 15 fresh reviewers, none abandoned.
- Gate 5 passes (6 of 6 species, 6 of 6 controls), gate 7 passes (18 of 18, 9 of 9 controls).
- Gate 8 fails: the artist's model was picked 120 of 120 times. Two different methods have now been tried, surfaces drawn from
  formulas and surfaces from scans. What reviewers name now is shape: young spruces are stuffed columns with thick pale limbs,
  collars at the joints and a tuft on a pole; ferns are too even; the other model also stands on a scanned disc of ground.
- Gate 9 is void, not passed: reviewers named no fault of ours, but all three missed one of three planted faults (a crown top
  lifted a little), and a third missed is more than the fifth allowed.
- Gate 20 fails with 15 majority faults over 18 close-ups; it was 29. Clear now: all of the grass, the oak's bark, two of the
  saguaro's four, one of the fern's two. Left: spruce needles and shoots (too thin, too flat), oak lobes with corners, thin caps
  on the fly agaric, smooth saguaro skin with too few spines, a cut in the cork along the saguaro's grooves.
- Seen by us, not by them: near levels of the grass drop the stems and leave the seed heads in the air.

**Joints and young spruces, after the third review.**
- New check first: the foot of a branch must be hidden in the bark it grows from, and exemplars are also checked young (gate 4,
  see `CHECK_CHANGES.md`). It found 358 feet on one oak, up to 158 mm. Two causes: a foot swelled over a tenth of the branch's length
  instead of a few times its width, and feet were seated in the parent as planned, not as drawn. Branches are now built parents first
  and each foot is fitted, ring by ring, into the parent's finished bark. 0 of 72 oaks and spruces faulty.
- Spruce: young trees are slender with thin boughs and an uneven leading shoot in place of a tuft on a pole; shaded needles are of even
  width and blunt. Gate 4 clean, gate 5 100 of 100.
- Gate 1 passes (216 of 216), gate 5 passes on the six (98 to 100 of 100), clippy clean, 39 tests pass.
- Worse: birch and willow, which are not due yet, fail the new check (171 and 605 feet), so 16 of 34 species are clean instead of 18.
  Spruce draws about 103M triangles in full (was 90M).

**Detail levels of the grass.** The near levels cut off the flowering stems and left the seed heads in the air. Cards were fitted round
leaves and seeds only, so wood beyond them was lost; bare stems now get narrow crossed cards of their own. A seed head beside a level leaf
was also laid flat on that leaf's plane; a card now always holds the length of what it shows. Gate 6 at a glance, bad views of 30 (LOD0, 1,
2, 3, impostor): grass 12 14 2 4 3 -> 0 0 0 0 0; spruce 4 4 1 5 8 -> 2 4 0 5 8; oak 0 0 0 3 0 -> 0 0 0 4 0; fern 0 0 0 0 1, unchanged.
- Tried and dropped: simplifying branchless plants directly instead of using cards. It kept the stems but broke the fern at every level.
- Simplifying: small pieces are now covered for by their neighbours of the same size, not by anything of the same material anywhere.

**Detail levels of the saguaro, and better mips for all.** Gate 6 at a glance, bad views of 30 (LOD0, 1, 2, 3, impostor), 8a2b41e -> now:
grass 0 0 0 0 0, unchanged; fern 0 0 0 0 1, unchanged; fly agaric 0 0 0 0 1, unchanged; oak 0 0 0 4 0 -> 0 0 0 0 0; spruce 2 4 0 5 8 ->
0 2 0 5 3; saguaro 7 9 17 16 13 -> 4 7 12 17 14. **Gate 6 still fails**, on the saguaro and the spruce and on two impostors. This is the quick
pass; the full one, with every seed and season, has not been run on this code.
- Cause on the saguaro: spines stand 3 to 7 cm off the skin and catch a low sun where the skin already lies in shade. Levels showed dark
  skin there. Spines now get rows of cards along the ribs, three planes to a row, and keep them over the baked skin of the far levels.
- Mips of cutout textures keep coverage region by region (Yuksel 2017). Before, one factor for a whole texture gave everything to its dense
  parts and thin things vanished. An engine only gets this if it uses our mips, so exported textures must carry them (step 5).
- Every level's tint is now solved under every pairing of 4 views and 6 suns, not 14 of 20, and may differ between surfaces that
  face up and sideways. Cards across a body are sized so that its spines cover as much from above as on the plant.
- Worse: the saguaro's LOD3 and impostor have one more bad view each. Baking the levels takes 14 to 46% longer (oak 7.2 to 9.8 s, saguaro 2.2 to
  3.2 s, one run each).
- Left on the saguaro: levels come out about 5% darker in the renderer than the baker predicts, probably because the renderer's
  softer shadows shade thin cards. Finer shadows in the baker (4096 px) took LOD0 from 7 to 3 bad views but doubled the bake, so they were left out.
- Clippy clean, 39 tests pass, gate 4 passes on the six. Gates 1 and 5 were not rerun for this change, which touches no plant shape.

**Full detail pass, 9629083.** All seeds and seasons, bad views of 85 (LOD0, 1, 2, 3, impostor): grass 0 0 0 0 0; fern 0 0 0 0 2; fly agaric 0 0 0 0 1; oak 0 2 5 8 0;
spruce 3 4 0 15 9; saguaro 12 15 31 45 36. Gate 6 fails, 16 of 30 rows clean; 24 of 24 switches pass. The quick pass had missed the oak: in winter its bare
twigs lose up to 27% of their cover at LOD3.

**Fly agaric, after the third review.** Reviewers named caps like thin plates, a stiff zigzag ring, flat chips for warts and a plastic look. Caps are now solid, with a nearly
level underside; the ring hangs like a lampshade and has a crumbly hem; warts are lumps of uneven size; the stem has torn fibres, scales and the veil's ridges on
its bulb. Stems are a little stouter and caps wider within the published ranges. Gate 4 clean, gate 5 99 of 100, gate 6 unchanged (one impostor view of 85).
- Worse: 133K triangles stored, was 83K.

**Saguaro skin, after the third review.** Reviewers called the skin rubbery with too few, thin spines. Against the photographs: living skin really is smooth, but ours was washed out,
wore cork to nearly 3 m, and had dark pads and spines too thin to cover it. Now greener, cork to 1.4 m at most and higher on one side, valleys darker, pale woolly
pads, spines about a third stouter. Gate 4 clean, gate 5 98 of 100. The pointed corner reviewers saw on an oak limb was a branch foot, gone since d174137.
- Worse: detail levels at a glance 4 7 12 17 14 -> 6 7 16 18 13 of 30.

**Coverage of detail levels.** The bare winter oak lost up to 27 % of its twigs at LOD3. Four causes, all in how the baker measures itself, none in the plant:
the baker took one alpha sample where a GPU averages several along a slanted card (thin twigs then fall below the cutoff); large levels were measured at a capped size;
crowns were matched from the side only; and at a cutoff of 0.45 a band of sizes shows two mips' twigs at once (1.7 times too many), which 0.5 cannot do.
The baker now predicts what the renderer draws: winter oak 0.96 to 1.06 at every level.
Full gate 6, bad of 85, before -> after (LOD0 1 2 3 impostor), 17 of 30 rows pass, was 14; no level's worst view is a coverage fault any more:
- oak 0 2 5 8 0 -> 0 1 0 2 0; grass 0 0 0 0 0 -> same; fern 0 0 0 0 2 -> 0 0 0 0 1; fly agaric 0 0 0 0 1 -> 0 0 0 0 0
- worse: spruce 3 4 0 15 9 -> 6 3 1 17 13; saguaro 12 15 31 45 36 -> 14 21 48 50 37 (its skin and spines changed too; worst views are brightness and colour)
- bake time: oak 9.8 -> 11.1 s, saguaro 3.2 -> 4.2 s

**Close-up faults of the third review: oak, fern, spruce.**
- Oak leaves were traced with about 60 points, which cut the lobes into facets; now 74 to 128. Fern leaflets went from about 28 rows to 55 to 65, so their teeth show.
- Spruce bark: the old scan was streaked lengthwise. Bark006 has small rounded grey scales, as in the reference photos.
- The fern was one perfect whorl. A clump now has several growing points, crowded fronds stand steeper, long ones lean out, and dead ones lie anywhere.
- Repeatability: `bench` showed detail levels that differed from run to run, since the new coverage match added fractions in thread order. It counts whole pixels now; all six repeat.
- Gate 4 clean on the three; gate 5 oak 98, spruce 100, fern 96 of 100.
- The "floating" control of the defect review lifted the leaves of a crown's top but not its wood, so nothing floated and all three reviewers missed it. Wood goes with it now.
- Gate 6, bad of 85: oak 0 2 0 1 0, fern 0 0 0 0 1, spruce 4 3 0 17 14.
- Decided by the user, 23 December 2026: wear and damage is deferred. M2 closes with what fails written down, then M3.

**Fourth blind review, 639c915. M2 closes here, with what fails written down.**
- 5 PASS 6 of 6; 7 PASS 18 of 18; 8 FAIL, artist's model told apart 120 of 120; 20 FAIL, 17 majority faults over 18 close-ups (15 before). All controls seen.
- What reviewers name close up: fly agaric rings too large and stiff, buttons on stacked rings; oak branch collar steps, acorn cups with spiral grooves; fern
  leaflets too thin and streaky; saguaro grooves where cork stops dead, star-shaped smooth spines, arms that only intersect; spruce needles flat, a seam down the trunk.
- The user doubted gate 8. The question measured telling apart, not quality. Asked "which is more believable", new reviewers chose ours 28 of 40 (`CHECK_CHANGES.md`).
- 9 PASS after the second look: the one report, a fern frond that ends in a flat cut, was the camera leaving out what is nearer than 44 mm.

**M3 begins: glTF and collision.** `sylva build <species> --gltf` writes `<id>.gltf` (LOD0 to LOD3 through `MSFT_lod`) and `<id>_full.gltf` (every twig, through
`EXT_mesh_gpu_instancing`). `tools/gltf/validate.mjs` runs the Khronos validator: 0 errors and 0 warnings on all twelve files of the six exemplars.
- The manifest and both files list collision capsules for wood of 4 cm radius and up: oak 173, spruce 8, saguaro 2, fern, grass and fly agaric none.
- Not in yet: impostors, KTX2, the wind layers of step 6, and MAGE's three wishes (`FEEDBACK.md`).

**The preview now uses glTF's standard material; Blender import checked.** `engines/blender/check_import.py` loads the glTF, sets up the same camera, sun and sky, and
compares pictures (`sylva build <species> --gltf --reference`). First run: height and outline right, coverage within 3 % (spruce levels 9 to 12 % over), but leaves against
the light at 40 to 70 % and dark needles 30 % too bright. Both were our preview: a home-made highlight with hardly any sky in it, and light through leaves that
followed the viewer. No engine draws that. Shader and baker (`light.rs`) now share GGX, sky reflection and plain light through the blade.
- **The first brightness numbers were wrong.** Our pictures come multiplied by coverage after the tone curve; the check undid the curve without dividing first, so half-covered pixels
  (thin blades, needles, spines) counted as too dark in ours. Corrected, brightness of Blender against ours: fly agaric 0.86 to 0.95 (passes, both files), grass 0.84 to 0.92,
  fern 0.77 to 1.02, saguaro 0.64 to 1.04, oak 0.62 to 0.82, spruce 0.52 to 0.86 (limit 0.85 to 1.15). Only the fly agaric passes; the fern's and the oak's earlier passes were not real.
- Split by light, the cause is one thing: the sun agrees (mostly 0.9 to 1.0), but under the sky alone Blender shows 32 % (spruce) to 85 % (fly agaric) of our brightness.
  Our sky shade is a formula over the crown's outline that never goes below 38 %, and nothing at all for plants without a crown.
- The manifest's height was up to 3 % off: it sampled some points and cut off what lies deeper than 8 cm. Now exact.
- The solver for light through cards could ask for more than an 8-bit mask holds, and was not told. Now it knows the ceiling. Quick check, bad of 30, before -> after:
  spruce 0 2 8 8 4 -> 0 0 0 3 9, oak 0 0 0 0 4 -> 0 0 0 0 2, fern 0 0 0 0 3 -> 0 0 0 0 2.
- Full gate 6 with the new material but before that last fix, bad of 85: oak 0 1 1 1 7, spruce 4 7 17 22 12, saguaro 5 12 32 46 42, fern 0 0 0 0 9, grass 1 0 0 1 1, fly agaric 0 0 0 0 1.
  Worse than on 639c915: impostors, above all oak 0 -> 7 and fern 1 -> 9. Better: saguaro 14 21 48 50 37 before.
- 34-species run on 639c915: gate 3 PASS, 1019 files identical in 3 processes; gate 4 clean on 16 of 34, six of six exemplars.

**Light inside plants is measured; the six match in Blender.** Rays from the plant's own leaves, bark and spines (`sylva-mesh/src/rays.rs`, `sky.rs`) replace the formula over
the crown's outline. Values go out on vertices and instances (glTF `TEXCOORD_1` and `_SKY`; not in USD yet).
- `engines/blender/check_import.py`, full plants, brightness of Blender against ours in three views, before -> after (limit 0.85 to 1.15): fly agaric .86–.95 -> .96 1.04 .96; grass .84–.92 ->
  .96 .98 .95; fern .77–1.02 -> .94 1.01 .97; saguaro .64–1.04 -> 1.01 1.15 1.03; oak .62–.82 -> .97 1.01 .97; spruce .52–.86 -> .97 .91 .96. **Six of six pass, one of six before.** The saguaro
  only just does (1.149). Outline, height and coverage are within 0.1%.
- Three causes besides the formula: pictures used a square shadow map of 4096 px with a step of 1 cm off the surface, so needles did not shade each other (now 8192 px, as narrow as the
  plant, and the step follows the surface's tilt); light along a part was scaled by its mean over all points, not over those that can be seen; spines, being neither leaf nor wood, had nothing
  to scale by.
- Detail levels in Blender: grass and fly agaric pass. Oak, spruce, fern and saguaro fail, mostly 1.1 to 1.35 times too bright there. Cycles works out its own shade between a few loose cards, while ours carry the
  full plant's. Bevy and MAGE, which can use the stored shade, have to show whether this matters. Spruce cards also cover 9 to 12% too much.
- The bakers of levels and impostors ask the same rays for the sun, also through the holes in cards (`Solid::cut_out`). They used a 1024 px shadow map, 3 cm to a pixel on a spruce.
- Gate 6 at a glance, bad of 30, LOD0 to impostor. Old light: spruce 0 0 0 3 9, oak 0 0 0 0 2, fern 0 0 0 0 2. New light, old bakers: spruce 5 12 9 19 25, oak 0 0 0 3 11, fern 4 4 4 1 6,
  saguaro 8 8 19 18 16. New light, new bakers: spruce 8 3 0 9 8, oak 0 0 1 6 10, fern 0 0 1 0 2, saguaro 8 8 18 21 15.
- **Worse:** gate 6 for oak impostors (2 -> 10), spruce LOD0 (0 -> 8) and LOD3 (3 -> 9), oak LOD3 (0 -> 6), because the plant's own shadows are sharper now and one tint for each level cannot follow them. More than two
  methods have been tried on this gate, so work moves on and it stays red.

**Definitions and plans.** `docs/species-plan.md` lists 175 species, 60 of them for 1.0; `quality/species/` holds a definition for each new one (sizes with sources, photos, what makes it
recognisable), checked by `tools/species/check.py`. Plans for steps 5 to 7 in `docs/plans/`. New `sylva freeze` remembers what every species comes out as, so that moving code can be shown to change nothing.
`engines/unreal/check.py` imports a plant into Unreal in one command (first results below); `engines/bevy` does the same for Bevy and has not completed a run yet.

## The export: manifest 2.1, compressed textures, engine tests (23 December 2026)

**Unreal 5.7.4 import test.** Five of the six pass, on exports from before this section. Outline and covered area against our own pictures, three views:

| Plant | Parts | Outline | Area | |
|---|---|---|---|---|
| Fly agaric | | 1.000 1.000 0.996 | 1.000 to 1.001 | PASS |
| Sword fern | 88 | 1.000 1.000 1.000 | 0.989 0.991 0.976 | PASS |
| Meadow grass | 227 | 0.998 1.002 0.997 | 1.003 1.004 0.997 | PASS |
| Saguaro | 7,546 | 1.002 1.000 1.000 | 1.000 1.001 1.001 | PASS |
| English oak | 5,141 | 1.000 1.000 1.000 | 0.98 0.98 0.97 | Within limits, measured by hand from the pictures of a run whose script failed at the end. To be run again |
| Norway spruce | 11,081 | 0.988 | 1.023 | FAIL in the first run, by sampling (see `CHECK_CHANGES.md`). In the second the editor stopped while starting. To be run again |

White specks in the pictures are single pixels up to a thousand times too bright; one of them turned the grass picture white through Unreal's glow, which the test now switches off. The oak's files give no
reason for them (`FEEDBACK.md`).

**Written, tests to follow:**
- Manifest 2.1: how to use the impostor, the same block in glTF; light inside the plant in USD (`primvars:sylva:sky`).
- `sylva build --ktx2`: BC7 and BC5 in KTX2 with our own mip levels (`crates/sylva-ktx`, no C or C++). Blocks in which a leaf's edge would move are encoded again: 8,589 texels -> 0 on the oak's cards.
- Contract tests: what MAGE, Unreal and Blender read from an export (`crates/sylva-usd/tests`).
- Gate 13, first part: the Khronos validator. Gate 3 compares glTF files too.
- `sylva-core/src/wind.rs`: the motion of section 4 of the wind plan, with unit tests on made-up trees only. The plan's own script had used eight times the leaf area it says, so the gain of 6 has to be judged again.
- Definitions: all 144 new species of the plan have one. 25 species with a recipe do not yet.

**Close-ups accepted by the user (23 December 2026).** The 17 faults that at least two of three reviewers named in batch 639c915
were worked on as a fixed list. The user saw the 18 close-ups before and after and accepted them for now. The last review by
strangers still counts 17 faults, no limit was changed, and there was no new review.
- Clearly better by eye: the oak limb's step, acorn cups, the spruce's trunk line, branch collars, needles, the saguaro's skin,
  pads, spines and arm joints, the fly agaric's ring, foot and young caps.
- Only a little better: fern leaflets from below, the folds of oak leaves, the spruce's hanging shoots from three metres.
- After the pictures, the saguaro's outer spines went back from 21 to 25.5 mm, so that they stay inside the published range.
- Spruce trunks no longer have ridges of their own (relief 16 -> 2 mm), because real ones have scales, not furrows.
- The ivy crashed the bake of far levels: it was taken for one solid body, and fell into more patches than the sheet holds.
  Such plants now keep their ordinary far levels.

**Detail levels accepted by the user (23 December 2026).** Light is now fitted per region of the plant (24 of them) at the size each
level is drawn. Quick check of spruce, saguaro, oak and fern, failing views: mesh levels 83 -> 41 of 480, impostors 35 -> 34 of 120,
16 of 16 switches pass. Gate 6 still fails by its own limits, which are unchanged. The user saw the full plant beside each level of
spruce and saguaro and accepted them for now. Known flaws, not being worked on: the spruce's LOD1 and LOD2 boughs are ragged and lose
their drooping layers, the saguaro's far levels are speckled, impostors are up to 32% too bright from above.
`sylva lodcheck <species> --pictures <folder>` draws such pairs.

**Geometry of all 34 species (23 December 2026, on 3442a72).** Gate 4, run on its own in two minutes: 14 of 34 clean. Nothing visible in the
pictures of the three worst (birch, wisteria, sunflower), so nothing is being fixed beyond the saguaro. Known flaws:
- Oak: 1 inverted triangle in 2 of 36 plants, new since the collars changed. Saguaro: one or two loose hairs in the felt of its
  cushions; setting their feet deeper did not help. Both exemplars passed this gate before tonight.
- Inverted: boxwood 13, rhododendron 16, sagebrush 39, lavender 2 (young). Feet of branches: cypress 5 mm, pine 2 mm, birch reported at 430 mm but not seen.
- Loose: ivy rootlets (their stem is not part of the measured piece), a leaf or a few on olive and willow twigs, 3 pieces on two young date palms.
- Wisteria: the wall itself is counted as a twig off the bark. Sunflower: open edges, looks whole.
- Old versions, not rebuilt: fallen log, forest floor debris, weathered snag.

## Wind: motion, exports and preview (23 December 2026, unfinished)

**Gate 15 fails**, at a glance (2 plants a species, not 24). First version -> now. The check was corrected in between (`CHECK_CHANGES.md`), so not all of the difference is the plants':

| Plant | Roots, 1 mm | Stretch, 5% | Joints, 1 mm | Levels, 1 px | Impostor, 1 px | Plants at fault |
|---|---|---|---|---|---|---|
| Meadow grass | 0.82 -> 0.91 | 6.51 -> **5.17** | 0.30 -> 0.30 | 2.40 -> 0.86 | 0 -> 0 | 1 of 2 |
| Sword fern | 0.01 -> 0.00 | 7.04 -> 4.87 | 0.50 -> 0.39 | 10.28 -> 0.83 | 0 -> 0 | 0 of 2 |
| English oak | 0.76 -> 0.76 | 10.22 -> 4.37 | 3026 -> **42.8** | 28.66 -> **3.46** | 1.73 -> 0.62 | 2 of 2 |
| Norway spruce | 0.17 -> 0.17 | 6.07 -> 4.09 | 313 -> **313** | 4.33 -> **1.44** | 0.97 -> 0.98 | 2 of 2 |

- Fly agaric and saguaro were clean in the first version and have not been measured since.
- Grass: four edges of flower stem cards on LOD3. A stem's own line changes length by about 1.5% at full bend, which the rule for cutting cards leaves out.
- Oak: cards on LOD1 stand off the bark by up to 43 mm, about 1 px where LOD1 starts, because bark has few rings there. Some cards of short side limbs jump by up to 3.5 px at the change to LOD1 in the strongest gust.
- **Spruce: the 313 mm (11 px with the tree as tall as a 1080 screen) is not explained.** Another spruce reached 467 mm. It is in the second plant, of which the gate prints no details.

**Exports, manifest 2.2.** Limb addresses on vertices and parts and the table of limbs, in glTF and USD; section 12 of the delivery contract. The glTF files of the grass were read back: table of the right
length, limb numbers in range, roots at 0. The USD file was written but not read back, and no engine has moved a plant yet.

**Preview.** Moves plants by the same formula. Grass and oak drawn at full detail at 9 m/s, two moments each: they move, and nothing comes apart in the pictures. Its impostor stands still.

**Never run on this state:** gate 15 with 24 seeds, gates 1, 3, 4, 5, 6 and 13 (the shapes of cards along stems have changed), pictures of the other levels in wind, spruce or fern in wind, moving pictures.

**Wind on the spruce (24 December 2026).** The 313 mm gap of gate 15 is most likely the check's: computed from the export (seed 5517, 15 m/s, five
moments, one wind direction), all 11,080 part feet stay within 7 mm of the wood they sit on, and for 12 parts the nearest wood belongs to another limb.
Oak: 3,167 parts, at most 6 mm. Two boughs were also looked at in Unreal. The check itself is not corrected yet, so gate 15 still fails.
Unreal: far needles drawn as voxels ignore World Position Offset, so the crown stood still while the trunk leaned. Plants that move keep triangles.

**Milestone 3 closed by the user's condition (24 December 2026, 01:50).** The condition, given on 23 December: Unreal shots of the six main plants work and are in the changelog,
and the wind is verified to work there; small unmet limits are listed as known flaws. All six were photographed in Unreal 5.7.4 and looked at. Oak, spruce, fern and grass sway in a 15 m/s
wind with their parts attached; saguaro and fly agaric stand still, as designed. Known flaws, which gates 13 to 15 still report where they measure them:
- Spruce: its crown covers 0.83 of Sylva's in Unreal (limit 0.90), so gate 14 fails for it. Oak and saguaro measured 1.00 in one view; the full import check was not run again for them.
- Gate 15 fails: grass blades stretch 5.17% (limit 5%), oak 42.8 mm between parts and 3.46 px between levels, spruce 313 mm, most likely the check's own error (see above).
- The oak's top moves 2.2 m at 15 m/s, perhaps too much for a 20 m tree. The far impostor stands still.
- The shadows of fern and grass follow them. The still shadows seen before came from pictures taken before Unreal's shaders were ready.
- Detail levels come out too bright in Blender. Unity was not run: no editor is installed.
- **Not run on the current exports (manifest 2.2) with the final importer:** the Unreal import check for all six (the passes of oak, fern, grass and agaric are older than the wind
  material, the oak's also had the impostor showing), the Khronos validator, Blender, and Unity's own check script. They are to run during the night.

**First versions of 144 new plants, and the last three old ones rebuilt (24 December 2026).** 34 -> 178 recipes. Four groups wrote them from the measured definitions in
`quality/species`; pictures were looked at in at most three rounds. They are first versions, not passed species.
- New building blocks, all chosen by recipes: `[forb]` (herbs), `[assembly]` (parts that grow on parts; also the dead wood), shrub canes and carpets, stilt and strangler roots.
- Tests on the merged program (78a8dce): 118 pass, 0 fail, 3 ignored because they are slow.
- The 31 plants that were not to change were compared with 4014d37 file by file: 30 are bit-identical, the six exemplars among them. The olive's spring output differs, because blossom is
  drawn differently now.
- The merge found that every assembled plant had an empty root part, which the USD export refuses. 20 plants could not have been exported. Fixed in `assembly.rs`.
- Two tests that compared every recipe with old values from the code now do so only for the first 34. A third looked for the old fallen log's accent colour and now looks at the fly agaric's.
- Worse or open: 35 of 36 shrubs failed gate 4 before the merge, mostly by a few inverted triangles where canes fork, half of them also by small loose parts, since seated deeper. Of 31 herbs 25
  passed. Four of the other six are clumps whose shoots stand on the ground: above 400K placed triangles gate 4 only tests whether each shoot touches the bark. The check was not changed.
- Not checked: gates 5, 6, 7, 9, 13, 14, 15 and 20 for the new plants.

**Milestone 6 tools (24 December 2026).** `sylva new`, `sylva watch`, `sylva mcp`, `sylva speed`, `docs/guide.md`, docs corrected. A plant made only with the guide's commands (a changed oak) passes
the Blender import check: height 19.720 of 19.720 m, coverage 1.000, brightness 0.963 to 1.019. Still to run: the MCP session with pictures, studio snapshots, the speed report for all species.

**Unreal pack.** `engines/unreal/pack.py` fills one project with many plants and runs `check.py`'s measurement on each, with the final importer.
- Five of the six main plants pass. The spruce fails: cover 0.82, limit 0.90.
- Two of the new plants did not import, both through faults in the importer: the giant glowcap (collision, but no trunk to carry it) and the shelf fungus tower (a single mesh, which Unreal
  files under the plant's name). Both corrected; the pack's next run shows whether that is enough.
- Assembled plants have no wind data and stand still in Unreal; `PLANTS.txt` says "no wind".

**Unreal pack.** `engines/unreal/pack.py` fills one project with many plants and runs `check.py`'s measurement on each. First plant: fly agaric, PASS with the final importer (outline and cover 1.000).

**Closing state of the night (24 December 2026, 05:35).** All 144 new plants are drawn; 130 are judged good first versions from their pictures, 14 have a visible fault or a correction not drawn again.
- Program 6d6f3c8: 118 tests pass, 0 fail, 3 are skipped; no lint warnings. The three skipped tests fail when they run, see below.
- Unreal, `check.py`'s measurement with the final importer: oak, saguaro, fern, grass and fly agaric pass; the spruce fails (cover 0.82, limit 0.90). This closes the gap noted when milestone 3
  was closed. Dragon tree, foxglove and poppy, the first plants of the new kinds, pass too.
- Assembled plants (`[assembly]`) export no wind table, so about 16 that should sway stand still in engines.
- One attempt to remove the inverted triangles of cane forks was dropped: it halved them (bramble 75 -> 42, lilac 38 -> 19) and changed three older shrubs.
- Milestone 6: the trial of `new`, `watch`, `mcp`, the guide's commands, Blender and the studio's pictures ran through on the merged program. An unknown leaf name still crashes `render` and `build`.

**Closing run for milestones 1 and 2 (24 December 2026, 06:23 to 07:01).** Fresh copy of 8de477c, built from nothing, six exemplars.
- Pass: gate 1 (287 of 287 planted cases), 3 (6 of 6 identical, 256 files), 7 (18 of 18), 9 (no confirmed defect).
- Fail: gate 2 (122 pass, 0 fail, 3 ignored, and none may be ignored), 4 (oak: 1 inverted triangle in 2 of 36 plants; saguaro: 1 or 2 loose spines in 35 of 36), 5 (saguaro: 13 of 100 seeds with
  spines under 25 mm; the recipe's range is corrected in d989f4a and not measured again yet), 20 (17 faults; the user accepted the close-ups on 23 December).
- Gate 6 has not run yet in this copy. The user accepted the detail levels on 23 December.
- The three ignored tests were run by hand and all fail. `stored_light_matches_rays_where_a_camera_looks`: spruce 1.314 behind, limit 1.25. `wind_faults_planted_in_real_plants_are_caught`: the
  untouched oak already has joints of 41.49 mm and levels of 2.09 px, the flaw of gate 15. `todays_real_plants_fail`: expects every plant to fail the stretch check; the oak passes it now.
  They were marked as ignored on 23 December because they are slow. Nothing was removed or loosened, so gate 2 stays failed.

**Gate 10, first try (24 December 2026, 03:59 to 08:04): fails.** An agent that had only the docs, the recipes and the program wrote ten species. No Rust was changed. Evidence: `quality/gate10/2026-12-24/`.
- Names: every name in the plan's breadth table has a plant by now, so the ten were drawn by `draw.py` from a list of 40 other names that I wrote (`pool.txt`).
- All ten are recognisable, by the agent's judgement and by mine from the sheets. Pictures: at most three rounds each. No photograph was laid beside them.
- Gate 4: elephant ear, bird's nest fern, alder buckthorn, cloudberry and pineapple pass. Crack willow (3 of 36 plants, 1 triangle), gooseberry (28 of 36), medlar (5), organ pipe cactus (36) and
  mountain avens (30) fail. Eight of ten are asked for. Gates 3, 5, 6, 7, 9 and 20 were not run on them.
- The agent ran 63 more variants without pictures after the check, against its orders, and said so. They are not counted and not kept. One of them, longer leaf stalks on the medlar, passes.
- `quality/gates.toml` was missing in its folder until 07:19, my mistake.
- It named 13 gaps in the guide. New for them: `docs/fields.md` (832 fields, made from the source comments), a table of what gate 4 counts, five more starting plants, and corrections on sheets,
  height, `ripe_dry`, lobes and fruit. Still open: a name in `[individuals]` that no builder knows is ignored without a word.

**Geometry of the new plants, and limbs that floated (24 December 2026, 08:57).** Gate 4 on 147 plants: the 144 new ones and the three rebuilt kinds of dead wood, 36 plants each.
- 57 clean, 89 with faults, 1 not finished: `alien_umbrella_tree` was stopped after 4 minutes. With 14 clean ones among the 31 older plants, 71 of 178 are clean. Gate 4 fails.
- Limbs near the top of 21 plants hung beside the trunk, on the blue gum by up to 52 cm. Where a trunk bends over at the top, its bark was cut 1 m above its end instead of above its highest point.
  Corrected for the 48 new trees; 13 plants still show a foot, mostly by millimetres. Still plain: world tree 1.8 m (on a tree of 153 m), twisted hollow tree 47 cm, red mangrove 44 cm,
  sweet chestnut 12 cm, jacaranda 7 cm.
- The silver birch, an older plant, has the same fault in one seed (+2). It was left as it is, so that accepted plants stay unchanged.
- Most of the rest are single inverted triangles at forks (48 plants), or loose parts a few millimetres off their bearer. The figures for prickly pear (2.4 m) look wrong: the check
  seems to measure pads against a trunk that the plant does not have. Not looked into.
- Gate 5 on the saguaro passes after d989f4a: 98 of 100 seeds inside every range. Its geometry still fails by loose spines.
- Program 0e39936: 119 tests pass, 0 fail, the same 3 are skipped; no lint warnings. Older plants against 4014d37: identical except the saguaro (its spines) and the olive (spring blossom).


**Milestone 1, the guide test, and far levels of plants with few big leaves (25 December 2026, 22:00).**
- Commit 05a5095, six main plants, new limits: gate 1 passes (320 of 320 planted cases), gate 3 (256 files, 2 processes, identical), gate 4 (6 of 6 clean). Gate 2: 174 tests pass, 0 fail, the two skipped
  are known flaws; it failed on 17 lint warnings alone.
- Those are corrected. Clippy: 0 warnings since.
- **Guide test, second try: 10 of 10** (8 asked for). See `gate10/2026-12-25/RESULT.md`. The first try had 7 of 10. It found a mistake in gate 4 (a part held by a part that is not bark counted as loose), corrected.
- **Plants with up to 400 leaves or parts that matter keep them at all levels** instead of cards: agave, echeveria, welwitschia, turkey tail, velvet shank, tendril shrub, prayer plant and a few more. Cards broke
  the agave's leaves into ringed pieces and the tendril shrub into shards.
- The simplifier now weighs how colour runs over a leaf, as well as shape, and every corner keeps the light it had on the plant. Brightness against the full plant, in full sun, nearest and farthest mesh level:
  agave 0.87 and 1.02 before, 1.02 and 1.00 now; echeveria 0.83 and 0.93, now 1.01 and 1.02.
- Worse: turkey tail and velvet shank are 9 to 24% too bright at the farthest mesh level. Such plants may have up to 8,800 triangles there instead of 4,800.
- Correction: impostors are not 10 to 18% too bright. That figure averaged display values, which favours a picture with less contrast. Averaged as light: agave, common reed, echeveria within 6%. Against the
  light some are too dark: tendril shrub 0.66 to 0.73, oak 0.76, velvet shank 0.80.

**Milestone 1 closed; testing made fast (26 December 2026).** The owner stopped checks that ran for hours. What was wrong and is changed:
- Gate 2 took 4,261 s: three separate builds, every test program and 22 examples built with the settings of the shipped tool, and two tests that grew all 533 plants. Now 572 s for a first full build and run,
  298 s for the tests alone, seconds to rebuild after a small change. New profile `quick`; tests that grow plants take two of each kind (`SYLVA_ALL=1` for all).
- `alien_umbrella_tree` took 85 s to grow: the search for what holds a loose part went through millions of empty cells. Under 1 s now. Four other plants compared byte for byte: unchanged.
- The rules are in docs/GOAL.md, section 6, Testing.
- Gate 2 passes: 175 tests, 0 failed, 0 warnings. Gate 1 passed on 489152a, gates 3 and 4 on 05a5095. They were not repeated on this commit.
- Worse: the two catalog-wide tests no longer see every recipe on each run.

**Geometry over the catalog, and gate 12 (26 December 2026).**
- Gate 4 on a sample of 7 plants of each of the 60 species: 54 pass. Corrected: the knees of the bald cypress had hair-wide holes at the tip; the check itself for the prickly pear. The other four are in KNOWN_FLAWS.md.
- One plant of each of the 533 species, 392 s: **519 clean**. The other 14 are in KNOWN_FLAWS.md; those of them tried with the older program had the same faults there.
- Gate 12: `tools/names.py` exports a plant under its own name and under nonsense. Six plants, 201 files: the same but for the name. The test `names_change_no_plant` covers two plants of each kind.

**Far levels, quick looks, README (26 December 2026).**
- LOD2 and LOD3 had to use the coarsest cards even where finer ones fit the budget. Now they need not. The budget of plants with cards at LOD3 is 3,200 to 5,600 triangles instead of 1,560 to 3,640, near that of plants with real leaves (4,800),
  and at LOD2 6,400 to 11,200 instead of 4,200 to 9,800. Gate 6 at a glance, brightness in the view that misses most, before and after with the same check: common reed LOD2 0.59 to 0.85, LOD3 0.57 to 0.83; hazel LOD3 0.77 to 0.84; bamboo LOD3 0.64 to 0.78. (Corrected: other figures stood here for a few hours, from another measurement.)
  Worse: up to 2.5 times the triangles at LOD3; silver birch LOD3 misses in two of five views from none.
- `--glance` for gates 6 and 15: one plant, five views, no camera moves. 11 to 146 s a plant instead of many minutes, on a machine without a graphics card. It is a warning light and never a pass.
- The wind check looked up limbs of plants built from parts in the wrong table. Corrected; how many false alarms came from it was not measured.
- README and KNOWN_FLAWS.md have today's figures.

**A clean copy, and where the milestones stand (26 December 2026, commit 46add09).**
- Clone of `main`, following the README: release build 227 s, picture of the oak, `sylva new`, export with glTF, gate 4 on the new species and the sword fern (7 plants each): all work. Gate 2 there: 175 tests pass, 0 fail, 0 warnings, 762 s with its first build.
- Gate 13, first half: the Khronos validator finds no error in the files of saguaro, sword fern, meadow grass and fly agaric. Blender was not run again.
- 58 of the 60 species of 1.0 drawn and looked at by the agent that works on Sylva: all recognisable, no obvious fault. Norway spruce and silver fir ran into the time limit of 120 s. This is not gate 7 or 9: those ask for
  fresh reviewers.
- A folder with the name of a species no longer hides the built-in recipe.

| Milestone | |
|---|---|
| M1 | Closed: gates 1 to 4 |
| M2, M3 | Closed on 23 and 24 December with known flaws |
| M4 | Closed on 27 December, on a sample: gates 4, 5, 7, 9, 10, 12 and 20 as before, gate 6 on five views a plant for the six exemplars. In the full 85 views fern, meadow grass and fly agaric still miss narrowly (below) |
| M5 | Closed on 26 December, on a sample: 530 species with clean geometry (60 asked for), fresh reviewers named 97% of 20 right; the two defects they found are corrected and were not found again |
| M6 | Closed: gate 16 (table of the 60 species, 25 December), 17 and 18 |
| M7 | Run on 27 December, from a fresh clone, on several commits of that day. **Not all green:** gates 6 (full run), 13 (detail levels in Blender), 15 and 20 are red, listed as known flaws; gate 14 was not run. Table at the end of this file |

**One glint no longer dims a whole level (26 December 2026).** In 1 of the 42 looks a level is matched in, the sun glinted on the coarse canes of the bamboo and made LOD3 81% too bright; the match then dimmed the leaves for all looks.
A look now counts as at most 30% off. Gate 6 at a glance: hazel LOD2 holds and LOD3 goes from 0.84 to 0.90; reed LOD3 misses in 1 of 5 views instead of 2 and holds; bamboo LOD3 in 2 instead of 3 and still fails. Agave's impostor 1.15 to 1.17.
- Norway spruce and silver fir drawn (144 and 175 s) and looked at like the other 58: recognisable, no obvious fault.

**Plants that wrongly stood still (26 December 2026).** `cargo run --example still -p sylva-verify` lists every species that moves less than 1% of its height in 14 m/s wind; 533 species in about 150 s.
- Lavender, wheat, barley and pampas grass: their stalks and tufts were placed as stiff parts. Each now bends along its own line or rocks about its foot. Elephant ear, lemongrass, turmeric, carrot, leek, onion, beet, radish, cabbage, bird's nest fern,
  stemless gentian: only their short stem counted, not the long leaves on it; now the shoot rocks as one.
- Gate 15 at a glance: wheat, elephant ear and carrot pass. Lavender misses at the stalks' feet by 2.5 pixels (1 mm); lemongrass and turmeric at far levels.
- The check itself: a leaf that touches its own row and another straw is now compared with its own row, and a plant that only rocks is no longer said to stand still. Gate 1: 320 of 320 planted cases judged correctly.
- Still on the list and meant to be stiff: cacti, succulents, fungi, mosses, dead wood. Not meant: `silk_floss_tree`, whose limbs are too thick to bend and whose twigs do not move by a pixel.

**Close-ups of all 60 plants (26 December 2026).** I drew each at 0.5 m and 3 m (`sylva views <id> --only leaf_0.5m,leaf_3m,bark_0.5m,fork_3m`; 60 plants in about 14 minutes) and looked at all of them. This is not a blind review. Faults found and mended:
- Sculpted forks: the line where a limb's bark meets the trunk's was a row of teeth. It now runs straight (`worn`, `straighten` in `collar_sdf.rs`). Seen on Japanese maple; holds for every sculpted tree.
- Sculpted trunks: relief finer than the mesh stood out as folded flaps (weeping willow). Each point now goes halfway to what those around it do.
- Banana: leaf stalks were pipes pushed into the stem. They now leave it as sheaths and arch out. Bamboo: the lower edge of its sheaths was a saw. Date palm: cut leaf bases wore a contour map.
- The view `fork_3m` showed the foot of a root instead of a fork, and stood inside thick trunks. It now looks at the lowest limb, 3 m from the bark. On `world_tree` it still stands inside.
- Left: long bare low limbs with an elbow (beech, apple, hazel, juniper); Italian cypress shows much trunk at 3 m.
Tests pass (304 s). Geometry of the 60 at a glance: as before, 5 of 57 with faults (`italian_cypress` 2, `olive_tree` 1, `scots_pine` 1, `sunflower` 1 and `twisted_hollow_tree` 31 of 36 plants); `norway_spruce`, `silver_fir` and `world_tree` not rerun.
- Afterwards, the feet of limbs (gate 4). `twisted_hollow_tree`: the trunk was pinched where its legs meet and swelled out above like a bulb; it is now as wide as the ring of legs before they end. The check itself was wrong where a limb lies along its parent or is of a piece with it: it measured the parent's bark. It now looks at the parent's bark a little to either side of the joint and leaves such limbs out. Planted faults: 320 of 320 still found. Bad plants of 36 before and after: `twisted_hollow_tree` 31 → 1, `italian_cypress` 2 → 0, `scots_pine` 1 → 0, `red_mangrove` now 0; `olive_tree` 1, `sunflower` 1, `world_tree` 15, `live_oak` 2 and `jacaranda` 1 remain. In close views the olive's and jacaranda's are knuckles where thick limbs meet. So 3 of the 57 species checked still fail, each with 1 plant in 36.
- Bark size of limbs (`repeats` in `wrap.rs`). The texture goes round a trunk a whole number of times, so bark gets finer as the trunk thins, while each limb started again at one metre to a repeat: coarse limbs on a fine trunk, worst on `live_oak` and `world_tree`. A limb now starts with the bark its parent has at the joint, down to 0.35 m to a repeat. Seen on both oaks. Tests pass (364 s); gate 4 at a glance as before on `live_oak`, `english_oak`, `scots_pine`, `yoshino_cherry`; gate 6 of `common_hazel` unchanged. Gate 6 on a cherry or a live oak takes more than 140 s even at a glance and was not run.
- Trunks that break up into limbs all at once (11 species, among them baobab, pecan, tamarind, yew) ended in a rim: they kept their full width up to the fork, and the swellings of all limbs there were added up. Such a trunk now narrows by a fifth towards the fork, its main limbs leave it stout, and limbs that leave together share one swelling. Seen on baobab, pecan, zelkova, tamarind and kauri; English oak unchanged. Tests pass (334 s); gate 4 on seven of them as before (`baobab`, `kauri_tree` and `rain_tree` each show a limb's foot in 2 of 36 plants).
- World tree: high in the crown its limbs stood on cones up to 5 m long, like thorns, and shoots of 5 cm on warts. On trees with legs every limb began at up to 84% of the thickness of what carries it, however thin it was. It now begins at twice its own size at most. Gate 4 at a glance: 15 → 1 of 36 plants with a fault; `twisted_hollow_tree` 1 as before, `red_mangrove` 0. No other species has legs. `fork_3m` no longer takes a leg for a limb, so it stands outside the world tree's trunk.
- Loose parts: of the 13 species listed, most were fine and the check was wrong, in four ways (`CHECK_CHANGES.md`). Real and corrected: `ember_tree`'s plumes stood up to 15 mm off the bark and its embers hung above the chimney floor; `velvet_shank`'s stems started up to 5 mm off the log; two runners of `mountain_avens` shared their first ring. One plant of each of the 533 species, 400 s: 529 clean, then `mountain_avens` corrected: **530**. Left: `forest_floor_debris`, `live_oak`, `crystal_tree`. Full suite passes (342 s), before the change to runners; the mesh crate's tests after it.
- 45 species that the old check had called loose were run on 36 plants each: all clean.
- Tried and taken back: rougher cards where flattened normals make a whole spray of spruce shine like a pane (LOD1 to LOD3, against the sun). The panes got duller, but the fern left its limit at LOD0 and LOD1 (brightness 1.12) and the hazel lost light at LOD2 and LOD3 (0.88, 0.84), also with the added roughness capped.
- Petals pass light. The accent material did not let any through, so a flower against the sun was nearly black (six plants in the atlas carry a note about it). `GeneratedAsset::accent_through` finds plants whose accent parts are at least 5% open sheets; there the material passes 0.6 of its colour, in the preview, the baker, glTF (`accent_transmission.png`) and the manifest (`accent_through`, schema 2.4). Fruit, cones and caps on other plants look as before. Gate 6 at a glance on poppy, daisy, hydrangea, hibiscus: levels as before, impostors 4 → 2 and 3 → 2 bad views of 5. The Unreal importer does not read it yet.

**Blind reviews of 26 December 2026.** The user allowed fresh reviewers again. All of them were new and saw only pictures.
- Six exemplars, commit b247831: name 18 of 18, variety 6 of 6, no defect reported, all planted faults seen. **Gates 5, 7 and 9 pass.** Close-ups (gate 20): one fault, the bare green skin of the saguaro looked like painted plastic. It now has flecks of wax, pits, scars and blotches.
- Close-ups again, commit 35bff96: three faults, so **gate 20 still fails**. Straight edges across the saguaro's ribs, from creases in the photo behind its skin; warts of the fly agaric like chips of stone; needles cut off square on a spruce shoot close to the eye. All three reworked in the next commit. Not reviewed since. Needles with four sides now taper to a point, and each is turned a little about its own length, so it shows a side or an edge; those of the Norway spruce are 1.5 mm wide instead of 2.0 (1 to 2 mm in the source).
- Close-ups a third time, commit 21c01aa: saguaro and fly agaric without a report. **One fault left**: needles of a spruce twig close to the eye, now tapered like bamboo leaves. A needle with four sides is now a rod with a ridge, as thick as it is wide up to its short tip, 1.2 mm wide on the Norway spruce. Its unique triangles go from 919,000 to 1,096,000. Black spruce gains from it too.
  Sitka spruce had 300 needles 3 mm wide on a metre of shoot; it now has 1,050 of 1.7 mm. Judged by eye against its description, not measured.
- M5, a sample of 20 species drawn by the commit's hash from the 60, without the exemplars, and the four fantasy plants (`quality/reviews/m5-b247831/`): **58 of 60 names right (97%)**, each species by at least two of three. The two misses: boxwood hedge as privet, black alder as black locust.
  Fantasy plants matched to their brief among five: 9 of 12 as written down. For the lantern bush all three wrote a wrong letter beside a description of the right brief ("one big closed lantern at its tip"), and named the right one when asked again; that answer came after the question and is not in the files.
  Defects: two in 48 pictures, all three planted ones seen. The second trunk of the prickly pear stood on the rim of its cut foot, and the neck of the twisted hollow tree ended in a ledge. Both corrected. One new reviewer saw both plants again among three planted faults (`again/`): nothing named on them, nor on Sitka and black spruce with their new needles; all planted ones seen.
- Stems that lean now go into the ground until their whole rim is under it (all plants built from parts).
- Twisted hollow tree: the trunk comes in to the middle before it widens, and the ridges of the legs sink sooner. Gate 4 at a glance: 1 → 0 of 36 plants with a fault. Fly agaric, prickly pear and Norway spruce have none either.
- Impostors: each of the 64 baked views now gets a brightness and one more light term of its own, fitted over 32 suns to what the screen shows. Over 42 looks, those more than 12% off: hazel 10 → 1, rosemary 16 → 11; agave now 0. Average brightness of the hazel 0.99 → 1.00, of the rosemary 0.92 → 0.94. The rosemary's still misses.
- Unreal importer: petals get a material of their own that passes light (`accent_through`). Written without Unreal at hand: **not run**.
- **Close-ups a fourth time, commit 5e00e7a: gate 20 passes.** No fault confirmed over 18 pictures, both planted ones seen by all three. The Norway spruce has no report left. A majority still named four things that the second look judged not to matter to a player: wavy fern leaflets with coarse teeth, smooth spine pads on the saguaro, waxy fly agaric stems, shallow lobes on the oak leaf.
- English oak, after that review: the leaf was drawn narrower than the pressed leaves it comes from (width to length 0.52, theirs 0.51 to 0.59, on average 0.56). It is now 108 x 61 mm instead of 122 x 63, with 134 leaves on a twig instead of 118. Individuals no longer go past the 64 mm of the reference. **Not reviewed since.**
- **Light of the detail levels (gate 6).** The fit to the plant's light, region by region, got two more terms: one for surfaces that face up or down, and one that brings the whole plant right after the regions. And equal light is not equal brightness:
  a far level has fewer samples in a pixel than the plant has leaves, its pixels differ more, and a screen shows that darker. Each level now gets the light it needs to look as bright (1.02 to 1.25 times for LOD2 and LOD3 of five plants, meadow grass LOD2 1.00).
  Gate 6 at a glance (5 views), before and after: common reed fails and now passes; rosemary's LOD1, LOD3 and impostor missed in 2 of 5 views, now only LOD3 (once too bright, 1.14); bamboo LOD3 still 2 of 5 (0.78 to 0.84). Agave, sword fern, fly agaric and saguaro pass.
  Worse: the impostors of birch and bamboo seen from high up (0.88 to 0.83, 0.90 to 0.86, one view of five, which is allowed). Not touched: outlines, so birch LOD3 (0.84) and meadow grass LOD2 (1.14) still fail on coverage. English oak and Norway spruce not run.
- **Outlines and impostors (gate 6), the same day.** Flat cards showed too much from the side and too little from above (birch LOD3 1.01 and 0.86, meadow grass LOD2 1.12 and 0.92). Loose cards now have two sizes like boughs, one for upright and one for level ones,
  and the fit learns how the coverage answers. Odd shapes cost: two sizes far apart are only taken for a clear gain. Birch LOD3 is now 0.93 to 1.06, meadow grass LOD2 0.99 to 1.07.
  What faces up gets its own share of the extra light. Impostors were matched to the cards they are drawn from, which are 5 to 10% darker than birch and bamboo themselves; the views now make up for it.
  Gate 6 at a glance: rosemary, meadow grass, common reed, hazel, agave, saguaro and fly agaric pass. Birch fails at LOD3 (too bright from the side, 1.14 in 3 of 5 views), bamboo at LOD3 (too dark, 0.84 in 2 of 5). Sword fern passed before the last step and was not run again.
- **Black blades on far bamboo.** A picture of the level beside the plant showed what the numbers did not: the simplifier had folded a whole stem into two triangles back to back, 10 m long, without a normal and so black. A simplified part may no longer have more surface
  than it had (5% to spare), and a closed one keeps at least four triangles. Bamboo LOD3 now has no view outside its limits (2 of 5 before) and gate 6 passes at a glance. Banana and sunflower had small faults of the same kind at LOD3; gone too. Prickly pear, coconut palm and common reed had none.
- **Gate 6 drew the plant five times for each view**, once for each level at almost the same resolution. It now draws it once and averages (`CHECK_CHANGES.md`): the Norway spruce takes 10 minutes at a glance; before, it had not finished after 16. Still too slow for a glance, since the tree has 471 million triangles.
- The two slow exemplars at a glance: English oak has no view outside at any level (before the faster check). Norway spruce, first run since its needles became rods: LOD0 1 of 5, LOD2 and LOD3 none; **LOD1 3 of 5 (0.88) and the impostor 3 of 5 (0.87) fail**, too dark.
- Birch LOD3 stays too bright under a high sun and too dark under a low one: its cards lie flatter than the hanging twigs they stand for. A term that makes normals steeper was tried and taken back: 13.2 → 12.3% off, hazel LOD0 7.0 → 7.8.
- **Brightness once more.** The picture of the plant that levels are matched to had 4 samples in a pixel, too few: that overstates contrast, and spruce LOD1 came out at 0.88. It is now corrected for that, except at LOD0, which is seen so large that the plant has no more samples there either.
  Impostors make up for their cards by the height of the eye and of the sun together. The six looks that brightness is measured from now include eye and sun both high.
  Gate 6 at a glance, 11 plants (spruce, saguaro, sword fern, meadow grass, fly agaric, birch, bamboo, rosemary, reed, hazel, agave): all pass. English oak passed one step earlier and was not run on the last one. These five views were used for tuning, so they prove little by themselves;
  15 other views are being checked. Known: birch LOD3 is up to 20% too bright from the side under a high sun, spruce impostor 18%.
- **M4 closed on a sample (27 December 2026).** Commit `12df30a`, gate 6 with 5 views a plant: all six exemplars and birch, bamboo, rosemary, reed, hazel and agave pass. The light was tuned on those views. On 15 others, birch, bamboo, meadow grass, rosemary, reed and saguaro hold in 29 of 30 results;
  the reed's impostor misses in 4 of 15 (3 allowed). Oak, spruce, fern and fly agaric were not looked at from those 15.
  All 85 views, against the counts last accepted: meadow grass impostor 2 (1 allowed), fly agaric impostor 3 (1), sword fern LOD0, LOD1 and LOD2 3, 1 and 1 (0). Worst: 1.12, 1.16 and 1.12 of the plant's brightness. **So gate 6 is red for these three in a full run.** Oak, spruce and saguaro have not had one.
  The limits stay as they are.
- **Tried and taken back:** measuring the brightness under all six suns (`5f76eea`): the fern's LOD1 and LOD2 went from 1 to 3 views outside, the fly agaric stayed at 3. Counting the worst look most: the fern's LOD0 went from 1.11 to 1.13 in its worst view. That view was as bright at `69657a8`, before the light was reworked (1.11).
- **M7 started (27 December 2026), fresh clone of `391a96d`, release build 336 s, six main plants.** Gate 1 passes (320 of 320 planted cases), gate 3 passes (260 files, 2 processes, identical, 11 min), gate 4 passes (6 of 6 clean).
  `verify --setup` first left out 12 of 113 downloads, because Wikimedia answered "too many requests". It now waits and asks again, up to six times, and leaves a second between files; two further runs then fetched the rest.
- **Leaves jumped when a tree changed its detail level (gate 15).** Two causes. LOD0 left out some twigs to keep its budget, sometimes a whole group for which LOD1 draws a card, so a clump appeared where none had been; one twig of every group now stays. And groups were cut by how far a twig's foot strays in the wind, not its leaves.
  One plant each, limit 1 px: oak 3.58 -> 1.49, silver birch 1.25 -> 0.54 (passes), spruce now 1.14 (not measured just before). Meadow grass still stretches 5.02% (limit 5%): cutting its cards finer moved the fault to another level (5.14%), narrower ones changed nothing. Common reed 5.88%, on the full plant; lavender's joints 2.47 px (limit 2).
  Gate 6 from 5 views: oak no view outside, birch 1 at LOD2, LOD3 and impostor. Spruce from 3 of the 5 views: one outside at each of LOD1 (1.17), LOD2 (1.11), LOD3 (1.13) and the impostor (1.18), none at LOD0; LOD2 had none before.
  The full gate 15 (24 plants of each of the six) did not finish in 40 minutes and gave no result.
- **Gate 5 had broken with the close-up fixes of 26 December, and is mended.** Spruce needles measured 0.9 mm (published 1.0 to 2.0; 5 of 100 seeds in range), oak leaves too alike in size. Needles are 1.1 to 1.4 mm now, oak leaves 70 to 97 mm long: spruce 97 of 100, oak 99, sword fern 98; grass, saguaro and fly agaric pass too. Gate 4 clean for both.
  Nobody had run gate 5 after those fixes.
- **Close-ups for the clean-copy run (gate 20) failed at `130f55f`** (batch in `quality/reviews/130f55f`): spruce needles a few centimetres from the eye look like plastic strips with chiselled ends, and the saguaro's spine pads like smooth clay balls. The new oak leaves were not faulted.
  Changed: needles run out to a point over the last 30% of their length instead of 13%; the pads are a quarter smaller, flatter and nearly black, as in the reference photo, and the spines a little more orange. Gates 4 and 5 pass for both; the saguaro has no view outside at any level in gate 6 at a glance.
- **Sixth close-up batch, `4fc41d8`: one fault left.** Needles, spine pads and oak leaves pass. A low spruce limb looked pushed into the trunk: moss lay thick on its upper side from the first centimetre, where the trunk beside it has little. The foot of a limb now has its parent's bark colour and moss, for two and a half times the length of the swelling.
  One more batch is drawn after this and recorded whatever it says: drawing until one passes would prove nothing.
- **Seventh and last close-up batch, `c7f6702`: gate 20 fails with 2 of 18.** Spruce needles at the camera are flat blades with cut-off ends: those were their feet, 0.8 of the full width where they leave the twig. They now narrow to 0.35 there. Not reviewed since.
  Saguaro: brown bark ends at a straight line. It is the edge of a rib in front of the next one, which the camera moved 16 degrees shows; the pattern itself does not break. Nothing changed, and the verdict stands.
  After the needles: gates 4 and 5 pass for the spruce, and from 3 views only the impostor is outside once (1.12).

### M7: every gate once (27 December 2026)

Fresh clone of the repository, release build. The six main plants, unless it says otherwise. The code changed during the day, so the commit is given for each. Gates 8, 19 and 21 were dropped earlier.

| Gate | Result | Commit | What was run |
|---|---|---|---|
| 14 Unreal, Unity | **NOT RUN** | | No editor here. Last run in Unreal: five of six pass, the spruce's crown covers 18% too little. Unity never |
| 6 Detail levels | **FAIL** | 391a96d, 130f55f | 5 views: all six within limits (spruce from 3). 85 views: fern, meadow grass and fly agaric miss in 1 to 3; oak, spruce and saguaro not run |
| 13 Blender | **FAIL** in part | 391a96d | Validator: no errors in 12 files. Full plants pass for five; the spruce's did not finish in 10 minutes. Detail levels pass for fly agaric and meadow grass, fail for fern (1.24) and saguaro (1.20, too bright); oak and spruce not run |
| 15 Wind | **FAIL** | 6eda7be | One plant each: fern, saguaro and fly agaric pass; oak 1.49 px, spruce 1.14 px (limit 1), grass 5.02% (limit 5%). 24 plants each did not finish in 40 minutes. Frame strips not reviewed |
| 20 Close-ups | **FAIL** | c7f6702 | 2 of 18 pictures. Batches before it the same day: 2 and 1 |
| 1 Checks are real | PASS | 391a96d | 320 of 320 planted cases |
| 2 Tests | PASS | b72fda9 | 182 tests, no warnings, 2 skipped for listed flaws |
| 3 Repeatable | PASS | 391a96d | 260 files, twice, identical |
| 4 Geometry | PASS | b72fda9 | Six of six. Spruce and saguaro again after their last change |
| 5 Botany | PASS | 130f55f | All six have at least 95 of 100 seeds in range (oak 99, spruce 97, fern 98). Spruce again after its last change |
| 12 No special cases | PASS | 391a96d | Four plants under another name |
| 7, 9 Recognised, no defects | PASS, earlier | b247831 | Not repeated: reviewers of 26 December |
| 10, 17 Generality, authoring | PASS, earlier | | Not repeated: ten plants made from the guide alone |
| 11, 16, 18 Breadth, speed, docs | PASS, earlier | | Not repeated |

**Bevy, first runs** (27 December 2026, software renderer, Bevy 0.20.1). Compiled after three small repairs. It showed two faults in the importer: light
from behind a leaf was not a number where rounding made a cosine more than 1, and textures had no mip levels, which made the far cards of
the saguaro up to 1.40 times too bright. With both repaired, and with shadows as sharp as in Sylva's own pictures, nine of nine runs pass: full plants of
saguaro, fern, meadow grass and fly agaric, and detail level 0 of those and the oak, brightness 0.89 to 1.09. Not run: the full oak, the spruce, changes of level.

**Unity, first runs** (27 December 2026, Unity 6000.7.1f1, URP 17.7, Metal, without a window, commit 35a53fd; `engines/unity/check.py`, plants with 1K textures). No repair was needed.
Pass: english_oak, sword_fern, meadow_grass, amanita_mushroom, banana_plant, silver_birch. Outside the numbers: norway_spruce (full plant 0.70 of the brightness in the sun; detail level 0 a little thin from one side),
saguaro_cactus (0.73), english_ivy (detail level 0 1.26 from one side). By eye all nine look like Sylva's pictures. The impostor is measured but not judged. Not looked at: changes of level, a scene with many plants.

**Blender, all 60 main plants** (27 December 2026, 5.1.1): drawn and compared by eye; practically the same. Darkest at 0.87 to 0.89: bilberry, world_tree, common_hawthorn, giant_bamboo, olive_tree, red_osier_dogwood,
forest_moss_cushion, white_water_lily. Pampas grass has a black disc at its far level.

**Fewer tests, 182 to 178** (27 December 2026): the four tests of the MCP server went with the server, which the owner did not want.

**Detail levels in Blender again** (27 December 2026, 5.1.1, commit 0ac04bc): sword_fern, english_oak, norway_spruce and saguaro_cactus pass from three sides each; brightness 0.98 1.18 0.99, 0.95 1.12 0.97, 0.93 1.28 1.02 and 1.02 0.83 1.09.

**Gate 6 from all 85 views, six exemplars** (27 December 2026, commit 0ac04bc): fails, 19 of 30 rows inside, 24 of 24 changes of level pass. See `KNOWN_FLAWS.md`.

**Unreal, needles** (27 December 2026, 5.7.4): Nanite Foliage's voxels against Preserve Area, coverage from three sides. norway_spruce 0.85 0.86 0.88 before, 1.02 1.02 1.01 after; bald_cypress 1.07 1.07 0.96 after; english_oak is the same
either way (0.98). With voxels and wind the trunk swayed out of its standing crown, hence two meshes for each part and wind that fades out first. Looked at in 14 m/s from 50 m (still, whole) and 17 m (crown and trunk lean together).

**Unreal, all 60 main plants** (27 December 2026, 5.7.4, commit 80039af; 37 of them, all without needles, with the importer before it): drawn at rest and compared by eye with Sylva's pictures. All parts arrive, colours and shapes match.
Unreal's sunlight makes shaded sides darker. The stone pine shows too many cones, and the world tree is thin and grey from 350 m.

**1.0.0 released, 27 December 2026; acceptance only partly run.** Release from commit a6c5996. The fresh clone was
348b732: the same code, a6c5996 changed only the changelog and the README.

| Check | Result |
|---|---|
| Fresh clone builds | Yes, 4 minutes |
| Test suite, working copy at version 1.0.0 | 178 passed, 0 failed, 2 ignored |
| Download for Apple silicon | Checksum right, starts, builds a birch |
| 3, repeatable | PASS: six main species, 260 files, 2 processes |
| 1, checks are real | MISSING: 257 of 257 planted cases right; glTF faults not planted, validator not installed in the clone |
| 12 and 13 | Not checked: called without the validator, or with arguments that skip them |
| 4, all plants | NOT RUN: refused its arguments. Last result: 530 of 533 clean |
| 15, all 60 at a glance | NOT RUN to the end: stopped for the night |
| 6 and 20 | Not part of this run. Still FAIL, see `KNOWN_FLAWS.md` |

A first run of gates 1, 3, 12, 13 and 15 together on the six was stopped after 80 minutes without a result, on a machine busy
with other work. Which part is that slow is not known; gates 1 and 3 alone took 39 and 145 seconds.

**After 1.0.0: bark noise.** It computed a sine and cosine per pixel for only 16 directions; now a table. Birch at 4K: processor
time 163 -> 118 s, files identical. In no release yet. The suite has not been run on this change.

**Acceptance finished, 28 December 2026** (code of 1.0.1; each check by itself on a quiet laptop).

*Can Sylva be the only flora tool today?* For Unreal with Nanite and for Blender, yes for the 60 main plants, if conifers may stand still in the distance. For Unity and Bevy only where plants need no wind.
Not for close-ups of conifers, for palms in strong wind, or for the other 473 species without looking at each first: they are first versions.

| Gate | Result | Time |
|---|---|---|
| 20 Close-ups | **FAIL** (batch of 27 December, not repeated): spruce needles and the saguaro's edge | |
| 6 Detail levels, 85 views | **FAIL** (27 December): 19 of 30 rows of the six exemplars inside; no change of level jumps out | |
| 15 Wind, 60 plants at a glance | **FAIL**: 7 of 60 keep every limit. Some faults are the check's own, see `KNOWN_FLAWS.md` | 13 min |
| 14 Unity | 24 species drawn and measured. 21 pass; giant bamboo, spruce and ivy do not, the last two match by eye. See below | |
| 14 Unreal | 60 drawn; 19 of them measured with this importer, all pass | |
| 1 Checks are real | PASS, 320 of 320 planted cases | 18 s |
| 3 Repeatable | PASS, 260 files (27 December) | 145 s |
| 4 Geometry | PASS for the six; 530 of 533 in the catalog | 3 min |
| 12 Names | PASS, test `names_change_no_plant` in the suite | |
| 13 glTF, Blender | 12 of 12 files clean. In Blender 60 drawn, oak, spruce, fern and saguaro measured (27 December) | 11 s |
| Test suite | 178 passed, 0 failed, 2 ignored | |
| README's steps in a fresh clone | picture 3 s, new species, export at 4K 24 s | |

Weakest of the 60: fan palm, date palm, coconut palm (wind), giant bamboo (thin in Unity), Norway spruce (close up, middle detail levels).
Got worse: weeping willow, olive and Japanese maple no longer sway in Unreal beyond their own height; they were visibly thin before. The full spruce in Unity is too bright instead of too dark.

Commands: `sylva verify --gates 1`, `sylva verify --quick`, `sylva verify <recipes> --gates 3` (or 13, or `15 --glance`), `engines/unreal/check.py`, `engines/unity/check.py`, `sylva speed`.

**Unreal, small leaves** (5.7.4): coverage from three sides, before → after. stone_pine 0.95 0.94 0.87 → 0.96 0.96 0.96; world_tree 0.88 0.88 0.73 → 0.99 0.99 1.01; weeping_willow 0.85 0.85 0.77 → 0.98 0.98 1.03.
Tried and dropped: splitting twigs into parts of 128 leaves. The willow covered 1.00, but Nanite made a few leaves ten times too big: the number passed, the picture did not.
**Unity:** the caster was moved against its normal by about a dot of the shadow map, which is more than a needle is thick. Now along the light: full saguaro 0.73 → 1.08 at worst, full spruce 0.70 → 1.27.

**Wind in Unity, 28 December 2026** (1.1.0). A throwaway build of Sylva drew its reference views at 12 m/s, second 12.3, and `SYLVA_WIND=12,12.3 engines/unity/check.py` drew the same moment. Share of the
outline's pixels that differ, full plant, worst of three views, LOD Bias 1: 0.000 to 0.001 for sword_fern, silver_birch, norway_spruce, english_oak, meadow_grass, coconut_palm and weeping_willow. LOD0 differs by
0.004 to 0.073, about as much as at rest. The birch itself moves by 0.39 to 0.51 of its outline. The saguaro stands still. All eight pass the check in that wind.
A scene of 65 plants, turned and scaled, 360 m from the origin: all lean the same way, shadows follow, 7 to 8 ms a frame with and without wind. With one full oak of 99 million triangles: 135 ms calm, 370 ms in wind.
