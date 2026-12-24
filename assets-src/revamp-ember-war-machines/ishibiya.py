"""Ember Ishibiya: a rope-pulled stone-thrower on two lashed A-frames; five men in team coats haul the short arm down."""
import numpy as np
import wm, bake as B, crew
from wm import V3, nz, rotm
from bake import C, ss, noise, mix
from parts import *
from battering_ram import planks
WR, WX, WYF, WYB = .45, 1.20, -.85, 1.15; PIV = V3(0, 0, 3.30); RS = np.radians(25); DL = V3(0, np.cos(RS), -np.sin(RS)); TIP = PIV + DL * 2.15; END = PIV - DL * .85; BC = V3(0, 2.0, .66); BR = .34
CREW = [(-.9, -1.95), (0., -1.95), (.9, -1.95), (-.45, -2.45), (.45, -2.45)]
FB, BB, AP = V3(.95, -.55, .55), V3(.95, 1.30, .55), V3(.42, .02, 3.14)
def leg(b, sx, z): t = (z - b[2]) / (AP[2] - b[2]); return V3(sx * (b[0] + (AP[0] - b[0]) * t), b[1] + (AP[1] - b[1]) * t, z)

def boulder(K, name, c, r, bone, n=14, m=9, lods=(0, 1, 2, 3), seed=1, dens=1.0):
    g = wm.rngof(name + str(seed)); d = nz(g.normal(size=(9, 3))); h = g.uniform(.80, .97, 9); P = np.zeros((m, n + 1, 3))
    for i, th in enumerate(np.linspace(np.pi, 0, m)):
        for j in range(n + 1):
            a = 2 * np.pi * (j % n) / n; q = V3(np.sin(th) * np.cos(a), np.sin(th) * np.sin(a), np.cos(th)); k = min([1.03] + [hh / max(q @ dd, 1e-3) for dd, hh in zip(d, h) if q @ dd > .3]); P[i, j] = np.asarray(c) + q * r * k * (1 + .015 * np.sin(5 * a + seed) * np.sin(th))
    f = lambda k: np.unique(np.r_[np.round(np.arange(k) * n / k).astype(int), n])
    K.grid(name, P, np.linspace(0, 1, n + 1), np.linspace(0, 1, m), 'stone', bone, [np.arange(n + 1), f(8), f(6), f(5)], [np.arange(m), wm.pick(m, 6), wm.pick(m, 5), wm.pick(m, 4)], True, dens, lods=lods, size=(2 * np.pi * r * .8, np.pi * r))

def build(K):
    b = 'Body'; bm = lambda n, p, q, w, h, mat='timber', **kw: K.beam(n, p, q, w, h, mat, kw.pop('bone', b), **{'dens': .7, **kw})
    for s, sx in (('L', 1), ('R', -1)):
        for e, y in (('F', WYF), ('B', WYB)):
            c = V3(sx * WX, y, WR); wheel(K, f'W{e}{s}', c, sx, WR, .165, f'Wheel.{e}{s}', hub=.088, share='dw', disc=True, fw=.075)
            for q in (1, -1): K.disc(f'W{e}{s}pl{q}', c + V3(sx * q * .062, 0, 0), WR - .068, (sx * q, 0, 0), 'plank', f'Wheel.{e}{s}', n=20, paint=planks(5), uvkey=f'dwp{q}')
        bm(f'sill{s}', (sx * .85, -1.5, .50), (sx * .85, 2.0, .50), .20, .22)
        for y in (WYF, WYB): bm(f'blk{s}{y}', (sx * 1.0, y - .17, WR), (sx * 1.0, y + .17, WR), .12, .18, 'dark', lods=(0, 1))
        for i, base in enumerate((FB, BB)):
            p, a = base * [sx, 1, 1], AP * [sx, 1, 1]; e = a + nz(a - p) * .22; K.pole(f'fr{s}{i}', p, e, .13, .100, 'timber', b, n=12, nseg=7, secs=(None, 7, 5, 4), rows=(None, 4, 2, 2)); K.beam(f'shoe{s}{i}', (p[0], p[1] - .15, .69), (p[0], p[1] + .15, .69), .24, .16, 'dark', b, lods=(0, 1, 2), dens=.6)
            for z in (1.05, 2.0): q = leg(base, sx, z); K.lash(f'fl{s}{i}{z}', q, a - p, .118 - .02 * (z > 1.5), 5, .015, b, n=10, lods=(0, 1))
            for z in (.95, 1.95): K.beam(f'peg{s}{i}{z}', leg(base, sx, z) + [sx * .06, 0, -.10], leg(base, sx, z) + [sx * .17, 0, -.10], .03, .03, 'dark', b, lods=(0,), nseg=2)
        K.lash(f'apx{s}', AP * [sx, 1, 1] + [0, 0, -.12], (0, 0, 1), .155, 6, .017, b, n=12, lods=(0, 1, 2))
        for z in (1.05, 2.0): f, r = leg(FB, sx, z), leg(BB, sx, z); bm(f'tie{s}{z}', f + [0, -.12, 0], r + [0, .12, 0], .09, .09)
        f1, r1, f2, r2 = leg(FB, sx, 1.05), leg(BB, sx, 1.05), leg(FB, sx, 2.), leg(BB, sx, 2.); K.pole(f'dg{s}a', f1, r2, .042, .036, 'pole', b, n=7, lods=(0, 1, 2)); K.pole(f'dg{s}b', r1 + [sx * .05, 0, 0], f2 + [sx * .05, 0, 0], .042, .036, 'pole', b, n=7, lods=(0, 1, 2)); K.lash(f'dgl{s}', (f1 + r2) / 2 + [sx * .02, 0, 0], (0, .2, 1), .065, 4, .012, b, n=8, lods=(0,))
        # bearings
        bm(f'bear{s}', (sx * .43, -.17, 3.28), (sx * .43, .17, 3.28), .20, .34, 'dark', nseg=2)
        for dz in (-1, 1): bm(f'bst{s}{dz}', (sx * .43, -.19, 3.28 + dz * .185), (sx * .43, .19, 3.28 + dz * .185), .24, .03, 'iron', nseg=2, capmat='iron', lods=(0, 1), rough=.3)
        for y in (-.12, .12): bm(f'bsv{s}{y}', (sx * .54, y, 3.09), (sx * .54, y, 3.47), .04, .02, 'iron', up=(1, 0, 0), nseg=2, capmat='iron', lods=(0,), rough=.3)
        K.lathe(f'cap{s}', [(.11, .53), (.115, .60), (.10, .635), (.05, .655), (.001, .66)], PIV, (sx, 0, 0), 'iron', b, n=12, secs=(None, 8, 5, 4), lods=(0, 1, 2))
        # cradle
        K.pole(f'cr{s}', (sx * .27, 1.55, .24), (sx * .27, 2.45, .24), .085, mat='bark', bone=b, n=10, lods=(0, 1, 2))
        for y in (1.75, 2.3): K.pole(f'crl{s}{y}', (sx * .27, y, .24), (sx * .38, y, .0), .05, mat='pole', bone=b, n=7, nseg=2, lods=(0, 1))
        for y in (1.9, 2.40): K.lash(f'crk{s}{y}', (sx * .27, y, .24), (0, 1, 0), .085, 3, .013, b, n=8, lods=(0,))
        # curtain hung between the legs, following their lean
        zt, zb = 1.66, 1.02; x0, x1 = leg(FB, 1, zt)[0] + .135, leg(FB, 1, zb)[0] + .135; y0, y1 = -.52, 1.27
        P = cloth_grid((sx * x0, y0 if sx > 0 else y1, zt), (0, (y1 - y0) * sx, 0), (sx * (x1 - x0), 0, zb - zt), 25, 7, fold=.024, waves=8, seed=11 + sx, sag=.012, n=(sx, 0, 0)); K.sheet(f'maku{s}', P, 'team', b, th=.006, marks=[(.27, .56, .18), (.73, .56, .18)], band=[(.03, .09)], cols=(None, 13, 5, 2), rows=(None, 4, 2, 2), dens=1.25)
        K.rope(f'mr{s}', [(sx * (x0 + .01), y0 - .1 + i * (y1 - y0 + .2) / 6, zt + .012 - .01 * (i % 2)) for i in range(7)], .010, b, n=5, lods=(0, 1), rows=(None, 4, 2, 2))
        K.pole(f'lp{s}', (sx, -1.3, .62), (sx, -1.3, 2.27), .045, .038, 'pole', b, n=8, lods=(0, 1, 2, 3)); K.beam(f'lpa{s}', (sx, -1.30, 2.18), (sx * 1.0, -1.52, 2.18), .035, .035, 'dark', b, lods=()); lantern(K, f'lan{s}', (sx, -1.3 - .0, 1.95), .30, .115, f'Lantern.{s}')
        nobori(K, f'nb{s}', (sx * 1.05, 1.95, .55), 4.55, f'Banner.{s}', (sx * .7071, .7071, 0), .34, 1.50, seed=8 + sx, mat='pole', r=.026, mon=.42)
    for y in (-1.45, -.2, .9, 1.95): bm(f'cs{y}', (-.95, y, .50), (.95, y, .50), .18, .18, lods=(0, 1, 2) if abs(y) > 1 else (0, 1), dens=.5)
    for y in (WYF, WYB): K.pole(f'ax{y}', (-1.15, y, WR), (1.15, y, WR), .05, mat='dark', bone=b, n=8, lods=(0, 1, 2), dens=.6)
    for i in range(9): bm(f'dk{i}', (-.82, -1.35 + i * .4, .625), (.82, -1.35 + i * .4, .625), .375, .05, 'plank', lods=(0, 1), nseg=4, uvkey=f'dk{i % 5}', dens=.8)
    P = np.array([[(x, y, .655) for x in (-.82, .82)] for y in (2.03, -1.53)]); P = P[:, ::-1]; K.grid('deck', P, [0, 1], [0, 1], 'plank', b, [np.arange(2)] * 4, [np.arange(2)] * 4, lods=(2, 3), dens=.4, occ=False, paint=planks(9, False))
    for z in (1.05, 2.0):
        for i, base in enumerate((FB, BB)): q = leg(base, 1, z); bm(f'cx{z}{i}', (-q[0] - .12, q[1], z), (q[0] + .12, q[1], z), .09, .09, lods=(0, 1, 2))
    for y in (1.6, 2.45): bm(f'crx{y}', (-.33, y, .27), (.33, y, .27), .10, .10, 'dark', lods=(0, 1))
    K.pole('axle', (-.62, 0, 3.30), (.62, 0, 3.30), .065, mat='iron', bone=b, n=12, capmat='iron', rough=.2, lods=(0, 1, 2))
    # the arm: one tapered trunk, iron hoops, rope wraps
    A = 'Arm'; r = wm.rngof('arm'); ts = np.linspace(-.85, 2.15, 13); rad = np.interp(ts, [-.85, 0, .8, 1.6, 2.15], [.112, .150, .130, .100, .072]); K.tube('arm', [PIV + DL * t + V3(r.normal(0, .008), 0, r.normal(0, .008)) for t in ts], rad * (1 + r.normal(0, .02, 13)), 'timber', A, n=14, secs=(None, 9, 6, 4), rows=(None, 6, 3, 2), capmat='endgrain', dens=1.0)
    for i, (t, q) in enumerate(((-.2, .168), (.2, .166), (1.4, .116), (-.72, .130), (2.12, .083))): K.lathe(f'hp{i}', [(q - .025, -.035), (q, -.035), (q + .005, 0), (q, .035), (q - .025, .035)], PIV + DL * t, DL, 'iron', A, n=14, secs=(None, 9, 6, 4), rows=(None, 5, 3, 3), lods=(0, 1, 2) if i < 3 else (0, 1), paint=tyre(8))
    for i, t in enumerate((.36, .92, 1.75, -.55)): K.lash(f'aw{i}', PIV + DL * t, DL, float(np.interp(t, ts, rad)), 6, .013, A, n=12, lods=(0, 1))
    for sx in (1, -1): K.lathe(f'hub{sx}', [(.115, .13), (.115, .29), (.09, .32), (.07, .32)], PIV, (sx, 0, 0), 'iron', A, n=12, secs=(None, 8), lods=(0, 1))
    bc = END - DL * .02; K.pole('bar', bc + [-1.06, 0, 0], bc + [1.06, 0, 0], .065, mat='timber', bone=A, n=10); K.lash('barx', bc, (1, 0, 0), .10, 9, .015, A, n=12, lods=(0, 1, 2))
    for sx in (1, -1): K.lathe(f'bcp{sx}', [(.072, .98), (.078, 1.00), (.078, 1.07), (.06, 1.12), (.02, 1.15), (.001, 1.15)], bc, (sx, 0, 0), 'brass', A, n=12, secs=(None, 8, 5, 4), rows=(None, 4, 3, 3), lods=(0, 1, 2))
    P = np.zeros((7, 5, 3)); g = cloth_grid((.17, .95, 0), (0, .55, 0), (0, 0, -.62), 9, 9, fold=.022, waves=1.8, seed=3, n=(1, 0, 0)); g[..., 2] += (PIV + DL * 1.0)[2] - .06 - (g[..., 1] - .95) * np.tan(RS); K.sheet('strm', g, 'team', A, th=.004, marks=[(.5, .48, .19)], cols=(None, 5, 3, 2), rows=(None, 5, 3, 2), dens=1.2); K.pole('strp', PIV + DL * .98 + [.17, 0, -.03], PIV + DL * 1.62 + [.17, 0, -.03], .014, mat='pole', bone=A, n=6, lods=(0, 1))
    for t in (1.02, 1.58): K.lash(f'stl{t}', PIV + DL * t + [.06, 0, -.01], DL, float(np.interp(t, ts, rad)) + .035, 2, .009, A, n=10, lods=(0,))
    # sling and stone
    boulder(K, 'stone', BC, BR, 'Boulder', 18, 12)
    pr = [(.02, -.375), (.18, -.345), (.30, -.255), (.37, -.13), (.392, -.01), (.375, .06), (.362, .055), (.378, -.01), (.356, -.12), (.29, -.235), (.17, -.32), (.02, -.35)]; K.lathe('pouch', pr[:6], BC, (0, 0, 1), 'hide', 'Sling', n=16, secs=(None, 10, 7, 5), rows=(None, 5, 4, 3), wob=.02); K.lathe('pouchi', pr[6:], BC, (0, 0, 1), 'hide', 'Sling', n=16, secs=(None, 10, 7, 5), rows=(None, 4, 3, 2), wob=.02, dens=.4)
    for i, a in enumerate((0, 1.57, 3.14, 4.0)):
        p = BC + V3(.385 * np.cos(a), .385 * np.sin(a), .04); t = TIP + V3(.045 * np.cos(a), .045 * np.sin(a), -.06); K.rope(f'sc{i}', [p, p + (t - p) * .3 + V3(-.10 * np.cos(a), -.10 * np.sin(a), 0), p + (t - p) * .65 + V3(-.05 * np.cos(a), -.05 * np.sin(a), 0), t], .015, 'Sling', n=6, rows=(None, 3, 3, 2), lods=(0, 1, 2) if i != 3 else (0, 1)); K.lash(f'sck{i}', p, (0, 0, 1), .018, 3, .011, 'Sling', n=8, lods=(0,))
    K.lathe('ring', [(.075, -.02), (.10, .0), (.10, .05), (.07, .075), (.001, .08)], TIP, DL, 'iron', A, n=12, secs=(None, 8), lods=(0, 1))
    # deck load: spare stones, brazier with an iron heating in it, folded hide, coil
    for i, (x, y, z, q) in enumerate(((.60, 1.55, .85, .2), (.62, 1.20, .84, .19), (.82, 1.40, .83, .18), (.68, 1.38, 1.14, .17))): boulder(K, f'sp{i}', (x, y, z), q, b, 11, 7, lods=(0, 1, 2) if i in (0, 1, 3) else (0, 1), seed=i, dens=.8)
    c = V3(-.55, 1.62, .645); K.lathe('bowl', [(.02, .27), (.17, .295), (.245, .37), (.265, .42), (.255, .43), (.235, .415), (.18, .36), (.10, .34)], c, (0, 0, 1), 'iron', b, n=14, secs=(None, 9, 6, 5), rows=(None, 6, 5, 4), lods=(0, 1, 2)); K.disc('brc', c + [0, 0, .385], .215, (0, 0, 1), 'coals', b, n=14, dens=1.6, mud=0, lods=(0, 1, 2))
    for i in range(9): a = i * 2.4; q = .04 + .017 * i; K.lathe(f'lp{i}', [(.001, -.02), (.04, .0), (.034, .035), (.001, .05)], c + [q * np.cos(a), q * np.sin(a), .39], (.3 * np.cos(a), .2, 1), 'coals', b, n=6, lods=(0,), dens=1.6, mud=0, uvkey=f'lp{i % 4}')
    for i in range(3): a = 2 * np.pi * i / 3 + .3; bm(f'brl{i}', c + [np.cos(a) * .25, np.sin(a) * .25, 0], c + [np.cos(a) * .17, np.sin(a) * .17, .31], .03, .03, 'iron', capmat='iron', lods=(0, 1), rough=.4)
    K.pole('poker', c + [.36, -.12, .52], c + [-.08, .04, .40], .014, mat='iron', bone=b, n=6, lods=(0, 1), capmat='iron')
    # hauling ropes: top on the bar, bottom in the hands, a tail hanging below
    for n, (cx, cy) in enumerate(CREW):
        top, bot = V3(cx, bc[1], bc[2] - .05), V3(cx, cy + .22, 1.86); w = lambda p, n=n, zt=bc[2], zb=1.86: {'Arm': np.clip((p[:, 2] - zb) / (zt - zb), 0, 1), f'Crew{n}': 1 - np.clip((p[:, 2] - zb) / (zt - zb), 0, 1)}
        pts = [top + (bot - top) * t + V3(0, .03 * (n % 2 * 2 - 1) * np.sin(np.pi * t), 0) for t in np.linspace(0, 1, 6)] + [V3(cx, cy + .22, 1.70), V3(cx + .02, cy + .24, 1.45), V3(cx - .01, cy + .23, 1.20), V3(cx + .01, cy + .25, 1.02)]; K.rope(f'haul{n}', pts, .018, w, n=6, rows=(None, 6, 4, 3), uvkey=None, dens=.8); K.lash(f'hk{n}', V3(cx, bc[1], bc[2]), (1, 0, 0), .066, 5, .014, A, n=8, lods=(0, 1))

def main(emit, REF, root):
    import counts
    K = wm.Kit('ishibiya'); build(K); ref = f'{REF}/ishibiya/ishibiya.glb'; men = {}
    for v in 'BC': men[v] = crew.Man(v, 1, drop=('spear', 'banner', 'sword', 'armor')); men[v].rects(K, 100, {'face': 200, 'kimono': 230, 'hakama': 150, 'tabi': 100, 'lacquer': 150, 'blade': 32, 'eye': 32}, team=('kimono',))
    for n, (cx, cy) in enumerate(CREW):
        man = men['BCBCB'[n]]; hi, lo = ('L', 'R') if n % 2 else ('R', 'L'); m = crew.worker(man, lean=-2 - n % 3, twist=(8 if hi == 'R' else -8), grips={hi: (0, -.22, 1.94), lo: (0, -.22, 1.76)}, shaft=(0, 0, 1), head=-10 - 3 * (n % 2), zs=(.08, .52, .95), poles={'L': V3(.75, -.05, 1.2), 'R': V3(-.75, -.05, 1.2)})
        man.add(K, man.skin(m), crew.feet_map(n, f'Crew{n}'), (1900, 640, 150, 85), xf=(rotm((0, 0, 1), 180), V3(cx, cy, 0)))
    counts.show(K); emit(K, 'ishibiya', 'Ishibiya', root + '/ishibiya', ref, 'all')
