# Work log

Newest last. Each entry: what changed, numbers before and after, what got worse.

## M1

**Lints and Python bindings.** Clippy warnings 100 → 0. `sylva-py` had not compiled for some time (workspace
error, PyO3 too old for Python 3.15, a missing export option); it now builds and has 4 tests. Exports of all
34 species, 938 files, are byte-identical before and after. Tests 21 → 27. Nothing got worse.

**`sylva verify`, gates 1–4.** First baseline of gate 4: 8 of 34 species clean. Every tree has twigs that miss
the bark, broadleaf trees have a few inverted triangles, and several families have open or loose parts. None of
this was reported before. The preview renderer did not show it either.
