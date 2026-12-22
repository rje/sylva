# Foliage Taxonomy

To genuinely replace **SpeedTree** and **FoliMesh**, Sylva cannot be a "tree-only" generator. All **11 botanical families** below compile through the unified `PlantGraph` IR, share the same deterministic lineage hashing, wind baker, and USD exporter, and emit **100% opaque 3D Nanite-ready geometry** in the `nanite` profile.

---

## 1. Master Taxonomy Matrix

| # | Family | Examples | Primary Growth Solver | Opaque 3D Nanite Geometry | Instancing Granularity | Wind Rig |
|---|---|---|---|---|---|---|
| 1 | **Broadleaf / Deciduous** | Oak, Maple, Birch, Willow, Beech, Olive, Aspen, Poplar | Self-organizing (Pałubicki) + Space-Col (+ Weber–Penn preset) | RMF bark + collar blend + veined cupped 3D leaves/petioles | 8–32 twig/shoot prototypes | Multi-level `UsdSkel` (32–128 bones) + leaf flutter primvars |
| 2 | **Conifers / Needled** | Pine, Spruce, Fir, Cedar, Cypress, Redwood | Parametric whorled leader + light-based lower self-pruning | Fluted/plated bark + 3D prismatic needle fascicles/sprays + cones | 8–24 bough/needle-spray prototypes | Tapered trunk spine + tiered limb bones |
| 3 | **Palms & Cycads** | Coconut, Date, Fan Palm, Washingtonia, Sago Cycad | Monopodial curved stem + phyllotactic crownshaft | Ringed leaf-scar trunk + curved rachis + V-folded 3D leaflets | 4–8 full frond prototypes (+ fruit clusters) | Heavy stem bend + 1–2 bones per frond |
| 4 | **Ferns & Frond Plants** | Sword Fern, Bracken, Boston, Tree Fern | Recursive self-similar L-system + circinate fiddlehead spiral | Tapered stipe/rachis + folded pinnate/bipinnate 3D leaflets | 4–8 frond variants (young fiddlehead → mature) | Basal radial bones curving along rachis |
| 5 | **Shrubs, Bushes & Hedges** | Boxwood, Laurel, Rhododendron, Hydrangea, Topiary | Multi-stem basal Space-Col inside arbitrary bounding volume | Woody interior twigs + dense layered 3D leaf shoots | 8–16 dense shoot prototypes | Low basal cluster sway + shell flutter |
| 6 | **Vines, Ivies & Creepers** | English Ivy, Wisteria, Grapevine, Morning Glory | BVH surface-cling agent + catenary hanging spline | Twisted stem + suction/aerial roots + angled 3D leaf/flower clusters | 4–12 stem-node/leaf/bloom prototypes | Anchored wall nodes + pendulum hang chains |
| 7 | **Grasses, Reeds, Bamboo & Sedges** | Meadow Grass, Pampas, Cattail, Bamboo, Sedge | Clump/rhizome emitter + parabolic cantilever curve | 3D V-creased tapered blades; hollow jointed bamboo culms; 3D spikelets | 6–16 blade/culm/plume clumps | Ground-pinned gradient bend + phase curl |
| 8 | **Herbaceous, Wildflowers & Crops** | Clover, Lupine, Sunflower, Wheat, Corn, Lavender | Phyllotactic stem + floral meristem rules | Lobed basal rosettes + 3D cupped petals, stamens, husks, grain ears | 6–20 flower/stem/ear prototypes | Per-stalk cantilever + heavier seed-head lag |
| 9 | **Succulents, Cacti & Arid Flora** | *Echeveria*, *Aloe*, *Agave*, Saguaro, Prickly Pear | Vogel golden-angle spiral + fluted/pad morphology | Volumetric beveled fleshy leaves; ribbed columnar stems; 3D spines | Rosette leaf/pad/areole-spine prototypes | Rigid/high-stiffness micro-sway only |
| 10 | **Fungi, Moss & Epiphytes** | Chanterelle, Amanita, Bracket Shelf, Moss Tufts, Lichen | Host-surface normal scatter + radial cap/gill lathe | Lathe-displaced caps, true 3D gill fins, spongy micro-tuft clusters | 6–16 mushroom/moss/lichen prototypes | Minimal / rigid (soft tuft flutter on hanging moss) |
| 11 | **Deadwood, Roots & Debris** | Snags, Fallen Logs, Exposed Roots, Leaf Litter | Truncated/broken branch solver + terrain-conform raycast | Splintered break caps, hollow cavities, bark peeling shells, curled dead leaves | Root/stub hero mesh + litter `PointInstancer` | Static (optional loose debris physics) |

---

## 2. Per-Family Design Notes

### 2.1 Broadleaf / Deciduous Trees
* **Key Parameters:** Apical dominance $\lambda$, phototropism, gravitropism (positive for weeping willow, negative for poplar), fork angle distribution, branch-order depth, Pipe Model exponent $n$, root buttress lobe count/height, leaf venation mode (open/closed, lobe count, serration), seasonal state ($0..1$ spring→summer→autumn→winter).
* **Distinct Archetype Behaviors:**
  * *Oak:* Low apical dominance, thick crooked spreading boughs, deep furrowed bark, lobed closed-venation leaves.
  * *Birch / Aspen:* High apical dominance, pale smooth bark with horizontal lenticel bands and dark base knots, trembling petioles (high wind-flutter multiplier).
  * *Weeping Willow:* Strong upward inner arch followed by heavy downward catenary whips loaded with narrow lanceolate leaves.
* **Nanite Advantage:** Full opaque leaf blades with real midrib creases eliminate stacked alpha-plane shimmer in sunlit canopies and allow physically accurate subsurface scattering in path tracers and Lumen.

### 2.2 Conifers & Needled Trees
* **Key Parameters:** Tier/whorl spacing, branch droop vs. tip upturn (phototropic tip curl), lower-crown shedding threshold (natural bare lower trunks on forest pines/redwoods), bark plate scale, needle length/count per fascicle, cone frequency.
* **Opaque Geometry Trick:** Instead of single-pixel alpha needle cards, each twig prototype uses **3D triangular-prism or V-folded needle clusters** grouped into tight sprays. At distance, Nanite Voxels collapse the spray smoothly into a shaded volumetric mass; up close, individual needles catch crisp specular highlights.

### 2.3 Palms & Cycads
* **Key Parameters:** Trunk lean/sweep curve, leaf-scar ring spacing & fibrous collar Skirt retention (dead hanging fronds for Washingtonia), frond count, phyllotactic spiral angle, rachis arc, **pinnate** (feather) vs. **palmate** (fan) splitting rules, leaflet tear jitter, coconut/date bunch count.
* **Geometry Efficiency:** Only 4–8 unique full-frond prototypes (with realistic torn tips and aged droop) are needed per palm tree, keeping assembly memory extremely small.

### 2.4 Ferns & Frond Plants
* **Key Parameters:** Frond count & radial rosette tilt, **pinnae** recursion depth (1 = simple, 2 = bipinnate, 3 = tripinnate), leaflet taper/curl, **circinate vernation** (uncoiling fiddlehead spiral parameter $u \in [0, 1]$), sori/spore bumps on undersides.
* **Solver Note:** Unfurling fiddleheads are a pure logarithmic/Archimedean spiral evaluation along the rachis tip—trivial in the shared spline representation and immediately striking in close-up Nanite renders.

### 2.5 Shrubs, Bushes & Hedges
* **Key Parameters:** Multi-stem basal origin count, crown bounding shape (freeform dome, clipped box/sphere/arch topiary via SDF volume), outer shell shear tolerance, flower cluster toggle (e.g., hydrangea/rhododendron).
* **Trimmed Hedges:** Space colonization attractors are clamped inside an analytic or mesh SDF; branches intersecting the clipping plane terminate into dense leafing nodes with slight clipped-stub detail—matching FoliMesh's topiary/hedge capability cleanly.

### 2.6 Vines, Ivies & Creepers
* **Key Parameters:** Target host mesh/BVH, cling distance & adhesion weight, light-seeking climb bias, bifurcation rate, aerial rootlet density, transition probability to **hanging catenary** shoots, bloom/berry clusters.
* **Two-Phase Solver:** Phase 1 runs a surface-steering particle walker querying the host BVH for surface normal & tangent projection; Phase 2 spawns gravity-hung catenary splines wherever shoots overshoot an edge or overhang.

### 2.7 Grasses, Reeds, Bamboo & Sedges
* **Key Parameters:** Clump radius, blade count & arching stiffness, V-crease fold depth, tip curl/wilt/dry-tip ratio, culm node interval (for bamboo/reeds), lateral node leaf sprays, seed head / plume geometry.
* **Nanite Quality Rule:** Every blade is a **4–8 segment tapered 3D V-folded strip** (not a flat alpha quad), providing crisp normal variation across the crease and zero mask overdraw even across dense meadows.

### 2.8 Herbaceous Groundcover, Wildflowers & Crops
* **Key Parameters:** Rosette vs. upright stem mode, petal count/whorls/cup curvature, disc floret phyllotaxis (sunflower Vogel spiral), sepal/calyx toggle, ear/cob/pod morphology (wheat, corn, beans).
* **Variation Hook:** A single recipe outputs an entire field-diversity pack by jittering `age`, `seed`, `lean`, and `seasonal_tint`.

### 2.9 Succulents, Cacti & Arid Flora
* **Key Parameters:** Divergence angle (default $137.508^\circ$), radial packing constant $c$, leaf cross-section profile (fat lens, keel, spoon), tip blush/spine, columnar rib count & helical twist (Saguaro/barrel cactus), cladode pad branching (prickly pear), areole spine cluster count.
* **Geometry Efficiency:** Succulents shine at Nanite fidelity—smooth subdivided fleshy rosettes with subsurface wax shading and tiny instanced 3D spines around each areole.

### 2.10 Fungi, Moss & Epiphytes
* **Key Parameters:** Host attachment mode (ground soil, rotting log, live bark side-normal), cap profile curve (bell, flat, funnel, shelf), gill density & depth, stipe curve/skirt annulus, cap wart/scale decals, moss tuft density & droop (Spanish moss / epiphytic strands).
* **Ecosystem Composition:** Fungi and bark moss can run as a **secondary colonization pass** consuming the finished `PlantGraph` of a host tree/log, scattering bracket shelves and moss cushions along shaded upward-facing bark normals using the voxel light grid.

### 2.11 Deadwood, Exposed Roots & Forest-Floor Debris
* **Key Parameters:** Break height & splinter jaggedness, hollow rot cavity SDF, peeling bark flap count, terrain-conforming root projection, fallen leaf curl factor, twig/bark-chip scatter ratios.
* **Reactive Integration:** Whenever a branch is pruned via `spawn_regrowth = true` or shed via Pałubicki self-pruning, Sylva can optionally leave a jagged broken cap stub on the parent trunk *and* emit the severed limb into a matching `debris.usdc` layer.

---

## 3. Art Style Profiles (FoliMesh Parity)

Every family works with a swappable `StyleProfile` controlling geometry quantization, normal smoothing, and material generation without rewriting growth recipes:

* **`nanite_realistic`** *(default)*: Opaque high-detail 3D leaves/needles, veined relief, bark displacement, collar blending, MaterialX PBR + SSS.
* **`realtime_cards`**: Traditional atlas-baked twig cards + budget-solved LOD0–LOD3 + impostor for non-Nanite targets.
* **`stylized_painterly` / `toon`**: Stepped color ramp textures, thickened leaf clusters, strongly bent crown-centroid normals for fluffy cohesive shading.
* **`low_poly` / `faceted`**: Flat-shaded rings, angular leaf polyhedra, vertex-color palettes (zero texture dependency).
* **`voxel` / `pixel`**: Post-meshing voxelization of the `PlantGraph` geometry into palette-quantized cubes or nearest-neighbor pixel cards.
