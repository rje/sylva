"""Loads a Sylva plant into Blender with materials that show it as Sylva does.

    import sylva_import
    objects = sylva_import.load("/path/to/english_oak/english_oak.gltf")

Blender's own importer reads everything but the light that passes through leaves (KHR_materials_diffuse_transmission).
This adds it, after which the plant needs no manual step.
"""

import json
import os

import bpy


def load(path):
    """Imports the file and returns its new objects."""
    before = set(bpy.data.objects)
    known = set(bpy.data.materials)
    bpy.ops.import_scene.gltf(filepath=path)
    with open(path) as f:
        doc = json.load(f)
    folder = os.path.dirname(os.path.abspath(path))
    for mat in set(bpy.data.materials) - known:
        source = next((m for m in doc["materials"] if m["name"] == mat.name.split(".")[0]), None)
        ext = (source or {}).get("extensions", {}).get("KHR_materials_diffuse_transmission")
        if ext:
            _light_through(mat, doc, ext, source["extras"]["sylva_leaf_through"], folder)
    return [o for o in bpy.data.objects if o not in before]


def _light_through(mat, doc, ext, extra, folder):
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    shader = next(n for n in nodes if n.type == "BSDF_PRINCIPLED")
    out = next(n for n in nodes if n.type == "OUTPUT_MATERIAL")
    color = shader.inputs["Base Color"]

    texture = doc["textures"][ext["diffuseTransmissionTexture"]["index"]]
    image = nodes.new("ShaderNodeTexImage")
    image.image = bpy.data.images.load(os.path.join(folder, doc["images"][texture["source"]]["uri"]), check_existing=True)
    image.image.colorspace_settings.name = "Non-Color"
    image.image.alpha_mode = "CHANNEL_PACKED"

    # The blade's own colour, a little yellower on the way through.
    tint = nodes.new("ShaderNodeMix")
    tint.data_type, tint.blend_type = "RGBA", "MULTIPLY"
    tint.inputs[0].default_value = 1.0
    tint.inputs[7].default_value = (*extra, 1.0)
    if color.is_linked:
        links.new(color.links[0].from_socket, tint.inputs[6])
    else:
        tint.inputs[6].default_value = color.default_value

    # Added to what the leaf reflects, as in Sylva's own renderer.
    through = nodes.new("ShaderNodeBsdfTranslucent")
    scaled = nodes.new("ShaderNodeMix")
    scaled.data_type = "RGBA"
    scaled.inputs[6].default_value = (0, 0, 0, 1)
    amount = image.outputs["Alpha"]
    if shader.inputs["Alpha"].is_linked:
        # Nothing passes where a card is cut away.
        cut = nodes.new("ShaderNodeMath")
        cut.operation = "MULTIPLY"
        links.new(amount, cut.inputs[0])
        links.new(shader.inputs["Alpha"].links[0].from_socket, cut.inputs[1])
        amount = cut.outputs[0]
    links.new(amount, scaled.inputs[0])
    links.new(tint.outputs[2], scaled.inputs[7])
    links.new(scaled.outputs[2], through.inputs["Color"])
    add = nodes.new("ShaderNodeAddShader")
    surface = out.inputs["Surface"]
    links.new(surface.links[0].from_socket, add.inputs[0])
    links.new(through.outputs[0], add.inputs[1])
    links.new(add.outputs[0], surface)
