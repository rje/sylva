"""Builds the project page into a folder: python3 site/build.py <pictures> <out>

<pictures> holds what `cargo run --profile quick -p sylva-verify --example cutouts` draws: raw/ (every species), parts/ (shared groups and props, for the part about nodes), agent/catalpa.png (a photo and a plant from `sylva compare`), scene/ (STYLE.png from `sylva scene scenes/meadow/meadow.toml --look STYLE`, real.png with the look `none`), looks/ (STYLE-PLANT.png from `sylva views PLANT --only plant --look STYLE`), big/ (trees for the opening
scene), var/ (seeds, ages, seasons) and engine/ (the birch in Sylva and in Unreal). Needs the Python packages markdown and pillow."""
import gzip, hashlib, html, json, pathlib, re, shutil, sys
from concurrent.futures import ThreadPoolExecutor
import markdown
from PIL import Image
import graph

ROOT = pathlib.Path(__file__).resolve().parent.parent
SITE, PICS, OUT = ROOT / "site", pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
REPO = "https://github.com/rje/sylva"
BLOB = REPO + "/blob/main/"
URL = "https://rje.github.io/sylva/"
FAMILIES = {"broadleaf": "Broadleaf trees", "conifer": "Conifers", "palm": "Palms", "fern": "Ferns", "shrub": "Shrubs", "vine": "Vines", "grass": "Grasses",
            "herbaceous": "Flowers and herbs", "succulent": "Succulents", "fungi": "Fungi, moss and lichen", "deadwood": "Deadwood", "rock": "Stones and cliffs", "coral": "Corals"}
# Not plants, though they stand among them.
thing = lambda p: p[3] in (FAMILIES["rock"], FAMILIES["coral"]) or p[0] == "driftwood"
# Where each plant stands in the opening scene, in metres from the middle: small ones in the centre, larger ones further out.
GROVE = {"amanita_mushroom": 0, "chanterelle_cluster": .33, "forest_moss_cushion": -.29, "echeveria_rosette": .52, "reindeer_lichen": -.6, "tank_bromeliad": .92, "bilberry": -1.25,
         "lavender": 1.6, "sword_fern": -2.7, "meadow_grass": 2.35, "sunflower": 3.1, "agave": 4.4, "common_reed": -4.6, "monstera": -6.3, "rhododendron": 7.1, "tree_fern": -9.7,
         "banana_plant": 11.2, "saguaro_cactus": -13.6, "prickly_pear": 16, "japanese_maple": 22, "yoshino_cherry": -21, "coconut_palm": 29, "english_oak": -36, "silver_birch": 37,
         "norway_spruce": 46, "stone_pine": -49, "silver_fir": -62, "weeping_willow": 58,
         "giant_sequoia": 78, "coast_redwood@seed=3": 95, "coast_redwood": 121, "giant_sequoia@seed=3": -82, "coast_redwood@seed=4": -100, "coast_redwood@seed=5": -128, "giant_sequoia@seed=2": 143}
# Trees behind the others. They would stand in the way of the small plants, so they appear as the view gets larger.
BEHIND = {"european_beech": -8, "scots_pine": 5, "black_alder": 14.5, "bald_cypress": -25, "date_palm": 24.5, "giant_bamboo": 52, "italian_cypress": 41.5, "fan_palm": 33.5, "douglas_fir": -114, "coast_redwood@seed=6": 108}
DOCS = [("guide", "docs/guide.md", "Guide"), ("agents", "docs/agents.md", "For AI agents"), ("photo", "docs/guide/photo.md", "Match a photo"), ("leaf", "docs/guide/leaf.md", "Make a leaf"),
        ("bark", "docs/guide/bark.md", "Make a bark"), ("looks", "docs/looks.md", "Art styles"), ("scene", "docs/guide/scene.md", "Draw a place"), ("blocks", "docs/blocks.md", "Every block"), ("fields", "docs/fields.md", "Recipe fields"), ("05-delivery-contract", "docs/05-delivery-contract.md", "Exported files"),
        ("06-interactive-studio-ui", "docs/06-interactive-studio-ui.md", "Studio"), ("08-performance", "docs/08-performance.md", "Performance"), ("changelog", "CHANGELOG.md", "Changelog")]


def sizes(folder):
    file = PICS / folder / "sizes.tsv"
    rows = [l.split("\t") for l in file.read_text().splitlines()] if file.exists() else []
    return {r[0]: (r[1], r[2], float(r[3]), int(r[4])) for r in rows}


def shrink(source, target, tall, wide, quality=82):
    """Saves a smaller copy unless it is there already."""
    if not target.exists() or target.stat().st_mtime < source.stat().st_mtime:
        target.parent.mkdir(parents=True, exist_ok=True)
        picture = Image.open(source)
        z = min(1, tall / picture.height, wide / picture.width)
        picture.resize((max(1, round(picture.width * z)), max(1, round(picture.height * z))), Image.LANCZOS).save(target.with_suffix(".part"), "WEBP", quality=quality, method=4)
        target.with_suffix(".part").replace(target)
    return Image.open(target).size


raw, big, var = sizes("raw"), sizes("big"), sizes("var")
plan = (ROOT / "docs/species-plan.md").read_text()
main60 = set(re.findall(r"\*\*([a-z_]+)\*\*", plan))
# Plants that do not exist. Nobody can tell how good they are, so they come last and stay off the first page.
invented = set(re.findall(r"[a-z]+(?:_[a-z]+)*", plan.split("| Fantasy and stylized |")[1].split("\n")[0]))
version = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
(OUT / "docs").mkdir(parents=True, exist_ok=True)

# The slow part, on several cores at once; the loop below then only reads the sizes.
with ThreadPoolExecutor(5) as pool:
    list(pool.map(lambda id: shrink(PICS / "raw" / f"{id}.png", OUT / "img/plants" / f"{id}.webp", *((640, 640) if id in main60 else (400, 400)), quality=80), raw))
plants = []
for id, (family, name, scale, ground) in raw.items():
    source = PICS / "raw" / f"{id}.png"
    w, h = Image.open(source).size
    shrink(source, OUT / "img/plants" / f"{id}.webp", *((640, 640) if id in main60 else (400, 400)), quality=80)
    common, latin = re.fullmatch(r"(.*?)(?: \((.*)\))?", name).groups()
    plants.append([id, common, latin or "", "Invented" if id in invented else FAMILIES[family], round((h - max(0, ground)) / scale, 2), round(w / scale, 2), 2 if id in invented else int(id in main60)])
plants.sort(key=lambda p: p[1])

grove = []
for id, x in (BEHIND | GROVE).items():
    folder, found = ("big", big) if id in big else ("raw", raw)
    if id not in found:
        continue
    _, name, scale, ground = found[id]
    source, file = PICS / folder / f"{id}.png", re.sub(r"[@=]", "-", id)
    w, h = Image.open(source).size
    pw, ph = shrink(source, OUT / "img/grove" / f"{file}.webp", 1100, 1100)
    # Roots and rims that reach toward the viewer stand below the line of the ground.
    grove.append({"id": file, "name": name.split(" (")[0], "x": x, "w": round(w / scale, 3), "h": round(h / scale, 3), "g": round(max(0, ground) / h, 3), "tall": round((h - max(0, ground)) / scale, 2), "pw": pw, "ph": ph, "back": int(id in BEHIND)})

rows = {}
for kind, id, cmd, items in [
    ("seed", "english_oak", "sylva build english_oak --seed 7", [(f"{s}", f"Seed {s}") for s in (4319, 21, 99, 7)]),
    ("age", "english_oak", "sylva build english_oak --age 0.3", [("0.3", "Age 0.3"), ("0.5", "0.5"), ("0.75", "0.75"), ("1.0", "1.0")]),
    ("season", "yoshino_cherry", "sylva build yoshino_cherry --season autumn", [(s, s.capitalize()) for s in ("spring", "summer", "autumn", "winter")])]:
    there = [(f"{id}@{kind}={v}", label) for v, label in items if f"{id}@{kind}={v}" in var]
    wide = {n: Image.open(PICS / "var" / f"{n}.png").width / var[n][2] for n, _ in there}
    out = []
    for n, label in there:
        file = re.sub(r"[@=.]", "-", n)
        shrink(PICS / "var" / f"{n}.png", OUT / "img/rows" / f"{file}.webp", 760, 620)
        out.append({"file": file, "label": label, "share": round(wide[n] / sum(wide.values()), 4)})
    rows[kind] = {"name": id.replace("_", " "), "cmd": cmd, "items": out}

for name in ("birch-sylva", "birch-unreal"):
    shrink(PICS / "engine" / f"{name}.png", OUT / "img" / f"{name}.webp", 1100, 900, 86)
for picture in sorted((PICS / "parts").glob("*.png")):
    shrink(picture, OUT / "img/parts" / f"{picture.stem}.webp", 640, 520, 84)
shrink(PICS / "agent/catalpa.png", OUT / "img/agent-catalpa.webp", 900, 1800, 84)
for picture in sorted((PICS / "scene").glob("*.png")):
    shrink(picture, OUT / "img/scene" / f"{picture.stem}.webp", 941, 1672, 84)
for picture in sorted((PICS / "looks").glob("*.png")):
    shrink(picture, OUT / "img/looks" / f"{picture.stem}.webp", 560, 560, 82)
icon = Image.open(PICS / "raw/amanita_mushroom.png")
icon.crop((int(icon.width * .24), 0, int(icon.width * .73), icon.height)).resize((96, 98), Image.LANCZOS).save(OUT / "img/icon.png")
if (PICS / "share.jpg").exists():
    shutil.copy(PICS / "share.jpg", OUT / "img/share.jpg")
else:
    print("no share.jpg: links to the page will show no picture")


def nav(up=""):
    return (f'<nav class="top" aria-label="Main"><a class="name" href="{up}index.html">Sylva</a><a href="{up}grow.html">Try it</a><a href="{up}plants.html">Plants</a><a href="{up}docs/guide.html">Guide</a>'
            f'<a href="{up}docs/agents.html">Agents</a><a href="{REPO}">GitHub</a></nav>')


def foot(up=""):
    return (f'<footer><div class="in"><span>Sylva {version}. Free under MIT or Apache 2.0.</span><a href="{up}docs/guide.html">Guide</a><a href="{up}docs/changelog.html">Changelog</a>'
            f'<a href="{REPO}/issues">Report a problem</a></div></footer>')


DIALOG = ('<dialog id="card" aria-labelledby="c-name"><div class="card"><div class="pic"><img id="c-img" alt=""></div><div class="t"><div><h3 id="c-name"></h3><em id="c-latin"></em></div>'
          '<dl><dt>Size</dt><dd id="c-size"></dd><dt>Group</dt><dd id="c-fam"></dd><dt>State</dt><dd id="c-state"></dd></dl><pre id="c-cmd"></pre>'
          '<div class="x"><a class="btn" id="c-grow">Grow it here</a><button type="button" id="c-copy">Copy command</button><button type="button" id="c-close">Close</button></div></div></div></dialog>')


def data(x):
    return json.dumps(x, ensure_ascii=False, separators=(",", ":")).replace("</", "<\\/")


OAK = ROOT / "recipes/english_oak.toml", ROOT / "recipes/shared"
tree, lines, treenodes, _ = graph.draw(*OAK, "The oak's graph", groups=("twig",))
twig, more, twignodes, _ = graph.draw(*OAK, "The graph of the oak's twig", inside="twig")
lines |= more
grown = re.search(r"^\[growth\]\n(?:.+\n)+", OAK[0].read_text(), re.M)[0]
wide = re.search(r'^wide = .+$', OAK[0].read_text(), re.M)[0]
sizes = graph.lit(re.sub(r"  +#.*", "", f"# how big it gets, in metres\n{grown}\n# what the nodes make of it\n[nodes]\n{wide}"))
words = {"sizes": sizes, "tree": tree, "twig": twig, "lines": data(lines), "first": lines["branches"], "treenodes": str(treenodes), "twignodes": str(twignodes), "nav": nav(), "foot": foot(), "dialog": DIALOG, "count": str(sum(1 for p in plants if not thing(p))), "things": str(sum(1 for p in plants if thing(p))), "rest": str(sum(1 for p in plants if not p[6] and not thing(p))), "best": str(sum(1 for p in plants if p[6] == 1)), "every": str(len(plants)), "version": version, "repo": REPO, "blob": BLOB, "site": URL,
         "grove": data(grove), "rows": data(rows), "plants": data(plants), "plants60": data([p for p in plants if p[6] == 1])}
for page in ("index.html", "plants.html", "grow.html"):
    (OUT / page).write_text(re.sub(r"\{\{(\w+)\}\}", lambda m: words[m[1]], (SITE / page).read_text()))
for file in ("style.css", "site.js", "grow.js", "grow-worker.js"):
    shutil.copy(SITE / file, OUT / file)
# Sylva itself for the page where plants grow, from tools/web.sh. Compressed here, as not every server does it.
(OUT / "sylva.wasm.gz").write_bytes(gzip.compress((ROOT / "target/web/wasm32-unknown-unknown/release/sylva_web.wasm").read_bytes(), 9, mtime=0))
fonts = "".join(f'@font-face{{font-family:"{n}";src:url(fonts/{f}.woff2) format("woff2");font-weight:{w};font-display:swap}}\n'
                for n, f, w in (("Schibsted Grotesk", "schibsted-grotesk", "400 800"), ("JetBrains Mono", "jetbrains-mono", "400 500")))
(OUT / "style.css").write_text(fonts + (OUT / "style.css").read_text())
shutil.copytree(SITE / "fonts", OUT / "fonts", dirs_exist_ok=True)
(OUT / ".nojekyll").touch()

pages = {path: f"{slug}.html" for slug, path, _ in DOCS}


def relink(m, source):
    """Points a link of the repository at a page here, or else at the file on GitHub."""
    target, _, part = m[2].partition("#")
    if re.match(r"[a-z]+:", m[2]) or not target:
        return m[0]
    path = (ROOT / source).parent.joinpath(target).resolve().relative_to(ROOT).as_posix()
    if not (ROOT / path).exists():
        sys.exit(f"{source}: no file {target}")
    return f'{m[1]}"{pages.get(path, BLOB + path)}{"#" + part if part else ""}"'


def slug(text, _):
    return re.sub(r"[^\w\- ]", "", text.lower()).replace(" ", "-")


for name, path, title in DOCS:
    md = markdown.Markdown(extensions=["tables", "fenced_code", "toc", "sane_lists"], extension_configs={"toc": {"slugify": slug}})
    text = (ROOT / path).read_text()
    text = re.sub(r"(?<=[^\n|])\n(\|)", r"\n\1", text)
    body = re.sub(r'((?:href|src)=)"([^"]+)"', lambda m: relink(m, path), md.convert(text))
    body = body.replace("<table>", '<div class="scroll"><table>').replace("</table>", "</table></div>")
    tokens = md.toc_tokens[0]["children"] if md.toc_tokens and len(md.toc_tokens) == 1 else md.toc_tokens
    toc = "".join(f'<a href="#{t["id"]}">{t["name"]}</a>' for t in tokens)
    side = "".join(f'<a href="{s}.html"{" aria-current=page" if s == name else ""}>{t}</a>' + (f'<div class="toc">{toc}</div>' if s == name else "") for s, _, t in DOCS)
    (OUT / "docs" / f"{name}.html").write_text(
        f'<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{html.escape(title)} | Sylva</title>'
        f'<link rel="icon" href="../img/icon.png"><link rel="stylesheet" href="../style.css"></head><body class="doc">{nav("../")}'
        f'<div class="paper"><aside class="side"><nav aria-label="Documents">{side}</nav></aside><article>{body}</article></div>{foot("../")}</body></html>')
total = sum(f.stat().st_size for f in OUT.rglob("*") if f.is_file())
print(f"{len(plants)} plants, {len(grove)} of {len(BEHIND | GROVE)} in the opening scene, {total / 1e6:.1f} MB in {OUT}")

# Browsers keep these for a while. A new address after each change keeps an old one from meeting a new page.
for file in ("style.css", "site.js", "grow.js", "grow-worker.js", "sylva.wasm.gz"):
    mark = hashlib.sha256((OUT / file).read_bytes()).hexdigest()[:8]
    for page in OUT.rglob("*.html"):
        page.write_text(re.sub(rf'((?:href|src|data-worker|data-sylva)="(?:\.\./)?{re.escape(file)})(?:\?\w+)?"', rf'\1?{mark}"', page.read_text()))
