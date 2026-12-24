"""Ember Clans gate and Yagura Gatehouse (with their door leaves), whole, going up, damaged and cut into falling
chunks.

A gate's passage runs along X, its wall line along Y. Fixed by the game:
doorway open for |y| < 1.42, leaves 1.47 long hinged 0.31 (gate) and 0.49 (gatehouse) behind the wall line,
gatehouse deck at 2.0."""
import math
from functools import partial
import numpy as np
from geom import Piece, INF, n1, rot, unit
from parts import (FOOT, pier, paving, coping, hip_roof, nobori, lantern, studs, crack_line, spill)

Piece = partial(Piece, fp=(0.76, 1.92))        # wreckage stays inside the footprint

FLOOR = 0.04
PASS = 1.42


# ================================================================ models made of shares of a piece
def finish(p, stages, chunks, site):
    """stages: {name suffix: set of tags}; chunks: {n: fn(part)}. Site clutter lives in its own hidden piece."""
    p.only = lambda q: not str(q['tag']).startswith('s:')
    p.site, site.hidden = site, True
    for n, tags in stages.items():
        p.derived[f'{p.name} Stage{n}'] = ((lambda q, tags=tags, n=n: q['tag'] in tags or f's:{n}' in str(q['tag'])), None)
    for n, fn in chunks.items():
        p.derived[f'{p.name} Piece{n}'] = ((lambda q, fn=fn: not str(q['tag']).startswith('s:') and fn(q)), None)


# ================================================================ gate
def leaf(name, seed, z0, z1, broken=False):
    """A door leaf from its hinge (the origin) along +Y, the same on both faces."""
    top = None
    p = Piece(name, seed)
    L = 1.465
    n = 7
    r = p.rng
    for i in range(n):
        a, b = 0.03 + (L - 0.035) * i / n, 0.03 + (L - 0.035) * (i + 1) / n
        lo, hi = z0 + 0.01, z1 - 0.01
        if broken and i in (3, 4, 5):
            cut0, cut1 = 0.62 + r.uniform(-0.12, 0.12), 1.42 + r.uniform(-0.15, 0.1)
            for q0, q1, e in ((lo, cut0, 1), (cut1, hi, 0)):
                p.log('timber', (0, (a + b) / 2, q0), (0, (a + b) / 2, q1), 0.03, sides=4, lods=(), wob=0)
                p.hi.pop()
                y0, y1 = a + 0.003, b - 0.003
                j = [r.uniform(-0.13, 0.05) for _ in range(3)]
                T = 0.022
                prof = [(y0, q0), (y1, q0), (y1, q1 + j[0]), ((y0 + y1) / 2, q1 + j[1]), (y0, q1 + j[2])] if e else [(y0, q0 - j[0]), ((y0 + y1) / 2, q0 - j[1]), (y1, q0 - j[2]), (y1, q1), (y0, q1)]
                from geom import prism
                V, F = prism(np.array([(-T, u, v) for u, v in prof]), np.array([(T, u, v) for u, v in prof]))
                p.add_hi('timber', V, F, 'plank', np.eye(3)[:, [2, 0, 1]])
                p.add_lo(V, F, (0, 2, 3))
            continue
        p.box('timber', (0, (a + b) / 2, (lo + hi) / 2), (0.044, b - a - 0.006, hi - lo), lods=(0,), grain=2, recipe='plank')
    if not broken:
        p.box('timber', (0, L / 2 + 0.015, (z0 + z1) / 2), (0.05, L - 0.03, z1 - z0 - 0.02), lods=(2, 3), grain=2)
        p.hi.pop()
    H = z1 - z0
    for y, w in ((0.055, 0.11), (L - 0.05, 0.09)):
        p.box('black', (0, y, (z0 + z1) / 2), (0.096, w, H), lods=(0, 2), grain=2)
    for t in (0.06, 0.5, 0.94):
        if broken and t == 0.5:
            p.beam('black', (0, 0.1, z0 + H * t), (0, 0.55, z0 + H * t - 0.02), 0.088, 0.10, lods=(0, 2))
            continue
        p.beam('black', (0, 0.10, z0 + H * t), (0, L - 0.09, z0 + H * t), 0.088, 0.11, lods=(0, 2))
    for t in (0.22, 0.76):
        for s in (-1, 1):
            e = L - 0.12 if not broken else 0.62
            p.box('iron', (s * 0.030, e / 2 + 0.01, z0 + H * t), (0.018, e, 0.075), lods=(0,), recipe='fine')
            studs(p, [(s * 0.038, y, z0 + H * t) for y in np.arange(0.12, e, 0.13)], (s, 0, 0), 0.02, 'bronze')
    for s in (-1, 1):
        for t in (0.06, 0.5, 0.94):
            studs(p, [(s * 0.043, y, z0 + H * t) for y in np.arange(0.2, L - 0.1, 0.24) if not (broken and y > 0.5)], (s, 0, 0), 0.026, 'bronze')
    if not broken:
        for s in (-1, 1):       # ring handle by the free edge
            p.log('bronze', (s * 0.045, L - 0.17, z0 + H * 0.60), (s * 0.06, L - 0.17, z0 + H * 0.60), 0.045, 0.03, lods=(0,), sides=8, wob=0)
    return p


G_LINT = 2.28       # underside of the gate's lintel: a rider with a banner passes


def gate(name, seed, top=None, crack=None, peel=0.3, roof=True):
    p = Piece(name, seed, top=top, crack=crack)
    p.notes = dict(floor=FLOOR, lintel=G_LINT, leaf_hinge_x=-0.31, doorway=2 * PASS)
    lose = 0.0 if not (top or crack) else 0.25
    p.tag = 'base'
    pave = Piece('x', seed)      # the threshold never breaks
    paving(p, 'stone', -0.52, 0.52, -1.95, 1.95, FLOOR, cell=(0.36, 0.33), far=(2, 3), bulge=0.008) if not top else None
    if top:
        t, p._top = p._top, None
        paving(p, 'stone', -0.52, 0.52, -1.95, 1.95, FLOOR, cell=(0.36, 0.33), far=(2, 3), bulge=0.008)
        p._top = t
    p.box('dstone', (0, 0, -0.22), (0.98, 3.8, 0.46), lods=(0,), recipe='plank') if not top else p.box('dstone', (0, 0, -0.22), (0.98, 3.8, 0.46), lods=(0,), recipe='plank')
    for sy in (-1, 1):
        y = sy * (PASS + 0.18)
        # stone shoe, post, straps
        p.tag = 'base'
        p.frustum('stone', (0, y + sy * 0.02), (0.50, 0.40), (0.42, 0.36), -0.4, 0.34, lods=(0, 2, 3), recipe='stone') if p.top(0, y) > 0.34 else pier(p, 'stone', lambda z: (0.24, 0.19), -0.36, 0.32, 0, y, far=(2, 3))
        p.tag = 'frame'
        p.box('lacquer', (0, y, (0.30 + 2.62) / 2), (0.36, 0.34, 2.62 - 0.30), lods=(0, 2, 3), grain=2)
        p.tag = 'trim'
        for z, h in ((0.44, 0.22), (1.30, 0.07), (2.16, 0.12)):
            p.box('iron', (0, y, z), (0.385, 0.365, h), lods=(0,), recipe='fine')
            for sx in (-1, 1):
                studs(p, [(sx * 0.194, y + d, z) for d in (-0.11, 0.0, 0.11)], (sx, 0, 0), 0.020, 'bronze')
        # wing wall out to the neighbouring tile: pointed logs, as the palisade
        p.tag = 'wall'
        yy = sy * 1.835
        p.log('log', (0.0, yy, -0.4), (0.0, yy, 1.9), 0.075, 0.066, 0.2, sides=10, rows=2, lods=(0, 2, 3), low=4)
        # rear prop, clear of the doors, which open flat against the passage side
        p.tag = 'frame'
        p.beam('timber', (0.62, y + sy * 0.10, 0.0), (0.12, y + sy * 0.10, 1.55), 0.13, 0.13, lods=(0, 2))
        p.tag = 'base'
        p.box('stone', (0.64, y + sy * 0.10, 0.02), (0.26, 0.24, 0.22), lods=(0,), recipe='stone')
        p.tag = 'cloth'
        if p.top(0, y) > 2.4:
            p.cloth((0.205, y - 0.14, 2.06), (0, 1, 0), (0, 0, -1), 0.28, 1.15, wave=0.02, lods=(0, 2, 3), nu=4, nv=7, crest=0.24, N=(1, 0, 0), tatter=0.4 if crack else 0)
            for sx in (-1, 1):
                p.beam('black', (sx * 0.15, y + sy * 0.0, 2.36), (sx * 0.46, y, 2.36), 0.04, lods=(0,))
                lantern(p, sx * 0.43, y, 2.34, 0.075, 0.2)
    # beams over the passage
    p.tag = 'frame'
    B = dict(lods=(0, 2, 3))
    p.beam('black', (0, -1.88, G_LINT + 0.10), (0, 1.88, G_LINT + 0.10), 0.26, 0.20, **B)
    p.beam('black', (0, -1.92, G_LINT + 0.42), (0, 1.92, G_LINT + 0.42), 0.40, 0.22, **B)
    p.tag = 'trim'
    for sy in (-1, 1):
        for z, w, h, e in ((G_LINT + 0.10, 0.28, 0.215, 1.86), (G_LINT + 0.42, 0.415, 0.235, 1.89)):
            p.box('bronze', (0, sy * e, z), (w, 0.10, h), lods=(0,), recipe='fine')
    for y in (-1.05, -0.35, 0.35, 1.05):        # frog-leg struts and nail covers
        p.box('timber', (0, y, G_LINT + 0.255), (0.16, 0.26, 0.11), lods=(0, 2))
        for sx in (-1, 1):
            studs(p, [(sx * 0.20, y, G_LINT + 0.42)], (sx, 0, 0), 0.05, 'bronze', lods=(0,))
    # brackets and the roof
    p.tag = 'roof'
    zr, ze = 3.42, 2.92
    for y in np.linspace(-1.7, 1.7, 7):
        p.beam('timber', (-0.52, y, G_LINT + 0.58), (0.52, y, G_LINT + 0.58), 0.09, 0.10, lods=(0, 2))
        p.box('timber', (0, y, (G_LINT + 0.6 + zr) / 2), (0.09, 0.09, zr - G_LINT - 0.72), lods=(0,), grain=2)
    for sx in (-1, 1):
        p.beam('black', (sx * 0.46, -1.88, ze + 0.01), (sx * 0.46, 1.88, ze + 0.01), 0.10, 0.09, lods=(0, 2))
    coping(p, 0, zr, ze, 0.74, -1.90, 1.90, lose=lose, pitch=0.118, soffit='raw')
    for sy in (-1, 1):
        for sx in (-1, 1):          # barge boards
            p.beam('lacquer', (sx * 0.76, sy * 1.91, ze - 0.04), (0, sy * 1.91, zr - 0.02), 0.04, 0.11, lods=(0, 2), up=(sx * 0.5, 0, 0.8))
        p.box('bronze', (0, sy * 1.935, zr - 0.10), (0.16, 0.03, 0.2), lods=(0,), recipe='fine')
        if p.top(0, sy * 1.88) > zr:
            p.box('tile', (0, sy * 1.90, zr + 0.10), (0.15, 0.10, 0.26), lods=(0, 2))
    return p


GCRACK = crack_line([(-1.9, 3.0), (-1.55, 2.2), (-1.68, 1.5), (-1.50, 0.8), (-1.7, 0.0)])


def site_gate(seed, h, deck=None):
    s = Piece('Site', seed)
    s.tag = 's:1 s:2'
    for i in range(4):
        s.log('raw', (0.72 + i * 0.13, -0.6 - 0.02 * i, 0.06), (0.74 + i * 0.13, 0.7, 0.06), 0.06, sides=8, lods=(0, 2, 3), low=4)
    for i in range(3):
        s.log('raw', (0.785 + i * 0.13, -0.5, 0.165), (0.785 + i * 0.13, 0.72, 0.165), 0.055, sides=8, lods=(0, 2), low=4)
    spill(s, 14, (-1.0, -0.62), (0.4, 1.3), (0.12, 0.22), mats=('stone',))
    s.tag = 's:2 s:3'
    scaffold(s, 1, h)
    return s


def scaffold(s, side, h, y0=1.52, y1=1.96, x0=0.86, x1=1.14):
    for x in (x0, x1):
        for y in (side * y0, side * y1):
            s.log('raw', (x, y, -0.2), (x, y, h), 0.035, 0.03, sides=6, lods=(0, 2, 3), low=3, fat=1.3)
    for z in np.arange(0.9, h - 0.2, 0.95):
        for x in (x0, x1):
            s.log('raw', (x, side * (y0 - 0.1), z), (x, side * (y1 + 0.1), z), 0.028, sides=6, lods=(0, 2), low=3)
        for k in range(3):
            s.box('raw', (x0 + 0.07 + k * 0.13, side * (y0 + y1) / 2, z + 0.045), (0.12, abs(y1 - y0) + 0.15, 0.03), lods=(0, 2), recipe='plank')
        for x in (x0, x1):
            for y in (side * y0, side * y1):
                s.lashing((x, y, z), (0, 0, 1), 0.04, 0.07, turns=3)
    s.log('raw', (x1, side * y0, 0.05), (x1, side * y1, 0.9), 0.025, sides=6, lods=(0,), low=3)
    # ladder
    for d in (-0.13, 0.13):
        s.log('raw', (x1 + 0.45, side * (y0 + 0.24) + d, -0.05), (x1 + 0.05, side * (y0 + 0.24) + d, min(h, 2.2)), 0.024, sides=6, lods=(0, 2), low=3)
    for t in np.linspace(0.1, 0.92, 8):
        s.log('raw', (x1 + 0.45 - 0.4 * t, side * (y0 + 0.24) - 0.15, min(h, 2.2) * t), (x1 + 0.45 - 0.4 * t, side * (y0 + 0.24) + 0.15, min(h, 2.2) * t), 0.017, sides=5, lods=(0,))


def side_clear(x, y):
    return abs(y) < 1.50


def gate_set():
    p = gate('Gate', 61)
    s = site_gate(62, 2.7)
    s.tag = 's:3'
    finish(p, {1: {'base'}, 2: {'base', 'frame'}, 3: {'base', 'frame', 'wall', 'trim'}},
           {1: lambda q: q['c'][2] > 2.75, 2: lambda q: q['c'][2] <= 2.75 and q['c'][2] > 2.26 and abs(q['c'][1]) < 1.3,
            3: lambda q: not (q['c'][2] > 2.75) and not (q['c'][2] > 2.26 and abs(q['c'][1]) < 1.3) and q['c'][1] >= 0,
            4: lambda q: not (q['c'][2] > 2.75) and not (q['c'][2] > 2.26 and abs(q['c'][1]) < 1.3) and q['c'][1] < 0}, s)
    out = [p, s, leaf('Gate Leaf', 63, FLOOR + 0.03, 2.22), leaf('Gate Leaf Broken', 64, FLOOR + 0.03, 2.22, True)]
    q = gate('Gate Damaged', 65, crack=GCRACK, top=lambda x, y: 9.0 if not -0.9 < y < -0.25 else 2.95)
    spill(q, 16, (-0.8, 0.9), (-2.0, 2.0), (0.06, 0.15), avoid=side_clear, mats=('tile', 'stone', 'tile'))
    out.append(q)
    q = gate('Gate Battlements Lost', 66, top=lambda x, y: 2.84 + 0.05 * n1(y * 3, 4))
    spill(q, 26, (-0.95, 0.95), (-2.1, 2.1), (0.06, 0.17), avoid=side_clear, mats=('tile', 'tile', 'black'))
    for a, b in (((0.62, 1.5, 0.06), (0.8, 2.3, 0.08)), ((-0.7, -1.5, 0.06), (-0.55, -2.3, 0.08))):
        q.beam('black', a, b, 0.10, 0.09, cut=False, lods=(0, 2))
    out.append(q)
    q = gate('Gate Partial Gap', 67, top=lambda x, y: 9.0 if y < -0.9 else (2.62 if y < 0.2 else 0.95 + 0.25 * n1(y * 4, 3)))
    spill(q, 30, (-0.95, 1.0), (1.55, 2.3), (0.07, 0.2), mats=('tile', 'stone', 'black', 'tile'))
    q.beam('lacquer', (0.60, 1.56, 0.17), (0.64, 1.9, 0.16), 0.24, 0.30, cut=False, lods=(0, 2, 3))
    out.append(q)
    q = gate('Gate Breach', 68, top=lambda x, y: 0.62 + 0.3 * n1(y * 4, 3))
    spill(q, 54, (-1.05, 1.1), (-2.3, 2.3), (0.06, 0.2), avoid=side_clear, mats=('tile', 'stone', 'black', 'tile', 'lacquer'))
    q.beam('lacquer', (0.60, 1.56, 0.17), (0.64, 1.9, 0.16), 0.24, 0.30, cut=False, lods=(0, 2, 3))
    q.beam('black', (-0.62, -1.60, 0.10), (-0.55, -1.9, 0.30), 0.22, 0.2, cut=False, lods=(0, 2, 3))
    out.append(q)
    return out


# ================================================================ gatehouse
DZ = 2.0
PY = 1.68


def gatehouse(name, seed, top=None, crack=None, peel=0.32):
    p = Piece(name, seed, top=top, crack=crack)
    p.notes = dict(floor=FLOOR, lintel=1.80, deck_top=DZ, leaf_hinge_x=-0.49, doorway=2 * PASS)
    lose = 0.0 if not (top or crack) else 0.25
    keep, p._top = p._top, None
    p.tag = 'base'
    paving(p, 'stone', -0.50, 0.50, -1.44, 1.44, FLOOR, cell=(0.34, 0.33), far=(2, 3), bulge=0.008)
    p.box('dstone', (0, 0, -0.22), (0.96, 3.0, 0.46), lods=(0,), recipe='plank')
    p._top = keep
    half = lambda z: (0.40 - 0.05 * z / 1.0, 0.212)
    for sy in (-1, 1):
        cy = sy * PY
        p.tag = 'base'
        pier(p, 'stone', half, -0.36, 1.0, 0, cy, cell=(0.27, 0.27), jag=0.13, seed=51)
        p.tag = 'frame'
        for sx in (-1, 1):
            for dy in (-0.165, 0.165):
                p.box('timber', (sx * 0.30, cy + dy, (0.99 + 1.80) / 2), (0.085, 0.085, 0.81), lods=(0, 2), grain=2)
        p.tag = 'wall'
        for k, (w, d0) in enumerate(((0.165, 0.30), (0.30, 0.165), (0.165, 0.30), (0.30, 0.165))):
            a = math.pi / 2 * k
            d, s = np.array([math.cos(a), math.sin(a), 0]), np.array([-math.sin(a), math.cos(a), 0])
            hole = [(0.13, 0.32), (0.20, 0.32), (0.20, 0.60), (0.13, 0.60)] if k % 2 == 0 and not top else None
            p.panel('plaster', np.array([0, cy, 1.0]) + d * d0 - s * w, s, (0, 0, 1), 0.06, 2 * w, 0.80, lods=(0, 2, 3), peel=peel, hole=hole)
        p.tag = 'trim'
        for z, m, h in ((1.02, 'black', 0.07), (1.76, 'black', 0.08), (1.20, 'lacquer', 0.045)):
            for sx in (-1, 1):
                p.box(m, (sx * 0.315, cy, z), (0.08, 0.42, h), lods=(0, 2))
            for dy in (-0.18, 0.18):
                p.box(m, (0, cy + dy, z), (0.60, 0.065, h), lods=(0,), grain=0)
        # eave course on the two outer faces
        for sx in (-1, 1):
            def pos(u, v, d, sx=sx, cy=cy):
                return np.array([sx * (0.50 - 0.16 * v / 0.21 + 0.8 * d), cy + sx * (u - 0.23), 1.68 + 0.15 * v / 0.21 + 0.6 * d])
            p.tiles(pos, 0.46, 0.21, pitch=0.115, row=0.12, lose=lose, low=(2, 3))
            p.box('black', (sx * 0.40, cy, 1.685), (0.17, 0.46, 0.03), lods=(0, 2))
            p.box('black', (sx * 0.36, cy, 1.73), (0.08, 0.455, 0.075), lods=(0,))        # fills the wedge under the tiles
            p.box('black', (sx * 0.325, cy, 1.805), (0.045, 0.46, 0.09), lods=(0,))       # and the back of their top edge
        p.tag = 'cloth'
        p.cloth((0.375, cy - 0.12, 1.60), (0, 1, 0), (0, 0, -1), 0.24, 0.80, wave=0.015, lods=(0, 2, 3), nu=4, nv=6, crest=0.2, N=(1, 0, 0), tatter=0.4 if crack else 0) if p.top(0, cy) > 1.7 else None
    # lintels and the walkway
    p.tag = 'frame'
    for x in (-0.31, 0.0, 0.31):
        p.beam('black', (x, -1.86, 1.86), (x, 1.86, 1.86), 0.13, 0.12, lods=(0, 2, 3) if x else (0,))
    for y in np.linspace(-1.42, 1.42, 11):
        p.beam('timber', (-0.47, y, 1.945), (0.47, y, 1.945), 0.07, 0.055, lods=(0,))
    p.tag = 'deck'
    xs = np.linspace(-0.45, 0.45, 7)
    m = 1 if not top else 8
    for a, b in zip(xs, xs[1:]):
        for k in range(m):
            p.box('raw', ((a + b) / 2, -1.5 + 3.0 * (k + 0.5) / m, 1.985), (b - a - 0.008, 3.0 / m, 0.03), lods=(0,), recipe='plank')
    if not top:
        p.box('raw', (0, 0, 1.96), (0.92, 3.0, 0.08), lods=(2, 3))
        p.hi.pop()
    for sx in (-1, 1):
        for k in range(m):
            p.beam('black', (sx * 0.475, -1.5 + 3.0 * k / m, 1.955), (sx * 0.475, -1.5 + 3.0 * (k + 1) / m, 1.955), 0.05, 0.12, lods=(0,))
    # parapet, never over 0.35 so archers shoot over it
    p.tag = 'trim'
    for sx in (-1, 1):
        for y in np.linspace(-0.92, 0.92, 7):
            p.box('timber', (sx * 0.43, y, DZ + 0.145), (0.06, 0.06, 0.29), lods=(0,), grain=2)
        p.beam('lacquer', (sx * 0.43, -1.0, DZ + 0.318), (sx * 0.43, 1.0, DZ + 0.318), 0.085, 0.05, lods=(0, 2))
        p.beam('black', (sx * 0.43, -1.0, DZ + 0.16), (sx * 0.43, 1.0, DZ + 0.16), 0.035, 0.05, lods=(0,))
        # team cloth shields hung along the rail
        p.tag = 'cloth'
        if p.top(0, 0) > DZ + 0.3:
            for y in (-0.75, 0.0, 0.75):
                p.cloth((sx * 0.485, y - sx * 0.31, DZ + 0.30), (0, sx, 0), (0, 0, -1), 0.62, 0.42, wave=0.014, lods=(0, 2, 3), nu=5, nv=3, crest=0.26, N=(sx, 0, 0))
        p.tag = 'trim'
    # roofed turrets at both ends: men still pass beneath
    zt = 3.62
    for sy in (-1, 1):
        cy = sy * 1.22
        p.tag = 'turret'
        for sx in (-1, 1):
            for dy in (-0.21, 0.21):
                p.box('lacquer', (sx * 0.415, cy + dy, (DZ + zt) / 2), (0.085, 0.085, zt - DZ), lods=(0, 2, 3), grain=2)
                p.box('iron', (sx * 0.415, cy + dy, DZ + 0.05), (0.1, 0.1, 0.10), lods=(0,), recipe='fine')
            p.beam('black', (sx * 0.415, cy - 0.34, zt - 0.03), (sx * 0.415, cy + 0.34, zt - 0.03), 0.10, 0.11, lods=(0, 2))
            p.panel('plaster', (sx * 0.415, cy - sx * 0.17, DZ), (0, sx, 0), (0, 0, 1), 0.06, 0.34, 0.34, lods=(0, 2), peel=peel)
            for dy in (-1, 1):
                p.beam('raw', (sx * 0.415, cy + dy * 0.19, zt - 0.28), (sx * 0.415, cy + dy * 0.02, zt - 0.08), 0.045, lods=(0,))
        for dy in (-0.21, 0.21):
            p.beam('black', (-0.54, cy + dy, zt - 0.03), (0.54, cy + dy, zt - 0.03), 0.09, 0.10, lods=(0, 2))
        p.tag = 'roof'
        hip_roof(p, 0, cy, 0.70, 0.52, zt + 0.05, 0.46, up=0.09, segv=3, pitch=0.108, lose=lose)
        p.tag = 'cloth'
        lantern(p, 0.48, cy - sy * 0.21, zt - 0.10)
        lantern(p, -0.48, cy - sy * 0.21, zt - 0.10)
    return p


HCRACK = crack_line([(1.75, 2.1), (1.55, 1.7), (1.78, 1.2), (1.60, 0.8), (1.75, 0.0)])


def gatehouse_set():
    p = gatehouse('Yagura Gatehouse', 71)
    s = site_gate(72, 3.4)
    low = lambda q: q['c'][2] <= 1.83 or (q['c'][2] < 1.9 and abs(q['c'][1]) > 1.3)
    finish(p, {3: {'base', 'frame', 'wall', 'trim', 'deck'}},
           {1: lambda q: q['c'][2] > 2.36 and q['c'][1] > 0, 2: lambda q: q['c'][2] > 2.36 and q['c'][1] <= 0,
            3: lambda q: not low(q) and q['c'][2] <= 2.36 and q['c'][1] >= 0, 4: lambda q: not low(q) and q['c'][2] <= 2.36 and q['c'][1] < 0,
            5: lambda q: low(q) and q['c'][1] >= 0, 6: lambda q: low(q) and q['c'][1] < 0}, s)
    out = [p, s, leaf('Yagura Gatehouse Leaf', 73, FLOOR + 0.03, 1.77), leaf('Yagura Gatehouse Leaf Broken', 74, FLOOR + 0.03, 1.77, True)]
    q = gatehouse('Yagura Gatehouse Damaged', 75, crack=HCRACK, peel=0.72, top=lambda x, y: 9.0 if not (x > 0.3 and 0.95 < y < 1.3) else 3.7)
    spill(q, 18, (-0.9, 0.95), (-2.1, 2.1), (0.06, 0.16), avoid=side_clear, mats=('tile', 'stone', 'plaster'))
    out.append(q)
    q = gatehouse('Yagura Gatehouse Battlements Lost', 76, peel=0.6, top=lambda x, y: 2.12 + (0.9 * max(0, n1(y * 5 + x * 6, 4))) + (0.4 if y < -1.3 else 0))
    spill(q, 40, (-1.0, 1.05), (-2.2, 2.2), (0.06, 0.18), avoid=side_clear, mats=('tile', 'tile', 'black', 'plaster'))
    q.beam('lacquer', (0.7, 1.45, 0.06), (0.95, 2.3, 0.1), 0.085, cut=False, lods=(0, 2))
    out.append(q)
    q = gatehouse('Yagura Gatehouse Partial Gap', 77, peel=0.7, top=lambda x, y: 9.0 if y < -0.62 else (2.0 + 0.1 * n1(y * 7, 2) if y < 0.3 else (0.95 + 0.3 * n1(y * 5 + x * 3, 3))))
    spill(q, 46, (-1.05, 1.1), (1.66, 2.4), (0.07, 0.23), mats=('stone', 'tile', 'black', 'plaster'))
    q.beam('black', (0.6, 1.5, 0.35), (1.1, 2.3, 0.08), 0.13, 0.12, cut=False, lods=(0, 2, 3))
    out.append(q)
    q = gatehouse('Yagura Gatehouse Breach', 79, top=lambda x, y: 0.50 + 0.3 * n1(y * 5 + x * 4, 3))
    spill(q, 90, (-1.1, 1.15), (-2.4, 2.4), (0.06, 0.24), avoid=lambda x, y: abs(y) < 1.68, mats=('stone', 'tile', 'black', 'plaster', 'stone'))
    q.beam('black', (0.65, 1.5, 0.10), (0.95, 2.4, 0.14), 0.13, 0.12, cut=False, lods=(0, 2, 3))
    q.beam('lacquer', (-0.7, -1.5, 0.08), (-0.95, -2.3, 0.12), 0.09, cut=False, lods=(0, 2))
    out.append(q)
    return out


SETS = {'gate': gate_set, 'yagura_gatehouse': gatehouse_set}
