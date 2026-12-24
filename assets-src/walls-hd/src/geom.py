"""Geometry for the high-detail wall kits: pure numpy, no Blender.

A Piece collects, for one model:
  * `lo`  game geometry, each with the detail levels (0..3) it appears in; level 1 is
          reduced from level 0 when baking, levels 0, 2 and 3 are built here;
  * `hi`  the dense source the textures are baked from (never shipped).

Axes while building (Blender): X = the wall's front (outside), Y = along the wall, Z = up.
1 unit = 1 tile. The ground is z = 0. Damage is one idea used by every part: `Piece.top(x, y)`
is the height the structure still stands to; parts above it vanish, parts across it are cut
with a splintered or ragged end.
"""
import math
import random
import numpy as np

INF = 1e9


# ---------------------------------------------------------------- noise
def _hash(i, j, k, s):
    h = (i * 374761393 + j * 668265263 + k * 2147483647 + s * 1274126177) & 0xFFFFFFFF
    h = ((h ^ (h >> 13)) * 1274126177) & 0xFFFFFFFF
    return ((h ^ (h >> 16)) & 0xFFFF) / 32767.5 - 1.0


def noise(P, freq=1.0, seed=0):
    """Smooth value noise in -1..1 at points P (n,3)."""
    Q = np.asarray(P, float) * freq + 1000.0
    I = np.floor(Q).astype(np.int64)
    f = Q - I
    f = f * f * (3 - 2 * f)
    out = 0.0
    for a in (0, 1):
        for b in (0, 1):
            for c in (0, 1):
                w = (f[:, 0] if a else 1 - f[:, 0]) * (f[:, 1] if b else 1 - f[:, 1]) * (f[:, 2] if c else 1 - f[:, 2])
                out = out + w * _hash(I[:, 0] + a, I[:, 1] + b, I[:, 2] + c, seed)
    return out


def fbm(P, freq, octaves=3, seed=0):
    a, s, t = 1.0, 0.0, 0.0
    for o in range(octaves):
        s = s + a * noise(P, freq * 2 ** o, seed + o)
        t += a
        a *= 0.5
    return s / t


def n1(x, seed=0, freq=1.0):
    # noise() at (x, 0.37, 0.71), one point in plain Python: this is called very often
    out = 1.0
    c = []
    for v in (x, 0.37, 0.71):
        v = float(v) * freq + 1000.0
        i = math.floor(v)
        f = v - i
        c.append((i, f * f * (3 - 2 * f)))
    (i, u), (j, v), (k, w) = c
    out = 0.0
    for a in (0, 1):
        for b in (0, 1):
            for d in (0, 1):
                h = ((i + a) * 374761393 + (j + b) * 668265263 + (k + d) * 2147483647 + seed * 1274126177) & 0xFFFFFFFF
                h = ((h ^ (h >> 13)) * 1274126177) & 0xFFFFFFFF
                out += (u if a else 1 - u) * (v if b else 1 - v) * (w if d else 1 - w) * (((h ^ (h >> 16)) & 0xFFFF) / 32767.5 - 1.0)
    return out


# ---------------------------------------------------------------- helpers
def unit(v):
    v = np.asarray(v, float)
    return v / (np.linalg.norm(v) + 1e-12)


def frame(axis, up=(0, 0, 1)):
    """3x3 whose columns are axis, side, up'."""
    a = unit(axis)
    u = np.asarray(up, float)
    if abs(np.dot(a, unit(u))) > 0.95:
        u = np.array([1.0, 0, 0])
    s = unit(np.cross(u, a))
    return np.stack([a, s, np.cross(a, s)], 1)


def rot(axis, ang):
    a = unit(axis)
    K = np.array([[0, -a[2], a[1]], [a[2], 0, -a[0]], [-a[1], a[0], 0]])
    return np.eye(3) + math.sin(ang) * K + (1 - math.cos(ang)) * K @ K


BOXF = [(0, 3, 2, 1), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)]


def prism(ring0, ring1, cap0=True, cap1=True):
    """Two matching rings (n,3) joined into a solid; ring0 seen from ring1 is clockwise."""
    n = len(ring0)
    V = np.vstack([ring0, ring1])
    F = [(i, (i + 1) % n, n + (i + 1) % n, n + i) for i in range(n)]
    if cap0:
        F.append(tuple(range(n - 1, -1, -1)))
    if cap1:
        F.append(tuple(range(n, 2 * n)))
    return V, F


def grid(P):
    """Quads over an (a,b,3) array of points; faces point along da x db."""
    a, b = P.shape[:2]
    F = [(i * b + j, (i + 1) * b + j, (i + 1) * b + j + 1, i * b + j + 1) for i in range(a - 1) for j in range(b - 1)]
    return P.reshape(-1, 3), F


def clip_poly(poly, n, d):
    """Keep the part of a 2D polygon where dot(n, p) <= d."""
    out = []
    for i, p in enumerate(poly):
        q = poly[(i + 1) % len(poly)]
        a, b = n[0] * p[0] + n[1] * p[1] - d, n[0] * q[0] + n[1] * q[1] - d
        if a <= 0:
            out.append(p)
        if (a < 0 < b) or (b < 0 < a):
            t = a / (a - b)
            out.append((p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t))
    return out


def inset(poly, d):
    """Convex, counter-clockwise polygon moved in by d."""
    out = list(poly)
    n = len(poly)
    for i in range(n):
        p, q = poly[i], poly[(i + 1) % n]
        e = (q[0] - p[0], q[1] - p[1])
        L = math.hypot(*e)
        if L < 1e-6:
            continue
        nn = (e[1] / L, -e[0] / L)
        out = clip_poly(out, nn, nn[0] * p[0] + nn[1] * p[1] - d)
        if len(out) < 3:
            return []
    return tidy(out)


def tidy(poly, eps=0.012):
    out = []
    for p in poly:
        if not out or math.dist(p, out[-1]) > eps:
            out.append(p)
    while len(out) > 3 and math.dist(out[0], out[-1]) <= eps:
        out.pop()
    return out


def area(poly):
    return 0.5 * sum(p[0] * q[1] - q[0] * p[1] for p, q in zip(poly, poly[1:] + poly[:1]))


def _saw(q, s, lim):
    """Part q where s * y <= lim, or None."""
    V = q['V']
    D = s * V[:, 1] - lim
    if D.max() <= 1e-9:
        return q
    if D.min() >= -1e-9:
        return None
    dmg = q.get('dmg')
    out, od, F, ids, nxt = [], [], [], {}, {}

    def vid(k, p, d):
        if k not in ids:
            ids[k] = len(out)
            out.append(p)
            od.append(d)
        return ids[k]
    val = (lambda i: dmg[i]) if dmg is not None else (lambda i: 0.0)
    for f in q['F']:
        g, cut = [], []
        for a, b in zip(f, f[1:] + f[:1]):
            if D[a] <= 0:
                g.append(vid(a, V[a], val(a)))
            if (D[a] <= 0) != (D[b] <= 0):
                t = D[a] / (D[a] - D[b])
                k = (min(a, b), max(a, b))
                i = vid(k, V[a] + (V[b] - V[a]) * t, val(a) + (val(b) - val(a)) * t)
                g.append(i)
                cut.append((i, D[a] <= 0))
        if len(g) >= 3:
            F.append(tuple(g))
        if len(cut) == 2:       # the face leaves at one point and comes back at the other: the cap runs the other way
            o, i = (cut[0][0], cut[1][0]) if cut[0][1] else (cut[1][0], cut[0][0])
            nxt[i] = o
    while nxt:
        ends = set(nxt.values())
        i0 = next((k for k in nxt if k not in ends), next(iter(nxt)))      # an open part (no underside) is closed straight across
        j = nxt.pop(i0)
        loop = [i0]
        while j != i0 and j in nxt:
            loop.append(j)
            j = nxt.pop(j)
        if j != i0:
            loop.append(j)
        if len(loop) >= 3:
            F.append(tuple(loop))
    q = dict(q, V=np.array(out), F=F)
    if dmg is not None:
        q['dmg'] = np.array(od)
    return q


# ---------------------------------------------------------------- the piece
class Piece:
    def __init__(self, name, seed=1, top=None, crack=None, char=0.0, fp=None):
        self.name, self.rng = name, random.Random(seed)
        self.seed = seed
        self.lo, self.hi = [], []
        self._top = top
        self.crack = crack          # callable (x,y,z) -> distance to the crack, or None
        self.char = char
        self.notes = {}
        self.tag = None          # what the parts being added are, for stages and collapse chunks
        self.derived = {}
        self.fp = fp           # half extents (x, y) of the footprint: loose wreckage is kept inside

    def _inside(self, a, b, w):
        """Ends of a fallen timber, pulled in to the footprint."""
        if self.fp is None or max(a[2], b[2]) > 0.75:
            return a, b
        lim = np.array([self.fp[0] - w / 2, self.fp[1] - w / 2, INF])
        return np.clip(a, -lim, lim), np.clip(b, -lim, lim)

    def top(self, x, y):
        return self._top(x, y) if self._top else INF

    # --- raw adders
    def add_lo(self, V, F, lods=(0,), smooth=False):
        V = np.asarray(V, float)
        self.lo.append(dict(V=V, F=[tuple(f) for f in F], lods=tuple(lods), smooth=smooth, tag=self.tag, c=V.mean(0), lo=V.min(0), hi=V.max(0)))

    def add_hi(self, mat, V, F, recipe='beam', R=None, scale=None, dmg=None, char=None, val=None, amp=None, cyl=None):
        r = self.rng
        self.hi.append(dict(mat=mat, V=np.asarray(V, float), F=[tuple(f) for f in F], recipe=recipe,
                            R=np.eye(3) if R is None else np.asarray(R), scale=scale, dmg=dmg, amp=amp, cyl=cyl,
                            char=(self.char(float(np.mean(np.asarray(V)[:, 2]))) if callable(self.char) else self.char) if char is None else char,
                            val=r.uniform(-1, 1) if val is None else val, hue=r.uniform(-1, 1),
                            off=(r.random() * 7, r.random() * 7)))

    def solid(self, mat, V, F, lods=(0,), recipe='beam', R=None, **k):
        self.add_hi(mat, V, F, recipe, R, **k)
        if lods:
            self.add_lo(V, F, lods)

    # --- timber
    def beam(self, mat, a, b, w, h=None, lods=(0,), up=(0, 0, 1), taper=1.0, cut=True, recipe='beam', **k):
        """A squared timber from a to b, w wide and h deep. Cut (splintered) where it passes the damage line."""
        h = w if h is None else h
        a, b = np.asarray(a, float), np.asarray(b, float)
        a, b = self._inside(a, b, w) if not cut else (a, b)
        ragged = [False, False]
        if cut and self._top:
            ts = np.linspace(0, 1, 41)
            ok = [(a + (b - a) * t)[2] <= self.top(*(a + (b - a) * t)[:2]) for t in ts]
            if not any(ok):
                return
            if not all(ok):
                # the longest standing stretch
                best, run = (0, 0), None
                for i, o in enumerate(ok + [False]):
                    if o and run is None:
                        run = i
                    if not o and run is not None:
                        if i - run > best[1] - best[0]:
                            best = (run, i)
                        run = None
                i0, i1 = best[0], best[1] - 1
                if i1 - i0 < 3:
                    return
                ragged = [i0 > 0, i1 < 40]
                a, b = a + (b - a) * ts[i0], a + (b - a) * ts[i1]
        R = frame(b - a, up)
        s, u = R[:, 1], R[:, 2]
        q = [(-1, -1), (1, -1), (1, 1), (-1, 1)]
        r0 = np.array([a + s * (x * w / 2) + u * (y * h / 2) for x, y in q])
        r1 = np.array([b + s * (x * w / 2 * taper) + u * (y * h / 2 * taper) for x, y in q])
        for which, ring in ((0, r0), (1, r1)):
            if ragged[which]:
                for i in range(4):
                    ring[i] += R[:, 0] * self.rng.uniform(-0.13, 0.03) * (1 if which else -1)
        V, F = prism(r0, r1)
        self.add_hi(mat, V, F, recipe, R, **k)
        self._near_far(r0, r1, V, F, lods, min(w, h))

    def _near_far(self, r0, r1, V, F, lods, thin):
        """Near: long edges chamfered, as worn timber. Far: the plain box."""
        far = tuple(l for l in lods if l >= 2)
        if 0 in lods:
            if thin >= 0.055:
                c = min(0.012, thin * 0.14)
                q = lambda r: np.array([r[i] + unit(r[j] - r[i]) * c for i in range(4) for j in ((i - 1) % 4, (i + 1) % 4)])
                self.add_lo(*prism(q(r0), q(r1)), (0,))
            else:
                far = tuple(lods)
        if far:
            self.add_lo(V, F, far)

    def box(self, mat, c, size, lods=(0,), rz=0.0, grain=1, recipe='beam', **k):
        """An upright box; grain runs along axis `grain` (0 x, 1 y, 2 z)."""
        c = np.asarray(c, float)
        if self._top:
            t = self.top(c[0], c[1])
            if c[2] - size[2] / 2 >= t:
                return
            z1 = c[2] + size[2] / 2
            if z1 > t and size[2] > 0.12:
                z0 = c[2] - size[2] / 2
                c = np.array([c[0], c[1], (z0 + t) / 2])
                size = (size[0], size[1], t - z0)
            elif z1 > t + 0.05:
                return
        x, y, z = np.asarray(size, float) / 2
        r = rot((0, 0, 1), rz)
        a = np.array([[-x, -y, -z], [x, -y, -z], [x, y, -z], [-x, y, -z]]) @ r.T + c
        b = np.array([[-x, -y, z], [x, -y, z], [x, y, z], [-x, y, z]]) @ r.T + c
        V, F = prism(a, b)
        R = [np.stack([r[:, 0], r[:, 1], r[:, 2]], 1), np.stack([r[:, 1], -r[:, 0], r[:, 2]], 1),
             np.stack([r[:, 2], r[:, 0], r[:, 1]], 1)][grain]
        self.add_hi(mat, V, F, recipe, R, **k)
        self._near_far(a, b, V, F, lods, 2 * min(x, y))

    def frustum(self, mat, c, s0, s1, z0, z1, lods=(0,), recipe='beam', **k):
        a = np.array([[-s0[0], -s0[1]], [s0[0], -s0[1]], [s0[0], s0[1]], [-s0[0], s0[1]]]) / 2 + np.asarray(c)
        b = np.array([[-s1[0], -s1[1]], [s1[0], -s1[1]], [s1[0], s1[1]], [-s1[0], s1[1]]]) / 2 + np.asarray(c)
        V, F = prism(np.column_stack([a, np.full(4, z0)]), np.column_stack([b, np.full(4, z1)]))
        self.solid(mat, V, F, lods, recipe, None, **k)

    def _tube(self, a, b, r0, r1, sides, rows, tip, jag, phase, wob):
        R = frame(b - a)
        L = np.linalg.norm(b - a)
        body = L - tip
        rings = []
        ts = list(np.linspace(0, body, rows + 1))
        rng = random.Random(int(phase * 1e6))
        jags = [rng.uniform(-jag, jag * 0.35) for _ in range(sides)]
        for i, t in enumerate(ts):
            rr = r0 + (r1 - r0) * t / L
            ring = []
            for j in range(sides):
                an = phase + 2 * math.pi * j / sides
                q = rr * (1 + wob * n1(math.cos(an) * 1.3 + t * 1.1, int(phase * 1000) % 97))
                e = jags[j] if (jag and i == len(ts) - 1) else 0.0
                ring.append(a + R[:, 0] * (t + e) + R[:, 1] * math.cos(an) * q + R[:, 2] * math.sin(an) * q)
            rings.append(ring)
        n = sides
        V = [p for r in rings for p in r]
        F = []
        for i in range(len(rings) - 1):
            for j in range(n):
                F.append((i * n + j, i * n + (j + 1) % n, (i + 1) * n + (j + 1) % n, (i + 1) * n + j))
        F.append(tuple(range(n - 1, -1, -1)))
        last = (len(rings) - 1) * n
        if tip > 0:
            V.append(b + R[:, 1] * r1 * 0.15)
            for j in range(n):
                F.append((last + j, last + (j + 1) % n, len(V) - 1))
        else:
            c = np.mean(rings[-1], 0) - (R[:, 0] * jag * 0.8 if jag else 0)
            V.append(c)
            for j in range(n):
                F.append((last + j, last + (j + 1) % n, len(V) - 1))
        return np.array(V), F, R

    def log(self, mat, a, b, r0, r1=None, tip=0.0, sides=8, lods=(0,), low=4, fat=1.08, cut=True, wob=0.10, rows=1, **k):
        """A round timber, sharpened if `tip`. `sides` at level 0; a `low`-sided prism at levels 2 and 3,
        so a stake never thins away to nothing."""
        r1 = r0 if r1 is None else r1
        a, b = np.asarray(a, float), np.asarray(b, float)
        jag = 0.0
        a, b = self._inside(a, b, r0 * 2) if not cut else (a, b)
        if cut and self._top:
            t = self.top(*((a + b) / 2)[:2]) if abs(b[2] - a[2]) > 0.5 * np.linalg.norm(b - a) else (
                INF if (a[2] < self.top(*a[:2]) and b[2] < self.top(*b[:2])) else -INF)
            t += self.rng.uniform(-0.07, 0.07) if t < INF / 2 else 0
            if a[2] >= t - 0.04:
                return
            if b[2] > t:
                b = a + (b - a) * (t - a[2]) / (b[2] - a[2])
                tip, jag = 0.0, 0.16
        ph = self.rng.random() * 6
        V, F, R = self._tube(a, b, r0, r1, 20, 12, tip, jag, ph, wob)
        self.add_hi(mat, V, F, 'dense', R, cyl=(a, (r0 + r1) / 2), **k)
        hi_l = tuple(l for l in lods if l < 2)
        lo_l = tuple(l for l in lods if l >= 2)
        if hi_l:
            V, F, _ = self._tube(a, b, r0, r1, sides, rows, tip, jag, ph, wob)
            self.add_lo(V, F, hi_l, smooth=True)
        if lo_l:
            V, F, _ = self._tube(a, b, r0 * fat, r1 * fat, low, 1, tip, 0, math.pi / 4 if low == 4 else math.pi, 0)
            self.add_lo(V, F[:low] + F[low + 1:] if cut and a[2] < -0.05 else F, lo_l)      # a buried foot needs no end

    def lashing(self, c, axis, r, h=0.07, lods=(0,), mat='rope', turns=4):
        """Rope wound round a post at c; axis is the post's."""
        c = np.asarray(c, float)
        if c[2] > self.top(c[0], c[1]) - 0.05:
            return
        R = frame(axis)
        ph = self.rng.random()
        tr = h / turns / 2
        for i in range(turns):
            o = c + R[:, 0] * (-h / 2 + (i + 0.5) * h / turns)
            P = np.zeros((25, 9, 3))
            for a in range(25):
                an = 2 * math.pi * a / 24
                d = R[:, 1] * math.cos(an) + R[:, 2] * math.sin(an)
                for b in range(9):
                    bn = 2 * math.pi * b / 8
                    P[a, b] = o + d * (r + tr * 0.7 + tr * math.cos(bn)) + R[:, 0] * (tr * 1.05 * math.sin(bn) + math.sin(an + ph * 6) * tr * 0.5)
            V, F = grid(P)
            self.add_hi(mat, V, F, 'dense', R, cyl=(o, r))
        q = 6
        r2 = r + tr * 1.3
        ring = lambda t, rr: np.array([c + R[:, 0] * t + (R[:, 1] * math.cos(2 * math.pi * j / q) + R[:, 2] * math.sin(2 * math.pi * j / q)) * rr * 1.06 for j in range(q)])
        A, B, C = ring(-h / 2, r * 0.45), ring(0, r2 * 1.03), ring(h / 2, r * 0.45)       # closed down onto the post at both ends
        V, F = np.vstack([A, B, C]), [(i * q + j, i * q + (j + 1) % q, i * q + q + (j + 1) % q, i * q + q + j) for i in (0, 1) for j in range(q)]
        self.add_lo(V, F, lods, smooth=True)

    # --- stone
    def stone(self, mat, poly, pos, depth=0.10, bulge=0.028, lods=(0,), jitter=0.0, **k):
        """One fitted stone. poly: 2D convex outline (ccw); pos(u, v, d) puts it in space, d outward."""
        poly = inset(poly, 0.006)
        if len(poly) < 3 or area(poly) < 0.0025:
            return
        size = math.sqrt(area(poly))
        p1 = inset(poly, min(0.030, size * 0.13))
        r = self.rng
        cu, cv = np.mean(poly, 0)
        tu, tv, td = r.uniform(-1, 1) * 0.05, r.uniform(-1, 1) * 0.05, r.uniform(-0.008, 0.012)
        if jitter:
            tu, tv = tu + r.uniform(-1, 1) * jitter * 4, tv + r.uniform(-1, 1) * jitter * 4
            td += r.uniform(-1.2, 0.8) * jitter
            ju, jv = r.uniform(-1, 1) * jitter * 0.7, r.uniform(-1.2, 0.2) * jitter * 0.7
        else:
            ju = jv = 0.0
        P = lambda q, d: pos(q[0] + ju, q[1] + jv, d + td + tu * (q[0] - cu) + tv * (q[1] - cv))
        if len(p1) < 3:
            p1 = [(cu + (q[0] - cu) * 0.7, cv + (q[1] - cv) * 0.7) for q in poly]
        # match the inner ring to the outer one, point for point
        inner = [min(p1, key=lambda t: math.dist(t, q)) for q in poly]
        n = len(poly)
        V = [P(q, -depth) for q in poly] + [P(q, 0.0) for q in poly] + [P(q, bulge) for q in inner]
        F = [(i, (i + 1) % n, n + (i + 1) % n, n + i) for i in range(n)]
        F += [(n + i, n + (i + 1) % n, 2 * n + (i + 1) % n, 2 * n + i) if inner[i] != inner[(i + 1) % n]
              else (n + i, n + (i + 1) % n, 2 * n + i) for i in range(n)]
        capr = [2 * n + i for i in range(n) if inner[i] != inner[i - 1]]
        ic = np.mean([V[i] for i in capr], 0)
        V.append(ic + unit(pos(cu, cv, 1) - pos(cu, cv, 0)) * bulge * 0.35)
        F += [(a, b, 3 * n) for a, b in zip(capr, capr[1:] + capr[:1])]
        F.append(tuple(range(n - 1, -1, -1)))       # its back shows where a wall ends or is broken
        V = np.array(V)
        n0 = unit(pos(cu, cv, 1) - pos(cu, cv, 0))
        R = frame(unit(pos(cu + 0.01, cv, 0) - pos(cu, cv, 0)), n0)
        self.add_hi(mat, V, F, 'stone', R @ np.array(rot((0, 0, 1), r.choice([0, 1.57, 3.14, 0.6]))), **k)
        self.add_lo(V, F, lods, smooth=False)

    def masonry(self, mat, pos, u0, u1, v0, v1, cell=(0.32, 0.29), periodic=False, seed=5, lods=(0,), keep=None,
                bulge=0.028, xyz=None, jag=0.2):
        """A wall face of fitted, irregular stones (nozura). With `periodic` the stones at u0 and u1 interlock
        with the next tile's whatever variant it is: the outer columns always use `seed`'s own jitter."""
        W, H = u1 - u0, v1 - v0
        rows = max(1, round((H - 0.25) / cell[1])) if H > 0.6 else max(1, round(H / cell[1]))
        cols = max(1, round(W / cell[0]))
        fixed, own = random.Random(seed), random.Random(self.seed * 77 + seed)
        S = []
        # the bottom row is taller: it is half buried
        hs = [1.0] * rows
        if H > 0.9 and v0 < -0.1:
            hs[0] = 1.55
        t = sum(hs)
        vs = [v0]
        for h in hs:
            vs.append(vs[-1] + H * h / t)
        for r in range(rows):
            sh = (0.5 if r % 2 else 0.0) + fixed.uniform(-0.15, 0.15)
            for c in range(cols):
                fj, oj = (fixed.uniform(-1, 1), fixed.uniform(-1, 1)), (own.uniform(-1, 1), own.uniform(-1, 1))
                j = fj if (periodic and (c == 0 or c == cols - 1)) else oj
                u = u0 + (c + 0.25 + sh * 0.5 + j[0] * jag) * W / cols
                v = (vs[r] + vs[r + 1]) / 2 + j[1] * jag * H / rows
                S.append((u, v))
        ext = list(S)
        if periodic:
            ext += [(u - W, v) for u, v in S] + [(u + W, v) for u, v in S]
        for (u, v) in S:
            poly = [(u - W, v0), (u + W, v0), (u + W, v1), (u - W, v1)] if periodic else [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
            for (a, b) in ext:
                if (a, b) == (u, v):
                    continue
                d = (a - u, (b - v) * 1.15)
                n = (d[0], d[1] * 1.15)
                m = ((a + u) / 2, (b + v) / 2)
                poly = clip_poly(poly, n, n[0] * m[0] + n[1] * m[1])
                if len(poly) < 3:
                    break
            poly = tidy(poly, 0.02)
            if len(poly) < 3:
                continue
            c = np.mean(poly, 0)
            P = pos(c[0], c[1], 0.0)
            jit = 0.0
            if self._top:
                t = self.top(P[0], P[1])
                if P[2] > t:
                    continue
                if P[2] > t - 0.30:
                    jit = 0.035
            if self.crack is not None:
                d = self.crack(*P)
                if d < 0.13:
                    jit = max(jit, 0.03)
                if d < 0.05 and self.rng.random() < 0.35:
                    continue
            self.stone(mat, [tuple(q) for q in poly], pos, bulge=bulge, lods=lods, jitter=jit)

    def rubble(self, spots, size=(0.05, 0.16), mat='stone', lods=(0,), low=(), floor=None):
        """Loose broken stones resting at the given (x, y, z) spots."""
        r = self.rng
        for (x, y, z) in spots:
            s = r.uniform(*size) * (1 if r.random() < 0.8 else 1.35)
            dims = np.array([s * r.uniform(0.8, 1.3), s * r.uniform(0.7, 1.1), s * r.uniform(0.5, 0.85)])
            Rr = rot((0, 0, 1), r.uniform(0, 6.3)) @ rot((1, 0, 0), r.uniform(-0.5, 0.5)) @ rot((0, 1, 0), r.uniform(-0.5, 0.5))
            c = np.array([x, y, z + dims[2] * 0.25])
            a = np.array([[-1, -1, -1], [1, -1, -1], [1, 1, -1], [-1, 1, -1], [-.8, -.8, 1], [.8, -.8, 1], [.8, .8, 1], [-.8, .8, 1]], float)
            a = a * (1 + np.array([[r.uniform(-0.25, 0.25) for _ in range(3)] for _ in range(8)]))
            V = (a * dims / 2) @ Rr.T + c
            self.add_hi(mat, V, BOXF, 'chunk', Rr)
            self.add_lo(V, BOXF, lods)

    def heap(self, mat, x0, x1, y0, y1, h, lods=(0,), nx=7, ny=6, edge=0.05, sink=0.35, clipy=None):
        """A mound of spoil: h(x, y) is its height, falling under the ground at its rim."""
        def P(a, b):
            G = np.zeros((a, b, 3))
            for i in range(a):
                for j in range(b):
                    x, y = x0 + (x1 - x0) * i / (a - 1), y0 + (y1 - y0) * j / (b - 1)
                    G[i, j] = (x, y, h(x, y))
            return G
        V, F = grid(P(int((x1 - x0) / 0.02) + 2, int((y1 - y0) / 0.02) + 2))
        self.add_hi(mat, V, F, 'spoil')
        V, F = grid(P(nx, ny))
        self.add_lo(V, F, lods, smooth=True)

    # --- panels
    def panel(self, mat, O, U, Vv, T, lu, lv, hole=None, lods=(0,), peel=0.0, thick_faces=True, step=0.02, recipe='flat'):
        """A plaster (or board) panel: origin O, unit axes U (along) and Vv (up), thickness T along U x Vv
        (its front), lu x lv big. `hole`: a convex loophole [(u, v)..] cut right through. `peel` 0..1 is how much
        of the plaster has come away. Its top follows the damage line."""
        O, U, Vv = np.asarray(O, float), unit(U), unit(Vv)
        N = np.cross(U, Vv)
        R = np.stack([U, Vv, N], 1)
        ps = self.rng.randrange(1000)

        def topv(u):
            p = O + U * u
            t = self.top(p[0], p[1])
            if t > INF / 2:
                return lv
            return float(np.clip((t - O[2]) / max(Vv[2], 0.2) + 0.05 * n1(u, ps, 9), 0, lv))
        if self._top and max(topv(u) for u in np.linspace(0, lu, 9)) < 0.03:
            return
        cutp = self._top is not None and min(topv(u) for u in np.linspace(0, lu, 17)) < lv - 0.01

        def build(nu, nv, peel_on):
            """Front and back skins as grids (hole faces dropped), rim closed."""
            us = list(np.linspace(0, lu, nu + 1))
            if hole:
                hu = [q[0] for q in hole]
                hv = [q[1] for q in hole]
            V, F, D = [], [], []
            idx = {}
            if peel_on and peel > 0:
                Q = np.array([[us[i] + ps, topv(us[i]) * j / nv, s * 3.0] for i in range(nu + 1) for j in range(nv + 1) for s in (1, -1)])
                bare = fbm(Q, 3.2, 3, ps).reshape(nu + 1, nv + 1, 2)

            def vid(i, j, s):
                if (i, j, s) not in idx:
                    u = us[i]
                    v = topv(u) * j / nv
                    d = 0.0
                    if peel_on and peel > 0:
                        m = float(bare[i, j, 0 if s > 0 else 1]) + (peel - 0.62) * 1.6 + 0.35 * (1 - v / lv) * peel
                        if self.crack is not None:
                            m += 0.45 * max(0, 1 - self.crack(*(O + U * u + Vv * v)) / 0.10)
                        d = 1.0 if m > 0.16 else 0.0
                    idx[(i, j, s)] = len(V)
                    V.append(O + U * u + Vv * v + N * (s * (T / 2 - 0.014 * d)))
                    D.append(d)
                return idx[(i, j, s)]

            def inhole(i, j):
                if not hole:
                    return False
                u, v = (us[i] + us[i + 1]) / 2, topv((us[i] + us[i + 1]) / 2) * (j + 0.5) / nv
                n = len(hole)
                return all((hole[(k + 1) % n][0] - hole[k][0]) * (v - hole[k][1]) - (hole[(k + 1) % n][1] - hole[k][1]) * (u - hole[k][0]) > 0 for k in range(n))
            tv = [topv(u) for u in us]
            H = [[max(tv[i], tv[i + 1]) < 0.02 or inhole(i, j) for j in range(nv)] for i in range(nu)]      # nothing hangs over a gap
            for i in range(nu):
                for j in range(nv):
                    if H[i][j]:
                        continue
                    f = (vid(i, j, 1), vid(i + 1, j, 1), vid(i + 1, j + 1, 1), vid(i, j + 1, 1))
                    F.append(f)
                    F.append((vid(i, j + 1, -1), vid(i + 1, j + 1, -1), vid(i + 1, j, -1), vid(i, j, -1)))
                    for (di, dj, e) in ((0, -1, ((i, j), (i + 1, j))), (1, 0, ((i + 1, j), (i + 1, j + 1))), (0, 1, ((i + 1, j + 1), (i, j + 1))), (-1, 0, ((i, j + 1), (i, j)))):
                        ii, jj = i + di, j + dj
                        if not (0 <= ii < nu and 0 <= jj < nv) or H[ii][jj]:
                            (p, q) = e
                            F.append((vid(*q, 1), vid(*p, 1), vid(*p, -1), vid(*q, -1)))
            return np.array(V), F, np.array(D)
        V, F, D = build(max(2, int(lu / step)), max(2, int(lv / step)), True)
        self.add_hi(mat, V, F, recipe, R, dmg=D)
        # the game mesh: a ring of quads round the hole, or a plain slab with a ragged top
        for lod in lods:
            if hole and not cutp and lod < 2:
                n = len(hole)
                outer = [(0, 0), (lu, 0), (lu, lv), (0, lv)]
                f = lambda q, s: O + U * q[0] + Vv * q[1] + N * (s * T / 2)
                Vs, Fs = [], []
                for s in (1, -1):
                    base = len(Vs)
                    Vs += [f(q, s) for q in outer] + [f(q, s) for q in hole]
                    # fan: each hole vertex joins its nearest outer corner
                    near = [min(range(4), key=lambda k: math.dist(outer[k], q)) for q in hole]
                    fs = []
                    for k in range(n):
                        k2 = (k + 1) % n
                        a, b = near[k], near[k2]
                        fs.append((base + a, base + 4 + k2, base + 4 + k))
                        while a != b:
                            nx = (a + 1) % 4
                            fs.append((base + a, base + nx, base + 4 + k2))
                            a = nx
                    Fs += fs if s == 1 else [tuple(reversed(q)) for q in fs]
                for k in range(4):
                    k2 = (k + 1) % 4
                    Fs.append((k2, k, 4 + n + k, 4 + n + k2))
                for k in range(n):
                    k2 = (k + 1) % n
                    Fs.append((4 + k, 4 + k2, 8 + n + k2, 8 + n + k))
                self.add_lo(Vs, Fs, (lod,))
            else:
                nu = (max(3, int(lu / 0.13)) if lod == 0 else 3) if cutp else 1
                keep_hole = hole if (hole and lod == 0) else None
                us = np.linspace(0, lu, nu + 1)
                P = []
                for u in us:
                    t = topv(u)
                    P.append([O + U * u + N * T / 2, O + U * u + Vv * t + N * T / 2, O + U * u + Vv * t - N * T / 2, O + U * u - N * T / 2])
                Vs = np.array(P).reshape(-1, 3)
                Fs = []
                for i in range(nu):
                    a, b = i * 4, i * 4 + 4
                    if max(topv(us[i]), topv(us[i + 1])) < 0.02:
                        continue
                    Fs += [(a, b, b + 1, a + 1), (a + 1, b + 1, b + 2, a + 2), (a + 2, b + 2, b + 3, a + 3)]
                Fs += [(0, 1, 2, 3), (nu * 4 + 3, nu * 4 + 2, nu * 4 + 1, nu * 4)]
                self.add_lo(Vs, Fs, (lod,))

    # --- roof tiles
    def tiles(self, pos, lu, lv, pitch=0.115, r=0.030, row=0.13, vmax=None, lods=(0, ), lose=0.0, segv=1, low=None, under=True, seed=3, ribs=True):
        """Hongawara: round cover tiles running up the slope over shallow pans. pos(u, v, d) is the roof surface
        (u along the eave, v up the slope, d outward); vmax(u) trims a hip. `lose` is the share of tiles gone."""
        vmax = vmax or (lambda u: lv)
        cols = max(1, round(lu / pitch))
        pitch = lu / cols
        rng = random.Random(self.seed * 13 + seed)
        ok3 = lambda p: p[2] < self.top(p[0], p[1])
        for c in range(cols):
            uc = (c + 0.5) * pitch
            L = vmax(uc)
            if L < 0.03:
                continue
            nr = max(1, round(L / row))
            gone = [rng.random() < lose or not ok3(pos(uc, (k + 0.5) * L / nr, 0)) for k in range(nr)]
            for k in range(nr):
                if gone[k]:
                    continue
                a, b = k * L / nr, min(L, (k + 1.12) * L / nr)
                drop = 0.0 if not lose else rng.uniform(-0.01, 0.004)
                tw = rng.uniform(-0.004, 0.004)
                # cover tile
                P = np.zeros((9, 5, 3))
                for i in range(9):
                    an = math.pi * i / 8
                    for j in range(5):
                        t = j / 4
                        rr = r * (1.07 - 0.12 * t) + (0.004 if j < 2 else 0)
                        P[i, j] = pos(uc + math.cos(an) * -rr + tw * t, a + (b - a) * t, math.sin(an) * rr + 0.012 + 0.010 * (1 - t) + drop)
                V, F = grid(P)
                self.add_hi('tile', V, F, 'dense', scale=0.8)
                if k == 0:      # round eave end
                    ring = [pos(uc + math.cos(q) * r * 1.12, a - 0.004, math.sin(q) * r * 1.12 + 0.016) for q in np.linspace(0, 2 * math.pi, 14, endpoint=False)]
                    back = [pos(uc + math.cos(q) * r * 1.12, a + 0.02, math.sin(q) * r * 1.12 + 0.016) for q in np.linspace(0, 2 * math.pi, 14, endpoint=False)]
                    V, F = prism(np.array(back), np.array(ring))
                    self.add_hi('tile', V, F, 'dense')
                # pan to the right
                um = uc + pitch / 2
                P = np.zeros((7, 4, 3))
                for i in range(7):
                    q = i / 6 * 2 - 1
                    for j in range(4):
                        t = j / 3
                        P[i, j] = pos(np.clip(um + q * pitch * 0.5, 0, lu), min(a + (b - a) * t, max(0, vmax(min(lu, um)))), q * q * 0.012 + 0.012 * (1 - t) + drop)
                V, F = grid(P)
                self.add_hi('tile', V, F, 'dense', scale=0.8)
        # game mesh: a tent per cover tile, one pan quad between
        cv = np.linspace(0, 1, segv + 1)
        for c in range(cols):
            u0, uc, u1 = c * pitch, (c + 0.5) * pitch, (c + 1) * pitch
            L = vmax(uc)
            if L < 0.03:
                continue
            # damaged columns end where their tiles do
            ks = np.linspace(0, L, 9)
            good = [ok3(pos(uc, k, 0)) for k in ks]
            if not any(good[:-1]):
                continue
            if self._top and not all(good):
                g0 = good.index(True)
                g1 = g0
                while g1 + 1 < 9 and good[g1 + 1]:
                    g1 += 1
                lo_v, hi_v = ks[g0], ks[g1]
                if hi_v - lo_v < 0.04:
                    continue
            else:
                lo_v, hi_v = 0, L
            prof = [(u0, 0.004), (uc - r * 1.1, 0.010)] + [(uc - math.cos(q) * r, 0.014 + math.sin(q) * r) for q in (0.75, math.pi / 2, math.pi - 0.75)] + [(uc + r * 1.1, 0.010), (u1, 0.004)]
            near = prof
            for lod in ((0, 2) if low and 2 in low and ribs else (0,)):
                prof = near if lod == 0 else [(u0, 0.004), (uc, r + 0.022), (u1, 0.004)]
                P = np.zeros((len(prof), segv + 1, 3))
                for i, (u, d) in enumerate(prof):
                    vm = vmax(u) if vmax else L
                    for j, t in enumerate(cv):
                        v = lo_v + (hi_v - lo_v) * t
                        P[i, j] = pos(u, lo_v + (max(vm, lo_v) - lo_v) * t if hi_v == L else v, d)      # each edge runs up to the hip
                V, F = grid(P)
                if lod == 0:            # the round end over the eave
                    n0, s = len(V), segv + 1
                    V = np.vstack([V, [pos(uc - r * 1.1, lo_v, -0.012), pos(uc + r * 1.1, lo_v, -0.012)]])
                    F.append((n0, n0 + 1, 5 * s, 4 * s, 3 * s, 2 * s, s))
                else:                   # far off the end is one triangle
                    F.append((2 * (segv + 1), segv + 1, 0))
                self.add_lo(V, F, (lod,))
                self.lo[-1]['mid'] = lod == 2
        if low:
            for lod in low:
                if lod == 2 and ribs:
                    continue
                n = 1 if not self._top else 4
                for i in range(n):
                    ua, ub = lu * i / n, lu * (i + 1) / n
                    if self._top and not ok3(pos((ua + ub) / 2, 0.5 * max(vmax((ua + ub) / 2), 0.05), 0)):
                        continue
                    sv = segv if lod == 2 else 1
                    hip = n == 1 and vmax(1e-3) < vmax(lu / 2) - 1e-3
                    gs = (0, 0.25, 0.75, 1) if hip else (0, 1)
                    P = np.zeros((len(gs), sv + 1, 3))
                    # a hip's low panel is the trapezoid itself
                    for j, t in enumerate(np.linspace(0, 1, sv + 1)):
                        v = t * vmax(lu / 2)
                        if n == 1:
                            lo_u, hi_u = 0.0, lu
                            if vmax(0.0) < 1e-3 or vmax(1e-3) < v:
                                # solve the hip edge
                                us = np.linspace(0, lu / 2, 60)
                                lo_u = next((q for q in us if vmax(q) >= v - 1e-6), lu / 2)
                                hi_u = lu - lo_u
                        else:
                            lo_u, hi_u = ua, ub
                        for gi, g in enumerate(gs):
                            u = lo_u + (hi_u - lo_u) * g
                            P[gi, j] = pos(u, v if n == 1 else t * vmax(u), 0.0 if hip and g in (0, 1) else 0.02)      # damaged strips follow the hip too
                    V, F = grid(P)
                    self.add_lo(V, F, (lod,))

    def cloth(self, O, U, Dn, lu, lv, mat='team', wave=0.03, lods=(0,), nu=4, nv=5, crest=0.0, tatter=0.0, N=None):
        """A hanging cloth, seen from both sides; team colour, with the clan's flame crest if `crest` (its size)."""
        O, U, Dn = np.asarray(O, float), unit(U), unit(Dn)
        if O[2] > self.top(O[0], O[1]) + 0.02:
            return
        N = np.cross(Dn, U) if N is None else unit(N)
        sd = self.rng.randrange(999)

        def S(u, v, d=0.0):
            w = wave * (v / lv) ** 0.6 * (math.sin(u / lu * 5.1 + v * 3.7 + sd) * 0.6 + 0.4 * math.sin(v / lv * 6 + sd * 2))
            return O + U * u + Dn * v + N * (w + d)

        def P(a, b, d):
            G = np.zeros((a + 1, b + 1, 3))
            for i in range(a + 1):
                u = lu * i / a
                cutv = lv * (1 - tatter * (0.5 + 0.5 * n1(u * 14, sd)) ** 2)
                for j in range(b + 1):
                    G[i, j] = S(u, cutv * j / b, d)
            return G
        R = np.stack([U, Dn, N], 1)
        for d, flip in ((0.004, 1), (-0.004, -1)):
            G = P(28, int(28 * max(1, lv / lu)), d)
            V, F = grid(G if flip < 0 else G[::-1])
            self.add_hi(mat, V, F, 'cloth', R)
            for lod in lods:
                a, b = (nu, nv) if lod == 0 else (1, 2 if lod == 2 else 1)
                G = P(a, b, d)
                V, F = grid(G if flip < 0 else G[::-1])
                self.add_lo(V, F, (lod,), smooth=True)
            if crest:
                cu, cv = lu / 2, lv * 0.40
                seams = []
                for ang in (-math.pi / 2, -math.pi / 2 + 2.094, -math.pi / 2 + 4.189):      # three embers in a ring, as on the Dojo
                    pts = []
                    for t in np.linspace(0, 1, 14):
                        rr = crest * (0.055 + 0.30 * t)
                        w = crest * 0.125 * math.sin(math.pi * t ** 0.85) ** 0.75
                        c, s = math.cos(ang), math.sin(ang)
                        pts.append([(cu + c * rr - s * k * w, cv + s * rr + c * k * w) for k in (-1, 1)])
                    seams.append(pts)
                seams.append([[(cu + math.cos(a) * crest * k, cv + math.sin(a) * crest * k) for k in (0.42, 0.50)] for a in np.linspace(0, 2 * math.pi, 49)])
                for pts in seams:
                    G = np.array([[S(x, y, d * 1.7) for x, y in (q[k] for q in pts)] for k in (0, 1)])
                    V, F = grid(G)
                    f = F[len(F) // 2]
                    n = np.cross(V[f[1]] - V[f[0]], V[f[2]] - V[f[0]])
                    self.add_hi('crest', V, F if np.dot(n, N) * d > 0 else [tuple(reversed(f)) for f in F], 'dense', R)

    def cut_y(self, y0, y1):
        """Saw everything off at y0 and y1, closing the cut ends of whatever was closed."""
        for key in ('lo', 'hi'):
            keep = []
            for q in getattr(self, key):
                for s, lim in ((1, y1), (-1, -y0)):
                    q = _saw(q, s, lim)
                    if q is None:
                        break
                if q is not None:
                    if key == 'lo':
                        q.update(c=q['V'].mean(0), lo=q['V'].min(0), hi=q['V'].max(0))
                    keep.append(q)
            setattr(self, key, keep)

    def tris(self, lod):
        return sum(len(f) - 2 for q in self.lo if lod in q['lods'] for f in q['F'])
