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

The table holds the 60 species of 1.0, measured on 25 December 2026 on a 4-core cloud machine **while builds and other
drawings ran beside it**, so read the times as an upper limit, not as a benchmark. Memory is not affected by that.
In 49 of the 60 the detail levels and the impostor take longest, in the others the KTX2 textures; the geometry itself takes under 3 seconds everywhere.

<!-- sylva speed: begin -->
Textures 2048 px, 4 threads, linux on x86_64. Seconds; memory is the most the process had held by the end of that stage, in MB.

| Species | Stored triangles | Geometry | Textures | Memory | Levels and impostor | Memory | USD | glTF | KTX2 | Memory |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| agave | 52K | 0.04 | 4.59 | 288 | 26.47 | 1440 | 0.19 | 0.39 | 20.26 | 1440 |
| amanita_mushroom | 132K | 2.55 | 3.06 | 323 | 10.69 | 1006 | 0.15 | 0.09 | 9.42 | 1087 |
| apple_tree | 310K | 0.12 | 6.68 | 318 | 64.10 | 1954 | 0.45 | 0.40 | 25.40 | 1954 |
| bald_cypress | 565K | 0.16 | 3.60 | 362 | 56.80 | 2142 | 0.46 | 0.43 | 19.91 | 2142 |
| banana_plant | 47K | 0.09 | 2.54 | 290 | 6.63 | 1346 | 0.20 | 0.23 | 13.17 | 1346 |
| banyan_fig | 860K | 0.47 | 3.61 | 405 | 61.61 | 1639 | 0.70 | 0.49 | 21.34 | 1769 |
| bilberry | 15K | 0.01 | 2.65 | 289 | 34.64 | 1038 | 0.17 | 0.34 | 16.59 | 1161 |
| black_alder | 515K | 0.18 | 3.54 | 343 | 44.82 | 2055 | 0.48 | 0.44 | 27.49 | 2055 |
| boxwood_hedge | 63K | 0.02 | 3.50 | 297 | 51.73 | 2168 | 0.33 | 0.54 | 22.27 | 2402 |
| bracken_fern | 874K | 0.95 | 3.73 | 396 | 94.08 | 2221 | 0.47 | 0.41 | 14.91 | 2221 |
| chanterelle_cluster | 103K | 0.26 | 1.95 | 293 | 5.96 | 850 | 0.09 | 0.03 | 5.18 | 877 |
| coconut_palm | 214K | 0.14 | 2.66 | 308 | 20.37 | 3719 | 0.38 | 0.46 | 20.51 | 3719 |
| common_hawthorn | 304K | 0.11 | 4.06 | 326 | 59.98 | 1898 | 0.45 | 0.40 | 27.73 | 1898 |
| common_hazel | 87K | 0.03 | 3.80 | 298 | 58.80 | 2290 | 0.27 | 0.46 | 23.38 | 2444 |
| common_juniper | 207K | 0.18 | 5.19 | 315 | 42.21 | 1448 | 0.41 | 0.43 | 32.31 | 1527 |
| common_reed | 114K | 1.19 | 3.09 | 337 | 51.43 | 1683 | 0.19 | 0.27 | 19.74 | 1683 |
| date_palm | 165K | 0.22 | 3.73 | 302 | 42.06 | 3956 | 0.38 | 0.49 | 29.67 | 3956 |
| dog_rose | 75K | 0.03 | 4.79 | 297 | 78.29 | 2451 | 0.36 | 0.48 | 30.76 | 2711 |
| echeveria_rosette | 18K | 0.01 | 4.07 | 285 | 28.99 | 3458 | 0.26 | 0.41 | 26.46 | 3458 |
| english_ivy | 76K | 0.08 | 5.94 | 297 | 60.77 | 2818 | 0.42 | 0.55 | 20.89 | 2818 |
| english_oak | 521K | 0.14 | 0.56 | 429 | 92.39 | 2118 | 0.50 | 0.41 | 34.57 | 2118 |
| european_beech | 584K | 0.24 | 4.83 | 355 | 87.69 | 2143 | 0.63 | 0.53 | 36.22 | 2143 |
| fan_palm | 174K | 0.23 | 3.89 | 312 | 18.41 | 1824 | 0.38 | 0.48 | 27.66 | 1824 |
| forest_moss_cushion | 4K | 0.00 | 3.96 | 283 | 51.39 | 3202 | 0.27 | 0.44 | 19.44 | 3202 |
| giant_bamboo | 322K | 0.08 | 4.00 | 358 | 54.83 | 1990 | 0.34 | 0.52 | 29.13 | 1990 |
| giant_glowcap | 85K | 0.13 | 3.56 | 297 | 10.22 | 1574 | 0.22 | 0.03 | 12.83 | 1574 |
| grey_willow | 143K | 0.05 | 5.98 | 316 | 113.65 | 2246 | 0.45 | 0.53 | 29.51 | 2288 |
| italian_cypress | 549K | 0.20 | 4.58 | 350 | 30.02 | 1592 | 0.41 | 0.42 | 15.17 | 1654 |
| japanese_maple | 595K | 0.25 | 2.71 | 360 | 65.05 | 2001 | 0.87 | 0.52 | 50.59 | 2073 |
| lantern_bush | 23K | 0.01 | 5.04 | 286 | 7.92 | 1476 | 0.17 | 0.30 | 24.47 | 1476 |
| lavender | 18K | 0.03 | 7.18 | 286 | 68.05 | 918 | 0.37 | 0.40 | 34.20 | 1180 |
| meadow_grass | 18K | 0.17 | 4.35 | 323 | 46.31 | 1004 | 0.19 | 0.35 | 21.99 | 1206 |
| monstera | 18K | 0.01 | 4.45 | 286 | 10.28 | 1560 | 0.17 | 0.24 | 18.89 | 1560 |
| moth_orchid | 25K | 0.12 | 3.76 | 288 | 3.25 | 778 | 0.17 | 0.25 | 19.49 | 876 |
| norway_spruce | 892K | 0.35 | 0.97 | 445 | 110.96 | 1663 | 0.88 | 0.52 | 24.06 | 1804 |
| olive_tree | 339K | 0.17 | 5.45 | 326 | 72.70 | 1717 | 0.53 | 0.47 | 35.43 | 1717 |
| pampas_grass | 147K | 0.79 | 2.80 | 351 | 259.97 | 1735 | 0.39 | 0.46 | 33.88 | 1735 |
| prickly_pear | 127K | 0.32 | 4.22 | 299 | 25.29 | 1707 | 0.35 | 0.36 | 21.37 | 1707 |
| red_osier_dogwood | 28K | 0.02 | 5.56 | 287 | 78.33 | 2435 | 0.35 | 0.47 | 33.79 | 2693 |
| reindeer_lichen | 43K | 0.19 | 4.16 | 290 | 88.02 | 3877 | 0.28 | 0.34 | 18.37 | 3877 |
| rhododendron | 111K | 0.03 | 3.66 | 313 | 56.42 | 2324 | 0.28 | 0.52 | 27.26 | 2324 |
| rosemary | 45K | 0.03 | 4.73 | 290 | 94.09 | 2260 | 0.28 | 0.45 | 30.06 | 2260 |
| sagebrush | 49K | 0.02 | 5.19 | 288 | 66.47 | 2297 | 0.32 | 0.42 | 27.80 | 2297 |
| saguaro_cactus | 75K | 0.02 | 0.71 | 335 | 28.59 | 2027 | 0.35 | 0.32 | 16.87 | 2027 |
| scots_pine | 751K | 0.33 | 7.38 | 399 | 64.88 | 1626 | 0.65 | 0.48 | 22.38 | 1904 |
| silver_birch | 306K | 0.20 | 6.06 | 320 | 33.12 | 1928 | 0.42 | 0.39 | 22.30 | 1928 |
| silver_fir | 1106K | 0.26 | 4.36 | 432 | 118.29 | 2251 | 1.03 | 0.48 | 19.76 | 2251 |
| sphagnum_moss | 91K | 0.12 | 3.49 | 294 | 58.76 | 3799 | 0.21 | 0.49 | 14.35 | 3799 |
| stone_pine | 187K | 0.07 | 5.17 | 307 | 41.90 | 1503 | 0.38 | 0.46 | 22.01 | 1506 |
| sunflower | 53K | 0.10 | 3.35 | 290 | 4.00 | 1318 | 0.17 | 0.27 | 15.89 | 1318 |
| sword_fern | 369K | 0.51 | 2.68 | 354 | 27.45 | 1400 | 0.21 | 0.37 | 16.73 | 1593 |
| tank_bromeliad | 37K | 0.08 | 2.56 | 289 | 6.58 | 830 | 0.09 | 0.22 | 10.20 | 895 |
| tree_fern | 1105K | 1.15 | 4.63 | 388 | 27.20 | 1711 | 0.69 | 0.55 | 27.10 | 1711 |
| twisted_hollow_tree | 208K | 0.11 | 5.57 | 312 | 39.62 | 1910 | 0.52 | 0.41 | 37.21 | 1910 |
| weeping_willow | 425K | 0.24 | 4.78 | 333 | 87.03 | 1921 | 0.61 | 0.43 | 38.22 | 2037 |
| wheat_clump | 36K | 0.02 | 3.18 | 324 | 7.32 | 872 | 0.22 | 0.28 | 21.18 | 943 |
| white_water_lily | 60K | 0.11 | 3.67 | 291 | 6.55 | 774 | 0.16 | 0.28 | 19.66 | 945 |
| wisteria_vine | 62K | 0.08 | 5.59 | 291 | 52.91 | 2524 | 0.33 | 0.48 | 32.66 | 2524 |
| world_tree | 799K | 1.33 | 11.85 | 376 | 61.21 | 2184 | 0.75 | 0.47 | 56.74 | 2184 |
| yoshino_cherry | 728K | 0.33 | 9.83 | 374 | 165.44 | 2017 | 0.54 | 0.48 | 28.92 | 2139 |
<!-- sylva speed: end -->

[nf]: https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-foliage
[na]: https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-assemblies
[nc]: https://dev.epicgames.com/documentation/en-us/unreal-engine/working-with-naniteenabled-content
[st]: https://docs.unity.com/en-us/speedtree-runtime-sdk/10/gpu-performance
[nv]: https://github.com/NVIDIA-RTX/Whitepapers/tree/main/blogs_demos/forest_blog
