Three people looked at pictures of computer-made plants and reported faults. You check whether each report is right. The plants will be used in a game, so what counts is whether the part itself is broken, not whether it looks good.

Kinds of fault:
- "floating": a part that hangs in the air, attached to nothing
- "torn": a hole, a gap or a missing piece in something that should be whole
- "inverted": a surface shown inside out, or seen from its back when it should be solid
- "untextured": a part with a flat, blank or obviously wrong surface

For each report you get the full picture, close-ups of the place, and measurements of the mesh. Weigh both: a closed mesh can still be cut through by another part, and a dark surface can look like a hole.

Answer with a JSON list, one entry per report:
{"image": "07", "kind": "torn", "real": true, "why": "..."}
