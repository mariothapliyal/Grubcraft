"""Carrion Concord Bone Belfry: a siege tower on thigh-bone posts, clad in ledger boards and coffin lids, a bell on its roof and a giant coffin lid for a gangway.
Tags: 4 the unit, 1-3 assembly stages, D only on the damaged one."""
import numpy as np
import looks
from looks import A, Bl, Rt, Lf
from concord import *
PX, PY, LY, CZ, F1, F2, F3 = 1.55, 1.8, -2.05, 1.3, 2.9, 4.3, 6.0; h = 'Hull'; s = 1.65; UP = V3(0, 0, 1)
looks.SKIP = {1: ('pp', 'lp')}
looks.CH = {1: [A(-.16, .05, 3.03 * s), A(.18, -.10, 2.96 * s)], 2: [A(.10, -.06, 1.48 * s), A(-.12, .08, 1.38 * s), Bl(-.05, .10, 2.93 * s), Bl(.10, -.08, 2.85 * s), Rt(.09, 0, .03 * s), Rt(-.07, 0, -.04 * s)],
            3: [A(-.10, .07, 1.46 * s), A(.13, -.09, 1.36 * s), Bl(.06, .09, 2.91 * s), Bl(-.11, -.07, 2.83 * s), Lf(.10, 0, -.03 * s), Lf(-.08, 0, .05 * s)], 4: [Bl(-.15, .08, 1.40 * s), Bl(.18, -.10, 1.32 * s)]}
def boards(n):
    def f(x):
        col, ro, me, H_, a, b = ledger()(x); u = x.s / x.size[0] * n; d = np.abs(u - np.round(u)) / n * x.size[0]; j = ss(.010, .003, d); return col * (.75 + .5 * noise(np.floor(u) * 7.3, 0 * u, 5))[..., None] * (1 - .85 * j)[..., None], ro, me, H_ - j * .005, None, None
    return f
def decks(n):
    def f(x):
        X = B.Tx(); X.__dict__.update(x.__dict__); X.s, X.t = x.t, x.s; X.size = x.size[::-1]; col, ro, me, H_, a, b = B.wood(X, H('#5a4330') * 1.15, .5); u = x.t / x.size[1] * n; d = np.abs(u - np.round(u)) / n * x.size[1]; j = ss(.009, .003, d); return col * (.75 + .5 * noise(np.floor(u) * 7.3, 0 * u, 5))[..., None] * (1 - .85 * j)[..., None], ro, me, H_ - j * .005, None, None
    return f
def quad(K, n, a, b, c, d, mat, bone=h, **kw):
    """a b along the bottom, c d back along the top, seen from outside"""
    P = np.array([[a, b], [d, c]], float); K.grid(n, P, [0, 1], [0, 1], mat, bone, [np.arange(2)] * 4, [np.arange(2)] * 4, **{'occ': False, 'dens': .8, **kw})
def wall(K, n, a, b, z0, z1, seed, w=.31, mat='ledger', inside=True, far=(1, 2, 3)):
    """upright boards from a to b (seen from outside, left to right); the far levels take one painted slab"""
    a, b = np.asarray(a, float), np.asarray(b, float); L = np.linalg.norm(b - a); d = (b - a) / L; f = np.cross(d, UP); N = max(1, int(round(L / w))); r = rngof(n + str(seed)); w = L / N
    for i in range(N):
        c = a + d * w * (i + .5); K.beam(f'{n}b{i}', c + UP * (z0 + r.uniform(-.015, .015)) + f * r.uniform(0, .010), c + UP * (z1 + r.normal(0, .018)) + f * r.uniform(0, .010), w - .012 - .012 * r.random(), .034, mat, h, up=f, bev=.005, nseg=2, rough=.5, dens=.85, capmat='endgrain', lods=(0,), uvkey=f'wb{round(z1 - z0, 1)}{(i * 5 + seed * 3) % 8}')
    o = f * .018; quad(K, n + 's', a + UP * z0 + o, b + UP * z0 + o, b + UP * z1 + o, a + UP * z1 + o, mat, lods=far, paint=boards(N), dens=.45, uvkey=f'ws{round(L, 1)}{round(z1 - z0, 1)}')
    if inside: quad(K, n + 'i', b + UP * z0 - o, a + UP * z0 - o, a + UP * z1 - o, b + UP * z1 - o, mat, lods=(0, 1, 2, 3), paint=boards(N), dens=.4, uvkey=f'wi{round(L, 1)}'); quad(K, n + 't', a + UP * z1 + o, b + UP * z1 + o, b + UP * z1 - o, a + UP * z1 - o, 'dark', lods=(0, 1, 2, 3), dens=.3, uvkey='wtop')
def lidon(K, n, c, f, vup, L, w, i=0, lods=(0, 1, 2, 3), th=.05, plain_=False):
    f = nz(f); v = nz(vup); coffin(K, n, c, np.cross(v, f), v, L, w, th, h, lods=lods, uvkey=f'cl{round(L, 1)}{i % 3}{plain_}', top='coat' if plain_ else 'lid', bottom='lp' in n, bev=.012, dens=1.1)
def post(K, n, x, y, z0, z1, i=0, r=.078): femur(K, n, (x, y, z0 + .02), (x, y, z1 - .02), r, h, ends=.40, roll=i * 1.9, uvkey=f'post{i % 3}{z0 > 5}', n=9, rows=(9, 6, 4, 2))
def bell(K, n, c, bone, tag=None):
    c = np.asarray(c, float); K.lathe(n, [(.30, .03), (.345, .0), (.36, .02), (.335, .06), (.265, .17), (.225, .32), (.205, .46), (.185, .54), (.12, .60), (.001, .615)], c, UP, 'verd', bone, n=18, secs=(None, 10, 8, 5), rows=(None, 7, 4, 3), dens=1.2); K.lathe(n + 'i', [(.17, .5), (.21, .3), (.30, .03)], c, -UP, 'void', bone, n=18, secs=(None, 10, 8, 5), rows=(None, 2, 2, 2), lods=(), dens=.2)
    g = np.array([[c + V3(r * np.cos(t), r * np.sin(t), z) for t in np.linspace(0, 2 * np.pi, 13)] for r, z in ((.31, .03), (.02, .45))]); K.grid(n + 'in', g, np.linspace(0, 1, 13), [0, 1], 'void', bone, [np.arange(13), np.arange(0, 13, 2), np.arange(0, 13, 3), np.arange(0, 13, 4)], [np.arange(2)] * 4, True, occ=False, dens=.3)
    for q, z in enumerate((.075, .42)): band(K, f'{n}b{q}', c + UP * z, UP, (.318, .200)[q], .03, bone, 'gilt', n=18, th=.012, lods=(0, 1), secs=(None, 9))
def chassis(K):
    K.tag = '1234'; bm = lambda n, p, q, w, t, mat='coat', **kw: K.beam(n, p, q, w, t, mat, h, **{'rough': .35, 'dens': .7, 'capmat': mat, **kw})
    for i, y in enumerate((-1.4, 0, 1.4)):
        for sx, c in ((1, 'L'), (-1, 'R')): cwheel(K, f'WF{c}{i}', (sx * 1.82, y, .72), sx, .72, .15, f'Wheel.{c}{i}', spokes=10, hub=.11)
        K.pole(f'axle{i}', (-1.78, y, .72), (1.78, y, .72), .065, mat='iron', bone=h, n=8, nseg=2, lods=(0, 1, 2), rough=.2, dens=.4)
        for sx in (-1, 1): bm(f'brk{i}{sx}', (sx * 1.5, y - .20, .82), (sx * 1.5, y + .20, .82), .20, .26, 'iron', lods=(0, 1), nseg=2)
    for sx in (-1, 1):
        bm(f'sill{sx}', (sx * 1.5, -2.12, 1.12), (sx * 1.5, 2.12, 1.12), .26, .32); [bm(f'sg{sx}{z}', (sx * 1.634, -2.08, z), (sx * 1.634, 2.08, z), .010, .018, 'gilt', nseg=2, lods=(0,), dens=.4, bev=.002) for z in (1.04, 1.21)]
    for i, y in enumerate((-1.95, -1.0, 0, 1.0, 1.95)): bm(f'cross{i}', (-1.40, y, 1.10), (1.40, y, 1.10), .22, .24, 'dark', lods=(0, 1, 2, 3) if i in (0, 4) else (0, 1), nseg=3)
    bm('bump', (-1.68, -2.20, 1.10), (1.68, -2.20, 1.10), .20, .30, nseg=5); [bm(f'bcap{x}', (x * 1.60, -2.20, 1.10), (x * 1.72, -2.20, 1.10), .23, .33, 'gilt', nseg=2, lods=(0, 1, 2)) for x in (-1, 1)]; bm('bgl', (-1.55, -2.305, 1.10), (1.55, -2.305, 1.10), .012, .024, 'gilt', nseg=2, lods=(0, 1), dens=.4, bev=.002)
    z = 1.28; quad(K, 'floor1', V3(-1.5, -2.0, z), V3(1.5, -2.0, z), V3(1.5, 2.0, z), V3(-1.5, 2.0, z), 'plank', paint=decks(16), dens=.5); quad(K, 'floor1u', V3(-1.5, 2.0, .99), V3(1.5, 2.0, .99), V3(1.5, -2.0, .99), V3(-1.5, -2.0, .99), 'dark', dens=.12)
    skull(K, 'bsk0', (1.25, -2.36, 1.12), .15, (0, -1, .1), UP, h, lods=(0, 1), n=(20, 14), uvkey='smsk'); skull(K, 'bsk1', (-1.25, -2.36, 1.12), .15, (0, -1, .1), UP, h, lods=(0, 1), n=(20, 14), uvkey='smsk')
POSTS = [(sx * PX, y) for sx in (1, -1) for y in (-PY, 0, PY)]
def collar(K, n, x, y, z, lods=(0, 1, 2)): K.beam(n, (x, y, z - .10), (x, y, z + .10), .27, .27, 'iron', h, up=(1, 0, 0), nseg=2, bev=.05, rough=.25, dens=.8, capmat='iron', lods=lods, uvkey='collar')
def ring(K, n, z, front=True, back=True, w=.17, t=.22):
    bm = lambda n, p, q, mat='coat', ww=w, tt=t, **kw: K.beam(n, p, q, ww, tt, mat, h, **{'rough': .35, 'dens': .7, 'capmat': mat, **kw})
    for sx in (-1, 1): bm(f'{n}{sx}', (sx * 1.66, -1.98, z), (sx * 1.66, 1.98, z)); bm(f'{n}g{sx}', (sx * 1.752, -1.96, z), (sx * 1.752, 1.96, z), 'gilt', .014, .045, nseg=2, lods=(0, 1), bev=.003, dens=.5)
    for y, on in ((-1.90, front), (1.90, back)):
        if on: bm(f'{n}y{y}', (-1.74, y, z), (1.74, y, z)); bm(f'{n}yg{y}', (-1.70, y + np.sign(y) * .092, z), (1.70, y + np.sign(y) * .092, z), 'gilt', .014, .045, nseg=2, lods=(0, 1), bev=.003, dens=.5)
def frame(K):
    K.tag = '234'
    for i, (x, y) in enumerate(POSTS): post(K, f'p1_{i}', x, y, CZ - .02, F1, i); post(K, f'p2_{i}', x, y, F1, F2, i + 1); collar(K, f'c1_{i}', x, y, F1 - .02); collar(K, f'c0_{i}', x, y, CZ + .06, (0, 1))
    ring(K, 'r1', F1); ring(K, 'r2', F2, front=False); K.beam('r2f', (-1.70, -1.78, F2 - .02), (1.70, -1.78, F2 - .02), .16, .18, 'coat', h, rough=.3, dens=.6, capmat='coat')
    z = F2 + .085; quad(K, 'floor2', V3(-1.6, -1.86, z), V3(1.6, -1.86, z), V3(1.6, 1.86, z), V3(-1.6, 1.86, z), 'plank', paint=decks(15), dens=.55, uvkey='fl'); quad(K, 'floor2u', V3(-1.6, 1.86, F2 - .1), V3(1.6, 1.86, F2 - .1), V3(1.6, -1.86, F2 - .1), V3(-1.6, -1.86, F2 - .1), 'dark', dens=.12, uvkey='flu')
    for sx in (-1, 1):
        for q, (za, zb) in enumerate(((CZ + .1, F1 - .1), (F1 + .12, F2 - .12))):
            for e, (ya, yb) in enumerate(((-1.62, -.18), (1.62, .18))): femur(K, f'x{sx}{q}{e}', (sx * 1.735, ya, za), (sx * 1.735, yb, zb), .040, h, ends=.55, roll=e * 2 + q, uvkey=f'xb{q}{e}', n=7, rows=(9, 5, 4, 2), lods=(0, 1))
def clad(K, plain_, tag):
    K.tag = tag; pl = plain_; i = 0; q = 'p' if pl else ''
    for k, (z0, zt) in enumerate(((CZ, F1), (F1 + .10, F2))):
        z1 = z0 + (zt - z0) * .74
        if not pl or 1:
            for sx in (-1, 1): a, b = V3(sx * 1.625, -1.72 * sx, 0), V3(sx * 1.625, 1.72 * sx, 0); wall(K, f'{q}w{k}{"L" if sx > 0 else "R"}', a, b, z0, z1, k * 2 + sx)
            wall(K, f'{q}w{k}B', V3(1.46, 1.84, 0), V3(-1.46, 1.84, 0), z0, z1, k + 5); 
            if k == 0: wall(K, f'{q}w{k}F', V3(-1.46, -1.84, 0), V3(1.46, -1.84, 0), z0, z1, k + 9)
            else: wall(K, f'{q}w{k}Fa', V3(-1.46, -1.84, 0), V3(-.42, -1.84, 0), z0, z1, 11); wall(K, f'{q}w{k}Fb', V3(.42, -1.84, 0), V3(1.46, -1.84, 0), z0, z1, 12)
        I = 1.57; J = 1.79; c = [V3(-I, -J, 0), V3(I, -J, 0), V3(I, J, 0), V3(-I, J, 0)]
        for m in range(4): p, r_ = c[m], c[(m + 1) % 4]; quad(K, f'{q}dk{k}{m}', p + UP * z0, r_ + UP * z0, r_ + UP * (zt - .02), p + UP * (zt - .02), 'void', dens=.08, occ=True, uvkey='void'); quad(K, f'{q}di{k}{m}', r_ * V3(.985, .985, 1) + UP * z0, p * V3(.985, .985, 1) + UP * z0, p * V3(.985, .985, 1) + UP * (zt - .02), r_ * V3(.985, .985, 1) + UP * (zt - .02), 'dark', paint=boards(12), dens=.25, uvkey='dinn')
        L, w = (1.02, .50) if k == 0 else (.84, .44); zc = (z0 + z1) / 2 + .01
        for sx in (-1, 1):
            for y in (-.86, .86): i += 1; lidon(K, f'{q}ls{k}{sx}{y}', (sx * 1.648, y, zc), (sx, 0, 0), UP, L, w, i, plain_=pl)
        for x in (-.95, .95): i += 1; lidon(K, f'{q}lb{k}{x}', (x, 1.862, zc), (0, 1, 0), UP, L, w, i, plain_=pl); lidon(K, f'{q}lf{k}{x}', (x, -1.862, zc), (0, -1, 0), UP, L, w, i + 1, plain_=pl)
    z0, z1 = F2 + .06, F2 + .74
    for sx in (-1, 1):
        wall(K, f'{q}pp{"L" if sx > 0 else "R"}', V3(sx * 1.625, -1.72 * sx, 0), V3(sx * 1.625, 1.72 * sx, 0), z0, z1, 3 + sx, inside=True)
        for y in (-.86, .86): i += 1; lidon(K, f'{q}lp{sx}{y}', (sx * 1.648, y, F2 + .42), (sx, 0, 0), (0, 1, 0), 1.30, .50, i, plain_=pl)
    wall(K, f'{q}ppB', V3(1.46, 1.84, 0), V3(-1.46, 1.84, 0), z0, z1, 8, inside=True); lidon(K, f'{q}lpb', (.72, 1.862, F2 + .42), (0, 1, 0), (1, 0, 0), 1.2, .5, 1, plain_=pl); lidon(K, f'{q}lpc', (-.72, 1.862, F2 + .42), (0, 1, 0), (1, 0, 0), 1.2, .5, 2, plain_=pl)
def top(K):
    K.tag = '34'
    for i, (x, y) in enumerate(POSTS): post(K, f'p3_{i}', x, y, F2 + .06, F3 - .04, i + 2, .07); collar(K, f'c2_{i}', x, y, F2 + .02)
    for i, (x, y) in enumerate([(sx * PX, y) for sx in (1, -1) for y in (-.9, .9)] + [(-.75, PY), (.75, PY)]): femur(K, f'bal{i}', (x, y, F2 + .70), (x, y, F3 - .1), .036, h, 'humerus', ends=.6, uvkey='bal', n=7, rows=(8, 5, 3, 2), lods=(0, 1, 2))
    ring(K, 'r3', F3); z = F3 + .115; quad(K, 'floor3', V3(-1.7, -1.92, z), V3(1.7, -1.92, z), V3(1.7, 1.92, z), V3(-1.7, 1.92, z), 'plank', paint=decks(15), dens=.55, uvkey='fl'); quad(K, 'floor3u', V3(-1.6, 1.86, F3 - .06), V3(1.6, 1.86, F3 - .06), V3(1.6, -1.86, F3 - .06), V3(-1.6, -1.86, F3 - .06), 'plank', paint=decks(12), dens=.2)
    for i, y in enumerate((-1.0, 0, 1.0)): K.beam(f'jst{i}', (-1.6, y, F3 - .1), (1.6, y, F3 - .1), .12, .14, 'dark', h, nseg=2, lods=(0, 1), dens=.4)
    for sx in (-1, 1):
        K.beam(f'tfoot{sx}', (sx * .82, .30, F3 + .16), (sx * .82, 1.30, F3 + .16), .16, .12, 'coat', h, nseg=2, rough=.3, lods=(0, 1, 2), capmat='coat')
        for e in (-1, 1): femur(K, f'tr{sx}{e}', (sx * .82, .8 + e * .40, F3 + .20), (sx * .82, .8 + e * .05, 7.0), .042, h, ends=.55, roll=e, uvkey='tre', n=10)
    K.beam('yokeb', (-1.0, .8, 7.02), (1.0, .8, 7.02), .13, .13, 'coat', h, rough=.3, nseg=3, capmat='gilt')
def leaf(K, plain_, tag):
    K.tag = tag; b = 'Bridge'; q = 'p' if plain_ else ''; y0, y1 = LY - .03, LY + .055; ym = (y0 + y1) / 2; L = 3.0
    for i in range(6): x = -1.2 + 2.4 * (i + .5) / 6; K.beam(f'{q}lfb{i}', (x, ym, F2 + .02), (x, ym, F2 + L), 2.4 / 6 - .008, y1 - y0, 'coat', b, up=(0, -1, 0), nseg=3, rough=.3, bev=.008, dens=.6, lods=(0, 1), capmat='coat')
    K.beam(f'{q}lff', (0, ym, F2 + .02), (0, ym, F2 + L), 2.39, y1 - y0, 'coat', b, up=(0, -1, 0), nseg=2, rough=.05, bev=.01, dens=.35, lods=(2, 3), capmat='coat')
    for i, z in enumerate((.10, 2.92)): K.beam(f'{q}lfe{i}', (-1.21, ym, F2 + z), (1.21, ym, F2 + z), .11, y1 - y0 + .024, 'iron', b, up=(0, -1, 0), nseg=2, bev=.01, rough=.2, dens=.7, lods=(0, 1, 2), capmat='iron')
    c = V3(0, y0 + .004, F2 + 1.52); coffin(K, q + 'glid', c, (1, 0, 0), UP, 2.62, 1.86, .035, b, lods=(0, 1, 2, 3), top='coat' if plain_ else 'lid', bottom=False, dens=1.15, bev=.014, **({} if plain_ else {}))
    if not plain_:
        K.charts['glid_b'].kw['paint'] = coffinp(.10, False, .016); coffin(K, 'glid2', c + V3(0, -.033, -.02), (1, 0, 0), UP, 2.02, 1.26, .022, b, lods=(0, 1, 2), top='lid', bottom=False, dens=1.25, bev=.010); K.charts['glid2_b'].kw['paint'] = biglid
        skull(K, 'lsk', (0, LY - .075, F2 + 2.22), .235, (0, -1, .05), UP, b, squash=.62, lods=(0, 1, 2, 3)); [seal(K, f'lse{x}', (x, LY - .10, F2 + 1.80), (0, -1, 0), b, .15, .40) for x in (-.36, .36)]
        K.lathe('knk', [(.105, -.018), (.13, 0), (.105, .018), (.08, 0), (.105, -.018)], (0, LY - .125, F2 + 1.02), (0, -1, 0), 'gilt', b, n=12, secs=(None, 8), rows=(None, 5), lods=(0, 1), corners=False)
        for sx in (-1, 1): g = np.array([[V3(sx * 1.09 + u * .085, y1 + .006, F2 + .12 + v * 2.72) for u in (1, -1)] for v in np.linspace(1, 0, 2)]); K.grid(f'edg{sx}', g, [0, 1], [0, 1], 'teamc', b, [np.arange(2)] * 4, [np.arange(2)] * 4, hem=.03, hemside='a', hang=False, dirt=.2, uvkey='edg', occ=False)
    for i in range(9): K.beam(f'{q}cl{i}', (-.96, y1 + .010, F2 + .30 + i * .31), (.96, y1 + .010, F2 + .30 + i * .31), .055, .022, 'iron', b, up=(0, 1, 0), nseg=2, bev=.006, rough=.2, dens=.5, lods=(0, 1), uvkey='cleat', capmat='iron')
    for sx, n, y in ((1, 'WingL', LY + .092), (-1, 'WingR', LY + .137)):
        t = .034; poly = [(0, .03), (2.08, .55), (2.08, 2.96), (0, 2.96)]; r = lambda yy, g: np.array([V3(sx * (1.2 - u), yy, F2 + v) for u, v in poly]) * 1.0; K.loft(f'{q}{n}', [r(y - t / 2, 0), r(y + t / 2, 0)], 'coat', n, secs=(None, 4, 4, 4), rows=(None, 2, 2, 2), corners=[0, 1, 2, 3], capmat='plank', dens=.7); K.charts[f'{q}{n}_a'].kw['paint'] = K.charts[f'{q}{n}_b'].kw['paint'] = decks(11)
        for z in (.75, 1.6, 2.7): K.beam(f'{q}{n}h{z}', (sx * 1.19, y, F2 + z), (sx * .55, y, F2 + z), .07, t + .008, 'iron', n, up=(0, -1, 0), nseg=2, bev=.004, rough=.1, lods=(0, 1), uvkey='whin', capmat='iron')
    for x in (-1.0, 0, 1.0): K.lathe(f'{q}hin{x}', [(.001, -.16), (.055, -.16), (.055, .16), (.001, .16)], (x, LY, F2), (1, 0, 0), 'iron', b, n=8, secs=(None, 5, 4, 3), lods=(0, 1, 2), uvkey='hinp')
def hoodp(x):
    X = B.Tx(); X.__dict__.update(x.__dict__); q = x.P - V3(0, .8, 0); e = np.abs(x.N[..., 0]) > np.abs(x.N[..., 1]); X.s = np.where(e, q[..., 1], q[..., 0]) + 3 + 2 * e; X.t = np.where(e, np.abs(q[..., 0]), np.abs(q[..., 1])) + q[..., 2]; col, ro, me, h_, a, b = verd(X); j = ss(.012, .004, np.abs((X.s / .17) % 1 - .5) * .17); return col * (1 - .45 * j)[..., None], ro, me, h_ + j * .006, None, None
def biglid(x):
    col, ro, me, h_, a, b = coffinp(.07, False, .011)(x); c = x.size / 2; n2 = noise(x.s * 55, x.t * 55, 5, 3); m = 0 * x.s
    for r in range(3): t = x.t - x.size[1] * (.70 + r * .085); m = np.maximum(m, tallies(t, x.s - c[0] + .36, 0, 1, r * 3.1, .24, .13, True) * (np.abs(x.s - c[0]) < .36))
    m = m * ss(.25, .4, n2); return mix(col, H('#e8dfc6') * .8 + 0 * col, m), ro + .2 * m, me * (1 - m), h_, None, None
def dress(K):
    K.tag = '4'
    skull(K, 'fsk', (0, -1.99, 2.28), .27, (0, -1, .05), UP, h, lods=(0, 1, 2, 3)); [seal(K, f'fs{x}', (x, -1.885, 2.02), (0, -1, 0), h, .13, .34) for x in (-.36, .38)]
    chain(K, 'fc1', [(-1.45, -2.07, 2.78), (0, -2.10, 2.62)], h, .18, .015, sag=.16, up=(0, 1, 0)); chain(K, 'fc2', [(0, -2.10, 2.62), (1.45, -2.07, 2.78)], h, .18, .015, sag=.16, up=(0, 1, 0)); padlock(K, 'fpl', (0, -2.06, 1.80), (0, -1, 0), .24, h)
    for sx, c in ((1, 'L'), (-1, 'R')):
        for q, (ya, yb) in enumerate(((-1.72, 0), (0, 1.72))): hang(K, f'tab{c}{q}', (sx * 1.83, (yb if sx > 0 else ya) , F2 - .10), (sx * 1.83, (ya if sx > 0 else yb), F2 - .10), .92, h, tabs=3, nu=16, waves=3.2, hem=.06, seed=q + sx * 3, scallop=.5, dens=1.0); chain(K, f'sc{c}{q}', [(sx * 1.64, ya, 5.72), (sx * 1.64, yb, 5.72)], h, .17, .015, sag=.24, up=(1, 0, 0), k=9)
        hang(K, f'tabF{c}', (.50 if sx > 0 else -1.50, -2.005, F1 - .10), (1.50 if sx > 0 else -.50, -2.005, F1 - .10), .42, h, tabs=3, waves=3, hem=.05, seed=sx, lods=(0, 1, 2))
    chain(K, 'scB', [(1.5, 1.86, 5.72), (-1.5, 1.86, 5.72)], h, .17, .015, sag=.28, up=(0, 1, 0), k=13)
    for n, x, y in (('FL', 1, -1), ('FR', -1, -1), ('BL', 1, 1), ('BR', -1, 1)):
        p = V3(x * PX, y * PY, 0); K.pole(f'fp{n}', p + UP * (F3 + .05), p + UP * 7.12, .028, .018, 'coat', h, n=6, nseg=2, secs=(None, 4, 3, 3), rough=.3); K.lathe(f'fb{n}', [(.001, -.03), (.045, .01), (.001, .09)], p + UP * 7.12, UP, 'gilt', h, n=6, lods=(0, 1), secs=(None, 4), uvkey='fb'); flag(K, f'fl{n}', p + V3(0, y * .02, 7.05), .55, .95, (0, 1, 0) if y > 0 else (0, 1, 0), f'Flag.{n}', seed=x + 2 * y, dens=.9)
        lantern(K, f'cl{n}', (x * 1.98, y * 2.02, 4.22), h, 1.55, lods=(0, 1, 2)); K.beam(f'cla{n}', (x * 1.66, y * 1.92, 4.20), (x * 2.0, y * 2.03, 4.24), .04, .05, 'iron', h, nseg=2, lods=(0, 1), rough=.2)
    g = [1.02, .98, .62, .34, .10, .03]; zz = [7.08, 7.13, 7.22, 7.36, 7.52, 7.60]; rg = [np.array([V3(a * sx, .8 + a * .72 * sy, z) for sx, sy in ((1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1))]) for a, z in zip(g, zz)]; K.loft('hood', rg, 'verd', h, secs=(None, 8, 4, 4), rows=(None, 4, 3, 2), corners=[0, 2, 4, 6], dens=1.0, capmat='verd', paint=hoodp)
    K.lathe('hoodf', [(.03, -.03), (.06, .0), (.03, .05), (.05, .09), (.001, .20)], (0, .8, 7.60), UP, 'gilt', h, n=8, lods=(0, 1, 2), secs=(None, 5, 4)); 
    for sx in (-1, 1): lantern(K, f'hl{sx}', (sx * 1.0, .8, 6.98), h, 1.2, lods=(0, 1))
    bell(K, 'bell', (0, .8, 6.30), 'Bell'); K.beam('byk', (-.16, .8, 6.94), (.16, .8, 6.94), .10, .10, 'iron', 'Bell', nseg=2, lods=(0, 1, 2)); K.pole('clap', (0, .8, 6.80), (0, .8, 6.24), .02, .03, 'iron', 'Bell', n=6, nseg=2, lods=(0, 1), secs=(None, 4))
    skull(K, 'rsk', (.95, -.9, F3 + .27), .17, (-.4, -1, 0), UP, h, lods=(0, 1), eyes=False, n=(24, 16)); skull(K, 'psk0', (1.55, -2.02, 5.05), .15, (.2, -1, 0), UP, h, lods=(0, 1), n=(20, 14), uvkey='smsk'); skull(K, 'psk1', (-1.55, -2.02, 5.05), .15, (-.2, -1, 0), UP, h, lods=(0, 1), n=(20, 14), uvkey='smsk')
def ladder(K):
    K.tag = '34'
    for sx in (-1, 1): K.pole(f'lad{sx}', (sx * .30, 2.20, .75), (sx * .30, 2.03, 5.15), .042, .036, 'bone', h, n=6, nseg=4, secs=(None, 4, 3, 3), rows=(None, 2, 2, 2), rough=1.0, capmat='bone')
    for i in range(13): z = .98 + i * .32; y = 2.20 - .17 * (z - .75) / 4.4; femur(K, f'rng{i}', (-.36, y, z), (.36, y, z), .022, h, 'humerus', ends=.6, uvkey=f'rng{i % 3}', n=5, lods=(0,) if i % 2 else (0, 1), dens=.6)
def site(K):
    bm = lambda n, p, q, w, t, mat='coat', **kw: K.beam(n, p, q, w, t, mat, h, **{'rough': .4, 'dens': .6, 'capmat': mat, **kw}); z0 = 1.29
    K.tag = '1'
    for i, (x, y) in enumerate(POSTS): K.pole(f'stub{i}', (x, y, CZ - .05), (x, y, CZ + .62 + .08 * (i % 3)), .082, .074, 'bone', h, n=9, nseg=3, capmat='void', secs=(None, 6, 4, 3), rough=1.2); collar(K, f'stc{i}', x, y, CZ + .06)
    for i in range(3): bm(f'tb{i}', (-.95 + i * .30, -1.75, 2.02), (-.95 + i * .30, .35, 2.02), .285, .045, 'ledger', nseg=2, capmat='endgrain')
    for y in (-1.4, 0): bm(f'tt{y}', (-1.15, y, 1.96), (-.15, y, 1.96), .09, .09, 'dark', nseg=2); [bm(f'tl{y}{x}', (x * 1.1 - .05 if x < 0 else -.18, y + e * .22, z0), (x if x < 0 else -.3, y, 1.94), .06, .06, 'dark', nseg=2, lods=(0, 1, 2)) for x in (-1.0, .2) for e in (-1, 1)]
    femur(K, 'wf1', (-.85, -1.5, 2.12), (-.72, .1, 2.12), .06, h, ends=.5, uvkey='post00' if 0 else 'wf')
    # the clerk's desk
    bm('dsk', (.62, 1.15, 2.12), (1.22, 1.15, 2.12), .48, .05, 'ledger', up=(0, .30, 1), nseg=2, lods=(0, 1, 2, 3)); [bm(f'dl{x}{y}', (x, y, z0), (x, y, 2.08), .055, .055, 'dark', nseg=2, lods=(0, 1, 2)) for x in (.68, 1.16) for y in (1.0, 1.32)]
    P = np.array([[V3(x, 1.0 + .27 * v, 2.12 + .08 * v + .015 * np.sin((x - .72) * 7.4)) for x in np.linspace(.72, 1.12, 5)] for v in (0, 1)]); K.sheet('book', P, 'paper', h, th=.02); lantern(K, 'dkl', (1.14, 1.42, 2.62), h, 1.1, lods=(0, 1, 2)); K.tube('dkh', [(1.22, 1.44, 2.1), (1.22, 1.44, 2.6), (1.14, 1.42, 2.63)], .014, 'iron', h, n=5, lods=(0, 1, 2))
    K.tag = '12'; 
    for i, a in enumerate((.03, -.05, .02)): c, s_ = np.cos(a), np.sin(a); coffin(K, f'stk{i}', (.55 if i < 3 else 0, -.75, z0 + .01 + i * .32), (c, s_, 0), (-s_, c, 0), 1.9, .66, .30, h, sidemat='coat', uvkey='stk', dens=.9)
    seal(K, 'stse', (.55, -1.72, z0 + .82), (0, -1, 0), h, .13, .28)
    # the bell waits, going up a floor each stage
    for t, c in (('1', V3(-.55, 1.15, z0)), ('2', V3(.2, .75, F2 + .09)), ('3', V3(-.25, -.75, F3 + .12))):
        K.tag = t; bm(f'bp{t}', c + V3(-.45, 0, .05), c + V3(.45, 0, .05), .8, .09, 'plank', nseg=2, capmat='endgrain'); bell(K, f'be{t}', c + V3(0, 0, .10), h)
        K.rope(f'br{t}', [c + V3(np.cos(a) * (.40 + .02 * a), np.sin(a) * .34, .125) for a in np.linspace(0, 9, 14)], .016, h, n=5, lods=(0,)); 
    K.tag = '1'; [bm(f'wbt{i}', (1.72, -1.5 + i * .02, z0 - .02 + .055 * i), (1.72, 1.5, z0 - .02 + .055 * i), .16, .05, 'ledger', nseg=2, capmat='endgrain') for i in range(3)]
    K.tag = '23'
    for i, y in enumerate((-1.75, 0, 1.75)): femur(K, f'sc{i}a', (2.22, y, 0), (2.22, y, 2.55), .05, h, ends=.5, uvkey='sca', n=8); femur(K, f'sc{i}b', (2.22, y, 2.40), (2.22, y, 4.75), .045, h, ends=.5, uvkey='scb', n=8); K.lash(f'scl{i}', (2.22, y, 2.47), UP, .075, 6, .014, h, lods=(0, 1))
    for q, z in enumerate((2.35, 3.95)):
        K.pole(f'scp{q}', (2.16, -2.05, z), (2.16, 2.05, z), .035, mat='bone', bone=h, n=6, nseg=4, secs=(None, 4, 3, 3), capmat='bone'); bm(f'scw{q}', (2.0, -1.95, z + .06), (2.0, 1.95, z + .06), .30, .04, 'plank', nseg=2, capmat='endgrain', lods=(0, 1, 2, 3)); [bm(f'scj{q}{y}', (1.66, y, z), (2.30, y, z), .06, .06, 'dark', nseg=2, lods=(0, 1)) for y in (-1.65, .1, 1.65)]; [K.lash(f'sck{q}{y}', (2.2, y, z), UP, .06, 4, .012, h, lods=(0,)) for y in (-1.75, 0, 1.75)]
    K.tag = '2'; [bm(f'f2b{i}', (-1.0 + .28 * i, -1.3, F2 + .12 + .05 * (i % 2)), (-1.05 + .28 * i, 1.0, F2 + .12), .24, .045, 'ledger', nseg=2, capmat='endgrain') for i in range(3)]; coffin(K, 'f2l', (1.0, -.6, F2 + .10), (1, .1, 0), (-.1, 1, 0), 1.3, .55, .05, h, top='coat')
def ruin(K):
    """what the damaged tower shows where boards, cloth and light are gone"""
    K.tag = 'D'; r = rngof('ruin'); a, b = V3(1.625, -1.72, 0), V3(1.625, 1.72, 0)
    for i in range(14):
        y = -1.72 + 3.44 * (i + .5) / 14; z0 = F1 + .10; q = i in (4, 5, 6, 7, 8); K.beam(f'Dw{i}', (1.63, y, z0), (1.63 + (.05 if q else 0), y + (.03 if q else 0), z0 + (r.uniform(.10, .5) if q else .96)), .22, .034, 'ledger', h, up=(1, 0, 0), bev=.005, nseg=2, rough=.6, dens=.8, capmat='splinter', lods=(0, 1, 2) if q else (0, 1, 2, 3), taper=.55 if q else 1, uvkey=f'wb1.0{i % 8}')
    for i in range(12):
        y = -1.72 + 3.44 * (i + .5) / 12; q = i in (1, 2, 3); K.beam(f'Dp{i}', (-1.625, y, F2 + .06), (-1.625 - (.10 if q else 0), y, F2 + (.28 if q else .74)), .26, .034, 'ledger', h, up=(-1, 0, 0), bev=.005, nseg=2, rough=.6, dens=.8, capmat='splinter', taper=.6 if q else 1, uvkey=f'wb0.7{i % 8}')
    for i, (p, q) in enumerate((((1.68, .1, F1 + .2), (1.95, .75, F1 + 1.0)), ((1.66, -.5, F1 + .5), (1.80, .45, F1 + .22)), ((-1.7, -1.1, F2 + .3), (-1.95, -1.5, F2 + .9)), ((.3, -1.95, 1.8), (.95, -2.05, 2.5)))): K.beam(f'Ds{i}', p, q, .17, .034, 'ledger', h, nseg=3, rough=1.4, capmat='splinter', taper=.5, lods=(0, 1, 2))
    hang(K, 'Dt', (1.83, 1.72, F2 - .10), (1.83, .1, F2 - .10), .60, h, tabs=5, nu=26, waves=4, hem=.03, seed=9, scallop=.8); femur(K, 'Dx', (1.74, -1.62, F1 + .12), (1.86, -1.0, F1 + .75), .04, h, ends=.6, n=8, lods=(0, 1, 2))
    flag(K, 'DflFR', V3(-PX, -PY - .02, 7.05), .45, .5, (0, 1, 0), 'Flag.FR', seed=7, taper=.2); lidon(K, 'Dlid', (1.70, .86, F1 + .45), (1, 0, .12), (0, .5, 1), .84, .44, 1)
LOST = ('w1L', 'ppR', 'ls11', 'lp-1-0.86', 'tabL1', 'x110', 'x111', 'flFR', 'clFR', 'claFR', 'scL0', 'fs-0.36', 'psk1', 'lb0-0.95', 'hoodf')
def build(K):
    chassis(K); frame(K); top(K); ladder(K); clad(K, False, '4'); clad(K, True, '3'); leaf(K, False, '4'); leaf(K, True, '3'); dress(K); site(K); ruin(K)
    K.tag = 'x'; quad(K, 'splint', V3(0, 0, 0), V3(1, 0, 0), V3(1, 1, 0), V3(0, 1, 0), 'splinter', lods=(), dens=.8)
AL = [(r'^plfb(\d)', r'lfb\1'), (r'^lfb([3-5])', lambda m: f'lfb{int(m[1]) - 3}'), (r'^p(Wing[LR].*)', r'\1'), (r'^WingR(.*)', r'WingL\1'), (r'^WingL_b$', 'WingL_a'), (r'^be[123]', 'bell'), (r'^cross([1-4])', 'cross0'), (r'^r([123])(-1|1|y.*?)(_[ab])?$', lambda m: 'r1' + ('1' if m[2] in ('1', '-1') else 'y1.9') + (m[3] or '')), (r'^r[123]g-?1', 'r1g1'), (r'^r[123]yg.*?(_[ab])?$', r'r1yg1.9\1'), (r'^sill-1', 'sill1'), (r'^sg.*?(_[ab])?$', r'sg11.04\1'), (r'^plf([fe])', r'lf\1'), (r'^tabR', 'tabL'), (r'^cl(.*)([012])True', r'cl\g<1>0True'), (r'^scw1', 'scw0'), (r'^jst.', 'jst0'), (r'^fp..', 'fpFL'), (r'^tabFR', 'tabFL'), (r'^axle.', 'axle0'), (r'^wbt.', 'wbt0'), (r'^tb.', 'tb0'), (r'^brk.*?(_[ab])?$', r'brk0-1\1'), (r'^scp1', 'scp0'), (r'^bp.', 'bp1')]
def share(K):
    """pieces of one shape read one patch of the map"""
    import re
    M = {}
    for k in K.charts:
        n = k
        for a, b in AL: n = re.sub(a, b, n)
        if n != k and n in K.charts: M[k] = n
    for k in M:
        while M[k] in M: M[k] = M[M[k]]
    K.faces = [[(M.get(f[0], f[0]), *f[1:]) for f in l] for l in K.faces]; [K.charts.pop(k) for k in M]; [setattr(K.charts[k], 'dens', .5) for k in ('hood_a', 'pglid_b')]
def main(emit, REF, root):
    K = wm.Kit('bone-belfry'); build(K); share(K); em = lambda *a, **k: emit(*a, **k, painters=PAINT); looks.emit_all(K, em, 'bone-belfry', 'Bone Belfry', root + '/bone-belfry', f'{REF}/bone-belfry/bone-belfry.glb', LOST)
