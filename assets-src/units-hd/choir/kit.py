"""Choir revamp kit: cut-crystal and pewter parts that carry their own four detail levels and paint
their own maps. No sculpt and no bake: every flat face (or tube) is one chart with an exact map from
texel to 3D point, so thickness, the back facets seen through the glass, inner fractures and edge wear
are computed for each texel. Coordinates are the game's: Y up, metres, facing +Z, left is +X.
See README.md for the material and how a live renderer draws it."""
import json, struct, sys, os, math, itertools
import numpy as np
V = lambda *a: np.array(a, float)
unit = lambda v: np.asarray(v, float) / (np.linalg.norm(v) + 1e-12)
def frame(ax, ref=(0, 0, 1)):
    ax = unit(ax); r = np.asarray(ref, float)
    if abs(ax @ unit(r)) > .96: r = V(1, 0, 0) if abs(ax[0]) < .9 else V(0, 1, 0)
    x = unit(r - ax * (r @ ax)); return x, np.cross(ax, x), ax      # x = towards ref, y, axis

# ------------------------------------------------------------------ convex polyhedra by clipping
def clip_poly(planes, big=60.):
    """planes: list of (n, d, tag) keeping n.x<=d -> list of (tag, n, polygon points)"""
    c = np.mean([n * d for n, d, _ in planes], 0)
    B = [(s * np.eye(3)[i], None) for i in range(3) for s in (1, -1)]
    faces = []
    for n, _ in B:
        x, y, z = frame(n); faces.append([-1, n, [c + n * big + big * (a * x + b * y) for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1))]])
    for n, d, tag in planes:
        cap = []; out = []; cut = False
        for tg, fn, P in faces:
            s = [p @ n - d for p in P]
            if max(s) <= 1e-7: out.append([tg, fn, P]); continue
            cut = True
            if min(s) >= -1e-7: continue
            Q = []
            for i in range(len(P)):
                a, b, sa, sb = P[i], P[(i + 1) % len(P)], s[i], s[(i + 1) % len(P)]
                if sa <= 1e-7: Q.append(a)
                if (sa > 1e-7 and sb < -1e-7) or (sa < -1e-7 and sb > 1e-7):
                    q = a + (b - a) * (sa / (sa - sb)); Q.append(q); cap.append(q)
                elif abs(sa) <= 1e-7: cap.append(a)
            if len(Q) > 2: out.append([tg, fn, Q])
        faces = out
        if cut and len(cap) > 2:
            x, y, z = frame(n); m = np.mean(cap, 0)
            cap.sort(key=lambda p: math.atan2((p - m) @ y, (p - m) @ x)); R = []
            for p in cap:
                if not R or np.linalg.norm(p - R[-1]) > 1e-6: R.append(p)
            while len(R) > 1 and np.linalg.norm(R[0] - R[-1]) < 1e-6: R.pop()
            if len(R) > 2: faces.append([tag, n, R])
    return faces
def area(P): return .5 * np.linalg.norm(sum(np.cross(P[i] - P[0], P[i + 1] - P[0]) for i in range(1, len(P) - 1)))

class Part:
    pass
class Gem(Part):
    """a convex crystal. planes [(n,d)], mat, bone; bev = width of the worn edge"""
    def __init__(s, planes, mat, bone, seed=0, bev=.004, lod=3, axis=None, dens=1., nick=.35, glow=0., crack=None, opt=None):
        s.mat, s.bone, s.seed, s.lod, s.dens, s.glow, s.opt = mat, bone, seed, lod, dens, glow, opt or {}
        s.crack = crack; s.w = 1; s.M = None
        rng = np.random.default_rng(seed + 991)
        P = [(unit(n), d / np.linalg.norm(n), i) for i, (n, d) in enumerate(planes)]
        F = [f for f in clip_poly(P)]
        assert all(f[0] >= 0 for f in F), 'open crystal'
        tot = sum(area(f[2]) for f in F); F = [f for f in F if area(f[2]) > 1e-5 * tot]
        s.faces = F; s.size = math.sqrt(tot); ids = [f[0] for f in F]; s.P = [p for p in P if p[2] in ids]
        s.pts = np.unique(np.round(np.concatenate([f[2] for f in F]), 5), axis=0); s.c = s.pts.mean(0)
        if axis is None:
            u, sv, vt = np.linalg.svd(s.pts - s.c); axis = vt[0]
        t = (s.pts - s.c) @ axis; s.ax = (s.c + axis * t.min() * .75, s.c + axis * t.max() * .75); s.axis = unit(axis)
        s.r = np.median(np.linalg.norm((s.pts - s.c) - np.outer(t, axis), axis=1))
        s.charts = []
        for tg, n, Q in F: s.charts.append(Chart(s, tg, n, np.array(Q)))
        s.byid = {c.id: c for c in s.charts}
        # edges
        E = {}
        for tg, n, Q in F:
            for i in range(len(Q)):
                k = tuple(sorted((tuple(np.round(Q[i], 5)), tuple(np.round(Q[(i + 1) % len(Q)], 5))))); E.setdefault(k, []).append((tg, n))
        s.edges = [(np.array(k[0]), np.array(k[1]), v) for k, v in E.items() if len(v) == 2 and k[0] != k[1]]
        D = {p[2]: p[1] for p in s.P}; c1 = []; c0 = []
        for a, b, ((i, ni), (j, nj)) in s.edges:
            ang = math.acos(np.clip(ni @ nj, -1, 1))
            if ang < .12: continue
            L = np.linalg.norm(a - b); w = min(bev * rng.uniform(.55, 1.6), .16 * L + .001, s.r * .22)
            m = unit(ni + nj); sup = (a + b) / 2 @ m; dep = w * math.sin(ang / 2)
            c1.append((m, sup - dep, i if rng.random() < .5 else j))
            for t, k in ((.3, i), (.7, j)):
                q = unit(ni * math.sin((1 - t) * ang) + nj * math.sin(t * ang)); sp = ((a + b) / 2) @ q
                c0.append((q, sp - dep * rng.uniform(.72, .9), k))
        nk = []
        for p in s.pts:                                     # knocked corners
            if rng.random() < nick:
                f = [q for q in s.P if abs(p @ q[0] - q[1]) < 1e-4]
                if len(f) > 2:
                    m = unit(sum(q[0] for q in f) + rng.normal(0, .35, 3)); nk.append((m, p @ m - bev * rng.uniform(.8, 2.4) * min(1, 1.6 * (1 - min(m @ q[0] for q in f)) + .02), f[rng.integers(len(f))][2]))
        s.c0, s.c1, s.nk = c0, c1, nk; s._f = {}
    def block(s, nv=6):                                     # far detail: the hull of the few corners that hold the outline best
        from scipy.spatial import ConvexHull
        X = s.pts; ids = [int(np.argmin((X - s.c) @ s.axis)), int(np.argmax((X - s.c) @ s.axis))]; ln = np.linalg.norm(np.cross(X - X[ids[0]], s.axis), axis=1); ids.append(int(ln.argmax()))
        n = np.cross(X[ids[1]] - X[ids[0]], X[ids[2]] - X[ids[0]]); ids.append(int(np.abs((X - X[ids[0]]) @ n).argmax()))
        if len(set(ids)) < 4: return None
        while len(ids) < min(nv, len(X)):
            v = [(ConvexHull(X[ids + [i]]).volume, i) for i in range(len(X)) if i not in ids]
            if not v: break
            ids.append(max(v)[1])
        Y = X[ids] ; Y = s.c + (Y - s.c) * 1.05; h = ConvexHull(Y); F = []
        for q, e in zip(h.simplices, h.equations):
            n = e[:3]; Q = Y[q]; Q = Q if np.cross(Q[1] - Q[0], Q[2] - Q[0]) @ n > 0 else Q[::-1]
            F.append((max(s.charts, key=lambda c: c.n @ n + .15 * min(1, area(c.Q) / s.size ** 2 * 6)).id, n, list(Q)))
        return F
    def polys(s, k):                                        # detail steps: 0 block, 1 simple, 2 every face, 3 worn edges, 4 rounded worn edges
        if k == 0 and 0 not in s._f:
            b = s.block()
            if b: s._f[0] = b
        if k not in s._f: s._f[k] = clip_poly([s.planes3, s.planes3, lambda m: s.P, lambda m: s.P + s.c1 + s.nk, lambda m: s.P + s.c0 + s.nk][k]((6, 9, 0, 0, 0)[k]))
        if len(s._f[k]) < 4 or any(f[0] < 0 for f in s._f[k]): s._f[k] = s.polys(k + 1) if k < 2 else s.faces
        return s._f[k]
    steps = 5; gain = (6., 1.2, .9, .8, .30)
    def cost(s, k): return sum(len(f[2]) - 2 for f in s.polys(k))
    def planes3(s, maxf):
        keep = sorted(s.faces, key=lambda f: -area(f[2])); ids = [f[0] for f in keep]; P = {p[2]: p for p in s.P}
        while len(ids) > maxf:
            for k in reversed(ids):
                t = [P[i] for i in ids if i != k]; F = clip_poly(t)
                if len(F) >= 4 and all(f[0] >= 0 for f in F) and max(np.linalg.norm(np.concatenate([f[2] for f in F]) - s.c, axis=1)) < 1.16 * max(np.linalg.norm(s.pts - s.c, axis=1)):
                    ids.remove(k); break
            else: break
        return [P[i] for i in ids]
    def mesh(s, k):
        X, N, U, T, I = [], [], [], [], []
        for tg, n, Q in s.polys(k):
            ch = s.byid[tg]; Q = np.array(Q)
            if area(Q) < 1e-9: continue
            uv = ch.uv(Q); b = len(X)
            t = unit(ch.x - n * (ch.x @ n))
            for q, w in zip(Q, uv): X.append(q); N.append(n); U.append(w); T.append(t)
            I += [(b, b + i, b + i + 1) for i in range(1, len(Q) - 1)]
        return map(np.array, (X, N, U, T, I))
class Chart:
    def __init__(s, part, id, n, Q):
        s.part, s.id, s.n = part, id, n; x, y, _ = frame(n, part.axis)
        s.lo = None; best = None                            # x,y basis: keep long side along the growth axis
        q = Q - Q[0]
        for a in (0, .2, -.2, .4, -.4, .7, -.7):
            X = x * math.cos(a) + y * math.sin(a); Y = np.cross(n, X); u, v = q @ X, q @ Y
            A = np.ptp(u) * np.ptp(v) * (1 + .1 * abs(a))
            if best is None or A < best[0]: best = (A, X, Y, u.min(), v.min(), np.ptp(u), np.ptp(v))
        _, s.x, s.y, u0, v0, s.w, s.h = best; s.o = Q[0] + s.x * u0 + s.y * v0; s.Q = Q
    def uv(s, P): d = P - s.o; return s.place(np.stack([np.clip(d @ s.x, 0, s.w), np.clip(d @ s.y, 0, s.h)], -1))
    def place(s, m):                                        # metres -> glTF uv
        return np.stack([(s.px + m[..., 0] * s.k) / s.res, 1 - (s.py + m[..., 1] * s.k) / s.res], -1)
    def grid(s, u, v):                                      # metres -> P, N, frames
        P = s.o + u[..., None] * s.x + v[..., None] * s.y
        return P, np.broadcast_to(s.n, P.shape)
    def edge(s, u, v):
        q = np.stack([(s.Q - s.o) @ s.x, (s.Q - s.o) @ s.y], -1); c = q.mean(0); d = np.full(u.shape, 9.)
        for i in range(len(q)):
            a, b = q[i], q[(i + 1) % len(q)]; e = b - a; l = np.linalg.norm(e)
            if l < 1e-6: continue
            m = np.array([-e[1], e[0]]) / l
            if m @ (c - a) < 0: m = -m
            d = np.minimum(d, (u - a[0]) * m[0] + (v - a[1]) * m[1])
        return d
class Patch(Part):
    """a parametric tube, lathe or band: fn(u in 0..1, v in 0..1 arrays) -> points. segs = per lod (nu, nv) or None"""
    def __init__(s, fn, segs, mat, bone, seed=0, dens=1., closed_u=False, flip=False, opt=None, sharp=False):
        s.fn, s.mat, s.bone, s.seed, s.dens, s.opt = fn, mat, bone, seed, dens, opt or {}
        s.segs = [segs[i] if i < len(segs) else None for i in range(4)]; s.lv = [x for x in reversed(s.segs) if x]; s.lv = s.lv if s.lv[0][0] * s.lv[0][1] <= 24 else [(max(2, s.lv[0][0] // 2), 3)] + s.lv; s.steps = len(s.lv); s.lod = max(i for i in range(4) if s.segs[i]); s.w = 1; s.M = None; s.flip = flip
        s.id = 0; s.part = s; g = np.linspace(0, 1, 33); a, b = np.meshgrid(g, g); P = fn(a, b)
        s.L = np.linalg.norm(np.diff(P, axis=1), axis=2).sum(1).max(); s.H = np.linalg.norm(np.diff(P, axis=0), axis=2).sum(0).max()
        s.size = math.sqrt(s.L * s.H * 1.); s.gain = (5., .9, .45, .25, .2); s.charts = [s]
    def place(s, m): return np.stack([(s.px + m[..., 0] * s.k) / s.res, 1 - (s.py + m[..., 1] * s.k) / s.res], -1)
    def deriv(s, u, v):
        e = 1e-3; P = s.fn(u, v); du = s.fn(u + e, v) - s.fn(u - e, v); dv = s.fn(u, v + e) - s.fn(u, v - e)
        n = np.cross(du, dv); l = np.linalg.norm(n, axis=-1, keepdims=True); n = n / np.maximum(l, 1e-12)
        return P, n, du / np.maximum(np.linalg.norm(du, axis=-1, keepdims=True), 1e-9)
    def grid(s, u, v): P, n, t = s.deriv(u / s.L, v / s.H); return P, n
    def edge(s, u, v): return np.full(u.shape, .05)
    def cost(s, k): return 2 * s.lv[k][0] * s.lv[k][1]
    def mesh(s, k):
        nu, nv = s.lv[k]; u = np.linspace(0, 1, nu + 1); v = np.linspace(0, 1, nv + 1)
        if nv == 1 or nv <= 4 and s.H > 6 * s.L:            # a long thin piece at few rings: start and end where it has its full width
            y = np.linspace(0, 1, 65); a, b = np.meshgrid(np.linspace(0, 1, 13), y); w = np.ptp(s.fn(a, b), axis=1).max(1); g = y[w > .7 * np.median(w)]; v = g[0] + (g[-1] - g[0]) * v
        a, b = np.meshgrid(u, v)
        P = s.fn(a, b); _, n, t = s.deriv(np.clip(a, .006, .994), np.clip(b, .006, .994)); uv = s.place(np.stack([a * s.L, b * s.H], -1)); W = nu + 1; I = []
        for j in range(nv):
            for i in range(nu):
                p = j * W + i; I += [(p, p + 1, p + W + 1), (p, p + W + 1, p + W)]
        return P.reshape(-1, 3), n.reshape(-1, 3), uv.reshape(-1, 2), t.reshape(-1, 3), np.array(I)
class Copy(Part):
    """the same part again (same charts), moved by a rigid matrix or mirrored left to right"""
    def __init__(s, src, bone, M=None, mirror=False, lod=None):
        s.src, s.bone, s.mirror = src, bone, mirror; s.M = np.eye(4) if M is None else M; s.lod = src.lod if lod is None else lod; s.charts = []; s.mat = src.mat
        s.flip = getattr(src, 'flip', False); s.size, s.steps, s.gain, s.cost = src.size, src.steps, src.gain, src.cost
    def mesh(s, lod):
        X, N, U, T, I = s.src.mesh(lod); R = s.M[:3, :3]; X = X @ R.T + s.M[:3, 3]; N = N @ R.T; T = T @ R.T
        if s.mirror: f = V(-1, 1, 1); X, N, T = X * f, N * f, T * f; I = I[:, ::-1]
        return X, N, U, T, I

# ------------------------------------------------------------------ shapes
def crystal(base, axis, L, r, sides=6, tip=.3, base_tip=.12, flat=1., ref=(0, 0, 1), seed=0, jit=.10, taper=.0, **k):
    """a grown quartz point: prism faces of uneven width, a slightly off-centre termination, broken base"""
    base = np.asarray(base, float); rng = np.random.default_rng(seed); x, y, z = frame(axis, ref); P = []; S = np.array([1, flat])
    a0 = rng.uniform(0, 6.28) if ref is None else math.pi / sides * (seed % 2)
    apex = base + z * L + (x * rng.normal(0, .12) + y * rng.normal(0, .12) * flat) * r
    for i in range(sides):
        a = a0 + 2 * math.pi * i / sides + rng.normal(0, jit * .6); q = np.array([math.cos(a), math.sin(a)]); rr = r * rng.uniform(1 - jit, 1 + jit) * math.cos(math.pi / sides)
        m = q / S; l = np.linalg.norm(m); m = m / l; d = rr / l                                # ellipse support
        n = unit(x * m[0] + y * m[1] + z * (taper * r / L)); o = base + (x * m[0] + y * m[1]) * d; P.append((n, n @ o))
        h = tip * L * rng.uniform(.8, 1.2); n = unit((x * m[0] + y * m[1]) * h + z * d); P.append((n, n @ apex - rng.uniform(0, .02) * r))
        if base_tip > 0:
            h = base_tip * L * rng.uniform(.7, 1.3); n = unit((x * m[0] + y * m[1]) * h - z * d); P.append((n, n @ (base + x * rng.normal(0, .1) * r)))
    P.append((-z, -z @ base)); return P, dict(axis=z, seed=seed, **k)
def hull(pts, seed=0, **k):
    from scipy.spatial import ConvexHull
    h = ConvexHull(np.array(pts, float)); P = []
    for e in h.equations:
        if not any(e[:3] @ n > .9995 and abs(-e[3] - d) < 1e-4 for n, d in P): P.append((e[:3], -e[3]))
    return P, dict(seed=seed, **k)
def plate(c, up, out, L, W, T, seed=0, top=.7, bot=.35, ridge=.55, cut=.0, lean=0., **k):
    """an armour plate of glass: a kite-like shield with a raised ridge; c is its middle, `out` its face"""
    rng = np.random.default_rng(seed); o, s, u = frame(up, out); c = np.asarray(c, float); J = lambda q: 1 + rng.normal(0, .06)
    B = [(-.5, 0), (-.42, -bot * .5), (-.42, bot * .5), (.18 * J(0), -.5 * J(0)), (.18 * J(0), .5 * J(0)), (.5, -top * .5), (.5, top * .5)]
    pts = [c + u * a * L + s * b * W * J(0) for a, b in B] + [c + u * a * L + s * b * W * .72 + o * T * .55 for a, b in B]
    pts += [c + u * (-.36 * L) + o * T * .8, c + u * (.12 * L) + o * T + s * W * rng.normal(0, .05), c + u * (.44 * L) + o * T * .85]
    return hull(pts, seed, axis=u, **k)
def slab(rings, seed=0, jit=.04, **k):
    """hull of facet rings: (centre, half width x, half depth z, sides, phase)"""
    rng = np.random.default_rng(seed); p = []
    for c, a, b, n, ph in rings:
        for i in range(n):
            t = 2 * math.pi * (i + ph) / n; p.append(np.asarray(c) + V(math.cos(t) * a * rng.uniform(1 - jit, 1 + jit), 0, math.sin(t) * b * rng.uniform(1 - jit, 1 + jit)))
    return hull(p, seed, **k)
def _sq(t, p):                                              # superellipse section
    c, s = np.cos(t), np.sin(t); return np.sign(c) * np.abs(c) ** p, np.sign(s) * np.abs(s) ** p
def tube(path, rx, ry=None, ref=(0, 0, 1), p=.6, closed=False, taper=None, cap=True):
    """fn for a swept bar with a rounded-square section along points; taper(t)->scale"""
    ry = ry or rx; Q = np.array(path, float)
    if closed: Q = np.vstack([Q, Q[:1]])
    d = np.r_[0, np.cumsum(np.linalg.norm(np.diff(Q, axis=0), axis=1))]; d /= d[-1]
    def at(u):
        u = u % 1. if closed else np.clip(u, 0, 1); return np.stack([np.interp(u, d, Q[:, i]) for i in range(3)], -1)
    refv = np.asarray(ref, float)
    def fn(u, v):
        h = .012; c = at(u); t = at(u + h) - at(u - h); t /= np.linalg.norm(t, axis=-1, keepdims=True) + 1e-12
        r = np.broadcast_to(refv, t.shape); x = r - t * (r * t).sum(-1, keepdims=True); x /= np.linalg.norm(x, axis=-1, keepdims=True) + 1e-12; y = np.cross(t, x)
        a, b = _sq(2 * np.pi * v, p); sc = np.ones_like(u) if taper is None else taper(u)
        if cap and not closed:
            L = np.linalg.norm(np.diff(Q, axis=0), axis=1).sum(); e = np.clip(np.minimum(u, 1 - u) * L / (max(rx, ry) * .8), 0, 1); sc = sc * np.sqrt(np.clip(1 - (1 - e) ** 2, 0, 1))
        return c + x * (a * rx * sc)[..., None] - y * (b * ry * sc)[..., None]
    return fn
def ring_path(c, axis, rx, ry=None, ref=(0, 0, 1), n=48, sides=0):
    x, y, z = frame(axis, ref); ry = ry or rx; c = np.asarray(c, float); a = np.arange(n) * 2 * np.pi / n
    f = np.ones(n) if not sides else np.cos(np.pi / sides) / np.cos((a + np.pi / sides) % (2 * np.pi / sides) - np.pi / sides) * 1.04
    return c + np.outer(np.cos(a) * rx * f, x) + np.outer(np.sin(a) * ry * f, y)
def lathe(c, axis, prof, ref=(0, 0, 1), sq=1.):
    """prof [(radius, height)] turned about axis; u goes round, v along the profile"""
    x, y, z = frame(axis, ref); c = np.asarray(c, float); q = np.array(prof, float); d = np.r_[0, np.cumsum(np.linalg.norm(np.diff(q, axis=0), axis=1))]; d /= d[-1]
    def fn(u, v):
        r, h = np.interp(v, d, q[:, 0]), np.interp(v, d, q[:, 1]); a = 2 * np.pi * u
        return c + x * (np.cos(a) * r)[..., None] + y * (np.sin(a) * r * sq)[..., None] + z * h[..., None]
    return fn

# ------------------------------------------------------------------ noise
_rng = np.random.default_rng(5); _perm = _rng.permutation(256); _perm = np.r_[_perm, _perm, _perm].astype(np.int32); _val = _rng.uniform(-1, 1, 256).astype(np.float32)
def noise(P, f, seed=0):
    Q = np.asarray(P, np.float32) * f + 37.7 + seed * 13.13; i = np.floor(Q).astype(np.int32); t = Q - i; t = t * t * t * (t * (t * 6 - 15) + 10); i &= 255; o = 0
    for a in (0, 1):
        for b in (0, 1):
            h = _perm[_perm[i[..., 0] + a] + i[..., 1] + b]
            for c in (0, 1):
                w = (t[..., 0] if a else 1 - t[..., 0]) * (t[..., 1] if b else 1 - t[..., 1]) * (t[..., 2] if c else 1 - t[..., 2])
                o = o + w * _val[_perm[h + i[..., 2] + c] & 255]
    return o
def rot_about(c, axis, a):
    k = unit(axis); K = np.array([[0, -k[2], k[1]], [k[2], 0, -k[0]], [-k[1], k[0], 0]]); R = np.eye(3) + math.sin(a) * K + (1 - math.cos(a)) * K @ K
    M = np.eye(4); M[:3, :3] = R; M[:3, 3] = np.asarray(c, float) - R @ np.asarray(c, float); return M
def fbm(P, f, n=4, seed=0):
    o = 0; a = .55
    for k in range(n): o = o + a * noise(P, f * 2 ** k, seed + k); a *= .5
    return o
ss = lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - a) / (b - a), 0, 1))
def srgb(h): h = h.lstrip('#'); c = np.array([int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)]); return np.where(c <= .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)
def tosrgb(c): c = np.clip(c, 0, 1); return np.where(c <= .0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - .055)
lerp = lambda a, b, t: a + (b - a) * t[..., None]

# ------------------------------------------------------------------ materials
GLASS = {  # pale lit colour, deep colour where the glass is thick, light colour, clearness
    'frost':  ('#D9ECF2', '#2E6F88', '#45DDF0', .66), 'shadow': ('#A9CBD6', '#0F3547', '#35CFE4', .60),
    'violet': ('#C6A8F5', '#32108A', '#B07CFF', .60), 'deep':   ('#6FA0B2', '#061C28', '#2FC4DA', .55),
    'clear':  ('#EDF7FA', '#8FC0D0', '#6FE8F6', .84)}
def paint(ch, u, v, px):
    """maps for one chart: dict of albedo(3) rough metal height emis(3) team trans thick inner. px = metres a texel"""
    p = ch.part; P, N = ch.grid(u, v); e = ch.edge(u, v); sd = p.seed; O = np.zeros(u.shape, np.float32); I1 = np.ones(u.shape, np.float32); m = p.mat
    if m in GLASS: return glass(ch, p, P, N, e, u, v, px)
    if m in ('cyan', 'glowviolet'):                         # a lit heart: bright gem with darker facets
        c = srgb('#4FE6F5' if m == 'cyan' else '#A66BFF'); f = fbm(P, 60, 3, sd); b = .65 + .35 * ss(-.4, .5, f) + .5 * ss(.004, 0, e)
        return dict(albedo=lerp(np.broadcast_to(c * .5, P.shape), np.ones(3), ss(.003, 0, e) * .6), rough=I1 * .12, metal=O, height=f * .0002, emis=c * (b * p.opt.get('e', .85))[..., None], team=O, trans=O + .2, thick=I1 * .5, inner=b * .5)
    if m == 'team':                                         # fired enamel over pewter, chipped at the rims
        f = fbm(P, 45, 4, sd); chip = ss(.30, .36, f * .9 + ss(.0035, 0, e) * .30) * (1 if p.opt.get('chip', 1) else 0)
        crz = ss(.03, .0, np.abs(noise(P, 130, sd + 3))) * .12; al = lerp(np.broadcast_to(V(.72, .73, .75), P.shape), V(.2, .21, .23), chip) * (1 - crz)[..., None]
        return dict(albedo=al, rough=.14 + .06 * f + chip * .4, metal=chip, height=-chip * .0006, emis=np.zeros(P.shape), team=1 - chip, trans=O, thick=O, inner=O)
    # pewter and iron: cast metal with a dark patina in the lows, burnished highs, file scratches
    base, dark, r0 = {'pewter': (V(.50, .52, .55), V(.10, .115, .135), .30), 'iron': (V(.20, .215, .245), V(.035, .04, .05), .34), 'silver': (V(.78, .80, .84), V(.25, .28, .33), .20)}[m]
    f = fbm(P, 22, 5, sd); g = fbm(P, 160, 3, sd + 9); ham = noise(P, 75, sd + 4)
    sc = ss(.93, 1., 1 - np.abs(noise(np.stack([u * 14, v * 700, u * 0 + sd], -1), 1., sd))) * ss(.1, .5, noise(P, 18, sd + 20))
    h = ham * .00035 + g * .00012 - sc * .00012; pat = ss(-.05, .55, f + .25 * g)
    if p.opt.get('engrave') and hasattr(p, 'H'):                                # a line of engraved wave marks (sound, drawn as the Choir writes it)
        L = p.opt['engrave']; vv = (v / p.H * 2) % 1; w = .5 + .25 * np.sin(u / L * 2 * np.pi) * np.sin(u / L * .37 * 2 * np.pi); ln = ss(.05, .02, np.abs(vv - w)); ln = np.maximum(ln, ss(.03, .01, np.abs(vv - .12)) + ss(.03, .01, np.abs(vv - .88)))
        h = h - ln * .0009; pat = np.maximum(pat, ln)
    al = lerp(np.broadcast_to(base, P.shape), dark, np.clip(pat * .75, 0, 1)); al = lerp(al, base * 1.25, np.clip(sc * .5 + ss(.004, .001, e) * .7, 0, 1))
    return dict(albedo=al, rough=np.clip(r0 + .25 * pat + .1 * g - sc * .05, .1, .9), metal=I1, height=h, emis=np.zeros(P.shape), team=O, trans=O, thick=O, inner=O)

def fractures(p):
    rng = np.random.default_rng(p.seed * 7 + 3); n = p.crack if p.crack is not None else (1 if p.size < .12 else 2 if p.size < .35 else 4); out = []
    for _ in range(n):
        t = rng.uniform(.1, .9); c = p.ax[0] * (1 - t) + p.ax[1] * t + rng.normal(0, p.r * .3, 3)
        m = unit(p.axis * rng.uniform(.5, 1.2) * rng.choice([-1, 1]) + rng.normal(0, .55, 3)); out.append((c, m, p.r * rng.uniform(.9, 2.2)))
    return out
def glass(ch, p, P, N, e, u, v, px):
    pale, deep, lit, clear = GLASS[p.mat]; pale, deep, lit = srgb(pale), srgb(deep), srgb(lit); sd = p.seed
    n = ch.n; D = -n; t = np.full(u.shape, 9.); bid = np.zeros(u.shape, int); Ns = np.array([q[0] for q in p.P]); ds = np.array([q[1] for q in p.P])
    f1 = fbm(P, 9 / max(p.r, .02) * .12, 4, sd)
    # look straight in: how deep is the glass, which back facet do we see, and where does its reflection go
    D2 = D + .10 * np.stack([noise(P, 30, sd + k) for k in range(3)], -1) * .35
    for i in range(len(Ns)):
        c = D2 @ Ns[i]; q = np.where(c > .02, (ds[i] - P @ Ns[i]) / np.maximum(c, .02), 9.); q = np.where(q < 1e-4, 9., q); k = q < t; t = np.where(k, q, t); bid = np.where(k, i, bid)
    t = np.where(t > 8, .001, t); H = P + D2 * t[..., None]; Nb = Ns[bid]; R = D2 - 2 * (D2 * Nb).sum(-1, keepdims=True) * Nb; t2 = np.full(u.shape, 9.); b2 = np.zeros(u.shape, int)
    for i in range(len(Ns)):
        c = R @ Ns[i]; q = np.where(c > .02, (ds[i] - H @ Ns[i]) / np.maximum(c, .02), 9.); q = np.where(q < 1e-4, 9., q); k = q < t2; t2 = np.where(k, q, t2); b2 = np.where(k, i, b2)
    hs = np.random.default_rng(sd + 77).uniform(0, 1, (len(Ns), 2)); up = Ns @ V(.25, .75, .6)
    K = np.clip(.34 * hs[bid, 0] + .30 * hs[b2, 1] + .20 * (up[bid] * .5 + .5) + .22 * (up[b2] * .5 + .5) + .12 * f1, 0, 1)
    th = np.clip(t / (2.2 * p.r + 1e-4), 0, 1)
    # fractures: a veil hanging inside, and a hairline where it comes out
    veil = np.zeros(u.shape); line = np.zeros(u.shape); halo = np.zeros(u.shape); w0 = max(px * .9, .0007)
    for c, m, Rr in fractures(p):
        wob = noise(P, 14, sd + 5) * .012 + noise(P, 60, sd + 6) * .003; dn = D @ m; sP = (P - c) @ m + wob; rad = np.linalg.norm(P - c, axis=-1) / Rr
        fade = ss(1.15, .5, rad + .35 * noise(P, 25, sd + 8)); line = np.maximum(line, ss(w0 * 1.8, w0 * .4, np.abs(sP)) * fade); halo = np.maximum(halo, np.exp(-np.abs(sP) / (.10 * p.r + .004)) * fade)
        if abs(dn) > .08:
            tt = -sP / dn; X = P + D * tt[..., None]; rr = np.linalg.norm(X - c, axis=-1) / Rr + .45 * fbm(X, 22, 3, sd + 11)
            rip = .75 + .25 * np.sin(np.linalg.norm(X - c, axis=-1) * 260 + 14 * noise(X, 22, sd)) * ss(-.2, .4, noise(X, 16, sd + 60))
            veil = np.maximum(veil, ss(1., .72, rr) * (tt > 0) * (tt < t) * np.exp(-tt / (1.1 * p.r + .01)) * rip * ss(-.5, .3, noise(X, 40, sd + 12)))
    # the light held in the heart of the crystal
    A, B = p.ax; ab = B - A; dc = np.full(u.shape, 9.)
    for s in (.15, .35, .55, .75):
        X = P + D * (t * s)[..., None]; w = np.clip((X - A) @ ab / (ab @ ab + 1e-9), 0, 1); dc = np.minimum(dc, np.linalg.norm(X - A - w[..., None] * ab, axis=-1))
    core = np.exp(-(dc / (.42 * p.r + .002)) ** 2) * (.7 + .5 * fbm(P, 20, 3, sd + 30))
    # surface: polished faces, frosted and chipped edges, growth lines across the growth axis, scratches
    ew = (.0025 + .010 * min(p.r / .08, 1.5)) * (.25 + 1.5 * ss(-.35, .55, noise(P, 26, sd + 44))); chipn = fbm(P, 70, 4, sd + 40)
    chip = ss(.0, .12, chipn * .8 + ss(ew * .55, 0, e) * .75 - .42); fr = np.clip(ss(ew * 1.6, 0, e + chipn * .004) * .42 + ss(.22, .62, fbm(P, 11, 4, sd + 41)) * .45 + chip * .6, 0, 1)
    al = P @ p.axis; side = abs(n @ p.axis) < .45; gl = (noise(np.stack([al * 260, al * 0, al * 0 + sd], -1), 1.) + .6 * noise(np.stack([al * 700, al * 0, al * 0 + sd], -1), 1.)) * ss(-.35, .35, noise(P, 13, sd + 50)) if side else O0(u)
    scr = ss(.95, 1., 1 - np.abs(noise(np.stack([u * 20 + v * 300, v * 60 - u * 400, u * 0 + sd], -1), 1.))) * ss(.15, .5, noise(P, 15, sd + 51))
    dust = ss(.0, .5, fbm(P, 7, 3, 99)) * np.clip(1.2 - P[..., 1] * 1.6, 0, 1) * p.opt.get('dust', .35)
    dirt = srgb('#7A7365')
    c = lerp(np.broadcast_to(deep, P.shape), pale, np.clip(1.8 * (K - .5) + .36 - .28 * th + .12 * f1, 0, 1)); c = lerp(c, pale * .55 + .38, np.clip(veil * .62, 0, 1)); c = lerp(c, pale * .7 + .3, np.maximum(fr * .55, line * .6)); c = lerp(c, dirt * .8, dust * .6)
    g = p.glow; em = lit * (.09 * min(g, 1.2) * core * (.3 + K) + (g >= .95) * g * line * (.25 + .85 * ss(-.35, .35, noise(P, 9, sd + 70))) * 1.1 + (g >= .95) * .10 * halo ** 2)[..., None]
    tr = np.clip(clear * (1 - .62 * fr) * (1 - .55 * veil) * (1 - .8 * dust) - .10 * core * (g > 0) - .12 * th, .0, 1)
    h = gl * .00022 - chip * .0011 * (.5 + chipn) - scr * .0002 - line * .0005 + fr * noise(P, 420, sd) * .00007
    return dict(albedo=c, rough=np.clip(.055 + .40 * fr + .05 * scr + .25 * dust + .03 * f1, .04, .8), metal=O0(u), height=h, emis=em, team=O0(u), trans=tr, thick=th, inner=np.clip(.55 * K + .6 * veil + .3 * core, 0, 1))
def O0(u): return np.zeros(u.shape, np.float32)

# ------------------------------------------------------------------ model
def read_glb(p):
    b = open(p, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; return json.loads(b[20:20 + n]), b[28 + n:]
_T = {5121: np.uint8, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}; _C = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}
def accessor(j, bb, i):
    a = j['accessors'][i]; v = j['bufferViews'][a['bufferView']]; o = v.get('byteOffset', 0) + a.get('byteOffset', 0); c = _C[a['type']]
    return np.frombuffer(bb, _T[a['componentType']], a['count'] * c, o).reshape(-1, c)
class Parts(list):
    """the pieces; each remembers the group (tag) that was current when it was made. A tag that starts with 'x' is only in extra looks"""
    tag = ''
    def append(s, p): p.tag = s.tag; super().append(p)
class Model:
    active = None
    def __init__(s, name, old, res=2048):
        s.name, s.res, s.parts = name, res, Parts(); s.j, s.bb = read_glb(old); sk = s.j['skins'][0]; s.bones = [s.j['nodes'][i]['name'] for i in sk['joints']]
        s.rest = {n: np.linalg.inv(m.reshape(4, 4).T) for n, m in zip(s.bones, accessor(s.j, s.bb, sk['inverseBindMatrices']))}
    def at(s, b): return s.rest[b][:3, 3].copy()
    def gem(s, pk, mat, bone, **k): P, d = pk; d.update(k); g = Gem(P, mat, bone, **d); s.parts.append(g); return g
    def patch(s, fn, segs, mat, bone, **k): g = Patch(fn, segs, mat, bone, **k); s.parts.append(g); return g
    def ring(s, c, axis, rx, bone, w=.02, t=.008, ry=None, mat='pewter', lod=2, sides=0, ref=(0, 0, 1), p=.55, n=24, **k):
        """a band round an axis: w wide along the axis, t thick"""
        g = [(n, 8), (12, 6), (8, 4), (5, 3)][:lod + 1]
        return s.patch(tube(ring_path(c, axis, rx, ry, ref, sides=sides), w / 2, t / 2, ref=axis, closed=True, p=p), g, mat, bone, **k)
    def bar(s, path, r, bone, ry=None, mat='pewter', segs=((16, 8), (8, 6), (4, 4), (1, 3)), **k):
        kk = {x: k.pop(x) for x in ('ref', 'p', 'taper', 'cap', 'closed') if x in k}
        return s.patch(tube(path, r, ry, **kk), segs, mat, bone, **k)
    def copy(s, g, bone, **k): c = Copy(g, bone, **k); s.parts.append(c); return c
    def mirror(s, since, swap=lambda b: b.replace('.L', '.R')):
        for g in list(s.parts[since:]):
            s.copy(g, swap(g.bone), mirror=True) if not isinstance(g, Copy) else s.parts.append(_mir(g, swap(g.bone)))
            s.parts[-1].tag = swap(g.tag)
    def on(s, p): return not p.tag.startswith('x') if s.active is None else s.active(p)
    # atlas
    def pack(s):
        C = [c for p in s.parts for c in p.charts]
        for c in C:
            c.cw, c.chh = (c.L, c.H) if isinstance(c, Patch) else (c.w, c.h)
        pad = 3; R = s.res
        def tryk(k):
            C.sort(key=lambda c: -c.chh * c.part.dens); x = y = pad; row = 0
            sky = [(0, R, 0)]                                 # skyline: x0,x1,y
            for c in C:
                kk = k * c.part.dens; w = int(c.cw * kk) + 2 * pad + 1; h = int(c.chh * kk) + 2 * pad + 1
                if w > R: return False
                best = None
                for i in range(len(sky)):
                    x0 = sky[i][0]
                    if x0 + w > R: break
                    yy = 0; q = i
                    while q < len(sky) and sky[q][0] < x0 + w: yy = max(yy, sky[q][2]); q += 1
                    if best is None or yy < best[0]: best = (yy, x0)
                if best is None or best[0] + h > R: return False
                yy, x0 = best; new = []
                for a, b, z in sky:
                    if b <= x0 or a >= x0 + w: new.append((a, b, z)); continue
                    if a < x0: new.append((a, x0, z))
                    if b > x0 + w: new.append((x0 + w, b, z))
                new.append((x0, x0 + w, yy + h)); new.sort(); sky = new
                c.X0, c.Y0, c.PW, c.PH = x0, yy, w, h; c.px, c.py, c.k, c.res = x0 + pad + .5, yy + pad + .5, kk, R
            return True
        lo, hi = 50, 6000
        for _ in range(11):
            m = math.sqrt(lo * hi)
            if tryk(m): lo = m
            else: hi = m
        assert tryk(lo); print(f'{len(C)} charts, {lo:.0f} texels a metre'); s.k = lo; s.C = C
    def paint(s, ao=None):
        R = s.res; M = {k: np.zeros((R, R, n), np.float32) for k, n in (('albedo', 3), ('emis', 3), ('rough', 1), ('metal', 1), ('nrm', 3), ('team', 1), ('trans', 1), ('thick', 1), ('inner', 1))}; M['nrm'][...] = (0, 0, 1); M['rough'][...] = .5
        for c in s.C:
            y, x = np.mgrid[c.Y0:c.Y0 + c.PH, c.X0:c.X0 + c.PW]; u = (x + .5 - c.px) / c.k; v = (y + .5 - c.py) / c.k
            if isinstance(c, Patch): u = np.clip(u, 0, c.L); 
            d = paint(c, u, v, 1 / c.k); sl = (slice(c.Y0, c.Y0 + c.PH), slice(c.X0, c.X0 + c.PW))
            for k in ('albedo', 'emis'): M[k][sl] = d[k]
            for k in ('rough', 'metal', 'team', 'trans', 'thick', 'inner'): M[k][sl] = np.asarray(d[k])[..., None]
            h = np.asarray(d['height']) * c.k; gy, gx = np.gradient(h) if min(h.shape) > 1 else (h * 0, h * 0); g = np.stack([-gx, -gy, np.ones_like(gx)], -1); s2 = np.linalg.norm(g[..., :2], axis=-1, keepdims=True); g[..., :2] *= np.minimum(1, .9 / np.maximum(s2, 1e-6)); M['nrm'][sl] = g / np.linalg.norm(g, axis=-1, keepdims=True)
        s.M = M
    budget = (20000, 8000, 2000, 400)
    def choose(s, lod):
        """spend the triangle budget where it shows most: each part climbs its own detail steps"""
        import heapq
        left = s.budget[lod]; pick = {}; q = []
        for i, p in enumerate(s.parts):
            if s.on(p) and p.lod >= lod >= getattr(p, 'minlod', 0): heapq.heappush(q, (-p.gain[0] * p.size ** 2 / p.cost(0) * (6 if p.mat == 'team' else 3 if lod > 1 and 'Wrist' in p.bone else 1), i, 0))
        while q:
            g, i, k = heapq.heappop(q); p = s.parts[i]; c = p.cost(k) - (p.cost(k - 1) if k else 0)
            if c > left: continue
            left -= c; pick[i] = k
            if k + 1 < p.steps and k + 1 < (5, 4, 3, 2)[lod]: heapq.heappush(q, (-p.gain[k + 1] * (.15 if lod == 3 else 1) * p.size ** 2 / max(1, p.cost(k + 1) - p.cost(k)), i, k + 1))
        return pick
    def bake_ao(s, n=16):
        """contact shade between the pieces in the rest pose (Cycles, on the plain faces)"""
        import bpy
        bpy.ops.wm.read_factory_settings(use_empty=True); X, N, U, T, I, J = s.build(0, {i: min(p.steps - 1, 2) for i, p in enumerate(s.parts) if not isinstance(p, Copy) and not getattr(p, 'minlod', 0) and not p.tag.startswith('x')}); me = bpy.data.meshes.new('a'); me.from_pydata(X.tolist(), [], I.tolist()); uv = me.uv_layers.new()
        q = U[I.reshape(-1)].copy(); q[:, 1] = 1 - q[:, 1]; uv.data.foreach_set('uv', q.reshape(-1)); o = bpy.data.objects.new('a', me); S = bpy.context.scene; S.collection.objects.link(o); bpy.context.view_layer.objects.active = o; o.select_set(True)
        R = s.res // 2; im = bpy.data.images.new('ao', R, R, float_buffer=True); im.colorspace_settings.name = 'Non-Color'; m = bpy.data.materials.new('m'); m.use_nodes = True; t = m.node_tree.nodes.new('ShaderNodeTexImage'); t.image = im; m.node_tree.nodes.active = t; me.materials.append(m)
        w = bpy.data.worlds.new('w'); S.world = w; w.light_settings.distance = .16; S.render.engine = 'CYCLES'; S.cycles.samples = n; S.render.bake.margin = 6; S.cycles.use_denoising = False; bpy.ops.object.bake(type='AO')
        a = np.array(im.pixels[:], np.float32).reshape(R, R, 4)[..., 0]
        from scipy.ndimage import gaussian_filter, zoom; a = np.where(a <= 0, .5, a); a = zoom(gaussian_filter(a, .8), 2, order=1); s.ao = np.clip(a, 0, 1)[..., None]
    def build(s, lod, pick=None):
        pick = s.choose(lod) if pick is None else pick
        X, N, U, T, I, J = [], [], [], [], [], []; b = 0
        for q, p in enumerate(s.parts):
            if q not in pick: continue
            x, n, u, t, i = p.mesh(pick[q]); w = -1. if isinstance(p, Copy) and p.mirror else 1.
            if not len(i): continue
            if s.shift is not None: x = x + s.shift(p)
            a = x[i[:, 0]]; g = np.cross(x[i[:, 1]] - a, x[i[:, 2]] - a); i = i[np.linalg.norm(g, axis=1) > 1e-10]
            X.append(x); N.append(n); U.append(u); T.append(np.c_[t, np.full(len(t), w)]); I.append(i + b); J.append(np.full(len(x), s.bones.index(p.bone))); b += len(x)
        return [np.concatenate(q) for q in (X, N, U, T, I, J)]
    def export(s, out):
        from PIL import Image
        os.makedirs(out, exist_ok=True); M = s.M; R = s.res; fl = lambda a: np.flipud(a)
        im = lambda a, f: Image.fromarray((np.clip(fl(a), 0, 1) * 255 + .5).astype(np.uint8)).save(f'{out}/{f}.png')
        ao = getattr(s, 'ao', np.ones((R, R, 1), np.float32)); im(tosrgb(M['albedo'] * (.35 + .65 * ao)), 'albedo'); im(tosrgb(M['emis']), 'emissive'); im(M['nrm'] * .5 + .5, 'normal')
        im(np.concatenate([ao, M['rough'], M['metal']], -1), 'orm'); im(M['team'][..., 0], 'team'); im(np.concatenate([M['trans'], M['thick'], M['inner']], -1), 'glass')
        tris = []
        for l in range(4): tris.append(s.write(f'{out}/{s.name}_lod{l}.glb', l))
        print(s.name, 'triangles', tris); return tris
    def look(s, out, name, on, budget, centre=False, move=None):
        """an extra look with the same maps and no bones: on(part) picks its pieces, move(part) shifts one, centre puts the middle at the origin"""
        s.active, keep, s.budget = on, s.budget, budget; s.shift = move
        t = [s.write(f'{out}/{s.name}_{name}_lod{l}.glb', l, static=True, centre=centre) for l in range(4)]; s.active, s.budget, s.shift = None, keep, None; print(s.name, name, 'triangles', t); return t
    shift = None; slim = None; wide = 0.
    def write(s, path, lod, tex=True, static=False, centre=False):
        j = json.loads(json.dumps(s.j)); bb = bytearray(); bv, ac = [], []
        def add(arr, typ, ct, mm=False, tgt=None):
            arr = np.ascontiguousarray(arr)
            while len(bb) % 4: bb.append(0)
            v = {'buffer': 0, 'byteOffset': len(bb), 'byteLength': arr.nbytes}
            if tgt: v['target'] = tgt
            bv.append(v); bb.extend(arr.tobytes()); a = {'bufferView': len(bv) - 1, 'componentType': ct, 'count': len(arr), 'type': typ}
            if mm: a['min'] = np.atleast_1d(arr.min(0)).tolist(); a['max'] = np.atleast_1d(arr.max(0)).tolist()
            ac.append(a); return len(ac) - 1
        X, N, U, T, I, J = s.build(lod); f = np.float32
        if s.slim:                                              # (from, reach): draw everything wider than `from` in so that nothing passes `reach`
            a, r = s.slim; x = np.abs(X[:, 0]); s.wide = max(x.max(), r) if lod == 0 and not static else s.wide; k = (r - a) / (max(s.wide, x.max()) - a); X = X.copy(); X[:, 0] = np.where(x > a, np.sign(X[:, 0]) * (a + (x - a) * k), X[:, 0])
        if centre: s.mid = (X.min(0) + X.max(0)) / 2 if lod == 0 else s.mid; X = X - s.mid
        q = np.zeros((len(X), 4)); w = q.copy(); q[:, 0] = J; w[:, 0] = 1
        A = {'POSITION': add(X.astype(f), 'VEC3', 5126, True, 34962), 'NORMAL': add(N.astype(f), 'VEC3', 5126, False, 34962), 'TANGENT': add(T.astype(f), 'VEC4', 5126, False, 34962), 'TEXCOORD_0': add(U.astype(f), 'VEC2', 5126, False, 34962),
             'JOINTS_0': add(q.astype(np.uint8), 'VEC4', 5121, False, 34962), 'WEIGHTS_0': add(w.astype(f), 'VEC4', 5126, False, 34962)}
        pr = {'attributes': A, 'indices': add(I.astype(np.uint32).reshape(-1), 'SCALAR', 5125, False, 34963), 'material': 0}
        if static: A.pop('JOINTS_0'); A.pop('WEIGHTS_0'); j['nodes'] = [{'name': 'Building', 'mesh': 0}]; j['scenes'] = [{'nodes': [0]}]; j['scene'] = 0; j.pop('skins'); j.pop('animations', 0)
        def cp(i): a = s.j['accessors'][i]; return add(accessor(s.j, s.bb, i), a['type'], a['componentType'], a['type'] == 'SCALAR')
        if not static: j['skins'][0]['inverseBindMatrices'] = cp(s.j['skins'][0]['inverseBindMatrices'])
        an = j.pop('animations', [])
        if lod == 0 and not static:
            memo = {}
            for a in an:
                for sm in a['samplers']:
                    for k in ('input', 'output'): sm[k] = memo.setdefault(sm[k], None) or memo.update({sm[k]: cp(sm[k])}) or memo[sm[k]]
            j['animations'] = an
        j['meshes'] = [{'name': s.name, 'primitives': [pr]}]
        im = ['albedo.png', 'normal.png', 'orm.png', 'emissive.png']; j['images'] = [{'uri': i} for i in im]; j['samplers'] = [{'magFilter': 9729, 'minFilter': 9987}]; j['textures'] = [{'source': i, 'sampler': 0} for i in range(4)]
        j['materials'] = [{'name': 'choir', 'pbrMetallicRoughness': {'baseColorTexture': {'index': 0}, 'metallicRoughnessTexture': {'index': 2}}, 'normalTexture': {'index': 1}, 'occlusionTexture': {'index': 2}, 'emissiveTexture': {'index': 3}, 'emissiveFactor': [1, 1, 1]}]
        j['accessors'], j['bufferViews'], j['buffers'] = ac, bv, [{'byteLength': len(bb)}]; j.pop('extensionsUsed', 0); j.pop('extensionsRequired', 0)
        t = json.dumps(j, separators=(',', ':')).encode(); t += b' ' * (-len(t) % 4); bb += b'\0' * (-len(bb) % 4)
        open(path, 'wb').write(struct.pack('<III', 0x46546C67, 2, 28 + len(t) + len(bb)) + struct.pack('<II', len(t), 0x4E4F534A) + t + struct.pack('<II', len(bb), 0x4E4942) + bb); return len(I)
def _mir(c, bone):
    F = np.diag([-1., 1, 1, 1]); g = Copy(c.src, bone, M=F @ c.M @ F if not c.mirror else F @ c.M, mirror=not c.mirror); g.lod = c.lod
    # mirror() is applied after M: x' = F(M x); want F(c(x))
    g.M = c.M if not c.mirror else np.eye(4); return g
