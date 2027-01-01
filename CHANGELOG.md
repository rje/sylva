# Changelog

Versions are small and frequent. A release is a commit on `main` that passed the test suite, with what is still wrong written
down here and in [quality/KNOWN_FLAWS.md](quality/KNOWN_FLAWS.md). It does not wait for every gate.
The same version, recipe and seed give the same files (since 0.9.2 detail levels and impostors also depend on the GPU, see there). A release that changes what a recipe grows into says so here.

## 1.6.1 (1 January 2027)

**Leaves and needles keep their shape in the browser.** Up to now [the page](https://rje.github.io/sylva/grow.html) drew one simplified version of a tree, and close up its
leaves were shards and its needles flakes. Now it has every twig in full and in up to four coarser versions, and draws each as fine as its size on your
screen calls for. While you turn a plant it draws fewer triangles, and when you stop it takes the time for a finer picture.

- **All 563 plants and stones are in one list** on that page, by group and with pictures. Typing searches it, also by Latin name.
- **Finer surfaces there:** a plant appears with small pictures first and then gets larger ones, stones up to 2048 pixels instead of 512.
- **The mossy boulder is made anew:** speckled granite split by two joints, crusts of lichen, and moss of real shoots on thick cushions. Before, it was
  smooth with green paint. It has 690,000 triangles where all shoots are drawn, and 37,000 in its first detail level. **The same seed gives another stone than before.**

## 1.6.0 (31 December 2026)

**Grow a plant in the browser:** [rje.github.io/sylva/grow.html](https://rje.github.io/sylva/grow.html). Pick any of the 563 plants and stones, turn it
around, try other seeds, ages and seasons, or change the text of its recipe and grow that. Nothing to install: it is Sylva itself, compiled to
WebAssembly, and nothing leaves your computer. The page fetches 5 MB once. Half of the plants take about half a second there, large trees 2 to 8, and the heaviest stones longer: the basalt columns took 32 seconds.
Large trees are drawn with fewer and simpler leaves than an export has. The page also shows the command that makes the same plant for an engine.

- **Stone is made two to four times faster.** The limestone cliff was made in 5.1 seconds and now takes 1.5, the slate outcrop went from 10.1
  to 4.2, sea stack, arch, hoodoo and stalagmites take less than half as long. The rock was made twice, once for its shape and once more for its
  picture, and its depth was worked out in every cell, also far inside and far outside. Shapes stay the same to within a few millimetres on a
  cliff of 75 metres.

## 1.5.1 (31 December 2026)

**15 more plants**, their sizes from published sources and freely licensed photos (`quality/species/`). First versions:

- **In and by water:** eelgrass, bull kelp, sea lettuce, water lettuce, common duckweed.
- **Climbers:** Virginia creeper (crimson in autumn), trumpet vine, traveller's joy (silver seed heads through winter).
- **Ferns and small ground plants:** male fern, common polypody, common liverwort, biting stonecrop.
- **Cycads:** cardboard palm, Eastern Cape blue cycad.
- **Spanish moss.** It hangs from a point at its own `height`; move it up to the limb that bears it.

Nothing else has changed above the ground. Under it, a few triangles on the feet of `bladder_wrack` and `royal_fern` faced inward; all 563 are now checked for that.

## 1.5.0 (31 December 2026)

- **15 natural things besides the plants:** mossy boulder, limestone cliff, sandstone arch, hoodoo, sea stack, basalt columns, slate outcrop, river stones, scree, stalagmites, drystone wall, termite mound, brain coral, staghorn coral and driftwood. Recipes like any other, in the new families `rock` and `coral`. Sizes are typical ones, not measured on real examples. The shared group `stone_skin` gives your own solids the same surface.
- **`sylva scene FILE`** draws a whole place: plants, stones and a ground from one short file, placed by hand or strewn by a formula, under one sun, with shadows on each other, haze and clouds. `sylva guide scene` explains it, and `scenes/meadow` is a full example.
- **Looks, tried on a whole landscape:** crowns that narrow, such as a spruce, are made of tiers and no longer of a few fat clumps. Ferns keep their fronds. Flat faces are larger on stones. Ink lines no longer fill ground that runs away from the eye. `low_poly`, `inked_cartoon` and `watercolour` have clearer colours and a bluer sky, and watercolour gathers leaves into soft clumps. `haze` in `[light]` is new; only scenes use it.

## 1.4.1 (31 December 2026)

An AI agent built 20 m of oak wood with 1.4.0 alone. These are the faults it found.

- **Limbs no longer start in mid-air.** The detail levels drew a crooked limb as a few straight pieces, while its side limbs started where it really was, up to 30 cm beside them on an old oak. Each piece now stays within the limb's thickness. The wood of all four levels of branched plants is a little different. Of seven trees and shrubs, most have about as many triangles as before; the most growth is in `LOD1` of that oak, 10,300 instead of 7,200.
- **Rocks, logs and ground are solid.** Every thing with `solver = "prop"` or `"deadwood"` had two upright capsules in its middle. Now the manifest names the detail level whose surface is solid, `collision_mesh` (schema 2.6), and the importers for Unreal and Unity use it. Not tested in an engine.
- **A `sheet` with `columns` or `cuts` faces the same way as one without.** It was inside out. On leaves that did not show, since they are drawn from both sides; as ground it was black.
- **`--levels-only`** for `build` and `pack` writes glTF with the detail levels and nothing else.
- The guide has a chapter on building a place from many exports, and a whole file to start a stone from.

Shapes at full detail are the same as in 1.4.0. Big leaves come out up to 1% brighter in Sylva's pictures, since the sky's light is now taken on their upper side.

## 1.4.0 (31 December 2026)

An agent, or you, can match a photo or an art style with nothing but the installed program.

- **`sylva guide`**: the instructions are in the program. Topics for matching a photo, making a leaf, a bark and an art style, and a reference of every block of a graph, every input and everything a formula may say. `sylva guide skill` prints a skill file for AI agents.
- **Looks**: one small file restyles any plant, `--look NAME_OR_FILE`. It repaints the plant's own colours, makes leaves larger or gathers them into clumps, gives everything flat faces, and says how light falls. Four come along: `painted_anime`, `low_poly`, `inked_cartoon`, `watercolour`. Detail levels, the far stand-in, packs and exports follow; the light is a wish to the engine's shader, `look_light` in the manifest (schema 2.5), with a shader to copy in [docs/looks.md](docs/looks.md). `sylva looks` lists and prints them. `--style` still works but is hidden: it hardly showed.
- **`sylva compare FILE photo.jpg`**: the photo and the plant beside each other. `--fit` says where the plant stands in the photo: yours is then drawn as high, from eye level, and the command says how wide each is. `--light overcast` is a real dull day now, without shadows.
- **`sylva colour photo.jpg 0.4,0.6`**: the colour at a place as a recipe wants it, or the main colours of a picture. `--white` takes the light out of a photo.
- **`sylva find WORD...`** finds plants to start from by what their recipes say, such as `sylva find heart leaves` or `sylva find pod`. **`sylva recipe NAME`** prints one. `sylva views` without a plant lists the views, `sylva verify` works in any folder, and `sylva new` no longer copies the description of the old plant.
- A tree whose graph has no `sweep` with `join = true`, or another plant that has one, is refused with the reason. Before, the first stopped with a crash and the second came out empty. A value in `[nodes]` that a range of the same name in `[individuals]` hides gets a warning.
- A value that no formula reads gets a warning, with the name that was probably meant: `drop` in a leaf that knows `droop` did nothing, without a word. 679 such lines are gone from the built-in recipes. `sylva watch` also prints how wide the plant came out.
- `sylva verify` no longer calls pods and catkins loose that hang from a tree's leafy twigs, and with `--gates` it prints only the checks you asked for.
- Fixed: `sylva shared | head` ended with a crash.

Tested by an AI agent that had only the program, five photos and two prints: it made a southern catalpa and a woodblock style, and kept a diary of what went wrong, which is where much of this list comes from.

Built-in plants are the same as in 1.3.4, compared on 28 of them.

## 1.3.4 (30 December 2026)

- **Flat cards no longer stretch where a shoot arches.** At the detail levels, a card that lies across a strongly bent shoot had its corners held far apart on it and was pulled long in the most extreme wind. Now its corners are held closer together. The wisteria stretches by 8.2% instead of 18.6% (1.1: 7.6%), the fan palm by 5.1% instead of 12.2% (1.1: 23%).

Checked on 19 of the 60 main plants, those that stretched most; the bilberry improves a little too, and the other 16 measure the same as before. Shapes and pictures are the same.

## 1.3.3 (30 December 2026)

- **Stalks that lean are bent along their own line again.** Since they became graphs, green stalks that stand turned and carry something were held by a line that lay beside them, up to their whole length away, so parts of them stretched and shifted in strong wind. 44 plants had it: papaya, royal and walking palm, lotus, the water lilies, hops, cucumber, pea, beans and other climbers. Over 41 of them the typical stretch in the most extreme pose falls from 11.5% to 5.2%, and none stretches more than before.
- **No crash with very small textures.** With `--tex-res 128`, climbers with hundreds of cards, such as the runner bean, stopped the export. The atlas now grows until all cards fit.

Shapes and pictures are the same as in 1.3.2.

## 1.3.2 (30 December 2026)

- **Flat leaves bend like flat leaves again.** How firm a stalk or leaf is now comes from its real cross-section, over its weak side, as in 1.1; since 1.2.0 it came from the thickness of its line alone. Pineapple, tree euphorbia, welwitschia, snake plant and the nikau, sago starch and traveller's palms move more for it, most of them as in 1.1.
- **`static = true` now really means that nothing moves.** The forest floor litter still stirred. Agave and echeveria have it now, because their thick leaves do not bend; the alien carpet lost it, because it is meant to move.

Shapes and pictures are the same as in 1.3.0.

## 1.3.1 (30 December 2026)

- **Green stems and leaves bend more easily than wood again.** That rule of 1.1 had been lost when the plants became graphs, so frond stalks and big leaves were as stiff as branches. Sixteen plants move more now, much of the way back to 1.1: the banana, bird of paradise, tree philodendron, staghorn fern, tank bromeliad, snake plant, welwitschia, aloes and four palms among them.

Shapes and pictures are the same as in 1.3.0.

## 1.3.0 (30 December 2026)

- **Shared groups.** A recipe can start a part of its graph from one that many plants use, `shared = "netted_leaf"`, and change what it needs to: a number, an input or a block. There are 44, from bark and leaf pictures to twigs, cones, bunches and a stone wall; `sylva shared` lists them, and a folder `shared` next to your recipe holds your own. The built-in recipes are a fifth shorter for it. The recipe in an export has everything filled in and needs no other file.
- **Wind:** the saguaro stands still again and keeps every limit, as in 1.1; since 1.2.0 it swayed like a reed. Carrot, beetroot, radish, onion, cabbage, stemless gentian and bird's nest fern move as in 1.1 again, and the chanterelle stands still.
- `sylva list-species` answers at once again; it had come to need a second.
- A name in a group that is called `shared` has this meaning now. A recipe of yours with a value of that name needs another.

Shapes and pictures are the same as in 1.2.5, but for the pattern of stones behind the four climbers and a few leaves of the red raspberry.

## 1.2.5 (30 December 2026)

- **The wall behind the four climbers no longer flickers.** Since 1.2.0 neighbouring stones lay up to 30 cm in each other with their faces at the same depth, which Sylva's own pictures do not show but Blender did, as dark noisy stones; any engine would have the same. Stones now end where the next begins, and each is a full box: its back and one side had been cut off at a slant.

English ivy, honeysuckle, Rangoon creeper and wisteria differ in their wall; all other plants are the same as in 1.2.4.

## 1.2.4 (30 December 2026)

- **Reeds, tulips and other clumps move in the wind again.** The short base that holds their stems together counted as a trunk since they became graphs, and carried them as stiff rods. The tips of the common reed travelled 0.6 pixels, now 91 (1.1: 80); foxglove, cattail, leek, elephant ear and dozens more were the same.
- **Cards along a stem stretch less in extreme wind.** The açaí palm by at most 14% over 24 plants (36% in 1.2.3, 23% in 1.1), the fan palm by 12% (26%), lavender by 8% (12%; 4% in 1.1).

Shapes and textures are the same as in 1.2.3; the wind data of these plants and the far cards of palms and tufts differ.

## 1.2.3 (30 December 2026)

- **What a detail level leaves out stays out farther away.** A level that was just over its budget dropped a few parts, and the next one, made of cheaper cards, drew them again: fronds of the açaí palm vanished and came back. Its levels now move alike in the wind to within 1.4 pixels over 24 plants (75 in 1.2.2, 1.9 in 1.1).
- The wind check no longer takes what stands still for a part of the first stem. No limit changed.

The plants themselves are the same as from 1.2.1; far levels of some have fewer parts.

## 1.2.2 (30 December 2026)

- **Memory no longer grows without end.** Every set of bark and leaf pictures was kept until the program ended, and since 1.2.0 each change to a recipe makes a new set, so a long session in Studio or one run over many plants could fill the memory. The last four are kept now. Files are the same as from 1.2.1.

## 1.2.1 (30 December 2026)

What the change to graphs had cost, in looks and in time, is back. Plants grow a little differently than in 1.2.0 for the same seed.

- **What stands on the tip of a stem sits in it again.** Turned into graphs, 87 recipes had lost how deep: dragon tree, desert rose, Joshua tree and many others had branches on a flat stump.
- **Copies keep clear of each other across the whole plant.** `apart` counted only within one block. A copy without room is left out with all it carries; it may touch the one that carries it.
- **Prickly pear** is as open as in 1.1, shows its spines again and stores 92,000 triangles instead of 634,000 (1.1: 128,000). **Teddy bear cholla** spreads its arms again. The limbs of the **crystal tree** keep growing away from the trunk, and all of them start inside the one that carries them (475 loose parts in 36 plants, now none).
- **`points` stand on copies as well**, and `spacing` without `at` spreads them over a surface.
- **Wind.** A tuft of stalk bases is no rod that fronds hang on, and both sides of a leaf move as one: in the most extreme pose the sword fern stretches by 5.6% (28% in 1.2.0, 59% in 1.1) and its joints stay within 0.4 pixels (5.8 in 1.2.0).
  A body without a stem of its own stands still while others bend on it. At most 500 copies bend each on their own, as in 1.1: star moss had 18,644 rows of wind and has 231.
- **Four climbers export in about half the time.** The wall behind english ivy, honeysuckle, Rangoon creeper and wisteria counted as a stout body like that of a cactus, and was cut into thousands of small pictures. The ivy takes 64 billion cycles instead of 176 (1.1: 79), and its far levels match the plant.
- **A full export is about 5% less work than in 1.1**, over 20 of the 60 main plants (2K textures, KTX2, released builds). Single plants differ: the maple 7% less, the spruce 6% more, the echeveria 28% more (3 seconds).
- **Building the plant itself is half the work of 1.1**, over 532 plants together, and four fifths for the median plant. In 1.2.0 45 plants took more than twice as much as in 1.1, now it is two small ones (weeping fig and moss cushion, a tenth of a second each).

## 1.2.0 (30 December 2026)

Every plant is a graph of general operations now. **Every seed gives another plant than in 1.1, of the same kind, and recipes of your own that use the old tables need work** (see below); keep 1.1 for them if they are in use.

- **Recipes are graphs.** A `[nodes]` table builds a plant from general operations (line, sweep, sheet, points, copy, paint and others) and formulas. Names and inputs may still change in small ways; recipes carry a version and older graphs are upgraded as they are read.
  Design and results: [docs/plans/nodes.md](docs/plans/nodes.md).
  Noise, masks, curves and random values are blocks of the graph as well, and a block can measure another: how far it is, or how hollow.
- **Studio shows and edits graphs.** The Graph tab draws the blocks and wires of a recipe that has one; wires are drawn by hand, inputs typed, groups opened. What cannot be built is refused with the reason.
- **All 533 plants are graphs now.** Nothing else builds a plant: the tree solvers and all other builders are gone, with their tables (`[assembly]`, `[broadleaf]`, `[cane]`, `[conifer]`, `[crown]`, `[cushion]`, `[fern]`, `[forb]`, `[funnel]`, `[herb]`, `[palm]`, `[rosette]`, `[shrub]`, `[tussock]`, `[vine]`).
  A recipe of your own that has one is refused with a hint; it still builds with 1.1. The [guide](docs/guide.md) has a section on writing graphs.
- **Bark and leaf pictures are part of the graph.** Every recipe says in formulas how its bark and leaves look (`[nodes.bark_picture]`, `[nodes.leaf_picture]`), and the built-in bark and leaf painters are gone. Fifteen recipes use a scan for one or both.
  They look the same in kind, but no spot of bark is where it was. `flakes` is a new pattern (overlapping scales), `cells` in two dimensions may be taller than wide, and `paint` takes `open`: how much sky a spot sees.
- **So are the relief and colour of thick bark.** `displace` and `paint` now work on the joined bark of a tree: furrows, plates, the cracked foot of a birch, the change of colour up a pine, moss and weathering are formulas in `[nodes.bark]` of all 170 trees. The built-in bark styles are gone. The look is the same in kind.
- **And the foot of a trunk.** `radius` on that joined sweep says how wide the trunk is, all round and up: how it swells at the ground and the hollows that run up a yew or a redwood.
  `soft` is how wide the seam is where a limb leaves another, and `high` how far up trunk and limbs are one solid. Lines called `wall` are the upright walls of root of a kapok.
- **Things can be set into bark.** `points` spread over the joined bark of a tree, and copies with `fuse = true` become one with it, bend with it and know its colour (`under`). The curls of a birch, the strips of a gum tree and paperbark are made that way, and the knees of the bald cypress are plain copies. The tables `[collar]` and `[[bark.peel]]` are gone.
- **Scans are a block.** `image` reads the colour, slope or height of a scan inside a graph's picture, so a formula can tint it, mix it or lay something over it. `scan` in `[bark]` and `[foliage]` and `accent_scan` are gone. Flowers and fruits have a picture of their own, `to = "flesh"`, and `paint` takes `slope`.
- **Four new operations for solid things.** `blend` melts solids and skins into one, or cuts them out of each other. `fracture` breaks a solid into fitting pieces. `settle` lets copies fall and come to rest on each other. `coat` lays snow or moss on what faces up. `merge` takes `fuse`.
  A rock, a wall or a pile says `solver = "prop"`. Examples: [docs/plans/nodes](docs/plans/nodes).
- **Conifers are light again.** As graphs they had up to five times the triangles of 1.1; a needle is now a few triangles, as it was. Broad leaves keep their outline and lose the triangles inside that changed nothing.
- **Building the plant itself is a third less work than in 1.1**, over 532 plants together. A full export, with detail levels and impostor, is 8 to 16% more work for six trees that were measured (first given here as 19 to 23%, from a build that was not the released one). Memory is about the same. Ferns take half as long or less. The median plant takes 15% more, and 45 plants take more than twice as much, mostly small ones and trees with thick swollen trunks; the slowest plant is still made in a few seconds.
- **The same seed gives the same plant again, for every plant.** As graphs, 10 of 532 came out a little different each time (never in a release), because pieces shared between branches took the way of the branch that was made first. Each is made for one of fourteen ways now, so the flowers of a fuchsia really hang.
- **A stump keeps what stands beside it or grows below the saw.**
- **Recipes have version 6.** Settings that only the old builders and painters read are gone from `[growth]`, `[bark]` and `[foliage]`, such as `gnarl`, `crown_base`, `twig_length`, `leaf_shape`, `veins`, `style`, `displacement_amp`, `upper_transition_t`, `base_moss`, `root_flare`, `flutes`, `peel` and the whole of `[collar]`. Older recipes with a graph are upgraded as they are read.
  **A recipe of your own then has a plain smooth bark in one colour and leaves without veins**: copy the two pictures and `[nodes.bark]` from a recipe that comes with Sylva.
- **`--density` thins trees**: 0.1 to 1 is the share of twigs that stay. It no longer adds any, and other plants ignore it, as they have since they became graphs.
- **For users of the Rust crates:** `sylva_mesh::plant` replaces `grow_plant` and `mesh_plant`. `sylva list-species` no longer prints a table.
- **New in graphs:** *grow* (branches that grow toward points and thicken by what they carry), *reach* (wood that runs from feet to goals and forks on the way), *fit* (lines made as wide and high as asked), lines that start at points, canes that sway one by one, *bend* (a thing follows a line), groups that copy themselves (limbs on limbs), copies that keep apart or turn to the sky, sheets that are split at the edge, lines that reach a given height.
  What sways carries what sits on it, without a word in the graph. A graph can paint the picture of its leaves as well as that of its bark.
- **Hydrangeas show their florets.** Most of them were hidden inside the bare core of the flower head. Boxwood hedge, monstera and the rest look as before in kind; the monstera has deeper cuts and no more holes beside the midrib.
- **Walls and stems told to keep still do so.** The wall behind ivy or wisteria used to sway a little with the plant. To leave the wall out, write `support = 0` in `[nodes]`.
- **Fixed in graphs:** `sweep` ignored `panels = 2` written without brackets. The two sides of a thin sheet made by `sweep` crossed where it is bent, and its edges were shaded round. A cross-section of its own (`section`) did not know how thick its line is. `length()` of a direction measured only its first part; `points` on a skin with nothing but a `count` ignored it, or put all of them in one place. Now they scatter over the skin.
- **A misspelt name in `[individuals]` is reported again.** With graphs the warning never came.
- **Collision and sway follow a leaning trunk** in graphs too; before, the axis of such a plant stood upright. What a graph marks as `still` now stays so when it is merged with other things.
- **Trees draw faster than before their bark was a graph**, 2 to 20% less work on nine trees, with the same result to the last pixel. Formulas now run on many places at once.
- **Plants with a very large body are made up to six times faster**, such as the tree euphorbia: 20 s instead of two minutes. The others come out the same, by comparison of nine species.
- **These plants look the same in kind, but every seed gives another plant than before.** The variants `saguaro`, `amanita` and `rosette` (fern) are gone;
  a recipe of your own that uses one needs the `[nodes]` part of the matching recipe.

## 1.1.0 (28 December 2026)

- **Unity: plants sway in the wind.** Trunk, limbs, twigs and leaves move by the same formula as in Sylva and Unreal, at every detail level, with their shadows. Willow and conifers sway at any distance.
  Without setting anything there is a light wind; a *Sylva Wind* component sets speed and direction. Seven species were compared with Sylva in the same wind: the full plants match to 0.1% of their outline.
  **Import your plants again**: those from an older version stand still.

**Known to be wrong**: swaying plants write no motion vectors in Unity, so temporal anti-aliasing may smear them. Run on Metal only; the shaders also compile for Vulkan, OpenGL ES and Direct3D 11.

## 1.0.1 (28 December 2026)

- **Unreal: full crowns for stone pine, world tree, weeping willow, olive and Japanese maple.** Nanite dropped up to a quarter of their leaves from afar. All conifers, trees over 100 m and trees with
  several hundred small leaves on a twig now use voxels in the distance, as the spruce did. They sway only up to about their own height away; the guide says how to choose otherwise.
- **Unreal: the importer warns** when Nanite Foliage or Virtual Shadow Maps are off in your project. It changes no settings.
- **The world tree is green.** The undersides of its leaves were nearly white and showed through in Unreal and Unity. The recipe changed; its shape is the same.
- **Unity: needles and spines no longer cast shadows wider than themselves.** The full saguaro has the right brightness now; the full spruce went from much too dark to 1.27 times too bright.
- Exports with 4K textures, the default size of `sylva build`, take about 30% less processor time. The files are the same.

**Known to be wrong**, besides what 1.0.0 lists: in Unity the far detail levels are up to 1.5 times too bright in direct sun, and those of bamboo, birch and meadow grass get thin.

## 1.0.0 (27 December 2026)

The 60 main plants have now been drawn in Blender and in Unreal beside Sylva's own pictures. They match by eye, except the crowns of the world tree (thin, grey) and the stone pine
(too many cones) in Unreal, and the far level of pampas grass in Blender.

- **Unreal: conifers keep their needles.** The importer uses Nanite Foliage's voxels for them. Unreal does not move voxels with a material, so each part comes twice: triangles that sway
  up to about the tree's own height away, voxels that stand still beyond. The wind fades out before the change. Spruce and bald cypress now cover what they should (1.02 and 1.07; the spruce had 0.86).
  Leafy plants, palms and grasses keep triangles and sway at any distance. Switch on Nanite Foliage in the project's settings (`r.Nanite.Foliage=True`).
- **Unreal: a project that already has Sylva's materials can take a newer importer.** Renewing them in place left plants grey.
- The Unreal check reports a plant whose material does not compile. It used to pass it.
- Blender: detail levels of oak, spruce, fern and saguaro are at 0.83 to 1.28 times the right brightness; they were up to 1.35 times too bright.

**Known to be wrong**: some of the project's own checks still fail, for reasons listed in [quality/KNOWN_FLAWS.md](quality/KNOWN_FLAWS.md). The ones you are most likely to meet:

- Detail levels: too dark in some views against the sun, most of all the spruce. Its LOD1 and LOD2 look ragged.
- Close up: spruce needles right at the camera are flat blades.
- Wind: leaflets of the fan palm stretch, and some fronds of the coconut palm come loose in a storm. In Unity and Bevy plants stand still.
- Unity: the full spruce and saguaro are too dark in sunlight.
- Not tried in any engine: compressed textures, Sylva's detail levels in Unreal, bones, seasons.

## 0.9.2 (27 December 2026)

- **A full export takes seconds.** An oak with all detail levels, its impostor and 1K textures: 5 seconds instead of 69 on the same laptop; a fern 3 instead of 18.
  What a camera sees is now found on the GPU, for everything that is measured or baked. Without a GPU the processor does it, and the oak takes about 14 seconds.
  Conifers with millions of needles, the slowest plants, are measured with fewer and wider needles: the silver fir went from 18 to 9 seconds.
  Shade is no longer traced ray by ray: the stored share of the sky comes from one coarse grid of the plant's light, and everything about the sun from ordinary shadow maps.
- **Same files, with one condition.** The plant itself is the same everywhere. Detail levels and impostors are the same on every run on one machine, but another GPU may round a few pixels
  differently. With `SYLVA_CPU=1` they do not depend on the GPU.
- `sylva build <plant> --plant-only` exports just the plant, without detail levels, impostor and stored shade, in 1 to 2 seconds. The oak was imported into Unreal this way and passes.
- **Unity: the importer works.** Run for the first time, in Unity 6000.7.1 with URP: nine plants, from mushroom to spruce, look as in Sylva. The full spruce and saguaro are too dark in sunlight.
- Compressed textures (`--ktx2`) take 40% of the time, for files 2 to 4% larger.
- Blender: all 60 main plants were drawn and look as in Sylva.
- Removed: the MCP servers, `sylva mcp` and `sylva-studio --mcp`. Agents use the same commands as everyone else; [how](docs/agents.md).
- Plumes and flowers without leaves keep their stalks at a distance (pampas grass lost them).

## 0.9.1 (27 December 2026)

- Programs for Windows, Linux and Macs to download, with checksums.
- [A page for the project](https://rje.github.io/sylva/) with a gallery of all species.
- Fixed: some plants never finished building, such as `silver_birch --seed 3319 --age 0.82`. 0.9.0 has this fault for a few seeds of any plant with twigs.
- The world tree is a new design: walls of root around a trunk 22 m thick, layers of foliage on great limbs, hanging roots. All its seeds give other plants than in 0.9.0.
- Coast redwoods are as large as old ones: 72 to 102 m tall instead of 63 to 90, with trunks up to 5 m thick and fuller crowns.
- Bark can be shaped in the recipe: the style `ridged` takes the number, length, furrows, fraying and weathering of its ridges, and `tile`
  sets how much bark one repeat of any pattern covers. Both redwoods use `ridged`; eleven other thick trees got a larger `tile`, so that the
  repeats no longer show.
- The swelling at the foot of trees is smooth. It used to show as rings.
- Roots that hang from a limb are never thicker than the limb where they start (banyan, world tree).
- [Instructions for AI agents](docs/agents.md) in a document of their own.

**Known to be wrong**, besides what 0.9.0 lists

- Unreal: the spruce loses needles and is too dark, so that bare twigs show. Fern, coconut palm and birch pass there.
- Palms in the wind: leaflets still stretch, and some fronds of the coconut palm come loose.
- The world tree's first far level is thin and a little dark.

## 0.9.0 (27 December 2026)

The first release. Source only: build it with `cargo build --release`.

**What there is**

- 533 species in 11 families, each a commented recipe. 60 of them are the main ones and got most of the checks, six of those most
  of the work: english_oak, norway_spruce, saguaro_cactus, sword_fern, meadow_grass, amanita_mushroom.
- Export to USD and glTF with detail levels, impostors, collision, wind data and compressed textures.
- Importers for Unreal 5.7, Blender 5.1 and Bevy 0.20.
- The `sylva` command, a window (`sylva-studio`), a server for AI agents (`sylva mcp`) and [a guide](docs/guide.md).

**Experimental**

- Unity: an importer is written, but has never been run.

**Known to be wrong**

- Unreal: the spruce's crown covers 18% too little, detail levels are not imported, and only a few species were ever tried.
- Blender: the far detail levels of fern and saguaro are 20 to 24% too bright; oak and spruce were too when last checked.
- Bevy: plants stand still, because wind is not imported. The spruce has not been run there, and changes of level have not been looked at.
- Wind: leaflets of the fan palm stretch by 23%; oak and spruce leaves shift by 1.5 and 1.1 pixels when the level changes.
- Close up: spruce needles right at the camera show that they are made of flat faces.

**Before 1.0**

- The 60 main species through Unreal and Blender once, and fixes for what looks broken there.
- Palms in the wind.
- The gates that are still red, fixed or accepted by the owner.
