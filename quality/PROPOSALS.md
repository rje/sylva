# Proposals waiting for the owner

Nothing here is in force. Until it is approved, the existing limit stands and fails.

## 1. Replace "spruce and cypress at 12M drawn triangles or fewer" (GOAL.md, section G)

**Why:** the figure counts every placed twig in full. No engine draws that. Epic's own example tree is 41M by the same
count. With real needle sizes, a closed spruce crown needs far more than 12M. See `docs/08-performance.md`.

**Now:** spruce 65.7M (was 129.9M), cypress 63.1M. Both fail the 12M limit.

**Proposed for the Nanite path, per tree.** The numbers are our judgement, apart from the 65,000.

| | Limit | Spruce | Oak |
|---|---|---|---|
| Stored triangles | 500K | 897K, fails | 437K |
| Unique parts | 32 | 12 | 12 |
| Instances | 20,000 (engine limit 65,000) | 18,615 | 4,950 |
| Vertices per triangle | 1.0 | 0.59 | 0.67 |
| Masked triangles | 0 | 0 | 0 |
| All parts in full | reported, no limit | 65.7M | 45.8M |

GPU time joins the list once Unreal can be measured (gate 14).

## 2. Limits for the traditional path, per tree

| | LOD0 | LOD1 | LOD2 | LOD3 | Impostor |
|---|---|---|---|---|---|
| Triangles, limit | 50K | 20K | 8K | 3K | 2 |
| Spruce now | 25.5K | 12.8K | 6.7K | 1.9K | 2 |
| Oak now, summer | 34.7K | 12.5K | 5.9K | 2.5K | 2 |
| Draw calls, limit | 2 | 2 | 2 | 2 | 1 |

Card layers per covered pixel are already proposed in `gates.toml` as 8, 6, 5, 4, 4. Worst views now: spruce 40, 32, 31,
31, 11; oak 35, 10, 35, 56, 6. The worst ones are from above and in winter; a summer oak from the side measures 5, 6, 12, 14, 2.

## 3. Least silhouette overlap per level

Already proposed in `gates.toml`: 0.70, 0.70, 0.65, 0.60, 0.70. Spruce now: 0.70, 0.69, 0.72, 0.72, 0.75.
A bare winter oak reaches only about 0.4, because thin twigs a pixel out of place do not overlap at all.
