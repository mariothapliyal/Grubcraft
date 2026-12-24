"""Pieces shared by the Ember machines: wheels, nobori, lanterns, curtains, lashings."""
import numpy as np
from wm import nz, rngof, rotm, V3
import bake as B
from bake import C, ss, noise, mix

def ringwood(joints=6, tone=C(.27, .185, .11), nails=0):
    def f(x):
        X = B.Tx(); X.__dict__.update(x.__dict__); X.s, X.t = x.t, x.s; X.size = x.size[::-1]; col, ro, me, H, a, b = B.wood(X, tone, .4)
        u = x.s / x.size[0] * joints; d = np.abs(u - np.round(u)) / joints * x.size[0]; j = ss(.006, .002, d); return col * (1 - .8 * j)[..., None], ro, me, H - j * .003, None, None
    return f
def tyre(nails=18):
    def f(x):
        col, ro, me, H, a, b = B.iron(x, .5); u = x.s / x.size[0] * nails; d = np.hypot((u - np.round(u)) / nails * x.size[0], x.t - x.size[1] / 2); n = ss(.012, .008, d); return mix(col, col * 1.6, n), ro - .1 * n, me, H + n * .004, None, None
    return f

def wheel(K, name, c, sx, R, w, bone, spokes=12, hub=.075, share=None, disc=False, dens=1.0, lod_spokes=None, fw=None):
    """spoked cart wheel, axle along x; sx = outward side"""
    c = np.asarray(c, float); ax = V3(sx, 0, 0); fw = fw or R * .17; sh = lambda k: None if share is None else f'{share}_{k}'
    r0, r1, h, b = R - fw, R - .014, w / 2, w * .10; n = 30 if R > .6 else 26
    prof = [(r0, -h + b), (r0 + b, -h), (r1 - b, -h), (r1, -h + b), (r1, h - b), (r1 - b, h), (r0 + b, h), (r0, h - b), (r0, -h + b)]
    K.lathe(name + 'rim', prof, c, ax, 'timber', bone, n=n, secs=(None, 16, 10, 7), rows=(None, 5, 5, 5), paint=ringwood(), uvkey=sh('rim'), dens=dens, wob=.004)
    K.lathe(name + 'tyre', [(R - .02, -h * 1.04), (R, -h * 1.04), (R, h * 1.04), (R - .02, h * 1.04)], c, ax, 'iron', bone, n=n, secs=(None, 16, 10, 7), rows=(None, 4, 2, 2), paint=tyre(), uvkey=sh('tyre'), dens=dens * .8, corners=False)
    hh = h * 1.9
    K.lathe(name + 'hub', [(.02, -hh), (hub * .8, -hh), (hub * .85, -hh * .75), (hub * 1.15, -hh * .5), (hub * 1.25, 0), (hub * 1.15, hh * .45), (hub * .86, hh * .7), (hub * .8, hh), (.02, hh)], c, ax, 'dark', bone, n=14, secs=(None, 8, 6, 4), rows=(None, 5, 3, 3), uvkey=sh('hub'), dens=dens, lods=(0, 1, 2) if R < .6 else (0, 1, 2, 3))
    for q, z in enumerate((-.62, .60, .93)):
        K.lathe(name + f'band{q}', [(hub * .8, z * hh - .012), (hub * (1.04 if abs(z) < .8 else .9), z * hh - .012), (hub * (1.04 if abs(z) < .8 else .9), z * hh + .012), (hub * .8, z * hh + .012)], c, ax, 'iron', bone, n=14, secs=(None, 8), lods=(0, 1), uvkey=sh(f'band{q}'), dens=dens)
    K.disc(name + 'pin', c + ax * (hh + .002), hub * .55, ax, 'iron', bone, n=10, lods=(0, 1), uvkey=sh('pin'))
    if disc: return
    keep = {2: 2 if spokes > 8 else 1, 3: 3 if spokes > 8 else 2}
    for i in range(spokes):
        a = 2 * np.pi * (i + .5) / spokes; d = V3(0, np.cos(a), np.sin(a)); l = [0, 1] + [q for q in (2, 3) if i % keep[q] == 0]
        K.beam(name + f'sp{i}', c + d * hub * .95, c + d * (r0 + .012), w * .42, w * .62, 'timber', bone, up=ax, nseg=3 if R > .6 else 2, taper=.82, caps=(0, 0), lods=l, uvkey=sh(f'sp{i % 6}'), dens=dens)

def ring_nail(K, name, c, normal, r, bone, mat='iron', lods=(0,), share='nail'):
    n = nz(normal); K.lathe(name, [(r, 0), (r * .85, r * .45), (r * .3, r * .7), (.0005, r * .72)], c, n, mat, bone, n=6, secs=(None,) * 4, lods=lods, uvkey=share, dens=2)

def cloth_grid(origin, u, v, nu, nv, fold=.02, waves=5.0, seed=0, sag=0.0, wind=0.0, pinned='top', gather=0.0, n=None):
    """a hung cloth: folds start small at the pins and deepen downward. origin top-left, u across, v down (vectors). normal = u x v"""
    r = np.random.default_rng(seed); o, u, v = (np.asarray(q, float) for q in (origin, u, v)); N = nz(np.cross(u, v)) if n is None else nz(n); s = np.linspace(0, 1, nu); t = np.linspace(0, 1, nv); ph = r.random(6) * 6.28; S, T = np.meshgrid(s, t)
    warp = S * waves + .25 * np.sin(2 * np.pi * (S * 1.3 + T * .4) + ph[0]) + .12 * np.sin(2 * np.pi * (S * 3.1 - T * .7) + ph[1]); f = np.sin(2 * np.pi * warp + ph[2]); f = np.sign(f) * np.abs(f) ** .8
    amp = fold * (.25 + .75 * T ** .7) * (.7 + .3 * np.sin(2 * np.pi * (S * 2.2 + .5 * T) + ph[3])); d = f * amp + fold * .5 * np.sin(2 * np.pi * (T * 1.4 + S * .8) + ph[4]) * T + wind * T ** 1.5
    drop = sag * 4 * (S * waves % 1) * (1 - S * waves % 1) * (1 - T * .5)
    hem = 1 + .012 * np.sin(2 * np.pi * (S * 2 + ph[5])) * T
    return o + S[..., None] * u + (T * hem)[..., None] * v + d[..., None] * N - np.array([0, 0, 1.]) * drop[..., None]

def lantern(K, name, c, h, r, bone, hang=None, dens=1.4, n=14, m=11):
    c = np.asarray(c, float); up = V3(0, 0, 1); pr = []
    for i in range(m):
        t = i / (m - 1); pr.append((r * (.52 + .48 * np.sin(np.pi * (.06 + .88 * t)) ** .75) * (1 - .025 * (i % 2) * (m > 9)), -h / 2 + h * t))
    K.lathe(name, pr, c, up, 'lantern', bone, n=n, secs=(None, 8, 5, 4), rows=(None, 5, 3, 3), dens=dens, uvkey='lantern', mud=0)
    for q, z in (('t', h / 2), ('b', -h / 2)):
        s = 1 if q == 't' else -1; K.lathe(name + q, [(r * .3, z - s * .004)][:0] + ([(.001, z - .008), (r * .60, z - .008), (r * .60, z + .016), (.001, z + .016)]), c, up, 'black', bone, n=10, secs=(None, 6, 4, 4), lods=(0, 1, 2), uvkey='lancap', dens=dens)
    if hang is not None: K.rope(name + 'cord', [c + up * (h / 2 + .01), np.asarray(hang, float)], .006, bone, n=4, caps=(0, 0), lods=(0, 1), uvkey='lancord')

def nobori(K, name, base, top, bone, out, cw, cl, seed=0, r=.022, mon=.4, dens=1.0, mat='black', flap=.03):
    """tall war banner on an L-shaped lacquered pole; the cloth hangs from cords on both edges"""
    base = np.asarray(base, float); tp = V3(base[0], base[1], top); out = nz(out); K.pole(name + 'pole', base, tp, r, r * .72, mat, bone, n=8, secs=(None, 5, 3, 3), rough=.3)
    K.pole(name + 'yard', tp + V3(0, 0, -.05) - out * .04, tp + V3(0, 0, -.05) + out * (cw + .06), r * .6, r * .5, mat, bone, n=6, secs=(None, 4, 3, 3), rough=.3, lods=(0, 1, 2))
    K.lathe(name + 'fin', [(r * .8, 0), (r * 1.5, .02), (r * 1.7, .05), (r * 1.0, .09), (.001, .13)], tp, (0, 0, 1), 'brass', bone, n=8, secs=(None, 6, 4, 3), rows=(None, 4, 3, 3), lods=(0, 1, 2), uvkey='fin')
    K.lash(name + 'l', tp + V3(0, 0, -.05), (0, 0, 1), r * .9, 3, .007, bone, lods=(0,), n=8, uvkey='noblash')
    o = tp + V3(0, 0, -.085) + out * .035; P = cloth_grid(o, out * cw, V3(0, 0, -cl), 9, 17, fold=flap, waves=1.4, seed=seed)
    K.sheet(name + 'flag', P, 'team', bone, th=.004, marks=[(.5, .5 * cw / cl * 1.35, cw * mon)], cols=(None, 5, 3, 2), rows=(None, 9, 5, 2), dens=dens)
    for i in range(int(cl / .28)): K.lash(name + f'tie{i}', tp + V3(0, 0, -.12 - i * .28), (0, 0, 1), r * .9, 2, .006, bone, lods=(0,), n=6, uvkey='nobtie')
    return P

def curtain_marks(n, r, y=.55): return [((i + .5) / n, y, r) for i in range(n)]
