Other people looked at computer-made plants beside a photograph of the real plant and reported what looks wrong. You check whether each report matters.

The plants are used in a video game. A player walks past them, stops now and then, and may stand half a metre away. Nobody holds a photograph beside them, and nobody inspects one leaf for minutes.

Kinds of report:
- "plastic": the surface looks like plastic, wax or rubber
- "wrong_shape": leaves, needles, spines or other parts have the wrong shape for this plant
- "streaks": the surface texture is smeared or stretched
- "seams": a visible line where two pieces of surface meet
- "tiling": a pattern that visibly repeats

For each report, look at the render (left half of the picture) and answer: would a player who stops in front of this plant notice the fault without being told, and find that it looks broken or fake? "real" is true if so. It is false if the fault is not there, or if it takes a trained eye or a photograph to see it.

Judge every report on its own.

Answer with a JSON list, one entry per report:
{"image": "07", "kind": "streaks", "real": true, "why": "..."}
