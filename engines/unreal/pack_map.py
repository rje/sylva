"""Runs inside the editor for pack.py: one map with every plant of the project in rows, each with its name."""

import json
import os
import traceback

import unreal

PLANTS, MAP, DONE = (os.environ[k] for k in ("SYLVA_PLANTS", "SYLVA_MAP", "SYLVA_DONE"))
WIDE = 9000.0  # Centimetres: the length of a row, unless one plant is wider.
SETTLE = 900  # Frames before the picture.


def finish(result):
    with open(DONE + ".part", "w") as f:
        json.dump(result, f, indent=1)
    os.replace(DONE + ".part", DONE)
    unreal.SystemLibrary.quit_editor()


def rows(plants):
    """Low plants in front. Each row holds plants of like height: (depth, [(plant, room across)])."""
    out = []
    for p in sorted(plants, key=lambda p: p["height"]):
        across = max(100 * (p["high"][0] - p["low"][0]), 100 * (p["high"][2] - p["low"][2]))
        room = across + max(60.0, min(0.25 * across, 300.0))
        if not out or sum(r for _, r in out[-1]) + room > WIDE or p["height"] > 4 * out[-1][0][0]["height"]:
            out.append([])
        out[-1].append((p, room))
    return out


def build():
    levels = unreal.get_editor_subsystem(unreal.LevelEditorSubsystem)
    actors = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
    if unreal.EditorAssetLibrary.does_asset_exist(MAP):
        levels.load_level(MAP)
        actors.destroy_actors([a for a in actors.get_all_level_actors() if not isinstance(a, unreal.WorldSettings)])
    elif not levels.new_level(MAP):
        raise RuntimeError(f"no new map {MAP}")

    def put(cls, x=0.0, y=0.0, z=0.0, turn=None, label=None):
        actor = actors.spawn_actor_from_class(cls, unreal.Vector(x, y, z), turn or unreal.Rotator(0, 0, 0))
        if label:
            actor.set_actor_label(label)
        return actor

    sun = put(unreal.DirectionalLight, z=1000, turn=unreal.Rotator(roll=0, pitch=-42, yaw=35), label="Sun")
    sun.light_component.set_editor_property("atmosphere_sun_light", True)
    put(unreal.SkyAtmosphere, label="Sky")
    put(unreal.SkyLight, z=1000, label="Skylight").light_component.set_editor_property("real_time_capture", True)
    put(unreal.ExponentialHeightFog, label="Haze").component.set_editor_property("fog_density", 0.004)

    plants, x, placed, back = [r | {"name": n} for n, r in json.load(open(PLANTS)).items() if r["state"] in ("works", "flawed")], 0.0, 0, 0.0
    for row in rows(plants):
        deep = max(room for _, room in row)
        x += deep / 2
        y = -sum(room for _, room in row) / 2
        for p, room in row:
            y += room / 2
            bp = unreal.EditorAssetLibrary.load_asset(f"/Game/Sylva/{p['home']}/BP_{p['plant']}")
            if not bp:
                raise RuntimeError(f"{p['name']} is not in the project")
            actors.spawn_actor_from_object(bp, unreal.Vector(x, y, 0)).set_actor_label(p["name"])
            size = max(6.0, min(room / 14, 60.0))
            sign = put(unreal.TextRenderActor, x - room / 2, y, size * 0.7, unreal.Rotator(roll=0, pitch=0, yaw=180), f"{p['name']} name")
            text = sign.text_render
            text.set_text(p["title"].split(" (")[0])
            text.set_world_size(size)
            text.set_horizontal_alignment(unreal.HorizTextAligment.EHTA_CENTER)
            text.set_text_render_color(unreal.Color(r=20, g=20, b=20, a=255))
            y += room / 2
            placed += 1
        x += deep / 2 + max(150.0, 50 * max(p["height"] for p, _ in row))
        back = x
    ground = put(unreal.StaticMeshActor, back / 2, 0, 0, label="Ground")
    ground.static_mesh_component.set_static_mesh(unreal.load_asset("/Engine/BasicShapes/Plane"))
    ground.set_actor_scale3d(unreal.Vector(1000, 1000, 1))
    put(unreal.PlayerStart, -400, 0, 120, label="Start")
    if not levels.save_current_level():
        raise RuntimeError("the map was not saved")
    return placed, back


def run():
    placed, back = build()
    world = unreal.get_editor_subsystem(unreal.UnrealEditorSubsystem).get_editor_world()
    actors = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
    # Pictures for whoever runs this; the cameras are not saved with the map.
    cams = []
    for name, eye, at in (("front", (-900, 0, 350), (700, 0, 60)), ("above", (-0.35 * back - 1500, -0.3 * back, 0.45 * back + 900), (0.45 * back, 0, 200))):
        eye, at = unreal.Vector(*eye), unreal.Vector(*at)
        comp = actors.spawn_actor_from_class(unreal.SceneCapture2D, eye, unreal.MathLibrary.find_look_at_rotation(eye, at)).capture_component2d
        comp.texture_target = unreal.RenderingLibrary.create_render_target2d(world, 1920, 1080, unreal.TextureRenderTargetFormat.RTF_RGBA8_SRGB)
        comp.capture_source, comp.fov_angle = unreal.SceneCaptureSource.SCS_FINAL_COLOR_LDR, 70
        for key, value in (("always_persist_rendering_state", True), ("capture_every_frame", False), ("capture_on_movement", False)):
            comp.set_editor_property(key, value)
        cams.append((name, comp))
    frame = [0]

    def tick(_):
        frame[0] += 1
        if frame[0] % 4:
            return
        try:
            for _, comp in cams:
                comp.capture_scene()
            if frame[0] < SETTLE:
                return
            unreal.unregister_slate_post_tick_callback(handle)
            for name, comp in cams:
                unreal.RenderingLibrary.export_render_target(world, comp.texture_target, os.path.dirname(DONE), f"map-{name}.png")
            finish({"placed": placed})
        except Exception:
            unreal.unregister_slate_post_tick_callback(handle)
            finish({"problem": traceback.format_exc()})

    handle = unreal.register_slate_post_tick_callback(tick)


try:
    run()
except Exception:
    finish({"problem": traceback.format_exc()})
