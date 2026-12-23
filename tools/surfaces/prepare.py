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


def bark(name, color, normal, height, metres):
    """`metres` is the width of the scan in reality. Strips of it are laid side by side, each shifted up the trunk."""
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
    save(display(lin), OUT / f"{name}_color.jpg", 86)
    save(out[1], OUT / f"{name}_normal.jpg", 86)
    save(out[2], OUT / f"{name}_height.jpg", 86)
    print(name, "average colour, linear:", lin.mean((0, 1)).round(3))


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


def pressed(sheet, cuts, size=1000):
    """Leaves from a photographed herbarium sheet, cut out by hand: (foot, tip, rough outline), in pixels of the sheet.

    The outline only has to be exact where a leaf lies against another; elsewhere the pale paper marks the edge. A dried leaf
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
        leaf = np.asarray(inside) & (c.max(2) - 0.6 * (c.max(2) - c.min(2)) < 0.55)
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


def leaves(name, sheets, grid, detail=0.008):
    """`sheets` gives colour, cover and normals of pictures that hold one or more leaves, tips up."""
    cols, rows = grid
    cw, ch = SIZE // cols, SIZE // rows
    color = np.full((SIZE, SIZE, 3), 0.5, np.float32)
    normal = np.tile(np.array([0.5, 0.5, 1.0], np.float32), (SIZE, SIZE, 1))
    cover = np.zeros((SIZE, SIZE), bool)
    lines, cell = [], 0
    for c, a, n in sheets:
        a = filled(grow(grow(a, 2), -4))
        for comp in components(a):
            if len(comp) < a.size * 0.008 or cell >= cols * rows:
                continue
            m = np.zeros(a.shape, bool)
            m[tuple(comp.T)] = True
            # Drop the stalk: rows at the foot that are only a few pixels wide.
            y1, y0 = comp[:, 0].max(), comp[:, 0].min()
            while m[y1].sum() < 0.075 * (y1 - y0):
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
            place = base + verts[:, 1:2] * length * axis + verts[:, 0:1] * length * side + [ox, oy]
            wide = max(two[:, 0].max(), 0) - min(one[:, 0].min(), 0)
            lines.append(f"leaf {lobes(one, two)} {wide:.4f}")
            lines += [f"v {x:.4f} {z:.4f} {u / SIZE:.5f} {1 - v / SIZE:.5f}" for (x, z), (u, v) in zip(verts, place)]
            lines += [f"t {i} {j} {k}" for i, j, k in tris]
            print(name, "leaf", cell, "lobes", lobes(one, two), "width", round(wide, 3), "points", len(verts), "triangles", len(tris))
            cell += 1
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
    grey = np.full(3, display(np.float32(0.5)), np.float32)
    color[~cover] = grey
    save(color, OUT / f"{name}_color.jpg", 88)
    save(normal, OUT / f"{name}_normal.jpg", 86)
    (OUT / f"{name}.mesh").write_text("# From tools/surfaces/prepare.py. leaf lobes width | v across along u v | t corners\n" + "\n".join(lines) + "\n")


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


def scan(d, a, m):
    return d / a / f"{a}_2K-JPG_{m}.jpg"


def main():
    d, want = Path(sys.argv[1]), sys.argv[2:]
    todo = {
        "oak_bark": lambda n: bark(n, *(scan(d, "Bark001", m) for m in ("Color", "NormalGL", "Displacement")), metres=0.5),
        "oak_leaves": lambda n: leaves(n, (l for sheet, cuts in OAK.items() for l in pressed(d / "sheets" / sheet, cuts)), (3, 2)),
    }
    for name, make in todo.items():
        if not want or name in want:
            make(name)


main()
