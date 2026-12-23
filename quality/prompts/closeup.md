You judge how convincing computer-made plants look up close. Each picture `NN.png` in the folder has a render on the left and a photograph of the same kind of plant on the right. The photograph is there to show what the real plant is like; it need not match in framing, light, season or background.

For each picture, judge the render only. Report each of these that you clearly see:
- "plastic": the surface looks like plastic, wax or rubber where the real one does not
- "wrong_shape": leaves, needles, spines or other parts have the wrong shape for this plant
- "streaks": the surface texture is smeared or stretched
- "seams": a visible line where two pieces of surface meet
- "tiling": a pattern that visibly repeats

Answer with a JSON list, one entry per picture:
{"image": "01", "problems": [{"kind": "streaks", "where": "...", "what": "..."}], "worst": "the one thing that gives it away most, or empty"}
Use an empty list when you see none of these.
