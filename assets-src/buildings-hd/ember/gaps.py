"""Things the game drew as plain boxes: the Ember Spike Pit, wall ladders, the Siege holdings, river raft and bridge wreck.

    python gaps.py OUT_DIR [spike-pit ladder beacon holding hidden-way-hut raft bridge-wreck] [--nobake]

Same kit and conventions as works.py: 1 unit = 1 tile, z = 0 the ground (the water's surface for the raft and wreck)."""
import sys
import works
from works import *      # noqa: F401,F403
from works import SIZE, KITS, V3, Z, B_, lash, make, peg, pennant, piece, plank, rng, rock_box, unit
from ember_parts import bale, ladder, log_pile, rotz, shards, stone_pile
import numpy as np

SIZE.update({'spike-pit': 2048, 'ladder': 2048, 'beacon': 2048, 'holding': 2048, 'hidden-way-hut': 4096, 'raft': 2048, 'bridge-wreck': 2048})
MINE = list(SIZE)[-7:]
KITS.update({k: {} for k in MINE})
X, Y = V3(1, 0, 0), V3(0, 1, 0)


def spoil(B, key, c, r, h, segs=(12, 8, 5, 4)):
    B.lathe(key, [(r, -.05), (r * .86, h * .35), (r * .5, h * .85), (.004, h)], c, 'packed_earth', segs, cap=False, keep=(0, 1, 3))


# ============================================================================================== Spike Pit (one tile)
def pit(B, kind='covered'):
    """The ground is not cut, so the hole is a low rim with a dark floor. Covered it stays under .14 high."""
    r = rng('pit')
    B.part('rim')
    lid = kind == 'covered'
    h = .045 if lid else .10
    B.lathe('pit/rimlow' if lid else 'pit/rim', [(.49, -.03), (.455, h * .6), (.40, h), (.355, h * .8), (.335, .012)], (0, 0, 0), 'packed_earth', (22, 12, 7, 5), cap=False, keep=(0, 2, 4))
    B.disc('pit/floorlid' if lid else 'pit/floor', (0, 0, .012), Z, .345, 'packed_earth' if lid else 'dark', (22, 12, 7, 5))
    if lid:
        B.part('lid')
        B.box('pit/mat', (0, 0, .045), (.62, .62, .022), 'wattle', rot=.06, faces='nsewt')
        for i in range(5):
            for k in range(2):
                u = -.27 + .135 * i + .02 * (r.rand() - .5)
                a = V3(u, -.37 + .03 * r.rand(), .068) if k else V3(-.37 + .03 * r.rand(), u, .084)
                b = V3(u + .03 * (r.rand() - .5), .37, .068) if k else V3(.37, u + .03 * (r.rand() - .5), .084)
                B.pole(f'pit/w{i}{k}', a, b, .011, .008, 'bark', segs=(6, 4, 3, 3), cap='both', maxlod=2 if i % 2 else 3)
        for i in range(16):     # straw and leaves strewn over it
            a, q = r.rand() * 6.28, .30 * np.sqrt(r.rand())
            if B.lod < 2:
                B.beam(f'pit/s{i % 5}', V3(np.cos(a) * q, np.sin(a) * q, .098), V3(np.cos(a) * q, np.sin(a) * q, .10) + rotz(r.rand() * 6) @ V3(.10, 0, .004), .022, .006, 'straw', faces='+-ud')
        for i, (x, y) in enumerate(((-.2, -.12), (.18, .1), (.02, .26))):     # the tips its owner knows it by
            B.lathe(f'pit/t{i}', [(.020, 0), (.013, .05), (.002, .10)], (x, y, .05), 'splinter', (7, 4, 3, 3), axis=(.1, .1, 1), cap=False)
        return
    n = 11
    for i in range(n):
        a = i * 2.399
        q = .27 * np.sqrt((i + .3) / n)
        if kind == 'digging' and i > 4:
            continue
        x, y = np.cos(a) * q, np.sin(a) * q
        d = unit(V3(r.rand() - .5, r.rand() - .5, 3.2))
        L = .27 + .10 * r.rand()
        B.part(f'stake{i}')
        B.pole(f'pit/st{i}', (x, y, .005), V3(x, y, .005) + d * (L - .13), .020, .019, 'bark', segs=(8, 5, 3, 3), far=1.2, cap=False)
        B.lathe(f'pit/sp{i}', [(.021, 0), (.012, .08), (.002, .135)], V3(x, y, .005) + d * (L - .135), 'splinter', (8, 5, 3, 3), axis=d, cap=False)
    B.part('spoil')
    if kind == 'digging':
        spoil(B, 'pit/heap', (.36, .33, 0), .20, .17)
        spoil(B, 'pit/heap2', (.17, .43, 0), .13, .10)
        for i in range(4):
            c = V3(-.40 + .05 * i, -.02 - .03 * i, .115 + .028 * (i % 2))
            B.pole(f'pit/spare{i}', c - Y * .23, c + Y * .19, .020, .019, 'bark', segs=(7, 4, 3, 3), far=1.2, cap='both')
        # a spade left in the heap
        B.pole('pit/spade', (.36, .30, .10), (.27, .10, .62), .013, mat='wood', segs=(6, 4, 3, 3), far=1.5, cap='both')
        B.pole('pit/grip', (.215, .11, .62), (.325, .09, .62), .012, mat='wood', segs=(6, 4, 3, 3), cap='both', maxlod=1)
        B.beam('pit/blade', (.36, .30, .13), (.372, .327, .06), .11, .014, 'iron', up=X, maxlod=2)
    else:       # the lid has gone in: snapped rods hang from the rim, matting lies across the stakes
        for i in range(12):
            a = i * .5236 + .2 * r.rand()
            o, u = V3(np.cos(a), np.sin(a), 0), .13 + .10 * r.rand()
            B.beam(f'pit/bk{i}', o * .41 + Z * .108, o * (.41 - u) + Z * (.10 - .06 * r.rand()), .022, .018, 'bark', jag='1', caps='01', far=1.2, maxlod=3 if i % 3 == 0 else 2)
        for i, (x, y, t) in enumerate(((.17, -.16, .5), (-.18, .12, 2.4), (.05, .24, 1.2))):
            B.box(f'pit/rag{i}', (x, y, .14 + .03 * i), (.24, .17, .014), 'wattle', rot=t, tilt=works.rotx(.30 - .25 * i), faces='nsewtb', maxlod=2)
        shards(B, 'pit/sh', (0, 0, .02), 9, .42, mats=('straw', 'splinter'), size=.07)


piece('spike-pit', '')(pit)
piece('spike-pit', 'digging')(B_(pit, 'digging'))
piece('spike-pit', 'sprung')(B_(pit, 'sprung'))


# ============================================================================================== wall ladders
LADDER = 2.30           # long enough for a gatehouse; against a lower wall the game slides it down into the ground
def wall_ladder(B, kind='timber'):
    """Upright on its foot at z = 0, climbed from -y; the game leans it on +y."""
    w, n = .19, 10
    r = rng('lad' + kind)
    K = f'lad/{kind}'
    zs = [.16 + i * (LADDER - .34) / (n - 1) for i in range(n)]
    for s in (-1, 1):
        B.part(f'rail{s}')
        if kind == 'timber':
            B.pole(f'{K}/{s}', (s * w, 0, 0), (s * w * .92, 0, LADDER), .030, .023, 'bark', segs=(9, 6, 4, 3), far=1.15, cap='both')
        elif kind == 'bone':        # long bones end to end, knuckles at the joints
            m = 4
            for i in range(m):
                a, L = i * LADDER / m, LADDER / m
                B.lathe(f'{K}/{s}{i % 2}', [(.024, 0), (.043, .025), (.036, .06), (.023, .14), (.021, L * .5), (.023, L - .13), (.038, L - .05), (.043, L - .02), (.022, L)], (s * w, 0, a), 'cc_bone', (10, 6, 4, 3), keep=(0, 1, 7, 8), cap='both' if i in (0, m - 1) and B.lod < 2 or B.lod > 1 else False)
                if i:
                    lash(B, f'{K}/j{s}', (s * w, 0, a), Z, .036, .07)
        elif kind == 'chitin':      # one jointed leg each side, barbed
            m = 5
            for i in range(m):
                a, L = i * LADDER / m, LADDER / m
                B.lathe(f'{K}/{s}{i % 2}', [(.024, 0), (.040, .05), (.034, L * .5), (.024, L * .86), (.034, L)], (s * w, 0, a), 'bd_chitin', (10, 6, 4, 3), keep=(0, 1, 4), cap='both' if i in (0, m - 1) and B.lod < 2 or B.lod > 1 else False)
                B.lathe(f'{K}/b{s}', [(.013, 0), (.008, .05), (.001, .10)], (s * (w + .02), 0, a + L * .55), 'bd_chitin', (5, 4, 3, 3), axis=(s * 1, 0, .9), cap=False, maxlod=1)
            B.lathe(f'{K}/hook{s}', [(.030, 0), (.018, .07), (.002, .16)], (s * w, 0, LADDER - .02), 'bd_chitin', (8, 5, 3, 3), axis=(0, .8, .6), cap=False)
        else:
            B.beam(f'{K}/{s}', (s * w, 0, 0), (s * w, 0, LADDER - .10), .050, .050, 'ch_glass', far=1.1)
            B.lathe(f'{K}/tip{s}', [(.035, 0), (.002, .16)], (s * w, 0, LADDER - .10), 'ch_glass', (4, 4, 4, 4), smooth=False, cap=False)
            for i, z in enumerate((.03, 1.1, LADDER - .13)):
                B.box(f'{K}/cl{i}', (s * w, 0, z), (.066, .066, .045), 'steel', faces='nsewtb', maxlod=2)
    for i, z in enumerate(zs):
        B.part(f'rung{i}')
        ml = 3 if i % 2 == 0 else 2
        j = .012 * (r.rand() - .5)
        a, b = V3(-w - .045, -.004, z + j), V3(w + .045, -.004, z - j)
        if kind == 'timber':
            B.pole(f'{K}/r{i % 4}', a, b, .017, .016, 'bark', segs=(7, 4, 3, 3), far=1.4, cap='both', maxlod=ml)
            for s in (-1, 1):
                if B.lod == 0:
                    B.box(f'{K}/l{s}', (s * w * .97, -.006, z), (.070, .066, .034), 'rope', faces='nsewtb', rot=.3 * s)
        elif kind == 'bone':
            B.lathe(f'{K}/r{i % 3}', [(.014, 0), (.024, .015), (.013, .07), (.012, .235), (.013, .40), (.024, .455), (.014, .47)], a, 'cc_bone', (8, 5, 3, 3), axis=b - a, keep=(0, 3, 6), cap='both', maxlod=ml)
        elif kind == 'chitin':
            B.lathe(f'{K}/r{i % 3}', [(.022, .03), (.013, .13), (.012, .235), (.013, .34), (.022, .44)], a, 'bd_resin', (8, 5, 3, 3), axis=b - a, keep=(0, 2, 4), cap='both', maxlod=ml)
        else:
            B.beam(f'{K}/r{i % 3}', a + X * .05, b - X * .05, .034, .022, 'ch_glass', far=1.3, maxlod=ml)


for k_, nm_ in (('timber', ''), ('bone', 'bone'), ('chitin', 'chitin'), ('glass', 'glass')):
    piece('ladder', nm_)(B_(wall_ladder, k_))


# ============================================================================================== Siege holdings
def beacon(B, lit=False):
    """A signal fire on a squat timber tower: 1.5 tiles square at the foot, the fire's bed at 2.72."""
    B.part('plinth')
    for i, (s, z0, z1) in enumerate(((.80, -.25, .16), (.69, .16, .34))):
        rock_box(B, f'bea/p{i}', (-s, -s, z0), (s, s, z1), 'stone_block')
    T, S0, S1 = 2.42, .56, .40
    def leg(sx, sy, z):
        k = (z - .3) / (T - .3)
        return V3(sx * (S0 + (S1 - S0) * k), sy * (S0 + (S1 - S0) * k), z)
    C = [(-1, -1), (1, -1), (1, 1), (-1, 1)]
    for i, (a, b) in enumerate(C):
        B.pole(f'bea/leg{i}', leg(a, b, .3), leg(a, b, T), .062, .054, 'bark', segs=(10, 6, 4, 3), far=1.1)
        for z in (.98, 1.70):
            lash(B, 'bea/la', leg(a, b, z), Z, .062, .10)
    for i in range(4):
        a, b = C[i], C[(i + 1) % 4]
        for j, z in enumerate((.98, 1.70)):
            p, q = leg(*a, z), leg(*b, z); d = unit(q - p) * .09
            B.pole(f'bea/h{i}{j}', p - d, q + d, .036, mat='bark', segs=(7, 4, 3, 3), far=1.2, cap='both')
        if i != 0:
            for j, (z0, z1) in enumerate(((.36, .95), (1.02, 1.67))):
                o = V3(b[1] * 0 + (a[0] + b[0]) / 2, (a[1] + b[1]) / 2, 0) * .05
                B.pole(f'bea/x{i}{j}', leg(*(a if j else b), z0) + o, leg(*(b if j else a), z1) + o, .027, mat='bark', segs=(6, 4, 3, 3), far=1.2, maxlod=2 if j else 3)
    # deck, with a stone hearth and an iron basket
    for i in range(3):
        y = -.44 + .44 * i
        B.beam(f'bea/j{i}', (-.62, y, T + .04), (.62, y, T + .04), .09, .09, 'wood', maxlod=2)
    for i in range(7):
        B.beam(f'bea/d{i}', (-.54 + .18 * i, -.60, T + .105), (-.54 + .18 * i, .60, T + .105), .172, .04, 'trodden', maxlod=2)
    if B.lod == 3:
        B.far_box('bea/deck', (-.62, -.60, T), (.62, .60, T + .125), 'nsewtb', .10)
    z = T + .125
    B.lathe('bea/hearth', [(.40, 0), (.40, .13), (.33, .15), (.30, .14)], (0, 0, z), 'stone_block', (14, 9, 6, 4), cap=True, keep=(0, 1, 3))
    m = 10
    for i in range(m):          # the basket's staves
        a = i / m * 2 * np.pi; o = V3(np.cos(a), np.sin(a), 0)
        B.beam(f'bea/iv{i % 3}', o * .27 + Z * (z + .10), o * .40 + Z * (z + .56), .030, .014, 'iron', up=o, far=1.6, maxlod=3 if i % 2 == 0 else 2)
    for j, (R_, h_) in enumerate(((.318, .27), (.398, .53))):
        B.lathe(f'bea/ring{j}', [(R_ - .010, h_ - .02), (R_ + .012, h_ - .02), (R_ + .012, h_ + .02), (R_ - .010, h_ + .02), (R_ - .010, h_ - .02)], (0, 0, z), 'iron', (16, 10, 6, 4), cap=False, smooth=False, maxlod=2)
    # the fire: stacked logs, black and live when lit
    P = 'L:' if lit else ''
    mat, end = ('coals', 'coals') if lit else ('bark', 'splinter')
    r = rng('bealog')
    B.lathe(f'bea/{P}bed', [(.26, .12), (.33, .30), (.22, .40), (.004, .46)], (0, 0, z), 'coals' if lit else 'fascine', (12, 8, 5, 4), cap=False, keep=(0, 1, 3))
    for i in range(9):
        a = i * 2 * np.pi / 9 + .2 * r.rand(); o = V3(np.cos(a), np.sin(a), 0)
        hh = (.60 if lit else .84) + .10 * r.rand()
        B.pole(f'bea/{P}log{i}', o * .27 + Z * (z + .18), o * (.05 if lit else .06) + Z * (z + hh), .046, .036, mat, segs=(8, 5, 3, 3), far=1.15, cap='both', maxlod=3 if i % 2 == 0 else 2)
    if not lit:                 # dry, under a thatch cap, waiting
        B.lathe('bea/cap', [(.40, .58), (.36, .64), (.17, .88), (.02, 1.06)], (0, 0, z), 'straw', (14, 9, 6, 4), cap=False)
        B.disc('bea/capu', (0, 0, z + .585), -Z, .40, 'straw', (14, 9, 6, 4))
    B.part('ladder'); ladder(B, 'bea/ladder', (0, -1.02, 0), (0, -.60, T + .50), w=.34)
    for s in (-1, 1):
        B.part(f'cloth{s}'); pennant(B, f'bea/c{s}', (s * .58, .0, T - .02), .34, .62, ny=(s, 0, 0))
    B.part('wood'); log_pile(B, 'bea/pile', (1.03, .25, 0), .62, np.pi / 2, n=6, r=.066)
    B.lathe('bea/pot', [(.07, 0), (.105, .06), (.11, .14), (.07, .20), (.078, .225)], (.98, -.38, 0), 'iron', (10, 6, 4, 3), keep=(0, 2, 4), maxlod=2)


piece('beacon', '')(beacon)
piece('beacon', 'lit')(B_(beacon, True))


def holding(B):
    """The mark of ground worth holding: a cairn with a tall standard, a muster drum, stores, shields. About two tiles across."""
    B.part('cairn')
    r = rng('cairn')
    for l, (n, R_, z, s) in enumerate(((10, .43, .09, .27), (7, .28, .26, .24), (4, .13, .42, .21))):
        for i in range(n):
            a = i / n * 2 * np.pi + l
            q = s * (.85 + .3 * r.rand(3)) * [1.05, .95, .85]
            B.box(f'hol/s{l}{i}', (np.cos(a) * R_, np.sin(a) * R_, z), q, 'stone_block', rot=a, tilt=works.rotx(.2 * (r.rand() - .5)), nudge=.05, dens=.8, maxlod=2)
    B.lathe('hol/core', [(.50, -.05), (.40, .20), (.22, .42), (.08, .50)], (0, 0, 0), 'stone_wall', (8, 6, 6, 5), dens=.6, keep=(0, 1, 2, 3))
    B.part('standard')
    H = 3.55
    B.pole('hol/mast', (0, 0, .3), (0, 0, H), .042, .030, 'wood', segs=(10, 6, 4, 3), far=1.3, cap=True)
    B.pole('hol/yard', (-.42, 0, H - .22), (.42, 0, H - .22), .022, .018, 'wood', segs=(7, 4, 3, 3), far=1.4, cap='both')
    B.lathe('hol/fin', [(.018, 0), (.050, .04), (.052, .09), (.020, .16), (.002, .26)], (0, 0, H - .01), 'bronze', (10, 6, 4, 3), cap=False, keep=(0, 2, 4))
    W_, L_ = .74, 1.55
    def f(u, v):
        d = (L_ - v) / L_
        return np.stack([u - W_ / 2, -.052 - .05 * np.sin(u * 7 + v * 2.6) * d - .03 * d, H - .24 - L_ + v + .10 * d * np.abs(u / W_ - .5) * 2], -1)
    B.cloth('hol/cloth', W_, L_, f, (8, 4, 2, 1), (14, 7, 3, 1), crests=[(W_ / 2, L_ * .62, .23)])
    for i in range(4):          # guys
        a = i * np.pi / 2 + np.pi / 4; o = V3(np.cos(a), np.sin(a), 0)
        B.pole(f'hol/guy{i}', o * 1.02 + Z * .06, Z * 2.0 + o * .04, .009, mat='rope', segs=(4, 3, 3, 3), maxlod=1)
        B.pole(f'hol/peg{i}', o * 1.00 - Z * .12, o * 1.05 + Z * .15, .024, .020, 'bark', segs=(6, 4, 3, 3), cap=True, maxlod=2)
    B.part('drum')              # muster drum on a trestle
    c = V3(.66, -.40, .47)
    B.lathe('hol/drum', [(.19, -.17), (.235, -.09), (.245, 0), (.235, .09), (.19, .17)], c, 'wood', (16, 10, 6, 4), axis=(.6, -1, .15), cap=False, keep=(0, 2, 4))
    ax = unit(V3(.6, -1, .15))
    for s in (-1, 1):
        B.disc(f'hol/skin{s}', c + ax * s * .172, ax * s, .19, 'plaster', (16, 10, 6, 4), dens=1.2)
        B.lathe(f'hol/hoop{s}', [(.192, -.012), (.204, 0), (.192, .012)], c + ax * s * .165, 'iron', (16, 10, 6, 4), axis=ax, cap=False, maxlod=1)
        q = np.cross(ax, Z) * .15
        for t in (-1, 1):
            B.pole(f'hol/tr{s}{t}', c * [1, 1, 0] + ax * [1, 1, 0] * s * .12 + q * t * 1.5, c + ax * s * .12 - q * t * .9 - Z * .13, .020, mat='bark', segs=(6, 4, 3, 3), far=1.3, maxlod=2)
    B.part('stores')
    B.box('hol/crate', (-.70, -.28, .17), (.36, .30, .34), 'boards', rot=.3, w=.09)
    B.box('hol/crate2', (-.68, -.29, .44), (.28, .24, .20), 'boards', rot=-.1, w=.07, maxlod=2)
    B.lathe('hol/cask', [(.115, 0), (.145, .10), (.150, .19), (.145, .28), (.115, .38)], (-.62, .22, 0), 'boards', (12, 8, 5, 4), keep=(0, 2, 4), w=.06)
    for h_ in (.09, .29):
        B.lathe('hol/cb', [(.146, -.013), (.150, 0), (.146, .013)], (-.62, .22, h_), 'iron', (12, 8, 5, 4), cap=False, maxlod=1)
    bale(B, 'hol/sack', (-.36, .62, 0), .5, L=.40, r=.12)
    for i in range(2):          # shields leaning on the stones
        a = -1.75 + 2.9 * i; o = V3(np.cos(a), np.sin(a), 0)
        n_ = unit(o + Z * .45)
        B.lathe(f'hol/sh{i}', [(.225, 0), (.215, .022), (.10, .05), (.004, .062)], o * .60 + Z * .24, 'boards', (16, 10, 6, 4), axis=n_, w=.08, cap=False, keep=(0, 1, 3))
        B.disc(f'hol/shb{i}', o * .60 + Z * .24, -n_, .225, 'wood', (16, 10, 6, 4), dens=.6)
        B.lathe(f'hol/boss{i}', [(.06, .048), (.045, .085), (.004, .10)], o * .60 + Z * .24, 'iron', (9, 6, 4, 3), axis=n_, cap=False, maxlod=2)
    for i in range(3):          # spears stacked against the mast
        a = 1.2 + .35 * i; o = V3(np.cos(a), np.sin(a), 0)
        t = o * .06 + Z * 1.75; b = o * .74
        B.pole(f'hol/sp{i}', b, t, .013, mat='wood', segs=(5, 3, 3, 3), far=1.6, maxlod=2)
        B.lathe(f'hol/st{i}', [(.012, 0), (.026, .04), (.002, .17)], t, 'steel', (4, 4, 3, 3), axis=t - b, cap=False, maxlod=2)


piece('holding', '')(holding)


def hut(B):
    """A smuggler's hut built over the mouth of a secret passage: log walls, thatch, the cellar doors thrown open in front."""
    w, d, h, base = 1.02, .74, 1.12, .20      # half width, half depth, eaves, stone course
    B.part('base'); rock_box(B, 'hut/base', (-w - .06, -d - .06, -.3), (w + .06, d + .06, base), 'stone_wall')
    n = 6; r0 = (h - base) / n / 2
    B.part('walls')
    dx = .30
    if B.lod < 2:
        for i in range(n):
            z = base + r0 * (2 * i + 1)
            for s in (-1, 1):
                B.pole(f'hut/ex{s}{i}', (s * w, -d - .13, z), (s * w, d + .13, z), r0 * 1.08, mat='bark', segs=(9, 5, 3, 3), cap='both')
            B.pole(f'hut/n{i}', (-w - .13, d, z + r0 * .3), (w + .13, d, z + r0 * .3), r0 * 1.08, mat='bark', segs=(9, 5, 3, 3), cap='both')
            for s in (-1, 1):
                B.pole(f'hut/s{s}{i}', (s * (w + .13), -d, z + r0 * .3), (s * dx, -d, z + r0 * .3), r0 * 1.08, mat='bark', segs=(9, 5, 3, 3), cap='both')
        B.box('hut/in', (0, 0, (h + base) / 2), (2 * w - .06, 2 * d - .10, h - base), 'dark', faces='nsew')
    else:
        q = r0 * .9
        B.far_box('hut/wall', (-w - q, -d - q, base - .02), (w + q, d + q, h + .04), 'nsew', .20)
    # doorway
    B.part('door')
    for s in (-1, 1):
        B.beam(f'hut/jamb{s}', (s * (dx - .03), -d - .05, base), (s * (dx - .03), -d - .05, .92), .085, .16, 'wood', up=Y, maxlod=2)
    B.beam('hut/lintel', (-dx - .10, -d - .05, .945), (dx + .10, -d - .05, .945), .17, .07, 'wood', maxlod=2)
    # the door, swung right back against the logs
    B.box('hut/leaf', (-dx - .27, -d - .115, .56), (.48, .035, .70), 'boards', rot=-.04, w=.11, maxlod=2)
    B.box('hut/step', (0, -d - .20, .08), (.62, .28, .16), 'stone_block', nudge=.015)
    # gables and thatch
    ridge, ov, oe = 1.98, .22, .30
    sl = (ridge - h) / d
    B.part('gable')
    for s in (-1, 1):
        x = s * (w + .02)
        P = [(x, -s * d, h - .03), (x, s * d, h - .03), (x, 0, ridge + .03)]
        B.poly(f'hut/gab{s}', P, (s, 0, 0), 'wattle')
    B.part('roof')
    L_ = np.hypot(d + ov, (d + ov) * sl)
    th = .13
    for s in (-1, 1):
        n_ = unit(V3(0, s * sl, 1)); up = unit(V3(0, -s * 1, sl))
        eave = V3(0, s * (d + ov), ridge - (d + ov) * sl)
        hx = w + oe
        ex = X * -s                 # so that ex x up points out
        rr = rng(f'thatch{s}')
        nu, nv = ((22, 12), (10, 6), (3, 2), (1, 1))[B.lod]
        p = B.patch(f'hut/th{s}', 2 * hx, L_, works.plane(eave + n_ * th - ex * hx, ex, up), 'straw', .9)
        B.sheet(p, np.linspace(0, 2 * hx, nu + 1), np.linspace(0, L_, nv + 1), prof=lambda u, v: .035 * np.sin(u * 9 + v * 3) * np.sin(v * 7) * (v < L_ * .97) * (v > .01))
        for e, (o, du, W1) in enumerate(((eave - ex * hx, ex, 2 * hx),)):     # the cut eave
            q = B.patch(f'hut/ev{s}', W1, th, works.plane(o, du, n_), 'stick_ends', .9, stick=.016)
            B.sheet(q, [0, W1], [0, th])
        for e in (-1, 1):           # the cut verges
            o = eave + X * e * hx
            q = B.patch(f'hut/vg{s}{e}', L_, th, works.plane(o, up, n_), 'stick_ends', .8, stick=.016)
            B.sheet(q, [0, L_], [0, th], flip=bool(np.cross(up, n_) @ (X * e) < 0))
        q = B.patch(f'hut/un{s}', 2 * hx, L_, works.plane(eave + ex * hx, -ex, up), 'boards', .5, w=.2)
        B.sheet(q, [0, 2 * hx], [0, L_])
        for i in range(3):          # poles that hold the thatch down
            v = .18 + .33 * i
            c = eave + up * v + n_ * (th + .045)
            B.pole(f'hut/hold{s}{i}', c - X * (hx - .03), c + X * (hx - .03), .017, mat='bark', segs=(6, 4, 3, 3), cap='both', maxlod=1)
    B.lathe('hut/ridge', [(.085, -(w + oe) - .01), (.11, -.6), (.10, 0), (.115, .6), (.085, w + oe + .01)], (0, 0, ridge + .115), 'straw', (10, 7, 4, 4), axis=X, cap='both', keep=(0, 2, 4))
    for i in range(4):
        for s in (-1, 1):
            x = -.96 + .64 * i
            B.pole(f'hut/crx{s}', (x + s * .05, -s * .05, ridge + .30), (x - s * .07, s * .24, ridge - .02), .016, mat='bark', segs=(5, 4, 3, 3), cap='both', maxlod=1)
    # the way down: a stone kerb round a black stair, its two doors thrown back
    B.part('hatch')
    y0, y1, hx = -1.92, -1.16, .37
    for i, (lo, hi) in enumerate((((-hx - .11, y0, -.15), (-hx, y1, .17)), ((hx, y0, -.15), (hx + .11, y1, .17)), ((-hx - .11, y1, -.15), (hx + .11, y1 + .11, .20)))):
        rock_box(B, f'hut/k{i}', lo, hi, 'stone_block', nudge=.012)
    B.quad('hut/hole', (-hx, y0, .012), (1, 0, 0), (0, 1, 0), 2 * hx, y1 - y0, 'dark')
    for i in range(3):          # the first treads, sinking out of the light
        B.box(f'hut/tr{i}', (0, y0 + .09 + .17 * i, .05 - .02 * i), (2 * hx, .16, .10), 'trodden' if i < 2 else 'charred', faces='nsewt', maxlod=2)
    for s in (-1, 1):
        a = V3(s * (hx + .10), 0, .17); u = unit(V3(s * .80, 0, -.17 + .02))
        m = V3(0, (y0 + y1) / 2, 0) + a + u * .20
        B.beam(f'hut/leafd{s}', V3(0, y0 + .02, 0) + a + u * .20 + Z * .03, V3(0, y1 - .02, 0) + a + u * .20 + Z * .03, .40, .035, 'boards', up=unit(np.cross(u, Y) * s))
        for j in (-.22, .22):
            q0 = m + Y * j + Z * .052
            B.beam(f'hut/strap{s}', q0 - u * .19, q0 + u * .17, .035, .010, 'iron', maxlod=1)
    # smuggler's stores and a lantern by the door
    B.part('stores')
    from ember_parts import chochin
    B.beam('hut/arm', (dx + .16, -d - .02, .74), (dx + .16, -d - .42, .80), .035, .035, 'wood', maxlod=2)
    chochin(B, 'hut/lamp', dx + .16, -d - .38, .52, r=.075, h=.20)
    for i, (x, y) in enumerate(((.72, -1.03), (1.02, -1.10), (.90, -1.36))):
        B.lathe(f'hut/cask{i}', [(.105, 0), (.135, .10), (.140, .18), (.135, .26), (.105, .36)], (x, y, 0), 'boards', (12, 8, 5, 4), keep=(0, 2, 4), w=.055, maxlod=3 if i < 2 else 2)
        for j in (.08, .28):
            B.lathe('hut/hoop', [(.134, -.012), (.1385, 0), (.134, .012)], (x, y, j), 'iron', (12, 8, 5, 4), cap=False, maxlod=1)
    B.box('hut/crate', (-.86, -1.10, .16), (.40, .32, .32), 'boards', rot=.2, w=.09)
    bale(B, 'hut/sack', (-.80, -1.42, 0), -.3, L=.38, r=.11)
    log_pile(B, 'hut/logs', (w + .30, .20, 0), .62, np.pi / 2, n=6, r=.062)


piece('hidden-way-hut', '')(hut)


# ============================================================================================== river debris (z = 0 the water, travels along y)
def raft(B):
    r = rng('raft')
    for i in range(5):
        x = -.30 + .15 * i
        e0, e1 = .70 - .07 * r.rand(), .70 - .07 * r.rand()
        B.part(f'log{i}')
        B.pole(f'raf/l{i}', (x, -e0, .012), (x, e1, .012 + .01 * r.rand()), .074, .066, 'bark', segs=(12, 7, 4, 4), far=1.0, cap='both')
    for j, y in enumerate((-.45, 0, .45)):
        B.part(f'bar{j}')
        B.pole(f'raf/b{j}', (-.40, y, .105), (.40, y + .02, .105), .030, .027, 'bark', segs=(8, 5, 3, 3), far=1.1, cap='both')
        for i in range(5):
            if B.lod < 2:
                B.box(f'raf/t{i % 2}{j}', (-.30 + .15 * i, y + .01, .088), (.050, .115, .115), 'rope', rot=.35 * (-1) ** i, faces='nsewt')
    for i in range(4):
        B.part(f'board{i}')
        x = -.20 + .135 * i
        B.beam(f'raf/d{i}', (x, -.40 - .06 * r.rand(), .148), (x + .01, .38 if i != 2 else .10, .148), .122, .024, 'trodden', jag='1' if i == 2 else '')
    B.part('kit')
    B.pole('raf/pole', (.17, -.62, .185), (.08, .62, .172), .016, .013, 'bark', segs=(6, 4, 3, 3), far=1.4, cap='both')
    B.lathe('raf/coil', [(.060, 0), (.105, .012), (.112, .04), (.100, .062), (.060, .05)], (-.16, .22, .160), 'rope', (14, 8, 5, 4), cap=True, keep=(0, 2, 4), maxlod=2)
    B.box('raf/crate', (-.10, -.18, .25), (.24, .20, .18), 'boards', rot=.25, w=.07)


piece('raft', '')(raft)


def wreck(B):
    """A fallen span: two deck beams, the boards still nailed to them, snapped rail posts, the rest torn away."""
    r = rng('wreck')
    for s in (-1, 1):
        B.part(f'beam{s}')
        B.beam(f'wre/b{s}', (s * .21, -.70 + .10 * (s > 0), -.02), (s * .21, .70 - .16 * (s < 0), .015), .11, .13, 'wood', jag='01', caps='01', wear=(0.52, 0.49, 0.45))
    ys = (-.50, -.33, -.17, .0, .30, .46)
    for i, y in enumerate(ys):
        B.part(f'board{i}')
        a, b = -.36 + .10 * (r.rand() - .3) * (i % 2), .37 - .16 * r.rand() * (i % 3 == 1)
        t = .09 * (r.rand() - .5)
        B.beam(f'wre/p{i}', (a, y - t, .088 + .006 * i % .01), (b, y + t, .092), .150, .032, 'trodden', jag='1' if i in (1, 4) else ('0' if i == 3 else ''))
    B.part('loose')
    B.beam('wre/x', (-.34, .02, .118), (.10, .33, .165), .135, .030, 'trodden', jag='0')
    B.beam('wre/post', (.30, -.33, .08), (.40, -.36, .44), .065, .065, 'wood', jag='1', caps='1')
    B.beam('wre/post2', (-.31, .47, .08), (-.34, .52, .27), .065, .065, 'wood', jag='1', caps='1')
    B.beam('wre/rail', (.41, -.42, .30), (.30, .28, .125), .050, .045, 'wood', jag='1', far=1.2)
    t = np.linspace(0, 1, 9)
    pts = np.stack([-.32 + .02 * np.sin(t * 9), .47 - .85 * t, .22 - .13 * np.sin(np.minimum(t * 2, 1) * 1.57) + 0 * t], -1)
    a = np.linspace(0, 2 * np.pi, 6)
    B.sweep('wre/rope', pts, np.stack([np.cos(a), np.sin(a)], -1)[::-1] * .012, 'rope', (5, 3, 3, 3), (10, 5, 3, 2)) if B.lod < 2 else None
    for i, (x, y) in enumerate(((.21, -.52), (.21, .47), (-.21, .0))):
        B.box(f'wre/i{i}', (x, y, .113), (.15, .045, .014), 'iron', faces='nsewt', maxlod=1)


piece('bridge-wreck', '')(wreck)

if __name__ == '__main__':
    a = [x for x in sys.argv[1:] if not x.startswith('--')]
    for k in a[1:] or MINE:
        make(k, a[0], 'ember', '--nobake' not in sys.argv)
