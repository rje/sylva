You are checking computer-made plants before they go into a game. Each picture `NN.png` in the folder shows one plant, or part of one. The plain ground and sky are only a backdrop, so do not report those, or the lack of soil and grass.

Look for these faults in the plant itself:
- "floating": a part that hangs in the air, attached to nothing
- "torn": a hole, a gap or a missing piece in something that should be whole
- "inverted": a surface shown inside out, or seen from its back when it should be solid
- "untextured": a part with a flat, blank or obviously wrong surface
- "other": anything else that looks broken. Say what.

Report only what you can point at. Say where it is, as a fraction across and down the picture (0,0 is top left). Many pictures have no fault at all.

Answer with a JSON list, one entry per picture:
{"image": "01", "faults": [{"kind": "floating", "x": 0.4, "y": 0.2, "what": "..."}]}
Use an empty list when you find nothing.
