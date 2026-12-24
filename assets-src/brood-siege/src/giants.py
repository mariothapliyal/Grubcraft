"""Shared parts for the giant Brood creatures, heroes and siege beasts, on top of the Chitin Guard thread's creature kit
(creature_kit.py here is a copy of its file; take its newer versions as they come).

Adds: Giant (mirrored L/R parts sharing one patch of texture, the game importer's file names, a size report against
the current model), overlapping back plates, soft and ringed body tubes, whole insect legs, heads' small parts,
and the larval-skin, acid-sac, membrane, resin and cloth surfaces.
"""
import argparse, copy, glob, os, sys, threading
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import creature_kit as CK
from creature_kit import *
np.seterr(divide='ignore', invalid='ignore')
SRC = '/mnt/project-files/assets-src/grubcraft/'
MX = V(-1, 1, 1)
def swap(b):
    if b[0] == 'L' and b[1:2].isdigit(): return 'R' + b[1:]
    return b.replace('.L', '.R')
def swapw(w):
    if isinstance(w, str): return swap(w)
    return lambda P: {swap(k): v for k, v in w(P * MX).items()}
def mirf(fn):
    f = lambda u, v: fn(u, v) * MX
    if getattr(fn, 'share', None): f.share = fn.share
    return f
def rz(deg):
    a = np.radians(deg); return np.array([[np.cos(a), -np.sin(a), 0], [np.sin(a), np.cos(a), 0], [0, 0, 1.0]])
def rx(deg):
    a = np.radians(deg); return np.array([[1.0, 0, 0], [0, np.cos(a), -np.sin(a)], [0, np.sin(a), np.cos(a)]])
def lerp(a, b, t): return a + (b - a) * t
def curve(*kn):
    from scipy.interpolate import PchipInterpolator
    x, y = zip(*kn); p = PchipInterpolator(x, y); return lambda t: p(clamp(t, x[0], x[-1]))

_tl = threading.local()
class Giant(Creature):
    def __init__(s, name, rig):
        super().__init__(name, SRC + rig); s.old = SRC + rig
    def add2(s, name, fn, lods, mat, weight, inst=None, **kw):
        """A left-side part and its mirror on the right, sharing texture. inst: more copies, each mirrored too."""
        base = inst or [(fn, weight)]
        return s.add(name, base[0][0], lods, mat, base[0][1], inst=[x for f, w in base for x in ((f, w), (mirf(f), swapw(w)))], **kw)
    def add(s, name, fn, lods, mat, weight, inst=None, **kw):
        if fn is None: fn, weight = inst[0]
        return super().add(name, fn, lods, mat, weight, inst=inst, **kw)
    _baking = False
    def mesh_part(s, p, l, fn, w):              # parts that exist only at the far levels are painted from their first level
        if s._baking and p.lods[l] is None: l = next(i for i in range(4) if p.lods[i] is not None); _tl.far = True
        return super().mesh_part(p, l, fn, w)
    def bake(s, ss=1, rays=48):
        near = s.mesh(0); s.mesh = lambda l: near; s._baking = True
        try: return super().bake(ss, rays)
        finally: del s.mesh; s._baking = False
    ao_off = .012       # metres the occlusion rays start above the skin, so the coarser mesh does not shade itself
    def occlusion(s, ray, P, N, n):
        if getattr(_tl, 'far', False): _tl.far = False; return np.full(P.shape[:2], .8)        # they sit inside the near parts
        return super().occlusion(ray, P + N * s.ao_off, N, n)
    def write(s, ms, path, lod):
        CK.write_glb(s, ms, path, clips=lod == 0)
    def main(s):
        a = argparse.ArgumentParser(); a.add_argument('out'); a.add_argument('--size', type=int, default=2048); a.add_argument('--ss', type=int, default=1)
        a.add_argument('--rays', type=int, default=40); a.add_argument('--no-tex', action='store_true'); a.add_argument('-v', action='store_true'); a = a.parse_args()
        from PIL import Image
        os.makedirs(a.out, exist_ok=True); t0 = time.time(); s.layout(a.size); tri = []
        for l in range(4):
            ms = s.mesh(l); tri.append(sum(len(m['F']) for m in ms)); s.write(ms, f'{a.out}/{s.name}_lod{l}.glb', l)
            if l == 0: P = yup(np.concatenate([m['P'] for m in ms])); lo, hi = P.min(0), P.max(0)
            if a.v:
                c = {}
                for m in ms: c[m['name']] = c.get(m['name'], 0) + len(m['F'])
                print(l, dict(sorted(c.items(), key=lambda x: -x[1])))
        j = s.rig[0]; at = j['accessors'][j['meshes'][0]['primitives'][0]['attributes']['POSITION']]
        print(s.name, 'triangles', tri, '\n  size now', np.round(lo, 2), np.round(hi, 2), '\n  size old', np.round(at['min'], 2), np.round(at['max'], 2), 'height %+.1f%%' % (100 * ((hi - lo)[1] / (at['max'][1] - at['min'][1]) - 1)))
        print('  holes', {l: s.back_faces(l, 120000) for l in (0, 1, 2)})
        if not a.no_tex:
            m = s.bake(a.ss, a.rays); im = lambda x: Image.fromarray((clamp(x) * 255 + .5).astype(np.uint8))
            for k in ('albedo', 'normal', 'orm', 'team', 'emissive'): im(to_srgb(m[k]) if k in ('albedo', 'emissive') else m[k]).save(f'{a.out}/{k}.png')
        print('  built in %.0f s' % (time.time() - t0))

# ------------------------------------------------------------------------------------------ surfaces
def sc(mat, k):
    """The same surface at another scale: features k times larger."""
    def m(c):
        d = copy.copy(c); d.P = c.P / k; d.f = {n: (np.asarray(x) / k if n in ('edge', 'len', 'back') else x) for n, x in c.f.items()}
        r = dict(mat(d)); r['h'] = r['h'] * k; return r
    return m
def blend_mat(a, b, key):
    def m(c):
        x, y = a(c), b(c); w = c.get(key); return {k: mix(x[k], y[k], w) for k in x}
    return m
AMB = dict(tone=('#6d3410', '#b56f25'), edge=('#c08038', '#dcb27a'))
RED = ('#4a140c', '#8c2f18')
LIME = '#a8e05a'
def lime_glow(r, w, k=.5, col='#7fae3c'):
    r['col'] = mix(r['col'], srgb(col), w); r['emis'] = r['emis'] + (np.asarray(w) * k)[..., None] * srgb(LIME); return r
def paint(c, col, h, rough, t, wear=1.0):
    """Worn team paint over soft skin."""
    P = c.P; worn = smooth(.55, .85, noise(P, 26, 1, 3) * .75 + .15); t = clamp(t) * (1 - .8 * worn * wear)
    sh = clamp(.74 + .09 * noise(P, 5, 1, 3) + .06 * noise(P, 34, 2, 2) + 30 * np.clip(h, -.006, .003)); return mix(col, sh[..., None] * np.ones(3) * .84, t), h + t * .0004, rough + .08 * t, t
def larval(tone=('#a98a5a', '#e6d6a6'), team=None, wet=1.0):
    """Stretched larval skin: cream, waxy, wrinkled into the creases, veins under it. feat: crease 0..1, larva 0..1
    (a lit grub pressing from inside), phase (0..1 along one ring)."""
    def m(c):
        P, N = c.P, c.N; n1 = noise(P, 5, 2, 4); n2 = noise(P, 24, 3, 3); n3 = noise(P, 100, 1, 2); cr_ = c.get('crease')
        wr = noise(P, 15, 5, 3, stretch=(.45, 3.2, .45)); wr = np.abs(wr); wrk = np.maximum(1 - wr / .16, 0) * smooth(-.4, .5, n1 + cr_)
        d, i = cells(P, .021, 8); por = 1 - smooth(.0008, .0052, d[..., 0])
        h = n2 * .0014 + n3 * .00022 - wrk * .0017 - por * .0009 + scan(P, N, 'Leather030', .2) * .0006
        col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.62 + .34 * n1 + .16 * n2 - .35 * wrk))
        ve = np.maximum(1 - np.abs(noise(P, 6.5, 4, 3)) / .055, 0) * smooth(-.25, .35, noise(P, 3, 0, 2)); vf = np.maximum(1 - np.abs(noise(P, 15, 0, 3)) / .06, 0) * smooth(0, .6, n1)
        col = mix(col, srgb('#7b5a78'), clamp(ve * .55 + vf * .35)); h = h + ve * .0014
        col = mix(col, srgb('#c78f7a'), clamp(.3 * smooth(.1, .9, noise(P, 4, 3, 3))))
        col = mix(col, srgb('#6a3a50'), clamp(cr_ * (.85 + .3 * n2)) * .8); col = mix(col, srgb('#7a5430'), por * .5)
        rough = mix(.46, .2, clamp(wet * smooth(-.5, .6, noise(P, 7, 5, 2)))) + .08 * np.abs(n3) - .08 * cr_; t = c.zero
        if team is not None: col, h, rough, t = paint(c, col, h, rough, team(c) * (1 - .9 * cr_))
        r = out(c, h, col, rough, 0, t); L = c.get('larva')
        if np.max(L) > 0:                       # grubs behind the skin: lit from within, their rings and dark heads showing
            seg = c.get('lring'); glow = clamp(L * (.86 + .14 * seg)); r['col'] = mix(r['col'], mix(srgb('#86a53a'), srgb('#bcd968'), seg), clamp(L * 1.2) * .85); r['team'] = r['team'] * (1 - clamp(L * 1.5))
            r['emis'] = (glow ** 1.5 * .55 * (1 - .5 * ve))[..., None] * srgb(LIME); r['h'] = r['h'] + seg * L * .003
        g = clamp(.5 * smooth(.35, .0, P[..., 2]) * (.7 + .6 * n2)); r['col'] = mix(r['col'], srgb('#4d3a28'), g); r['rough'] = mix(r['rough'], .75, g); r['team'] = r['team'] * (1 - .5 * g)
        return r
    return m
def sac_mat(lo='#3f6417', hi='#a9cf4c', glow=.38, vein='#2c3a12'):
    """A tight wet bag of glowing acid or jelly: veins, bubbles, brighter where it is thin."""
    def m(c):
        P = c.P; n1 = noise(P, 7, 2, 3); n2 = noise(P, 28, 1, 3); ve = np.maximum(1 - np.abs(noise(P, 9, 4, 3)) / .06, 0); vf = np.maximum(1 - np.abs(noise(P, 21, 0, 2)) / .07, 0) * .5
        d, i = cells(P, .045, 9); r_ = .012 * (.4 + np.random.default_rng(2).random(i.max() + 1)[i[..., 0]]); bub = 1 - smooth(r_ * .8, r_, d[..., 0]); w = clamp(ve + vf)
        col = mix(srgb(lo), srgb(hi), clamp(.55 + .3 * n1 + .15 * n2 + .25 * bub)); col = mix(col, srgb(vein), w * .7)
        e = clamp(.75 + .35 * n1 + .3 * bub - .8 * w) * glow; return out(c, ve * .003 + vf * .001 + n2 * .0008 + bub * .0006, col, .09 + .05 * np.abs(n2) + .1 * w, emis=e[..., None] * srgb(LIME))
    return m
def membrane(lo='#3a2740', hi='#8d6b7c', vein='#24131f', cell=.075, team=None, rough=.4):
    """Wing or veil skin: thin, dry, leaded with veins, paler and torn at the edge. feat: edge, root (0..1 from the root)."""
    def m(c):
        P = c.P; n1 = noise(P, 5, 1, 4); n2 = noise(P, 26, 3, 3); d, i = cells(P + .012 * np.stack([n2, n1, n2], -1), cell, 4); w = 1 - smooth(.0, .0055, d[..., 1] - d[..., 0])
        lng = c.get('rib'); w = clamp(np.maximum(w * .8, lng)); fold = noise(P, 34, 5, 3, stretch=(2, 2, .4)); e = c.get('edge', 1.0)
        id_ = np.random.default_rng(3).random(i.max() + 1)[i[..., 0]]; col = mix(srgb(lo), srgb(hi), clamp(.45 + .3 * n1 + .3 * (id_ - .5) + .1 * fold))
        col = mix(col, srgb('#c9a98a'), (1 - smooth(.004, .03, e + .01 * n2)) * .5); col = mix(col, srgb(vein), w * .85); t = c.zero; h = w * .0028 + fold * .0006 + n2 * .0004; rg = rough + .1 * n2 - .12 * w
        if team is not None: col, h, rg, t = paint(c, col, h, rg, team(c) * (1 - .7 * w), .7)
        return out(c, h, col, rg, 0, t)
    return m
def cloth(team=None, tone=('#5d4a35', '#8b7352')):
    """Coarse woven cloth, frayed and stained."""
    def m(c):
        P, N = c.P, c.N; s = scan(P, N, 'Fabric030', .16); n1 = noise(P, 4, 1, 4); n2 = noise(P, 20, 2, 3); e = c.get('edge', 1.0); col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.5 + .3 * n1 + .15 * s)); h = s * .0012 + n2 * .0012
        t = c.zero
        if team is not None: t = clamp(team(c)) * (1 - .5 * smooth(.5, 1, n1 + .3 * n2)); col = mix(col, clamp(.72 + .12 * n1 + .1 * s)[..., None] * np.ones(3) * .85, t)
        st = clamp((1 - smooth(.0, .07, e + .02 * n2)) * .8 + .35 * smooth(.3, 1, n1)); col = mix(col, srgb('#3a2a1c'), st * .6); return out(c, h, col, .82, 0, t * (1 - .6 * st))
    return m
def resin(lo='#5a2508', hi='#c06a1c'):
    """Cast resin planking: flowed, glassy, with grit, bubbles and foot-worn dull tracks. feat: edge, wear."""
    def m(c):
        P = c.P; fl = noise(P, 5, 2, 4, stretch=(1.6, .35, 1.6)); n2 = noise(P, 26, 1, 3); d, i = cells(P, .05, 7); b = 1 - smooth(.004, .009, d[..., 0]); e = c.get('edge', 1.0); w = clamp(c.get('wear') * (.6 + .5 * n2)); st = np.abs(np.sin(9 * fl + 2 * n2))
        col = mix(srgb(lo), srgb(hi), clamp(.45 + .35 * fl + .15 * n2)); col = mix(col, srgb('#2c1206'), (1 - smooth(.0, .025, e)) * .6 + .25 * (st < .12)); col = mix(col, srgb('#eab45e'), b * .4); col = mix(col, srgb('#6e563c'), w * .7)
        return out(c, fl * .004 + n2 * .001 + b * .0012 - w * .001, col, mix(.16, .7, w) + .06 * np.abs(n2))
    return m
FLESH_ = flesh()

# ------------------------------------------------------------------------------------------ bodies
def ringed(path, R, n, g=.09, h=.05, soft=False, **kw):
    """A body tube of n rings. Hard: each ring laps over the next with skin between. soft: swollen larval folds.
    R(t): radius in metres; g, h: groove depth and lip height as shares of the radius."""
    w = 1 / n; pr = [(0, 0)]
    for k in range(n):
        a, b = k * w, (k + 1) * w; r = lambda t: float(R(t))
        if soft: pr += [(a + .03 * w, r(a) * (1 - g)), (a + .16 * w, r(a + .16 * w) * (1 - .35 * g)), (a + .5 * w, r(a + .5 * w)), (a + .84 * w, r(a + .84 * w) * (1 - .35 * g))] + ([(b - .0 * w, r(b) * (1 - g * .9))] if k == n - 1 else [])
        else: pr += [(a + .08 * w, r(a) * (1 - g)), (a + .24 * w, r(a + .24 * w)), (b - .14 * w, r(b) * (1 + h)), (b - .03 * w, r(b) * (1 + h * .6))] + ([(b - .07 * w, r(b) * (1 - g))] if k < n - 1 else [])
    pr.append((1, 0)); f = sweep(path, pr, **kw); per = 4 if soft else 5; m = len(f.kv)
    pick = lambda ix: f.kv[np.unique(np.r_[0, [min(1 + per * k + i, m - 2) for k in range(n) for i in ix], m - 1])]
    f.k0 = f.kv; f.k1 = pick((0, 2)) if soft else pick((1, 3)); f.k2 = f.kv[np.unique(np.r_[0, 1, [min(1 + per * k + 2, m - 2) for k in range(n)][:: max(1, n // 5)], m - 2, m - 1])]
    f.k3 = f.kv[np.unique(np.r_[0, 1, 1 + per * (n // 2), m - 2, m - 1])]
    def feat(u, v):
        t = f.t_of(v); q = np.mod(clamp(t, 0, .9999) * n, 1.0); i = np.floor(clamp(t, 0, .9999) * n)
        d = np.minimum(q, 1 - q)
        return dict(t=t, k=q, i=i, len=path.length, edge=np.maximum((1 - q) * w * path.length - .003, 0), crease=smooth(.13, .02, d), skin=np.maximum(smooth(.20, .08, q), smooth(.94, .985, q)), dirt=.4 * smooth(.3, .1, q))
    f.feat = feat; return f
def tube_lods(f, n0=24, n1=14, n2=9, n3=6): return ((n0, f.k0), (n1, f.k1), (n2, f.k2), (n3, f.k3))

def backplate(path, R, t0, t1, a0=-10, a1=190, lift=.01, rise=.03, thick=.02, bow=.0, flare=.0, lobes=0.0, keel=0.0, hump=0.0, share=.74, edge=.05, notch=0.0):
    """One curved plate over the back of a body: from t0 to t1 along the path, a0..a1 degrees round it (90 = top).
    R(t)->(across, up) radii. It rises to its back edge by `rise`; bow pushes the middle of the back edge out; flare turns the
    skirts outward; lobes makes wavy pleats down the skirts; keel a ridge along the top."""
    def Q(v, t):
        a = np.radians(a0 + (a1 - a0) * t); mid = np.sin(np.pi * t)
        s = t0 + (t1 - t0) * (v * (1 + (bow * (mid - .5) + notch * np.exp(-((t - .5) / .06) ** 2) * -1) * v)); C, D, S, U = path.at(s); r1, r2 = R(clamp(s))
        sk = np.abs(2 * t - 1) ** 6; l = lift + rise * v ** 1.6 + flare * sk + hump * np.sin(np.pi * v) * mid + keel * np.exp(-((t - .5) / .035) ** 2) * (.4 + .6 * v) + lobes * sk * np.sin(v * 2 * np.pi)
        return C + S * ((r1 + l) * np.cos(a))[..., None] + U * ((r2 + l) * np.sin(a))[..., None]
    c0 = path.at(np.array((t0 + t1) / 2))[0]
    def QN(v, t):
        p = Q(v, t); n = plate_normal(Q, v, t); return p, n * np.sign((n * (Q(clamp(v, .01, .99), clamp(t, .01, .99)) - path.at(t0 + (t1 - t0) * v)[0])).sum(-1, keepdims=True) + 1e-12)
    f = slab(QN, thick, share=share, edge=edge, edge_s=.07); q = Q(np.full(40, .8), np.linspace(0, 1, 40)); W = np.linalg.norm(np.diff(q, axis=0), axis=1).sum(); L = np.linalg.norm(Q(np.array(1.), np.array(.5)) - Q(np.array(0.), np.array(.5)))
    def feat(u, v):
        t = np.where(u <= share, u / share, 1 - (u - share) / (1 - share)); inner = (u > share) * 1.0; e = np.minimum(np.minimum(t, 1 - t) * W, (1 - v) * L)
        return dict(edge=np.maximum(e, 0), t=t, v=v, inner=inner, growth=np.sin(v * 9 * np.pi + 2 * np.sin(5 * t)) * smooth(.4, 1, v) * .8, dirt=.45 * smooth(.15, 0, v), rib=np.sin(t * 13 * np.pi * 2))
    f.feat = feat; f.W, f.L = W, L; return f
def plate_lods(f, a=15, b=7, l3=True, l2=True):
    s = f.share; return ((slab_us(a + a % 2, s, .05, 4), slab_vs(b + 2, .07)), (slab_us(10 if a > 13 else 8, s, .05, 4 if a > 13 else 2), [0, .06, .4, .75, .93, 1] if a > 18 else [0, .06, .5, .93, 1]), ([0, s * .18, s * .5, s * .82, s, 1] if a < 12 else [0, s * .1, s * .3, s * .5, s * .7, s * .9, s, 1], [0, .5, 1]) if l2 else None, ([0, s * .3, s * .7, s, 1], [0, 1]) if l3 else None)
def band(lo=.18, hi=.88): return lambda c: smooth(lo, lo + .06, c.get('v') + .02 * noise(c.P, 22, 3, 3)) * smooth(hi + .05, hi, c.get('v') + .02 * noise(c.P, 22, 3, 3)) * (1 - c.get('inner'))

def blob(c, r, R=None, xs=None):
    c = np.array(c, float); r = np.array(r, float); R = np.eye(3) if R is None else R
    def fn(u, v):
        a = 2 * np.pi * np.asarray(u, float); th = np.pi * v; p = np.stack([np.sin(th) * np.cos(a), np.sin(th) * np.sin(a), np.cos(th)], -1)
        if xs is not None: p = p * xs(p)[..., None]
        return c + (p * r) @ R.T
    return fn
def frame(d, up=(0, 0, 1)):
    """Matrix whose third column is d: stands a blob's pole along d."""
    d = unit(np.array(d, float)); s = np.cross(np.array(up, float), d); s = unit(s if np.linalg.norm(s) > .05 else np.cross(V(0, 1, 0), d)); return np.stack([s, np.cross(d, s), d], 1)
def chain(bones, P, bl):
    """Weights of soft skin along a jointed limb, blending over +-bl metres at each joint."""
    P = np.array(P); d = np.diff(P, axis=0); L = np.linalg.norm(d, axis=1); st = np.r_[0, np.cumsum(L)]
    def w(X):
        best = np.full(len(X), 1e9); s = np.zeros(len(X))
        for i in range(len(L)):
            t = clamp(((X - P[i]) @ d[i]) / L[i] ** 2); r = np.linalg.norm(P[i] + t[:, None] * d[i] - X, axis=1); k = r < best; best[k] = r[k]; s[k] = (st[i] + t * L[i])[k]
        o = {}; up = np.ones(len(X))
        for i, b in enumerate(bones):
            nx = smooth(st[i + 1] - bl, st[i + 1] + bl, s) if i < len(bones) - 1 else np.zeros(len(X)); o[b] = up * (1 - nx); up = up * nx
        return o
    return w
def along_y(bones, ys, bl):
    """bones[0] in front of ys[0], bones[1] up to ys[1]...; blends over +-bl."""
    def w(X):
        o = {}; up = np.ones(len(X))
        for i, b in enumerate(bones):
            nx = smooth(ys[i] - bl, ys[i] + bl, X[:, 1]) if i < len(bones) - 1 else np.zeros(len(X)); o[b] = up * (1 - nx); up = up * nx
        return o
    return w

# ------------------------------------------------------------------------------------------ legs
def sl(kv): n = len(kv); return kv[np.r_[0, 1, 4, 5:n - 5, n - 5, n - 2, n - 1]]
def s2(kv): return kv[[0, 4, len(kv) // 2, -5, -1]]
def s3(kv): return kv[[0, 5, -6, -1]]
def ridged(k, amt, ph=0.0): return lambda a, t: 1 + amt * np.abs(np.cos(k * a / 2 + ph)) ** 6
def limb_feat(f, L, k=1.0):
    def g(u, v):
        t = f.t_of(v); ins = np.minimum(v, 1 - v); e = np.minimum(t - f.a, f.b - t); return dict(edge=np.maximum(e, 0) * L, t=t, dirt=.5 * (ins < .12), growth=.6 * np.sin(t * L * 420 / k) * smooth(.05 * k, 0, e * L))
    return g
SEG = chitin(tone=BLACKENED, rim=.022, pit=.015, mud=.5, grain=(1, 1, .4)); KNEE = chitin(rim=.016, pit=.012, pit_h=.0008, mud=.25, **AMB); CLAW = horn_mat('#3b1b10', '#a86a2a', '#120a07', rings=5)
BR = ('coxa', 'femur', 'tibia', 'tarsus')
def armour(G, name, path, body, a, b, q, mat, w, n=11, xs=None, rx=1.0, ry=1.0, dens=.95, l3=True, k=None):
    """One hard limb tube with thick rolled ends."""
    f = sleeve(path, [(t, r * q) for t, r in body], a, b, lip=.012 * q, depth=.042 * q, rx=rx, ry=ry, xs=xs); f.a, f.b = a, b
    G.add2(name, f, ((n, np.delete(f.kv, [3, -4])), (max(6, n * 7 // 10), sl(f.kv)), (5 if n > 9 else 4, s2(f.kv)), (3, s3(f.kv)) if l3 else None), sc(mat, k or q), w, feat=limb_feat(f, path.length, q), dens=dens); return f
def leg(G, n, pts, q, claws=3, thorns=4, mat=SEG, knee=KNEE, dens=1.0, foot=.034, fat=1.0, beads=5, clawl=1.0):
    """A whole walking leg (and its mirror): soft limb inside, hip collar, thigh, kneecap, thorned shin, beaded foot, claws.
    q scales its thickness; 1 = a thigh of 0.1 m."""
    hip, co, kn, an, ft = [np.array(p, float) for p in pts]; bn = [f'{n}.{x}' for x in BR]; sx = 1; dn = dens / q ** .35
    inner = Path([hip, co, kn, an, ft], straight=True); k = inner.knots
    r = [(0, 0), (0, .085), (k[1] * .6, .085), (k[1], .070), (k[1] + .06, .058), (k[2] - .05, .052), (k[2], .058), (k[2] + .05, .044), (k[3] - .03, .036), (k[3], .036), (k[3] + .04, .026), (.93, .014), (.95, 0)]
    ff = sweep(inner, [(a, b * q) for a, b in r]); kv = np.unique(ff.kv)
    G.add2('Flesh' + n, ff, ((8, kv), (6, kv[[0, 1, 3, 5, 6, 7, 9, 12]]), (4, kv[[0, 5, 9, 12]]), None), sc(flesh(fold=85, amp=.0028), q), chain(bn, [hip, co, kn, an, ft], .045 * q), feat=lambda u, v: dict(len=inner.length), dens=.6 * dn)
    hp = Path([hip, co], straight=True); e = min(.35, .02 * q / hp.length + .06); armour(G, 'Coxa' + n, hp, [(0, .105), (.4, .118), (.8, .108), (1, .098)], -e, 1 + e, q, mat, bn[0], n=9, xs=ridged(3, .06, sx), dens=.7 * dn, l3=False)
    fp = Path([co, co + (kn - co) * .5 + V(0, 0, .028 * q), kn]); armour(G, 'Femur' + n, fp, [(0, .078), (.18, .094 * fat), (.45, .106 * fat), (.72, .096 * fat), (.9, .082), (1, .080)], .10, .90, q, mat, bn[1], xs=ridged(3, .09, 1.5), rx=.86, ry=1.10, dens=.95 * dn, l3=False)
    od = unit(unit(kn - co) - unit(an - kn)); od = unit(od + V(.15, 0, .25)); sd = unit(np.cross(od, unit(an - co))); al = np.cross(sd, od); R = np.stack([sd, al, od], 1)
    def cap(u, v, c=kn + od * .006 * q):
        a = 2 * np.pi * u; x = [0, .2, .45, .62, .70, .76, .84, .985, 1]; f = np.interp(v, x, [0, .42, .80, 1.0, 1.03, 1.0, .90, .70, 0]); h = np.interp(v, x, [1.0, .93, .66, .22, .02, -.10, -.02, .30, .5]); m = 1 + .05 * np.sin(3 * a + 1) + .03 * np.sin(7 * a)
        h = h + .10 * np.exp(-(np.cos(a) * f / .16) ** 2) * (v < .6) * smooth(0, .3, f); return c + (np.stack([f * m * np.cos(a) * .082, f * m * np.sin(a) * .104, h * .072], -1) * q * (.5 + .5 * fat)) @ R.T
    G.add2('Knee' + n, cap, ((12, [0, .2, .33, .45, .58, .70, .77, 1]), (8, [0, .25, .5, .70, 1]), (5, [0, .35, .70, 1]), None), sc(knee, q), lambda P: {bn[1]: np.full(len(P), .5), bn[2]: np.full(len(P), .5)},
           feat=lambda u, v: dict(edge=np.abs(v - .70) * .17 * q, growth=np.sin(v * 60) * smooth(.3, .6, v) * (v < .7)), dens=dn)
    tp = Path([kn, kn + (an - kn) * .5 + V(.012 * q, 0, 0), an]); armour(G, 'Tibia' + n, tp, [(0, .056), (.12, .066), (.4, .058), (.75, .064), (.93, .076), (1, .078)], .09, .93, q, mat, bn[2], n=10, xs=ridged(4, .10, .3), dens=.95 * dn, l3=False)
    if thorns:
        th = []; outw = unit(V(1, -.15, .12)); rng = np.random.default_rng(7 + int(n[1])); dt = unit(an - kn)
        for j, t in enumerate(np.linspace(.22, .84, thorns)):
            for side in (0, 1):
                dr = unit(outw * (.9 if side == 0 else .25) + V(0, (.35 if side == 0 else 1.0) * (1 if j % 2 else -1) * (.6 if side == 0 else 1), 0) + dt * .45); b = kn + (an - kn) * (t + rng.uniform(-.03, .03)); ln = rng.uniform(.075, .12) * q * (.8 + .4 * t)
                e0 = b + unit(dr - dt * dr.dot(dt)) * .046 * q; th.append((spike(e0, e0 + dr * ln, .0175 * q, bend=dt * .12, sink=.012 * q, tip_r=.0012 * q, n=4), bn[2]))
        G.add2('Thorns' + n, None, ((5, skn(th[0][0], [.45])), (3, skn(th[0][0], [])), None, None), sc(CLAW, q), None, inst=th, feat=lambda u, v: dict(t=v), dens=dn)
    tq = Path([an, ft + V(0, 0, .030 * q)], straight=True); pr = [(.02, 0), (.02, .036)]; nb = beads
    for j in range(nb):
        a, b = .02 + .93 * j / nb, .02 + .93 * (j + 1) / nb; R0 = (.048 - .0042 * j * 5 / nb) * (.6 + .4 * fat); w = b - a
        pr += [(a + .065 * w, R0 * .66), (a + .27 * w, R0 * .78), (b - .11 * w, R0 * 1.16), (b - .02 * w, R0 * 1.06)] + ([(b - .01 * w, R0 * .55)] if j < nb - 1 else [])
    ta = sweep(tq, [(a, b * q) for a, b in pr] + [(.985, 0)], xs=ridged(4, .10, .3)); m = len(ta.kv)
    G.add2('Tarsus' + n, ta, ((8, np.delete(ta.kv, [3 + 5 * j for j in range(nb)])), (6, ta.kv[np.r_[0, [i for j in range(nb) for i in (2 + 5 * j, 4 + 5 * j)], -2, -1]]), (4, ta.kv[[0, 1, m // 2, -2, -1]]), None), sc(mat, q), bn[3],
           feat=lambda u, v: dict(edge=.05 * q * (1 - np.mod((ta.t_of(v) - .02) / .93 * nb, 1.0)), dirt=.35 + .5 * smooth(.55, 1, v)), dens=.9 * dn)
    fl = sweep(inner, [(0, 0), (0, .12 * q), (k[1], .118 * q), (k[2], .098 * q), (k[3], .078 * q), (k[3] + .02, .056 * q), (.97, .060 * q), (1, 0)])      # far away the whole leg is one tube
    G.add2('Farleg' + n, fl, (None, None, None, (4, fl.kv[[0, 1, 2, 3, 4, 6, 7]])), sc(mat, q), chain(bn, [hip, co, kn, an, ft], .02 * q), feat=lambda u, v: dict(edge=.1), dens=.35 * dn)
    if claws:
        g = ft + V(0, 0, foot * q); cl = []
        for ang in ((-38, 26, 160) if claws == 3 else (-50, -8, 32, 160)):
            d = rz(ang) @ V(0, -1, 0); L = (.135 if ang != 160 else .085) * q * clawl; cl.append((spike(g, g + d * L - V(0, 0, foot * q), .021 * q * (.6 + .4 * fat), bend=(0, 0, .24), sink=.012 * q, tip_r=.0016 * q, n=6), bn[3]))
        G.add2('Claws' + n, None, ((6, skn(cl[0][0], [.25, .5, .78])), (4, skn(cl[0][0], [.45])), (3, skn(cl[0][0], [.4])), None), sc(CLAW, q), None, inst=cl, feat=lambda u, v: dict(t=v), dens=1.1 * dn)

# ------------------------------------------------------------------------------------------ small head parts
def spikes(G, name, items, mat, two=False, lods=None, dens=1.0, l2=True, l3=False, nu=7, nv=6, feat=None):
    """Several horns or teeth sharing one patch: items = [(spike, bone)]."""
    f = items[0][0]; X = np.linspace(.06, .95, nv)
    L = lods or ((nu, skn(f, X)), (max(3, nu * 2 // 3), skn(f, X[1::2])), (3, skn(f, [.5])) if l2 else None, (3, skn(f, [])) if l3 else None)
    (G.add2 if two else G.add)(name, f, L, mat, items[0][1], inst=items, feat=feat or (lambda u, v: dict(t=v)), dens=dens)
def eyes(G, c, r, deg=-20, k=1.0, socket=True, dens=1.5, glow=LIME, bone='Head'):
    r = np.array(r, float); G.add2('Eye', blob(c, r, rz(deg)), ((14, 9), (9, 6), (6, 4), (4, 3)), sc(eye_mat(glow), k), bone, dens=dens)
    if socket:
        c = np.array(c, float); ep = [c + rz(deg) @ V(r[0] * .15, r[1] * 1.12 * np.cos(a), r[2] * 1.12 * np.sin(a)) for a in np.linspace(0, 2 * np.pi, 17)]; w = max(r) * .24
        G.add2('Socket', sweep(Path(ep, up=(1, 0, 0)), [(0, w * .8), (.25, w * 1.15), (.5, w * .75), (.75, w * .9), (1, w * .8)]), ((6, 14), (4, 9), None, None), sc(chitin(tone=BLACKENED, rim=.0, pit=.009, pit_h=.0007), k), bone)
JAW = horn_mat('#3c1a0d', '#8f5220', '#140a07', rings=8, tip_at=.6)
def jaws(G, base, tip, r, bend, k=1.0, teeth=3.4, nv=12, flat=.62, bone='Mand.L', nu=9, mat=JAW, amp=.34):
    f = spike(base, tip, r, bend=bend, flat=flat, sink=r * .6, tip_r=.004 * k, xs=lambda a, t: 1 + amp * np.exp(-((np.cos(a) * np.sign(1.) + 1) / .25) ** 2) * np.maximum(0, np.sin(t * teeth * 2 * np.pi)) * smooth(.15, .3, t) * smooth(.95, .8, t), n=nv)
    G.add2('Jaw', f, ((nu, skn(f, np.linspace(.05, .96, nv))), (max(6, nu * 2 // 3), skn(f, [.15, .3, .45, .62, .8])), (4, skn(f, [.5])), (3, skn(f, []))), sc(mat, k), bone, feat=lambda u, v: dict(t=v), dens=1.2); return f
def antennae(G, p0, p1, p2, r, k=1.0, beads=9, club=1.0, thin=.5):
    """A jointed stalk and a beaded whip, on the Ant.L1 and Ant.L2 bones."""
    p0, p1, p2 = [np.array(p, float) for p in (p0, p1, p2)]; m = chitin(tone=BLACKENED, rim=0, pit=.008, pit_h=.0004); L = np.linalg.norm(p1 - p0)
    a = sweep(Path([p0 - (p1 - p0) * .12, (p0 + p1) / 2 + V(L * .05, 0, 0), p1]), [(0, 0), (0, r * 1.2), (.14, r * 1.35), (.2, r), (.55, r * .85), (.9, r * 1.1), (.98, r * .9), (1, 0)])
    G.add2('Scape', a, ((7, a.kv), (5, a.kv[[0, 1, 3, 5, 7]]), (3, a.kv[[0, 1, 7]]), None), sc(m, k), 'Ant.L1')
    pr = [(0, 0)]
    for j in range(beads): x = j / beads; w = 1 / beads; R = r * lerp(.8, thin, x) * (club if j >= beads - 3 else 1); pr += [(x + .04 * w, R * .55), (x + .6 * w, R), (x + .95 * w, R * .8)]
    b = sweep(Path([p1, (p1 + p2) / 2 + V(0, 0, .06 * np.linalg.norm(p2 - p1)), p2]), pr + [(1, 0)])
    G.add2('Whip', b, ((6, b.kv), (4, b.kv[np.r_[0, 2:len(b.kv) - 1:3, -1]]), (3, b.kv[[0, 2, -3, -1]]), None), sc(m, k), 'Ant.L2', dens=.9)
def palps(G, pts, r, k=1.0, bone='Head'):
    f = sweep(Path([np.array(p, float) for p in pts]), [(t, x * r) for t, x in ((0, 0), (0, .8), (.28, 1), (.33, .6), (.38, .9), (.62, 1), (.68, .55), (.73, .85), (.93, .9), (1, 0))]); G.add2('Palp', f, ((6, f.kv), (4, f.kv[[0, 2, 5, 8, 9]]), None, None), sc(chitin(rim=0, pit=.008, pit_h=.0004), k), bone, dens=.8)
def skull(G, path, prof, k, mat, xs=None, rx=1.0, ry=.85, bone='Head', nu=22, brow=.3, dens=1.1):
    f = sweep(path, prof, rx=rx, ry=ry, xs=xs); kv = f.kv; more = np.unique(np.r_[kv, (kv[2:-2] + kv[3:-1]) / 2])
    G.add('Head', f, ((nu, more), (nu * 3 // 5, kv), (8, kv[np.unique(np.linspace(0, len(kv) - 1, 6).astype(int))]), (5, kv[[0, 2, len(kv) // 2, -2, -1]])), sc(mat, k), bone, feat=lambda u, v: dict(edge=np.abs(f.t_of(v) - brow) * path.length + .006 * k, dirt=.3 * smooth(.8, 1, v)), dens=dens); return f
def follow(G, clip, bones, lead, like='Root'):
    """Makes loose bones keep their rest place beside the bone `lead` all through a clip."""
    c = CK.Clips(G.rig)
    for b in bones:
        for p in ('translation', 'rotation'): c.full(clip, b, p, like)
    G.rig = (c.j, c.bin); sk = c.j['skins'][0]; ib = c.arr(sk['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1).astype(float); ix = {n: i for i, n in enumerate(sk['joints'])}; ld = c.name[lead]
    for b in bones:
        n = c.name[b]; t = c.track(clip, b, 'translation'); rest = np.linalg.inv(ib[ix[n]])
        for f in range(len(t)): W = c.pose(clip, f); t[f] = (np.linalg.inv(W[c.parent[n]]) @ W[ld] @ ib[ix[ld]] @ rest)[:3, 3]
def kneeball(G, n, c, q):
    """The swollen joint under a kneecap, for thick pillar legs whose shin would otherwise end in a shelf."""
    G.add2('Kneeball' + n, blob(c - V(0, 0, .012 * q), V(.082, .090, .100) * q, xs=lambda p: 1 + .04 * np.sin(5 * p[..., 0] + 4 * p[..., 2])), ((12, 8), (8, 5), (5, 3), None), sc(SEG, q), lambda P: {f'{n}.femur': np.full(len(P), .5), f'{n}.tibia': np.full(len(P), .5)}, feat=lambda u, v: dict(edge=.06 * q), dens=.6)
def arm(G, n, pts, q, mat=SEG, knee=KNEE, dens=1.0):
    """A slender arm that ends in a hand (the tarsus bone), and its mirror."""
    hip, co, kn, an, ft = [np.array(p, float) for p in pts]; bn = [f'{n}.{x}' for x in BR]; dn = dens / q ** .35; inner = Path([hip, co, kn, an, ft], straight=True)
    ff = sweep(inner, [(0, 0), (0, .07 * q), (.3, .055 * q), (.6, .046 * q), (.9, .036 * q), (1, 0)]); G.add2('Flesh' + n, ff, ((7, 10), (5, 6), None, None), sc(flesh(fold=85, amp=.0028), q), chain(bn, [hip, co, kn, an, ft], .045 * q), feat=lambda u, v: dict(len=inner.length), dens=.6 * dn)
    armour(G, 'Coxa' + n, Path([hip, co], straight=True), [(0, .105), (.4, .125), (.8, .105), (1, .095)], -.15, 1.1, q, mat, bn[0], n=9, dens=.7 * dn, l3=False)
    armour(G, 'Femur' + n, Path([co, (co + kn) / 2 + V(0, 0, .03 * q), kn]), [(0, .070), (.2, .092), (.45, .098), (.72, .084), (.9, .074), (1, .076)], .06, .93, q, mat, bn[1], xs=ridged(3, .09, 1.5), dens=.95 * dn)
    e = kn + unit(unit(kn - co) - unit(an - kn)) * .012 * q; G.add2('Knee' + n, blob(e, V(.088, .088, .088) * q, xs=lambda p: 1 + .06 * np.sin(6 * p[..., 0] + 4 * p[..., 2])), ((10, 7), (7, 5), None, None), sc(knee, q), bn[2], feat=lambda u, v: dict(edge=np.abs(v - .55) * .2 * q), dens=dn)
    armour(G, 'Tibia' + n, Path([kn, (kn + an) / 2 + V(.012 * q, 0, 0), an]), [(0, .054), (.12, .072), (.4, .064), (.75, .054), (.93, .062), (1, .064)], .08, .95, q, mat, bn[2], n=9, xs=ridged(4, .10, .3), dens=.95 * dn)
    h = sweep(Path([an, (an + ft) / 2, ft]), [(-.05, 0), (-.05, .046 * q), (.35, .050 * q), (.75, .066 * q), (1, .048 * q), (1.06, 0)]); G.add2('Hand' + n, h, ((9, h.kv), (6, h.kv), (4, h.kv[[0, 1, 3, 5]]), None), sc(mat, q), bn[3], feat=lambda u, v: dict(edge=.05 * q), dens=dn)
def abdomen(G, ax, R, S, ry, n, team, K, mats, t0=.06, tl=2.0, name='Tergite', arc=(-8, 188), rise=.022, belly=None):
    """Hard ringed belly under n lapping back plates; team = the plates that carry paint."""
    f = ringed(ax, lambda t: float(R(t)) * S, n + 1, ry=ry); G.add('AbdBelly', f, tube_lods(f, 18, 12, 8, 6), sc(blend_mat(belly or chitin(tone=BLACKENED, rim=.022, pit=.012, mud=.4), flesh(), 'skin'), K), 'Abd', feat=f.feat, dens=.7); ed = np.linspace(t0, .965, n + 1)
    for i in range(n):
        p = backplate(ax, lambda t: (R(t) * S * .99, R(t) * S * ry), ed[i], ed[i + 1] + .03, *arc, lift=.005 * S, rise=rise * S, thick=.018 * S, bow=.12, flare=.014 * S, keel=.008 * S)
        G.add(f'{name}{i}', p, plate_lods(p, 15, 7), sc(mats(band() if i in team else None), K), 'Abd', feat=p.feat, dens=.9)
def sheet_us(n):
    """Knots for a thin slab with share .5: the same stations on both faces, so neither pokes through the other."""
    a = np.r_[0, .012, np.linspace(.05, .95, n), .988, 1] if n > 3 else np.linspace(0, 1, n + 2); return np.r_[a * .5, .5 + a[1:] * .5]
def sheet_lods(mk, a, b, l3=True):
    """mk(thickness) -> the sheet. The coarser levels are thicker, so their two faces cannot cross."""
    return ((sheet_us(a), slab_vs(b, .025)), (sheet_us(5), slab_vs(9, .03), mk(.022)), (sheet_us(2), [0, .3, .65, 1], mk(.045)), (sheet_us(1), [0, .5, 1], mk(.07)) if l3 else None)

def settle(G, clip='Die', start=.6, root='Root'):
    """Lowers the end of a clip so that the body comes to rest on the ground instead of hanging above it."""
    c = Clips(G.rig); c.full(clip, root, 'translation', root); G.rig = (c.j, c.bin); tr = c.track(clip, root, 'translation'); n = len(tr)
    if not hasattr(G, 'size'): G.layout(2048)
    ms = G.mesh(1); low = np.array([c.skin(ms, clip, f)[:, 1].min() for f in range(n)]); par = np.linalg.norm(c.pose(clip, 0)[c.parent[c.name[root]]][:3, 1]) if c.name[root] in c.parent else 1.0
    k = smooth(start, .95, np.arange(n) / (n - 1)); tr[:, 1] -= (k * np.maximum(low, 0) / par).astype('f4'); print('  settle', clip, 'was', np.round(low, 2)[[0, n // 2, -1]])
