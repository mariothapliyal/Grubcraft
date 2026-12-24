"""Clothes, hair and kit for the Ember heroes and workers: cloth-simulated garments over a human.Human."""
import os, pickle, hashlib, numpy as np
import rv
from rv import *
from PIL import Image
from scipy import ndimage as ndi
CACHE = '/tmp/work/cache'; os.makedirs(CACHE, exist_ok=True); MHP = os.environ.get('MH_PACK', '/tmp/mhp')

def cached(key, fn):
    p = f'{CACHE}/{hashlib.md5(repr(key).encode()).hexdigest()}.pkl'
    if not os.path.exists(p): pickle.dump(fn(), open(p, 'wb'))
    return pickle.load(open(p, 'rb'))

def spline(p, n):
    from scipy.interpolate import CubicSpline
    p = np.asarray(p, float); d = np.r_[0, np.cumsum(np.linalg.norm(np.diff(p, axis=0), axis=1))]; return CubicSpline(d, p)(np.linspace(0, d[-1], n))

def simgrid(key, G, col, pin, wrap=True, grow=.08, S=5., it=1, **kw):
    """G rows x columns (columns wrap). Solved at 5x size: the solver likes metre-size cloth"""
    def run():
        G_ = np.array(G); m, n = G_.shape[:2]; V, F = grid(G_, wrap); c = (np.asarray(col[0]) * S, col[1])
        k = dict(frames=34, dist=.004 * S, thick=.006 * S, stiff=8, bend=.3, shrink=-grow); k.update(kw); return cloth(V * S, F, np.asarray(pin, float).ravel(), c, **k).reshape(m, n, 3) / S
    Q = cached((key, 2, np.round(np.asarray(G), 4).tobytes(), len(col[0]), float(np.sum(col[0])), grow, sorted(kw.items())), run)
    return ndi.gaussian_filter(Q, (.6, .6, 0), mode=('nearest', 'wrap' if wrap else 'nearest', 'nearest'))

def cuff(G, d=.012, depth=.03):
    """turn the last ring inward so an open end reads as cloth with a hem"""
    G = np.asarray(G); a, b = G[-1], G[-4]; ax = nz(a.mean(0) - b.mean(0)); c = a.mean(0); r = a - c; L = np.linalg.norm(r, axis=1, keepdims=True); return np.concatenate([G, [c + r * (1 - .3 * d / L) + ax * .003], [c + r * (1 - d / L)], [c + r * (1 - 1.3 * d / L) - ax * depth]])

def evenrim(V, F, it=14):
    """smooth the cut edge along itself, so a neckline is a clean curve and not a row of body polygons"""
    from collections import Counter
    e = Counter(tuple(sorted((q[i], q[i - 1]))) for q in F for i in range(len(q))); E = np.array([k for k, n in e.items() if n == 1]); V = np.array(V, float)
    if not len(E): return V
    for _ in range(it): S = np.zeros_like(V); c = np.zeros(len(V)); [(np.add.at(S, E[:, a], V[E[:, b]]), np.add.at(c, E[:, a], 1)) for a, b in ((0, 1), (1, 0))]; m = c == 2; V[m] = V[m] * .4 + .6 * S[m] / 2
    return V


class Dress:
    def __init__(self, u, h, seed=0):
        self.u, self.h = u, h; self.T = h.tris(); self.hw = h.weights(k=10); g = lambda *k: h.W[:, [i for i, n in enumerate(SK.names) if n.startswith(k)]].sum(1)
        self.arm = g('UpperArm', 'LowerArm', 'Wrist', 'Index', 'Middle', 'Ring', 'Pinky', 'Thumb'); self.leg = g('UpperLeg', 'LowerLeg', 'Foot'); self.headw = g('Head', 'Neck'); self.N = vnormals(h.V, self.T); self.seed = seed; self.over = []
        self.armw = from_body(h.V[self.arm > .4], h.W[self.arm > .4], k=8)
        self.legws = {s: from_body(h.V[(self.leg > .4) & (h.V[:, 0] * x > 0)], h.W[(self.leg > .4) & (h.V[:, 0] * x > 0)], k=8) for s, x in (('L', 1), ('R', -1))}

    def col(self, m, off=0., extra=()):
        f = self.T[m[self.T].all(1)]; u, i = np.unique(f, return_inverse=True); V, F = self.h.V[u] + self.N[u] * off, [tuple(q) for q in i.reshape(-1, 3)]
        for v, f in extra: F = F + [tuple(j + len(V) for j in q) for q in f]; V = np.concatenate([V, v])
        return V, F

    def sleevew(self, P): t = sm(np.abs(P[:, 0]), .19, .26)[:, None]; return self.hw(P) * (1 - t) + self.armw(P) * t

    # ---- body
    def skin(self, img, tan=(1, 1, 1), wet=.5, grime=.35, brows=True, stubble=.5, dens=(1., 2.4), low=(1500, 1900), body=None, head=None, scars=(), dark=(.03, .025, .02), eyecol=(.055, .025, .012), grey=0.):
        """photo skin (MakeHuman CC0 pack) sampled onto the sculpt"""
        h = self.h; im = (np.asarray(Image.open(f'{MHP}/skins/{img}').convert('RGB'), float) / 255) ** 2.2; H, W = im.shape[:2]
        tr = []; tt = []
        for f, g in zip(h.F, h.FT):
            for a in range(1, len(f) - 1): tr.append((f[0], f[a], f[a + 1])); tt.append((g[0], g[a], g[a + 1]))
        tr, tt = np.array(tr), np.array(tt); EC = self.EC = h.eyes()
        def col(P, N):
            i, b = nearest(h.V[tr], P); uv = np.einsum('ij,ijk->ik', b, h.VT[tt][i]); x, y = uv[:, 0] * W - .5, (1 - uv[:, 1]) * H - .5
            c = np.stack([ndi.map_coordinates(im[..., k], [y, x], order=1, mode='nearest') for k in range(3)], 1) * np.asarray(tan); fc = P[:, 2] > .06
            hr = np.clip(.5 + .5 * noise(P * [1, 2.5, 1], 330, 2, 5), 0, 1); q = noise(P, 22, 4, 2); c = c * (1 + .10 * q)[:, None]
            e0, r = EC[0]; X, Y = np.abs(P[:, 0]), P[:, 1]; ex = abs(e0[0])
            if brows:
                t = (X - ex + .019) / .040; yb = e0[1] + .0195 + .006 * np.sin(np.pi * np.clip(t, 0, 1)) - .006 * t; k = sm(-np.abs(Y - yb), -.0062, -.0015) * sm(t, -.05, .12) * sm(-t, -1.05, -.7) * fc; k = np.clip(k * (.5 + .8 * hr), 0, 1); c = c * (1 - k[:, None]) + np.array(dark) * k[:, None]
            if stubble:
                k = sm(-Y - .010 * sm(X, .02, .05), -(e0[1] - .058), -(e0[1] - .078)) * (P[:, 2] > .03) * sm(Y, e0[1] - .15, e0[1] - .12); lip = np.exp(-((X / .023) ** 4 + ((Y - e0[1] + .0745) / .008) ** 4)); k = k * (1 - lip) * stubble * (.45 + .5 * hr); c = c * (1 - k[:, None]) + np.array(dark) * 1.4 * k[:, None]
            c = c * (1 - .35 * np.exp(-np.min([np.linalg.norm(P - e[0], axis=1) for e in EC], axis=0) ** 2 / .017 ** 2))[:, None]
            for a, b_, w in scars: ab = b_ - a; t = np.clip(((P - a) @ ab) / (ab @ ab), 0, 1); s = np.exp(-(np.linalg.norm(P - a - t[:, None] * ab, axis=1) / w) ** 2); c = c + (np.array([.45, .22, .17]) - c) * .6 * s[:, None]
            g = grime * sm(noise(P, 7, 4, 9), -.1, .7) * (.4 + .6 * sm(X, .4, .7)); return c * (1 - g[:, None] * [.45, .5, .55])
        def dsp(P, N): return .0007 * noise(P, 70, 3, 1) + .0006 * noise(P * [1, 2.2, 1], 34, 3, 6)
        m = Mat('skin' + self.u.name, (0, 0, 0), (.42, .62), bump=.45, bdist=.0012, fine=(420, .8, 6), var=.08, varf=11, dirt=(.35, (.06, .02, .012)), vcol=True); hd = lambda C, N: (C[:, 1] > 1.49) & (np.abs(C[:, 0]) < .2)
        V, F, _, _ = h.region(lambda C, N: hd(C, N) & (head(C, N) if head else True)); self.u.add('Head', V, F, m, self.hw, low[1], dens[1], 'skin', sub=3, disp=dsp, vcol=col, uv=h.ref(), keep=False)
        if body is not None: V, F, _, _ = h.region(lambda C, N: ~hd(C, N) & body(C, N)); self.u.add('Body', V, F, m, self.hw, low[0], dens[0], 'skin', sub=2, disp=dsp, vcol=col, uv=h.ref())
        ey = Mat('eyes' + self.u.name, (0, 0, 0), (.08, .12), vcol=True, dirt=(.7, (.10, .04, .03)), var=.05)
        def eyc(P, N, c, r):
            d = np.linalg.norm((P - c - [0, 0, 0])[:, :2], axis=1) / r; k = np.array([.55, .50, .45]) * (1 - .3 * sm(d, .5, 1.))[:, None]; k = np.where((d < .50)[:, None], np.array(eyecol) * (1.7 - 1.3 * sm(d, .25, .5))[:, None], k); return np.where((d < .2)[:, None], .003, k)
        for k, (c, r) in enumerate(EC): v, f = lathe([(r * np.sin(t), r * np.cos(t)) for t in np.linspace(np.pi - .02, .02, 18)], 28, c, axis=(0, 0, 1)); self.u.add(f'Eye{k}', v, f, ey, 'Head', 70, 2.6, 'eyes', sub=1, vcol=lambda P, N, c=c, r=r: eyc(P, N, c, r))

    # ---- garments
    def shirt(self, name, mat, off=.013, keep=None, low=900, dens=.8, folds=.004, W=None, smooth=6, sub=2, solid=0., **kw):
        """body faces pushed out, smoothed into cloth, with drag folds"""
        h = self.h; Vs = lap_smooth(h.V, self.T, smooth, .6); n = vnormals(Vs, self.T); of = off(h.V) if callable(off) else off; sv = h.V; h.V = Vs + n * np.asarray(of).reshape(-1, 1)
        V, F, _, _ = h.region(keep); h.V = sv; V = evenrim(V, F)
        def dsp(P, N): a = np.abs(noise(P * [1.6, .7, 1.6], 11, 3, self.seed + 3)); return folds * (1 - 2 * np.clip(a * 2, 0, 1)) + folds * .5 * noise(P * [1, 2, 1], 24, 2, self.seed + 4)
        return self.u.add(name, V, F, mat, W or self.hw, low, dens, name, sub=sub, disp=dsp, solid=solid, uv=None if solid else h.ref(), **kw)

    def sleeve(self, s, mat, x0=.15, x1=.50, r0=.090, r1=.055, drop=0., grow=.09, low=500, dens=.9, name='Sleeve', n=56, m=44, gravity=.6, endpin=True, solid=0., W=None, bulge=.006, **kw):
        sx = 1 if s == 'L' else -1; x = np.linspace(x0, x1, m); t = (x - x0) / (x1 - x0); y = np.interp(x, [.15, .334, .618], [1.428, 1.430, 1.436]); z = np.interp(x, [.15, .334, .618], [.050, .054, .084]); r = r0 + (r1 - r0) * t + bulge * np.sin(np.pi * t); a = np.arange(n) * 2 * np.pi / n * sx; d = drop * sm(t, 0., .85)
        G = np.stack([np.broadcast_to((sx * x)[:, None], (m, n)), y[:, None] + np.cos(a) * (r + d / 2)[:, None] - d[:, None] / 2, z[:, None] + np.sin(a) * r[:, None]], 2); pin = np.zeros((m, n)); pin[:2] = 1
        if endpin: pin[-3:] = 1
        G = simgrid('sleeve', G, self.col(self.arm > .5), pin, grow=grow, gravity=gravity, **kw); c = G.mean(1, keepdims=True); G = c + (G - c) * (.60 + .40 * sm(np.linspace(0, 1, m), 0, .14))[:, None, None]
        if not solid: G = cuff(G)
        v, f = grid(G, True); return self.u.add(name + s, v, f, mat, W or self.sleevew, low, dens, name + s, sub=1, solid=solid, disp=lambda P, N: .0014 * noise(P, 30, 3, self.seed + 1))

    def trouser(self, s, mat, y0=.94, y1=.40, r0=.112, rk=.10, r1=.066, grow=.11, low=620, dens=.8, name='Trouser', n=60, m=60, gather=True, W=None):
        sx = 1 if s == 'L' else -1; t = np.linspace(0, 1, m); y = y0 + (y1 - y0) * t; cx = np.interp(y, [.08, .53, .95], [.121, .123, .098]) * sx; cz = np.interp(y, [.08, .53, .95], [.030, .052, .035]); r = np.interp(t, [0, .3, .82, .94, 1], [r0, .108, rk, (r1 + .012) if gather else rk, r1]); a = np.arange(n) * 2 * np.pi / n
        G = np.stack([cx[:, None] + np.sin(a) * r[:, None], np.broadcast_to(y[:, None], (m, n)), cz[:, None] + np.cos(a) * r[:, None]], 2); G[..., 0] = np.where(G[..., 0] * sx < .004, sx * .004, G[..., 0]); pin = np.zeros((m, n)); pin[:2] = 1
        if gather: pin[-3:] = 1
        G = simgrid('trouser', G, self.col(self.leg > .4), pin, grow=grow, gravity=1.); G[..., 0] = np.where(G[..., 0] * sx < .002, sx * .002, G[..., 0]); self.over.append(grid(G[::2, ::2], True)); G = cuff(G); v, f = grid(G, True); f = [q[::-1] for q in f]
        return self.u.add(name + s, v, f, mat, W or self.legws[s], low, dens, name + s, sub=1, disp=lambda P, N: (.0022 * noise(P * [1, .5, 1], 22, 3, self.seed + 2)) * (np.abs(P[:, 0]) > .012))

    def drape(self, y0, L, flare=.06, off=.02, pleats=0, depth=.0, m=30, n=112, gap=None, grow=.03, seed=0, hem=None, gravity=1., legs=True, key='drape', frames=40, bend=.35):
        """skirt hanging from a waist ring; gap = open front angle"""
        if gap is None: a = np.arange(n) * 2 * np.pi / n
        else: a = np.linspace(gap, 2 * np.pi - gap, n)
        top = self.h.ring(y0, a=a, off=off, dy=.03); cz = top[:, 2].mean(); o = nz(top - [0, y0, cz]); G = []
        for t in np.linspace(0, 1, m): G.append(top + o * (flare * t + depth * sm(t, 0, .3) * (np.cos(a * pleats) if pleats else 0 * a))[:, None] - [0, 1, 0] * np.ones((n, 3)) * (L * t * (np.ones(n) if hem is None else hem(a)))[:, None])
        pin = np.zeros((m, n)); pin[:2] = 1
        return simgrid(key, self.clear(np.array(G)), self.col(self.leg > .3, extra=self.over), pin, wrap=gap is None, grow=grow, gravity=gravity, frames=frames, bend=bend)

    def coat(self, y1=1.34, yb=.72, off=.024, flare=.09, gap=.30, m=44, n=112, grow=.03, xmax=.20, key='coat', back=0., **kw):
        """open-fronted coat body hanging from chest height past the hips"""
        a = np.linspace(gap, 2 * np.pi - gap, n) if gap else np.arange(n) * 2 * np.pi / n; ys = np.linspace(y1, .98, 12); R = [self.h.ring(y, a=a, off=off, dy=.03, xmax=xmax if y > 1.1 else .42) for y in ys]; R = np.array(R); rad = R[-1]; cz = rad[:, 2].mean(); o = nz(rad - [0, .98, cz])
        for k in range(len(R) - 2, -1, -1):   # never narrower than half way to the hips
            q = R[k] - [0, ys[k], cz]; l = np.linalg.norm(q, axis=1); w = np.linalg.norm(rad - [0, .98, cz], axis=1) * .93; R[k] = [0, ys[k], cz] + q / l[:, None] * np.maximum(l, w)[:, None]
        L = .98 - yb; low = [rad + o * (flare * t)[..., None] - np.array([0, 1, 0]) * L * t * (1 + back * (.5 - .5 * np.cos(a)))[:, None] for t in np.linspace(0, 1, m - 11)[1:]]; G = np.concatenate([R, np.array(low)]); pin = np.zeros(G.shape[:2]); pin[:2] = 1
        return simgrid(key, self.clear(G), self.col((self.arm < .3) & (self.headw < .5), extra=self.over), pin, wrap=not gap, grow=grow, **kw)

    def clear(self, G, gap=.022):
        """push a hanging grid outside the clothes it hangs over"""
        if not self.over: return G
        O = np.concatenate([v for v, _ in self.over]); cz = .04; ao = np.arctan2(O[:, 0], O[:, 2] - cz); ro = np.hypot(O[:, 0], O[:, 2] - cz); m, n = G.shape[:2]; P = G.reshape(-1, 3); a = np.arctan2(P[:, 0], P[:, 2] - cz); r = np.hypot(P[:, 0], P[:, 2] - cz); need = r.copy()
        for i in range(len(P)): k = (np.abs(O[:, 1] - P[i, 1]) < .03) & (np.abs((ao - a[i] + np.pi) % (2 * np.pi) - np.pi) < .12); need[i] = max(r[i], ro[k].max() + gap) if k.any() else r[i]
        d = (need - r).reshape(m, n); d = np.maximum.accumulate(d, 0); d = ndi.maximum_filter(d, (3, 5)); d = ndi.gaussian_filter(d, (2, 3), mode='nearest').ravel(); return (P + np.stack([np.sin(a) * d, 0 * d, np.cos(a) * d], 1)).reshape(m, n, 3)

    def band(self, y0, y1, off=.02, puff=.010, m=10, wob=.003, seed=1, n=96, tilt=0.):
        a = np.arange(n) * 2 * np.pi / n; G = []
        for t in np.linspace(0, 1, m + 1): y = y0 + (y1 - y0) * t; r = self.h.ring(y, a=a, off=off, dy=.03); o = nz(r - [0, y, r[:, 2].mean()]); G.append(r + o * (puff * np.sin(np.pi * t) ** .5 + wob * np.sin(t * 19 + 1.5 * np.sin(a * 3 + seed)))[:, None] - [0, 1, 0] * (tilt * np.cos(a))[:, None])
        return grid(np.array(G), True)

    def lapel(self, name, mat, w=.042, low=260, dens=1., yx=1.03, lift=.020, xcross=.05, over='L', solid=.006, neck=.072, top=1.505):
        """crossed collar band: round the neck, down over the chest to the belt"""
        bv = BVHTree.FromPolygons(self.h.V.tolist(), self.T.tolist()); parts = []
        for s in (1, -1):
            pts = [(0, top - .012, -.052), (s * neck * .72, top, -.022), (s * neck, top - .028, .030), (s * neck * .80, top - .092, .098), (s * neck * .30, top - .175, .150), (-s * xcross * .6, 1.24, .17), (-s * xcross * 1.7, yx, .17)]
            c = spline(pts, 34); G = []; tg = nz(np.gradient(c, axis=0)); li = lift + (.006 if (s == 1) == (over == 'L') else 0)
            for p, t in zip(c, tg):
                o = nz(np.array([p[0] * .6, .15 if p[1] > 1.42 else 0, p[2] - .03])); o = nz(o - t * (o @ t)); b = np.cross(t, o) * s; row = []
                for q in np.linspace(-.5, .5, 5):
                    x = p + b * w * q; hit = bv.ray_cast(Vector(x + o * .20), Vector(-o), .4)[0]; d = (np.array(hit) - x) @ o if hit else 0; row.append((x, d, o))
                d = max(r[1] for r in row); G.append([x + o * (.6 * d + .4 * dd + li) for x, dd, _ in row])
            G = ndi.gaussian_filter(np.array(G), (1.2, 0, 0), mode='nearest'); V, F = grid(G); parts.append((V, F) if s == 1 else (V, F))
        parts = [(v, f if (vnormals(v, np.array([(q[0], q[1], q[2]) for q in f]))[len(v) // 2][2] > 0) else Faces([tuple(reversed(q)) for q in f])) for v, f in parts]; self.lap = parts
        return self.u.add(name, *merge(*parts), mat, self.hw, low, dens, name, sub=2, solid=solid, keep=True)

    def shin(self, s, mat, y0=.44, y1=.085, off=.010, roll=.004, turns=9, low=260, name='Wrap', n=44, m=70):
        sx = 1 if s == 'L' else -1; h = self.h; bv = BVHTree.FromPolygons(h.V.tolist(), self.T[(h.V[self.T][..., 0] * sx > 0).all(1) & (h.V[self.T][..., 1] < .7).all(1)].tolist()); y = np.linspace(y0, y1, m); cx = np.interp(y, [.08, .53], [.121, .123]) * sx; cz = np.interp(y, [.08, .53], [.026, .045]); a = np.arange(n) * 2 * np.pi / n; R = np.full((m, n), .045)
        for j in range(m):
            for i in range(n):
                d = np.array([np.sin(a[i]), 0, np.cos(a[i])]); q = bv.ray_cast(Vector(np.array([cx[j], max(y[j], .11), cz[j]]) + d * .15), Vector(-d), .15); R[j, i] = .15 - q[3] if q[3] else .045
        R = ndi.gaussian_filter(R, (3, 2), mode=('nearest', 'wrap')) + off; ph = (np.linspace(0, turns, m)[:, None] + a[None] / (2 * np.pi)) % 1; R = R + roll * ph ** .8 * (1 - sm(ph, .88, 1.)); G = np.stack([cx[:, None] + np.sin(a) * R, np.broadcast_to(y[:, None], R.shape), cz[:, None] + np.cos(a) * R], 2)
        v, f = grid(cuff(G), True); f = [q[::-1] for q in f]; return self.u.add(name + s, v, f, mat, self.legws[s], low, .8, name + s, sub=2, disp=lambda P, N: .0008 * noise(P, 60, 2))

    def forearm(self, s, mat, x0=.36, x1=.545, off=.006, roll=.0025, turns=6, low=180, name='Bracer', n=36, m=48):
        sx = 1 if s == 'L' else -1; h = self.h; ar = self.T[(self.arm > .5)[self.T].all(1) & (h.V[self.T][..., 0] * sx > 0).all(1)]; bv = BVHTree.FromPolygons(h.V.tolist(), ar.tolist()); x = np.linspace(x0, x1, m); y = np.interp(x, [.15, .334, .618], [1.428, 1.430, 1.436]); z = np.interp(x, [.15, .334, .618], [.050, .054, .084]); a = np.arange(n) * 2 * np.pi / n * sx; R = np.zeros((m, n))
        for j in range(m):
            for i in range(n): d = np.array([0, np.cos(a[i]), np.sin(a[i])]); q = bv.ray_cast(Vector(np.array([sx * x[j], y[j], z[j]]) + d * .12), Vector(-d), .12); R[j, i] = .12 - q[3] if q[3] else .03
        R = ndi.gaussian_filter(R, (3, 2), mode=('nearest', 'wrap')) + off; ph = (np.linspace(0, turns, m)[:, None] + a[None] / (2 * np.pi)) % 1; R = R + roll * ph ** .8 * (1 - sm(ph, .88, 1.)); G = np.stack([np.broadcast_to((sx * x)[:, None], R.shape), y[:, None] + np.cos(a) * R, z[:, None] + np.sin(a) * R], 2)
        v, f = grid(cuff(G, .006, .012), True); return self.u.add(name + s, v, f, mat, self.armw, low, .9, name + s, sub=2)

    def sandals(self, straw, tabi=None, low=(150, 90), sock=300):
        """straw waraji with ties; tabi = sock material"""
        h = self.h
        for s, sx in (('L', 1), ('R', -1)):
            ft = h.V[(h.V[:, 0] * sx > 0) & (h.V[:, 1] < .035) & (np.abs(h.V[:, 0]) < .35)]; z = np.linspace(ft[:, 2].min() + .004, ft[:, 2].max() - .004, 22); L_ = []; R_ = []
            for q in z: b = ft[np.abs(ft[:, 2] - q) < .018]; L_.append(b[:, 0].min() - .004); R_.append(b[:, 0].max() + .004)
            L_, R_ = ndi.gaussian_filter1d(L_, 1.2), ndi.gaussian_filter1d(R_, 1.2); e = np.sqrt(np.clip(1 - np.linspace(-1, 1, 22) ** 6, .03, 1)); c = (L_ + R_) / 2; w = (R_ - L_) / 2 * e; q = np.linspace(-1, 1, 7); G = []
            low_ = h.V[(h.V[:, 0] * sx > 0) & (np.abs(h.V[:, 0]) < .35)][:, 1].min()
            for th, yy, k in ((0, .0, .94), (1, .0, 1.), (2, .010, 1.03), (3, .017, .99)): G.append(np.concatenate([np.stack([c - w * k, 0 * z + yy, z], 1), np.stack([c + w * k, 0 * z + yy, z], 1)[::-1]]))
            G = np.array(G); v, f = grid(G, True); m, n = G.shape[:2]; f = Faces(list(f) + [tuple(range(n))[::-1], tuple((m - 1) * n + i for i in range(n))]); f = list(f); v0 = vnormals(v, np.array([(q[0], q[1], q[2]) for q in f]))
            if (v0[n:2 * n] * (v[n:2 * n] - [c.mean(), 0, z.mean()])).sum() < 0: f = [tuple(reversed(q)) for q in f]
            self.u.add('Sole' + s, v, f, straw, self.legws[s], low[0], .7, 'sole' + s, sub=2, simple=True, disp=lambda P, N: .0015 * np.sin(P[:, 2] * 700) * np.cos(P[:, 0] * 420), keep=True)
            bv = BVHTree.FromPolygons(h.V.tolist(), self.T[(h.V[self.T][..., 0] * sx > 0).all(1) & (h.V[self.T][..., 1] < .3).all(1)].tolist()); of = .009 if tabi else .005; ties = []
            def on(p, o=of): l, n_, i, d = bv.find_nearest(Vector(p)); n_ = np.array(n_); return np.array(l) + n_ * o
            zt, zh = z[-1], z[0]; cx = c.mean(); toe = np.array([c[-4], .03, zt - .035]); hl = [np.array([c[2] + k * .035, .035, zh + .05]) for k in (1, -1)]
            for k in (0, 1): p = np.linspace(0, 1, 12)[:, None]; q_ = toe * (1 - p) + hl[k] * p + [0, .09, 0] * np.sin(np.pi * p ** .8) + [(.03 if k == 0 else -.03), 0, 0] * np.sin(np.pi * p); ties.append(tube(np.array([on(a) for a in q_]), .0048, 6))
            t = np.arange(20) * 2 * np.pi / 20; ank = np.array([on([cx + .05 * np.cos(a), .105 + .012 * np.sin(a), zh + .075 + .06 * np.sin(a)]) for a in t]); ties.append(tube(ank, .0052, 6, closed=True)); v, f = merge(*ties); self.u.add('Ties' + s, v, f, straw, self.legws[s], low[1] + 60, .6, 'ties' + s, sub=0, keep=True); self.u.parts[-1]['drop'] = True
        if tabi: self.shirt('Tabi', tabi, off=.004, keep=lambda C, N: (C[:, 1] < .16), low=sock * 2, folds=.0012, smooth=2, W=from_body(h.V[self.leg > .4], h.W[self.leg > .4], k=6))

    # ---- hair
    def hairy(self, p):
        ey, ez = self.ey, self.ez; x = np.abs(p[:, 0]); fl = ey + .064 - .9 * np.clip(x - .035, 0, .03); y = np.where(p[:, 2] > ez - .035, fl, np.where(p[:, 2] > ez - .085, ey + .012, ey - .062)); return (p[:, 1] > y) & ((x < .083) | (p[:, 1] > ey + .03)) & (p[:, 1] > 1.52)

    def scalp(self, line=None):
        """head points under the hair and their outward normals"""
        h = self.h; EY = h.eyes(); ey, ez = EY[0][0][1], EY[0][0][2]; m = (h.V[:, 1] > 1.52) & (np.abs(h.V[:, 0]) < .12); self.ey, self.ez = ey, ez; hv = h.V[m]; hn = self.N[m]; k = self.hairy(hv); return hv[k], hn[k]

    def haircap(self, mat, low=420, off=.006, cut=None):
        self.scalp(); V, F, _, vn = self.h.region(lambda C, N: self.hairy(C) & (np.abs(C[:, 0]) < .12) & (cut(C) if cut else True)); e = {}
        for f in F:
            for a, b in zip(f, f[1:] + f[:1]): k = (min(a, b), max(a, b)); e[k] = e.get(k, 0) + 1
        rim = np.array(sorted({i for k, c in e.items() if c == 1 for i in k})); d = cKDTree(V[rim]).query(V)[0]; V = V + vn * (off * sm(d, 0, .025) - .0012)[:, None]
        return self.u.add('HairCap', V, F, mat, 'Head', low, 1.3, 'haircap', sub=3, disp=lambda P, N: .0012 * noise(P * [1, .25, .6], 170, 2, 3) * sm(cKDTree(V[rim]).query(P)[0], .002, .02), uv=self.h.ref())

    def strands(self, P, D, L, w, n=8, droop=.3, curl=.04, r_=None, flat=.35, k=5):
        g = np.random.default_rng(self.seed + 11); out = []
        for p, d in zip(P, D): 
            t = np.linspace(0, 1, n)[:, None]; l = L * g.uniform(.7, 1.2); sd = nz(np.cross(d, [0, 1, 0]) + 1e-6); q = p + d * l * t + np.array([0, -1, 0]) * l * droop * t * t + sd * curl * l * np.sin(t * 4 + g.random() * 6) * t
            out.append(tube(q, w * np.clip(np.sin(np.pi * np.clip(t[:, 0] * .8 + .2, 0, 1)) ** .7, 0, 1) * (1 - t[:, 0] ** 3) + .0004, k, flat=flat))
        return out

# ------------------------------------------------------------------ loose kit
def katana(at, up, length, g0=-.29, wid=.031, sori=.020, blade=True, scab=False, grip=True, guard=.038):
    """at(t): point on the sword axis, up: spine side. t = 0 is the guard. returns dict of meshes"""
    ax = nz(at(1.) - at(0.)); up = nz(up - ax * (up @ ax)); sd = np.cross(up, ax); O = {}; q = lambda t, h=0., s=0.: at(t) + up * h + sd * s
    if grip: t = np.linspace(g0, -.004, 60); O['grip'] = tube([q(a, .003 * np.cos(a * 20)) for a in t], (.0175 - .0022 * np.sin(np.pi * (t - g0) / -g0)) * (1 + .05 * np.abs(np.sin(t * np.pi / .0135))), 14, flat=.72, up=up); O['pommel'] = tube([q(a) for a in (g0 - .008, g0 - .006, g0 + .012, g0 + .016)], [.012, .0185, .0195, .018], 14, flat=.74, up=up)
    if guard and grip: O['guard'] = tube([q(a) for a in (-.0035, -.003, .003, .0035)], [guard * .97, guard, guard, guard * .97], 28, flat=.94, up=up)
    s = np.linspace(0, 1, 46); c = 4 * sori * s ** 2 * .55
    if blade:
        sec = np.array([[1, 0], [.62, .0036], [-.05, .0033], [-1, 0], [-.05, -.0033], [.62, -.0036]]); w = wid / 2 * (1 - .24 * s); k = np.clip((s - .945) / .055, 0, 1); G = []
        for i in range(46): G.append([q(.006 + length * s[i], c[i] + w[i] * (hh if hh > .9 else hh + (1 - hh) * k[i] ** 1.5), tt * (1 - .25 * s[i]) * (1 - .97 * k[i])) for hh, tt in sec])
        O['blade'] = grid(np.array(G), True); O['habaki'] = tube([q(a) for a in (.003, .006, .028, .030)], [wid * .50, wid * .54, wid * .53, wid * .5], 12, flat=.36, up=up)
    if scab: t = np.linspace(0, 1, 34); O['saya'] = tube([q(.004 + (length + .025) * a, 4 * sori * a * a * .55) for a in t], np.interp(t, [0, .04, .05, .95, .99, 1], [.0215, .0215, .0200, .0178, .0165, .009]), 16, flat=.66, up=up)
    return O

def bladecol(at, up, length, edge=(.62, .64, .66), body=(.30, .32, .35), wid=.031, sori=.020):
    ax = nz(at(1.) - at(0.)); up = nz(up - ax * (up @ ax))
    def f(P, N):
        d = P - at(0.); s = d @ ax; t = s / length; e = .5 - ((d @ up) - 4 * sori * t * t * .55) / (wid * (1 - .24 * t)); k = sm(e, .60 + .035 * np.sin(s * 210 + 2 * np.sin(s * 57)), .68 + .035 * np.sin(s * 210 + 2 * np.sin(s * 57))); return np.array(body) * (1 - k[:, None]) + np.array(edge) * k[:, None]
    return f

def strawhat(c, R=.30, H=.145, n=96, tilt=None, rim=.004):
    """sugegasa: ribbed cone of sedge; returns mesh and its displacement"""
    pr = [(.0001, H), (.02, H * .975), (.05, H * .87), (R * .45, H * .60), (R * .75, H * .30), (R * .95, H * .06), (R, 0.), (R + .003, -.004), (R - .002, -.008), (R * .93, .0), (R * .72, H * .25), (R * .42, H * .54), (.05, H * .80), (.0001, H * .90)]
    v, f = lathe(pr[::-1], n, (0, 0, 0)); 
    return v, f

def sugecol(P, N, c, R, axis=(0, 1, 0), base=(.40, .29, .135)):
    d = P - c; x, _, z = basis(np.array(axis, float)); a = np.arctan2(d @ x, d @ z); r = np.hypot(d @ x, d @ z) / R; b = np.floor(a / (2 * np.pi) * 150); g = np.random.default_rng(4).uniform(.68, 1.15, 151)[b.astype(int) % 150]; st = noise(np.stack([a * 9, r * 1.1, 0 * a], 1), 9, 3, 3); k = (1 + .22 * st) * g; ring = np.max([np.exp(-((r - q) / .008) ** 2) for q in (.25, .45, .65, .84)], axis=0); w = sm(noise(np.stack([np.sin(a) * r, r * .3, np.cos(a) * r], 1), 3.2, 4, 8), .0, .6)
    c_ = np.array(base) * k[:, None]; c_ = c_ * (1 - .45 * w[:, None] * [.8, 1, 1.1]); return c_ * (1 - .6 * ring[:, None])
