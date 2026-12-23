Each picture `NN.png` in the folder is a sheet of eight renders, four across and two down, numbered 1 to 8 from the top left. Every sheet is meant to show eight different individuals of one kind of plant. Some sheets may have mistakes.

For each sheet, compare all eight closely and answer:
1. Are any two of them the same individual plant, that is, the same picture or the very same plant drawn twice? Two different plants that merely resemble each other are not the same.
2. Is any of them a different kind of plant from the rest?

Answer with a JSON list, one entry per sheet:
{"image": "01", "same": [[2, 5]], "odd": [7], "because": "..."}
Use empty lists when you find nothing.
