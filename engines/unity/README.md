# Sylva plants in Unity

Tested in Unity 6000.7.1 with URP 17.7 on a Mac: 24 plants, from fly agaric to willow and spruce, look as in Sylva. The far levels keep shape and colour, but are up to 1.5 times too
bright in direct sun, and those of bamboo, birch and meadow grass get thin.

Needs Unity 6000.4 or later, with URP and linear colour space.

1. `sylva build english_oak --gltf --reference`
2. In Unity: Window > Package Manager > + > Install package from disk, and choose `com.sylva.plants/package.json`.
3. Assets > Import Sylva Plant, and choose the folder from step 1. From a script: `Sylva.SylvaImporter.Import(folder)`.

Two prefabs appear in `Assets/Sylva/<plant>`:

- `<plant>`: the levels of detail in an LODGroup, with the impostor as the last one. For most places.
- `<plant>_full`: the whole plant, its twigs and leaves drawn with GPU instancing by the `SylvaPlant` component. For close-ups only: a full spruce is hundreds of millions of triangles, and Unity has no Nanite.

Both carry the collision capsules. Importing again updates the same files.

## Check

    python3 engines/unity/check.py out/english_oak

makes a project in `target/unity`, imports the plant without a window, draws Sylva's reference views and compares them. It prints `IMPORT PASS`,
`IMPORT FAIL` or `IMPORT NOT RUN`. The first run is slow and may fetch Unity's own packages from its registry. The editor needs a licence.

## Good to know

- The package reads Sylva's glTF itself. glTFast 6.13 drops custom instance attributes, where the open sky around each part and its own shade are, and does not read MSFT_lod.
- Normal maps are imported as plain textures on purpose. Their length says how rough a surface looks from afar, and Unity's normal map type drops it.
- LOD Bias in the Quality settings moves all switch distances. At 1 they are Sylva's.
- Do not mark the impostor for static batching: it finds its centre from the object's matrix.
- The parts of the full plant are drawn, not made into objects: they cannot be picked in the Scene view, and are not in light bakes.
- The shaders take URP's lights, shadows, fog and ambient light. They leave out lightmaps, probe volumes, reflection probes, ambient occlusion, decals,
  rendering layers and motion vectors.
- Wind is not in yet; its place in the vertex shader is marked. HDRP is left out: it needs a second set of shaders.
