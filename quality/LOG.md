# Work log

Newest last. Each entry: what changed, numbers before and after, what got worse.

## M1

**Lints and Python bindings.** Clippy warnings 100 → 0. `sylva-py` had not compiled for some time (workspace
error, PyO3 too old for Python 3.15, a missing export option); it now builds and has 4 tests. Exports of all
34 species, 938 files, are byte-identical before and after. Tests 21 → 27. Nothing got worse.

**`sylva verify`, gates 1–4.** First baseline of gate 4: 8 of 34 species clean. Every tree has twigs that miss
the bark, broadleaf trees have a few inverted triangles, and several families have open or loose parts. None of
this was reported before. The preview renderer did not show it either.

**Tree bark is now sound.** Trees with clean geometry: 0 → 8 of 8. All species: 8 → 16 of 34 under a stricter check.
- Forks on pine and spruce were sculpted on a grid with 12 cm cells, coarser than the boughs, so whole bough bases
  vanished and four pine boughs hung in the air. The grid now has a real resolution (3 cm there) and skips empty space.
- Twigs and child branches are placed on the curve the bark follows, not on the straight growth line.
- A hidden point inside the parent bent the start of every bough back on itself. It is now a straight lead-in.
- Hundreds of triangles per tree at branch bases were inside out. Pinched cells and folded creases are resolved.
- Geometry time, old and new builds run in turn: oak 47–51 → 32–44 ms, pine 15–16 → 19–21 ms, spruce 17–18 → 26–30 ms.
  Worse: pine and spruce take longer, and hero triangles rose (oak 436k → 468k, pine 199k → 230k, spruce 376k → 418k).
