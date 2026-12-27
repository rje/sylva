# Sources

Everything from outside that is shipped, or used for comparison.

## Shipped

Surfaces in `crates/sylva-mesh/surfaces`, made from these with `tools/surfaces/prepare.py`. All are in the public domain (CC0),
so exports carry no conditions. Growth, shape and placement stay generated; only bark and leaf surfaces come from scans.

| Surface | Source | License | What we changed |
|---|---|---|---|
| `oak_bark` | [ambientCG Bark001](https://ambientcg.com/a/Bark001) | CC0 | strips joined into a tile of one square metre, broad shading evened out |
| `oak_leaves` | [*Quercus robur*, sheet QFA0654641](https://www.gbif.org/occurrence/6391696407), Herbier Louis-Marie, Université Laval | CC0, stated for the record and for the image | six leaves cut out, outlines traced to meshes, colour kept only relative to each leaf's average, relief taken from the veins. File hash (SHA-256) starts f8aed543c53e94df |
| `fern_leaflets` | *Polystichum munitum*, sheets [KHD00053351](https://www.gbif.org/occurrence/2242414166) and [KHD00053350](https://www.gbif.org/occurrence/2242415234), Kathryn Kalmbach Herbarium, Denver Botanic Gardens | CC0, stated for the record and for the image | seven leaflets from above and three from below, straightened along the midrib. File hashes start 79134f4be3adc4fdeb7d and 10c634689c3a0f97b788 |
| `spruce_bark` | [ambientCG Bark006](https://ambientcg.com/a/Bark006) | CC0 | as `oak_bark`, laid at half a metre, and 60% of its variation in hue taken out |
| `saguaro_skin` | five photos of *Carnegiea gigantea* on iNaturalist: [146660547](https://www.inaturalist.org/observations/146660547) (Theo Summer), [337752445](https://www.inaturalist.org/observations/337752445) (Tia Tyler), [29919023](https://www.inaturalist.org/observations/29919023) (Alan Weakley, two photos), [18559086](https://www.inaturalist.org/observations/18559086) (Rosie Bell) | CC0, stated for each photo | green skin straightened between crest and valley, shading removed; patches of cork, ringed spots and old spine cushions cut out and laid over it, where noise says cork would grow; then flecks, pits and scars drawn by formula (`weather` in `tools/surfaces/prepare.py`). File hashes start 8feb05fe788c3d8a, 6a6e20bbdd6fbf7c, 28617ddeb5e9eb28, 6b05d4eded388f30, aa7d06270375f31e |
| `grass_blades` | [ambientCG Foliage001](https://ambientcg.com/a/Foliage001) | CC0 | four blades straightened to columns of one width, and turned over; hue pulled toward the blade's average |
| `fly_agaric` | three photos of *Amanita muscaria* on iNaturalist: [344236635](https://www.inaturalist.org/observations/344236635) (Paula Zermoglio, two photos), [341629140](https://www.inaturalist.org/observations/341629140) (Damien Wallace) | CC0, stated for each photo | cap skin with the veil's remains covered over, stem straightened, four warts cut out. File hashes start b33c684e23452243, 53b589311c24a950, 62bfd8afeac5ec60 |

The leaf sheets were downloaded from the herbaria's own servers, the photos from iNaturalist's open data. Collections that refuse automated downloads, or that state no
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

Reference photos are never shipped. Their links, licenses, authors and hashes are in `quality/references/` and `quality/species/`, so that a
check can fetch the same ones again. Three got into the review batch `m5-b247831` by mistake; they were removed on 27 December 2026 and
remain in the git history. They are among the photos credited in `quality/references/` for fly agaric, saguaro and English oak.
