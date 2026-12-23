"""Loads Sylva plants into Unreal 5.7 with materials that show them as Sylva does.

In the editor's Python console, with this folder on the path:

    import sylva_import
    actor = sylva_import.place("/path/to/sword_fern")          # a folder written by `sylva build`

Needs the plugins Python Editor Script Plugin, Editor Scripting Utilities and USD Importer.
"""

import json
import os

import unreal

ROOT = "/Game/Sylva"
EDIT = unreal.MaterialEditingLibrary
ASSETS = unreal.EditorAssetLibrary
# Material slot -> texture prefix. Point colours are stored relative to `tint_reference` in the manifest.
KINDS = {"Bark": "bark", "Foliage": "leaf", "Accent": "accent"}


def _node(mat, cls, x, y, **props):
    node = EDIT.create_material_expression(mat, cls, x, y)
    for name, value in props.items():
        node.set_editor_property(name, value)
    return node


def _texture_param(mat, name, y, sampler, default):
    return _node(mat, unreal.MaterialExpressionTextureSampleParameter2D, -900, y,
                 parameter_name=name, sampler_type=sampler, texture=unreal.load_asset(default))


def master(kind):
    """The parent material for one kind of surface, made on first use."""
    path = f"{ROOT}/M_Sylva_{kind}"
    if ASSETS.does_asset_exist(path):
        return ASSETS.load_asset(path)
    leaf = kind == "Foliage"
    mat = unreal.AssetToolsHelpers.get_asset_tools().create_asset(
        f"M_Sylva_{kind}", ROOT, unreal.Material, unreal.MaterialFactoryNew())
    mat.set_editor_property("two_sided", kind != "Bark")
    if leaf:
        mat.set_editor_property("shading_model", unreal.MaterialShadingModel.MSM_TWO_SIDED_FOLIAGE)
    for use in ("used_with_instanced_static_meshes", "used_with_nanite", "used_with_skeletal_mesh"):
        mat.set_editor_property(use, True)

    kinds = unreal.MaterialSamplerType
    albedo = _texture_param(mat, "Albedo", -400, kinds.SAMPLERTYPE_COLOR, "/Engine/EngineResources/DefaultTexture")
    normal = _texture_param(mat, "Normal", 0, kinds.SAMPLERTYPE_NORMAL, "/Engine/EngineMaterials/DefaultNormal")
    orm = _texture_param(mat, "ORM", 300, kinds.SAMPLERTYPE_MASKS, "/Engine/EngineMaterials/DefaultNormal")

    # Point colours arrive encoded for display; the texture is linear by now.
    colour = _node(mat, unreal.MaterialExpressionVertexColor, -1300, -700)
    linear = _node(mat, unreal.MaterialExpressionPower, -1100, -700, const_exponent=2.2)
    EDIT.connect_material_expressions(colour, "", linear, "Base")
    ref = _node(mat, unreal.MaterialExpressionVectorParameter, -1300, -550, parameter_name="TintReference",
                default_value=unreal.LinearColor(1, 1, 1, 1))
    ratio = _node(mat, unreal.MaterialExpressionDivide, -900, -650)
    EDIT.connect_material_expressions(linear, "", ratio, "A")
    EDIT.connect_material_expressions(ref, "", ratio, "B")
    base = _node(mat, unreal.MaterialExpressionMultiply, -500, -500)
    EDIT.connect_material_expressions(albedo, "RGB", base, "A")
    EDIT.connect_material_expressions(ratio, "", base, "B")

    prop = unreal.MaterialProperty
    EDIT.connect_material_property(base, "", prop.MP_BASE_COLOR)
    EDIT.connect_material_property(normal, "RGB", prop.MP_NORMAL)
    EDIT.connect_material_property(orm, "R", prop.MP_AMBIENT_OCCLUSION)
    EDIT.connect_material_property(orm, "G", prop.MP_ROUGHNESS)
    if leaf:
        # Light through the blade carries the blade's own colour, yellower than its face.
        sss = _texture_param(mat, "Transmission", 600, kinds.SAMPLERTYPE_MASKS, "/Engine/EngineMaterials/DefaultNormal")
        warm = _node(mat, unreal.MaterialExpressionConstant3Vector, -700, 800, constant=unreal.LinearColor(0.95, 1.0, 0.45, 1))
        a = _node(mat, unreal.MaterialExpressionMultiply, -450, 600)
        b = _node(mat, unreal.MaterialExpressionMultiply, -250, 600)
        EDIT.connect_material_expressions(base, "", a, "A")
        EDIT.connect_material_expressions(warm, "", a, "B")
        EDIT.connect_material_expressions(a, "", b, "A")
        EDIT.connect_material_expressions(sss, "R", b, "B")
        EDIT.connect_material_property(b, "", prop.MP_SUBSURFACE_COLOR)
    EDIT.recompile_material(mat)
    ASSETS.save_asset(path)
    return mat


def _textures(folder, dest):
    tex = os.path.join(folder, "textures")
    tasks = []
    for name in sorted(os.listdir(tex)):
        if name.endswith(".png") and not name.endswith("_height.png"):
            task = unreal.AssetImportTask()
            for key, value in (("filename", os.path.join(tex, name)), ("destination_path", dest), ("automated", True),
                               ("replace_existing", True), ("save", False)):
                task.set_editor_property(key, value)
            tasks.append(task)
    unreal.AssetToolsHelpers.get_asset_tools().import_asset_tasks(tasks)
    out = {}
    for task in tasks:
        for obj in task.get_objects():
            name = obj.get_name()
            if name.endswith("_normal"):
                obj.set_editor_property("compression_settings", unreal.TextureCompressionSettings.TC_NORMALMAP)
                obj.set_editor_property("srgb", False)
                # Sylva's normals are Y up, Unreal's Y down.
                obj.set_editor_property("flip_green_channel", True)
            elif not name.endswith("_albedo"):
                obj.set_editor_property("compression_settings", unreal.TextureCompressionSettings.TC_MASKS)
                obj.set_editor_property("srgb", False)
            out[name] = obj
    return out


def materials(folder):
    """One material instance per kind of surface the plant has."""
    with open(os.path.join(folder, "manifest.json")) as f:
        manifest = json.load(f)
    if not manifest["schema_version"].startswith("2."):
        raise RuntimeError(f"This importer reads schema 2, not {manifest['schema_version']}")
    plant = manifest["species_id"]
    dest = f"{ROOT}/{plant}_{manifest['seed']}"
    tex = _textures(folder, dest)
    out = {}
    for kind, prefix in KINDS.items():
        if f"{prefix}_albedo" not in tex:
            continue
        name = f"MI_{plant}_{kind}"
        if ASSETS.does_asset_exist(f"{dest}/{name}"):
            ASSETS.delete_asset(f"{dest}/{name}")
        inst = unreal.AssetToolsHelpers.get_asset_tools().create_asset(
            name, dest, unreal.MaterialInstanceConstant, unreal.MaterialInstanceConstantFactoryNew())
        EDIT.set_material_instance_parent(inst, master(kind))
        for param, suffix in (("Albedo", "albedo"), ("Normal", "normal"), ("ORM", "orm"), ("Transmission", "sss")):
            if f"{prefix}_{suffix}" in tex and (suffix != "sss" or kind == "Foliage"):
                EDIT.set_material_instance_texture_parameter_value(inst, param, tex[f"{prefix}_{suffix}"])
        r, g, b = manifest["tint_reference"][kind.lower()]
        EDIT.set_material_instance_vector_parameter_value(inst, "TintReference", unreal.LinearColor(r, g, b, 1))
        out[kind] = inst
    return out


def meshes(actor):
    """Every mesh component below `actor`."""
    found = list(actor.get_components_by_class(unreal.MeshComponent))
    for child in actor.get_attached_actors():
        found += meshes(child)
    return found


def keep_thin_parts(actor, how=None):
    """Stops Nanite from dropping needles and blades that are thinner than a pixel, which is what it does by default.

    Voxels keep a crown full at any distance, but need "Nanite Foliage" (r.Nanite.Foliage) in the project's settings.
    Without it, triangles that remain are widened instead."""
    if how is None:
        foliage = unreal.SystemLibrary.get_console_variable_int_value("r.Nanite.Foliage") > 0
        how = unreal.NaniteShapePreservation.VOXELIZE if foliage else unreal.NaniteShapePreservation.PRESERVE_AREA
    editor = unreal.get_editor_subsystem(unreal.StaticMeshEditorSubsystem)
    done = set()
    for comp in meshes(actor):
        mesh = comp.static_mesh if isinstance(comp, unreal.StaticMeshComponent) else None
        if not mesh or mesh in done or not any(m and "Foliage" in m.get_name() for m in comp.get_materials()):
            continue
        done.add(mesh)
        settings = editor.get_nanite_settings(mesh)
        settings.set_editor_property("shape_preservation", how)
        editor.set_nanite_settings(mesh, settings, apply_changes=True)
    return len(done)


def place(folder, location=None, thin_parts=None):
    """Puts the plant in the open level and returns its actor."""
    with open(os.path.join(folder, "manifest.json")) as f:
        manifest = json.load(f)
    actors = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
    actor = actors.spawn_actor_from_class(unreal.UsdStageActor, location or unreal.Vector(0, 0, 0))
    actor.set_editor_property("nanite_triangle_threshold", 0)
    actor.set_root_layer(os.path.join(folder, manifest["root_usda"]))
    made = materials(folder)
    for comp in meshes(actor):
        for slot, now in enumerate(comp.get_materials()):
            for kind, inst in made.items():
                if now and kind in now.get_name():
                    comp.set_material(slot, inst)
    keep_thin_parts(actor, thin_parts)
    return actor
