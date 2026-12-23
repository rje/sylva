#!/usr/bin/env python3
"""Do the sources really say it? Fetches every page a trait quotes and looks for the quote and for the numbers of the range.

    python3 -I tools/species/audit.py <page cache> [id ...]

FOUND   the quoted words stand on the page
NUMBERS the words differ, but both ends of the range (or converted from ft, in, cm, mm) are there
MISSING the page loads but has neither
UNREAD  the page could not be read here: refused, gone, or no text in it
Only MISSING and UNREAD need a person or an agent to look. Pages are kept in the cache, so a second run is quick.
"""
import collections, concurrent.futures, hashlib, html, re, subprocess, sys, threading, time, tomllib, unicodedata
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
UNITS = {"m": [1, 100, 1000, 3.28084, 39.3701], "deg": [1], "count": [1], "ratio": [1, 100], "per_m": [1, 0.01, 0.1]}


def plain(text):
    text = html.unescape(re.sub(r"(?is)<(script|style)\b.*?</\1>|<[^>]+>", " ", text))
    text = text.translate(str.maketrans("–—−‐‑’‘“”×", "-----''\"\"x")).replace("\u00ad", "")
    for sign in set(re.findall("[¼-¾⅐-⅞]", text)):
        text = text.replace(sign, " " + unicodedata.normalize("NFKC", sign))
    # 2 1/2, also when a page prints it as 21/2 with a small 1/2.
    text = re.sub(r"(?<![\d.])(\d+)??\s*(\d)\s*[/⁄]\s*([2-8])(?![\d.])", lambda m: f"{int(m[1] or 0) + int(m[2]) / int(m[3]):.3g}", text)
    return re.sub(r"\s+", " ", text).lower()


def words(text):
    return re.findall(r"[a-z]+|\d+(?:[.,]\d+)?", plain(text))


def read(url, cache):
    kept = cache / (hashlib.sha256(url.encode()).hexdigest()[:20] + ".txt")
    if kept.exists():
        return kept.read_text()
    raw = kept.with_suffix(".raw")
    subprocess.run(["curl", "-sSfL", "--compressed", "--max-time", "25", "--max-filesize", "30000000", "-A", "asset-browser/1.0", "-o", str(raw), "--", url], capture_output=True)
    data = raw.read_bytes() if raw.exists() else b""
    if data[:4] == b"%PDF":
        done = subprocess.run(["pdftotext", "-q", str(raw), "-"], capture_output=True) if subprocess.run(["which", "pdftotext"], capture_output=True).returncode == 0 else None
        text = plain(done.stdout.decode("utf-8", "replace")) if done else ""
    else:
        text = plain(data.decode("utf-8", "replace"))
    raw.unlink(missing_ok=True)
    if len(text) > 400:
        kept.write_text(text)
    return text


def quoted(quote, page):
    """The longest run of the quote's words that the page holds, as a share of the longest part in quotation marks, or of all of it."""
    have = " " + " ".join(words(page)) + " "
    parts = re.findall(r'["“]([^"”]{12,})["”]', quote) or re.split(r"\.\.\.|…|[;()]", quote)
    best = 0.0
    for part in parts:
        w = words(part)
        if len(w) < 4:
            continue
        run = max((n for i in range(len(w)) for n in range(len(w) - i, 0, -1) if " " + " ".join(w[i : i + n]) + " " in have), default=0)
        best = max(best, run / len(w))
    return best


def sources(t):
    """The page of a trait, and any others its quote names with their own words: [Also https://...: "..."]."""
    more = re.findall(r"https?://[^\s\"\]]+?(?=[:;,]?(?:[\s\"\]]|$))", t["quote"])
    return list(dict.fromkeys([t["source"], *more]))


def has(value, unit, page):
    found = [float(n.replace(",", ".")) for n in re.findall(r"\d+(?:[.,]\d+)?", page)]
    return any(abs(n - value * k) <= max(0.02 * value * k, 1e-9) for k in UNITS.get(unit, [1]) for n in found)


def main():
    cache = Path(sys.argv[1])
    cache.mkdir(parents=True, exist_ok=True)
    files = [ROOT / f"quality/species/{i}.toml" for i in sys.argv[2:]] or sorted((ROOT / "quality/species").glob("*.toml"))
    traits = [(f.stem, t) for f in files for t in tomllib.loads(f.read_text()).get("trait", []) if t["source"].startswith("http")]
    hosts = collections.defaultdict(list)
    for url in dict.fromkeys(u for _, t in traits for u in sources(t)):
        hosts[url.split("/")[2]].append(url)
    pages, lock = {}, threading.Lock()

    def visit(urls):
        # One page at a time from each site, with a pause.
        for url in urls:
            text = read(url, cache)
            with lock:
                pages[url] = text
            time.sleep(1.0)

    with concurrent.futures.ThreadPoolExecutor(12) as pool:
        list(pool.map(visit, hosts.values()))
    count = collections.Counter()
    for who, t in traits:
        # What stands before the first note is quoted from the main page. Ends of the range may come from any of the pages.
        main, page = pages[t["source"]], " ".join(pages[u] for u in sources(t))
        share = quoted(re.split(r"\[(?:Also|Note|max|min|converted)|\(converted", t["quote"])[0], main) if len(main) > 400 else 0.0
        ends = [has(t[k], t["unit"], page) for k in ("min", "max")]
        kind = "UNREAD" if len(main) <= 400 else "FOUND" if share >= 0.7 else "NUMBERS" if all(ends) else "MISSING"
        count[kind] += 1
        if kind in ("MISSING", "UNREAD"):
            print(f"{kind} {who} {t['name']} {t['min']}..{t['max']} {t['unit']} words {share:.0%} ends {ends} {t['source']}\n    {t['quote'][:220]}")
    print(dict(count))


main()
