#!/usr/bin/env python3
"""Fills one Unreal 5.7 project with plants, ready to open: target/unreal/SylvaPlants.

    python3 engines/unreal/pack.py add --sylva target/release/sylva english_oak silver_birch
    python3 engines/unreal/pack.py add --sylva target/release/sylva all
    python3 engines/unreal/pack.py map

`add` takes built-in names, recipes, or `all` for every built-in plant, trees last. It exports the plant with 2K textures, imports it, measures it as check.py does, and deletes the export. The
project keeps what works and what is flawed; a plant that fails is taken out again. `map` puts all of them in rows on one map, tallest at the back, each
with its name, and makes it the map the project opens with. PLANTS.txt in the project has one line per plant, written after each:

    works    all parts, materials and Nanite meshes arrived, and the picture matches Sylva's within check.py's limits
    flawed   it arrived and can be used, but misses one of those; the line says which
    fails    no export, or no usable import

"no wind" means that the plant stands still: its export has no wind table.

A plant that is already in is skipped, so a stopped batch can be started again. `add` stops by itself when less than 13 GB of disk are free.
UE_ROOT names another editor than the one in /Users/Shared/Epic Games/UE_5.7.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import time

import check

PROJECT = check.PROJECT = check.PROJECT.with_name("SylvaPlants")
EXPORTS = PROJECT.with_name("SylvaPlants-exports")
CACHE = PROJECT.with_name("ddc")
OWN_CACHE = {name: str(CACHE) for name in ("UE-LocalDataCachePath", "UE_LocalDataCachePath")}  # The second is what Unreal reads on a Mac.
check.FREE_GB = 13
AT_ONCE = 6  # Exports that wait on the disk, and plants for one start of the editor.
TREES = ("broadleaf", "conifer")
RECORD, LIST = PROJECT / "plants.json", PROJECT / "PLANTS.txt"
CHECKOUT = check.HERE.parents[1]
MAP = "/Game/Plants"
MAP_MINUTES = 20


def megabytes(folder):
    return round(sum(f.stat().st_size for f in folder.rglob("*") if f.is_file()) / 1e6)


def record():
    return json.loads(RECORD.read_text()) if RECORD.exists() else {}


def head(sylva):
    """How to go on, for whoever opens the list."""
    me = f"python3 {check.HERE / 'pack.py'}"
    return ("Plants in this project. To add the ones that are missing, then renew the map (close the editor first; plants that are in are skipped):\n\n"
            f"    {me} add --sylva {sylva} all\n    {me} map\n\n")


def keep(plants, sylva):
    RECORD.write_text(json.dumps(plants, indent=1, sort_keys=True))
    order = ("works", "flawed", "fails")
    rows = sorted(plants.items(), key=lambda i: (order.index(i[1]["state"]), i[0]))
    lines = []
    for name, r in rows:
        still = r["state"] != "fails" and not (PROJECT / "Content/Sylva" / r["home"] / f"T_{r['plant']}_Wind.uasset").exists()
        notes = [r["why"], "1K textures" if r.get("textures") == 1024 else ""]
        lines.append(f"{r['state'] + (', no wind' if still else ''):16} {name:28} {'; '.join(n for n in notes if n)}".rstrip())
    LIST.write_text(head(sylva) + "\n".join(lines) + "\n")


def judge(result, tall):
    """The state, and the reason in words."""
    if result["engine"] == "":
        lines = [line for line in "\n".join(result["problems"]).strip().splitlines() if line.strip()]
        return "fails", lines[-1].strip() if lines else "the import stopped"
    why = [p for p in result["problems"] if not p.startswith("view ")]
    for what, limit, words in (("outline", check.height_slack(tall), "height"), ("coverage", 0.10, "covered area")):
        worst = max((v[what] for v in result["views"]), key=lambda x: abs(x - 1), default=1)
        if abs(worst - 1) > limit:
            why.append(f"{words} {worst:.2f} of Sylva's, allowed {1 - limit:.2f} to {1 + limit:.2f}")
    if not result["views"]:
        why.append("no picture to compare")
    return ("flawed", "; ".join(why)) if why else ("works", "")


def note(name, result, sylva):
    keep(record() | {name: result}, sylva)
    print(f"PLANT {result['state']} {name}: {result['why'] or 'all within limits'}; {result.get('mb', 0)} MB in the project, "
          f"export {result.get('export_mb', 0)} MB in {result.get('export_s', 0)} s, import {result.get('import_s', 0)} s", flush=True)


def export(sylva, name, species, textures):
    """The export's folder and what the manifest says, or why there is none. An export left over from a stopped batch is used again."""
    folder, start = EXPORTS / name, time.time()
    if not (folder / "complete").exists():
        shutil.rmtree(folder, ignore_errors=True)
        folder.mkdir(parents=True)
        run = subprocess.run([sylva, "build", species, "--tex-res", str(textures), "--gltf", "--reference", "--out", folder], cwd=CHECKOUT, capture_output=True, text=True)
        if run.returncode or not (folder / "manifest.json").exists():
            lines = (run.stderr or run.stdout).strip().splitlines()
            shutil.rmtree(folder, ignore_errors=True)
            return None, {"state": "fails", "why": f"export: {lines[-1] if lines else run.returncode}"}
        (folder / "complete").touch()
    m = json.loads((folder / "manifest.json").read_text())
    return folder, {"title": m["display_name"], "height": m["height_m"], "low": m["bounds_min"], "high": m["bounds_max"], "textures": textures,
                    "home": f"{m['species_id']}_{m['seed']}", "plant": m["species_id"], "export_mb": megabytes(folder), "export_s": round(time.time() - start)}


def enough():
    if check.free_gb() < check.FREE_GB:
        print(f"PACK STOPPED: less than {check.FREE_GB} GB of disk left", flush=True)
        return False
    return True


def every(sylva):
    """All built-in plants. Trees take longest, so they come last."""
    rows = [line.split("|") for line in subprocess.run([sylva, "list-species"], capture_output=True, text=True, check=True).stdout.splitlines() if line.count("|") >= 2]
    return [r[0].strip() for r in sorted(rows, key=lambda r: r[1].strip() in TREES)]


def add(sylva, wanted, textures, minutes, again):
    end = time.time() + minutes * 60
    if wanted == ["all"]:
        wanted = every(sylva)
    have = {} if again else record()
    left = [w for w in wanted if have.get(os.path.basename(w).removesuffix(".toml"), {}).get("state") not in ("works", "flawed")]
    check.project()
    if not check.EDITOR.exists():
        sys.exit(f"PACK NOT RUN: no Unreal editor in {check.ROOT}")
    if " " in str(check.HERE):
        sys.exit(f"PACK NOT RUN: the path of this script must not contain a space: {check.HERE}")
    # Unreal's cache only saves time, minutes at each start; what the project needs is in the project.
    if CACHE.exists() and check.free_gb() < check.FREE_GB + 2:
        shutil.rmtree(CACHE)
    CACHE.mkdir(parents=True, exist_ok=True)
    while left and time.time() < end and enough():
        left = left[some_plants(sylva, left[:AT_ONCE], textures, end):]
    print(f"PACK {len(left)} not tried; Unreal's cache {megabytes(CACHE)} MB, free disk {check.free_gb():.1f} GB", flush=True)


def some_plants(sylva, wanted, textures, end):
    """Exports plants until `end`, then imports them. Returns how many were tried."""
    todo, tried = [], 0
    for species in wanted:
        name = os.path.basename(species).removesuffix(".toml")
        if time.time() > end or not enough():
            break
        tried += 1
        folder, about = export(sylva, name, species, textures)
        if folder:
            todo.append((name, folder, about))
        else:
            note(name, about, sylva)
    clock = [time.time()]

    def arrived(folder):
        name, _, about = next(t for t in todo if t[1] == folder)
        check.compare(folder)
        about["state"], about["why"] = judge(json.loads((folder / "reference/unreal.json").read_text()), about["height"])
        home = PROJECT / "Content/Sylva" / about["home"]
        if about["state"] != "fails" and not (home / f"BP_{about['plant']}.uasset").exists():
            about["state"], about["why"] = "fails", "nothing was saved in the project"
        if about["state"] == "fails":
            shutil.rmtree(home, ignore_errors=True)
        else:
            about["mb"] = megabytes(home)
        if (folder / "reference/unreal.png").exists():
            (EXPORTS / "pictures").mkdir(exist_ok=True)
            shutil.copy(folder / "reference/unreal.png", EXPORTS / "pictures" / f"{name}.png")
        about["import_s"], clock[0] = round(time.time() - clock[0]), time.time()
        note(name, about, sylva)
        shutil.rmtree(folder)
        todo.remove((name, folder, about))

    # The editor starts again only when a plant brought it down.
    while todo and enough():
        clock[0] = time.time()
        why = check.run_editor([folder for _, folder, _ in todo], EXPORTS / "import.log", OWN_CACHE, arrived)
        if why.startswith("less than"):
            break
        if why:
            name, folder, about = todo.pop(0)
            shutil.copy(EXPORTS / "import.log", EXPORTS / f"{name}.log")
            shutil.rmtree(PROJECT / "Content/Sylva" / about["home"], ignore_errors=True)
            shutil.rmtree(folder)
            note(name, about | {"state": "fails", "why": why}, sylva)
    return tried


def build_map():
    plants = {n: r for n, r in record().items() if r["state"] in ("works", "flawed")}
    done = EXPORTS / "map.json"
    EXPORTS.mkdir(parents=True, exist_ok=True)
    done.unlink(missing_ok=True)
    env = os.environ | OWN_CACHE | {"SYLVA_PLANTS": str(RECORD), "SYLVA_MAP": MAP, "SYLVA_DONE": str(done)}
    args = [str(check.EDITOR), str(check.project()), f'-ExecCmds=py {check.HERE / "pack_map.py"}', "-RenderOffscreen", "-unattended", "-nosplash", "-nopause", "-stdout", "-FullStdOutLogOutput"]
    with open(EXPORTS / "map.log", "w") as log:
        try:
            subprocess.run(args, env=env, stdout=log, stderr=subprocess.STDOUT, timeout=MAP_MINUTES * 60)
        except subprocess.TimeoutExpired:
            pass
    result = json.loads(done.read_text()) if done.exists() else {"problem": f"the editor stopped early; see {log.name}"}
    if "problem" in result:
        sys.exit(f"MAP FAIL {result['problem']}")
    settings = PROJECT / "Config/DefaultEngine.ini"
    text = settings.read_text()
    if "EditorStartupMap" not in text:
        settings.write_text(text + f"\n[/Script/EngineSettings.GameMapsSettings]\nEditorStartupMap={MAP}\nGameDefaultMap={MAP}\n")
    print(f"MAP {result['placed']} of {len(plants)} plants placed in {PROJECT}")


if __name__ == "__main__":
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    todo = ask.add_subparsers(dest="todo", required=True)
    more = todo.add_parser("add")
    more.add_argument("--sylva", default=str(CHECKOUT / "target/release/sylva"))
    more.add_argument("species", nargs="+")
    todo.add_parser("map")
    more.add_argument("--textures", type=int, choices=(1024, 2048), default=2048)
    more.add_argument("--minutes", type=float, default=1e6, help="start no further group of plants after this time")
    more.add_argument("--again", action="store_true", help="also plants that are in the project already")
    asked = ask.parse_args()
    if asked.todo == "map":
        build_map()
    else:
        add(os.path.abspath(asked.sylva), asked.species, asked.textures, asked.minutes, asked.again)
