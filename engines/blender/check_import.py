"""Imports a plant's glTF into Blender and compares it with Sylva's own pictures.

    Blender -b --factory-startup -P engines/blender/check_import.py -- out/english_oak [levels|full] [look]

The folder comes from `sylva build <species> --gltf --reference`. Passes when the height is within 1%. Whether it looks right is judged
from `reference/blender_<kind>_0.png`, with Sylva's picture on the left and Blender's on the right; coverage and brightness only show where to look.
`look` draws that one picture and measures nothing else. Nothing is adjusted after the import.
"""

import json
import math
import os
import sys

import bpy
import numpy as np
from mathutils import Vector

args = sys.argv[sys.argv.index("--") + 1:]
folder = os.path.abspath(args[0])
kind = args[1] if len(args) > 1 else "levels"
look = "look" in args[2:]
ref = os.path.join(folder, "reference")
doc = json.load(open(os.path.join(ref, "views.json")))
want_height = json.load(open(os.path.join(folder, "manifest.json")))["height_m"]
name = doc["species_id"] + ("_full" if kind == "full" else "")


def to_blender(v):
    return Vector((v[0], -v[2], v[1]))


bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import sylva_import

sylva_import.load(os.path.join(folder, name + ".gltf"))
bpy.context.view_layer.update()

lo, hi = math.inf, -math.inf
graph = bpy.context.evaluated_depsgraph_get()
for inst in graph.object_instances:
    if inst.object.type != "MESH":
        continue
    mesh = inst.object.data
    co = np.empty(len(mesh.vertices) * 3, np.float32)
    mesh.vertices.foreach_get("co", co)
    m = np.array(inst.matrix_world)
    z = co.reshape(-1, 3) @ m[2, :3] + m[2, 3]
    lo, hi = min(lo, z.min()), max(hi, z.max())
height = hi - lo

lights = doc["light"]
sun = bpy.data.lights.new("Sun", "SUN")
sun.energy, sun.color, sun.angle = math.pi * max(lights["sun"]), [c / max(lights["sun"]) for c in lights["sun"]], 0.0
lamp = bpy.data.objects.new("Sun", sun)
lamp.rotation_euler = to_blender(lights["to_sun"]).to_track_quat("Z", "Y").to_euler()
scene.collection.objects.link(lamp)

# A sky that lights an upward surface with sky_up and a downward one with sky_down.
world = bpy.data.worlds.new("Sky")
scene.world = world
if hasattr(world, "use_nodes"):
    world.use_nodes = True
nodes, links = world.node_tree.nodes, world.node_tree.links
back = next((n for n in nodes if n.type == "BACKGROUND"), None) or nodes.new("ShaderNodeBackground")
output = next((n for n in nodes if n.type == "OUTPUT_WORLD"), None) or nodes.new("ShaderNodeOutputWorld")
links.new(back.outputs[0], output.inputs[0])
coord, split = nodes.new("ShaderNodeTexCoord"), nodes.new("ShaderNodeSeparateXYZ")
links.new(coord.outputs["Generated"], split.inputs[0])
join = nodes.new("ShaderNodeCombineXYZ")
for c in range(3):
    up, down = lights["sky_up"][c], lights["sky_down"][c]
    ramp = nodes.new("ShaderNodeMath")
    ramp.operation = "MULTIPLY_ADD"
    ramp.inputs[1].default_value, ramp.inputs[2].default_value = 0.75 * (up - down), 0.5 * (up + down)
    links.new(split.outputs[2], ramp.inputs[0])
    links.new(ramp.outputs[0], join.inputs[c])
links.new(join.outputs[0], back.inputs[0])

camera = bpy.data.cameras.new("Camera")
camera.sensor_fit, camera.angle_y = "VERTICAL", math.radians(doc["fov_y_deg"])
camera.clip_start, camera.clip_end = 0.001, 1000
eye = bpy.data.objects.new("Camera", camera)
scene.collection.objects.link(eye)
scene.camera = eye
scene.render.engine = "CYCLES"
scene.cycles.samples, scene.cycles.use_denoising = 64, False
scene.cycles.transparent_max_bounces = 64
# Sylva's preview has sun and sky only. Light that bounces from leaf to leaf would be a different light.
scene.cycles.max_bounces = scene.cycles.diffuse_bounces = scene.cycles.glossy_bounces = scene.cycles.transmission_bounces = 0
scene.render.resolution_x = scene.render.resolution_y = doc["size"]
scene.render.film_transparent = True
scene.render.image_settings.file_format = "OPEN_EXR"
scene.render.image_settings.color_mode = "RGBA"


def pixels(path, raw):
    img = bpy.data.images.load(path)
    if raw:
        img.colorspace_settings.name = "Non-Color"
    img.alpha_mode = "CHANNEL_PACKED"
    px = np.empty(img.size[0] * img.size[1] * 4, np.float32)
    img.pixels.foreach_get(px)
    return px.reshape(-1, 4).astype(np.float64)


def scene_light(display):
    """Undo Sylva's tone curve."""
    y = np.minimum(display, 0.995) ** 2.2
    a, b = 2.43 * y - 2.51, 0.59 * y - 0.03
    return (-b - np.sqrt(np.maximum(b * b - 0.56 * a * y, 0))) / (2 * a) / 0.92


LUMA = np.array([0.2126, 0.7152, 0.0722])
result = {"file": name + ".gltf", "height_m": [want_height, float(height)], "views": []}
# A card's transparent corners stick out of the plant, so levels are compared by their outline in the pictures below.
ok = kind == "levels" or abs(height / want_height - 1) <= 0.01


def measure(picture, out):
    """Outline height, coverage and mean light of Sylva's picture and of what Blender draws now."""
    scene.render.filepath = out
    bpy.ops.render.render(write_still=True)
    ours, theirs = pixels(picture, True), pixels(out, False)
    # Both are multiplied by coverage: Blender's as scene light, Sylva's after the tone curve, which has to be undone first.
    seen = np.minimum(ours[:, :3] / np.maximum(ours[:, 3:], 1 / 255), 1)
    sums = [(scene_light(seen) * ours[:, 3:]).sum(0), theirs[:, :3].sum(0)]
    cover = [p[:, 3].sum() for p in (ours, theirs)]
    rows = [np.ptp(np.flatnonzero(p[:, 3].reshape(doc["size"], -1).max(1) > 0.05)) for p in (ours, theirs)]
    return rows, cover, [s / c for s, c in zip(sums, cover)]


def side_by_side(picture, drawn, out):
    """Sylva's picture and Blender's in one, with the same tone curve and on the same grey."""
    ours, theirs, n = pixels(picture, True), pixels(drawn, False), doc["size"]
    x = np.maximum(theirs[:, :3] / np.maximum(theirs[:, 3:], 1e-4), 0) * 0.92
    shown = np.clip(x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14), 0, 1) ** (1 / 2.2)
    both = [ours[:, :3] + 0.72 * (1 - ours[:, 3:]), shown * theirs[:, 3:] + 0.72 * (1 - theirs[:, 3:])]
    rgb = np.concatenate([b.reshape(n, n, 3) for b in both], 1)
    img = bpy.data.images.new("both", 2 * n, n)
    img.colorspace_settings.name = "Non-Color"
    img.pixels.foreach_set(np.concatenate([rgb, np.ones((n, 2 * n, 1))], 2).astype(np.float32).ravel())
    img.filepath_raw, img.file_format = out, "PNG"
    img.save()


def unlit():
    """Turns every material into its bare colour. Returns what undoes it."""
    undo = []
    for mat in bpy.data.materials:
        tree = mat.node_tree
        shader = next((n for n in tree.nodes if n.type == "BSDF_PRINCIPLED"), None) if tree else None
        if not shader:
            continue
        surface = next(n for n in tree.nodes if n.type == "OUTPUT_MATERIAL").inputs["Surface"]
        undo.append((tree.links, surface.links[0].from_socket, surface))
        glow, clear, cut = (tree.nodes.new(t) for t in ("ShaderNodeEmission", "ShaderNodeBsdfTransparent", "ShaderNodeMixShader"))
        for source, target in ((shader.inputs["Base Color"], glow.inputs["Color"]), (shader.inputs["Alpha"], cut.inputs[0])):
            if source.is_linked:
                tree.links.new(source.links[0].from_socket, target)
            else:
                target.default_value = source.default_value
        tree.links.new(clear.outputs[0], cut.inputs[1])
        tree.links.new(glow.outputs[0], cut.inputs[2])
        tree.links.new(cut.outputs[0], surface)
    return lambda: [links.new(a, b) for links, a, b in undo]


for k, view in enumerate(doc["views"]):
    eye.location = to_blender(view["eye"])
    eye.rotation_euler = (to_blender(view["target"]) - eye.location).to_track_quat("-Z", "Y").to_euler()
    path = lambda part: (os.path.join(ref, view["images"][kind + part]), os.path.join(ref, f"blender_{kind}{part}_{k}.exr"))
    lamp.hide_render = False
    rows, cover, light = measure(*path(""))
    side_by_side(*path(""), os.path.join(ref, f"blender_{kind}_{k}.png"))
    if look:
        print(f"IMPORT {'PASS' if ok else 'FAIL'} {name}: height {height:.3f} of {want_height:.3f} m, coverage {cover[1] / cover[0]:.2f}, brightness {(light[1] @ LUMA) / (light[0] @ LUMA):.2f}")
        sys.exit(0 if ok else 1)
    lamp.hide_render = True
    sky = measure(*path("_sky"))[2]
    restore, back.inputs[1].default_value = unlit(), 0.0
    color = measure(*path("_color"))[2]
    restore()
    back.inputs[1].default_value = 1.0
    ratio = lambda pair: float((pair[1] @ LUMA) / (pair[0] @ LUMA))
    row = {
        "outline": float(rows[1] / rows[0]),
        "coverage": float(cover[1] / cover[0]),
        "brightness": ratio(light),
        "sun": ratio([a - b for a, b in zip(light, sky)]),
        "sky": ratio(sky),
        "color": ratio(color),
        "rgb": (light[1] / light[0]).round(3).tolist(),
    }
    ok &= abs(row["outline"] - 1) <= 0.01
    result["views"].append(row)
result["pass"] = bool(ok)
json.dump(result, open(os.path.join(ref, f"blender_{kind}.json"), "w"), indent=1)
print(f"IMPORT {'PASS' if ok else 'FAIL'} {name}: height {height:.3f} of {want_height:.3f} m; " + "; ".join(
    f"outline {v['outline']:.3f} coverage {v['coverage']:.3f} brightness {v['brightness']:.3f} (sun {v['sun']:.2f}, sky {v['sky']:.2f}, colour {v['color']:.2f})" for v in result["views"]))
sys.exit(0 if ok else 1)
