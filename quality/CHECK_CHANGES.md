# Changes to checks

Every change to a limit, check, camera, seed, sample size or reviewer prompt, with results before and after on
the same assets.

- **New: gates 1–4.** No earlier version to compare with. Gate 4 also requires closed bark (no open edges), which
  the scorecard row does not name but section 5B of the goal does.
- **Gate 4, floating parts: inside test replaced.** The first version called a twig "inside" when it lay behind the
  nearest bark triangle. Where a child branch starts inside its parent, the nearest triangle is the child's, so
  healthy twigs were reported. It now counts surfaces crossed on the way out, which stays right when closed shapes
  overlap, and a part fully buried in another no longer counts as loose. This makes the check report less, so two
  planted cases were added for it (buried part, twig beside a branch start), each with a loose twin that must be
  caught. Same plants, floating before → after: oak 24 → 0, birch 55 → 1, willow 94 → 3, maple 21 → 0, olive 46 → 0,
  pine 165 → 162, spruce 184 → 1, cypress 361 → 0, date palm 77 → 15, fan palm 61 → 6, tree fern 81 → 76,
  rhododendron 324 → 178, sagebrush 747 → 716, ivy 43 → 23, wisteria 1350 → 946, sunflower 309 → 214, bamboo 14 → 8,
  snag 1 → 0, fallen log 23 → 0, debris 122 → 108. Species clean: 8 → 9.
- **Gate 6: strict LOD check, new.** `sylva lodcheck` averages four views with one seed, season and sun. The gate
  judges each view alone: 5 cameras (one from above), 6 sun directions, 3 seeds, 4 seasons, 85 views per level, and
  compares the camera-move change during each switch with ordinary frames. A level that was not generated fails.
  Sword fern: 5 of 5 rows pass `lodcheck`, 3 of 5 pass the gate (LOD3 30/85 views bad, impostor 41/85). `lodcheck`
  and its numbers are unchanged. The minimum silhouette overlap is proposed, not approved, so the gate can report
  UNAPPROVED at best.
- **Gate 1: picture cases** added for brightness, coverage, colour and switch jumps, just past and just inside.
- **Gate 4, inverted triangles, stricter:** two bark triangles that share an edge must now agree about which side is
  out. Comparing with the vertex normals alone missed inside-out bark, because normals are blended at forks and the
  cleanup pass then turned the triangles to match them. Same build, before → after: oak 0 → 675, birch 0 → 738,
  willow 0 → 433, maple 0 → 311, olive 0 → 624, pine 0 → 691, spruce 0 → 554, cypress 0 → 2080, coconut 0 → 30,
  date palm 0 → 30, ivy 0 → 23, snag 0 → 150. Species clean: 12 → 8. One planted case added.
- **Gate 4, inverted triangles, looser in one place:** the average normal is no longer scaled up to full length. The
  three normals of a leaf-stalk end cap point outward in the cap's own plane and cancel to zero, so the old formula
  compared with rounding noise. Oak 10 → 0, birch 17 → 0, willow 11 → 0, maple 17 → 0, olive 14 → 0, boxwood 1 → 0.
  The `winding_agrees_with_normals` test now uses the same function.
- **Gate 3:** runs four exports at a time instead of three. Same files compared.
- **Gate 6, reference pictures:** supersampled pictures were averaged as encoded bytes, which darkens fine, contrasty
  foliage; they are now averaged in linear light. The shadow map also fits the plant now, so source and LODs both have
  shadows they lacked. Same build, linear averaging only, bad views before -> after: oak impostor 52 -> 72, LOD3
  28 -> 11; spruce LOD0 28 -> 15, LOD3 52 -> 68; fern impostor 48 -> 54; echeveria impostor 83 -> 66. (The impostor
  figures also include the first version of the baked sunlight, made in the same step.)
- **Test `impostor_normal_os_preserves_minus_z_hemisphere`:** no longer asks for unit length everywhere, because the map
  now stores plain averages on purpose. It checks that none is longer than a direction and that most are full length.
  New test: light from averaged normals against brute-force sampling.
- **`sylva views`:** new command for the fixed review views. For plants under 0.4 m the leaf view aims at the middle.
- **Guessed limits removed, 22 December 2026, at the owner's request** ("throw out anything that's hindering progress").
  Gone: least silhouette overlap and most card layers per level (never approved; still reported), the UNAPPROVED state,
  generation times of 50, 25 and 2 ms per plant, 1 s per LOD bake, 5 minutes per pack, 12M drawn triangles for spruce and
  cypress, the studio's rule of 32 to 128 bones, and `sylva bench` failing when slow. Unchanged: every limit in `gates.toml` on
  coverage, brightness, colour, switches, geometry, repeatability and tests, and the review thresholds in the goal.
  Same pictures, same counts of bad views before and after.
- **Gate 6, reference pictures, 22 December 2026:** the preview renderer now averages samples as scene light before tone
  mapping, uses reversed depth, keeps normal maps on distant plants, and averages colour mips as light. Limits unchanged.
  Same plants (commit 7daed3c), old renderer -> new, bad views of 85, LOD0 to LOD3 then impostor:
  oak 9 9 21 29 12 -> 10 8 15 31 1; spruce 9 24 45 51 7 -> 25 37 39 51 7; saguaro 8 27 44 37 36 -> 22 32 46 41 36;
  fern 0 0 1 2 0 -> 0 0 0 0 0; grass 18 18 0 0 26 -> 15 19 0 0 10; fly agaric LOD1 to LOD3 and impostor
  0 0 15 61 -> 0 0 24 33. Stricter on spruce and saguaro cards, looser on the oak, grass and fly agaric impostors.
- **Gate 5 added, 22 December 2026:** published ranges from `quality/references`, 100 seeds, at least 95 inside every range, middle 90%
  of seeds spanning at least a quarter of each. Planted cases: plants resized to 3% inside and outside each range, a frond too few, samples one
  plant short and just too alike. First version ignored how parts are scaled into place; the planted cases caught that.
- **Gate 4 stricter:** 24 seeds per exemplar instead of 1. Same code: oak 5, fly agaric 2 of 24 plants faulty where the old check saw none on
  the fly agaric. Later milestones' species are listed as "not due" and no longer decide the gate.
- **Gate 1:** 105 -> 208 planted cases, on four species.
- **`--glance`:** gate 6 on each recipe's own plant only, for use between full runs. It can fail but never pass.
- **Fixed views: the sun now follows the camera.** `views::fixed` measured the camera's direction from +x and the renderer measures the
  sun's from +z, so "front" light came from any side once the camera turned. Only pictures for people and reviewers use these views; no
  gate had used them. Seen on: saguaro bark at a random turn, nearly black before, lit after.
- **Gate 8 inputs: cut-out masks added** for `fern_02`, `pine_sapling_small`, `island_tree_02` and `shrub_03`. Their glTF files name a
  colour texture without transparency, so the leaves would have been drawn as solid cards, in Sylva's favour.
- **New reviewer prompts** in `quality/prompts`. No earlier version to compare with.
- **Gates 5 (reviewers' half), 7, 8, 9, 20: read from the latest complete batch in `quality/reviews/index.toml`.** Before,
  these gates were NOT RUN. Limits are the ones in `docs/GOAL.md`, now in `quality/gates.toml` under `[reviews]`. First
  result, commit eeadaf0: 5 and 7 pass; 8, 9 and 20 fail. New prompt `second_look.md` for reported defects.
- **Saved review pictures leave out reference photos.** The small copies of close-ups keep only our half, and the photo
  controls of the name question are not saved. Reviewers still see both. No effect on results.
- **Gate 5, `needle_width`:** measured the shortest triangle edge, which is not a width once needles have more than one
  shape. Now the widest cross-section, on every seventh needle. The old measure passed needles that were far too broad:
  on the needles of commit 3141773 the new one gives 13 to 22 mm (published 1 to 2 mm), 100 of 100 seeds outside. On the
  new needles it gives 1.2 to 1.6 mm, none outside. Test: `a_needle_is_as_wide_as_its_broadest_section`.
- **Gate 4 notes:** an inverted triangle is now reported with its place. The count is unchanged.
- **Gate 5, scanned leaves:** the leaf measures find the midrib at the middle of the leaf's texture. Scanned leaves share one
  picture, so `sample` first gives them coordinates of their own from the traced outline. Drawn leaves are measured as before.
  Oak before (drawn leaves) 99 of 100 inside; after (scanned leaves) 99 of 100. A first set of leaves with too few lobes was
  correctly refused (`too alike`, spread 0.12).
- **Gate 5, scanned leaflets:** ferns get the same treatment as scanned leaves: a leaflet's own coordinates are worked out from
  its place on the scanned strip before it is measured. Test: `leaflets_have_an_ear_on_one_side_and_are_found_again`.
  Fern before (drawn) 98 of 100 inside; after (scanned) 98 of 100. A first version with ears of 4.9 to 6.3 mm (published 3 to 5)
  was correctly refused, 7 of 100.
- **Gate 5, scanned grass blades:** the same again: blades get their own coordinates back before they are measured.
  Before (drawn) 95 or more of 100 inside; after (scanned) 100 of 100.
- **Gate 4 stricter, 23 December 2026: feet of branches.** Wood of a branch that lies past the middle of the branch it grows from has to be
  hidden in bark; before, only parts touching nothing were reported. Reviewers had seen this fault as collars and funnels on young
  spruces and no check had. Each exemplar is now also checked at 5, 15 and 40% of full age, 4 seeds each. Old mesher (5d26c25) under
  the new check: oak 33 of 36 plants faulty, 358 feet on the worst, up to 158 mm; spruce 5 of 36. New mesher: 0 of 36 on both. While it was
  being written the check was narrowed three times, each time for bark that was no foot: a crooked branch growing back across
  its parent further out, a neighbour touching the branch, and a limb that leaves sideways and swings round later. One planted case.
- **Gate 6, 23 December 2026: the pictures it compares use new mips.** The check, its views and limits are unchanged, but levels are drawn with mips
  that keep coverage region by region (see `LOG.md`). Those same mips must ship with the textures, or an engine that makes its own will
  not look like the pictures judged here. Not shipped yet: due with KTX2 export.
- **Gate 4 stricter, 23 December 2026: kinked limbs.** Wood may not bend tighter than its own radius, measured along the drawn curve over a stretch as long
  as the limb is thick. That is geometry, not taste: past it the bark on the inside runs into itself. One planted case, a turn at 0.85 of the radius (caught)
  and at 1.25 (let through). All 34 species pass it today, so no result changes. It was written for a corner reviewers saw on an oak limb; that
  turned out to be a branch foot sticking out, cured by the joints of d174137. The tightest bend on the 24 full-grown and 12 young oaks checked is 1.66 radii.

## Alpha cutoff 0.45 -> 0.5 in the preview renderer and the exports
One constant, `sylva_core::ALPHA_CUTOFF`, now sets the cutoff in the bakes, the renderer and the USD files. The gate's limits, views and seeds are unchanged.
Before/after on oak and grass at the change alone: oak 0 0 0 6 0 -> 0 1 0 6 2, grass 7 0 0 0 0 -> 7 0 0 0 1 of 85, so it did not itself make anything pass.

## Gate 5, `lobes_per_side`: walks along the edge of the leaf
It used to sort the points of the edge by height. A lobe that points forward passes the same height three times, so with more points on
the edge the upper and lower side of a lobe mixed and it was counted twice. Now the points are taken in the order of the edge. The limits are unchanged.
Test: `hooked_lobes_count_once`. On the outlines of commit 74afc32: 98 of 100 inside, 3 to 4 lobes. On the finer ones that follow: old measure 80 of 100
with 6 to 10.5 lobes, new measure 98 of 100 with 3 to 4; `tools/surfaces/prepare.py` counts 3 to 4 on the traced outlines themselves.

## Reviews, from the fourth batch on
- **"Floating" control (gate 9):** it lifted the leaves of a crown's top but left the wood, so nothing floated; all three reviewers of the third batch missed it
  and the batch was void. The wood is lifted too now, which leaves a real gap. Limits and prompt unchanged.
- **Artist's oak (gate 8):** `island_tree_02` stands on a disc of scanned ground, which most oak answers of the third batch gave as a reason. The disc is cut off.
  Before: artist's model picked 30 of 30 for the oak. Limits and prompt unchanged.

## Gate 8: what the artist comparison measures (open, for the user to decide)
The user doubted the test on 23 December 2026, since we never win. They were right. The prompt asks which side is the artist's model and says that one side
was built from scans, so it measures whether the two can be told apart, not which is better. Each reviewer sees the same four sets of models about ten times.
Faults of the artist's models counted as proof of the artist. And no pair shows the same species.
- New question `quality/prompts/prefer.md`: which is the more believable plant of its own kind? Nothing is said about where either comes from, and
  each reviewer sees each artist model once. On the same 40 pictures: ours chosen 28 of 40, against 0 of 120 under the old question.
- Proposed: this question becomes gate 8 with the limits as they are (artist's picked at most 60% overall, 70% for a pair, 30 answers a pair), and the
  old one is only reported. **Not changed yet: gate 8 still counts the old question and fails.**
- Still weak: ten answers a pair, and different species in every pair.

## Preview camera: draws from 5 mm on, was 44 mm
The view from below stands inside a fern. The camera left out everything nearer than 44 mm, so a frond that passes close looked cut off, and all three
reviewers of the fourth batch reported it as torn. With depth stored reversed in 32-bit floats, 5 mm costs no precision. Same plant, same place: the frond runs on.
A fresh second reviewer judged the report not real (`quality/reviews/639c915/second_look.json`), so gate 9 passes on that batch. Nothing was changed in the mesh.

## Preview renderer: the standard glTF material
The old highlight and leaf light could not be reproduced by any engine, so pictures judged here were not what a game shows. The new material is the one Blender, Bevy
and MAGE use. Every check that looks at pictures (6, 7, 8, 9, 20) sees plants a little shinier and leaves darker against the light. Limits unchanged. Gate 6 before and after: see `LOG.md`.

## Blender check: pictures compared like with like
Our pictures come multiplied by coverage after the tone curve. The check undid the curve first, so half-covered pixels counted as too dark in ours. It now divides by coverage
first. Same pictures, brightness before -> after: see `LOG.md`; the fern's and the oak's earlier passes were not real. The check also draws both sides without light and prints
the ratios for sun, sky and surface colour separately, to tell a light error from a texture error. Limits unchanged.

## Preview renderer: measured sky light, finer shadows in pictures
- How much sky a surface gets is now measured with rays (`sylva-mesh/src/sky.rs`) and stored on the plant, where a formula over the crown's outline used to guess it. Every check
  that looks at pictures sees darker insides and shaded sides. Artists' models still use the formula, though the rays can see through the holes in cut-out cards by now. **This has to be
  connected before the next comparison with them.**
- Pictures use a shadow map of 8192 px, was 4096. In the coarse one the needles of a tall tree did not shade each other: the spruce's sunlit brightness fell 5%, toward Blender's.
  The studio's live view keeps 4096. The map is now as narrow as the plant, and the step off the
  surface follows its tilt.
- New test `stored_light_matches_rays_where_a_camera_looks` (run with `--ignored`, it grows whole plants): stored light within 0.8 to 1.25 of rays, on both sides of the leaves
  a camera sees. Before the last fix the spruce was at 1.25 and 1.36 and would have failed.

## Unreal import test (new, part of gate 14)
- `python3 engines/unreal/check.py <export>`: parts placed, materials and Nanite against the manifest; outline within 1% and covered area within 10% of our own pictures in three
  views. Light is written down, not judged: Unreal's sky and exposure are its own.
- The outline is measured in a picture with 4 x 4 samples a pixel, the covered area in one with 2 x 2. With 2 x 2 for both, the spruce's top shoot, thinner than a pixel, fell between
  the samples and the tree came out 1.2% short with every part in place. Limits unchanged.
- Stopped for lack of disk space it says NOT RUN and still ends with an error, so it cannot pass by not running.

## Sources of species definitions (new, not a gate)
- `tools/species/audit.py` looks for each quoted measurement on the page it names; `tools/species/photos.py` compares each photo's license and species name with its site.

## Gates 1, 3 and 13: glTF files are checked
- **Gate 13, new, first part only:** the Khronos validator (2.0.0-dev.3.10, hash in `inputs.toml`) runs on both glTF files of every species that is due. Any error or warning
  fails. It does not know `MSFT_lod`, `EXT_mesh_gpu_instancing` and `KHR_materials_diffuse_transmission`, so our own code checks levels, screen sizes, instance attributes, rotations
  and leaf light textures. Other notes are printed and do not fail. The engine parts are missing, so the gate never says PASS: NOT DUE until M3, MISSING from then on.
- **Gate 3, stricter:** builds with `--gltf`. No glTF file had been compared between processes before. Same processes and threads.
- **Gate 1, stricter:** 15 faults planted in glTF exports of fern, saguaro and fly agaric. Without node or the validator's archive the gate says MISSING.

## Gates 8 and 21 dropped, gate 13 without MAGE and Bevy (the user's decision, 23 December 2026)
- The user: "I didn't ask for mage or bevy tests, you keep adding gates I didn't ask for. The artist test also seems to be diminishing returns".
- Gate 8, the comparison with artists' models, was failing when it was dropped: 120 of 120 picked out under its own question.
- Gate 21 was only a MAGE scene and a Bevy scene. Gate 13 keeps the glTF validator and Blender.

## Gate 3 made smaller (the user's decision, 23 December 2026)
- Before: all 34 species, 3 processes with 10, 10 and 1 threads, 102 exports. Now: the six exemplars, 2 processes with 10 and 1 threads, 12 exports, when a milestone closes.
- The user asked whether the test helps and whether a code review could not tell; I proposed this size and the user said yes.
- Lost: a species outside the six whose own code depends on thread order or on the process goes unnoticed, and two runs with the same number of threads are no longer compared.
- The one bug of this kind on record, detail levels that differed with the thread order, was found by `sylva bench`, not by this gate. Last full result: 34 of 34 on 639c915, and 9 of 9 on 3442a72.

## Gate 15 (new): motion in the wind
`crates/sylva-verify/src/wind.rs` moves whole plants, all levels and the impostor with the formula the exports describe, and measures against `[wind]` in `gates.toml`. The limits have not
changed since the first version. These parts of the check were wrong and are corrected. The first four went in together with changes to the plants, so their numbers hold both:
- **A branch's joint is measured on its parent's bark**, not on the nearest other bark. The oak's 3026 mm was a shoot of another limb that crosses 8 mm away; with the parent's bark it is 85.5 mm.
- Levels are compared on the limb that moves a part at that size: short limbs rest at a distance. The impostor's heights count from the ground, not from the lowest root.
- The strongest wind treats limbs at rest as the shader does.
- **Levels are compared as both are drawn**, flat between corners. The fine level was moved exactly and the coarse one as drawn, so the fern's LOD0 and LOD1, which are the same mesh, came
  out 1.10 px apart, and the grass 1.06 px. Now 0.00 and 0.11 px.
- **A triangle belongs to the limb of its outermost corner**, not of its first. Where a limb starts, some corners are still on what carries it: spruce bark was compared with another limb 0.36 m
  away (3.37 px), and an oak card's joint with bark that leads to a side limb (85.5 mm).
- **Looser in one case:** where a limb passes close to itself, a card is compared with the part that is nearest in space and along the limb together. Before, only space counted, and two cards 2 cm apart, held at
  14% and 80% of the same limb, gave the oak 23 px.
- Made-up test plants: the stick's rings no longer fall on the feet of its leaves, which made both one piece without a joint. The bound for the packed flutter direction is 0.94, was 0.96:
  six bits cannot do better than 0.9416 (20 degrees), so the test could not pass.
- Its message still calls the frame strips for reviewers MISSING, though the user dropped them; so the gate cannot say PASS. Left for whoever decides about the gate.
- **Suspected, not settled:** a twig's joint is measured on the nearest bark, whichever limb that belongs to. The one large spruce gap that was printed (77 mm) is between a part of limb 177 and
  bark of limb 179. This may be the same mistake as with the oak's crossing shoot, or a real gap. The test that would tell was stopped before it ran.

## Gate 14: the Unreal import check (24 December 2026)
- Limits unchanged: outline within 1%, coverage within 10%.
- It sets the wind to zero first, because Sylva's own pictures show the plant at rest. It counts placed parts without the trunk and the impostor, and prints the number of capsules
  without judging it.
- Passes of trees and cacti before commit 1f0dffc do not count: the impostor was drawn inside the plant at close range and may have filled gaps in the crown.

## Limits a player would notice (the user's request, 24 December 2026)
The user asked whether the gates are "*reasonable* and *pragmatic*", got nine proposals, and answered: "Don't make me a gate on things find a way to have pragmatic automated review".
The changes were made that morning on a laptop, but not pushed. They were made again here from that session's record on 25 December, edit by edit.
- **Gate 2:** a test may be skipped for a flaw listed in `KNOWN_FLAWS.md` and in `gates.toml`. Any other skipped test fails.
- **Gate 4, looser:** up to 0.1% inverted triangles, five loose pieces, gaps up to 1 cm (1 mm on plants under a metre). Twigs that stand on the ground are not loose.
- **Gate 6, looser:** no level may have more views outside the limits than the version last accepted; a plant without one may have a quarter of its views outside.
- **Gate 15, looser:** joints may open 2 pixels at the distance where a level is used; before, 1 mm in any pose.
- **Gate 20:** a fault counts when most reviewer agents name it and a fresh second one says that a player would notice it. The second also gets the planted faults, unmarked.
- **Gates 10, 11, 14, 17:** as in the scorecard of `docs/GOAL.md`. **Gate 19 dropped**, with its list of requirements.
- Results from before this change were measured against the old limits.

## Gate 4: what holds a part (25 December 2026)
- A part had to stand on bark or on the ground. In plants that are built part by part, stems are often not of bark, and a pod hangs on a stalk that is a part itself: `cucumber_vine` and the lentil of
  the guide test failed for that alone. A part that no branch carries may now rest on any part that is itself held, within the same distance as before. Limits unchanged.
- The stems that are models of their own are looked at in place, joined to the bark, so one in mid-air counts. A test moves a side vine off its vine and asks for the fault.
- A twig that a branch carries must still be on bark. A first version let it rest on its neighbours too; the planted twig on the Japanese maple's top was then missed.
- Two planted cases changed: the moved twig is one that several places share, and it is also tried where nothing else is near. On plants without branches only the latter counts, because a frond that
  lifts by a millimetre still leans on the next.
- 26 December 2026: "a twig that a branch carries" means one in a plant grown from branches. In a plant built from parts a pad may sit on a pad again, also sunk into it. The prickly pear had failed for that.
- 26 December 2026: `--glance` shows less (gate 6: 5 views of one plant, no camera moves; gate 15: one plant). The full gates are as before.

## Feet of limbs, fork pictures and tufts in the wind (26 December 2026)
Limits unchanged in all three.
- **Gate 4, foot of a limb, looser in two cases:** a limb that is of a piece with its parent, or lies along it, is no longer judged, because the check measured the parent's bark there. Whose bark it is
  is read at six points of the parent to either side of the joint. Bad plants of 36, before and after: `twisted_hollow_tree` 31 and 1 (its trunk was corrected as well), `italian_cypress` 2 and 0,
  `scots_pine` 1 and 0. Gate 1 still judges 320 of 320 planted cases correctly. A real gap at such a limb would now be missed.
- **Picture `fork_3m`:** it took the lowest thing that leaves the trunk, which was a root on some trees, and stood 3 m from the middle of the trunk, so inside a thick one. It now takes the lowest limb and
  measures from the bark. Pictures from before cannot be compared with later ones. What ends in the ground is a root or a leg and does not count.
- **Gate 15, tufts:** a leaf is compared first with what it touches on its own row of the wind table, and only then with whatever else is near. Straws that pass close to each other had counted as torn.
- **Gate 15, standing still:** for a plant that rocks about its foot the farthest point counts. Such plants have no line to follow and had been reported as standing still.
- **Gate 4, loose parts, four corrections.** (1) What holds a part was only looked for in plants with few parts; `hardy_fuchsia` (34,123 "loose" flowers and leaves) and `cashew_tree` were over that number and failed without having
  been looked at. Parts are now found by place, for any number. (2) A plant of parts without moving limbs has one stand-in branch, and every part was taken for a twig on it, which may not rest on another part
  (`honey_fungus`). (3) A part whose foot is inside it, because it is sunk into what carries it, counted as loose by itself (`golden_barrel_cactus`, `alien_carpet`). (4) In a plant of parts, one that touches the ground
  anywhere is held. Gate 1 still judges 320 of 320 planted cases correctly.
- **Test "no plant left out of a far square" (white clover): measured to the middle of a card.** It measured to the middle of each of its two triangles, which
  moves outward when a level card grows. The 6 cm limit is unchanged. New fit, before → after: LOD3 "nothing drawn near" one plant, though its card is there → passes.
- **Gate 6: the plant is drawn once for each view, not once for each level.** All levels of a view are now looked at from the distance of the last one, at their own size in pixels, and compared with one picture of the plant
  of 2048 samples across, averaged to that size. The shadow map is used again while neither sun nor plant change. No limit changed. The same assets at a glance, before → after: birch 1 0 0 3 1 of 5 views outside → 1 1 0 3 1, every brightness within 0.01
  (LOD1 has a view at 0.90, on the limit); meadow grass none → none. Verdicts are the same. Time: birch 123 → 52 s; one view of the Norway spruce (471 million triangles) 340 → 97 s, so its 85 views no longer take eight hours.
- **Gates 13 and 14, and when tests run: changed by the owner, 27 December 2026.** Pictures side by side now decide whether a plant looks right in Blender or Unreal. The limits of 10% on coverage and 15% on brightness no longer fail a
  plant; the numbers only show where to look. The Norway spruce in Unreal fails before and after: its needles are visibly missing. The whole test suite runs before a release instead of before each push.
- **Two tests moved with the light (27 December 2026).** Shade for brightness is now looked up in shadow maps (`shadow.rs`), no longer
  traced. The test of these maps against rays keeps its limit of 3% but leaves out surfaces that the sun hits at less than 12 degrees, as those get next to no
  light: 2.1% differ, 4.9% with them. The card test is unchanged in what it asks. New: light in the coarse grid must fade downward and be full above the plant, and
  the GPU must find the nearest triangle, the holes of a card and a thin layer just as they were set up.
- **Gate 15 can pass (27 December 2026).** It always ended with "frame strips for reviewers: MISSING", though the owner had dropped them. The message is gone; limits and measurements are unchanged.
- **Gate 14, stricter (27 December 2026):** a plant fails if one of its materials does not compile. Unreal then draws it in grey, and the check, which only compares outlines, had passed it.
- **Unity check judges detail level 0, not the full plant (28 December 2026).** The full plant is for close-ups; games in Unity use the detail levels, as the owner pointed out. New: LOD1 to LOD3 are drawn too, all far levels in as many pixels as they have
  where they take over; their numbers are printed, not judged, as Sylva has no picture of them. Limits unchanged. Before → after: saguaro fails (full plant 0.73 of the brightness) → passes; spruce and ivy fail → fail, though both match by eye.
- **Unreal check project uses Virtual Shadow Maps (28 December 2026).** Without them nothing beyond 200 m had a shadow, so the world tree was judged in a light that no project with them has. No limit changed.
- **Gate 5 finds needles and cones again (30 December 2026).** It looked for them only in parts named `Twig`; since plants are graphs the spruce calls them `Spray` and `Tassel`, so length and width came out as "not modelled". It now looks in all parts.
  Limits unchanged. Norway spruce, 100 seeds, before → after: 0 inside (nothing measured) → 81 inside, 19 with needles below 1.0 mm wide; with the recipe's needles made 13% wider, 100.
- **Unity check in wind (28 December 2026).** It sets the wind to 0, as plants now sway by themselves, and LOD Bias to 1. `SYLVA_WIND="speed,second"` draws a windy moment, to compare with pictures of the same moment. Limits unchanged.
- **What stands still is no part of the first stem (30 December 2026).** The wind check compares each triangle of a level with the nearest one of the finer level on the same row of the wind table. Things that never move carry the address of the first row's foot, so the woody base of a lavender was compared with a shoot 2 mm beside it, which sways. They now count as a row of their own.
  Limits unchanged. One plant each, change of level before → after: lavender 13.3 → 0.45 pixels, star moss 1.06 → 0.00.
- **Gate 4: a pod may hang on the twig that a branch carries (31 December 2026).** In trees every placed part had to touch the wood itself, so pods and catkins that hang plumb from a leafy twig, a part of their own, counted as loose. A part may now also be held by a held part
  of another kind, if most parts of its own kind are off the bark. A twig that came off its branch is still found, whatever it touches: gate 1 plants such cases. The limit is unchanged. A new catalpa, 36 plants, before → after: 5807 of 6888 parts "off the bark" → 0.
- **Close-up views, overcast (31 December 2026).** "Overcast" was a weak sun in a blue sky and drew a sharp shadow. It is now a bright grey sky without shadows. No gate uses it.

## Test `each_of_a_few_parts_has_its_own_light`: the plant it uses (31 December 2026)
The test first makes sure that the banana's leaves get different light, or it would show nothing. Since wide leaves face up (1.4.1), the brightest gets 1.42 times the light
of the darkest, before over 1.5 times; the condition went from 1.5 to 1.3. What the test is about, each leaf within 5% of its detail level, is unchanged and passes.
