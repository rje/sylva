# Sylva

**Working codename:** *Sylva* — a blazing-fast, Rust-native, Nanite-quality procedural foliage generator with first-class OpenUSD composition support and **zero required C++** in the core stack.

Sylva is designed to replace proprietary foliage tools like **SpeedTree** and **FoliMesh** in modern game, VFX, and digital-twin pipelines by combining biologically inspired botanical growth, opaque micro-geometry assembly workflows (UE5.7 Nanite Foliage ready), and layered OpenUSD output driven by deterministic, human- and AI-editable recipes.

---

## Vision & Goals

1. **Procedural-first, oneshot realism:** Generate photorealistic, species-accurate foliage across all 11 botanical families straight from a recipe + seed—no manual sculpting required to get a convincing hero asset. Heavy interactive sculpting and node-graph chrome layer on *after* the procedural core nails realism.
2. **SpeedTree-level botanical fidelity, without the legacy alpha-card baggage:** Generate hero trees, understory, groundcover, vines, aquatic/arid plants, fungi, and deadwood with real 3D opaque leaves, needles, petals, and bark micro-relief—ready for Nanite Voxels/Assemblies and offline path tracing alike.
3. **FoliMesh-level breadth and usability, with open recipes:** Support the full ecosystem taxonomy across realistic and stylized art directions, reactive gardener-style pruning/sculpting, budget-driven LODs for non-Nanite targets, and native MCP/AI-agent controllability.
4. **Blazing-fast, deterministic generation:** Data-oriented Rust (SoA IR, `rayon` parallelism, lineage-hashed PRNG, and Synthetic Silviculture prototype instancing) targeting interactive iteration and massive headless batch generation.
5. **First-class OpenUSD citizenship:** Emit layered `.usda` / `.usdc` / `.usdz` assets designed around **composition arcs** (`payload`, `references`, `variantSets`, `over`), `UsdGeomPointInstancer`, `UsdSkel`, `MaterialX` + `UsdPreviewSurface`, and Unreal Engine 5.7 `NaniteAssembly*API` schemas.
6. **Zero C++ core + native interactive Studio UI:** Write the growth kernel, meshing engine, texture baker, USD exporter, CLI, Python/`usdview` bridge, and the **`sylva-studio` interactive `wgpu` + `egui` authoring/viewing UI** entirely in **Rust** (plus thin Python for `usdview`/DCC integration). Only an optional, late-phase `SdfDynamicFileFormat` shim touches ~200 lines of C++ if live procedural payloads are needed across third-party USD hosts.

---

## Core Design Pillars

| Pillar | Decision |
|---|---|
| **Language & Runtime** | Pure **Rust** core workspace; **`sylva-studio`** native interactive UI (`wgpu` + `egui` / `egui_dock`); `mxpv/openusd` for zero-C++ `.usda`/`.usdc`/`.usdz` authoring; **PyO3** bridge for `usdview` (`PluginContainer`), Houdini, Blender, and `usdchecker`. |
| **Geometry Strategy** | **Nanite-first opaque 3D geometry** (no mandatory alpha-cutout cards) + **modular prototype instancing** (8–32 unique high-detail opaque twig/frond/shoot modules instanced per species via `PointInstancer` / Nanite Assemblies). Automatic **budget-driven LOD solver** & impostor baker for non-Nanite engines. |
| **Growth Engine** | Unified **multi-paradigm solver** writing into one Structure-of-Arrays (SoA) `PlantGraph` IR: parametric (Weber–Penn), space colonization (Runions), self-organizing hormonal/light competition (Pałubicki), plus specialized solvers for palms, ferns, vines, grasses, succulents, fungi, and deadwood. |
| **Determinism & Non-Destructive Editing** | Lineage-hashed PRNG (`hash(species_seed, parent_hash, child_index)`) ensures bit-identical parallel generation and stable sibling shapes when a user prunes or sculpts a branch. Edits are stored as declarative recipe ops. |
| **Wind & Animation** | Dual bake from the same skeleton: **`UsdSkel` + `NaniteAssemblySkelBindingAPI`** (mass, center of mass, drag area per bone for UE5.7 Dynamic Wind) **and** universal shader wind primvars / Pivot Painter 2.0 attributes. |
| **USD Integration** | Tier 1 (zero C++): layered baked USD assets with `payload`, `variantSets` (`profile`, `lod`, `season`, `seed`), and `usdview` live-reload plugin. Tier 2 (optional): ~200-line C++ `SdfDynamicFileFormat` shim for live `payload = @oak.sylva@` composition arcs. |

---

## Performance & Quality Targets

| Metric | Target | Notes |
|---|---|---|
| **Hero tree (Nanite Assembly)** | **< 50 ms** | Full opaque 3D bark + 16 unique opaque twig/leaf prototypes + `PointInstancer` + `UsdSkel` + `.usdc` write (release build, modern multi-core CPU). |
| **Hero tree (merged single mesh, 2–5M tris)** | **< 250 ms** | Flattened fallback mesh with collar welding and procedural bark displacement. |
| **Grass / fern / groundcover tuft** | **< 2 ms** | Suitable for generating thousands of species/seed variants in seconds. |
| **Shrub / vine patch** | **< 25 ms** | Including obstacle raycast/BVH cling queries. |
| **Hero asset alpha-masked triangles** | **0%** | In `nanite` profile; optional `cards` / `lod` profile emits traditional atlas cards when requested. |
| **Memory footprint per species (assembly)** | **10–40× smaller** | Than flattened per-leaf geometry via Synthetic Silviculture prototype reuse. |
| **Reproducibility** | **100% bit-identical** | Across thread counts for the same recipe and seed (deterministic lineage hashing). |
| **Interactive viewport (`sylva-studio`)** | **60–120 FPS** | Instanced `wgpu` preview at 10M+ effective tris; `< 16 ms` draft scrub while dragging, `< 50 ms` hero refine on release. |
| **USD Compliance** | **`usdchecker` clean** | Validated against Pixar's official `usd-core` runtime via `sylva-py` / CI. |

---

## Documentation Index

1. **[Competitive & Research Deep Dive](docs/01-competitive-and-research-deepdive.md)** — Analysis of SpeedTree 9/10, FoliMesh (v2), and UE5.7 Nanite Foliage / PVE, alongside the foundational academic papers (Weber–Penn, Runions, Pałubicki, Pirk, Makowski, Pipe Model, Phyllotaxis, Bishop frames, and branch-junction blending).
2. **[System Architecture](docs/02-system-architecture.md)** — End-to-end pipeline diagram, Rust workspace crate layout, SoA `PlantGraph` IR sketches, performance architecture (lineage hashing, Synthetic Silviculture prototypes, voxel light fields, triangle-budget LOD solver), reactive sculpting ops, and dual wind baking.
3. **[Foliage Taxonomy](docs/03-foliage-taxonomy.md)** — Architectural matrix and solver/meshing/instancing specs for **11 botanical families** covering everything from broadleaf/conifer canopy trees to palms, ferns, shrubs/hedges, vines, grasses/bamboo, wildflowers/crops, succulents/cacti, fungi/moss, and deadwood/debris.
4. **[USD & Nanite Pipeline](docs/04-usd-and-nanite-pipeline.md)** — Layered USD asset structure, concrete `.usda` examples (composition arcs, UE5.7 `NaniteAssembly*API`, shot-level `over` overrides), pure-Rust `mxpv/openusd` + `sylva-py`/`usdview` workflow, optional Tier-2 `SdfDynamicFileFormat` shim, and the Nanite-quality opaque asset checklist.
5. **[Implementation Roadmap](docs/05-roadmap.md)** — Procedural-first phased build plan (Phases 0–5): nails oneshot realistic broadleaf/conifer trees (Phase 1) and all 11 foliage families (Phase 2) with a lean previewer first, then layers UE5.7 wind/LODs (Phase 3), full Studio authoring/sculpting/`usdview`/MCP (Phase 4), and forest-scale ecosystems (Phase 5).
6. **[Interactive Studio UI (`sylva-studio`)](docs/06-interactive-studio-ui.md)** — Design of the pure-Rust `wgpu` + `egui` interactive authoring and viewing application: instanced Nanite-scale viewport, async draft/hero scrubbing, Quick & Graph modes, curve editors, Leaf/Prototype Lab, diagnostic overlays, gardener sculpting, seed carousel, and `usdview`/MCP live sync.
7. **[Quality Bar & Critique Protocol](docs/07-quality-bar-and-critique-protocol.md)** — *(Replaced by [Goal and Scorecard](docs/GOAL.md); kept for history.)* Verified local toolchain facts, headless `wgpu` visual capture specs (2×2 contact sheets, season/seed/LOD/UI renders), the 4 critique personas with scoring rubrics and auto-fail triggers, `CRITIQUE_LOG.md` format, and single-goal exit bars.
8. **[Performance](docs/08-performance.md)** — Separate budgets for Nanite-style and traditional engines, what published guidance says, and how the detail levels are built.
