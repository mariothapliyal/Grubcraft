"""Ember Seiro: the siege tower. One kit holds the finished unit, its three assembly looks, a damaged unit and the four pieces it
falls into, so all of them share one set of maps. Numbers follow the game's current tower; the gangway now lands level (see dock.py)."""
import json, os
import numpy as np
import wm, bake as B, crew, export
from wm import V3, nz, rotm
from bake import C, ss, noise, mix
from parts import *
from battering_ram import gablepaint
from ishibiya import boulder
R_, WX, WY, SILL = .80, 1.78, 1.42, 1.02; TA, TB = (1.14, 2.55, 1.50, 1.80), (2.55, 4.00, 1.42, 1.72); DK, HX, HY, PT = 4.50, 1.65, 1.95, 5.62; EAVE, RIDGE, MX, MT = 6.10, 6.85, 1.88, 7.20
HINGE = V3(0, -HY + .06, DK); BL, BW, WW = 2.95, 1.65, 1.65; CREW = [(-1.2, -.2), (1.2, -.2), (-.5, .25), (.5, .25)]
BR = rotm((1, 0, 0), -110) @ rotm((0, 0, 1), 180)
bw = lambda p: BR @ np.asarray(p, float) + HINGE
def under(y): return np.interp(y, [0, .9, 2.05, 3], [-.42, -.36, -.165, -.150])      # the gangway thins towards the wall it lands on

def rowpaint(n, tone=C(.27, .19, .115)):
    def f(x):
        col, ro, me, H, a, b = B.wood(x, tone, .6); u = x.t / x.size[1] * n; d = np.abs(u - np.round(u)) / n * x.size[1]; j = ss(.016, .004, d); return col * (.75 + .5 * noise(np.floor(u) * 7.3, 0 * u, 5))[..., None] * (1 - .85 * j)[..., None], ro, me, H - j * .004, None, None
    return f

def build(K):
    b, T = 'Body', 'Top'; ct = {}
    def pool(kind, n): ct[kind] = ct.get(kind, -1) + 1; return f'{kind}_{ct[kind] % n}'
    def bm(n, p, q, w, h, mat='timber', bone=b, **kw): K.beam(n, p, q, w, h, mat, bone, **{'dens': .7, **kw})
    def pl(nm_, p, q, r, r1=None, bone=b, kind='log', pn=5, mat='pole', **kw):
        kw = {'n': 8, 'nseg': 3, 'dens': .7, 'secs': (None, 5, 4, 3), **kw}; K.pole(nm_, p, q, r, r1 or r * .9, mat, bone, uvkey=pool(kind, pn), **kw)
    def lk(n, p, ax, r, bone=b, lods=(0,), t=4, rr=.017): K.lash(n, p, ax, r, t, rr, bone, n=6, k=3, lods=lods, uvkey=pool('lk', 6), dens=.8)
    K.tag = '1234'
    for s, sx in (('L', 1), ('R', -1)):
        for e, sy in (('F', -1), ('B', 1)):
            c = (sx * WX, sy * WY, R_); wheel(K, f'W{e}{s}', c, sx, R_, .185, f'Wheel.{e}{s}', 12, .13, share='wh', fw=.15, dens=.85)
        bm(f'sill{s}', (sx * 1.50, -2.05, SILL), (sx * 1.50, 2.05, SILL), .25, .26, 'dark', lods=(0, 1, 2, 3))
        for y in (-WY, WY): bm(f'axb{s}{y}', (sx * 1.45, y - .23, .84), (sx * 1.45, y + .23, .84), .2, .18, 'dark', uvkey='axb')
    for i, y in enumerate((-1.95, -WY, -.5, .5, WY, 1.95)): bm(f'cs{i}', (-1.6, y, SILL), (1.6, y, SILL), .22, .24, 'dark', uvkey=f'cs{i % 3}', lods=(0, 1, 2) if i in (0, 5) else (0, 1), dens=.6)
    for y in (-WY, WY): K.pole(f'ax{y}', (-1.78, y, R_), (1.78, y, R_), .07, mat='iron', bone='Root', n=8, lods=(0, 1, 2), dens=.4, capmat='iron', rough=.2)
    def tier(L, spec, pt, dt, thick=.13):
        z0, z1, hx, hy = spec; K.tag = pt
        for s, sx in (('L', 1), ('R', -1)):
            for i, y in enumerate((-hy, 0., hy)):
                pl(f'post{L}{s}{i}', (sx * hx, y, z0 - .04), (sx * hx, y, z1 + .04), thick, thick * .92, kind='post', pn=6, mat='timber', n=10, secs=(None, 6, 4, 3), dens=.8, lods=(0, 1, 2, 3) if i != 1 else (0, 1, 2))
        for zi, z in enumerate((z0 + .10, (z0 + z1) / 2, z1 - .10)):
            far = (0, 1, 2, 3) if zi == 2 else (0, 1, 2)
            for sy in (1, -1): pl(f'lx{L}{zi}{sy}', (-hx - .28, sy * (hy + .11), z), (hx + .28, sy * (hy + .11), z), .075, bow=.02, lods=far)
            for sx in (1, -1): pl(f'ly{L}{zi}{sx}', (sx * (hx + .11), -hy - .28, z + .15), (sx * (hx + .11), hy + .28, z + .15), .075, bow=.02, lods=far)
            for sx in (1, -1):
                for y in (-hy, 0., hy): lk(f'lk{L}{zi}{sx}{y}', (sx * hx, y, z), (0, 0, 1), thick + .02, lods=(0, 1) if y else (0,), t=4)
        K.tag = dt; a, c = z0 + .22, z1 - .22
        for sx in (1, -1):
            x = sx * (hx + .20)
            for i, (ya, yb) in enumerate(((-hy, 0.), (0., hy))): pl(f'dy{L}{sx}{i}a', (x, ya, a), (x, yb, c), .05, kind='diag', pn=4, n=6, lods=(0, 1, 2)); pl(f'dy{L}{sx}{i}b', (x + sx * .06, ya, c), (x + sx * .06, yb, a), .05, kind='diag', pn=4, n=6, lods=(0, 1))
        for sy in (1, -1): y = sy * (hy + .20); pl(f'dx{L}{sy}a', (-hx, y, a), (hx, y, c), .05, kind='diag', pn=4, n=6, lods=(0, 1, 2)); pl(f'dx{L}{sy}b', (-hx, y + sy * .06, c), (hx, y + sy * .06, a), .05, kind='diag', pn=4, n=6, lods=(0, 1, 2)); lk(f'dk{L}{sy}', (0, y + sy * .03, (a + c) / 2), (1, 0, .5), .085)
    tier('A', TA, '234', '234'); tier('B', TB, '234', '34')
    # ------------------------------------------------------------ platform
    K.tag = '34'; zc = TB[1] + .13
    for x in (-1.5, -.5, .5, 1.5): bm(f'lb{x}', (x, -HY - .06, zc), (x, HY + .06, zc), .2, .22, 'dark', T, uvkey=f'lb{abs(x)}', lods=(0, 1, 2, 3) if abs(x) > 1 else (0, 1, 2))
    for i, y in enumerate((-HY + .1, -.65, .65, HY - .1)): bm(f'cj{i}', (-HX - .04, y, zc + .19), (HX + .04, y, zc + .19), .16, .16, 'dark', T, uvkey=f'cj{i % 2}', lods=(0, 1, 2) if i in (0, 3) else (0, 1))
    for sx in (1, -1):
        for y in (-1.45, 0., 1.45): pl(f'co{sx}{y}', (sx * (TB[2] - .1), y, TB[1] - .35), (sx * (HX - .08), y, zc + .05), .065, bone=T, kind='corb', pn=3, n=7, lods=(0, 1))
    for i in range(13): w = (2 * HY - .08) / 13; y = -HY + .04 + w * (i + .5); j = wm.rngof(f'dk{i}'); bm(f'dk{i}', (-HX + .03 + j.normal(0, .012), y, DK - .04 + j.normal(0, .004)), (HX - .03 + j.normal(0, .012), y, DK - .04), w - .014, .08, 'plank', T, uvkey=f'dk{i % 6}', nseg=3, lods=(0, 1), dens=.8)
    P = np.array([[(x, y, DK - .004) for x in (HX - .03, -HX + .03)] for y in (-HY + .04, HY - .04)]); K.grid('deck', P[:, ::-1], [0, 1], [0, 1], 'plank', T, [np.arange(2)] * 4, [np.arange(2)] * 4, lods=(2, 3), dens=.35, occ=False, paint=rowpaint(13)); K.grid('decku', P - [0, 0, .07], [0, 1], [0, 1], 'dark', T, [np.arange(2)] * 4, [np.arange(2)] * 4, lods=(2, 3), dens=.1, occ=False)
    def rim(n, top, bot, bone):
        t, q = np.array([*top, top[0]], float), np.array([*bot, bot[0]], float); a = np.cross(t[1] - t[0], t[2] - t[1]); P = np.stack([t, q]) if a[2] < 0 else np.stack([t[::-1], q[::-1]]); K.grid(n, P, np.linspace(0, 1, len(t)), [0, 1], 'dark', bone, [np.arange(len(t))] * 4, [np.arange(2)] * 4, lods=(2, 3), dens=.25, occ=False)
    box = [(-HX + .03, -HY + .04), (HX - .03, -HY + .04), (HX - .03, HY - .04), (-HX + .03, HY - .04)]; rim('dkr', [(x, y, DK - .004) for x, y in box], [(x, y, DK - .074) for x, y in box], T)
    pp = [(sx * (HX - .08), y) for sx in (1, -1) for y in (-1.62, -.32, .98, 1.88)] + [(x, HY - .08) for x in (-.8, .8)]
    for i, (x, y) in enumerate(pp): pl(f'pp{i}', (x, y, DK - .05), (x, y, PT + .12), .07, .06, bone=T, kind='pp', pn=3, lods=(0, 1, 2)); lk(f'ppl{i}', (x, y, PT - .01), (0, 0, 1), .075, T)
    for s, sx in (('L', 1), ('R', -1)):
        x = sx * (HX - .08)
        for q, z in enumerate((PT, DK + .45)): pl(f'rl{s}{q}', (x, -1.78, z), (x, HY + .06, z), .06, bone=T, bow=.015, lods=(0, 1, 2) if q == 0 else (0,))
        # masts with pulleys, stays and the cross beam
        m = sx * MX; pl(f'mast{s}', (m, -HY + .02, DK - .2), (m, -HY + .02, MT), .10, .075, bone=T, kind='mast', pn=2, n=10, nseg=6, dens=.9, lods=(0, 1, 2, 3)); pl(f'stay{s}', (m, -HY + .02, PT - .3), (sx * (HX - .1), -1.2, PT + .5), .05, bone=T, kind='corb', pn=3, n=7, lods=(0, 1))
        bm(f'mk{s}', (sx * 1.45, -HY + .02, DK - .12), (sx * 2.02, -HY + .02, DK - .12), .16, .16, 'dark', T, uvkey='axb', lods=(0, 1))
        for i, z in enumerate((DK + .28, DK + 1.2, DK + 2.4)): lk(f'ml{s}{i}', (m, -HY + .02, z), (0, 0, 1), .097 - .006 * i, T, (0, 1), t=6)
        K.lathe(f'pul{s}', [(.03, -.055), (.14, -.055), (.145, -.04), (.115, 0), (.145, .04), (.14, .055), (.03, .055)], (m - sx * .01, -HY - .12, MT - .16), (sx, 0, 0), 'iron', T, n=14, secs=(None, 9, 6, 4), rows=(None, 5, 3, 3), lods=(0, 1, 2), uvkey='pul', dens=1.2); bm(f'pub{s}', (m, -HY + .06, MT - .02), (m, -HY - .20, MT - .02), .16, .05, 'iron', T, capmat='iron', lods=(0, 1), rough=.3, uvkey='pub'); bm(f'puc{s}', (m + sx * .075, -HY - .12, MT - .26), (m + sx * .075, -HY - .12, MT), .02, .07, 'iron', T, up=(1, 0, 0), capmat='iron', lods=(0,), rough=.3, uvkey='puc')
    pl('mcross', (-MX - .12, -HY + .02, MT - .45), (MX + .12, -HY + .02, MT - .45), .065, bone=T, lods=(0, 1, 2)); 
    for q, z in enumerate((PT, DK + .45)): pl(f'rlb{q}', (-HX - .05, HY - .08, z), (HX + .05, HY - .08, z), .06, bone=T, lods=(0, 1, 2) if q == 0 else (0,))
    r0, r1, rx = -.95, HY + .1, HX + .12
    for sx in (1, -1):
        for y in (r0 + .15, .45, r1 - .25): pl(f'rp{sx}{y}', (sx * (HX - .1), y, PT - .1), (sx * (HX - .1), y, EAVE), .075, bone=T, kind='pp', pn=3, lods=(0, 1, 2) if y != .45 else (0, 1)); lk(f'rpl{sx}{y}', (sx * (HX - .1), y, EAVE - .02), (0, 0, 1), .08, T)
        pl(f'pur{sx}', (sx * (HX - .1), r0 - .05, EAVE), (sx * (HX - .1), r1 - .05, EAVE), .07, bone=T, lods=(0, 1))
    for i, y in enumerate((r0 + .15, r1 - .25)):
        pl(f'tb{i}', (-HX - .02, y, EAVE + .02), (HX + .02, y, EAVE + .02), .07, bone=T, lods=(0, 1)); pl(f'kp{i}', (0, y, EAVE), (0, y, RIDGE - .05), .06, bone=T, kind='corb', pn=3, lods=(0,))
    for i, y in enumerate(np.linspace(r0 + .08, r1 - .1, 6)):
        for sx in (1, -1): pl(f'rf{i}{sx}', (sx * (rx - .02), y, EAVE - .17), (0, y, RIDGE - .02), .045, bone=T, kind='raf', pn=2, n=6, lods=(0,), dens=.5)
    pl('rpole', (0, r0 + .02, RIDGE - .04), (0, r1 - .02, RIDGE - .04), .08, bone=T, lods=(0, 1))
    for sx in (-.28, .28): pl(f'lad{sx}', (sx, HY + .34, .02), (sx, HY + .10, DK + .6), .04, kind='diag', pn=4, n=7, nseg=5, lods=(0, 1, 2))
    for i in range(12): t = (i + 1) / 13; pl(f'rung{i}', (-.33, HY + .33 - .21 * t, DK * t), (.33, HY + .33 - .21 * t, DK * t), .024, kind='rung', pn=2, n=6, nseg=2, lods=(0, 1), dens=.6)
    # ------------------------------------------------------------ hides, curtains, roof
    def hides(n, o, u, v, out, cols=4, bone=b, dens=.55, nu=8, nv=5, seed=0, tag='4', flat=.022):
        K.tag = tag; P = cloth_grid(o, u, v, nu, nv, fold=flat, waves=cols * .5, seed=seed, n=out); r = np.random.default_rng(seed + 50); P[-1] += np.outer(r.normal(0, .035, nu), nz(v)); P[:, 0] += nz(u) * r.normal(0, .015, (nv, 1)); P[:, -1] += nz(u) * r.normal(0, .015, (nv, 1)); K.sheet(n, P, 'hide', bone, th=.016, cols=(None, 5, 3, 2), rows=(None, 3, 2, 2), dens=dens)
    z0, z1, hx, hy = TA; zm = (z0 + z1) / 2 + .10
    for sx in (1, -1):
        for i, (ya, yb) in enumerate(((-1.80, -.55), (-.62, .60), (.52, 1.80))): x = sx * (hx + .29 + .02 * (i % 2)); hides(f'skA{sx}{i}', (x, ya if sx > 0 else yb, zm + .03 * (i % 2)), (0, (yb - ya) * sx, 0), (sx * .04, 0, -(zm - z0 - .02)), (sx, 0, 0), seed=i + 3 * (sx > 0), tag='34' if sx < 0 and i < 2 else '4')
        K.tag = '4'; K.rope(f'skr{sx}', [(sx * (hx + .325 + .015 * (i % 2)), -1.86 + i * .62, zm - .10 - .01 * (i % 2)) for i in range(7)], .015, b, n=5, lods=(0, 1), rows=(None, 4, 2, 2), uvkey='skr', dens=.7)
    for sy in (1, -1):
        for i, (xa, xb) in enumerate(((-1.5, .05), (-.03, 1.5))): y = sy * (hy + .29 + .02 * i); hides(f'skB{sy}{i}', (xb if sy > 0 else xa, y, zm), ((xb - xa) * -sy, 0, 0), (0, sy * .04, -(zm - z0 - .02)), (0, sy, 0), seed=20 + i + sy, tag='34' if sy < 0 and i else '4')
        zt = (TB[0] + TB[1]) / 2 + .10; hides(f'skC{sy}', (1.3 * sy, sy * (TB[3] + .29), zt), (-2.6 * sy, 0, 0), (0, sy * .05, -(zt - TB[0] - .10)), (0, sy, 0), cols=6, nu=11, nv=5, seed=30 + sy)
    for sx in (1, -1):
        for i, (ya, yb) in enumerate(((-1.66, -.30), (-.36, 1.0), (.94, 1.92))): x = sx * (HX - .02 + .015 * (i % 2)); hides(f'pa{sx}{i}', (x, ya if sx > 0 else yb, PT - .03), (0, (yb - ya) * sx, 0), (sx * .02, 0, -(PT - DK - .02)), (sx, 0, 0), bone=T, seed=40 + i + 3 * sx, tag='34' if sx > 0 and i == 1 else '4')
    for i, (xa, xb) in enumerate(((-1.6, .04), (-.04, 1.6))): hides(f'pr{i}', (xb, HY - .02 + .015 * i, PT - .03), (xa - xb, 0, 0), (0, .02, -(PT - DK - .02)), (0, 1, 0), bone=T, seed=50 + i, cols=5)
    K.tag = '4'
    def maku(n, o, u, v, out, marks, bone=T, waves=12, nu=33, seed=0, dens=.8, band=((.03, .085),), cols=(None, 13, 5, 2)): K.sheet(n, cloth_grid(o, u, v, nu, 5, fold=.022, waves=waves, seed=seed, sag=.010, n=out), 'team', bone, th=.006, marks=marks, band=band, cols=cols, rows=(None, 3, 2, 2), dens=dens)
    for sx in (1, -1):
        x = sx * (HX + .035); maku(f'mt{sx}', (x, -1.72 if sx > 0 else 1.96, PT - .01), (0, 3.68 * sx, 0), (sx * .03, 0, -.50), (sx, 0, 0), [(q, .56, .155) for q in (.18, .5, .82)], seed=60 + sx, waves=15, nu=31)
        for i, yc in enumerate((-1.02, 0., 1.02)): x = sx * (TB[2] + .31); zt = TB[1] - .10; maku(f'mb{sx}{i}', (x, yc - .44 * sx, zt), (0, .88 * sx, 0), (sx * .05, 0, -1.22), (sx, 0, 0), [(.5, .42, .235)], b, 3, 11, 70 + i + sx, 1.0, ((.03, .10),), (None, 6, 4, 2)); K.pole(f'mbp{sx}{i}', (x, yc - .50, zt + .015), (x, yc + .50, zt + .015), .022, mat='pole', bone=b, n=6, nseg=2, uvkey='mbp', lods=(0, 1), secs=(None, 4))
    maku('mr', (1.70, HY + .035, PT - .01), (-3.4, 0, 0), (0, .03, -.50), (0, 1, 0), [(q, .56, .155) for q in (.25, .75)], seed=66, waves=14, nu=27)
    # roof: hides laid like big shingles, battens, the team cloth over the ridge
    sl = np.arctan2(RIDGE + .04 - EAVE + .12, rx); nrm = lambda sx: V3(sx * np.sin(sl), 0, np.cos(sl)); rp = lambda sx, t, y, l=0.: V3(sx * rx * (1 - t), y, EAVE - .12 + (RIDGE + .16 - EAVE) * t) + nrm(sx) * l
    for sx in (1, -1):
        for q in range(2):
            for i in range(3):
                ya, yb = r0 + i * (r1 - r0) / 3 - .03, r0 + (i + 1) * (r1 - r0) / 3 + .04; t0, t1 = (-.02, .56) if q == 0 else (.46, 1.0); lf = .035 + .022 * q + .012 * (i % 2); A = rp(sx, t1, ya if sx < 0 else yb, lf); E_ = rp(sx, t0, ya if sx < 0 else yb, lf); K.tag = '34' if i == 2 else '4'
                g = np.random.default_rng(80 + i + 3 * q + 7 * (sx > 0)); u = V3(0, (yb - ya) * (1 if sx < 0 else -1), 0); P = cloth_grid(A, u, E_ - A, 7, 5, fold=.018, waves=2.2, seed=80 + i + q * 3 + sx, n=nrm(sx)); P[-1] += np.outer(g.normal(0, .03, 7), nz(E_ - A)); K.sheet(f'rh{sx}{q}{i}', P if np.cross(u, E_ - A) @ nrm(sx) > 0 else P[:, ::-1], 'hide', T, th=.022, cols=(None, 4, 2, 2), rows=(None, 3, 2, 2), dens=.6)
        K.tag = '4'
        for y in (r0 + .22, -.02, 1.0, 1.72): pl(f'bt{sx}{y}', rp(sx, -.03, y, .085), rp(sx, .985, y, .085), .022, bone=T, kind='raf', pn=2, n=6, lods=(0, 1))
        P = cloth_grid(rp(sx, 1.0, .50 + .62 * sx, .105), (0, -1.24 * sx, 0), rp(sx, .12, .5, 0) - rp(sx, 1., .5, 0), 9, 7, fold=.014, waves=2, seed=90 + sx, n=nrm(sx)); K.sheet(f'rc{sx}', P if np.cross(P[0, 1] - P[0, 0], P[1, 0] - P[0, 0]) @ nrm(sx) > 0 else P[:, ::-1], 'team', T, th=.010, marks=[(.5, .55, .33)], cols=(None, 5, 3, 2), rows=(None, 4, 2, 2), dens=.85)
    K.beam('cap', (0, r0 - .10, RIDGE + .13), (0, r1 + .10, RIDGE + .13), .20, .13, 'black', T, rough=.3, capmat='brass', dens=.7)
    for sy in (1, -1):
        B0 = V3(0, r0 - .02 if sy < 0 else r1 + .02, RIDGE + .15); K.tube(f'curl{sy}', [B0 + V3(0, sy * a, c) for a, c in ((-.05, -.02), (0, 0), (.09, .06), (.14, .115), (.155, .19), (.145, .28), (.10, .345), (.04, .355), (.01, .31), (.03, .27))], [.07, .078, .072, .066, .058, .050, .040, .032, .024, .016], 'brass', T, n=9, secs=(None, 6, 4, 3), rows=(None, 6, 4, 4), uvkey='curl', dens=1.1)
        y = r0 - .02 if sy < 0 else r1 + .02; q = [(-rx + .1, EAVE - .1), (rx - .1, EAVE - .1), (.05, RIDGE + .02), (-.05, RIDGE + .02)]
        for t in (1, -1): K.cap(f'gab{sy}{t}', np.array([(x, y + t * sy * .025, z) for x, z in q]), 'red', T, [np.arange(4)] * 4, V3(0, t * sy, 0), 1.0 if t > 0 else .4, None, (0, 1, 2, 3), paint=gablepaint)
        bm(f'gs{sy}', (-rx + .05, y + sy * .03, EAVE - .1), (rx - .05, y + sy * .03, EAVE - .1), .08, .08, 'black', T, uvkey='gs', lods=(0, 1, 2), rough=.3)
        for sx in (1, -1): bm(f'fa{sy}{sx}', rp(sx, -.05, y + sy * .05, .03), rp(sx, .98, y + sy * .05, .03), .04, .15, 'black', T, up=nrm(sx), uvkey='fa', lods=(0, 1, 2), rough=.3, capmat='brass')
        K.lathe(f'gr{sy}', [(.155, .0), (.17, .03), (.20, .03), (.21, .0)], (0, y + sy * .03, EAVE + .24), (0, sy, 0), 'brass', T, n=20, secs=(None, 12, 6, 5), lods=(0, 1), uvkey='gr'); K.disc(f'gm{sy}', (0, y + sy * .04, EAVE + .24), .165, (0, sy, 0), 'team', T, n=20, marks=[(.5, .5, .135)], uvkey='gm', dens=1.5, lods=(0, 1, 2), dirt=.2)
    for s, sx in (('L', 1), ('R', -1)):
        K.lathe(f'mg{s}', [(.082, -.02), (.10, .0), (.10, .03), (.075, .05), (.10, .10), (.085, .17), (.04, .22), (.001, .27)], (sx * MX, -HY + .02, MT), (0, 0, 1), 'brass', T, n=10, secs=(None, 7, 5, 4), rows=(None, 6, 4, 3), uvkey='mg', lods=(0, 1, 2))
        o = V3(sx * MX, -HY + .02 + .085, MT - .62); P = cloth_grid(o, (0, .58, -.04), (0, .06, -.92), 8, 9, fold=.03, waves=1.5, seed=95 + sx, n=(1, 0, 0)); P[:, :, 1] -= (np.linspace(0, 1, 9)[:, None] * np.linspace(0, 1, 8)[None]) * .38; K.sheet(f'pen{s}', P, 'team', f'Pennant.{s}', th=.004, marks=[(.42, .30, .15)], cols=(None, 4, 3, 2), rows=(None, 5, 3, 2), dens=.9)
        for i in range(3): lk(f'pt{s}{i}', (sx * MX, -HY + .02, MT - .70 - .38 * i), (0, 0, 1), .082, f'Pennant.{s}', t=2, rr=.010)
        nobori(K, f'nb{s}', (sx * (HX - .12), HY - .12, DK - .3), 7.22, f'Banner.{s}', (sx * .7071, .7071, 0), .48, 2.3, seed=97 + sx, r=.03, mon=.42, dens=.75)
    for ln, (lx, ly) in enumerate(((1, -1), (-1, -1), (1, 1), (-1, 1))):
        px, py = lx * (HX + .22), ly * (HY - .1); pl(f'la{ln}', (lx * (HX - .08), py, DK + .62), (px + lx * .06, py, DK + .62), .035, bone=T, kind='rung', pn=2, n=6, nseg=2, lods=(0, 1, 2)); pl(f'lb{ln}', (lx * (HX - .05), py, DK + .30), (px - lx * .03, py, DK + .60), .028, bone=T, kind='rung', pn=2, n=6, nseg=2, lods=(0, 1)); lantern(K, f'lan{ln}', (px, py, DK + .30), .34, .13, f'Lantern.{ln}', (px, py, DK + .60), dens=1.0, n=10, m=8)
    # ------------------------------------------------------------ the gangway, in its own frame: y along it, z up from its deck
    G = 'Bridge'; K.xf = (BR, HINGE); K.tag = '34'
    def bearer(n, x, w, bone, lods=(0, 1, 2)):
        ys = [0, .9, 2.05, BL - .02]; K.loft(n, [[(x + sx * w / 2, y, z) for sx, z in ((-1, under(y)), (1, under(y)), (1, -.09), (-1, -.09))] for y in ys], 'dark', bone, secs=(None, 4, 4, 4), rows=(None, 4, 3, 2), corners=[0, 1, 2, 3], capmat='endgrain', dens=.6, uvkey=pool('bear', 3), lods=lods)
    for x in (-BW + .12, -.55, .55, BW - .12): bearer(f'br{x}', x, .16, G, (0, 1, 2) if abs(x) > 1 else (0, 1))
    for i, y in enumerate((.12, .95)): bm(f'bx{i}', (-BW + .05, y, under(y) - .05), (BW - .05, y, under(y) - .05), .15, .12, 'dark', G, uvkey='bx', lods=(0, 1))
    for i in range(14): w = (BL - .06) / 14; j = wm.rngof(f'bd{i}'); bm(f'bd{i}', (-BW + .05 + j.normal(0, .015), .03 + w * (i + .5), -.05), (BW - .05 + j.normal(0, .015), .03 + w * (i + .5), -.05), w - .014, .085, 'plank', G, uvkey=f'dk{i % 6}', lods=(0, 1), nseg=3)
    P = np.array([[(x, y, 0.) for x in (-BW + .05, BW - .05)] for y in (.03, BL - .03)]); two = [np.arange(2)] * 4; K.grid('bdk', P - [0, 0, .008], [0, 1], [0, 1], 'plank', G, two, two, lods=(2, 3), dens=.35, occ=False, paint=rowpaint(14))
    lp = lambda a, c, z=None: [(x, y, under(y) if z is None else z) for x, y in ((a, .03), (c, .03), (c, 1.0), (c, 2.05), (c, BL - .03), (a, BL - .03), (a, 2.05), (a, 1.0))]
    rim('bdr', lp(-BW + .05, BW - .05, -.008), lp(-BW + .05, BW - .05), G)
    K.tag = '4'
    for y in (.45, .95, 1.45, 1.95, 2.45): bm(f'cl{y}', (-BW + .25, y, .015), (BW - .25, y, .015), .06, .045, 'dark', G, uvkey='cl', nseg=2, lods=(0, 1), dens=.5)
    for sx in (1, -1):
        pl(f'kb{sx}', (sx * (BW - .04), .05, .23), (sx * (BW - .04), BL - .05, .23), .07, bone=G, lods=(0, 1, 2))
        for y in (.2, 1.0, 1.8, 2.7): pl(f'kp{sx}{y}', (sx * (BW - .04), y, -.05), (sx * (BW - .04), y, .42), .045, bone=G, kind='rung', pn=2, n=6, nseg=2, lods=(0, 1)); lk(f'kl{sx}{y}', (sx * (BW - .04), y, .23), (0, 1, 0), .07, G, t=3)
    ys = np.linspace(.04, BL - .05, 9); xs = np.linspace(BW - .05, -BW + .05, 9); P = np.array([[(x, y, under(y) - .018 - (.055 if y < 1.1 else .0) - .010 * np.sin(x * 7 + y * 3)) for x in xs] for y in ys]); K.sheet('bh', P, 'hide', G, th=-.02 if 0 else .02, cols=(None, 4, 2, 2), rows=(None, 5, 4, 3), dens=.7)
    ys = np.linspace(.30, 2.62, 9); xs = np.linspace(1.28, -1.28, 11); P = np.array([[(x, y, under(y) - .050 - (.055 if y < 1.1 else .02) - .012 * np.sin(x * 9 + y * 2)) for x in xs] for y in ys[::1]]); K.sheet('bt', P, 'team', G, th=.010, marks=[(.5, .5, .74)], cols=(None, 6, 3, 2), rows=(None, 5, 4, 3), dens=.95, dirt=.35)
    for i, x in enumerate((-1.45, -.72, .72, 1.45)): K.rope(f'bro{i}', [(x, y, under(y) - .078 - (.055 if y < 1.1 else .03)) for y in (.05, .6, 1.2, 1.8, 2.4, 2.9)], .017, G, n=5, lods=(0, 1), rows=(None, 4, 2, 2), uvkey='bro', dens=.7)
    bm('tip', (-BW + .05, BL - .03, -.075), (BW - .05, BL - .03, -.075), .07, .15, 'iron', G, capmat='iron', lods=(0, 1, 2, 3), rough=.3)
    for x in (-1.3, -.65, 0., .65, 1.3): K.pole(f'cw{x}', (x, BL - .02, -.09), (x, BL + .07, -.19), .045, .010, 'iron', G, n=6, nseg=2, uvkey='cw', lods=(0, 1), capmat='iron', rough=.2)
    K.pole('hin', (-BW, 0, 0), (BW, 0, 0), .085, mat='dark', bone=G, n=9, lods=(0, 1, 2), dens=.6)
    for x in (-1.2, 0., 1.2): bm(f'hs{x}', (x, -.10, .005), (x, .30, .005), .18, .035, 'iron', G, capmat='iron', uvkey='hs', lods=(0, 1), rough=.3)
    for s, sx in (('L', 1), ('R', -1)):
        R2 = np.diag([-1., 1, -1]); t2 = V3(2 * sx * BW, 0, .10); K.xf = (BR @ R2, BR @ t2 + HINGE); W = f'Wing.{s}'
        for xc in (.30, .95, 1.5): bearer(f'wb{s}{xc}', sx * (BW + xc), .14, W, (0, 1))
        for i in range(12): w = (BL - .06) / 12; a, c = sorted((sx * (BW + .03), sx * (BW + WW - .03))); bm(f'wd{s}{i}', (a, .03 + w * (i + .5), -.05), (c, .03 + w * (i + .5), -.05), w - .014, .085, 'plank', W, uvkey=f'wd{i % 4}', lods=(0, 1), nseg=2)
        a, c = sorted((sx * (BW + .03), sx * (BW + WW - .03))); P = np.array([[(x, y, -.008) for x in (a, c)] for y in (.03, BL - .03)]); K.grid(f'wk{s}', P, [0, 1], [0, 1], 'plank', W, two, two, lods=(2, 3), dens=.35, occ=False, paint=rowpaint(12), uvkey='wk')
        Q = np.array([[(x, y, under(y) - .0) for x in (c, a)] for y in (.03, 2.05, BL - .03)]); K.grid(f'wu{s}', Q, [0, 1], [0, .69, 1], 'dark', W, two, [np.arange(3)] * 4, lods=(2, 3), dens=.25, occ=False, uvkey='wu')
        rim(f'wr{s}', lp(a, c, -.008), lp(a, c), W)
        pl(f'wkb{s}', (sx * (BW + WW - .04), .05, .07), (sx * (BW + WW - .04), BL - .05, .07), .055, bone=W, lods=(0, 1, 2)); bm(f'wt{s}', (a, BL - .03, -.075), (c, BL - .03, -.075), .07, .13, 'iron', W, capmat='iron', lods=(0, 1), rough=.3, uvkey='wt')
        for y in (.25, 1.5, 2.7): bm(f'wh{s}{y}', (sx * (BW + .02) - .11, y, .01), (sx * (BW + .02) + .11, y, .01), .18, .05, 'iron', W, capmat='iron', uvkey='hs', lods=(0, 1), rough=.3)
    K.xf = None; K.tag = '4'
    for s, sx in (('L', 1), ('R', -1)): p, q = V3(sx * (MX - .01), -HY - .12, MT - .16) + [0, -.13, 0], bw((sx * (BW - .04), BL - .12, .1)); K.rope(f'rope{s}', [p, p * .5 + q * .5, q], .028, f'Rope.{s}', n=6, uvkey='hoist', rows=(None, 2, 2, 2), lods=(0, 1, 2, 3)); lk(f'rk{s}', q, (0, 0, 1), .035, f'Rope.{s}', t=5, rr=.015)

def site(K):
    """building-site clutter for the assembly looks"""
    occ = len(K.occ); n0 = [0]; b = 'Body'
    def nm(p): n0[0] += 1; return f'{p}{n0[0]}'
    def pl(p, q, r, kind='log', pn=5, **kw): K.pole(nm('s'), p, q, r, r * .9, 'pole', b, uvkey=f'{kind}_{n0[0] % pn}', **{'n': 7, 'nseg': 3, 'secs': (None, 5, 4, 3), **kw})
    def scaf(sy, top, lv, tag):
        """one row of standing poles; the cross pieces rest on the tower's own rails, so the site stays inside its 3 x 3 tiles"""
        K.tag = tag; y0, y1 = sy * 1.86, sy * 2.40
        for x in (-2.05, 0, 2.05): pl((x, y1, 0), (x, y1, top + .65), .055)
        for k in range(1, lv + 1):
            z = top * k / lv; pl((-2.40, y1, z), (2.40, y1, z), .045)
            for x in (-2.05, -1.0, .95, 2.05): pl((x, y0, z + .04), (x, y1 + sy * .06, z + .04), .04, 'diag', 4, lods=(0, 1))
            for x in (-2.05, 0, 2.05): K.lash(nm('sk'), (x, y1, z), (0, 0, 1), .06, 4, .014, b, n=6, k=3, uvkey=f'lk_{n0[0] % 6}', lods=(0,))
            for i in range(2): K.beam(nm('sw'), (-2.35, sy * (2.04 + .22 * i), z + .11), (2.35, sy * (2.04 + .22 * i), z + .11), .20, .05, 'plank', b, uvkey=f'dk{n0[0] % 6}', nseg=2, lods=(0, 1, 2))
        for s in (-1, 1): pl((s * 2.05, y1 + sy * .02, .2), (0, y1 + sy * .02, top * .6), .04, 'diag', 4, lods=(0, 1, 2))
    for sy in (-1, 1): scaf(sy, 2.7, 2, '2'); scaf(sy, 4.55, 3, '3')
    for sx, top, tag in ((1, 2.9, '2'), (-1, 4.9, '3')):
        K.tag = tag; x0, x1 = sx * 2.42, sx * 1.98
        for s in (-.25, .25): pl((x0, s, 0), (x1, s, top), .038, 'diag', 4, lods=(0, 1, 2))
        for i in range(int(top / .32)): t = (i + .7) / (top / .32); pl((x0 + (x1 - x0) * t, -.30, top * t), (x0 + (x1 - x0) * t, .30, top * t), .022, 'rung', 2, nseg=2, lods=(0, 1))
    K.tag = '1'
    for y in (-1.2, 1.2): K.beam(nm('sl'), (-1.35, y, 1.20), (1.35, y, 1.20), .12, .12, 'dark', b, uvkey='axb')
    for dx, dz in ((-1.05, 0), (-.75, 0), (-.45, 0), (-.15, 0), (-.9, .23), (-.6, .23), (-.3, .23), (-.75, .46)): j = wm.rngof(str(dx) + str(dz)); pl((dx + j.normal(0, .01), -1.75 + j.normal(0, .1), 1.40 + dz), (dx + j.normal(0, .01), 1.75 + j.normal(0, .1), 1.40 + dz), .115, 'post', 6)
    for i in range(12): j = wm.rngof(f'pp{i}'); x = .32 + .29 * (i % 3) + j.normal(0, .015); z = 1.29 + .055 * (i // 3); K.beam(nm('pk'), (x, -1.6 + j.normal(0, .06), z), (x, 1.6 + j.normal(0, .06), z), .27, .05, 'plank', b, uvkey=f'dk{i % 6}', nseg=2, lods=(0, 1, 2) if i > 8 else (0, 1))
    K.tag = '12'
    for i in range(8): j = wm.rngof(f'pq{i}'); x = 2.10 + .24 * (i % 2) + j.normal(0, .01); z = .04 + .055 * (i // 2); y = -1.55 if 0 else 0; K.beam(nm('pk'), (-x, -1.3 + j.normal(0, .05), z), (-x, 1.3 + j.normal(0, .05), z), .23, .05, 'plank', b, uvkey=f'dk{i % 6}', nseg=2, lods=(0, 1, 2) if i > 5 else (0, 1))
    g = wm.rngof('chips')
    for i in range(16): a = g.random() * 6.3; p = V3(np.clip(-2.05 + g.normal(0, .15), -2.35, -1.8), g.uniform(-1.8, 1.8), .012); K.beam(nm('ch'), p, p + V3(np.cos(a), np.sin(a), .1) * .1, .05, .012, 'splinter', b, uvkey=f'chip{i % 3}', nseg=2, caps=(0, 0), lods=(0,), dens=1.0)
    K.tag = '123'
    for x, y in ((2.20, -1.0), (2.20, 1.05)): th = np.linspace(0, 8 * np.pi, 41); K.rope(nm('co'), np.stack([x + .20 * np.cos(th), y + .20 * np.sin(th), .03 + .21 * th / th[-1]], 1), .030, b, n=5, rows=(None, 21, 11, 6), uvkey='coil', dens=.5)
    K.tag = '3'; K.xf = (BR, HINGE); Q = np.array([[(x, y, under(y)) for x in (BW - .05, -BW + .05)] for y in (.03, 2.05, BL - .03)]); K.grid('bun', Q, [0, 1], [0, .69, 1], 'dark', 'Bridge', [np.arange(2)] * 4, [np.arange(3)] * 4, lods=(2, 3), dens=.25, occ=False, uvkey='wu'); K.xf = None
    del K.occ[occ:]

def damage(K):
    """battered look: burnt and torn hides, snapped poles with raw ends, missing curtains, arrows in the woodwork"""
    occ = len(K.occ); K.tag = 'D'
    for (n, p, q, r, bone) in (('a', (1.70, -1.80, 1.36), (1.70, -.85, 1.85), .05, 'Body'), ('b', (1.70, 0., 1.9), (1.70, -.35, 1.70), .05, 'Body'), ('c', (-1.42, -1.92, 2.77), (-.35, -1.92, 3.12), .05, 'Body'), ('d', (1.55, 1.95, PT), (.6, 1.80, PT - .35), .06, 'Top')):
        p, q = V3(*p), V3(*q); K.pole('D' + n, p, q, r, r, 'pole', bone, n=7, nseg=3, uvkey='diag_1', caps=(1, 0), secs=(None, 5, 4, 3)); d = nz(q - p)
        for i in range(5): a = i * 1.257; o = rotm(d, a * 57.3) @ nz(np.cross(d, (0, .3, 1.))) * r * .62; K.beam(f'Ds{n}{i}', q - d * .03 + o, q + d * (.10 + .08 * (i % 3)) + o * 1.3, r * .8, r * .5, 'splinter', bone, taper=.15, nseg=2, caps=(0, 0), uvkey=f'chip{i % 3}', lods=(0, 1))
    g = wm.rngof('arrows')
    for i in range(26):
        f = i % 3; bone = 'Body'
        if f == 0: p, o = V3(g.uniform(-1.2, 1.2), -2.13, g.uniform(1.4, 3.6)), V3(g.normal(0, .15), -1, g.uniform(.2, .7))
        elif f == 1: s = 1 if g.random() > .5 else -1; p, o = V3(s * 1.81, g.uniform(-1.5, 1.5), g.uniform(1.3, 1.8)), V3(s, g.normal(-.3, .2), g.uniform(.2, .7))
        else: s = 1 if g.random() > .5 else -1; bone = 'Top'; p, o = V3(s * 1.67, g.uniform(-1.5, 1.7), g.uniform(4.6, 5.3)), V3(s, g.normal(-.3, .2), g.uniform(.3, .8))
        o = nz(o); K.pole(f'ar{i}', p - o * .06, p + o * .56, .008, .007, 'bamboo', bone, n=5, nseg=2, uvkey=f'arw{i % 3}', caps=(0, 0), secs=(None, 3, 3, 3), lods=(0, 1), capmat='bamboo')
        for k in range(2): u = nz(np.cross(o, (0, 0, 1.) if k else (1., .2, .3))); a, c = p + o * .42, p + o * .54; K.sheet(f'af{i}{k}', [[c - u * .022, c + u * .022], [a - u * .022, a + u * .022]], 'straw', bone, th=.001, rim=False, lods=(0,), cols=(None, 2, 2, 2), rows=(None, 2, 2, 2), uvkey=f'arf{i % 3}', dens=1.2)
    r0, r1, rx = -.95, HY + .1, HX + .12
    del K.occ[occ:]
LOST = ('rh110', 'rh101', 'mt1', 'mb12', 'mb-10', 'skA10', 'skB-10', 'lan1', 'dyA10', 'dyA11b', 'dxB-1a', 'kb1', 'kp11', 'kp12', 'kl11', 'kl12', 'cw', 'bd9', 'bd4', 'wdL3', 'wdL8', 'rlb0', 'dk7', 'dk8', 'penL', 'bt-1-0', 'gr-1', 'gm-1')

def main(emit, REF, root):
    import counts, looks
    K = wm.Kit('seiro'); build(K); site(K); damage(K); ref = f'{REF}/seiro/seiro.glb'; K.grid('splint', [[(0, 0, 9), (1, 0, 9)], [(0, 0, 8), (1, 0, 8)]], [0, 1], [0, 1], 'splinter', 'Body', [np.arange(2)] * 4, [np.arange(2)] * 4, lods=(), occ=False)
    man = crew.Man('B', 1, drop=('spear', 'banner', 'sword', 'hat', 'legsfar')); man.rects(K, 64, {'hakama': 160, 'tabi': 110, 'blade': 16, 'eye': 16})
    K.tag = '4'
    for n, (cx, cy) in enumerate(CREW):
        g = {'L': (.17, -.30 if n < 2 else -.42, 1.12), 'R': (-.17, -.30 if n < 2 else -.42, 1.12)}; m = crew.worker(man, lean=16 + 3 * n, grips=g, head=-10, zs=(.08, .50, .90)); man.add(K, man.skin(m), crew.feet_map(n, 'Root'), (560, 220, 80, 32), xf=(np.eye(3), V3(cx, cy, 0)))
    looks.emit_all(K, emit, 'seiro', 'Seiro', root + '/seiro', ref, LOST)
