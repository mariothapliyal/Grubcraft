"""Ember Clans walls: palisade, stone wall, castle wall. Each function returns a list of Pieces for one atlas."""
import math
from functools import partial
import random
import numpy as np
from geom import Piece, INF, n1, fbm
from parts import (FOOT, face_x, core, pier, paving, coping, hip_roof, nobori, lantern, studs, crack_line, spill)

Piece = partial(Piece, fp=(0.66, 0.5))        # wreckage stays inside the footprint

CRACK = crack_line([(-0.10, 2.6), (0.02, 2.0), (-0.12, 1.55), (0.05, 1.15), (-0.08, 0.8), (0.12, 0.4), (0.0, -0.3)])


# ---------------------------------------------------------------- damage lines along a tile (y -0.5..0.5)
def lost_top(deck, seed, lift=0.10, rag=0.30):
    """Battlements gone: the wall stands to its deck, with stumps of the parapet."""
    return lambda x, y: deck + (lift + rag * max(0.0, n1(y * 6.0 + seed, seed)) if x > -0.05 else 0.02)


def gap_top(full, low, seed, half=0.16, e=1.0):
    """Partly through: a notch down to `low`, whole again at the tile's ends."""
    def f(x, y):
        t = min(1.0, max(0.0, (abs(y + 0.03) - half) / (0.46 - half)))
        return low + (full + 0.35 - low) * t ** e + 0.13 * n1(y * 11 + x * 2, seed) * (1 if t < 0.97 else 0)
    return f


def breach_top(side, seed, low=0.05):
    """Right through: only ragged stubs at the tile's two ends."""
    def f(x, y):
        t = min(1.0, max(0.0, (abs(y) - 0.34) / 0.14))
        return low + (side - low) * t + 0.10 * n1(y * 13 + x * 3, seed) * t - 0.03
    return f


def slab(y0, y1, h, n=1):
    """The palisade's back row from far off: a board closed on every side."""
    ys = np.linspace(y0, y1, n + 1)
    V = np.array([[(-0.07, y, -0.3), (-0.07, y, h(y)), (-0.12, y, h(y)), (-0.12, y, -0.3)] for y in ys]).reshape(-1, 3)
    F = [(4 * i + j, 4 * i + 4 + j, 4 * i + 5 + j, 4 * i + 1 + j) for i in range(n) for j in range(3)]
    return V, F + [(0, 1, 2, 3), (4 * n + 3, 4 * n + 2, 4 * n + 1, 4 * n)]


# ---------------------------------------------------------------- palisade
def pal_run(name, seed, top=None, crack=False, length=1.0, char=0.0, team=False, front=True):
    p = Piece(name, seed, top=top, crack=CRACK if crack else None, char=char)
    r = p.rng
    y0, y1 = -length / 2, length / 2
    n = max(4, round(8 * length))
    w = length / n
    for i in range(n):
        p.tag = 'first' if i % 3 == 0 else 'logs'       # building stages are shares of the run: see palisade()
        y = y0 + (i + 0.5) * w
        h = 1.50 + r.uniform(-0.09, 0.10)
        rad = w * 0.5 * r.uniform(0.93, 1.02)
        lean = r.uniform(-0.012, 0.012)
        lx = 0.0
        if crack and i in (3, 4):
            lx, lean = r.uniform(-0.16, -0.08), r.uniform(-0.07, 0.07)
            h -= r.uniform(0.1, 0.5) if i == 3 else 0
        kw = dict(wob=0.13)
        a, b = (0.075, y, -0.40), (0.075 + lx, y + lean, h)
        tip = 0.20 if not (crack and i == 3) else 0.05
        p.log('log', a, b, rad, rad * 0.9, tip, sides=15, rows=5, lods=(0, 2), low=5, **kw)
        p.log('log', a, b, rad * 1.25, rad * 1.15, tip, sides=10, lods=(3,), low=3, **kw)
        p.hi.pop()
    m = n - 1
    p.tag = 'back'
    for i in range(m):          # a second, shorter row behind the gaps
        y = y0 + (i + 1) * w + r.uniform(-0.01, 0.01)
        h = 1.26 + r.uniform(-0.10, 0.08)
        rad = w * 0.44 * r.uniform(0.9, 1.05)
        p.log('log', (-0.05, y, -0.30), (-0.05, y, h), rad, rad * 0.9, 0.15, sides=9, rows=2, lods=(0,))
    # far: one slab stands for the back row
    far = 1.24
    if top is None:
        p.add_lo(*slab(y0, y1, lambda y: far), (2, 3))
    # split rails lashed across the back, a lacquered rail on the front
    p.tag = 'rails'
    ends = [(-0.135, 0.42), (-0.135, 1.02)]
    for x, z in ends:
        p.beam('raw', (x, y0, z), (x, y1, z), 0.055, 0.075, lods=(0, 2))
    p.tag = 'front'
    zf = 1.08
    if front:
        p.beam('lacquer', (0.155, y0, zf), (0.155, y1, zf), 0.045, 0.085, lods=(0, 2), up=(0, 0, 1))
    k = [-0.375, -0.125, 0.125, 0.375] if length == 1 else [-0.125, 0.125]
    for q, y in enumerate(k):
        if front and (top is None or zf < p.top(0, y)):
            p.box('iron', (0.180, y, zf), (0.014, 0.05, 0.13), lods=(0,), grain=2, recipe='fine')
            studs(p, [(0.186, y, zf - 0.04), (0.186, y, zf + 0.04)], (1, 0, 0), 0.012, 'iron')
        if q % 2 == 0:
            p.tag = 'back'          # the lashings are last, over the back row
            for x, z in ends:
                p.lashing((x + 0.06, y, z), (0, 0, 1), 0.075, 0.07)
            p.tag = 'front'
    if team:
        p.cloth((0.186, y0 + 0.12, zf + 0.0), (0, 1, 0), (0, 0, -1), length - 0.24, 0.42, wave=0.018, lods=(0, 2, 3), nu=6, nv=4, crest=0.26, N=(1, 0, 0))
    # packing stones at the foot
    p.tag = 'first'
    for i in range(int(7 * length)):
        p.rubble([(r.choice([0.17, 0.2, -0.16, -0.19]) + r.uniform(-0.02, 0.03), r.uniform(y0 + 0.07, y1 - 0.07), -0.02)], (0.08, 0.15))
    return p


PAL_STAGES = {1: ('first', 'rails'), 2: ('first', 'rails', 'logs'), 3: ('first', 'rails', 'logs', 'back')}     # some logs and the rails; all in; back row in


def palisade():
    out = [pal_run('Palisade Run A', 1), pal_run('Palisade Run B', 2), pal_run('Palisade Run C', 3, team=True),
           pal_run('Palisade Half Run', 4, length=0.5)]
    # building stages come from runs of their own without the front rail, whose shadow would show on the bare logs
    for nm, length in (('Palisade', 1.0), ('Palisade Half Run', 0.5)):
        p = pal_run(nm + ' Site', 1 if length == 1 else 4, length=length, front=False)
        p.hidden = True
        out.append(p)
        for n, tags in PAL_STAGES.items():
            p.derived[f"{nm} Stage{n}"] = ((lambda q, tags=tags: q['tag'] in tags), None)
    # posts: the plain one on any joint, bend or step; the end post where the wall stops
    p = Piece('Palisade Post', 5)
    p.log('log', (0.0, 0, -0.45), (0.0, 0, 1.76), 0.125, 0.112, 0.24, sides=12, rows=4, lods=(0, 2, 3), low=4, wob=0.12)
    for z in (0.45, 1.05):
        p.lashing((0, 0, z), (0, 0, 1), 0.143, 0.12, turns=5)
    p.log('iron', (0, 0, 1.40), (0, 0, 1.46), 0.128, 0.127, sides=12, lods=(0,), wob=0.02)
    for a in range(6):
        p.rubble([(0.17 * math.cos(a), 0.17 * math.sin(a), -0.01)], (0.10, 0.17))
    out.append(p)
    p = Piece('Palisade End Post', 6)
    p.log('log', (0.0, 0, -0.45), (0.0, 0, 2.02), 0.14, 0.125, 0.0, sides=12, rows=4, lods=(0, 2, 3), low=4)
    p.log('iron', (0, 0, 1.93), (0, 0, 2.04), 0.137, 0.137, sides=12, lods=(0,), wob=0.0)
    p.log('iron', (0, 0, 1.30), (0, 0, 1.36), 0.140, 0.139, sides=12, lods=(0,), wob=0.0)
    for z in (0.5, 0.95):
        p.lashing((0, 0, z), (0, 0, 1), 0.142, 0.14, turns=6)
    nobori(p, 0.0, 0.0, 1.95, 3.05, w=0.32, dirn=(-1, 0, 0), drop=0.95)
    for a in range(8):
        p.rubble([(0.21 * math.cos(a * .8), 0.21 * math.sin(a * .8), 0.0)], (0.13, 0.21))
    out.append(p)
    # a raking brace behind the wall
    p = Piece('Palisade Brace', 7)
    p.log('log', (-0.86, 0, -0.10), (-0.13, 0, 1.06), 0.055, 0.048, sides=8, lods=(0, 2, 3), low=3, fat=1.3)
    p.log('log', (-0.80, 0, -0.35), (-0.80, 0, 0.22), 0.062, 0.058, 0.0, sides=8, lods=(0, 2, 3), low=3, fat=1.2)
    p.log('raw', (-0.55, 0.055, 0.16), (-0.10, 0.055, 0.42), 0.035, sides=6, lods=(0, 2))
    p.lashing((-0.76, 0, 0.08), (0.53, 0, 0.85), 0.075, 0.09)
    p.lashing((-0.16, 0, 1.0), (0.53, 0, 0.85), 0.062, 0.09)
    out.append(p)
    # damage
    out.append(pal_run('Palisade Cracked', 8, crack=True))
    out.append(pal_run('Palisade Tips Lost', 9, top=lambda x, y: 1.02 + 0.24 * n1(y * 7 + 3, 4)))
    q = pal_run('Palisade Partial Gap', 10, top=gap_top(1.45, 0.34, 6, half=0.12, e=0.8))
    r = q.rng
    for i, (y, a) in enumerate(((-0.22, 0.5), (0.1, -0.3))):
        q.log('log', (0.26, y, 0.05), (0.88, y + a, 0.06), 0.058, 0.05, 0.14, sides=8, cut=False, lods=(0, 2), low=3)
    spill(q, 5, (0.2, 0.5), (-0.4, 0.4), (0.06, 0.12), mats=('log', 'stone'))
    out.append(q)
    q = pal_run('Palisade Breach', 11, top=breach_top(0.75, 5, 0.09), char=0.0)
    for y, x, a, dx, z in ((-0.3, 0.30, 0.55, 0.40, 0.05), (0.05, 0.42, 0.32, 0.55, 0.06), (0.36, -0.28, -0.35, -0.62, 0.05), (-0.38, -0.9, 0.15, 0.55, 0.05)):
        q.log('log', (x, y, z), (x + dx, y + a, z + 0.03), 0.058, 0.05, 0.14, sides=8, cut=False, lods=(0, 2, 3), low=3)
    spill(q, 9, (-0.5, 0.6), (-0.45, 0.45), (0.05, 0.10), mats=('log', 'stone'))
    out.append(q)
    q = pal_run('Palisade Burnt', 12, top=lambda x, y: 0.95 + 0.5 * n1(y * 5 + 8, 9), char=lambda z: 1.0 if z > 0.2 else 0.8)
    out.append(q)
    return out


# ---------------------------------------------------------------- stone wall
S_DECK = 0.82
S_F = lambda z: 0.40 - 0.125 * (z / S_DECK) + 0.03 * max(0.0, 1 - max(z, 0) / S_DECK) ** 2
S_B = lambda z: -0.64 + 0.03 * max(z, 0) / S_DECK


def stone_run(name, seed, top=None, crack=False, team=False):
    p = Piece(name, seed, top=top, crack=CRACK if crack else None)
    p.notes = dict(deck_top=S_DECK, deck_x=[-0.66, -0.02])
    for s, prof in ((1, S_F), (-1, S_B)):
        p.masonry('stone', face_x(prof, s), -0.5, 0.5, -0.36, S_DECK - 0.07 if s < 0 else S_DECK - 0.03, cell=(0.30, 0.28), periodic=True, seed=20 + s)
    core(p, 'dstone' if not top else 'spoil', S_F, S_B, FOOT, S_DECK - 0.05, -0.5, 0.5)
    core(p, 'dstone', S_F, S_B, FOOT, S_DECK - 0.02, -0.5, 0.5, inset=-0.014, lods=(2, 3), hi=False, n=None)
    # the ledge in front of the parapet
    paving(p, 'stone', 0.17, 0.285, -0.5, 0.5, S_DECK, cell=(0.31, 0.2), periodic=True, seed=33, far=(), bulge=0.01)
    # fighting step: joists showing at the back, boards along the wall
    for y in (-0.34, 0.0, 0.34):
        p.beam('black', (-0.70, y, S_DECK - 0.075), (0.05, y, S_DECK - 0.075), 0.07, 0.07, lods=(0,))
    xs = np.linspace(-0.68, 0.02, 6)
    for i, (a, b) in enumerate(zip(xs, xs[1:])):
        z = S_DECK - 0.02 + (p.rng.uniform(-0.004, 0.003))
        if top and p.rng.random() < 0.25:
            continue
        m = 6 if top else 1
        for k in range(m):
            p.box('raw', ((a + b) / 2, -0.5 + (k + 0.5) / m, z), (b - a - 0.012, 1.0 / m, 0.04), lods=(0,), grain=1, recipe='plank')
    if not top:
        p.add_lo([(-0.68, -0.5, S_DECK), (0.04, -0.5, S_DECK), (0.04, 0.5, S_DECK), (-0.68, 0.5, S_DECK)], [(0, 1, 2, 3)], (2, 3))
        p.add_lo([(-0.68, -0.5, S_DECK - 0.09), (-0.68, 0.5, S_DECK - 0.09), (-0.68, 0.5, S_DECK), (-0.68, -0.5, S_DECK)], [(0, 3, 2, 1)], (2,))
    # parapet: rammed earth and plaster between the old palisade's pointed logs
    X = 0.10
    p.beam('black', (X, -0.5, S_DECK + 0.045), (X, 0.5, S_DECK + 0.045), 0.17, 0.09, lods=(0, 2))
    p.panel('plaster', (X, -0.5, S_DECK + 0.03), (0, 1, 0), (0, 0, 1), 0.115, 1.0, 0.63, lods=(0, 2, 3), peel=0.42 if not (crack or top) else 0.72)
    r = p.rng
    for y in (-1 / 3, 0.0, 1 / 3):
        h = 1.70 + r.uniform(-0.05, 0.06)
        p.log('log', (X, y, S_DECK - 0.1), (X + (r.uniform(-0.08, -0.03) if crack and y == 0 else 0), y, h), 0.074, 0.066, 0.20, sides=10, rows=2, lods=(0, 2, 3), low=4)
    p.beam('lacquer', (X + 0.085, -0.5, 1.36), (X + 0.085, 0.5, 1.36), 0.05, 0.085, lods=(0, 2))
    p.beam('black', (X - 0.08, -0.5, 1.36), (X - 0.08, 0.5, 1.36), 0.045, 0.07, lods=(0,))
    # plank coping, two boards to a ridge
    for s in (1, -1):
        m = 5 if (top or crack) else 1
        for k in range(m):
            if crack and k == 2:
                continue
            a, b = -0.5 + k / m, -0.5 + (k + 1) / m
            c = np.array([X + s * 0.062, (a + b) / 2, 1.478])
            if c[2] > p.top(c[0], c[1]):
                continue
            p.beam('black', (X + s * 0.066, a, 1.482), (X + s * 0.066, b, 1.482), 0.145, 0.026, lods=(0, 2), up=(s * 0.42, 0, 0.9))
    for y in (-1 / 3, 0.0, 1 / 3):
        if 1.36 < p.top(X, y):
            p.box('iron', (X + 0.112, y, 1.36), (0.014, 0.06, 0.12), lods=(0,), recipe='fine')
            studs(p, [(X + 0.118, y, 1.325), (X + 0.118, y, 1.395)], (1, 0, 0), 0.013, 'iron')
    if team:
        p.cloth((X + 0.118, -0.29, 1.32), (0, 1, 0), (0, 0, -1), 0.58, 0.40, wave=0.015, lods=(0, 2, 3), nu=6, nv=4, crest=0.27, N=(1, 0, 0))
    return p


def stone_post_body(p, half, deck, cell=(0.30, 0.28), jag=0.16, column=True, floor='stone'):
    # set back so that it fills the wedge behind a 45 degree bend, down to the ground
    cx = -0.155
    pier(p, 'stone', half, -0.36, deck - 0.02, cx=cx, cell=cell, jag=jag, seed=50)
    hx, hy = half(deck)
    paving(p, floor, cx - hx + 0.02, cx + hx - 0.02, -hy + 0.02, hy - 0.02, deck + 0.012, far=(), cell=(0.26, 0.26))


S_HALF = lambda z: (0.62 - 0.02 * z / S_DECK, 0.475 - 0.075 * z / S_DECK)


def stone_wall():
    out = [stone_run('Stone Wall Run A', 21), stone_run('Stone Wall Run B', 22), stone_run('Stone Wall Run C', 23, team=True),
           half_run(stone_run('Stone Wall Half Run', 31))]
    p = Piece('Stone Wall Post', 24)
    stone_post_body(p, S_HALF, S_DECK)
    p.log('log', (0.08, 0, S_DECK - 0.1), (0.08, 0, 1.92), 0.125, 0.112, 0.22, sides=12, rows=3, lods=(0, 2, 3), low=4)
    p.log('iron', (0.08, 0, 1.34), (0.08, 0, 1.40), 0.128, 0.127, sides=12, lods=(0,), wob=0.0)
    p.lashing((0.08, 0, 1.08), (0, 0, 1), 0.128, 0.12, turns=5)
    out.append(p)
    p = Piece('Stone Wall End Post', 25)
    stone_post_body(p, S_HALF, S_DECK)
    X = 0.02
    for sx in (-1, 1):
        for sy in (-1, 1):
            p.box('timber', (X + sx * 0.20, sy * 0.20, (S_DECK + 1.72) / 2), (0.10, 0.10, 1.72 - S_DECK), lods=(0, 2, 3), grain=2)
    for k in range(4):
        a = math.pi / 2 * k
        d, s = np.array([math.cos(a), math.sin(a), 0]), np.array([-math.sin(a), math.cos(a), 0])
        o = np.array([X, 0, 0]) + d * 0.20
        p.panel('plaster', o - s * 0.16 + (0, 0, S_DECK + 0.02), s, (0, 0, 1), 0.075, 0.32, 0.60, lods=(0, 2, 3), peel=0.38)
        p.beam('lacquer', o - s * 0.26 + (0, 0, 1.46), o + s * 0.26 + (0, 0, 1.46), 0.085, 0.075, lods=(0, 2))
        p.beam('black', o - s * 0.26 + (0, 0, 1.74), o + s * 0.26 + (0, 0, 1.74), 0.09, 0.085, lods=(0, 2))
    hip_roof(p, X, 0, 0.42, 0.42, 1.78, 0.30, up=0.05, segv=2, pitch=0.105)
    nobori(p, X + 0.485, -0.20, -0.1, 2.75, w=0.30, dirn=(0, 1, 0), drop=1.0)
    p.box('iron', (X + 0.40, -0.20, 0.70), (0.18, 0.06, 0.03), lods=(0,), recipe='fine')
    p.box('iron', (X + 0.35, -0.20, 1.40), (0.26, 0.05, 0.03), lods=(0,), recipe='fine')
    out.append(p)
    dmg = []
    p = stone_run('Stone Wall Cracked', 26, crack=True)
    spill(p, 9, (0.42, 0.62), (-0.35, 0.35), (0.05, 0.14))
    dmg.append(p)
    p = stone_run('Stone Wall Battlements Lost', 27, top=lost_top(S_DECK, 3))
    spill(p, 14, (0.42, 0.8), (-0.45, 0.45), (0.05, 0.13), mats=('stone', 'plaster', 'log'))
    spill(p, 5, (-0.55, 0.0), (-0.45, 0.45), (0.05, 0.10), h=lambda x, y: S_DECK, mats=('plaster', 'stone'))
    p.log('log', (0.50, -0.38, 0.05), (0.78, 0.25, 0.07), 0.07, 0.064, 0.18, cut=False, lods=(0, 2), low=3)
    dmg.append(p)
    p = stone_run('Stone Wall Partial Gap', 28, top=gap_top(1.65, 0.36, 8))
    H = lambda x, y: 0.40 * max(0, 1 - ((x - 0.30) / 0.55) ** 2) * max(0, 1 - (y / 0.52) ** 2) - 0.05
    p.heap('spoil', 0.0, 0.85, -0.5, 0.5, H, lods=(0, 2), nx=6, ny=6)
    spill(p, 24, (0.25, 0.85), (-0.45, 0.45), (0.07, 0.19), h=lambda x, y: max(0, H(x, y)), mats=('stone', 'stone', 'plaster'))
    spill(p, 6, (-0.95, -0.66), (-0.35, 0.35), (0.06, 0.14))
    p.log('log', (0.55, -0.34, 0.30), (0.95, 0.12, 0.05), 0.07, 0.064, 0.18, cut=False, lods=(0, 2), low=3)
    dmg.append(p)
    p = breach(stone_run, 'Stone Wall Breach', 29, 0.80)
    p.log('log', (0.45, -0.40, 0.06), (0.98, -0.05, 0.05), 0.07, 0.064, 0.18, cut=False, lods=(0, 2, 3), low=3)
    p.log('log', (-0.95, 0.05, 0.06), (-0.55, 0.42, 0.05), 0.07, 0.064, 0.0, cut=False, lods=(0, 2), low=3)
    dmg.append(p)
    p = Piece('Stone Wall Post Broken', 30, top=lambda x, y: 0.62 + 0.28 * n1(x * 4 + 3, 5) + 0.22 * n1(y * 5, 8))
    stone_post_body(p, S_HALF, S_DECK)
    p.log('log', (0.08, 0, 0.3), (0.08, 0, 1.92), 0.125, 0.112, 0.22, sides=12, lods=(0,), cut=True)
    spill(p, 14, (-0.75, 0.75), (-0.75, 0.75), (0.07, 0.17), avoid=lambda x, y: abs(x) < 0.5 and abs(y) < 0.5)
    dmg.append(p)
    return out, dmg


def breach(run, name, seed, side):
    """Right through to the ground: stubs at the ends, a low spread of rubble nobody trips over."""
    p = run(name, seed, top=breach_top(side, seed))
    H = lambda x, y: 0.12 * max(0, 1 - (x / 0.95) ** 2) * (0.75 + 0.25 * n1(x * 5 + y * 7, 3)) - 0.02
    p.heap('spoil', -0.95, 0.95, -0.5, 0.5, H, lods=(0, 2, 3), nx=8, ny=5)
    spill(p, 34, (-0.92, 0.95), (-0.46, 0.46), (0.05, 0.15), h=lambda x, y: max(0, H(x, y)) - 0.03, mats=('stone', 'stone', 'plaster'))
    return p


def half_run(p):
    """The middle half of a run, for diagonals. It sits a hair low and thin, so where it overlaps its neighbours no two
    faces share a plane."""
    p.cut_y(-0.25, 0.25)
    for q in p.lo + p.hi:
        q['V'] = np.column_stack([-0.12 + (q['V'][:, 0] + 0.12) * 0.982, q['V'][:, 1], q['V'][:, 2] - 0.009])
    return p


# ---------------------------------------------------------------- castle wall
C_DECK = 2.00        # level with the gatehouse deck, and where the siege tower's gangway lands
C_F = lambda z: 0.47 - 0.20 * (z / C_DECK) + 0.07 * max(0.0, 1 - max(z, 0) / C_DECK) ** 2
C_B = lambda z: -0.65 + 0.04 * max(z, 0) / C_DECK
C_X = 0.10


def castle_run(name, seed, top=None, crack=False, hole='slit', team=False):
    p = Piece(name, seed, top=top, crack=CRACK if crack else None)
    p.notes = dict(deck_top=C_DECK, deck_x=[-0.62, 0.0], loophole_z=[2.12, 2.32], top=2.60)
    for s, prof in ((1, C_F), (-1, C_B)):
        p.masonry('stone', face_x(prof, s), -0.5, 0.5, -0.36, C_DECK - 0.02, cell=(0.36, 0.315), periodic=True, seed=70 + s, jag=0.13, bulge=0.024)
    core(p, 'dstone' if not top else 'spoil', C_F, C_B, FOOT, C_DECK - 0.03, -0.5, 0.5)
    core(p, 'dstone', C_F, C_B, FOOT, C_DECK, -0.5, 0.5, inset=-0.012, lods=(2, 3), hi=False)
    paving(p, 'stone', C_B(C_DECK), 0.02, -0.5, 0.5, C_DECK + 0.008, cell=(0.31, 0.24), periodic=True, seed=91, far=())
    # parapet
    X, T = C_X, 0.15
    Z0, Z1 = C_DECK, 2.37
    p.beam('black', (X, -0.5, Z0 + 0.05), (X, 0.5, Z0 + 0.05), 0.24, 0.08, lods=(0, 2))
    hz = 0.12       # loophole foot, over the panel's foot
    holes = {'slit': [(0.455, hz), (0.555, hz), (0.555, hz + 0.19), (0.455, hz + 0.19)],
             'tri': [(0.41, hz), (0.60, hz), (0.505, hz + 0.18)], None: None}
    p.panel('plaster', (X, -0.5, Z0 + 0.02), (0, 1, 0), (0, 0, 1), T, 1.0, Z1 - Z0, hole=holes[hole] if not top else None,
            lods=(0, 2, 3), peel=0.30 if not (crack or top) else 0.68)
    # a tarred board either side of the loophole, a lacquered rail over the sill
    for y in (-0.42, -0.25, 0.25, 0.42) if hole else ():
        p.box('black', (X + T / 2 + 0.012, y, Z0 + 0.21), (0.022, 0.05, 0.30), lods=(0,), grain=2, recipe='plank')
    p.beam('lacquer', (X + T / 2 + 0.02, -0.5, Z0 + 0.10), (X + T / 2 + 0.02, 0.5, Z0 + 0.10), 0.05, 0.04, lods=(0, 2))
    # posts and rail inside
    for y in (-0.25, 0.25):
        p.box('timber', (X - T / 2 - 0.035, y, (Z0 + Z1) / 2 + 0.04), (0.075, 0.085, Z1 - Z0 - 0.08), lods=(0, 2), grain=2)
    p.beam('black', (X, -0.5, Z1 + 0.025), (X, 0.5, Z1 + 0.01), 0.22, 0.06, lods=(0, 2))
    for i in range(6):          # bracket ends under the eaves
        y = -0.5 + (i + 0.5) / 6
        p.beam('raw', (X - 0.22, y, Z1 + 0.035), (X + 0.22, y, Z1 + 0.035), 0.04, 0.04, lods=(0,))
    coping(p, X, 2.535, Z1 + 0.065, 0.27, -0.5, 0.5, lose=0.0 if not (crack or top) else 0.22, pitch=1 / 9)
    if team:
        p.cloth((X + T / 2 + 0.05, -0.42, Z1 - 0.01), (0, 1, 0), (0, 0, -1), 0.84, 0.50, wave=0.018, lods=(0, 2, 3), nu=8, nv=3, crest=0.30, N=(1, 0, 0))
    return p


C_HALF = lambda z: (0.655 - 0.055 * z / C_DECK, 0.52 - 0.085 * z / C_DECK + 0.03 * max(0.0, 1 - max(z, 0) / C_DECK) ** 2)


def castle_wall():
    out = [castle_run('Castle Wall Run A', 41), castle_run('Castle Wall Run B', 42, hole='tri'), castle_run('Castle Wall Run C', 43, hole=None, team=True),
           half_run(castle_run('Castle Wall Half Run', 52, hole=None))]
    # joint, bend and step post: a stone pier with a plastered, tiled pillar in line with the parapet
    p = Piece('Castle Wall Post', 44)
    stone_post_body(p, C_HALF, C_DECK, cell=(0.36, 0.315), jag=0.12)
    X = 0.06
    p.box('plaster', (X, 0, (C_DECK + 2.62) / 2), (0.40, 0.40, 2.62 - C_DECK), lods=(0, 2, 3), grain=0, recipe='beam')
    for sx in (-1, 1):
        for sy in (-1, 1):
            p.box('timber', (X + sx * 0.185, sy * 0.185, (C_DECK + 2.60) / 2), (0.075, 0.075, 2.60 - C_DECK), lods=(0,), grain=2)
    for z, m, h in ((C_DECK + 0.05, 'black', 0.10), (C_DECK + 0.12, 'lacquer', 0.05), (2.60, 'black', 0.09)):
        p.box(m, (X, 0, z), (0.46, 0.46, h), lods=(0, 2), grain=1)
    hip_roof(p, X, 0, 0.38, 0.38, 2.67, 0.27, up=0.05, segv=2, pitch=0.105)
    out.append(p)
    # corner turret, also the end post
    p = Piece('Castle Wall Turret', 45)
    turret(p)
    out.append(p)
    dmg = []
    p = castle_run('Castle Wall Cracked', 46, crack=True, top=lambda x, y: 2.95 - (0.80 if abs(y - 0.02) < 0.10 else 0))
    spill(p, 10, (0.48, 0.72), (-0.35, 0.35), (0.05, 0.14), mats=('stone', 'tile', 'plaster'))
    dmg.append(p)
    p = castle_run('Castle Wall Battlements Lost', 47, top=lost_top(C_DECK, 5, 0.06, 0.28))
    spill(p, 22, (0.48, 0.95), (-0.46, 0.46), (0.05, 0.15), mats=('stone', 'plaster', 'tile', 'black'))
    spill(p, 9, (-0.55, 0.0), (-0.45, 0.45), (0.05, 0.11), h=lambda x, y: C_DECK, mats=('plaster', 'tile'))
    p.beam('black', (0.55, -0.42, 0.06), (0.80, 0.35, 0.10), 0.09, 0.09, cut=False, lods=(0, 2))
    dmg.append(p)
    p = castle_run('Castle Wall Partial Gap', 48, top=gap_top(2.65, 0.60, 9))
    H = lambda x, y: 0.55 * max(0, 1 - ((x - 0.34) / 0.66) ** 2) * max(0, 1 - (y / 0.54) ** 2) - 0.05
    p.heap('spoil', 0.0, 1.0, -0.5, 0.5, H, lods=(0, 2, 3), nx=6, ny=6)
    spill(p, 34, (0.30, 1.05), (-0.46, 0.46), (0.07, 0.22), h=lambda x, y: max(0, H(x, y)), mats=('stone', 'stone', 'plaster', 'tile'))
    spill(p, 9, (-1.0, -0.68), (-0.4, 0.4), (0.06, 0.16), mats=('stone', 'tile'))
    p.beam('black', (0.35, -0.30, 0.62), (0.98, 0.18, 0.05), 0.10, 0.10, cut=False, lods=(0, 2))
    dmg.append(p)
    p = breach(castle_run, 'Castle Wall Breach', 49, 1.5)
    spill(p, 14, (-0.95, 0.95), (-0.46, 0.46), (0.05, 0.12), mats=('tile', 'black'))
    p.beam('black', (0.50, -0.44, 0.07), (1.0, 0.05, 0.06), 0.09, 0.09, cut=False, lods=(0, 2))
    dmg.append(p)
    p = Piece('Castle Wall Post Broken', 50, top=lambda x, y: 1.45 + 0.4 * n1(x * 4 + 3, 5) + 0.35 * n1(y * 5, 8))
    stone_post_body(p, C_HALF, C_DECK, cell=(0.36, 0.315), jag=0.12)
    spill(p, 20, (-0.9, 0.9), (-0.9, 0.9), (0.07, 0.19), avoid=lambda x, y: abs(x) < 0.55 and abs(y) < 0.55, mats=('stone', 'stone', 'tile', 'plaster'))
    dmg.append(p)
    p = Piece('Castle Wall Turret Broken', 51, top=lambda x, y: 2.35 + 0.6 * n1(x * 3 + 1, 5) + 0.5 * n1(y * 4 + 2, 8))
    turret(p, peel=0.7)
    spill(p, 26, (-0.95, 0.95), (-0.95, 0.95), (0.06, 0.18), avoid=lambda x, y: abs(x) < 0.55 and abs(y) < 0.55, mats=('stone', 'tile', 'plaster', 'black'))
    p.beam('black', (0.62, -0.5, 0.06), (0.85, 0.45, 0.12), 0.09, 0.09, cut=False, lods=(0, 2))
    dmg.append(p)
    return out, dmg


def turret(p, peel=0.32):
    """A small roofed lookout on a pier, 4.4 high with its finial."""
    stone_post_body(p, C_HALF, C_DECK, cell=(0.36, 0.315), jag=0.12)
    D, w, zt = C_DECK, 0.36, 3.45
    for sx in (-1, 1):
        for sy in (-1, 1):
            p.box('lacquer', (sx * w, sy * w, (D + zt) / 2), (0.095, 0.095, zt - D), lods=(0, 2, 3), grain=2)
            p.box('iron', (sx * w, sy * w, D + 0.07), (0.112, 0.112, 0.14), lods=(0,), recipe='fine')
    for k in range(4):
        a = math.pi / 2 * k
        d, s = np.array([math.cos(a), math.sin(a), 0]), np.array([-math.sin(a), math.cos(a), 0])
        o = d * w
        p.panel('plaster', o - s * (w - 0.045) + (0, 0, D + 0.02), s, (0, 0, 1), 0.085, 2 * w - 0.09, 0.62, lods=(0, 2, 3), peel=peel,
                hole=[(0.27, 0.26), (0.36, 0.26), (0.36, 0.50), (0.27, 0.50)] if p._top is None else None)
        for i in range(4):
            u = -w + 0.045 + (i + 0.5) * (2 * w - 0.09) / 4
            p.box('black', o + d * 0.052 + s * u + (0, 0, D + 0.12), (0.022, (2 * w - 0.09) / 4 - 0.005, 0.20) if k % 2 == 0 else ((2 * w - 0.09) / 4 - 0.005, 0.022, 0.20), lods=(0,), grain=2, recipe='plank')
        f = lambda z, m, ww, hh, l=(0, 2), e=0.09: p.beam(m, o - s * (w + e) + (0, 0, z), o + s * (w + e) + (0, 0, z), ww, hh, lods=l)
        f(D + 0.23, 'black', 0.12, 0.045, (0,), -0.03)
        f(D + 0.67, 'black', 0.13, 0.085)
        f(zt - 0.02, 'black', 0.12, 0.12)
        f(zt - 0.36, 'black', 0.05, 0.06, (0,), 0.0)
        for i in (-1, 1):       # brackets
            p.beam('raw', o + s * i * (w - 0.02) + (0, 0, zt - 0.30), o + s * i * 0.12 + (0, 0, zt - 0.07), 0.05, 0.05, lods=(0,))
    hip_roof(p, 0, 0, 0.66, 0.66, zt + 0.05, 0.52, up=0.10, segv=3, pitch=0.11, lose=0.0 if p._top is None else 0.3)
    p.cloth((w + 0.066, -0.17, D + 0.64), (0, 1, 0), (0, 0, -1), 0.34, 0.95, wave=0.02, lods=(0, 2, 3), nu=4, nv=6, crest=0.27, N=(1, 0, 0))
    lantern(p, w + 0.10, w + 0.0, zt - 0.10)
