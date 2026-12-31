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

## 2. Where things stand (27 December 2026)

Confirm these before relying on them. If one is wrong, correct it here.

**Works**
- 533 recipes in 11 families, 56 of them grown as trees without counting palms; most are first versions of 24 and 25 December. Same input gives identical files (gate 3, last on 05a5095, with the six exemplars).
- LOD0–3 for every species, and a hemi-octahedral impostor for those of 2.5 m and more.
- USD, glTF, collision capsules, compressed textures (`--ktx2`) and wind data are exported, described by `docs/05-delivery-contract.md` at `schema_version` 2.4.
- Full plants of the six exemplars match Sylva's pictures in Blender. All six were photographed in Unreal; oak, spruce, fern and grass sway there.
- No code names a species; a test looks for it.
- `sylva new`, `sylva watch`, `sylva speed` and [a guide](guide.md).

**Broken or weak**
- Gate 6: the owner accepted the exemplars' levels from pictures on 23 December 2026. From all 85 views (27 December) fly agaric and saguaro hold; fern, spruce, grass and the oak's last levels are up to 25% too dark in some views against the sun. All changes of level pass. Ivy was not looked at again.
- Gate 4: 530 of 533 species clean, one plant of each. Of the 60 main species 56 are clean on 36 plants each (several runs on 26 December, not all on the same commit); the olive, the sunflower, the twisted hollow tree and the world tree each have a fault on 1 of 36. See `quality/KNOWN_FLAWS.md`.
- Gate 15: leaves of oak and spruce shift by 1.5 and 1.1 pixels at a change of level (limit 1). Palms are worst among the others.
- Gate 20 fails narrowly: 2, 1 and 2 of 18 pictures in the last three batches (27 December 2026), after a pass on the 26th.
- Detail levels of oak, spruce, fern and saguaro have 0.83 to 1.28 times the right brightness in Blender, depending on the side.
- In Bevy plants stand still. In Unity the far detail levels are too bright in direct sun. No engine has drawn the compressed textures. In Unreal the impostor stands still, and conifers sway only near by.
- Species without a scan look simpler from close by.
- A new way of growing needs Rust; most forms can be described in a recipe.
- `nanite_alpha_masked_triangles: 0` in the manifest is fixed text. It is true by construction, but nothing counts.
- A 4K oak export takes over 100 MB on disk.

**Lessons from the first 37 rounds.** The earlier agent scored its own work with four critic personas and finished at 7.25/10 while impostors were never rendered, LODs were never compared with their source, about 20 species had triangles facing the wrong way, leaf textures were upside down, and two "PASS" badges were hard-coded. The preview shader hid several of these. **Self-awarded scores are not evidence.**

## 3. Who uses the output

In priority order:

| Consumer | Where | Status on this machine |
|---|---|---|
| **Blender 5.1.1** | `/Applications/Blender.app` | Can be tested headless with `--background --python` |
| **Unreal 5.7** | `/Users/rje/src/unreal/package_test` | 5.7.4 installed 23 December 2026. Runs Python and draws pictures without a window (`-RenderOffscreen -ExecCmds="py script.py"`) |
| **Unity 6000.7.1f1** | `/Applications/Unity/Hub/Editor` | Installed 27 December 2026. Imports and draws without a window (`engines/unity/check.py`) |

For Unreal and Unity, build the importer, materials and an automated import test that runs with one command. Until an editor has run it, report the result as **NOT RUN**, never as a pass.

Unreal: `engines/unreal/sylva_import.py` saves a plant in the project with materials, Nanite, collision, impostor and wind (24 December 2026). `engines/unreal/check.py` tests the import in one command. It does not import the detail levels.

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
1. Work on a branch. Make small commits with a clear message and push them to `origin`. Merge to `main` only when every previously passing gate still passes. Never force-push, and never make the repository public.
2. Free disk space on this machine swings widely and has been as low as 1 GB. Run `df -h /System/Volumes/Data` before large builds or exports, always leave at least 10 GB free, keep generated files out of git, and clean up only what you created. `target`, `out`, `exports` and `renders` hold nearly 5 GB; ask before deleting anything there that you did not make.
3. Treat `mage`, `souls` and other projects as read-only. `mage` has a lot of uncommitted work, including the current Sylva importer, so a `git clone` would test the wrong code. Copy its working tree without `target` into your scratch folder and record its commit and a hash of its uncommitted changes. If it needs a change, give me a patch file and report the gate as **PASS WITH PATCH**.
4. This is a 10-core M4 with 16 GB of memory. Keep parallel work within that.
5. Use only CC0 or similarly permissive material in anything shipped, and record its source and license in `quality/SOURCES.md`. Reference photos stay out of git; store the link, license, file hash and what it shows.
6. Keep my name, email, paths and project names out of requests to outside services.

## 5. The work

### A. Measurement
- Add `sylva verify`: one command that runs every gate, prints the scorecard and writes `quality/scorecard.json`. A `--quick` mode finishes in about a minute. `sylva verify --setup` finds or fetches every outside input listed in `quality/inputs.toml` (scans, photos, validators, engine copies) and checks its hash. An input that is absent reports **MISSING**, which is not a pass.
- Keep `quality/KNOWN_FLAWS.md`: what is wrong and shipped anyway, one line each.
- Build a reference library: for each species, at least 5 photos (whole plant, bark, leaf, branching, season) and published ranges, with sources, for at least four traits that suit its form. For an oak that means height, crown width, trunk diameter and leaf length; for a mushroom, cap width, stem height, stem width and gill spacing. Fantasy plants and deadwood use a written design brief with ranges, committed before the recipe.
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
- Ship working shader code for Unreal and Unity, plus a plain description of the data.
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
- A command line and instructions that let an AI agent create, render, compare and revise a species without help.

### K. Speed and engineering
- Report the time and memory for geometry, LODs, impostors and packs. Fix whatever makes iterating slow.
- Split oversized files along natural seams, as you touch them. Keep the build free of warnings.
- Run build, tests, lints and `sylva verify --quick` on this machine before every push. No GitHub Actions or other hosted jobs unless I ask for them. The one there is (27 December 2026) builds the downloads, only when a release is published. Add the MIT and Apache-2.0 license files that `Cargo.toml` names, and keep the README true.

## 6. How to iterate

**Order.** Finish each milestone's gates (section 7) before starting the next.

1. **M1, truth** (gates 1–3): `sylva verify`, defect-injection tests, reference library for the M2 species. Record the baseline.
2. **M2, six exemplars at final quality** (4–7, 9 and 20 for these six): English oak, Norway spruce, saguaro, sword fern, meadow grass, fly agaric. This proves the bar can be reached before scaling up.
3. **M3, delivery** (13 for the exemplars, 14, 15): glTF, collision, KTX2 and wind, working in Unreal and Blender.
4. **M4, generality** (10, 12, and 4–7, 9 and 20 for all 34 existing species): remove special cases and build the parts system.
5. **M5, breadth** (11): 60 species, then 150, with ages and game states.
6. **M6, authoring and polish** (16–19): studio, guide, instructions for agents, performance.
7. **M7, final acceptance:** every gate again, from a fresh clone.

If a gate is still red after two fundamentally different methods, you may start the next milestone, but list that gate first in every status message and retry it at the end of each milestone. Breadth may not start while any exemplar fails gates 4–7, 9 or 20.

### Plan to 1.0

**Releases** (decided 27 December 2026): small and frequent, from 0.9.0 on. Each is a commit on `main` that passed the suite, tagged `v<version>`, with its flaws in `CHANGELOG.md`. A red gate does not hold up a release before 1.0.

1.0 is M1 to M7 with 60 species, about three for each of the 21 cells in the breadth table (decided 23 December 2026). Version 2 is then only "add more", toward 150: so by 1.0 a new species must need a recipe and nothing else (gates 10 and 12), with no change to code, checks or importers. For 1.0, read gate 11 as 60 species, 20 of them trees.

| Step | Work | Done when |
|---|---|---|
| 1 | Finish the exemplar shapes the first blind review faulted; no other species | Gates 4 and 5 pass on the six, triangle counts logged |
| 2 | Commit, then a second blind review. Fix what a majority names, repeat | Gates 7, 9 and 20 pass |
| 3 | Detail levels of the five exemplars that fail, one full measurement a round | Gate 6 passes or has had two different methods |
| 4 | Gate 3 on the six, baseline scorecard, fresh-clone run | M1 and M2 reported in the artifact |
| 5 | glTF with LODs, instances and wind data; collision; KTX2; versioned manifest | Khronos validator clean for the six |
| 6 | Wind measured in motion; import test in Blender; one-command tests for Unreal and Unity | Gates 13 and 15 for the six; gate 14 passes for Unreal, and for Unity or says NOT RUN |
| 7 | Take species names out of the code; split `families.rs` into parts that recipes combine | Gate 12 |
| 8 | Bring the other 28 species to the bar, one family at a time, weakest first | Gates 4 to 7, 9 and 20 for all 34 |
| 9 | A fresh agent makes 10 species from the docs alone | Gate 10 |
| 10 | New species, one biome at a time, each biome shipped as a pack | Gate 11 at 60 species |
| 11 | Studio, guide, honest docs, speed report | Gates 16 to 19 |
| 12 | Everything again from a fresh clone | The final report |

**Working unattended.** Keep to these when I am away:
- Work on the current branch, commit and push at every green step, and update the artifact at least once a step.
- A gate that is red after two fundamentally different methods goes to the top of the status page, and work moves to the next step that does not depend on it.
- I am not a gate (24 December 2026). Checks and fresh reviewer agents decide what is good enough; flaws a player would not notice go into `quality/KNOWN_FLAWS.md`. "Needs you" on the status page is only for what nobody else can do, such as installing something or deleting my files.
- Install nothing, delete nothing I made, and change no other project.

**Testing** (the owner's orders of 26 and 27 December 2026, after full checks had eaten most of a week)
- Recipe, page or docs changed: no test suite. Look at the picture, and see that the recipe loads and builds. Then push.
- Code changed: only the tests of the crates it touches, without `states`, and a picture of two or three plants it affects. Under 2 minutes. Build with `--profile quick`. Then push.
- Before a release: the whole suite once, `cargo test --profile quick --workspace --lib --bins --tests`. Tests that grow plants take two of each kind (`load_kinds`); `SYLVA_ALL=1` takes all.
- Engines (gates 13 and 14): pictures side by side decide. Percentages only show where to look, and none of them fails a plant.
- Full gates (all seeds, all 60 plants): once, at 1.0. A milestone closes when its gates pass on a sample. A gate that has passed is not run again unless the code it covers changed.
- One heavy job at a time. Any check that takes over 10 minutes is a bug: make it faster or make its sample smaller before running it again.
- After a change to a rule, check only the plants the rule can touch, the worst first, one per call so that each result is kept, and stop after 6 minutes. All 60 main plants are measured only when a milestone asks for it.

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
- Keep raw answers, image order and hashes in `quality/reviews/`, and downscaled copies of the images in the private repository `sylva-eval`.

**My review.** At the end of each milestone, update the "Sylva render review" artifact with fresh renders, before-and-after pairs, the scorecard and a "what still looks wrong" section. Do not wait for me, but my feedback outranks every gate.

## 7. Scorecard

Every row must pass on a fresh clone after `sylva verify --setup`. MISSING and NOT RUN are not passes. One exception: gate 14 may say NOT RUN. Gates 8, 19 and 21 were dropped. Add no gate that I did not ask for.

| # | Gate | Passes when |
|---|---|---|
| 1 | Checks are real | Every automated check catches a defect just past its limit and accepts one just inside it, on at least 3 species |
| 2 | Tests and lints | All pass with no warnings, including `sylva-py`; a test may be skipped only for a flaw listed in `quality/KNOWN_FLAWS.md`; the test count never falls without a logged reason |
| 3 | Repeatable | Hashes of all exported files of the six exemplars match between two processes, one with 1 thread and one with 10. Run when a milestone closes, not while working |
| 4 | Geometry | No degenerate triangles, holes or non-manifold bark. Forgiven: up to 0.1% of the triangles facing the wrong way, five loose pieces, and gaps up to 1 cm (1 mm on plants under a metre) |
| 5 | Botany and variety | At least 95 of 100 seeds fall inside all of the species' ranges. The middle 90% of seeds spans at least a quarter of each range. Shown 8 seeds, reviewers call no two the same plant and agree they are one species |
| 6 | LODs and impostors | Every camera-move test passes, and no level has more views outside the limits than the version last accepted, or than a quarter of them for a plant that has none |
| 7 | Recognisable | From whole-plant views, at least 90% of all answers name the species or its genus (family for grasses, mosses and fungi), and at least 2 of 3 reviewers do so for every species. Fantasy plants are matched to their brief from five options |
| 8 | Dropped | Was a blind comparison with artists' models. I stopped it on 23 December 2026: diminishing returns |
| 9 | Defects | No confirmed floating, torn, inverted or untextured part in any species. A second fresh reviewer checks each report with a close-up and mesh measurements; rejected reports stay in the log |
| 10 | Generality | A fresh agent, using only the docs and no Rust changes, writes 10 species drawn at random from unbuilt names in the breadth table; at least 8 are recognisable, pass gate 4 and export. Every attempt is reported |
| 11 | Breadth | At least 150 species and 60 trees pass gate 4 and a reviewer agent's look at their picture; fresh reviewers check a sample of them for gates 7 and 9; the counting rules below are met |
| 12 | No special cases | Changing any recipe's id, display name and file name to random text changes nothing in the output except those names. No code path serves only one recipe |
| 13 | glTF in Blender | The exported glTF is valid, and the six exemplars import into Blender with no manual step. Side by side, in the same light and from the same camera, it looks like the same plant; coverage and brightness only show where to look. Height matches the manifest within 1% |
| 14 | Unreal, Unity | The automated import test passes, with the height within 1% or 1 cm, whichever is more, or says NOT RUN because no editor is installed |
| 15 | Wind | Measured over 5 s at three wind speeds: roots move under 1 mm, no edge stretches more than 5%, attached parts stay within 2 pixels of their parent at the distance where the level is used, and LODs differ by under 1 pixel at their switch distance. Reviewers see no fault in frame strips |
| 16 | Generation speed | Time and memory are reported for every species, and none got slower without a logged reason |
| 17 | Authoring | A fresh agent with only the guide makes and exports a species, drawn as in gate 10, that is recognisable, passes gate 4 and exports |
| 18 | Honest docs | Every claim in the README, docs, badges and manifest is true and comes from, or names, its check |
| 19 | Dropped | Was a check for every line of section 5. `quality/KNOWN_FLAWS.md` lists what is wrong instead |
| 20 | Close-up | Shown the 0.5 m and 3 m views beside a reference photo, a majority of reviewer agents names no plastic look, wrong leaf shape, streaks, seams or tiling that a fresh second reviewer says a player would notice. The second reviewer gets the planted faults too, unmarked, and does not count if one of them passes as harmless |
| 21 | Dropped | Was a MAGE scene and a Bevy scene, which I never asked for |

**Counting rules for gate 11.** A species is a distinct botanical species, or a fantasy design with its own brief. Cultivars, ages, presets, game states and level-building parts do not count. Trees are woody plants over 5 m tall when mature, plus palms. Every plant named in the table is included, each cell has at least 4 species, and no genus supplies more than 4. Shown whole plant, leaf and bark, reviewers can tell apart any two species of one genus.

## 8. Final report

Lead with whether I can use Sylva as my only flora tool today, and for what I still could not. Then give the full scorecard with anything NOT RUN or PASS WITH PATCH at the top, the weakest five species with pictures, anything that got worse along the way, and the commands to reproduce every result.
