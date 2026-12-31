"""Draws the graph of a recipe as SVG for the project page, and cuts the recipe's text into the lines of each node."""
import html, re, tomllib

W, H, GAP, DROP = 124, 46, 16, 34
KINDS = {"points": "places", "line": "lines", "curve": "lines", "grow": "lines", "sweep": "skin", "sheet": "skin", "revolve": "skin", "displace": "skin", "paint": "skin", "copy": "join", "merge": "join"}


def wires(node, shared):
    """The nodes that a node reads, in the order they are written. A shared group reads what it uses and does not define."""
    if "shared" in node:
        group = tomllib.loads((shared / f"{node['shared']}.toml").read_text())
        inside = [w for n in group.values() if isinstance(n, dict) for w in wires(n, shared)]
        return [w for w in dict.fromkeys(inside) if w not in group]
    flat = [x for v in node.values() for x in (v if isinstance(v, list) else [v]) if isinstance(x, str)]
    return list(dict.fromkeys(x[1:] for x in flat if re.fullmatch(r"@\w+", x)))


def texts(source):
    """The text of each table, with the comment above it."""
    out, name, held = {}, None, []
    for line in source.splitlines():
        if m := re.fullmatch(r"\[nodes\.([\w.]+)\]\s*(#.*)?", line):
            name = m[1]
            out[name], held = held + [line], []
        elif line.startswith("["):
            name, held = None, []
        elif line.startswith("#"):
            held.append(line)
        elif name:
            out[name] += held + [line]
            held = []
    return {k: "\n".join(v).strip() for k, v in out.items()}


def lit(text):
    """The text as HTML: comments, values and wires stand out."""
    def line(s):
        if s.startswith("#"):
            return f"<s>{html.escape(s)}</s>"
        parts = re.split(r'("[^"]*"|(?<![\w"])-?\d+(?:\.\d+)?(?![\w"]))', s)
        return "".join(p if not p else (f'<i>{html.escape(p)}</i>' if p.startswith('"@') else f"<b>{html.escape(p)}</b>") if k % 2 else html.escape(p, quote=False) for k, p in enumerate(parts))
    return "\n".join(line(s) for s in text.split("\n"))


def place(nodes, edges):
    """Rows from top to bottom, each node just above the first that reads it. Long wires get a place of their own in every row they pass."""
    row = {}
    def depth(n):
        if n not in row:
            row[n] = 1 + max((depth(a) for a, b in edges if b == n), default=-1)
        return row[n]
    for n in nodes:
        depth(n)
    for n in sorted(nodes, key=lambda n: -row[n]):
        if below := [row[b] for a, b in edges if a == n]:
            if not any(b == n for _, b in edges):
                row[n] = min(below) - 1
    rows, links, paths = [[] for _ in range(max(row.values()) + 1)], [], {}
    for n in nodes:
        rows[row[n]].append(n)
    for a, b in edges:
        path = [a] + [(a, b, r) for r in range(row[a] + 1, row[b])] + [b]
        for p in path[1:-1]:
            rows[p[2]].append(p)
        links += zip(path, path[1:])
        paths[a, b] = path
    near = lambda n: [a for a, b in links if b == n] + [b for a, b in links if a == n]
    wide = lambda n: W if isinstance(n, str) else 14
    def crossings():
        total = 0
        for r in range(len(rows) - 1):
            at = [(rows[r].index(a), rows[r + 1].index(b)) for a, b in links if a in rows[r]]
            total += sum((a - c) * (b - d) < 0 for i, (a, b) in enumerate(at) for c, d in at[i + 1:])
        return total
    best, kept = crossings(), [list(r) for r in rows]
    for turn in range(24):
        for r in (range(1, len(rows)) if turn % 2 == 0 else range(len(rows) - 2, -1, -1)):
            other = rows[r - 1 if turn % 2 == 0 else r + 1]
            mean = {n: (lambda at: sum(at) / len(at) if at else rows[r].index(n))([other.index(m) for m in near(n) if m in other]) for n in rows[r]}
            rows[r].sort(key=mean.get)
        if crossings() < best:
            best, kept = crossings(), [list(r) for r in rows]
    rows = kept
    x = {n: k * (W + GAP) for r in rows for k, n in enumerate(r)}
    for _ in range(200):
        for r in rows:
            want = {n: (lambda at: sum(at) / len(at) if at else x[n])([x[m] for m in near(n)]) for n in r}
            for n in r:
                x[n] += 0.5 * (want[n] - x[n])
            for _ in range(8):
                for a, b in zip(r, r[1:]):
                    lack = (wide(a) + wide(b)) / 2 + GAP - (x[b] - x[a])
                    if lack > 0:
                        x[a] -= lack / 2
                        x[b] += lack / 2
    left = min(x[n] - wide(n) / 2 for n in x)
    return {n: (x[n] - left + 4, k * (H + DROP) + 4) for k, r in enumerate(rows) for n in r}, paths


def draw(path, shared, title, inside="", groups=()):
    """One graph of a recipe: the SVG, and the lines of each node as HTML."""
    source = path.read_text()
    table, text = tomllib.loads(source)["nodes"], texts(source)
    top, prefix = table, ""
    if inside:
        table, prefix = table[inside], inside + "."
    nodes = {k: v for k, v in table.items() if isinstance(v, dict) and ("op" in v or "shared" in v or k in groups)}
    edges = [(a, b) for b, v in nodes.items() if b not in groups for a in wires(v, shared) if a in nodes]
    # Only what ends up in the plant.
    used, todo = set(), ["out"]
    while todo:
        n = todo.pop()
        if n not in used:
            used.add(n)
            todo += [a for a, b in edges if b == n]
    nodes, edges = {k: v for k, v in nodes.items() if k in used}, [e for e in edges if e[1] in used]
    at, paths = place(list(nodes), edges)
    wide, tall = max(x for n, (x, _) in at.items() if isinstance(n, str)) + W / 2 + 4, max(y for _, y in at.values()) + H + 4
    out = [f'<svg viewBox="0 0 {wide:.0f} {tall:.0f}" style="--w:{wide:.0f}px" role="group" aria-label="{html.escape(title)}">']
    for (a, b), way in paths.items():
        (x, y), d = at[way[0]], ""
        y += H
        d = f"M{x:.0f} {y:.0f}"
        for n in way[1:]:
            u, v = at[n]
            d += f"C{x:.0f} {y + DROP * .55:.0f} {u:.0f} {v - DROP * .55:.0f} {u:.0f} {v:.0f}"
            x, y = u, v
            if not isinstance(n, str):
                y = v + H
                d += f"V{y:.0f}"
        out.append(f'<path class="wire" data-a="{a}" data-b="{b}" d="{d}"/>')
    said = {}
    for n, v in nodes.items():
        x, y = at[n]
        if n in groups:
            kind, does = "group", f"{sum(isinstance(k, dict) for k in v.values())} nodes"
        elif "shared" in v:
            kind, does = "skin", "shared group"
        else:
            kind, does = KINDS.get(v["op"], "skin"), v["op"]
        name = "the plant" if n == "out" and not inside else "the twig" if n == "out" else n.replace("_", " ").strip()
        out.append(f'<g class="node {kind}" data-n="{prefix}{n}" data-s="{n}" tabindex="0" role="button" aria-label="{name}, {does}" transform="translate({x - W / 2:.0f} {y:.0f})">'
                   f'<rect width="{W}" height="{H}" rx="9"/><rect class="mark" width="6" height="{H - 18}" x="9" y="9" rx="3"/><text x="24" y="20">{name}</text><text class="op" x="24" y="37">{does}</text></g>')
        block = [k for k in text if k == prefix + n or n not in groups and k.startswith(prefix + n + ".")]
        said[prefix + n] = lit("\n\n".join(text[k] for k in block))
    return "".join(out) + "</svg>", said, len(nodes), sum(1 for k in top if isinstance(top[k], dict))
