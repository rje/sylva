# Implementation Roadmap

Sylva follows a **procedural-first** sequence: nail **oneshot photorealistic foliage across diverse botanical families** before investing in heavy manual authoring, sculpting, or node-graph UI. The early `sylva-studio` app stays intentionally lean—just a blazing-fast PBR/SSS viewer with species/seed/age/season controls—so we can visually tune botanical realism in seconds.

---

## Procedural-First Strategy: The 6 Levers of Oneshot Realism

What separates a *single-command photorealistic asset* from an obviously procedural tree:

1. **Biological growth over toy geometry:** Pałubicki voxel light competition, extended Borchert–Honda resource allocation, self-pruning of shaded limbs, Pipe Model taper, root buttress flaring, and subtle gnarl/phototropism produce silhouettes that read as *real species* from the first seed.
2. **Authentic twig & shoot assemblies:** 16–32 Synthetic Silviculture opaque 3D twig/spray/frond prototypes (with petioles, buds, and multi-order micro-branching) replace floating individual leaves pasted directly onto boughs.
3. **Real 3D veined leaves & needles:** Runions auxin-driven venation drives lobed/serrated outlines, physical midrib V-folds, camber, tip curl, phototropic leveling, and packed height/normal/thickness/SSS/senescence maps.
4. **Seamless woody surfaces:** Double-reflection Bishop (RMF) frames, branch-collar flaring + narrow-band SDF blending on hero forks, continuous longitudinal UVs, and procedural bark macro-displacement + PBR baking (albedo, normal, roughness, height, AO/moss).
5. **Species-specific morphological solvers:** Dedicated botanical rules for conifers, palms, ferns, shrubs/hedges, grasses/bamboo, vines, wildflowers/crops, succulents/cacti, fungi/moss, and deadwood—never forcing every plant through one generic tree template.
6. **Fast visual feedback loop:** A lean `sylva-studio` `wgpu` previewer + instant `.usdc` export lets every algorithm tweak be judged immediately at close-up and silhouette distances.

---

## Phase 0 — Workspace Bootstrap & Pure-Rust USD Spike
**Goal:** Lock down pure-Rust `.usdc` compatibility with Pixar's official USD runtime before writing complex geometry.

* **Deliverables:**
  * Initialize Cargo workspace (`sylva-core`, `sylva-growth`, `sylva-mesh`, `sylva-species`, `sylva-usd`, `sylva-cli`, `sylva-studio`).
  * Integrate `mxpv/openusd`; verify writing a test layered asset containing `payload`, `references`, `variantSets`, `UsdGeomMesh`, `UsdGeomPointInstancer`, `UsdPreviewSurface`, and `UsdSkel`.
  * Validate output with `usdchecker` (via `usd-core` Python wheel) and open cleanly in `usdview`.
  * Implement deterministic `LineageId` PRNG (`splitmix64`) and base SoA `PlantGraph` IR in `sylva-core`.
* **Exit Criteria:**
  * Sample layered `.usda` + `.usdc` + `PointInstancer` passes `usdchecker` with 0 errors and renders in `usdview`.
  * Zero C++ compiler required to run `cargo build --workspace`.

---

## Phase 1 — Oneshot Realistic Trees (Broadleaf + Conifer) & Lean Viewer
**Goal:** Produce SpeedTree-beating **oneshot hero trees** from a single species recipe + seed, with a fast PBR viewer for look-dev.

* **Deliverables:**
  * **`sylva-growth` (biological realism first):**
    * **Pałubicki self-organizing solver** with 3D voxel light/shadow propagation grid, extended Borchert–Honda resource allocation, apical dominance, and natural self-pruning.
    * **Whorled conifer solver** (tier spacing, tip phototropic upturn, lower-crown shedding) + fast **Weber–Penn** parametric mode.
    * **Pipe Model / Da Vinci radius scaling** + harmonic root buttress flaring.
  * **`sylva-mesh` (Nanite-quality opaque surfaces):**
    * Double-reflection Bishop (RMF) generalized-cylinder sweeper with twist-free longitudinal UVs.
    * **Branch-collar junction blending** (socket flare collars + narrow-band SDF stitching on hero trunk/bough forks).
    * **Runions leaf venation solver** + 3D opaque cupped/lobed leaf & prismatic needle-fascicle meshers baking height/normal/thickness/SSS/senescence textures.
    * **Procedural bark PBR baker** (tileable albedo, normal, roughness, height, AO/moss cavity) + macro-displacement along RMF normals.
    * **Synthetic Silviculture prototype library:** 16–32 unique opaque twig/spray prototypes bucketed by `(light_exposure, vigor, age, droop)`.
  * **`sylva-usd`:** Layered Nanite export (`<species>.usda`, `proxy.usdc`, `geo_nanite.usdc`, `prototypes.usdc`, `mtl.usda`) with `season` VariantSets.
  * **`sylva-cli`:** `sylva build recipes/english_oak.toml --seed 42 --out out/oak/`.
  * **5 flagship oneshot presets:** **English Oak**, **Silver Birch**, **Weeping Willow**, **Scots Pine**, **Norway Spruce**.
  * **`sylva-studio` (lean previewer):** Pure-Rust `wgpu` + `egui` instanced PBR/SSS viewport, orbit/pan/zoom camera, 1.8 m scale mannequin, species/seed/age/season picker, async Draft/Hero rebuild loop, telemetry HUD, and one-click Export USD—no heavy editor chrome yet.
* **Exit Criteria:**
  * All 5 flagship presets read as unmistakable real-world species on the **very first seed** with zero manual edits and **0% alpha-masked triangles**.
  * Hero oak assembly generates and writes `.usdc` in **< 50 ms** (release build); bit-identical across thread counts.
  * Lean viewer runs at **60+ FPS** (`< 16 ms` draft scrub) and exported USD passes `usdchecker` and renders cleanly in `usdview`.

---

## Phase 2 — Oneshot Realism Across All 11 Foliage Families
**Goal:** Achieve full FoliMesh + SpeedTree botanical breadth with every family generating photorealistic opaque 3D assets in one shot.

* **Deliverables:**
  * Dedicated morphological solvers, opaque 3D organ meshers, and curated realistic presets for all remaining families from [Foliage Taxonomy](03-foliage-taxonomy.md):
    * **Palms & Cycads:** ringed leaf-scar trunk, fibrous skirt, pinnate & palmate V-folded fronds, fruit bunches.
    * **Ferns & Frond Plants:** recursive bipinnate/tripinnate fronds + circinate fiddlehead spirals + underside sori bumps.
    * **Shrubs, Bushes & Hedges:** multi-stem basal Space Colonization + analytic/mesh SDF topiary clipping.
    * **Grasses, Reeds, Bamboo & Sedges:** 3D V-creased tapered blades, jointed hollow culms, 3D seed plumes.
    * **Vines, Ivies & Creepers:** BVH surface-cling agent + aerial rootlets + catenary hanging shoots.
    * **Herbaceous, Wildflowers & Crops:** basal rosettes, Vogel-spiral disc florets, 3D cupped petals, wheat/corn ears.
    * **Succulents, Cacti & Arid Flora:** Vogel golden-angle fleshy rosettes, fluted helical stems, areole/spine instancers.
    * **Fungi, Moss & Epiphytes:** secondary bark-normal colonization pass + cap/gill/stipe lathe + bracket shelves.
    * **Deadwood, Exposed Roots & Debris:** splintered break caps, hollow cavities, terrain-conforming roots, fallen leaf litter.
* **Exit Criteria:**
  * **≥ 25 photorealistic oneshot species recipes** spanning all **11 families**, visually checked against botanical reference photos in `sylva-studio` and `usdview`.
  * Grass/groundcover tuft generation **< 2 ms**; shrub/vine patch **< 25 ms**; hero trees **< 50 ms**.
  * Every preset passes `usdchecker` with 0 errors and emits 0% alpha-masked triangles in the `nanite` profile.

---

## Phase 3 — Wind Rigging, UE5.7 Nanite Assemblies & Budget LOD Fallback
**Goal:** Make every oneshot asset production-ready across UE5.7 Nanite Foliage, offline VFX, and classic non-Nanite game engines.

* **Deliverables:**
  * **Dual Wind Baker:** `UsdSkel` + bone mass/center-of-mass/stiffness/drag-area + UE5.7 `NaniteAssemblyRootAPI` / `NaniteAssemblyExternalRefAPI` / `NaniteAssemblySkelBindingAPI` schemas **plus** Pivot Painter 2.0 primvars.
  * **Dual Material Binding:** `MaterialX` (`mtlx`) + `UsdPreviewSurface` + Unreal material hints.
  * **Analytic Triangle-Budget LOD Solver:** Binary-search segment/ring scaling + fixed silhouette skeleton + inner-first `occlusion_rank` leaf pruning + octahedral impostor baker for the `lod` profile.
  * **Art Style Profiles:** `nanite_realistic`, `realtime_cards`, `stylized_painterly`, `toon`, `low_poly`, `voxel`.
  * **`sylva-studio` (diagnostics & look-dev):** Wireframe/Density, Prototype Cluster IDs, Branch Order/`UsdSkel`, and Voxel Light slice overlays; **live GPU wind playback**; **Leaf/Prototype Lab** mini-viewport; LOD split-screen comparison; Nanite checklist health badges.
* **Exit Criteria:**
  * Generated hero oak imports into **UE5.7** as a working Nanite Skeletal Assembly with Dynamic Wind.
  * `lod` profile hits requested triangle budgets within **±3%** across LOD0–LOD3 with verified silhouette retention.

---

## Phase 4 — Full Interactive Authoring UI, Sculpting, `usdview` Sync & MCP
**Goal:** Layer full SpeedTree/FoliMesh interactive authoring and AI automation cleanly on top of the rock-solid procedural core.

* **Deliverables:**
  * **`sylva-studio` (full authoring suite):** SpeedTree-style **Generator DAG node graph**, interactive **spline curve editors**, parallel 6–12 thumbnail **Seed Variation Strip**, non-destructive **Edit Stack** (undo/redo), and `"Sync to usdview"` hot-reload bridge.
  * **Reactive Sculpting Ops:** FoliMesh-style **gardener scissor tool** (`prune_plane` with live cut preview, dormant-bud regrowth & debris emission), GPU branch picking + draggable `guide_spline` handles, and 3D force/obstacle gizmos (incl. host `.usd`/`.obj` import).
  * **`sylva-py` (PyO3 + `maturin`):** Python API + **`usdview` `PluginContainer`** for in-shot tweaking and live reload—**0 lines of C++**.
  * **MCP Server (`sylva-studio --mcp`):** Structured tools letting AI agents create species recipes, tweak/prune plants live in the viewport, and export composed biome packs.
* **Exit Criteria:**
  * Interactive sculpting and graph edits refresh in `sylva-studio` / `usdview` in **< 100 ms**.
  * An AI agent connected via MCP can assemble a matched biome pack and export a composed forest `.usda` stage end-to-end.

---

## Phase 5 — Forest-Scale Ecosystems & Optional Dynamic USD Plugin
**Goal:** Massive competing-forest simulation and seamless live procedural payloads across third-party DCCs.

* **Deliverables:**
  * **Multi-plant ecosystem simulator** (optional `wgpu` compute voxel light grid) for self-thinning, canopy stratification, and biome scatter exporting a single `PointInstancer` forest stage.
  * **Optional Tier-2 `SdfDynamicFileFormat` C++ shim** (`extras/sylva-usd-plugin/`, ~200 LOC): lets Houdini Solaris, Maya, and `usdview` resolve `payload = @oak.sylva@` dynamically on demand with thread-safe LRU caching.
* **Exit Criteria:**
  * 10,000+ interacting plants simulate and export as a lazy-loaded layered USD forest in seconds.
  * `payload = @oak.sylva@` resolves live inside `usdview` / Solaris while respecting downstream `over` overrides.

---

## Key Risks & Mitigations

| Risk | Mitigation |
|---|---|
| **"Synthetic CG look" on oneshot presets** | Validate every family side-by-side against botanical reference photos (silhouette, branching order angles, bark fissures, leaf density/clumping, understory hollowing) before moving to UI polish. |
| **`mxpv/openusd` missing a schema/feature** (e.g., niche `UsdSkel` or `MaterialX` syntax) | Validate every phase with Pixar's `usdchecker` via `sylva-py`; upstream small PRs or emit clean generic typed prims / raw `.usda` fragments for metadata-heavy layers (`mtl.usda`, `<species>.usda`). |
| **UE5.7 `NaniteAssembly*API` schema drift** across engine versions | Isolate Unreal-specific schema attributes behind an optional `--target ue5.7` flag in `sylva-usd`; keep core USD layers strictly standard OpenUSD. |
| **Branch-collar SDF blending slowing generation** | Restrict SDF blending strictly to hero `order 0→1` forks inside tight local bounding boxes; use fast socket flare collars on higher-order limbs. |
| **Prototype repetition visible in hero close-ups** | Generate 16–32 distinct prototypes bucketed by light/vigor/droop + randomized roll/scale/seasonal tint; promote outermost hero tips to unique meshes when desired. |
