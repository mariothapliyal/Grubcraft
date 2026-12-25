"""Choir crystal kit, part 1: parts, charts, atlas, building states, detail levels and glb files (numpy only).

Authored Z up, front towards -Y, 1 unit = 1 tile; exported Y up, front +Z.

Two kinds of part, so that every state and detail level can draw the SAME texture set:
  Convex  a crystal, block or bar: the space inside a set of planes. Each plane owns one flat chart, so a plane can
          be dropped (detail level) or added (a break, a building stage, a collapse cut) without new texture space.
  Grid    a swept or lathed skin (fork tines, bells, hoops): stations along u, a closed profile along v.
Cut faces all use shared 'break' charts.
"""
import json, math, struct, zlib
import numpy as np

TAU = 2 * math.pi


def V(*a):
    return np.array(a, float)


def unit(a):
    a = np.asarray(a, float)
    return a / max(1e-12, np.linalg.norm(a))


def rot(axis, ang):
    a = unit(axis); c, s = math.cos(ang), math.sin(ang)
    x, y, z = a
    K = np.array([[0, -z, y], [z, 0, -x], [-y, x, 0]])
    return np.eye(3) + s * K + (1 - c) * K @ K


def align(axis, roll=0.0):
    """Rotation taking +Z to `axis`."""
    a = unit(axis)
    z = V(0, 0, 1)
    c = np.cross(z, a)
    if np.linalg.norm(c) < 1e-9:
        R = np.eye(3) if a[2] > 0 else rot((1, 0, 0), math.pi)
    else:
        R = rot(c, math.acos(max(-1, min(1, a[2]))))
    return R @ rot(z, roll)


def seed_of(*k):
    return zlib.crc32(repr(k).encode())


# ------------------------------------------------------------------ charts
class Chart:
    """A rectangle of the atlas, w x h metres. kind 'poly': point(x, y) = o + x eu + y ev."""
    def __init__(s, kind, mat, w, h, **k):
        s.kind, s.mat, s.w, s.h = kind, mat, max(w, 0.004), max(h, 0.004)
        s.dens = k.pop('dens', 1.0)
        s.seed = k.pop('seed', 0)
        s.__dict__.update(k)
        s.rect = None

    def P(s, x, y):
        if s.kind == 'grid':
            G = s.G; us, vs = s.us, s.vs
            fu = np.interp(x, us, np.arange(len(us))); fv = np.interp(y, vs, np.arange(len(vs)))
            i = np.clip(fu.astype(int), 0, G.shape[0] - 2); j = np.clip(fv.astype(int), 0, G.shape[1] - 2)
            a = (fu - i)[..., None]; b = (fv - j)[..., None]
            return (G[i, j] * (1 - a) + G[i + 1, j] * a) * (1 - b) + (G[i, j + 1] * (1 - a) + G[i + 1, j + 1] * a) * b
        return s.o + x[..., None] * s.eu + y[..., None] * s.ev


def clip(poly, n, d, eps=1e-7):
    """Keep the side n.p <= d of polygon (list of points)."""
    out = []
    k = len(poly)
    dist = [n[0] * p[0] + n[1] * p[1] + n[2] * p[2] - d for p in poly]
    for i in range(k):
        p, q, a, b = poly[i], poly[(i + 1) % k], dist[i], dist[(i + 1) % k]
        if a <= eps:
            out.append(p)
        if (a < -eps and b > eps) or (a > eps and b < -eps):
            t = a / (a - b)
            out.append((p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1]), p[2] + t * (q[2] - p[2])))
    return out


def face_of(planes, i, big=30.0):
    n, d = planes[i][0], planes[i][1]
    a = np.cross(n, (0, 0, 1) if abs(n[2]) < 0.9 else (1, 0, 0)); a = a / np.linalg.norm(a); b = np.cross(n, a)
    c = np.asarray(n) * d
    poly = [tuple(c + big * (x * a + y * b)) for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    for j, pl in enumerate(planes):
        if j == i:
            continue
        nj = pl[0]
        dot = n[0] * nj[0] + n[1] * nj[1] + n[2] * nj[2]
        if dot > 0.99999 and (pl[1] < d or (pl[1] == d and j < i)):
            return []
        if dot > 0.99999:
            continue
        poly = clip(poly, nj, pl[1])
        if len(poly) < 3:
            return []
    # drop repeated points
    out = []
    for p in poly:
        if not out or sum((p[k] - out[-1][k]) ** 2 for k in range(3)) > 1e-10:
            out.append(p)
    if len(out) > 2 and sum((out[0][k] - out[-1][k]) ** 2 for k in range(3)) <= 1e-10:
        out.pop()
    return out if len(out) >= 3 else []


# ------------------------------------------------------------------ parts
class Part:
    looks = '34d'
    keep = 0          # >0: kept at that detail level and below whatever its size

    def bounds(s):
        p = s.points(); return p.min(0), p.max(0)


class Convex(Part):
    """planes: (normal, offset, level) with level the highest detail level that draws the plane (3 = always)."""
    far_mode = 'whole'      # 'whole', 'struck' or 'pieces': which set of far_hidden planes counts (set by build.py)
    def __init__(s, planes, mat, axis=(0, 0, 1), foot=None, dens=1.0, brk='break_glass', seed=0, mats=None, tone=None):
        s.planes = [(tuple(map(float, n)), float(d), l) for n, d, l in planes]
        s.mat, s.axis, s.dens, s.brk, s.seed, s.mats = mat, unit(axis), dens, brk, seed, mats or {}
        s.tone = tone
        s.charts = {}
        s.far_hidden = {}       # by (far_mode, detail level 2 or 3): planes left out of the mesh
        s.cache = {}
        base = [p for p in s.planes if p[2] == 3]
        s.base = base
        polys = [face_of(base, i) for i in range(len(base))]
        pts = np.array([p for f in polys for p in f]) if any(polys) else np.zeros((1, 3))
        s._pts = pts
        z = pts @ s.axis
        s.z0, s.z1 = z.min(), z.max()
        s.foot = s.z0 if foot is None else foot
        for i, f in enumerate(polys):
            if f:
                s._chart(base[i], np.array(f), i)
        # chip planes: charted from the full solid
        full = s.planes
        for i, p in enumerate(full):
            if p[2] < 3:
                f = face_of(full, i)
                if f:
                    s._chart(p, np.array(f), 100 + i)

    def _chart(s, pl, f, i):
        n = np.array(pl[0])
        if n[2] < -0.95 and f[:, 2].max() < 0.03:
            return      # face down on the ground: never seen
        ev = s.axis - n * (s.axis @ n)
        if np.linalg.norm(ev) < 0.2:
            e = f[1] - f[0]; ev = e
        ev = unit(ev - n * (ev @ n)); eu = np.cross(ev, n)
        x, y = f @ eu, f @ ev
        o = n * pl[1] + eu * x.min() + ev * y.min()
        q = np.stack([x - x.min(), y - y.min()], 1)
        s.charts[pl] = Chart('poly', s.mats.get(i, s.mat), x.max() - x.min(), y.max() - y.min(), o=o, eu=eu, ev=ev, n=n,
                             poly=q, seed=seed_of(s.seed, i), dens=s.dens, part=s)

    def points(s):
        return s._pts

    def tris(s, lod):
        return sum(len(f) - 2 for _, f in s.mesh(lod, ()))

    def mesh(s, lod, cuts):
        key = (Convex.far_mode, min(lod, 3), tuple((tuple(np.round(c[0], 6)), round(c[1], 6)) for c in cuts))
        if key in s.cache:
            return s.cache[key]
        pl = [p for p in s.planes if p[2] >= lod and (p[2] == 3 or p in s.charts)]      # a bevel the chips hide has no chart: leave it out
        full = pl + [(tuple(map(float, c[0])), float(c[1]), c[2] if len(c) > 2 and c[2] else s.brk) for c in cuts]
        out = []
        for i, p in enumerate(full):
            f = face_of(full, i)
            if i < len(pl) and lod >= 2 and p in s.far_hidden.get((Convex.far_mode, min(lod, 3)), ()) and not (cuts and Convex.far_mode == 'struck' and p[0][2] > -.95 and not s.far_hidden.get('slab')):
                continue      # a face no one sees from afar: still bounds the solid, but costs no triangles
            if f and (i >= len(pl) or p in s.charts):
                out.append((p, np.array(f)))
        s.cache[key] = out
        return out

    def emit(s, lod, cuts, shared):
        for p, f in s.mesh(lod, cuts):
            n = np.array(p[0])
            if p in s.charts and not isinstance(p[2], str):
                c = s.charts[p]
                uv = np.stack([np.clip((f - c.o) @ c.eu, 0, c.w), np.clip((f - c.o) @ c.ev, 0, c.h)], 1)
                eu = c.eu
            else:
                c = shared[p[2] if isinstance(p[2], str) else s.brk]
                eu = unit(np.cross(n, (0, 0, 1)) if abs(n[2]) < 0.95 else V(1, 0, 0)); ev = np.cross(n, eu)
                uv = break_uv(c, f, eu, ev)
            k = len(f)
            yield c, f, np.repeat(n[None], k, 0), np.repeat(eu[None], k, 0), uv, [(0, i, i + 1) for i in range(1, k - 1)]


def break_uv(c, f, eu, ev):
    x, y = f @ eu, f @ ev
    x, y = x - (x.min() + x.max()) / 2, y - (y.min() + y.max()) / 2
    k = min(1.0, c.w * 0.98 / max(1e-6, np.ptp(x)), c.h * 0.98 / max(1e-6, np.ptp(y)))
    return np.stack([c.w / 2 + x * k, c.h / 2 + y * k], 1)


class Grid(Part):
    """G[nu, nv, 3], profile closed along v (the last column repeats the first). `sharp` keeps profile corners hard."""
    def __init__(s, G, mat, sharp=True, loop=False, dens=1.0, brk='break_metal', seed=0, caps=(True, True), step=(2, 4, 8),
                 vstep=(1, 2, 2), **par):
        s.G = np.asarray(G, float); s.mat, s.sharp, s.loop, s.brk, s.caps = mat, sharp, loop, brk, caps
        s.step, s.vstep = step, vstep
        nu, nv = s.G.shape[:2]
        du = np.linalg.norm(np.diff(s.G, axis=0), axis=2).max(1)
        dv = np.linalg.norm(np.diff(s.G, axis=1), axis=2)
        dv = dv.max(0)
        s.us = np.r_[0, np.cumsum(np.maximum(du, 1e-4))]; s.vs = np.r_[0, np.cumsum(np.maximum(dv, 1e-4))]
        s.chart = Chart('grid', mat, s.us[-1], s.vs[-1], G=s.G, us=s.us, vs=s.vs, sharp=sharp, seed=seed_of(seed, 'g'),
                        dens=dens, part=s, **par)
        s.charts = {0: s.chart}
        # outward test: profile must wind so du x dv points out
        c = s.G.mean(1); i = nu // 2
        a, b = s.G[min(i + 1, nu - 1), 0] - s.G[max(i - 1, 0), 0], s.G[i, 1] - s.G[i, 0]
        s.flip = np.cross(a, b) @ ((s.G[i, 0] + s.G[i, 1]) / 2 - c[i]) < 0

    def points(s):
        return s.G.reshape(-1, 3)

    def pick(s, lod):
        nu, nv = s.G.shape[:2]
        if lod == 0:
            return list(range(nu)), list(range(nv))
        a, b = s.step[lod - 1], s.vstep[lod - 1]
        I = sorted(set(list(range(0, nu, a)) + [nu - 1])); J = sorted(set(list(range(0, nv, b)) + [nv - 1]))
        if len(I) > 2 and I[-1] - I[-2] < a * 0.5:
            I.pop(-2)
        return I, J

    def tris(s, lod):
        I, J = s.pick(lod)
        return 2 * (len(I) - 1) * (len(J) - 1) + (0 if s.loop else 2 * max(0, len(J) - 3))

    def emit(s, lod, cuts, shared):
        I, J = s.pick(lod)
        if cuts and len(I) < s.G.shape[0]:
            I = s.pick(max(0, lod - 1))[0]
        cen = s.G[:, :-1].mean(1)
        ok = np.ones(len(I), bool)
        for c in cuts:
            ok &= cen[I] @ np.array(c[0]) <= c[1] + 1e-6
        runs, r = [], []
        for k, i in enumerate(I):
            if ok[k]:
                r.append(i)
            elif r:
                runs.append(r); r = []
        if r:
            runs.append(r)
        for r in runs:
            if len(r) < 2:
                continue
            yield from s._run(r, J, shared, r[0] == 0, r[-1] == s.G.shape[0] - 1)

    def _run(s, I, J, shared, first, last):
        G = s.G[np.ix_(I, J)]
        c = s.chart
        fl = -1.0 if s.flip else 1.0
        tu = np.gradient(G, axis=0)
        if s.loop and first and last:
            t = G[1] - G[-2]; tu[0] = tu[-1] = t / 2
        def quads(P, N, T, uv, nI, nJ):
            tr = []
            for i in range(nI - 1):
                for j in range(nJ - 1):
                    a, b, d, e = i * nJ + j, (i + 1) * nJ + j, (i + 1) * nJ + j + 1, i * nJ + j + 1
                    tr += [(a, b, d), (a, d, e)] if fl > 0 else [(a, d, b), (a, e, d)]
            return tr
        def nrm(A):
            return A / np.maximum(np.linalg.norm(A, axis=-1, keepdims=True), 1e-9)
        U, W = s.us[I], s.vs[J]
        if s.sharp:
            for j in range(len(J) - 1):
                P = G[:, j:j + 2]
                e = np.repeat((P[:, 1] - P[:, 0])[:, None], 2, 1)
                T = nrm(tu[:, j:j + 2]); N = nrm(np.cross(T, e)) * fl
                uv = np.stack(np.meshgrid(U, W[j:j + 2], indexing='ij'), -1)
                yield c, P.reshape(-1, 3), N.reshape(-1, 3), T.reshape(-1, 3), uv.reshape(-1, 2), quads(0, 0, 0, 0, len(I), 2)
        else:
            tv = np.gradient(G, axis=1); t = G[:, 1] - G[:, -2]; tv[:, 0] = tv[:, -1] = t / 2
            T = nrm(tu); N = nrm(np.cross(tu, tv)) * fl
            uv = np.stack(np.meshgrid(U, W, indexing='ij'), -1)
            yield c, G.reshape(-1, 3), N.reshape(-1, 3), T.reshape(-1, 3), uv.reshape(-1, 2), quads(0, 0, 0, 0, len(I), len(J))
        if s.loop and first and last:
            return
        for end, k in ((0, 0), (1, -1)):
            if (first if end == 0 else last) and not s.caps[end]:
                continue
            f = G[k, :-1]
            if np.ptp(f, axis=0).max() < 1e-4:
                continue
            d = unit(s.G[I[1]].mean(0) - s.G[I[0]].mean(0)) if end == 0 else unit(s.G[I[-1]].mean(0) - s.G[I[-2]].mean(0))
            n = -d if end == 0 else d
            eu = unit(np.cross(n, (0, 0, 1)) if abs(n[2]) < 0.95 else V(1, 0, 0)); ev = np.cross(n, eu)
            cb = shared[s.brk]
            m = len(f)
            tr = [(0, i, i + 1) for i in range(1, m - 1)]
            if np.cross(f[1] - f[0], f[2 % m] - f[1]) @ n < 0:
                tr = [(a, c_, b) for a, b, c_ in tr]
            yield cb, f, np.repeat(n[None], m, 0), np.repeat(eu[None], m, 0), break_uv(cb, f, eu, ev), tr


# ------------------------------------------------------------------ makers
def xf_planes(planes, R, t):
    out = []
    for n, d, l in planes:
        m = R @ np.asarray(n, float)
        out.append((m, d + m @ t, l))
    return out


def crystal(base, axis, L, r, seed, mat='frost', tip=1.0, sink=0.12, chips=3, taper=0.02, roll=None, flat=1.0, dens=1.0, brk='break_glass'):
    """A quartz point: uneven six-sided prism, stepped uneven point, chipped edges. L is the whole length."""
    g = np.random.RandomState(seed % (2 ** 31))
    roll = g.uniform(0, TAU) if roll is None else roll
    R = align(axis, roll); t = np.asarray(base, float)
    pl = []
    ang = [i * TAU / 6 + g.uniform(-0.1, 0.1) for i in range(6)]
    off = [r * g.uniform(0.74, 0.98) * (flat if i % 3 == 0 else 1) for i in range(6)]
    for a, o in zip(ang, off):
        n = unit(V(math.cos(a), math.sin(a), taper * g.uniform(0.3, 1.6)))
        pl.append((n, o * n[0] / math.cos(a) if abs(math.cos(a)) > 0.3 else o * n[1] / math.sin(a), 3))
    # the point: three big faces, three small, each through the axis near its own height
    el = math.atan2(0.62 / tip, 1.0)
    for i, a in enumerate(ang):
        n = V(math.cos(a) * math.cos(el), math.sin(a) * math.cos(el), math.sin(el))
        h = L * (1 - (0.0 if i % 2 == 0 else -0.02) + (g.uniform(-0.05, 0.02) if i % 2 == 0 else g.uniform(0.0, 0.05)))
        pl.append((n, n[2] * h, 3))
    pl.append((V(0, 0, -1), sink, 3))
    for k in range(chips):      # chips along prism edges and shoulders
        i = g.randint(6); a = (ang[i] + ang[(i + 1) % 6] + (TAU if i == 5 else 0)) / 2 + g.uniform(-0.15, 0.15)
        z = g.uniform(-0.6, 0.6) * min(1, 2.5 * r / L)      # on a long crystal a tilted chip would slice the whole point off
        n = unit(V(math.cos(a), math.sin(a), z))
        w = max(off[i], off[(i + 1) % 6]) * 1.12
        pl.append((n, n @ V(w * math.cos(a), w * math.sin(a), L * g.uniform(0.15, 0.8)) - r * g.uniform(0.02, 0.10), 0))
    return Convex(xf_planes(pl, R, t), mat, axis=R @ V(0, 0, 1), seed=seed, dens=dens, brk=brk, foot=float(t @ (R @ V(0, 0, 1))))


def shard(c, axis, L, r, seed, mat='frost', sides=5, up=0.6, chips=1, flat=1.0, dens=1.0, brk='break_glass', roll=None):
    """A double-ended floating shard centred at c."""
    g = np.random.RandomState(seed % (2 ** 31)); R = align(axis, g.uniform(0, TAU) if roll is None else roll)
    pl = []
    for i in range(sides):
        a = i * TAU / sides + g.uniform(-0.12, 0.12)
        rr = r * g.uniform(0.8, 1.05) * (flat if i % 2 else 1)
        for h in (L * up * g.uniform(0.93, 1.05), -L * (1 - up) * g.uniform(0.93, 1.05)):
            n = unit(V(math.cos(a) * abs(h), math.sin(a) * abs(h), rr * (1 if h > 0 else -1)))
            pl.append((n, n[2] * h, 3))
    for k in range(chips):
        a = g.uniform(0, TAU); n = unit(V(math.cos(a), math.sin(a), g.uniform(-1, 1)))
        pl.append((n, r * g.uniform(0.62, 0.75), 0))
    return Convex(xf_planes(pl, R, np.asarray(c, float)), mat, axis=R @ V(0, 0, 1), seed=seed, dens=dens, brk=brk)


def block(pts, z0, z1, mat, seed=0, bev=0.02, brk='break_stone', axis=(0, 0, 1), dens=1.0, chips=0, R=None, t=None, batter=0.0, mats=None, tone=None):
    """A convex plan polygon (counter-clockwise, 2D) raised from z0 to z1 with worn, bevelled top and side edges."""
    g = np.random.RandomState(seed % (2 ** 31))
    pts = [np.asarray(p, float) for p in pts]; m = len(pts); pl = []
    ns = []
    for i in range(m):
        e = pts[(i + 1) % m] - pts[i]; n = unit(V(e[1], -e[0], 0)); ns.append((n, n[:2] @ pts[i]))
        nb = unit(n + V(0, 0, batter)); pl.append((nb, nb[:2] @ pts[i] + nb[2] * z0, 3))
    pl += [(V(0, 0, 1), z1, 3), (V(0, 0, -1), -z0, 3)]
    if bev:
        for i, (n, d) in enumerate(ns):
            d1 = d - batter * (z1 - z0)
            b = bev * g.uniform(0.7, 1.4)
            q = unit(n + V(0, 0, 1)); pl.append((q, q[0:3] @ V(*(n[:2] * d1), z1) - b * 0.7, 1))
            n2 = ns[(i + 1) % m][0]
            if n @ n2 < 0.95:
                q = unit(n + n2); p = pts[(i + 1) % m]; b = bev * g.uniform(0.5, 1.2)
                pl.append((q, q[:2] @ p - b * 0.7, 0))
    for k in range(chips):
        i = g.randint(m); p = pts[i]; q = unit(ns[i][0] + ns[i - 1][0] + V(0, 0, g.uniform(0.8, 1.6)))
        pl.append((q, q @ V(p[0], p[1], z1) - g.uniform(0.02, 0.06), 0))
    if R is not None or t is not None:
        R = np.eye(3) if R is None else R; t = np.zeros(3) if t is None else np.asarray(t, float)
        pl = xf_planes(pl, R, t); axis = R @ np.asarray(axis, float)
    return Convex(pl, mat, axis=axis, seed=seed, dens=dens, brk=brk, mats=mats, tone=tone)


def rect(w, d, cx=0, cy=0):
    return [(cx - w / 2, cy - d / 2), (cx + w / 2, cy - d / 2), (cx + w / 2, cy + d / 2), (cx - w / 2, cy + d / 2)]


def octo(hw, ch, hd=None):
    hd = hd or hw
    return [(-hw + ch, -hd), (hw - ch, -hd), (hw, -hd + ch), (hw, hd - ch), (hw - ch, hd), (-hw + ch, hd), (-hw, hd - ch), (-hw, -hd + ch)]


def ngon(r, n, ph=0.0, c=(0, 0)):
    return [(c[0] + r * math.cos(ph + TAU * i / n), c[1] + r * math.sin(ph + TAU * i / n)) for i in range(n)]


def bar(a, b, w, h, mat, up=(0, 0, 1), seed=0, bev=0.008, m0=None, m1=None, brk='break_metal', dens=1.0, ends=None):
    """A straight bar a to b, w across and h along `up`; m0/m1 = optional mitre plane normals at the ends."""
    a, b = np.asarray(a, float), np.asarray(b, float); d = unit(b - a)
    x = unit(np.cross(d, up)); u = np.cross(x, d); c = (a + b) / 2
    pl = [(x, x @ c + w / 2, 3), (-x, -x @ c + w / 2, 3), (u, u @ c + h / 2, 3), (-u, -u @ c + h / 2, 3)]
    n0 = -d if m0 is None else np.asarray(m0, float); n1 = d if m1 is None else np.asarray(m1, float)
    pl += [(n0, n0 @ a, 3), (n1, n1 @ b, 3)]
    if bev:
        for sx in (-1, 1):
            for su in (-1, 1):
                q = unit(sx * x + su * u); pl.append((q, q @ (c + sx * x * w / 2 + su * u * h / 2) - bev, 0))
    return Convex(pl, mat, axis=d, seed=seed, brk=brk, dens=dens)


def ring_bars(pts, z, w, h, mat, seed=0, gap=0.0, bev=0.006, brk='break_metal'):
    """Mitred bars round a closed 2D polygon, tops at z + h/2."""
    m = len(pts); out = []
    P = [V(p[0], p[1], z) for p in pts]
    for i in range(m):
        a, b = P[i], P[(i + 1) % m]; d = unit(b - a)
        d0 = unit(a - P[i - 1]); d1 = unit(P[(i + 2) % m] - b)
        n0, n1 = -unit(d + d0), unit(d + d1)
        out.append(bar(a + d * gap, b - d * gap, w, h, mat, seed=seed + i, bev=bev, m0=n0, m1=n1, brk=brk))
    return out


def ring_blocks(outer, inner, z0, z1, mat, seed=0, per=0.5, gap=0.008, **k):
    """Masonry: a closed ring of blocks between two similar polygons, about `per` long each."""
    out = []; m = len(outer)
    for i in range(m):
        a, b, c, d = map(np.array, (outer[i], outer[(i + 1) % m], inner[(i + 1) % m], inner[i]))
        n = max(1, int(round(np.linalg.norm(b - a) / per))); g = np.random.RandomState(seed + i)
        cuts = [0] + [(j + g.uniform(-0.12, 0.12)) / n for j in range(1, n)] + [1]
        for j in range(n):
            f, h = cuts[j], cuts[j + 1]
            e = unit(b - a) * gap / 2
            out.append(block([a + (b - a) * f + e, a + (b - a) * h - e, d + (c - d) * h - e, d + (c - d) * f + e], z0,
                             z1 + g.uniform(-0.006, 0.006), mat, seed=seed + i * 17 + j, **k))
    return out


def prof(w, h, ch=0.25):
    """Chamfered rectangle profile, closed (last = first)."""
    c = ch * min(w, h)
    p = octo(w / 2, c, h / 2)
    return np.array(p + [p[0]], float)


def circ(r, n, ph=0.0):
    p = ngon(r, n, ph)
    return np.array(p + [p[0]], float)


def sweep(path, profile, mat, up=(0, 1, 0), scale=None, sharp=True, loop=False, **k):
    """Profile (x across, y along `up`-ish) swept along a path."""
    P = np.asarray(path, float); n = len(P)
    T = np.gradient(P, axis=0)
    if loop:
        T[0] = T[-1] = P[1] - P[-2]
    G = np.zeros((n, len(profile), 3))
    for i in range(n):
        t = unit(T[i]); u = np.asarray(up[i] if np.ndim(up) == 2 else up, float); u = unit(u - t * (u @ t)); x = np.cross(u, t)
        sc = 1.0 if scale is None else scale[i]
        G[i] = P[i] + sc * (profile[:, :1] * x + profile[:, 1:2] * u)
    return Grid(G, mat, sharp=sharp, loop=loop, **k)


def lathe(c, rz, mat, n=24, axis=(0, 0, 1), sharp=False, caps=(True, True), roll=0.0, **k):
    """rz: [(radius, height)] turned about `axis` through c."""
    R = align(axis, roll); G = np.zeros((len(rz), n + 1, 3))
    for i, (r, z) in enumerate(rz):
        for j in range(n + 1):
            a = TAU * (j % n) / n; G[i, j] = np.asarray(c) + R @ V(max(r, 1e-4) * math.cos(a), max(r, 1e-4) * math.sin(a), z)
    g = Grid(G, mat, sharp=sharp, caps=caps, **k); q = np.asarray(rz, float); g.flip = bool((((q[1:, 0] + q[:-1, 0]) / 2) ** 2 * np.diff(q[:, 1])).sum() > 0); return g


def hoop(c, r, w, h, mat, axis=(0, 0, 1), n=32, arc=(0, 1), roll=0.0, **k):
    """A ring (or arc) of bar: w radially, h along the axis."""
    R = align(axis, roll); full = arc[1] - arc[0] > 0.999
    a = np.linspace(arc[0], arc[1], n + 1) * TAU
    path = [np.asarray(c) + R @ V(r * math.cos(x), r * math.sin(x), 0) for x in a]
    if full:
        path[-1] = path[0]
    return sweep(path, prof(w, h), mat, up=R @ V(0, 0, 1), loop=full, **k)


def fork(c, h, spread, w, d, mat='pewter', yaw=0.0, stem=0.1, n=14, flare=0.0, ax=None, **k):
    """A tuning fork: two swept halves in the local XZ plane. Returns ([parts], [tine tops])."""
    R0 = rot((0, 0, 1), yaw) if ax is None else ax
    C = np.asarray(c, float); r = spread / 2; zc = stem + r; parts, tops = [], []
    for sx in (-1, 1):
        p = [(0.0, stem), (0.0, stem)]
        p = [(sx * r * math.sin(a), zc - r * math.cos(a)) for a in np.linspace(0, math.pi / 2, n)]
        m = max(4, int((h - zc) / 0.22))
        p += [(sx * (r + flare * f * f), zc + (h - zc) * f) for f in np.linspace(0, 1, m + 1)[1:]]
        path = [C + R0 @ V(x, 0, z) for x, z in p]
        N = len(path); sc = np.interp(np.arange(N), [0, n, N - 1], [1.25, 1.08, 0.86])
        parts.append(sweep(path, prof(w, d, 0.28), mat, up=R0 @ V(0, 1, 0), scale=sc, caps=(False, True), seed=seed_of(tuple(C), sx), **k))
        tops.append(path[-1])
    return parts, tops


# ------------------------------------------------------------------ the building
class Item:
    def __init__(s, part, cuts=(), xf=None, node=0):
        s.part, s.cuts, s.xf, s.node = part, list(cuts), xf, node


BREAKS = {'break_glass': 1.1, 'break_stone': 0.8, 'break_metal': 0.25, 'break_growth': 0.7}
LOD_BUDGET = {'main': (25000, 8000, 2000, 500), 'tower': (20000, 6000, 1500, 400), 'wall': (3000, 1000, 300, 80),
              'gate': (15000, 5000, 1500, 400)}


class Building:
    def __init__(s, name, kind='main', atlas=2048, chunks=9):
        s.name, s.kind, s.atlas, s.chunks = name, kind, atlas, chunks
        s.parts = []      # (part, looks, cuts by look)
        s.hits = []       # damage spheres (centre, radius)
        s.shared = {k: Chart('break', k, w, w, seed=seed_of(k), dens=0.8) for k, w in BREAKS.items()}

    def add(s, parts, looks='1234', keep=0, cut=None, hard=False):
        """looks: 1 2 3 the building stages, 4 finished, d damaged (4 alone also means damaged; x = not when damaged).
        cut: {look: (normal, offset)} a growing part, cut with a glowing growth front. hard: damage never touches it."""
        if not looks: return parts
        for p in (parts if isinstance(parts, (list, tuple)) else [parts]):
            p.looks, p.keep, p.cut, p.hard = looks, keep, cut or {}, hard
            s.parts.append(p)
        return parts

    def hit(s, c, r):
        s.hits.append((np.asarray(c, float), r))

    # ---- states
    def items(s, state):
        if state in '123':
            return [Item(p, [(*p.cut[state], 'break_growth')] if state in p.cut else []) for p in s.parts if state in p.looks]
        der = getattr(s, 'derived', None)
        if state == '4' or (der is not None and state not in der):
            return [Item(p) for p in s.parts if state in p.looks]
        base, hits = der[state] if der is not None else ('4', s.hits)
        out = []
        for p in s.parts:
            if not (state in p.looks or (base in p.looks and ('x' not in p.looks or not hits) and not ('y' in p.looks and state in 'gb'))):
                continue
            cuts, gone = [], False
            for k, (c, r) in enumerate(hits):
                if p.hard or (der is not None and state in p.looks):
                    break
                pts = p.points(); cen = pts.mean(0)
                lo, hi = pts.min(0), pts.max(0)
                near = np.clip(c, lo, hi)
                if np.linalg.norm(near - c) > r or (isinstance(p, Grid) and np.linalg.norm(pts - c, axis=1).min() > r):
                    continue
                size = np.linalg.norm(hi - lo)
                g = np.random.RandomState((seed_of(getattr(p, 'seed', 0), tuple(np.round(cen, 3)), k)) % (2 ** 31))
                if np.linalg.norm(cen - c) < r * 0.62 or size < r * 0.45:
                    if np.linalg.norm(cen - c) < r * 0.9:
                        gone = True
                    continue
                # which end survives: the one nearer its foot
                foot = pts[np.argmin(pts[:, 2] - 0.15 * np.linalg.norm(pts - c, axis=1))]
                q = unit(foot - c)
                n = unit(-q + g.normal(0, 0.22, 3))
                cuts.append((n, n @ (c + q * r * g.uniform(0.35, 0.75))))
            if not gone:
                out.append(Item(p, cuts))
        return s.standing(out, base)

    def standing(s, items, base='4'):
        """Drop what the damage has left hanging in the air (parts that did hang together with the ground before)."""
        def boxes(its):
            L = []
            for i in its:
                q = [f[1] for f in i.part.emit(1, i.cuts, s.shared)]
                q = np.concatenate(q) if q else np.full((1, 3), 1e3); L.append((q.min(0), q.max(0)))
            return np.array(L)
        def held(b):
            ok = b[:, 0, 2] < 0.06; new = ok.copy()
            while new.any():
                t = np.zeros(len(b), bool)
                for k in np.nonzero(new)[0]:
                    t |= ((b[:, 0] <= b[k, 1] + 0.015) & (b[:, 1] >= b[k, 0] - 0.015)).all(1)
                new = t & ~ok; ok |= t
            return ok
        own = [p for p in s.parts if base in p.looks]; was = held(boxes([Item(p) for p in own])); pid = {id(p): w for p, w in zip(own, was)}
        now = held(boxes(items))
        return [i for i, k in zip(items, now) if k or i.part.hard or not pid.get(id(i.part), False)]

    def pieces(s):
        """The finished building cut into falling chunks by a Voronoi pattern (the damaged one's items, whole)."""
        it = s.items('4')
        pts = np.concatenate([i.part.points() for i in it]); lo, hi = pts.min(0), pts.max(0)
        big = [i.part for i in it]
        g = np.random.RandomState(seed_of(s.name) % (2 ** 31)); cand = np.array([p.points().mean(0) for p in big])
        wt = np.array([np.linalg.norm(np.ptp(p.points(), axis=0)) for p in big])
        C = [cand[np.argmax(wt)]]
        P2 = pts * V(1, 1, 0.8)
        while len(C) < s.chunks:
            d = np.min([np.linalg.norm(P2 - c * V(1, 1, 0.8), axis=1) for c in C], axis=0)
            C.append(pts[np.argmax(d * g.uniform(0.7, 1, len(d)))] * 0.8 + V(0, 0, lo[2] + (hi[2] - lo[2]) / 2) * 0.2 * V(1, 1, 1))
        for _ in range(6):
            own = np.argmin([np.linalg.norm(pts - c, axis=1) for c in C], axis=0)
            C = [pts[own == k].mean(0) if (own == k).any() else C[k] for k in range(len(C))]
        C = np.array(C); out = []
        for i in it:
            p = i.part; q = p.points()
            own = np.argmin(np.linalg.norm(q[:, None] - C[None], axis=2), axis=1); ks = np.unique(own)
            size = np.linalg.norm(np.ptp(q, axis=0))
            if len(ks) == 1 or size < 0.55:
                out.append(Item(p, [], node=int(np.argmin(np.linalg.norm(q.mean(0) - C, axis=1))))); continue
            for k in range(len(C)):
                cuts = []
                for j in range(len(C)):
                    if j != k:
                        n = C[j] - C[k]; L = np.linalg.norm(n); n = n / L
                        dd = n @ (C[j] + C[k]) / 2
                        if (q @ n).max() > dd:
                            cuts.append((n, dd, p.brk))
                out.append(Item(p, cuts, node=k))
        return out

    def mesh(s, items, lod, budget):
        """Pick parts, largest first, until the triangle budget is spent; returns {node: arrays}."""
        def size(p):
            e = np.sort(np.ptp(p.points(), axis=0)); return e[2] + 0.7 * e[1] + 0.3 * e[0]
        order = sorted(range(len(items)), key=lambda i: (-(1 if items[i].part.keep >= lod and items[i].part.keep else 0), -size(items[i].part)))
        nodes, used = {}, 0
        for i in order:
            it = items[i]; faces = list(it.part.emit(lod, it.cuts, s.shared))
            n = sum(len(f[5]) for f in faces)
            if n == 0:
                continue
            if used + n > budget * (1.1 if lod == 0 else 1):
                continue
            used += n
            nodes.setdefault(it.node, []).extend((f, it.xf) for f in faces)
        return {k: s.merge(v) for k, v in nodes.items()}, used

    def merge(s, faces):
        P, N, T, U, F = [], [], [], [], []; b = 0
        for (c, p, n, t, uv, tr), xf in faces:
            if xf is not None:
                R, o = xf; p, n, t = p @ R.T + o, n @ R.T, t @ R.T
            x0, y0, k = c.rect
            U.append(np.stack([(x0 + uv[:, 0] * k) / s.atlas, (y0 + (c.h - uv[:, 1]) * k) / s.atlas], 1))
            w = np.cross(n, t); P.append(p); N.append(n)
            # bitangent sign: Grid charts may be mirrored
            sg = np.full((len(p), 1), -1.0 if getattr(c, 'part', None) is not None and c.kind == 'grid' and c.part.flip else 1.0)
            T.append(np.concatenate([t, sg], 1)); F.append(np.array(tr) + b); b += len(p)
        return tuple(np.concatenate(a) for a in (P, N, T, U, F))

    # ---- atlas
    def pack(s, pad=2):
        ch = []; seen = set()
        for p in s.parts:
            for c in p.charts.values():
                if id(c) not in seen:
                    seen.add(id(c)); ch.append(c)
        ch += list(s.shared.values()); s.charts = ch
        A = s.atlas
        def attempt(k, put=False):
            q = sorted(ch, key=lambda c: -c.h * c.dens)
            # skyline-free shelves, with narrow charts stacked in the shelf's spare height
            y = 0; x = 0; H = 0; free = []
            for c in q:
                w, h = max(2, math.ceil(c.w * c.dens * k)) + 2 * pad, max(2, math.ceil(c.h * c.dens * k)) + 2 * pad
                if w > A or h > A:
                    return False
                spot = None
                for f in free:
                    if f[2] >= w and f[3] >= h:
                        spot = f; break
                if spot:
                    px, py = spot[0], spot[1]; free.remove(spot)
                    if spot[2] - w > 6: free.append((spot[0] + w, spot[1], spot[2] - w, h))
                    if spot[3] - h > 6: free.append((spot[0], spot[1] + h, spot[2], spot[3] - h))
                    free.sort(key=lambda f: f[2] * f[3])
                    if len(free) > 60: free = free[-60:]
                else:
                    if x + w > A:
                        if A - x > 6: free.append((x, y, A - x, H))
                        y += H; x = 0; H = 0
                    if H == 0: H = h
                    if y + h > A:
                        return False
                    px, py = x, y; x += w
                    if H - h > 6: free.append((px, py + h, w, H - h)); free.sort(key=lambda f: f[2] * f[3])
                if put:
                    c.rect = (px + pad, py + pad, c.dens * k)
            return True
        lo, hi = 10.0, 900.0
        for _ in range(16):
            m = (lo + hi) / 2
            if attempt(m): lo = m
            else: hi = m
        attempt(lo, True); s.density = lo
        return lo


# ------------------------------------------------------------------ glb
def yup(a):
    return np.stack([a[:, 0], a[:, 2], -a[:, 1]], 1)


def write_glb(path, nodes, name, pivots=False, tex=''):
    J = {'asset': {'version': '2.0', 'generator': 'grubcraft choir kit'}, 'scene': 0, 'scenes': [{'nodes': []}], 'nodes': [],
         'meshes': [], 'accessors': [], 'bufferViews': [], 'buffers': [],
         'materials': [{'name': name, 'pbrMetallicRoughness': {'baseColorTexture': {'index': 0}, 'metallicRoughnessTexture': {'index': 1}},
                        'normalTexture': {'index': 2}, 'occlusionTexture': {'index': 1}, 'emissiveTexture': {'index': 3}, 'emissiveFactor': [1, 1, 1]}],
         'images': [{'uri': tex + f + '.png'} for f in ('albedo', 'orm', 'normal', 'emissive')],
         'samplers': [{'magFilter': 9729, 'minFilter': 9987}], 'textures': [{'source': i, 'sampler': 0} for i in range(4)]}
    buf = bytearray()
    def push(a, comp, typ, target, mm=False):
        while len(buf) % 4: buf.append(0)
        J['bufferViews'].append({'buffer': 0, 'byteOffset': len(buf), 'byteLength': a.nbytes, 'target': target}); buf.extend(a.tobytes())
        acc = {'bufferView': len(J['bufferViews']) - 1, 'componentType': comp, 'count': len(a), 'type': typ}
        if mm: acc['min'], acc['max'] = a.min(0).tolist(), a.max(0).tolist()
        J['accessors'].append(acc); return len(J['accessors']) - 1
    for k in sorted(nodes):
        P, N, T, U, F = nodes[k]
        P, N, T3 = yup(P), yup(N), yup(T[:, :3])
        o = (P.min(0) + P.max(0)) / 2 if pivots else np.zeros(3)
        T4 = np.concatenate([T3, T[:, 3:]], 1)
        at = {'POSITION': push((P - o).astype('<f4'), 5126, 'VEC3', 34962, True), 'NORMAL': push(N.astype('<f4'), 5126, 'VEC3', 34962),
              'TANGENT': push(T4.astype('<f4'), 5126, 'VEC4', 34962), 'TEXCOORD_0': push(U.astype('<f4'), 5126, 'VEC2', 34962)}
        ix = push(F.reshape(-1).astype('<u4'), 5125, 'SCALAR', 34963)
        nm = f'{name}_{k:02d}' if pivots else name
        J['meshes'].append({'name': nm, 'primitives': [{'attributes': at, 'indices': ix, 'material': 0}]})
        J['nodes'].append({'name': nm, 'mesh': len(J['meshes']) - 1, 'translation': o.tolist()}); J['scenes'][0]['nodes'].append(len(J['nodes']) - 1)
    J['buffers'] = [{'byteLength': len(buf)}]
    js = json.dumps(J, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4); buf += b'\0' * (-len(buf) % 4)
    with open(path, 'wb') as f:
        f.write(struct.pack('<III', 0x46546C67, 2, 28 + len(js) + len(buf)) + struct.pack('<II', len(js), 0x4E4F534A) + js + struct.pack('<II', len(buf), 0x004E4942) + buf)
