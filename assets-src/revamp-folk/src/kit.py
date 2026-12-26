"""Realistic wild-world kit: parts -> four detail levels on one atlas -> albedo/normal/orm/team maps -> glb.

Metres, Y up, facing +Z.  A Part is a closed mesh with one material (a function in mats.py), a bone rule and a local
frame.  build() cuts the detail levels, unwraps them together with xatlas, evaluates every texel's material from its
own 3D position (so there are no seams or repeats), bakes occlusion with embree and writes the files the importer wants.
"""
import json, os, struct, sys, time
import numpy as np
from nk import sdf, raster, noise
import fast_simplification as fs

OUT = os.environ.get('REVAMP_OUT', '/mnt/project-files/assets-src/revamp/wild')
OLD = '/mnt/project-files/assets-src/grubcraft'


def nz(v):
    v = np.asarray(v, float); return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-12)


def ortho(a, hint=(0, 1, 0)):
    """3x3 rows: a, side, up-ish"""
    a = nz(a); h = np.asarray(hint, float)
    if abs(np.dot(a, h)) > 0.98: h = np.array([0.0, 0, 1]) if abs(a[2]) < 0.9 else np.array([1.0, 0, 0])
    s = nz(np.cross(h, a)); return np.stack([a, s, np.cross(a, s)])


def rot(axis, deg):
    a = nz(axis); t = np.radians(deg); K = np.array([[0, -a[2], a[1]], [a[2], 0, -a[0]], [-a[1], a[0], 0]])
    return np.eye(3) + np.sin(t) * K + (1 - np.cos(t)) * K @ K


# ------------------------------------------------------------------ parts
class Part:
    def __init__(s, V, F, mat, bone=None, name='', crease=180, dens=1.0, keep=3, share=1.0, flow=None, attr=None, frame=None,
                 ext=None, seed=0, prism=None, team=False, ds=False, W=None, hi=None):
        s.W = W; s.hi = hi       # W: own weights per vertex over the rig's bones; hi = (V, N, attr) of a finer surface whose shape goes into the normal map
        s.V = np.asarray(V, float); s.F = np.asarray(F, int); s.mat = mat; s.bone = bone; s.name = name
        s.crease = crease; s.dens = dens; s.keep = keep; s.share = share; s.seed = seed; s.team = team
        s.frame = np.eye(4) if frame is None else frame    # local -> model
        s.ext = np.zeros(3) if ext is None else np.asarray(ext, float)
        s.flow = np.tile([0, -1.0, 0], (len(s.V), 1)) if flow is None else np.asarray(flow, float)
        s.attr = np.zeros((len(s.V), 3)) if attr is None else np.asarray(attr, float)
        s.prism = prism      # a simpler Part for the lowest two levels

    def move(s, M):
        """apply a 4x4 in place"""
        s.V = s.V @ M[:3, :3].T + M[:3, 3]; s.flow = s.flow @ M[:3, :3].T; s.frame = M @ s.frame
        if s.prism: s.prism.move(M)
        return s

    def copy(s):
        import copy
        return copy.deepcopy(s)


def T(p=(0, 0, 0), R=None, k=1.0):
    M = np.eye(4); M[:3, :3] = (np.eye(3) if R is None else R) * k; M[:3, 3] = p; return M


class Body:
    """smooth-union solid"""
    def __init__(s): s.q = []

    def cone(s, a, b, ra, rb=None, k=0.04, side=(1, 0, 0), sq=1.0, cut=False):
        s.q.append([0, *a, *b, ra, ra if rb is None else rb, *nz(side), sq, k, -1 if cut else 1]); return s

    def ell(s, c, r, k=0.04, x=(1, 0, 0), y=(0, 1, 0), cut=False):
        x = nz(x); y = np.asarray(y, float); y = nz(y - x * np.dot(x, y))
        s.q.append([1, *c, *x, r[0], r[1], *y, r[2], k, -1 if cut else 1]); return s

    def chain(s, pts, rad, **kw):
        for i in range(len(pts) - 1): s.cone(pts[i], pts[i + 1], rad[i], rad[i + 1], **kw)
        return s

    def mirror(s, start):
        """copy primitives from `start` on across x = 0"""
        for q in list(s.q[start:]):
            m = list(q); m[1] = -m[1]
            if q[0] == 0: m[4] = -m[4]; m[9] = -m[9]
            else: m[4] = -m[4]; m[9] = -m[9]
            s.q.append(m)
        return s

    def mesh(s, h, tris, noise_amp=0.0, noise_f=20.0, warp=None):
        from skimage.measure import marching_cubes
        Q = np.array(s.q, float); lo, hi = np.full(3, 9e9), np.full(3, -9e9)
        for q in s.q:
            if q[14] < 0: continue
            r = max(q[7], q[8], q[12] if q[0] else 0) * (max(1, q[12]) if q[0] == 0 else 1)
            ps = [q[1:4], q[4:7]] if q[0] == 0 else [q[1:4]]
            for p in ps: lo = np.minimum(lo, np.array(p) - r); hi = np.maximum(hi, np.array(p) + r)
        lo -= 4 * h; hi += 4 * h; n = np.ceil((hi - lo) / h).astype(int)
        g = np.stack(np.meshgrid(*[np.arange(k) * h + l for k, l in zip(n, lo)], indexing='ij'), -1).reshape(-1, 3)
        d = sdf(g, Q)
        if noise_amp:
            nr = np.abs(d) < 4 * h + noise_amp * 2; d[nr] += (noise(g[nr], noise_f, 3, 5) - 0.5) * 2 * noise_amp
        V, F, _, _ = marching_cubes(d.reshape(n), 0.0, spacing=(h,) * 3, allow_degenerate=False)
        V = V + lo; F = F[:, ::-1]
        if vol(V, F) < 0: F = F[:, ::-1]
        if len(F) > tris: V, F = simp(V, F, tris)
        return V, F


def vol(V, F):
    a = V[F]; return np.einsum('ij,ij->', a[:, 0], np.cross(a[:, 1], a[:, 2])) / 6


def weld(V, F):
    k, idx, inv = np.unique(np.round(V / 1e-6).astype(np.int64), axis=0, return_index=True, return_inverse=True)
    F = inv.reshape(-1)[F]; F = F[(F[:, 0] != F[:, 1]) & (F[:, 1] != F[:, 2]) & (F[:, 0] != F[:, 2])]
    return V[idx], F, idx


def simp(V, F, n):
    if len(F) <= n: return V, F
    v, f = fs.simplify(V.astype(np.float32), F.astype(np.int32), target_count=int(max(4, n)), agg=5)
    f = f[(f[:, 0] != f[:, 1]) & (f[:, 1] != f[:, 2]) & (f[:, 0] != f[:, 2])]
    return v.astype(float), f.astype(int)


def loft(rings, mat, cap=True, closed=False, **kw):
    """rings: (n, m, 3) points; joins them into a closed solid. flow runs along n; attr = (along 0..1, around 0..1, 0)"""
    R = np.asarray(rings, float); n, m = R.shape[:2]; V = R.reshape(-1, 3); F = []
    nn = n if closed else n - 1
    i, j = np.meshgrid(np.arange(nn), np.arange(m), indexing='ij'); i2 = (i + 1) % n; j2 = (j + 1) % m
    a, b, c, d = i * m + j, i * m + j2, i2 * m + j2, i2 * m + j
    F = np.concatenate([np.stack([a, b, c], -1).reshape(-1, 3), np.stack([a, c, d], -1).reshape(-1, 3)])
    fl = np.gradient(R, axis=0); at = np.zeros((n, m, 3)); at[..., 0] = np.linspace(0, 1, n)[:, None]; at[..., 1] = (np.arange(m) / m)[None]
    fl = fl.reshape(-1, 3); at = at.reshape(-1, 3)
    if cap and not closed:
        c0, c1 = len(V), len(V) + 1
        V = np.concatenate([V, R[0].mean(0)[None], R[-1].mean(0)[None]]); fl = np.concatenate([fl, fl[:1], fl[-3:-2]])
        at = np.concatenate([at, [[0, 0, 1]], [[1, 0, 1]]]); J = np.arange(m); J2 = (J + 1) % m
        F = np.concatenate([F, np.stack([np.full(m, c0), J2, J], -1), np.stack([np.full(m, c1), (n - 1) * m + J, (n - 1) * m + J2], -1)])
    if vol(V, F) < 0: F = F[:, ::-1]
    return Part(V, F, mat, flow=nz(fl + 1e-9), attr=at, **kw)


def spline(pts, n):
    """Catmull-Rom through pts"""
    P = np.asarray(pts, float)
    if len(P) == 2: return P[0] + (P[1] - P[0]) * np.linspace(0, 1, n)[:, None]
    Q = np.concatenate([[2 * P[0] - P[1]], P, [2 * P[-1] - P[-2]]]); t = np.linspace(0, len(P) - 1 - 1e-9, n); i = t.astype(int); f = (t - i)[:, None]
    a, b, c, d = Q[i], Q[i + 1], Q[i + 2], Q[i + 3]
    return 0.5 * (2 * b + (c - a) * f + (2 * a - 5 * b + 4 * c - d) * f ** 2 + (3 * b - a - 3 * c + d) * f ** 3)


def tube(pts, rad, mat, sides=8, n=None, side=None, squash=1.0, lump=0.0, seed=0, cap=True, prism=True, closed=False, **kw):
    """round (or flat) bar through pts; rad is a number or list along it"""
    P = np.asarray(pts, float); n = n or max(2, (len(P) - 1) * 3 + 1 if len(P) > 2 else 2)
    C = P if closed else spline(P, n); n = len(C); rad = np.atleast_1d(np.asarray(rad, float)); r = np.interp(np.linspace(0, 1, n), np.linspace(0, 1, len(rad)), rad)
    t = nz(np.gradient(C, axis=0)) if not closed else nz(np.roll(C, -1, 0) - np.roll(C, 1, 0))
    s = ortho(t[0])[1] if side is None else np.asarray(side, float); rings = []; rg = np.random.default_rng(seed)
    a = np.arange(sides) * 2 * np.pi / sides; bump = 1 + lump * (rg.random((n, sides)) - 0.5) * 2
    for i in range(n):
        s = nz(s - t[i] * np.dot(s, t[i])); u = np.cross(t[i], s)
        rings.append(C[i] + r[i] * bump[i][:, None] * (np.cos(a)[:, None] * s + squash * np.sin(a)[:, None] * u))
    p = loft(rings, mat, cap=cap, closed=closed, seed=seed, **kw)
    if prism and sides > 4:
        ii = np.unique(np.linspace(0, n - 1, min(n, max(2, len(P) if len(P) < 5 else 4))).astype(int)) if not closed else np.arange(0, n, max(1, n // 6))
        kk = {k: v for k, v in kw.items() if k not in ('crease',)}
        q = np.asarray(rings)[ii]; st = max(1, sides // 3); q = q[:, ::st][:, :3] if sides // st >= 3 else q[:, :3]
        c = C[ii][:, None]; q = c + (q - c) * 1.15
        p.prism = loft(q, mat, closed=closed, seed=seed, **kk)
    return p


def box(size, mat, p=(0, 0, 0), R=None, bevel=0.012, warp=0.0, seed=0, taper=1.0, nx=1, **kw):
    """bevelled block; long axis (local x) is the grain. size full lengths."""
    h = np.asarray(size, float) / 2; b = min(bevel, h.min() * 0.6); rg = np.random.default_rng(seed)
    xs = np.concatenate([[-h[0]], np.linspace(-h[0] + b, h[0] - b, nx + 1), [h[0]]]); rings = []
    for i, x in enumerate(xs):
        e = b if i in (0, len(xs) - 1) else 0.0; y, z = h[1] - e, h[2] - e; c = b * 0.7 if not e else 0.2 * b
        k = 1 + (taper - 1) * (x + h[0]) / (2 * h[0])
        q = [(y, -z + c), (y, z - c), (y - c, z), (-y + c, z), (-y, z - c), (-y, -z + c), (-y + c, -z), (y - c, -z)]
        rings.append([(x, u * k, v * k) for u, v in q])
    rings = np.array(rings)
    if warp: rings[1:-1] += (rg.random((len(xs) - 2, 1, 3)) - 0.5) * 2 * warp * [0, 1, 1]; rings += (rg.random((len(xs), 8, 3)) - 0.5) * warp * 0.5
    kw.setdefault('crease', 35)
    pt = loft(rings, mat, seed=seed, ext=h, **kw); pt.flow[:] = [1, 0, 0]
    v = np.array([(x, y, z) for x in (-h[0], h[0]) for y, z in ((h[1], -h[2]), (h[1], h[2]), (-h[1], h[2]), (-h[1], -h[2]))])
    pr = loft(v.reshape(2, 4, 3), mat, seed=seed, ext=h, **kw); pr.flow[:] = [1, 0, 0]; pt.prism = pr
    return pt.move(T(p, R))


def beam(a, b, w, d, mat, up=(0, 1, 0), **kw):
    """block from a to b, w wide, d along `up`"""
    a, b = np.asarray(a, float), np.asarray(b, float); O = ortho(b - a, up)
    return box((np.linalg.norm(b - a), w, d), mat, (a + b) / 2, O.T, **kw)


def lathe(prof, mat, sides=16, p=(0, 0, 0), wob=0.0, seed=0, **kw):
    """profile (r, y) turned about y"""
    a = np.arange(sides) * 2 * np.pi / sides; rg = np.random.default_rng(seed); w = 1 + wob * (rg.random(sides) - 0.5) * 2
    R = [[(r * k * np.cos(t), y, r * k * np.sin(t)) for t, k in zip(a, w)] for r, y in prof]
    kw.setdefault('crease', 50)
    pt = loft(R, mat, seed=seed, **kw)
    if sides > 7:
        kk = dict(kw); pt.prism = loft(np.asarray(R)[:, ::max(2, sides // 6)], mat, seed=seed, **kk)
    return pt.move(T(p))


def ball(c, r, mat, tris=None, res=2, **kw):
    import trimesh
    m = trimesh.creation.icosphere(subdivisions=res); return Part(m.vertices * np.asarray(r) + c, m.faces, mat, **kw)


def rock(c, r, mat, seed=0, rough=0.25, tris=160, flatb=True, **kw):
    """an angular boulder: noise-pushed ball cut by random planes"""
    import trimesh
    m = trimesh.creation.icosphere(subdivisions=4); V = m.vertices.copy(); rg = np.random.default_rng(seed)
    for _ in range(9):
        n = nz(rg.normal(size=3)); d = rg.uniform(0.62, 0.92); e = V @ n - d; V = V - np.outer(np.maximum(e, 0) * 0.92, n)
    V *= 1 + rough * (noise(V + seed * 7.1, 2.0, 3, seed)[:, None] - 0.5); V = V @ rot(rg.normal(size=3), rg.uniform(0, 360)).T
    V = V / np.abs(V).max(0) * np.asarray(r); V, F = simp(V + c, m.faces, tris); kw.setdefault('crease', 42)
    return Part(V, F, mat, seed=seed, **kw)


def sheet(G, thick, mat, **kw):
    """closed cloth/hide/plate from a point grid (n, m, 3); thick may vary (n, m). attr = (u, v, side)"""
    G = np.asarray(G, float); n, m = G.shape[:2]; du = np.gradient(G, axis=0); dv = np.gradient(G, axis=1); N = nz(np.cross(du, dv))
    t = np.broadcast_to(np.asarray(thick, float), (n, m))[..., None] / 2; A, B = (G + N * t).reshape(-1, 3), (G - N * t).reshape(-1, 3); k = n * m
    i, j = np.meshgrid(np.arange(n - 1), np.arange(m - 1), indexing='ij'); a = (i * m + j).ravel(); b = a + 1; d = a + m; c = d + 1
    F = [np.stack([a, d, c], 1), np.stack([a, c, b], 1), np.stack([a, c, d], 1) + k, np.stack([a, b, c], 1) + k]
    e = np.concatenate([np.arange(m - 1), np.arange(n - 1) * m + m - 1, (np.arange(m - 1, 0, -1)) + (n - 1) * m, np.arange(n - 1, 0, -1) * m]); f = np.roll(e, -1)
    F += [np.stack([e, f, f + k], 1), np.stack([e, f + k, e + k], 1)]
    F = np.concatenate(F); V = np.concatenate([A, B]); u, v = np.meshgrid(np.linspace(0, 1, n), np.linspace(0, 1, m), indexing='ij')
    at = np.stack([u, v, np.zeros_like(u)], -1).reshape(-1, 3); at2 = at.copy(); at2[:, 2] = 1
    if vol(V, F) < 0: F = F[:, ::-1]
    fl = nz(du.reshape(-1, 3)); return Part(V, F, mat, flow=np.concatenate([fl, fl]), attr=np.concatenate([at, at2]), **kw)


def surf(V, y, z, r=.012, side=1):
    """x of the skin at height y, depth z on one side"""
    q = V[(np.hypot(V[:, 1] - y, V[:, 2] - z) < r)][:, 0] * side; return side * float(np.median(np.sort(q)[-max(3, len(q) // 3):]))


# ------------------------------------------------------------------ build
def normals(V, F, crease):
    """split at creases: V', N', F', source index"""
    a = V[F]; fn = np.cross(a[:, 1] - a[:, 0], a[:, 2] - a[:, 0]); ar = np.linalg.norm(fn, axis=1, keepdims=True); un = fn / np.maximum(ar, 1e-15)
    if crease >= 180:
        N = np.zeros_like(V)
        for k in range(3): np.add.at(N, F[:, k], fn)
        return V, nz(N), F, np.arange(len(V))
    from scipy.sparse import coo_matrix
    nf = len(F); c = F.ravel(); o = np.argsort(c, kind='stable'); cs = np.cos(np.radians(crease)); CN = np.zeros((nf * 3, 3)); st = np.searchsorted(c[o], np.arange(len(V) + 1))
    for v in range(len(V)):
        ii = o[st[v]:st[v + 1]]
        if not len(ii): continue
        t = ii // 3; m = (un[t] @ un[t].T) > cs; CN[ii] = m @ fn[t]
    CN = nz(CN); key = np.concatenate([c[:, None], np.round(CN * 200).astype(int)], 1); u, idx, inv = np.unique(key, axis=0, return_index=True, return_inverse=True)
    return V[c[idx]], CN[idx], inv.reshape(-1, 3), c[idx]


def levels(parts, budgets, low=()):
    """per level: list of (part, V, F, src attrs)"""
    from scipy.spatial import cKDTree
    out = []
    for L, B in enumerate(budgets):
        use = []
        for p in parts:
            if p.keep < L: continue
            use.append(p.prism if (L >= 2 and p.prism is not None) else p)
        if L >= 2: use += [p for p in low if getattr(p, 'only', L) == L]
        cnt = np.array([len(p.F) for p in use], float); lim = np.array([p.share for p in use])
        if cnt.sum() > B:                  # shrink the biggest first: cap by area-weighted share
            ar = np.array([np.linalg.norm(np.cross(p.V[p.F[:, 1]] - p.V[p.F[:, 0]], p.V[p.F[:, 2]] - p.V[p.F[:, 0]]), axis=1).sum() for p in use]) * lim
            w = np.sqrt(cnt) * np.sqrt(ar + 1e-6); lo, hi = 0.0, 1e9; fl = np.array([getattr(p, 'floor', 24) if L == 0 else getattr(p, 'floor2', 8) if L == 2 else getattr(p, 'floor3', 8) if L == 3 else 8 for p in use])      # small round things keep their roundness close up
            for _ in range(60):
                m = (lo + hi) / 2; t = np.minimum(cnt, np.maximum(w * m, fl))
                if t.sum() > B: hi = m
                else: lo = m
            tgt = np.minimum(cnt, np.maximum(w * lo, fl))
        else: tgt = cnt
        lv = []
        for p, n in zip(use, tgt):
            if getattr(p, 'U', None) is not None:      # cloth is thinned with the arms out, where a sleeve is clear of the ribs, then put back
                U, F, idx = weld(p.U, p.F); u, f = (simp(U, F, n) if n < len(F) * .97 else (U, F))
                if len(f) < 4: continue
                d, k = cKDTree(p.U).query(u, k=3); q = 1 / (d + 1e-5); q /= q.sum(1, keepdims=True); w_ = (p.W[k] * q[..., None]).sum(1); v = p.put(u, w_); p.seen = getattr(p, 'seen', []) + [(v, w_)]; lv.append((p, v, f, p.flow[k[:, 0]], p.attr[k[:, 0]])); continue
            V, F, idx = weld(p.V, p.F)
            if n < len(F) * 0.97:
                v, f = simp(V, F, n)
                if len(f) < 4: continue
                k = cKDTree(p.V).query(v)[1]; lv.append((p, v, f, p.flow[k], p.attr[k]))
            else: lv.append((p, p.V, p.F, p.flow, p.attr))
        out.append(lv)
    return out


def build(name, parts, budgets, size=2048, ref=None, weights=None, texscale=(1, 0.6, 0.32, 0.18), ao_rays=24, ao_dist=0.6, emissive=False,
          ground=True, sub='', extra=None, low=(), looks=None):
    """looks = {'damaged': (parts, budgets)}: more looks that share this model's maps"""
    import xatlas, mats
    from scipy.ndimage import distance_transform_edt
    from PIL import Image
    t0 = time.time(); out = os.path.join(OUT, sub, name); os.makedirs(out, exist_ok=True)
    LV = levels(parts, budgets, low); nl = len(LV); tags = [''] + ['_' + k for k in looks or {}]; texscale = list(texscale[:nl]) * len(tags)
    for v in (looks or {}).values(): LV += levels(v[0], v[1], v[2] if len(v) > 2 else ())
    allp = []; meshes = []
    for lv in LV:
        P, N, F, FL, AT, PI, S = [], [], [], [], [], [], []; n = 0
        for p, V, f, fl, at in lv:
            v, nn, ff, src = normals(V, f, p.crease); pid = len(allp); allp.append(p)
            P.append(v); N.append(nn); F.append(ff + n); FL.append(fl[src]); AT.append(at[src]); PI.append(np.full(len(v), pid)); n += len(v)
        meshes.append([np.concatenate(x) for x in (P, N, F, FL, AT, PI)])
    tri = [len(m[2]) for m in meshes]
    dens = [np.array([allp[i].dens for i in m[5]]) for m in meshes]
    # ---- unwrap all levels together; lower levels get smaller charts
    def unwrap(tpu):
        A = xatlas.Atlas()
        for m, k in zip(meshes, texscale):
            sc = k * np.array([allp[i].dens for i in m[5]])[:, None]; q = m[5]; off = np.stack([q % 10, q // 10 % 10, q // 100], 1) * 8.0 * max(1, np.ptp(m[0]) / 8)
            A.add_mesh(((m[0] * sc + off) * 100).astype(np.float32), m[2].astype(np.uint32), m[1].astype(np.float32))
        co = xatlas.ChartOptions(); co.max_iterations = 2; po = xatlas.PackOptions(); po.padding = 4 if size >= 1024 else 3; po.bilinear = True
        po.texels_per_unit = tpu / 100; po.resolution = 0; po.create_image = False; A.generate(co, po); return A
    area = sum((np.linalg.norm(np.cross(m[0][m[2][:, 1]] - m[0][m[2][:, 0]], m[0][m[2][:, 2]] - m[0][m[2][:, 0]]), axis=1) / 2 * d[m[2][:, 0]] ** 2).sum() * k * k for m, k, d in zip(meshes, texscale, dens))
    tpu = size / np.sqrt(area) * 0.8
    for it in range(9):
        A = unwrap(tpu); w = max(A.width, A.height) * (1 if A.atlas_count == 1 else 2)
        if w <= size and (w > size * 0.94 or it > 6): break
        tpu *= np.clip(size / w * 0.985, 0.5, 1.3)
    uvs = []
    for i, m in enumerate(meshes):
        vm, idx, uv = A[i]; q = np.stack([uv[:, 0] * A.width, uv[:, 1] * A.height], 1) if uv.max() <= 1.0001 else uv
        meshes[i] = [m[0][vm], m[1][vm], idx.astype(int), m[3][vm], m[4][vm], m[5][vm]]; uvs.append(q)
    # ---- texels
    alb = np.zeros((size, size, 3), np.float32); hgt = np.zeros((size, size), np.float32); rgh = np.ones((size, size), np.float32) * 0.8
    met = np.zeros((size, size), np.float32); team = np.zeros((size, size), np.float32); emi = np.zeros((size, size, 3), np.float32); aoM = np.ones((size, size), np.float32)
    mask = np.zeros((size, size), bool); NW = np.zeros((size, size, 3), np.float32); TA = np.zeros((size, size, 4), np.float32); JU = np.zeros((size, size, 3), np.float32); JV = np.zeros_like(JU)
    CH = np.zeros((size, size), np.int32); NH = np.zeros((size, size, 3), np.float32); first = None; fin = []
    for i, (m, uv) in enumerate(zip(meshes, uvs)):
        P, N, F, FL, AT, PI = m; tan = tangents(P, N, uv, F); fin.append((P, N, tan, uv / size, F, PI))
        tid, bc = raster(uv.astype(np.float64), F.astype(np.int64), size, size, 1.0); ok = (tid >= 0) & ~mask; t = tid[ok]; b = bc[ok].astype(float)
        f = F[t]; w = lambda X: (X[f] * b[..., None]).sum(1)
        p = w(P); n = nz(w(N)); fl = nz(w(FL)); at = w(AT); ta = w(tan); pi = PI[f[:, 0]]; nh = n.copy()
        for k in np.unique(pi):
            if allp[k].hi is None: continue
            from scipy.spatial import cKDTree
            hv, hn, ha = allp[k].hi; s = np.flatnonzero(pi == k); z = .012
            if not hasattr(allp[k], 'tree'): allp[k].tree = cKDTree(np.concatenate([hv, hn * z], 1))
            d, ii = allp[k].tree.query(np.concatenate([p[s], n[s] * z], 1), k=4, workers=-1); q = 1 / (d + 2e-4); q /= q.sum(1, keepdims=True)
            m = nz((hn[ii] * q[..., None]).sum(1)); g_ = (m * n[s]).sum(1) > .25; nh[s[g_]] = m[g_]; at[s] = (ha[ii] * q[..., None]).sum(1)
        e1, e2 = P[f[:, 1]] - P[f[:, 0]], P[f[:, 2]] - P[f[:, 0]]; d1, d2 = uv[f[:, 1]] - uv[f[:, 0]], uv[f[:, 2]] - uv[f[:, 0]]
        det = d1[:, 0] * d2[:, 1] - d2[:, 0] * d1[:, 1]; det = np.where(np.abs(det) < 1e-9, 1e-9, det)[:, None]
        JU[ok] = (e1 * d2[:, 1:2] - e2 * d1[:, 1:2]) / det; JV[ok] = (e2 * d1[:, 0:1] - e1 * d2[:, 0:1]) / det
        NW[ok] = n; NH[ok] = nh; TA[ok] = ta; mask |= ok; CH[ok] = t + 1 + i * 10 ** 7
        if i % nl == 0:
            pf, nf, Pf = p, n, P
            if hasattr(weights, 'open'): Pf, Nf = weights.open(P, N, PI, allp); pf, nf = w(Pf), nz(w(Nf))      # shade is taken with the arms out too, or the underarms go black
            a0 = occlusion(pf + nf * 0.002, nf, Pf, F, ao_rays, ao_dist, ground); first = (np.concatenate([p, .03 * n], 1), a0); ao = a0
        else:
            from scipy.spatial import cKDTree
            sel = np.arange(0, len(first[0]), max(1, len(first[0]) // 400000)); ao = first[1][sel][cKDTree(first[0][sel]).query(np.concatenate([p, .03 * n], 1), workers=-1)[1]]
            if i % nl >= 2: ao = .45 + .55 * ao      # a thinned surface sinks into its neighbours and would read their shade
        aoM[ok] = ao; C = np.zeros((len(p), 3), np.float32); H = np.zeros(len(p), np.float32); R = np.full(len(p), 0.8, np.float32); ME = np.zeros(len(p), np.float32); TE = np.zeros(len(p), np.float32); EM = np.zeros((len(p), 3), np.float32)
        order = {}
        for k in np.unique(pi): order.setdefault(allp[k].mat, []).append(k)
        for mat, ids in order.items():
            s = np.isin(pi, ids); q = pi[s]; ps = p[s]
            Fi = np.stack([np.linalg.inv(allp[k].frame) for k in range(len(allp))])[q] if len(ids) < 4000 else None
            loc = np.einsum('nij,nj->ni', Fi[:, :3, :3], ps) + Fi[:, :3, 3]; ln = nz(np.einsum('nij,nj->ni', Fi[:, :3, :3], n[s]))
            sd = np.array([a.seed for a in allp])[q]; ex = np.array([a.ext for a in allp])[q]
            c = Ctx(P=ps, N=nh[s], L=loc, LN=ln, flow=fl[s], attr=at[s], seed=sd, ext=ex, ao=ao[s]); r = getattr(mats, mat)(c) if isinstance(mat, str) else mat(c)
            C[s] = np.clip(r['c'], 0, 1); H[s] = r.get('h', 0); R[s] = r.get('r', 0.8); ME[s] = r.get('m', 0); TE[s] = r.get('team', 0)
            if 'e' in r: EM[s] = r['e']
            if 'ao' in r: ao[s] = r['ao']
        aoM[ok] = ao; alb[ok] = C; hgt[ok] = H; rgh[ok] = R; met[ok] = ME; team[ok] = TE; emi[ok] = EM
    # ---- height -> normal in the surface's own tangent frame
    def grad(axis):
        a, b = np.roll(hgt, -1, axis), np.roll(hgt, 1, axis); ma, mb = np.roll(mask, -1, axis), np.roll(mask, 1, axis)
        return np.where(ma & mb, (a - b) / 2, np.where(ma, a - hgt, np.where(mb, hgt - b, 0)))
    gu, gv = grad(1), grad(0); lu = np.linalg.norm(JU, axis=-1) + 1e-9; lv_ = np.linalg.norm(JV, axis=-1) + 1e-9
    sl = 1.6; dn = NH - np.clip(gu / lu, -sl, sl)[..., None] * (JU / lu[..., None]) - np.clip(gv / lv_, -sl, sl)[..., None] * (JV / lv_[..., None]); dn = nz(dn)
    tt = nz(TA[..., :3] - NW * (TA[..., :3] * NW).sum(-1, keepdims=True)); bb = np.cross(NW, tt) * np.sign(TA[..., 3:] + 1e-9)
    nm = np.stack([(dn * tt).sum(-1), (dn * bb).sum(-1), (dn * NW).sum(-1)], -1); nm[~mask] = [0, 0, 1]; nm = nz(nm)
    ix = distance_transform_edt(~mask, return_distances=False, return_indices=True); g = lambda a: a[ix[0], ix[1]]
    sv = lambda a, n_: Image.fromarray((np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)).save(os.path.join(out, n_), optimize=False)
    alb = alb * (0.72 + 0.28 * np.clip(aoM * 1.15, 0, 1))[..., None]
    sv(g(alb), 'albedo.png'); sv(g(nm) * 0.5 + 0.5, 'normal.png'); sv(g(np.stack([aoM, np.clip(rgh, 0.04, 1), met], -1)), 'orm.png'); sv(g(team), 'team.png')
    if emissive: sv(g(emi), 'emissive.png')
    for i, (P, N, tan, uv, F, PI) in enumerate(fin):
        J = W = None
        if ref: J, W = weights(P, PI, allp, N)
        write(os.path.join(out, f'{name}{tags[i // nl]}_lod{i % nl}.glb'), name, P, N, tan, uv, F, J, W, ref, i % nl == 0, emissive)
    facts = dict(name=name, tris=[int(t) for t in tri[:nl]], **{k[1:]: [int(t) for t in tri[(x + 1) * nl:(x + 2) * nl]] for x, k in enumerate(tags[1:])}, maps=size, size=[round(float(x), 3) for x in np.ptp(fin[0][0], axis=0)], lowest=round(float(fin[0][0][:, 1].min()), 4))
    if extra: facts.update(extra)
    json.dump(facts, open(os.path.join(out, 'facts.json'), 'w')); print(facts, f'{time.time() - t0:.0f}s', flush=True); return facts


class Ctx:
    def __init__(s, **k): s.__dict__.update(k)


def tangents(P, N, UV, F):
    """UV in pixels, image down = v up in glTF terms (v grows downward), OpenGL normals"""
    e1, e2 = P[F[:, 1]] - P[F[:, 0]], P[F[:, 2]] - P[F[:, 0]]; d1, d2 = UV[F[:, 1]] - UV[F[:, 0]], UV[F[:, 2]] - UV[F[:, 0]]
    det = d1[:, 0] * d2[:, 1] - d2[:, 0] * d1[:, 1]; s = np.sign(det)[:, None]
    t = (e1 * d2[:, 1:2] - e2 * d1[:, 1:2]) * s; b = (e2 * d1[:, 0:1] - e1 * d2[:, 0:1]) * s; Tn, B = np.zeros_like(P), np.zeros_like(P)
    for k in range(3): np.add.at(Tn, F[:, k], t); np.add.at(B, F[:, k], b)
    Tn = nz(Tn - N * (Tn * N).sum(1, keepdims=True) + 1e-12); w = np.where((np.cross(N, Tn) * -B).sum(1) >= 0, 1.0, -1.0)
    return np.concatenate([Tn, w[:, None]], 1)


def occlusion(p, n, V, F, rays, dist, ground):
    from embreex import rtcore_scene as rs
    from embreex.mesh_construction import TriangleMesh
    if ground:
        k = len(V); g = 60.0; V = np.concatenate([V, [[-g, 0, -g], [g, 0, -g], [g, 0, g], [-g, 0, g]]]); F = np.concatenate([F, [[k, k + 1, k + 2], [k, k + 2, k + 3]]])
    sc = rs.EmbreeScene(); TriangleMesh(sc, V[F].astype(np.float32)); st = 3 if len(p) > 600000 else 2 if len(p) > 200000 else 1
    q, m = p[::st], n[::st]; occ = np.zeros(len(q), np.float32); rg = np.random.default_rng(1)
    for _ in range(rays):
        d = nz(m + nz(rg.normal(size=m.shape)) * 0.999); t = sc.run((q + m * 0.003).astype(np.float32), d.astype(np.float32), query='DISTANCE')
        occ += np.clip(1 - t / dist, 0, 1) ** 0.5
    a = 1 - occ / rays
    if st > 1:
        from scipy.spatial import cKDTree
        dd, ii = cKDTree(q).query(p, k=4, workers=-1); w = 1 / (dd + 1e-4); a = (a[ii] * w).sum(1) / w.sum(1)
    return a


# ------------------------------------------------------------------ glb
CT = {5126: 'f4', 5123: 'u2', 5121: 'u1', 5125: 'u4'}; NC = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}


def load_glb(p):
    d = open(p, 'rb').read(); n = struct.unpack('<I', d[12:16])[0]; return json.loads(d[20:20 + n]), d[28 + n:]


def acc(j, b, i):
    a = j['accessors'][i]; v = j['bufferViews'][a['bufferView']]; c = NC[a['type']]
    return np.frombuffer(b, CT[a['componentType']], a['count'] * c, v.get('byteOffset', 0) + a.get('byteOffset', 0)).reshape(-1, c)


class Rig:
    """today's skeleton, read from the current model's glb"""
    def __init__(s, path):
        s.fix = {}
        s.j, s.b = load_glb(path); k = s.j['skins'][0]; s.names = [s.j['nodes'][n]['name'] for n in k['joints']]; s.i = {n: x for x, n in enumerate(s.names)}
        ib = acc(s.j, s.b, k['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1).astype(float); s.bind = np.linalg.inv(ib); s.head = s.bind[:, :3, 3]

    def pose(s, clips, bone, turns, move=None):
        """hold a bone in a new pose for whole clips: turns = [(model axis, degrees), ...] as if its parents were at rest"""
        for c in clips: s.fix[(c, bone)] = (turns, move)          # turns may be a function: 0..1 through the clip -> rotation matrix

    def _fixed(s, clip, node, path, t=0):
        n = s.j['nodes'][node]; k = (clip, n.get('name'))
        if k not in s.fix or path == 'scale': return None
        from scipy.spatial.transform import Rotation as Ro
        W = Ro.from_matrix(nz(s.bind[s.i[k[1]]][:3, :3].T).T); L = Ro.from_quat(n.get('rotation', [0, 0, 0, 1])); tu, mv = s.fix[k]
        if path == 'rotation':
            if callable(tu): return (L * W.inv() * Ro.from_matrix(tu(t)) * W).as_quat()
            R = Ro.identity()
            for a, d in tu: R = Ro.from_rotvec(np.radians(d) * nz(a)) * R
            return (L * W.inv() * R * W).as_quat()
        return np.asarray(n.get('translation', [0, 0, 0])) + ((L * W.inv()).apply(mv) if mv is not None else 0)

    def weights(s, tails, power=4.0, groups=None, soft=0.02):
        """inverse distance to bone segments. tails: bone -> (head, tail, radius). part.bone: None = every bone, a name = rigid, a list = only these"""
        names = list(tails); A = np.array([tails[n][0] for n in names], float); B = np.array([tails[n][1] for n in names], float); R = np.array([tails[n][2] if len(tails[n]) > 2 else 0 for n in names])
        def fn(P, PI, parts):
            ab = B - A; t = np.clip(((P[:, None] - A) * ab).sum(-1) / np.maximum((ab * ab).sum(-1), 1e-9), 0, 1); d = np.linalg.norm(P[:, None] - A - ab * t[..., None], axis=-1); d = np.maximum(d - R, 0)
            w = 1 / (d + soft) ** power
            for i, n in enumerate(names):          # left bones never pull the right side
                sd = -1 if ('.L' in n or n.endswith('L') and '.F' not in n and False) else 0
                if A[i, 0] > 0.02: w[:, i] *= P[:, 0] > -0.004
                if A[i, 0] < -0.02: w[:, i] *= P[:, 0] < 0.004
            for k in np.unique(PI):
                b = parts[k].bone; q = PI == k
                if b is None: continue
                b = [b] if isinstance(b, str) else b; m = np.isin(names, b); w[np.ix_(q, ~m)] = 0
                z = q & (w.sum(1) <= 0); w[np.ix_(z, m)] = 1
            J = np.argsort(-w, 1)[:, :4]; ww = np.take_along_axis(w, J, 1); ww /= ww.sum(1, keepdims=True); ww[ww < 0.03] = 0; ww /= ww.sum(1, keepdims=True)
            jj = np.array([s.i[n] for n in names])[J]; return np.where(ww > 0, jj, 0).astype(np.uint8), ww.astype(np.float32)
        return fn


def write(path, name, P, N, TN, UV, F, J, W, rig, clips, emissive):
    buf = bytearray(); views, accs = [], []
    def add(a, typ, target=None, mm=False):
        a = np.ascontiguousarray(a)
        while len(buf) % 4: buf.append(0)
        v = dict(buffer=0, byteOffset=len(buf), byteLength=a.nbytes)
        if target: v['target'] = target
        views.append(v); buf.extend(a.tobytes()); r = dict(bufferView=len(views) - 1, componentType={'f': 5126, 'H': 5123, 'B': 5121, 'I': 5125}[a.dtype.char], count=len(a), type=typ)
        if mm: x = a.reshape(len(a), -1); r['min'] = [float(z) for z in x.min(0)]; r['max'] = [float(z) for z in x.max(0)]
        accs.append(r); return len(accs) - 1
    at = dict(POSITION=add(P.astype('f4'), 'VEC3', 34962, True), NORMAL=add(N.astype('f4'), 'VEC3', 34962), TANGENT=add(TN.astype('f4'), 'VEC4', 34962), TEXCOORD_0=add(np.clip(UV, 0, 1).astype('f4'), 'VEC2', 34962))
    if rig: at['JOINTS_0'] = add(J, 'VEC4', 34962); at['WEIGHTS_0'] = add(W, 'VEC4', 34962)
    ix = add(F.reshape(-1).astype('u2' if len(P) < 65535 else 'I'), 'SCALAR', 34963)
    im = ['albedo.png', 'normal.png', 'orm.png'] + (['emissive.png'] if emissive else [])
    mat = dict(name=name, pbrMetallicRoughness=dict(baseColorTexture=dict(index=0), metallicRoughnessTexture=dict(index=2)), normalTexture=dict(index=1), occlusionTexture=dict(index=2))
    if emissive: mat.update(emissiveTexture=dict(index=3), emissiveFactor=[1, 1, 1])
    g = dict(asset=dict(version='2.0', generator='grubcraft revamp-wild'), scene=0, meshes=[dict(name=name, primitives=[dict(attributes=at, indices=ix, material=0)])], materials=[mat],
             textures=[dict(source=k, sampler=0) for k in range(len(im))], images=[dict(uri=u) for u in im], samplers=[dict(magFilter=9729, minFilter=9987)])
    if rig:
        nodes = json.loads(json.dumps(rig.j['nodes']))
        for n in nodes:
            if 'mesh' in n: n['mesh'] = 0; n['skin'] = 0
        g['scenes'] = rig.j['scenes']; sk = json.loads(json.dumps(rig.j['skins'][0])); sk['inverseBindMatrices'] = add(acc(rig.j, rig.b, sk['inverseBindMatrices']).astype('f4'), 'MAT4'); g['skins'] = [sk]
        if clips:
            mp = {}; an = []
            def cp(i, mm=False):
                if i not in mp: mp[i] = add(acc(rig.j, rig.b, i), rig.j['accessors'][i]['type'], None, mm)
                return mp[i]
            for a in rig.j.get('animations', []):
                S = [dict(input=cp(s['input'], True), output=cp(s['output']), interpolation=s.get('interpolation', 'LINEAR')) for s in a['samplers']]; C = [dict(c) for c in a['channels']]; done = set()
                for c in C:
                    f = rig._fixed(a['name'], c['target']['node'], c['target']['path'])
                    if f is None: continue
                    fx = rig.fix[(a['name'], rig.j['nodes'][c['target']['node']]['name'])][0]
                    if callable(fx) and c['target']['path'] == 'rotation':
                        li = max({s['input'] for s in a['samplers']}, key=lambda i: rig.j['accessors'][i]['count']); tt = acc(rig.j, rig.b, li)[:, 0]; q = np.array([rig._fixed(a['name'], c['target']['node'], 'rotation', (x - tt[0]) / (tt[-1] - tt[0])) for x in tt])
                        for i in range(1, len(q)): q[i] *= np.sign(q[i] @ q[i - 1]) or 1
                        S.append(dict(input=cp(li, True), output=add(q.astype('f4'), 'VEC4'), interpolation='LINEAR')); c['sampler'] = len(S) - 1; done.add((c['target']['node'], 'rotation')); continue
                    o = S[c['sampler']]; n = accs[o['input']]['count']; S.append(dict(input=o['input'], output=add(np.tile(np.asarray(f, 'f4'), (n, 1)), 'VEC4' if len(f) == 4 else 'VEC3'), interpolation='LINEAR')); c['sampler'] = len(S) - 1; done.add((c['target']['node'], c['target']['path']))
                for (cl, b) in rig.fix:
                    if cl != a['name']: continue
                    nd = [i for i, x in enumerate(rig.j['nodes']) if x.get('name') == b][0]
                    for pt in ('rotation', 'translation'):
                        if (nd, pt) in done: continue
                        f = rig._fixed(cl, nd, pt); tm = S[0]['input']; n = accs[tm]['count']; S.append(dict(input=tm, output=add(np.tile(np.asarray(f, 'f4'), (n, 1)), 'VEC4' if len(f) == 4 else 'VEC3'), interpolation='LINEAR')); C.append(dict(sampler=len(S) - 1, target=dict(node=nd, path=pt)))
                an.append(dict(name=a['name'], samplers=S, channels=C))
            if an: g['animations'] = an
        g['nodes'] = nodes
    else: g['nodes'] = [dict(name=name, mesh=0)]; g['scenes'] = [dict(nodes=[0])]
    while len(buf) % 4: buf.append(0)
    g['accessors'] = accs; g['bufferViews'] = views; g['buffers'] = [dict(byteLength=len(buf))]
    js = json.dumps(g, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4)
    open(path, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28 + len(js) + len(buf)) + struct.pack('<I4s', len(js), b'JSON') + js + struct.pack('<I4s', len(buf), b'BIN\0') + bytes(buf))
