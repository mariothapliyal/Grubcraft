"""Things that stand in and about the Ember town: torii, forge gear, siege gear, kites, stores and stable gear."""
import numpy as np
from ember_parts import *      # noqa: F401,F403
from ember_parts import V3, rotx, roty, rotz
from kit.parts import Z, rng, stone_base, unit


def mon(B, key, c, r):
    """Round gilded clan badge over a door."""
    c = V3(*c)
    if B.lod < 3:
        B.disc(key, c, (0, -1, 0), r, 'bronze', segs=(16, 8, 5, 3), dens=1.6)
    if B.lod < 2:
        B.lathe(key + '/rim', [(r, -.005), (r * 1.1, .012), (r * .92, .03), (r * .86, .008)], c, 'bronze', (16, 8, 4, 3), axis=(0, -1, 0), cap=False)
        for i in range(3):
            a = i * 2.094 + 1.571
            B.lathe(f'{key}/p{i}', [(r * .30, 0), (r * .26, .02), (.004, .03)], c + V3(np.cos(a) * r * .42, -.004, np.sin(a) * r * .42), 'bronze', (8, 5, 3, 3), axis=(0, -1, 0), cap=False)


def torii(B, key, y, w, h, hurt):
    x = w / 2 - .09
    for sx in (-1, 1):
        B.pole(f'{key}/post{sx}', (sx * (x + .05), y, -.08), (sx * x, y, h - .16), .078, .066, 'lacquer', segs=(12, 7, 4, 3), far=1.2, dens=.9)
        if B.lod < 2:
            B.lathe(f'{key}/foot{sx}', [(.15, -.05), (.15, .07), (.12, .11), (.09, .12)], (sx * (x + .05), y, 0), 'stone_block', (10, 7, 3, 3), cap=False)
            B.lathe(f'{key}/shoe{sx}', [(.084, .12), (.084, .22)], (sx * (x + .047), y, 0), 'bronze', (12, 7, 3, 3), cap=False)
    t = np.linspace(-1, 1, 9)
    L = w / 2 + .20
    up = lambda t: .075 * np.abs(t) ** 2.4
    lo = np.stack([t * L * .95, 0 * t + y, h - .10 + up(t)], -1)
    hi = np.stack([t * L, 0 * t + y, h + .02 + up(t)], -1)
    if hurt:
        lo, hi = lo[:7], hi[:6]
    box = lambda a, b: np.array([(-a, -b), (-a, b), (a, b), (a, -b), (-a, -b)])
    B.sweep(key + '/shimaki', lo, box(.075, .055), 'lacquer', (None,) * 4, (8, 5, 3, 1), ends=True)
    B.sweep(key + '/kasagi', hi, np.array([(-.10, -.055), (-.125, .02), (0, .075), (.125, .02), (.10, -.055), (-.10, -.055)]), 'wood', (None,) * 4, (8, 5, 3, 1), ends=True)
    B.beam(key + '/nuki', (-x - .16, y, h - .42), (x + .16, y, h - .42), .06, .10, 'lacquer', caps='01' if B.lod < 2 else '')
    if B.lod > 1:
        return
    B.box(key + '/plaque', (0, y - .02, h - .265), (.17, .07, .22), 'black_lacquer', faces='nsew', dens=1.3)
    # sacred straw rope with folded paper
    n = 9
    s = np.linspace(-1, 1, n)
    pts = np.stack([s * (x - .02), 0 * s + y - .09, h - .52 - .11 * (1 - s * s)], -1)
    a = np.linspace(np.pi, -np.pi, 8)
    if hurt:
        return
    B.sweep(key + '/rope', pts, np.stack([np.cos(a), np.sin(a)], -1) * .034, 'rope', (None, 5, 3, 3), (8, 6, 2, 1), scale=.55 + .6 * (1 - s * s), dens=1.0, ends=True)
    for i in range(4):
        xx = (-.6 + i * .4) * x
        zz = h - .55 - .11 * (1 - (xx / x) ** 2)
        for j in range(3):
            q = V3(xx + (.03 if j % 2 else -.0), y - .10, zz - .085 * j)
            for fl in (False, True):
                B.quad(f'{key}/shide{j}', q - [.03, 0, .09], (1, .15 * (-1) ** j, 0), Z, .065, .09, 'paper_white', flip=fl)


def edict_board(B, x, y, z):
    for sx in (-1, 1):
        B.beam(f'edict/p{sx}', (x + sx * .27, y, z), (x + sx * .27, y, z + .86), .05, .05, 'wood', caps='', far=1.4)
    for i, (n, ex) in enumerate(((V3(0, -.022, 0), (1, 0, 0)), (V3(0, .022, 0), (-1, 0, 0)))):
        B.quad(f'edict/b{i}', V3(x - (.3 if i == 0 else -.3), y, z + .34) + n, ex, Z, .60, .40, 'edict' if i == 0 else 'plank_old', dens=1.5 if i == 0 else .5)
    for sg in (1, -1):
        B.beam(f'edict/roof{sg}', (x - .40, y + sg * .07, z + .87), (x + .40, y + sg * .07, z + .87), .17, .025, 'wood', up=(0, sg * .45, 1), caps='01' if B.lod < 2 else '')


def chimney(B, key, x, y, z0, half, top, batter, lit, cap):
    """Tapering square stack of fitted stone with a glowing throat."""
    H = top - z0
    B.off = V3(x, y, z0)
    old = B.lod
    B.lod = min(3, old + 1) if old else 0
    if old == 1:
        B.lod = 2
    try:
        stone_base(B, key, 2 * half, 2 * half, H, batter, deep=.35)
    finally:
        B.lod = old
    B.off = None
    t = half - batter
    if not cap:
        B.quad(f'{key}/cold', (x - t, y - t, top - .03), (1, 0, 0), (0, 1, 0), 2 * t, 2 * t, 'dark', dens=.2)
        return
    for i, (n, d) in enumerate((((0, -1), 0), ((1, 0), 1), ((0, 1), 0), ((-1, 0), 1))):
        c = V3(x + n[0] * (t - .035), y + n[1] * (t - .035), top + .02)
        B.box(f'{key}/cap{i}', c, (2 * t + .12, .15, .13) if d == 0 else (.15, 2 * t - .19, .13), 'stone_block', faces='nsewtb' if B.lod < 2 else 'nsewt', nudge=.015, dens=.9)
    B.quad(f'{key}/throat', (x - t, y - t, top + .01), (1, 0, 0), (0, 1, 0), 2 * t, 2 * t, 'coals' if lit or key + '/throat' in B.atlas.patches else 'dark', dens=.8) if lit else B.quad(f'{key}/cold', (x - t, y - t, top + .01), (1, 0, 0), (0, 1, 0), 2 * t, 2 * t, 'dark', dens=.2)
    if B.lod < 2:
        for i, (a, b) in enumerate(((1, 1), (-1, 1), (-1, -1), (1, -1))):
            B.box(f'{key}/horn{i}', (x + a * (t - .02), y + b * (t - .02), top + .16), (.09, .09, .17), 'stone_block', nudge=.02)
        B.box(f'{key}/lid', (x, y, top + .27), (2 * t + .16, 2 * t + .16, .06), 'stone_block', faces='nsewtb', nudge=.02, dens=.7)


def anvil(B, x, y, z):
    B.lathe('anvil/stump', [(.19, -.02), (.18, .08), (.165, .36), (.15, .38)], (x, y, z), 'bark', (10, 7, 4, 3), maxlod=2)
    if B.lod > 1:
        return
    B.box('anvil/foot', (x, y, z + .41), (.22, .15, .06), 'iron', nudge=.01)
    B.box('anvil/waist', (x, y, z + .47), (.13, .09, .08), 'iron', faces='nsew')
    B.box('anvil/face', (x, y, z + .55), (.34, .14, .09), 'steel', faces='nsewtb', nudge=.008)
    B.lathe('anvil/horn', [(.05, 0), (.04, .08), (.008, .19)], (x + .17, y, z + .56), 'iron', (8, 5, 3, 3), axis=(1, 0, 0), cap=False)
    B.beam('anvil/hammer', (x - .02, y - .12, z + .615), (x + .10, y + .16, z + .625), .022, .022, 'raw_wood', caps='01')
    B.box('anvil/head', (x - .02, y - .12, z + .635), (.12, .055, .055), 'iron', rot=.4)


def hearth(B, x, y, z, cold=False):
    for i, (c, sz) in enumerate((((0, -.29, .28), (.86, .14, .56)), ((0, .29, .28), (.86, .14, .56)), ((-.36, 0, .28), (.14, .44, .56)), ((.36, 0, .28), (.14, .44, .56)))):
        B.box(f'hearth/{i}', V3(x, y, z) + c, sz, 'stone_wall', faces='nsewt', nudge=.02, sx=.22, sy=.14)
    B.quad('hearth/coals', (x - .30, y - .23, z + .49), (1, 0, 0), (0, 1, 0), .60, .46, 'coals', dens=1.5)
    if B.lod < 2:         # iron hood and tongs
        W, S = .80, .52
        for i in range(4):
            R = rotz(i * np.pi / 2)
            f = lambda u, v, R=R: V3(x, y, z + 1.02) + np.stack([(u - W / 2) * (1 - .62 * v / S), 0 * u - .36 + .24 * v / S, .46 * v / S], -1) @ R.T
            p = B.patch(f'hearth/hood{i}', W, S, f, 'iron', .6)
            for fl in (False, True):
                B.sheet(p, [0, W], [0, S], flip=fl)
        for sx in (-1, 1):
            B.beam(f'hearth/hang{sx}', (x + sx * .36, y + .33, z + .5), (x + sx * .36, y + .33, z + 1.05), .04, .04, 'iron', caps='')
        B.beam('hearth/tongs', (x + .1, y - .1, z + .55), (x + .52, y - .42, z + .62), .02, .02, 'iron')


def trough(B, key, c, L, W, H):
    x, y, z = c
    for i, (dx, dy, a, b) in enumerate(((0, -W / 2, L, .045), (0, W / 2, L, .045), (-L / 2, 0, .045, W), (L / 2, 0, .045, W))):
        B.box(f'{key}/{i}', (x + dx, y + dy, z + H / 2 + .02), (a, b, H - .02), 'plank_old', faces='nsewt', w=.12)
    B.quad(key + '/water', (x - L / 2, y - W / 2, z + H * .78), (1, 0, 0), (0, 1, 0), L, W, 'water', dens=.3)


def barrel(B, key, c, k=1.0, lid=True):
    B.lathe(key, np.array([(.155, 0), (.185, .10), (.195, .23), (.185, .37), (.155, .47)]) * k, c, 'staves', (14, 8, 5, 4), keep=(0, 2, 4), cap=False)
    x, y, z = c
    B.disc(key + '/lid', (x, y, z + .45 * k), (0, 0, 1), .16 * k, 'raw_wood', segs=(14, 8, 5, 4), dens=.8)


def armour_stand(B, x, y, z):
    B.beam('arm/post', (x, y, z), (x, y, z + 1.02), .05, .05, 'wood', far=1.4)
    if B.lod > 1:
        return
    B.box('arm/foot', (x, y, z + .03), (.32, .24, .06), 'wood')
    B.lathe('arm/cuirass', [(.17, .36), (.165, .42), (.15, .60), (.175, .78), (.10, .88)], (x, y, z), 'black_lacquer', (12, 7, 3, 3), squash=.72, cap='both', dens=1.2)
    for i in range(5):
        a = -.9 + i * .45
        B.quad(f'arm/tasset{i}', V3(x, y, z + .20) + V3(np.sin(a) * .20 - np.cos(a) * .06, -np.cos(a) * .16 - np.sin(a) * .06, 0), (np.cos(a), np.sin(a), 0), Z, .12, .20, 'cloth', dens=1.0)
    for sx in (-1, 1):
        B.box(f'arm/sode{sx}', (x + sx * .235, y, z + .66), (.05, .22, .26), 'black_lacquer', tilt=roty(-sx * .18))
    B.lathe('arm/helm', [(.17, .93), (.13, .97), (.105, 1.03), (.08, 1.10), (.01, 1.14)], (x, y, z), 'iron', (12, 7, 3, 3), cap=False)
    for sx in (-1, 1):
        B.beam(f'arm/horn{sx}', (x + sx * .03, y - .11, z + 1.03), (x + sx * .13, y - .13, z + 1.22), .012, .045, 'bronze', up=(1, 0, 0))


def stone_pile_dark(B, x, y):
    q = rng('coal')
    for i in range(12):
        a, r = i * 2.399, .055 * np.sqrt(i) * 1.1
        s = .10 + .06 * q.rand(3)
        B.box(f'coal/{i % 5}', (x + np.cos(a) * r, y + np.sin(a) * r, .04 + .10 * max(0, 1 - i / 7)), s, 'charred', rot=q.rand() * 3, tilt=rotx(q.rand() - .5), nudge=.03, maxlod=1)
    B.lathe('coal/heap', [(.24, -.02), (.16, .08), (.02, .15)], (x, y, 0), 'charred', (8, 6, 5, 4), cap=False)


def ram(B, x, y):
    """Covered battering ram on four wheels, its iron head to the left."""
    P = lambda a, b, c: V3(x + a, y + b, c)
    for sy in (-1, 1):
        B.beam(f'ram/base{sy}', P(-.66, sy * .24, .30), P(.66, sy * .24, .30), .08, .09, 'wood', caps='01' if B.lod < 2 else '')
        for sx in (-1, 1):
            B.beam(f'ram/post{sx}{sy}', P(sx * .50, sy * .24, .30), P(sx * .50, sy * .20, 1.04), .06, .06, 'wood', caps='')
            c = P(sx * .44, sy * .345, .19)
            B.lathe(f'ram/w{sx}{sy}', [(.05, -.05), (.19, -.03), (.19, .03), (.05, .055)], c, 'plank_old', (14, 8, 5, 4), axis=(0, sy, 0), cap='both', w=.09)
            if B.lod < 2:
                B.lathe(f'ram/hub{sx}{sy}', [(.05, .02), (.045, .085), (.012, .095)], c, 'iron', (8, 5, 3, 3), axis=(0, sy, 0), cap=False)
        W, S = 1.46, .50
        f = lambda u, v, sy=sy: P(0, 0, 0) + np.stack([(u - W / 2) * (1 if sy < 0 else -1), sy * .42 * (1 - v / S), .98 + .30 * v / S + .015 * np.sin(u * 9)], -1)
        p = B.patch(f'ram/hide{sy}', W, S, f, 'burlap', .9)
        g = (np.linspace(0, W, (9, 4, 1, 1)[B.lod] + 1), np.linspace(0, S, (4, 2, 1, 1)[B.lod] + 1))
        B.sheet(p, *g)
        if B.lod < 2:
            B.sheet(p, *g, flip=True)
    B.beam('ram/ridge', P(-.76, 0, 1.28), P(.76, 0, 1.28), .06, .06, 'raw_wood', caps='01')
    B.pole('ram/log', P(-.62, 0, .66), P(.62, 0, .66), .105, .115, 'bark', segs=(10, 6, 4, 3), far=1.0, cap='both')
    B.lathe('ram/head', [(.13, 0), (.14, .06), (.125, .16), (.05, .27), (.004, .29)], P(-.58, 0, .66), 'iron', (10, 6, 4, 3), axis=(-1, 0, 0), cap=False)
    if B.lod < 2:
        for sx in (-1, 1):
            B.pole(f'ram/rope{sx}', P(sx * .34, 0, .70), P(sx * .34, 0, 1.26), .014, mat='rope', segs=(5, 3, 3, 3))
            B.pole(f'ram/axle{sx}', P(sx * .44, -.34, .19), P(sx * .44, .34, .19), .03, mat='wood', segs=(6, 4, 3, 3))
        B.lathe('ram/band', [(.125, -.03), (.125, .03)], P(.30, 0, .66), 'iron', (10, 6, 3, 3), axis=(1, 0, 0), cap=False)
    B.pole('ram/pole', P(.70, 0, 1.2), P(.70, 0, 1.72), .014, .010, 'wood')
    B.cloth('ram/flag', .34, .17, lambda u, v: P(.70, 0, 1.52) + np.stack([u, .03 * np.sin(u * 16) * u / .3, v * (1 - u / .5)], -1), (5, 3, 1, 1), (2, 1, 1, 1), dens=1.2)


def rockets(B, x, y):
    for sx in (-1, 1):
        B.beam(f'rk/p{sx}', (x + sx * .38, y, 0), (x + sx * .38, y, .86), .055, .055, 'raw_wood', caps='1', far=1.3)
    for z in (.28, .72):
        B.beam(f'rk/r{z}', (x - .42, y + .045, z), (x + .42, y + .045, z), .045, .05, 'raw_wood', caps='01' if B.lod < 2 else '')
    for i in range(5):
        a = x - .28 + i * .14
        h = .92 + .07 * (i % 2)
        B.pole(f'rk/t{i}', (a, y - .03, .08), (a, y - .01, h), .05, .05, 'lacquer', segs=(9, 6, 4, 3), far=1.1)
        B.lathe(f'rk/c{i}', [(.054, 0), (.056, .03), (.035, .11), (.004, .17)], (a, y - .01, h), 'steel', (9, 6, 4, 3), cap=False)
        if B.lod < 2:
            B.lathe(f'rk/b{i}', [(.054, 0), (.054, .05)], (a, y - .022, .34), 'rope', (9, 6, 3, 3), cap=False)


def kite(B, key, c, w, h, tail=True, lean=0.0):
    """War kite: team cloth on bamboo spars, crest, long tail."""
    x, y, z = c

    def f(u, v):
        X, V = u - w / 2, v
        lim = np.where(V < .6 * h, V / (.6 * h), (h - V) / (.4 * h)) * w / 2
        k = X / (w / 2)
        return np.stack([x + k * np.maximum(lim, .012), y - lean * (h / 2 - V) + .06 * k * k * np.maximum(lim, 0) / (w / 2) + .0 * u, z - h / 2 + V], -1)
    p = B.patch(key, w, h, f, 'cloth', 1.3, crests=[(w / 2, h * .58, w * .30)])
    us, vs = np.linspace(0, w, (6, 4, 2, 2)[B.lod] + 1), np.r_[np.linspace(0, .6 * h, (5, 3, 1, 1)[B.lod] + 1), np.linspace(.6 * h, h, (4, 2, 1, 1)[B.lod] + 1)[1:]]
    for fl in (False, True):
        B.sheet(p, us, vs, flip=fl)
    if B.lod < 2:
        B.pole(key + '/s0', (x, y + .012 - lean * h / 2, z - h / 2 - .02), (x, y + .012 + lean * h / 2, z + h / 2 + .03), .011, mat='bark', segs=(5, 3, 3, 3))
        B.pole(key + '/s1', (x - w / 2 - .01, y + .07, z + h * .1), (x + w / 2 + .01, y + .07, z + h * .1), .010, mat='bark', segs=(5, 3, 3, 3))
    if tail and B.lod < 3:
        L = .95
        B.cloth(key + '/tail', .10, L, lambda u, v: np.stack([x + (u - .05) * (.4 + .6 * v / L) + .07 * np.sin((L - v) * 7) * (L - v) / L, y + .05 * np.sin((L - v) * 5), z - h / 2 - L + v], -1), (1, 1, 1, 1), (9, 5, 2, 1), dens=.8)


def kite_rack(B, x, y):
    for sx in (-1, 1):
        for sy in (-1, 1):
            B.beam(f'krack/{sx}{sy}', (x + sx * .34, y + sy * .20, 0), (x + sx * .24, y, 1.22), .045, .045, 'raw_wood', caps='', far=1.4)
    B.beam('krack/top', (x - .32, y, 1.22), (x + .32, y, 1.22), .05, .05, 'raw_wood', caps='01')
    B.beam('krack/low', (x - .38, y - .17, .36), (x + .38, y - .17, .36), .045, .045, 'raw_wood', caps='01')


def winch(B, x, y):
    for sy in (-1, 1):
        for sx in (-1, 1):
            B.beam(f'winch/{sx}{sy}', (x + sx * .20, y + sy * .20, 0), (x, y + sy * .20, .50), .05, .05, 'raw_wood', caps='', maxlod=2, far=1.2)
    B.lathe('winch/drum', [(.19, -.17), (.19, -.14), (.12, -.13), (.14, 0), (.12, .13), (.19, .14), (.19, .17)], (x, y, .50), 'rope', (12, 7, 4, 3), axis=(0, 1, 0), cap='both', keep=(0, 3, 6))
    if B.lod < 2:
        B.pole('winch/axle', (x, y - .30, .50), (x, y + .27, .50), .022, mat='wood', segs=(6, 4, 3, 3))
        B.beam('winch/crank', (x, y - .29, .50), (x + .16, y - .29, .64), .03, .03, 'wood')
        B.pole('winch/grip', (x + .16, y - .29, .64), (x + .16, y - .39, .64), .015, mat='raw_wood', segs=(5, 3, 3, 3))


def bale_stack(B, key, c, n, rot):
    c = V3(*c)
    d = rotz(rot) @ V3(0, 1, 0)
    k = 0
    for row in range(2):
        for i in range(n - row):
            bale(B, f'{key}/{k % 3}', c + d * ((i - (n - row - 1) / 2) * .265) + Z * (row * .225), rot + .03 * (k % 3 - 1), L=.40)
            k += 1


def sack(B, key, c, k=1.0):
    B.lathe(key, np.array([(.13, 0), (.18, .06), (.185, .16), (.14, .27), (.055, .33), (.05, .35), (.085, .40)]) * k, c, 'burlap', (11, 7, 4, 3), keep=(0, 2, 3, 6), cap=True)
    if B.lod == 0:
        B.lathe(key + '/tie', np.array([(.062, .325), (.066, .34), (.062, .355)]) * k, c, 'rope', (8, 5, 3, 3), cap=False)


def drying_rack(B, x, y):
    for sy in (-1, 1):
        B.beam(f'dry/p{sy}', (x, y + sy * .62, 0), (x, y + sy * .62, 1.20), .05, .05, 'raw_wood', caps='1', far=1.4)
    for j, z in enumerate((.62, 1.10)):
        B.pole(f'dry/r{j}', (x, y - .72, z), (x, y + .72, z), .02, mat='bark', far=1.4, cap='both')
        if B.lod < 2:
            for i in range(6):
                B.lathe(f'dry/s{(i + j) % 4}', [(.095, -.36), (.075, -.18), (.035, -.02), (.05, .05), (.015, .07)], (x, y - .50 + i * .2, z), 'straw', (8, 5, 3, 3), cap='both')
        else:
            B.box(f'dry/far{j}', (x, y, z - .16), (.12, 1.15, .36), 'straw', faces='nsew', dens=.4)
    if B.lod == 0:       # the far blocks keep their place in the atlas
        for j, z in enumerate((.62, 1.10)):
            B.lod = 2; B.lod = 0


def veranda(B, w, y, d, z):
    B.box('ver/deck', (0, y - d / 2 - .02, z + .10), (w, d, .06), 'plank_old', faces='nsewt', w=.10)
    for i, x in enumerate(np.linspace(-w / 2 + .06, w / 2 - .06, 4)):
        if B.lod < 3:
            B.beam(f'ver/p{i}', (x, y - d + .03, -.02), (x, y - d + .03, z + .08), .07, .07, 'wood', caps='')
    B.box('ver/step', (0, y - d - .14, .07), (.8, .24, .18), 'stone_block', nudge=.015, tread=True)
    if B.lod < 2:
        for sx in (-1, 1):
            a, b = sx * .52, sx * (w / 2 - .03)
            for j, x in enumerate((a, b)):
                B.beam(f'ver/r{sx}{j}', (x, y - d + .02, z + .13), (x, y - d + .02, z + .52), .045, .045, 'wood', caps='1')
            B.beam(f'ver/t{sx}', (a, y - d + .02, z + .46), (b, y - d + .02, z + .46), .035, .035, 'wood')


def hitch(B, y, xs, hurt):
    for i, x in enumerate(xs):
        B.beam(f'hitch/p{i}', (x, y, -.08), (x, y, .94), .08, .08, 'raw_wood', caps='1', far=1.2)
    for j, z in enumerate((.50, .84)):
        for i in range(len(xs) - 1):
            if hurt and i == 2:
                if j:
                    B.beam(f'hitch/r{j}{i}', (xs[2], y, z), (xs[2] + .75, y - .12, .05), .06, .06, 'raw_wood', jag='1')
                continue
            B.beam(f'hitch/r{j}{i}', (xs[i] - .06, y, z), (xs[i + 1] + .06, y, z + .01 * (i % 2)), .055, .055, 'raw_wood', caps='01' if B.lod < 2 else '', far=1.2)


def hay(B, c):
    c = V3(*c)
    for i, (x, y, z, r) in enumerate(((-.27, 0, 0, .06), (.27, .02, 0, -.05), (0, 0, .27, .02), (.02, .33, 0, .1))):
        B.box(f'hay/{i}', c + V3(x, y, z + .135), (.50, .32, .27), 'straw', rot=r, nudge=.03)
        if B.lod < 2:
            for k in (-1, 1):
                B.box(f'hay/b{k}', c + V3(x + k * .13, y, z + .135), (.03, .33, .28), 'rope', rot=r, faces='snt')
