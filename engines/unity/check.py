#!/usr/bin/env python3
"""Imports plants into Unity 6 without a window and compares them with Sylva's own pictures.

    python3 engines/unity/check.py out/english_oak [more folders]

A folder comes from `sylva build <species> --gltf --reference`. Prints one IMPORT line per plant: PASS, FAIL, or NOT RUN when there is no usable editor.
Passes when every part and level arrives, the shaders compile, and in every view of LOD0 the outline is within 1%, coverage within 10%
and brightness within 15% of Sylva's, in full light and under the sky alone. LOD1 to LOD3 and the impostor are drawn and measured as large as LOD0, which they
never are in a game, and the full plant is one for close views: their numbers are printed, not judged. Look at reference/unity_*.png.
Exit code: 0 all passed, 1 one failed, 2 none failed but not all ran.
The project it uses is made in target/unity on first use. UNITY_EDITOR names another editor than the newest in /Applications/Unity/Hub/Editor.
"""

import array
import concurrent.futures
import importlib.util
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import time
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
PACKAGE = HERE / "com.sylva.plants"
PROJECT = HERE.parents[1] / "target/unity/SylvaCheck"
OLDEST = (6000, 4)  # As in package.json.
MINUTES = 30  # The first run imports all of URP.
FREE_GB = 5
LIMITS = {"outline": 0.01, "coverage": 0.10, "brightness": 0.15}
SYLVA_PART = {"lit": "", "sky": "_sky"}

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("sylva_unreal_check", HERE.parent / "unreal/check.py")
unreal = importlib.util.module_from_spec(spec)
spec.loader.exec_module(unreal)


class NotRun(Exception):
    pass


def version(path):
    return tuple(int(n) for n in re.findall(r"\d+", path))


def editor():
    if named := os.environ.get("UNITY_EDITOR"):
        found = Path(named)
        if not found.exists():
            raise NotRun(f"no Unity editor at {found}")
        return found
    hub = Path("/Applications/Unity/Hub/Editor")
    found = sorted(hub.glob("6000*/Unity.app/Contents/MacOS/Unity"), key=lambda p: version(p.parts[5]))
    if not found:
        raise NotRun("no Unity editor")
    if version(found[-1].parts[5])[:2] < OLDEST:
        raise NotRun(f"Unity {found[-1].parts[5]} is older than {OLDEST[0]}.{OLDEST[1]}")
    return found[-1]


def run(unity, method, log, env):
    """Runs one method in the editor. Returns why it did not get to its end, or nothing."""
    args = [str(unity), "-batchmode", "-projectPath", str(PROJECT), "-executeMethod", method, "-logFile", str(log)]
    job = subprocess.Popen(args + (["-quit"] if method.endswith("Prepare") else []), env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    end = time.time() + MINUTES * 60
    try:
        while job.poll() is None:
            time.sleep(2)
            if time.time() > end:
                return f"not finished after {MINUTES} minutes; see {log}"
            if shutil.disk_usage(PROJECT).free < FREE_GB * 1e9:
                raise NotRun(f"less than {FREE_GB} GB of disk left")
    finally:
        if job.poll() is None:
            job.kill()
            job.wait()
    text = log.read_text(errors="replace") if log.exists() else ""
    if job.returncode == 0:
        return ""
    if re.search(r"No valid Unity Editor license|No ULF license found|Failed to activate/update license", text):
        raise NotRun(f"Unity has no licence on this machine; see {log}")
    first = re.search(r"^.*(?:error CS\d+|Exception: |An error occurred while resolving packages).*$", text, re.M)
    return f"{first[0].strip() if first else f'the editor stopped with code {job.returncode}'}; see {log}"


def project(unity, log):
    """Brings our files in the project up to date, and sets it up if it is new."""
    ready = PROJECT / "ready"
    for a, b in ((PACKAGE, PROJECT / "Packages/com.sylva.plants"), (HERE / "check", PROJECT / "Assets/Editor")):
        shutil.rmtree(b, ignore_errors=True)
        shutil.copytree(a, b)
    # Everything else, URP too, comes in as a dependency of the package.
    (PROJECT / "Packages/manifest.json").write_text(json.dumps({"dependencies": {}}))
    if ready.exists() and ready.read_text() == str(unity):
        return ""
    why = run(unity, "SylvaCheck.Prepare", log, os.environ)
    if not why:
        ready.write_text(str(unity))
    return why


def theirs(path, size, picture=None):
    """Outline, coverage and light of a picture from SylvaCheck.cs. Writes it as Sylva would have, to look at."""
    px = array.array("f", path.read_bytes())
    if len(px) != size * size * 4:
        raise ValueError(f"{path} has the wrong size")
    rows, out = [], bytearray()
    for y in range(size):
        row = []
        out.append(0)
        for x in range(size):
            r, g, b, a = px[(y * size + x) * 4 : (y * size + x) * 4 + 4]
            a = min(max(a, 0.0), 1.0)
            row.append((a, sum(k * v for k, v in zip(unreal.LUMA, (r, g, b))) / a if a else 0.0))
            for v in (r, g, b):
                v = max(v / a, 0.0) * 0.92 if a else 0.0
                v = min((v * (2.51 * v + 0.03)) / (v * (2.43 * v + 0.59) + 0.14), 1.0) ** (1 / 2.2)
                out.append(round(255 * v * a))
            out.append(round(255 * a))
        rows.append(row)
    if picture:
        def chunk(kind, body):
            return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

        picture.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(bytes(out))) + chunk(b"IEND", b""))
    return unreal.measure(size, rows)


def ours(path):
    return unreal.ours(path)


def compare(folder, doc, kinds):
    """One entry per kind, view and light, with Unity's share of Sylva's numbers. The other levels stand beside LOD0's picture."""
    ref, jobs = folder / "reference", []
    for kind in kinds:
        for part, suffix in SYLVA_PART.items():
            for k, view in enumerate(doc["views"]):
                name = f"unity_{kind}_{part}_{k}"
                jobs.append((kind, part, k, ref / view["images"][("full" if kind == "full" else "levels") + suffix], ref / f"{name}.f32", ref / f"{name}.png"))
    with concurrent.futures.ProcessPoolExecutor(4) as pool:
        mine = pool.map(ours, [j[3] for j in jobs])
        got = pool.map(theirs, [j[4] for j in jobs], [doc["size"]] * len(jobs), [j[5] for j in jobs])
        found = []
        for (kind, part, k, *_), a, b in zip(jobs, mine, got):
            ratio = {n: y / x if x else 0.0 for n, x, y in zip(LIMITS, a, b)}
            found.append({"kind": kind, "light": part, "view": k, **ratio, "good": all(abs(ratio[n] - 1) <= most for n, most in LIMITS.items())})
    return found


def check(folder):
    folder = Path(folder).resolve()
    ref = folder / "reference"
    if not (folder / "manifest.json").exists():
        return False, "no manifest.json"
    unity = editor()
    if not (ref / "views.json").exists():
        return False, "no reference pictures; build with --reference"
    doc = json.loads((ref / "views.json").read_text())
    done, log = ref / "unity.json", ref / "unity.log"
    done.unlink(missing_ok=True)
    for old in ref.glob("unity_*"):
        old.unlink()
    PROJECT.mkdir(parents=True, exist_ok=True)
    why = project(unity, log) or run(unity, "SylvaCheck.Run", log, os.environ | {"SYLVA_PLANT": str(folder)})
    if why or not done.exists():
        return False, why or f"the editor wrote no result; see {log}"
    r = json.loads(done.read_text())
    r["views"] = compare(folder, doc, r["kinds"])
    for raw in ref.glob("unity_*.f32"):
        raw.unlink()
    judged = [v for v in r["views"] if v["kind"] == ("levels" if "levels" in r["kinds"] else "full")]
    r["problems"] += [f"{v['kind']} view {v['view']} ({v['light']}) does not match" for v in judged if not v["good"]]
    r["pass"] = bool(judged) and not r["problems"]
    done.write_text(json.dumps(r, indent=1))
    text = [f"Unity {r['engine']} on {r['device']}, {r['instances']} parts placed, {r['capsules']} capsules"]
    for kind in r["kinds"]:
        for n in LIMITS:
            worst = max((v[n] for v in r["views"] if v["kind"] == kind), key=lambda x: abs(x - 1))
            text.append(f"{kind} {n} {worst:.3f}")
    return r["pass"], "; ".join(text + r["problems"])


def main(folders):
    results = []
    for folder in folders:
        name = Path(folder).resolve().name
        try:
            good, text = check(folder)
            print(f"IMPORT {'PASS' if good else 'FAIL'} {name}: {text}", flush=True)
        except NotRun as why:
            good = None
            print(f"IMPORT NOT RUN {name}: {why}", flush=True)
        results.append(good)
    return 1 if False in results else 2 if None in results else 0


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    sys.exit(main(sys.argv[1:]))
