# Interactive Studio UI (`sylva-studio`)

`sylva-studio` is Sylva's **first-class, pure-Rust interactive authoring and viewing application**—built on **`wgpu` + `egui` / `egui_dock`** with zero C++ dependencies. It gives artists SpeedTree-level control, FoliMesh-level approachability, and instant visual feedback on Nanite-scale opaque assemblies before (and while) exporting to OpenUSD.

---

## 1. Technology Stack & Rendering Architecture

| Layer | Choice | Rationale |
|---|---|---|
| **GPU Backend** | **`wgpu`** (Metal / Vulkan / DX12 / WebGPU) | Pure Rust, cross-platform, native Apple Silicon Metal performance, supports compute shaders for future ecosystem simulation and GPU wind evaluation. |
| **UI Framework** | **`egui` + `egui_dock`** | Immediate-mode, zero C++, crisp custom curve/node widgets, sub-millisecond UI overhead, native undo/redo friendliness over immutable recipe snapshots. |
| **Windowing & File IO** | `winit` + `rfd` | Lightweight native OS windowing and async open/save dialogs. |
| **Threading** | `rayon` + lock-free revision queue | Keeps UI at a locked 60–120 FPS even while rebuilding a hero tree or baking PBR/venation textures. |

### 1.1 Instanced Nanite-Scale Viewport
To inspect hero assets representing **8–15M+ effective opaque triangles** smoothly without stalling the GPU:
* The macro skeleton (`TrunkAndBoughs`) uploads once as a single vertex/index buffer.
* Each of the 8–32 **Synthetic Silviculture prototypes** uploads once as a compact mesh buffer.
* `OrganInstanceTable` rows stream directly into a GPU instance buffer (transform matrix, `wind_phase`, `seasonal_tint`, `occlusion_rank`, `lineage_id`).
* The viewport draws the entire canopy using **hardware instancing** (`draw_indexed_instanced`) with frustum culling and a lightweight depth pre-pass—mirroring how `UsdGeomPointInstancer` and UE5.7 Nanite Assemblies work at runtime.
* Supports foliage-specific shading out of the box: **PBR roughness/normal/AO + dual-sided subsurface scattering (SSS) translucency**, soft contact shadows, procedural sky/sun HDRI, and optional turntable rotation.

### 1.2 Responsive Async Generation Loop
Dragging a slider must *never* hitch the UI:

```mermaid
flowchart LR
    UI["egui Slider / Tool Event"] -->|"bump rev_id"| Q["Latest-Wins Job Slot"]
    Q -->|"cancel stale"| W["Background rayon Worker"]
    W -->|"while dragging: Draft"| D["Draft Build (< 16 ms)"]
    W -->|"on release: Hero"| H["Full Nanite Build (< 50 ms)"]
    D -->|"atomic BufferSwap"| G["wgpu Render Frame (60-120 FPS)"]
    H -->|"atomic BufferSwap"| G
```

* **Draft mode (while actively scrubbing):** Reduced ring segments, skipped hero collar SDF blending, cached bark/venation textures—keeps feedback under **16 ms**.
* **Hero refine (on pointer release or idle > 80 ms):** Automatically upgrades to full Nanite opaque geometry, collar blending, displaced bark, and updated telemetry/USD preview.
* **Latest-wins cancellation:** If the user moves a slider rapidly, intermediate `rev_id` builds abort at epoch boundaries so CPU work is never wasted.

---

## 2. Dockable Workspace Layout

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ Toolbar: Species | Recipe | [Quick | Graph] | Draft/Hero | Wind ▶ | Export   │
├───────────────────┬────────────────────────────────────┬─────────────────────┤
│ LEFT PANEL        │ CENTER: 3D PBR VIEWPORT (wgpu)     │ RIGHT PANEL         │
│                   │                                    │                     │
│ • Quick Mode      │   [PBR|Wire|Proto|Order|Light|LOD] │ • Inspector         │
│   11-Family       │                                    │   Per-level params  │
│   Browser &       │         Interactive Tree           │ • Curve Editors     │
│   Macro Sliders   │         + 1.8m Mannequin           │   Taper / Angle /   │
│                   │         + Gizmos / Scissor         │   Leaf Distribution │
│ • Graph Mode      │                                    │ • Leaf/Proto Lab    │
│   Generator DAG   │                                    │   Mini 3D Preview   │
│   (Trunk→Twig→    │                                    │ • Telemetry &       │
│    Leaf, Forces)  │                                    │   Nanite Health HUD │
├───────────────────┴────────────────────────────────────┴─────────────────────┤
│ BOTTOM DRAWER: [ Edit Stack (Undo/Redo) | Seed Carousel | USD & usdchecker ] │
└──────────────────────────────────────────────────────────────────────────────┘
```

### 2.1 Center Panel — 3D PBR Viewport & Diagnostic Overlays
* **Camera & Scene Aids:** Orbit/pan/zoom/focus-selected (`F`), orthographic side/top/front views for silhouette checking, optional **1.8 m scale mannequin**, ground grid with real-world meters, sun azimuth/elevation gizmo, and turntable toggle.
* **Diagnostic Overlay Modes** (single-key switching):
  1. **`PBR + SSS`:** Physically based bark + translucent opaque 3D foliage lighting.
  2. **`Wireframe / Triangle Density`:** Color-coded triangle screen-area heatmap to spot over-tessellated or starved areas.
  3. **`Prototype Cluster IDs`:** Unique pastel color per Synthetic Silviculture prototype (`0..N-1`) to judge visual variety and spot repetition.
  4. **`Branch Order & UsdSkel`:** X-ray view of branch orders, structural bone hierarchy, bone pivots, and mass/drag-area indicators.
  5. **`Voxel Light / Occlusion`:** Interactive 3D slice plane inspecting Pałubicki light score $Q$ and `occlusion_rank` (used for inner-first LOD pruning).
  6. **`Live GPU Wind`:** Real-time preview driven by the exact baked `windWeight` / `branchOrder` / `windPhase` / `pivotPos` attributes exported to USD (breeze, gust, storm presets).
  7. **`LOD Distance & Split-Screen`:** Side-by-side wipe or camera-distance simulation comparing `nanite` vs. `lod` (`LOD0`–`LOD3` + octahedral impostor) with silhouette overlay.

### 2.2 Left Panel — Dual Authoring Modes
Artists can switch seamlessly between both workflows on the **same underlying recipe**:
* **Quick Mode (FoliMesh-style):**
  * Searchable **11-family species browser** with thumbnail previews.
  * Curated macro controls: *Seed*, *Age*, *Season (Spring→Winter)*, *Health / Deadwood*, *Canopy Density*, *Crown Spread / Height*, *Wind Lean*, *Style Profile* (`nanite_realistic`, `realtime_cards`, `stylized_painterly`, `toon`, `low_poly`, `voxel`), and *Target Profile* (`nanite`, `lod`, `ue5.7`).
* **Graph / Hierarchy Mode (SpeedTree-style):**
  * Interactive **Generator DAG** showing parent→child relationships (`Root → Trunk → Primary Boughs → Secondary Branches → Twig Prototypes → 3D Leaves / Cones / Blooms`), attached **Forces** (phototropism, gravitropism, wind, mesh obstacle, topiary SDF), and **Surface Details** (knots, peeling bark, moss, bracket fungi).
  * Selecting any node focuses its parameters in the Right Inspector and highlights the corresponding geometry in the viewport.

### 2.3 Right Panel — Inspector, Curve Editors & Leaf/Prototype Lab
* **Interactive Spline Curve Editors:** Custom `egui` bezier/curve widgets for radius taper, root buttress flare, branch fork angle vs. height, droop vs. order, bark displacement amplitude, and leaf scale distribution along twigs.
* **Leaf / Prototype Lab (Isolated Mini-Viewport):** Dedicated small `wgpu` sub-viewport inspecting a **single 3D veined leaf, needle spray, palm frond, fern pinna, flower, or twig prototype** up close—complete with toggles for the Runions venation graph, thickness/SSS mask, seasonal senescence gradient, and normal-bending strength.
* **Telemetry & Nanite Health HUD:** Always-visible compact readout showing:
  * Unique triangles vs. effective instanced triangles
  * Prototype count & per-prototype average tris
  * Skeleton bone count
  * Estimated `.usdc` file size on disk
  * Per-stage generation timings (`growth`, `pipe_model`, `mesh`, `prototypes`, `wind`, `total` in ms)
  * Live pass/fail badges for the [Nanite-Quality Asset Checklist](04-usd-and-nanite-pipeline.md#4-nanite-quality-asset-checklist) (e.g., `0% alpha-masked`, `valid tangents`, `RMF UV continuity`, `usdchecker`).

### 2.4 Bottom Drawer — Edit Stack, Seed Carousel & USD Drawer
* **Non-Destructive Edit Stack:** Chronological list of declarative `[[edits]]` ops (`prune_plane`, `guide_spline`, `force_volume`, parameter overrides) with mute/solo checkboxes, drag-to-reorder, delete, and full undo/redo—all persisted cleanly in `recipe.toml`.
* **Seed Variation Strip:** Parallel background `rayon` render of **6–12 thumbnail seeds** at a glance. Click any thumbnail to promote it to the main viewport, lock favorite seeds, or batch-export the whole pack as USD `seed` VariantSets.
* **USD Export & Validation Drawer:** One-click export to layered `.usda`/`.usdc`/`.usdz`, target selector (`standard`, `ue5.7`), live `usdchecker` log/badges (via `sylva-py` when available), and a **"Sync to `usdview`"** button that writes the updated layer and signals the running `usdview` plugin to hot-reload.

---

## 3. Direct 3D Viewport Sculpting & Manipulation

Every interactive gesture compiles down to a **deterministic declarative edit op** keyed by `LineageId`—never a destructive mesh mutation:

1. **Gardener Scissor Tool (FoliMesh-style):**
   * User draws a 2D line stroke across the viewport.
   * Studio projects the stroke into a cutting plane and intersects it against `BranchTable` polylines.
   * Affected limbs highlight red in real time (showing exact downstream subtree to be removed) with a toggle for **`spawn_regrowth`** (releases dormant lateral buds) and **`emit_debris`** (sends severed wood to `debris.usdc`).
   * Releasing the mouse appends a `prune_plane` op to the recipe and triggers an instant async rebuild.
2. **Branch Picking & Guide Splines:**
   * GPU object-ID picking buffer (or BVH raycast) selects any branch segment directly in 3D, revealing its `LineageId`, `order`, `age`, `vigor`, and `light_score`.
   * Entering *Guide Mode* exposes draggable 3D Bezier control handles along the trunk or bough spine, emitting/updating a `guide_spline` op.
3. **3D Force & Obstacle Gizmos:**
   * Drop and transform interactive 3D gizmos directly around the plant: **Repel Box**, **Attract Sphere**, **Wind Shear Field**, and **Topiary Clipping SDF** (box/sphere/cone/arch for hedges).
   * Import external host geometry (`.usd` / `.obj` walls, columns, rocks, or neighbor trees) so vines cling accurately and crowns grow organically around architecture.

---

## 4. Coexistence with `usdview` & MCP Automation

`sylva-studio`, `usdview`, and AI agents all operate on the **exact same `Recipe` + `[[edits]]` state model**:

| Surface | Best For | Connection |
|---|---|---|
| **`sylva-studio`** *(standalone)* | Primary authoring, look-dev, Nanite inspection, gardener sculpting, Leaf/Prototype Lab, seed curation | Owns `Recipe` state directly in Rust (`wgpu` + `egui`). |
| **`usdview` (`sylva-py` plugin)** | Viewing/tweaking foliage **inside an assembled USD shot** alongside terrain, lighting, and characters | Thin Python `PluginContainer` calls `sylva-py` / receives hot-reload events from `sylva-studio`. |
| **MCP Server (`sylva-studio --mcp`)** | Natural-language / AI-agent editing ("make this a windswept coastal pine", "prune lower left limb", "export 5 autumn variants") | Mutates the live studio recipe & pushes updated frames straight into the open viewport in real time. |

---

## 5. Phased Rollout (Lean Viewer First)

To keep early focus squarely on **oneshot procedural realism**, `sylva-studio` ships incrementally rather than blocking botanical engineering behind heavy UI scaffolding:

* **Phase 1 — Lean Look-Dev Previewer:** Instanced `wgpu` PBR/SSS viewport, orbit camera, 1.8 m mannequin, species/seed/age/season picker, async Draft/Hero rebuild loop, telemetry HUD, and Export USD. Fast enough to judge every growth, venation, bark, and twig-assembly tweak immediately.
* **Phase 3 — Diagnostics & Wind Lab:** Adds diagnostic overlays (Wireframe/Density, Prototype Cluster IDs, Branch Order/`UsdSkel`, Voxel Light slice), live GPU wind playback, Leaf/Prototype Lab mini-viewport, LOD split-screen comparison, and Nanite checklist health badges.
* **Phase 4 — Full Authoring Suite:** Adds the SpeedTree-style Generator DAG node graph, interactive spline curve editors, gardener scissor sculpting (`prune_plane`), `guide_spline` handles, 3D force/obstacle gizmos, parallel Seed Carousel, `"Sync to usdview"`, and live MCP integration.
