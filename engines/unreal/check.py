#!/usr/bin/env python3
"""Imports plants into Unreal 5.7 without a window and compares them with Sylva's own pictures.

    python3 engines/unreal/check.py out/english_oak [more folders]

    python3 engines/unreal/check.py --look out/english_oak [more folders]

With --look one editor takes all folders and only draws them, as `reference/unreal.png`, to be judged by eye. Nothing is measured.

A folder comes from `sylva build <species> --gltf --reference`. Prints one IMPORT line per plant: PASS, FAIL, or NOT RUN when there is no editor.
Passes when every part arrives with its material and as a Nanite mesh, the outline is within 1% and coverage within 10% of Sylva's in every view. Light is not
compared: Unreal's leaves, sky and exposure are its own. The number of capsules is printed, not judged.
The project it uses is made in target/unreal on first use. UE_ROOT names another editor than the one in /Users/Shared/Epic Games/UE_5.7.
"""

import concurrent.futures
import array
import json
import os
import shutil
import struct
import subprocess
import sys
import time
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = Path(os.environ.get("UE_ROOT", "/Users/Shared/Epic Games/UE_5.7"))
EDITOR = ROOT / "Engine/Binaries/Mac/UnrealEditor"
PROJECT = HERE.parents[1] / "target/unreal/SylvaCheck"
MINUTES = 15
FREE_GB = 10.5  # The editor's caches can fill a disk.

PLUGINS = ("PythonScriptPlugin", "EditorScriptingUtilities", "USDImporter")
SETTINGS = """[/Script/MacTargetPlatform.MacTargetSettings]
+TargetedRHIs=SF_METAL_SM6

[/Script/Engine.RendererSettings]
r.Nanite.ProjectEnabled=True
r.Nanite.Foliage=True
r.Shadow.Virtual.Enable=1
"""


def project():
    path = PROJECT / f"{PROJECT.name}.uproject"
    if not path.exists():
        (PROJECT / "Config").mkdir(parents=True, exist_ok=True)
        (PROJECT / "Content").mkdir(exist_ok=True)
        (PROJECT / "Config/DefaultEngine.ini").write_text(SETTINGS)
        path.write_text(json.dumps({"FileVersion": 3, "EngineAssociation": "5.7", "Plugins": [{"Name": n, "Enabled": True} for n in PLUGINS]}))
    return path


def free_gb():
    return shutil.disk_usage(PROJECT).free / 1e9


def png(path):
    """Width and RGBA rows of an 8-bit picture, as `sylva build --reference` writes them."""
    data, at, body = path.read_bytes(), 8, b""
    while at < len(data):
        n, kind = struct.unpack(">I4s", data[at : at + 8])
        if kind == b"IHDR":
            w, h, depth, colour = struct.unpack(">IIBB", data[at + 8 : at + 18])
            assert (depth, colour) == (8, 6), f"{path} is not 8-bit RGBA"
        elif kind == b"IDAT":
            body += data[at + 8 : at + 8 + n]
        at += 12 + n
    body, stride, rows, last = zlib.decompress(body), w * 4, [], bytearray(w * 4)
    for y in range(h):
        how, row = body[y * (stride + 1)], bytearray(body[y * (stride + 1) + 1 : (y + 1) * (stride + 1)])
        for i in range(stride):
            a, b, c = (row[i - 4] if i > 3 else 0), last[i], (last[i - 4] if i > 3 else 0)
            if how == 4:
                p = a + b - c
                a = min((abs(p - a), 0, a), (abs(p - b), 1, b), (abs(p - c), 2, c))[2]
            row[i] = (row[i] + (0, a, b, (a + b) // 2, a)[how]) & 255
        rows.append(row)
        last = row
    return w, rows


def scene_light(display):
    """Undo Sylva's tone curve."""
    y = min(display, 0.995) ** 2.2
    a, b = 2.43 * y - 2.51, 0.59 * y - 0.03
    return (-b - max(b * b - 0.56 * a * y, 0) ** 0.5) / (2 * a) / 0.92


CURVE = [scene_light(i / 1000) for i in range(1001)]
LUMA = (0.2126, 0.7152, 0.0722)


def measure(size, rows):
    """Height of the outline, coverage, and mean light, from rows of (coverage, light) pixels."""
    covered = [sum(a for a, _ in row) for row in rows]
    hit = [y for y, row in enumerate(rows) if max(a for a, _ in row) > 0.05]
    light = sum(a * l for row in rows for a, l in row)
    return (hit[-1] - hit[0]) / size if hit else 0.0, sum(covered) / size**2, light / max(sum(covered), 1e-9)


def ours(path):
    w, rows = png(path)

    def pixel(p):
        a = p[3] / 255
        return (a, sum(k * CURVE[round(min(c / p[3], 1) * 1000)] for k, c in zip(LUMA, p))) if a else (0.0, 0.0)

    return measure(w, [[pixel(row[i : i + 4]) for i in range(0, w * 4, 4)] for row in rows])


def theirs(path, big, size):
    """Unreal's scene colour, averaged down to the size of our picture. It keeps in alpha what the plant does NOT cover."""
    px, n = array.array("f", path.read_bytes()), big // size
    rows = []
    for y in range(size):
        row = []
        for x in range(size):
            a = l = 0.0
            for q in range(n * n):
                i = ((y * n + q // n) * big + x * n + q % n) * 4
                c = 1 - min(max(px[i + 3], 0.0), 1.0)
                a += c
                l += c * sum(k * v for k, v in zip(LUMA, px[i : i + 3]))
            row.append((a / n**2, l / a if a else 0.0))
        rows.append(row)
    return measure(size, rows)


def ready(folder):
    """Whether the folder can be checked; says so if not. None when there is nothing to run it with."""
    if not EDITOR.exists():
        print(f"IMPORT NOT RUN {folder.name}: no Unreal editor in {ROOT}")
        return True
    if not (folder / "reference/views.json").exists():
        print(f"IMPORT FAIL {folder.name}: no reference pictures; build with --reference")
        return False
    if " " in str(HERE):
        # The editor ends the command at an inner quote, so such a path cannot be handed over.
        print(f"IMPORT NOT RUN {folder.name}: the path of this script must not contain a space: {HERE}")
    return None


def run_editor(folders, log, more=None, each=lambda folder: None):
    """One editor for all folders. Calls `each` when a folder has its result. Returns why it was stopped, if it was. MINUTES count for each plant."""
    left = list(folders)
    for folder in left:
        (folder / "reference/unreal.json").unlink(missing_ok=True)
    env = os.environ | (more or {}) | {"SYLVA_PLANT": os.pathsep.join(str(f) for f in folders)}
    # Unreal's own empty scene, also where the project opens on a map of its own.
    args = [str(EDITOR), str(project()), "/Engine/Maps/Templates/OpenWorld", f'-ExecCmds=py {HERE / "check_import.py"}', "-RenderOffscreen", "-unattended", "-nosplash", "-nopause", "-stdout", "-FullStdOutLogOutput"]
    why = ""
    with open(log, "w") as out:
        run = subprocess.Popen(args, env=env, stdout=out, stderr=subprocess.STDOUT)
        end = time.time() + MINUTES * 60
        while left and not why:
            over = run.poll() is not None
            while left and (left[0] / "reference/unreal.json").exists():
                each(left.pop(0))
                end = time.time() + MINUTES * 60
            if over:
                break
            time.sleep(2)
            if time.time() > end:
                why = f"not finished after {MINUTES} minutes"
            elif free_gb() < FREE_GB:
                why = f"less than {FREE_GB} GB of disk left"
        try:
            run.wait(0 if why else 60)
        except subprocess.TimeoutExpired:
            run.kill()
        run.wait()
    return why or (f"the editor stopped early with code {run.returncode}" if left else "")


def height_slack(tall):
    """Share by which the height may differ: 1%, or a centimetre on plants under a metre."""
    return max(0.01, 0.01 / tall)


def grey(folder, log):
    """What Unreal draws in its grey stand-in material, because a material of the plant does not compile."""
    names = [line.split(".uasset")[0].rsplit("/", 1)[-1] for line in Path(log).read_text(errors="replace").splitlines() if "Failed to compile Material" in line]
    species = json.loads((folder / "manifest.json").read_text())["species_id"]
    return [f"material {n} does not compile" for n in sorted(set(names)) if n.startswith((f"MI_{species}_", "M_Sylva_"))]


def compare(folder, log=None):
    """Judges what the editor left in the folder, prints the line and writes the result back."""
    done = folder / "reference/unreal.json"
    r = json.loads(done.read_text())
    r["problems"] += grey(folder, log) if log else []
    doc, views = json.loads((folder / "reference/views.json").read_text()), []
    todo = [(folder / f"reference/unreal_{k}_{over}.f32", doc["size"] * over, doc["size"]) for k in range(len(doc["views"])) for over in r["over"]]
    with concurrent.futures.ProcessPoolExecutor(4) as pool:
        mine = pool.map(ours, [folder / "reference" / v["images"]["full"] for v in doc["views"]] if todo else [])
        got = list(pool.map(theirs, *zip(*todo))) if todo else []
        mine = list(mine)
    for raw, *_ in todo:
        raw.unlink()
    tall = json.loads((folder / "manifest.json").read_text())["height_m"]
    for k, a in enumerate(mine):
        b = got[2 * k : 2 * k + 2]
        # The height from the finer picture; the rest from the coarser one, where Nanite has to hold up.
        b = (b[1][0], *b[0][1:])
        views.append({"outline": b[0] / a[0], "coverage": b[1] / a[1], "light": [a[2], b[2]]})
        if abs(views[-1]["outline"] - 1) > height_slack(tall) or abs(views[-1]["coverage"] - 1) > 0.10:
            r["problems"].append(f"view {k} does not match")
    r["views"], r["pass"] = views, bool(views) and not r["problems"]
    done.write_text(json.dumps(r, indent=1))
    print(f"IMPORT {'PASS' if r['pass'] else 'FAIL'} {folder.name} in Unreal {r['engine']}: {r['instances']} parts placed, {r['capsules']} capsules; "
          + "; ".join(f"outline {v['outline']:.3f} coverage {v['coverage']:.3f}" for v in views) + "".join(f"; {p}" for p in r["problems"]))
    return r["pass"]


def check(folder):
    folder = Path(folder).resolve()
    answer = ready(folder)
    if answer is not None or " " in str(HERE):
        return answer
    log = folder / "reference/unreal.log"
    why = run_editor([folder], log)
    if (folder / "reference/unreal.json").exists():
        return compare(folder, log)
    if why.startswith("less than"):
        print(f"IMPORT NOT RUN {folder.name}: {why}")
    else:
        print(f"IMPORT FAIL {folder.name}: {why}; see {log}")
    return False


def look(folders):
    """Draws every plant and tells whether all its parts arrived."""
    folders = [f for f in (Path(f).resolve() for f in folders) if ready(f) is None]
    if not folders:
        return False
    good, begun, log = [], [time.time()], folders[0] / "reference/unreal.log"

    def each(folder):
        r = json.loads((folder / "reference/unreal.json").read_text())
        r["problems"] += grey(folder, log)
        good.append(not r["problems"])
        print(f"IMPORT {'DRAWN' if good[-1] else 'FAIL'} {folder.name}: {r['instances']} parts placed, {time.time() - begun[0]:.0f} s" + "".join(f"; {p}" for p in r["problems"]), flush=True)
        begun[0] = time.time()

    why = run_editor(folders, log, {"SYLVA_LOOK": "1"}, each)
    if why:
        print(f"IMPORT NOT RUN for {len(folders) - len(good)} plants: {why}")
    return not why and all(good)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--look"]:
        sys.exit(0 if look(sys.argv[2:]) else 1)
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    sys.exit(0 if all([check(f) for f in sys.argv[1:]]) else 1)
