#!/usr/bin/env python3
"""Turns CC0 scans into the surfaces Sylva grows on its plants.

    python3 tools/surfaces/prepare.py <folder with downloads> [name…]

Sources and licenses are in quality/SOURCES.md. The results in crates/sylva-mesh/surfaces are committed, so this is only
needed to add or change a surface. Two kinds:

bark    a square metre that tiles, joined from strips of the scan along its own furrows: colour, normal, height
leaves  single leaves, trimmed and packed side by side: colour relative to each leaf's average, normal, and a light mesh
        whose outline is traced from the scan
"""
import sys
from itertools import chain
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parents[2] / "crates/sylva-mesh/surfaces"
SIZE = 2048


def load(path, size=None):
    im = Image.open(path)
    im = im.convert("RGB")
    if size:
        im = im.resize(size, Image.LANCZOS)
    return np.asarray(im).astype(np.float32) / 255.0


def save(a, path, quality=88):
    Image.fromarray((np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)).save(path, quality=quality, subsampling=0)


linear = lambda c: np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
display = lambda c: np.where(c <= 0.0031308, c * 12.92, 1.055 * np.clip(c, 0, None) ** (1 / 2.4) - 0.055)


# ---------------------------------------------------------------------------------------------------- bark

def cheapest_path(cost):
    """Column of the cheapest top-to-bottom path that also closes on itself, so the join tiles upward."""
    h, w = cost.shape
    best = None
    for start in np.argsort(cost[0])[:24]:
        total = np.full(w, np.inf, np.float32)
        total[start] = cost[0, start]
        came = np.zeros((h, w), np.int16)
        for y in range(1, h):
            near = np.stack([np.roll(total, 1), total, np.roll(total, -1)])
            near[0, 0] = near[2, -1] = np.inf
            pick = near.argmin(0)
            came[y] = pick - 1
            total = near[pick, np.arange(w)] + cost[y]
        lo, hi = max(start - 1, 0), min(start + 2, w)
        end = lo + int(total[lo:hi].argmin())
        if best is None or total[end] < best[0]:
            path = np.empty(h, np.int32)
            x = end
            for y in range(h - 1, -1, -1):
                path[y] = x
                x += came[y, x]
            best = (total[end], path)
    return best[1]


def bark(name, color, normal, height, metres, hue=1.0):
    """`metres` is the width of the scan in reality. Strips of it are laid side by side, each shifted up the trunk.
    `hue` is how much of its variation in colour, apart from light and dark, is kept."""
    ppm = SIZE
    src_w = Image.open(color).size
    w = round(metres * ppm)
    h = round(w * src_w[1] / src_w[0])
    h = max(1, round(h / SIZE)) * SIZE if h > SIZE * 0.75 else SIZE // max(1, round(SIZE / h))
    maps = [load(color, (w, h)), load(normal, (w, h)), load(height, (w, h))]
    reps = -(-SIZE // h)
    maps = [np.tile(m, (reps, 1, 1))[:SIZE] if SIZE % h == 0 else m[:SIZE] for m in maps]
    n = max(1, round(SIZE / w))
    lap = SIZE // 9
    step = SIZE // n
    # Every strip is the scan, moved along the trunk and turned over sideways every other time.
    def strip(m, i, flip_x=False):
        m = np.roll(m, round(i * 0.381966 * SIZE), 0)
        if i % 2:
            m = m[:, ::-1].copy()
            if flip_x:
                m[..., 0] = 1 - m[..., 0]
        cols = np.arange(-lap // 2, step + lap // 2 + 1) % m.shape[1]
        return m[:, cols]
    strips = [[strip(m, i, k == 1) for i in range(n)] for k, m in enumerate(maps)]
    out = [np.zeros((SIZE, SIZE, 3), np.float32) for _ in maps]
    for k in range(3):
        for i in range(n):
            for c in range(step):
                out[k][:, i * step + c] = strips[k][i][:, c + lap // 2]
    for i in range(n):
        left, right = i, (i + 1) % n
        a = [strips[k][left][:, -(lap + 1):] for k in range(3)]
        b = [strips[k][right][:, : lap + 1] for k in range(3)]
        # Joins like to hide in the furrows, where both strips are low, and where they agree.
        cost = ((a[0] - b[0]) ** 2).sum(2) + 1.5 * (a[2] - b[2])[..., 0] ** 2 + 0.25 * np.maximum(a[2], b[2])[..., 0] ** 2 + 1e-4
        path = cheapest_path(cost)
        x = np.arange(lap + 1)[None, :]
        t = np.clip((x - path[:, None]) / 10.0 + 0.5, 0, 1)[..., None]
        cols = ((i + 1) * step - lap // 2 + np.arange(lap + 1)) % SIZE
        for k in range(3):
            out[k][:, cols] = a[k] * (1 - t) + b[k] * t
    # Even out broad light and dark patches, which would betray the repeat.
    lin = linear(out[0])
    small = np.asarray(Image.fromarray((lin.mean(2) * 255).astype(np.uint8)).resize((8, 8), Image.BOX)).astype(np.float32)
    wide = np.pad(small, 2, mode="wrap")
    broad = np.asarray(Image.fromarray(wide).resize((SIZE * 12 // 8,) * 2, Image.BICUBIC))[SIZE // 4:SIZE // 4 + SIZE, SIZE // 4:SIZE // 4 + SIZE]
    lin *= (small.mean() / np.maximum(broad, 1))[..., None] ** 0.7
    usual = lin.mean((0, 1))
    grey = (lin / usual).mean(2, keepdims=True)
    lin = usual * grey * np.maximum(lin / usual / np.maximum(grey, 1e-3), 1e-3) ** hue
    save(display(np.clip(lin, 0, 1)), OUT / f"{name}_color.jpg", 86)
    save(out[1], OUT / f"{name}_normal.jpg", 86)
    save(out[2], OUT / f"{name}_height.jpg", 86)
    print(name, "average colour, linear:", lin.mean((0, 1)).round(3))


# ------------------------------------------------------------------------------------------------- cactus skin

LEVELS = [(0, 0), (1, 0), (1, 1), (2, 1), (2, 2)]
AREOLES = 18


def weather(color, normal, height):
    """Years of sun and sand on the green of `skin`: flecks of wax, pits, black scars and ochre blotches, thickest beside the
    cork, whose edge fades instead of standing up like peeling paint. Takes finished maps (linear colour, normal, height 0..1)."""
    rng = np.random.default_rng(23)
    w, h, n = SIZE // 5, SIZE, SIZE // 5 * 5

    def blur(a, r):
        """Broad average that wraps up the stem only."""
        big = np.pad(a, ((r * 2, r * 2), (0, 0)), mode="wrap")
        big = np.pad(big, ((0, 0), (r * 2, r * 2)), mode="edge")
        for _ in range(2):
            for ax in (0, 1):
                c = np.cumsum(big, ax, dtype=np.float64)
                big = np.roll((np.roll(c, -r, ax) - np.roll(c, r, ax)) / (2 * r), 0, ax)
        return big[r * 2:-r * 2, r * 2:-r * 2].astype(np.float32)

    def noise(cells_x, cells_y):
        g = np.pad(rng.random((cells_y, cells_x + 1)).astype(np.float32), ((2, 2), (2, 2)), mode="wrap")
        im = Image.fromarray(g).resize((int((cells_x + 5) * w / cells_x), int((cells_y + 4) * h / cells_y)), Image.BICUBIC)
        y, x = int(2 * h / cells_y), int(2 * w / cells_x)
        return np.asarray(im)[y:y + h, x:x + w]

    def box(q, r):
        """Average of a column over `r` places on each side; wraps."""
        run = np.cumsum(np.pad(q, (r + 1, r), mode="wrap"), dtype=np.float64)
        return (run[2 * r + 1:] - run[:-2 * r - 1]) / (2 * r + 1)

    step = lambda a, lo, hi: np.clip((a - lo) / (hi - lo), 0, 1)
    # All strips wear the same marks, because a rib passes from one strip to the next.
    fleck = step(noise(110, 330) + 0.55 * (noise(7, 24) - 0.5) + 0.35 * (noise(26, 80) - 0.5), 0.66, 0.84)
    fine = step(noise(200, 1000), 0.62, 0.90)
    crumb = step(noise(90, 400), 0.30, 0.80)
    pit = step(noise(130, 640) + 0.3 * (noise(9, 40) - 0.5), 0.80, 1.02)
    blotch = step(0.6 * noise(3, 13) + 0.4 * noise(11, 42), 0.42, 0.78)
    scar, lip = np.zeros((h, w), np.float32), np.zeros((h, w), np.float32)
    for _ in range(26):
        ry, rx = rng.uniform(5, 13), rng.uniform(4, 9)
        cy, cx, turn = rng.integers(h), rng.integers(24, w - 24), rng.uniform(-0.5, 0.5)
        q = int(max(ry, rx) * 1.8)
        gx, gy = np.meshgrid(np.arange(-q, q + 1), np.arange(-q, q + 1))
        a = np.arctan2(gy, gx)
        r = np.hypot((gx + gy * turn) / rx, gy / ry) * (1 + 0.16 * np.sin(3 * a + turn * 9) + 0.10 * np.sin(5 * a + cy))
        rows, cols = (cy + gy) % h, np.clip(cx + gx, 0, w - 1)
        scar[rows, cols] = np.maximum(scar[rows, cols], step(r, 1.05, 0.72))
        lip[rows, cols] = np.maximum(lip[rows, cols], np.exp(-((r - 1.2) / 0.16) ** 2))
    wide = lambda a: np.pad(np.tile(a, (1, 5)), ((0, 0), (0, SIZE - n)), mode="edge")
    fleck, fine, crumb, pit, blotch, scar, lip = map(wide, (fleck, fine, crumb, pit, blotch, scar, lip))

    # Averaged, or the blocks of a compressed picture show in it.
    cork = step(blur(color[..., 0] - color[..., 1], 5), 0.004, 0.026)
    live = 1 - blur(cork, 1)
    beside = np.clip(blur(cork, 26) * 1.8 - 0.06, 0, 1) * live
    c = color.copy()
    # The photo of the green has creases that cross a rib from side to side. Repeated up a stem they are straight lines, so
    # each place is brought to the tone of its surroundings above and below.
    for i in range(5):
        for a, b in ((0, w // 2), (w // 2, w)):
            part, mask = c[:, i * w + a:i * w + b], live[:, i * w + a:i * w + b]

            def band(q, r):
                q = np.stack([box(q[:, k:k + w // 16].sum(1), r) for k in range(0, b - a - w // 16 + 1, w // 32)], 1)
                at = np.arange(q.shape[1]) * (w // 32) + w // 32
                return np.stack([np.interp(np.arange(b - a), at, row) for row in q])

            near, far = (np.stack([(band(part[..., k] * mask, r) + 1e-3) / (band(mask, r) + 1e-3 / 0.2) for k in range(3)], 2) for r in (5, 330))
            c[:, i * w + a:i * w + b] = part * (1 + (np.clip(far / near, 0.5, 1.8) - 1) * 0.95 * mask[..., None])

    def lay(c, share, tone):
        return c * (1 - (share * live)[..., None]) + np.array(tone) * (share * live)[..., None]

    c = lay(c, 0.45 * blotch + 0.45 * beside, [0.235, 0.200, 0.095])
    # The cork breaks up into crumbs before it ends.
    c = lay(c, 0.85 * step(0.55 * fine + 0.45 * crumb + 1.1 * beside, 1.00, 1.25), [0.205, 0.150, 0.112])
    c = lay(c, 0.35 * fine, [0.170, 0.150, 0.085])
    c = lay(c, 0.75 * fleck * (0.5 + 0.5 * step(crumb, 0.2, 0.6)), [0.560, 0.530, 0.430])
    c = lay(c, 0.55 * pit, [0.085, 0.080, 0.045])
    c = lay(c, 0.55 * lip, [0.420, 0.370, 0.270])
    c = lay(c, 0.92 * scar, [0.030, 0.026, 0.021])

    dz = live * (0.00005 * fleck + 0.00003 * fine - 0.00010 * pit - 0.00022 * scar + 0.00012 * lip)
    dy = (np.roll(dz, 1, 0) - np.roll(dz, -1, 0)) / (2 * 0.5 / h)
    dx = np.gradient(dz, axis=1) / (0.12 / w)
    edge = np.clip((blur(cork, 5) * (1 - blur(cork, 5)) * 4 - 0.15) * 1.6, 0, 1)
    flat = normal[..., :2] / np.maximum(normal[..., 2:], 0.2) * (1 - 0.7 * edge)[..., None]
    normal = np.concatenate([flat - np.stack([dx, dy], 2), np.ones_like(dz)[..., None]], 2)
    return c, normal / np.linalg.norm(normal, axis=2, keepdims=True), np.clip(height + dz / 0.004, 0, 1)


def save_skin(name, color, normal, height):
    save(display(color), OUT / f"{name}_color.jpg", 88)
    save(normal * 0.5 + 0.5, OUT / f"{name}_normal.jpg", 88)
    save(np.repeat(height[..., None], 3, 2), OUT / f"{name}_height.jpg", 86)


def skin(name, folder):
    """Skin for the ribs of a cactus: five strips side by side, each one rib wide (valley, crest, valley) and half a metre
    tall. A strip goes from one amount of cork at its foot to another at its top. All use the same noise, which repeats
    up the stem, so a rib can pass from any strip to one that starts with the same amount."""
    rng = np.random.default_rng(7)
    w, h, n = SIZE // 5, SIZE, SIZE // 5 * 5
    photo = {p.stem: linear(load(p)) for p in Path(folder).glob("*.jpg")}

    def blur(a, r):
        """Broad average; wraps up the stem, not across it."""
        big = np.pad(np.atleast_3d(a), ((r * 3, r * 3), (0, 0), (0, 0)), mode="wrap")
        big = np.pad(big, ((0, 0), (r * 3, r * 3), (0, 0)), mode="reflect")
        for _ in range(3):
            for ax in (0, 1):
                c = np.cumsum(big, ax, dtype=np.float64)
                big = np.roll((np.roll(c, -r, ax) - np.roll(c, r, ax)) / (2 * r), 0, ax)
        out = big[r * 3:-r * 3, r * 3:-r * 3].astype(np.float32)
        return out if a.ndim == 3 else out[..., 0]

    def noise(cells_x, cells_y):
        g = rng.random((cells_y, cells_x + 1)).astype(np.float32)
        g = np.pad(g, ((2, 2), (2, 2)), mode="wrap")
        im = Image.fromarray(g).resize((int((cells_x + 5) * w / cells_x), int((cells_y + 4) * h / cells_y)), Image.BICUBIC)
        a = np.asarray(im)
        y, x = int(2 * h / cells_y), int(2 * w / cells_x)
        return a[y:y + h, x:x + w]

    # One side of a rib without spines, straightened between its crest and its valley; its shading is taken out.
    src = photo["252198166"]
    ys = np.linspace(760, 1650, h // 2)
    crest = np.interp(ys, [330, 900, 1300, 1790], [650, 655, 660, 690])
    valley = np.interp(ys, [330, 640, 900, 1180, 1790], [1160, 1148, 1120, 1085, 1066])
    t = np.linspace(0, 1, w // 2)[None, :]
    xs = crest[:, None] + (valley - crest)[:, None] * t
    side = src[ys.astype(int)[:, None], xs.astype(int)]
    side = np.concatenate([side, side[::-1]])
    broad = blur(side, 60)
    detail = np.clip(side / np.maximum(broad, 1e-3), 0.55, 1.7)
    hue = side.reshape(-1, 3).mean(0)
    mottle = np.clip(blur(side, 14) / np.maximum(blur(side, 110), 1e-3), 0.8, 1.25)
    half = detail * mottle ** 0.5
    green = np.concatenate([np.roll(half, h // 3, 0)[:, ::-1], half], 1)
    green = np.pad(green, ((0, 0), (0, w - green.shape[1]), (0, 0)), mode="edge") * hue
    # The two sides meet at the crest without a line.
    mid = w // 2
    m = 0.5 * np.clip(1 - np.abs(np.arange(-24, 24) + 0.5) / 24, 0, 1)[None, :, None]
    green[:, mid - 24:mid + 24] = green[:, mid - 24:mid + 24] * (1 - m) + green[:, mid - 24:mid + 24][:, ::-1] * m
    # Paler and yellower on the light-struck crest.
    x = np.abs(np.linspace(-1, 1, w))[None, :, None]
    green = green ** 0.9 * hue ** 0.1 * (0.94 + 0.16 * (1 - x)) * (1 + (1 - x) * np.array([0.07, 0.03, -0.03]))

    # Cork: feathered patches of the real thing, at random. All from the one photo that is sharp at this size; patches of
    # the others beside them looked smeared.
    plain = [("46719695", (200, 440, 330, 770)), ("46719695", (215, 995, 345, 1185)), ("46719695", (325, 1360, 455, 1600))]
    total, weight = np.zeros((h, w, 3), np.float32), np.full((h, w, 1), 1e-6, np.float32)
    for k in range(700):
        pick = rng.integers(len(plain))
        key, (x0, y0, x1, y1) = plain[pick]
        s = 124
        a, b = rng.integers(x0, max(x1 - s, x0 + 1)), rng.integers(y0, max(y1 - s, y0 + 1))
        p = photo[key][b:b + s, a:a + s]
        p = p / p.mean((0, 1)) * (0.88 * np.array([0.215, 0.150, 0.112]) + 0.12 * p.mean((0, 1)))
        if rng.random() < 0.5:
            p = p[:, ::-1]
        if rng.random() < 0.5:
            p = p[::-1]
        r = np.hypot(*np.meshgrid(np.linspace(-1, 1, p.shape[1]), np.linspace(-1, 1, p.shape[0])))
        m = np.clip((1 - r) * 5, 0, 1)[..., None] ** 2 * (0.3 + rng.random())
        yy, xx = (rng.integers(h) + np.arange(p.shape[0])) % h, rng.integers(-s // 2, w - s // 2) + np.arange(p.shape[1])
        ok = (xx >= 0) & (xx < w)
        q = weight[yy[:, None], xx[ok][None]]
        # The newest patch covers what lies below, so the grain is not averaged away.
        total[yy[:, None], xx[ok][None]] = total[yy[:, None], xx[ok][None]] * (1 - m[:, ok]) + p[:, ok] * m[:, ok]
        weight[yy[:, None], xx[ok][None]] = q * (1 - m[:, ok]) + m[:, ok]
    cork = total / np.maximum(weight, 0.05)
    cork = np.where(weight > 0.05, cork, np.array([0.215, 0.150, 0.112]))

    # How soon each place turns to cork: near the crest and round the areoles first.
    f = 0.50 * noise(3, 12) + 0.28 * noise(8, 34) + 0.14 * noise(20, 90) + 0.08 * noise(50, 230)
    f = (f - f.mean()) / f.std()
    yy = (np.arange(h) + 0.5) / h
    along = (yy * AREOLES % 1 - 0.5) / AREOLES * 0.5
    across = np.linspace(-0.06, 0.06, w)
    near = np.hypot(along[:, None], across[None, :])
    # Cork closes before the floor of a valley: the next rib wears another strip, where it could not go on.
    side = np.minimum(np.arange(w), w - 1 - np.arange(w))[None, :] / w
    f = f - 5.0 * np.exp(-(side / (0.045 + 0.05 * noise(2, 26))) ** 2)
    f = f + 3.4 * np.exp(-(across[None, :] / 0.021) ** 2) + 2.2 * np.exp(-(near / 0.0085) ** 2)
    limit = np.array([5.0, 2.3, -0.75])
    # Rows run down the picture and v up the stem.
    up = 1 - yy
    ease = up * up * (3 - 2 * up)

    # Small ringed spots cut from the photos, and pale pinpricks.
    stamps = [("252198166", 1039, 505, 38), ("252198166", 722, 996, 26), ("614065814", 618, 830, 30), ("252198166", 1000, 574, 22)]
    spots = []
    for _ in range(15):
        key, cx, cy, r = stamps[rng.integers(len(stamps))]
        spots.append((key, cx, cy, r, int(rng.integers(h)), int(rng.integers(30, w - 30)), 0.35 + 0.55 * rng.random(), rng.random() * 6.28, rng.random()))
    line = noise(2, 9)[:, :1] * 0.6 + noise(2, 40)[:, :1] * 0.4

    cushions = [(440, 215), (450, 460), (440, 1110), (452, 1118), (440, 1385), (460, 1640), (472, 1868)]
    colors, reliefs = [], []
    for lo, hi in LEVELS:
        cut = limit[lo] + (limit[hi] - limit[lo]) * ease[:, None]
        over = f - cut
        c, z = green.copy(), 0.00010 * (green.mean(2) / hue.mean() - 1) * 6
        for key, cx, cy, r, py, px, size, turn, _ in spots:
            q = int(r * size)
            gx, gy = np.meshgrid(np.arange(-q, q + 1), np.arange(-q, q + 1))
            sx, sy = (gx * np.cos(turn) - gy * np.sin(turn)) / size, (gx * np.sin(turn) + gy * np.cos(turn)) / size
            rr = np.hypot(sx, sy) / r
            stamp = photo[key][(cy + sy).astype(int), (cx + sx).astype(int)]
            ring = photo[key][cy - r - 6:cy + r + 6, cx - r - 6:cx + r + 6].reshape(-1, 3)
            stamp = stamp / np.median(ring, 0) * hue
            m = np.clip((1 - rr) * 4, 0, 1)
            rows, cols = (py + gy) % h, np.clip(px + gx, 0, w - 1)
            c[rows, cols] = c[rows, cols] * (1 - m[..., None]) + stamp * m[..., None]
            z[rows, cols] += 0.00022 * m
        # Cork with a sharp edge, a pale rim inside it, and a thin darker line of drying skin outside.
        inside = np.clip(over / 0.05 + 0.5, 0, 1)
        rim = np.exp(-((over - 0.12) / 0.13) ** 2) * np.clip(noise(12, 60) * 1.6 - 0.1, 0.15, 1)
        dry = np.exp(-((over + 0.07) / 0.07) ** 2)
        c = c * (1 - 0.35 * dry[..., None] * np.array([0.6, 1.0, 1.0]))
        c = c * (1 - inside[..., None]) + cork * inside[..., None]
        c = c * (1 - 0.72 * rim[..., None]) + np.array([0.50, 0.42, 0.36]) * 0.72 * rim[..., None]
        grain = np.clip(cork.mean(2) / np.maximum(blur(cork.mean(2), 20), 1e-3), 0.4, 2) - 1
        z = z + inside * (0.00035 + 0.00030 * grain) + 0.00025 * rim
        # The old cushion under each cluster of spines.
        q = near * (1 + 0.25 * (noise(16, 200) - 0.5))
        for k in range(AREOLES):
            cx, cy = cushions[k * 3 % len(cushions)]
            grown = 0.62 + 0.38 * (lo + (hi - lo) * (1 - k / AREOLES)) / 2
            qx, qy = int(60 * 0.42 * grown), int(74 * 0.51 * grown)
            gx, gy = np.meshgrid(np.arange(-qx, qx + 1), np.arange(-qy, qy + 1))
            stamp = photo["28394341"][(cy + gy / 0.51 / grown).astype(int), (cx + gx / 0.42 / grown).astype(int)]
            m = np.clip((1 - np.hypot(gx / qx, gy / qy)) * 5, 0, 1)[..., None]
            rows, cols = (int((k + 0.5) / AREOLES * h) + gy) % h, w // 2 + gx
            c[rows, cols] = c[rows, cols] * (1 - m) + stamp * 0.8 * m
        z = z + 0.0009 * np.clip((0.0065 - q) / 0.004, 0, 1)
        # The floor of a valley looks the same on every strip: dark, dry skin.
        m = np.clip(1.25 - side / (0.030 + 0.035 * line), 0, 1)
        m = m * m * (3 - 2 * m)
        c = c * (1 - m[..., None]) + np.array([0.200, 0.180, 0.125]) * m[..., None]
        z = z * (1 - m)
        colors.append(c)
        reliefs.append(z)
    full = lambda a: np.pad(np.concatenate(a, 1), ((0, 0), (0, SIZE - n)) + ((0, 0),) * (a[0].ndim - 2), mode="edge")
    color, z = full(colors), full(reliefs)
    dy = (np.roll(z, 1, 0) - np.roll(z, -1, 0)) / (2 * 0.5 / h)
    dx = np.gradient(z, axis=1) / (0.12 / w)
    normal = np.stack([-dx, -dy, np.ones_like(z)], 2)
    normal /= np.linalg.norm(normal, axis=2, keepdims=True)
    color, normal, height = weather(color, normal, np.clip(0.5 + (z - z.mean()) / 0.004, 0, 1))
    save_skin(name, color, normal, height)
    print(name, "average colour, linear:", color.mean((0, 1)).round(3))


# ----------------------------------------------------------------------------------------------------- fungi

def fly_agaric(name, folder):
    """One picture for a mushroom: the cap from above (left, true colour), the stem with its scaly foot (right), and four
    warts (below). Stem and warts are relative to their average, which lies at half brightness: 0.5 leaves a colour as is."""
    n = 1024
    photo = {p.stem: linear(load(p)) for p in Path(folder).glob("*.jpg")}

    def soften(a, r):
        im = [Image.fromarray(a[..., k]).resize((max(1, a.shape[1] // r), max(1, a.shape[0] // r)), Image.BOX).resize((a.shape[1], a.shape[0]), Image.BICUBIC) for k in range(a.shape[2])]
        return np.stack([np.asarray(k) for k in im], 2)

    def scaled(a, w, h):
        return np.stack([np.asarray(Image.fromarray(a[..., k].astype(np.float32)).resize((w, h), Image.LANCZOS)) for k in range(a.shape[2])], 2).clip(0, None)

    # The cap: light falls off toward its edge, so even out the red skin between the warts.
    cap = photo["627187824"][240:960, 60:770]
    red = (cap[..., 1] < 0.22 * cap[..., 0]).astype(np.float32)[..., None]
    broad = soften(cap * red, 90) / np.maximum(soften(red, 90), 0.05)
    middle = np.median(cap[red[..., 0] > 0], 0)
    gain = middle.sum() / np.maximum(broad.sum(2, keepdims=True), 1e-3)
    cap = cap * np.clip(gain, 0.4, 2.2)
    # Warts are modelled, and tinting the skin would dye these: cover them with skin from elsewhere in the picture.
    bare = grow(~((cap[..., 1] < 0.20 * cap[..., 0]) & (cap[..., 0] > 0.55 * middle[0])), 5)
    for dx, dy in [(97, 41), (-83, 120), (171, -66), (-140, -150), (60, 210), (230, 90), (-35, -260), (300, 170), (-210, 20)]:
        other = np.roll(cap, (dy, dx), (0, 1))
        free = bare & ~np.roll(bare, (dy, dx), (0, 1))
        cap[free] = other[free]
        bare = bare & ~free
    cap[bare] = middle
    soft = soften(cap, 3)
    seam = grow(cap[..., 1] > 0.2 * cap[..., 0], 2)[..., None]
    cap = np.where(seam, soft, cap)
    # The fill comes from places lit differently: keep the grain, and little of the hue.
    light = cap.sum(2, keepdims=True)
    hue = (cap / np.maximum(light, 1e-3)) / (middle / middle.sum())
    grain = np.clip(light / np.maximum(soften(light, 14), 1e-3), 0.6, 1.4) * np.clip(soften(light, 40) / middle.sum(), 0.85, 1.15)
    cap = scaled(middle * grain * hue ** 0.25, 640, 640)
    print(name, "skin, linear:", middle.round(3))

    # The stem was photographed upside down: scaly foot at the top, smooth neck below.
    src = photo["621963239"]
    # Between the two lies a band of soil and needles, which is left out.
    ys = np.concatenate([np.linspace(8, 236, 240), np.linspace(470, 800, 400)])
    at = [0, 150, 240, 320, 400, 480, 600, 700, 800]
    lo = np.interp(ys, at, [1065, 1065, 1075, 1065, 1045, 1045, 1020, 1005, 985]) + 14
    hi = np.interp(ys, at, [1490, 1440, 1390, 1330, 1315, 1285, 1265, 1255, 1230]) - 14
    t = np.linspace(0, 1, 192)[None, :]
    half = src[ys.astype(int)[:, None], (lo[:, None] + (hi - lo)[:, None] * t).astype(int)]
    column = np.stack([np.convolve(np.pad(half.mean(0)[:, k], 12, mode="edge"), np.ones(25) / 25, "valid") for k in range(3)], 1)
    half = half / column[None]
    row = np.stack([np.convolve(np.pad(half.mean(1)[:, k], 60, mode="edge"), np.ones(121) / 121, "valid") for k in range(3)], 1)
    half = half / row[:, None] ** 0.8
    fade = np.linspace(0, 1, 60)[:, None, None]
    half[180:240] = half[180:240] * (1 - fade) + half[240:300][::-1] * fade
    stem = np.concatenate([half, half[:, ::-1]], 1) * 0.5

    cells = []
    for x0, y0, x1, y1 in [(72, 1700 - 600 + 5, 198, 1288), (238, 1075, 348, 1258), (330 + 45, 1130, 505, 1290), (120, 1290, 290, 1500)]:
        w = scaled(photo["627188893"][y0:y1, x0:x1], 256, 384)
        inner = w[90:-90, 60:-60].reshape(-1, 3).mean(0)
        # Red skin shows at the corners of the cut; a wart covers only the middle.
        w = w / inner
        bad = (w[..., 1] < 0.45 * w[..., 0])[..., None]
        cells.append(np.where(bad, 0.8, w) * 0.5)
    img = np.concatenate([np.concatenate([cap, stem], 1), np.concatenate(cells, 1)], 0)
    grey = img.mean(2)
    fine = grey / np.maximum(soften(grey[..., None], 24)[..., 0], 1e-3)
    z = np.clip(fine, 0.3, 2.0)
    z[:640, :640] = np.clip(grey[:640, :640] / 0.5, 0, 1) * 1.6
    dy, dx = np.gradient(z)
    normal = np.stack([-dx * 1.4, dy * 1.4, np.ones_like(z)], 2)
    normal /= np.linalg.norm(normal, axis=2, keepdims=True)
    save(display(img), OUT / f"{name}_color.jpg", 90)
    save(normal * 0.5 + 0.5, OUT / f"{name}_normal.jpg", 90)


# -------------------------------------------------------------------------------------------------- leaves

def components(mask):
    """Connected areas of a boolean mask, biggest first."""
    seen = np.zeros(mask.shape, bool)
    found = []
    for y0, x0 in zip(*np.nonzero(mask[::8, ::8])):
        y0, x0 = y0 * 8, x0 * 8
        if seen[y0, x0]:
            continue
        stack, cells = [(y0, x0)], []
        seen[y0, x0] = True
        while stack:
            y, x = stack.pop()
            cells.append((y, x))
            for v, u in ((y + 1, x), (y - 1, x), (y, x + 1), (y, x - 1)):
                if 0 <= v < mask.shape[0] and 0 <= u < mask.shape[1] and mask[v, u] and not seen[v, u]:
                    seen[v, u] = True
                    stack.append((v, u))
        found.append(np.array(cells))
    return sorted(found, key=len, reverse=True)


def grow(mask, n):
    for _ in range(abs(n)):
        m = mask if n > 0 else ~mask
        p = np.pad(m, 1)
        m = m | p[2:, 1:-1] | p[:-2, 1:-1] | p[1:-1, 2:] | p[1:-1, :-2]
        mask = m if n > 0 else ~m
    return mask


def filled(mask):
    outside = components(np.pad(~mask, 8, constant_values=True))
    out = np.ones((mask.shape[0] + 16, mask.shape[1] + 16), bool)
    out[tuple(outside[0].T)] = False
    return out[8:-8, 8:-8]


def contour(mask):
    """Points round the edge of the area, counter-clockwise with y up, starting anywhere."""
    m = np.pad(mask, 1)
    y, x = np.argwhere(m)[0]
    ring = [(0, -1), (-1, -1), (-1, 0), (-1, 1), (0, 1), (1, 1), (1, 0), (1, -1)]
    start, back, pts = (y, x), 0, [(y, x)]
    while True:
        for k in range(1, 9):
            d = (back + k) % 8
            v, u = y + ring[d][0], x + ring[d][1]
            if m[v, u]:
                back = (d + 5) % 8 if d % 2 == 0 else (d + 5) % 8
                y, x = v, u
                break
        if (y, x) == start or len(pts) > 60000:
            break
        pts.append((y, x))
    p = np.array(pts, float) - 1
    return p[:, ::-1]


def simplify(p, eps):
    if len(p) < 3:
        return p
    a, b = p[0], p[-1]
    d = b - a
    off = np.abs(d[0] * (p[:, 1] - a[1]) - d[1] * (p[:, 0] - a[0])) / max(np.hypot(*d), 1e-9)
    i = int(off.argmax())
    if off[i] <= eps:
        return np.array([a, b])
    return np.vstack([simplify(p[: i + 1], eps)[:-1], simplify(p[i:], eps)])


def ears(poly):
    """Triangles of a simple polygon, taking the best-shaped ear each time."""
    idx = list(range(len(poly)))
    cross = lambda o, a, b: (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    if sum(cross((0, 0), poly[i], poly[(i + 1) % len(poly)]) for i in idx) < 0:
        idx.reverse()
    out = []
    while len(idx) > 3:
        best = None
        for k in range(len(idx)):
            i, j, l = idx[k - 1], idx[k], idx[(k + 1) % len(idx)]
            a, b, c = poly[i], poly[j], poly[l]
            area = cross(a, b, c)
            if area <= 1e-9:
                continue
            if any(q not in (i, j, l) and min(cross(a, b, poly[q]), cross(b, c, poly[q]), cross(c, a, poly[q])) >= -1e-12 for q in idx):
                continue
            longest = max(np.hypot(*(a - b)), np.hypot(*(b - c)), np.hypot(*(c - a)))
            shape = area / longest**2
            if best is None or shape > best[0]:
                best = (shape, k, (i, j, l))
        if best is None:
            break
        out.append(best[2])
        idx.pop(best[1])
    if len(idx) == 3 and cross(*(poly[i] for i in idx)) > 1e-9:
        out.append(tuple(idx))
    return out


def lobes(left, right):
    """Average number of bumps a side, without the ears at the base and the lobe at the tip. Gate 5 counts the same way."""
    step = 0.1 * (np.abs(left[:, 0]).max() + np.abs(right[:, 0]).max()) / 2
    n = 0
    for side in (left, right):
        lo, hi, up = np.inf, -np.inf, False
        for w in [abs(x) for x, z in side if 0.09 < z < 0.9] + [0.0]:
            if up:
                hi = max(hi, w)
                if w < hi - step:
                    up, lo, n = False, w, n + 1
            else:
                lo = min(lo, w)
                if w > lo + step:
                    up, hi = True, w
    return n / 2


def soft(a, r):
    """Box blur of a 2D array, three times over, which is close to a Gaussian."""
    for _ in range(3):
        for ax in (0, 1):
            c = np.cumsum(np.pad(a, [(r + 1, r) if k == ax else (0, 0) for k in (0, 1)], mode="edge"), ax, dtype=np.float64)
            hi, lo = np.take(c, range(2 * r + 1, c.shape[ax]), ax), np.take(c, range(0, c.shape[ax] - 2 * r - 1), ax)
            a = ((hi - lo) / (2 * r + 1)).astype(np.float32)
    return a


def bleed(img, known, want):
    """Colours the wanted but unknown pixels from the known ones round them."""
    img, known = img.copy(), known.copy()
    while (want & ~known).any():
        p, q = np.pad(img, ((1, 1), (1, 1), (0, 0))), np.pad(known, 1)
        near = [(slice(2, None), slice(1, -1)), (slice(0, -2), slice(1, -1)), (slice(1, -1), slice(2, None)), (slice(1, -1), slice(0, -2))]
        count = sum(q[s].astype(np.float32) for s in near)
        edge = ~known & (count > 0)
        img[edge] = (sum(p[s] * q[s][..., None] for s in near) / np.maximum(count, 1)[..., None])[edge]
        known |= edge
    return img


def pressed(sheet, cuts, size=1000, paper=0.55):
    """Leaves from a photographed herbarium sheet, cut out by hand: (foot, tip, rough outline), in pixels of the sheet.

    The outline only has to be exact where a leaf lies against another; elsewhere the paper, paler than `paper`, marks the
    edge. A dried leaf
    is lit evenly, so its relief comes from the veins: they are pale, and in life they lie in furrows of the upper side."""
    im = Image.open(sheet).convert("RGB")
    for foot, tip, outline in cuts:
        foot, tip = np.array(foot, float), np.array(tip, float)
        up = (tip - foot) / np.hypot(*(tip - foot))
        k = np.hypot(*(tip - foot)) / size
        w, h = size * 5 // 4, size * 23 // 20
        # From the upright picture back to the sheet.
        right = np.array([-up[1], up[0]])
        o = tip + up * k * size * 0.075 - right * k * w / 2
        c = im.transform((w, h), Image.AFFINE, (right[0] * k, -up[0] * k, o[0], right[1] * k, -up[1] * k, o[1]), Image.BICUBIC)
        c = np.asarray(c).astype(np.float32) / 255
        rel = (np.array(outline, float) - o) / k
        at = np.stack([rel @ right, -(rel @ up)], 1)
        inside = Image.new("1", (w, h))
        ImageDraw.Draw(inside).polygon([tuple(p) for p in at], fill=1)
        leaf = np.asarray(inside) & (c.max(2) - 0.6 * (c.max(2) - c.min(2)) < paper)
        leaf = grow(grow(leaf, 1), -2)
        big = np.zeros(leaf.shape, bool)
        big[tuple(components(leaf)[0].T)] = True
        whole = filled(big)
        c = bleed(c, grow(big, -2), grow(whole, 3))
        lum = np.where(whole, linear(c).mean(2), 0)
        share = soft(whole.astype(np.float32), 24)
        level = soft(lum, 24) / np.maximum(share, 1e-3)
        fine = np.where(whole, lum / np.maximum(level, 1e-3) - 1, 0)
        height = -0.7 * soft(np.clip(fine, -0.5, 0.8), 2) - 0.9 * soft(np.clip(fine, -0.5, 0.8), 7)
        gy, gx = np.gradient(height * 9.0)
        n = np.stack([-gx, gy, np.ones_like(gx)], -1)
        n /= np.linalg.norm(n, axis=2, keepdims=True)
        yield c, whole, n * 0.5 + 0.5


def scanned(col, opa, nor, turns):
    """A scanned sheet of loose leaves, and the quarter turns clockwise that bring their tips to the top."""
    c, a, n = load(col), load(opa)[..., 0] > 0.5, load(nor)
    c, a, n = (np.rot90(m, -turns) for m in (c, a, n))
    for _ in range(turns):
        n = np.stack([n[..., 1], 1 - n[..., 0], n[..., 2]], -1)
    yield c, a, n


def pack(sheets, grid, stalk=0.075):
    """Lays the leaves of `sheets` side by side. Gives the pictures, and for each leaf its mask with foot, axis, length."""
    cols, rows = grid
    cw, ch = SIZE // cols, SIZE // rows
    color = np.full((SIZE, SIZE, 3), 0.5, np.float32)
    normal = np.tile(np.array([0.5, 0.5, 1.0], np.float32), (SIZE, SIZE, 1))
    cover = np.zeros((SIZE, SIZE), bool)
    found = []
    for c, a, n in sheets:
        a = filled(grow(grow(a, 2), -4))
        for comp in components(a):
            if len(comp) < a.size * 0.008 or len(found) >= cols * rows:
                continue
            m = np.zeros(a.shape, bool)
            m[tuple(comp.T)] = True
            # Drop the stalk: rows at the foot that are only a few pixels wide.
            y1, y0 = comp[:, 0].max(), comp[:, 0].min()
            while m[y1].sum() < stalk * (y1 - y0):
                m[y1] = False
                y1 -= 1
            comp = np.argwhere(m)
            (y0, x0), (y1, x1) = comp.min(0), comp.max(0) + 1
            pad = 6
            box = (slice(max(y0 - pad, 0), y1 + pad), slice(max(x0 - pad, 0), x1 + pad))
            m, cc, nn = m[box], linear(c[box]), n[box]
            cc = cc / cc[m].mean(0)
            grey = cc.mean(2, keepdims=True)
            cc = grey + (cc - grey) * 0.75
            s = min((cw - 12) / m.shape[1], (ch - 12) / m.shape[0])
            size = (round(m.shape[1] * s), round(m.shape[0] * s))
            res = lambda x: np.stack([np.asarray(Image.fromarray(x[..., k].astype(np.float32)).resize(size, Image.LANCZOS)) for k in range(3)], -1)
            cc, nn = res(cc), res(nn)
            m = np.asarray(Image.fromarray(m).resize(size)) > 0
            cell = len(found)
            ox, oy = (cell % cols) * cw + (cw - size[0]) // 2, (cell // cols) * ch + (ch - size[1]) // 2
            put = (slice(oy, oy + size[1]), slice(ox, ox + size[0]))
            color[put][m] = display(np.clip(cc * 0.5, 0, 1))[m]
            normal[put][m] = nn[m]
            cover[put] |= m
            edge = contour(m)
            foot_row = edge[:, 1].max()
            base = np.array([edge[edge[:, 1] > foot_row - 2][:, 0].mean(), foot_row])
            top = edge[edge[:, 1] < edge[:, 1].min() + size[1] * 0.02]
            tip = top[np.abs(top[:, 0] - top[:, 0].mean()).argmin()]
            # Pictures from `pressed` have foot and tip on their middle column.
            found.append((m, edge, base, tip, np.array([ox, oy]), (a.shape[1] / 2 - box[1].start) * s))
    # Colour bleeds past the edge, so that no background shows in the smaller mip levels. The edge itself is already mixed.
    cover = grow(cover, -2)
    for _ in range(40):
        p, q = np.pad(color, ((1, 1), (1, 1), (0, 0))), np.pad(cover, 1)
        pn = np.pad(normal, ((1, 1), (1, 1), (0, 0)))
        near = [(slice(2, None), slice(1, -1)), (slice(0, -2), slice(1, -1)), (slice(1, -1), slice(2, None)), (slice(1, -1), slice(0, -2))]
        count = sum(q[s].astype(np.float32) for s in near)
        edge = ~cover & (count > 0)
        for img, src in ((color, p), (normal, pn)):
            img[edge] = (sum(src[s] * q[s][..., None] for s in near) / np.maximum(count, 1)[..., None])[edge]
        cover |= edge
    color[~cover] = np.full(3, display(np.float32(0.5)), np.float32)
    return color, normal, found


def store(name, color, normal, lines):
    save(color, OUT / f"{name}_color.jpg", 88)
    save(normal, OUT / f"{name}_normal.jpg", 86)
    (OUT / f"{name}.mesh").write_text("\n".join(lines) + "\n")


def leaves(name, sheets, grid, detail=0.0028):
    """`sheets` gives colour, cover and normals of pictures that hold one or more leaves, tips up."""
    color, normal, found = pack(sheets, grid)
    lines = ["# From tools/surfaces/prepare.py. leaf lobes width | v across along u v | t corners"]
    for cell, (_, edge, base, tip, at, _) in enumerate(found):
        axis = (tip - base) / np.hypot(*(tip - base))
        length = np.hypot(*(tip - base))
        side = np.array([-axis[1], axis[0]])
        local = np.stack([(edge - base) @ side, (edge - base) @ axis], 1) / length
        start = int(np.hypot(*(edge - base).T).argmin())
        local = np.roll(local, -start, 0)
        t = int(np.hypot(local[:, 0], local[:, 1] - 1).argmin())
        one, two = simplify(local[: t + 1], detail), simplify(local[t:], detail)[::-1]
        if one[:, 0].mean() > two[:, 0].mean():
            one, two = two, one
        one[1:-1, 0] = np.minimum(one[1:-1, 0], -0.012)
        two[1:-1, 0] = np.maximum(two[1:-1, 0], 0.012)
        rib = np.array([[0.0, z] for z in (0.16, 0.33, 0.5, 0.67, 0.84)])
        verts = np.vstack([[0, 0], rib, [0, 1], one[1:-1], two[1:-1]])
        nr, no, nt = len(rib) + 2, len(one) - 2, len(two) - 2
        half1 = [0, *range(nr, nr + no), nr - 1, *range(nr - 2, 0, -1)]
        half2 = [0, *range(nr + no, nr + no + nt), nr - 1, *range(nr - 2, 0, -1)]
        tris = []
        for half in (half1, half2):
            tris += [tuple(half[k] for k in e) for e in ears([verts[i] for i in half])]
        place = base + verts[:, 1:2] * length * axis + verts[:, 0:1] * length * side + at
        wide = max(two[:, 0].max(), 0) - min(one[:, 0].min(), 0)
        lines.append(f"leaf {lobes(one, two)} {wide:.4f}")
        lines += [f"v {x:.4f} {z:.4f} {u / SIZE:.5f} {1 - v / SIZE:.5f}" for (x, z), (u, v) in zip(verts, place)]
        lines += [f"t {i} {j} {k}" for i, j, k in tris]
        print(name, "leaf", cell, "lobes", lobes(one, two), "width", round(wide, 3), "points", len(verts), "triangles", len(tris))
    store(name, color, normal, lines)


def blades(name, color, cover, normal, keep, columns=8):
    """Grass blades pulled straight and to one width, side by side, tips up: the mesh gives each its shape back. `keep` picks
    whole ones, counted from the left; they are used as they are and turned over."""
    img, mask, bump = linear(load(color)), load(cover)[..., 0] > 0.5, load(normal)
    w = SIZE // columns
    out, rough = np.zeros((SIZE, SIZE, 3), np.float32), np.zeros((SIZE, SIZE, 3), np.float32)
    parts = [c for c in components(mask) if len(c) > 9000]
    parts = sorted(parts, key=lambda c: c[:, 1].mean())
    parts = [parts[i] for i in keep]
    for k in range(columns):
        cells, turned = parts[k % len(parts)], k >= len(parts)
        ys = np.arange(cells[:, 0].min() + 40, cells[:, 0].max() - 12)
        lo, hi = np.zeros(len(ys)), np.zeros(len(ys))
        for i, y in enumerate(ys):
            row = cells[cells[:, 0] == y][:, 1]
            lo[i], hi[i] = row.min(), row.max()
        # Bites in the edge would smear: follow the blade as it was before.
        middle = (lo + hi) / 2
        half = np.array([np.percentile((hi - lo)[max(i - 30, 0):i + 31], 50) for i in range(len(ys))]) / 2 - 3
        at = np.linspace(0, len(ys) - 1, SIZE)
        y = np.interp(at, np.arange(len(ys)), ys)
        c, h = np.interp(at, np.arange(len(ys)), middle), np.maximum(np.interp(at, np.arange(len(ys)), half), 1.0)
        t = np.clip(np.linspace(-1.09, 1.09, w), -1, 1)[None, :]
        xs = c[:, None] + h[:, None] * t
        x0, y0 = np.clip(np.floor(xs).astype(int), 0, SIZE - 2), np.clip(np.floor(y).astype(int), 0, SIZE - 2)
        fx, fy = (xs - x0)[..., None], (y - y0)[:, None, None]
        for src, dst in ((img, out), (bump, rough)):
            a = src[y0[:, None], x0] * (1 - fx) + src[y0[:, None], x0 + 1] * fx
            b = src[y0[:, None] + 1, x0] * (1 - fx) + src[y0[:, None] + 1, x0 + 1] * fx
            v = a * (1 - fy) + b * fy
            if src is img:
                usual = np.median(v[SIZE // 3:].reshape(-1, 3), 0)
                light = v.sum(2, keepdims=True) / usual.sum()
                v = light * np.clip(v / usual / np.maximum(light, 1e-3), 0.3, 3) ** 0.3 * 0.5
            if turned:
                v = v[:, ::-1].copy()
                if src is bump:
                    v[..., 0] = 1 - v[..., 0]
            dst[:, k * w:(k + 1) * w] = v
    store(name, display(np.clip(out, 0, 1)), rough, ["# From tools/surfaces/prepare.py. Columns of straightened blades; no outlines."])


def strips(name, sheets, grid, under, rows=64):
    """Long narrow leaflets, as rows across a midrib. The last `under` of them show the lower side."""
    color, normal, found = pack(sheets, grid, stalk=0.05)
    lines = ["# From tools/surfaces/prepare.py. upper or under, then r along | across: left, midrib, right | u: left, midrib, right | v"]
    for cell, (m, _, base, tip, at, middle) in enumerate(found):
        base[0] = middle
        top, foot = tip[1], base[1]
        n = 480
        z = (np.arange(n) + 0.5) / n
        ys = np.clip(np.round(foot + z * (top - foot)).astype(int), 0, m.shape[0] - 1)
        left = np.array([np.nonzero(m[y])[0].min() if m[y].any() else np.nan for y in ys], float)
        right = np.array([np.nonzero(m[y])[0].max() + 1 if m[y].any() else np.nan for y in ys], float)
        for e in (left, right):
            e[np.isnan(e)] = tip[0]
        # The midrib runs from foot to tip in an even curve through the middle of the leaflet, clear of the ear at its foot.
        mid = (left + right) / 2 - (base[0] + z * (tip[0] - base[0]))
        shape = np.stack([z * (1 - z), z * (1 - z) * (1 - 2 * z)], 1)
        clear = z > 0.28
        fit = np.linalg.lstsq(shape[clear], mid[clear], rcond=None)[0]
        rib = base[0] + z * (tip[0] - base[0]) + shape @ fit
        # Rows where either margin turns: the points of the teeth and the notches between them.
        length = foot - top
        pick = {0, n - 1}
        for e in (left, right):
            line = np.stack([e / length, z], 1)
            lo, hi = 0.0, 0.05
            for _ in range(18):
                eps = (lo + hi) / 2
                lo, hi = (eps, hi) if len(simplify(line, eps)) > rows * 0.62 else (lo, eps)
            pick |= {int(round(p[1] * n - 0.5)) for p in simplify(line, hi)}
        keep = []
        for i in sorted(pick):
            if not keep or i - keep[-1] >= 3:
                keep.append(i)
        lines.append("under" if cell >= len(found) - under else "upper")
        for k, i in enumerate(keep):
            l, r = min(left[i], rib[i] - 1), max(right[i], rib[i] + 1)
            if k == len(keep) - 1:
                l = r = rib[i]
            across = " ".join(f"{(x - rib[i]) / length:.4f}" for x in (l, r))
            us = " ".join(f"{(x + at[0]) / SIZE:.5f}" for x in (l, rib[i], r))
            bow = (rib[i] - base[0]) / length
            lines.append(f"r {z[i] if k < len(keep) - 1 else 1.0:.4f} {bow:.4f} {across} {us} {1 - (ys[i] + at[1]) / SIZE:.5f}")
        print(name, lines[-len(keep) - 1], cell, "rows", len(keep), "widest", round(float((right - left).max() / length), 3), "length", round(length))
    store(name, color, normal, lines)


# The leaves of a sheet of Quercus robur that lie on top, whole.
OAK = {
    "QFA0654641.jpg": [
        ((2157, 2632), (3452, 1664), [(2157, 2632), (2185, 2541), (2221, 2531), (2242, 2504), (2246, 2474), (2276, 2456), (2337, 2458), (2355, 2407), (2359, 2346), (2346, 2285), (2380, 2233), (2429, 2230), (2489, 2291), (2510, 2261), (2510, 2200), (2483, 2102), (2480, 2005), (2508, 1941), (2556, 1944), (2599, 1968), (2661, 2023), (2670, 1993), (2664, 1834), (2672, 1749), (2715, 1678), (2788, 1688), (2851, 1773), (2873, 1737), (2891, 1664), (2958, 1584), (3019, 1554), (3093, 1639), (3202, 1542), (3495, 1603), (3495, 1932), (3421, 2212), (3190, 2248), (3190, 2431), (2849, 2370), (2849, 2504), (2617, 2577), (2416, 2602), (2252, 2669), (2179, 2681)]),
        ((1766, 2885), (283, 2603), [(247, 2596), (491, 2323), (734, 2194), (878, 2209), (1093, 2546), (1179, 2424), (1250, 2424), (1301, 2495), (1322, 2596), (1325, 2682), (1358, 2703), (1394, 2613), (1465, 2613), (1516, 2696), (1527, 2785), (1559, 2742), (1623, 2753), (1666, 2811), (1723, 2804), (1759, 2847), (1766, 2911), (1680, 2968), (1580, 2961), (1437, 3004), (1279, 3011), (1164, 2925), (1050, 3026), (792, 3097), (749, 2925), (433, 3011), (261, 2667)]),
        ((1809, 2867), (1981, 1996), [(1807, 2877), (1800, 2867), (1754, 2856), (1744, 2831), (1747, 2791), (1754, 2761), (1699, 2705), (1694, 2665), (1722, 2663), (1679, 2629), (1666, 2569), (1697, 2537), (1679, 2478), (1666, 2407), (1679, 2362), (1754, 2337), (1771, 2256), (1759, 2170), (1785, 2133), (1855, 2133), (1896, 2044), (1981, 1994), (2032, 2034), (2049, 2135), (2097, 2150), (2112, 2206), (2087, 2266), (2042, 2327), (2042, 2382), (2097, 2412), (2117, 2458), (2097, 2518), (1981, 2587), (1993, 2650), (1956, 2685), (1916, 2705), (1948, 2756), (1926, 2796), (1875, 2811), (1877, 2851), (1840, 2887)]),
        ((2248, 2930), (3538, 2711), [(2243, 2947), (2271, 2961), (2330, 2965), (2370, 2925), (2424, 2947), (2460, 2937), (2495, 2954), (2530, 2977), (2566, 3024), (2629, 3031), (2660, 2977), (2742, 3064), (2777, 3130), (2883, 3142), (2919, 3036), (3072, 3118), (3142, 3161), (3260, 3154), (3272, 3013), (3472, 3024), (3589, 2683), (3472, 2542), (3260, 2518), (3283, 2353), (3142, 2377), (2930, 2554), (2836, 2506), (2742, 2612), (2624, 2565), (2530, 2707), (2460, 2683), (2354, 2789), (2271, 2824), (2243, 2895)]),
        ((2172, 3314), (3608, 3624), [(2172, 3283), (2318, 3276), (2342, 3316), (2436, 3271), (2471, 3318), (2502, 3337), (2530, 3330), (2554, 3295), (2589, 3290), (2636, 3243), (2695, 3224), (2716, 3271), (2700, 3330), (2707, 3361), (2742, 3349), (2813, 3271), (2907, 3154), (3024, 3102), (3090, 3118), (3107, 3201), (3060, 3318), (3260, 3177), (3401, 3177), (3401, 3342), (3542, 3366), (3495, 3483), (3636, 3601), (3625, 3660), (3495, 3719), (3483, 3860), (3307, 3860), (3283, 4001), (3189, 3996), (2954, 3719), (2973, 3930), (2836, 3942), (2671, 3648), (2613, 3577), (2589, 3636), (2542, 3655), (2495, 3641), (2460, 3601), (2455, 3530), (2460, 3495), (2436, 3467), (2377, 3455), (2330, 3424), (2271, 3424), (2201, 3377)]),
        ((2083, 3366), (1659, 4712), [(2059, 3330), (2083, 3366), (2107, 3413), (2123, 3507), (2118, 3559), (2090, 3582), (2118, 3624), (2135, 3672), (2059, 3707), (2071, 3770), (2130, 3836), (2130, 3872), (2149, 3902), (2189, 3914), (2229, 3902), (2250, 3966), (2243, 4013), (2212, 4060), (2095, 4060), (2212, 4284), (2229, 4460), (2083, 4484), (2012, 4425), (1989, 4637), (1918, 4684), (1824, 4613), (1753, 4743), (1565, 4743), (1542, 4495), (1400, 4495), (1400, 4378), (1542, 4284), (1436, 4260), (1424, 4142), (1612, 4072), (1718, 4048), (1589, 4001), (1589, 3883), (1824, 3836), (1742, 3766), (1753, 3695), (1930, 3624), (1871, 3589), (1883, 3530), (1977, 3483), (1977, 3413), (2024, 3342)]),
    ],
}


# Leaflets of Polystichum munitum from two sheets, seen from above and from below.
FERN_UPPER = [
    ((2445, 1315), (1795, 1170), [(2450, 1318), (2450, 1290), (2420, 1230), (2100, 1080), (1900, 1090), (1770, 1170), (1900, 1190), (2060, 1240), (2320, 1335), (2380, 1405), (2415, 1400), (2440, 1340)]),
    ((2360, 1565), (1680, 1495), [(2366, 1568), (2360, 1540), (2320, 1480), (2100, 1400), (1900, 1390), (1660, 1495), (1950, 1520), (2150, 1580), (2270, 1640), (2290, 1670), (2320, 1665), (2350, 1580)]),
    ((1592, 3508), (790, 3520), [(1597, 3510), (1580, 3470), (1530, 3435), (1200, 3410), (950, 3400), (870, 3450), (770, 3515), (850, 3520), (930, 3500), (1100, 3540), (1480, 3570), (1510, 3625), (1545, 3600), (1585, 3520)]),
    ((1488, 3718), (685, 3710), [(1494, 3722), (1480, 3690), (1430, 3650), (1100, 3590), (850, 3585), (670, 3720), (840, 3680), (980, 3700), (1250, 3770), (1390, 3790), (1430, 3850), (1450, 3835), (1480, 3750)]),
    ((1393, 3945), (607, 4115), [(1400, 3948), (1385, 3930), (1330, 3890), (1130, 3870), (900, 3885), (590, 4110), (620, 4115), (720, 4030), (880, 4000), (1300, 4015), (1320, 4065), (1350, 4060), (1392, 3960)]),
    ((1195, 4366), (460, 4545), [(1202, 4368), (1190, 4350), (1130, 4315), (800, 4300), (650, 4340), (560, 4420), (440, 4550), (480, 4550), (640, 4450), (850, 4425), (1140, 4430), (1160, 4460), (1180, 4420), (1198, 4385)]),
    ((1110, 4568), (385, 4695), [(1116, 4570), (1105, 4550), (1060, 4515), (800, 4500), (550, 4560), (370, 4695), (400, 4695), (580, 4620), (780, 4620), (1030, 4630), (1070, 4680), (1090, 4650), (1112, 4590)]),
]
FERN_UNDER = [
    ((1578, 3362), (808, 2965), [(1584, 3366), (1590, 3330), (1590, 3230), (1540, 3280), (1400, 3170), (1000, 3050), (800, 2950), (830, 3020), (1000, 3170), (1300, 3310), (1510, 3385), (1545, 3375)]),
    ((1478, 3700), (620, 3255), [(1484, 3704), (1492, 3660), (1500, 3550), (1420, 3590), (1200, 3470), (800, 3320), (610, 3240), (700, 3350), (900, 3480), (1100, 3570), (1200, 3625), (1290, 3650), (1420, 3692)]),
    ((1600, 3202), (862, 2690), [(1608, 3206), (1620, 3130), (1618, 3070), (1570, 3110), (1490, 3090), (1400, 2985), (1360, 2965), (1250, 2890), (1000, 2755), (930, 2720), (855, 2665), (870, 2710), (950, 2790), (1150, 2960), (1350, 3110), (1500, 3190), (1590, 3210)]),
]


def scan(d, a, m):
    return d / a / f"{a}_2K-JPG_{m}.jpg"


def main():
    d, want = Path(sys.argv[1]), sys.argv[2:]
    todo = {
        "oak_bark": lambda n: bark(n, *(scan(d, "Bark001", m) for m in ("Color", "NormalGL", "Displacement")), metres=0.5),
        "grass_blades": lambda n: blades(n, *(scan(d, "Foliage001", m) for m in ("Color", "Opacity", "NormalGL")), keep=(1, 3, 0, 7)),
        "fly_agaric": lambda n: fly_agaric(n, Path(sys.argv[1]) / "fly_agaric"),
        "saguaro_skin": lambda n: skin(n, Path(sys.argv[1]) / "saguaro"),
        "spruce_bark": lambda n: bark(n, *(scan(d, "Bark006", m) for m in ("Color", "NormalGL", "Displacement")), metres=0.5, hue=0.4),
        "oak_leaves": lambda n: leaves(n, (l for sheet, cuts in OAK.items() for l in pressed(d / "sheets" / sheet, cuts)), (3, 2)),
        "fern_leaflets": lambda n: strips(n, chain(
            pressed(d / "sheets/KHD00053351.jpg", FERN_UPPER, paper=0.5),
            pressed(d / "sheets/KHD00053350.jpg", FERN_UNDER, paper=0.74)), (5, 2), under=3),
    }
    for name, make in todo.items():
        if not want or name in want:
            make(name)


main()
