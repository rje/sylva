Each picture `NN.png` in the folder shows two plants side by side, drawn with the same light and camera. One was made by a program that grows plants by rule. The other is a model that an artist built from scans or photographs of real plants. They need not be the same species, size or age, and that tells you nothing.

For each picture, decide which side is the artist's model. Always choose one, even if you have to guess.

Answer with a JSON list, one entry per picture:
{"image": "01", "artist": "left" or "right", "sure": true or false, "because": "what gave it away"}
