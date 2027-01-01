# Delivery contract

What `sylva build` writes into a plant's folder. Written for someone who builds an importer and has not seen the code.
Describes `schema_version` **2.6**.

- **Not engine-tested** marks what no engine has confirmed. Section 13 lists all of it.
- "Share" means a number from 0 to 1.
- Example values come from a real build of `amanita_mushroom` (fly agaric).

| Section | |
|---|---|
| 1 | [Quick start](#1-quick-start) |
| 2 | [Folder and flags](#2-folder-and-flags) |
| 3 | [Units, axes, winding, UV, normals](#3-conventions) |
| 4 | [Which form of the plant to load](#4-which-form-to-load) |
| 5 | [Manifest fields](#5-manifest-fields) |
| 6 | [USD layers and attributes](#6-usd) |
| 7 | [glTF files](#7-gltf) |
| 8 | [Materials](#8-materials) |
| 9 | [Stored light](#9-stored-light) |
| 10 | [Impostor](#10-impostor) |
| 11 | [KTX2 textures](#11-ktx2-textures) |
| 12 | [Collision, wind, seasons](#12-collision-wind-seasons) |
| 13 | [What has been tested](#13-what-has-been-tested) |
| 14 | [What the version number promises](#14-what-the-version-number-promises) |
| 15 | [Packs](#15-packs) |

## 1. Quick start

1. Read `manifest.json`. Refuse it if `schema_version` does not start with `2.`.
2. Choose the full plant or the detail levels (section 4).
3. Load USD through `root_usda`, or glTF as `<species_id>.gltf` (levels) or `<species_id>_full.gltf` (full plant).
4. Multiply colour textures by the tint (section 8). Without it the colours are wrong.
5. If the levels are used and `has_impostor` is true, draw the impostor at small sizes (section 10).

## 2. Folder and flags

`sylva build <species id or recipe.toml> [flags]` writes to `out/<species_id>`, or to the folder given with `--out`.

An existing folder is not emptied. Files from an earlier build can remain. The manifest is rewritten every time.

### Files

| File | Written | Content |
|---|---|---|
| `manifest.json` | always | Section 5 |
| `<species_id>.usda` | always | USD root. Refers to `layers/` |
| `recipe.toml` | always | Recipe that builds this plant again, seed included. Texture size and extra files need their flags again |
| `layers/geo_nanite.usdc` | always | Full plant: trunk mesh and placed parts |
| `layers/geo_lod.usda` | always | Detail levels, as variants |
| `layers/lod_meshes.usdc` | always | Meshes of the detail levels |
| `layers/mtl.usda` | always | Materials `Bark`, `Foliage`, `Accent` |
| `layers/prototypes.usdc` | plant has parts | Each part once |
| `layers/skel.usdc` | plant has bones | Skeleton |
| `layers/mtl_impostor.usda` | impostor or cards | Materials `Impostor`, `LodCards` |
| `layers/debris.usdc` | recipe edits drop cut wood | Loose pieces. Nothing refers to this file |
| `textures/bark_{albedo,normal,orm,height}.png` | always | |
| `textures/leaf_{albedo,normal,orm,sss}.png` | a part or level uses the leaf material | |
| `textures/accent_{albedo,normal,orm}.png` | `has_accent` | Flowers, fruit, caps, spines |
| `textures/lod_card_{albedo,normal,orm,sss}.png` | levels use cards or baked skins | `lod_card_albedo` is RGBA |
| `impostor_meta.json`, `textures/impostor_*.png` | `has_impostor` | Section 10 |
| `<species_id>.gltf`, `.bin` | `--gltf` | Detail levels |
| `<species_id>_full.gltf`, `.bin` | `--gltf` | Full plant with instancing |
| `textures/{bark,leaf,accent,lod_card}_base_color.png` | `--gltf` | Colour textures for glTF only. RGBA |
| `textures/{leaf,accent,lod_card}_transmission.png` | `--gltf`, has leaves, petals or cards | Light through them, for glTF only. RGBA |
| `textures/ktx2/*.ktx2` | `--ktx2` | Section 11 |
| `reference/views.json`, `reference/*.png` | `--reference` | Sylva's own pictures, to compare an import with |
| `<species_id>.usdz` | `--usdz` | USD layers, their PNGs and `recipe.toml` in one file. No manifest, glTF, KTX2 or `impostor_meta.json` |

The manifest names the glTF files in `gltf` since 2.1. For older folders, build the names from `species_id`.

### Flags

| Flag | Values | Effect |
|---|---|---|
| `--seed` | integer | Another individual |
| `--age` | 0.25 to 1.50 | 1 is the grown plant |
| `--season` | `spring`, `summer`, `autumn`, `winter` | Season the plant is built in |
| `--target` | `standard`, `lod`, `ue5.7` | `lod`: USD opens on the detail levels. `ue5.7`: adds Unreal's Nanite assembly attributes |
| `--ue-external-refs` | | With `ue5.7`: adds asset paths under `/Game/Foliage/` |
| `--tex-res` | power of two, 128 to 8192, default 4096 | Bark size. Leaf textures stop at 2048 |
| `--density` | 0.10 to 3.20 | Amount of foliage |
| `--style` | `nanite_realistic`, `realtime_cards`, `stylized_painterly`, `toon`, `low_poly`, `voxel` | Look of the plant |
| `--gltf`, `--ktx2`, `--usdz`, `--reference` | | Add the files above |
| `--force-impostor`, `--no-impostor` | | Override the automatic choice |
| `--plant-only` | | Leaves out detail levels, impostor and stored shade. Takes 1 to 2 seconds; enough for Unreal with Nanite. Not with `--target lod` |
| `--levels-only` | | Keeps only `<id>.gltf`, its `.bin`, the pictures that it and the far stand-in use, and the manifest, whose `root_usda` is null and whose `gltf` has no `full` |
| `--check` | | Runs `usdchecker` on the result |

Without an override, the recipe decides with `[lod] impostor`: `"always"`, `"never"`, or `"auto"`, the default, which writes one for
plants at least 2.5 m high. The built-in ferns, fungi, grasses, herbs, shrubs and vines say `"never"`.

## 3. Conventions

| Topic | USD | glTF |
|---|---|---|
| Unit | metre | metre |
| Axes | right-handed, Y up | right-handed, Y up |
| Origin | base of the plant at ground level. Parts may lie below y = 0 | same |
| Faces | triangles | triangles, 32-bit indices |
| Front face | counter-clockwise | counter-clockwise |
| V coordinate | up: v = 0 is the **bottom** image row | down: v = 0 is the **top** image row |
| Tangent | `primvars:tangents`, xyz and sign w | `TANGENT`, the same values |
| Quaternion order | w, x, y, z | x, y, z, w |
| Matrix | row vectors, v' = v M | none written |

- V: `v_gltf = 1 - v_usd`. Image files store the top row first.
- Normal maps are OpenGL style: green points up the image. For DirectX style (Unreal), flip green.
- Bitangent = `w * cross(normal, tangent)`. It points up the image in both formats.
- Bark, including the wood of parts, is single-sided. `Foliage`, `Accent`, cards and impostor are double-sided. Flip the
  normal on their back faces.
- Bark and leaf UVs can leave 0..1: repeat them. Clamp cards and impostor. The glTF sampler says repeat for all.

## 4. Which form to load

| | Full plant | Detail levels |
|---|---|---|
| For | Nanite and similar, close-ups, offline rendering | Traditional engines |
| USD | variant `profile = nanite` | variant `profile = lod`, then variant `lod` |
| glTF | `<species_id>_full.gltf` | `<species_id>.gltf` |
| Geometry | one trunk mesh, and parts placed many times | LOD0 to LOD3, one mesh each |
| Cut-outs | none, all geometry is opaque | cards are cut out by alpha |
| Impostor | not needed | below the last switch size |
| Cost | `cost_nanite` | `cost_traditional` |

The full plant can have tens of millions of placed triangles (`cost_nanite.placed_triangles`). Do not merge the parts into
one mesh.

### Switch sizes

Size = drawn height of the plant ÷ height of the picture.

| Drawn | Size | Distance for a 60° vertical field of view |
|---|---|---|
| LOD0 | above 0.5 | under 1.7 × height |
| LOD1 | 0.5 to 0.25 | to 3.5 × height |
| LOD2 | 0.25 to 0.12 | to 7.2 × height |
| LOD3 | 0.12 to 0.06 | to 14.4 × height |
| Impostor | below 0.06 | beyond |

- `distance = height_m / (2 * tan(fov_y / 2) * size)`.
- Take the sizes from `lod_max_screen_height_fraction`. Each value is the largest size its level is made for. Those of ground cover are smaller, because its width decides and it is low.
- Without an impostor, keep LOD3 or cull.
- A level can equal the one before it, or have no bark mesh.
- LOD levels in Unreal: **not engine-tested**.

## 5. Manifest fields

`manifest.json` is one JSON object. Fields marked **2.1**, **2.2**, **2.3**, **2.4**, **2.5** or **2.6** are new in that version. All others exist since 2.0 or earlier.
Numbers were stored in 32 bits: 0.06 reads 0.05999999865889549. Compare with a tolerance.

### Identity

| Field | Type | Meaning |
|---|---|---|
| `schema_version` | string | `"2.6"` |
| `species_id` | string | Also the base of file names |
| `display_name` | string | For people |
| `family` | string | `broadleaf`, `conifer`, `palm`, `fern`, `shrub`, `vine`, `grass`, `herbaceous`, `succulent`, `fungi`, `deadwood`, `prop` |
| `solver` | string | Growth model, such as `excurrent` |
| `seed` | integer | Unsigned, 64 bits |
| `season` | string | Season the plant was built in |
| `state` | string | **2.3**. `living`, `dead`, `stump`, `felled` or `snowy`. Without it: `living`. A stump and a felled tree with the same species, seed and age are two halves of one tree: give both the same transform |
| `patch_size_m` | number or null | **2.3**. Ground cover: side of the square in metres. Squares of the same recipe and size fit beside each other for all seeds. Place them that far apart, unturned |
| `age` | number | 0.25 to 1.5 |
| `target` | string | Value of `--target` |
| `look_light` | object | **2.5**. Only on plants built with `--look`: how the art style wants light to fall. Shapes, colours and textures are already in that style. Fields and a shader: [looks](looks.md#in-an-engine) |
| `root_usda` | string | File name of the USD root |

### Size

| Field | Type | Meaning |
|---|---|---|
| `bounds_min`, `bounds_max` | number[3] | Box of the drawn plant, metres |
| `height_m` | number | Height of that box, including what lies below the ground |
| `crown_radius_m` | number | Half the box's larger horizontal side |

### Geometry and cost

| Field | Type | Meaning |
|---|---|---|
| `unique_triangles` | integer | Trunk plus every part once, unused parts included |
| `effective_triangles` | integer | Trunk plus every placed part |
| `prototype_count` | integer | Different parts, unused ones included |
| `instance_count` | integer | Placed parts |
| `bone_count` | integer | Bones in `skel.usdc`. 0: no skeleton |
| `has_accent` | boolean | The third material is used |
| `accent_through` | number | **2.4**. Light the third material passes, against what it reflects. 0 if it has no petals. Section 8 |
| `nanite_alpha_masked_triangles` | integer | Always 0 |
| `cost_nanite` | object | Next table |
| `cost_traditional` | object | Next table but one |

| `cost_nanite.` | Type | Meaning |
|---|---|---|
| `stored_triangles` | integer | Trunk plus every **used** part once |
| `trunk_triangles` | integer | Trunk alone |
| `parts` | integer | Used parts |
| `largest_part_triangles` | integer | |
| `instances` | integer | Same as `instance_count` |
| `bones` | integer | Bones of the grown skeleton. Can exceed `bone_count`, which counts exported ones |
| `vertices_per_triangle` | number | Lower is better for Nanite. 3 means nothing is shared |
| `placed_triangles` | integer | Same as `effective_triangles` |
| `masked_triangles` | integer | Always 0 |

| `cost_traditional.` | Type | Meaning |
|---|---|---|
| `levels[]` | object[] | LOD0 to LOD3, then `Impostor` if there is one |
| `levels[].name` | string | |
| `levels[].triangles` | integer | The impostor counts 2 |
| `levels[].masked_triangles` | integer | Triangles with the card material. Some of them can be fully opaque |
| `levels[].materials` | integer | Draw calls |
| `levels[].screen_size` | number | Largest size it is made for (section 4) |
| `texture_mb` | number | Card and impostor maps at 1 byte per texel, with mips. Bark and leaf textures are not counted |

### Detail levels

| Field | Type | Meaning |
|---|---|---|
| `lod_triangles` | object | Level name → triangles. `Impostor` is 6 here: the crossed quads in USD (section 6) |
| `lod_max_screen_height_fraction` | object | Level name → largest size. `Impostor` only if there is one |
| `lod_foliage_mode` | string | `alpha_cards`: material 2 of the levels uses the `lod_card` textures. `opaque_decimated_3d`: simplified geometry |
| `lod_alpha_threshold` | number | 0.5 with `alpha_cards`, otherwise 0 |

### Textures and colour

| Field | Type | Meaning |
|---|---|---|
| `texture_res_bark`, `texture_res_leaf` | integer | Width in texels. Other textures can be smaller |
| `uv_convention` | string | Text. Describes USD (section 3) |
| `normal_convention` | string | `opengl_y_up` |
| `orm_channels` | string | `R=ao,G=roughness,B=metallic`. True for the PNGs, not for KTX2 |
| `display_color_mode` | string | `absolute_linear`: `displayColor` is the final average colour, linear |
| `tint_primvar` | string | `sylva:tint` |
| `tint_reference` | object | `bark`, `foliage`, `accent`: number[3], linear. Section 8 |
| `textures` | object[] | **2.1**. Only with `--ktx2`. Section 11 |

### Stored light

| Field | Type | Meaning |
|---|---|---|
| `sky` | object | **2.1**. Missing if no light was measured |
| `sky.usd_primvar` | string | `sylva:sky` |
| `sky.gltf_vertex` | string | `TEXCOORD_1` |
| `sky.gltf_instance` | string | `_SKY`. Missing if the placed parts have none |
| `sky.formula` | string | `max(0, w + dot(xyz, n))`. Does not apply to `TEXCOORD_1`. Section 9 |
| `instance_tint.usd_primvar` | string | **2.1**. `sylva:instanceTint`. Section 8 |
| `instance_tint.gltf_instance` | string | **2.1**. `_TINT`. Section 8 |
| `gltf.levels`, `gltf.full` | string | **2.1**. The glTF files, only with `--gltf` |

### Impostor

| Field | Type | Meaning |
|---|---|---|
| `has_impostor` | boolean | The impostor files exist |
| `impostor_recommended` | boolean | Sylva advises using it |
| `impostor_projection` | string | `hemi_octahedral`, or empty |
| `impostor_grid_size` | integer | 8, or 0 |
| `impostor_radius_m` | number | Same as `impostor.radius_m`, or 0 |
| `impostor_center_y_m` | number | Same as `impostor.center_m[1]`, or 0 |
| `impostor_has_normal` | boolean | `impostor_normal.png` |
| `impostor_has_normal_os` | boolean | `impostor_normal_os.png` |
| `impostor_has_depth` | boolean | `impostor_depth.png` |
| `impostor_has_orm` | boolean | `impostor_orm.png` |
| `impostor_has_sss` | boolean | `impostor_sss.png` |
| `season_maps` | string[] | **2.1**. Keys of `impostor.maps`. Empty without an impostor |
| `impostor` | object | **2.1**. Missing without an impostor. Next table |

| `impostor.` (all **2.1**) | Type | Meaning |
|---|---|---|
| `projection` | string | `hemi_octahedral` |
| `grid_size` | integer | 8: the atlas has 8 × 8 tiles |
| `center_m` | number[3] | Centre of the captured sphere, plant space |
| `radius_m` | number | Its radius. A tile shows 2 × radius |
| `takes_over_below` | number | 0.06. Size as in section 4 |
| `recommended` | boolean | Same as `impostor_recommended` |
| `max_level` | integer | 4. Coarsest mip to sample. Beyond it tiles mix |
| `cutoff` | number | 0.5. Alpha below it is empty |
| `sun_range` | number | 2. Range of the sun map: `(texel - 0.5) * 2 * sun_range` |
| `depth_range_m` | number[2] | Metres for depth 0 and depth 1 |
| `row_0` | string | `top`: tile row 0 is at the top of the image |
| `views` | string | File with the directions of all tiles |
| `maps` | object | Season → maps |
| `maps.<season>.depth_shadow` | number | Share of the depth test in the shadow (section 10) |
| `maps.<season>.png` | object | Paths: `colour`, `normal`, `depth`, `orm`, `transmission`, `sun`. `transmission` is missing in winter: use 0 |

### Physics, seasons, wind

| Field | Type | Meaning |
|---|---|---|
| `collision` | object[] | Capsules: `a` number[3], `b` number[3], `radius` number. Metres, plant space |
| `collision_mesh` | string or null | **2.6**. For rocks, logs and ground: the detail level whose own surface is solid, `"LOD2"`. `collision` is empty then |
| `deciduous` | boolean | Loses its leaves in winter |
| `seasons` | string[] | Names of the USD variants. All four for a `living` plant, else only the one it was built in |
| `wind` | object | **2.2**. Missing if the plant stands still. Section 12 |
| `wind.rows` | number[] | The table of limbs, four numbers after four |
| `wind.gltf_vertex`, `wind.gltf_instance` | string[], string | `TEXCOORD_2` and `TEXCOORD_3`; `_WIND` |
| `wind.usd_vertex`, `wind.usd_instance`, `wind.usd_rows` | string[], string, string | `st2` and `st3`; `sylva:wind`; `sylva:wind:rows` |
| `wind_sway_recommended` | object | `amplitude_m`, `frequency_hz`, `gust_strength`: numbers |
| `wind_sway_basis` | string | **2.1**. `family_table`: the numbers in the recipe's `[wind]`, today one set per family, not computed for this plant |

## 6. USD

Root prim: the species id with a capital first letter, such as `/Amanita_mushroom`. `metersPerUnit = 1`, `upAxis = Y`.

| Variant set | Variants | Default |
|---|---|---|
| `profile` | `nanite`, `lod` | `nanite`; `lod` with `--target lod` |
| `season` | `spring`, `summer`, `autumn`, `winter` | season of the build |
| `lod` (inside profile `lod`) | `LOD0` to `LOD3`, `Impostor` if there is one | `LOD0` |

### Prims

| Prim | File | Content |
|---|---|---|
| `/Assembly/TrunkAndBoughs` | `geo_nanite.usdc` | Trunk mesh. Missing for plants without one |
| `/Assembly/TrunkAccent` | `geo_nanite.usdc` | **2.3**. What lies on the trunk or was sawn through it, in the accent material: snow, a cut face. Usually missing |
| `/Assembly/CanopyInstancer` | `geo_nanite.usdc` | `PointInstancer`: `protoIndices`, `positions`, `orientations`, `scales` |
| `…/Prototypes/<part>/{Wood,Foliage,Accent}` | `prototypes.usdc` | Meshes of one part. Empty ones are missing |
| `/Skeleton` | `skel.usdc` | Joints and rest poses |
| `/LODAssembly/LOD<n>/{Bark,Foliage,Accent}` | `lod_meshes.usdc` | Meshes of one level. Empty ones are missing |
| `/LODAssembly/Impostor` | `lod_meshes.usdc` | Three crossed quads for viewers without an impostor shader. Not the impostor of section 10 |
| `/Looks/{Bark,Foliage,Accent}` | `mtl.usda` | Materials |
| `/ImpostorLooks/{Impostor,LodCards}` | `mtl_impostor.usda` | Materials |

With `lod_foliage_mode = alpha_cards`, the `Foliage` mesh of a level uses `LodCards`.

### Mesh attributes

One value per vertex.

| Attribute | Type | Meaning |
|---|---|---|
| `points`, `normals` | float3 | |
| `primvars:st` | float2 | UV |
| `primvars:tangents` | float4 | Section 3 |
| `primvars:sylva:tint` | color3f | Factor for the colour texture. Can exceed 1 |
| `primvars:displayColor` | color3f | Final average colour. Do not multiply it with the texture |
| `primvars:sylva:sky` | float4 | Section 9. Missing if not measured |
| `primvars:st2`, `primvars:st3` | float2 | **2.2**. What the wind does with the vertex, **not UVs**. Section 12 |
| `primvars:sylva:windWeight` | float | 0 fixed, 1 loose. The old way, for engines without section 12 |
| `primvars:sylva:hostBoneIndex` | int | Bone the vertex follows |
| `primvars:skel:jointIndices`, `jointWeights` | int, float | Two per vertex. Trunk and levels only, not parts |

### Instancer attributes

One value per placed part.

| Attribute | Type | Meaning |
|---|---|---|
| `primvars:sylva:sky` | float4 | Section 9. Only on plants with more than 64 placed parts |
| `primvars:sylva:instanceTint` | color3f | Section 8. The part's own shade |
| `primvars:sylva:pivotPos`, `pivotAxis` | float3 | Where the part is attached, and its direction |
| `primvars:sylva:hostBoneIndex`, `parentBoneIndex` | int | Bone it sits on, and that bone's parent |
| `primvars:sylva:branchExtent` | float | Metres |
| `primvars:sylva:branchOrder` | int | |
| `primvars:sylva:wind` | float4 | **2.2**. What carries the part in the wind. Section 12 |
| `primvars:sylva:windPhase` | float | Radians, 0 to 2π. Goes with `windWeight` |
| `primvars:sylva:occlusionRank` | float | 0 inside the crown, 1 outside |

All but `sky` and `wind` need a skeleton. The instancer's `extent` is approximate and starts at y = 0. Use the manifest's bounds.

## 7. glTF

glTF 2.0 with a `.bin` file and PNG textures. There are no bones, seasons or impostor nodes.

### `<species_id>.gltf`: detail levels

- The scene has one node, `LOD0`. `MSFT_lod` names the nodes `LOD1` to `LOD3`.
- `extras.MSFT_screencoverage` on that node is `[0.5, 0.25, 0.12, 0.06]`: the size at which each level **ends**.
  It is a share of the picture's **height**, not of its area.

### `<species_id>_full.gltf`: full plant

- Node `Wood`: the trunk, if there is one.
- One node per part, with `EXT_mesh_gpu_instancing`. The extension is required: importers without it must refuse the file.

| Instance attribute | Type | Meaning |
|---|---|---|
| `TRANSLATION`, `ROTATION`, `SCALE` | VEC3, VEC4, VEC3 | Placement |
| `_WIND` | VEC4 | **2.2**. What carries the part in the wind. Section 12 |
| `_WIND_PHASE` | SCALAR | Radians. Goes with `_WIND_WEIGHT` |
| `_SKY` | VEC4 | Section 9. Only on plants with more than 64 placed parts |
| `_TINT` | VEC4 | Section 8. The part's own shade, linear. The fourth number is 1 |

### Both files

| Vertex attribute | Type | Meaning |
|---|---|---|
| `POSITION`, `NORMAL`, `TANGENT` | float | |
| `TEXCOORD_0` | VEC2 float | UV, v down |
| `COLOR_0` | VEC4, 16-bit normalised | Tint, linear. Matches the `*_base_color` textures. Alpha is 1 |
| `TEXCOORD_1` | VEC2 float | Stored light, **not a UV**. Section 9. (1, 1), open sky, if the plant moves but no light was measured; missing if neither |
| `TEXCOORD_2` | VEC2, 16-bit normalised | **2.2**. Limb and place on it, **not a UV**. Section 12. Missing if the plant stands still |
| `TEXCOORD_3` | VEC2, 16-bit normalised | **2.2**. Motion of twig and leaf, **not a UV**. Only in `LOD0` and the full plant |
| `_WIND_WEIGHT` | SCALAR float | 0 to 1. The old way, for engines without section 12 |

| Material | Alpha | Sides | Extra |
|---|---|---|---|
| `Bark` | opaque | one | |
| `Foliage` | opaque | two | `KHR_materials_diffuse_transmission` |
| `Accent` | opaque | two | `KHR_materials_diffuse_transmission` on plants with petals |
| `FoliageCards` | `MASK`, cutoff 0.5 | two | `KHR_materials_diffuse_transmission` |

`scenes[0].extras.sylva` holds `manifest` (file name), `collision` and, if there are such, `collision_mesh` and `impostor`. Both are copies of the
manifest fields.

## 8. Materials

### Textures

| PNG | Colour space | Channels |
|---|---|---|
| `*_albedo`, `*_base_color`, `impostor_atlas*` | sRGB | RGB colour. Alpha is opacity in `lod_card_*` and `impostor_atlas*` |
| `*_transmission` | sRGB, alpha linear | RGB colour of light passing through, A mask |
| `*_normal`, `impostor_normal_os` | linear | `2 * texel - 1` |
| `*_orm` | linear | R occlusion, G roughness, B metallic (always 0) |
| `*_sss` | linear | Transmission mask. 0 on wood |
| `bark_height` | linear | 0.5 is the surface. 0 to 1 spans 2 cm |
| `impostor_depth`, `impostor_sun` | linear | Section 10 |

### Colour

All products are linear.

| Source | Formula |
|---|---|
| USD | `colour = albedo * sylva:tint` |
| USD, importer keeps only `displayColor` | `colour = albedo * displayColor / tint_reference` for that material |
| glTF | `colour = base_color * COLOR_0`, as the glTF standard says |
| Impostor | `colour = atlas`. The tint is already in it |
| A placed part, any format | Multiply the colour by `instanceTint` or `_TINT` as well, on wood, leaves and accents. Levels and impostor have it in their pictures already, so without it the full plant differs from them |

- Do not mix the two sets: `*_base_color` is brighter than `*_albedo`, and `COLOR_0` is darker by the same factor.
- The MaterialX materials apply the tint. The `UsdPreviewSurface` materials do **not**.
- Some importers convert `displayColor` to sRGB. Convert it back before dividing.

### Light through leaves and petals

`Foliage`, `FoliageCards` and the impostor let light through. Add this to the reflected light:

```
through = colour * (0.8, 1.0, 0.4) * mask * light_on_the_other_side
```

- `mask`: `*_sss`, the alpha of `*_transmission`, or a KTX2 `transmission` channel.
- Light on the other side: sun times `max(dot(-n, to_sun), 0)`, plus sky light for `-n`.
- The factor is in the glTF materials as `extras.sylva_leaf_through`. The manifest does not have it.
- `Accent`: `through = colour * accent_through * light_on_the_other_side`. `accent_through` is a number in the manifest: 0.6 on plants with
  petals, 0 where the material is fruit, cones or caps. In glTF it is in `extras.sylva_leaf_through` of that material, and the mask is 1.
  Plain glTF importers get the mean colour of the petals from `accent_transmission.png`, since point colours do not tint this light.
- glTF importers with `KHR_materials_diffuse_transmission` need nothing else. Its factor 0.2 is included in the texture.

### Cut-out

- Keep a pixel if alpha ≥ 0.5 (8 bits: ≥ 128). Use the same test for colour, depth and shadow passes.
- Plain mipmaps make cut-outs thinner with distance. Scale each mip's alpha to keep the covered area. The KTX2 files have
  this built in.
- Coarse levels can use `lod_card` textures on closed, fully opaque skins. Then no pixel is cut, and an opaque material is
  faster. With `--ktx2`, `cutoff` is missing from the `lod_card` entries in that case.

### Normals of cards and impostor

Texels of `lod_card_normal` and `impostor_normal_os` average several leaves. A length below 1 means the leaves disagree.
A simple importer can normalise. To match Sylva, use this in place of `max(dot(n, to_sun), 0)`:

```
c    = min(length(n), 1)
x    = dot(n, to_sun) / length(n)
half = 0.25 * (1 + x)
sun  = c > 0.5 ? mix(half, max(x, 0), 2*c - 1) : mix(0.25, half, 2*c)
```

## 9. Stored light

**Not engine-tested.** Stored light is how much open sky a surface sees inside the plant.

### Formula

For a value `s` (xyz, w) and surface normal `n`:

```
open(s, n) = max(0, s.w + dot(s.xyz, n))
share      = clamp(open(vertex, n) * open(instance, n), 0, 1)
```

| Value | USD | glTF | Space of n |
|---|---|---|---|
| vertex | `sylva:sky` on the mesh | `TEXCOORD_1`, see below | the mesh's own |
| instance | `sylva:sky` on the instancer | `_SKY` | the plant's |

- Missing value: `open = 1`.
- For light through a leaf, use `-n`.
- Use the mesh normal, not the normal map.
- `TEXCOORD_1` is already evaluated: `x = open(vertex, n)`, `y = open(vertex, -n)`. Do not apply the formula to it again.
- Values can reach 4, because a part's vertices are relative to its instance. Clamp only the product.

### Use

- Multiply **sky and ambient light** by `share` and by occlusion. Never multiply sunlight or lamps.
- Impostor and opaque skins have it in the R channel of their ORM map. Nothing more to do. The winter impostor lacks it.

### Engines that ignore it

- The plant loads normally. The inside of the crown is too bright in the shade.
- Ray tracing or global illumination computes the same darkening. Do not apply it there, or it counts twice.
- Turn off any use of `TEXCOORD_1` as lightmap UV.

## 10. Impostor

**Not engine-tested.** Only Sylva's own preview draws it so far.

An atlas of 8 × 8 pictures of the plant, taken from the upper half of a sphere. The three pictures nearest to the camera
direction are blended. Depth moves each lookup to the right place.

Below, `c` = `center_m`, `r` = `radius_m`. Vectors are in plant space. If the plant is rotated, rotate camera and sun into
plant space first. If it is scaled, scale `c` and `r`.

### Maps

| Key in `maps.<season>.png` | Decode | Meaning |
|---|---|---|
| `colour` | sRGB, alpha linear | Unlit colour and opacity |
| `normal` | `2t - 1` | Normal in plant space. Length below 1: section 8 |
| `depth` | `(2t - 1) * r` | Metres from the plane through `c`, towards the tile's camera |
| `orm` | as it is | R occlusion with stored light, G roughness |
| `transmission` | as it is | Leaf mask |
| `sun` | `4t - 2`, all four channels | Sunlight that arrives, for any sun direction |

`impostor_normal.png` is in view space and serves only the crossed quads in USD.

The atlas is 512 to 4096 texels wide. Take the width from the image.

### Direction of a tile

`col` and `row` run from 0 to 7. Row 0 is at the top.

```
u = -1 + 2*col/7
v =  1 - 2*row/7
x = (u + v)/2
z = (u - v)/2
f = normalize(x, max(0, 1 - |x| - |z|), z)          // from the plant to the camera
right = f.y > 0.999 ? (1,0,0) : normalize(cross((0,1,0), f))
up    = cross(f, right)
```

`tile_view_dirs[row*8 + col]` in `impostor_meta.json` lists the same `f`.

### Tiles for a camera direction

```
d  = normalize(camera - c);  d.y = max(d.y, 0)
p  = d.xz / (|d.x| + |d.y| + |d.z|)
g  = clamp(( (p.x + p.z)/2 + 0.5,  0.5 - (p.x - p.z)/2 ), 0, 1) * 7     // col, row
b  = min(floor(g), 6)
e  = g - b
```

| Tile | Weight |
|---|---|
| `b` | `min(1 - e.x, 1 - e.y)` |
| `b + (1,0)` if `e.x > e.y`, else `b + (0,1)` | `abs(e.x - e.y)` |
| `b + (1,1)` | `min(e.x, e.y)` |

The weights add up to 1. From below, the tiles at the horizon are used.

### Quad

Two triangles through `c`, facing the camera. With `D = length(camera - c)`:

```
half size = r / sqrt(max(1 - (r/D)^2, 0.3))
```

Use (0,0,1) as up direction if the camera is straight above.

### Mip level

```
level = clamp(log2(max(metres_per_pixel * (atlas_width/8) / (2*r), 1)), 0, max_level)
```

Set the level by hand. Automatic derivatives break at tile borders.

### Lookup in one tile

`ro = camera - c`, `rd` = direction of the view ray, `f, right, up` = axes of the tile.

```
den = dot(rd, f);  den = den > 0 ? max(den, 0.15) : min(den, -0.15)
h = 0
repeat 3 times:
    p  = ro + rd * (h - dot(ro, f)) / den
    q  = (dot(p, right), dot(p, up)) / r * 0.5 + 0.5
    qc = clamp(q, 0.01, 0.99)
    uv = ((col + qc.x)/8, (row + 1 - qc.y)/8)            // v down
    after passes 1 and 2:  h = (2*depth(uv, max(level, 2)) - 1) * r
inside = q lies within 0..1 ? 1 : 0
```

`uv` is where the other maps are read. `p` is the surface point relative to `c`.

### Blend

```
k     = weight * alpha(uv) * inside          // for each tile
A     = sum of k
discard if A < 0.5
value = sum(k * decoded value) / A           // colour, normal, orm, transmission, sun, p
```

`c + p` is the point in plant space. Write its depth so the impostor meets the ground correctly.

### Light

```
sun_share = clamp(sun.w + dot(sun.xyz, to_sun), 0, 1)
sun_share = mix(sun_share, depth_test, depth_shadow)
```

- `to_sun` is a unit vector from the plant to the sun.
- Light the blended colour like other leaves (section 8). Sunlight times `sun_share`, sky light times `orm.r`.
- Treat it as a leaf if `transmission > 0.25`.
- Simple version: skip the depth test. Plants with a high `depth_shadow` then lose sharp shadows on themselves.

Depth test, for the three tiles nearest to `to_sun` (same choice as for the camera):

```
t    = 2*r*8/atlas_width * 2^level                         // size of a texel, metres
s    = p + n * 1.5*t * (dot(n, to_sun) >= 0 ? 1 : -1)      // n normalised
uv   = as above, from q = (dot(s, right), dot(s, up)) / r * 0.5 + 0.5
h    = (2*depth(uv, level) - 1) * r
dark = smoothstep(1, 4, (h - dot(s, f)) / t) * (alpha(uv) >= 0.45 ? 1 : 0)
depth_test = sum of weight * (1 - dark)
```

To **cast** a shadow: draw one quad of half size `r` facing the sun, with the tile at `round(g)` of the sun direction.
Discard alpha below 0.5.

### Worked example

Fly agaric: `c` = (−0.0022, 0.1014, −0.0073), `r` = 0.2145, atlas 1024.
Camera 2 m from `c` in direction (3, 1, 2)/√14 = (0.8018, 0.2673, 0.5345).

1. `p` = (3, 2)/6 = (0.5, 0.3333).
2. `g` = (0.8333/2 + 0.5, 0.5 − 0.1667/2) × 7 = (6.4167, 2.9167).
3. `b` = (6, 2), `e` = (0.4167, 0.9167). `e.x < e.y`, so the middle tile is `b + (0,1)`.
4. Tiles and weights:

| Tile (col, row) | Weight | `f` |
|---|---|---|
| (6, 2) | 0.0833 | (0.8729, 0.4364, 0.2182) |
| (6, 3) | 0.5000 | (0.7276, 0.4851, 0.4851) |
| (7, 3) | 0.4167 | (0.8000, 0.0000, 0.6000) |

5. View ray towards the point 0.08 m above `c`: `rd` = (−0.8098, −0.2295, −0.5399). In tile (6, 3), with bilinear
   filtering, mip 0 for colour and mip 2 for depth:

| Pass | `q` | `h` read, metres |
|---|---|---|
| 1 | (0.5000, 0.6885) | 0.0788 |
| 2 | (0.5000, 0.6367) | 0.0962 |
| 3 | (0.5000, 0.6253) | |

6. `uv` = ((6 + 0.5)/8, (3 + 1 − 0.6253)/8) = (0.8125, 0.4218). Alpha there is 0.957.
7. The other two tiles give alpha 0.937 and 0.933. `A` = 0.945, so the pixel is drawn.
8. Blended surface point: `c + p` = (0.048, 0.196, 0.026), on the cap.
9. Blended sun value: (0.441, 0.450, 0.201), w 0.593. For `to_sun` = (1, 2, 1)/√6 this is 0.593 + 0.630 = 1.22, clamped
   to 1: full sun. This plant's `depth_shadow` is 1, so the depth test alone decides in the complete version.

### `impostor_meta.json`

| Field | Meaning |
|---|---|
| `projection`, `grid_size`, `radius_m`, `center_m`, `sun_range`, `max_level` | As in the manifest. The last two are **2.1** |
| `alpha_cutoff` | Same as `cutoff` in the manifest |
| `atlas_width`, `atlas_height` | Texels |
| `height_m`, `bounds_min_y_m` | Height and lowest point of the plant |
| `center_y_m`, `half_extent_m` | `center_m[1]` and `radius_m` again |
| `cell_pad_fraction` | 0: tiles have no border |
| `depth_shadow`, `depth_shadow_winter` | As `maps.<season>.depth_shadow` |
| `crown` | `center`, `half`, `extinction`: box and density of the crown. All 0 without one. Not needed to draw |
| `tile_view_dirs` | 64 × [x, y, z] |
| `tile_angles_deg` | 64 × [azimuth = atan2(z, x), elevation] |
| `normal_space`, `albedo_lighting`, `octahedral_mapping` | Explanations as text |

## 11. KTX2 textures

**Not engine-tested.** Written with `--ktx2` to `textures/ktx2/`, listed in the manifest's `textures`.

- KTX2 files with Zstandard supercompression and all mips down to 1 × 1.
- Row 0 is the top (`KTXorientation = rd`). Alpha is not premultiplied.
- Neither the USD nor the glTF files refer to them.

| `textures[].` (all **2.1**) | Type | Meaning |
|---|---|---|
| `name` | string | |
| `ktx2` | string | Path |
| `png` | string[] | PNGs it replaces |
| `used_by` | string[] | `usd`, `gltf` |
| `width`, `height`, `levels` | integer | |
| `format` | string | `bc7_srgb`, `bc7_unorm`, `bc5_unorm` |
| `channels` | string[] | Meaning of R, G, B, A in order |
| `cutoff` | number | Only if the texture has empty texels |

| Name | Format | Channels |
|---|---|---|
| `{bark,leaf,accent,lod_card}_albedo`, `*_base_color`, `impostor_atlas*` | `bc7_srgb` | colour, opacity where needed |
| `{bark,leaf,accent}_normal` | `bc5_unorm` | x, y. `z = sqrt(1 - x² - y²)` |
| `lod_card_normal` | `bc7_unorm` | x, y, z |
| `{bark,accent}_surface` | `bc7_unorm` | occlusion, roughness |
| `{leaf,lod_card}_surface` | `bc7_unorm` | occlusion, roughness, **transmission** |
| `impostor_normal_depth*` | `bc7_unorm` | x, y, z, depth |
| `impostor_surface` | `bc7_unorm` | occlusion, roughness, **transmission** |
| `impostor_surface_winter` | `bc7_unorm` | occlusion, roughness |
| `impostor_sun*` | `bc7_unorm` | x, y, z, w of the sun map |

The third channel of a `surface` texture is never metallic. Metallic is 0 everywhere.
There is no KTX2 file for `bark_height`, `impostor_normal` and `*_transmission`.

## 12. Collision, wind, seasons

### Collision

`collision` lists capsules for solid wood of at least 4 cm radius. Roots, vine stems, leaf stalks and
whips are left out. The wood's surface lies within about a quarter of its radius of the capsule. An empty list means one walks through the plant,
unless `collision_mesh` is set: rocks, logs and ground (solvers `prop` and `deadwood`) have no limbs to follow, so the surface of the detail
level it names is solid. Use that mesh as a static, not convex, collider. Litter lower than 25 cm has neither.
In Unreal and Unity the importers turn both into collision. That of `collision_mesh` has **not been tested in an engine**.

### Wind

**Tested in Unreal 5.7.4 and Unity 6000.7.1.** Each vertex names the limb that carries it and its place on that limb. A formula of time moves the limb, then the limb that this one
grows on, then the trunk. `crates/sylva-render/src/wind.wgsl` is the formula; `sylva-core/src/wind.rs` is the same in Rust.

**The table** is `wind.rows` in the manifest, `extras.sylva.wind` of the glTF scene, and `sylva:wind:rows` on `/Assembly` and `/LODAssembly`. Groups of four numbers:

| Group | First three | Fourth |
|---|---|---|
| 0 | height in m, longest leaf stroke in m, largest turn of a twig in radians | number of limbs |
| 1, 2 | all eight numbers: where on the trunk the foliage hangs, 0 to 1, at eight heights from the ground up | |
| 3 + 4i | foot of limb i, metres | turn of the tip for each unit of force |
| 4 + 4i | q1 | frequency, Hz |
| 5 + 4i | q2 | limb that carries this one; −1: this is a trunk; −2: a stem without a trunk |
| 6 + 4i | q3 | place on that limb, 0 to 1 |

A limb's centre line at g, from 0 at its foot to 1 at its tip, is foot + 2 q1 g + 3 q2 g² + 4 q3 g³.

**Per vertex**, each number from 0 to 1. `TEXCOORD_2` and `st2`: limb / 65535, then g. `TEXCOORD_3` and `st3`: share of the twig's turn, then 16 bits (65535 × the number):
the upper 6 say which way the leaf flutters, the lower 10 how far, as a share of the longest stroke. Importers may flip the second number of a UV set; roots have g = 0.
A mesh without these sets has 0 for all of them. **Keep them in 32-bit floats.** Half floats still hold limb numbers up to 2047, but shift g by up to 1 in 4096 and destroy the 16 bits of the leaf.

**Per placed part**, `_WIND` and `sylva:wind`: limb, g, twig share at the part's foot, and what the part's farthest point adds. For a placed vertex:
limb = the part's; g = the part's + its own; twig share = foot + gain × its own; its leaf stroke grows with the part's scale and its flutter direction turns with the part.

Motion fades with the plant's height on the screen, as a share of the screen's: twigs from 0.75 to 0.5, single limbs once they are about 2% to 1% of the screen long, all limbs from 0.12 to
0.06. Below that only the trunk moves, as the impostor should: `sylva_move_far`. Engines that change levels at other sizes have to change these numbers too.

**In Unreal**, `sylva_import.py` builds this motion into the materials (`MF_Sylva_Wind`, World Position Offset); speed, direction and clock are in the parameter
collection `MPC_Sylva_Wind`. Nanite keeps only 15 significant bits of a UV, too few for the leaf's 16, and mixes the UVs of neighbours when it simplifies. So the
importer takes the numbers apart into three UV sets and switches that mixing off (`Lerp UVs`). Unreal 5.7 moves Nanite's voxels only with bones, not with a material, so plants that move keep
triangles with Preserve Area. From afar Nanite draws a small part with a single cluster of at most 128 triangles,
which is too few for the hundreds of leaves or needles on some twigs. So conifers, plants over 100 m and plants whose twigs carry more than 400 loose pieces (weeping willow, olive, Japanese maple) get each part twice
where the project has Nanite Foliage switched on, triangles near by and voxels beyond. Their motion fades out between 0.6 and 1 times the plant's height away from its middle, before any part changes. The impostor stands still there.

**In Unity**, `SylvaWind.hlsl` in our package does it in every pass, shadows and impostor too; `SylvaWind.cs` sets speed, direction and clock. Gusts travel at 8 m/s whatever the speed is, so that a
change of speed does not make them race through plants far from the world's origin. `LOD Bias` moves the sizes at which motion fades along with those at which levels change.

`windWeight`, `windPhase`, `wind_sway_recommended` and the bones are older and do not describe the same motion. A vertex moved by its weight alone leaves the part it hangs on.

### Seasons

**Not engine-tested.**

| Form | What changes with the season |
|---|---|
| USD, variant `season` | Tint of leaves and cards. In winter, deciduous plants hide leaves, cards and accents |
| Impostor, `maps` | `spring` and `autumn`: another colour map. `winter`: all maps. Only deciduous plants have them |
| glTF | Nothing. It shows the season of the build |

- A season missing from `impostor.maps` uses `summer`.
- The key `summer` holds the season the plant was **built** in. Build in summer if you need all seasons.
- Colours of USD leaves and impostor are changed by different rules and can differ at the switch.

## 13. What has been tested

| What | State |
|---|---|
| Full plant, glTF, Blender 5.1.1 | Confirmed on six species: outline, coverage, brightness |
| Detail levels, glTF, Blender 5.1.1 | Load. Outline and coverage within 7%. Brightness of oak, spruce, fern and saguaro 0.83 to 1.28, from three sides |
| Full plant, USD, Unreal 5.7.4 | All 60 main plants drawn and compared by eye. `check.py` passes for oak, spruce, bald cypress, saguaro, sword fern, meadow grass and fly agaric |
| glTF files, Khronos validator | No errors. It does not check the three extensions |
| Detail levels and full plant, glTF, Unity 6000.7.1 with URP | 24 species. Detail level 0 matches by eye. LOD1 to LOD3 and the impostor, drawn at the sizes where they take over, keep shape and colour but are up to 1.5 times too bright in the sun, and thin in some species. The full spruce is 1.27 times too bright |
| Bevy, MAGE with 2.1 | **Not engine-tested** |
| Detail levels in Unreal | **Not engine-tested** |
| Impostor of section 10 | Unreal 5.7.4: oak and spruce, looked at from far and near; it stands still. Elsewhere **not engine-tested** |
| Stored light through `sylva:sky` and `_SKY` | **Not engine-tested** |
| KTX2 | **Not engine-tested** |
| Collision, wind | Unreal 5.7.4: capsules arrive (not tried with a player); oak, spruce, fern and grass sway, the spruce only near by. Unity 6000.7.1: oak, spruce, birch, willow, coconut palm, sword fern and grass sway, their outline within 0.1% of Sylva's in the same wind; the saguaro stands still, as it should. Elsewhere **not engine-tested** |
| Bones, seasons | **Not engine-tested** |
| Light through petals | **Not engine-tested**. The Unreal importer reads `accent_through` and gives petals a material of their own (26 December 2026), written without Unreal at hand and never run there.|
| `--target ue5.7`: assembly and skinning | **Not engine-tested** |

## 14. What the version number promises

| Change | Version |
|---|---|
| A field, file or attribute is added | 2.2 → 2.3 |
| Something is removed or renamed, or changes type, unit or meaning | 2.x → 3.0 |

Readers must:

- accept every `2.x` and refuse other first numbers;
- ignore fields, files and attributes they do not know;
- treat every field marked 2.1 to 2.6 as optional, since older folders lack it.

A reader written for 2.0 works with 2.1 to 2.6. Versions below 2.0 have other texture and tint rules: build those plants again.

The version covers the whole folder. Version numbers inside the USD and glTF files are not part of this promise.

## 15. Packs

`sylva pack <pack.toml or built-in name> --out <dir>` writes one folder per plant, each as sections 1 to 14 say, and `<dir>/pack.json`. [The guide](guide.md#packs-many-plants-from-one-file) describes the pack file.
**Not engine-tested**: no importer reads `pack.json` yet.

Folders are named `<species_id>_seed<seed>_age<hundredths>_<season>`, with `_<state>` at the end if the plant is not living. Take the names from `pack.json` all the same; `<dir>` can also hold plants that are no longer in the pack.

| Field of `pack.json` | Type | Meaning |
|---|---|---|
| `schema_version` | string | `"1.0"`. Its own count, with the rules of section 14. The plants' manifests have theirs |
| `title` | string | For people |
| `complete` | boolean | Every plant of the pack is there. False during a run, after a stopped one and after a failure |
| `plants` | object[] | One for each `[[plants]]` of the pack file. Next table |
| `failed` | object[] | Plants that could not be built: `folder` and `why`, strings. An older version of such a plant can still be on disk |

| `plants[].` | Type | Meaning |
|---|---|---|
| `species_id`, `display_name`, `family` | string | As in the manifest. A species can occur twice, such as in two seasons |
| `layer` | string or null | `canopy`, `shrub` or `ground` |
| `density_per_ha` | number or null | Plants on 10,000 m², **all variants together**. In the built-in packs an estimate |
| `spacing_m` | number[2] or null | Least and most distance between neighbours of this species, stem to stem, metres |
| `habitat` | string or null | Where it grows, in words |
| `variants` | object[] | The plants to choose from. Next table |

| `plants[].variants[].` | Type | Meaning |
|---|---|---|
| `folder` | string | Below `<dir>`. Its `manifest.json` has everything else |
| `seed`, `age`, `season`, `state`, `patch_size_m` | integer, number, string, string, number or null | As in the manifest |
| `height_m`, `crown_radius_m`, `bounds_min`, `bounds_max` | | As in the manifest |
| `bytes` | integer | All files together |
| `made_from` | string | SHA-256 of what decides the files: recipe text, seed, age, season, flags and the `sylva` program itself. Two equal values mean equal plants |
| `files[]` | object[] | `path` below `folder` with `/`, `bytes`, `sha256`. All files of the plant |

`sylva pack` reads its own `pack.json` to find what is still right. Without the file it builds everything again.
