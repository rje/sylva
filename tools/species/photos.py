#!/usr/bin/env python3
"""Do the photos carry the license we wrote down, and does their site name the same plant? Asks iNaturalist and Wikimedia Commons in batches.

    python3 -I tools/species/photos.py [id ...]

Prints one line for each photo that does not agree. Photos on other sites are counted, not checked.
"""
import collections, json, re, subprocess, sys, time, tomllib, urllib.parse
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
# The sites' newer names for plants that the definitions call by the older one.
ALSO = {"Spartina alterniflora": "Sporobolus alterniflorus", "Ammophila arenaria": "Calamagrostis arenaria", "Anemone nemorosa": "Anemonoides nemorosa", "Chamaenerion angustifolium": "Epilobium angustifolium", "Echinocactus grusonii": "Kroenleinia grusonii", "Mespilus germanica": "Crataegus germanica", "Dypsis lutescens": "Chrysalidocarpus lutescens", "Dracaena trifasciata": "Sansevieria trifasciata"}
FREE = re.compile(r"cc0|public domain|pdm|cc[ -]by(?:[ -]sa)?(?![ -]n)", re.I)


def ask(url):
    for wait in (0, 5, 20):
        time.sleep(wait)
        done = subprocess.run(["curl", "-sSfL", "--max-time", "60", "-A", "asset-browser/1.0", "--", url], capture_output=True)
        if done.returncode == 0:
            return json.loads(done.stdout)
    sys.exit(f"no answer: {url[:120]} {done.stderr.decode()[:200]}")


def same(a, b):
    """Licenses without their version: the sites do not always give one."""
    short = lambda s: re.sub(r"[^a-z0]", "", re.sub(r"\d\.\d.*", "", s.lower().replace("public domain", "cc0").replace("pdm", "cc0")))
    return short(a) == short(b)


def plant(name):
    """Genus and species, without the sign of a hybrid."""
    return " ".join([w for w in name.split() if w not in ("×", "x")][:2])


files = [ROOT / f"quality/species/{i}.toml" for i in sys.argv[1:]] or sorted((ROOT / "quality/species").glob("*.toml"))
inat, commons, count = collections.defaultdict(list), collections.defaultdict(list), collections.Counter()
for f in files:
    d = tomllib.loads(f.read_text())
    for p in d.get("photo", []):
        row = (f.stem, d["species"], p)
        if not FREE.search(p["license"]) or re.search(r"nc|nd", p["license"].lower().replace("and", "")):
            print(f"NOT FREE {f.stem}: {p['license']} {p['page']}")
        if m := re.search(r"inaturalist\.org/observations/(\d+)", p["page"]):
            inat[m[1]].append(row)
        elif m := re.search(r"commons\.wikimedia\.org/wiki/(File:[^?#]+)", p["page"]):
            commons[urllib.parse.unquote(m[1]).replace("_", " ")].append(row)
        else:
            count["other site"] += 1

ids = list(inat)
for i in range(0, len(ids), 100):
    got = {str(o["id"]): o for o in ask("https://api.inaturalist.org/v1/observations?per_page=200&id=" + ",".join(ids[i : i + 100]))["results"]}
    for k in ids[i : i + 100]:
        for who, species, p in inat[k]:
            o = got.get(k)
            number = re.search(r"/photos/(\d+)/", p["file"])
            pic = next((q for q in (o or {}).get("photos", []) if number and str(q["id"]) == number[1]), None)
            taxon = ((o or {}).get("taxon") or {}).get("name", "")
            wrong = []
            if not o:
                wrong.append("observation is gone")
            elif not pic:
                wrong.append("photo is not in this observation")
            elif not pic.get("license_code") or not same(pic["license_code"], p["license"]):
                wrong.append(f"license there is {pic.get('license_code')}, here {p['license']}")
            if o and species != "invented" and plant(taxon) not in (plant(species), ALSO.get(plant(species))):
                wrong.append(f"named {taxon} there, {species} here")
            count["iNaturalist, wrong" if wrong else "iNaturalist, agrees"] += 1
            if wrong:
                print(f"{who}: {'; '.join(wrong)} {p['page']}")
    time.sleep(1.5)

names = list(commons)
for i in range(0, len(names), 40):
    q = ask("https://commons.wikimedia.org/w/api.php?action=query&format=json&prop=imageinfo%7Ccategories&cllimit=500&iiprop=extmetadata&iiextmetadatafilter=LicenseShortName%7CObjectName%7CImageDescription&titles=" + urllib.parse.quote("|".join(names[i : i + 40])))["query"]
    turn = {n["from"]: n["to"] for n in q.get("normalized", [])}
    got = {v["title"]: v for v in q["pages"].values()}
    for k in names[i : i + 40]:
        page = got.get(turn.get(k, k), {})
        meta = (page.get("imageinfo") or [{}])[0].get("extmetadata", {})
        there = meta.get("LicenseShortName", {}).get("value", "")
        about = " ".join([k, *(c["title"] for c in page.get("categories", [])), *(m.get("value", "") for m in meta.values())]).lower()
        for who, species, p in commons[k]:
            wrong = []
            if not there:
                wrong.append("no such file, or no license on it")
            elif not same(there, p["license"]):
                wrong.append(f"license there is {there}, here {p['license']}")
            if there and species != "invented" and not any(n.split()[0].lower() in about for n in (species, ALSO.get(plant(species), species))):
                wrong.append(f"its page does not mention {species.split()[0]}")
            count["Commons, wrong" if wrong else "Commons, agrees"] += 1
            if wrong:
                print(f"{who}: {'; '.join(wrong)} {p['page']}")
    time.sleep(1.5)
print(dict(count))
