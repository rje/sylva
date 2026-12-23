# Plan: wind

Step 6 of `docs/GOAL.md`, section 6. It serves section H, gate 15 and requirements H1 to H4 in `quality/requirements.toml`.

**Goal.** A plant bends as wood does: thick parts little, thin parts more, and every part goes along with what carries it. Nothing tears, stretches or slides, at any detail
level, in every engine, and `sylva verify` proves it without a picture.

Written on 23 December 2026 from reading the code. Sylva itself was neither built nor run. Numbers marked **measured** come from small scripts: one applied MAGE's formula to old
exports, one ran the new model on invented trees. Numbers marked **estimate** were worked out by hand. Line numbers are of that day's working tree, which others were editing.

## 1. Decisions

1. **Each vertex stores who carries it, not how far it moves.** It names a limb (a *row* in a small table) and the point on that limb where it hangs. The shader turns the vertex
   rigidly with that point, then with the limb's parent, then with the trunk. Two vertices with the same address move as one body, so a leaf cannot leave its twig.
2. **No simulation.** The motion is a formula of time. Shadow pass, depth pass and last frame's position can all ask for it again and get the same answer.
3. **Stiffness comes from the wood.** Compliance and frequency follow from radius, length and carried leaf area. The table by family name (`sylva-usd/src/lib.rs:579`) goes.
4. **Standard attributes only.** `TEXCOORD_2` and `TEXCOORD_3` replace `_WIND_WEIGHT`. Eight bytes a vertex near, four far. The table is about 6 KB a plant.
5. **MAGE's present importer keeps working.** `primvars:sylva:windWeight` and `wind_sway_recommended` stay, filled from the new model. Correct motion in MAGE needs a patch there.
6. **Gate 15 is geometry on the CPU**, except the reviewers' frame strips.

## 2. What is there now, and where it fails gate 15

There is one number a vertex, `MeshData::wind_weights` (`sylva-core/src/mesh.rs:21`): 0 at the root, 1 at the tip. Each engine multiplies it by a sideways sine. That
cannot pass: a sideways shift stretches whatever has different weights at its two ends, and each builder invents its own weights, so they differ where parts meet.

| Place | What it does | Breaks |
|---|---|---|
| `sylva-mesh/src/bark_mesh.rs:632` | Weight = 0.55 × height share + 0.18 × branch order, more on whips | A jump of 0.18 at each fork |
| `sylva-mesh/src/collar_sdf.rs:623` | The collar has 0.55 × height share and no order term | Collar and branch differ at the shared ring |
| `sylva-mesh/src/prototypes.rs:382, 402, 416` | A twig starts at 0.55 at its foot, wherever it hangs | Twig leaves branch |
| `sylva-mesh/src/cards.rs:1014, 1152, 1166` | Cards use 0.55 + 0.35 × distance from their own foot | Levels differ, cards stretch |
| `sylva-mesh/src/fern.rs:166, 226, 279`; `families.rs:3503` | Along a frond the stalk has 0.45 × *t*, leaflets start at 0.6 × *t*, spore cases have 0.4 anywhere | Leaflets leave the stalk |
| `sylva-mesh/src/impostor.rs:756` | 0.6 at the top, 0 at the bottom | Impostor and level 3 differ |
| `sylva-render/src/shader.wgsl:86–97` | Moves the vertex before the instance is placed, in the twig's own axes and phase | Every twig goes its own way, off its branch |
| `sylva-render/src/shader.wgsl:66–75` | The shadow pass has no wind | Shadows stand still |
| `sylva-mesh/src/lod.rs:355`, `cards.rs:1146, 1161` | Twigs are bound 0.85/0.15 to two bones, the bark beside them 0.55 to 1 | Gaps as soon as bones turn |

The comments that promise "zero collar tearing" (`sylva-usd/src/lib.rs:960`, `bark_mesh.rs:821`) were never checked.

MAGE reads the weight in `crates/mage-bake/src/sylva_import.rs:203` and bends in `crates/mage-render-world/src/shaders/primitives.wgsl:80–94`:

- The bend is weight² × (0.09 + 0.24 × wind) metres in the *plant's* x and z. Wind direction therefore turns with each plant's yaw.
- A weight of 0 means "unknown" there and is replaced by height / 14 m. Everything above the ground sways, dead logs too, unless `amplitude_m` is 0 (`sylva_import.rs:339`).
- Leaves get an extra flutter that wood does not get. That alone pulls them off by centimetres.
- `shadow.wgsl`, `motion.wgsl` and `impostor.wgsl` know no wind.

**Measured** with MAGE's formula, on oak and spruce exports of 21 December. Those files predate today's cards, so foliage weights were replaced by 0.55 + 0.35 × distance to the nearest
wood. The figures are close to today's plants, not exact. "Breeze" is `weather_params.z` = 0.2, "strong" is 1.0; five seconds, 26 moments.

| | Limit | Oak, breeze | Oak, strong | Spruce, breeze | Spruce, strong |
|---|---|---|---|---|---|
| Worst stretch, foliage, level 0 | 5% | 15.6% | 46.5% | 16.9% | 46.3% |
| Foliage edges over 5% | 0 | 29% | 78% | 33% | 84% |
| Worst stretch, bark, level 0 | 5% | 0.7% | 2.1% | 0.3% | 0.7% |
| Leaf against wood beside it, median (14 and 12 points) | 1 mm | 100 mm | 284 mm | 47 mm | 119 mm |
| Level 0 → 1, foliage, 99th percentile | 1 px | 4.1 px | 11.9 px | 0.7 px | 1.8 px |
| Level 1 → 2, foliage, 99th percentile | 1 px | 2.0 px | 5.9 px | 1.5 px | 4.4 px |

The fern was not measured. By the formula, leaflets at a frond's tip leave the stalk by up to about 75 mm in strong wind (estimate). Roots are the one part of the gate that mostly holds today, because
their weight is 0: oak bark at or below ground did not move, spruce bark there moved up to 17 mm.

## 3. What others do, and what trees do

### Games

- **Crysis** ([GPU Gems 3, chapter 16](https://developer.nvidia.com/gpugems/gpugems3/part-iii-rendering/chapter-16-vegetation-procedural-animation-and-shading-crysis)) splits main bending from detail
  bending. Vertex colours hold edge stiffness, a phase per leaf and leaf bend. It restores the vertex's distance from the origin for "a spherical limited movement" and warns that "too much bending will ruin the illusion".
- **Hierarchies** ([GPU Gems 3, chapter 6](https://developer.nvidia.com/gpugems/gpugems3/part-i-geometry/chapter-6-gpu-generated-procedural-wind-animations-trees)) use "a simplified hierarchy of
  interconnected rigid segments". Two or three levels are enough.
- **Pivot Painter 2** ([Unreal](https://dev.epicgames.com/documentation/unreal-engine/pivot-painter-tool-2-0-in-unreal-engine)) stores pivot, axis and parent index of each element in textures; a UV set points
  at the element's pixel. Our row table is the same idea, with a curve in place of a single pivot.
- **Unreal's Dynamic Wind** ([5.7](https://dev.epicgames.com/documentation/en-us/unreal-engine/dynamic-wind-for-nanite-foliage-in-unreal-engine)) moves bones in a compute shader, because moving vertices
  in the material "adds per vertex calculations and forces sub-optimal cluster bounds". Epic names "one-hundred thousand bones updating" at about 0.1 ms. It is experimental.
- **SpeedTree** ([wind for games](https://docs.unity.com/en-us/speedtree-modeler/10/wind-games)): shared motion is "almost always the only wind acting on the trunk", branches "(and their descendants) sway
  individually", and "only one or two branch levels get independent motion". Its [SDK](https://docs.unity.com/en-us/speedtree-runtime-sdk/10/wind-shader-configuration) calls branch wind possibly "the most expensive wind
  component" and can fade to simpler effects with distance.
- **Horizon Zero Dawn** ([talk transcript](https://www.cnblogs.com/cainiao001/p/10635721.html)): whole plant, branches, leaves; switched off by distance.
- **Bevy**: `bevy_feronia` bends by height without state ([source](https://docs.rs/crate/bevy_feronia/0.8.2/source/src/wind/displace.wgsl)); its own note calls part of it "broken with temporal fx".
- **Unity** makes motion vectors by [evaluating the vertex graph at the current and the previous time](https://docs.unity3d.com/Manual/urp/features/motion-vectors-shader-support.html). That works only for motion without state.

Everyone layers trunk, branch and leaf. The failure they share is that parts get amplitudes instead of a common carrier.

### Trees

| Finding | Source |
|---|---|
| Sway frequency grows linearly with trunk diameter / height² (602 conifers, 8 species) | [Moore & Maguire 2004](https://link.springer.com/article/10.1007/s00468-003-0295-6) |
| The same line explains 77% of the variation in conifers, 32% in temperate broadleaves, 45% in open-grown trees. Damping 8.6 ± 2.2% in leaf, 3.9 ± 1.3% bare. Frequency 19.4% higher in winter. Stiffness 9.5 GPa, density 800 kg/m³ | [Jackson et al. 2019](https://pmc.ncbi.nlm.nih.gov/articles/PMC6597771) |
| A 7.9 m walnut, 18 cm thick: the first 25 modes lie between 1.4 and 2.6 Hz, trunk first, then branches | [Rodriguez et al. 2008](https://bsapubs.onlinelibrary.wiley.com/doi/full/10.3732/ajb.0800161) |
| Aspen leaves flutter at "~3–5 Hz in wind of 2–4 m/s"; a Douglas fir sways at about 0.65 Hz | [review](https://pmc.ncbi.nlm.nih.gov/articles/PMC5234829) |
| Small tree in a wind tunnel: leaves twist at 6 ± 1 Hz, branches move at about 1 Hz. Flutter starts near 1.35 m/s and is full at 2.6. Above about 5 m/s branch motion dominates | [wind tunnel study](https://pmc.ncbi.nlm.nih.gov/articles/PMC6000177) |
| Drag on a leafy crown grows roughly in line with speed, not with its square, because the crown folds | [1](https://arxiv.org/pdf/1905.08055), [2](https://www.arxiv.org/pdf/2101.04202) |

**Unverified:** the coefficients of the conifer line, *f* = 0.0948 + 3.4317 × diameter (cm) / height² (m²), were only seen quoted second-hand. For the walnut they give 1.08 Hz where 1.4 was measured.
They may set a starting value, not a limit.

## 4. The motion model

### One limb

A limb bends in an arc: the turn grows evenly along its length. At share *g* of its length (0 at the foot, 1 at the tip) the wood has turned by *g* · **ω**, where **ω** is the rotation of the tip.
Everything that hangs at *g*, wood included, moves by

> **x′ = Q(g) + R(g ω) · (x − Q(g))**

`Q(g)` is the mean of the limb's centre line from the foot to *g*. Turning about that point, not about the foot, is what makes the limb bend instead of swing. For small
turns the centre line keeps its length exactly; what is left is the ordinary strain of a bent rod, radius × turn per metre.

The centre line is a cubic with its start at the foot *P*, so `Q(g) = P + q₁g + q₂g² + q₃g³` and the line itself is `C(g) = P + 2q₁g + 3q₂g² + 4q₃g³`. At *g* = 0 nothing moves. Roots have
trunk row, *g* = 0, so they stand still by construction and not by a small weight.

First attempt, dropped: letting the turn follow the computed bending moment. Thin tips then took nearly all of it and stretched by 8 to 10% at full bend (measured), against under 3% with the even arc.

### Layers

| Layer | Carrier | Motion | Largest turn |
|---|---|---|---|
| Trunk | row 0, no parent | Leans with the wind, sways along and half as much across | 0.12 rad |
| Limb | order 1, and order 2 if longer than about 0.8 m | The same with its own frequency and phase, plus a bob | 0.30 rad |
| Stem of a fern or grass | its own row, no trunk | As a limb | 0.30 rad |
| Twig | the point `C(g)` on its row | Turns as a whole, growing from its foot to its tip | 0.06 rad |
| Leaf | its twig | Moves along its own normal, 0 at the leaf's foot | 10% of its length |

The order is leaf, twig, limb, the limb's parent, trunk. Each step is applied in the plant's rest pose, and the outer ones carry the inner ones whole. Depth is at most four rows.

### Stiffness

For each row, from the plant graph (stations along the limb, radius *r*, leaf area and mass beyond each station):

- moment of area *I* = π*r*⁴/4; stiffness *E* = 9.5 GPa; density 800 kg/m³ (Jackson);
- load per station = ½ · 1.2 kg/m³ · 0.25 · leaf area; the moment *M(s)* is what the load beyond *s* exerts. The drag coefficient 0.25 is an assumption;
- tip deflection *d* = ∫ *M* (*L* − *s*) / (*EI*) d*s*, and **compliance = 2*d*/*L***, the even arc with the same tip deflection;
- **frequency** by Rayleigh's method, with that arc as the shape and everything the limb carries as mass.

So a limb twice as thick bends a sixteenth as much under the same load, and a longer one more. No species and no family is named.

Measured on an invented 12 m tree (54 cm thick, 1.6 t): the trunk comes out at 2.55 Hz where the conifer line says 1.38. Real trees are softer: roots give, crowns are heavier. So
the trunk's frequency is set from the line, limbs are scaled by the same factor and kept between one and two times the trunk's. That gives 1.4 to 2.8 Hz, the span measured on the walnut. Stems without a trunk keep Rayleigh's value.

### Force and time

- Force grows as *U*² / (1 + *U*/5): square in light wind, nearly linear in a storm. The 5 m/s is an assumption.
- A gust is two slow sines (12 and 5 s) that travel with the wind, so a wood does not sway in step. Sway is two sines at the row's frequency and 1.37 times it, with a phase from the row and the plant's seed.
- Soft limit: **ω** / √(1 + |**ω**|²/limit²). It keeps the direction and never passes the limit.
- **Gain.** With the wood's own numbers a trunk tip moves 45 mm in a gale. That is stiff to look at. One number for all plants, not per species, multiplies compliance. Start at 6; reviewers decide.

**Measured** on that tree, 71 rows, 50 moments in 5 s, foot rings of limbs against the bark they grow from:

| Gain 6 | Largest stretch | Gap at joints | Roots | Trunk tip | Limb tips | Trunk / limb turn |
|---|---|---|---|---|---|---|
| 2.5 m/s | 0.15% | 0.01 mm | 0 | 15 mm | 35 mm | 0.003 / 0.016 rad |
| 9 m/s | 1.46% | 0.06 mm | 0 | 102 mm | 213 mm | 0.021 / 0.107 |
| 19 m/s | 2.05% | 0.16 mm | 0 | 243 mm | 435 mm | 0.051 / 0.211 |
| Every row at its limit, 24 directions, two trees | 2.97% | 0.74 mm | 0 | 575 mm | – | 0.12 / 0.30 |

Twigs at 0.06 rad on top of that: 2.65% stretch and 0.25 mm at the foot. A curled leaf at a stroke of 10% of its length: 1.6%. The limits of 5% and 1 mm hold, with little room at joints.
Real collars are welded and wider than these tubes; they are the first thing to measure in the real mesh.

## 5. The data

### Per vertex

| Attribute | Content | Levels |
|---|---|---|
| `TEXCOORD_2`, two 16-bit numbers 0 to 1 | row / 65535; *g* | all |
| `TEXCOORD_3`, two 16-bit numbers 0 to 1 | twig share; leaf: phase in the high byte, stroke in the low byte | 0 and 1, and the full plant |

- Twig share = way from the row to the vertex / the longest such way on that twig. A leaf takes the value at its foot, so it stays rigid. The row's own bark has 0.
- Leaf stroke is a share of the plant's longest stroke, 0 at the leaf's foot.
- 16 bits for the row: a grass has up to about 240 shoots, each its own row, and 8 bits would be at the edge.
- `_WIND_WEIGHT` goes. It cost 4 bytes; the new data costs 8 near and 4 far.
- **`TEXCOORD_1` must always be written.** It is only written when sky light was measured (`sylva-gltf/src/lib.rs:300–304`). glTF demands sets without gaps, and Blender's importer stops at the first
  missing one. Write (1, 1) where nothing was measured.
- Importers may flip the second UV component (*g* becomes 1 − *g*). Blender does so on import and back on export. Each engine test starts with one vertex of known value.
- Welding must treat the address as part of the vertex: two vertices at one place with different rows stay two. Simplification picks existing vertices and does not mix them, so addresses survive it.

Every bark vertex takes *g* from its station along the branch. Wood of a side branch that lies inside its parent's bark takes the **parent's** row and *g*; so does the shared collar ring. That keeps
the joint closed. Short branches without a row take the row and *g* they grow from and a twig share by distance.

### Per instance, in `<id>_full.gltf`

`_WIND`, VEC4 float: row, *g*, twig share at the foot, twig share gained along the part. It replaces `_WIND_PHASE` and has the same width as `_SKY`. That matters:
Blender's importer mixes up custom attributes of different width on a mesh. Whether it reads custom instance attributes at all was not found; it passed over them in the code read.
A placed vertex has *g* = instance *g* and share = foot + gain × its own share. Fern fronds and grass blades have a row per instance and carry *g* in the prototype.

### Per plant: the table

A header of three vec4, then four vec4 a row, 64 bytes:

| | xyz | w |
|---|---|---|
| header 0 | height, longest leaf stroke in m, twig turn in rad | number of rows |
| header 1, 2 | bend of the impostor at 8 heights | |
| row + 0 | *P*, the foot | compliance, rad per unit of force |
| row + 1 | *q₁* | frequency, Hz |
| row + 2 | *q₂* | parent row; −1 trunk; −2 stem without a trunk |
| row + 3 | *q₃* | *g* on the parent |

96 rows are 6.2 KB, a grass with 240 is 15.4 KB, once per plant type and not per placed plant. The table sits in the manifest (`wind.rows`, a flat list of numbers), in glTF under
`scenes[0].extras.sylva.wind`, and in USD as `sylva:wind:rows` (`float4[]`) on `/Assembly` and `/LODAssembly`.

### USD

- Mesh: `primvars:st2` and `primvars:st3`, `texCoord2f[]`, per vertex. Instances: `primvars:sylva:wind`, `float4[]`.
- Skeleton: see Unreal in section 8.
- Kept for MAGE: `primvars:sylva:windWeight` (`float[]`) and `wind_sway_recommended`. The weight becomes √(deflection at 9 m/s / the plant's largest), so it is equal at joints, and at least 0.0002 on
  everything that is not a root, because 0 triggers MAGE's height rule. `amplitude_m` comes from the table; 0 still means "never moves".
- Raise `schema_version`. MAGE's manifest structs ignore unknown fields, so additions are safe.

### Other plans

`docs/plans/delivery.md` marks `wind_sway_recommended` "not measured" until gate 15 has a check: set `wind_sway_basis` to `measured` then, and add the two sets to its contract.
`docs/plans/parts.md` moves the family table into recipes as `[wind] sway, rate, gust`. Those fields become unnecessary; only `static` is still needed, for dead wood. This plan changes output bytes, so
do it before that plan's freeze, or renew the freeze.

## 6. Detail levels and the impostor

All levels take their addresses from the same graph, so the same place has the same motion. What differs is what a level can still show:

| Share of screen height | What moves | Why |
|---|---|---|
| above 0.75 | everything | |
| 0.75 → 0.5 | leaf stroke is capped at 0.4 px | level 1 may show cards that have no single leaves |
| 0.35 → 0.25 | twig turn fades to 0 | levels 2 and 3 do not carry `TEXCOORD_3` |
| 0.12 → 0.06 | limbs and stems fade to 0 | the impostor can only follow the trunk |
| below 0.06 | trunk | impostor |

One pixel at the switch is height / (share × 1080): 28, 56, 116 and 231 mm for a 15 m oak, but 1.9 mm for a 1 m fern at the first switch. The fern's levels must share their addresses exactly.

**Grouped cards.** Bough cards follow only the group's first organ today (`boughs.rs`, `lead`). A card over ten twigs of one side branch, at one mean *g*, is off by 50 mm at full bend: 1.13 px at level 2, 0.54 px at
level 3. A card over two side branches is off by 54 mm, 1.22 px and 0.58 px (measured, 12 m tree). So:

- a card holds organs of one row only, or of rows hanging within the same span on one parent;
- at level 2 that span is at most 0.35 of the row's length. The error falls with the span, to about 0.6 px (estimate). This costs cards; count them against the triangle budget;
- the card's address is the mean by leaf area.

**Impostor.** It moves with the trunk row only. At one height, twigs hang at different points of the trunk, so the export stores the mean trunk bend of the foliage at 8 heights. **Measured**: worst error 82 mm or 0.44 px at
the switch, against 0.68 px if it bends by its height alone. The quad needs 8 strips instead of one. Plants without a trunk stand still there; reviewers must judge whether a meadow
that freezes at a distance shows.

MAGE cross-fades *below* the switch size (`frame.rs:67`), and may use other sizes per plant (`models/flora.json`). The fades above are finished at the switch, and their four thresholds
belong in the manifest beside the level sizes, so both can change together.

## 7. The gate 15 check

A new `sylva-core/src/wind.rs` holds the table and the motion in Rust, line for line as the shader has it. `sylva-verify/src/wind.rs` runs it over the exported meshes, not over the graph, so export errors count too.
No GPU is involved. A separate test runs 10,000 random points through the WGSL on the GPU and through Rust, and allows 0.1 mm of difference.

**Wind:** 2.5, 9 and 19 m/s. These are the middles of Beaufort 2, 5 and 8 ([Met Office](https://weather.metoffice.gov.uk/guides/coast-and-sea/beaufort-scale) gives 2–3, 9–11 and 17–21 m/s). 5 s at 60 frames, a fixed set of seeds.
Five seconds can miss the worst moment, so a fourth case puts every row at its soft limit in 8 directions, without time.

| Measure | How | Limit |
|---|---|---|
| Roots | Largest shift of any vertex of root bark, or below ground on trunk rows, and of every stem's foot | 1 mm |
| Stretch | Largest \|length / rest length − 1\| over all triangle edges, all levels, in 64-bit. Edges under 1 mm count by absolute change, 0.05 mm | 5% |
| Joints | For each leaf, twig, limb and card: its foot against the nearest point of its parent's surface. Growth of the distance between them, following both | 1 mm |
| Levels | Points of the coarser level against the nearest point of the finer one, same material, at the switch size: difference of their *movements* | 1 px at 1080 lines |
| Impostor | Level 3 against the bent quad, by height | 1 px |
| It moves | Trunk or stem tip, at 9 m/s, for all but `static` plants | at least 1 px at size 1.0 |
| Reported only | Trunk frequency against the conifer line; largest turn; 2160-line figures; table size | – |

The last limit keeps a frozen plant from passing. The limits come from GOAL.md and go to `quality/gates.toml` under `[wind]`; "it moves" is a new one and gets its reason there. Log the check in `quality/CHECK_CHANGES.md`,
add 15 to `CHECKED` (`sylva-verify/src/lib.rs:154`) and, at M3, to `due`.

**Cost.** 300 frames × 3 speeds × all vertices is too much for 24 seeds. Edges and joints can be tested on every tenth frame and refined around the worst one. Report the time.

**Planted faults**, in the pattern of `selftest.rs`: each once just past the limit (must fail) and once just inside (must pass), on oak, spruce, fern and grass.

| Fault | Must be caught by |
|---|---|
| Root vertices with *g* > 0 | Roots |
| Compliance and limits scaled up | Stretch |
| One ring of a branch with the next row's number | Stretch |
| Twig with a *g* that is off by a little | Joints |
| Twig share that starts above 0 at the foot | Joints |
| Collar without the parent's address | Joints |
| Rows of level 2 in another order | Levels |
| A card that follows its group's first organ | Levels |
| Straight impostor | Impostor |
| Compliance 0 everywhere | It moves |
| Today's weights and formula | Stretch, joints and levels |
| *g* flipped to 1 − *g* | Roots |

**Frame strips.** For each exemplar and speed: 10 frames, half a second apart, near, at each switch, and one close-up of a fork; plus both levels overlaid at the switch. Reviewers get the planted "today's formula" strip among them, unmarked.

## 8. Shaders

### WGSL draft

For MAGE, Bevy and Sylva's own preview. It was translated to GLSL by a script, and `glslangValidator` accepted that: types and calls are right. It has **not** been compiled as WGSL or drawn. The sway, turn and
carrying formulas are the ones measured in section 4; hash, clock and fades were not run.

```wgsl
// sylva_wind.wgsl: moves a vertex of a Sylva plant. No state: the same inputs always give the same place,
// so every pass and the previous frame can ask again.
struct SylvaWind {
    dir: vec3f,     // horizontal unit vector, already turned into the plant's own space
    speed: f32,     // metres per second, averaged over some minutes
    delay: f32,     // seconds until the gust reaches this plant: dot(world position, world dir) / max(speed, 1)
    time: f32,      // seconds, wrapped at 1024
    size: f32,      // the plant's height as a share of the screen's height
    gain: f32,      // 1 = as computed from the wood
    seed: u32,      // one per placed plant
    base: u32,      // first element of this plant's block in sylva_rows
};
struct SylvaPoint { pos: vec3f, nrm: vec3f, tan: vec3f };

// Block: [0] = height, longest leaf stroke (m), twig angle (rad), row count
//        [1],[2] = the impostor's bend at 8 heights
//        [3 + 4i ..] = row i: (foot, compliance) (q1, frequency) (q2, parent) (q3, g on the parent)
// parent: -1 trunk, -2 a stem of a plant without a trunk
@group(3) @binding(0) var<storage, read> sylva_rows: array<vec4f>;

const SYLVA_TAU: f32 = 6.2831853;

fn sylva_hash(a: u32, b: u32) -> f32 {
    let s: u32 = (a * 1664525u + b) * 747796405u + 2891336453u;
    let w: u32 = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return f32(((w >> 22u) ^ w) >> 8u) / 16777216.0;
}
// A sine whose rate is a whole number of turns per 1024 s, so wrapping the clock does not show.
fn sylva_osc(rate: f32, t: f32, phase: f32) -> f32 {
    let turns: f32 = round(rate * 1024.0) / 1024.0 * t;
    return sin(SYLVA_TAU * (fract(turns) + phase));
}
// Rotates v by the rotation vector w. Exact rotation for any w; the angle is right to third order.
fn sylva_turn(v: vec3f, w: vec3f) -> vec3f {
    let h: vec3f = 0.5 * w * (1.0 + dot(w, w) / 12.0);
    let c: vec3f = cross(h, v);
    return v + 2.0 / (1.0 + dot(h, h)) * (c + cross(h, c));
}
fn sylva_limb_share(size: f32) -> f32 { return smoothstep(0.06, 0.12, size); }

// Rotation vector of a row's tip.
fn sylva_sway(row: u32, w: SylvaWind) -> vec3f {
    let at: u32 = w.base + 3u + 4u * row;
    let r0: vec4f = sylva_rows[at];
    let r1: vec4f = sylva_rows[at + 1u];
    let r2: vec4f = sylva_rows[at + 2u];
    let r3: vec4f = sylva_rows[at + 3u];
    let trunk: bool = r2.w > -1.5 && r2.w < -0.5;
    let share: f32 = select(sylva_limb_share(w.size), 1.0, trunk);
    let axis: vec3f = normalize(2.0 * r1.xyz + 3.0 * r2.xyz + 4.0 * r3.xyz + vec3f(0.0, 1e-6, 0.0));
    let lean: f32 = w.gain * r0.w * w.speed * w.speed / (1.0 + w.speed / 5.0);
    let t: f32 = w.time - w.delay;
    let own: f32 = sylva_hash(w.seed, 0u);
    let gust: f32 = 0.5 + 0.3 * sylva_osc(0.084, t, own) + 0.2 * sylva_osc(0.202, t, 2.0 * own + 0.27);
    let ph: f32 = sylva_hash(w.seed, row + 1u);
    let along: f32 = 0.6 * sylva_osc(r1.w, w.time, ph) + 0.4 * sylva_osc(1.37 * r1.w, w.time, 2.1 * ph);
    let across: f32 = sylva_osc(0.91 * r1.w, w.time, 3.7 * ph);
    let bob: f32 = sylva_osc(1.13 * r1.w, w.time, 5.3 * ph);
    let side: vec3f = vec3f(-w.dir.z, 0.0, w.dir.x);
    let push: vec3f = w.dir * (0.4 + 0.6 * gust + 0.5 * gust * along)
        + side * (0.35 * gust * across) + vec3f(0.0, 0.35 * gust * bob, 0.0);
    let v: vec3f = cross(axis, push) * lean;
    let most: f32 = select(0.30, 0.12, trunk);
    return v / sqrt(1.0 + dot(v, v) / (most * most)) * share;
}

fn sylva_carry(p: SylvaPoint, row: u32, g: f32, w: SylvaWind) -> SylvaPoint {
    let at: u32 = w.base + 3u + 4u * row;
    let q: vec3f = sylva_rows[at].xyz
        + g * (sylva_rows[at + 1u].xyz + g * (sylva_rows[at + 2u].xyz + g * sylva_rows[at + 3u].xyz));
    let turn: vec3f = g * sylva_sway(row, w);
    return SylvaPoint(q + sylva_turn(p.pos - q, turn), sylva_turn(p.nrm, turn), sylva_turn(p.tan, turn));
}

// carry = TEXCOORD_2 (row / 65535, g), fine = TEXCOORD_3 (twig, leaf: high byte phase, low byte stroke)
fn sylva_move(p_in: SylvaPoint, carry: vec2f, fine: vec2f, w: SylvaWind) -> SylvaPoint {
    var p: SylvaPoint = p_in;
    let head: vec4f = sylva_rows[w.base];
    var row: i32 = i32(round(carry.x * 65535.0));
    var g: f32 = carry.y;
    let gale: f32 = clamp(w.speed / 9.0, 0.0, 1.0);

    // Leaf: along its own normal, so its outline hardly changes length. Never more than 0.4 px once the plant is small.
    let bits: u32 = u32(round(fine.y * 65535.0));
    let beat: f32 = f32(bits >> 8u) / 256.0;
    let cap: f32 = 0.4 * head.x / (1080.0 * max(w.size, 0.01));
    let full: f32 = f32(bits & 255u) / 255.0 * head.y * gale;
    let stroke: f32 = mix(min(full, cap), full, smoothstep(0.5, 0.75, w.size));
    p.pos = p.pos + p.nrm * (stroke * sylva_osc(3.0 + 3.0 * beat, w.time, beat + sylva_hash(w.seed, 77u)));

    // Twig: turns about the point of the limb that carries it.
    let twig: f32 = fine.x * head.z * gale * smoothstep(0.25, 0.35, w.size);
    if (twig > 0.0) {
        let at: u32 = w.base + 3u + 4u * u32(row);
        let c: vec3f = sylva_rows[at].xyz + g * (2.0 * sylva_rows[at + 1u].xyz
            + g * (3.0 * sylva_rows[at + 2u].xyz + g * 4.0 * sylva_rows[at + 3u].xyz));
        let id: u32 = u32(row) * 4096u + u32(g * 4095.0);
        let a: f32 = sylva_osc(1.6 + 0.8 * sylva_hash(id, 1u), w.time, sylva_hash(id, w.seed));
        let b: f32 = sylva_osc(1.3 + 0.8 * sylva_hash(id, 2u), w.time, sylva_hash(id, w.seed + 1u));
        let turn: vec3f = twig * 0.4 * vec3f(a * w.dir.z, 0.5 * (a + b), b - a * w.dir.x);
        p = SylvaPoint(c + sylva_turn(p.pos - c, turn), sylva_turn(p.nrm, turn), sylva_turn(p.tan, turn));
    }
    // Limb, then what carries the limb, then the trunk.
    for (var i: i32 = 0; i < 4; i = i + 1) {
        if (row < 0) { break; }
        p = sylva_carry(p, u32(row), g, w);
        let at: u32 = w.base + 3u + 4u * u32(row);
        g = sylva_rows[at + 3u].w;
        row = i32(round(sylva_rows[at + 2u].w));
    }
    return p;
}

// The impostor and any other far stand-in. height01 = height in the plant / plant height.
fn sylva_move_far(pos: vec3f, height01: f32, w: SylvaWind) -> vec3f {
    if (sylva_rows[w.base + 5u].w < -1.5) { return pos; }
    let x: f32 = clamp(height01 * 8.0 - 0.5, 0.0, 7.0);
    let k: u32 = min(u32(x), 6u);
    let lo: f32 = sylva_rows[w.base + 1u + k / 4u][k % 4u];
    let hi: f32 = sylva_rows[w.base + 1u + (k + 1u) / 4u][(k + 1u) % 4u];
    let p: SylvaPoint = SylvaPoint(pos, vec3f(0.0, 1.0, 0.0), vec3f(1.0, 0.0, 0.0));
    // Nothing at the foot moves, whatever the profile says there.
    return sylva_carry(p, 0u, mix(lo, hi, x - f32(k)) * smoothstep(0.0, 0.06, height01), w).pos;
}
```

Notes:

- `dir` must be turned by the plant's yaw into its own space, and results in metres assume that scale is applied afterwards.
- The bound for culling grows by the largest shift: about 0.12 × height / 2 for the trunk plus 0.30 × longest limb / 2.
- The leaf moves along the *shading* normal. Where authored normals lean away from the blade, the stroke stretches it. The check will show it; the way out is a smaller stroke there.
- **Cost, not measured.** A vertex reads four vec4 for each row it passes, up to 16. If that is too slow, a compute pass writes one rotation per row and plant, and the vertex shader only reads it. Measure first.

### Sylva preview

Replace `shader.wgsl:86–97` with the call, after the instance is placed, and call it in `vs_shadow` too. The studio gets speed, direction and gain in place of `wind_amp`.

### MAGE: a patch file, not a change

1. `sylva_import.rs`: read `st2`, `st3` and the table. The vertex format can stay: row to `joint_indices.x`, leaf pair to `.y`, *g* to `joint_weights.z`, twig share to `.w`. Weight and shade stay in `.x` and `.y`.
   Exports without the new data keep the old path.
2. A storage buffer with all tables; the first element's index per plant type.
3. `primitives.wgsl`: `sylva_move` in place of the bend, for plants with a table. World direction turned by the instance's yaw.
4. The same call in `shadow.wgsl` and twice in `motion.wgsl`, now and one frame ago.
5. `impostor.wgsl`: 8 strips and `sylva_move_far`. The fragment shader traces depth from the flat quad; that needs the bent position.
6. `thinning.rs` and `leaves.rs` already carry joint data along; check that they do not mix rows when merging.

### Bevy 0.19

Bevy's glTF loader skips `TEXCOORD_2` and up with a warning. A small plugin reads both sets through `GltfExtensionHandler::on_gltf_primitive`, adds them as two mesh attributes, loads the table from
the scene's extras, and extends the standard material in the main pass and the prepass. The prepass must give the previous position for motion vectors.

### Unreal 5.7

- **Nanite: Dynamic Wind.** It moves bones by its own formula; only influence, group and shift can be set. So Unreal will not repeat Sylva's motion exactly, and gate 15 there rests on the skin weights.
  - Bones come from the rows: a few stations along each, chained to the parent row's bone at its *g*. Bark blends between two stations by *g*. A twig gets **the same two bones and weights as the bark at its foot**, which today's 0.85/0.15 does not.
  - Write `DynamicWindSkeletonAPI` on the USD Skeleton: `unreal:dynamicWind:jointNames`, `jointSimulationGroups`, `simulationGroupInfluences`, `simulationGroupNumInfluences`,
    `simulationGroupShiftTops`, `trunkSimulationGroups`, `isGroundCover`, `gustAttenuation`. Groups: trunk, limbs, second order; influence from compliance. These names were read in the installed 5.7.4 plugin, which online documentation has already moved past.
  - The JSON import takes no file name and seems to open a dialog, so it does not suit an automatic test.
- **Without Nanite:** the same formulas as HLSL in a custom node that feeds World Position Offset, the table as a 32-bit float texture (4 texels a row), and *full precision UVs* switched on, or rows go wrong. Previous-frame switch for motion vectors.
- To find out: which UV channel `st2` and `st3` land in, and whether *g* arrives flipped.

### Unity

glTFast reads up to 8 UV sets, but not `MSFT_lod`, and its own shaders use two sets. Deliver `SylvaWind.hlsl` with the same functions, a Shader Graph sub-graph around it, and an importer script that puts the table in a buffer
and builds the LOD group. Turn on "Additional Motion Vectors: Time-Based". There is no Unity on the test list of GOAL.md, so say "not tested" until there is.

## 9. Walking through plants

The same address serves: a foot or body near a row adds a push to that row's **ω**, away from the body, before the soft limit. Ferns and grasses have a row per stem, so stems part one by one. MAGE has a map of
trodden ground (`trodden()` in `grass.wgsl`) that can drive it. Do this after gate 15 passes; the data does not change.

## 10. Steps

Each step leaves the tree working and can be committed alone.

| | Step | Done when |
|---|---|---|
| 1 | `sylva-core/src/wind.rs`: row, motion, soft limit, clock. Unit tests: nothing moves at *g* = 0, a straight rod keeps its length, two parts with one address stay together | Tests pass |
| 2 | Rows from the graph: which branches get one, cubic fit, compliance, frequency. A report for all species | Oak, spruce, fern and grass have believable numbers; no species name in the code |
| 3 | The check with today's data through an adapter, and the planted faults | Today's plants **fail** as in section 2, faults are caught |
| 4 | Addresses in `MeshData`, `append`, `split_by_material`, simplifier, skin, collar, bark | Bark and collars pass stretch, roots and joints. **Decision point:** if collars exceed 1 mm, lower the limb limit before going on |
| 5 | Twigs, leaves, fronds, blades, and the plants in `families.rs` | Level 0 passes for the six exemplars |
| 6 | Cards and boughs with one row and a limited span; fades | Levels pass; triangle budgets still hold |
| 7 | Impostor profile and strips | Impostor passes |
| 8 | WGSL in the preview, shadow pass included, and the Rust/WGSL test | Differences under 0.1 mm; 5 s clips at three speeds |
| 9 | Reviewers judge strips; choose the gain | No fault seen |
| 10 | glTF: sets 1 to 3, `_WIND`, extras. Remove `_WIND_WEIGHT` and `_WIND_PHASE` | Khronos validator clean; Blender opens it with the right values |
| 11 | USD: `st2`, `st3`, table, compatible `windWeight`, manifest. Drop the family table | MAGE's untouched importer still bakes the six |
| 12 | MAGE patch: importer, main, shadow, motion and impostor passes | Moving clips in a copy of MAGE, frame time before and after |
| 13 | Bevy plugin | Moves in the Bevy test scene |
| 14 | Unreal: bones from rows, `DynamicWindSkeletonAPI`; then the material function | Fork close-ups without gaps in 5.7.4 |
| 15 | Unity files, untested label. Bending by footsteps | – |
| 16 | The remaining species | Gate 15 for the catalogue |

Steps 1 to 3 change no output. Gate 15 can turn green for the exemplars after step 9.

## 11. Risks and open questions

1. **Joints in a storm.** 0.74 mm of 1 mm on invented trees with tidy tubes. Real collars are thicker. Way out: a lower limb limit, at the price of calmer storms.
2. **Leaf normals** that do not stand on the blade turn flutter into stretch.
3. **Cards at level 2.** The span limit may cost more cards than the budget allows. The combined error of cards (0.6 px) and capped leaves (0.4 px) leaves no room; if it fails, end the leaf stroke by 0.25 too.
4. **Vertex cost** is unknown. A dense forest on the traditional path is the case to measure.
5. **Unreal** has its own motion. Sylva can guarantee closed joints there, not equal movement.
6. **Gain 6 is taste, not measurement.** So are 0.25 drag, the 5 m/s knee and the strength of the sway. None of them may be used as a limit.
7. **The conifer line** needs its original source before its coefficients are quoted anywhere else.
8. **Strongly curled limbs.** A cubic missed the centre line by up to 4.5% of a limb's length on the test trees. A hooked limb may do worse; step 2 reports the misfit, and a limb can be split into two rows.
