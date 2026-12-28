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

The table holds the 60 species of 1.0, measured on 28 December 2026 on a laptop (Apple silicon, ten cores, 16 GB). All 60 took 6.4 minutes.
Making the detail levels and the impostor takes longest, then the KTX2 textures; the geometry itself takes about a second at most. The times are for 2048 pixel textures. With 4096, the default
of `sylva build`, an oak takes 24 seconds: large PNG files are slow to write.

<!-- sylva speed: begin -->
Textures 2048 px, 8 threads, macos on aarch64. Seconds; memory is the most the process had held by the end of that stage, in MB.

| Species | Stored triangles | Geometry | Textures | Memory | Levels and impostor | Memory | USD | glTF | KTX2 | Memory |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| agave | 52K | 0.01 | 0.39 | 280 | 2.94 | 1953 | 0.04 | 0.12 | 0.87 | 1953 |
| amanita_mushroom | 152K | 0.10 | 0.35 | 324 | 2.02 | 1822 | 0.06 | 0.07 | 0.71 | 1822 |
| apple_tree | 310K | 0.04 | 0.74 | 333 | 4.43 | 1760 | 0.27 | 0.20 | 2.63 | 1760 |
| bald_cypress | 568K | 0.07 | 0.53 | 374 | 4.03 | 2391 | 0.20 | 0.20 | 1.89 | 2391 |
| banana_plant | 50K | 0.05 | 0.33 | 286 | 1.28 | 1865 | 0.12 | 0.12 | 1.28 | 1865 |
| banyan_fig | 840K | 0.19 | 0.52 | 394 | 4.09 | 2050 | 0.20 | 0.23 | 2.03 | 2050 |
| bilberry | 15K | 0.01 | 0.48 | 282 | 2.68 | 2096 | 0.09 | 0.18 | 1.59 | 2096 |
| black_alder | 515K | 0.09 | 0.78 | 357 | 3.94 | 2288 | 0.25 | 0.21 | 2.46 | 2288 |
| boxwood_hedge | 63K | 0.01 | 0.53 | 298 | 3.19 | 2166 | 0.10 | 0.19 | 1.59 | 2166 |
| bracken_fern | 874K | 0.96 | 0.58 | 459 | 2.96 | 2265 | 0.12 | 0.23 | 1.76 | 2265 |
| chanterelle_cluster | 103K | 0.01 | 0.39 | 287 | 1.42 | 1586 | 0.04 | 0.03 | 0.55 | 1586 |
| coconut_palm | 214K | 0.26 | 0.46 | 313 | 2.32 | 2199 | 0.18 | 0.20 | 2.02 | 2199 |
| common_hawthorn | 304K | 0.04 | 0.60 | 339 | 4.57 | 2003 | 0.28 | 0.21 | 2.88 | 2003 |
| common_hazel | 87K | 0.03 | 0.53 | 299 | 3.79 | 2410 | 0.11 | 0.19 | 1.57 | 2410 |
| common_juniper | 207K | 0.04 | 0.55 | 336 | 2.70 | 2216 | 0.17 | 0.20 | 1.86 | 2216 |
| common_reed | 114K | 0.23 | 0.38 | 344 | 2.46 | 2346 | 0.09 | 0.18 | 1.64 | 2346 |
| date_palm | 165K | 0.24 | 0.46 | 305 | 2.19 | 2360 | 0.17 | 0.20 | 1.91 | 2360 |
| dog_rose | 75K | 0.02 | 0.54 | 297 | 3.29 | 2189 | 0.10 | 0.19 | 1.62 | 2189 |
| echeveria_rosette | 18K | 0.00 | 0.39 | 275 | 1.96 | 1615 | 0.03 | 0.12 | 1.02 | 1615 |
| english_ivy | 76K | 0.01 | 0.52 | 300 | 4.14 | 2748 | 0.12 | 0.19 | 1.83 | 2748 |
| english_oak | 538K | 0.07 | 0.25 | 456 | 5.70 | 1964 | 0.35 | 0.21 | 3.37 | 1964 |
| european_beech | 584K | 0.08 | 0.58 | 378 | 5.15 | 2005 | 0.29 | 0.25 | 2.82 | 2005 |
| fan_palm | 174K | 0.20 | 0.46 | 316 | 2.31 | 2311 | 0.16 | 0.22 | 1.85 | 2311 |
| forest_moss_cushion | 4K | 0.00 | 0.44 | 274 | 2.55 | 1884 | 0.05 | 0.13 | 0.86 | 1884 |
| giant_bamboo | 322K | 0.04 | 0.35 | 368 | 3.34 | 2183 | 0.11 | 0.21 | 1.68 | 2183 |
| giant_glowcap | 85K | 0.03 | 0.37 | 282 | 1.35 | 1822 | 0.11 | 0.02 | 0.79 | 1822 |
| grey_willow | 143K | 0.09 | 0.57 | 318 | 4.23 | 2073 | 0.10 | 0.19 | 1.67 | 2073 |
| italian_cypress | 547K | 0.06 | 0.54 | 360 | 3.16 | 2003 | 0.17 | 0.23 | 1.70 | 2003 |
| japanese_maple | 595K | 0.12 | 0.41 | 377 | 5.04 | 2024 | 0.29 | 0.21 | 2.91 | 2024 |
| lantern_bush | 23K | 0.00 | 0.51 | 282 | 1.16 | 1782 | 0.06 | 0.16 | 1.34 | 1782 |
| lavender | 18K | 0.02 | 0.55 | 278 | 2.44 | 1920 | 0.09 | 0.19 | 1.69 | 1920 |
| meadow_grass | 18K | 0.04 | 0.39 | 321 | 2.13 | 1791 | 0.09 | 0.18 | 1.71 | 1791 |
| monstera | 18K | 0.00 | 0.53 | 279 | 1.72 | 1727 | 0.04 | 0.15 | 1.34 | 1727 |
| moth_orchid | 25K | 0.05 | 0.59 | 281 | 0.97 | 1158 | 0.05 | 0.17 | 1.64 | 1158 |
| norway_spruce | 1061K | 0.12 | 0.23 | 513 | 5.56 | 1816 | 0.30 | 0.27 | 1.84 | 1816 |
| olive_tree | 339K | 0.06 | 0.67 | 347 | 4.95 | 1827 | 0.39 | 0.39 | 3.14 | 1827 |
| pampas_grass | 147K | 0.51 | 0.44 | 363 | 2.96 | 1627 | 0.10 | 0.22 | 2.02 | 1627 |
| prickly_pear | 127K | 0.16 | 0.52 | 293 | 2.86 | 1981 | 0.19 | 0.19 | 1.58 | 1981 |
| red_osier_dogwood | 28K | 0.02 | 0.63 | 285 | 3.19 | 1922 | 0.10 | 0.20 | 1.83 | 1922 |
| reindeer_lichen | 43K | 0.10 | 0.41 | 281 | 2.85 | 2013 | 0.08 | 0.09 | 1.06 | 2013 |
| rhododendron | 111K | 0.07 | 0.70 | 314 | 3.89 | 1822 | 0.14 | 0.25 | 2.15 | 1822 |
| rosemary | 45K | 0.02 | 1.00 | 285 | 4.37 | 1957 | 0.14 | 0.22 | 1.90 | 1957 |
| sagebrush | 49K | 0.02 | 0.66 | 290 | 2.80 | 2113 | 0.16 | 0.20 | 1.86 | 2113 |
| saguaro_cactus | 75K | 0.01 | 0.18 | 366 | 3.40 | 2102 | 0.17 | 0.16 | 2.19 | 2102 |
| scots_pine | 751K | 0.13 | 1.11 | 403 | 3.90 | 2065 | 0.20 | 0.36 | 2.23 | 2065 |
| silver_birch | 306K | 0.10 | 0.70 | 339 | 3.86 | 2143 | 0.29 | 0.23 | 2.88 | 2143 |
| silver_fir | 1106K | 0.11 | 0.70 | 447 | 4.52 | 2126 | 0.32 | 0.26 | 2.06 | 2126 |
| sphagnum_moss | 91K | 0.09 | 0.46 | 286 | 3.25 | 1937 | 0.09 | 0.15 | 1.09 | 1937 |
| stone_pine | 187K | 0.04 | 1.05 | 319 | 3.17 | 2368 | 0.22 | 0.24 | 2.20 | 2368 |
| sunflower | 53K | 0.04 | 0.60 | 287 | 0.97 | 1764 | 0.05 | 0.18 | 1.48 | 1764 |
| sword_fern | 369K | 0.24 | 0.53 | 359 | 2.70 | 2218 | 0.12 | 0.21 | 1.83 | 2218 |
| tank_bromeliad | 37K | 0.04 | 0.44 | 281 | 2.01 | 1617 | 0.05 | 0.17 | 0.93 | 1617 |
| tree_fern | 1105K | 1.20 | 0.76 | 444 | 3.55 | 2177 | 0.19 | 0.32 | 2.19 | 2177 |
| twisted_hollow_tree | 208K | 0.04 | 0.69 | 327 | 3.74 | 1929 | 0.31 | 0.22 | 3.05 | 1929 |
| weeping_willow | 425K | 0.07 | 0.69 | 348 | 5.25 | 1928 | 0.36 | 0.23 | 3.63 | 1928 |
| wheat_clump | 36K | 0.07 | 0.43 | 323 | 1.23 | 1563 | 0.06 | 0.15 | 1.67 | 1563 |
| white_water_lily | 60K | 0.05 | 0.42 | 282 | 1.52 | 1654 | 0.05 | 0.18 | 1.34 | 1654 |
| wisteria_vine | 62K | 0.02 | 0.68 | 292 | 4.15 | 2211 | 0.13 | 0.22 | 2.12 | 2211 |
| world_tree | 1453K | 0.42 | 1.36 | 489 | 6.04 | 2094 | 0.40 | 0.52 | 3.27 | 2094 |
| yoshino_cherry | 728K | 0.05 | 0.76 | 416 | 6.55 | 2186 | 0.39 | 0.34 | 3.53 | 2186 |
<!-- sylva speed: end -->

[nf]: https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-foliage
[na]: https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-assemblies
[nc]: https://dev.epicgames.com/documentation/en-us/unreal-engine/working-with-naniteenabled-content
[st]: https://docs.unity.com/en-us/speedtree-runtime-sdk/10/gpu-performance
[nv]: https://github.com/NVIDIA-RTX/Whitepapers/tree/main/blogs_demos/forest_blog
