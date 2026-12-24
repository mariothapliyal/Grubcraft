"""Bridges, dams, siege ramps, stakes and barricades (Ember's, and the shapes for the other factions).

    python works.py OUT_DIR [bridge weir earth-ramp stakes barricade] [--theme ember] [--nobake]

Every piece keeps the size, place and name the game's own code lays it by (bridge_kit.rs, dam_kit.rs, ramp_kit.rs):
1 unit = 1 tile, z = 0 the plane the game draws, a tile runs along y (the game's +z is -y here), one-sided pieces have
their outer side on +x. Walkway tops: bridge .28, dam 1.00, ramp .30, and nothing stands above them inside the lane."""
import json, os, sys, time
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ember_parts import *      # noqa: F401,F403
from ember_parts import V3, rotx, roty, rotz
from themes import THEMES
import kit.faction_materials  # noqa: F401
from kit.core import Atlas, plane, write_glb
from kit.materials import noise, stone_field
from kit.parts import Builder, Z, rng, unit

SIZE = {'bridge': 4096, 'weir': 4096, 'earth-ramp': 4096, 'stakes': 1024, 'barricade': 2048}
KITS = {k: {} for k in SIZE}


def piece(kit, name, **kw):
    def deco(f):
        KITS[kit][name] = (f, kw)
        return f
    return deco


# ---------------------------------------------------------------------------------------------- small parts
class W(Builder):
    capfar, cloth_gap = True, .0004
    cut = False         # collapse pieces: every part its own node

    def part(s, name):
        s.node = name if s.cut else 'model'
        return s

    def poly(s, key, pts, n, mat, dens=1.0, tris=None):
        """A flat convex polygon (pts counter-clockwise seen from n)."""
        pts, n = np.asarray(pts, float), unit(n)
        du = unit(np.cross(Z if abs(n[2]) < .9 else V3(0, 1, 0), n)); dv = np.cross(n, du)
        a, b = pts @ du, pts @ dv
        o = n * (pts[0] @ n) + du * a.min() + dv * b.min()
        p = s.patch(key, np.ptp(a), np.ptp(b), plane(o, du, dv), mat, dens)
        s.mesh.add(s.node, p, a - a.min(), b - b.min(), tris or [(0, i, i + 1) for i in range(1, len(pts) - 1)])

    def far_box(s, key, lo, hi, faces='tnsew', start=.12, dens=.6):
        """The farthest level: a box with the closest level painted on it."""
        lo, hi = np.asarray(lo, float), np.asarray(hi, float)
        F = dict(s=((0, -1, 0), (1, 0, 0)), n=((0, 1, 0), (-1, 0, 0)), e=((1, 0, 0), (0, 1, 0)), w=((-1, 0, 0), (0, -1, 0)), t=((0, 0, 1), (1, 0, 0)), b=((0, 0, -1), (-1, 0, 0)))
        c, h = (lo + hi) / 2, (hi - lo) / 2
        for f in faces:
            n, du = V3(*F[f][0]), V3(*F[f][1]); dv = np.cross(n, du)
            w, H = 2 * abs(du @ h), 2 * abs(dv @ h)
            p = s.patch(f'{key}/far{f}', w, H, plane(c + n * abs(n @ h) - du * w / 2 - dv * H / 2, du, dv), 'impostor', dens, start=start)
            s.mesh.add(s.node, p, [0, w, w, 0], [0, 0, H, H], [(0, 1, 2), (0, 2, 3)])


def plank(B, key, a, b, w, th, mat='trodden', jag='', r=.007):
    """A worn board lying flat from a to b (top face at their height), with rounded edges close by."""
    a, b = V3(*a), V3(*b)
    if B.lod > 0 or jag:
        return B.beam(key, a - Z * th / 2, b - Z * th / 2, w, th, mat, jag=jag, caps='01')
    c = np.array([(-w / 2 + r, 0), (w / 2 - r, 0), (w / 2, -r), (w / 2, -th + r), (w / 2 - r, -th), (-w / 2 + r, -th), (-w / 2, -th + r), (-w / 2, -r), (-w / 2 + r, 0)])
    q = rng(key)
    n = 5
    pts = a + (b - a) * np.linspace(0, 1, n)[:, None]
    pts[1:-1, 2] -= .0035 * q.rand(n - 2)
    # the same four faces as the plain board, so that every level shares the paint
    l = unit(b - a); L = np.linalg.norm(b - a)
    side = np.cross(l, Z)
    for f, (nn, wid, tag) in enumerate(((-side, th, '+'), (Z, w, 'u'), (side, th, '-'), (-Z, w, 'd'))):
        du = np.cross(l, nn)
        off = w / 2 if tag in '+-' else th / 2
        o = a - Z * th / 2 + nn * off - du * wid / 2
        p = B.patch(f'{key}/{tag}', wid, L, plane(o, du, l), mat)
        us = np.array([0, r, wid - r, wid]); vs = np.linspace(0, L, n)
        dip = a[2] + (b[2] - a[2]) * vs / L - pts[:, 2]
        U, V = np.meshgrid(us, vs)
        d = -np.where((U < r / 2) | (U > wid - r / 2), r * .55, 0)[..., None] * nn - np.repeat(dip[:, None], 4, 1)[..., None] * Z
        i = np.arange(U.size).reshape(U.shape)
        t = np.concatenate([np.stack([i[:-1, :-1], i[:-1, 1:], i[1:, 1:]], -1).reshape(-1, 3), np.stack([i[:-1, :-1], i[1:, 1:], i[1:, :-1]], -1).reshape(-1, 3)])
        if tag == 'd':
            t = t[[k for k in range(len(t)) if True]]
        B.mesh.add(B.node, p, U, V, t, disp=d.reshape(-1, 3))
    for e, sg in ((a, -1), (b, 1)):
        n_ = l * sg; du = np.cross(Z, n_)
        p = B.patch(f'{key}/c{int(sg > 0)}', w, th, plane(e - Z * th - du * w / 2, du, Z), mat, .6)
        B.mesh.add(B.node, p, [0, w, w, 0], [0, 0, th, th], [(0, 1, 2), (0, 2, 3)])


def lash(B, key, c, axis, r, h=.035, n=3):
    """Turns of rope round a pole."""
    if B.lod > 1:
        return
    axis = unit(axis)
    prof = [(r, 0), (r + .012, h * .25), (r + .012, h * .75), (r, h)] if B.lod == 0 else [(r + .004, 0), (r + .012, h * .5), (r + .004, h)]
    prof = [(r, 0), (r + .012, h * .25), (r + .012, h * .75), (r, h)]
    B.lathe(key, prof, V3(*c) - axis * h / 2, 'rope', (9, 5, 3, 3), axis=axis, cap=False, dens=1.2)


def pennant(B, key, c, W=.17, H=.20, ny=(1, 0, 0), far=True):
    """A scrap of team cloth hanging from its top edge at c, facing ny."""
    if B.lod == 3 and not far:
        return
    c = V3(*c); n = V3(*ny); ex = np.cross(Z, n)
    B.cloth(key, W, H, lambda u, v: c + u[..., None] * ex + (v - H)[..., None] * Z + (.010 * np.sin(u * 30 + v * 9) * (1 - v / H) + .004)[..., None] * n,
            (4, 2, 1, 1), (4, 2, 1, 1), crests=[(W / 2, H * .5, min(W, H) * .32)])
    B.pole(key + '/rod', c - ex * .012 + n * .006, c + ex * (W + .012) + n * .006, .010, mat='bark', segs=(6, 4, 3, 3), far=1.0, cap='both')


def rock_box(B, key, lo, hi, mat='stone_block', faces='tnsew', nudge=.02, **k):
    lo, hi = V3(*lo), V3(*hi)
    B.box(key, (lo + hi) / 2, hi - lo, mat, faces=faces, nudge=nudge, **k)


def masonry(B, key, W, H, f, sx=.34, sy=.22, mat='wet_stone', grid=((16, 26), (7, 10), (1, 2), (1, 1)), us=None, vs=None, mask=None, bulge=1.0, dens=1.0):
    """A face of fitted stones; the closest levels have them in relief, dying away at the rim so that faces meet."""
    p = B.patch(key, W, H, f, mat, dens, sx=sx, sy=sy)
    nu, nv = grid[B.lod]
    us = np.linspace(0, W, nu + 1) if us is None else np.unique(np.r_[np.linspace(0, W, nu + 1), us])
    vs = np.linspace(0, H, nv + 1) if vs is None else np.unique(np.r_[np.linspace(0, H, nv + 1), vs])

    def prof(u, v):
        e = np.clip(np.minimum(np.minimum(u, W - u), np.minimum(v, H - v)) / .04, 0, 1)
        return (stone_field(p, u, v)[0] - .02) * e * .75 * bulge
    B.sheet(p, us, vs, prof if B.lod < 2 else None, mask=mask)


# ============================================================================================== bridge
DECK, UNDER, RX, RAIL = .28, .10, .56, .70
DEPTH = dict(short=.6, mid=1.1, tall=1.7)


def deck(B, kind, half=False):
    r = rng('deck' + kind)
    ws = dict(b=[.17, .12, .15, .13, .16, .14, .13], c=[.125] * 8).get(kind, [1 / 7] * 7)
    th, gap = .07, .010
    if B.lod == 3 and not half:
        B.part('deck').far_box(f'deck/{kind}', (-.5, -.5, DECK - th), (.5, .5, DECK), 'tnsewb' if kind in ('broken', 'burnt') else 'tnsew')
        return
    y = -.5
    K = f'deck/{kind}'
    for i, w in enumerate(ws):
        yc = y + w / 2; y += w
        z = DECK - .003 * r.rand(); x0, x1 = -.5 + .008 * r.rand(), .5 - .008 * r.rand()
        mat = 'trodden'
        B.part(f'plank{i}')
        if half and i >= 4:
            continue
        q = lambda n, a, b, dz0=0., dz1=0., jag='', m=None: plank(B, f'{K}/{n}', (a, yc, z + dz0), (b, yc, z + dz1), w - gap, th, m or mat, jag)
        if kind == 'b' and i in (1, 4):
            x1 -= .04; z -= .004
        if kind == 'c' and i in (2, 5):      # a mended board: new wood butted against the old
            q(f'{i}n', x0, .1, m='raw_wood'); q(f'{i}o', .108, x1); continue
        if kind == 'broken':
            if i == 2:
                q('2l', x0, -.30, jag='1'); continue
            if i == 3:
                q('3l', x0, -.02, 0, -.02, jag='1'); q('3r', .33, x1, jag='0'); continue
            if i == 4:
                q('4l', x0, .02, jag='1'); q('4r', .10, x1 - .02, -.24, -.005, jag='0'); continue
        if kind == 'burnt':
            mat = 'charred'
            if i == 1:
                q('1l', x0, -.18, 0, -.03, jag='1'); continue
            if i == 5:
                q('5r', .22, x1, -.02, 0, jag='0'); continue
            if i == 3:
                q('3l', x0, .12, jag='1'); q('3r', .20, x1, -.17, -.01, jag='0'); continue
            if i == 6:
                x0 += .14; q('6', x0, x1, jag='0'); continue
        q(str(i), x0, x1)


def stringer(B, x=0., k='stringer'):
    B.part(k + str(x))
    B.beam(k, (x, -.5, .155), (x, .5, .155), .12, .11, 'wood', caps='01')
    if B.lod < 2:
        for i, y in enumerate((-.42, .42)):
            B.box(f'{k}/wrap{i}', (x, y, .155), (.136, .045, .126), 'rope', faces='ewtbns', dens=.9)
        if B.lod == 0:
            for i, y in enumerate((-.2, .14)):
                for s in (-1, 1):
                    B.disc(f'{k}/bolt{s}', (x + s * .0615, y, .155), (s, 0, 0), .018, 'iron', (6, 4, 3, 3))


def rail_post(B, y=0., k='post', cloth=True):
    B.part(f'{k}{y}')
    B.pole(k, (RX, y, .04), (RX, y, RAIL + .08), .06, .055, 'wood', segs=(10, 6, 4, 3), far=1.1, cap='both')
    if B.lod < 3:
        B.lathe(k + '/cap', [(.066, 0), (.074, .008), (.074, .032), (.05, .04), (.03, .062), (.008, .078)], (RX, y, RAIL + .075), 'iron', (9, 6, 4, 3), cap=False, keep=(0, 2, 5))
    for i, z in enumerate((.15, .205, .46, .665)):
        lash(B, f'{k}/l{i % 2}', (RX, y, z), Z, .058)
    if cloth:
        lash(B, f'{k}/l2', (RX, y, .60), Z, .058, .05)
        pennant(B, k + '/cloth', (RX + .070, y + .01, .60), .16, .22)


def kerb_log(B):
    B.pole('kerb', (RX - .01, -.5, .31), (RX - .01, .5, .31), .045, mat='bark', segs=(8, 5, 4, 3), far=1.0, cap='both')


def rail(B):
    B.part('rail')
    B.beam('rail/top', (RX, -.5, RAIL - .035), (RX, .5, RAIL - .035), .07, .07, 'wood', caps='01')
    B.beam('rail/mid', (RX, -.5, .47), (RX, .5, .47), .05, .05, 'wood', caps='01', faces='+-ud')
    if B.lod < 2:
        for i, y in enumerate((-.25, .25)):
            B.pole(f'rail/bal{i}', (RX, y, .30), (RX, y, RAIL - .06), .022, mat='bark', segs=(6, 4, 3, 3), cap=False)
    kerb_log(B)


def rope_rail(B):
    B.part('ropes')
    y = np.linspace(-.5, .5, 9)
    pr = np.stack([np.cos(np.linspace(np.pi, -np.pi, 7)), np.sin(np.linspace(np.pi, -np.pi, 7))], -1) * .016
    for i, (z, sag) in enumerate(((RAIL - .03, .045), (.45, .04))):
        k = 1.5 if B.lod > 1 else 1
        B.sweep(f'rope/{i}', np.stack([0 * y + RX + .02, y, z - sag * (1 - (2 * y) ** 2)], -1), pr, 'rope', (6, 4, 3, 3), (8, 4, 2, 2), dens=1.2, ends=True, scale=np.full(9, k))
    B.lod < 3 and pennant(B, 'rope/tag', (RX + .045, -.06, RAIL - .075), .12, .17)
    kerb_log(B)


def lantern_post(B):
    H = RAIL + .52
    B.part('lantern')
    B.pole('lamp', (RX, 0, .04), (RX, 0, H), .066, .056, 'wood', segs=(10, 6, 4, 3), far=1.1, cap='both')
    B.beam('lamp/arm', (RX - .05, 0, H - .06), (RX + .34, 0, H - .05), .045, .05, 'wood', caps='01')
    if B.lod < 3:
        B.beam('lamp/brace', (RX, 0, H - .34), (RX + .18, 0, H - .07), .035, .04, 'wood', caps='')
        B.lathe('lamp/cap', [(.072, 0), (.082, .008), (.08, .036), (.055, .045), (.03, .07), (.008, .09)], (RX, 0, H - .005), 'iron', (9, 6, 4, 3), cap=False, keep=(0, 2, 5))
    for i, z in enumerate((.15, .205, .46, .665, H - .02)):
        lash(B, f'lamp/l{i % 2}', (RX, 0, z), Z, .063 if z < 1 else .058)
    chochin(B, 'lamp/lantern', RX + .29, 0, H - .27, .075, .2)
    if B.lod >= 1:
        B.pole('lamp/hook', (RX + .29, 0, H - .18), (RX + .29, 0, H - .06), .008, mat='iron', segs=(3, 3, 3, 3), far=1.0) if B.lod == 1 else None
    elif B.lod == 0:
        B.pole('lamp/hook', (RX + .29, 0, H - .18), (RX + .29, 0, H - .06), .008, mat='iron', segs=(4, 3, 3, 3))
    lash(B, 'lamp/l2', (RX, 0, .88), Z, .062, .05)
    pennant(B, 'lamp/cloth', (RX + .074, .01, .88), .17, .24)


def timber_pier(B, level, H):
    """Trestle: cap beam, splayed legs, ledgers; level 2 doubles the legs and braces them."""
    k, lod = .13, B.lod
    ly = lambda z: .075 + k * (.02 - z)
    xs = (0.,) if level == 1 else (-.25, .25)
    N = f'pier{level}/{H}'
    B.part('cap')
    B.beam(f'{N}/cap', (-.5, 0, .05), (.5, 0, .05), .22, .10, 'wood', caps='01')
    for i, x in enumerate(xs):
        for s in (-1, 1):
            B.part(f'leg{i}{s}')
            B.pole(f'{N}/leg{i}{s}', (x, s * ly(-H), -H), (x, s * .07, .02), .075, .062, 'wet_pole', segs=(9, 6, 4, 3), far=1.05, cap='both')
    zs = [z for z in (-.30, -.85, -1.4) if z > -H + .2]
    for j, z in enumerate(zs):
        for s in (-1, 1):
            B.part(f'ledger{j}{s}')
            if lod < 3 or j == 0:
                B.beam(f'{N}/led{j}{s}', (-.5, s * (ly(z) + .075), z), (.5, s * (ly(z) + .075), z), .045, .075, 'wet_wood', caps='01', far=1.2)
            for i, x in enumerate(xs):
                lash(B, f'{N}/lash', (x, s * ly(z), z), V3(0, -s * k, 1), .072, .07)
    for i, x in enumerate(xs):
        for s in (-1, 1):
            lash(B, f'{N}/lash2', (x, s * ly(-.03), -.03), V3(0, -s * k, 1), .066, .05)
    if level == 2:
        B.part('brace')
        if lod < 2:
            for i, x in enumerate(xs):
                for j, z in enumerate(zs[:2]):
                    h = ly(z - .06) + .06
                    B.beam(f'{N}/tie{i}{j}', (x + .085, -h, z - .06), (x + .085, h, z - .06), .05, .06, 'wet_wood')
                B.box(f'{N}/strap{i}', (x, 0, .05), (.04, .235, .112), 'iron', faces='nsewtb')
        lv = [-.05] + zs + [-H + .12]
        for j, (a, b) in enumerate(zip(lv, lv[1:])):
            if lod == 3 and j or lod == 2 and j > 1:
                break
            for s in (-1, 1):
                p = lambda x, z, o: (x, s * (ly(z) + o), z)
                B.beam(f'{N}/x{j}{s}a', p(-.25, b, .118), p(.25, a, .118), .04, .045, 'wet_wood', up=(0, s, 0), far=1.25)
                if lod < 3:
                    B.beam(f'{N}/x{j}{s}b', p(-.25, a, .158), p(.25, b, .158), .04, .045, 'wet_wood', up=(0, s, 0), far=1.25)


def stone_pier(B, H):
    T, N = .03, f'pier3/{H}'
    B.part('stone')
    h = T + H
    G = ((10, max(6, int(14 * h))), (5, max(3, int(5 * h))), (1, 1), (1, 1))
    for s in (-1, 1):
        masonry(B, f'{N}/f{s}', 1., h, lambda u, v, s=s: np.stack([s * (.5 - u), 0 * u + s * (.40 - .07 * v / h), -H + v], -1), grid=G, sx=.27, sy=.17)
        e = [(s * .5, -s * .40, -H), (s * .5, s * .40, -H), (s * .5, s * .33, T), (s * .5, -s * .33, T)]
        B.poly(f'{N}/e{s}', e, (s, 0, 0), 'wet_stone', .8)
    r = rng(N)
    if B.lod < 2:
        for i, (a, b) in enumerate(((-.5, -.18), (-.18, .2), (.2, .5))):
            rock_box(B, f'{N}/cope{i}', (a + .003, -.365, .005), (b - .003, .365, .052), 'stone_block', 'tnsewb', .008)
    else:
        rock_box(B, f'{N}/copef', (-.5, -.365, .005), (.5, .365, .052), 'stone_block', 'tns')
    B.part('cap')
    B.beam(f'{N}/cap', (-.5, 0, .075), (.5, 0, .075), .24, .05, 'wood', caps='01', faces='+-u')
    if B.lod < 2:
        for i, x in enumerate((-.25, .25)):
            B.box(f'{N}/strap{i}', (x, 0, .076), (.04, .256, .056), 'iron')


def cutwater(B, H):
    T, N = .03, f'prow/{H}'
    B.part('prow')
    h = T + H

    def ring(z):
        i = .07 * (z + H) / h; q = .40 - i
        return np.stack([np.stack([x + 0 * i, y], -1) for x, y in ((0 * i, -q), (.30 - i * .5, -q * .82), (.62 - i * 1.4, 0 * i), (.30 - i * .5, q * .82), (0 * i, q))])
    for j in range(4):
        L = np.linalg.norm(ring(np.array(-H))[j + 1] - ring(np.array(-H))[j])

        def f(u, v, j=j, L=L):
            z = -H + v; R = ring(z); t = (u / L)[..., None]
            return np.concatenate([R[j] * (1 - t) + R[j + 1] * t, z[..., None]], -1)
        masonry(B, f'{N}/{j}', L, h, f, sx=.24, sy=.17, grid=((5, max(6, int(14 * h))), (3, max(3, int(5 * h))), (1, 1), (1, 1)))
    R0, R1 = ring(np.array(-H)), ring(np.array(T))
    B.poly(f'{N}/back', [(0, R0[4][1], -H), (0, R0[0][1], -H), (0, R1[0][1], T), (0, R1[4][1], T)], (-1, 0, 0), 'wet_stone', .5)
    a, b = ring(np.array(.005)) * [1.04, 1.03], ring(np.array(.005)) * [1.04, 1.03]
    top = [(x, y, .055) for x, y in b]
    B.poly(f'{N}/back2', [(0, .345, .0), (0, -.345, .0), (0, -.345, .055), (0, .345, .055)], (-1, 0, 0), 'stone_block', .5)
    B.poly(f'{N}/top', top, Z, 'stone_block')
    for j in range(4):
        if B.lod < 3:
            q = [(*a[j], .005), (*a[j + 1], .005), top[j + 1], top[j]]
            n = np.cross(V3(*q[1]) - q[0], Z)
            B.poly(f'{N}/rim{j}', q, n, 'stone_block')
    if B.lod < 2:
        B.box(f'{N}/cramp', (.30, 0, .058), (.24, .035, .012), 'iron', faces='tnsew')


def abutment(B):
    """A log crib let into the bank: alternate layers, ends flush so that cribs run on across the deck."""
    r = .09
    if B.lod == 3:
        return B.part('crib').far_box('crib', (-.5, -.5, -.53), (.5, .5, .10), 'nsewt', .2)
    for li, z in enumerate((.01, -.14, -.29, -.44)):
        for i, o in enumerate((-.33, 0., .33)):
            if li >= 1 and i == 1 and B.lod == 2:
                continue
            B.part(f'log{li}{i}')
            a, b = (V3(-.5, o, z), V3(.5, o, z)) if li % 2 == 0 else (V3(o, -.5, z), V3(o, .5, z))
            B.pole(f'crib/{li}{i}', a, b, r, r * .97, 'wet_pole' if li > 1 else 'bark', segs=(9, 6, 4, 3), far=1.0, cap='both')
    B.part('fill').quad('crib/fill', (-.46, -.46, -.06), (1, 0, 0), (0, 1, 0), .92, .92, 'earth', dens=.6)
    for i, x in enumerate((-.33, .33)):
        for y in (-.33, .33):
            lash(B, 'crib/tie', (x, y + .085, .01), (1, 0, 0), .092, .05)


def B_(f, *a, **k):
    return lambda B: f(B, *a, **k)


for n_, k_ in (('deck-a', 'a'), ('deck-b', 'b'), ('deck-c', 'c'), ('deck-broken', 'broken'), ('deck-burnt', 'burnt')):
    piece('bridge', n_)(B_(deck, k_))
piece('bridge', 'stringer')(stringer)
piece('bridge', 'rail-post')(rail_post)
piece('bridge', 'rail')(rail)
piece('bridge', 'rail-rope')(rope_rail)
piece('bridge', 'lantern-post')(lantern_post)
piece('bridge', 'abutment')(abutment)
for n_, H_ in DEPTH.items():
    piece('bridge', f'pier-l1-{n_}')(B_(timber_pier, 1, H_))
    piece('bridge', f'pier-l2-{n_}')(B_(timber_pier, 2, H_))
    piece('bridge', f'pier-l3-{n_}')(B_(stone_pier, H_))
    piece('bridge', f'cutwater-{n_}')(B_(cutwater, H_))


def bridge_lane(B, n=4):
    """One whole lane, for the look of the building itself and its three stages going up."""
    timber_pier(B, 1, .6)
    if n == 1:
        for i, (x, y) in enumerate(((-.45, -.45), (.45, -.45), (.45, .45), (-.45, .45))):
            B.pole(f'site/s{i}', (x, y, -.5), (x, y, .30), .032, .026, 'bark', segs=(6, 4, 3, 3), cap=True)
        return
    for x in (-.3, .3):
        stringer(B, x)
    if n == 2:
        for i in range(2):
            plank(B, f'site/p{i}', (-.32 + .0 * i, -.1 + .17 * i, .25), (.34, -.1 + .17 * i, .25), .15, .035, 'raw_wood')
        return
    deck(B, 'a', half=n == 3)
    if n == 3:
        rail_post(B, 0., cloth=False)
        return
    rail(B); rail_post(B, 0.)


for n_ in (1, 2, 3):
    piece('bridge', f'stage{n_}')(B_(bridge_lane, n_))
piece('bridge', '')(bridge_lane)
piece('bridge', 'pieces', cut=True)(bridge_lane)


# ============================================================================================== weir
TOP, XO, BOT = 1.0, .70, -1.5


def flags(B, x0, x1, hurt=False, half=False, k='flag'):
    """The walkway: worn slabs with their joints; the top is level at 1.00."""
    B.part('flags')
    if B.lod >= 2:
        return B.far_box(f'{k}{int(hurt)}{int(half)}', (x0, -.5, TOP - .1), (x1, .5, TOP), 't', .1, .8)
    B.quad(f'{k}/bed', (x0, -.5, TOP - .045), (1, 0, 0), (0, 1, 0), x1 - x0, 1, 'packed_earth', dens=.7)
    i = 0
    for r, (y0, y1, cuts) in enumerate(((-.5, -.17, (-.5, -.08, .5)), (-.17, .16, (-.5, -.22, .24, .5)), (.16, .5, (-.5, .06, .5)))):
        for a, b in zip(cuts, cuts[1:]):
            i += 1
            if hurt and i in (2, 4, 5) or half and r == 2:
                continue
            z = TOP - .006 * (i * 7 % 3) / 2
            rock_box(B, f'{k}/{i}', (a + .004, y0 + .004, TOP - .07), (b - .004, y1 - .004, z), 'stone_block', 'tnsew', .005, tread=i in (3, 4))


def body(B, x0, x1, ztop, faces='ew', hole=False):
    """The dam under a lane: x0..x1 wide, from the bed up."""
    H = ztop - BOT
    B.part('body')
    for tag, x, s in (('e', x1, 1), ('w', x0, -1)):
        if tag not in faces:
            continue
        out = abs(x) > .6
        mask = (lambda u, v, P: ~((np.abs(u - .5) < .24) & (P[..., 2] > -.22) & (P[..., 2] < .62))) if hole and s > 0 else None
        masonry(B, f'body/{tag}{x:.2f}{ztop:.2f}{int(hole)}', 1., H, lambda u, v, x=x, s=s: np.stack([0 * u + x, s * (u - .5), BOT + v], -1),
                grid=((14, 30), (7, 13), (1, 1), (1, 1)) if out else ((6, 10), (2, 4), (1, 1), (1, 1)), us=(.26, .74) if hole and s > 0 else None,
                vs=(-.22 - BOT, .62 - BOT) if hole and s > 0 else None, mask=mask, dens=1.0 if out else .5)
    for s in (-1, 1):       # the ends, seen only where the dam stops or breaks
        B.poly(f'body/y{s}{x0:.1f}{x1:.1f}{ztop:.2f}', [(-s * x0 if s > 0 else x0, 0, 0)] * 0 + ([(x0, -.5, BOT), (x1, -.5, BOT), (x1, -.5, ztop), (x0, -.5, ztop)] if s < 0 else [(x1, .5, BOT), (x0, .5, BOT), (x0, .5, ztop), (x1, .5, ztop)]), (0, s, 0), 'wet_stone', .6)


def parapet(B, s=1, hurt=False):
    """Stone kerb, squared posts and a roped rail outside the lane: x .52 to .71."""
    Rz = 1 if s > 0 else -1
    q = lambda x, y, z: V3(Rz * x, Rz * y, z)
    K = f'par{s}{int(hurt)}'
    B.part(f'kerb{s}')
    a, b = sorted((s * .5, s * XO))
    B.quad(f'{K}/ledge', (a, -.5, TOP - .012), (1, 0, 0), (0, 1, 0), XO - .5, 1, 'stone_block')
    for i, (y0, y1) in enumerate(((-.5, -.19), (-.19, .17), (.17, .5))):
        if hurt and i == 2:
            continue
        lo, hi = q(.52, y0 + .003, 0), q(.708, y1 - .003, 0)
        rock_box(B, f'{K}/k{i}', (min(lo[0], hi[0]), min(lo[1], hi[1]), TOP - .05), (max(lo[0], hi[0]), max(lo[1], hi[1]), TOP + .10), 'stone_block', 'tnsew', .010)
    X = .61
    B.part(f'rail{s}')
    B.beam(f'{K}/post', q(X, 0, TOP - .02), q(X, 0, TOP + .50), .10, .10, 'wood', up=(0, 1, 0), caps='1')
    j = '1' if hurt else ''
    e = .12 if hurt else .5
    B.beam(f'{K}/top', q(X, -.5, TOP + .41), q(X, e, TOP + .41 - (.02 if hurt else 0)), .06, .06, 'wood', caps='01', jag=j, far=1.2)
    if B.lod < 3:
        B.beam(f'{K}/mid', q(X, -.5, TOP + .235), q(X, .06 if hurt else .5, TOP + .235), .05, .045, 'wood', caps='01', jag=j, far=1.1)
    if B.lod < 2:
        for i, y in enumerate((-.25, .25)):
            if not (hurt and i):
                B.pole(f'{K}/bal{i}', q(X, y, TOP + .09), q(X, y, TOP + .39), .021, mat='bark', segs=(6, 4, 3, 3), cap=False)
        B.lathe(f'{K}/cap', [(.074, 0), (.076, .03), (.055, .04), (.024, .05), (.034, .075), (.022, .10), (.004, .115)], q(X, 0, TOP + .495), 'bronze', (8, 5, 3, 3), cap=False)
        for i, z in enumerate((.17, .33)):
            B.box(f'{K}/lash{i}', q(X, 0, TOP + z), (.116, .116, .04), 'rope', faces='nsewt')
    pennant(B, f'{K}/cloth', q(X + .064, -.055, TOP + .47), .11, .30, (s, 0, 0))


def up_face(B):
    """Battered foot and buttresses at the joints, on the reservoir side."""
    H = TOP - .16 - BOT
    B.part('batter')
    bx = lambda v: XO + .30 * (1 - v / H) ** 1.5
    masonry(B, 'up/face', 1., H, lambda u, v: np.stack([bx(np.clip(v, 0, H)), u - .5, BOT + v], -1), sx=.36, sy=.24, grid=((14, 30), (7, 12), (1, 3), (1, 2)))
    zs = (-1.5, -1.05, -.62, -.22, .16, .50, .80)
    for sy in (-1, 1):
        for i, (a, b) in enumerate(zip(zs, zs[1:])):
            if B.lod >= 2 and i % 2:
                continue
            if B.lod >= 2:
                b = zs[i + 2]
            w = .15 if i % 2 == 0 else .10
            x = bx(a - BOT) + (.14 if a < .4 else .10)
            y0, y1 = sorted((sy * .5, sy * (.5 - w)))
            rock_box(B, f'up/b{sy}{i}{"f" if B.lod > 1 else ""}' if B.lod < 2 else f'up/b{sy}{i}', (XO - .05, y0, a), (x, y1, b - .004), 'wet_block', 'tens', .012)
    zz = np.linspace(BOT, TOP - .16, (6, 6, 4, 3)[B.lod])
    for s in (-1, 1):       # the batter seen end on
        pts = [(XO, s * .5, TOP - .16), (XO, s * .5, BOT)] + [(bx(z - BOT), s * .5, z) for z in zz[:-1]]
        B.poly(f'up/y{s}', pts if s < 0 else pts[::-1], (0, s, 0), 'wet_stone', .6)
    B.part('gauge')
    if B.lod < 3:
        B.beam('up/gauge', (XO + .19, .02, -.75), (XO + .06, .02, TOP + .02), .07, .045, 'wet_wood', up=(1, 0, 0), caps='1')


STEPS = ((XO, .86, .52), (.86, 1.02, .12), (1.02, 1.18, -.26))


def apron(B, gated=False):
    """The stepped spillway below the walkway."""
    for k, (xa, xb, top) in enumerate(STEPS):
        B.part(f'step{k}')
        low = STEPS[k + 1][2] - .05 if k < 2 else -.62
        cuts = [(-.5, -.24), (.24, .5)] if gated else ([(-.5, -.12), (-.12, .22), (.22, .5)] if k % 2 else [(-.5, -.26), (-.26, .14), (.14, .5)])
        if B.lod >= 2 and not gated:
            cuts = [(-.5, .5)]
        for i, (a, b) in enumerate(cuts):
            t = top - (.012 * ((i * 5 + k) % 3) if B.lod < 2 else 0)
            rock_box(B, f'ap/{int(gated)}{k}{i}{"f" if B.lod > 1 and not gated else ""}', (xa - .04, a + .003, low), (xb, b - .003, t), 'wet_block', 'tensb' if k == 2 else 'tens', .014)
    B.part('toe')
    for s in (-1, 1):       # below the last step: a plain face down to the bed, and the ends
        y = s * .5
        for i, (xb, za, zb) in enumerate(((1.14, BOT, -.5), (1.0, -.5, -.28), (.84, -.28, .1))):
            pts = [(XO, y, za), (xb, y, za), (xb, y, zb), (XO, y, zb)]
            if i == 0 or B.lod < 3:
                B.poly(f'ap/y{s}{i}', pts if s < 0 else pts[::-1], (0, s, 0), 'wet_stone', .6)
    B.quad('ap/toe', (1.14, -.5, BOT), (0, 1, 0), (0, 0, 1), 1, 1.0, 'wet_stone', dens=.8, sx=.3, sy=.2)


def gate(B):
    """The sluice: a tunnel in the face, a plank gate half drawn, and its hoist over the parapet."""
    B.part('sluice')
    x0, x1, z0, z1 = -.05, XO, -.22, .62
    L = x1 - x0
    B.quad('gate/n', (x1, -.24, z0), (-1, 0, 0), (0, 0, 1), L, z1 - z0, 'wet_stone', dens=.7, sx=.2, sy=.14)
    B.quad('gate/s', (x0, .24, z0), (1, 0, 0), (0, 0, 1), L, z1 - z0, 'wet_stone', dens=.7, sx=.2, sy=.14)
    B.quad('gate/roof', (x0, .24, z1), (1, 0, 0), (0, -1, 0), L, .48, 'wet_stone', dens=.6, sx=.2, sy=.14)
    B.quad('gate/back', (x0, -.24, z0), (0, 1, 0), (0, 0, 1), .48, z1 - z0, 'dark', dens=.3)
    # the chute runs down through the steps
    s = np.hypot(1.18 - x0, .22)
    B.quad('gate/chute', (x0, -.24, z0), ((1.18 - x0) / s, 0, -.22 / s), (0, 1, 0), s, .48, 'wet_stone', dens=.8, sx=.28, sy=.2)
    B.quad('gate/lip', (1.18, -.24, -.62), (0, 1, 0), (0, 0, 1), .48, .18, 'wet_stone', dens=.8)
    # leaf
    for i in range(4 if B.lod < 2 else 1):
        w = .115 if B.lod < 2 else .47
        y = -.1725 + .115 * i if B.lod < 2 else 0
        B.beam(f'gate/leaf{i}' if B.lod < 2 else 'gate/leaff', (.30, y, .06), (.30, y, .64), w - .004, .05, 'wet_wood', up=(1, 0, 0), faces='u' if B.lod else '+-u', caps='0')
    if B.lod < 2:
        for i, z in enumerate((.16, .46)):
            B.box(f'gate/band{i}', (.332, 0, z), (.014, .47, .045), 'iron', faces='etbns')
    # iron-bound stone frame round the mouth
    for i, y in enumerate((-.275, .275)):
        rock_box(B, f'gate/jamb{i}', (XO - .03, y - .045, -.24), (XO + .05, y + .045, .62), 'wet_block', 'tnse', .008)
    rock_box(B, 'gate/head', (XO - .03, -.34, .62), (XO + .065, .34, .76), 'stone_block', 'tnseb', .010)
    # hoist
    X = XO + .10
    B.part('hoist')
    for i, y in enumerate((-.24, .24)):
        B.beam(f'gate/h{i}', (X, y, .74), (X, y, TOP + .60), .07, .07, 'wood', up=(1, 0, 0), caps='1', far=1.1)
    B.beam('gate/hb', (X, -.33, TOP + .62), (X, .33, TOP + .62), .08, .08, 'wood', caps='01', far=1.1)
    if B.lod < 3:
        B.pole('gate/drum', (X, -.24, TOP + .30), (X, .24, TOP + .30), .042, mat='bark', segs=(8, 5, 4, 3), far=1.0)
        chochin(B, 'gate/lantern', X, 0, TOP + .465, .07, .17)
    if B.lod < 2:
        for i, y in enumerate((-.13, .13)):
            B.pole(f'gate/rope{i}', (X, y, .60), (X, y, TOP + .30), .012, mat='rope', segs=(5, 3, 3, 3))
            lash(B, f'gate/turn{i}', (X, y, TOP + .30), (0, 1, 0), .040, .09)
        for a in range(2):
            c = V3(X, .27, TOP + .30); d = rotx(np.pi / 2 * a + .3) @ V3(0, 0, .13)
            B.pole(f'gate/crank{a}', c - d, c + d, .013, mat='wood', segs=(5, 3, 3, 3), cap='both')


def weir(B, kind, hurt=False):
    right, left = kind != 'inner', kind == 'both'
    x0, x1 = (-XO if left else -.5), (XO if right else .5)
    body(B, x0, x1, TOP - .012 if right else TOP - .03, hole=kind == 'sluice', faces='w' if kind in ('up', 'down') else 'ew')
    if kind in ('up', 'down'):      # the part of the east face that still shows
        z = .80 if kind == 'up' else .47
        B.quad(f'body/top{kind}', (XO, -.5, z), (0, 1, 0), (0, 0, 1), 1, TOP - .012 - z, 'wet_stone', dens=1.0, sx=.3, sy=.2)
    flags(B, -.5, .5, hurt)
    if right:
        parapet(B, 1, hurt)
    if left:
        parapet(B, -1, False)
    if kind == 'up':
        up_face(B)
    if kind in ('down', 'sluice'):
        apron(B, kind == 'sluice')
    if kind == 'sluice':
        gate(B)


def weir_site(B, n):
    r = rng('weirsite')
    top = {1: .0, 2: .52, 3: TOP - .03}[n]
    body(B, -.5, .5, top)
    if n < 3:
        B.quad(f'site/top{n}', (-.5, -.5, top), (1, 0, 0), (0, 1, 0), 1, 1, 'packed_earth', dens=.8)
        for i in range(6 if n == 2 else 9):
            x, y = (i % 3 - 1) * .33, (i // 3 - 1) * .33
            if B.lod < 3:
                rock_box(B, f'site/b{i}', (x - .16, y - .155, top - .02), (x + .155, y + .16, top + .11 + .03 * r.rand()), 'wet_block', 'tnsew', .02, dens=.8)
    else:
        flags(B, -.5, .5, half=True)
    if n == 1:
        for i, (x, y) in enumerate(((-.46, -.46), (.46, -.46), (.46, .46), (-.46, .46))):
            B.pole(f'site/s{i}', (x, y, -.1), (x + .01, y, .52), .030, .022, 'bark', segs=(6, 4, 3, 3), cap=True)
        return
    # pole scaffold down both faces
    for sx in (-1, 1):
        for i, y in enumerate((-.40, .40)):
            B.pole(f'site/p{sx}{i}', (sx * .57, y, -.3), (sx * .57, y, 1.36 if n == 2 else 1.55), .034, .026, 'wet_pole', segs=(7, 5, 3, 3), far=1.2, cap=True)
            lash(B, 'site/lash', (sx * .57, y, top - .08), Z, .034, .06)
        for i, z in enumerate((top - .08, top + .42)):
            B.pole(f'site/l{sx}{i}', (sx * .60, -.5, z), (sx * .60, .5, z), .026, mat='bark', segs=(6, 4, 3, 3), far=1.2, cap='both')
    if B.lod < 2:
        stone_pile(B, 'site/stones', (.1, .28, top + (.12 if n == 2 else -.04)), 4, .15)


piece('weir', 'deck')(B_(weir, 'inner'))
piece('weir', 'parapet')(B_(weir, 'rail'))
piece('weir', 'upstream')(B_(weir, 'up'))
piece('weir', 'downstream')(B_(weir, 'down'))
piece('weir', 'sluice')(B_(weir, 'sluice'))
piece('weir', '')(B_(weir, 'both'))
for n_ in (1, 2, 3):
    piece('weir', f'stage{n_}')(B_(weir_site, n_))
piece('weir', 'deck-damaged')(B_(weir, 'inner', True))
piece('weir', 'upstream-damaged')(B_(weir, 'up', True))
piece('weir', 'downstream-damaged')(B_(weir, 'down', True))
piece('weir', 'damaged')(B_(weir, 'both', True))


@piece('weir', 'pieces', cut=True)
def weir_pieces(B):
    """A lane broken into blocks, for the moment a dam bursts."""
    r = rng('burst')
    zs = np.array([BOT, -.95, -.42, .08, .55, TOP - .012])
    for k, (a, b) in enumerate(zip(zs, zs[1:])):
        cx = -.7 + 1.4 * np.r_[0, np.sort(.33 * np.array([1, 2]) + .06 * (r.rand(2) - .5)), 1]
        for i, (x0, x1) in enumerate(zip(cx, cx[1:])):
            m = .1 * (r.rand() - .5)
            for j, (y0, y1) in enumerate(((-.5, m), (m, .5))):
                B.part(f'block{k}{i}{j}')
                rock_box(B, f'burst/{k}{i}{j}', (x0, y0, a), (x1, y1, b), 'wet_stone', 'tnsewb', .0, dens=.6, sx=.24, sy=.17)
    flags(B, -.5, .5)
    parapet(B, 1); parapet(B, -1)


# ============================================================================================== earth ramp
RT, RB, EX = .30, .12, 2.56


def tamped(B, key, x0, x1, y0, y1, zf, mat='packed_earth', bottom=.05, n=((30, 8), (14, 4), (5, 1), (2, 1)), mask=None, faces='nsew', amp=.022, skirt=0):
    """A bed of earth; zf(y) is its level. It lies true along its rim, so that tiles meet."""
    W, H = x1 - x0, y1 - y0
    p = B.patch(key, W, H, lambda u, v: np.stack([x0 + u, y0 + v, zf(y0 + v)], -1), mat, .9)

    def prof(u, v):
        e = np.clip(np.minimum(np.minimum(u, W - u), np.minimum(v, H - v)) / .12, 0, 1)
        return (noise(u + 3, v + p.seed % 7, 3.1, 4, p.seed % 50) - .5) * 2 * amp * e
    us, vs = np.linspace(0, W, n[B.lod][0] + 1), np.linspace(0, H, n[B.lod][1] + 1)
    B.sheet(p, us, vs, prof if B.lod < 2 else None, mask=mask, skirt=skirt)
    for f in faces:
        if f in 'ns':
            y, s = (y1, 1) if f == 'n' else (y0, -1)
            t = float(zf(np.array(y)))
            B.quad(f'{key}/{f}', (s * -x0 * 0 + (x1 if s > 0 else x0), y, bottom), (-s, 0, 0), (0, 0, 1), W, t - bottom, 'earth', dens=.6)
        else:
            x, s = (x1, 1) if f == 'e' else (x0, -1)
            k = max(1, len(vs) - 1)
            q = B.patch(f'{key}/{f}', H, 1, lambda u, v, x=x, s=s: np.stack([0 * u + x, (y0 + u) if s > 0 else (y1 - u), bottom + v * (zf((y0 + u) if s > 0 else (y1 - u)) - bottom)], -1), 'earth', .4)
            B.sheet(q, np.linspace(0, H, k + 1), [0, 1])


def bundle(B, key, a, b, r, far=1.0):
    """A fascine, tied, with loose sticks out of its ends close by."""
    a, b = V3(*a), V3(*b); d = unit(b - a)
    q = rng(key)
    B.pole(key, a, b, r, r * .96, 'fascine', segs=(9, 6, 4, 3), far=far, cap=False if B.lod < 2 else 'both')
    if B.lod < 2:
        for e, sg in ((a, -1), (b, 1)):
            B.disc(f'{key}/end{sg}', e + d * sg * .001, d * sg, r * (.96 if sg > 0 else 1), 'stick_ends', (9, 6, 4, 3))
    if B.lod == 0:
        sd = unit(np.cross(d, Z)); up = np.cross(sd, d)
        for i in range(5):
            t, s = q.rand() * 6.28, q.rand()
            o = (sd * np.cos(t) + up * np.sin(t)) * r * .97
            c = a + (b - a) * (.1 + .7 * s) + o
            B.pole(f'{key}/st{i}', c, c + d * .30 + o * .25 / max(r, .05) * .1, .008, .005, 'bark', segs=(4, 3, 3, 3))


def peg(B, key, c, top, r=.032, lean=(0, 0), drop=.25):
    c = V3(*c)
    a, b = V3(c[0] - lean[0] * drop, c[1] - lean[1] * drop, top - drop - .15), V3(c[0] + lean[0] * .15, c[1] + lean[1] * .15, top)
    B.pole(key, a, b, r, r * .85, 'raw_wood', segs=(7, 4, 3, 3), far=1.2, cap=True, maxlod=2)


def ramp_deck(B, kind):
    burnt = kind == 'burnt'
    m, log = ('burnt_earth', 'charred') if burnt else ('packed_earth', 'bark')
    zf = lambda y: 0 * y + RT - .012
    K = f'rd/{kind}'
    hole = lambda u, v, P: np.hypot(P[..., 0] - .55, (P[..., 1] + .02) * 1.3) + (noise(P[..., 0], P[..., 1], 5, 3, 3) - .5) * .5 > .42
    B.part('earth')
    if B.lod == 3:
        B.far_box(K, (-2.5, -.5, .05), (2.5, .5, RT), 'tnsew', .15, .45)
    else:
        tamped(B, K, -2.5, 2.5, -.5, .5, zf, m, n=((56, 14), (28, 8), (10, 3), (2, 1)) if kind == 'broken' else ((30, 8), (14, 4), (5, 1), (2, 1)), mask=hole if kind == 'broken' else None, skirt=.14 if kind == 'broken' else 0)
        if kind == 'broken':
            B.quad(K + '/pit', (-.2, -.46, .14), (1, 0, 0), (0, 1, 0), 1.5, .92, 'earth', 6 if B.lod < 2 else 1, 3 if B.lod < 2 else 1, dens=.7)
            for i, (a, b, j) in enumerate((((-.1, -.18, .20), (.62, -.10, .17), '1'), ((1.25, .16, .21), (.70, .10, .15), '1'))):
                B.beam(f'{K}/snap{i}', a, b, .09, .08, 'wood', jag=j)
    if B.lod < 3:       # logs let into the surface for grip
        q = rng(K)
        ys = (-.33, 0., .33) if kind != 'b' else (-.36, -.12, .12, .36)
        for i, y in enumerate(ys):
            if B.lod == 2 and i % 2:
                continue
            seg = [(-2.36, 2.36)]
            if kind == 'broken':
                seg = [(-2.36, .05), (1.1, 2.36)] if i != 2 else seg
            for j, (a, b) in enumerate(seg):
                B.part(f'log{i}{j}').pole(f'{K}/log{i}{j}', (a, y + .02 * q.rand(), RT - .038), (b, y - .02 * q.rand(), RT - .036), .05, .046, log, segs=(8, 5, 4, 3), far=1.0, cap='both')
    if kind == 'b' and B.lod < 2:        # planks thrown over a soft spot
        for i in range(3):
            B.part(f'pl{i}')
            plank(B, f'{K}/pl{i}', (-1.35 + .19 * i, -.46, RT + .022), (-1.30 + .19 * i, .45, RT + .022), .17, .03, 'raw_wood')
    for s in (-1, 1):
        B.part(f'edge{s}')
        if burnt:
            B.pole(f'{K}/edge{s}', (s * 2.40, -.5, RT + .01), (s * 2.40, .5, RT + .01), .075, .07, 'charred', segs=(8, 5, 4, 3), far=1.0, cap='both')
        else:
            bundle(B, f'{K}/edge{s}', (s * 2.40, -.5, RT + .015), (s * 2.40, .5, RT + .015), .085)


def footing(B):
    B.part('bed')
    if B.lod < 3:
        tamped(B, 'ft/bed', -2.5, 2.5, -.5, .5, lambda y: 0 * y + .04, bottom=-.05, amp=.015)
    else:
        return B.far_box('ft', (-2.5, -.5, -.05), (2.5, .5, .25), 'tnsew', .15, .45)
    for i, y in enumerate((-.28, .28)):
        B.part(f'roll{i}'); bundle(B, f'ft/roll{i}', (-2.46, y, .15), (2.46, y, .15), .13)
        for k in range(6):
            peg(B, f'ft/p{(k + i) % 4}', (-2.2 + .8 * k + .4 * i, y + (.15 if i else -.15), 0), .34, lean=(0, -.12 if i else .12))


def frame(B):
    if B.lod == 3:
        return B.part('frame').far_box('fr', (-2.5, -.5, -.1), (2.5, .5, .20), 'tnsew', .15, .45)
    B.part('bed'); tamped(B, 'ft/bed', -2.5, 2.5, -.5, .5, lambda y: 0 * y + .04, bottom=-.05, amp=.015)
    for i, y in enumerate((-.40, 0., .40)):
        B.part(f'sl{i}').pole(f'fr/sl{i}', (-2.47, y, .05), (2.47, y, .05), .09, .085, 'bark', segs=(8, 5, 4, 3), far=1.0, cap='both')
    for k in range(7):
        x = -2.4 + .8 * k
        x = np.clip(x, -2.25, 2.25)
        B.part(f'jo{k}').pole(f'fr/jo{k % 4}', (x, -.5, .18), (x, .5, .18), .06, .055, 'raw_wood', segs=(7, 5, 3, 3), far=1.1, cap='both')
        for y in (-.40, 0., .40):
            lash(B, 'fr/lash', (x, y + .09, .18), (0, 1, 0), .058, .05)
    for i, x in enumerate((-1.2, .4)):
        B.part(f'fa{i}'); bundle(B, f'fr/fa{i}', (x, -.47, .16), (x, .47, .16), .075)
    for s in (-1, 1):
        B.part(f'ed{s}').pole(f'fr/ed{s}', (s * 2.45, -.5, .22), (s * 2.45, .5, .22), .075, mat='bark', segs=(8, 5, 4, 3), far=1.0, cap='both')
        for y in (-.36, .36):
            peg(B, 'fr/peg', (s * 2.54, y, 0), .36, .038, (s * .1, 0))


def kerb(B):
    """Woven side wall at x = 2.56 with earth behind the withies and a tied bundle along its top."""
    B.part('kerb')
    for s in (-1, 1):
        p = B.patch(f'kb/{s}', 1., .60, lambda u, v, s=s: np.stack([0 * u + EX + s * .075, s * (u - .5), .10 + v], -1), 'wattle', 1.2)
        n = ((20, 8), (10, 3), (1, 1), (1, 1))[B.lod]
        B.sheet(p, np.linspace(0, 1, n[0] + 1), np.linspace(0, .60, n[1] + 1), (lambda u, v: .012 * np.cos(np.pi * (u - .1) / .2 + np.pi * np.floor(v / .15)) * np.clip(np.minimum(u, 1 - u) / .1, 0, 1)) if B.lod < 2 else None)
    for s in (-1, 1):
        B.quad(f'kb/end{s}', (EX + s * .075, s * .5, .10), (-s, 0, 0), (0, 0, 1), .15, .60, 'stick_ends', dens=.7)
    if B.lod < 2:
        for i, y in enumerate((-.4, -.2, 0., .2, .4)):
            B.pole(f'kb/up{i}', (EX, y, .02), (EX, y, .84), .030, .024, 'raw_wood', segs=(6, 4, 3, 3), cap=True)
    bundle(B, 'kb/top', (EX, -.5, .755), (EX, .5, .755), .105)
    bundle(B, 'kb/foot', (EX, -.5, .10), (EX, .5, .10), .11, far=1.35)


def kerb_post(B):
    B.part('post')
    B.pole('kp', (EX, 0, -.05), (EX, 0, 1.18), .075, .064, 'bark', segs=(9, 6, 4, 3), far=1.0, cap='both')
    if B.lod < 3:
        B.lathe('kp/cap', [(.075, 0), (.086, .008), (.084, .034), (.055, .045), (.034, .075), (.006, .125)], (EX, 0, 1.17), 'iron', (9, 6, 4, 3), cap=False, keep=(0, 2, 5))
    for i, z in enumerate((.20, .26, .64, .70, 1.03, 1.09)):
        lash(B, f'kp/l{i % 2}', (EX, 0, z), Z, .072 if z < .9 else .066)
    B.pole('kp/arm', (EX, 0, 1.06), (EX + .50, 0, 1.07), .017, .014, 'bark', segs=(5, 4, 3, 3), far=1.4, cap='both')
    c = V3(EX + .05, -.004, 1.05); W_, H_ = .43, .46
    B.cloth('kp/flag', W_, H_, lambda u, v: c + np.stack([u, .02 * np.sin(u * 13 + v * 5) * (1 - v / H_), v - H_], -1), (8, 4, 1, 1), (6, 3, 1, 1), crests=[(W_ / 2, H_ * .52, .14)])
    if B.lod < 2:
        stone_pile(B, 'kp/stones', (EX + .02, 0, -.02), 3, .10)


def foot(B):
    """The toe, 5 x 2: up the ramp is -y (the game's +z). A log lip at the bottom that a barricade can stand on."""
    s_ = lambda t: t * t * (3 - 2 * t)
    zf = lambda y: .03 + (RT - .042) * s_(np.clip((.95 - y) / 1.15, 0, 1))
    B.part('apron')
    tamped(B, 'fo/apron', -2.5, 2.5, -1., 1., zf, bottom=0., n=((26, 12), (12, 6), (4, 4), (2, 2)), amp=.018)
    B.part('bank')
    tamped(B, 'fo/bank', -2.46, 2.46, .52, .93, lambda y: 0 * y + .36, bottom=0., n=((20, 3), (9, 2), (1, 1), (1, 1)), amp=.012)
    B.part('lip')
    if B.lod < 3:
        B.pole('fo/l0', (-2.5, .95, .19), (2.5, .95, .19), .115, .108, 'bark', segs=(9, 6, 4, 3), far=1.0, cap='both')
    B.pole('fo/l1', (-2.5, .94, .37), (2.5, .94, .36), .10, .094, 'bark', segs=(9, 6, 4, 3), far=1.0, cap='both')
    for k in range(5):
        x = -2.2 + 1.1 * k
        lash(B, 'fo/lash', (x + .1, .94, .365), (1, 0, 0), .099, .06)
        peg(B, f'fo/p{k % 3}', (x, 1.03, 0), .52, .04, (0, -.06))
    for s in (-1, 1):
        B.part(f'side{s}')
        if B.lod < 3:
            bundle(B, f'fo/side{s}', (s * 2.38, .45, .20), (s * 2.38, -.98, RT + .01), .09)
    if B.lod < 3:
        for i, y in enumerate((.1, -.35, -.8)):
            B.part(f'cl{i}').pole(f'fo/cl{i}', (-2.3, y, zf(y) - .02), (2.3, y, zf(y) - .02), .05, .046, 'bark', segs=(8, 5, 4, 3), far=1.0, cap='both')


def head(B):
    """The top, 5 x 1.5: earth, a plank landing and an iron-strapped sill against the cliff at -y."""
    B.part('earth')
    tamped(B, 'he/earth', -2.5, 2.5, -.30, .75, lambda y: 0 * y + RT - .012, n=((28, 7), (13, 4), (4, 1), (1, 1)))
    B.part('landing')
    if B.lod < 2:
        for k in range(4):
            y = -.36 - .115 * k
            plank(B, f'he/pl{k}', (-2.47, y, RT + .005), (2.47, y, RT + .003), .108, .05, 'raw_wood')
        B.quad('he/under', (-2.45, -.76, .10), (1, 0, 0), (0, 0, 1), 4.9, .16, 'earth', dens=.5)
    else:
        B.far_box('he/pl', (-2.47, -.77, .10), (2.47, -.30, RT + .004), 'tsew', .1, .6)
    B.part('sill')
    B.pole('he/sill', (-2.5, -.80, RT + .03), (2.5, -.80, RT + .03), .125, .118, 'bark', segs=(10, 6, 4, 3), far=1.0, cap='both')
    if B.lod < 3:
        B.pole('he/sill2', (-2.5, -.82, .13), (2.5, -.82, .13), .09, .085, 'bark', segs=(8, 5, 4, 3), far=1.0, cap='both')
    if B.lod < 2:
        for k in range(5):
            B.lathe('he/strap', [(.127, 0), (.137, .004), (.137, .066), (.127, .07)], (-2.0 + k - .035, -.80, RT + .03), 'iron', (10, 6, 3, 3), axis=(1, 0, 0), cap=False)
    for i, y in enumerate((.45, .02)):
        if B.lod < 3:
            B.part(f'cl{i}').pole(f'he/cl{i}', (-2.36, y, RT - .038), (2.36, y, RT - .036), .05, .046, 'bark', segs=(8, 5, 4, 3), far=1.0, cap='both')
    for s in (-1, 1):
        B.part(f'flag{s}')
        if B.lod < 3:
            bundle(B, f'he/ed{s}', (s * 2.38, -.60, RT + .015), (s * 2.38, .75, RT + .015), .085)
        # outside the lane, so nothing stands in the way of the men coming off the top
        x = s * 2.56
        B.pole(f'he/pole{s}', (x, -.62, 0), (x, -.62, 1.15), .030, .022, 'bark', segs=(6, 4, 3, 3), far=1.5, cap=True)
        W_, H_ = .36, .42
        c = V3(x + (.03 if s > 0 else -.03 - W_), -.62, 1.10)
        B.cloth(f'he/pen{s}', W_, H_, lambda u, v, c=c, s=s: c + np.stack([u, .02 * np.sin(u * 14 + v * 5) * (1 - v / H_), v - H_], -1), (6, 3, 1, 1), (5, 3, 1, 1), crests=[(W_ / 2, H_ * .52, .12)])


def buttress(B):
    if B.lod == 3:
        B.part('crib').far_box('bu', (-.46, -.46, -.58), (.46, .46, .06), 'nsewt', .15)
        return
    for li, z in enumerate((-.50, -.34, -.18, -.02)):
        for i, o in enumerate((-.3, 0., .3)):
            if B.lod == 2 and i == 1:
                continue
            a, b = (V3(-.46, o, z), V3(.46, o, z)) if li % 2 == 0 else (V3(o, -.46, z), V3(o, .46, z))
            B.part(f'log{li}{i}').pole(f'bu/{li}{i}', a, b, .08, .076, 'bark', segs=(8, 5, 4, 3), far=1.0, cap='both')
    B.part('head').pole('bu/head', (-.48, 0, .09), (.48, 0, .09), .07, mat='raw_wood', segs=(8, 5, 4, 3), far=1.0, cap='both')
    for s in (-1, 1):
        B.pole(f'bu/prop{s}', (s * .42, .44, -.62), (s * .22, .06, .10), .05, .045, 'raw_wood', segs=(7, 5, 3, 3), far=1.1)
        B.pole(f'bu/prop{s}b', (s * .42, -.44, -.62), (s * .22, -.06, .10), .05, .045, 'raw_wood', segs=(7, 5, 3, 3), far=1.1)
        lash(B, 'bu/lash', (s * .22, 0, .09), (1, 0, 0), .069, .07)
    if B.lod < 2:
        stone_pile(B, 'bu/stones', (0, .42, -.62), 3, .11)


for n_, k_ in (('deck-a', 'a'), ('deck-b', 'b'), ('deck-broken', 'broken'), ('deck-burnt', 'burnt')):
    piece('earth-ramp', n_)(B_(ramp_deck, k_))
for n_, f_ in (('footing', footing), ('frame', frame), ('kerb', kerb), ('kerb-post', kerb_post), ('foot', foot), ('head', head), ('buttress', buttress)):
    piece('earth-ramp', n_)(f_)


def other_side(f):
    """The same piece turned half a turn, as the game lays it."""
    def g(B):
        k = len(B.mesh.nodes)
        C = W(B.atlas, B.state, B.lod, B.node); C.swap, C.cut = B.swap, B.cut
        f(C)
        R = np.array([-1, -1, 1.])
        for n, ch in C.mesh.nodes.items():
            for p, u, v, a, nn, t, fc in ch:
                B.mesh.nodes.setdefault(n + ('_l' if B.cut else ''), []).append((p, u, v, a * R, nn * R, t * R, fc))
    return g


def ramp_row(B):
    """One finished row with both side walls: the look of the ramp as a building."""
    ramp_deck(B, 'a')
    for f in (kerb, kerb_post):
        f(B); other_side(f)(B)


piece('earth-ramp', '')(ramp_row)
piece('earth-ramp', 'pieces', cut=True)(ramp_row)


# ============================================================================================== field works
def stakes(B, kind='a', upto=5, hurt=False):
    """A tile of sharpened stakes along y, leaning out to both sides over a tied rail. Men walk through it."""
    r = rng('stakes' + kind)
    for i in range(5):
        y = -.4 + .2 * i + .03 * (r.rand() - .5)
        s = 1 if (i + (kind == 'b')) % 2 == 0 else -1
        q = r.rand(3)
        if i >= upto:
            continue
        B.part(f'stake{i}')
        a, d = V3(-s * .15, y - .02, -.12), unit(V3(s * (.34 + .08 * q[0]), .10 * (q[1] - .5), .62))
        L = .70 + .06 * q[2]
        k = f'stake/{kind}{i}'
        if hurt and i in (1, 3):        # snapped off, its head lying by it
            B.beam(k + '/stub', a, a + d * .40, .062, .062, 'bark', jag='1', caps='01')
            h = V3(s * .12, y + .05, .035)
            B.pole(k + '/off', h, h + V3(s * .10, .27, .0), .032, .008, 'bark', segs=(7, 5, 3, 3), far=1.1, cap='both')
            continue
        B.pole(k, a, a + d * (L - .14), .036, .034, 'bark', segs=(8, 5, 3, 3), far=1.15, cap='both')
        B.lathe(k + '/tip', [(.004, .0), (.036, .006), (.006, .17)], a + d * (L - .145), 'splinter', (8, 5, 3, 3), axis=d, cap=False, dens=1.2)
        if B.lod < 2:       # earth heaped round the foot
            B.lathe(k + '/heap', [(.004, -.021), (.10, -.02), (.075, .02), (.004, .05)], (a[0] + d[0] * .13, y, 0), 'packed_earth', (8, 5, 3, 3), cap=False)
        if upto == 5:
            lash(B, f'stake/l{i % 2}', a + d * .44, d, .036, .05)
    if upto == 5:
        B.part('bar')
        z = .30
        if hurt:
            B.beam('stake/bar2', (0, -.5, z), (0, .12, z - .10), .045, .045, 'bark', jag='1', caps='01')
        else:
            B.pole('stake/bar', (.0, -.5, z), (.0, .5, z), .024, .022, 'bark', segs=(7, 4, 3, 3), far=1.3, cap='both')
            pennant(B, 'stake/rag', (.03, .24, z + .01), .09, .16, far=False)


piece('stakes', '')(stakes)
piece('stakes', 'b')(B_(stakes, 'b'))
piece('stakes', 'stage1')(B_(stakes, 'a', 2))
piece('stakes', 'stage2')(B_(stakes, 'a', 4))
piece('stakes', 'damaged')(B_(stakes, 'a', 5, True))
piece('stakes', 'pieces', cut=True)(stakes)


def barricade(B, kind='a', upto=3, hurt=False):
    """Waist-high cover along y, .55 thick and .68 tall, closed from end to end: rice bales in a staked log frame,
    or (b) tied brushwood behind planks."""
    r = rng('bar' + kind)
    K = f'bar/{kind}'
    R_ = .125
    B.part('fill')
    # packed earth in the heart keeps the wall closed at every level
    if upto > 1:
        B.box('bar/core', (0, 0, .235), (.30, .98, .47), 'earth', faces='tew', dens=.7)
        for s in (-1, 1):
            B.quad(f'{K}/coreend{s}', (s * .15, s * .49, 0), (-s, 0, 0), (0, 0, 1), .30, .47, 'stick_ends', dens=.9, stick=.013 if kind == 'a' else .024)
    if kind == 'a':
        for l in range(min(upto, 2)):
            for s in (-1, 1):
                for i in range(2):
                    if hurt and (l, s, i) == (1, 1, 1):
                        continue
                    B.part(f'bale{l}{s}{i}')
                    B.lathe(f'{K}/b{l}{s}{i}', [(R_ * .72, -.248), (R_ * .97, -.215), (R_ * 1.03, 0), (R_ * .97, .215), (R_ * .72, .248)], (s * .135, -.25 + .5 * i, R_ * .96 + l * .222), 'straw', (12, 7, 4, 3), axis=(0, 1, 0), cap='both' if B.lod > 1 else False, keep=(0, 2, 4), dens=.9)
                    if B.lod < 2:
                        for e in (-1, 1):
                            B.disc(f'{K}/be{e}', (s * .135, -.25 + .5 * i + e * .2485, R_ * .96 + l * .222), (0, e, 0), R_ * .72, 'stick_ends', (12, 7, 4, 3), stick=.013)
                    for j, y in enumerate((-.14, 0, .14)):
                        lash(B, f'{K}/bl{j}', (s * .135, -.25 + .5 * i + y, R_ * .96 + l * .222), (0, 1, 0), R_ * 1.0, .022)
    else:
        for l in range(min(upto, 2)):
            for s in (-1, 1):
                B.part(f'roll{l}{s}'); bundle(B, f'{K}/r{l}{s}', (s * .14, -.5, .125 + .225 * l), (s * .14, .5, .125 + .225 * l), .13)
    for i, y in enumerate((-.3, .3)):
        for s in (-1, 1):
            B.part(f'post{i}{s}')
            h = .76 if s > 0 else .70
            if hurt and i and s > 0:
                B.beam(f'{K}/ps', (s * .25, y, -.15), (s * .27, y, .34), .06, .06, 'bark', jag='1', caps='1')
                continue
            B.pole(f'{K}/p{i}{s}', (s * .262, y, -.15), (s * .235, y, h), .034, .028, 'bark', segs=(7, 5, 3, 3), far=1.1, cap=True)
            if upto > 2:
                lash(B, f'{K}/pl', (s * .243, y, .59), Z, .036, .06)
    if upto > 2:
        for s in (-1, 1):
            B.part(f'log{s}')
            if hurt and s > 0:
                B.beam(f'{K}/ls', (.17, -.5, .60), (.17, .10, .56), .11, .11, 'bark', jag='1', caps='01')
            else:
                B.pole(f'{K}/l{s}', (s * .155, -.5, .60), (s * .155, .5, .60), .066, .062, 'bark', segs=(9, 6, 4, 3), far=1.0, cap='both')
        B.part('top').pole(f'{K}/lt', (0, -.5, .50), (0, .5, .50), .062, mat='bark', segs=(8, 5, 4, 3), far=1.0, cap='both')
        if kind == 'a':
            B.part('cloth')
            for s in (-1, 1):
                if hurt and s > 0:
                    continue
                W_, H_ = .44, .40
                B.cloth(f'{K}/c{s}', W_, H_, lambda u, v, s=s: np.stack([s * (.278 + .012 * np.sin(u * 19 + v * 6) * (1 - v / H_)), s * (u - W_ / 2), .22 + v], -1), (6, 3, 1, 1), (5, 3, 1, 1), crests=[(W_ / 2, H_ * .52, .14)])
        else:
            for i in range(5):
                B.part(f'board{i}')
                y = -.4 + .2 * i
                if hurt and i in (3,):
                    continue
                B.beam(f'{K}/d{i}', (.30, y, -.05), (.262, y + .01 * (i % 2), .66 - .05 * r.rand()), .188, .024, 'trodden', up=(1, 0, 0), caps='1', faces='+-ud', maxlod=2)
            if B.lod == 3:
                B.far_box(f'{K}/boards', (.2, -.5, 0), (.30, .5, .64), 'tensw', .06)
    if hurt and B.lod < 2:
        B.part('spill')
        shards(B, 'bar/spill', (.2, .2, .02), 7, .10, mats=('straw', 'splinter'), size=.08)


piece('barricade', '')(barricade)
piece('barricade', 'b')(B_(barricade, 'b'))
piece('barricade', 'stage1')(B_(barricade, 'a', 1))
piece('barricade', 'stage2')(B_(barricade, 'a', 2))
piece('barricade', 'damaged')(B_(barricade, 'a', 3, True))
piece('barricade', 'b-damaged')(B_(barricade, 'b', 3, True))
piece('barricade', 'pieces', cut=True)(barricade)


# ============================================================================================== run
def make(kit, out, theme='ember', bake_=True):
    from kit.bake import bake
    t0 = time.time()
    at, M = Atlas(SIZE[kit]), {}
    for lod in range(4):
        for nm, (f, kw) in KITS[kit].items():
            B = W(at, nm, lod, 'model'); B.swap = THEMES[theme]; B.cut = kw.get('cut', False)
            f(B)
            M[nm, lod] = B.mesh
    dens = at.pack()
    out = f'{out}/{kit}'
    os.makedirs(out, exist_ok=True)
    tris = {}
    for nm in KITS[kit]:
        full = kit if not nm else f'{kit}_{nm}'
        # collapse pieces start one level down: they fly for a second or two
        L = (1, 2, 3, 3) if nm == 'pieces' else range(4)
        for k, lod in enumerate(L):
            m = M[nm, lod]
            tris.setdefault(full, []).append(m.triangles())
            write_glb(f'{out}/{full}_lod{k}.glb', m, at, {q: f'{q}.png' for q in ('albedo', 'normal', 'orm', 'emissive')}, full, pivots=nm == 'pieces')
    json.dump(tris, open(f'{out}/triangles.json', 'w'), indent=1)
    print(kit, len(at.patches), 'patches', round(dens), 'texels/m')
    for k, v in tris.items():
        print('  %-28s' % k, v)
    if bake_:
        used = {p.state for p in at.patches.values()}
        bake(at, {nm: M[nm, 0] for nm in KITS[kit] if nm in used}, out, ground=-60)
    print('  ', round(time.time() - t0, 1), 's')


if __name__ == '__main__':
    a = [x for x in sys.argv[1:] if not x.startswith('--')]
    th = sys.argv[sys.argv.index('--theme') + 1] if '--theme' in sys.argv else 'ember'
    a = [x for x in a if x != th or '--theme' not in sys.argv]
    for k in a[1:] or KITS:
        make(k, a[0], th, '--nobake' not in sys.argv)
