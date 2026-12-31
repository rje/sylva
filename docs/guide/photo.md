# Matching a photo

A photo gives you four things to copy, in this order of importance: the outline, the way the parts are arranged, the sizes of the parts beside each other, and the colours. Most plants that look
wrong have a wrong outline or leaves of the wrong size, not a wrong shade of green.

Best is a set of photos: the whole plant standing free, a branch, a leaf seen flat, the bark, a flower or fruit. They should show one species in one season.

## 1. Read it before you write

Write down in numbers, from the photos and from what you know of the species:

- height and width, and at which share of the height it is widest; where the lowest leaves are;
- how thick the trunk is beside its height; one stem or many; how steeply limbs leave it and whether they hang;
- how long a leaf is, in centimetres; how wide beside its length and where it is widest; how many teeth, lobes or leaflets, how many side veins;
- whether leaves stand by turns, in pairs or in rings, and how much sky shows between them;
- flowers and fruit: how large, how many, where, in which season.

These numbers go into the recipe: `[growth]`, `[foliage]`, `[individuals]` and the values at the top of the graph's groups.

## 2. Hold them beside each other

    sylva compare my_plant.toml photo.jpg

writes `compare.png`: the photo on the left, your plant on the right, in the same shape and size. For the whole plant, say with `--fit` where it stands in the photo:

    sylva compare my_plant.toml photo.jpg --fit 0.03,0.04,0.98,0.87                     # left, top, right, bottom of the plant, 0 to 1

Yours is then drawn as high, on the same ground and from eye level, and the command says how wide each is beside its height. From close by, cut both so that they show the same thing at the same scale:

    sylva compare my_plant.toml leaf.jpg --view leaf_0.5m --crop 0.3,0.2,0.7,0.6
    sylva compare my_plant.toml bark.jpg --view bark_0.5m --part 0.3,0.3,0.7,0.7        # the middle of the plant's picture

`--turn 120` walks round the plant, `--light overcast` is a dull day and `--light back` has the sun behind the plant. `--season`, `--age` and `--seed` work as in `render`. `--out` names the file.

**Flowers and fruit** of a tree have no view of their own: `--view leaf_3m` with a `--part` round them, and `--turn` until they are in sight. A photo from another season needs `--season` too; which season has what
stands in the graph, in values such as `flower_when`, `fruit_when` and `leafy`.

Then name the largest difference, only one, change what causes it, and compare again. Typical causes:

| What you see | Look at |
|---|---|
| Too round, too narrow, wide in the wrong place | the crown or the points where leaves stand, in `[nodes]` |
| Looks like a toy, or like a much smaller plant | leaves too large, too few of them, trunk too thick |
| Looks like a ball of leaves | too even: more gaps, clumps of different size, some bare wood showing |
| Looks like plastic | one colour everywhere; add a little difference from leaf to leaf (`tint`), more `rough`, a duller green |
| Right from afar, wrong from close by | the outline of the leaf and its veins: `sylva guide leaf` |
| Too neat | bends, droop and turns drawn at random for each copy: `rand(…)` in `turn`, `lean` and `size` |

Three or four rounds bring most of the likeness. Do not chase the photo's light, blur or background.

## 3. Colours

    sylva colour photo.jpg 0.42,0.31 0.6,0.7          # places from the top left corner, 0 to 1
    sylva colour photo.jpg 0.42,0.31,0.05             # looks further round it, here 5% of the width
    sylva colour photo.jpg                            # the main colours, and where they are

prints for each place the colour as a recipe wants it, such as `rgb(0.071, 0.152, 0.034)`. In a formula it can be pasted as it is; in `[foliage]` and `[bark]` the same three numbers stand in square brackets.

**A photo shows the colour times the light.** So:

- Read where the light is even: in open shade or on a dull day, never on a shiny spot and never in deep shadow. Read a few leaves and take the middle.
- If something in the photo is pure white in truth (paper, a white flower, not a cream label) and stands in the same light, name it: `--white 0.8,0.9`. That takes out the brightness and the tint of the light.
- Without that, trust the hue and correct the brightness. Usual values for green, the largest of the three numbers: leaves of most trees 0.10 to 0.20, pale or young leaves up to 0.35, dark evergreen leaves 0.05 to 0.10.
  Bark lies between 0.05 and 0.30 and a white petal near 0.8. Hardly anything in nature is above 0.85, and green leaves always have some red in them, about half as much as green.
- Read the photo and your own `compare.png` with the same command to see which way you are off. Do not expect equal numbers: your picture has a sun of its own.

## 4. When it is good enough

Look at the comparison as small as it will be seen in the game. If someone who knows the plant would name it, go on to the seasons, the seeds and `sylva guide check`.
