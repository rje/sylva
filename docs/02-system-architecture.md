# System Architecture

Sylva is architected as a **modular, data-oriented Rust workspace** with zero C++ dependencies in the core stack. Every growth paradigm compiles into the same Structure-of-Arrays (SoA) botanical IR, enabling shared meshing, prototype synthesis, wind baking, LOD solving, and layered OpenUSD output.

---

## 1. End-to-End Pipeline

```mermaid
flowchart TD
    A["Species Recipe (TOML / JSON / USDA)"] --> C["Recipe Resolver & Lineage Hasher"]
    B["Reactive Edit Ops (Prune / Guide / Force / Style)"] --> C
    C --> D["Hybrid Growth Kernel (sylva-growth)"]
    D -->|"Parametric / Space-Col / Self-Org / Specialized"| E["PlantGraph IR (SoA Flat Arrays)"]
    E --> F["Pipe Model & Mass/Area Pass"]
    F --> G["Synthetic Silviculture Module Selector"]
    G --> H["Parallel Mesher (sylva-mesh)"]
    H -->|"Bishop-Frame Sweep + Collar Blend + Bark Disp"| I["Macro Skeleton Mesh"]
    H -->|"Runions Venation + 3D Opaque Lamina"| J["Prototype Library (8-32 Modules)"]
    H -->|"Analytic Binary-Search LOD Solver"| K["LOD0-LOD3 & Impostor Baking"]
    F --> L["Wind & Skeleton Baker"]
    L -->|"UsdSkel + Physics Mass/Area"| M["USD Composition Compiler (sylva-usd)"]
    L -->|"Pivot Painter 2.0 / Primvars"| M
    I --> M
    J --> M
    K --> M
    M --> N["Layered .usda / .usdc / .usdz (mxpv/openusd)"]
    N --> O["CLI Batch / CI (sylva-cli)"]
    N --> P["usdview & DCC Bridge (sylva-py / PyO3)"]
    N --> Q["Live Viewport & MCP (sylva-studio)"]
    N -.->|"Optional Tier 2"| R["SdfDynamicFileFormat C++ Shim"]
```

---

## 2. Rust Workspace Layout

```text
sylva/
├── Cargo.toml                  # Workspace root
├── docs/                       # Architecture & research docs
├── recipes/                    # Built-in species recipes (.toml)
├── crates/
│   ├── sylva-core/             # Math (glam), lineage PRNG, SoA PlantGraph IR,
│   │                           # Recipe AST, Edit Ops, Style profiles, error types
│   ├── sylva-growth/           # Growth solvers: Weber-Penn, Space Colonization,
│   │                           # Palubicki self-org + voxel light grid, plus
│   │                           # specialized solvers (palm, fern, vine, grass, etc.)
│   ├── sylva-mesh/             # Bishop-frame sweeps, SDF/stitch collar blending,
│   │                           # Runions venation & 3D opaque leaf mesher, bark PBR
│   │                           # generator, triangle-budget LOD solver, impostor baker
│   ├── sylva-species/          # Curated archetype presets & biome packs
│   ├── sylva-usd/              # Pure-Rust OpenUSD writer (mxpv/openusd): layered
│   │                           # .usda/.usdc/.usdz, PointInstancer, UsdSkel,
│   │                           # MaterialX, UsdPreviewSurface, NaniteAssembly*API
│   ├── sylva-cli/              # Headless generator, batch ecosystem builder,
│   │                           # benchmark runner, recipe validator
│   ├── sylva-py/               # PyO3 native module + Python usdview PluginContainer
│   │                           # + usdchecker verification harness
│   └── sylva-studio/           # First-class wgpu + egui/egui_dock interactive UI,
│                               # PBR/instanced viewport, curve/node editors,
│                               # sculpting tools, & MCP server for AI agents
└── extras/
    └── sylva-usd-plugin/       # Optional (~200 LOC C++) SdfDynamicFileFormat shim
```

### Key Dependency Philosophy
* **Zero C++ in `sylva-core`, `sylva-growth`, `sylva-mesh`, `sylva-species`, `sylva-usd`, `sylva-cli`, and `sylva-studio`.**
* Core crates rely on battle-tested pure-Rust crates: `glam` (SIMD math), `rayon` (data parallelism), `serde` / `toml` / `serde_json` (recipes), `openusd` (`mxpv/openusd` for `.usda`/`.usdc`/`.usdz`), and `wgpu` + `egui` / `egui_dock` (primary interactive authoring & viewing UI + optional compute acceleration).
* `sylva-py` compiles via `maturin` into a standard Python wheel importable inside `usdview`, Blender, and Houdini without compiling Pixar's C++ USD SDK.
* See **[Interactive Studio UI (`sylva-studio`)](06-interactive-studio-ui.md)** for full viewport, layout, async draft/hero loop, and sculpting specifications.

---

## 3. Data-Oriented `PlantGraph` IR

No `Rc<RefCell<Node>>`, no heap-scattered trees. Everything uses contiguous Structure-of-Arrays (SoA) vectors indexed by compact `u32` handles (`BranchId`, `ProtoId`, `BoneId`).

```rust
/// Stable deterministic identifier derived from lineage hash, NOT allocation order.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct LineageId(pub u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct BranchId(pub u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ProtoId(pub u16);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct BoneId(pub u16);

/// Flat Structure-of-Arrays representation produced by ALL growth solvers.
pub struct PlantGraph {
    pub species_seed: u64,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,

    // --- Branch skeletons (one contiguous curve per branch) ---
    pub branches: BranchTable,

    // --- Leaf / frond / twig / flower / fruit / spine / fungus instances ---
    pub organs: OrganInstanceTable,

    // --- Reusable high-detail opaque 3D prototypes (Synthetic Silviculture) ---
    pub prototypes: Vec<PrototypeSpec>,

    // --- Optional skeletal hierarchy for Dynamic Wind / UsdSkel ---
    pub skeleton: SkeletonRig,

    // --- Surface detail decals/knots/broken-stub markers ---
    pub details: Vec<SurfaceDetail>,
}

pub struct BranchTable {
    pub lineage: Vec<LineageId>,
    pub parent: Vec<Option<BranchId>>,
    pub parent_t: Vec<f32>,          // Normalized attachment point [0, 1] on parent
    pub order: Vec<u8>,              // 0 = trunk/culm, 1 = primary, 2 = secondary...
    pub role: Vec<BranchRole>,       // Trunk, Bough, Twig, Root, VineStem, Rachis, Deadwood
    pub age: Vec<f32>,
    pub vigor: Vec<f32>,             // From extended Borchert-Honda allocation
    pub light_score: Vec<f32>,       // From voxel shadow propagation
    pub point_range: Vec<Range<u32>>,// Slice into flat polyline/spline buffers
    pub bone_id: Vec<BoneId>,        // Mapped skeleton bone (or INVALID)

    // Flat curve point buffers (cache-friendly for RMF sweeps & Pipe Model pass)
    pub pos: Vec<Vec3>,
    pub radius: Vec<f32>,            // Computed by Pipe Model / Da Vinci pass
    pub up_hint: Vec<Vec3>,          // Stabilizes initial Bishop frame
    pub arc_len: Vec<f32>,           // Longitudinal UV v-coordinate source
}

pub struct OrganInstanceTable {
    pub lineage: Vec<LineageId>,
    pub proto_id: Vec<ProtoId>,
    pub host_branch: Vec<BranchId>,
    pub host_t: Vec<f32>,
    pub transform: Vec<Mat4>,        // Or split pos/quat/scale for SIMD & PointInstancer
    pub age: Vec<f32>,
    pub seasonal_tint: Vec<f32>,     // Drives autumn/health/stress variation
    pub wind_phase: Vec<f32>,
    pub occlusion_rank: Vec<f32>,    // 0.0 = deepest interior, 1.0 = outer crown shell
    pub bone_id: Vec<BoneId>,
}
```

### Why `LineageId` Matters
Instead of a sequential global RNG, every branch and organ hashes its own deterministic seed:

```rust
fn child_lineage(parent: LineageId, slot: u32, salt: u64) -> LineageId {
    LineageId(splitmix64(parent.0 ^ ((slot as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)) ^ salt))
}
```

This guarantees:
1. **Bit-identical parallelism:** Multi-threaded `rayon` generation produces the exact same tree on 1 thread or 32 threads.
2. **Edit stability:** Pruning or tweaking branch #4 does *not* randomly reshuffle branches #1–3 or #5–12.
3. **USD diff friendliness:** Instance IDs and prototype mappings stay stable across minor recipe tweaks, preserving downstream USD `over` overrides.

---

## 4. Blazing-Fast Performance Architecture

### 4.1 Synthetic Silviculture Prototype Instancing
For Nanite-quality assets, generating 250,000 unique opaque 3D leaves and twigs per tree is wasteful—both in CPU build time and in USD/VRAM memory. Instead:
1. Sylva synthesizes **8–32 unique, hyper-detailed opaque 3D twig/shoot/frond prototypes** per species (buckets indexed by `(light_exposure, vigor, age, droop_angle)`).
2. Each prototype contains curved stems, petioles, buds, and Runions-veined opaque 3D leaves/needles (typically 1k–8k triangles each).
3. The macro skeleton (`order 0..2` or `0..3` branches) is meshed uniquely with collar blending and bark displacement.
4. Terminal sockets select the nearest matching prototype bucket and emit compact transform rows into `OrganInstanceTable` → USD `UsdGeomPointInstancer` / UE5.7 `NaniteAssemblyExternalRefAPI`.

**Payoff:** A single hero oak presenting **8–15 million effective opaque triangles** generates in **< 50 ms**, serializes to a few megabytes of `.usdc`, and drops directly into a Nanite Assembly.

### 4.2 Fixed-Grid 3D Voxel Light Field & Spatial Hash
* **Shadow propagation (Pałubicki):** Uses a flat, cache-aligned `Vec<f32>` grid (e.g., $48^3$ or $64^3$ cells per tree; larger tiled grid for biome ecosystems). Updated in a single top-down sweep per growth step—sub-millisecond on CPU with zero ray-tracing overhead.
* **Space colonization attractors:** Indexed by a uniform 3D spatial hash grid (cell size = influence radius $d_i$) so each node queries at most 27 neighboring cells in $O(1)$ amortized time.
* **Obstacle / Vine clinging:** Optional triangle BVH (SAH-built in pure Rust) for mesh-avoiding trees and surface-hugging ivy.
* **Optional GPU Compute Path:** In `sylva-studio` / large ecosystem simulations (10k+ interacting plants), the exact same voxel light propagation and attractor queries can dispatch via `wgpu` compute shaders.

### 4.3 Parallel Stage Execution
1. Growth runs sequentially *across* epochs (typically 5–15 epochs) and in parallel *within* each epoch over active buds/branches using deterministic reduction back into sorted SoA ranges.
2. Meshing is embarrassingly parallel via `rayon`: each `BranchId` generates its RMF curve and tube rings independently into pre-allocated slices; each prototype builds its mesh and venation textures independently.
3. Optional hero collar SDF blending runs only inside tiny isolated fork bounding boxes in parallel.

### 4.4 Analytic Triangle-Budget LOD Solver (Non-Nanite Fallback)
Inspired by FoliMesh's budget solver, enabled for the `lod` export profile:
* Users declare explicit per-tier budgets, e.g., `LOD0: 45k`, `LOD1: 18k`, `LOD2: 6k`, `LOD3: 1.5k` (plus `impostor`).
* **Fixed skeleton sampling:** Branch spines keep their exact LOD0 curve; ring sides and longitudinal segments are scaled analytically and solved by **binary search** to match the bark triangle budget while keeping silhouette deviation minimal.
* **Inner-first non-popping leaf pruning:** `OrganInstanceTable::occlusion_rank` (precomputed from the voxel light grid!) sorts leaves from deepest shadowed interior to outer sun-facing shell. Lower LODs prune the lowest `occlusion_rank` organs first and apply a gentle volume-preserving scale multiplier ($\sim 1.0 + \alpha \cdot \text{drop\_ratio}$) to the remaining outer organs so crown silhouette and average brightness stay steady.
* **Octahedral Impostor Baking:** Optional software/GPU baker renders a hemi-octahedral grid (e.g., $8\times8$ views) of Albedo/Normal/Depth/AO for distant billboard fallback.

---

## 5. Reactive Sculpting & Non-Destructive Edit Ops

Interactive edits (in `sylva-studio` or `usdview` via `sylva-py`) never mutate a raw triangle soup. Every action appends a declarative op to the species recipe:

```toml
[[edits]]
op = "prune_plane"
lineage = "0x9f3a11c8..."
t = 0.42
plane_normal = [0.2, 0.9, 0.1]
spawn_regrowth = true        # Triggers lateral dormant bud release!

[[edits]]
op = "guide_spline"
target_role = "trunk"
points = [[0,0,0], [0.3,2.1,0.1], [-0.4,5.0,0.2]]
strength = 0.85

[[edits]]
op = "force_volume"
kind = "repel_box"           # Or attract_sphere / wind_shear / trim_topiary
center = [3.5, 4.0, 0.0]
half_extents = [1.5, 3.0, 1.5]
```

Because `LineageId` is stable, re-running growth after a scissor cut drops the severed subtree (optionally saved as `forest_debris` deadwood) and releases dormant buds near the cut, producing authentic reactive regrowth in milliseconds.

---

## 6. Dual Wind & Animation Baking

Sylva computes physical wind metadata once from `PlantGraph` + Pipe Model diameters and exports **both** modern and legacy formats:

1. **Skeletal Dynamic Wind (`UsdSkel` + UE5.7 `NaniteAssemblySkelBindingAPI`):**
   * Auto-selects structural bones from trunk + primary/secondary boughs (configurable bone budget, e.g., 32–128 bones per hero tree).
   * Computes per-bone **mass** (wood density $\times \int \pi r^2 ds$), **center of mass**, **stiffness** ($\propto r^4 / L^3$ beam bending approximation), and **projected wind-catching area** (accumulated from attached organ instances).
   * Binds `PointInstancer` prototypes via `bindJoints` / `bindJointWeights` so leaves follow branch bones natively on GPU Nanite Skinning.
2. **Universal Vertex / Shader Wind (Pivot Painter 2.0 compatible):**
   * Emits primvars / UV sets / optional 16-bit data textures: `windWeight`, `branchOrder`, `phaseOffset`, `pivotPos`, `parentIndex`, and `branchExtent`.
   * Works out of the box in `usdview` preview, Blender, Unity, Godot, Three.js, and non-Nanite Unreal materials.
