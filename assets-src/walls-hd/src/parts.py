"""Building parts any faction's walls can be made from, on top of geom.Piece. Plain rules:
walls run along Y, the front is +X; a run is exactly one tile (y -0.5..0.5); stones of a periodic face interlock
with the next tile's; everything reaches 0.35-0.5 below ground so stepped tiles never show a gap."""
import math
import numpy as np
from geom import Piece, grid, prism, INF, n1, unit, rot

FOOT = -0.5      # how far under the ground solid walls go


def face_x(prof, side=1, shift=0.0):
    """pos(u, v, d) for a wall face: v is the height, prof(v) its x, side +1 the front or -1 the back."""
    def pos(u, v, d):
        e = 0.01
        s = (prof(v + e) - prof(v - e)) / (2 * e)
        n = unit((side, 0, -side * s))
        return np.array([prof(v), side * u + shift, v]) + n * d
    return pos


def face_pier(k, half, cx=0.0, cy=0.0):
    """One of a pier's four faces (k = 0 front, 1 +Y, 2 back, 3 -Y); half(v) -> (half x, half y). u is -1..1 times
    the face's half width at the foot, so stones narrow with the batter."""
    h0 = half(0.0)

    def pos(u, v, d):
        hx, hy = half(v)
        w0, w, out = (h0[1], hy, hx) if k in (0, 2) else (h0[0], hx, hy)
        e = 0.01
        a, b = half(v + e), half(v - e)
        sl = ((a[0] - b[0]) if k in (0, 2) else (a[1] - b[1])) / (2 * e)
        q = u * w / w0
        nn = 1 / math.sqrt(1 + sl * sl)
        o, zz = out + d * nn, v - d * nn * sl
        return np.array({0: (cx + o, cy + q, zz), 1: (cx - q, cy + o, zz), 2: (cx - o, cy - q, zz), 3: (cx + q, cy - o, zz)}[k])
    return pos


def core(p, mat, xf, xb, z0, z1, y0, y1, inset=0.055, lods=(0,), hi=True, far_only=False, n=None):
    """The wall's fill between faces xf(z) and xb(z). Its top follows the damage, in lumps."""
    dam = p._top is not None

    def T(x, y):
        return max(z0 + 0.05, min(z1, p.top(x, y) + 0.07 * n1(y * 9 + x * 5, p.seed)))

    def ring(y, k):
        """Section at y: up the back, over the top, down the front; k points a side."""
        P = []
        tb, tf = T(-0.4, y), T(0.2, y)
        for t in np.linspace(0, 1, k):
            z = z0 + (tb - z0) * t
            P.append((xb(z) + inset, y, z))
        for t in np.linspace(0, 1, k)[1:-1] if k > 2 else [0.5]:
            a, b = xb(tb) + inset, xf(tf) - inset
            x = a + (b - a) * t
            P.append((x, y, T(x, y)))
        for t in np.linspace(1, 0, k):
            z = z0 + (tf - z0) * t
            P.append((xf(z) - inset, y, z))
        return np.array(P)

    def mesh(ny, k):
        ys = np.linspace(y0, y1, ny + 1)
        G = np.array([ring(y, k) for y in ys])
        V, F = grid(G)
        m = G.shape[1]
        F = [tuple(reversed(f)) for f in F]
        F.append(tuple(range(m - 1, -1, -1)))
        F.append(tuple(range(ny * m, ny * m + m)))
        return V, F
    if hi:
        V, F = mesh(40 if dam else 30, 14)
        p.add_hi(mat, V, F, 'spoil' if dam else 'dense')
    for l in lods:
        ny = 1 if not dam else (n or {0: 9, 2: 6, 3: 4}[l])
        V, F = mesh(ny, 2)
        p.add_lo(V, F, (l,))


def pier(p, mat, half, z0, z1, cx=0.0, cy=0.0, cell=(0.34, 0.31), faces=(0, 1, 2, 3), jag=0.16, seed=5, far=(2, 3), fill='dstone', rows_far=1):
    """A battered block of fitted stone."""
    for k in faces:
        h = half(0.0)
        w = h[1] if k in (0, 2) else h[0]
        p.masonry(mat, face_pier(k, half, cx, cy), -w, w, z0, z1, cell=cell, seed=seed + k, jag=jag)

    def hull(ins, lods, hi, n):
        zs = np.linspace(z0, z1, n + 1)
        rings = []
        for z in zs:
            hx, hy = half(z)
            hx, hy = hx - ins, hy - ins
            c = [(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)]
            rings.append([np.array([cx + a, cy + b, min(z, max(z0 + 0.05, p.top(cx + a, cy + b)))]) for a, b in c])
        V = np.array([q for r in rings for q in r])
        F = [(i * 4 + j, i * 4 + (j + 1) % 4, i * 4 + 4 + (j + 1) % 4, i * 4 + 4 + j) for i in range(n) for j in range(4)]
        F.append(tuple(n * 4 + j for j in range(4)))
        if hi:
            # a dense lumpy copy
            m = 24
            G = []
            for i in range(m + 1):
                t = i / m
                z = z0 + (z1 - z0) * t
                hx, hy = half(z)
                hx, hy = hx - ins, hy - ins
                row = []
                for j in range(4 * m + 1):
                    s, f = divmod(j % (4 * m), m)
                    f = f / m * 2 - 1
                    a, b = [(f * hx, -hy), (hx, f * hy), (-f * hx, hy), (-hx, -f * hy)][s]
                    row.append((cx + a, cy + b, min(z, max(z0 + 0.05, p.top(cx + a, cy + b) - 0.02))))
                G.append(row)
            Vh, Fh = grid(np.array(G).transpose(1, 0, 2))
            p.add_hi(fill, Vh, Fh, 'dense')
            hx, hy = half(z1)
            hx, hy = hx - ins, hy - ins
            G = np.array([[(cx + a, cy + b, min(z1, max(z0 + 0.05, p.top(cx + a, cy + b) - 0.02 + (0.05 * n1(a * 7 + b * 11, p.seed) if p._top else 0)))) for b in np.linspace(-hy, hy, 40)] for a in np.linspace(-hx, hx, 40)])
            Vh, Fh = grid(G)
            p.add_hi('spoil' if p._top else fill, Vh, Fh, 'spoil' if p._top else 'dense')
        p.add_lo(V, F, lods)
    hull(0.055, (0,), True, rows_far)
    if far:
        hull(-0.012, far, False, rows_far)


def paving(p, mat, x0, x1, y0, y1, z, cell=(0.28, 0.28), periodic=False, seed=9, bulge=0.012, far=(2,), jag=0.12, lods=(0,)):
    """Flat slabs, their tops at z."""
    pos = lambda u, v, d: np.array([-v, u, z - bulge + d])      # u along Y, v toward the back
    if periodic:
        p.masonry(mat, pos, y0, y1, -x1, -x0, cell=cell, periodic=True, seed=seed, bulge=bulge, jag=jag, lods=lods)
    else:
        p.masonry(mat, pos, y0, y1, -x1, -x0, cell=cell, seed=seed, bulge=bulge, jag=jag, lods=lods)
    if far:
        p.add_lo([(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z)], [(0, 1, 2, 3)], far)


def coping(p, x, zr, ze, w, y0, y1, lose=0.0, far=(2, 3), pitch=0.112, soffit='black', seed=3, ridge=True):
    """A small tiled gable along the wall: ridge (x, zr), eaves at x +- w, ze."""
    L = y1 - y0
    H = zr - ze
    sl = math.hypot(w, H)
    n = (H / sl, w / sl)
    for s in (1, -1):
        pos = lambda u, v, d, s=s: np.array([x + s * (w * (1 - v / sl) + n[0] * d), (y0 + u) if s > 0 else (y1 - u), ze + H * v / sl + n[1] * d])
        p.tiles(pos, L, sl, pitch=pitch, lose=lose, seed=seed + s, low=far)
    # the boards under the tiles
    segs = 1 if not p._top else 8
    for i in range(segs):
        a, b = y0 + L * i / segs, y0 + L * (i + 1) / segs
        m = (a + b) / 2
        if p.top(x, m) < zr - 0.1:
            continue
        tri = lambda y: np.array([(x + w * 0.97, y, ze - 0.03), (x + w * 0.97, y, ze - 0.004), (x, y, zr - 0.012), (x - w * 0.97, y, ze - 0.004), (x - w * 0.97, y, ze - 0.03)])
        V, F = prism(tri(b), tri(a))
        p.add_hi(soffit, V, F, 'fine', np.eye(3)[:, [1, 0, 2]])
        p.add_lo(V, F, (0, 2, 3) if p._top else (0, 2))
        if 3 in far and not p._top:
            p.add_lo(V, F[-2:] + [f for f in F[:5] if 4 in f and 0 in f], (3,))
    if ridge:
        ks = np.linspace(y0, y1, 9 if p._top else 2)
        for a, b in zip(ks, ks[1:]):
            p.box('tile', (x, (a + b) / 2, zr + 0.025), (0.095, b - a, 0.07), lods=(0, 2, 3), grain=1)
            if p.top(x, (a + b) / 2) > zr + 0.06:
                p.log('tile', (x, a, zr + 0.068), (x, b, zr + 0.068), 0.042, lods=(0,), sides=7, wob=0.0)


def hip_roof(p, cx, cy, hx, hy, z, H, up=0.1, lose=0.0, pitch=0.115, far=(2, 3), segv=3, soffit='raw', hips=True, finial=True, trunc=0.0, seed=3):
    """A curved four-sided tiled roof, corners turned up; eaves at (+-hx, +-hy), z; rises H. `trunc` 0..1 cuts it
    off part-way (a skirt roof round a wall)."""
    tmax = 1 - trunc
    for k in range(4):
        w, run = (hy, hx) if k in (0, 2) else (hx, hy)      # half eave, horizontal run
        sl = math.hypot(run, H)
        nn = (H / sl, run / sl)

        def pos(u, v, d, k=k, w=w, run=run, sl=sl, nn=nn):
            t = v / sl
            q = u - w
            c = abs(q) / w
            zz = z + H * (0.62 * t + 0.38 * t * t) + up * c ** 3 * (1 - t) ** 2 + nn[1] * d
            o = run * (1 - t) + nn[0] * d
            return np.array({0: (cx + o, cy + q, zz), 1: (cx - q, cy + o, zz), 2: (cx - o, cy - q, zz), 3: (cx + q, cy - o, zz)}[k])
        vm = lambda u, w=w, sl=sl: max(0.0, min(sl * tmax, sl * (1 - abs(u - w) / w)))
        p.tiles(pos, 2 * w, sl, pitch=pitch, vmax=vm, lose=lose, segv=segv, low=far, seed=seed + k, ribs=trunc == 0)
        # rafters and boards below
        n = max(3, int(w / 0.09))
        for i in range(n):
            u = 2 * w * (i + 0.5) / n
            L = vm(u)
            if L > 0.1 and trunc == 0.0:
                a, b = pos(u, 0.015, -0.055), pos(u, min(L, sl * 0.5), -0.06)
                p.beam(soffit, a, b, 0.035, 0.035, lods=())
        ts = np.linspace(0, tmax, 4)
        for l, tt in ((0, ts), (2, np.array([0, tmax])), (3, np.array([0, tmax]))):
            if l and l not in far:
                continue
            m = 6 if p._top else 1
            for i in range(m):
                gs = (0, 1) if m > 1 else ((0, .12, .3, .7, .88, 1) if l in (0, 2) else (0, .25, .75, 1))     # follows the turned-up corners
                G = np.zeros((len(gs), len(tt), 3))
                for j, t in enumerate(tt):
                    e = w * (1 - t)
                    for gi, g in enumerate(gs):
                        q = -e + 2 * e * (i + g) / m
                        G[gi, j] = pos(w + q, t * sl, (-0.035, 0, -0.016 - 0.12 * t, -0.004 - 0.12 * t)[l])      # far off it all but meets the tiles at the eave, and dives under their sag
                c = G.mean((0, 1))
                if p.top(c[0], c[1]) < c[2] + 0.05:
                    continue
                V, F = grid(G[::-1])
                p.add_lo(V, F, (l,))
                if l == 0:
                    D = np.zeros((14, 14, 3))
                    for a in range(14):
                        for b in range(14):
                            t = tmax * b / 13
                            e = w * (1 - t)
                            D[a, b] = pos(w - e + 2 * e * (i + a / 13) / m, t * sl, -0.035)
                    V, F = grid(D[::-1])
                    p.add_hi(soffit, V, F, 'dense', np.eye(3)[:, [1, 0, 2]] if k in (0, 2) else None)
        # the eave board, closing the edge between tiles and boards
        m = 6
        for i in range(m):
            a, b = pos(2 * w * i / m, 0.0, -0.012), pos(2 * w * (i + 1) / m, 0.0, -0.012)
            p.beam('black', a, b, 0.03, 0.045, lods=(0,))
        if hips:
            m = 4
            cs = [pos(0.0 + w * t, sl * t, 0.02) for t in np.linspace(0, tmax, m + 1)]
            for a, b in zip(cs, cs[1:]):
                e = unit(b - a) * 0.025
                p.beam('tile', a - e, b + e, 0.085, 0.085, lods=(0,), recipe='beam')
            if 2 in far:        # two lengths far off; they take their picture from the near hip, as a second dense one would shade it black
                for a, b in ((cs[0], cs[2]), (cs[2], cs[4])):
                    n = len(p.hi)
                    p.beam('tile', a, b, 0.085, 0.075, lods=(2,))
                    del p.hi[n:]
            o = cs[0]
            if o[2] < p.top(o[0], o[1]):      # ogre tile at the corner
                d = unit(cs[0] - cs[1])
                p.beam('tile', o - d * 0.01, o + d * 0.03 + np.array([0, 0, 0.02]), 0.10, 0.12, lods=(0,))
    if finial and trunc == 0.0 and p.top(cx, cy) > z + H:
        zt = z + H
        p.box('tile', (cx, cy, zt + 0.02), (0.2, 0.2, 0.10), lods=(0, 2))
        for a, b, r0, r1 in ((0.05, 0.12, 0.09, 0.05), (0.12, 0.20, 0.05, 0.085), (0.20, 0.28, 0.085, 0.04), (0.28, 0.52, 0.028, 0.006)):
            p.log('bronze', (cx, cy, zt + a), (cx, cy, zt + b), r0, r1, lods=(0,), sides=10, wob=0)
        p.log('bronze', (cx, cy, zt + 0.05), (cx, cy, zt + 0.5), 0.07, 0.01, lods=(2, 3), sides=4, wob=0)


def nobori(p, x, y, z0, z1, w=0.34, dirn=(0, 1, 0), pole=0.022, drop=None, tatter=0.0, crest=True, lods=(0, 2, 3)):
    """A tall banner on its pole: the clan's cloth in the side's colour."""
    d = unit(dirn)
    P = np.array([x, y, 0.0])
    t = p.top(x, y)
    p.log('timber', P + (0, 0, z0), P + (0, 0, z1), pole, pole * 0.8, lods=lods, sides=7, low=3, fat=1.5)
    if t < z1:
        return
    p.log('timber', P + d * -0.03 + (0, 0, z1 - 0.06), P + d * (w + 0.03) + (0, 0, z1 - 0.06), 0.014, lods=(0,), sides=5)
    p.log('bronze', P + (0, 0, z1 - 0.01), P + (0, 0, z1 + 0.09), 0.028, 0.004, lods=(0,), sides=6, wob=0)
    h = drop or min(1.25, (z1 - z0) * 0.6)
    p.cloth(P + d * 0.02 + (0, 0, z1 - 0.07), d, (0, 0, -1), w, h, wave=0.035, lods=lods, nu=4, nv=8, crest=w * 0.8 if crest else 0, tatter=tatter)


def lantern(p, x, y, z, r=0.065, h=0.17):
    """A paper lantern hanging with its top at z."""
    if p.top(x, y) < z:
        return
    p.log('black', (x, y, z - 0.03), (x, y, z), r * 0.6, lods=(0,), sides=8, wob=0)
    V = []
    prof = [(0.55, 0), (0.9, 0.18), (1, 0.5), (0.9, 0.82), (0.55, 1)]
    for l, s in ((0, 10), (2, 4)):
        G = np.array([[(x + math.cos(-2 * math.pi * j / s) * r * a, y + math.sin(-2 * math.pi * j / s) * r * a, z - 0.03 - h * b) for a, b in prof] for j in range(s + 1)])
        V, F = grid(G)
        p.add_lo(V, F, (l,), smooth=True)
    m, s = 40, 24
    G = np.array([[(x + math.cos(2 * math.pi * j / s) * r * a, y + math.sin(2 * math.pi * j / s) * r * a, z - 0.03 - h * t)
                   for t in np.linspace(0, 1, m) for a in [(0.55 + 0.45 * math.sin(math.pi * min(1, max(0, t))) ** 0.6) * (1 - 0.03 * (math.cos(t * 50) > 0.6))]] for j in range(s + 1)])
    V, F = grid(G)
    p.add_hi('paper', V, [tuple(reversed(f)) for f in F], 'dense')
    p.log('black', (x, y, z - h - 0.055), (x, y, z - h - 0.03), r * 0.6, lods=(0,), sides=8, wob=0)


def studs(p, pts, n, r=0.016, mat='bronze', lods=()):
    """Domed nail covers at pts, facing n: baked detail unless lods are given."""
    n = unit(n)
    for q in pts:
        q = np.asarray(q, float)
        if q[2] < p.top(q[0], q[1]):
            p.log(mat, q, q + n * r * 0.8, r, r * 0.55, lods=lods, sides=6, wob=0, cut=False)


def crack_line(pts):
    """Distance to a jagged polyline [(y, z)..] seen from the front (every x)."""
    P = np.array(pts, float)

    def d(x, y, z):
        q = np.array([y, z])
        best = 9.0
        for a, b in zip(P, P[1:]):
            t = np.clip(np.dot(q - a, b - a) / np.dot(b - a, b - a), 0, 1)
            best = min(best, float(np.linalg.norm(q - a - (b - a) * t)))
        return best
    return d


def spill(p, n, xr, yr, size=(0.06, 0.17), avoid=None, h=None, mats=('stone',), lods=(0,)):
    """Loose rubble over an area; `avoid(x, y)` keeps a place clear, h(x, y) is the ground it lies on."""
    r = p.rng
    k = 0
    while k < n:
        x, y = r.uniform(*xr), r.uniform(*yr)
        k += 1
        if p.fp:
            x, y = max(-p.fp[0] + 0.06, min(p.fp[0] - 0.06, x)), max(-p.fp[1] + 0.06, min(p.fp[1] - 0.06, y))
        if avoid and avoid(x, y):
            continue
        p.rubble([(x, y, h(x, y) if h else 0.0)], size, mats[r.randrange(len(mats))], lods)
