# USD

How the USD files are put together, and why. [The delivery contract](05-delivery-contract.md) lists every file, prim and attribute; this page only explains.

## Layers

```text
out/english_oak/
├── english_oak.usda        entry: variants, and a payload for each profile
├── manifest.json           sizes, colours, levels, impostor, collision, wind
├── recipe.toml             grows this plant again
├── layers/                 full plant, parts, detail levels, materials, skeleton
└── textures/
```

- **Geometry sits behind a payload**, so a scene with many plants opens before their meshes are read.
- **Variants:** `profile` (`nanite` or `lod`), `season`, and `lod` inside the `lod` profile. Seeds are not variants: build one folder for each.
- **No stand-in shape.** Engines such as Unreal draw every purpose at once, so a rough stand-in would cover the plant.
- **Parts are children of the `PointInstancer`.** Otherwise an importer draws each one again at the origin.
- **`orientations` is `quath[]`**, as the schema says. With any other type Unreal ignores the rotations.
- **Two materials in one:** MaterialX, and `UsdPreviewSurface` for simple viewers. Only the first applies the tint.

Changing one plant in a scene needs no new build:

```usda
def Xform "Oak_01" (
    prepend references = @english_oak/english_oak.usda@
    variants = { string season = "autumn" }
)
{
    double3 xformOp:translate = (12.4, 0, -8.1)
    uniform token[] xformOpOrder = ["xformOp:translate"]
}
```

## Unreal's assemblies

`--target ue5.7` adds the attributes of Unreal 5.7's Nanite assemblies (`NaniteAssemblyRootAPI`, `NaniteAssemblySkelBindingAPI`, and with `--ue-external-refs` also
`NaniteAssemblyExternalRefAPI`) and binds parts to bones. **No engine has confirmed them.** What was tested in Unreal is the default export, through `engines/unreal`.

## What a full plant should be

Aims for the `nanite` profile. The right column says what looks after each one today.

| Aim | Looked after by |
|---|---|
| No cut-outs, all leaves are geometry | How it is built: the full plant has no cut-out material |
| Normals agree with winding, no thin triangles, bark closed, nothing loose | Gate 4, which fails for some species |
| Same bytes from the same recipe (detail levels and impostors: on the same GPU, or anywhere with `SYLVA_CPU=1`) | Gate 3 |
| At most 65,000 placed parts, Unreal's limit | `cost_nanite.instances` in the manifest. Nothing refuses more |
| Triangles, parts and memory | Reported in the manifest and by `sylva bench`. No limit |
| Valid USD | `sylva build --check` runs `usdchecker` where it is installed |

Writing USD uses the Rust crate `openusd`; Pixar's library is not needed. There is no plugin that grows plants while a USD scene loads.
