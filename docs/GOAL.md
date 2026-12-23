# Goal: make Sylva the only flora tool I need

You are taking Sylva from a promising generator to a best-in-class one. Work through this document autonomously: build, measure, look, fix, repeat. Stop when the scorecard in section 7 is met, not when the work seems good.

**Current run: work through the milestones in order, to 1.0** (extended 23 December 2026; it was M1 and M2 only). The step-by-step plan is in section 6. At the end of each milestone, update the artifact and carry on.

**Do not stop between rounds.** Go straight from one fix to the next. Status goes in the "Sylva render review" artifact, not in a message that ends the turn. Stop only when 1.0 is done or when nothing useful can go on without me.

## 1. What "done" means

For any plant my games need, from pasture grass to a hero oak, I reach for Sylva first and never need a second tool. In practice:

1. **It looks right.** Side by side with a photo or a scanned plant, at hero distance and at the horizon, Sylva holds up.
2. **It covers everything.** Trees, understory, ground cover, crops, water plants, vines, fungi, deadwood and stylized flora, at every age, in every season, in every damage state a game needs.
3. **It drops in.** Output works in my engines with correct materials, wind, LODs, impostors and collision, and no hand repairs.
4. **It is quick to use.** I can make a new, good species in minutes by editing a recipe, without touching Rust.
5. **I can trust it.** Same recipe, seed and version gives the same bytes. Every claim has a check behind it that can fail.

Quality comes before count. Forty superb species beat two hundred mediocre ones, and a species that misses the bar does not count.

## 2. Where things stand (22 December 2026)

Confirm these before relying on them. If one is wrong, correct it here.

**Works**
- 34 recipes in 11 families, 8 of them real trees. Same input gives identical output on repeated runs.
- LOD0–3 plus an 8×8 hemi-octahedral impostor for every species. `sylva verify --gates 6` judges each view separately.
- All 34 exports pass `usdchecker`. 21 tests pass.

**Broken or weak**
- Five of the six exemplars still fail gate 6 (sword fern passes), and 16 of 34 species fail gate 4. Current numbers are in `quality/LOG.md`.
- Oak leaves lost veins and rounded lobes when triangle counts were cut. They look angular up close.
- Saguaro arm joints show tan patches from LOD1 down. Succulents, fungi and ferns look like plastic. Willow, olive and cypress bark is streaky.
- The spruce stores 897K triangles, 864K of them trunk and boughs.
- LOD and impostor baking takes about 9 s for a spruce on a busy machine.
- Outside `sylva-species`, roughly 60 source lines compare against species names, mostly in `sylva-render/src/lib.rs` and `collar_sdf.rs`, and over 20 more in `families.rs` branch on `variant`. New species therefore need Rust changes.
- `families.rs` is 4,239 lines of per-plant code. There are 11 leaf shapes and 11 bark styles, all hard-coded. The `weber_penn` solver only runs another solver.
- glTF, collision capsules and compressed textures (`--ktx2`) are written since manifest 2.1; see `docs/05-delivery-contract.md`.
- The manifest is at `schema_version` 2.1; `docs/05-delivery-contract.md` describes it.
- Wind data is exported, but nobody has checked it in motion.
- Some claims are still fixed text rather than measurements: the gallery's "0% ALPHA-MASKED TRIANGLES" badge and `nanite_alpha_masked_triangles: 0` in the manifest.
- A 4K oak export takes over 100 MB on disk.

**Lessons from the first 37 rounds.** The earlier agent scored its own work with four critic personas and finished at 7.25/10 while impostors were never rendered, LODs were never compared with their source, about 20 species had triangles facing the wrong way, leaf textures were upside down, and two "PASS" badges were hard-coded. The preview shader hid several of these. **Self-awarded scores are not evidence.**

## 3. Who uses the output

In priority order:

| Consumer | Where | Status on this machine |
|---|---|---|
| **MAGE**, my Rust/wgpu engine | `/Users/rje/src/rust/mage`; importer in `crates/mage-bake/src/sylva_import.rs`; plant list in `models/flora.json` | Can be tested. `wilds` already uses 6 Sylva species, but its baked files predate the current output |
| **Bevy 0.19.1** | `/Users/rje/src/rust/souls/court` | Can be tested with a small viewer. Needs glTF |
| **Blender 5.1.1** | `/Applications/Blender.app` | Can be tested headless with `--background --python` |
| **Unreal 5.7** | `/Users/rje/src/unreal/package_test` | 5.7.4 installed 23 December 2026. Runs Python and draws pictures without a window (`-RenderOffscreen -ExecCmds="py script.py"`) |
| **Unity 6000.4.9f1** | `/Users/rje/src/unity/package_test` | **Editor not installed** |

For Unreal and Unity, build the importer, materials and an automated import test that runs with one command. Until an editor has run it, report the result as **NOT RUN**, never as a pass. The Unity editor is still missing.

Unreal: `engines/unreal/sylva_import.py` places a plant with its materials and Nanite (23 December 2026). Still open for step 6: assets that are saved in the project, wind, collision, impostors, and the automated test for gate 14.

## 4. Rules

**Evidence**
1. Write the check before the fix, and show it failing on the current code.
2. Prove each check works: inject the defect it is meant to catch and confirm that it fails.
3. Limits live in `quality/gates.toml`. **A limit needs a source or a measurement behind it.** Anything else is a guess: measure it and report it, but do not gate on it. Limits on how plants look and on broken geometry may be tightened by you and loosened only by me.
4. The same protection covers check code, camera views, seeds, sample sizes and reviewer prompts. Record every change to them in `quality/CHECK_CHANGES.md`, with results before and after on the same assets.
5. Speed, triangle counts and memory are reported, not gated, until I set a limit for a real game. Nanite and traditional engines are measured separately (`docs/08-performance.md`).
6. Look at the actual pixels of every render you rely on, at full size. Numbers miss ugly; eyes miss 10% brightness shifts. Use both.
7. The preview renderer shows what an engine would show. It must never compensate for a defect in the asset. Fix the asset.
8. Compare speed by alternating old and new builds on an idle machine, at least three runs each. This machine's timings vary by up to 2×.
9. Report failures, skipped checks and regressions as plainly as successes, including ones you caused.

**Working safely**
1. Work on a branch. Make small commits with a clear message and push them to the private `origin`. Merge to `main` only when every previously passing gate still passes. Never force-push, and never make the repository public.
2. Free disk space on this machine swings widely and has been as low as 1 GB. Run `df -h /System/Volumes/Data` before large builds or exports, always leave at least 10 GB free, keep generated files out of git, and clean up only what you created. `target`, `out`, `exports` and `renders` hold nearly 5 GB; ask before deleting anything there that you did not make.
3. Treat `mage`, `souls` and other projects as read-only. `mage` has a lot of uncommitted work, including the current Sylva importer, so a `git clone` would test the wrong code. Copy its working tree without `target` into your scratch folder and record its commit and a hash of its uncommitted changes. If it needs a change, give me a patch file and report the gate as **PASS WITH PATCH**.
4. This is a 10-core M4 with 16 GB of memory. Keep parallel work within that.
5. Use only CC0 or similarly permissive material in anything shipped, and record its source and license in `quality/SOURCES.md`. Reference photos stay out of git; store the link, license, file hash and what it shows.
6. Keep my name, email, paths and project names out of requests to outside services.

## 5. The work

### A. Measurement
- Add `sylva verify`: one command that runs every gate, prints the scorecard and writes `quality/scorecard.json`. A `--quick` mode finishes in about a minute. `sylva verify --setup` finds or fetches every outside input listed in `quality/inputs.toml` (scans, photos, validators, engine copies) and checks its hash. An input that is absent reports **MISSING**, which is not a pass.
- Keep `quality/requirements.toml`: every bullet in this section, with the check or review that proves it.
- Build a reference library: for each species, at least 5 photos (whole plant, bark, leaf, branching, season) and published ranges, with sources, for at least four traits that suit its form. For an oak that means height, crown width, trunk diameter and leaf length; for a mushroom, cap width, stem height, stem width and gill spacing. Fantasy plants and deadwood use a written design brief with ranges, committed before the recipe.
- Use realistic CC0 plants made by others as a yardstick. Several from Poly Haven are already in `mage/assets_cache/polyhaven`: `fern_02`, `fir_sapling`, `island_tree_02`, `pine_sapling_small`, `shrub_03`, `dead_tree_trunk`, `rock_moss_set_02`. Confirm each one's source, license and whether it is a scan or modelled, then render them in Sylva's renderer under the same light and camera.
- Fixed views for every species: 0.5 m, 3 m, whole plant, 50 m and 300 m; front-lit, back-lit and overcast; from the side, below and above.

### B. Close-up quality
- **Leaves:** outlines that follow the species' true shape, three orders of veins, thickness, natural curl, visible petioles, distinct upper and lower surfaces, and believable light through the blade. Add age, blemish, insect and dieback variation. Regain the oak's rounded lobes without returning to the old triangle count.
- **Bark:** at least 10 pixels per centimetre on hero trunks at 4K, with no visible tiling over 8 m of trunk and no seams or streaks. It must change correctly from root to trunk to twig, and with age.
- **Small plants:** each surface type gets its own material treatment: waxy bloom on succulents, translucent petals, moist gills, matte moss, dry grass tips. None may read as plastic.
- **Joins:** branches, roots, petioles, flowers and fruit connect without gaps, creases, texture swirls or floating parts. Bark meshes are closed, with no non-manifold edges.

### C. Growth that is botanically true
- Dimensions and proportions fall within published ranges across 100 seeds per species.
- Age runs from seedling to veteran, changing structure rather than scale.
- Growing conditions: open field, forest interior, edge, windswept, slope, browsed, pollarded, coppiced, clipped.
- Seasons run continuously through bud, leaf-out, flower, fruit, autumn colour, leaf fall and dormancy, with timing set per species.
- Make `weber_penn` real, or remove it.

### D. Generality
- Replace species-name branches with recipe parameters. Nothing outside recipes, the species registry and tests may depend on a species' name.
- Break `families.rs` into reusable parts (stem, leaf, frond, flower, fruit, spine, cap, plume) that recipes combine.
- Leaf outlines, venation, flowers, fruit and bark are described by data, with an option to supply an image mask or a scanned texture set.
- Recipes have a JSON Schema, generated reference docs, clear errors and a version number with automatic migration.

### E. Breadth
Reach at least **150 passing species, 60 of them trees**, covering every cell that nature fills in this table:

| Biome | Canopy | Understory and shrubs | Ground, vines, water and dead |
|---|---|---|---|
| Temperate broadleaf | beech, ash, sycamore, linden, elm | hazel, hawthorn, holly, elder | bluebell, nettle, bramble, ivy, leaf litter |
| Boreal and alpine | fir, larch, aspen, mountain pine | juniper, dwarf birch, blueberry | cushion plants, lichen, bog moss |
| Mediterranean and dry | cork oak, stone pine, eucalyptus, acacia, baobab | rosemary, broom, oleander | aloe, prickly pear, dry grasses |
| Tropical | kapok, banyan, mango, banana, mangrove | monstera, ginger, philodendron | lianas, orchids, bromeliads |
| Wetland, river and coast | alder, poplar, bald cypress | willow scrub, dogwood | reeds, cattail, lilies, dune grass, kelp |
| Grassland, farm and garden | orchard and blossom trees, street trees | hedges, roses, hydrangea | meadow flowers, corn, rice, vegetables, weeds |
| Fantasy and stylized | giant, twisted, crystalline and alien trees | glowing shrubs | giant fungi, alien ground cover |

Also produce **parts for level building**: ground-cover patches that tile, leaf piles, loose branches, stumps, roots, logs and bark pieces.

### F. Variety
- Seeds of one species differ clearly but remain recognisable as that species.
- A forest of 200 trees made from 8 variants shows no obvious repeats from eye level or from above.
- Offer named presets within a species, such as "old field oak" and "young forest oak".

### G. LODs, impostors and Nanite
- Make `lodcheck` strict: tolerances apply to each view separately, over 3 seeds, every season and 6 sun directions, with silhouette overlap reported per level. Every species has all five rows or a stated reason why not. Then make every row pass.
- Measure the switch itself: render a camera moving through every transition, with crossfade. The largest frame-to-frame change during a switch is at most twice the change in ordinary frames of the same move.
- Impostors hold up from every angle, including above, under at least 6 sun directions, in every season and with shadows. Close views do not ghost.
- Measure overdraw for card LODs, report it per level, and keep lowering it.
- Grass and ground cover get patch-level LODs and a density fade with no visible edge.
- On the Nanite path, lower stored triangles, parts and instances where nothing visible is lost.

### H. Wind and interaction
- Wind has layers: trunk sway, branch sway, twig and leaf flutter. Stiffness comes from thickness and length, and all LODs move together.
- Ship working shader code for MAGE (WGSL), Bevy, Unreal and Unity, plus a plain description of the data.
- Verify by rendering 5-second clips in calm, breezy and stormy wind. No tearing, stretching, sliding roots or detached leaves.
- Provide game states: stump, felled trunk and branches for chopping (`wilds` already fells trees, so match what it needs), plus broken, burnt, dead, harvested, snowy and wet. Add bend data for characters walking through grass.

### I. Delivery
- **glTF/GLB** with LODs, instancing, tangents, translucency and wind data, plus a documented fallback for viewers without the extensions. Validate with the Khronos validator.
- **Textures** in KTX2 as well as PNG, with sizes chosen by plant size, and shared atlases across a pack.
- **Collision:** capsules or convex hulls for trunks and large branches; none for grass.
- **Packs:** `sylva pack biome.toml` builds a set of species, ages and seeds in one go, rebuilds only what changed, and records density, spacing and habitat hints for scattering tools.
- **A versioned contract:** raise `schema_version` for each breaking change, document it, and test old readers against it.
- Keep USD export passing `usdchecker`, and test its import in Blender.

### J. Authoring
- Studio: every recipe field editable, a preview that keeps up while dragging, reference photo beside the plant, side-by-side comparison, LOD and wind preview, undo, and only measured values in its status panel.
- `sylva new <name> --from <species>`, a live-reloading `sylva watch`, and a guide that takes a newcomer from nothing to an exported plant.
- MCP tools that let an AI agent create, render, compare and revise a species without help.

### K. Speed and engineering
- Report the time and memory for geometry, LODs, impostors and packs. Fix whatever makes iterating slow.
- Split oversized files along natural seams, as you touch them. Keep the build free of warnings.
- Run build, tests, lints and `sylva verify --quick` on this machine before every push. No GitHub Actions or other hosted jobs unless I ask for them. Add the MIT and Apache-2.0 license files that `Cargo.toml` names, and keep the README true.

## 6. How to iterate

**Order.** Finish each milestone's gates (section 7) before starting the next.

1. **M1, truth** (gates 1–3): `sylva verify`, defect-injection tests, reference library for the M2 species. Record the baseline.
2. **M2, six exemplars at final quality** (4–9 and 20 for these six): English oak, Norway spruce, saguaro, sword fern, meadow grass, fly agaric. This proves the bar can be reached before scaling up.
3. **M3, delivery** (13 for the exemplars, 14, 15): glTF, collision, KTX2 and wind, working in MAGE, Bevy and Blender.
4. **M4, generality** (10, 12, and 4–9 and 20 for all 34 existing species): remove special cases and build the parts system.
5. **M5, breadth** (11, 21, and 13 for a full biome pack): 60 species, then 150, with ages and game states.
6. **M6, authoring and polish** (16–19): studio, guide, MCP, performance.
7. **M7, final acceptance:** every gate again, from a fresh clone.

If a gate is still red after two fundamentally different methods, you may start the next milestone, but list that gate first in every status message and retry it at the end of each milestone. Breadth may not start while any exemplar fails gates 4–9 or 20.

### Plan to 1.0

1.0 is M1 to M7 with 60 species, about three for each of the 21 cells in the breadth table (decided 23 December 2026). Version 2 is then only "add more", toward 150: so by 1.0 a new species must need a recipe and nothing else (gates 10 and 12), with no change to code, checks or importers. For 1.0, read gate 11 as 60 species, 20 of them trees.

| Step | Work | Done when |
|---|---|---|
| 1 | Finish the exemplar shapes the first blind review faulted; no other species | Gates 4 and 5 pass on the six, triangle counts logged |
| 2 | Commit, then a second blind review. Fix what a majority names, repeat | Gates 7, 9 and 20 pass; gate 8 passes or has had two different methods |
| 3 | Detail levels of the five exemplars that fail, one full measurement a round | Gate 6 passes or has had two different methods |
| 4 | Gate 3 on all 34, baseline scorecard, fresh-clone run | M1 and M2 reported in the artifact |
| 5 | glTF with LODs, instances and wind data; collision; KTX2; versioned manifest | Khronos validator clean for the six |
| 6 | Wind measured in motion; import tests in Blender, Bevy and a copy of MAGE; one-command tests for Unreal and Unity | Gates 13 and 15 for the six; gate 14 passes for Unreal, and for Unity or says NOT RUN |
| 7 | Take species names out of the code; split `families.rs` into parts that recipes combine | Gate 12 |
| 8 | Bring the other 28 species to the bar, one family at a time, weakest first | Gates 4 to 9 and 20 for all 34 |
| 9 | A fresh agent makes 10 species from the docs alone | Gate 10 |
| 10 | New species, one biome at a time, each biome shipped as a pack | Gate 11 at 60 species, gates 13 and 21 for one pack |
| 11 | Studio, guide, MCP, honest docs, speed report | Gates 16 to 19 |
| 12 | Everything again from a fresh clone | The final report |

**Working unattended.** Keep to these when I am away:
- Work on the current branch, commit and push at every green step, and update the artifact at least once a step.
- A gate that is red after two fundamentally different methods goes to the top of the status page, and work moves to the next step that does not depend on it. Never loosen the gate.
- Collect questions for me on the status page under "Needs you", with a recommendation for each, and carry on with whatever does not depend on them.
- Install nothing, delete nothing I made, and change no other project.

**Each round**
1. Run `sylva verify` and look at the renders. Choose the defect that most hurts someone using the plant in a game, not the easiest one.
2. State what you expect the fix to change, and how you will tell.
3. Fix the cause, not the one species where you noticed it.
4. Re-render and compare with the previous version and the reference. Check at least three other species for damage.
5. Run the relevant gates, commit, and add a line to `quality/LOG.md`: what changed, numbers before and after, what got worse.

If three attempts with one method fail, write down what you learned and switch to a fundamentally different one.

**Blind review.** Use fresh reviewer agents that have not seen the code, your notes or earlier results. Reviewers judge pictures; they never give scores out of ten. They answer:
- *Which is better?* New against previous version.
- *Which one was not made by Sylva?* Sylva against a CC0 plant of the same type.
- *What is this?* Name the plant.
- *What is wrong here?* List visible defects, worst first.

To keep reviews honest:
- A script picks species, seeds, views and order from the commit hash, using fixed prompts stored in the repo. Captions are cropped out.
- At least three reviewers answer each question. Images are shown large enough to judge.
- Every batch hides control images: renders from commit `febed74` and images with a planted defect. If reviewers miss more than 20% of them, the batch is void.
- Log every review started, including abandoned ones. The latest complete batch counts, and a batch may be repeated only after a code change.
- Keep raw answers, image order, hashes and downscaled copies of the images in `quality/reviews/`.

**My review.** At the end of each milestone, update the "Sylva render review" artifact with fresh renders, before-and-after pairs, the scorecard and a "what still looks wrong" section. Do not wait for me, but my feedback outranks every gate.

## 7. Scorecard

Every row must pass on a fresh clone after `sylva verify --setup`. MISSING and NOT RUN are not passes. Two exceptions: gate 14 may say NOT RUN, and gate 13 may say PASS WITH PATCH.

| # | Gate | Passes when |
|---|---|---|
| 1 | Checks are real | Every automated check catches a defect just past its limit and accepts one just inside it, on at least 3 species |
| 2 | Tests and lints | All pass with no warnings, including `sylva-py`; the test count never falls without a logged reason |
| 3 | Repeatable | Hashes of all exported files match across 3 separate processes, and across 1 and 10 threads, for every species |
| 4 | Geometry | Normals agree with winding; no degenerate triangles, floating parts or non-manifold bark |
| 5 | Botany and variety | At least 95 of 100 seeds fall inside all of the species' ranges. The middle 90% of seeds spans at least a quarter of each range. Shown 8 seeds, reviewers call no two the same plant and agree they are one species |
| 6 | LODs and impostors | Every strict `lodcheck` row and every camera-move test passes |
| 7 | Recognisable | From whole-plant views, at least 90% of all answers name the species or its genus (family for grasses, mosses and fungi), and at least 2 of 3 reviewers do so for every species. Fantasy plants are matched to their brief from five options |
| 8 | Against the yardstick | Matched pairs only: sword fern with `fern_02`; young conifers with `fir_sapling` and `pine_sapling_small`; deadwood with `dead_tree_trunk`; a shrub with `shrub_03`; a broadleaf with `island_tree_02`. At least 30 judgements per pair, each from a different seed or view. The Poly Haven plant is picked out at most 60% of the time overall and 70% in any pair |
| 9 | Defects | No confirmed floating, torn, inverted or untextured part in any species. A second fresh reviewer checks each report with a close-up and mesh measurements; rejected reports stay in the log |
| 10 | Generality | A fresh agent, using only the docs and no Rust changes, writes 10 species drawn at random from unbuilt names in the breadth table; at least 8 pass gates 3–7, 9 and 20. Every attempt is reported |
| 11 | Breadth | At least 150 species and 60 trees pass gates 3–7, 9 and 20, and the counting rules below are met |
| 12 | No special cases | Changing any recipe's id, display name and file name to random text changes nothing in the output except those names. No code path serves only one recipe |
| 13 | MAGE, Bevy, Blender | The six exemplars and one full biome pack import with no manual step. The same plant, light and camera in Sylva and in the engine agree within 10% on coverage and 15% on brightness, and height matches the manifest within 1% |
| 14 | Unreal, Unity | The automated import test passes, or says NOT RUN because no editor is installed |
| 15 | Wind | Measured over 5 s at three wind speeds: roots move under 1 mm, no edge stretches more than 5%, attached parts stay within 1 mm of their parent, and LODs differ by under 1 pixel at their switch distance. Reviewers see no fault in frame strips |
| 16 | Generation speed | Time and memory are reported for every species, and none got slower without a logged reason |
| 17 | Authoring | A fresh agent with only the guide makes and exports a species, drawn as in gate 10, that passes gates 3–7, 9 and 20 |
| 18 | Honest docs | Every claim in the README, docs, badges and manifest is true and comes from, or names, its check |
| 19 | Nothing skipped | Every bullet in section 5 has a check or review in `quality/requirements.toml`, and all of them pass |
| 20 | Close-up | Shown the 0.5 m and 3 m views beside a reference photo, no majority of reviewers reports a plastic look, wrong leaf shape, streaks, seams or visible tiling, for any species |
| 21 | Runtime cost | Reported, with limits only once I set them: a MAGE scene and a Bevy scene, each with 2,000 trees, 10,000 shrubs and a dense grass field from one biome pack: frame time, draw calls, texture memory and download size at 1440p on this machine |

**Counting rules for gate 11.** A species is a distinct botanical species, or a fantasy design with its own brief. Cultivars, ages, presets, game states and level-building parts do not count. Trees are woody plants over 5 m tall when mature, plus palms. Every plant named in the table is included, each cell has at least 4 species, and no genus supplies more than 4. Shown whole plant, leaf and bark, reviewers can tell apart any two species of one genus.

## 8. Final report

Lead with whether I can use Sylva as my only flora tool today, and for what I still could not. Then give the full scorecard with anything NOT RUN or PASS WITH PATCH at the top, the weakest five species with pictures, anything that got worse along the way, and the commands to reproduce every result.
