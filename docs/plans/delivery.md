# Plan: delivery

What is left of step 5 of `docs/GOAL.md`, section 6: compressed textures, a versioned manifest, the impostor in the glTF files, and the Khronos validator in `sylva verify`.
It serves requirements I1, I2 and I5 in `quality/requirements.toml` and gates 1, 3, 13 and 18.

Written on 23 December 2026 from reading code and documentation. **No Rust was built or run for it.** These were measured, each with a small script outside the
repository: texture sizes, errors of cut-outs and normals (sections 3 to 5), and what the validator says about KTX2 (section 7). Someone else's uncommitted work was in the tree,
mostly the measured sky light (`sylva-mesh/src/sky.rs`). Search for the quoted names if a line has moved.

## 1. Decisions

1. **BC7, BC5 and BC4 in KTX2 with Zstandard, beside the PNGs.** Not UASTC, ETC1S or ASTC for now. The PNGs stay the default and do not change.
2. **Encoder: `ctt-bc7f` for BC7** (portable C++, no prebuilt binaries), plus a small BC4/BC5 encoder and a KTX2 writer of our own in Rust. All of it goes in a new crate,
   `sylva-ktx`, which only the command-line tool uses, so the core stays free of C++.
3. **We hand over every mip level.** No encoder makes mips. Blocks in which compression moves a texel across the cutoff are encoded again by our own code, in a way that cannot
   move it. The check is therefore exact: **zero texels on the wrong side, at every level.**
4. **glTF files keep pointing at PNG.** The KTX2 files are listed in the manifest and in `extras`. Naming them in the glTF would make the validator warn, and Bevy, Blender and
   Unreal could not read them anyway.
5. **The manifest becomes 2.1, not 3.0.** Everything is added; nothing is renamed or removed. MAGE and `engines/unreal` keep working unchanged.
6. **The validator becomes the first part of gate 13.** That gate stays short of PASS until the engine parts exist too.

## 2. Who reads what

| Reader | KTX2 with BC7 / BC5 | KTX2 with UASTC or ETC1S | `KHR_texture_basisu` in glTF | Evidence |
|---|---|---|---|---|
| MAGE | No KTX2 reader yet. It uploads BC1, BC3 and BC5, which it makes from our PNGs itself | No | No | `mage-render-world/src/textures.rs` |
| wgpu 30 | BC, ASTC and ETC2 are separate device features | It knows no such format; needs a transcoder | n/a | `wgpu-types` 30.0.2 source |
| Bevy 0.19.1 and 0.20.1 | **Yes**, with `ktx2` and `zstd_rust`, both part of its `3d` feature. Rebuilds the blue of BC5 normals | UASTC only with `basis-universal`, which is off by default and needs C++. ETC1S in KTX2 fails: its scheme (BasisLZ) is refused | **No.** Issue 19104 is open | `bevy_image`, `bevy_pbr` and `bevy_gltf` source |
| Blender 5.1 | No | No | **No**. Not in the importer's list; a file that *requires* it is refused | add-on source in the installed app |
| Unreal 5.7 | No mention of KTX2 found | same | **No** mention in Interchange. It has a DDS importer | headers of the installed editor; the `.cpp` files are not there to read |
| Unity 6 | Unconfirmed; the manual does not say | Yes, with `com.unity.cloud.ktx` (ETC1S, UASTC, Zstandard) | Yes, glTFast plus that package | Unity manuals 3.6 and 6.9 |
| three.js | Yes, if the graphics card has BC7 | Yes | Yes, once a `KTX2Loader` is set | `KTX2Loader.js`, `GLTFLoader.js` |

What follows from it:

- **UASTC's one advantage is the glTF extension**, which allows only ETC1S and UASTC. None of the engines on this machine reads it. For MAGE and Bevy, UASTC would add a C++
  transcoder at load time and a second loss of quality.
- **ASTC** is for phones, and nobody has asked for phones. ctt can write it too, so it can be added later without a new container or check.
- **UASTC comes back** when a web viewer or Unity becomes a target: one more value of `--ktx2`, with the same mips and checks.
- **Unreal compresses textures itself.** What it needs is our mips. `Texture.h` in 5.7 has `bDoScaleMipsForAlphaCoverage` and `AlphaCoverageThresholds`. Step 6 of GOAL should set
  them to `true` and `(0, 0, 0, 0.5)`. That is not our method, only the nearest built-in one. `TMGS_LeaveExistingMips` with an uncompressed DDS may carry our exact mips; untested.

## 3. Encoder

### 3.1 Choices compared

| Crate | Writes | License | Build | Upkeep | Same output every time? |
|---|---|---|---|---|---|
| **`ctt-bc7f` 0.7.0** (BC7F from Basis Universal) | BC7 | MIT, Apache-2.0 or Zlib; the C++ part Apache-2.0 | C++17 compiler | ctt began in March 2026; a release every month or two. Bevy 0.20 uses ctt 0.5 as an option | Best case of the C++ ones: each block by itself, no threads inside, no processor-specific code found. ctt tests that 1 and 2 workers agree |
| `ctt` 0.7.0, whole | BC1 to BC7, ETC, ASTC, KTX2, DDS. Takes ready-made mips | the same | C++, plus prebuilt ISPC libraries for bc7e and Intel | the same; 0.7.0 is three days old | Its `bc7e` picks code by processor and is built with fast maths, so another machine may write other bytes |
| `basis-universal` 0.3.1 | UASTC, ETC1S; takes ready-made mips. Returns `.basis`, not KTX2 | MIT or Apache-2.0 | C++11 | Last release November 2023, with encoder 1.16 of 2022; upstream is at 2.5 | Plain UASTC should be. **UASTC with RDO splits work by thread count, and ETC1S builds its codebook with a number of threads taken from the machine** |
| `intel_tex_2` 0.5.0 | BC1, BC3 to BC7, ETC1 | MIT/Apache-2.0 | Prebuilt ISPC libraries, 32 MB | July 2025 | As bc7e |
| `intel_tex` 0.1.4 | older version of the same | MIT/Apache-2.0 | same | 2019, abandoned | – |
| `block_compression` 0.11.0 | BC1 to BC7, on the graphics card | MIT | none, uses wgpu | October 2026, active | **Cannot be relied on.** The card and its driver do the sums, and it needs a card at all |
| `texpresso` 2.0.2 | BC1 to BC5 | MIT | pure Rust | May 2025; MAGE uses it | Yes |
| `ktx2` 0.5.0 | Reads KTX2; builds headers and format descriptions | Apache-2.0 | pure Rust | April 2026; Bevy uses it | Yes |
| `ktx2-rw` 0.2.4 | Wraps Khronos' library | MIT or Apache-2.0 | C++ | 5,600 downloads | not looked into |

**Speed.** No comparable figures were found for BC7F. Binomial says its bc7e is 2 to 3 times as fast as Intel's encoder at equal quality; that is the maker's own claim. Step 6
measures it here, on an idle machine. For scale, a 4K oak has very roughly 180 million texels to encode, mips included, for one season.

**Why BC7F.** It compiles from source, shows no processor-specific paths, and does one job. We need only that crate, not all of ctt with its image-resizing and DDS dependencies.

**The price.** The README promises a core and a command-line tool without C++ (its point 6 and the table's first row). With BC7F the tool would need a C++ compiler; so would `zstd`, which wraps a C library. So:

- `sylva-ktx` is reached through a cargo feature of `sylva-cli`, `ktx`, on by default. `sylva-core`, `-usd`, `-gltf`, `-py` and the studio never depend on it.
- The README sentence changes in the same commit (gate 18).
- **Way out:** the rough encoder written for this plan uses only BC7 modes 5 and 6. It reached 39 to 55 dB on colour and roughness maps. If BC7F fails gate 3, or beats a Rust version of that
  encoder by less than 1 dB on the exemplars' maps, take the Rust version and drop C++ for textures.

Pin exact versions of `ctt-bc7f`, `ktx2` and `zstd`. A new version may change bytes, which gate 3 cannot see, because it compares runs of one build.

### 3.2 Format per texture

BC7 and BC5 both take 1 byte a texel, BC4 half a byte. The packing is what the preview uploads (`pipeline.rs`, `upload_material_bg`) and what MAGE's `leaf_surface()` and `joined()` build.

| KTX2 file | Made from | Format | Why |
|---|---|---|---|
| `bark_albedo`, `leaf_albedo`, `accent_albedo` | the same | BC7 sRGB | No cut-out |
| `lod_card_albedo` | the same, with alpha | BC7 sRGB, repaired | Can store alpha apart from colour. BC1 has too few colours at an edge; BC3 is the same size and worse |
| `bark_normal`, `leaf_normal`, `accent_normal` | red and green | **BC5** | Measured: half the angle error of BC7, below |
| `lod_card_normal` | all three channels | **BC7** linear | Its length says how far the leaves under a texel agree, and the shader uses that. BC5 loses it |
| `bark_surface`, `accent_surface` | `_orm` | BC7 linear | Occlusion, roughness, 0 |
| `leaf_surface`, `lod_card_surface` | `_orm` red and green, `_sss` in blue | BC7 linear | Leaves are never metal, so transmission takes that channel: one texture less |
| `impostor_atlas` (and seasons) | the same, with alpha | BC7 sRGB, repaired | As for cards |
| `impostor_normal_depth` (and winter) | `_normal_os`, `_depth` in alpha | BC7 linear | Object space: green alone cannot give blue. BC5 was wrong by 25 degrees on average |
| `impostor_surface` (and winter) | `_orm` red and green, `_sss` in blue | BC7 linear | As for leaves |
| `impostor_sun` (and winter) | the same, 4 channels | BC7 linear, equal weight for all channels | Decoded values span -2 to 2, so an error counts four times. The map most likely to show compression |
| `bark_height` | the same | BC4 | One channel; only if somebody asks |

Error of normals on the round-37 oak, in degrees. The BC7 numbers come from the rough encoder and a real one will do better, but BC5's lead is large:

| Map, level 0 | BC7: mean, worst 1% | BC5: mean, worst 1% |
|---|---|---|
| `bark_normal` | 5.5, 21 | 2.4, 7.8 |
| `leaf_normal` | 0.3, 2.7 | 0.2, 2.1 |
| `lod_card_normal` | 1.2, 16 | 0.5, 5.3 |
| `impostor_normal_os` | 2.5, 14 | 24.7, 144 |

**Open:** cards lean to BC5 on angle and to BC7 on length. Those maps are old and nearly all their normals have length 1. Decide in step 6 on current maps, by rendering.

**With `--gltf`,** the brightened `*_base_color` replaces `*_albedo` in the KTX2 set for the surfaces that have one, because glTF's point colours are divided by the same gain.
The manifest's `used_by` says which set belongs to which.

### 3.3 Container

- KTX2, `vkFormat` set, orientation `rd` (first row at the top, as in the PNGs), full mip chain, Zstandard per level at a fixed level and in one thread. The writer's name in the file
  is `Sylva`, without version, time or path.
- Zstandard, not zlib: three.js reads only the first, and Bevy's `3d` feature has it.
- Every side is a power of two from 128 up, so blocks fit. The writer refuses anything else: Bevy's own source warns that wgpu panics on sizes that are not whole blocks.
- Files go in `textures/ktx2/`. Importers that list `textures/*.png`, such as `engines/unreal`, notice nothing.
- `sylva build <species> --ktx2`. Off by default until the checks of step 8 pass.

## 4. Cut-outs

### 4.1 How coverage is kept

`ImageBuf::generate_mip_chain_cutout` keeps the share of texels that pass, region by region. From level 1 down every alpha is 0 or 255. Level 0 keeps the soft alpha of the bake.

1. **One function makes the levels.** Today `raster.rs`, `pipeline.rs` and, soon, the exporter each choose between the three kinds of mips. Move that choice to `sylva-core`:
   `ImageBuf::levels(MapKind) -> Vec<ImageBuf>`, with the kinds `Colour`, `Cutout` and `Data`. All three then use the very same bytes.
2. **Encode, decode, compare.** After each block, compare every texel's side of the cutoff: pass is alpha 128 or more, since the cutoff is 0.5.
3. **Repair.** Encode a block with a wrong texel again in BC7 mode 5. It stores alpha apart from colour, with two exact 8-bit end values. Take the block's lowest and highest alpha as
   ends, and give each texel the nearest of the four steps *on its own side*. A mixed block has one end on each side, so every texel has such a step and none can be wrong.

Measured on four round-37 maps at 1024 px, with the rough encoder:

| Map | Wrong at level 0 | Wrong at levels 1 to 6 | Blocks to repair | Wrong after repair |
|---|---|---|---|---|
| Oak cards | 434 (0.15% of kept texels) | 0 | 278 of 65,536 | 0 |
| Oak impostor | 582 (0.15%) | 0 | 411 | 0 |
| Spruce cards | 439 (0.20%) | 0 | 324 | 0 |
| Spruce impostor | 94 (0.04%) | 0 | 77 | 0 |

The repair was computed on the decoded values, not yet written as real blocks. Its cost: in repaired blocks alpha moves by 8 to 11 of 255 on average, 57 at most. That shifts a filtered edge by a fraction of a texel, close up only. Step 8 reports it.

### 4.2 The check

`crates/sylva-verify/src/delivery.rs` reads the **files**, not the exporter's memory. It decodes with `bcdec_rs` 0.2.1 (MIT, pure Rust), which shares no code with the encoder.

| Check | Limit | Where the limit comes from |
|---|---|---|
| Texels on the wrong side of the cutoff, every level, against `levels(Cutout)` of the PNG | 0 | Possible by construction, 4.1 |
| Level count, sizes, format, sRGB flag, orientation | exact | The contract |
| PNG and KTX2 show the same picture (mean error under that of the same map turned upside down, or with two channels swapped) | must hold | Catches mix-ups, not quality |
| Coverage after filtering, sampled at quarter texels, by 16 x 16 regions and by impostor tile | reported | No source yet |
| Error per map: dB for colour, degrees for normals, sun value for `impostor_sun` | reported | No source yet |

Then the question that matters: **do the compressed textures look the same?** `lodcheck` gets `--textures files`, which draws with the decoded KTX2 levels. Run gate 6 both ways on the
six exemplars and log both. The limits are gate 6's own.

### 4.3 Planted faults

They join `selftest.rs` (gate 1), on at least three species, each with a twin that has to be let through.

| Fault | Must be caught | Must pass |
|---|---|---|
| The encoder made its own mips | Box-filtered alpha from level 1 down | Our levels |
| Coverage right in total, wrong in place | Alpha scaled per level (the usual method, also ctt's `--mipmap-alpha-cutoff`) | Our levels |
| One texel | One alpha moved from 128 to 127 | One moved from 129 to 128 |
| Wrong cutoff | Levels made for 0.45 | Levels made for 0.5 |
| Levels | Last level missing; two levels swapped | Full chain |
| Colour space | Albedo marked linear | Marked sRGB |
| Picture | Rows upside down; red and green of a normal swapped; transmission missing from blue | As exported |
| Stale file | KTX2 left from another seed | Same seed |

## 5. Sizes to expect

Computed on the round-37 oak (`english_oak_std`, bark and leaf 512 px, cards and impostor 1024 px) by really packing the blocks and running `zstd -19`. KTX2 sizes include all mips; PNGs have
none. These maps predate the current look, and no export of today's code was at hand.

| KTX2 file | On the card, KiB | On disk, KiB | PNGs it replaces, KiB |
|---|---|---|---|
| `bark_albedo` | 341 | 279 | 719 |
| `bark_normal` (BC5) | 341 | 336 | 769 |
| `bark_surface` | 341 | 264 | 511 |
| `leaf_albedo` | 341 | 214 | 267 |
| `leaf_normal` (BC5) | 341 | 242 | 265 |
| `leaf_surface` | 341 | 202 | 227 + 81 |
| `lod_card_albedo` | 1,365 | 452 | 760 |
| `lod_card_normal` | 1,365 | 592 | 889 |
| `lod_card_surface` | 1,365 | about 403 (no transmission in this old export) | 572 |
| `impostor_atlas` | 1,365 | 760 | 1,634 |
| `impostor_normal_depth` | 1,365 | 991 | 1,720 + 390 |
| `impostor_surface` | 1,365 | 772 | 1,003 + 542 |
| **Sum** | **10,236** | **5,507** | **10,349** |
| `impostor_sun` | 1,365 | not measured; at most 1,365 | not in this export |

- **On disk:** about 53% of the PNGs. A plant shipped with both sets grows by that share.
- **On the graphics card:** 11.3 MiB with the sun map, against 45 MiB for the same maps uncompressed.
- **One-channel maps do not shrink:** `impostor_depth` is 390 KiB as PNG and 450 as BC4. Packing them into spare channels is what saves space.
- **4K is dominated by two things.** Each 4096 px map takes 21.3 MiB on the card. Bark has three. The impostor atlas is also 4096 px at that setting (`impostor.rs`, `let size`) and has four per season:
  85 MiB for something drawn at 6% of the screen's height. On disk a 4K oak in one summer should come to roughly 100 MiB. That figure scales the 512 and 1024 px results up; larger maps
  usually compress better. *Suggestion, not part of this plan:* cap the atlas at 2048 px and see whether gate 6 notices.
- **UASTC** takes the same 1 byte a texel before Zstandard. **ETC1S** is given as 0.3 to 3 bits a texel, so far smaller, but Khronos advises it for simple colour, not for normals or packed maps.

## 6. The manifest

### 6.1 Every field today (2.0, 50 fields)

`build_manifest_json` in `sylva-usd/src/lib.rs`. **M** marks the fields MAGE reads, **U** Unreal, **B** Blender.

| Fields | Source | Verdict |
|---|---|---|
| `schema_version` **U** | fixed text | Raised to 2.0 in b5bbcb6. `GOAL.md` section 2 still says 1.0. Unreal accepts anything starting with `2.`; MAGE does not look |
| `species_id` **U**, `display_name` **M**, `family` **M**, `solver`, `seed` **U**, `season`, `age`, `target`, `deciduous`, `root_usda` **U** | recipe, arguments | Right |
| `height_m` **B**, `crown_radius_m`, `bounds_min`, `bounds_max` | `drawn_bounds()` | Right; exact since 43be67d |
| `unique_triangles`, `effective_triangles`, `prototype_count`, `instance_count` | counted | Right |
| `bone_count` | counted, but 0 for three species *by name* | Same result, other reason: `docs/plans/parts.md` removes the names |
| `cost_nanite` | counted | **`masked_triangles` is the constant 0** (`cost.rs`) |
| `nanite_alpha_masked_triangles` | – | **Constant 0** |
| `cost_traditional` | counted | **The impostor row is fixed**: 2 triangles, 2 of them masked, also when no impostor is exported. `texture_mb` leaves out bark and leaves |
| `lod_triangles` | counted | Its `Impostor` is 6, the three crossed cards of the USD file. It contradicts the 2 above: two different things under one name |
| `lod_max_screen_height_fraction` **M** | `LOD_SCREEN_SIZES` | The same five numbers for every species. Fair, since gate 6 measures at exactly these |
| `lod_foliage_mode` **M**, `lod_alpha_threshold` **M**, `has_accent` **M** | from the asset | Right |
| `seasons` | fixed text | **All four, also for plants that look the same all year** and have one atlas |
| `texture_res_bark`, `texture_res_leaf` | measured | Right, but nothing gives the size of cards or impostor |
| `uv_convention`, `normal_convention`, `orm_channels`, `display_color_mode` | fixed text | True today, unchecked. `orm_channels` is not true of the packed files of section 3.2 |
| `tint_primvar` **M**, `tint_reference` **U** | from the asset | Right |
| `collision` | measured | Right |
| `has_impostor`, `impostor_recommended` **M**, `impostor_projection`, `impostor_grid_size`, `impostor_radius_m`, `impostor_center_y_m` | from the bake | Right, but the centre lacks x and z (`impostor_meta.json` has them) |
| `impostor_has_normal`, `_normal_os`, `_depth`, `_orm`, `_sss` | from the bake | **Nothing says whether the sun map or the seasonal and winter maps exist** |
| `wind_sway_recommended` **M** | a table by family name | **Not measured**, and the same for a 2 m and a 25 m tree. Belongs to gate 15; until then it says so |

`impostor_meta.json`, 20 fields. MAGE reads `projection`, `grid_size`, `radius_m`, `center_m`, `crown.center`, `crown.half` and `normal_space`.

- `cell_pad_fraction` is always 0, `alpha_cutoff` always 0.5, and `half_extent_m` always equals `radius_m`.
- `albedo_lighting`, `octahedral_mapping` and `normal_space` are instructions in prose.
- The sun map's range is **only in the prose** of `normal_space`. MAGE looks for the text `4x-2` in it.
- `crown` is all zero for plants without a canopy, so MAGE draws ferns, moss and lavender without any inner shade.

### 6.2 Proposed: 2.1

All 2.0 fields stay. Corrected ones keep their name and type.

```jsonc
{
  "schema_version": "2.1",
  // ... every field of 2.0 ...
  "nanite_alpha_masked_triangles": 0,      // now counted: triangles of the Nanite path whose material has a cut-out
  "wind_sway_basis": "family_table",       // "measured" once gate 15 has a check
  "season_maps": ["summer"],               // seasons with an atlas of their own; `seasons` stays as it is
  "sky": {                                 // absent when it was not measured
    "usd_primvar": "sylva:sky",
    "gltf_vertex": "TEXCOORD_1",
    "gltf_instance": "_SKY",
    "formula": "max(0, w + dot(xyz, n))"
  },
  "textures": [
    {
      "name": "lod_card_surface",
      "png": ["textures/lod_card_orm.png", "textures/lod_card_sss.png"],
      "ktx2": "textures/ktx2/lod_card_surface.ktx2",   // absent without --ktx2
      "used_by": ["usd", "gltf"],
      "width": 1024, "height": 1024, "levels": 11,
      "format": "bc7_unorm",
      "channels": ["occlusion", "roughness", "transmission"]
    },
    {
      "name": "lod_card_albedo",
      "png": ["textures/lod_card_albedo.png"],
      "ktx2": "textures/ktx2/lod_card_albedo.ktx2",
      "used_by": ["usd"],
      "width": 1024, "height": 1024, "levels": 11,
      "format": "bc7_srgb",
      "channels": ["red", "green", "blue", "opacity"],
      "cutoff": 0.5                        // only on cut-outs; the levels keep coverage at this value
    }
  ],
  "impostor": { }                          // absent without one; section 7.1
}
```

`impostor_meta.json` gains `"sun_range": 2.0` and `"max_level": 4`. **The words `4x-2` must stay in `normal_space`.** The MAGE of today would otherwise fall back to a range of 1, without an error,
and light every impostor wrongly.

**Rules for the number.** Adding a field raises the second digit. Removing, renaming, or changing a type, unit or meaning raises the first. Readers accept their first digit and ignore what
they do not know. `docs/05-delivery-contract.md` lists every field, its unit, the version it came with and the check behind it. A test compares that list with a real export, so a field
cannot be added without a line there.

**Counting masked triangles.** Give every exported material a flag, `cutout`, set where its opacity threshold is written. Both constants become sums over the parts on the Nanite path whose material has
the flag. The check does not trust the flag: it reads `layers/geo_nanite.usdc` and the material layers, follows the bindings, and counts triangles under a material with an `opacityThreshold` above 0.

### 6.3 How old readers are tested

1. **What each reader needs, as data.** `crates/sylva-usd/tests/readers/mage-2026-12.toml`, `unreal-2.0.toml` and `blender-2.0.toml` list each field with its type, the values it may take, and each
   file, prim and attribute. For MAGE, read from `sylva_import.rs` (sha256 `a0387ff7…bcced`), that is:
   - the nine manifest fields marked **M** (of the wind table, only `amplitude_m`) and the seven of `impostor_meta.json`;
   - in `layers/lod_meshes.usdc`, `/LODAssembly/LOD0` to `LOD3` with `Bark`, `Foliage`, `Accent`, and `points`, `normals`, `faceVertexCounts` (all 3), `faceVertexIndices`, `primvars:st`,
     `primvars:tangents`, `primvars:sylva:windWeight` and the primvar named by `tint_primvar`, all one value a vertex;
   - the PNGs `bark_*`, `leaf_*` or `lod_card_*`, `accent_*`, `impostor_atlas`, `impostor_normal_os`, `impostor_depth`, `impostor_orm`, `impostor_sss`, `impostor_sun`, where paired maps have one size;
   - `lod_foliage_mode` is `alpha_cards` when cards are used, `projection` is `hemi_octahedral`, and `normal_space` contains `4x-2`;
   - the command line it runs: `build <species> --target standard --force-impostor --tex-res N --out DIR`, with `--seed`, `--age`, `--season`, `--density`.
2. **A test exports four plants** (oak, fern, fly agaric, dead snag) and holds each folder against each list. These four cover cards, no cards, accents and no leaves.
3. **The real reader** is step 6 of GOAL: a copy of MAGE's working tree imports the six exemplars. The lists catch a break on the day it is made; the copy proves the lists right.
4. **Planted faults:** a field renamed, a number turned into text, `LOD2` missing from the size table, `4x-2` removed from the prose, a primvar one value short, one PNG of a pair at half size, and a masked
   material bound to a Nanite part (the count must then rise). A folder with extra unknown fields has to pass.

### 6.4 MAGE's wishes

| Wish | What we do | What MAGE has to do |
|---|---|---|
| `sun_range` as a number | In `impostor_meta.json`, in the manifest's `impostor` and in glTF. Value: `SUN_RANGE` in `impostor.rs`, so text and number cannot differ. Decode: `(texel - 0.5) * 2 * sun_range` | Read it if present, else look for the text as now |
| Sky visibility per vertex | The data exists in the working tree: `MeshData::sky` holds four numbers a vertex, and glTF already writes them as `TEXCOORD_1`. **The USD files, which MAGE reads, lack them.** Add `primvars:sylva:sky` (`float4[]`, `vertex`) in `write_mesh_prim`, and one per instance beside `windPhase` | In `append_part`, use `1 - open(n)` in place of `crown.shade(p)` when the primvar is there. That also gives shade to plants without a crown |

Both go to MAGE as one patch file with step 6, tried in a copy. The importer itself is not touched.

**A third wish** in `FEEDBACK.md` is marked for this step too: leaf colours are too bright for physically based light, and MAGE scales them down. That is a question of colour, not of
delivery, so this plan leaves it open.

## 7. glTF

### 7.1 The impostor in `extras`

Both files get the same block in `scenes[0].extras.sylva.impostor`, next to `collision`. One function in `sylva-core` builds it for the manifest and for glTF, and a check compares the two.

```jsonc
"impostor": {
  "projection": "hemi_octahedral",
  "grid_size": 8,
  "center_m": [0.0, 6.1, 0.0],             // same axes and units as the scene
  "radius_m": 7.4,
  "takes_over_below": 0.06,                // share of the screen's height; equals the last MSFT_screencoverage
  "recommended": true,
  "max_level": 4,                          // the preview's shader goes no deeper: below it tiles run into each other
  "cutoff": 0.5,
  "sun_range": 2.0,
  "depth_range_m": [-7.4, 7.4],            // what 0 and 1 in the depth map stand for, along the view
  "row_0": "top",                          // tile (col, row) looks along tile_view_dirs[row * grid_size + col]
  "views": "impostor_meta.json",
  "maps": {
    "summer": {
      "depth_shadow": 0.35,
      "png":  { "colour": "textures/impostor_atlas.png", "normal": "textures/impostor_normal_os.png", "depth": "textures/impostor_depth.png",
                "orm": "textures/impostor_orm.png", "transmission": "textures/impostor_sss.png", "sun": "textures/impostor_sun.png" },
      "ktx2": { "colour": "textures/ktx2/impostor_atlas.ktx2", "normal_depth": "textures/ktx2/impostor_normal_depth.ktx2",
                "surface": "textures/ktx2/impostor_surface.ktx2", "sun": "textures/ktx2/impostor_sun.ktx2" }
    },
    "winter": { "depth_shadow": 0.6 }
  }
}
```

- **Paths, not glTF texture numbers.** Images that no material uses would be loaded by every viewer for nothing, and the validator notes them as unused.
- **`extras`, not an extension of our own.** The validator accepts both without a warning, but `extras` promises nothing we do not keep.
- The numbers above are examples. `depth_range_m` follows the bake, which stores `z / radius * 0.5 + 0.5` (`impostor.rs`).
- `views` points at the 64 directions instead of repeating them.
- Spring and autumn change only the colour; they name one map and share the rest with summer.
- Not included: the three crossed cards. They are a stopgap for USD and lit differently. Below the last size a viewer that ignores `extras` draws nothing, as `MSFT_screencoverage` says.

**Checks:** every path exists; both blocks are equal; `takes_over_below` equals the last screen coverage; centre and radius contain the drawn bounds of LOD0; `sun_range` equals the number the bake used.
**Planted:** a path to a missing file, a radius of 0.9 of the right one (caught) and 1.0 (passes), a `sun_range` of 1.

### 7.2 Why the glTF files do not name KTX2

Tried with a 4 x 4 KTX2 and the validator of section 8:

| In the glTF | Result |
|---|---|
| PNG only | clean |
| PNG with `KHR_texture_basisu` pointing at a KTX2 | 1 warning, `IMAGE_UNRECOGNIZED_FORMAT`; with `mimeType: image/ktx2` also `VALUE_NOT_IN_LIST` |
| `KHR_texture_basisu` required, no PNG | the same 2 warnings |
| A plain `source` pointing at a KTX2, which is what Bevy would load | 1 warning; the format allows only PNG and JPEG there |
| KTX2 named only in `extras` | clean |

The other way would be to silence those warnings, which loosens a check. **Bevy** gets a small helper instead, in step 6 of GOAL: it loads the glTF and then swaps each texture for the KTX2 named in the
manifest. Its place is the loader step of `engines/bevy`, which was being written today. Without it Bevy shows our PNGs without our mips.

## 8. The validator in `sylva verify`

**What it is.** npm `gltf-validator` 2.0.0-dev.3.10, Apache-2.0, October 2024 and still the newest on npm. sha256 `4e03dbdc3bc0d1342afd5d2d7ae341a7e3474502ccb872b02dbbaddaee0fdec6`,
confirmed today against `https://registry.npmjs.org/gltf-validator/-/gltf-validator-2.0.0-dev.3.10.tgz`. Its repository has moved on, but nothing newer is packaged.

**Fetching.** `quality/inputs.toml` gets a second kind of entry. `inputs.rs` ignores unknown tables today, so it has to learn this one first:

```toml
[[tool]]
name = "gltf-validator"
page = "https://github.com/KhronosGroup/glTF-Validator"
license = "Apache-2.0"
gates = [1, 13]
files = [
  { path = "gltf-validator-2.0.0-dev.3.10.tgz", url = "https://registry.npmjs.org/gltf-validator/-/gltf-validator-2.0.0-dev.3.10.tgz", sha256 = "4e03dbdc3bc0d1342afd5d2d7ae341a7e3474502ccb872b02dbbaddaee0fdec6" },
]
```

It lands in `target/inputs/tools/gltf-validator/`. Every run checks the archive's hash and unpacks it into a fresh temporary folder, so an edited copy is never used. The copy unpacked by hand in
`target/inputs/gltf-validator/` stays where it is, unused.

**Running.** `delivery.rs`:

1. No archive, a wrong hash, or no `node`: gate 13 says **MISSING** and why. Never a pass.
2. Export each species that is due, with `--gltf --ktx2 --force-impostor --tex-res 256`, in a temporary folder.
3. `node tools/gltf/validate.mjs --json <package> <files>`. The script gets this flag: one line of JSON a file, with counts, messages and the validator's version. It stops
   cutting off at 200 messages (`maxIssues: 0`). The text output stays for people.
4. **Clean** means 0 errors and 0 warnings. The only notes accepted are `UNSUPPORTED_EXTENSION` for the three extensions we use; any other is printed.
5. Fewer reports than files is a failure.

**What it cannot see.** This version knows none of `MSFT_lod`, `EXT_mesh_gpu_instancing` and `KHR_materials_diffuse_transmission`. "Validator clean" says nothing about them, and the measured text says so.
`delivery.rs` checks them itself: level nodes exist and are not in the scene; one screen size a level, falling; all instance attributes of a node equally long and of the right type; rotations of
length 1; transmission textures present.

**Where it shows.** Gate 13, "MAGE, Bevy, Blender", joins `CHECKED`. Its line reads, for example:
`files clean 12 of 12, textures 0 wrong texels, old readers 3 of 3; MAGE, Bevy, Blender: MISSING`. The status is the worst of the parts. When M3 is the current milestone, 13, 14 and 15 join `due` in
`gates.toml`, which tightens it.

**Planted faults** (gate 1), each in a copy of a real export:

| Must be caught | Must pass |
|---|---|
| An index past the last vertex | The last vertex |
| A normal of length 1.1 | A normal as exported |
| `.bin` cut short by 4 bytes | Whole |
| Wrong `max` of a position | As exported |
| A texture file missing | Present |
| A screen size too few | One a level |
| A `KHR_texture_basisu` reference, so that a change of decision 4 is noticed | KTX2 named in `extras` |

`cargo test` runs these only where the tool is present, so a fresh clone can still build. Gate 1 itself says MISSING without it.

**Gate 3.** `repeat.rs` builds *without* `--gltf`, so **no glTF file has ever been compared between processes.** Add `--gltf --ktx2` there. Same three processes, same 10, 10 and 1 threads. The change goes in
`CHECK_CHANGES.md`, with results before and after.

## 9. Steps

Each is one small commit: check first, seen failing, then the fix. Steps 1 to 5 need no new dependency. Steps 2 and 3 touch files that hold uncommitted work, so they wait until that is
committed by its author.

| # | Step | Files |
|---|---|---|
| 1 | Lists of what old readers need, the test, its planted faults. Passes on today's export, fails on the faults | `crates/sylva-usd/tests/contract.rs`, `tests/readers/*.toml` |
| 2 | Manifest in a module of its own; counted masked triangles; impostor cost row only with an impostor; `season_maps`, `impostor`, `sun_range`, `max_level`; version 2.1 | `crates/sylva-usd/src/manifest.rs` (new), `lib.rs`; `sylva-core/src/cost.rs`, `mesh.rs`, `delivery.rs` (new); `sylva-mesh/src/impostor.rs` |
| 3 | Sky visibility in the USD files, and `sky` in the manifest. `usdchecker` again on the six | `crates/sylva-usd/src/lib.rs`, `manifest.rs` |
| 4 | Impostor in the glTF `extras` | `crates/sylva-gltf/src/lib.rs` |
| 5 | Validator: `[[tool]]`, `--json`, gate 13, planted faults; gate 3 with `--gltf` | `quality/inputs.toml`, `quality/CHECK_CHANGES.md`; `tools/gltf/validate.mjs`; `crates/sylva-verify/src/inputs.rs`, `delivery.rs` (new), `lib.rs`, `selftest.rs`, `repeat.rs` |
| 6 | Trial of encoders on current maps of the six: BC7F at three settings, and modes 5 and 6 in Rust. Error, size, time, same bytes at 1 and 10 threads. Decide encoder, card normals, setting | `crates/sylva-ktx/` (new: `Cargo.toml`, `src/lib.rs`, `src/bc45.rs`, `src/mode5.rs`, `examples/trial.rs`); `Cargo.toml`; `quality/LOG.md` |
| 7 | One source of mip levels; previews before and after must be identical | `crates/sylva-core/src/texture.rs`; `sylva-mesh/src/raster.rs`; `sylva-render/src/pipeline.rs` |
| 8 | KTX2 writer, repair, `--ktx2`, `textures` in the manifest; checks and planted faults of section 4; gate 3 with `--ktx2` | `crates/sylva-ktx/src/`; `sylva-cli/src/main.rs`, `Cargo.toml`; `sylva-usd/src/manifest.rs`; `sylva-verify/src/delivery.rs`, `selftest.rs`, `repeat.rs`, `Cargo.toml` |
| 9 | Gate 6 with the compressed levels, both results logged. Look at the pictures, impostors above all | `crates/sylva-render/src/lodcheck.rs`, `pipeline.rs`; `sylva-cli/src/main.rs`; `quality/LOG.md` |
| 10 | The contract document and its test; README on C++; correct `GOAL.md` section 2; licenses | `docs/05-delivery-contract.md` (new), `README.md`, `docs/02-system-architecture.md`, `docs/GOAL.md`, `quality/SOURCES.md`, `quality/requirements.toml` |
| 11 | Handed to step 6 of GOAL: patch for MAGE (`sun_range`, sky, mips), the Bevy helper, Unreal's coverage setting | `engines/mage/*.patch`, `engines/bevy/`, `engines/unreal/sylva_import.py` |

Step 5 of GOAL is done after 10: the validator clean for the six, KTX2 with zero wrong texels, gates 1 and 3 passing with both.

`docs/plans/parts.md` begins by freezing today's output bytes. Steps 2 to 4 and 8 change bytes on purpose, so do them before that freeze, or renew it after each.

## 10. Risks and open points

- **MAGE gains nothing from KTX2 until it is patched.** It makes its own mips by plain averaging (`Image::halved`), so far cards thin out there in a way gate 6 does not show. The patch needs either
  BC7 as a new layout, with a decoder for cards that lack BC, or our levels decoded and packed as BC3 by its own code. The second is smaller and keeps coverage.
- **BC7F is young and untried here.** Its quality, speed and repeatability are read from source, not measured. ctt 0.7.0 came out three days before this was written; 0.6.1 of October has it too.
- **Other machines may write other bytes.** Floating-point code compiled for Intel and for Apple processors can round differently. Gate 3 compares runs on one machine only. The contract should say
  "same machine type", unless step 6 shows more.
- **Gate 3 runs at 256 px.** Threads split large maps differently. Run it once at full size for one species, and log it.
- **The sun map** may suffer most. If gate 6 gets worse with compressed levels, ship that map as uncompressed RGBA8 inside KTX2 first, and look for something better afterwards.
- **Not confirmed:** whether Unreal keeps the mips of a DDS; whether Unity's package reads BC7 directly; whether this machine's graphics card offers both BC and ASTC to wgpu; BC7F's speed.

## Sources

Read on 23 December 2026.

- [KHR_texture_basisu](https://github.com/KhronosGroup/glTF/blob/main/extensions/2.0/Khronos/KHR_texture_basisu/README.md), [KTX artist guide](https://github.com/KhronosGroup/3D-Formats-Guidelines/blob/main/KTXArtistGuide.md)
- [ctt](https://github.com/cwfitzgerald/ctt), [basis-universal-rs](https://github.com/aclysma/basis-universal-rs), [intel-tex-rs-2](https://github.com/Traverse-Research/intel-tex-rs-2),
  [block_compression](https://github.com/hasenbanck/block_compression), [texpresso](https://github.com/jansol/texpresso), [ktx2](https://github.com/BVE-Reborn/ktx2), and the sources of these crates
- [Basis Universal](https://skia.googlesource.com/external/github.com/BinomialLLC/basis_universal/+show/HEAD/README.md) for ETC1S and UASTC rates, [bc7e](https://github.com/BinomialLLC/bc7e) for its speed claim
- [Bevy issue 19104](https://github.com/bevyengine/bevy/issues/19104), [KTX for Unity 3.6](https://docs.unity3d.com/Packages/com.unity.cloud.ktx@3.6/manual/index.html),
  [glTFast 6.9](https://docs.unity3d.com/Packages/com.unity.cloud.gltfast@6.9/manual/features.html), [KTX2Loader](https://github.com/mrdoob/three.js/blob/dev/examples/jsm/loaders/KTX2Loader.js)
- [glTF validator](https://github.com/KhronosGroup/glTF-Validator)
