"""Checks species definitions: python3 tools/species/check.py [id ...]"""
import re, sys, tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PARTS = "trunk stem leaf leaflet needle frond flower fruit cone spine cap plume root tendril pad thallus".split()
FREE = re.compile(r"^(CC0|CC BY(-SA)? \d\.\d|Public domain)", re.I)


def check(path):
    bad = []
    say = lambda ok, text: ok or bad.append(text)
    try:
        d = tomllib.loads(path.read_text())
    except (OSError, tomllib.TOMLDecodeError) as e:
        return [str(e)]
    made_up = d.get("biome") == "fantasy"
    for k in ("species", "genus", "name", "habitat"):
        say(isinstance(d.get(k), str) and d[k].strip(), f"{k} is missing")
    say(d.get("biome") in ("temperate", "boreal", "dry", "tropical", "wetland", "garden", "fantasy"), "biome")
    say(d.get("layer") in ("canopy", "shrub", "ground"), "layer")
    say(isinstance(d.get("tree"), bool), "tree is not true or false")
    s = d.get("spacing_m", [])
    say(len(s) == 2 and 0 < s[0] <= s[1], "spacing_m")
    look = d.get("look", {})
    for k in ("habit", "branching", "bark", "leaves", "flowers_fruit", "seasons", "confused_with"):
        say(isinstance(look.get(k), str) and look[k].strip(), f"look.{k} is missing")
    say(3 <= len(look.get("recognise", [])) <= 5, "look.recognise needs 3 to 5 entries")
    build = d.get("build", {})
    say(build.get("closest") == "none" or (ROOT / "recipes" / f"{build.get('closest')}.toml").exists(), "build.closest is not a recipe")
    say(build.get("parts") and set(build["parts"]) <= set(PARTS), "build.parts has an unknown part")
    say(build.get("hard"), "build.hard is missing")
    photos = d.get("photo", [])
    shows = [p.get("shows") for p in photos]
    if not made_up:
        say(len(photos) >= 5, f"{len(photos)} photos, needs 5")
        for k in ["whole", "leaf"] + ["bark"] * bool(d.get("tree")):
            say(k in shows, f"no photo shows {k}")
    say(len({p.get("sha256") for p in photos}) == len(photos), "two photos are the same file")
    for i, p in enumerate(photos):
        for k in ("page", "file", "license", "author", "sha256", "width", "height", "note"):
            say(p.get(k), f"photo {i}: {k} is missing")
        say(p.get("shows") in ("whole", "bark", "leaf", "branching", "season", "detail"), f"photo {i}: shows")
        say(re.fullmatch(r"[0-9a-f]{64}", p.get("sha256", "")), f"photo {i}: sha256")
        say(FREE.match(p.get("license", "")), f"photo {i}: license {p.get('license')}")
    traits = d.get("trait", [])
    say(len(traits) >= 5, f"{len(traits)} traits, needs 5")
    say("height" in [t.get("name") for t in traits] or any("length" in t.get("name", "") for t in traits), "no height or length among the traits")
    for t in traits:
        n = t.get("name", "?")
        say(t.get("unit") in ("m", "deg", "count", "per_m", "ratio"), f"{n}: unit")
        lo, hi = t.get("min"), t.get("max")
        say(isinstance(lo, (int, float)) and isinstance(hi, (int, float)) and 0 <= lo < hi, f"{n}: min and max")
        say(t.get("source") == "brief" if made_up else str(t.get("source", "")).startswith("http"), f"{n}: source")
        say(len(t.get("quote", "")) > 10, f"{n}: quote")
    for f in d.get("surface", []):
        say(re.match(r"^(CC0|Public domain)", f.get("license", ""), re.I), "a surface is not CC0")
    return bad


ids = sys.argv[1:] or sorted(p.stem for p in (ROOT / "quality/species").glob("*.toml"))
failed = 0
for i in ids:
    bad = check(ROOT / "quality/species" / f"{i}.toml")
    failed += bool(bad)
    print(f"{i}: " + ("ok" if not bad else "; ".join(bad)))
print(f"{len(ids) - failed} of {len(ids)} ok")
sys.exit(1 if failed else 0)
