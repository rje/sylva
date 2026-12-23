# Sources

Everything from outside that is shipped, or used for comparison.

## Shipped

Surfaces in `crates/sylva-mesh/surfaces`, made from these with `tools/surfaces/prepare.py`. All are in the public domain (CC0),
so exports carry no conditions. Growth, shape and placement stay generated; only bark and leaf surfaces come from scans.

| Surface | Source | License | What we changed |
|---|---|---|---|
| `oak_bark` | [ambientCG Bark001](https://ambientcg.com/a/Bark001) | CC0 | strips joined into a tile of one square metre, broad shading evened out |
| `oak_leaves` | [*Quercus robur*, sheet QFA0654641](https://www.gbif.org/occurrence/6391696407), Herbier Louis-Marie, Université Laval | CC0, stated for the record and for the image | six leaves cut out, outlines traced to meshes, colour kept only relative to each leaf's average, relief taken from the veins. File hash (SHA-256) starts f8aed543c53e94df |

The leaf sheet was downloaded from the herbarium's own server. Collections that refuse automated downloads, or that state no
license for the image itself, are not used.

## For comparison only

| Item | Source | License | How it was made | Used for |
|---|---|---|---|---|
| `fern_02` | [Poly Haven](https://polyhaven.com/a/fern_02), Rob Tuytel, Rico Cilliers | CC0 | modelled, with scanned leaves | yardstick, gate 8 |
| `fir_sapling` | [Poly Haven](https://polyhaven.com/a/fir_sapling), Rob Tuytel, Rico Cilliers | CC0 | modelled from photographs | yardstick, gate 8 |
| `island_tree_02` | [Poly Haven](https://polyhaven.com/a/island_tree_02), Rob Tuytel, Rico Cilliers | CC0 | scan, cleaned up | yardstick, gate 8 |
| `pine_sapling_small` | [Poly Haven](https://polyhaven.com/a/pine_sapling_small), Rob Tuytel, Rico Cilliers | CC0 | modelled from photographs | yardstick, gate 8 |
| `shrub_03` | [Poly Haven](https://polyhaven.com/a/shrub_03), Rico Cilliers | CC0 | modelled | yardstick, gate 8 |
| `dead_tree_trunk` | [Poly Haven](https://polyhaven.com/a/dead_tree_trunk), Rob Tuytel | CC0 | by one artist, method not stated | yardstick, gate 8 |
| `rock_moss_set_02` | [Poly Haven](https://polyhaven.com/a/rock_moss_set_02), Kless Gyzen | CC0 | by one artist, method not stated | not used yet |

Checked 22 December 2026: all files match the hashes Poly Haven publishes, and its license page says CC0.

Reference photos are never shipped or committed. Their links, licenses, authors and hashes are in
`quality/references/`.
