"""Grave earth, real hand bones and the look-by-look export shared by the Grave Hands and the graves of the fallen."""
import sys; sys.path.insert(1, '/tmp/w/src_cc')
import os, json, time, numpy as np, trimesh
import wm, bake as B, export, concord as cc
from wm import V3, nz, rngof, rotm
from bake import ss, noise, mix
H = cc.H; UP = V3(0, 0, 1); b_ = 'Body'
def pebbles(u, v, seed, keep=.35):
    """scattered small stones: height 0..1 and a tone each, from a jittered grid"""
    iu, iv = np.floor(u), np.floor(v); h, tone = np.zeros(u.shape), np.zeros(u.shape); r = lambda a, b, k: np.modf(np.abs(np.sin(a * 127.1 + b * 311.7 + k * 74.7 + seed) * 43758.5453))[0]
    for du in (-1, 0, 1):
        for dv in (-1, 0, 1):
            a, b = iu + du, iv + dv; q = r(a, b, 1) < keep; s = .14 + .24 * r(a, b, 2); t = r(a, b, 5) * 3.1; x, y = u - a - .2 - .6 * r(a, b, 3), v - b - .2 - .6 * r(a, b, 4); x, y = x * np.cos(t) + y * np.sin(t), (y * np.cos(t) - x * np.sin(t)) * (1.1 + .7 * r(a, b, 6)); k = np.sqrt(np.clip(1 - (x * x + y * y) / (s * s), 0, 1)) * q; m = k > h; h = np.where(m, k, h); tone = np.where(m, r(a, b, 7), tone)
    return h, tone
def earth(x, dark=1.0):
    n, n2, n3, n4 = noise(x.s * 4, x.t * 4, 11, 4), noise(x.s * 24, x.t * 24, 12, 4), noise(x.s * 90, x.t * 90, 13, 3), noise(x.s * 11, x.t * 11, 16, 4); p, to = pebbles(x.s / .045, x.t / .045, 3, .22); p2, t2 = pebbles(x.s / .016, x.t / .016, 9, .4)
    col = mix(H('#3d2f22') + 0 * n[..., None], H('#62503a') + 0 * n[..., None], ss(.3, .7, .6 * n + .4 * n4)) * (.45 + .75 * n2 + .35 * n3)[..., None] * dark; col = mix(col, mix(H('#6e675b') + 0 * col, H('#8a7f6d') + 0 * col, to) * (.6 + .5 * n3)[..., None] * dark, ss(.05, .3, p) * .85); col = mix(col, H('#7b6a50') * (.5 + .7 * t2)[..., None] * dark, ss(.05, .4, p2) * .55)
    return col, .97 - .1 * ss(0, .3, p), 0 * n, .016 * n2 + .010 * n4 + .004 * n3 + .007 * p + .0025 * p2, None, None
PAINT = {**cc.PAINT, 'earth': earth, 'pit': lambda x: earth(x, .42), 'haft': lambda x: B.wood(x, H('#6d5236'), .5), 'iron': lambda x: B.iron(x, .55), 'rag': lambda x: B.cloth(x, H('#8d8168'), False, dirt=.8)}; B.PAINT.update(PAINT)
def lid(n): return [np.arange(n), np.arange(0, n, 2), np.arange(0, n, 4), np.arange(0, n, 8)]
def mound(K, name, rx, ry, h, seed, n=25, mat='earth', c=(0, 0), top=None, rough=1.0, lods=(0, 1, 2, 3)):
    """a heap of earth over an uneven outline; h(r, a) is its height. Returns z(x, y)"""
    j = np.random.default_rng(seed); ph = j.uniform(0, 6.28, 6); q = np.linspace(-1, 1, n); U, V = np.meshgrid(q, q); X, Y = U * (.74 * np.sqrt(1 - V * V / 2) + .22), V * (.74 * np.sqrt(1 - U * U / 2) + .22); lump = lambda x, y: (np.sin(x * 9 + ph[0]) * np.sin(y * 8 + ph[1]) + .6 * np.sin(x * 17 + ph[2] + y * 5) * np.sin(y * 19 + ph[3])) * .022 * rough
    r, a = np.maximum(np.abs(U), np.abs(V)), np.arctan2(Y, X); out = 1 + .07 * np.sin(2 * a + ph[4]) + .05 * np.sin(3 * a + ph[5]) + .018 * np.sin(5 * a + ph[0])
    x, y = c[0] + X * out * rx, c[1] + Y * out * ry; Z = np.maximum(0, h(np.clip(r, 0, 1), a) + lump(x - c[0], y - c[1]) * ss(1, .82, r)); Z[r > .999] = 0
    K.grid(name, np.stack([x, y, Z], -1), np.linspace(0, 1, n), np.linspace(0, 1, n), mat, b_, lid(n), lid(n), lods=lods)
    for l in lods:                                                             # leave out triangles lying flat on the ground: they would flicker against the terrain
        k = len(K.faces[l]) - 1; key, nm, P_, U_, T_, bn = K.faces[l][k]; assert nm == name, nm; K.faces[l][k] = (key, nm, P_, U_, T_[P_[T_][:, :, 2].max(1) > .004], bn)
    from scipy.interpolate import LinearNDInterpolator as LI; f = LI(np.c_[x.ravel(), y.ravel()], Z.ravel(), 0.0); return lambda x, y: f(np.asarray(x, float), np.asarray(y, float))
def clod(K, name, c, s, seed, mat='earth', flat=.7, lods=(0, 1), key=None, tilt=None):
    j = np.random.default_rng(seed); n, m = 8, 5; f = j.uniform(.62, 1.2, (m, n)); q = np.linspace(0, np.pi, m) + np.r_[0, j.uniform(-.2, .2, m - 2), 0]; k = j.uniform(.7, 1.15, 3) * (1, 1, flat); R = rotm((0, 0, 1), j.uniform(0, 360)) if tilt is None else tilt
    P = np.array([[np.asarray(c) + R @ (V3(np.sin(q[i]) * np.cos(l * 2 * np.pi / n), np.sin(q[i]) * np.sin(l * 2 * np.pi / n), -np.cos(q[i])) * k * s * (f[i, l % n] if 0 < i < m - 1 else .85)) for l in range(n + 1)] for i in range(m)]); P[..., 2] = np.maximum(P[..., 2], 0.0)
    a, d = [np.arange(n + 1)] + [np.array([0, 2, 5, 8])] * 3, [np.arange(m)] + [np.array([0, 2, 4])] * 3; K.grid(name, P, np.linspace(0, 1, n + 1), np.linspace(0, 1, m), mat, b_, a, d, True, lods=lods, uvkey=key)
def clods(K, name, z, rx, ry, k, s, seed, c=(0, 0), r0=.6, r1=1.15, mats=('earth', 'earth', 'rubble')):
    j = np.random.default_rng(seed)
    for i in range(k): a, r = j.uniform(0, 6.283), j.uniform(r0, r1); x, y = c[0] + rx * r * np.cos(a), c[1] + ry * r * np.sin(a); q = s * j.uniform(.45, 1.3); clod(K, f'{name}{i}', (x, y, float(z(x, y)) + q * .15), q, seed * 97 + i, mats[i % len(mats)], lods=(0, 1) if q > s * .9 else (0,), key=f'cl{i % 5}{mats[i % len(mats)]}')

# ------------------------------------------------------------------ hand bones, measured from the full anatomical meshes (BodyParts3D, CC BY 4.0)
_N = np.load('/mnt/project-files/assets-src/revamp/concord/_shared/bones.npz'); FI = ('index', 'middle', 'ring', 'little'); _C = {}
def rings(bone, n=8, m=8):
    """sections of a long bone as (ends, ring points), first ring at the end nearer the shoulder"""
    if bone in _C: return _C[bone]
    V, F = _N[bone + '|V'].astype(float), _N[bone + '|F'].astype(int); o = V.mean(0); ax = np.linalg.svd(V - o, full_matrices=False)[2][0]; ax = ax if ax[1] < 0 else -ax; M = trimesh.Trimesh(V, F, process=False); t = (V - o) @ ax; lo, hi = t.min(), t.max(); x = nz(np.cross(ax, (0, 0, 1.))); y = np.cross(ax, x); T = np.r_[.03, .12, .28, .5, .72, .88, .97] if m == 7 else np.r_[.025, .07, .16, .32, .5, .68, .84, .93, .975][:m + 1]; R = []; A = np.arange(n) * 2 * np.pi / n
    for q in T:
        p = V[np.abs(t - (lo + (hi - lo) * q)) < (hi - lo) * .09]; cc_ = o + ax * (lo + (hi - lo) * q); g = p.mean(0) if len(p) > 3 else cc_; g = cc_ + (g - cc_) - ax * ((g - cc_) @ ax); D = x * np.cos(A)[:, None] + y * np.sin(A)[:, None]; L = .06; loc, ri, _ = M.ray.intersects_location(g + D * L, -D, multiple_hits=False); r = np.full(n, np.nan); r[ri] = L - np.linalg.norm(loc - (g + D * L)[ri], axis=1); k = ~np.isnan(r); r = np.interp(A, A[k], r[k], period=2 * np.pi) if k.any() else np.full(n, .003); r = np.clip(r, .0022, None); R.append(g + D * r[:, None])
    _C[bone] = (o + ax * lo, o + ax * hi, np.array(R)); return _C[bone]
def arm(K, name, at, up, palm, scale=1.6, curl=(35, 40, 30), spread=6, thumb=25, fore=1.0, bend=0, lods=(0, 1, 2, 3), jit=8, key=None):
    """a left forearm and hand: wrist-to-fingers along `up` with the palm turned to `palm`; `at` is where the forearm leaves the earth, `fore` how much of it shows"""
    j = rngof(name); key = key or 'hb'; W = V3(.253, .812, .119); d0 = nz(V3(.262, .72, .138) - W); p0 = nz(V3(0, .25, 1) - d0 * (V3(0, .25, 1) @ d0)); s0 = np.cross(d0, p0); up = nz(up); palm = nz(np.asarray(palm, float) - up * (np.asarray(palm) @ up)); Fr = np.stack([up, palm, np.cross(up, palm)], 1) @ np.stack([d0, p0, s0], 1).T; E = V3(.222, 1.045, .06); wrist = np.asarray(at) + up * 0; fl = np.linalg.norm(E - W) * scale * fore
    hb = rotm(s0, bend); place = lambda P: np.asarray(at) + up * fl + (np.asarray(P) - W) @ Fr.T * scale; X = rotm(np.cross(E - W, -d0), -np.degrees(np.arccos(nz(E - W) @ -d0))) if True else np.eye(3); X = X if nz(X @ (E - W)) @ -d0 > .99 else X.T
    def put(n, b, f, m=8, sec=(6, 4, 3, 3), rows=(6, 4, 3, 2), l=lods, k=8): K.loft(f'{name}{n}', list(place(f(rings(b, k, m)[2]))), 'bone', b_, secs=sec, rows=rows, caps=(1, 1), uvkey=f'{key}{n}', lods=l, dens=1.3)
    for b, n in (('Left radius', 'ra'), ('Left ulna', 'ul')):
        def f(R):
            R = W + (R - W) @ X.T; h = (R - W) @ -d0; lim = np.linalg.norm(E - W) * fore; return R + d0 * np.maximum(0, h - lim)[..., None]
        put(n, b, f, rows=(None, 6, 4, 2))
    f0 = lambda R: W + (R - W) @ hb.T
    for i, b in enumerate(('capitate', 'hamate', 'lunate', 'scaphoid', 'trapezium', 'trapezoid', 'triquetral')):
        V = _N[f'Left {b}|V'].astype(float); o = V.mean(0); r = (np.ptp(V, axis=0) / 2).mean() * 1.05; q = np.linspace(0, np.pi, 5); c = place(f0(o)); K.lathe(f'{name}c{i}', [(max(.001, r * scale * np.sin(a)), -r * scale * np.cos(a)) for a in q], c, up, 'bone', b_, n=6, secs=(None, 4), lods=(0, 1) if i in (0, 3) else (0,), uvkey=key + 'cp')
    O = {'index': 'second', 'middle': 'third', 'ring': 'fourth', 'little': 'fifth'}
    def finger(fi, ch, ang, sp, ax):
        G = [(np.eye(3), np.zeros(3))]; prev = None
        for k, b in enumerate(ch):
            a, e, R = rings(b, 8, 8); q, t = G[-1]
            if k: r = q @ rotm(ax, ang[k - 1]); pv = q @ a + t; q, t = r, pv - r @ a
            elif sp: r = rotm(p0, sp); q, t = r, a - r @ a
            G.append((q, t)); put(f'{fi[0]}{fi[1]}{k}', b, lambda P, q=q, t=t: f0(P @ q.T + t), l=tuple(x for x in lods if x < 3 or k in (0, 1)) if k < 3 else tuple(x for x in lods if x < 2))
    sg = -1 if (rotm(s0, 20) @ d0) @ p0 < 0 else 1
    for i, fi in enumerate(FI): c = [sg * (np.interp(i, [0, 3], [.85, 1.15]) * q + j.uniform(-jit, jit)) for q in curl]; finger(fi, [f'Left {O[fi]} metacarpal bone'] + [f'{p} phalanx of left {fi} finger' for p in ('Proximal', 'Middle', 'Distal')], c, (1.5 - i) * spread * (1 if (rotm(p0, 20) @ d0) @ V3(1, 0, 0) > d0[0] else -1), s0)
    ta = nz(np.cross(rings('Proximal phalanx of left thumb')[1] - rings('Proximal phalanx of left thumb')[0], V3(-.8, 0, .6))); finger('thumb', ['Left first metacarpal bone', 'Proximal phalanx of left thumb', 'Distal phalanx of left thumb'], [thumb * .6, thumb], 0, ta)
    return np.asarray(at) + up * fl, scale
def rib(K, name, c, R, size, w=.012, lods=(0, 1), key='rib'):
    """a rib lying in the plane of R's first two axes"""
    A = np.linspace(-.3, 2.35, 10); P = np.array([np.asarray(c) + R @ (V3(np.cos(a) * (1 - .10 * a), np.sin(a) * .82, .10 * a) * size) for a in A]); T = nz(np.gradient(P, axis=0)); n = R[:, 2]; k = 6; q = np.arange(k) * 2 * np.pi / k; ws = w * size / .16 * np.interp(np.linspace(0, 1, 10), [0, .1, .5, .9, 1], [.7, .85, 1, 1.1, .7])
    K.loft(name, [P[i] + np.cos(q)[:, None] * n * ws[i] + np.sin(q)[:, None] * nz(np.cross(T[i], n)) * ws[i] * .42 for i in range(10)], 'bone', b_, secs=(None, 4, 3, 3), rows=(None, 6, 4, 3), caps=(1, 1), uvkey=key, lods=lods)

# ------------------------------------------------------------------ one map set, several looks: each is built 12 m apart and moved home on export
STEP = 12.0
def emit_looks(K, slug, title, out, looks, size=2048):
    """looks: [(suffix or '', faces' tag)]; names of parts begin with the tag"""
    os.makedirs(out, exist_ok=True); [os.remove(f'{out}/{f}') for f in os.listdir(out)]; print(slug, len(K.charts), 'charts', round(K.pack(size)), 'px/m', flush=True); em = B.bake(K, out, mud=.3, painters=PAINT); F = K.faces; facts = {}
    for i, (suf, tag) in enumerate(looks):
        K.faces = [[f for f in F[l] if f[1].startswith(tag + '_')] for l in range(4)]; tr = {}
        for l in range(4):
            m = K.mesh(l, [b_]); m['P'][:, 0] -= STEP * i; m['P'][:, 1] = np.maximum(m['P'][:, 1], 0); tr[f'lod{l}'] = export.write(f'{out}/{slug}{suf}_lod{l}.glb', title, m, None, None, em)
            if l == 0: bb = [m['P'].min(0).round(3).tolist(), m['P'].max(0).round(3).tolist()]
        facts[suf[1:] or 'base'] = dict(triangles=tr, bbox_m=dict(min=bb[0], max=bb[1])); print(suf or 'base', tr, bb, flush=True)
    K.faces = F; json.dump(dict(name=title, slug=slug, texture=size, looks=facts), open(out + '/facts.json', 'w'), indent=1)
