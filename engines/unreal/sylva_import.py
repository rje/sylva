"""Brings Sylva plants into an Unreal 5.7 project, with materials that show them as Sylva does.

In the editor's Python console, with this folder on the path:

    import sylva_import
    plant = sylva_import.load("/path/to/sword_fern")           # a folder written by `sylva build`
    actor = sylva_import.place("/path/to/sword_fern")          # the same, and puts one in the open level

`load` saves everything below /Game/Sylva/<species>_<seed> and returns the Blueprint: a plant to drag into levels. It has Nanite meshes, placed
parts as instances, capsules that stop a player where there is thick wood, and, for tall plants, a flat stand-in for the distance.
Loading a plant again renews it, also where it stands in levels.

Wind: plants move by the formula of docs/05-delivery-contract.md, section 12, in World Position Offset. The parameter collection MPC_Sylva_Wind holds the
speed (m/s, averaged over minutes), the direction it blows to, and the clock; a game sets them there, `wind(speed=9)` does so for the open level.
A material of your own gets the same motion from the function MF_Sylva_Wind. The flat stand-in for the distance stands still.

Nanite Foliage: switch it on in the project's settings (r.Nanite.Foliage=True). Needles are so thin that Nanite loses them from some metres away unless it
may turn them into voxels, and Unreal 5.7 moves voxels only with bones, not with a material. So a tree with needles gets each part twice: triangles that sway
close by, voxels that stand still beyond. The motion fades out before that, at the tree's own height away from it.

Needs the plugins Python Editor Script Plugin, Editor Scripting Utilities and USD Importer.
"""

import array
import json
import math
import os
import struct

import unreal

ROOT = "/Game/Sylva"
EDIT = unreal.MaterialEditingLibrary
ASSETS = unreal.EditorAssetLibrary
HERE = os.path.dirname(os.path.abspath(__file__))
VERSION = "7"  # Raise it when a shared material changes: projects then get the new one.
# Material slot -> texture prefix. Point colours are stored relative to `tint_reference` in the manifest.
KINDS = {"Bark": "bark", "Foliage": "leaf", "Accent": "accent"}
MAPS = {"Albedo": ("albedo", "colour"), "Normal": ("normal", "normal"), "ORM": ("orm", "mask"), "Transmission": ("sss", "mask")}
IMPOSTOR_MAPS = {"Colour": ("colour", "cutout"), "Normals": ("normal", "picture"), "Depth": ("depth", "picture"), "ORM": ("orm", "picture"),
                 "Transmission": ("transmission", "picture"), "Sunlight": ("sun", "picture")}
# What each placed part carries for its material: limb, place on it, twig share at the foot and gain, size; then its own shade of colour.
HELD, SIZE, SHADE, PART_DATA = 0, 4, 5, 8
ALONE = (-1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0)  # What is not a placed part: its vertices know their limb themselves.
IMPOSTOR_CODE = {"file": "sylva_impostor.hlsl", "start": "SylvaImpostor s;\n"}
ENDLESS = 100_000_000  # Centimetres: a thousand kilometres.
TRUNK, IMPOSTOR = "Trunk", "Impostor"  # The components that are not placed parts.
FAR = "_Far"  # Ends the name of a part's second mesh, the one of voxels.
WARM = unreal.LinearColor(0.95, 1.0, 0.45, 1)  # Light through a blade is yellower than its face.


def _manifest(folder):
    with open(os.path.join(folder, "manifest.json")) as f:
        manifest = json.load(f)
    if not manifest["schema_version"].startswith("2."):
        raise RuntimeError(f"This importer reads schema 2, not {manifest['schema_version']}")
    return manifest


def _home(manifest):
    return f"{ROOT}/{manifest['species_id']}_{manifest['seed']}"


def _new(name, folder, cls, factory):
    return unreal.AssetToolsHelpers.get_asset_tools().create_asset(name, folder, cls, factory)


# Materials


def _shared(name, cls, factory):
    """A shared asset below ROOT, and whether it still has to be filled."""
    path = f"{ROOT}/{name}"
    if not ASSETS.does_asset_exist(path):
        return _new(name, ROOT, cls, factory()), True
    found = ASSETS.load_asset(path)
    if ASSETS.get_metadata_tag(found, "Sylva") == VERSION:
        return found, False
    if cls is unreal.Material:
        EDIT.delete_all_material_expressions(found)
    else:
        EDIT.delete_all_material_expressions_in_function(found)
    return found, True


def _finish(asset):
    ASSETS.set_metadata_tag(asset, "Sylva", VERSION)
    ASSETS.save_loaded_asset(asset, only_if_is_dirty=False)
    return asset


def _node(mat, cls, x, y, **props):
    make = EDIT.create_material_expression_in_function if isinstance(mat, unreal.MaterialFunction) else EDIT.create_material_expression
    node = make(mat, cls, x, y)
    for name, value in props.items():
        node.set_editor_property(name, value)
    return node


def _join(*wires):
    for source, output, target, pin in wires:
        if not EDIT.connect_material_expressions(source, output, target, pin):
            raise RuntimeError(f"{source.get_name()}.{output} does not fit {target.get_name()}.{pin}")


def _texture_param(mat, name, y, sampler, default):
    return _node(mat, unreal.MaterialExpressionTextureSampleParameter2D, -900, y,
                 parameter_name=name, sampler_type=sampler, texture=unreal.load_asset(default) if isinstance(default, str) else default)


def _white():
    """T_Sylva_White: what stands in for a mask until a plant brings its own. Unreal has none, and refuses a material whose texture is of another kind."""
    name = "T_Sylva_White"
    if ASSETS.does_asset_exist(f"{ROOT}/{name}"):
        return ASSETS.load_asset(f"{ROOT}/{name}")
    path = os.path.join(_temp(), name + ".tga")
    with open(path, "wb") as f:
        f.write(struct.pack("<3B5x4H2B", 0, 0, 2, 0, 0, 4, 4, 24, 0) + b"\xff" * 48)
    task = unreal.AssetImportTask()
    for key, value in (("filename", path), ("destination_path", ROOT), ("automated", True), ("replace_existing", True), ("save", False)):
        task.set_editor_property(key, value)
    unreal.AssetToolsHelpers.get_asset_tools().import_asset_tasks([task])
    os.remove(path)
    tex = task.get_objects()[0]
    tex.set_editor_property("compression_settings", unreal.TextureCompressionSettings.TC_MASKS)
    tex.set_editor_property("srgb", False)
    ASSETS.save_loaded_asset(tex)
    return tex


def _usable(mat):
    for use in ("used_with_instanced_static_meshes", "used_with_nanite", "used_with_skeletal_mesh"):
        mat.set_editor_property(use, True)


def master(kind):
    """The parent material for one kind of surface, or for `Petals`, made on first use."""
    mat, new = _shared(f"M_Sylva_{kind}", unreal.Material, unreal.MaterialFactoryNew)
    if not new:
        return mat
    leaf, petals = kind == "Foliage", kind == "Petals"
    mat.set_editor_property("two_sided", kind != "Bark")
    if leaf or petals:
        mat.set_editor_property("shading_model", unreal.MaterialShadingModel.MSM_TWO_SIDED_FOLIAGE)
    _usable(mat)

    kinds = unreal.MaterialSamplerType
    albedo = _texture_param(mat, "Albedo", -400, kinds.SAMPLERTYPE_COLOR, "/Engine/EngineResources/DefaultTexture")
    normal = _texture_param(mat, "Normal", 0, kinds.SAMPLERTYPE_NORMAL, "/Engine/EngineMaterials/DefaultNormal")
    orm = _texture_param(mat, "ORM", 300, kinds.SAMPLERTYPE_MASKS, _white())

    # Point colours arrive encoded for display; the texture is linear by now.
    colour = _node(mat, unreal.MaterialExpressionVertexColor, -1300, -700)
    linear = _node(mat, unreal.MaterialExpressionPower, -1100, -700, const_exponent=2.2)
    ref = _node(mat, unreal.MaterialExpressionVectorParameter, -1300, -550, parameter_name="TintReference",
                default_value=unreal.LinearColor(1, 1, 1, 1))
    ratio = _node(mat, unreal.MaterialExpressionDivide, -900, -650)
    tinted = _node(mat, unreal.MaterialExpressionMultiply, -500, -500)
    # The part's own shade; 1 on what is not a placed part.
    shade = _node(mat, unreal.MaterialExpressionPerInstanceCustomData3Vector, -500, -350, data_index=SHADE,
                  const_default_value=unreal.LinearColor(1, 1, 1, 1))
    base = _node(mat, unreal.MaterialExpressionMultiply, -300, -500)
    _join((colour, "", linear, "Base"), (linear, "", ratio, "A"), (ref, "", ratio, "B"), (albedo, "RGB", tinted, "A"), (ratio, "", tinted, "B"),
          (tinted, "", base, "A"), (shade, "", base, "B"))

    prop = unreal.MaterialProperty
    EDIT.connect_material_property(base, "", prop.MP_BASE_COLOR)
    EDIT.connect_material_property(normal, "RGB", prop.MP_NORMAL)
    EDIT.connect_material_property(orm, "R", prop.MP_AMBIENT_OCCLUSION)
    EDIT.connect_material_property(orm, "G", prop.MP_ROUGHNESS)
    if leaf:
        sss = _texture_param(mat, "Transmission", 600, kinds.SAMPLERTYPE_MASKS, _white())
        EDIT.connect_material_property(_through(mat, base, "", sss, "R"), "", prop.MP_SUBSURFACE_COLOR)
    if petals:
        # Their light has the colour of the petal itself.
        share = _node(mat, unreal.MaterialExpressionScalarParameter, -500, 600, parameter_name="Through", default_value=0.6)
        passed = _node(mat, unreal.MaterialExpressionMultiply, -250, 600)
        _join((base, "", passed, "A"), (share, "", passed, "B"))
        EDIT.connect_material_property(passed, "", prop.MP_SUBSURFACE_COLOR)
    # Off for plants that stand still, which then cost nothing.
    blown = _node(mat, unreal.MaterialExpressionMaterialFunctionCall, -600, 1000, material_function=wind_function())
    still = _node(mat, unreal.MaterialExpressionConstant3Vector, -600, 1100)
    choice = _node(mat, unreal.MaterialExpressionStaticSwitchParameter, -300, 1000, parameter_name="Wind", default_value=False)
    _join((blown, "Offset", choice, "True"), (still, "", choice, "False"))
    EDIT.connect_material_property(choice, "", prop.MP_WORLD_POSITION_OFFSET)
    EDIT.recompile_material(mat)
    return _finish(mat)


def _through(mat, base, base_pin, mask, mask_pin):
    warm = _node(mat, unreal.MaterialExpressionConstant3Vector, -700, 800, constant=WARM)
    a = _node(mat, unreal.MaterialExpressionMultiply, -450, 600)
    b = _node(mat, unreal.MaterialExpressionMultiply, -250, 600)
    _join((base, base_pin, a, "A"), (warm, "", a, "B"), (a, "", b, "A"), (mask, mask_pin, b, "B"))
    return b


def _wind_settings():
    """MPC_Sylva_Wind. Made once; what a project sets there stays."""
    name = "MPC_Sylva_Wind"
    if ASSETS.does_asset_exist(f"{ROOT}/{name}"):
        return ASSETS.load_asset(f"{ROOT}/{name}")
    mpc = _new(name, ROOT, unreal.MaterialParameterCollection, unreal.MaterialParameterCollectionFactoryNew())
    scalars = []
    # The wind's time in seconds is Run * the game's time + Moment.
    for key, value in (("Speed", 5.0), ("Run", 1.0), ("Moment", 0.0)):
        one = unreal.CollectionScalarParameter()
        one.set_editor_property("parameter_name", key)
        one.set_editor_property("default_value", value)
        scalars.append(one)
    way = unreal.CollectionVectorParameter()
    way.set_editor_property("parameter_name", "Direction")
    way.set_editor_property("default_value", unreal.LinearColor(1, 0, 0, 0))
    mpc.set_editor_property("scalar_parameters", scalars)
    mpc.set_editor_property("vector_parameters", [way])
    ASSETS.save_loaded_asset(mpc)
    return mpc


def wind(speed=None, direction=None, run=None, moment=None):
    """Sets the wind of the open level until it is closed. The defaults are in MPC_Sylva_Wind."""
    world, mpc = unreal.get_editor_subsystem(unreal.UnrealEditorSubsystem).get_editor_world(), _wind_settings()
    for key, value in (("Speed", speed), ("Run", run), ("Moment", moment)):
        if value is not None:
            unreal.MaterialLibrary.set_scalar_parameter_value(world, mpc, key, value)
    if direction is not None:
        unreal.MaterialLibrary.set_vector_parameter_value(world, mpc, "Direction", unreal.LinearColor(*direction, 0))


def wind_function():
    """MF_Sylva_Wind: the World Position Offset of a plant's vertex. Its texture parameter `Limbs` is the plant's T_<species>_Wind."""
    fn, new = _shared("MF_Sylva_Wind", unreal.MaterialFunction, unreal.MaterialFunctionFactoryNew)
    if not new:
        return fn
    fn.set_editor_property("description", "Moves a Sylva plant in the wind of MPC_Sylva_Wind")
    fn.set_editor_property("expose_to_library", True)
    turns, places = unreal.MaterialVectorCoordTransformSource, unreal.MaterialPositionTransformSource
    to = unreal.MaterialVectorCoordTransform

    def turn(source, pin, start, end, y):
        node = _node(fn, unreal.MaterialExpressionTransform, -700, y, transform_source_type=start, transform_type=end)
        _join((source, pin, node, ""))
        return node

    def local(source, y):
        node = _node(fn, unreal.MaterialExpressionTransformPosition, -700, y, transform_source_type=places.TRANSFORMPOSSOURCE_WORLD,
                     transform_type=places.TRANSFORMPOSSOURCE_LOCAL)
        _join((source, "", node, ""))
        return node

    settings, inputs = _wind_settings(), {}
    for k, key in enumerate(("Speed", "Run", "Moment", "Direction")):
        node = _node(fn, unreal.MaterialExpressionCollectionParameter, -1300, 100 * k, collection=settings)
        node.set_editor_property("parameter_name", key)
        inputs[key] = (node, "")
    # The formula's clock turns round after 1024 s without a jump.
    inputs["Clock"] = (_node(fn, unreal.MaterialExpressionTime, -1300, 400, override_period=True, period=1024.0), "")
    rest = _node(fn, unreal.MaterialExpressionWorldPosition, -1300, 500,
                 world_position_shader_offset=unreal.WorldPositionIncludedOffsets.WPT_EXCLUDE_ALL_SHADER_OFFSETS)
    inputs["At"] = (local(rest, 500), "")
    inputs["Eye"] = (local(_node(fn, unreal.MaterialExpressionCameraPositionWS, -1300, 600), 600), "")
    actor, short = _node(fn, unreal.MaterialExpressionActorPositionWS, -1300, 700), _node(fn, unreal.MaterialExpressionTruncateLWC, -700, 700)
    _join((actor, "", short, ""))
    inputs["Actor"] = (short, "")
    way = _node(fn, unreal.MaterialExpressionComponentMask, -1000, 300, r=True, g=True, b=True)
    _join((inputs["Direction"][0], "", way, ""))
    inputs["WorldDirection"], inputs["Direction"] = (way, ""), (turn(way, "", turns.TRANSFORMSOURCE_WORLD, to.TRANSFORM_LOCAL, 300), "")
    for k, key in enumerate(("Limb", "Twig", "Way")):
        inputs[key] = (_node(fn, unreal.MaterialExpressionTextureCoordinate, -1300, 800 + 100 * k, coordinate_index=1 + k), "")
    for k, key in enumerate(("PartLimb", "PartPlace", "PartTwig", "PartGain", "PartSize")):
        inputs[key] = (_node(fn, unreal.MaterialExpressionPerInstanceCustomData, -1300, 1100 + 100 * k, data_index=HELD + k,
                             const_default_value=ALONE[k]), "")
    # Which way a leaf flutters: the upper half of an octahedron, eight steps each way, in the part's own space.
    code = """
uint bits = uint(round(Way.x));
float2 q = float2(bits >> 3u, bits & 7u) * (2.0 / 7.0) - 1.0, p = float2(q.x + q.y, q.x - q.y) * 0.5;
return normalize(float3(p.x, p.y, 1.0 - abs(p.x) - abs(p.y)));"""
    across = _custom(fn, -1000, 1000, code, 3, ("Way",))
    _join((*inputs["Way"], across, "Way"))
    placed = turn(across, "", turns.TRANSFORMSOURCE_INSTANCE, to.TRANSFORM_WORLD, 1000)
    inputs["Across"] = (turn(placed, "", turns.TRANSFORMSOURCE_WORLD, to.TRANSFORM_LOCAL, 1100), "")
    inputs["Still"] = (_node(fn, unreal.MaterialExpressionScalarParameter, -1300, 1600, parameter_name="Still", default_value=0.0), "")
    inputs["Limbs"] = (_node(fn, unreal.MaterialExpressionTextureObjectParameter, -1300, 1700, parameter_name="Limbs",
                             sampler_type=unreal.MaterialSamplerType.SAMPLERTYPE_LINEAR_COLOR,
                             texture=_table("T_Sylva_Wind", ROOT, [0.0] * 4)), "")
    code = """
if (Speed <= 0.0) return 0.0;
w.Limbs = Limbs;
float height = w.Row(0u).x, away = length(Eye.xzy * 0.01 - float3(0.0, 0.5 * height, 0.0));
// Beyond `Still` metres the parts are voxels, which no material moves: by then the whole plant has come to rest.
float share = Still > 0.0 ? 1.0 - smoothstep(0.6 * Still, Still, away) : 1.0;
if (share <= 0.0) return 0.0;
w.dir = normalize(float3(Direction.x, 0.0, Direction.y) + float3(1e-6, 0.0, 0.0));
w.speed = Speed;
w.delay = dot(Actor, normalize(WorldDirection + float3(1e-6, 0.0, 0.0))) * 0.01 / max(Speed, 1.0);
w.time = Run * Clock + Moment;
int3 spot = int3(round(Actor));
w.seed = asuint(spot.x) * 73856093u ^ asuint(spot.y) * 19349663u ^ asuint(spot.z) * 83492791u;
float3 at = At.xzy * 0.01;
// The plant's height as a share of the screen's.
w.size = 0.5 * height * abs(ResolvedView.ViewToClip._m11) / max(away, 0.001);
// A view without perspective, such as the sun's, has no such size: its shadows show the whole motion.
if (ResolvedView.ViewToClip._m33 > 0.5) w.size = 1.0;
uint row = uint(round(Limb.x));
float g = Limb.y, twig = Twig.x, leaf = Twig.y;
if (PartLimb >= 0.0)
{
    // A placed part: its vertices know their place on the part, the part knows its place on the plant.
    row = uint(round(PartLimb));
    g = min(PartPlace + g, 1.0);
    twig = saturate(PartTwig + PartGain * twig);
    leaf = min(leaf * PartSize, 1.0);
}
float3 moved = w.Move(at, row, g, twig, leaf, normalize(Across.xzy), uint(round(Way.x)));
return (moved - at).xzy * 100.0 * share;"""
    move = _custom(fn, -400, 500, code, 3, inputs, file="sylva_wind.hlsl", start="SylvaWind w;\n")
    _join(*((node, pin, move, key) for key, (node, pin) in inputs.items()))
    out = _node(fn, unreal.MaterialExpressionFunctionOutput, 200, 500, output_name="Offset")
    _join((turn(move, "", turns.TRANSFORMSOURCE_LOCAL, to.TRANSFORM_WORLD, 1300), "", out, ""))
    EDIT.update_material_function(fn)
    return _finish(fn)


def _moves(manifest):
    return bool(manifest.get("wind", {}).get("rows"))


def _table(name, dest, rows):
    """The table of limbs as a picture of 32-bit floats, 256 groups of four to a row."""
    wide, high = 256, -(-len(rows) // 1024)
    path = os.path.join(_temp(), name + ".dds")
    head = struct.pack("<4s7I44x", b"DDS ", 124, 0x100F, high, wide, wide * 16, 0, 1) + struct.pack("<2I4s5I", 32, 4, b"DX10", 0, 0, 0, 0, 0)
    head += struct.pack("<5I", 0x1000, 0, 0, 0, 0) + struct.pack("<5I", 2, 3, 0, 1, 0)
    with open(path, "wb") as f:
        f.write(head + array.array("f", rows + [0.0] * (1024 * high - len(rows))).tobytes())
    task = unreal.AssetImportTask()
    for key, value in (("filename", path), ("destination_path", dest), ("automated", True), ("replace_existing", True), ("save", False)):
        task.set_editor_property(key, value)
    unreal.AssetToolsHelpers.get_asset_tools().import_asset_tasks([task])
    os.remove(path)
    if not task.get_objects():
        raise RuntimeError("Unreal did not take the table of limbs")
    tex = task.get_objects()[0]
    for key, value in (("compression_settings", unreal.TextureCompressionSettings.TC_HDR_F32), ("srgb", False), ("filter", unreal.TextureFilter.TF_NEAREST),
                       ("mip_gen_settings", unreal.TextureMipGenSettings.TMGS_NO_MIPMAPS), ("never_stream", True)):
        tex.set_editor_property(key, value)
    ASSETS.save_loaded_asset(tex)
    return tex


def _farthest(manifest):
    """Centimetres that no vertex moves beyond, so that Nanite does not drop what the wind carries into view."""
    rows, sway = manifest["wind"]["rows"], []
    # Each limb's tip turns by at most 0.3 radians, a trunk's by 0.12, on top of what carries it.
    for i in range(12, 12 + 16 * int(rows[3]), 16):
        reach = math.sqrt(sum((2 * rows[i + 4 + k] + 3 * rows[i + 8 + k] + 4 * rows[i + 12 + k]) ** 2 for k in range(3)))
        sway.append((reach * (0.12 if rows[i + 11] == -1 else 0.3), round(rows[i + 11])))

    def whole(k):
        own, carrier = sway[k]
        return own + (whole(carrier) if carrier >= 0 else 0.0)

    return 100 * (max(map(whole, range(len(sway)))) + rows[1] + 0.1)


def _texture_names(manifest):
    """Every picture the materials read -> how to read it."""
    names = {f"{prefix}_{end}": use for kind, prefix in KINDS.items() for end, use in MAPS.values() if end != "sss" or kind == "Foliage"}
    for name, (end, use) in IMPOSTOR_MAPS.items():
        picture = _impostor_pictures(manifest).get(end)
        if picture:
            names[picture] = use
    return names


def _textures(folder, dest, wanted):
    tasks = {}
    for name in wanted:
        path = os.path.join(folder, "textures", name + ".png")
        if os.path.exists(path):
            tasks[name] = task = unreal.AssetImportTask()
            for key, value in (("filename", path), ("destination_path", dest), ("automated", True), ("replace_existing", True), ("save", False)):
                task.set_editor_property(key, value)
    unreal.AssetToolsHelpers.get_asset_tools().import_asset_tasks(list(tasks.values()))
    kinds = unreal.TextureCompressionSettings
    out = {}
    for name, task in tasks.items():
        obj, use = task.get_objects()[0], wanted[name]
        if use != "colour":
            obj.set_editor_property("compression_settings", {"normal": kinds.TC_NORMALMAP, "mask": kinds.TC_MASKS}.get(use, kinds.TC_BC7))
        obj.set_editor_property("srgb", use in ("colour", "cutout"))
        if use == "normal":
            # Sylva's normals are Y up, Unreal's Y down.
            obj.set_editor_property("flip_green_channel", True)
        if use == "cutout":
            # Without this the plant gets thinner with every smaller copy.
            obj.set_editor_property("do_scale_mips_for_alpha_coverage", True)
            obj.set_editor_property("alpha_coverage_thresholds", unreal.Vector4(0, 0, 0, 0.5))
        ASSETS.save_loaded_asset(obj)
        out[name] = obj
    return out


def _instance(name, dest, parent):
    path = f"{dest}/{name}"
    if ASSETS.does_asset_exist(path):
        inst = ASSETS.load_asset(path)
        EDIT.clear_all_material_instance_parameters(inst)
    else:
        inst = _new(name, dest, unreal.MaterialInstanceConstant, unreal.MaterialInstanceConstantFactoryNew())
    EDIT.set_material_instance_parent(inst, parent)
    return inst


def materials(folder, still=0.0):
    """One material instance per kind of surface the plant has, and `Impostor` if there is one. `still` is the answer of `_still`."""
    manifest = _manifest(folder)
    plant, dest = manifest["species_id"], _home(manifest)
    tex = _textures(folder, dest, _texture_names(manifest))
    limbs = _table(f"T_{plant}_Wind", dest, manifest["wind"]["rows"]) if _moves(manifest) else None
    for kind in (*KINDS, "Petals"):
        # A renewed wind function drops out of the materials that use it, also out of those that this plant does without.
        if ASSETS.does_asset_exist(f"{ROOT}/M_Sylva_{kind}"):
            master(kind)
    out = {}
    for kind, prefix in KINDS.items():
        if f"{prefix}_albedo" not in tex:
            continue
        # Fruit and cones share a slot with petals, but only petals let light through.
        through = manifest.get("accent_through", 0) if kind == "Accent" else 0
        inst = _instance(f"MI_{plant}_{kind}", dest, master("Petals" if through else kind))
        if through:
            EDIT.set_material_instance_scalar_parameter_value(inst, "Through", through)
        for param, (end, _) in MAPS.items():
            if f"{prefix}_{end}" in tex:
                EDIT.set_material_instance_texture_parameter_value(inst, param, tex[f"{prefix}_{end}"])
        r, g, b = manifest["tint_reference"][kind.lower()]
        EDIT.set_material_instance_vector_parameter_value(inst, "TintReference", unreal.LinearColor(r, g, b, 1))
        if limbs:
            EDIT.set_material_instance_texture_parameter_value(inst, "Limbs", limbs)
            EDIT.set_material_instance_static_switch_parameter_value(inst, "Wind", True)
            EDIT.set_material_instance_scalar_parameter_value(inst, "Still", still)
            own = inst.get_editor_property("base_property_overrides")
            own.set_editor_property("override_max_world_position_offset_displacement", True)
            own.set_editor_property("max_world_position_offset_displacement", _farthest(manifest))
            inst.set_editor_property("base_property_overrides", own)
            EDIT.update_material_instance(inst)
        out[kind] = inst
    if _impostor_pictures(manifest):
        out["Impostor"] = _impostor_material(manifest, dest, tex)
    for inst in out.values():
        ASSETS.save_loaded_asset(inst, only_if_is_dirty=False)
    return out


# The flat stand-in for the distance


def _impostor_pictures(manifest):
    """The maps of the season the plant was built in: key -> texture name. Empty without an impostor."""
    maps = manifest.get("impostor", {}).get("maps", {})
    found = maps.get(manifest["season"]) or maps.get("summer") or {}
    return {key: os.path.splitext(os.path.basename(path))[0] for key, path in found.get("png", {}).items()}


def _custom(mat, x, y, code, result, inputs, outputs=(), file=None, start=""):
    kinds = {1: unreal.CustomMaterialOutputType.CMOT_FLOAT1, 3: unreal.CustomMaterialOutputType.CMOT_FLOAT3}
    pins, extra = [], []
    for name in inputs:
        pin = unreal.CustomInput()
        pin.set_editor_property("input_name", name)
        pins.append(pin)
    for name, size in outputs:
        pin = unreal.CustomOutput()
        pin.set_editor_property("output_name", name)
        pin.set_editor_property("output_type", kinds[size])
        extra.append(pin)
    if file:
        with open(os.path.join(HERE, file)) as f:
            code = f.read() + start + code
    return _node(mat, unreal.MaterialExpressionCustom, x, y, code=code, output_type=kinds[result], description="Sylva", inputs=pins,
                 additional_outputs=extra)


def _impostor_master():
    mat, new = _shared("M_Sylva_Impostor", unreal.Material, unreal.MaterialFactoryNew)
    if not new:
        return mat
    mat.set_editor_property("blend_mode", unreal.BlendMode.BLEND_MASKED)
    mat.set_editor_property("shading_model", unreal.MaterialShadingModel.MSM_TWO_SIDED_FOLIAGE)
    mat.set_editor_property("two_sided", True)
    mat.set_editor_property("tangent_space_normal", False)
    _usable(mat)

    spaces, turns = unreal.MaterialPositionTransformSource, unreal.MaterialVectorCoordTransformSource
    camera = _node(mat, unreal.MaterialExpressionCameraPositionWS, -1500, 200)
    eye = _node(mat, unreal.MaterialExpressionTransformPosition, -1300, 200, transform_source_type=spaces.TRANSFORMPOSSOURCE_WORLD,
                transform_type=spaces.TRANSFORMPOSSOURCE_LOCAL)
    light = _node(mat, unreal.MaterialExpressionSkyAtmosphereLightDirection, -1500, 350)
    sun = _node(mat, unreal.MaterialExpressionTransform, -1300, 350, transform_source_type=turns.TRANSFORMSOURCE_WORLD,
                transform_type=unreal.MaterialVectorCoordTransform.TRANSFORM_LOCAL)
    _join((camera, "", eye, ""), (light, "", sun, ""))

    # The mesh is four corners; this places them across the view, or across the sun where the shadow is drawn.
    uv = _node(mat, unreal.MaterialExpressionTextureCoordinate, -1300, 500)
    corner = _custom(mat, -1000, 500, "return s.Corner(Uv * 2.0 - 1.0, Eye, dot(Sun, Sun) > 0.0 ? normalize(Sun.xzy) : 0.0);", 3,
                     ("Uv", "Eye", "Sun"), **IMPOSTOR_CODE)
    placed = _node(mat, unreal.MaterialExpressionTransformPosition, -700, 500, transform_source_type=spaces.TRANSFORMPOSSOURCE_LOCAL,
                   transform_type=spaces.TRANSFORMPOSSOURCE_WORLD)
    rest = _node(mat, unreal.MaterialExpressionWorldPosition, -700, 650,
                 world_position_shader_offset=unreal.WorldPositionIncludedOffsets.WPT_EXCLUDE_ALL_SHADER_OFFSETS)
    shift = _node(mat, unreal.MaterialExpressionSubtract, -450, 500)
    _join((uv, "", corner, "Uv"), (eye, "", corner, "Eye"), (sun, "", corner, "Sun"), (corner, "", placed, ""), (placed, "", shift, "A"),
          (rest, "", shift, "B"))

    here = _node(mat, unreal.MaterialExpressionWorldPosition, -1500, -150)
    local = _node(mat, unreal.MaterialExpressionTransformPosition, -1300, -150, transform_source_type=spaces.TRANSFORMPOSSOURCE_WORLD,
                  transform_type=spaces.TRANSFORMPOSSOURCE_LOCAL)
    away = _node(mat, unreal.MaterialExpressionPixelDepth, -1300, -250)
    _join((here, "", local, ""))
    numbers = {"Cutoff": 0.5, "MaxLevel": 4.0, "SunRange": 2.0, "DepthShadow": 0.0}
    code = """
float3 albedo, normal, surface;
float back;
float pixel = 2.0 * ResolvedView.ViewSizeAndInvSize.w / ResolvedView.ViewToClip._m11;
float alpha = s.Look(Colour, Normals, Depth, ORM, Transmission, Sunlight, ColourSampler, Local, Eye, dot(Sun, Sun) > 0.0 ? normalize(Sun.xzy) : 0.0,
                     pixel, Cutoff, MaxLevel, SunRange, DepthShadow, albedo, normal, surface, back);
Albedo = albedo;
NormalLocal = normal;
Occlusion = surface.x;
Roughness = surface.y;
Through = surface.z;
Back = back * Away;
return alpha + 0.3333 - Cutoff;"""
    look = _custom(mat, -1000, -100, code, 1, ("Local", "Eye", "Sun", "Away", *IMPOSTOR_MAPS, *numbers),
                   (("Albedo", 3), ("NormalLocal", 3), ("Occlusion", 1), ("Roughness", 1), ("Through", 1), ("Back", 1)), **IMPOSTOR_CODE)
    _join((local, "", look, "Local"), (eye, "", look, "Eye"), (sun, "", look, "Sun"), (away, "", look, "Away"))
    for k, name in enumerate(IMPOSTOR_MAPS):
        colour = name == "Colour"
        node = _node(mat, unreal.MaterialExpressionTextureObjectParameter, -1300, -1000 + 120 * k, parameter_name=name,
                     sampler_type=unreal.MaterialSamplerType.SAMPLERTYPE_COLOR if colour else unreal.MaterialSamplerType.SAMPLERTYPE_LINEAR_COLOR,
                     texture=unreal.load_asset("/Engine/EngineResources/DefaultTexture" if colour else "/Engine/EngineMaterials/DefaultBC7Linear")
                     or unreal.load_asset("/Engine/EngineResources/DefaultTexture"))
        _join((node, "", look, name))
    for k, (name, value) in enumerate(numbers.items()):
        node = _node(mat, unreal.MaterialExpressionScalarParameter, -1500, -1000 + 100 * k, parameter_name=name, default_value=value)
        _join((node, "", look, name))
    normal = _node(mat, unreal.MaterialExpressionTransform, -600, 100, transform_source_type=turns.TRANSFORMSOURCE_LOCAL,
                   transform_type=unreal.MaterialVectorCoordTransform.TRANSFORM_WORLD)
    # On a two-sided material Unreal turns the normal round on back faces, which this picture does not have.
    side = _node(mat, unreal.MaterialExpressionTwoSidedSign, -600, 250)
    unit = _node(mat, unreal.MaterialExpressionNormalize, -500, 100)
    faced = _node(mat, unreal.MaterialExpressionMultiply, -400, 100)
    _join((look, "NormalLocal", normal, ""), (normal, "", unit, "VectorInput"), (unit, "", faced, "A"), (side, "", faced, "B"))

    # Python reaches the depth offset only through this node.
    mat.set_editor_property("use_material_attributes", True)
    end = _node(mat, unreal.MaterialExpressionMakeMaterialAttributes, -100, 0)
    _join((look, "Albedo", end, "BaseColor"), (look, "Roughness", end, "Roughness"), (look, "return", end, "OpacityMask"), (faced, "", end, "Normal"),
          (shift, "", end, "WorldPositionOffset"), (_through(mat, look, "Albedo", look, "Through"), "", end, "SubsurfaceColor"),
          (look, "Occlusion", end, "AmbientOcclusion"), (look, "Back", end, "PixelDepthOffset"))
    if not EDIT.connect_material_property(end, "", unreal.MaterialProperty.MP_MATERIAL_ATTRIBUTES):
        raise RuntimeError("The impostor's material is not connected")
    EDIT.recompile_material(mat)
    return _finish(mat)


def _impostor_material(manifest, dest, tex):
    info = manifest["impostor"]
    maps = info["maps"].get(manifest["season"]) or info["maps"]["summer"]
    if info["grid_size"] != 8 or info["row_0"] != "top":
        raise RuntimeError("This importer reads impostors of 8 by 8 pictures, first row on top")
    inst = _instance(f"MI_{manifest['species_id']}_Impostor", dest, _impostor_master())
    for param, (key, _) in IMPOSTOR_MAPS.items():
        picture = tex.get(_impostor_pictures(manifest).get(key))
        if picture:
            EDIT.set_material_instance_texture_parameter_value(inst, param, picture)
    for param, value in (("Cutoff", info["cutoff"]), ("MaxLevel", info["max_level"]), ("SunRange", info["sun_range"]), ("DepthShadow", maps["depth_shadow"])):
        EDIT.set_material_instance_scalar_parameter_value(inst, param, value)
    return inst


def _impostor_mesh():
    """Four corners, the same for all plants. They lie in space so that Unreal knows how much room a plant takes; the material puts them where they
    belong."""
    name = "SM_Sylva_Impostor"
    if ASSETS.does_asset_exist(f"{ROOT}/{name}"):
        return ASSETS.load_asset(f"{ROOT}/{name}")
    mesh = _new(name, ROOT, unreal.StaticMesh, None)
    d = unreal.StaticMesh.create_static_mesh_description()
    group = d.create_polygon_group()
    d.set_polygon_group_material_slot_name(group, "Impostor")
    corners = []
    for x, y, z in ((-1, -1, -1), (1, -1, 1), (1, 1, -1), (-1, 1, 1)):
        vertex = d.create_vertex()
        d.set_vertex_position(vertex, unreal.Vector(x, z, y) * 100)
        corner = d.create_vertex_instance(vertex)
        d.set_vertex_instance_uv(corner, unreal.Vector2D(0.5 + 0.5 * x, 0.5 + 0.5 * y), 0)
        corners.append(corner)
    for t in ((0, 1, 2), (0, 2, 3)):
        d.create_triangle(group, [corners[k] for k in t])
    mesh.set_editor_property("static_materials", [unreal.StaticMaterial(material_slot_name="Impostor")])
    mesh.build_from_static_mesh_descriptions([d], build_simple_collision=False)
    # Unreal draws all its Nanite meshes together, however many plants there are.
    editor = unreal.get_editor_subsystem(unreal.StaticMeshEditorSubsystem)
    settings = editor.get_nanite_settings(mesh)
    settings.set_editor_property("enabled", True)
    editor.set_nanite_settings(mesh, settings, apply_changes=True)
    ASSETS.save_loaded_asset(mesh)
    return mesh


def switch_distance(manifest, fov_y_deg=60.0):
    """Centimetres from which the impostor stands in, for cameras with this vertical field of view."""
    return 100 * manifest["height_m"] / (2 * math.tan(math.radians(fov_y_deg) / 2) * manifest["impostor"]["takes_over_below"])


# Meshes and instances, from USD


def _temp():
    path = os.path.join(unreal.Paths.convert_relative_path_to_full(unreal.Paths.project_intermediate_dir()), "Sylva")
    os.makedirs(path, exist_ok=True)
    return path


def _prepared(folder, manifest):
    """Writes a USD file on top of the plant's own that lays out the wind's data for Unreal and leaves out the bones.
    Nanite keeps 15 significant bits of a UV, so the leaf's packed 16 bits are taken apart here: st1 is limb and place on it, st2 the shares of the
    twig's turn and the leaf's stroke, st3 which way the leaf flutters. Unreal turns V round, which is undone here.
    Returns its path and what is placed where: prim path -> (transforms, data for the material), or None for what stands there once."""
    from pxr import Gf, Sdf, Usd, UsdGeom, Vt

    root = os.path.join(os.path.abspath(folder), manifest["root_usda"])
    def listed(source):
        # USD's own vectors end in a C++ exception each time one takes them apart, which costs minutes in an editor of this size.
        values = source.Get() if source else None
        return memoryview(values).tolist() if values else None

    path = os.path.join(_temp(), manifest["species_id"] + ".usdc")
    if os.path.exists(path):
        os.remove(path)
    layer = Sdf.Layer.CreateNew(path)
    layer.subLayerPaths.append(root)
    stage = Usd.Stage.Open(layer)
    base = Sdf.Layer.FindOrOpen(root)
    stage.SetMetadata("metersPerUnit", base.pseudoRoot.GetInfo("metersPerUnit"))
    stage.SetMetadata("upAxis", base.pseudoRoot.GetInfo("upAxis"))
    layer.defaultPrim = base.defaultPrim
    for prim in list(Usd.PrimRange(stage.GetPseudoRoot(), Usd.PrimAllPrimsPredicate)):
        # With its bones the trunk would become a skeletal mesh, which has no simple collision of its own. No material can read bones.
        if prim.GetTypeName() == "SkelRoot":
            prim.SetTypeName("Xform")
        elif prim.GetTypeName() == "Skeleton":
            prim.SetActive(False)
        elif prim.IsA(UsdGeom.Mesh) and _moves(manifest):
            api, count = UsdGeom.PrimvarsAPI(prim), len(UsdGeom.Mesh(prim).GetPointsAttr().Get())
            held, fine = (listed(api.GetPrimvar(name)) or [(0.0, 0.0)] * count for name in ("st2", "st3"))
            leaf = [round(f[1] * 65535) for f in fine]
            for name, values in (("st1", [Gf.Vec2f(round(h[0] * 65535), 1 - h[1]) for h in held]),
                                 ("st2", [Gf.Vec2f(f[0], 1 - (b & 1023) / 1023) for f, b in zip(fine, leaf)]),
                                 ("st3", [Gf.Vec2f(b >> 10, 1) for b in leaf])):
                api.CreatePrimvar(name, Sdf.ValueTypeNames.TexCoord2fArray, "vertex").Set(Vt.Vec2fArray(values))
    layer.Save()

    placed = {}
    for prim in stage.Traverse():
        if prim.IsA(UsdGeom.PointInstancer):
            of = UsdGeom.PointInstancer(prim)
            api = UsdGeom.PrimvarsAPI(prim)
            targets = [str(p) for p in of.GetPrototypesRel().GetForwardedTargets()]
            placed.update((t, ([], [])) for t in targets)  # Some parts are never placed.
            which = of.GetProtoIndicesAttr().Get()
            where, sizes = listed(of.GetPositionsAttr()), listed(of.GetScalesAttr())
            shade, held = listed(api.GetPrimvar("sylva:instanceTint")), listed(api.GetPrimvar("sylva:wind"))
            turned = of.GetOrientationsAttr().Get()
            for i, k in enumerate(which):
                (x, y, z), q, (a, b, c) = where[i], turned[i], sizes[i]
                v = q.GetImaginary()
                transforms, data = placed[targets[k]]
                # Swapping y and z mirrors the space, which turns every rotation round.
                transforms.append(unreal.Transform(unreal.Vector(x, z, y) * 100, unreal.Quat(-v[0], -v[2], -v[1], q.GetReal()).rotator(), unreal.Vector(a, c, b)))
                data += (*(held[i] if held else ALONE[:SIZE]), max(a, b, c), *(shade[i] if shade else ALONE[SHADE:]))
    return path, placed


def _meshes(path, dest):
    """Imports the geometry. Returns prim path -> mesh."""
    options = unreal.UsdStageImportOptions()
    for key, value in (("import_actors", False), ("import_geometry", True), ("import_materials", False), ("import_skeletal_animations", False),
                       ("import_level_sequences", False), ("nanite_triangle_threshold", 0), ("prim_path_folder_structure", True),
                       ("existing_asset_policy", unreal.ReplaceAssetPolicy.REPLACE)):
        options.set_editor_property(key, value)
    task = unreal.AssetImportTask()
    for key, value in (("filename", path), ("destination_path", dest), ("automated", True), ("replace_existing", True), ("save", False), ("options", options)):
        task.set_editor_property(key, value)
    unreal.AssetToolsHelpers.get_asset_tools().import_asset_tasks([task])
    out = {}
    for name in ASSETS.list_assets(dest):
        mesh = unreal.load_asset(name)
        # The voxel copies from last time name the same prims.
        fresh = isinstance(mesh, unreal.StaticMesh) and not mesh.get_name().endswith(FAR)
        about = mesh.get_asset_user_data_of_class(unreal.UsdMeshAssetUserData) if fresh else None
        for prim in about.prim_paths if about else ():
            out[str(prim)] = mesh
    return out


def _dress(mesh, made, how, moves):
    """Gives a mesh its materials and Nanite's treatment of thin parts."""
    about = mesh.get_asset_user_data_of_class(unreal.UsdMeshAssetUserData)
    kinds = {}
    for slot, prims in about.material_slot_to_prim_paths.items():
        name = str(prims.prim_paths[0]).rsplit("/", 1)[-1].removeprefix("Trunk")
        kinds[slot] = name if name in KINDS else "Bark"
    slots = mesh.static_materials
    for slot, kind in kinds.items():
        slots[slot] = unreal.StaticMaterial(material_interface=made[kind], material_slot_name=kind)
    mesh.set_editor_property("static_materials", slots)
    editor = unreal.get_editor_subsystem(unreal.StaticMeshEditorSubsystem)
    if moves:
        build = editor.get_lod_build_settings(mesh, 0)
        build.set_editor_property("use_full_precision_u_vs", True)
        editor.set_lod_build_settings(mesh, 0, build)
    if moves or "Foliage" in kinds.values():
        settings = editor.get_nanite_settings(mesh)
        if "Foliage" in kinds.values():
            settings.set_editor_property("shape_preservation", how)
        # A vertex halfway between two limbs is on neither.
        settings.set_editor_property("lerp_u_vs", not moves)
        editor.set_nanite_settings(mesh, settings, apply_changes=True)
    return set(kinds.values())


def _foliage():
    return unreal.SystemLibrary.get_console_variable_int_value("r.Nanite.Foliage") > 0


def _still(folder, manifest):
    """Metres from which a plant that sways stands still because its parts are voxels there, or 0 if it keeps its triangles.

    Triangles that Nanite widens as it drops others ("Preserve Area") sway, and hold up well for most leaves and blades. But from afar Nanite draws a small part
    with one cluster of at most 128 triangles: of several hundred leaves or needles on a twig most are dropped then. Large parts, such as fronds, keep many clusters.
    Conifers always count, and so do plants over 100 m: nobody sees a giant sway from that far."""
    from pxr import Usd, UsdGeom

    if not _foliage() or not _moves(manifest):
        return 0.0
    if manifest.get("family") == "conifer" or manifest["height_m"] > 100:
        return manifest["height_m"]
    leaves, sizes, stage = [], [], Usd.Stage.Open(os.path.join(os.path.abspath(folder), manifest["root_usda"]))
    for prim in Usd.PrimRange(stage.GetPseudoRoot(), Usd.PrimAllPrimsPredicate):
        if prim.GetName() == "Foliage" and prim.IsA(UsdGeom.Mesh):
            values = [UsdGeom.Mesh(prim).GetPointsAttr().Get(), UsdGeom.Mesh(prim).GetFaceVertexIndicesAttr().Get()]
            points, corners = (memoryview(v).tolist() if v else [] for v in values)
            if points:
                leaves.append(_loose(corners))
                sizes.append(max(max(p[i] for p in points) - min(p[i] for p in points) for i in range(3)))
    # The middle one of the parts decides.
    middle = len(leaves) // 2
    crowded = bool(leaves) and sorted(leaves)[middle] > 400 and sorted(sizes)[middle] < 0.15 * manifest["height_m"]
    return manifest["height_m"] if crowded else 0.0


def _loose(corners):
    """How many pieces the triangles form that share no corner."""
    group = {v: v for v in corners}

    def first(v):
        while group[v] != v:
            group[v] = group[group[v]]
            v = group[v]
        return v

    for k in range(0, len(corners), 3):
        for c in corners[k + 1 : k + 3]:
            group[first(c)] = first(corners[k])
    return sum(v == to for v, to in group.items())


def _ends(capsule):
    return (unreal.Vector(p[0], p[2], p[1]) * 100 for p in (capsule["a"], capsule["b"]))


def _collide(mesh, capsules):
    """Replaces what players bump into by the manifest's capsules."""
    body = mesh.get_editor_property("body_setup")
    shapes = []
    for c in capsules:
        a, b = _ends(c)
        shape = unreal.KSphylElem()
        shape.set_editor_property("center", (a + b) * 0.5)
        shape.set_editor_property("rotation", unreal.MathLibrary.make_rot_from_z(b - a))
        shape.set_editor_property("radius", c["radius"] * 100)
        shape.set_editor_property("length", (b - a).length())
        shapes.append(shape)
    geometry = body.get_editor_property("agg_geom")
    geometry.set_editor_property("sphyl_elems", shapes)
    body.set_editor_property("agg_geom", geometry)


# The Blueprint


def _blueprint(name, dest):
    """An empty Blueprint, or the one from last time without its components. Returns it with a function that adds a component."""
    path = f"{dest}/{name}"
    system, lib = unreal.get_engine_subsystem(unreal.SubobjectDataSubsystem), unreal.SubobjectDataBlueprintFunctionLibrary
    if ASSETS.does_asset_exist(path):
        bp = ASSETS.load_asset(path)
        handles = system.k2_gather_subobject_data_for_blueprint(bp)
        # Children first.
        for handle in reversed(handles[1:]):
            if not lib.is_default_scene_root(lib.get_data(handle)):
                system.delete_subobject(handles[0], handle, bp)
    else:
        factory = unreal.BlueprintFactory()
        factory.set_editor_property("parent_class", unreal.Actor)
        bp = _new(name, dest, None, factory)

    def add(cls, label):
        # The actor comes first, then the empty component on which the others stand.
        root = system.k2_gather_subobject_data_for_blueprint(bp)[1]
        handle, why = system.add_new_subobject(unreal.AddNewSubobjectParams(parent_handle=root, new_class=cls, blueprint_context=bp))
        if not unreal.SubobjectDataBlueprintFunctionLibrary.is_handle_valid(handle):
            raise RuntimeError(f"Unreal made no component for {label}: {why}")
        system.rename_subobject(handle, label)
        return lib.get_object(lib.get_data(handle))

    return bp, add


def load(folder, thin_parts=None):
    """Saves the plant in the project and returns its Blueprint."""
    manifest = _manifest(folder)
    dest, plant = _home(manifest), manifest["species_id"]
    # Settings of the project are the user's: say what is missing, change nothing.
    if not _foliage():
        unreal.log_warning("Sylva: Nanite Foliage is off in this project. Conifers and other fine leaves will look thin from a distance. Set r.Nanite.Foliage=True and load the plant again.")
    if not unreal.SystemLibrary.get_console_variable_int_value("r.Shadow.Virtual.Enable"):
        unreal.log_warning("Sylva: Virtual Shadow Maps are off in this project. Very tall trees, seen whole, will have no shadows. They are under Rendering, Shadows.")
    keep = unreal.NaniteShapePreservation
    still = 0.0 if thin_parts else _still(folder, manifest)
    made = materials(folder, still)
    path, placed = _prepared(folder, manifest)
    found = _meshes(path, dest)
    lost = [t for t, (where, _) in placed.items() if where and not any(p == t or p.startswith(t + "/") for p in found)]
    if lost:
        raise RuntimeError(f"These parts did not arrive: {lost}")
    how = thin_parts or (keep.VOXELIZE if _foliage() and not _moves(manifest) else keep.PRESERVE_AREA)
    far = {}
    for mesh in set(found.values()):
        kinds = _dress(mesh, made, how, _moves(manifest))
        if still and "Foliage" in kinds:
            name = mesh.get_path_name().split(".")[0] + FAR
            if ASSETS.does_asset_exist(name):
                ASSETS.delete_asset(name)
            far[mesh] = ASSETS.duplicate_asset(mesh.get_path_name(), name)
            _dress(far[mesh], made, keep.VOXELIZE, True)
    trunk = next((m for p, m in found.items() if p.endswith("/TrunkAndBoughs")), None)
    if not trunk and not placed and len(found) == 1:
        trunk = next(iter(found.values()))  # Unreal gives a plant of one mesh the name of the whole.
    if manifest["cost_nanite"]["trunk_triangles"] and not trunk:
        raise RuntimeError(f"The trunk did not arrive, only {sorted(found)}")
    if manifest["collision"] and trunk:
        _collide(trunk, manifest["collision"])
    solid = bool(manifest["collision"] or manifest.get("collision_mesh"))
    if manifest.get("collision_mesh") and trunk:  # A rock, a log or the ground: its own surface is solid.
        trunk.get_editor_property("body_setup").set_editor_property("collision_trace_flag", unreal.CollisionTraceFlag.CTF_USE_COMPLEX_AS_SIMPLE)
    switch = switch_distance(manifest) if "Impostor" in made else 0.0

    bp, add = _blueprint(f"BP_{plant}", dest)
    # Everything is an instance, the trunk too: Nanite heeds a distance only there.
    def show(label, mesh, transforms, data, profile="NoCollision"):
        comp = add(unreal.InstancedStaticMeshComponent, label)
        comp.set_editor_property("static_mesh", mesh)
        comp.set_collision_profile_name(profile)
        comp.add_instances(transforms, False, False, False)
        comp.set_num_custom_data_floats(PART_DATA)
        for i, value in enumerate(data):
            comp.set_custom_data_value(i // PART_DATA, i % PART_DATA, value)
        return comp

    # A plant of placed parts alone has no trunk to carry its capsules.
    for i, c in enumerate(manifest["collision"] if not trunk else ()):
        a, b = _ends(c)
        solid = add(unreal.CapsuleComponent, f"Collision_{i}")
        for key, value in (("capsule_radius", c["radius"] * 100), ("capsule_half_height", (b - a).length() / 2 + c["radius"] * 100),
                           ("relative_location", (a + b) * 0.5), ("relative_rotation", unreal.MathLibrary.make_rot_from_z(b - a))):
            solid.set_editor_property(key, value)
        solid.set_collision_profile_name("BlockAll")
    for prim, mesh in sorted(found.items()):
        owner = next((t for t in placed if prim == t or prim.startswith(t + "/")), None)
        if mesh is trunk:
            comp = show(TRUNK, mesh, [unreal.Transform()], ALONE, "BlockAll" if solid else "NoCollision")
        elif prim.endswith("/TrunkAccent"):  # Snow, or the face of a sawn trunk.
            comp = show("TrunkAccent", mesh, [unreal.Transform()], ALONE)
        elif owner and placed[owner][0]:
            label = prim.rsplit("/", 1)[-1]
            comp = show(label, mesh, *placed[owner])
            if mesh in far:
                # Each part measures from its own middle, the wind from the plant's: no part may change while the plant still moves.
                near = int(100 * (still + math.hypot(manifest["crown_radius_m"], manifest["height_m"] / 2)))
                comp.set_cull_distances(near, near)
                comp = show(label + FAR, far[mesh], *placed[owner])
                comp.set_editor_property("evaluate_world_position_offset", False)
                comp.set_editor_property("instance_min_draw_distance", near)
                comp.set_cull_distances(ENDLESS, ENDLESS)
        elif owner:
            continue
        else:
            raise RuntimeError(f"{prim} is neither the trunk nor a placed part")
        if switch:
            # A little longer than up to the switch: each part measures from its own middle.
            end = int(switch + 100 * manifest["impostor"]["radius_m"])
            comp.set_cull_distances(end, end)
    if switch:
        (x, y, z), size = manifest["impostor"]["center_m"], manifest["impostor"]["radius_m"]
        comp = show(IMPOSTOR, _impostor_mesh(), [unreal.Transform()], ALONE)
        # The component carries place and size, not its one instance: the material works in the component's space.
        comp.set_editor_property("relative_location", unreal.Vector(x, z, y) * 100)
        comp.set_editor_property("relative_scale3d", unreal.Vector(size, size, size))
        comp.set_material(0, made["Impostor"])
        # Unreal heeds the nearest distance only where a farthest one is set as well; without it the impostor stands inside the plant.
        comp.set_editor_property("instance_min_draw_distance", int(switch))
        comp.set_cull_distances(ENDLESS, ENDLESS)
    unreal.BlueprintEditorLibrary.compile_blueprint(bp)
    ASSETS.save_directory(dest, only_if_is_dirty=False)
    os.remove(path)
    return bp


def meshes(actor):
    """Every mesh component below `actor`."""
    found = list(actor.get_components_by_class(unreal.MeshComponent))
    for child in actor.get_attached_actors():
        found += meshes(child)
    return found


def place(folder, location=None, thin_parts=None):
    """Loads the plant, puts it in the open level and returns its actor."""
    plant = load(folder, thin_parts)
    return unreal.get_editor_subsystem(unreal.EditorActorSubsystem).spawn_actor_from_object(plant, location or unreal.Vector(0, 0, 0))
