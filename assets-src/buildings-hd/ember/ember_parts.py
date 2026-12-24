"""Ember Clans building parts shared by every Ember building: gables, porches, banners, lanterns, roof-fish,
training gear, scaffolding and building-site clutter. All take a Builder (kit/parts.py) first."""
import os, sys
import numpy as np
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from kit.parts import *      # noqa: F401,F403
from kit.parts import Z, rng, tile_sheet, ridge_cap, unit

V3 = lambda *a: np.array(a, float)


def rotz(a):
    return np.array([[np.cos(a), -np.sin(a), 0], [np.sin(a), np.cos(a), 0], [0, 0, 1]])


def rotx(a):
    return np.array([[1, 0, 0], [0, np.cos(a), -np.sin(a)], [0, np.sin(a), np.cos(a)]])


def roty(a):
    return np.array([[np.cos(a), 0, np.sin(a)], [0, 1, 0], [-np.sin(a), 0, np.cos(a)]])


# ---------------------------------------------------------------- roof ornaments
def curved_porch(B, key, x, y0, y1, half, z0, h, group=None, mask=None, broken=False):
    """Karahafu: a porch roof whose front edge is one flowing wave. y0 front, y1 back (inside the main roof)."""
    S = 1.12 * np.hypot(half, h)

    def zc(t):
        return z0 + h * (.5 + .5 * np.cos(np.pi * np.clip(t, -1.05, 1.05))) + .05 * np.clip(t, 0, 1.1) ** 6
    for sg, nm in ((1, 'E'), (-1, 'W')):
        def f(u, v, sg=sg, dz=0.0):
            t = 1 - v / S
            y = y0 + u if sg > 0 else y1 - u
            return np.stack([x + sg * half * t, y, zc(t) + dz], -1)
        # finer steps down the wave than a plain slope needs
        _wave(B, f'{key}/{nm}', y1 - y0, S, f, mask, group, broken)
        if B.lod < 3:
            W = y1 - y0
            p = B.patch(f'{key}/under{nm}', W, S, lambda u, v, f=f: f(W - u, v, dz=-.05), 'plank_old', .5)
            vs = np.linspace(0, S, (8, 5, 3, 1)[B.lod] + 1)
            B.sheet(p, np.linspace(0, W, 2), vs, group=group)
            if mask is not None:      # bare boards where the tiles have gone
                p = B.patch(f'{key}/deck{nm}', W, S, lambda u, v, f=f: f(u, v, dz=-.02 if B.lod < 2 else -.045), 'plank_old', .7, along='u')
                B.sheet(p, np.linspace(0, W, 2), vs, group=group)
    n = 17
    t = np.linspace(-1, 1, n)
    front = np.stack([x + half * t, np.full(n, y0 - .015), zc(np.abs(t)) - .01], -1)
    # the thick bargeboard following the wave, and its bronze edge
    B.sweep(f'{key}/barge', front, np.array([(.03, -.13), (.03, 0), (-.03, 0), (-.03, -.13), (.03, -.13)])[::-1], 'wood',
            (None,) * 4, (16, 8, 6, 4), up=Z)
    if B.lod < 2:
        B.sweep(f'{key}/trim', front - [0, .036, 0], np.array([(.008, -.035), (.008, -.005), (-.008, -.005), (-.008, -.035)])[::-1], 'bronze', (None,) * 4, (16, 8, 6, 4), dens=.7)
    # the infill under the wave
    W, H = 2 * half * .92, h + .1
    p = B.patch(f'{key}/face', W, H, lambda u, v: np.stack([x - W / 2 + u, np.full_like(u, y0 + .05), z0 - .1 + v], -1), 'plank_old', .8, w=.12)
    B.sheet(p, np.linspace(0, W, (14, 8, 6, 4)[B.lod] + 1), [0, H], clamp=lambda u: np.maximum(zc(np.abs(u - W / 2) / half) - z0 + .02, 0))
    ridge_cap(B, f'{key}/ridge', [(x, y0 - .02, zc(0) + .0), (x, (y0 + y1) / 2, zc(0)), (x, y1, zc(0))], .12, .12, nv=(2, 1, 1, 1))
    gegyo(B, f'{key}/gegyo', (x, y0 - .06, zc(0) - .16), (0, -1, 0), .13)
    return zc


def _wave(B, key, W, S, f, mask, group, broken):
    from kit.materials import tile_profile
    n, m = max(1, round(W / .15)), max(1, round(S / .2))
    pitch, course = W / n, S / m
    p = B.patch(key, W, S, f, 'tiles', 1.0, pitch=pitch, course=course, lift=.05)
    lod = B.lod
    fr = {0: [0, .24, .37, .63, .76], 1: [0, .5]}.get(lod)
    us = np.r_[(np.arange(n)[:, None] + fr).ravel(), n] * pitch if fr else np.linspace(0, W, 2)
    vs = np.linspace(0, S, (12, 6, 4, 3)[lod] + 1)
    prof = (lambda u, v: tile_profile(np.clip(u, 0, W - 1e-6), pitch)) if lod == 0 else \
        (lambda u, v: np.where(np.abs((u / pitch) % 1 - .5) < .1, .036, .004)) if lod == 1 else (lambda u, v: 0 * u + .012)
    B.sheet(p, us, vs, prof, mask=mask, group=group, skirt=.05, rim='blr')


def gegyo(B, key, c, n, r):
    """The bronze pendant under a gable's peak."""
    if B.lod > 1:
        return
    n = unit(n); c = V3(*c)
    B.disc(key, c, n, r * .62, 'tile_end' if False else 'bronze', segs=(16, 7, 4, 3), dens=1.4)
    du = unit(np.cross([0, 0, 1.0], n))
    for i, (a, b, k) in enumerate(((-.75, -.1, .36), (.75, -.1, .36), (0, -.75, .40))):
        B.disc(f'{key}/{i}', c + du * r * a + Z * r * b - n * .008, n, r * k, 'bronze', segs=(12, 5, 4, 3), dens=1.4)


def side_gable(B, key, sx, x0, x1, half, z0, h, group=None, wall='plaster'):
    """Chidori-hafu: a small triangular gable standing on a hip end. x1 = front, x0 = where it dies into the roof."""
    S, W = np.hypot(half, h), x1 - x0
    for sg in (1, -1):
        def f(u, v, sg=sg):
            t = v / S
            a = (x1 - u) if sg * sx > 0 else (x0 + u)
            return np.stack([sx * a, sg * half * (1 - t), z0 + h * (.82 * t + .18 * t * np.abs(t)) + .04 * np.clip(1 - t, 0, 1.2) ** 3], -1)
        tile_sheet(B, f'{key}/{sg}', W, S, f, group=group, rim='blr')
    B.quad(f'{key}/hush', V3(sx * (x1 - .1), -sx * half, z0), V3(0, sx, 0), Z, 0.02, .02, 'dark') if False else None
    p = B.patch(f'{key}/face', 2 * half, h, lambda u, v: np.stack([np.full_like(u, sx * (x1 - .11)), sx * (u - half), z0 + v], -1), wall, 1.0)
    B.sheet(p, [0, half, 2 * half], [0, h], clamp=lambda u: h * (1 - np.abs(u - half) / half) + 1e-4)
    for sg in (1, -1):
        B.beam(f'{key}/barge{sg}', (sx * (x1 - .02), sg * (half + .02), z0 - .045), (sx * (x1 - .02), 0, z0 + h - .05), .04, .10, 'wood', caps='', faces='+-d' if B.lod < 2 else '+-')
    ridge_cap(B, f'{key}/ridge', [(sx * (x1 + .02), 0, z0 + h), (sx * (x0 + x1) / 2, 0, z0 + h), (sx * x0, 0, z0 + h)], .10, .10, nv=(2, 1, 1, 1))
    gegyo(B, f'{key}/gegyo', (sx * (x1 + .012), 0, z0 + h - .16), (sx, 0, 0), .10)


def shachi(B, key, c, sx, k=.85, R=np.eye(3)):
    """Gilded roof-fish: head down on the ridge, tail flung up. sx: which way it faces."""
    c = V3(*c)
    a = np.linspace(0, 1, 9)
    x = np.array([.10, .11, .08, .02, -.045, -.075, -.06, -.015, .05])
    z = np.array([.00, .07, .15, .215, .28, .355, .43, .495, .54])
    sc = np.array([.62, 1.0, 1.05, .95, .80, .62, .45, .32, .20])
    pts = c + (np.stack([sx * x, 0 * x, z], -1) * k) @ R.T
    th = np.linspace(np.pi, -np.pi, 11)
    prof = np.stack([np.cos(th) * .058, np.sin(th) * .078], -1) * k
    B.sweep(key, pts, prof, 'bronze', (10, 6, 4, 3), (12, 6, 4, 2), up=R @ V3(-sx, 0, .15), scale=sc, dens=1.3, ends=True, scales=True)
    if B.lod == 3:
        return

    def fin(nm, q, d, L, w, face):
        """A pointed blade: flat cone from q along d, broad across, thin along `face`."""
        d = unit(d); L *= k; w *= k
        ax = unit(np.cross(face, d))
        o = V3(*q)
        p = B.patch(f'{key}/{nm}', 2 * w, L, lambda u, v: o + ((u / w - 1) * w * np.interp(v / L, [0, .45, 1], [.45, 1, .08]))[..., None] * ax + v[..., None] * d + (.012 * k * (1 - np.abs(u / w - 1)))[..., None] * unit(np.cross(ax, d)), 'bronze', 1.2)
        vs = np.array([0, .45, 1]) * L
        B.sheet(p, [0, w, 2 * w], vs)
        B.sheet(p, [0, w, 2 * w], vs, prof=lambda u, v: .024 * k * (1 - np.abs(u / w - 1)) + .001, flip=True)
    tip = pts[-1]
    for i, ang in enumerate((-.95, -.35, .25, .85)):
        if B.lod < 2 or i in (0, 3):
            fin(f't{i}', tip - Z * .02 * k, R @ V3(sx * np.sin(ang), 0, np.cos(ang)), .20 if i in (1, 2) else .16, .042, R @ V3(0, 1, 0))
    if B.lod < 2:
        for i, j in enumerate((2, 3, 4, 5)):
            fin(f'b{i}', pts[j], R @ V3(-sx, 0, .15 + .25 * i), .15 - .015 * i, .035, R @ V3(0, 1, 0))
        for sg in (1, -1):
            fin(f'f{sg}', pts[2], R @ V3(-sx * .4, sg, .35), .16, .04, R @ V3(sx, 0, 0))


# ---------------------------------------------------------------- banners and lights
def nobori(B, key, x, y, h=2.75, side=1, z=0.0, broken=False):
    """War banner on a tall pole, its cloth held by a cross-arm; side: which way the cloth flies."""
    W, H = .44, 1.72
    top = z + h
    if broken:
        # snapped at chest height: stump, and the upper part fallen across the yard's edge
        B.beam(key + '/stump', (x, y, z - .1), (x + .02, y, z + .95), .042, .042, 'wood', jag='1', caps='1', far=1.6)
        a, b = V3(x - side * .02, y + .05, z + .80), V3(x - .10, y + 1.62, z + .035)
        B.beam(key + '/fallen', a, b, .038, .038, 'wood', jag='0', caps='0', far=1.6)
        d = unit(b - a)

        def f(u, v):
            q = a + (.15 + (H - v))[..., None] * d * .92
            k = u / W
            drape = -np.minimum(k * 1.7, 1) * (q[..., 2] - .035)
            return q + np.stack([side * W * k * .75 + .02 * np.sin(v * 9), .03 * np.sin(v * 7 + u * 9), drape + .012 + .014 * np.sin(v * 13 + u * 17)], -1)
        n = rng(key).rand(64)
        B.cloth(key + '/cloth', W, H, f, (6, 4, 2, 1), (14, 7, 4, 2), mask=(lambda u, v, P: (v > .25 + .3 * np.abs(np.sin(u * 23))) & (np.hypot(u - .30, v - 1.0) > .13)) if B.lod < 3 else None, crests=[(W / 2, H - .34, .15)])
        return
    B.pole(key + '/pole', (x, y, z - .1), (x, y, top), .024, .017, 'wood', far=1.6)
    if B.lod < 2:
        B.lathe(key + '/tip', [(.012, 0), (.03, .02), (.032, .045), (.012, .085), (.002, .11)], (x, y, top - .01), 'bronze', (8, 5, 3, 3), cap=False)
    B.pole(key + '/arm', (x - side * .04, y, top - .10), (x + side * (W + .05), y, top - .10), .012, .010, 'wood', far=1.6, maxlod=1)
    x0 = x + (0.025 if side > 0 else -.025 - W)

    def f(u, v):
        k = (u if side > 0 else W - u) / W
        lo = (H - v) / H
        yy = y - .012 + (.055 * np.sin(v * 3.4 + .6 + x) + .02 * np.sin(v * 8 + u * 6)) * k * (.35 + lo) + .015 * np.sin(u / W * 9) * lo
        return np.stack([x0 + u - side * .03 * k * lo, yy, top - .11 - H + v + .012 * np.sin(k * 3) * lo], -1)
    B.cloth(key + '/cloth', W, H, f, (6, 3, 2, 1), (14, 7, 3, 1), crests=[(W / 2, H - .34, .155), (W / 2, H - .74, .10), (W / 2, H - 1.02, .10)])
    if B.lod < 2:
        for i in range(5):       # ties round the pole
            B.box(f'{key}/tie{i}', (x, y, top - .18 - i * .36), (.055, .055, .022), 'rope', dens=.8, faces='nsew')


def stone_lantern(B, key, x, y, z=0.0, k=1.0, tilt=None):
    def L(nm, prof, segs, mat='stone_block', **q):
        B.lathe(f'{key}/{nm}', np.array(prof) * k, (x, y, z), mat, segs, **q)
    L('base', [(.150, -.08), (.150, .05), (.120, .09), (.062, .11), (.052, .34), (.060, .40), (.115, .45), (.120, .49), (.080, .495)], (8, 6, 4, 3), keep=(0, 2, 4, 7))
    # the fire box: four little posts round a glowing paper box
    B.box(f'{key}/fire', (x, y, z + .555 * k), (.125 * k, .125 * k, .125 * k), 'shoji', faces='nsew', dens=1.6, nx=2, ny=2, glow=1.6)
    if B.lod < 2:
        for i, (a, b) in enumerate(((1, 1), (-1, 1), (-1, -1), (1, -1))):
            B.box(f'{key}/p{i}', (x + a * .068 * k, y + b * .068 * k, z + .555 * k), (.032 * k, .032 * k, .13 * k), 'stone_block', faces='nsew')
    L('cap', [(.075, .612), (.185, .628), (.178, .652), (.10, .705), (.045, .745), (.034, .75), (.045, .775), (.034, .81), (.004, .835)], (8, 6, 4, 3), keep=(1, 2, 5, 8))


def chochin(B, key, x, y, z, r=.085, h=.22):
    """Round paper lantern on a cord."""
    a = np.linspace(-1, 1, 7)
    B.lathe(key, [(r * (.55 + .45 * np.sqrt(1 - .98 * t * t)), h / 2 * t) for t in a], (x, y, z), 'paper_lantern', (10, 6, 4, 3), dens=1.6, keep=(0, 3, 6), cap=False)
    if B.lod < 2:
        for i, s in enumerate((-1, 1)):
            B.lathe(f'{key}/r{i}', [(r * .60, -.014), (r * .60, .014)], (x, y, z + s * h / 2), 'wood', (10, 6, 3, 3), cap='both')
        B.pole(key + '/cord', (x, y, z + h / 2), (x, y, z + h / 2 + .16), .005, mat='iron', segs=(4, 3, 3, 3))


def wall_banner(B, key, c, n, W, H, mask=None):
    """Hanging cloth on a rod, c = middle of the rod."""
    n = V3(*n); ex = np.cross(Z, n); c = V3(*c)

    def f(u, v):
        d = (H - v) / H
        return c + (u - W / 2)[..., None] * ex + (v - H)[..., None] * Z + ((.016 * np.sin(u / W * 11 + v * 2) + .012 * np.sin(v * 6)) * d + .012)[..., None] * n
    B.cloth(key, W, H, f, (8, 4, 1, 1), (8, 4, 1, 1), mask=mask, crests=[(W / 2, H * .60, W * .30)])
    if B.lod < 2:
        B.pole(key + '/rod', c - ex * (W / 2 + .05), c + ex * (W / 2 + .05), .016, mat='wood', segs=(6, 4, 3, 3), cap='both')


# ---------------------------------------------------------------- drill yard
def yari(B, key, p0, p1, far=1.6):
    p0, p1 = V3(*p0), V3(*p1)
    d = unit(p1 - p0)
    B.pole(key, p0, p1, .013, .011, 'wood', segs=(6, 4, 3, 3), far=far)
    B.lathe(key + '/h', [(.013, 0), (.013, .03), (.022, .045), (.017, .15), (.002, .22)], p1, 'steel', (4, 4, 3, 3), axis=d, cap=False, squash=.45, dens=1.6)


def bow(B, key, c, h=1.05):
    c = V3(*c)
    t = np.linspace(-1, 1, 9)
    pts = np.stack([c[0] + .085 * (1 - t * t) - .035 * t ** 6, np.full(9, c[1]), c[2] + t * h / 2], -1)
    pr = np.array([(-1, -1), (-1, 1), (1, 1), (1, -1), (-1, -1)]) * .008
    B.sweep(key, pts, pr, 'wood', (None,) * 4, (8, 4, 2, 1), up=(0, -1, 0))
    B.pole(key + '/s', pts[0], pts[-1], .003, mat='rope', segs=(3, 3, 3, 3))


def rack(B, key, x, y, z, kind):
    """Weapon rack against the front wall: five yari or five bows."""
    if B.lod > 1:
        return
    for sx in (-1, 1):
        B.beam(f'{key}/p{sx}', (x + sx * .36, y, z), (x + sx * .36, y, z + 1.0), .055, .055, 'wood', caps='1')
        B.beam(f'{key}/f{sx}', (x + sx * .36, y - .13, z + .03), (x + sx * .36, y + .10, z + .03), .06, .06, 'wood', caps='0')
    for i, zz in enumerate((.34, .84)):
        B.beam(f'{key}/r{i}', (x - .42, y - .03, z + zz), (x + .42, y - .03, z + zz), .035, .055, 'wood')
    for i in range(5):
        xx = x - .26 + i * .13
        if kind == 'yari':
            yari(B, f'{key}/w{i}', (xx, y - .10, z + .02), (xx + .02 * (i % 3 - 1), y - .055, z + 1.12 + .03 * (i % 2)))
        else:
            bow(B, f'{key}/w{i}', (xx - .02, y - .075, z + .60))


def straw_man(B, key, x, y, z=0.0, R=np.eye(3), sash=True):
    """Straw drill dummy with an old war hat. R tips it over about its foot."""
    o = V3(x, y, z)
    q = lambda *a: o + R @ V3(*a)
    up = R @ Z
    B.pole(key + '/post', q(0, 0, -.12), q(0, 0, 1.12), .034, .030, 'bark', segs=(7, 5, 3, 3), far=1.6)
    B.pole(key + '/arm', q(-.34, 0, .84), q(.34, 0, .84), .026, .026, 'bark', segs=(6, 4, 3, 3), far=1.6, cap='both', maxlod=2)
    B.lathe(key + '/body', [(.09, .30), (.145, .36), (.150, .55), (.135, .70), (.155, .84), (.10, .95), (.045, 1.0)], o, 'straw', (10, 7, 4, 3), axis=up, keep=(0, 2, 4, 6), cap='both')
    B.lathe(key + '/head', [(.04, 1.0), (.085, 1.05), (.09, 1.12), (.05, 1.19)], o, 'straw', (8, 6, 4, 3), axis=up, maxlod=1)
    B.lathe(key + '/hat', [(.185, 1.135), (.18, 1.145), (.10, 1.20), (.012, 1.255)], o, 'iron', (12, 7, 4, 3), axis=up, cap='both')
    for s in (-1, 1):
        a = R @ V3(s, 0, 0)
        B.lathe(f'{key}/a{s}', [(.05, .14), (.062, .19), (.055, .31), (.03, .35)], q(0, 0, .84), 'straw', (7, 5, 3, 3), axis=a, maxlod=1, cap='both')
    if sash:
        W, H = .20, .30
        c = q(0, -.158, .78)
        ex, uz, ny = R @ V3(1, 0, 0), up, R @ V3(0, -1, 0)
        B.cloth(key + '/sash', W, H, lambda u, v: c + (u - W / 2)[..., None] * ex + (v - H * .7)[..., None] * uz + (.012 * np.sin(u * 40) * (1 - v / H) + .004)[..., None] * ny,
                (4, 2, 1, 1), (3, 2, 1, 1), crests=[(W / 2, H * .5, .07)])


# ---------------------------------------------------------------- building site
def scaffold(B, key, xs, ys, h=2.45, levels=(1.0, 1.82), door=None):
    """Raw pole scaffold on the outline xs[0]..xs[1] by ys[0]..ys[1], lashed with rope, with plank walks."""
    r = rng(key)
    (x0, x1), (y0, y1) = xs, ys
    runs = [('S', V3(x0, y0, 0), V3(x1, y0, 0), 5), ('E', V3(x1, y0, 0), V3(x1, y1, 0), 4), ('W', V3(x0, y1, 0), V3(x0, y0, 0), 4)]
    for nm, a, b, n in runs:
        d = unit(b - a); out = np.cross(d, Z); L = np.linalg.norm(b - a)
        ts = np.linspace(0, 1, n)
        if nm == 'S':
            ts = np.array([0, .27, .73, 1.0])
        for i, t in enumerate(ts):
            if nm != 'S' and i in (0, len(ts) - 1) and not (nm == 'E' and i == len(ts) - 1) and not (nm == 'W' and i == 0):
                continue
            p = a + (b - a) * t
            lean = (r.rand(3) - .5) * .05 * V3(1, 1, 0)
            B.pole(f'{key}/{nm}{i}', p - Z * .15, p + lean + Z * (h + r.rand() * .25), .036, .028, 'bark', segs=(7, 5, 3, 3), far=1.4)
            if B.lod < 2:
                for j, z in enumerate(levels):
                    B.box(f'{key}/{nm}k{i}{j}', p + lean * z / h + Z * z, (.10, .10, .055), 'rope', faces='nsew', dens=.7, rot=.4)
        for j, z in enumerate(levels):
            e = d * .14
            q0, q1 = a - e + out * .045 + Z * (z + .02 * r.rand()), b + e + out * .045 + Z * (z + .03 * r.rand())
            B.pole(f'{key}/{nm}l{j}', q0, q1, .028, .024, 'bark', segs=(6, 4, 3, 3), far=1.4, cap='both')
        # one plank walk per side on the upper level, inside the poles
        z = levels[-1] + .045
        for j in range(2):
            c0, c1 = a + d * .05 - out * (.07 + .15 * j) + Z * z, b - d * (.05 + .12 * j) - out * (.07 + .15 * j) + Z * (z + .004)
            if nm != 'S':
                B.beam(f'{key}/{nm}w{j}', c0, c1, .135, .026, 'raw_wood', dens=.7, caps='01' if B.lod < 2 else '')
        if nm != 'S':
            B.pole(f'{key}/{nm}x', a + d * L * .06 + Z * .15 + out * .07, a + d * L * .62 + Z * (h - .1) + out * .07, .024, .02, 'bark', segs=(6, 4, 3, 3), far=1.4, cap='both')
    ladder(B, key + '/ladder', (x1 - .55, y0 - .38, 0), (x1 - .55, y0 + .02, 1.95))


def ladder(B, key, a, b, w=.32):
    a, b = V3(*a), V3(*b)
    for s in (-1, 1):
        B.pole(f'{key}/{s}', a + [s * w / 2, 0, 0], b + [s * w / 2 * .9, 0, 0], .022, .018, 'bark', segs=(6, 4, 3, 3), far=1.4)
    n = 7
    for i in range(n):
        if B.lod < 2:
            p = a + (b - a) * (i + .7) / n
            B.pole(f'{key}/r{i}', p - [w / 2 + .03, 0, 0], p + [w / 2 + .03, 0, 0], .014, mat='bark', segs=(5, 3, 3, 3), cap='both')


def log_pile(B, key, c, L, rot, n=5, r=.075, mat='bark'):
    c = V3(*c); R = rotz(rot); q = rng(key)
    k, row, z = 0, max(2, int(np.ceil((np.sqrt(8 * n + 1) - 1) / 2))), r
    while k < n and row > 0:
        for i in range(row):
            if k >= n:
                break
            o = c + R @ V3((q.rand() - .5) * .12, (i - (row - 1) / 2) * 2.04 * r, z)
            d = R @ V3(1, 0, 0) * L / 2
            B.pole(f'{key}/{k}', o - d, o + d, r * (.88 + .2 * q.rand()), r * .85, mat, segs=(8, 6, 4, 3), far=1.0, cap='both')
            k += 1
        row -= 1; z += r * 1.75


def plank_pile(B, key, c, L, rot, n=6):
    c = V3(*c); q = rng(key)
    for i in range(n):
        R = rotz(rot + (q.rand() - .5) * .12)
        o = c + R @ V3((q.rand() - .5) * .1, (i % 2 - .5) * .19, .02 + (i // 2) * .034)
        d = R @ V3(L / 2, 0, 0)
        B.beam(f'{key}/{i}', o - d, o + d, .17, .03, 'raw_wood', dens=.8, faces='+-u')


def stone_pile(B, key, c, n=8, s=.24):
    c = V3(*c); q = rng(key)
    for i in range(n):
        lvl = 0 if i < n * .65 else 1
        a = i * 2.399
        rr = s * .62 * np.sqrt(i + .3) * (1 if lvl == 0 else .30)
        sz = s * (.75 + .5 * q.rand(3)) * [1.25, 1, .72]
        B.box(f'{key}/{i}', c + V3(np.cos(a) * rr, np.sin(a) * rr, s * .3 + lvl * s * .66), sz, 'stone_block', rot=q.rand() * 3, tilt=rotx((q.rand() - .5) * .3), nudge=.05, dens=.8, maxlod=3 if i < 3 else 2)


def tile_stack(B, key, c, rot, n=5):
    """Roof tiles waiting on end."""
    c = V3(*c); R = rotz(rot)
    for i in range(n):
        B.box(f'{key}/{i}', c + R @ V3((i - n / 2) * .125, .01 * (i % 2), .11), (.115, .19, .21), 'ridge', rot=rot + .03 * (i % 3 - 1), dens=.8, maxlod=2)


def sawhorse(B, key, c, rot):
    c = V3(*c); R = rotz(rot)
    if B.lod > 2:
        return
    B.beam(key + '/t', c + R @ V3(-.38, 0, .48), c + R @ V3(.38, 0, .48), .08, .07, 'raw_wood', dens=.8)
    for i, (a, b) in enumerate(((-1, -1), (-1, 1), (1, -1), (1, 1))):
        B.beam(f'{key}/{i}', c + R @ V3(a * .33, b * .17, 0), c + R @ V3(a * .27, b * .02, .46), .045, .045, 'raw_wood', caps='', dens=.7)
    B.beam(key + '/work', c + R @ V3(-.62, .02, .545), c + R @ V3(.55, .0, .545), .09, .07, 'raw_wood', dens=.8)


def bale(B, key, c, rot, L=.42, r=.13):
    c = V3(*c); d = rotz(rot) @ V3(1, 0, 0)
    B.lathe(key, [(r * .75, -L / 2), (r, -L / 2 + .04), (r * 1.03, 0), (r, L / 2 - .04), (r * .75, L / 2)], c + Z * r, 'straw', (9, 6, 4, 3), axis=d, cap='both', keep=(0, 2, 4), dens=.8)


def shards(B, key, c, n, spread, mats=('ridge', 'ridge', 'plaster', 'splinter'), size=.125, avoid=None):
    """Broken tiles, plaster and splinters lying about."""
    if B.lod > 1:
        return
    q = rng(key)
    for i in range(n):
        a, r = q.rand() * 6.283, np.sqrt(q.rand()) * spread
        o = V3(*c) + [np.cos(a) * r, np.sin(a) * r * .8, 0]
        sz = size * (.5 + .9 * q.rand(3)) * [1.3, 1, .28]
        if avoid is not None and avoid(o) or B.lod == 1 and i % 3:
            continue
        m = mats[i % len(mats)]
        B.box(f'shard/{m}{i % 9}', o + Z * sz[2] * .42, sz, m, rot=q.rand() * 6, tilt=rotx((q.rand() - .5) * .35) @ roty((q.rand() - .5) * .35), nudge=.025, dens=.7)
