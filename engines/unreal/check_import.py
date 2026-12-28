"""Runs inside the editor for check.py: loads plants one after the other, checks what arrived, and measures it in the pictures' cameras."""

import array
import json
import os
import sys
import traceback

import unreal

HERE = os.path.dirname(os.path.abspath(__file__))
FOLDERS = os.environ["SYLVA_PLANT"].split(os.pathsep)
SETTLE = 400  # Frames before the first picture: shaders and Nanite data are built while the editor idles.
OVER = 2  # Pixels per pixel of the reference pictures, each way.
FINE = 4  # The same for the outline: a top shoot thinner than a pixel falls between coarser samples.
LOOK = "SYLVA_LOOK" in os.environ  # Only the finished picture; nothing is measured.
ADDED = []  # What stands in the level because of the plant being checked.
sys.path.insert(0, HERE)


def finish(ref, result):
    """Writes down what came out, clears the level, and goes on to the next plant."""
    path = os.path.join(ref, "unreal.json")
    with open(path + ".part", "w") as f:
        json.dump(result, f, indent=1)
    os.replace(path + ".part", path)
    FOLDERS.pop(0)
    if not FOLDERS:
        unreal.SystemLibrary.quit_editor()
        return
    unreal.get_editor_subsystem(unreal.EditorActorSubsystem).destroy_actors(ADDED)
    ADDED.clear()
    unreal.SystemLibrary.collect_garbage()
    start()


def to_unreal(v):
    """Metres with Y up, to centimetres with Z up."""
    return unreal.Vector(v[0] * 100, v[2] * 100, v[1] * 100)


def everything(actor):
    out = [actor]
    for child in actor.get_attached_actors():
        out += everything(child)
    return out


def structure(actor, manifest, importer):
    """What arrived, against what the manifest promises."""
    problems, placed = [], 0
    for comp in importer.meshes(actor):
        mesh = comp.static_mesh if isinstance(comp, unreal.StaticMeshComponent) else None
        if isinstance(comp, unreal.InstancedStaticMeshComponent) and comp.get_name() not in (importer.TRUNK, importer.IMPOSTOR) and not comp.get_name().endswith(importer.FAR):
            placed += comp.get_instance_count()
        names = [m.get_name() if m else "none" for m in comp.get_materials()]
        if not all(n.startswith("MI_" + manifest["species_id"]) for n in names):
            problems.append(f"{comp.get_name()} has materials {names}")
        if mesh and not mesh.get_editor_property("nanite_settings").enabled:
            problems.append(f"{comp.get_name()} is not a Nanite mesh")
    if placed != manifest["instance_count"]:
        problems.append(f"{placed} parts placed, the manifest says {manifest['instance_count']}")
    return placed, problems


def capsules(actor, importer):
    """How many shapes stop a player."""
    count = len(actor.get_components_by_class(unreal.CapsuleComponent))
    for comp in importer.meshes(actor):
        if comp.get_collision_profile_name() != "NoCollision":
            body = comp.static_mesh.get_editor_property("body_setup")
            count += len(body.get_editor_property("agg_geom").get_editor_property("sphyl_elems"))
    return count


def camera(world, actors, view, doc, source, over=OVER):
    """A camera like Sylva's that sees only the plant (scene colour, with coverage), or everything (the finished picture)."""
    scene = source == unreal.SceneCaptureSource.SCS_SCENE_COLOR_HDR
    eye, target = to_unreal(view["eye"]), to_unreal(view["target"])
    spawn = unreal.get_editor_subsystem(unreal.EditorActorSubsystem).spawn_actor_from_class
    cap = spawn(unreal.SceneCapture2D, eye, unreal.MathLibrary.find_look_at_rotation(eye, target))
    size = doc["size"] * over
    kind = unreal.TextureRenderTargetFormat.RTF_RGBA32F if scene else unreal.TextureRenderTargetFormat.RTF_RGBA8_SRGB
    ADDED.append(cap)
    comp = cap.capture_component2d
    comp.texture_target = unreal.RenderingLibrary.create_render_target2d(world, size, size, kind)
    comp.capture_source, comp.fov_angle = source, doc["fov_y_deg"]
    for key, value in (("always_persist_rendering_state", True), ("capture_every_frame", False), ("capture_on_movement", False)):
        comp.set_editor_property(key, value)
    if scene:
        comp.set_editor_property("primitive_render_mode", unreal.SceneCapturePrimitiveRenderMode.PRM_USE_SHOW_ONLY_LIST)
        for actor in actors:
            comp.show_only_actor_components(actor)
    else:
        # One stray bright pixel would glow over the whole picture.
        look = comp.get_editor_property("post_process_settings")
        look.set_editor_property("override_bloom_intensity", True)
        look.set_editor_property("bloom_intensity", 0.0)
        comp.set_editor_property("post_process_settings", look)
    return comp


def run(folder, ref):
    import sylva_import

    manifest = json.load(open(os.path.join(folder, "manifest.json")))
    doc = json.load(open(os.path.join(ref, "views.json")))
    level = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
    world = unreal.get_editor_subsystem(unreal.UnrealEditorSubsystem).get_editor_world()
    x, y, z = doc["light"]["to_sun"]
    for actor in level.get_all_level_actors():
        if isinstance(actor, unreal.DirectionalLight):
            actor.set_actor_rotation(unreal.MathLibrary.make_rot_from_x(unreal.Vector(-x, -z, -y)), False)
        elif isinstance(actor, unreal.SkyLight):
            actor.light_component.set_editor_property("real_time_capture", True)
            actor.light_component.recapture_sky()
    plant = sylva_import.place(folder)
    ADDED.append(plant)
    sylva_import.wind(speed=0)  # Sylva's own pictures show the plant at rest.
    placed, problems = structure(plant, manifest, sylva_import)
    solid = capsules(plant, sylva_import)
    parts = everything(plant)
    sources = unreal.SceneCaptureSource
    raw = [camera(world, parts, v, doc, sources.SCS_SCENE_COLOR_HDR, over) for v in doc["views"] for over in (OVER, FINE)] if not LOOK else []
    pretty = camera(world, parts, doc["views"][0], doc, sources.SCS_FINAL_COLOR_LDR)
    frame = [0]

    def tick(_):
        try:
            frame[0] += 1
            if frame[0] < SETTLE or frame[0] % 4:
                return
            pretty.capture_scene()
            if frame[0] < SETTLE * 2:
                return
            unreal.unregister_slate_post_tick_callback(handle)
            for k, comp in enumerate(raw):
                comp.capture_scene()
                px = unreal.RenderingLibrary.read_render_target_raw(world, comp.texture_target, False)
                with open(os.path.join(ref, f"unreal_{k // 2}_{(OVER, FINE)[k % 2]}.f32"), "wb") as f:
                    array.array("f", (c for p in px for c in (p.r, p.g, p.b, p.a))).tofile(f)
            unreal.RenderingLibrary.export_render_target(world, pretty.texture_target, ref, "unreal.png")
            finish(ref, {"engine": unreal.SystemLibrary.get_engine_version(), "instances": placed, "capsules": solid, "problems": problems, "over": [] if LOOK else [OVER, FINE]})
        except Exception:
            stop()

    def stop():
        unreal.unregister_slate_post_tick_callback(handle)
        finish(ref, {"engine": "", "instances": placed, "capsules": solid, "problems": problems + [traceback.format_exc()], "over": []})

    handle = unreal.register_slate_post_tick_callback(tick)


def start():
    ref = os.path.join(FOLDERS[0], "reference")
    try:
        run(FOLDERS[0], ref)
    except Exception:
        finish(ref, {"engine": "", "instances": 0, "capsules": 0, "problems": [traceback.format_exc()], "over": []})


start()
