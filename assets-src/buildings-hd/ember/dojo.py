"""Ember Clans: the Dojo (4 x 4), where Yari and Yumi Ashigaru are drilled. Realistic model, every state.

    python dojo.py OUT_DIR [--size 4096] [--quick]

States: stage1 foundation, stage2 frame, stage3 nearly done, final, damaged, and `pieces` (the damaged building
cut into falling parts; swap it in for `damaged` at the moment of death, nothing moves until the parts do)."""
import json, os, sys, time
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ember_parts import *      # noqa: F401,F403
from ember_parts import V3, rotx, roty, rotz
from kit.core import Atlas, write_glb
from kit.materials import noise
from kit.parts import Builder, HipRoof, Z, rng, ridge_cap, stone_base, unit

BASE, TOP = 0.5, 2.0
X, Y = 1.6, 1.25                     # wall lines
DOOR = 1.5                           # clear opening between the door posts is 1.43 as before, 1.24 tall
ROOF = HipRoof(3.95, 3.15, 1.1, 1.95, .75)
SIDES = dict(S=(V3(-X, -Y, 0), V3(1, 0, 0), V3(0, -1, 0), 2 * X, 4), E=(V3(X, -Y, 0), V3(0, 1, 0), V3(1, 0, 0), 2 * Y, 3),
             N=(V3(X, Y, 0), V3(-1, 0, 0), V3(0, 1, 0), 2 * X, 4), W=(V3(-X, Y, 0), V3(0, -1, 0), V3(-1, 0, 0), 2 * Y, 3))
KIND = dict(S=('bars', 'door', 'door', 'bars'), E=('win', 'plain', 'win'), N=('win', 'plain', 'plain', 'win'), W=('win', 'plain', 'win'))
POST = .16

# ------------------------------------------------------------------ battle damage
BURN = [(1.12, -.78, 2.2, 1.55), (-1.02, .75, 2.25, 1.3), (1.62, -.80, 1.7, .95), (1.2, -1.25, 1.75, .6), (-1.1, 1.25, 1.7, .7)]
ROOF_HOLES = [(1.08, -.74, .60), (-.98, .72, .46), (-.75, -1.25, .17), (.35, .9, .15)]
WALL_HOLES = [(1.62, -.80, 1.50, .33), (1.25, -1.25, 1.62, .20), (-1.62, .82, 1.45, .26), (-1.1, 1.25, 1.5, .30), (.5, 1.25, 1.35, .22)]


def roof_gap(P, grow=0.0):
    """True inside a hole in the roof."""
    x, y = P[..., 0], P[..., 1]
    n = (noise(x + 7, y + 3, 4.5, 3, 11) - .5) * .42
    return np.any([np.hypot(x - a, y - b) + n < r + grow for a, b, r in ROOF_HOLES], axis=0)


def tile_gone(u, v, P):
    r = np.random.RandomState(4).rand(4096)
    k = (np.floor(P[..., 0] / .15).astype(int) * 61 + np.floor(P[..., 1] / .15).astype(int) * 17) % 4096
    near = roof_gap(P, .22)
    return ~(roof_gap(P) | (near & (r[k] < .38)) | (roof_gap(P, .42) & (r[k] < .06)))


def wall_ok(grow):
    def f(u, v, P):
        n = (noise(P[..., 0] * 1.0 + P[..., 1], P[..., 2], 6, 3, 5) - .5) * .30
        return ~np.any([np.sqrt(((P - [a, b, c]) ** 2).sum(-1)) + n < r + grow for a, b, c, r in WALL_HOLES], axis=0)
    return f


class Dojo:
    def __init__(s, atlas, state, lod):
        s.B = Builder(atlas, 'damaged' if state == 'pieces' else state, lod, 'building')
        s.state, s.lod = state, lod
        s.hurt, s.cut = state in ('damaged', 'pieces'), state == 'pieces'
        s.n = {'stage1': 1, 'stage2': 2, 'stage3': 3}.get(state, 4)
        if s.hurt:
            s.B.par = dict(burn=BURN)
        s.far = lod >= 2 and not s.cut     # walls become painted sheets
        s.build()

    # a part that shows the damage gets its own paint; anything else shares the finished building's
    def skin(s, on=True):
        s.B.prefix = 'D:' if s.hurt and on else ''
        return s.B

    def node(s, name):
        s.B.node = name if s.cut else 'building'

    def build(s):
        s.node('static_base'); s.base()
        if s.n == 1:
            return s.site1()
        s.frame()
        if s.n >= 3:
            s.walls()
        s.roof()
        if s.n in (2, 3):
            s.site23()
        if s.n == 4:
            s.porch(); s.dressing()
        if s.hurt:
            s.node('static_debris'); s.debris()

    # ---------------------------------------------------------------- stone
    def base(s):
        B = s.skin(False)
        lod = s.lod
        if s.n == 1:
            H = np.hypot(BASE, .1)
            cut = lambda pl: (lambda u, v, P: v < H * (.42 + .20 * noise(u + ord(pl), 0 * u, 1.6, 2, 3) + (.25 if pl == 'N' else 0)))
            from kit.materials import stone_field
            stone_base(B, 'base', 3.7, 3.1, BASE, .1, part=(lambda u, v, P: v < H * (.36 + .42 * noise(P[..., 0] * 1.0 + 5, P[..., 1] * 1.0, 1.3, 2, 3))) if lod < 2 else (lambda u, v, P: v < 0))
            z = .24
            B.quad('core/top', (-1.72, -1.42, z), (1, 0, 0), (0, 1, 0), 3.44, 2.84, 'earth', *((14, 12) if lod < 2 else (3, 3) if lod == 2 else (1, 1)), dens=.8)
            if lod >= 2:       # the low wall itself, as a plain block
                for k, (n, d, L, off) in dict(s=((0, -1, 0), (1, 0, 0), 3.7, 1.53), n=((0, 1, 0), (-1, 0, 0), 3.7, 1.53), e=((1, 0, 0), (0, 1, 0), 3.1, 1.83), w=((-1, 0, 0), (0, -1, 0), 3.1, 1.83)).items():
                    B.sheet(B.patch(f'base/{k.upper()}', L, .51, lambda u, v, n=V3(*n), d=V3(*d), L=L, off=off: n * (off - .42 * v)[..., None] + (u - L / 2)[..., None] * d + v[..., None] * Z, 'stone_wall'), [0, L], [0, .25])
            s.corners(1)
            return
        stone_base(B, 'base', 3.7, 3.1, BASE, .1)
        B.quad('floor/pave', (-1.72, -1.42, BASE), (1, 0, 0), (0, 1, 0), 3.44, 2.84, 'paving', dens=.55, sx=.5, sy=.45)
        s.corners(3)
        # kerb of dressed slabs
        r = rng('kerb')
        for pl, L, ex, n, off in (('S', 3.52, V3(1, 0, 0), V3(0, -1, 0), 1.43), ('E', 2.92, V3(0, 1, 0), V3(1, 0, 0), 1.73), ('N', 3.52, V3(-1, 0, 0), V3(0, 1, 0), 1.43), ('W', 2.92, V3(0, -1, 0), V3(-1, 0, 0), 1.73)):
            a = np.arctan2(ex[1], ex[0])
            if lod >= 2:
                if lod == 2:
                    B.box(f'kerb/far{pl}', n * off + Z * (BASE - .015), (L, .22, .11), 'stone_block', rot=a, faces='st', dens=.35)
                continue
            k = int(round(L / .44))
            c = np.r_[0, np.sort((np.arange(1, k) + (r.rand(k - 1) - .5) * .45) / k), 1] * L - L / 2
            for i in range(k):
                w = c[i + 1] - c[i] - .008
                q = r.rand(3)
                if s.hurt and pl == 'S' and i == k - 2:
                    continue
                B.box(f'kerb/{pl}{i}', n * (off + .008 * q[0]) + ex * (c[i] + c[i + 1]) / 2 + Z * (BASE - .02 + .012 * q[1]), (w, .23, .11), 'stone_block', rot=a + (q[2] - .5) * .02, faces='sntew' if s.hurt else 'sntew', nudge=.012)
        # steps: three treads, each of worn slabs
        for k in range(3):
            z1, y0, w = BASE * (3 - k) / 3, -1.45 - .17 * (k + .5), 1.9 + .1 * k
            if lod >= 2:
                B.box(f'step/far{k}', (0, y0, (z1 - .2) / 2), (w, .17, z1 + .2), 'stone_block', faces='stew' if lod == 2 else 'st', dens=.4)
                continue
            c = np.array([-w / 2, -w / 2 + w * (.30 + .06 * k), w * (.18 - .07 * k), w / 2])
            for i in range(3):
                B.box(f'step/{k}{i}', ((c[i] + c[i + 1]) / 2, y0 + .004 * (i % 2), z1 / 2 - .1), (c[i + 1] - c[i] - .006, .17, z1 + .2), 'stone_block', faces='st' + ('w' if i == 0 else '') + ('e' if i == 2 else ''), nudge=.01, tread=i == 1)

    def corners(s, n):
        """Long and short cornerstones."""
        if s.lod > 1:
            return
        B = s.B
        for q, (sx, sy) in enumerate(((1, -1), (1, 1), (-1, 1), (-1, -1))):
            for k in range(n):
                z = .075 + k * .155
                t = .1 * z / BASE
                lx, ly = (.42, .23) if (k + q) % 2 else (.23, .42)
                B.box(f'quoin/{q}{k}', (sx * (1.862 - t - lx / 2), sy * (1.562 - t - ly / 2), z - (.05 if k == 0 else 0)), (lx, ly, .148 + (.1 if k == 0 else 0)), 'stone_block', faces=('e' if sx > 0 else 'w') + ('n' if sy > 0 else 's') + 't' + ('w' if sx > 0 else 'e') + ('s' if sy > 0 else 'n'), nudge=.022)

    # ---------------------------------------------------------------- timber
    def frame(s):
        B = s.skin()
        far, lod_ = s.far and s.n >= 3, s.lod
        for pl, (o, ex, n, L, nb) in SIDES.items():
            for i in range(nb):
                if pl == 'S' and i == 2:
                    continue
                if (far or s.cut and lod_ == 3) and i:
                    continue
                p = o + ex * L * i / nb
                s.node(f'post_{pl}{i}')
                B.beam(f'post/{pl}{i}', p + Z * (BASE - .01), p + Z * TOP, POST, POST, 'wood', caps='', up=n, dens=1.0)
                if s.lod == 0:
                    B.box(f'foot/{pl}{i}', p + Z * (BASE + .03), (.27, .27, .09), 'stone_block', faces='nsewt', dens=.7, nudge=.02)
            if far:
                continue
            q = o + n * .02
            s.node(f'beam_{pl}')
            B.beam(f'head/{pl}', q - ex * .12 + Z * 1.90, q + ex * (L + .12) + Z * 1.90, .15, .15, 'wood', faces='+-ud' if s.n == 2 or s.hurt else '+-d', caps='01' if s.lod < 2 else '')
            spans = [(0, L)] if pl != 'S' else [(0, L / 2 - DOOR / 2), (L / 2 + DOOR / 2, L)]
            for j, (a, b) in enumerate(spans):
                s.node(f'rail_{pl}{j}')
                if not (s.cut and s.lod == 3):
                    B.beam(f'sill/{pl}{j}', q + ex * a + Z * (BASE + .07), q + ex * b + Z * (BASE + .07), .14, .12, 'wood', caps='', faces='+-ud' if s.n == 2 else '+-u')
                B.beam(f'mid/{pl}{j}', q + ex * a + Z * 1.05, q + ex * b + Z * 1.05, .13, .085, 'wood', caps='', faces='+-ud')
            if pl == 'S':
                s.node('beam_S')
                B.beam('lintel', V3(-.75, -Y - .02, 1.79), V3(.75, -Y - .02, 1.79), .15, .10, 'lacquer', caps='')

    def bay(s, pl, i):
        o, ex, n, L, nb = SIDES[pl]
        a, b = L * i / nb + POST / 2, L * (i + 1) / nb - POST / 2
        if pl == 'S' and i == 1 or pl == 'S' and i == 2:
            return None
        return o + ex * a, ex, n, b - a

    def walls(s):
        B = s.skin()
        lod = s.lod
        s.node('static_base')
        s.skin(False).quad('floor/boards', (-1.54, -1.19, BASE + .03), (1, 0, 0), (0, 1, 0), 3.08, 2.38, 'plank_old', dens=.4, along='u') if lod < 3 else None
        s.skin()
        if s.far:
            for pl, (o, ex, n, L, nb) in SIDES.items():
                W = L + POST
                B.quad(f'far{s.n}/{pl}', o - ex * POST / 2 + n * .085 + Z * (BASE + .0), ex, Z, W, TOP - BASE, 'impostor', dens=.55, start=.27 if pl == 'S' else .12)
            for q in 'SENW':      # inner faces, seen through roof holes
                s.inner(q)
            return
        for pl in SIDES:
            for i in range(SIDES[pl][4]):
                bay = s.bay(pl, i)
                if bay is None:
                    continue
                o, ex, n, W = bay
                kind = KIND[pl][i]
                up, low = f'wall_{pl}{i}_upper', f'wall_{pl}{i}_lower'
                # weatherboards below
                s.node(low)
                p = B.patch(f'boards/{pl}{i}', W, .40, plane_(o + n * .045 + Z * .62, ex), 'plank_old', 1.0, w=.105)
                q = plane_(o + Z * .62, ex)(*np.meshgrid(np.linspace(0, W, 9), np.linspace(0, 1.2, 9)))
                grid = s.hurt and lod < 2 and not wall_ok(.12)(None, None, q).all()
                m = wall_ok(-.02) if s.hurt else None
                B.sheet(p, np.linspace(0, W, ((13, 5)[lod] if grid else 1) + 1), np.linspace(0, .40, ((4, 2)[lod] if grid else 1) + 1), mask=m if grid else None, skirt=.03 if s.hurt else 0, jitter=.7 if grid else 0)
                # plaster above, on a core of bamboo and mud
                s.node(up)
                H = .74
                p = B.patch(f'plaster/{pl}{i}', W, H, plane_(o + n * .022 + Z * 1.09, ex), 'plaster', 1.0)
                g = (12, 12) if grid and lod == 0 else (5, 5) if grid else (1, 1)
                B.sheet(p, np.linspace(0, W, g[0] + 1), np.linspace(0, H, g[1] + 1), mask=wall_ok(.05) if grid else None, skirt=.02 if grid else 0, jitter=.9 if grid else 0)
                if grid and ~wall_ok(.12)(*_probe(p)).all():
                    p = B.patch(f'lath/{pl}{i}', W, H, plane_(o + n * .004 + Z * 1.09, ex), 'lath', .8)
                    B.sheet(p, np.linspace(0, W, g[0] + 1), np.linspace(0, H, g[1] + 1), mask=wall_ok(-.10), skirt=.035, jitter=.8)
                if s.cut and lod == 3:
                    continue
                if kind == 'win':
                    s.window(f'{pl}{i}', o + ex * W / 2 + n * .022 + Z * 1.44, ex, n, .50, .50)
                elif kind == 'bars':
                    s.window(f'{pl}{i}', o + ex * W / 2 + n * .022 + Z * 1.42, ex, n, .56, .54, bars=6)
        for pl in SIDES:
            s.node(f'beam_{pl}')
            s.inner(pl)

    def inner(s, pl):
        B = s.B
        if s.lod == 3:
            return
        o, ex, n, L, nb = SIDES[pl]
        n = V3(*n)
        spans = [(0, L)] if pl != 'S' else [(0, L / 2 - .72), (L / 2 + .72, L)]
        for j, (a, b) in enumerate(spans):
            W = b - a
            p = B.patch(f'inner/{pl}{j}', W, 1.45, plane_(o + ex * b - n * .05 + Z * BASE, -ex), 'plaster', .45)
            cuts = np.linspace(0, W, nb + 1) if pl != 'S' else np.array([0, W])
            for q in range(len(cuts) - 1):        # bay by bay: only a holed bay needs a fine grid
                bay = nb - 1 - q if pl != 'S' else (0, 3)[j]
                if not s.hurt:
                    if q == 0:
                        B.sheet(p, [0, W], [0, 1.45])
                    continue
                grid = s.lod < 2 and not wall_ok(0)(*_probe(p, cuts[q], cuts[q + 1])).all()
                us = np.linspace(cuts[q], cuts[q + 1], ((8, 5)[s.lod] if grid else 1) + 1)
                for part, lo, hi in (('lower', 0, .58), ('upper', .58, 1.45)):
                    if s.cut:
                        s.node(f'wall_{pl}{bay}_{part}')
                    B.sheet(p, us, np.linspace(lo, hi, ((3, 2)[s.lod] + (4, 3)[s.lod] * (lo > 0) if grid else 1) + 1), mask=wall_ok(-.10) if grid else None)
        if pl == 'N' and s.lod < 2 and s.n == 4:      # lamplit screens at the back of the hall, seen through the door
            for k in (-1, 1):
                q = V3(k * .42, Y - .062, BASE + .06)
                B.quad(f'screen/{k}', q + V3(-.38, 0, 0) , V3(1, 0, 0), Z, .76, 1.15, 'shoji', dens=.6, nx=4, ny=6, glow=.0 if s.hurt else .8)

    def window(s, key, c, ex, n, w, h, bars=0):
        B, lod = s.B, s.lod
        glow = 0.0 if s.hurt else 1.0
        grid = s.hurt and lod < 2
        d = .012 if bars else .018
        if s.n == 3:        # no paper yet
            B.quad(f'win/{key}/open', c - ex * w / 2 - Z * h / 2 + n * d, ex, Z, w, h, 'dark', dens=.2)
        else:
            s.paper(key, c, ex, n, w, h, d, glow, grid)
        t = .045
        for nm, a, b in (('b', c - ex * (w / 2 + t) - Z * h / 2, c + ex * (w / 2 + t) - Z * h / 2), ('t', c - ex * (w / 2 + t) + Z * h / 2, c + ex * (w / 2 + t) + Z * h / 2),
                         ('l', c - ex * w / 2 - Z * h / 2, c - ex * w / 2 + Z * h / 2), ('r', c + ex * w / 2 - Z * h / 2, c + ex * w / 2 + Z * h / 2)):
            if nm == 't' and s.hurt and key == 'E0':
                continue
            B.beam(f'win/{key}/{nm}', a + n * .03, b + n * .03, .055, t, 'wood', up=Z if nm in 'bt' else ex, caps='01' if nm in 'bt' else '', faces='+-ud', maxlod=1)
        for i in range(bars):
            x = (i + .5) / bars * w - w / 2
            if s.hurt and key == 'S3' and i in (2, 3):
                B.beam(f'win/{key}/{i}', c + ex * x + n * .035 - Z * h / 2, c + ex * x + n * .035 - Z * (h * .18 - .1 * (i - 2)), .03, .03, 'wood', up=n, caps='1', jag='1')
                continue
            B.beam(f'win/{key}/{i}', c + ex * x + n * .035 - Z * h / 2, c + ex * x + n * .035 + Z * h / 2, .03, .03, 'wood', up=n, caps='', maxlod=1)

    def paper(s, key, c, ex, n, w, h, d, glow, grid):
        B, lod = s.B, s.lod
        p = B.patch(f'win/{key}', w, h, plane_(c - ex * w / 2 - Z * h / 2 + n * d, ex), 'shoji', 1.1, nx=4, ny=4, glow=glow)
        g = (7 if lod == 0 else 3) if grid else 1
        torn = (lambda u, v, P: wall_ok(.03)(u, v, P) & (noise(u + s_(key), v, 7, 2, 9) < .60)) if grid else None
        B.sheet(p, np.linspace(0, w, g + 1), np.linspace(0, h, g + 1), mask=torn)
        if grid and wall_ok(0)(*_probe(p)).all():      # elsewhere the hole shows the hall
            B.quad(f'win/{key}/void', c - ex * w / 2 - Z * h / 2 + n * .004, ex, Z, w, h, 'dark', dens=.2)

    # ---------------------------------------------------------------- roof
    def slab(s, pl):
        """Collapse groups of a roof plane: ragged blocks that follow the tile courses."""
        if not s.cut:
            return None
        W, S = ROOF.L[pl], ROOF.S[pl]
        nx = 5 if pl in 'SN' else 3

        def g(u, v, P):
            # measured in world space so that tiles, boards and soffit agree
            a = (P[..., 0] if pl in 'SN' else P[..., 1]) + W / 2
            t = 1 - np.abs(P[..., 1]) / (ROOF.d / 2) if pl in 'SN' else (ROOF.w / 2 - np.abs(P[..., 0])) / ROOF.runx
            jj = (t + .10 * np.sin(np.floor(a / .30) * 2.1) > .48).astype(int)
            ii = np.clip(np.floor((a + .16 * np.sin(np.floor(t * 9) * 1.9 + jj)) / W * nx), 0, nx - 1).astype(int)
            f = np.vectorize(lambda i, j: f'roof_{pl}{i}{"ab"[j]}', otypes=[object])
            return f(ii, jj) if np.size(ii) else np.zeros(np.shape(ii), object)
        return g

    def roof(s):
        B = s.skin()
        lod, n = s.lod, s.n
        if n == 2 or (n == 3 and lod < 2) or s.hurt:
            s.rafters()
        if n == 2:
            return
        for pl in 'SENW':
            g = s.slab(pl)
            s.node(f'roof_{pl}')
            if n == 3:
                # tiles are going on from the left of the front; bare boards elsewhere
                if pl == 'S':
                    ROOF.tiles(B, pl, mask=lambda u, v, P: (P[..., 0] < .55 - .30 * np.floor(v / .4) + .15 * np.sin(np.floor(v / .2) * 2.3)), broken=True)
                ROOF.under(B, pl, mat='plank_new', key='deck', lift=(-.02, -.02, -.09, -.17)[lod], flip=False, nu=(8, 5, 2, 1), dens=.6, along='u')
            else:
                if lod < 3 or not s.hurt:
                    ROOF.tiles(B, pl, mask=tile_gone if s.hurt else None, group=g, broken=s.hurt)
                else:
                    ROOF.tiles(B, pl)
            # boards above and below share one grid, so a hole goes through both and no back shows
            g2 = dict(nu=(13, 8, 4, 1), nv=(8, 5, 4, 1)) if s.hurt else dict(nu=(14, 6, 2, 1), nv=(4, 4, 4, 1))
            if s.hurt and lod < 3:
                ring = (.62, .7, 9)[lod]
                ROOF.under(B, pl, mat='plank_old', key='deck', lift=-.012 if lod < 2 else -.09, flip=False,
                           mask=lambda u, v, P: roof_gap(P, ring) & ~roof_gap(P, -.11), group=g, skirt=.02 if lod < 2 else 0, dens=.5, **g2)
            if lod < 3:
                ROOF.under(B, pl, group=g, mask=(lambda u, v, P: ~roof_gap(P, -.11)) if s.hurt else None, **g2)
            if lod < 3 or n == 3:
                ROOF.fascia(B, pl, group=g)
            if lod == 0 and not s.hurt or lod == 0 and s.hurt:       # rafter tails under the eaves
                W = ROOF.L[pl]
                for i, x in enumerate(np.arange(-W / 2 + .22, W / 2 - .2, .26)):
                    q = ROOF.rafter(x, pl, z=-.115, t0=.03, t1=.24)
                    if g is not None:
                        s.node(g(np.array([0.]), np.array([.1]), q[:1])[0])
                    B.beam(f'tail/{i % 6}', q[0], q[2], .055, .07, 'wood', caps='0', faces='+-d', dens=.8)
        if n == 3:
            return
        if s.hurt and lod == 3:      # farthest level: the two great holes as black patches on a whole roof
            s.node('roof_S')
            for i, (x, y, r) in enumerate(ROOF_HOLES[:2]):
                e = .05
                z = lambda a, b: float(ROOF.z_at(np.array(a), np.array(b)))
                nn = V3(z(x - e, y) - z(x + e, y), z(x, y - e) - z(x, y + e), 2 * e)
                B.disc(f'hole/{i}', V3(x, y, z(x, y) + .07), nn, r, 'charred', segs=(6, 6, 6, 6), dens=.4)
        # ridges
        s.node('ridge_main')
        r, z = ROOF.rx, ROOF.z0 + ROOF.h
        xs = np.linspace(-r - .07, r + .07, 9)
        main = np.stack([xs, 0 * xs, z - .015 + .05 * np.abs(xs / r) ** 3], -1)
        ridge_cap(B, 'ridge/main', main, .17, .20)
        for i, (sx, sy) in enumerate(((1, -1), (1, 1), (-1, 1), (-1, -1))):
            s.node(f'ridge_hip{i}')
            pts = ROOF.hip_pts(sx, sy, z=.0)
            if s.hurt and i in (0, 2) and lod < 3:       # broken away over the holes
                a = pts[:4] if i == 0 else pts[:5]
                b = pts[-3:]
                ridge_cap(B, f'ridge/hip{i}a', a, .11, .125, nv=(4, 2, 2, 1))
                ridge_cap(B, f'ridge/hip{i}b', b, .11, .125, nv=(2, 2, 1, 1))
            else:
                ridge_cap(B, f'ridge/hip{i}', pts, .11, .125)
            tip = pts[0]
            d = unit(pts[0] - pts[1])
            if lod < 2:      # demon-tile block and gilded cap at the corner
                B.box(f'ridge/end{i}', tip + d * .02 + Z * .055, (.13, .075, .17), 'ridge', rot=np.arctan2(d[1], d[0]) + np.pi / 2, dens=1.0)
                B.lathe(f'ridge/tip{i}', [(.02, 0), (.052, .02), (.056, .05), (.03, .085), (.004, .10)], tip + d * .05 + Z * .05, 'bronze', (8, 6, 3, 3), axis=unit(d * V3(1, 1, .2)), cap=False)
        for sx in (-1, 1):
            c = (sx * (r - .03), 0, z + .19)
            if lod < 2:
                s.node('ridge_main')
                B.box(f'ridge/oni{sx}', (sx * (r + .10), 0, z + .10), (.07, .24, .30), 'tile_block', dens=1.0)
            if s.hurt and sx > 0:
                continue
            s.node('fish_l' if sx < 0 else 'fish_r')
            shachi(B, f'fish/{sx}', c, sx)
        for sx in (-1, 1):
            s.node(f'gable_{"w" if sx < 0 else "e"}')
            side_gable(B, f'gable/{sx}', sx, .92, 1.74, .50, 2.17, .50)

    def rafters(s):
        B, lod, n = s.B, s.lod, s.n
        mat = 'raw_wood' if n in (2, 3) else 'wood'
        z = -.125
        def bent(key, q, w, h, jag='', m=mat):
            if lod >= 2 or np.linalg.norm(q[2] - q[0]) < .5:
                B.beam(key, q[0], q[2], w, h, m, caps='0' if lod < 2 else '', jag=jag if lod < 2 else '')
            else:
                B.beam(key + 'a', q[0], q[1], w, h, m, caps='0')
                B.beam(key + 'b', q[1], q[2], w, h, m, caps='1' if '1' in jag else '', jag=jag)
        for pl in 'SENW':
            W = ROOF.L[pl]
            st = .33 if lod < 2 else .5 if lod == 2 else .8
            xs = np.arange(-W / 2 + .30, W / 2 - .25, .33)
            for i, x in enumerate(xs):
                if lod == 2 and i % 2 or lod == 3 and i % 3 != 1:
                    continue
                q = ROOF.rafter(x, pl, z)
                if np.linalg.norm(q[2] - q[0]) < .3:
                    continue
                s.node(f'rafter_{pl}{i}')
                if s.hurt:
                    if lod > 2:
                        continue
                    P = ROOF.func(pl)(np.full(9, x + W / 2), np.linspace(.1, .9, 9) * ROOF.S[pl])
                    if not roof_gap(P, .05).any():
                        continue
                    brk = rng(f'{pl}{i}').rand() < .45
                    if brk:
                        q = ROOF.rafter(x, pl, z, t1=.40 + .2 * rng(f'b{pl}{i}').rand())
                    bent(f'rafter/{pl}{i}', q, .07, .09, '1' if brk else '', 'charred')
                else:
                    bent(f'rafter/{pl}{i}', q, .065, .085)
        s.node('rafter_ridge')
        if not s.hurt or lod < 2:
            B.beam('ridgepole', (-ROOF.rx - .05, 0, ROOF.z0 + ROOF.h - .13), (ROOF.rx + .05, 0, ROOF.z0 + ROOF.h - .13), .10, .13, mat, dens=.8)
        if n == 2 or (s.hurt and lod < 2):
            for i, (sx, sy) in enumerate(((1, -1), (1, 1), (-1, 1), (-1, -1))):
                s.node(f'rafter_hip{i}')
                h = ROOF.hip_pts(sx, sy, 3, .01, .99, z - .01)
                if s.hurt and i in (1, 3):
                    continue
                bent(f'hipraft/{i}', h, .09, .11, '', 'charred' if s.hurt else mat)
            s.node('rafter_ties')
            for i, x in enumerate((-.75, .75)):
                B.beam(f'tie/{i}', (x, -Y, 1.93), (x, Y, 1.93), .12, .13, mat, caps='01' if n == 2 and lod < 2 else '', dens=.6)
                B.beam(f'king/{i}', (x, 0, 1.98), (x, 0, 2.90), .10, .10, mat, caps='', dens=.6)
        if n == 2 and lod < 3:       # purlins, still open to the sky
            for pl in 'SN':
                sg = -1 if pl == 'S' else 1
                for j, t in enumerate((.02, .5)):
                    hw = ROOF.w / 2 - t * ROOF.runx
                    zz = float(ROOF.height(np.array(t), np.array(0.0))) - .19 + .0
                    B.beam(f'purlin/{pl}{j}', (-hw * .9, sg * ROOF.d / 2 * (1 - t), zz), (hw * .9, sg * ROOF.d / 2 * (1 - t), zz), .06, .06, mat, dens=.6)

    # ---------------------------------------------------------------- front
    def porch(s):
        B = s.skin()
        y, x = -1.52, .66
        lod = s.lod
        for sx in (-1, 1):
            s.node('porch_post_' + ('l' if sx < 0 else 'r'))
            B.beam(f'porch/post{sx}', (sx * x, y, BASE - .02), (sx * x, y, 1.80), .125, .125, 'lacquer', caps='')
            if lod < 2:
                B.box(f'porch/foot{sx}', (sx * x, y, BASE + .03), (.20, .20, .09), 'stone_block', nudge=.012)
                B.box(f'porch/shoe{sx}', (sx * x, y, BASE + .12), (.137, .137, .09), 'bronze', faces='nsew')
                B.beam(f'porch/arm{sx}', (sx * x, y, 1.70), (sx * x, -Y, 1.70), .09, .12, 'lacquer', caps='')
                B.box(f'porch/bracket{sx}', (sx * x, y, 1.80), (.24, .15, .07), 'lacquer', faces='nsewb')
        s.node('porch_roof')
        B.beam('porch/beam', (-.86, y, 1.715), (.86, y, 1.715), .12, .145, 'lacquer', caps='01' if lod < 2 else '')
        if lod < 2:
            for sx in (-1, 1):
                B.box(f'porch/cap{sx}', (sx * .865, y, 1.715), (.03, .132, .157), 'bronze', faces='nsewtb')
        gone = (lambda u, v, P: ~((P[..., 0] > .42) & (P[..., 1] < -1.38 + .1 * np.sin(P[..., 0] * 30)))) if s.hurt and lod < 3 else None
        curved_porch(B, 'porch/roof', 0, -1.74, -.86, .90, 1.80, .50, mask=gone, broken=s.hurt)
        s.node('noren')
        # five-part curtain across the doorway
        n, W, H = 5, 1.42, .56
        w = W / n
        if s.far:
            return
        B.pole('noren/rod', (-.72, -1.355, 1.70), (.72, -1.355, 1.70), .014, mat='wood', segs=(6, 4, 3, 3), maxlod=1)
        for i in range(n):
            x0 = -W / 2 + i * w

            def f(u, v, x0=x0, i=i):
                d = (H - v) / H
                return np.stack([x0 + .006 + u * .97 + .006 * np.sin(v * 9 + i), -1.355 - .012 + .022 * d * np.sin(u / w * 6.28 + i * 1.7) + .03 * d * d * np.sin(i * 2.3 + 1), 1.70 - H + v], -1)
            m = None
            if s.hurt:
                if i == 3:
                    continue
                cut = (.10, .30, .06, 0, .36)[i]
                m = lambda u, v, P, cut=cut, i=i: v > cut + .10 * np.sin(u * 55 + i * 2)
            B.cloth(f'noren/{i}', w, H, f, (6, 3, 1, 1), (6, 3, 1, 1), mask=m, crests=[(w / 2, H * .5, .095)])

    def dressing(s):
        B = s.skin()
        lod, h = s.lod, s.hurt
        s.node('props_rack_l'); s.skin(False); rack(B, 'rack/l', -1.18, -1.40, BASE, 'yari')
        if not h:
            rack(B, 'rack/r', 1.18, -1.40, BASE, 'bow')
        s.skin()
        s.node('banner_w'); wall_banner(B, 'wallbanner/w', (-X - .10, 0, 1.80), (-1, 0, 0), .58, .95, mask=(lambda u, v, P: v > .12 + .10 * np.sin(u * 31)) if h and lod < 2 else None) if not s.far else None
        if not h and not s.far:
            wall_banner(B, 'wallbanner/e', (X + .10, 0, 1.80), (1, 0, 0), .58, .95)
        s.node('nobori_l'); s.skin(False)
        nobori(B, 'nobori/l', -1.82, -1.82, side=1)
        s.node('nobori_r')
        if h:
            s.skin(); nobori(B, 'nobori/r', 1.82, -1.82, side=-1, broken=True); s.skin(False)
        else:
            nobori(B, 'nobori/r', 1.82, -1.82, side=-1)
        s.node('dummy_l'); straw_man(B, 'dummy/l', -1.36, -1.80)
        s.node('dummy_r')
        if h:
            straw_man(B, 'dummy/r', .82, -1.74, .14, rotz(-1.35) @ rotx(-1.45) @ rotz(.6), False)
        else:
            straw_man(B, 'dummy/r', 1.36, -1.80)
        s.node('static_base')
        for sx in (-1, 1):
            stone_lantern(B, f'lantern/{sx}', sx * .98, -1.88 + .0, 0)
        if lod < 3:
            s.node('lantern_l'); chochin(B, 'chochin/l', -.90, -1.52, 1.50)
            if not h:
                chochin(B, 'chochin/r', .90, -1.52, 1.50)

    # ---------------------------------------------------------------- sites and ruins
    def site1(s):
        B = s.skin(False)
        z = .24
        r = rng('stakes')
        pts = [(-1.97, -1.97), (-.7, -1.97), (.7, -1.97), (1.97, -1.97), (1.97, 0), (1.97, 1.97), (0, 1.97), (-1.97, 1.97), (-1.97, 0)]
        for i, (x, y) in enumerate(pts):
            B.beam(f'stake/{i}', (x, y, -.12), (x + .02 * r.rand(), y, .42), .04, .04, 'raw_wood', dens=.7, caps='1', far=1.6)
            if s.lod < 2:
                a, b = V3(x, y, .36), V3(*pts[(i + 1) % len(pts)], .36)
                m = (a + b) / 2 - Z * .05
                pr = np.array([(-1, 0), (0, 1), (1, 0), (0, -1), (-1, 0)]) * .009
                B.sweep(f'stake/r{i % 3}', [a, m, b], pr, 'rope', (None, None, 2, 2), (2, 2, 1, 1), dens=.6)
        # first post footings, laid out on the wall lines
        for pl, (o, ex, n, L, nb) in SIDES.items():
            for i in range(nb):
                p = o + ex * L * i / nb
                if s.lod < 3:
                    B.box(f'foot/{pl}{i}', p + Z * (z + .02), (.27, .27, .09), 'stone_block', faces='nsewt', dens=.7, nudge=.02)
        log_pile(B, 'site/logs', (-.85, .35, z), 1.55, 1.45, 6, .08)
        plank_pile(B, 'site/planks', (.75, -.45, z), 1.35, .15, 8)
        stone_pile(B, 'site/stones', (1.05, .72, z), 9, .25)
        stone_pile(B, 'site/stones2', (-1.52, -1.72, 0), 5, .22)
        sawhorse(B, 'site/horse', (-.35, -.85, z), .35)
        for i, (x, y, a, k) in enumerate(((.05, .95, .1, 0), (.12, .68, .0, 0), (.08, .82, .05, 1))):
            bale(B, f'site/bale{i}', (x, y, z + k * .22), a)
        B.pole('site/pole', (.2, .1, z - .1), (.24, .12, 1.75), .03, .024, 'bark', far=1.5)
        B.cloth('site/flag', .30, .42, lambda u, v: np.stack([.25 + u, .11 + .03 * np.sin(u * 14 + v * 4) * u / .3, 1.28 + v - .06 * u], -1), (6, 3, 1, 1), (4, 2, 1, 1), crests=[(.15, .21, .11)])

    def site23(s):
        B = s.skin(False)
        scaffold(B, 'scaf', (-2.08, 2.08), (-1.80, 1.80))
        log_pile(B, 'site/logs', (-1.55, 1.80, 0) if s.n == 2 else (-1.5, 1.84, 0), 1.0, .05, 4 if s.n == 2 else 2, .07)
        if s.n == 2:
            stone_pile(B, 'site/stones2', (1.35, 1.80, 0), 5, .20)
            sawhorse(B, 'site/horse', (-1.40, -1.86, 0), .1)
        else:
            plank_pile(B, 'site/planks', (.9, 1.84, 0), .95, .03, 4)
            for i in range(3):
                tile_stack(B, f'site/tiles{i}', (-1.55 + .02 * i, -1.86 + 0 * i, .0 + .215 * i), 0, 5 - i)
            tile_stack(B, 'site/tilesR', (-.55, -1.0, ROOF.z_at(-.55, -1.0) + .06), 0, 3) if False else None

    def debris(s):
        B = s.skin(False)
        clear = lambda o: abs(o[0]) < .72 and o[1] < -1.2      # keep the way out open
        # troops walk right up to the edge of the 4 x 4 plot, so nothing lies beyond it
        out = lambda o: abs(o[0]) > 1.89 or abs(o[1]) > 1.89
        shards(B, 'deb/a', (1.45, -1.72, 0), 30, .5, avoid=lambda o: out(o) or clear(o) or (abs(o[0]) < 1.86 and abs(o[1]) < 1.56))
        shards(B, 'deb/b', (1.90, -.7, 0), 22, .4, avoid=lambda o: out(o) or abs(o[0]) < 1.84)
        shards(B, 'deb/c', (-1.90, .8, 0), 16, .4, avoid=lambda o: out(o) or abs(o[0]) < 1.84)
        shards(B, 'deb/d', (.95, -.7, BASE + .03), 14, .5)
        shards(B, 'deb/e', (-.9, .7, BASE + .03), 10, .4)
        shards(B, 'deb/f', (-1.0, 1.75, 0), 10, .4, avoid=lambda o: out(o) or abs(o[1]) < 1.58)
        if s.lod < 3:
            B.beam('deb/b0', (1.90, -1.45, .03), (1.70, -.55, .92), .085, .095, 'charred', jag='01')
            B.beam('deb/b1', (1.18, -1.80, .045), (1.80, -1.55, .06), .08, .09, 'charred', jag='01')
            B.beam('deb/b2', (.55, -.95, .56), (1.35, .1, 1.35), .08, .09, 'charred', jag='1')
            B.beam('deb/b4', (1.90, -1.62, 1.975), (1.90, -.40, 1.965), .24, .03, 'charred', jag='1')      # a roof board still hanging on at the torn corner
            B.beam('deb/b5', (1.93, .30, 2.035), (1.93, 1.62, 2.055), .20, .03, 'wood')
            B.beam('deb/b3', (-1.93, .5, .04), (-1.92, 1.2, .05), .075, .085, 'wood', jag='01')
        if s.lod < 2:
            shachi(B, 'fish/1', (1.54, -1.44, .14), 1, .85, rotz(.6) @ rotx(1.45))


def plane_(o, ex):
    from kit.core import plane
    return plane(o, ex, Z)


def _probe(p, a=0, b=None):
    U, V = np.meshgrid(np.linspace(a, p.W if b is None else b, 12), np.linspace(0, p.H, 12))
    return U, V, p.P(U, V)


def s_(k):
    return (ord(k[0]) * 7 + ord(k[1])) % 50


STATES = ['final', 'damaged', 'stage3', 'stage2', 'stage1', 'pieces']
# collapse pieces must cost less than the standing building, so their levels start one step down
LEVELS = {st: (0, 1, 2, 3) for st in STATES} | dict(pieces=(1, 2, 3, 3))


def make(out, size=4096, only=None, tag='dojo'):
    from kit.bake import bake
    t0 = time.time()
    at = Atlas(size)
    M = {}
    for lod in range(4):
        for st in STATES:
            if lod not in LEVELS[st]:
                continue
            M[st, lod] = Dojo(at, st, lod).B.mesh
    print('patches', len(at.patches), 'density', round(at.pack(), 1), 'texels/m', round(time.time() - t0, 1), 's')
    tris = {}
    os.makedirs(out, exist_ok=True)
    tex = {k: f'{k}.png' for k in ('albedo', 'normal', 'orm', 'emissive')}
    for (st, lod), m in M.items():
        nm = tag if st == 'final' else f'{tag}_{st}'
        for k in range(4):
            if LEVELS[st][k] == lod:
                tris.setdefault(st, []).append(m.triangles())
                write_glb(f'{out}/{nm}_lod{k}.glb', m, at, tex, nm, pivots=st == 'pieces')
    for k, v in tris.items():
        print(k, v, f'{len(M["pieces", 1].nodes)} nodes' if k == 'pieces' else '')
    json.dump(tris, open(f'{out}/triangles.json', 'w'), indent=1)
    if '--nobake' not in sys.argv:
        bake(at, {st: M[st, 0] for st in STATES if st != 'pieces'}, out)
        print('baked', round(time.time() - t0, 1), 's')
    return at, M


if __name__ == '__main__':
    a = sys.argv
    make(a[1], int(a[a.index('--size') + 1]) if '--size' in a else 4096)
