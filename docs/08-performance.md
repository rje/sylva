# Performance: two measures, not one

Engines draw plants in two different ways, so Sylva measures them separately. `sylva bench` and the export manifest
(`cost_nanite`, `cost_traditional`) report both; the studio shows what is on screen.

## Nanite-style engines

What published material says (read December 2026):

- Epic's one example tree with full figures has **41 million triangles when every part is counted, made of 12 unique
  parts, 2,160 placed instances and 850 bones** ([Nanite Foliage][nf]). Epic also describes demo trees of 1 to 10 million.
- Parts are stored once. The biggest demo tree went from 3.5 GB to about 29 MB on disk this way ([Nanite Assemblies][na]).
- An assembly holds up to 65,000 instances, in **one layer**: an assembly of assemblies is not possible ([na][na]).
- Far away, clusters become voxels about a pixel in size when that is more accurate than triangles. This is the
  **Voxelize** shape-preservation setting ([nf][nf]). **Preserve Area** is the older remedy for thinning ([content guide][nc]).
- Modelled leaves beat cutout cards; masked-out pixels cost nearly as much as drawn ones ([nc][nc]).
- More than 2 vertices per triangle suggests a problem ([nc][nc]).
- Epic gives no number for part size, cluster count or triangles per conifer. A third-party blog quotes 1.4M for a
  Megaplants Scots pine; we could not confirm it.

So the count with every part drawn in full describes how fine the source is, not what a frame costs. What costs:

| Measure | Why |
|---|---|
| Stored triangles | disk, memory, streaming |
| Unique parts and their size | the same |
| Instances | culling; hard limit 65,000 |
| Vertices per triangle | memory, and how well clusters simplify |
| Bones | wind |
| Masked triangles | must be 0 |
| GPU time in Unreal | the only real answer; not measured yet |

## Traditional engines

Every triangle of the chosen level is drawn, and every layer of a cutout card is tested. What costs: triangles per
level, draw calls (one per material), layers of card per covered pixel, and texture memory. The sources we read give
advice but no triangle budgets for shipped conifers: trim hidden leaves, shrink some and enlarge the rest, use a depth
pre-pass, keep to 3 to 5 models per species ([SpeedTree][st]). NVIDIA's forest demo ends at three masked triangles per
large plant ([write-up][nv]).

How Sylva builds the chain:

1. **Twig cards** where the level can afford two per twig.
2. **Bough cards** otherwise. The branch hierarchy is cut into groups of neighbouring twigs; ten typical groups per level
   are baked from the real twigs and thin branches; every group is drawn with the most similar one, fitted to its own
   place, heading and proportions. One card per group at LOD0 and LOD1, two crossed at LOD2 and LOD3.
3. **An impostor** of 8 x 8 views. Its alpha is solved by simulating the shader, so that what survives the alpha test
   covers what the plant covers.

Each level is matched to the real plant, not to the level above it.

## Time and memory to make a plant

`sylva speed [species ...] --write docs/08-performance.md` measures each species in a process of its own and replaces this table; without names, every built-in species.
Times are of one run and depend on what else the machine is doing. *Geometry* is growth and meshing. *Levels* are LOD0 to LOD3, stored light and the impostor.
`sylva bench` times the same steps several times over, without memory.

<!-- sylva speed: begin -->
<!-- sylva speed: end -->

[nf]: https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-foliage
[na]: https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-assemblies
[nc]: https://dev.epicgames.com/documentation/en-us/unreal-engine/working-with-naniteenabled-content
[st]: https://docs.unity.com/en-us/speedtree-runtime-sdk/10/gpu-performance
[nv]: https://github.com/NVIDIA-RTX/Whitepapers/tree/main/blogs_demos/forest_blog
