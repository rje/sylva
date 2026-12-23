"""Downloads for species definitions, one at a time across all agents, at least a second apart per site.

fetch.py find "Fagus sylvatica bark" [n]     lists freely licensed Commons photos, ready to paste as [[photo]]
fetch.py category "Fagus sylvatica (bark)" [n]   the same from a Commons category; works when the search is overloaded
fetch.py get <url> <file>                    saves a file or page, prints its hash and, for a picture, its size
"""
import fcntl, hashlib, html, json, re, subprocess, sys, tempfile, time, urllib.error, urllib.parse, urllib.request
from pathlib import Path

LOCKS = Path(tempfile.gettempdir()) / "sylva_fetch"
FREE = re.compile(r"^(CC0|CC BY(-SA)? \d\.\d|Public domain)", re.I)
LIMIT = 30_000_000


def get(url):
    if not url.startswith("https://") and not url.startswith("http://"):
        sys.exit("only http and https")
    LOCKS.mkdir(parents=True, exist_ok=True)
    site = ".".join(urllib.parse.urlsplit(url).hostname.split(".")[-2:])
    for attempt in range(4):
        with open(LOCKS / site, "a+") as f:
            fcntl.flock(f, fcntl.LOCK_EX)
            f.seek(0)
            last = float(f.read() or 0)
            time.sleep(max(0.0, min(90.0, last + 1.0 - time.time())))
            pause = 0.0
            try:
                q = urllib.request.Request(url, headers={"User-Agent": "asset-browser/1.0"})
                with urllib.request.urlopen(q, timeout=40) as r:
                    return r.read(LIMIT)
            except urllib.error.HTTPError as e:
                if e.code not in (429, 503) or attempt == 3:
                    sys.exit(f"{e.code} from {site}")
                pause = 60.0
            except OSError as e:
                if attempt == 3:
                    sys.exit(f"{site}: {e}")
            finally:
                f.seek(0)
                f.truncate()
                f.write(str(time.time() + pause))
    sys.exit("gave up")


if len(sys.argv) >= 3 and sys.argv[1] in ("find", "category"):
    n = sys.argv[3] if len(sys.argv) > 3 else 12
    q = {"action": "query", "format": "json", "prop": "imageinfo", "iiprop": "url|extmetadata|size", "iiurlwidth": 1280}
    if sys.argv[1] == "find":
        q |= {"generator": "search", "gsrnamespace": 6, "gsrsearch": sys.argv[2] + " filetype:bitmap", "gsrlimit": n}
    else:
        q |= {"generator": "categorymembers", "gcmtype": "file", "gcmtitle": "Category:" + sys.argv[2], "gcmlimit": n}
    for attempt in range(6):
        d = json.loads(get("https://commons.wikimedia.org/w/api.php?" + urllib.parse.urlencode(q)))
        if "error" not in d:
            break
        time.sleep(5 + 5 * attempt)
    else:
        sys.exit(f"Commons says: {d['error'].get('info')}")
    pages = d.get("query", {}).get("pages", {})
    if not pages:
        sys.exit("nothing found")
    for p in sorted(pages.values(), key=lambda p: p.get("index", 0)):
        i = p["imageinfo"][0]
        m = {k: re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", str(v.get("value", ""))))).strip() for k, v in i.get("extmetadata", {}).items()}
        lic = m.get("LicenseShortName", "")
        if FREE.match(lic):
            print(f'page = {json.dumps(i["descriptionurl"], ensure_ascii=False)}\nfile = {json.dumps(i.get("thumburl") or i["url"], ensure_ascii=False)}\nlicense = {json.dumps(lic)}\nauthor = {json.dumps(m.get("Artist", "")[:80], ensure_ascii=False)}\n# says: {m.get("ImageDescription", "")[:200]}\n')
elif len(sys.argv) == 4 and sys.argv[1] == "get":
    data = get(sys.argv[2])
    out = Path(sys.argv[3])
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(data)
    size = ""
    if data[:3] == b"\xff\xd8\xff" or data[:4] == b"\x89PNG":
        said = subprocess.run(["sips", "-g", "pixelWidth", "-g", "pixelHeight", str(out)], capture_output=True, text=True).stdout
        size = " ".join(re.findall(r"pixel\w+: \d+", said))
    print(f"sha256 {hashlib.sha256(data).hexdigest()} {size} {len(data)} bytes")
else:
    sys.exit(__doc__)
