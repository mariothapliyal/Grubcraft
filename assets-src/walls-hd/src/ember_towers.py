"""The six Ember towers: Watchtower, Ballista Yagura, Horoku Tower and their second levels, each whole, going up,
damaged, with its top shot away, brought down, and cut into falling chunks.

Two tiles square, the front (door, and the engine's aim) at -Y, which is +Z in the game."""
import math
from functools import partial
import numpy as np
from geom import Piece, frame, grid, n1, prism, rot, unit
from parts import hip_roof, lantern, nobori, pier, spill, studs
from ember_gates import finish

Piece = partial(Piece, fp=(1.0, 1.0))        # wreckage stays inside the footprint

ALL = (0, 2, 3)
CORNERS = [(-1, -1), (1, -1), (1, 1), (-1, 1)]


# ================================================================ small makers
def lathe(p, mat, c, prof, sides=10, lods=ALL, low=(6, 4), lowprof=None, scale=None):
    """A turned shape: prof is [(radius, height)..] from the foot up."""
    c = np.asarray(c, float)
    if c[2] > p.top(c[0], c[1]) - 0.05:
        return

    def make(s, pr):
        G = np.array([[(c[0] + r * math.cos(2 * math.pi * j / s), c[1] + r * math.sin(2 * math.pi * j / s), c[2] + z) for r, z in pr] for j in range(s + 1)])
        return grid(G)
    R = np.array(prof, float)
    t = np.concatenate([[0], np.cumsum(np.hypot(*np.diff(R, axis=0).T))])
    q = np.linspace(0, t[-1], 26)
    p.add_hi(mat, *make(36, list(zip(np.interp(q, t, R[:, 0]), np.interp(q, t, R[:, 1])))), 'dense', cyl=None, scale=scale)
    for l in lods:
        k, pr = sides if l == 0 else low[0 if l == 2 else 1], prof if l == 0 else (lowprof or prof)
        p.add_lo(*make(k, pr), (l,), smooth=True)
        if pr[0][0] > 0.03:         # and its underside
            V = np.array([(c[0] + pr[0][0] * math.cos(2 * math.pi * j / k), c[1] + pr[0][0] * math.sin(2 * math.pi * j / k), c[2] + pr[0][1]) for j in range(k)])
            m = p.lo[-1]['c']
            p.add_lo(V, [tuple(range(k - 1, -1, -1))], (l,), smooth=True)
            p.lo[-1]['c'] = m           # stays with its bowl when the tower is sawn


def sweep(p, mat, pts, w, h, up=(0, 0, 1), lods=ALL, taper=None):
    """A bent timber (a bow's limb) through pts, w wide and h deep, thinning by `taper` along its length."""
    P = np.array(pts, float)
    m = P.mean(0)
    if m[2] > p.top(m[0], m[1]):
        return
    taper = taper or (lambda t: 1.0)

    def make(P, k, r):
        n = len(P)
        rings = []
        for i in range(n):
            d = unit(P[min(i + 1, n - 1)] - P[max(i - 1, 0)])
            F = frame(d, up)
            t = taper(i / (n - 1))
            sec = []
            for j in range(k):
                a = 2 * math.pi * (j + 0.5) / k
                x, y = math.cos(a), math.sin(a)
                e = 1 / max(abs(x), abs(y)) if k > 4 else math.sqrt(2)
                e = e * (1 - r) + r
                sec.append(P[i] + F[:, 1] * x * e * w * t / 2 + F[:, 2] * y * e * h * t / 2)
            rings.append(sec)
        V = np.array([q for s in rings for q in s])
        F = [(i * k + j, i * k + (j + 1) % k, (i + 1) * k + (j + 1) % k, (i + 1) * k + j) for i in range(n - 1) for j in range(k)]
        F += [tuple(range(k - 1, -1, -1)), tuple((n - 1) * k + j for j in range(k))]
        return V, F
    s = np.linspace(0, len(P) - 1, 40)
    i = np.minimum(s.astype(int), len(P) - 2)
    dense = P[i] + (P[i + 1] - P[i]) * (s - i)[:, None]
    for _ in range(3):
        dense[1:-1] = (dense[:-2] + 2 * dense[1:-1] + dense[2:]) / 4
    p.add_hi(mat, *make(dense, 16, 0.25), 'dense', frame(P[-1] - P[0], up))
    for l in lods:
        q = {0: np.linspace(0, 39, 9), 2: np.linspace(0, 39, 4), 3: np.linspace(0, 39, 3)}[l].astype(int)
        p.add_lo(*make(dense[q], 8 if l == 0 else 4, 0.25), (l,), smooth=l == 0)


def pot(p, c, s=1.0, lit=True, lods=ALL):
    """A clay fire-pot with a roped belly; a lit one glows at the mouth."""
    prof = [(0.09, 0.0), (0.18, 0.08), (0.205, 0.2), (0.16, 0.32), (0.095, 0.38), (0.115, 0.43)]
    lathe(p, 'clay', c, [(a * s, b * s) for a, b in prof], lods=lods, low=(6, 4), lowprof=[(a * s, b * s) for a, b in (prof[0], prof[2], prof[5])])
    c = np.asarray(c, float)
    lathe(p, 'ember' if lit else 'rope', c + (0, 0, 0.415 * s), [(0.111 * s, 0), (0.07 * s, 0.03 * s), (0.001, 0.045 * s)], sides=10, lods=lods, low=(6, 4))
    p.lashing(c + (0, 0, 0.215 * s), (0, 0, 1), 0.200 * s, 0.07 * s, lods=(0,), turns=3)


def brazier(p, x, y, z, s=1.0, legs=True):
    if p.top(x, y) < z + 0.3:
        return
    if legs:
        for k in range(3):
            a = 2 * math.pi * k / 3 + 0.4
            p.beam('iron', (x + 0.15 * s * math.cos(a), y + 0.15 * s * math.sin(a), z), (x + 0.05 * s * math.cos(a), y + 0.05 * s * math.sin(a), z + 0.40 * s), 0.028, lods=(0,))
        p.log('iron', (x, y, z), (x, y, z + 0.40 * s), 0.05 * s, lods=(2,), sides=4, wob=0)
        p.hi.pop()
    lathe(p, 'iron', (x, y, z + (0.36 * s if legs else 0)), [(0.05 * s, 0), (0.18 * s, 0.06 * s), (0.22 * s, 0.2 * s), (0.19 * s, 0.2 * s), (0.17 * s, 0.13 * s)], sides=10, low=(6, 4),
          lowprof=[(0.07 * s, 0), (0.22 * s, 0.2 * s), (0.17 * s, 0.13 * s)])
    lathe(p, 'ember', (x, y, z + (0.36 * s if legs else 0) + 0.13 * s), [(0.18 * s, 0), (0.12 * s, 0.07 * s), (0.001, 0.10 * s)], sides=8, low=(6, 4))


def ladder(p, a, b, w=0.19, along=(0, 1, 0), mat='timber', lods=(0, 2)):
    a, b, d = np.asarray(a, float), np.asarray(b, float), unit(along)
    for s in (-1, 1):
        p.beam(mat, a + d * s * w, b + d * s * w, 0.05, 0.05, lods=lods + ((3,) if s > 0 else ()))
    n = max(3, int(np.linalg.norm(b - a) / 0.21))
    for i in range(1, n):
        q = a + (b - a) * i / n
        p.log(mat, q - d * (w + 0.03), q + d * (w + 0.03), 0.017, lods=(0,), sides=5, wob=0.05)


# ================================================================ the parts every tower shares
def side(k):
    """Outward and along (rightwards as seen from outside) for side k; k = 0 is the front."""
    a = math.pi / 2 * (k - 1)
    return np.array([math.cos(a), math.sin(a), 0.0]), np.array([-math.sin(a), math.cos(a), 0.0])


UP = np.array([0, 0, 1.0])


def line_boards(p, n):
    """Gives the boards under a broken roof an upper side, seen where its tiles are gone; under a whole one it bends the
    third level's boards, which are straight where the tiles sag, below them."""
    for q in p.lo[n:]:
        N = sum(np.cross(q['V'][f[1]] - q['V'][f[0]], q['V'][f[2]] - q['V'][f[0]]) for f in q['F'])
        if len(q['F']) <= 6 and N[2] < -0.5 * np.linalg.norm(N) and np.ptp(q['V'] @ unit(N)) < 0.25:
            if not p._top:
                if 2 in q['lods'] and 0 not in q['lods'] and all(len(f) == 4 for f in q['F']):
                    V, F, H = list(q['V']), [], np.ptp(q['V'][:, 2])
                    for f in q['F']:
                        i = min(range(4), key=lambda i: V[f[i]][2] + V[f[(i + 1) % 4]][2])
                        a, b, c, d = f[i:] + f[:i]
                        n = len(V)
                        V += [(V[a] + V[d]) / 2 - (0, 0, 0.11 * H), (V[b] + V[c]) / 2 - (0, 0, 0.11 * H)]
                        F += [(a, b, n + 1, n), (n, n + 1, c, d)]
                    q.update(V=np.array(V), F=F)
                continue
            p.add_lo(q['V'], [tuple(reversed(f)) for f in q['F']], q['lods'])


def halves(p, chunks):
    """Saws what lies across the middle in two, and puts a dark solid inside each falling half, so that
    its sawn side doesn't show through to the sky. Only the chunks have the solid."""
    tag = lambda q: 'k:' + str(next(n for n, fn in chunks.items() if fn(q)))
    new, caps = [], []
    for q in list(p.lo):        # boards and the farthest roofs are single sheets: give the chunks their backs
        down = all(np.cross(q['V'][f[1]] - q['V'][f[0]], q['V'][f[2]] - q['V'][f[0]])[2] <= 1e-9 for f in q['F'])
        if q['tag'] in ('roof', 'skirt') and (q['lods'] == (3,) or down):
            p.tag = q['tag'] + ' back'
            p.add_lo(q['V'], [tuple(reversed(f)) for f in q['F']], (3,))
    for q in p.lo:
        x = q['V'][:, 0]
        if q['smooth'] or min(x.max(), -x.min()) < 0.12:
            new.append(q)
            continue
        for sx in (1, -1):
            V, F, seen = [], [], {}
            for f in q['F']:
                P, D, out = q['V'][list(f)], q['V'][list(f), 0] * sx, []
                for i in range(len(f)):
                    j = (i + 1) % len(f)
                    if D[i] >= 0:
                        out.append(P[i])
                    if (D[i] > 0 > D[j]) or (D[i] < 0 < D[j]):
                        out.append(P[i] + (P[j] - P[i]) * D[i] / (D[i] - D[j]))
                ids = []
                for v in out:
                    k = seen.setdefault(tuple(np.round(v, 6)), len(V))
                    if k == len(V):
                        V.append(v)
                    if k not in ids:
                        ids.append(k)
                if len(ids) > 2 and max(abs(V[k][0]) for k in ids) > 1e-5:
                    F.append(tuple(ids))
            if F:
                V = np.array(V)
                new.append(dict(q, V=V, F=F, c=V.mean(0), lo=V.min(0), hi=V.max(0)))
                E = {(a, b) for f in F for a, b in zip(f, f[1:] + f[:1])}       # close the sawn end, for the chunks only
                nxt = {b: a for a, b in E if (b, a) not in E and abs(V[a][0]) < 1e-6 and abs(V[b][0]) < 1e-6}
                while nxt:
                    i0, j = nxt.popitem()
                    loop = [i0]
                    while j != i0 and j in nxt:
                        loop.append(j)
                        j = nxt.pop(j)
                    if j != i0:
                        loop.append(j)
                    if len(loop) > 2:
                        caps.append((V[loop], [tuple(range(len(loop)))], q['lods'], tag(new[-1])))
    for l in (0, 2):        # the cut side of a big roof, filled up to the edge of its first row of tiles
        for sx in (1, -1):
            n = tag(dict(c=np.array([sx * 0.3, 0, 99.0]), tag='roof'))
            M = [q['V'] for q in new if q['tag'] == 'roof' and l in q['lods'] and len(q['F']) > 3 and np.ptp(q['V'][:, 0]) < 0.2 and np.ptp(q['V'][:, 1]) > 0.5 and tag(q) == n]
            if not M:
                continue
            M = np.vstack(M)
            x0 = (M[:, 0] * sx).min()
            M = M[M[:, 0] * sx < x0 + 0.02]
            z0 = M[:, 2].min()
            for sy in (1, -1):
                E = {}
                for v in M[M[:, 1] * sy > 0]:
                    k = round(float(v[1]), 2)
                    E[k] = min(E.get(k, 99), float(v[2]))
                if len(E) < 2:
                    continue
                k = sorted(E)
                m = len(k)
                V = np.array([((x0 + 0.004) * sx, y, E[y] + 0.012) for y in k] + [((x0 + 0.004) * sx, y, z0 - 0.02) for y in k])
                F = [(i, i + 1, i + 1 + m, i + m) for i in range(m - 1)]
                caps.append((V, F if sx > 0 else [tuple(reversed(f)) for f in F], (l,), n))
    p.lo = new
    for V, F, lods, t in caps:
        p.tag = t
        p.add_lo(V, F, lods)
    for a, b, cy, *lods in p.fill:
        for sx in (-1, 1):
            V = np.array([(x * sx, y * h[1] + cy, h[2]) for h in (a, b) for x, y in ((0, -1), (h[0], -1), (h[0], 1), (0, 1))])
            F = [(3, 2, 1, 0), (4, 5, 6, 7)] + [(i, (i + 1) % 4, (i + 1) % 4 + 4, i + 4) for i in range(4)]
            p.tag = tag(dict(c=V.mean(0)))
            p.add_lo(V, F if sx > 0 else [tuple(reversed(f)) for f in F], lods[0] if lods else ALL)


def footing(p, h, foot=0.94, head=0.86):
    p.tag = 'base'
    p.fill = [((foot - 0.07, foot - 0.07, -0.35), (head - 0.13, head - 0.13, h - 0.04), 0)]
    pier(p, 'stone', lambda z: (foot - (foot - head) * z / h,) * 2, -0.36, h, cell=(0.32, 0.29), jag=0.16)


def room(p, z0, z1, hw=0.72, wall='plaster', peel=0.3, vents=False):
    """The walled storey: sills, posts, plaster over weatherboards, a door behind a noren at the front."""
    whole = not p._top
    H = z1 - z0
    p.fill.append(((hw - 0.06, hw - 0.06, z0 - 0.02), (hw - 0.06, hw - 0.06, z1 - 0.02), 0))
    p.tag = 'frame'
    for sx, sy in CORNERS:
        p.box('timber', (sx * hw, sy * hw, (z0 + z1) / 2), (0.16, 0.16, H), lods=ALL, grain=2)
    for k in range(4):
        d, s = side(k)
        at = lambda u, z, o=0.0: d * (hw + o) + s * u + UP * z
        p.tag = 'frame'
        if k:
            p.beam('black', at(-hw, z0 + 0.05), at(hw, z0 + 0.05), 0.15, 0.10, lods=(0, 2))
        p.beam('black', at(-hw - 0.05, z1 - 0.05), at(hw + 0.05, z1 - 0.05), 0.15, 0.11, lods=(0, 2))
        for u in ((-0.29, 0.29) if k == 0 else (0.0,)):
            p.beam('timber', at(u, z0), at(u, z1), 0.13, 0.13, lods=(0,), up=d)
        p.tag = 'wall'
        zb = z0 + 0.10 + (H - 0.2) * 0.36          # boards below, plaster above
        bays = ((-hw + 0.08, -0.355), (0.355, hw - 0.08)) if k == 0 else ((-hw + 0.08, -0.065), (0.065, hw - 0.08))
        for a, b in bays:
            hole = None
            if whole and not vents and b - a > 0.4:
                m, v = (b - a) / 2, (z1 - 0.10 - zb) * 0.42
                hole = [(m - 0.035, v), (m + 0.035, v), (m + 0.035, v + 0.30), (m - 0.035, v + 0.30)]
            p.panel(wall, at(a, zb, 0.0), s, UP, 0.07, b - a, z1 - 0.10 - zb, hole=hole, lods=(0,), peel=peel)
            n = max(2, round((b - a) / 0.125))
            for i in range(n):
                w = (b - a) / n
                p.beam('black', at(a + w * (i + 0.5), z0 + 0.08, 0.015), at(a + w * (i + 0.5), zb + 0.02 + 0.008 * (i % 2), 0.015), w - 0.006, 0.05, lods=(0,), up=d, recipe='plank')
            if vents:       # furnace slits glowing in the soot-black wall
                for zz, ww in ((zb + 0.18, 0.11), (zb + 0.30, 0.09)):
                    c = at((a + b) / 2, zz, 0.036)
                    if p.top(c[0], c[1]) > zz:
                        p.beam('ember', c - s * ww, c + s * ww, 0.03, 0.045, lods=(0, 2), up=UP, recipe='fine')
                        p.beam('iron', c - s * (ww + 0.03) + UP * 0.04, c + s * (ww + 0.03) + UP * 0.04, 0.06, 0.02, lods=(0,), recipe='fine')
        if whole:           # far away a side is one slab, and the door a dark board
            p.panel(wall, at(-hw, zb), s, UP, 0.07, 2 * hw, z1 - 0.05 - zb, lods=(2, 3), peel=peel)
            p.hi.pop()
            p.panel('black', at(-hw, z0), s, UP, 0.10, 2 * hw, zb - z0, lods=(2, 3))
            p.hi.pop()
        else:
            p.panel(wall, at(-hw, z0), s, UP, 0.08, 2 * hw, H - 0.05, lods=(2, 3), peel=peel)
            p.hi.pop()
        p.tag = 'trim'
        for a, b in bays if k == 0 else ((-hw + 0.08, hw - 0.08),):
            p.beam('lacquer', at(a, zb + 0.03, 0.045), at(b, zb + 0.03, 0.045), 0.07, 0.065, lods=(0, 2))
        for u in (-hw, hw):
            studs(p, [at(u, z, 0.085) for z in (z0 + 0.12, z1 - 0.12)], d, 0.026, 'bronze')
    # the door
    p.tag = 'wall'
    d, s = side(0)
    dh = min(1.12, H - 0.35)
    for i in range(4):
        y = -hw + 0.03
        p.box('black', (-0.225 + 0.114 * i + 0.057 - 0.003, y, z0 + dh / 2), (0.108, 0.04, dh), lods=(0,), grain=2, recipe='plank')
    p.box('timber', (0, -hw - 0.01, z0 + dh + 0.05), (0.60, 0.14, 0.10), lods=(0,), grain=0)
    p.panel(wall, (-0.23, -hw, z0 + dh + 0.10), s, UP, 0.07, 0.46, max(0.05, H - dh - 0.2), lods=(0,), peel=peel)
    p.tag = 'trim'
    for z in (z0 + 0.25, z0 + dh - 0.2):
        p.box('iron', (0, -hw + 0.0, z), (0.45, 0.025, 0.05), lods=(0,), recipe='fine')
    p.tag = 'railcloth'
    if p.top(0, -hw) > z0 + dh:
        for sx in (-1, 1):
            p.cloth((sx * 0.112 - 0.105, -hw - 0.095, z0 + dh + 0.04), s, -UP, 0.21, dh * 0.52, wave=0.014, lods=(0, 2), nu=3, nv=4, N=d)


def skirt(p, z, lose=0.0, hw=0.99):
    p.tag = 'skirt'
    n = len(p.lo)
    hip_roof(p, 0, 0, hw, hw, z, 0.72, up=0.10, trunc=0.62, segv=2, pitch=0.116, lose=lose, finial=False)
    line_boards(p, n)
    p.fill = getattr(p, 'fill', []) + [((0.84, 0.84, z - 0.05), (0.68, 0.68, z + 0.20), 0)]
    p.box('black', (0, 0, z + 0.27), (1.42, 1.42, 0.06), lods=(0, 2), grain=1)
    # brackets under the eave
    for k in range(4):
        d, s = side(k)
        for u in (-0.72, 0.0, 0.72):
            p.beam('timber', d * 0.72 + s * u + UP * (z - 0.22), d * 0.92 + s * u + UP * (z - 0.03), 0.055, 0.06, lods=(0,))


def stilts(p, z0, zd, tops, px=0.62, lean=0.03, half=0.77):
    """Four lashed posts, cross-braced, carrying the deck; tops: the height of each corner post."""
    p.tag = 'posts'
    at = lambda q, z: np.array([q[0] * (px - lean * (z - z0)), q[1] * (px - lean * (z - z0)), z])
    for q, t in zip(CORNERS, tops):
        p.beam('timber', at(q, z0), at(q, t), 0.145, 0.145, lods=ALL, up=(1, 0, 0))
        p.lashing(at(q, zd - 0.17), (0, 0, 1), 0.098, 0.13, turns=4)
        p.lashing(at(q, z0 + 0.12), (0, 0, 1), 0.098, 0.09, turns=3)
    p.tag = 'brace'
    for k in range(4):
        a, b = CORNERS[k], CORNERS[(k + 1) % 4]
        d, _ = side(k)
        o = d * 0.075
        lo, hi = z0 + 0.10, zd - 0.16
        if hi - lo > 0.3:
            p.beam('black', at(a, lo) + o, at(b, hi) + o, 0.055, 0.075, lods=(0, 2))
            p.beam('black', at(b, lo) + o * 1.5, at(a, hi) + o * 1.5, 0.055, 0.075, lods=(0, 2))
        p.beam('black', at(a, zd - 0.115) - o * 0.3 - 0, at(b, zd - 0.115) - o * 0.3, 0.12, 0.13, lods=(0, 2))
    p.tag = 'deck'
    for y in np.linspace(-half + 0.08, half - 0.08, 6):
        p.beam('timber', (-half - 0.03, y, zd - 0.045), (half + 0.03, y, zd - 0.045), 0.07, 0.05, lods=(0,))
    m = 11
    cutm = 1 if not p._top else 4
    for i in range(m):
        x = -half + 2 * half * (i + 0.5) / m
        for j in range(cutm):
            p.box('raw', (x, -half + 2 * half * (j + 0.5) / cutm, zd - 0.006 + p.rng.uniform(-.003, .003)), (2 * half / m - 0.008, 2 * half / cutm, 0.036), lods=(0,), recipe='plank')
    p.box('raw', (0, 0, zd - 0.03), (2 * half, 2 * half, 0.09), lods=(2, 3))
    if p.hi[-1]['mat'] == 'raw' and np.ptp(p.hi[-1]['V'][:, 0]) > half:
        p.hi.pop()


def parapet(p, zd, h=0.52, half=0.72, sides=(0, 1, 2, 3), wall='plaster', peel=0.3, gap=0.0, cloth=True):
    """Knee walls and a lacquer rail round a deck; `gap` leaves that half width open in the middle of the front."""
    for k in sides:
        d, s = side(k)
        at = lambda u, z, o=0.0: d * (half + o) + s * u + UP * (zd + z)
        for a, b in (((-half, -gap), (gap, half)) if (k == 0 and gap) else ((-half, half),)):
            p.tag = 'rail'
            p.panel(wall, at(a, 0.02), s, UP, 0.055, b - a, h - 0.09, lods=ALL, peel=peel)
            p.beam('lacquer', at(a - 0.04, h), at(b + 0.04, h), 0.09, 0.07, lods=ALL)
            p.beam('black', at(a, 0.05, 0.02), at(b, 0.05, 0.02), 0.05, 0.08, lods=(0,))
            n = max(1, round((b - a) / 0.48))
            for i in range(n + 1):
                u = a + (b - a) * i / n
                p.beam('timber', at(u, 0, 0.015), at(u, h - 0.03, 0.015), 0.07, 0.07, lods=(0,), up=d)
            if cloth and b - a > 1:
                p.tag = 'railcloth'
                for u in (-0.36, 0.36):
                    c = at(u - 0.24, h + 0.01, 0.065)
                    if p.top(c[0], c[1]) > c[2]:
                        p.cloth(c, s, -UP, 0.48, h * 1.15, wave=0.016, lods=ALL, nu=4, nv=4, crest=0.26, N=d)


def toproof(p, z, hx, hy, H, cy=0.0, lose=0.0, up=0.14, px=0.60, posts=True):
    """The big roof on its header beams."""
    p.tag = 'head'
    for k in range(4):
        d, s = side(k)
        w, o = (px, px * hy / hx if hy != hx else px) if k % 2 == 0 else (px * hy / hx if hy != hx else px, px)
        c = np.array([0, cy, 0])
        p.beam('lacquer', c + d * o - s * (w + 0.16) + UP * (z - 0.07), c + d * o + s * (w + 0.16) + UP * (z - 0.07), 0.11, 0.13, lods=(0, 2))
        for u in (-w, w):
            p.beam('raw', c + d * o + s * u * 0.98 + UP * (z - 0.38), c + d * o + s * u * 0.55 + UP * (z - 0.13), 0.05, 0.05, lods=(0,))
    p.tag = 'roof'
    n = len(p.lo)
    hip_roof(p, 0, cy, hx, hy, z, H, up=up, segv=3, pitch=0.112, lose=lose, finial=True)
    line_boards(p, n)
    p.fill = getattr(p, 'fill', []) + [
        ((hx * 0.97, hy * 0.97, z - 0.01), (hx * 0.5, hy * 0.5, z + 0.365 * H), cy, (0, 2)), ((hx * 0.5, hy * 0.5, z + 0.365 * H), (hx * 0.04, hy * 0.04, z + 0.93 * H), cy, (0, 2)),
        ((hx * 0.92, hy * 0.92, z - 0.01), (0.03, 0.03, z + 0.95 * H), cy, (3,))]
    p.tag = 'cloth'
    for sx in (-1, 1):
        lantern(p, sx * hx * 0.86, cy - hy * 0.86, z + up * 0.45, 0.075, 0.2)


def doorstep(p, h):
    p.tag = 'base'
    if h < 0.7:
        n = 2
        for i in range(n):
            z = h * (n - i) / (n + 1)
            y = -0.93 - 0.13 * i
            p.box('stone', (0, y - 0.05, (z - 0.25) / 2), (0.56 - 0.0 * i, 0.20, z + 0.25), lods=(0, 2), recipe='stone')
    else:
        ladder(p, (0, -1.16, 0.0), (0, -0.84, h + 0.05), along=(1, 0, 0))


def climb(p, z0, zd):
    p.tag = 'trim'
    ladder(p, (1.0, 0.15, z0), (0.80, 0.15, zd + 0.42))


# ================================================================ the engines
def ballista(p, at, scale=1.3, tilt=-0.21, stand=True):
    """A great bow on its stock, aiming at -Y, drawn and loaded. at: where the turntable stands."""
    R = rot((1, 0, 0), -tilt)          # muzzle up a little? the aim falls towards the field
    R = rot((1, 0, 0), 0.10)
    O = np.asarray(at, float)
    X = lambda q: O + (np.asarray(q, float) - (0, 0, 0.5)) @ R.T * scale + UP * 0.5 * scale
    B = lambda m, a, b, w, h=None, **k: p.beam(m, X(a), X(b), w * scale, (h or w) * scale, cut=False, **k)
    C = lambda m, a, b, r, r1=None, **k: p.log(m, X(a), X(b), r * scale, (r1 or r) * scale, cut=False, wob=k.pop('wob', 0.02), **k)
    if O[2] + 0.4 > p.top(O[0], O[1]):
        return
    if stand:
        lathe(p, 'iron', O, [(0.36 * scale, 0), (0.36 * scale, 0.07 * scale), (0.31 * scale, 0.10 * scale), (0.001, 0.105 * scale)], sides=14, low=(8, 6))
        p.log('timber', O + UP * 0.08, O + UP * 0.52 * scale, 0.12 * scale, 0.09 * scale, sides=8, lods=ALL, cut=False)
        for a in range(4):
            v = np.array([math.cos(a * math.pi / 2 + 0.78), math.sin(a * math.pi / 2 + 0.78), 0]) * scale
            p.beam('black', O + v * 0.27 + UP * 0.10 * scale, O + v * 0.07 + UP * 0.42 * scale, 0.055 * scale, lods=(0,), cut=False)
        lathe(p, 'bronze', O + UP * 0.46 * scale, [(0.13 * scale, 0), (0.15 * scale, 0.03 * scale), (0.13 * scale, 0.07 * scale), (0.001, 0.075 * scale)], sides=10, lods=(0,))
    B('lacquer', (0, 0.66, 0.62), (0, -0.80, 0.62), 0.15, 0.13, lods=ALL)
    B('iron', (0, 0.58, 0.695), (0, -0.80, 0.695), 0.05, 0.03, lods=(0,), recipe='fine')
    for y in (0.40, -0.05, -0.5, -0.76):
        B('bronze', (0, y - 0.025, 0.62), (0, y + 0.025, 0.62), 0.17, 0.15, lods=(0,), recipe='fine')
    for sx in (-1, 1):
        B('timber', (sx * 0.115, -0.24, 0.55), (sx * 0.115, -0.44, 0.90), 0.07, 0.09, lods=(0, 2))
        pts = [(sx * 0.06, -0.44, 0.76), (sx * 0.36, -0.53, 0.77), (sx * 0.64, -0.46, 0.79), (sx * 0.84, -0.26, 0.81), (sx * 0.95, 0.02, 0.83), (sx * 1.0, 0.08, 0.83)]
        tp = lambda t: 1.0 - 0.55 * t
        sweep(p, 'raw', [X(q) for q in pts], 0.085 * scale, 0.115 * scale, taper=tp)
        sweep(p, 'lacquer', [X((x, y - 0.045, z)) for x, y, z in pts[:5]], 0.03 * scale, 0.09 * scale, taper=tp, lods=(0,))
        for i, t in ((1, 0.9), (2, 0.78), (3, 0.62)):
            q = X(pts[i])
            p.lashing(q, X(pts[i + 1]) - X(pts[i - 1]), 0.072 * scale * t, 0.10 * scale, turns=5)
        C('bronze', pts[-2], np.array(pts[-1]) + (sx * 0.02, 0.05, 0), 0.036, 0.018, lods=(0,), sides=6)
        C('rope', pts[-2], (0, 0.30, 0.78), 0.013, lods=(0, 2), sides=4, low=3, fat=1.5)
    # bolt: shaft, iron head, vanes
    C('raw', (0, 0.32, 0.78), (0, -0.79, 0.78), 0.028, lods=ALL, sides=6)
    C('iron', (0, -0.73, 0.78), (0, -0.85, 0.78), 0.036, 0.055, lods=(0,), sides=6)
    C('iron', (0, -0.85, 0.78), (0, -1.03, 0.78), 0.058, 0.004, lods=ALL, sides=6)
    for a in (0, 2.09, 4.19):
        v = np.array([math.sin(a), 0, math.cos(a)])
        q = [np.array([0, 0.30, 0.78]) + v * 0.02, np.array([0, 0.30, 0.78]) + v * 0.085, np.array([0, 0.18, 0.78]) + v * 0.085, np.array([0, 0.08, 0.78]) + v * 0.02]
        t = np.cross(v, (0, 1, 0)) * 0.004
        V, F = prism(np.array([X(i + t) for i in q]), np.array([X(i - t) for i in q]))
        p.solid('team', V, F, (0,), 'fine')
    # windlass
    C('timber', (-0.20, 0.60, 0.75), (0.20, 0.60, 0.75), 0.065, lods=(0, 2), sides=8)
    p.lashing(X((0, 0.60, 0.75)), X((1, 0, 0)) - X((0, 0, 0)), 0.066 * scale, 0.16 * scale, turns=8)
    for sx in (-1, 1):
        for a in (0.3, 0.3 + math.pi / 2):
            v = np.array([0, math.cos(a), math.sin(a)]) * 0.17
            B('timber', np.array([sx * 0.22, 0.60, 0.75]) - v, np.array([sx * 0.22, 0.60, 0.75]) + v, 0.03, lods=(0,))
    # team plate over the stock's sides
    for sx in (-1, 1):
        B('team', (sx * 0.077, 0.32, 0.62), (sx * 0.077, 0.02, 0.62), 0.012, 0.115, lods=(0, 2), recipe='fine')


def bolts(p, x, z, n=5, y0=-0.42, y1=0.5):
    """Spare bolts lying in a cradle."""
    if p.top(x, 0) < z + 0.2:
        return
    for y in (y0 + 0.2, y1 - 0.15):
        p.box('black', (x, y, z + 0.04), (0.26, 0.07, 0.08), lods=(0,), grain=0)
    for k in range(n):
        i, j = (k % 3, k // 3)
        c = np.array([x - 0.075 + 0.075 * i + 0.037 * j, 0, z + 0.11 + 0.065 * j])
        o = p.rng.uniform(-0.03, 0.03)
        p.log('raw', c + (0, y1 + o, 0), c + (0, y0 + o, 0), 0.022, lods=(0, 2), sides=5, low=3, wob=0.02)
        p.log('iron', c + (0, y0 + o, 0), c + (0, y0 - 0.15 + o, 0), 0.036, 0.004, lods=(0,), sides=5, wob=0)


def frame_a(p, zd, piv, xs=0.52, xt=0.44, big=False):
    """The trebuchet's two A-frames and axle."""
    if p.top(0, 0) < zd + 0.6:
        return
    p.tag = 'posts'
    yb = (-0.50, 0.62)
    c = 0.08
    for sx in (-1, 1):
        for y in yb:
            p.beam('timber', (sx * xs, y, zd), (sx * xt, c + (0.03 if y > 0 else -0.03), piv + 0.10), 0.13, 0.15, lods=ALL, up=(1, 0, 0))
            p.box('iron', (sx * xs, y, zd + 0.05), (0.17, 0.19, 0.10), lods=(0,), recipe='fine')
        for t in ((0.30, 0.62) if not big else (0.24, 0.48, 0.72)):
            x = sx * (xs + (xt - xs) * t)
            p.beam('black', (x, yb[0] * (1 - t) + c * t - 0.08, zd + (piv - zd) * t), (x, yb[1] * (1 - t) + c * t + 0.08, zd + (piv - zd) * t), 0.075, 0.10, lods=(0, 2))
            for y in yb:
                p.lashing((x, y * (1 - t) + c * t, zd + (piv - zd) * t), (0, c - y, piv - zd), 0.10, 0.10, turns=4)
        p.box('iron', (sx * xt, c, piv), (0.17, 0.24, 0.24), lods=(0, 2), recipe='fine')
        studs(p, [(sx * (xt + 0.086), c + a, piv + b) for a in (-0.08, 0.08) for b in (-0.08, 0.08)], (sx, 0, 0), 0.02)
    for y in yb:
        p.beam('black', (-xs - 0.08, y, zd + 0.06), (xs + 0.08, y, zd + 0.06), 0.10, 0.11, lods=(0, 2))
        t = 0.24
        p.beam('black', (-xs, y * (1 - t) + c * t, zd + (piv - zd) * t), (xs, y * (1 - t) + c * t, zd + (piv - zd) * t), 0.07, 0.08, lods=(0,))
    p.log('iron', (-xt - 0.16, c, piv), (xt + 0.16, c, piv), 0.055, lods=(0, 2), sides=8, wob=0, cut=False)


def arm(p, x, piv, L=1.6, back=0.8, ang=-0.77, pot_s=1.3):
    """One throwing arm about the axle, a glowing fire-pot in its sling; returns its butt end."""
    c = np.array([x, 0.08, piv])
    d = np.array([0, -math.cos(ang), -math.sin(ang)])       # toward the tip, which is up and forward
    if p.top(0, 0) < piv:
        return c - d * back
    tip, tail = c + d * L, c - d * back
    p.log('timber', tail, c, 0.095, 0.115, lods=ALL, sides=9, cut=False, wob=0.04)
    p.log('timber', c, tip, 0.115, 0.05, lods=ALL, sides=9, cut=False, wob=0.04)
    p.lashing(c + d * 0.30, d, 0.108, 0.16, turns=6)
    p.lashing(c + d * 0.80, d, 0.088, 0.12, turns=5)
    p.lashing(c + d * 1.25, d, 0.070, 0.10, turns=5)
    p.beam('lacquer', c - d * 0.11, c + d * 0.11, 0.25, 0.25, lods=(0, 2), cut=False)
    p.log('bronze', tip - d * 0.03, tip + d * 0.09, 0.06, 0.03, lods=(0,), sides=7, wob=0, cut=False)
    pc = np.array([x, tip[1] - 0.05, tip[2] - 0.40 - 0.43 * pot_s])
    pot(p, pc, pot_s)
    # the sling: a net under the pot and four cords
    lathe(p, 'rope', pc + (0, 0, -0.02), [(0.02, -0.03), (0.13 * pot_s, 0.0), (0.188 * pot_s, 0.10 * pot_s)], sides=8, lods=(0,), scale=0.16)
    for a in range(4):
        v = np.array([math.cos(a * math.pi / 2 + 0.78), math.sin(a * math.pi / 2 + 0.78), 0]) * 0.20 * pot_s
        p.log('rope', tip, pc + v + UP * 0.10 * pot_s, 0.012, lods=(0, 2) if a % 2 else (0,), sides=4, low=3, fat=1.6, cut=False, wob=0)
    return tail


def weight(p, tail, w, dy, dz, hang=0.32, xs=(0.0,)):
    """The counterweight: a stone-filled box in the side's colour."""
    if p.top(0, 0) < tail[2] - 0.5:
        return
    y, z = tail[1], tail[2] - hang - dz / 2
    for sx in (-1, 1):
        p.beam('iron', (sx * (w / 2 - 0.05), y, z + dz / 2 - 0.04), (sx * (w / 2 - 0.05) * (0.75 if len(xs) == 1 else 1), y, tail[2] + 0.03), 0.035, 0.05, lods=(0, 2), cut=False)
    p.log('iron', (-w / 2, y, tail[2]), (w / 2, y, tail[2]), 0.035, lods=(0,), sides=6, wob=0, cut=False)
    p.box('timber', (0, y, z), (w - 0.02, dy - 0.02, dz), lods=(0,), grain=0)
    p.box('team', (0, y, z), (w, dy, dz * 0.92), lods=ALL, grain=0, recipe='flat')
    for t in (-0.42, 0.0, 0.42) if dz > 0.6 else (-0.40, 0.40):
        p.box('iron', (0, y, z + t * dz), (w + 0.035, dy + 0.035, 0.06), lods=(0, 2), recipe='fine')
    for sx in (-1, 1):
        for sy in (-1, 1):
            p.box('iron', (sx * w / 2, y + sy * dy / 2, z), (0.06, 0.06, dz + 0.02), lods=(0,), recipe='fine', grain=2)
    r = p.rng
    p.rubble([(r.uniform(-w / 2 + .09, w / 2 - .09), y + r.uniform(-dy / 2 + .08, dy / 2 - .08), z + dz / 2 - 0.01) for _ in range(int(16 * w))], (0.09, 0.14), 'stone', (0,))


# ================================================================ the towers
def watch(name, seed, lvl=1, top=None, crack=None, peel=0.3):
    p = Piece(name, seed, top=top, crack=crack)
    lose = 0.22 if (top or crack) else 0.0
    B, Z1, ZD = 0.45, 2.45, 3.30
    zr = 4.60 if lvl == 1 else 5.85
    footing(p, B)
    doorstep(p, B)
    room(p, B, Z1, peel=peel)
    skirt(p, Z1 - 0.06, lose)
    stilts(p, Z1 + 0.2, ZD, (zr - 0.05,) * 4)
    parapet(p, ZD, peel=peel, cloth=lvl == 1)
    climb(p, B, ZD)
    p.notes = dict(deck=[ZD])
    if lvl == 2:
        Z2 = 4.55
        p.tag = 'deck2'
        h = 0.72
        for i in range(10):
            p.box('raw', (-h + 2 * h * (i + 0.5) / 10, 0, Z2 - 0.006), (2 * h / 10 - 0.008, 2 * h, 0.036), lods=(0,), recipe='plank')
        p.box('raw', (0, 0, Z2 - 0.03), (2 * h, 2 * h, 0.09), lods=(2, 3))
        if not top:
            p.hi.pop()
        for k in range(4):
            d, s = side(k)
            p.beam('black', d * 0.60 - s * 0.76 + UP * (Z2 - 0.10), d * 0.60 + s * 0.76 + UP * (Z2 - 0.10), 0.11, 0.13, lods=(0, 2))
            for u in (-0.56, 0.56):
                p.beam('timber', d * 0.62 + s * u + UP * (Z2 - 0.45), d * 0.62 + s * u * 0.5 + UP * (Z2 - 0.14), 0.05, lods=(0,))
        parapet(p, Z2, h=0.48, half=0.70, peel=peel)
        ladder(p, (0.30, 0.45, ZD), (0.30, 0.62, Z2 + 0.1), along=(1, 0, 0), lods=(0,))
        p.notes['deck'].append(Z2)
        # fire arrows racked at every corner of both decks, braziers to light them
        p.tag = 'gear'
        for zz in (ZD, Z2):
            for sx in (-1, 1):
                if p.top(sx * 0.5, -0.5) < zz + 0.5:
                    continue
                p.box('black', (sx * 0.42, -0.60, zz + 0.13), (0.34, 0.12, 0.26), lods=(0, 2), grain=0)
                for i in range(6):
                    x = sx * 0.42 - 0.13 + 0.052 * i
                    l = p.rng.uniform(-0.02, 0.03)
                    p.log('raw', (x, -0.60, zz + 0.2), (x + p.rng.uniform(-.02, .02), -0.62, zz + 0.74 + l), 0.009, lods=(0,), sides=4, wob=0)
                    p.log('rope', (x, -0.618, zz + 0.70 + l), (x, -0.62, zz + 0.79 + l), 0.020, 0.012, lods=(0,), sides=5, wob=0)
        brazier(p, -0.42, 0.42, ZD, 0.9)
        brazier(p, 0.42, 0.05, Z2, 0.9)
        brazier(p, -0.45, 0.40, Z2, 0.9)
        # fire bowls thrust out on brackets at the front
        for sx in (-1, 1):
            c = np.array([sx * 0.98, -0.98, Z2 + 0.10])
            p.beam('iron', (sx * 0.62, -0.62, Z2 - 0.05), c, 0.045, 0.05, lods=(0, 2))
            brazier(p, c[0], c[1], c[2], 0.75, legs=False)
    toproof(p, zr, 1.12, 1.12, 0.86, lose=lose)
    p.tag = 'cloth'
    for sx in (-1, 1):
        nobori(p, sx * 1.02, -0.99, -0.2, 4.2 if lvl == 1 else 5.4, w=0.36, dirn=(-sx * 0.25, -1, 0) if False else (sx, 0, 0), tatter=0.5 if crack else 0, drop=1.35)
    return p


def bow(name, seed, lvl=1, top=None, crack=None, peel=0.3):
    p = Piece(name, seed, top=top, crack=crack)
    lose = 0.22 if (top or crack) else 0.0
    B, Z1, ZD = 0.5, 2.4, 3.5
    footing(p, B)
    doorstep(p, B)
    room(p, B, Z1, peel=peel)
    skirt(p, Z1 - 0.06, lose)
    zr = 5.45 if lvl == 1 else 5.75
    front = ZD + 1.05 if lvl == 1 else zr - 0.05
    stilts(p, Z1 + 0.2, ZD, (front, front, zr - 0.05, zr - 0.05), half=0.80)
    parapet(p, ZD, half=0.74, peel=peel, gap=0.40)
    climb(p, B, ZD)
    p.notes = dict(deck=[ZD], aim='-y in Blender, +z in the game')
    p.tag = 'gear'
    if lvl == 1:
        for sx in (-1, 1):
            p.tag = 'posts'
            p.beam('timber', (sx * 0.60, 0.0, ZD), (sx * 0.57, 0.02, zr - 0.05), 0.12, 0.12, lods=(0, 2, 3), up=(1, 0, 0))
        p.tag = 'gear'
        ballista(p, (0.02, -0.10, ZD + 0.015), 1.25)
        if not top:
            for sx in (-1, 1):
                lathe(p, 'bronze', (sx * 0.58, -0.58, front), [(0.10, 0), (0.115, 0.03), (0.06, 0.09), (0.085, 0.16), (0.001, 0.25)], sides=8, low=(4, 4))
        p.beam('team', (-0.60, -0.58, front - 0.14), (0.60, -0.58, front - 0.14), 0.09, 0.12, lods=ALL, recipe='flat')
        bolts(p, 0.50, ZD)
        brazier(p, -0.50, 0.55, ZD, 0.8)
        toproof(p, zr, 1.12, 0.72, 0.66, cy=0.33, lose=lose, px=0.60)
    else:
        for q in CORNERS:       # stone buttresses hold the corners
            p.tag = 'base2'
            pier(p, 'stone', lambda z: (0.155 - 0.02 * (z / 2.0),) * 2, 0.0, 2.02, q[0] * 0.85, q[1] * 0.85, cell=(0.30, 0.30), jag=0.1, far=(2, 3))
            p.box('dstone', (q[0] * 0.85, q[1] * 0.85, 2.05), (0.36, 0.36, 0.09), lods=(0, 2), recipe='stone')
        p.tag = 'gear'
        ballista(p, (0.02, -0.12, ZD + 0.015), 1.22)
        for sx in (-1, 1):
            p.beam('timber', (sx * 0.34, 0.30, ZD), (sx * 0.20, 0.10, ZD + 1.35), 0.09, 0.10, lods=(0, 2), up=(1, 0, 0))
        p.beam('black', (-0.30, 0.10, ZD + 1.32), (0.30, 0.10, ZD + 1.32), 0.12, 0.10, lods=(0, 2))
        ballista(p, (0.02, -0.06, ZD + 0.79), 1.05, stand=False)
        p.beam('team', (-0.60, -0.57, zr - 0.30), (0.60, -0.57, zr - 0.30), 0.09, 0.14, lods=ALL, recipe='flat')
        bolts(p, 0.52, ZD)
        bolts(p, -0.52, ZD)
        toproof(p, zr, 1.18, 1.18, 0.95, lose=lose, up=0.18)
    p.tag = 'cloth'
    for sx in (-1, 1):
        nobori(p, sx * 1.02, -0.99, -0.2, 4.6 if lvl == 1 else 5.5, w=0.36, dirn=(sx, 0, 0), tatter=0.5 if crack else 0, drop=1.35)
    return p


def blast(name, seed, lvl=1, top=None, crack=None, peel=0.3):
    p = Piece(name, seed, top=top, crack=crack)
    lose = 0.22 if (top or crack) else 0.0
    B, Z1, ZD = 1.10, 2.55, 3.05
    piv = ZD + (1.75 if lvl == 1 else 2.25)
    footing(p, B, 0.96, 0.84)
    doorstep(p, B)
    room(p, B, Z1, wall='soot', peel=peel * 0.6, vents=True)
    skirt(p, Z1 - 0.06, lose)
    stilts(p, Z1 + 0.2, ZD, (ZD + 0.62,) * 4, half=0.82)
    parapet(p, ZD, h=0.48, half=0.76, wall='soot', peel=peel * 0.6, gap=0.36)
    climb(p, B, ZD)
    p.notes = dict(deck=[ZD], pivot=[0, round(piv, 3), -0.08], aim='-y in Blender, +z in the game')
    frame_a(p, ZD, piv, big=lvl == 2, xt=0.44 if lvl == 1 else 0.47)
    p.tag = 'gear'
    if lvl == 1:
        t = arm(p, 0.03, piv)       # a hair off the middle, so that it falls whole
        weight(p, t, 0.60, 0.46, 0.56, hang=0.30)
    else:
        for x in (-0.23, 0.23):
            t = arm(p, x, piv, back=0.85, pot_s=1.0)
        weight(p, t, 0.80, 0.48, 0.70, hang=0.34, xs=(1, 1))
        if p.top(0, 0) > piv + 1:
            nobori(p, 0.03, 0.08, piv + 0.05, piv + 1.25, w=0.62, dirn=(0, 1, 0), drop=0.42, crest=True)
    if p.top(-0.5, 0.45) > ZD + 0.6:
        p.tag = 'gear'
        p.box('raw', (-0.50, 0.12, ZD + 0.05), (0.36, 0.72, 0.09), lods=(0, 2), grain=1)
        for y in (-0.10, 0.26):
            pot(p, (-0.51, y, ZD + 0.10), 0.82, lit=False, lods=(0, 2))
        pot(p, (0.52, 0.30, ZD + 0.02), 0.82, lods=(0, 2))
    for sx in (-1, 1):
        brazier(p, sx * 0.60, -0.60, ZD, 0.85)
    # windlass at the back
    if p.top(0, 0.6) > ZD + 0.5:
        p.log('timber', (-0.30, 0.66, ZD + 0.30), (0.30, 0.66, ZD + 0.30), 0.065, lods=(0,), sides=8)
        p.lashing((0, 0.66, ZD + 0.30), (1, 0, 0), 0.066, 0.24, turns=9)
        for sx in (-1, 1):
            p.box('black', (sx * 0.30, 0.66, ZD + 0.18), (0.06, 0.12, 0.36), lods=(0,), grain=2)
    p.tag = 'cloth'
    for sx in (-1, 1):
        nobori(p, sx * 1.0, 0.62, -0.2, 5.4 if lvl == 1 else 6.3, w=0.36, dirn=(sx, 0, 0), tatter=0.5 if crack else 0, drop=1.45)
    return p


# ================================================================ sets
def site(seed, z1, h, lvl, engine):
    """Building clutter: scaffolding up the left side, stone, logs, planks, and the engine's parts on trestles."""
    s = Piece('Site', seed)
    s.tag = 's:1' if lvl == 1 else 's:none'
    for x, y in CORNERS:
        s.log('raw', (x * 1.04, y * 1.04, -0.2), (x * 1.04, y * 1.04, 0.5), 0.028, tip=0.06, sides=6, lods=(0,))
    for k in range(4):
        a, b = np.array(CORNERS[k]) * 1.04, np.array(CORNERS[(k + 1) % 4]) * 1.04
        s.log('rope', (*a, 0.38), (*b, 0.38), 0.010, sides=4, lods=(0,), wob=0)
    for i in range(2):
        s.log('raw', (-0.45, -1.02 - 0.12 * i, 0.06), (0.5, -1.04 - 0.12 * i, 0.06), 0.058, sides=8, lods=ALL)
    s.log('raw', (-0.4, -1.08, 0.165), (0.45, -1.10, 0.165), 0.055, sides=8, lods=(0, 2))
    s.tag = 's:1 s:2 s:3'
    spill(s, 9, (0.55, 1.0), (-1.30, -1.0), (0.13, 0.22), mats=('stone',))
    s.tag = 's:2 s:3'
    for i in range(3):
        s.log('raw', (1.04 + 0.12 * i, 0.3, 0.06), (1.05 + 0.12 * i, 1.0, 0.06), 0.055, sides=8, lods=ALL)
    X = (-1.00, -1.26)
    for nm, zz in (('s:2', z1 + 0.25), ('s:3', h)):
        s.tag = nm
        for x in X:
            for y in (-0.75, 0.75):
                s.log('raw', (x, y, -0.2), (x, y, zz), 0.036, 0.03, sides=6, lods=ALL, low=3, fat=1.3)
        for z in np.arange(1.0, zz - 0.2, 1.0):
            for x in X:
                s.log('raw', (x, -0.88, z), (x, 0.88, z), 0.027, sides=6, lods=(0, 2), low=3)
            for k in range(3):
                s.box('raw', (X[0] - 0.04 - k * 0.09, 0, z + 0.042), (0.084, 1.66, 0.03), lods=(0,), recipe='plank')
            s.box('raw', ((X[0] + X[1]) / 2, 0, z + 0.042), (0.26, 1.66, 0.03), lods=(2, 3))
            s.hi.pop()
            for x in X:
                for y in (-0.75, 0.75):
                    s.lashing((x, y, z), (0, 0, 1), 0.04, 0.07, turns=3)
        s.log('raw', (X[1], -0.75, 0.1), (X[1], 0.75, 1.0), 0.024, sides=6, lods=(0,))
        s.log('raw', (X[1], 0.75, 1.05), (X[1], -0.75, 1.95), 0.024, sides=6, lods=(0,))
    return s


def tower_set(make, name, seed, lvl, zd, h):
    def build():
        p = make(name, seed, lvl)
        s = site(seed + 1, 2.5, zd + 1.3 if lvl == 1 else h - 1.6, lvl, make)
        stages = {1: {'base'}, 2: {'base', 'frame'}, 3: {'base', 'base2', 'frame', 'posts', 'wall', 'skirt', 'brace', 'deck', 'deck2', 'rail', 'railcloth'}}
        if lvl == 2:
            stages = {3: stages[3] | {'head'}}
        eave, low = zd + 1.0, zd - (0.55 if zd > 3.1 else 0.75)
        z = lambda q: min(q['c'][2], eave) if make is bow and q.get('tag') == 'gear' else q['c'][2]       # an engine falls whole
        x = lambda q: q['c'][0] + (0.1 if q.get('tag') == 'gear' else 0)        # the engine's middle falls with one half
        chunks = {1: lambda q: z(q) > eave and x(q) < 0, 2: lambda q: z(q) > eave and x(q) >= 0,
                           3: lambda q: low < z(q) <= eave and x(q) < 0, 4: lambda q: low < z(q) <= eave and x(q) >= 0,
                           5: lambda q: z(q) <= low and x(q) < 0, 6: lambda q: z(q) <= low and x(q) >= 0}
        halves(p, chunks)
        finish(p, stages, {n: (lambda q, n=n, fn=fn: q['tag'] == f'k:{n}' if str(q['tag']).startswith('k:') else fn(q)) for n, fn in chunks.items()}, s)
        p.only = lambda q: str(q['tag'])[:2] not in ('s:', 'k:') and not str(q['tag']).endswith(' back')
        out = [p, s]
        ring = lambda x, y: max(abs(x), abs(y)) < 0.80
        ledge = 0.45 if zd != 3.05 else 1.10        # most of it lies on the footing's own ledge
        # holes knocked in one corner of the roof and the storey, plaster off, tiles gone
        q = make(name + ' Damaged', seed + 2, lvl, crack=lambda x, y, z: abs((x * 0.8 + y * 0.6) - 0.5 + 0.14 * math.sin(z * 7)), peel=0.78,
                 top=lambda x, y: 99.0 if not (x > 0.35 and y < -0.15) else h - 1.62 + 0.2 * n1(x * 6 + y * 3, 3))
        spill(q, 16, (-1.25, 1.3), (-1.4, 1.2), (0.05, 0.15), avoid=ring, h=lambda x, y: ledge if max(abs(x), abs(y)) < 0.90 else 0.0, mats=('tile', 'plaster', 'tile', 'black'))
        out.append(q)
        q = make(name + ' Battlements Lost', seed + 3, lvl, peel=0.6, top=lambda x, y: zd + 0.28 + 0.75 * max(0, n1(x * 4 + y * 7, 5)))
        spill(q, 34, (-1.35, 1.35), (-1.4, 1.35), (0.06, 0.18), avoid=ring, h=lambda x, y: ledge if max(abs(x), abs(y)) < 0.90 else 0.0, mats=('tile', 'tile', 'black', 'plaster', 'timber'))
        q.beam('lacquer', (0.75, -1.10, 0.07), (-0.35, -1.32, 0.09), 0.11, 0.12, cut=False, lods=(0, 2))
        q.beam('timber', (1.12, -0.8, 0.08), (1.30, 0.5, 0.10), 0.12, 0.12, cut=False, lods=(0, 2))
        out.append(q)
        q = make(name + ' Breach', seed + 4, lvl, peel=0.6, top=lambda x, y: 0.42 + 0.55 * max(0, n1(x * 3 + y * 2, 8)) + (0.9 if x < -0.4 and y > 0.3 else 0))
        mound = lambda x, y: 0.50 * max(0, 1 - (x * x + y * y) / 1.1) - 0.02
        q.tag = 'rubble'
        q.heap('spoil', -1.25, 1.25, -1.25, 1.25, lambda x, y: 0.62 * max(0, 1 - (x * x + y * y) / 1.5) ** 0.8 - 0.06 + 0.05 * n1(x * 5 + y * 8, 3), lods=ALL, nx=8, ny=8)
        spill(q, 90, (-1.35, 1.35), (-1.4, 1.35), (0.07, 0.24), h=mound, mats=('stone', 'tile', 'black', 'plaster', 'tile', 'stone'))
        for a, b, m in (((-0.9, -0.5, 0.35), (0.7, -1.2, 0.08), 'timber'), ((0.2, 0.9, 0.12), (1.0, -0.3, 0.45), 'lacquer'), ((-0.6, 0.4, 0.9), (0.3, 0.0, 0.42), 'black'), ((-1.2, 0.8, 0.05), (-0.5, -0.6, 0.40), 'timber')):
            q.beam(m, a, b, 0.12, 0.13, cut=False, lods=(0, 2, 3))
        out.append(q)
        return out
    return build


SETS = {
    'watchtower': tower_set(watch, 'Watchtower', 101, 1, 3.30, 6.0),
    'fire_arrow_watchtower': tower_set(watch, 'Fire-Arrow Watchtower', 111, 2, 3.30, 7.2),
    'ballista_yagura': tower_set(bow, 'Ballista Yagura', 121, 1, 3.50, 6.6),
    'great_ballista_yagura': tower_set(bow, 'Great Ballista Yagura', 131, 2, 3.50, 7.2),
    'horoku_tower': tower_set(blast, 'Horoku Tower', 141, 1, 3.05, 6.3),
    'great_horoku_tower': tower_set(blast, 'Great Horoku Tower', 151, 2, 3.05, 7.4),
}
