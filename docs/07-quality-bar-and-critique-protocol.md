# Quality Bar & Critique Protocol

This document defines the **local toolchain facts**, **headless visual capture harness**, **4-persona critique rubric**, **iterative improvement protocol**, and **single-goal exit bar** used to build Sylva end-to-end and verify photorealistic quality and usability without guessing.

---

## 1. Local Environment & Automated Verification Harness

### 1.1 Verified Host Toolchain
| Tool / Dependency | Verified Status | Implication |
|---|---|---|
| `rustc` / `cargo` | **1.100.1** | Modern Rust available; build core crates in pure Rust with zero C++. |
| `openusd` / `openusd-schemas` | **0.9.0** on crates.io | Pure-Rust `.usda`/`.usdc`/`.usdz` read/write backend (`mxpv/openusd`). |
| `/usr/bin/usdchecker` | **Available (macOS built-in)** | Validates full USD stages, all variant combinations, payloads, and asset references. |
| `python3` | **3.15.0** (no `pxr` module) | Use `python3 -m py_compile` for plugin syntax checks; do **not** block waiting for Pixar's C++ USD SDK. |
| `usdview` / `blender` / `maturin` / `uv` | **Not installed** | Visual verification relies on Sylva's own **headless `wgpu` offscreen renderer** (`sylva render` & `sylva-studio --snapshot`). |

### 1.2 Four Automated Verification Layers
Every phase must pass all applicable layers before moving forward:

1. **Tests & Determinism (`cargo test --workspace`):**
   * Unit tests for `LineageId` PRNG, Pipe Model area conservation, Bishop/RMF frame continuity, Runions venation, voxel light propagation, LOD budget accuracy, and USD serialization.
   * **Bit-identical determinism test:** generating the same recipe & seed on `1` thread vs. full `rayon` thread pool must produce byte-identical geometry buffers.
   * **`openusd` round-trip test:** read back emitted `.usda`/`.usdc` layers and assert expected prims, relationships, `variantSets`, `payload`s, and `PointInstancer` arrays.
2. **USD Compliance (`/usr/bin/usdchecker`):**
   * Run `/usr/bin/usdchecker <asset>.usda` (without `--skipVariants`, so **all** variant combinations are checked) on every exported preset.
   * **Requirement:** **0 errors** across every layer, payload, and `.usdz` bundle.
3. **Performance Benchmarks (`cargo run --release -p sylva-cli -- bench`):**
   * Hero tree Nanite assembly (growth + prototypes + meshing + `.usdc` write): **< 50 ms**.
   * Shrub / vine patch (including BVH cling queries): **< 25 ms**.
   * Grass / fern / groundcover tuft: **< 2 ms**.
   * Merged fallback hero mesh (2–5M tris): **< 250 ms**.
4. **Headless `wgpu` Visual Captures (Inspected with `read_file`):**
   * `sylva render` renders offscreen PBR + foliage SSS frames to PNG (no window required) so every visual claim is backed by inspecting actual rendered pixels.
   * `sylva-studio --snapshot` renders actual `egui` + `wgpu` UI panels and overlays to PNG so usability and layout are critiqued visually, not guessed from code.

---

## 2. Mandatory Visual Capture Specification

Save captures under `/Users/rje/src/rust/sylva/renders/round_<NN>/` and open **every** PNG directly with `read_file` during critique:

### 2.1 Per-Species 1600×1600 2×2 Contact Sheet (`<species>_sheet.png`)
| Quadrant | Framing & Purpose |
|---|---|
| **Top-Left** | Full silhouette (orthographic/low-FOV side view) with **1.8 m human scale mannequin**, meter grid, and ground shadow. |
| **Top-Right** | 3/4 sunlit hero shot with **PBR + foliage SSS translucency**, soft contact shading, and natural sky gradient. |
| **Bottom-Left** | Close-up of **trunk bark fissures, root buttress flare, and primary branch-collar junction** (exposes RMF twists, floating tubes, or smooth clay bark). |
| **Bottom-Right** | Close-up of **terminal twigs, petioles, and 3D veined opaque leaves/needles/fronds/petals** (exposes flat cards, detached leaves, or blocky silhouettes). |

### 2.2 Required Cross-Cutting Capture Sheets
* **Season Strip (`<species>_seasons.png`):** Side-by-side **Spring / Summer / Autumn / Winter** renders driven by the exported USD `season` VariantSet.
* **Seed Variance Strip (`<species>_seeds.png`):** **4 distinct seeds** side-by-side verifying organic diversity with consistent species identity.
* **11-Family Ecosystem Gallery (`ecosystem_gallery.png`):** One hero render per botanical family (11 tiles) checking cross-family variety and scale harmony.
* **Diagnostic Sheet (`<species>_diag.png`):** 2×2 grid showing **(a)** Wireframe / Triangle Density heatmap, **(b)** Prototype Cluster ID colors, **(c)** Branch Order + `UsdSkel` bones, and **(d)** Voxel Light / `occlusion_rank` slice.
* **LOD Comparison Strip (`<species>_lods.png`):** Side-by-side **`nanite` vs. `LOD0` / `LOD1` / `LOD2` / `LOD3`** with triangle counts printed in captions.
* **`sylva-studio` UI Screenshots (`studio_*.png`):** Full-window captures of **(a)** Quick Mode, **(b)** Graph / Hierarchy Mode, **(c)** Leaf / Prototype Lab, and **(d)** Sculpting / Scissor preview mode.

---

## 3. The 4 Critique Personas & Scoring Rubrics

Score every persona **1–10** (to one decimal place). Any triggered **auto-fail** caps that persona at **≤ 5.0** and blocks phase completion until resolved.

### Persona 1 — Senior Botanical & Foliage Art Director (*"The Realist"*)
Judges whether a oneshot asset looks **photorealistically alive** alongside film/AAA scans.
* **Scores:**
  * Species-accurate macro silhouette & crown asymmetry (weeping willow actually drapes; birch has tall narrow airy leader; oak has spreading gnarly boughs; spruce drops tiered whorls).
  * Branching proportions, fork angles, Pipe Model taper, and interior negative space (canopy has natural "sky holes" instead of a solid blob).
  * Bark macro-displacement, root buttress flare, and seamless branch-collar junctions.
  * Authentic twig/petiole attachment and multi-order micro-branching inside prototypes.
  * 3D opaque leaf/needle/frond curvature, Runions venation relief, margin serration/lobing, SSS glow, and subtle per-leaf tint/senescence variation.
* **Auto-Fail Triggers:**
  * Floating or visibly disconnected leaves, twigs, cones, or fruit.
  * Harsh intersecting cylinder forks or sudden $180^\circ$ bark UV twists.
  * Flat 2D quad leaves in the `nanite` profile.
  * Uniform plastic/neon green canopy with zero tonal or roughness variation.
  * Obvious stamped/grid-like repetition of twig prototypes in the 3/4 view.
  * Generic "lollipop" or "broccoli" tree silhouettes.

### Persona 2 — AAA Unreal Engine 5.7 Technical Artist (*"The Nanite & Pipeline Critic"*)
Judges whether exported USD assets actually drop into **UE5.7 Nanite Foliage, Solaris, and VFX pipelines** cleanly.
* **Scores:**
  * **0% alpha-masked triangles** in the `nanite` profile (no `opacityThreshold` cutout cards).
  * Balanced triangle density & spatial ordering for Nanite clustering (no wasted 1 mm micro-slivers or sparse stretched bark polygons).
  * Clean twist-free RMF UVs, valid normals/tangents, watertight end caps on stubs/trunks.
  * Effective Synthetic Silviculture prototype reuse (10–40× memory savings vs. flattened hero).
  * Physically grounded `UsdSkel` hierarchy (32–128 bones, valid rest/bind transforms, mass/center-of-mass/stiffness/wind-area attrs) + Pivot Painter 2.0 primvars.
  * Clean UE5.7 `NaniteAssemblyRootAPI` / `NaniteAssemblyExternalRefAPI` / `NaniteAssemblySkelBindingAPI` authoring (`--target ue5.7`) and dual `MaterialX` + `UsdPreviewSurface` bindings.
  * **`/usr/bin/usdchecker` 0 errors** across all variants, clean composition arcs (`payload`, `references`, `variantSets`, `over`), latency targets met, and bit-identical thread determinism.
* **Auto-Fail Triggers:**
  * Any `/usr/bin/usdchecker` error on a preset or variant.
  * Any alpha-masked triangle in `nanite` profile.
  * Non-deterministic output across thread counts.
  * Missing/broken `payload`, `variantSets`, or prototype references.

### Persona 3 — Environment Artist & SpeedTree/FoliMesh Veteran (*"The Usability & Workflow Critic"*)
Judges whether working inside **`sylva-studio`, CLI, and recipes** feels fast, legible, and empowering.
* **Scores:**
  * Oneshot clarity: opening a species immediately frames a compelling hero plant with sensible defaults and clear 1.8 m scale.
  * Uncluttered, legible dockable layout (`egui_dock`): clear hierarchy, crisp contrast, readable labels, no clipped/overlapping widgets in `studio_*.png`.
  * Intuitive **Quick Mode** (FoliMesh-style) vs. **Graph Mode** (SpeedTree-style) switching on the same recipe.
  * Actionable **Telemetry & Nanite Health HUD** (unique vs. effective tris, prototypes, bones, ms timings, pass/fail badges).
  * Delightful **Leaf/Prototype Lab**, spline curve editors, Seed Carousel, and non-destructive Edit Stack / Scissor feedback.
  * Human- and AI-readable TOML recipes and clean CLI output (`sylva build`, `sylva render`, `sylva bench`).
* **Auto-Fail Triggers:**
  * Clipped, overlapping, or unreadable UI panels in captured screenshots.
  * Blocking UI rebuilds or broken Draft/Hero async separation.
  * Confusing/undocumented recipe parameters or silent export failures.

### Persona 4 — Botanical Breadth & Ecosystem Curator (*"The Diversity Critic"*)
Judges whether Sylva genuinely covers **all 11 foliage families** as distinct biological morphologies—not reskinned broadleaf trees.
* **Scores:**
  * Every one of the 11 families ([Foliage Taxonomy](03-foliage-taxonomy.md)) displays its true morphological signature:
    1. Broadleaf trees (distinct oak vs. birch vs. willow silhouettes)
    2. Conifers (tiered whorls, tip upturn, 3D prismatic needle fascicles, cones)
    3. Palms & Cycads (ringed scar trunk, fibrous skirt, pinnate & palmate fronds)
    4. Ferns (bipinnate/tripinnate fronds + coiled fiddlehead spirals)
    5. Shrubs, Bushes & Hedges (multi-stem basal branching + crisp SDF topiary clipping)
    6. Vines & Ivies (genuine BVH host-surface clinging + hanging catenary shoots)
    7. Grasses, Reeds & Bamboo (3D V-creased blades, hollow jointed culms, seed plumes)
    8. Wildflowers & Crops (basal rosettes, Vogel disc florets, 3D cupped petals, wheat/corn ears)
    9. Succulents & Cacti (golden-angle fleshy rosettes, fluted helical ribs, areole spine clusters)
    10. Fungi, Moss & Epiphytes (host-bark normal colonization, true 3D gill fins, bracket shelves)
    11. Deadwood, Roots & Debris (splintered break caps, hollow rot cavities, terrain-conforming roots, leaf litter)
  * Cross-family scale consistency against the 1.8 m mannequin and cohesive PBR shading.
  * **≥ 25 curated species recipes** delivering strong visual diversity on the first seed.
* **Auto-Fail Triggers:**
  * Any of the 11 families missing or unrendered in `ecosystem_gallery.png`.
  * Two distinct families sharing visibly identical silhouette/growth logic (e.g., palm built like a bare oak, grass rendered as flat alpha quads, succulent built without Vogel phyllotaxis).

---

## 4. Iterative Critique Protocol & `CRITIQUE_LOG.md`

### 4.1 Keeping Critiques Honest (Unanchored Passes)
Whenever subagents are available, run each persona critique as an **independent read-only critic subagent** given *only* the rendered PNG paths, benchmark/telemetry numbers, and `usdchecker` output—**not** the author's self-justification. Otherwise, perform a separate explicit inspection pass reading every PNG via `read_file` and listing concrete visible defects before touching code.

### 4.2 Required Log Format (`/Users/rje/src/rust/sylva/CRITIQUE_LOG.md`)
Record every critique round persistently:

```markdown
## Round <N> — Phase <X> (<Focus>)
- **Artifacts:** `renders/round_<NN>/...`
- **Automated Checks:** tests (PASS/FAIL), `usdchecker` (0 errors / N errors), bench (ms), determinism (PASS/FAIL)
- **Scores:**
  - The Realist (Art Director): X.X / 10
  - The Nanite & Pipeline Critic (UE5.7 Tech Art): X.X / 10
  - The Usability & Workflow Critic (Env Art): X.X / 10
  - The Diversity Critic (Ecosystem Curator): X.X / 10
  - **Average:** X.X / 10 | **Auto-Fails:** none / [list]
- **Top Concrete Defects Found (with PNG quadrant refs):**
  1. ...
- **Targeted Fixes Applied:**
  1. ...
- **Delta vs. Previous Round:** +X.X avg
```

### 4.3 Quantitative Pass Bars
* **Zero auto-fail triggers** across all 4 personas.
* **Average score ≥ 8.5 / 10** across all 4 personas.
* **Minimum score ≥ 8.0 / 10** on every individual persona (no weak leg hidden by a high average).
* **Minimum iteration counts:**
  * **Phase 1 (5 flagship trees + lean viewer):** at least **2** full render → critique → fix → re-render rounds.
  * **Phase 2 (all 11 families, ≥ 25 presets):** at least **2** full gallery critique → fix → re-render rounds.
  * **Phases 3–4 (wind/LODs/Nanite + full Studio UI/sculpting/MCP):** at least **1** full diagnostic/UI/pipeline critique → fix → re-render round.

---

## 5. Single-Goal Scope & Guardrails

* **Required in a single autonomous `/goal` run:** Phases **0 → 1 → 2 → 3 → 4** end-to-end in pure Rust (zero C++ compiler needed).
* **`sylva-py` / `usdview` `PluginContainer`:** Author complete PyO3 Rust bindings + Python `PluginContainer` source files and verify Python syntax with `python3 -m py_compile` (since `pxr`/`usdview`/`maturin` are not installed on this host, document runtime installation steps cleanly rather than blocking on compiling Pixar's C++ USD SDK).
* **Stretch goal (Phase 5):** Only attempt the 10k-plant compute ecosystem simulator and optional ~200-LOC C++ `SdfDynamicFileFormat` shim *after* Phases 0–4 meet every test, benchmark, `usdchecker`, and persona pass bar.
