# Changes to checks

Every change to a limit, check, camera, seed, sample size or reviewer prompt, with results before and after on
the same assets.

- **New: gates 1–4.** No earlier version to compare with. Gate 4 also requires closed bark (no open edges), which
  the scorecard row does not name but section 5B of the goal does.
- **Gate 4, floating parts: inside test replaced.** The first version called a twig "inside" when it lay behind the
  nearest bark triangle. Where a child branch starts inside its parent, the nearest triangle is the child's, so
  healthy twigs were reported. It now counts surfaces crossed on the way out, which stays right when closed shapes
  overlap, and a part fully buried in another no longer counts as loose. This makes the check report less, so two
  planted cases were added for it (buried part, twig beside a branch start), each with a loose twin that must be
  caught. Same plants, floating before → after: oak 24 → 0, birch 55 → 1, willow 94 → 3, maple 21 → 0, olive 46 → 0,
  pine 165 → 162, spruce 184 → 1, cypress 361 → 0, date palm 77 → 15, fan palm 61 → 6, tree fern 81 → 76,
  rhododendron 324 → 178, sagebrush 747 → 716, ivy 43 → 23, wisteria 1350 → 946, sunflower 309 → 214, bamboo 14 → 8,
  snag 1 → 0, fallen log 23 → 0, debris 122 → 108. Species clean: 8 → 9.
- **Gate 6: strict LOD check, new.** `sylva lodcheck` averages four views with one seed, season and sun. The gate
  judges each view alone: 5 cameras (one from above), 6 sun directions, 3 seeds, 4 seasons, 85 views per level, and
  compares the camera-move change during each switch with ordinary frames. A level that was not generated fails.
  Sword fern: 5 of 5 rows pass `lodcheck`, 3 of 5 pass the gate (LOD3 30/85 views bad, impostor 41/85). `lodcheck`
  and its numbers are unchanged. The minimum silhouette overlap is proposed, not approved, so the gate can report
  UNAPPROVED at best.
- **Gate 1: picture cases** added for brightness, coverage, colour and switch jumps, just past and just inside.
