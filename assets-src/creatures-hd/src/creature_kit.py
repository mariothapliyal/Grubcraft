"""Creature kit: builds a detailed creature from smooth formula surfaces, for the realistic art set.

Every part of a creature is one closed surface P(u, v): u runs round it (and wraps), v runs along it.
From that one formula the kit makes
  * the mesh of every detail level (the same surface sampled more or less finely, so all levels share
    one UV layout and one set of textures),
  * the 2K maps, worked out directly at every texel (no Blender bake): albedo, OpenGL normal,
    ORM (occlusion, roughness, metal), team mask and glow,
  * the skin weights, onto the skeleton and clips of an existing glb, which are kept byte for byte.

Coordinates while modelling: metres, Z up, facing -Y, the creature's left is +X (as in the first Brood
kit, so its numbers carry over). The glb comes out Y up, facing +Z.

Shapes:     sweep, sleeve, cap, slab, spike
Surfaces:   chitin, flesh, horn_mat, eye_mat, glow_mat (layered: colour, relief, wetness, wear, dirt)
Build:      Creature.add(...), Creature.build(out_dir)
"""
import json, os, struct, time
from concurrent.futures import ThreadPoolExecutor
import numpy as np
from scipy import ndimage
from scipy.spatial import cKDTree

EPS = 1e-9
def V(*a): return np.array(a, float)
def unit(a): return a / np.maximum(np.linalg.norm(a, axis=-1, keepdims=True), EPS)
def clamp(x, a=0.0, b=1.0): return np.minimum(np.maximum(x, a), b)
def smooth(a, b, x):
    t = clamp((x - a) / (b - a)); return t * t * (3 - 2 * t)
def mix(a, b, t):
    t = np.asarray(t); a = np.asarray(a, float); b = np.asarray(b, float)
    if t.ndim and (a.ndim == 1 or a.ndim == t.ndim + 1): t = t[..., None]
    return a + (b - a) * t
def srgb(h):
    """'#rrggbb' -> linear colour."""
    c = np.array([int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)])
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
def to_srgb(x):
    x = clamp(x); return np.where(x <= 0.0031308, x * 12.92, 1.055 * x ** (1 / 2.4) - 0.055)


# ------------------------------------------------------------------------------------------- noise
_VOL = {}
def _vol(seed):
    if seed not in _VOL:
        r = np.random.default_rng(1000 + seed).uniform(-1, 1, (32, 32, 32))
        v = ndimage.zoom(np.pad(r, 4, mode='wrap'), 4, order=3)[16:-16, 16:-16, 16:-16] if False else None
        g = np.arange(128) / 4.0
        c = np.stack(np.meshgrid(g, g, g, indexing='ij')).reshape(3, -1)
        v = ndimage.map_coordinates(r, c, order=3, mode='grid-wrap').reshape(128, 128, 128)
        _VOL[seed] = (v / np.abs(v).std() * 0.33).astype(np.float32)
    return _VOL[seed]
def noise(P, freq, seed=0, oct=1, gain=0.5, stretch=None):
    """Smooth 3D noise, about -1..1. freq is in cells per metre; stretch scales the axes."""
    Q = P * (np.array(stretch) if stretch is not None else 1.0)
    out = 0; amp = 1; tot = 0
    for o in range(oct):
        c = (Q * freq * 2 ** o + 7.31 * o + seed * 1.7) * 4
        out = out + amp * ndimage.map_coordinates(_vol((seed + o) % 6), np.moveaxis(c, -1, 0), order=1, mode='grid-wrap')
        tot += amp * amp; amp *= gain
    return out / np.sqrt(tot)
def cells(P, size, seed=0, k=2):
    """Distance (in metres) to the nearest k of points scattered about `size` apart, and the id of the
    nearest: pits, pores, facets, cracks."""
    lo = P.reshape(-1, 3).min(0) - 2 * size; hi = P.reshape(-1, 3).max(0) + 2 * size
    n = np.ceil((hi - lo) / size).astype(int)
    rng = np.random.default_rng(seed)
    g = np.stack(np.meshgrid(*[np.arange(i) for i in n], indexing='ij'), -1).reshape(-1, 3)
    pts = lo + (g + rng.uniform(0.1, 0.9, g.shape)) * size
    # only the points near the surface matter
    near = cKDTree(P.reshape(-1, 3)[::37]).query(pts, distance_upper_bound=size * 2.5)[0] < np.inf
    pts = pts[near]
    d, i = cKDTree(pts).query(P, k=k, workers=-1)
    return d, i


# ------------------------------------------------------------------------------------------- paths
class Path:
    """A smooth curve through points, with steady side/up directions along it."""
    def __init__(self, pts, up=(0, 0, 1), n=200, straight=False):
        pts = np.array(pts, float)
        L = np.r_[0, np.cumsum(np.linalg.norm(np.diff(pts, axis=0), axis=1))]
        self.knots = L / L[-1]
        t = np.linspace(0, 1, n)
        if straight or len(pts) == 2:
            C = np.stack([np.interp(t, self.knots, pts[:, i]) for i in range(3)], 1)
        else:
            from scipy.interpolate import PchipInterpolator, CubicSpline
            C = (CubicSpline(self.knots, pts) if len(pts) > 2 else None)(t)
        d = unit(np.gradient(C, axis=0)); up = np.array(up, float)
        s = unit(np.cross(d[0], up)); S = []
        for k in range(n):
            s = unit(s - d[k] * s.dot(d[k])); S.append(s)
        self.t, self.C, self.D, self.S = t, C, d, np.array(S)
        self.U = np.cross(self.S, self.D); self.length = np.linalg.norm(np.diff(C, axis=0), axis=1).sum()
    def at(self, t):
        f = lambda A: np.stack([np.interp(t, self.t, A[:, i]) for i in range(3)], -1)
        # keep going in a straight line past the ends
        over = np.where(t < 0, t, np.where(t > 1, t - 1, 0))[..., None] * self.length
        D = f(self.D); return f(self.C) + D * over, D, f(self.S), f(self.U)


# ------------------------------------------------------------------------------------------ shapes
# each returns fn(u, v) -> points, plus knot helpers; angle 0 is +side, 0.25 is up
def sweep(path, profile, rx=1.0, ry=1.0, xs=None):
    """A tube along path. profile = [(t, r)...]: v follows this outline (t along the path, r radius), so an
    outline may double back to make a thick lip. xs(ang, t) multiplies the radius round the section."""
    pr = np.array(profile, float)
    q = np.c_[pr[:, 0] * path.length, pr[:, 1]]
    L = np.r_[0, np.cumsum(np.maximum(np.linalg.norm(np.diff(q, axis=0), axis=1), 1e-5))]; kv = L / L[-1]
    def fn(u, v):
        t = np.interp(v, kv, pr[:, 0]); r = np.interp(v, kv, pr[:, 1]); a = 2 * np.pi * u
        C, D, S, U = path.at(t)
        m = xs(a, t) if xs else 1.0
        fx = rx(t) if callable(rx) else rx; fy = ry(t) if callable(ry) else ry
        return C + S * (r * m * np.cos(a) * fx)[..., None] + U * (r * m * np.sin(a) * fy)[..., None]
    fn.kv = kv; fn.t_of = lambda v: np.interp(v, kv, pr[:, 0]); fn.length = L[-1]
    return fn

def sleeve(path, body, t0, t1, lip=0.012, depth=0.05, **kw):
    """A stiff armour tube with thick open-looking ends: the outline curls over a rounded lip and runs back
    inside, so soft flesh can come out of it at a joint. body = [(t, r)...] between t0 and t1."""
    L = path.length; lt = lip / L; dt = depth / L
    b = [(t0 + (t1 - t0) * t, r) for t, r in body]; r0, r1 = b[0][1], b[-1][1]
    R = lambda t: float(np.interp(t, [x for x, _ in b], [y for _, y in b])) - lip          # keep the lining inside a flared wall
    i0, i1 = min(r0 - 2 * lip, R(t0 + dt)), min(r1 - 2 * lip, R(t1 - dt))
    pr = [(t0 + dt, 0), (t0 + dt, i0), (t0 + lt * .3, r0 - 1.7 * lip), (t0 - lt * .3, r0 - lip), (t0, r0 - .25 * lip), (t0 + lt, r0)]
    pr += b[1:-1]
    pr += [(t1 - lt, r1), (t1, r1 - .25 * lip), (t1 + lt * .3, r1 - lip), (t1 - lt * .3, r1 - 1.7 * lip), (t1 - dt, i1), (t1 - dt, 0)]
    return sweep(path, pr, **kw)

def slab(Q, thick, share=0.72, width=None, edge=0.05, edge_s=0.05):
    """A thick plate. Q(s, t) -> (point, normal) is its middle surface, s along (0..1), t across (0..1).
    u goes over the outer face (share of the texture) and back along the inside; the rim is rounded."""
    def fn(u, v):
        u = np.asarray(u, float); uu = np.mod(u, 1.0); uu = np.where((u == 1.0), 1.0, uu)
        out = uu <= share
        t = np.where(out, uu / share, 1 - (uu - share) / (1 - share))
        p, n = Q(v, t)
        rnd = lambda x, w: np.sqrt(np.maximum(0, 1 - (1 - clamp(x / w)) ** 2))
        th = thick(v, t) if callable(thick) else thick
        k = rnd(np.minimum(t, 1 - t), edge) * rnd(np.minimum(v, 1 - v), edge_s)
        return p + n * (np.where(out, 0.5, -0.5) * th * k)[..., None]
    fn.share = share
    return fn

def plate_normal(P, s, t, e=4e-3):
    """Normal of a middle surface P(s, t), worked out from the surface itself."""
    s = clamp(s, e, 1 - e); t = clamp(t, e, 1 - e); return unit(np.cross(P(s, t + e) - P(s, t - e), P(s + e, t) - P(s - e, t)))
def skn(f, x):
    """Knots for a spike: x runs base to tip (0..1); the sunk base ring is always kept."""
    b = f.kv[1]; return np.unique(np.r_[0, b, b + (1 - b) * np.asarray(x, float), 1])
def slab_us(n, share=0.72, edge=0.05, inner=4):
    a = np.r_[0, edge * .12, edge * .5, np.linspace(edge, 1 - edge, max(2, n - 5)), 1 - edge * .5, 1 - edge * .12, 1]
    b = np.linspace(0, 1, inner + 1)[1:]
    return np.r_[a * share, share + b * (1 - share)]
def slab_vs(n, edge=0.05, extra=()):
    a = np.r_[0, edge * .12, edge * .5, np.linspace(edge, 1 - edge, max(2, n - 5)), 1 - edge * .5, 1 - edge * .12, 1]
    return np.unique(np.r_[a, extra]) if len(extra) else a

def spike(base, tip, r, bend=(0, 0, 0), flat=1.0, up=(0, 0, 1), tip_r=0.0015, sink=0.0, power=0.85, xs=None, n=9, flare=0.0, pts=None):
    """A curved horn, claw or thorn, base to tip, with a sunk base. pts gives the whole path instead."""
    if pts is None:
        base, tip, bend = map(lambda a: np.array(a, float), (base, tip, bend)); L = np.linalg.norm(tip - base)
        ts = np.linspace(0, 1, 7)
        pts = [base + (tip - base) * t + bend * L * np.sin(np.pi * t) * (1 - .3 * t) for t in ts]
    p = Path(pts, up)
    s = sink / p.length
    pr = [(-s, 0)] + [(t if t > 0 else -s, (r - tip_r) * (1 - t) ** power + tip_r + flare * np.exp(-t * 14)) for t in np.linspace(0, .97, n)] + [(1, 0)]
    f = sweep(p, pr, ry=flat, xs=xs); f.path = p
    return f


# ---------------------------------------------------------------------------------------- creature
class Part:
    def __init__(s, name, fn, lods, mat, weight, dens=1.0, feat=None, inst=None, w_px=None):
        s.name, s.fn, s.lods, s.mat, s.weight, s.dens, s.feat = name, fn, lods, mat, weight, dens, feat
        s.inst = inst or [(fn, weight)]        # small repeated thorns share one patch of texture

def grid_eval(fn, us, vs):
    U, W = np.meshgrid(us, vs); return fn(U, W)

def normals(fn, U, W, e=2e-3):
    """Unit normal, dP/du, dP/dv of the smooth surface (safe at closed tips)."""
    W = clamp(W, 1.5 * e, 1 - 1.5 * e)
    du = fn(np.mod(U + e, 1.0), W) - fn(np.mod(U - e, 1.0), W); dv = fn(U, W + e) - fn(U, W - e)
    return unit(np.cross(du, dv)), du / (2 * e), dv / (2 * e)

class Creature:
    def __init__(s, name, rig_glb):
        s.name = name; s.parts = []; s.rig = read_glb(rig_glb)
        j = s.rig[0]; s.joints = [j['nodes'][i]['name'] for i in j['skins'][0]['joints']]
    def add(s, name, fn, lods, mat, weight, **kw):
        """lods: four entries (us, vs) or (nu, nv) or None; a third item is a stand-in shape for that level. weight: a bone name or fn(points)->{bone: array}."""
        s.parts.append(Part(name, fn, lods, mat, weight, **kw)); return s.parts[-1]

    # ---- mesh of one level
    def knots(s, p, l):
        e = p.lods[l]
        if e is None: return None
        a, b = e[:2]
        us = np.linspace(0, 1, a + 1) if np.isscalar(a) else np.array(a)
        vs = np.linspace(0, 1, b + 1) if np.isscalar(b) else np.array(b)
        return us, vs
    def mesh_part(s, p, l, fn, weight):
        k = s.knots(p, l)
        if k is None: return None
        if len(p.lods[l]) > 2: fn = p.lods[l][2]        # a simpler stand-in shape at this level
        if len(p.lods[l]) > 3: weight = p.lods[l][3]    # with its own weights
        us, vs = k; U, W = np.meshgrid(us, vs)
        P = fn(U, W); Un, Wn, sh = U, W, getattr(fn, 'share', None)
        if sh and l >= 2:                       # far plates have no knots for their rounded rims: shade them as flat plates
            o = U <= sh; t = clamp(np.where(o, U / sh, (U - sh) / (1 - sh)), .06, .94); Un = np.where(o, t * sh, sh + t * (1 - sh)); Wn = clamp(W, .12, .88)
        N, du, dv = normals(fn, Un, Wn)
        for r in (0, -1):                       # closed tips: one normal for the whole ring
            if np.ptp(P[r], axis=0).max() < 1e-6:
                n = unit(N[r].mean(0)); N[r] = n if np.linalg.norm(N[r].mean(0)) > .05 else N[r]
        nu, nv = len(us), len(vs); i = np.arange(nv * nu).reshape(nv, nu)
        a, b, c, d = i[:-1, :-1], i[:-1, 1:], i[1:, 1:], i[1:, :-1]
        T = np.stack([np.stack([a, b, c], -1), np.stack([a, c, d], -1)], 2)
        if sh and (l or sh == .5):                # cut a plate's lining along the same diagonals as its outer face, or twisted far plates cross themselves
            k = us[:-1] >= sh - 1e-6; T[:, k] = np.stack([np.stack([a, b, d], -1), np.stack([b, c, d], -1)], 2)[:, k]
        T = T.reshape(-1, 3)
        F = P.reshape(-1, 3); ar = np.linalg.norm(np.cross(F[T[:, 1]] - F[T[:, 0]], F[T[:, 2]] - F[T[:, 0]]), axis=1)
        T = T[ar > 1e-10]
        if getattr(p.fn, 'share', None):        # a plate's outer and inner faces have different points along its two ends: stitch them
            m = int(np.argmin(np.abs(us - p.fn.share))); A = np.arange(m + 1); B = np.r_[0, np.arange(nu - 1, m - 1, -1)]; B[0] = nu - 1
            for r, rev in ((0, True), (nv - 1, False)):
                x = tuple(z / z[-1] for z in (us[A], (1 - us[B]) + 1e-9)); a, b, st = 0, 0, []
                while a < len(A) - 1 or b < len(B) - 1:
                    if b == len(B) - 1 or (a < len(A) - 1 and x[0][a + 1] <= x[1][b + 1]): st.append((A[a], A[a + 1], B[b])); a += 1
                    else: st.append((A[a], B[b + 1], B[b])); b += 1
                st = np.array([q for q in st if len(set(q)) == 3]) + r * nu; T = np.r_[T, st[:, ::-1] if rev else st]
        q = F[T] - F.mean(0); vol = np.einsum('ij,ij->i', q[:, 0], np.cross(q[:, 1], q[:, 2])).sum()
        sg = 1.0
        if vol < 0: T = T[:, ::-1]; sg = -1.0
        N = N * sg
        # at coarse levels a normal may disagree with its faces; keep it on the right side
        x0, y0, w, h = p.rect
        tu = unit(du - N * (du * N).sum(-1, keepdims=True))
        w4 = np.sign(np.einsum('...i,...i->...', np.cross(N, tu), -dv)); w4[w4 == 0] = 1
        w4 = np.full_like(w4, np.median(w4))
        uv = np.stack([(x0 + U * w) / s.size, (y0 + W * h) / s.size], -1)
        n = nu * nv; J = np.zeros((n, 4), np.uint8); WT = np.zeros((n, 4), np.float32)
        ws = {weight: np.ones(n)} if isinstance(weight, str) else weight(F)
        M = np.stack([np.broadcast_to(x, n) for x in ws.values()], 1); ids = np.array([s.joints.index(b) for b in ws])
        o = np.argsort(-M, 1)[:, :4]; m = np.take_along_axis(M, o, 1); m = m / m.sum(1, keepdims=True)
        J[:, :o.shape[1]] = np.where(m > 0, ids[o], 0); WT[:, :o.shape[1]] = m
        return dict(P=F, N=N.reshape(-1, 3), T=np.c_[tu.reshape(-1, 3), w4.reshape(-1)], uv=uv.reshape(-1, 2), J=J, W=WT, F=T, sg=sg, us=us, vs=vs)
    def mesh(s, l):
        out = []; n = 0
        for p in s.parts:
            for fn, w in p.inst:
                m = s.mesh_part(p, l, fn, w)
                if m is None: continue
                m['F'] = m['F'] + n; n += len(m['P']); m['name'] = p.name; out.append(m)
        return out

    # ---- texture layout
    def layout(s, size, pad=5):
        import rectpack
        s.size = size; dims = []
        for p in s.parts:
            P = grid_eval(p.fn, np.linspace(0, 1, 49), np.linspace(0, 1, 49))
            w = np.linalg.norm(np.diff(P, axis=1), axis=2).sum(1); h = np.linalg.norm(np.diff(P, axis=0), axis=2).sum(0)
            dims.append((np.percentile(w, 80) * p.dens, np.percentile(h, 60) * p.dens))
        lo, hi, best = 50, 4000, None
        for _ in range(16):
            k = (lo + hi) / 2; r = [(max(10, int(w * k)), max(10, int(h * k))) for w, h in dims]
            pk = rectpack.newPacker(rotation=False, pack_algo=rectpack.MaxRectsBssf, sort_algo=rectpack.SORT_LSIDE)
            for i, (w, h) in enumerate(r): pk.add_rect(w + 2 * pad, h + 2 * pad, i)
            pk.add_bin(size, size); pk.pack()
            if len(pk) and len(pk[0]) == len(r): lo = k; best = (k, [(x + pad, y + pad, w - 2 * pad, h - 2 * pad, i) for _, x, y, w, h, i in pk.rect_list()])
            else: hi = k
        for x, y, w, h, i in best[1]: s.parts[i].rect = (x, y, w, h)
        s.pad = pad; print('texels per metre', round(best[0]), 'fill %.2f' % (sum(r[2] * r[3] for r in best[1]) / size ** 2))

    # ---- textures
    def bake(s, ss=1, rays=48):
        sz = s.size
        maps = dict(albedo=np.zeros((sz, sz, 3), np.float32), normal=np.zeros((sz, sz, 3), np.float32), orm=np.zeros((sz, sz, 3), np.float32),
                    team=np.zeros((sz, sz), np.float32), emissive=np.zeros((sz, sz, 3), np.float32))
        maps['normal'][...] = (.5, .5, 1); maps['orm'][...] = (1, .5, 0); maps['albedo'][...] = .08
        import trimesh
        from trimesh.ray.ray_pyembree import RayMeshIntersector
        ms = s.mesh(0); vv = np.concatenate([m['P'] for m in ms]); ff = np.concatenate([m['F'] for m in ms])
        ray = RayMeshIntersector(trimesh.Trimesh(vv, ff, process=False))
        def one(p):
            x0, y0, w, h = p.rect; pd = s.pad
            X = (np.arange(-pd * ss, (w + pd) * ss) + .5) / (w * ss); Y = (np.arange(-pd * ss, (h + pd) * ss) + .5) / (h * ss)
            U, W = np.meshgrid(np.mod(X, 1.0), clamp(Y, 1e-4, 1 - 1e-4))
            B = p.fn(U, W); lo = s.mesh_part(p, 0, p.fn, p.weight); sg = lo['sg']
            N = normals(p.fn, U, W)[0] * sg
            c = Ctx(p, U, W, B, N); r = p.mat(c)
            H = B + N * r['h'][..., None]
            dx = np.gradient(H, axis=1); dy = np.gradient(H, axis=0)
            nh = np.cross(dx, dy) * sg; ln = np.linalg.norm(nh, axis=-1, keepdims=True)
            nh = np.where(ln > 1e-13, nh / np.maximum(ln, 1e-20), N)
            ok = (nh * N).sum(-1, keepdims=True); nh = np.where(ok > .15, nh, unit(nh + N * (.4 - np.minimum(ok, .15))))
            # near a closed tip the texels crowd together: fall back to the smooth normal there
            tight = np.linalg.norm(dx, axis=-1); med = np.median(tight); k = smooth(.02, .12, tight / med)[..., None]
            nh = unit(nh * k + N * (1 - k))
            LN, LT, LW = bary(lo, U, W)
            LN = unit(LN); LT = unit(LT - LN * (LT * LN).sum(-1, keepdims=True)); LB = np.cross(LN, LT) * LW
            tn = np.stack([(nh * LT).sum(-1), (nh * LB).sum(-1), (nh * LN).sum(-1)], -1)
            tn[..., 2] = np.maximum(tn[..., 2], .08)
            # occlusion: rays against the whole creature, plus the relief's own hollows
            st = max(1, 4 * ss); a0 = s.occlusion(ray, B[::st, ::st], N[::st, ::st], rays)
            a0 = ndimage.gaussian_filter(a0, .8, mode='nearest')
            gy = np.arange(B.shape[0]) / st; gx = np.arange(B.shape[1]) / st
            ao = ndimage.map_coordinates(a0, np.meshgrid(gy, gx, indexing='ij'), order=1, mode='nearest')
            hb = r['h']; cav = hb - ndimage.gaussian_filter(hb, 5 * ss, mode='nearest')
            micro = clamp(1 + cav / .004, .45, 1.0)
            r['occ'] = ao * micro; alb = r['col'] * mix(np.array([.62, .52, .5]), np.ones(3), clamp(ao * 1.25))
            D = lambda A: A if ss == 1 else A.reshape(A.shape[0] // ss, ss, A.shape[1] // ss, ss, -1).mean((1, 3)).squeeze()
            sl = (slice(y0 - pd, y0 + h + pd), slice(x0 - pd, x0 + w + pd))
            return sl, D(alb), unit(D(tn)), D(np.stack([r['occ'], r['rough'], r['metal']], -1)), D(r['team']), D(r['emis'])
        with ThreadPoolExecutor(4) as ex:
            for sl, a, n, o, t, e in ex.map(one, s.parts):
                maps['albedo'][sl] = a; maps['normal'][sl] = n * .5 + .5; maps['orm'][sl] = clamp(o); maps['team'][sl] = t; maps['emissive'][sl] = e
        return maps
    def occlusion(s, ray, P, N, n):
        sh = P.shape[:2]; P = P.reshape(-1, 3); N = N.reshape(-1, 3); rng = np.random.default_rng(3); hit = np.zeros(len(P))
        for i in range(n):
            d = unit(N + unit(rng.normal(size=P.shape)) * .98); hit += s.any_hit(ray, P + N * .004, d)
        return (1 - hit / n).reshape(sh)
    def any_hit(s, ray, o, d, far=.6):
        i = ray._scene.run(o.astype(np.float32), (d * far).astype(np.float32), query='OCCLUDED') if hasattr(ray, '_scene') else ray.intersects_any(o, d)
        return np.asarray(i) != -1 if np.asarray(i).dtype != bool else i

    def back_faces(s, l, n=300000):
        """Looks at the creature from all round and lists the parts whose inside shows (holes, flipped
        faces): {part: share of all the rays that hit}. Should be empty or a few in a hundred thousand."""
        import trimesh
        from trimesh.ray.ray_pyembree import RayMeshIntersector
        ms = s.mesh(l); vv = np.concatenate([m['P'] for m in ms]); ff = np.concatenate([m['F'] for m in ms]); own = np.concatenate([[m['name']] * len(m['F']) for m in ms])
        t = trimesh.Trimesh(vv, ff, process=False); rng = np.random.default_rng(0); d = -unit(rng.normal(size=(n, 3))); c = (vv.max(0) + vv.min(0)) / 2
        R = np.linalg.norm(vv.max(0) - vv.min(0)) / 2; o = c - d * R * 3 + unit(np.cross(d, rng.normal(size=(n, 3)))) * (.8 * R * np.sqrt(rng.random(n)))[:, None]
        h = RayMeshIntersector(t).intersects_first(o, d); g = h >= 0; b = np.einsum('ij,ij->i', np.cross(vv[ff[h, 1]] - vv[ff[h, 0]], vv[ff[h, 2]] - vv[ff[h, 0]]), d) > 0
        names, k = np.unique(own[h[g & b]], return_counts=True); return {a: round(float(x) / g.sum(), 6) for a, x in zip(names, k)}

    # ---- write everything
    def build(s, out, size=2048, ss=1, rays=48, textures=True):
        from PIL import Image
        os.makedirs(out, exist_ok=True); t0 = time.time(); s.layout(size); tri = []
        for l in range(4):
            ms = s.mesh(l); tri.append(sum(len(m['F']) for m in ms))
            write_glb(s, ms, f'{out}/{s.name}_lod{l}.glb', clips=l == 0)
        print('triangles', tri)
        if textures:
            m = s.bake(ss, rays); im = lambda a: Image.fromarray((clamp(a) * 255 + .5).astype(np.uint8))
            im(to_srgb(m['albedo'])).save(f'{out}/albedo.png'); im(m['normal']).save(f'{out}/normal.png'); im(m['orm']).save(f'{out}/orm.png')
            im(m['team']).save(f'{out}/team.png'); im(to_srgb(m['emissive'])).save(f'{out}/emissive.png')
        print('built in %.0f s' % (time.time() - t0)); return tri

def bary(lo, U, W):
    """The level-0 mesh's own normal and tangent, spread over its triangles as a renderer would."""
    us, vs = lo['us'], lo['vs']; nu = len(us)
    i = clamp(np.searchsorted(us, U, 'right') - 1, 0, nu - 2).astype(int); j = clamp(np.searchsorted(vs, W, 'right') - 1, 0, len(vs) - 2).astype(int)
    a = ((U - us[i]) / (us[i + 1] - us[i]))[..., None]; b = ((W - vs[j]) / (vs[j + 1] - vs[j]))[..., None]
    A, B, C, D = j * nu + i, j * nu + i + 1, (j + 1) * nu + i + 1, (j + 1) * nu + i
    def f(X):
        up = X[A] * (1 - a) + X[B] * (a - b) + X[C] * b; dn = X[A] * (1 - b) + X[C] * a + X[D] * (b - a)
        return np.where(a >= b, up, dn)
    return f(lo['N']), f(lo['T'][:, :3]), lo['T'][0, 3]


# ------------------------------------------------------------------------------------------- glb
def read_glb(path):
    b = open(path, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; j = json.loads(b[20:20 + n])
    return j, b[20 + n + 8:]
def yup(a): return np.stack([a[..., 0], a[..., 2], -a[..., 1]], -1)
def write_glb(s, ms, path, clips=True):
    """The mesh on the old file's nodes, skin and clips, which are copied unchanged."""
    j0, bin0 = s.rig; j = json.loads(json.dumps(j0)); acc, views, blob = [], [], bytearray()
    def view(data, target=None):
        while len(blob) % 4: blob.append(0)
        v = {'buffer': 0, 'byteOffset': len(blob), 'byteLength': len(data)}
        if target: v['target'] = target
        blob.extend(data); views.append(v); return len(views) - 1
    def add(a, typ, ct, target, mm=False):
        d = {'bufferView': view(a.tobytes(), target), 'componentType': ct, 'count': len(a) if typ != 'SCALAR' else a.size, 'type': typ}
        if mm: d['min'] = a.min(0).tolist(); d['max'] = a.max(0).tolist()
        acc.append(d); return len(acc) - 1
    remap = {}
    def old(i):
        if i not in remap:
            a = dict(j0['accessors'][i]); v = j0['bufferViews'][a['bufferView']]; o = v.get('byteOffset', 0)
            a['bufferView'] = view(bin0[o:o + v['byteLength']]); acc.append(a); remap[i] = len(acc) - 1
        return remap[i]
    c = lambda k: np.concatenate([m[k] for m in ms])
    P, N, T = c('P'), c('N'), c('T'); F = c('F')
    used = np.unique(F); rm = np.zeros(len(P), int); rm[used] = np.arange(len(used)); F = rm[F]
    W = c('W')[used]; W = W / W.sum(1, keepdims=True)
    at = {'POSITION': add(yup(P[used]).astype('<f4'), 'VEC3', 5126, 34962, True), 'NORMAL': add(yup(unit(N[used])).astype('<f4'), 'VEC3', 5126, 34962),
          'TANGENT': add(np.c_[yup(unit(T[used, :3])), T[used, 3]].astype('<f4'), 'VEC4', 5126, 34962), 'TEXCOORD_0': add(c('uv')[used].astype('<f4'), 'VEC2', 5126, 34962),
          'JOINTS_0': add(c('J')[used].astype('u1'), 'VEC4', 5121, 34962), 'WEIGHTS_0': add(W.astype('<f4'), 'VEC4', 5126, 34962)}
    ix = add(F.reshape(-1).astype('<u2' if len(used) < 65536 else '<u4'), 'SCALAR', 5123 if len(used) < 65536 else 5125, 34963)
    j['meshes'] = [{'name': s.name, 'primitives': [{'attributes': at, 'indices': ix, 'material': 0}]}]
    tex = [f'{k}.png' for k in ('albedo', 'normal', 'orm', 'emissive')]
    j['images'] = [{'uri': t} for t in tex]; j['samplers'] = [{}]; j['textures'] = [{'source': i, 'sampler': 0} for i in range(4)]
    j['materials'] = [{'name': s.name, 'pbrMetallicRoughness': {'baseColorTexture': {'index': 0}, 'metallicRoughnessTexture': {'index': 2}},
                       'normalTexture': {'index': 1}, 'occlusionTexture': {'index': 2}, 'emissiveTexture': {'index': 3}, 'emissiveFactor': [1, 1, 1]}]
    for sk in j['skins']: sk['inverseBindMatrices'] = old(sk['inverseBindMatrices'])
    if not clips: j.pop('animations', None)          # the importer reads clips from level 0 only
    for a in j.get('animations', []):
        for sm in a['samplers']: sm['input'] = old(sm['input']); sm['output'] = old(sm['output'])
    j['accessors'], j['bufferViews'] = acc, views
    while len(blob) % 4: blob.append(0)
    j['buffers'] = [{'byteLength': len(blob)}]; js = json.dumps(j, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4)
    with open(path, 'wb') as f:
        f.write(struct.pack('<III', 0x46546C67, 2, 28 + len(js) + len(blob)) + struct.pack('<II', len(js), 0x4E4F534A) + js + struct.pack('<II', len(blob), 0x004E4942) + bytes(blob))


# -------------------------------------------------------------------------------------- materials
class Ctx:
    """What a material sees: texture coordinates, rest-pose points and normals, and the part's own
    features (feat(u, v) -> dict, such as the distance in metres to the plate's edge)."""
    def __init__(s, p, u, v, P, N):
        s.part, s.u, s.v, s.P, s.N = p, u, v, P, N; s.f = p.feat(u, v) if p.feat else {}
        s.zero = np.zeros(u.shape)
    def get(s, k, d=0.0): return np.broadcast_to(np.asarray(s.f.get(k, d), float), s.u.shape)

def out(c, h, col, rough, metal=0.0, team=0.0, emis=None):
    b = lambda x: np.broadcast_to(np.asarray(x, float), c.u.shape)
    return dict(h=b(h), col=col, rough=clamp(b(rough), .05, 1), metal=b(metal), team=clamp(b(team)), emis=np.zeros(c.u.shape + (3,)) if emis is None else emis)

_SCAN = {}
def scan(P, N, name, tile):
    """Height of a scanned CC0 surface (ambientCG), laid on from three sides; -1..1."""
    if name not in _SCAN:
        from PIL import Image
        d = os.environ.get('SCAN_DIR', '/mnt/project-files/assets-src/detail-ultra-sets')
        a = np.asarray(Image.open(f'{d}/ambientcg_{name}/{name}_1K-JPG_Displacement.jpg').convert('L'), np.float32)
        a = a - ndimage.gaussian_filter(a, 60, mode='wrap'); _SCAN[name] = a / (3 * a.std())
    a = _SCAN[name]; w = np.abs(N) ** 4; w = w / np.maximum(w.sum(-1, keepdims=True), EPS); o = 0
    for k, (i, j) in enumerate(((1, 2), (0, 2), (0, 1))):
        o = o + w[..., k] * ndimage.map_coordinates(a, [P[..., i] / tile * 1024 + 313 * k, P[..., j] / tile * 1024], order=1, mode='grid-wrap')
    return clamp(o, -1.5, 1.5)

MAHOGANY = ('#31170f', '#643220'); BLACKENED = ('#1f110d', '#51291a'); AMBER = ('#6d3410', '#bd7a2c'); FLESH = ('#5b2c40', '#c98084')
def chitin(tone=MAHOGANY, edge=AMBER, pit=.017, pit_h=.0012, rim=.03, grain=(1, 1, 1), team=None, mud=0.35, wear=1.0, ribs=None, dark=1.0):
    """Wet beetle shell. Colour: mottled deep brown, going amber and see-through where the plate thins to its
    edge, rubbed pale on the last millimetres. Relief: pits, pores, growth lines, fine scratches, a scanned
    leather grain. team(c) -> 0..1 lays worn team lacquer over it."""
    def m(c):
        P, N = c.P, c.N; e = c.get('edge', 1.0)
        n1 = noise(P, 5, 1, 4); n2 = noise(P, 22, 2, 3); n3 = noise(P, 90, 3, 3); fib = noise(P, 60, 4, 3, stretch=grain)
        sc = scan(P, N, 'Leather030', .22)
        d, i = cells(P, pit, 5); k = smooth(.0, .5, n1 * .5 + n2 * .4 + .45)        # pits come and go
        rad = pit * (.16 + .12 * np.random.default_rng(1).random(i.max() + 1)[i[..., 0]]); pitm = (1 - smooth(rad * .4, rad * 1.25, d[..., 0])) * k * smooth(.002, .012, e)
        ringm = np.exp(-((d[..., 0] - rad * 1.5) / (rad * .45)) ** 2) * k
        h = n2 * .0011 + n3 * .00028 + fib * .0004 + sc * .00035 - pitm * pit_h + ringm * pit_h * .18
        gl = c.get('growth'); h = h + gl * .0009
        if ribs: h = h + ribs(c)
        col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.42 + n1 * .38 + fib * .18 + n2 * .1)) * dark
        col = col * (1 + .25 * gl)[..., None]
        # a cold oily sheen in patches
        col = mix(col, col * np.array([.55, 1.15, 1.2]) + np.array([.0, .006, .007]), smooth(.15, 1.1, noise(P, 7, 5, 2)) * .5)
        ee = e + (n2 * .40 + n1 * .75 + .12) * rim
        am = 1 - smooth(rim * .05, rim * 1.45, ee)
        acol = mix(srgb(edge[0]), srgb(edge[1]), clamp(.45 + n2 * .35 + n3 * .15 - .3 * smooth(.3 * rim, rim, ee)))
        col = mix(col, acol, am * .9)
        rub = (1 - smooth(.001, .0065, e + n3 * .002 + n2 * .003)) * wear * smooth(-.6, .5, n1 + n2 * .6); col = mix(col, srgb('#dcb27a'), rub * .6)
        chips = smooth(.62, .8, noise(P, 34, 2, 3) + .60 * np.exp(-e / .010) + .25 * noise(P, 6, 4, 2) - .52) * wear * smooth(.0, .01, e + .004); h = h - chips * .0011
        col = mix(col, mix(srgb('#a06a3a'), srgb('#4d2814'), smooth(.0, .9, n3 + .5)), chips * .6)
        # scratches: thin, long, few
        s1 = np.abs(noise(P, 16, 0, 2, stretch=(2.6, .5, .9))); s2 = np.abs(noise(P, 14, 4, 2, stretch=(.5, 2.4, 1.6)))
        scr = (np.maximum(1 - s1 / .022, 0) * smooth(.3, .8, noise(P, 6, 3, 2)) + np.maximum(1 - s2 / .02, 0) * smooth(.35, .9, noise(P, 5, 2, 2))) * wear
        scr = clamp(scr); h = h - scr * .0005; col = mix(col, srgb('#b9855a'), scr * .33)
        col = col * (1 - .55 * pitm)[..., None]
        t = 0.0
        if team is not None:
            t = clamp(team(c)); worn = clamp(smooth(.42, .7, noise(P, 26, 1, 3) * .62 + .8 * rub + .45 * scr + .35 * np.exp(-e / .01)) + chips)
            t = smooth(.38, .62, t * (1 - .85 * worn))
            shade = clamp(.72 + .10 * n1 + .06 * fib + .05 * n2 - .35 * pitm - .15 * scr); col = mix(col, shade[..., None] * np.ones(3) * .86, t)
            h = h + t * .0007
        wet = smooth(-.25, .55, noise(P, 9, 0, 3, stretch=(1.3, 1.3, .55)))
        rough = mix(.34, .13, wet) + .10 * np.abs(n3) + .10 * scr + .22 * chips + .10 * pitm + .08 * rub + .06 * t
        # dirt settles low down and in hollows
        g = clamp(mud * (smooth(.5, .05, P[..., 2]) * .8 + smooth(.1, .9, n1 + n2 * .5) * .35 + .5 * pitm) * (.6 + .5 * n2))
        g = clamp(g + c.get('dirt')); col = mix(col, srgb('#4d3a28') * (1 + .3 * n3)[..., None], g * .65); rough = mix(rough, .78, g * .75); t = t * (1 - .5 * g)
        return out(c, h, col, rough, 0.0, t)
    return m

def flesh(tone=FLESH, fold=70, amp=.0035, along='v', wet=1.0):
    """Soft joint flesh: ring folds, swollen between them, veins, a slick of slime."""
    def m(c):
        P, N = c.P, c.N; n1 = noise(P, 8, 2, 3); n2 = noise(P, 34, 3, 3); n3 = noise(P, 130, 1, 2)
        s = c.get('len', 1.0) * c.v
        ph = s * fold * 2 * np.pi / 2 + n1 * 1.5 + n2 * .6; w = np.abs(np.sin(ph)) ** .6      # sharp valleys, fat folds
        d, i = cells(P, .012, 8); gran = 1 - smooth(.0, .008, d[..., 0])
        h = amp * (w - .6) * (.75 + .4 * n1) + n2 * .0009 + gran * .0006 + scan(P, N, 'Leather030', .14) * .0004
        col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.15 + .62 * w + .28 * n1 + .1 * n2))
        ve = np.maximum(1 - np.abs(noise(P, 13, 4, 3)) / .07, 0) * smooth(-.2, .5, n1 + .2)
        col = mix(col, srgb('#3a2147'), ve * .55); h = h + ve * .0008
        col = mix(col, srgb('#e3b89a'), gran * .22 * w)
        rough = mix(.42, .16, clamp(wet * smooth(-.5, .5, noise(P, 12, 5, 2)))) + .08 * np.abs(n3)
        return out(c, h, col, rough)
    return m

def horn_mat(lo='#5a2a0d', hi='#bf7c30', tip='#2a150c', ridge=0.0014, rings=26, tip_at=.72, base_at=.22):
    """Horn: long fibres and uneven growth rings, honey-coloured, dark and polished to the tip, with gouges."""
    def m(c):
        P, N = c.P, c.N; t = c.get('t'); n1 = noise(P, 7, 0, 3); n2 = noise(P, 30, 1, 3); n3 = noise(P, 110, 2, 2)
        fib = noise(np.stack([np.cos(2 * np.pi * c.u) * 2, np.sin(2 * np.pi * c.u) * 2, t * .45], -1), 3.2, 3, 4)
        rg = np.sin((t + .0025 * fib + .006 * n1) * rings * 2 * np.pi * (1 + .25 * t)); rg = np.sign(rg) * np.abs(rg) ** .7 * (1 - smooth(.35, .85, t)) * clamp(.55 + .8 * n1)
        d, i = cells(P, .05, 11); g = np.maximum(1 - np.abs(noise(P, 11, 5, 2, stretch=(1.8, .8, .8))) / .03, 0) * smooth(.2, .8, noise(P, 5, 1, 2))
        h = rg * ridge + fib * .0011 + n2 * .0005 + n3 * .0002 - g * .0016
        col = mix(srgb(lo), srgb(hi), clamp(.42 + .20 * fib + .30 * n1 - .07 * rg)); dk = smooth(tip_at - .25, tip_at + .2, t + .06 * fib)
        col = mix(col, srgb(tip), dk * .85); base = 1 - smooth(base_at * .35, base_at, t + .05 * n1 + .03 * fib); col = mix(col, srgb('#3b1b10'), base * .85)
        col = mix(col, srgb('#efd0a0'), clamp(g * .5 + .35 * smooth(.92, 1, t)))
        rough = .26 + .10 * n1 + .12 * g + .06 * np.abs(n3) - .08 * dk + .06 * clamp(-rg)
        return out(c, h, col, rough)
    return m

def eye_mat(glow='#a8e05a', cell=.0060):
    """A compound eye: small domed facets, dark, with the Brood's lime light deep inside."""
    def m(c):
        d, i = cells(c.P, cell, 21); f = 1 - (d[..., 0] / cell) ** 2; ed = smooth(.0, .0016, d[..., 1] - d[..., 0])
        n = noise(c.P, 14, 2, 2); r = np.random.default_rng(4).random(i.max() + 1)[i[..., 0]]
        lit = clamp(.55 + .35 * n + .3 * (r - .5)) * ed; g = srgb(glow)
        col = mix(srgb('#0c1206'), g * .45, lit * .6); return out(c, f * .0014, col, .09 + .12 * (1 - ed), emis=(lit ** 1.6 * .8)[..., None] * g)
    return m


# ------------------------------------------------------------------------------------------- clips
def qmul(a, b):
    ax, ay, az, aw = np.moveaxis(a, -1, 0); bx, by, bz, bw = np.moveaxis(b, -1, 0)
    return np.stack([aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx, aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz], -1)
def qmat(q):
    x, y, z, w = q; return np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)], [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)], [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])
class Clips:
    """Reads and edits the clips of a rig (as read_glb gives it), in the glb's own axes."""
    def __init__(s, rig):
        s.j, b = rig; s.bin = bytearray(b); s.parent = {c: i for i, n in enumerate(s.j['nodes']) for c in n.get('children', [])}
        s.name = {n.get('name'): i for i, n in enumerate(s.j['nodes'])}
    def arr(s, i):
        a = s.j['accessors'][i]; v = s.j['bufferViews'][a['bufferView']]; k = {'SCALAR': 1, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}[a['type']]
        assert a['componentType'] == 5126 and not v.get('byteStride')
        return np.frombuffer(s.bin, '<f4', a['count'] * k, v.get('byteOffset', 0) + a.get('byteOffset', 0)).reshape(-1, k) if k > 1 else np.frombuffer(s.bin, '<f4', a['count'], v.get('byteOffset', 0) + a.get('byteOffset', 0))
    def track(s, clip, bone, path):
        a = next(x for x in s.j['animations'] if x['name'] == clip); c = next(c for c in a['channels'] if c['target']['node'] == s.name[bone] and c['target']['path'] == path)
        return s.arr(a['samplers'][c['sampler']]['output'])          # writable: changes go into the rig
    def full(s, clip, bone, path, like):
        """Gives a still track (two keys) as many keys as the bone `like` has. Call before any track()."""
        a = next(x for x in s.j['animations'] if x['name'] == clip); ch = lambda b, p: next(c for c in a['channels'] if c['target']['node'] == s.name[b] and c['target']['path'] == p)
        t0 = s.arr(a['samplers'][ch(like, 'rotation')['sampler']]['input']); sm = a['samplers'][ch(bone, path)['sampler']]; t, o = s.arr(sm['input']), s.arr(sm['output'])
        if len(t) == len(t0): return
        new = np.stack([np.interp(t0, t, o[:, i]) for i in range(o.shape[1])], 1).astype('<f4').tobytes()
        s.bin = bytearray(bytes(s.bin) + b'\0' * (-len(s.bin) % 4)); s.j['bufferViews'].append({'buffer': 0, 'byteOffset': len(s.bin), 'byteLength': len(new)}); s.bin = bytearray(bytes(s.bin) + new)
        s.j['accessors'].append({'bufferView': len(s.j['bufferViews']) - 1, 'componentType': 5126, 'count': len(t0), 'type': 'VEC4' if o.shape[1] == 4 else 'VEC3'})
        a['samplers'].append({'input': a['samplers'][ch(like, 'rotation')['sampler']]['input'], 'output': len(s.j['accessors']) - 1, 'interpolation': 'LINEAR'}); ch(bone, path)['sampler'] = len(a['samplers']) - 1
    def pose(s, clip, f):
        """World matrix of every node at key f of a clip."""
        T = {i: [np.array(n.get('translation', (0, 0, 0)), float), np.array(n.get('rotation', (0, 0, 0, 1)), float), np.array(n.get('scale', (1, 1, 1)), float)] for i, n in enumerate(s.j['nodes'])}
        a = next(x for x in s.j['animations'] if x['name'] == clip)
        for c in a['channels']:
            o = s.arr(a['samplers'][c['sampler']]['output']); T[c['target']['node']][('translation', 'rotation', 'scale').index(c['target']['path'])] = o[min(f, len(o) - 1)].astype(float)
        W = {}
        def w(i):
            if i not in W:
                m = np.eye(4); m[:3, :3] = qmat(T[i][1]) * T[i][2]; m[:3, 3] = T[i][0]; W[i] = w(s.parent[i]) @ m if i in s.parent else m
            return W[i]
        for i in T: w(i)
        return W
    def skin(s, ms, clip, f):
        """The mesh pieces' points (glb axes) at key f of a clip."""
        sk = s.j['skins'][0]; ib = s.arr(sk['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1).astype(float); W = s.pose(clip, f)
        M = np.stack([W[n] @ ib[i] for i, n in enumerate(sk['joints'])]); P = yup(np.concatenate([m['P'] for m in ms])); J = np.concatenate([m['J'] for m in ms]); w = np.concatenate([m['W'] for m in ms])
        return np.einsum('nk,nkij,nj->ni', w, M[J, :3], np.c_[P, np.ones(len(P))])
def bend_clip(cr, clip, bend, weight, root='Root'):
    """Turns joints further up (-) or down (+) in one clip: bend={bone: degrees}, weight(t) 0..1 over the clip."""
    c = Clips(cr.rig)
    for b in bend: c.full(clip, b, 'rotation', root)
    cr.rig = (c.j, c.bin)
    for b, d in bend.items():
        h = c.track(clip, b, 'rotation'); a = np.radians(d * weight(np.arange(len(h)) / (len(h) - 1))) / 2; h[:] = qmul(h.astype(float), np.stack([np.sin(a), 0 * a, 0 * a, np.cos(a)], -1))
def lie_down(cr, clip='Die', root='Root', roll=120.0, full=180.0, start=.2, end=.7, rest=None, pitch=0.0, bend={}):
    """A creature that dies by rolling onto its back (full degrees) rolls to `roll` instead and is set down so
    that its lowest point rests on the ground. For horned or spined creatures, which the full roll props up.
    rest: names (beginnings) of the parts
    it comes to lie on; feet caught under them may press into the soil. bend={bone: degrees} lets the head or tail sag up or down as well. Only this clip is touched."""
    c = Clips(cr.rig)
    for b in bend: c.full(clip, b, 'rotation', root)
    cr.rig = (c.j, c.bin); ro = c.track(clip, root, 'rotation'); tr = c.track(clip, root, 'translation'); n = len(ro); t = np.arange(n) / (n - 1); k = smooth(start, end, t)
    a = np.radians((full - roll) * k) / 2; z = np.zeros(n); ro[:] = qmul(np.stack([z, z, np.sin(a), np.cos(a)], -1), ro.astype(float))
    if pitch: a = np.radians(pitch * k) / 2; ro[:] = qmul(np.stack([np.sin(a), z, z, np.cos(a)], -1), ro.astype(float))
    for b, d in bend.items():
        h = c.track(clip, b, 'rotation'); a = np.radians(d * k) / 2; h[:] = qmul(h.astype(float), np.stack([np.sin(a), z, z, np.cos(a)], -1))
    if not hasattr(cr, 'size'): cr.layout(2048)
    ms = cr.mesh(1); on = np.concatenate([[rest is None or m['name'].startswith(rest)] * len(m['P']) for m in ms]); par = np.linalg.norm(c.pose(clip, 0)[c.parent[c.name[root]]][:3, 1]) if c.name[root] in c.parent else 1.0
    for f in range(n):
        y = c.skin(ms, clip, f)[:, 1]; lo = mix(y.min(), y[on].min(), k[f]); tr[f, 1] -= lo * (k[f] if lo > 0 else 1.0) / par
def loosen(cr, bones, k, clip='Die'):
    """Lets joints curl only part of the way (1 - k) from the clip's first pose, for limbs fatter than the old ones."""
    c = Clips(cr.rig); cr.rig = (c.j, c.bin)
    for b in bones:
        q = c.track(clip, b, 'rotation'); a = q[:1].astype(float); x = q.astype(float); x = x * np.sign((x * a).sum(-1, keepdims=True) + 1e-9); q[:] = unit(x * (1 - k) + a * k)
