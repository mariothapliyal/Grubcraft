"""Grubfolk hamlet: house, hut, barn, well, haystack, fence, stall. Footprints and doors as today (design/scenery/source/hamlet.py).
A `_damaged` look (burnt out) is built for the house, hut and barn."""
import sys
import numpy as np
from kit import *
from mats import *

V3 = lambda *a: np.array(a, float)
LIME = '#a9c94e'
mortar = stone_('#7d7462', .3)


def seam(c):      # grub-lime cord: the Grubfolk's stitching
    n = noise(c.P.astype(float), 60, 3, 3); return dict(c=mix(hx('#5c7426'), hx('#b9d75e'), n * 1.2 - .1), h=n * .002, r=.55 + 0 * n, e=hx(LIME) * (.10 + .10 * n)[:, None])
def glow(col, k): return lambda c: dict(c=hx(col) * (.75 + .4 * noise(c.P.astype(float), 25, 3, 3)[:, None]), h=0, r=.35, e=hx(col) * k * (.6 + .6 * noise(c.P.astype(float), 9, 3, 6)[:, None]))
limelamp = glow('#b8dc55', .9); window = glow('#e0a04a', .55)
char = lambda c: (lambda n, s: dict(c=mix(hx('#0f0c0a'), hx('#3b342e'), n * .8 + s * .5 - .3), h=n * .004 + s * .004, r=.95 - .25 * s))(cells(c.L.astype(float) + c.seed[:, None], 26, 4)[:, 1], strands(c.P.astype(float), c.flow.astype(float), 70, .2, 8, 3))
ash = lambda c: (lambda n: dict(c=mix(hx('#2a2622'), hx('#8d8780'), n * 1.3 - .2), h=n * .03, r=.97))(noise(c.P.astype(float), 9, 5, 4))
def soot(m):
    def f(c):
        r = m(c); n = noise(c.P.astype(float), 1.9, 5, 14); k = ss(.32, .62, n + ss(.2, 1.1, c.P[:, 1]) * .32 + .08); r['c'] = mix(r['c'], hx('#15110e'), k * .9); return r
    return f


def rrect(hx_, hz, r, m):
    """rounded rectangle, m points, counted so corners stay put between rings"""
    r = min(r, hx_ * .99, hz * .99); s = np.linspace(0, 1, m, endpoint=False); per = [2 * (hx_ - r), np.pi / 2 * r + 1e-9, 2 * (hz - r), np.pi / 2 * r + 1e-9] * 2; q = m // 4; out = []
    for k in range(4):
        a = k * np.pi / 2; cx, cz = [(1, 1), (-1, 1), (-1, -1), (1, -1)][k]; w = max(3, m // 12)
        for i in range(w): t = a + (np.pi / 2) * i / (w - 1); out.append((cx * (hx_ - r) + r * np.cos(t), cz * (hz - r) + r * np.sin(t)))
        nx, nz_ = [(-1, 1), (-1, -1), (1, -1), (1, 1)][k]; A = V3(*out[-1]); t = a + np.pi / 2; B_ = V3(nx * (hx_ - r) + r * np.cos(t), nz_ * (hz - r) + r * np.sin(t))
        for i in range(1, q - w + 1): out.append(tuple(A + (B_ - A) * i / (q - w + 1)))
    return np.array(out)


def thatched(P, hx_, hz, y0, y1, ridge, eave=.3, over=.16, thick=.24, m=80, seed=1, mat='thatch', round_=False, low=True, spars=True, p=(0, 0, 0)):
    """hipped (or round) thatch with a thick rounded eave, courses, ridge roll and hazel spars"""
    rg = np.random.default_rng(seed); ex, ez = hx_ + over, hz + over; prof = [(.90, y0 - eave * .3, 0), (.985, y0 - eave - .02, 0), (1.02, y0 - eave + thick * .30, 0), (1.015, y0 - eave + thick * .75, 0)]
    N = 9
    for i in range(1, N + 1):
        t = i / N; k = (1 - t); bump = .012 * (1 if i % 2 else -1); prof.append((k, None, t + bump * 0))
    R = []; top = y1; b0 = y0 - eave + thick * .75
    for k, y, t in prof:
        if y is None:
            tt = t; w = 1.015 * (1 - tt) ; e = (tt ** .92); yy = b0 + (top - b0) * e + .05 * np.sin(np.pi * tt); ax = ex * w + (hx_ * ridge) * tt; az = ez * w + .05 * tt
        else: ax, az, yy = ex * k, ez * k, y
        q = rrect(ax, az, max(.05, min(ax, az) * (.96 if round_ else .26)), m); ring = np.stack([q[:, 0], np.full(len(q), yy), q[:, 1]], 1); R.append(ring)
    R = np.array(R); f = noise(R.reshape(-1, 3) + seed * 3.3, 1.8, 3, seed).reshape(R.shape[:2]) - .5; R[..., 1] += f * .10 * np.linspace(.6, .4, len(R))[:, None]; g = noise(R.reshape(-1, 3) + seed, 7, 2, seed + 4).reshape(R.shape[:2]) - .5; R[1:4, :, 1] += g[1:4] * .10
    R += V3(*p); o = loft(R, mat, seed=seed, crease=75, share=1.6); o.flow *= -1; q = R[[1, 3, 6, -1]][:, ::max(1, R.shape[1] // 12)]; o.prism = loft(q, mat, seed=seed); o.prism.flow *= -1; P.append(o)
    if not round_:
        L = hx_ * ridge + .10; rl = [(x, y1 + .045 + .02 * np.sin(x * 5 + seed), 0) for x in np.linspace(-L, L, 5)]; rr = tube([V3(*a) + V3(*p) for a in rl], [.10, .115, .11, .115, .10], mat, sides=10, n=12, lump=.08, squash=.8, seed=seed); P.append(rr)
        if spars:
            sl = lambda tt: (b0 + (top - b0) * tt ** .92 + .05 * np.sin(np.pi * tt) + .015 - y1, (ez * 1.015 * (1 - tt) + .05 * tt + .03) / (ez / 1.31)); SP = (sl(.90), sl(.79))
            for s in (1, -1):
                for yy, zz in SP: P.append(tube([V3(x, y1 + yy + .01 * np.sin(x * 9), s * zz * (ez / 1.31)) + V3(*p) for x in np.linspace(-L * .98, L * .98, 5)], .011, 'timber', sides=5, n=9, keep=0))
                for i in range(7):
                    x = -L * .9 + i * L * 1.8 / 6
                    for d in (1, -1): P.append(tube([V3(x - d * L * .13, y1 + SP[0][0], s * SP[0][1] * (ez / 1.31)) + V3(*p), V3(x + d * L * .13, y1 + SP[1][0], s * SP[1][1] * (ez / 1.31)) + V3(*p)], .008, 'timber', sides=4, n=2, prism=False, keep=0))
        for i in range(5): x = -L * .85 + i * L * 1.7 / 4; P.append(tube([V3(x + .002 * np.sin(a), y1 + .045 + np.sin(a) * .105, np.cos(a) * .125) + V3(*p) for a in np.linspace(0, 2 * np.pi, 11)[:-1]], .013, 'rope', sides=5, closed=True, keep=0))
    # loose straws at the eave
    e = R[1]; n = len(e); per = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(np.concatenate([e, e[:1]]), axis=0), axis=1))]); c0 = e.mean(0); cnt = int(per[-1] / .052)
    for i in range(cnt):
        t = (i + rg.random()) * per[-1] / cnt; j = min(np.searchsorted(per, t) - 1, n - 1); j = max(j, 0); a = e[j] + (e[(j + 1) % n] - e[j]) * ((t - per[j]) / max(per[j + 1] - per[j], 1e-6)); od = nz((a - c0) * V3(1, 0, 1)); l = rg.uniform(.05, .13); a = a - od * rg.uniform(-.015, .05) + V3(0, .05, 0); d = V3(0, -1, 0) + od * rg.uniform(-.1, .35) + V3(rg.uniform(-.25, .25), 0, rg.uniform(-.25, .25)); P.append(tube([a, a + d * (l + .04)], [.014, .003], 'straw', sides=3, n=2, prism=False, keep=0, seed=i % 7, share=.3))
    if not low: return
    return o


def footing(P, hx_, hz, seed=3, h=.20, skip=(), round_=False, mat='stone', y=0):
    """a course of field stones round the wall foot; skip = x ranges left open on the front"""
    rg = np.random.default_rng(seed); q = rrect(hx_, hz, min(hx_, hz) * (.99 if round_ else .12), 160); d = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(np.concatenate([q, q[:1]]), axis=0), axis=1))]); t = 0
    while t < d[-1] - .1:
        w = rg.uniform(.17, .34); i = min(np.searchsorted(d, t + w / 2) - 1, 159); a = q[i]; dr = nz(q[(i + 1) % 160] - a); t += w * .93
        if a[1] > hz * .9 and any(l < a[0] < r for l, r in skip): continue
        hh = h * rg.uniform(.75, 1.15); o = rock((0, 0, 0), (w * .56, hh * .58, rg.uniform(.09, .13)), mat, seed=int(rg.integers(9999)), tris=70, keep=1, rough=.3); P.append(o.move(T((a[0], y + hh * .38, a[1]), rot((0, 1, 0), -np.degrees(np.arctan2(dr[1], dr[0]))))))
    s = loft(np.array([np.stack([c[:, 0], np.full(len(c), yy), c[:, 1]], 1) for c, yy in ((rrect(hx_ + .06, hz + .06, .15 if not round_ else hx_, 24), y - .02), (rrect(hx_ + .04, hz + .04, .15 if not round_ else hx_, 24), y + h))]), mat, seed=seed, crease=50); s.keep = 3; P.append(s)


def walls(P, hx_, hz, h, r=.10, m=96, mat='daub', seed=2, bulge=.03, cut=None):
    """one closed clay mass, hand-smoothed: bulges, slumps toward the foot"""
    R = []
    for y in np.linspace(0, h, 9): k = 1 + bulge * np.sin(np.pi * y / h); q = rrect(hx_ * k, hz * k, r if r < hx_ else hx_ * k, m); R.append(np.stack([q[:, 0], np.full(len(q), y), q[:, 1]], 1))
    R = np.array(R); n = nz(R * V3(1, 0, 1)); R += n * ((noise(R.reshape(-1, 3) + seed, 2.2, 3, seed).reshape(R.shape[:2]) - .5) * .07)[..., None]
    if cut: R[..., 1] = np.minimum(R[..., 1], cut(R[..., 0], R[..., 2]))
    o = loft(R, mat, seed=seed, crease=60); o.prism = loft(R[[0, -1]][:, ::max(1, R.shape[1] // 12)], mat, seed=seed); P.append(o); return o


def door(P, x, z, w, h, y0=0, R=None, planks=5, burnt=False):
    """arched plank door in a pegged frame, laced with lime cord; faces +Z in its own frame"""
    Q = []; rg = np.random.default_rng(int(abs(x) * 100) + 5); wd = 'darkwood'; r = w / 2; ys = h - r * .55
    top = lambda u: ys + r * .55 * np.sqrt(max(0, 1 - (u / r) ** 2))
    pw = w / planks
    for i in range(planks): u = -r + pw * (i + .5); t = min(top(u - pw * .45), top(u + pw * .45)) if False else (top(u - pw * .5) + top(u + pw * .5)) / 2; Q.append(box((t - .02, .045, pw * .95), 'plank' if not burnt else char, (u, t / 2 + .01, .0), np.stack([V3(0, 1, 0), V3(0, 0, 1), V3(1, 0, 0)], 1), bevel=.007, seed=int(rg.integers(999)), keep=1))
    Q.append(box((w * .96, top(0) * .93, .03), wd, (0, h * .47, -.01), keep=3, bevel=.005))
    for s in (-1, 1): Q.append(beam((s * (r + .05), 0, .02), (s * (r + .045), ys + .02, .02), .10, .10, 'timber', (0, 0, 1), seed=int(rg.integers(999)), bevel=.014, warp=.008, nx=3))
    A = [(-(r + .05), ys - .01, .02), (-r * .72, h + .015, .02), (0, h + .09, .02), (r * .72, h + .015, .02), (r + .05, ys - .01, .02)]; Q.append(tube(A, .058, 'timber', sides=8, n=13, squash=.95, side=(0, 0, 1), seed=8))
    if not burnt:
        for yy in (h * .22, h * .66):
            Q.append(box((w * .84, .012, .045), 'iron', (-.0, yy, .029), bevel=.004, keep=1, seed=3))
            for i in range(4): Q.append(ball((-w * .34 + i * w * .23, yy, .037), (.011, .011, .007), 'iron', res=1, keep=0))
        Q.append(tube([(r * .62 + .028 * np.cos(a), h * .45 + .028 * np.sin(a), .042) for a in np.linspace(0, 2 * np.pi, 11)[:-1]], .006, 'iron', sides=5, closed=True, keep=0))
        for i in range(8): yy = .12 + i * (h - .3) / 7; Q.append(tube([(-.028, yy, .026), (0, yy + .028, .040), (.028, yy + .055, .026)], .0085, seam, sides=5, n=4, keep=1)); Q.append(tube([(.028, yy, .026), (0, yy + .028, .038), (-.028, yy + .055, .026)], .0085, seam, sides=5, n=4, keep=0))
    for q in Q: P.append(q.move(T((x, y0, z), R)))


def shutter(P, x, y, z, w, h, R=None, ajar=22):
    Q = [box((w, h, .05), window, (0, h / 2, -.025), bevel=.005, keep=3)]
    for i in range(1, 3): Q.append(box((h, .022, .03), 'timber', (-w / 2 + i * w / 3, h / 2, .012), rot((0, 0, 1), 90), bevel=.004, keep=1, seed=i))
    Q.append(box((w, .022, .03), 'timber', (0, h * .52, .015), bevel=.004, keep=1))
    for a, b in (((-w / 2 - .05, -.02, 0), (w / 2 + .05, -.02, 0)), ((-w / 2 - .05, h + .02, 0), (w / 2 + .05, h + .02, 0)), ((-w / 2 - .02, 0, 0), (-w / 2 - .02, h, 0)), ((w / 2 + .02, 0, 0), (w / 2 + .02, h, 0))): Q.append(beam(a, b, .06, .075, 'timber', (0, 0, 1), bevel=.01, seed=int(abs(a[0] * 90 + a[1] * 50)) + 3, keep=2))
    for s in (-1, 1):
        for i in range(2): q = box((h * .98, .022, w / 4 * .95), 'plank', (s * w / 4 * (i + .5), h / 2, .0), np.stack([V3(0, 1, 0), V3(0, 0, 1), V3(1, 0, 0)], 1), bevel=.005, seed=11 + i + s, keep=2); Q.append(q.move(T((s * (w / 2 + .02), 0, .045), rot((0, 1, 0), s * ajar))))
    for q in Q: P.append(q.move(T((x, y, z), R)))


def lantern(P, x, y, z, R=None):
    Q = [tube([(0, .20, -.10), (0, .22, 0), (0, .19, .02)], .010, 'iron', sides=5, n=6, keep=1), lathe([(.012, .17), (.05, .15), (.055, .14), (.02, .138)], 'iron', 8, (0, 0, .02), keep=1), lathe([(.0, 0), (.035, .008), (.052, .06), (.045, .115), (.02, .14)], limelamp, 9, (0, 0, .02), keep=2)]
    for a in range(4): Q.append(tube([(.056 * np.cos(a * 1.571), .005, .02 + .056 * np.sin(a * 1.571)), (.056 * np.cos(a * 1.571), .145, .02 + .056 * np.sin(a * 1.571))], .0045, 'iron', sides=4, prism=False, keep=0))
    for q in Q: P.append(q.move(T((x, y, z), R)))


def chimney(P, x, z, y0, y1, w=.40, seed=1):
    rg = np.random.default_rng(seed); n = int((y1 - y0) / .115); P.append(box((y1 - y0, w * .90, w * .90), mortar, (x, (y0 + y1) / 2 - .02, z), rot((0, 0, 1), 90), keep=3, bevel=.03))
    for i in range(n):
        y = y0 + (i + .5) * (y1 - y0) / n; k = 1 - .10 * i / n + (.16 if i == n - 2 else 0)
        for s in range(4):
            u = [(1, 0), (0, 1), (-1, 0), (0, -1)][s]; ph = .5 if (i + s) % 2 else 0
            for j in range(2): l = w * (.62 if (j == 0) ^ (ph > 0) else .42) * k; o = (-w * k / 2 + l / 2) if j == 0 else (w * k / 2 - l / 2); P.append(rock((0, 0, 0), (l * .56, .072, .075), 'stone', seed=int(rg.integers(9999)), tris=44, keep=0 if y < y0 + .5 else 1, rough=.2, share=.6).move(T((x + u[0] * w * .43 * k - u[1] * o, y, z + u[1] * w * .43 * k + u[0] * o), rot((0, 1, 0), 90 - s * 90))))
    P.append(box((w * .45, .05, w * .45), black, (x, y1 + .0, z), keep=2, bevel=.01)); 
    for s in (-1, 1): P.append(rock((x + s * w * .3, y1 + .06, z), (.05, .07, .09), 'darkstone', seed=s + 5, tris=40, keep=1))
    P.append(box((w * 1.05, .035, w * .95), 'darkstone', (x, y1 + .14, z), rot((0, 0, 1), 3), bevel=.012, keep=2, warp=.01))


def logs(P, c, L, n, rows, axis, seed=1, r=.055):
    rg = np.random.default_rng(seed); ax = V3(*axis); sd = nz(np.cross(ax, V3(0, 1, 0)))
    for j in range(rows):
        for i in range(n - (j % 2)):
            q = r * rg.uniform(.8, 1.08); o = V3(*c) + sd * ((i - (n - 1) / 2 + .5 * (j % 2)) * r * 2.02) + V3(0, r + j * r * 1.72, 0); s = rg.uniform(-.03, .03); P.append(tube([o - ax * (L / 2 + s), o + ax * (L / 2 - s)], q, logm, sides=7, n=2, lump=.1, crease=50, seed=int(rg.integers(99)), keep=1))


def logm(c):
    end = ss(.8, .95, np.abs((c.N * c.flow).sum(1))); col, d, r = boxmap(c, 'Bark014', .5, c.P, c.N); n = noise(c.P.astype(float), 40, 3, 5); col = tint(col, 'Bark014', hx('#5a4635'), 1.2); rr = np.abs(np.sin(c.P.sum(1) * 150 + n * 3)); return dict(c=mix(col, mix(hx('#a67f4f'), hx('#c9a673'), rr * .5 + n * .5), end), h=(d - .5) * .012 * (1 - end), r=.9 + 0 * n)


def bucket(P, x, z, y=0, r=.13, h=.22, water=False):
    P.append(lathe([(r * .82, 0), (r * .95, h * .5), (r, h), (r * .88, h), (r * .80, h * .35 if not water else h * .8), (.01, h * .35 if not water else h * .8)], staves(r), 14, (x, y, z), keep=2))
    for yy, k in ((h * .2, .90), (h * .75, 1.0)): P.append(tube([(x + r * k * np.cos(a), y + yy, z + r * k * np.sin(a)) for a in np.linspace(0, 2 * np.pi, 15)[:-1]], .008, 'iron', sides=4, closed=True, keep=0, prism=False))
    P.append(tube([(x - r, y + h * .95, z), (x - r * .6, y + h * 1.5, z + .02), (x + r * .6, y + h * 1.5, z + .02), (x + r, y + h * .95, z)], .007, 'rope', sides=4, n=8, keep=0, prism=False))
def staves(r):
    def f(c): a = np.arctan2(c.L[:, 2], c.L[:, 0]); g = strands((c.L * [1, .3, 1]).astype(float), np.tile([0., 1, 0], (len(a), 1)), 90, .15, 8, 3); k = np.abs(np.sin(a * 7)); return dict(c=grime(c, mix(hx('#4a3421'), hx('#8a6a48'), g) * (.55 + .45 * ss(0, .2, k))[:, None], .06), h=ss(0, .2, k) * .004 + g * .002, r=.8 + 0 * a)
    return f


def sack(P, x, z, k, seed):
    P.append(lathe([(.09 * k, 0), (.135 * k, .03 * k), (.15 * k, .10 * k), (.14 * k, .20 * k), (.10 * k, .265 * k), (.045 * k, .295 * k), (.04 * k, .31 * k), (.085 * k, .37 * k), (.07 * k, .375 * k), (.01, .335 * k)], 'sack', 18, (x, 0, z), wob=.10, seed=seed, keep=2)); P.append(tube([(x + .046 * k * np.cos(a), .303 * k, z + .046 * k * np.sin(a)) for a in np.linspace(0, 6.28, 10)[:-1]], .009, 'rope', sides=5, closed=True, keep=0))


def frame(P, hx_, hz, h, seed=4, front_gap=None, mat='timber', bays=3):
    rg = np.random.default_rng(seed); sd = lambda: int(rg.integers(999)); kw = dict(bevel=.016, warp=.012, nx=4, keep=3)
    for sx in (-1, 1):
        for sz in (-1, 1): P.append(beam((sx * (hx_ - .01), .12, sz * (hz - .01)), (sx * (hx_ - .01), h - .06, sz * (hz - .01)), .15, .15, mat, (0, 0, 1), seed=sd(), **kw))
    for sz in (-1, 1):
        P.append(beam((-hx_ - .05, h - .05, sz * (hz + .02)), (hx_ + .05, h - .05, sz * (hz + .02)), .11, .12, mat, seed=sd(), **kw))
        xs = np.linspace(-hx_, hx_, bays + 1)[1:-1]
        for x in xs:
            if sz > 0 and front_gap and any(a < x < b for a, b in front_gap): continue
            P.append(beam((x, .15, sz * (hz + .025)), (x + rg.uniform(-.03, .03), h - .08, sz * (hz + .025)), .10, .09, mat, (0, 0, 1), seed=sd(), **{**kw, 'keep': 2}))
        for sx in (-1, 1):
            if sz > 0 and front_gap and any(a < sx * (hx_ - .3) < b for a, b in front_gap): continue
            P.append(beam((sx * (hx_ - .05), h * .52, sz * (hz + .025)), (sx * (hx_ - .48), h - .08, sz * (hz + .025)), .085, .075, mat, (0, 0, 1), seed=sd(), **{**kw, 'keep': 1}))
    for sx in (-1, 1):
        P.append(beam((sx * (hx_ + .02), h - .05, -hz), (sx * (hx_ + .02), h - .05, hz), .11, .12, mat, seed=sd(), **kw)); P.append(beam((sx * (hx_ + .025), .15, 0), (sx * (hx_ + .025), h - .08, 0), .10, .09, mat, (1, 0, 0), seed=sd(), **{**kw, 'keep': 1}))


def rafters(P, hx_, hz, h, y1, ridge, seed=6, frac=.8):
    """what fire leaves of a roof"""
    rg = np.random.default_rng(seed); L = hx_ * ridge; P.append(beam((-L - .1, y1 - .12, 0), (L * .35, y1 - .2, .02), .10, .12, char, seed=1, warp=.02, nx=4, keep=3)); P.append(beam((L * .5, h - .15, .25), (hx_ * .8, .30, -.35), .10, .11, char, seed=2, warp=.02, nx=4))
    for s in (-1, 1):
        for i, x in enumerate(np.linspace(-hx_ * .92, hx_ * .92, 8)):
            if rg.random() > frac: continue
            xr = np.clip(x, -L, L); e = V3(xr, y1 - .14, 0); a = V3(x, h - .02, s * (hz + .03)); k = 1.0 if x < L * .35 and rg.random() < .75 else rg.uniform(.3, .65); P.append(tube([a, a + (e - a) * k * .5 + V3(0, .02, 0), a + (e - a) * k], [.045, .042, .036 if k == 1 else .012], char, sides=6, n=5, lump=.15, seed=i, keep=3 if i % 2 else 2))
    for i in range(12): x, z = rg.uniform(-hx_ * .8, hx_ * .8), rg.uniform(-hz * .7, hz * .7); a = rg.uniform(0, 3.1); l = rg.uniform(.25, .7); P.append(beam((x - l * np.cos(a), .30 + rg.uniform(0, .1), z - l * np.sin(a) * .5), (x + l * np.cos(a), .32 + rg.uniform(0, .35), z + l * np.sin(a) * .5), .06, .06, char, seed=i, warp=.01, nx=2, keep=2 if i % 3 == 0 else 1))


def hollow(P, hx_, hz, cut, r=.10, t=.13, m=96, mat=None, seed=2):
    """broken shell of a clay house: standing walls with a ragged top, open inside"""
    mat = mat or soot(daub); o = rrect(hx_, hz, r if r < hx_ else hx_, m); i = rrect(hx_ - t, hz - t, max(.03, (r if r < hx_ else hx_) - t), m); top = cut(o[:, 0], o[:, 1]); f = lambda q, y: np.stack([q[:, 0], np.broadcast_to(y, len(q)), q[:, 1]], 1); R = [f(o, 0)] + [f(o, top * k) for k in (.25, .5, .75, .97)] + [f((o + i) / 2, top + .02)] + [f(i, top * k) for k in (.95, .6, .3)] + [f(i, 0)]; R = np.array(R)
    R[1:6] += (nz(R[1:6] * V3(1, 0, 1))) * ((noise(R[1:6].reshape(-1, 3) + seed, 3, 3, seed).reshape(5, -1) - .5) * .07)[..., None]; p = loft(R, mat, closed=True, seed=seed, crease=50); p.prism = loft(R[[0, 4, 6, 9]][:, ::4], mat, closed=True, seed=seed); P.append(p)


def heap(P, hx_, hz, h, seed=3, mat=ash):
    R = []
    for k, y in ((1, -.02), (.92, h * .35), (.7, h * .75), (.4, h), (.05, h * 1.05)): q = rrect(hx_ * k, hz * k, min(hx_, hz) * k * .6, 40); R.append(np.stack([q[:, 0], np.full(len(q), y), q[:, 1]], 1))
    R = np.array(R); R[1:, :, 1] += (noise(R[1:].reshape(-1, 3), 4, 3, seed).reshape(4, -1) - .5) * h; P.append(loft(R, mat, crease=80, seed=seed))


# ------------------------------------------------------------------ the buildings
def house(dmg=False):
    P = []; hx_, hz, H = 1.7, 1.15, 1.35
    footing(P, hx_ + .02, hz + .02, 3, .2, [(-1.12, -.38)])
    if not dmg:
        walls(P, hx_, hz, H); frame(P, hx_, hz, H, 4, [(-1.3, -.2), (.2, 1.6)], bays=4); thatched(P, hx_, hz, H, 2.55, .55, seed=8); door(P, -.75, hz + .07, .62, 1.02); shutter(P, .42, .66, hz + .075, .42, .36); shutter(P, 1.18, .66, hz + .075, .36, .36, ajar=60); lantern(P, -.27, .98, hz + .14); shutter(P, .3, .72, -hz - .075, .36, .32, rot((0, 1, 0), 180), 10); chimney(P, -1.05, -.55, 1.55, 2.95)
        # shed with the wood pile, open to the front
        for z in (-.72, .72): P.append(tube([(hx_ + .66, 0, z), (hx_ + .64, .85, z)], [.05, .042], 'timber', sides=7, n=4, lump=.1, seed=3))
        logs(P, (hx_ + .36, .0, 0), .52, 11, 6, (1, 0, 0), 4); G = np.array([[(x, 1.20 - (x - hx_) * .38 + .02 * np.sin(z * 7 + x * 9), z) for z in np.linspace(-.92, .92, 13)] for x in np.linspace(hx_ - .08, hx_ + .82, 6)]); s = sheet(G, .13, 'thatch', crease=70, seed=12); s.prism = sheet(G[[0, -1]][:, [0, 6, 12]], .14, 'thatch'); P.append(s)
        P.append(beam((hx_ + .65, .84, -.84), (hx_ + .65, .84, .84), .07, .08, 'timber', seed=8, keep=2)); bucket(P, -1.42, hz + .22, r=.11, h=.2)
        P.append(box((.62, .07, .24), 'stone', (-.75, .03, hz + .22), bevel=.025, warp=.02, nx=3, seed=6, keep=2)); P.append(beam((.35, .30, hz + .26), (1.35, .30, hz + .26), .20, .045, 'plank', bevel=.01, seed=9, keep=2))
        for x in (.5, 1.2): P.append(box((.28, .06, .16), 'timber', (x, .14, hz + .26), rot((0, 0, 1), 90), bevel=.01, seed=4, keep=1))
        for x, k in ((.0, .9), (.11, 1), (.2, .8)): P.append(tube([(x, 1.10, hz + .10), (x + .01, .95 - .05 * k, hz + .12)], [.012, .035 * k], hay, sides=6, n=4, lump=.3, keep=0))
    else:
        cut = lambda x, z: np.clip(.95 + .42 * np.sin(x * 1.9 + z * 1.3 + 1.2) + (noise(np.stack([x * 1., 0 * x, z * 1.], 1).astype(float), 4.5, 3, 4) - .5) * .8 - .75 * ((np.abs(x + .75) < .34) & (z > .5)), .16, 1.38); hollow(P, hx_, hz, cut); frame(P, hx_, hz, H, 4, [(-1.3, -.2), (.2, 1.6)], mat=char, bays=4); rafters(P, hx_, hz, H, 2.45, .55); heap(P, hx_ - .15, hz - .15, .26); chimney(P, -1.05, -.55, .1, 2.85); door(P, -.75, hz + .03, .62, 1.02, burnt=True, R=rot((0, 1, 0), 0)) if False else None
        logs(P, (hx_ + .36, 0, 0), .5, 9, 2, (1, 0, 0), 4); g = np.random.default_rng(3)
        for i in range(26): a = g.uniform(0, 6.28); P.append(rock((np.cos(a) * (hx_ + g.uniform(-.4, .35)), .05, np.sin(a) * (hz + g.uniform(-.3, .4))), g.uniform(.05, .13, 3), soot(daub) if i % 2 else darkstone, seed=i, tris=36, keep=1 if i % 3 else 2))
    return P, (17000, 5500, 1700, 450)


def hut(dmg=False):
    P = []; R, H = 1.32, 1.45; footing(P, R + .02, R + .02, 7, .2, [(-.36, .36)], True)
    if not dmg:
        walls(P, R, R, H, r=9, seed=5, m=72); thatched(P, R, R, H, 3.0, 0, eave=.16, over=.42, m=72, seed=5, round_=True); door(P, 0, R + .015, .64, 1.03); lantern(P, -.52, 1.0, R + .02, rot((0, 1, 0), -20)); shutter(P, .93, .78, 1.0, .36, .32, rot((0, 1, 0), 43)); shutter(P, -1.2, .78, -.62, .34, .3, rot((0, 1, 0), 242), 8); chimney(P, .45, -.5, 2.0, 3.12, .34)
        for a in (20, 62, 118, 150, 205, 250, 290, 335): r = np.radians(a); P.append(tube([(R * 1.02 * np.sin(r), .15, R * 1.02 * np.cos(r)), (R * 1.055 * np.sin(r), .75, R * 1.055 * np.cos(r)), (R * 1.02 * np.sin(r), H, R * 1.02 * np.cos(r))], .045, 'timber', sides=7, n=6, lump=.1, seed=a, keep=2))
        for i, a in enumerate((40, 180, 270)):       # lime lacing on the clay
            for j in range(7): r = np.radians(a + 3 * np.sin(j)); y = .35 + j * .13; q = R * 1.045; P.append(tube([(q * np.sin(r - .04), y, q * np.cos(r - .04)), (q * 1.012 * np.sin(r), y + .04, q * 1.012 * np.cos(r)), (q * np.sin(r + .04), y + .08, q * np.cos(r + .04))], .011, seam, sides=5, n=4, keep=1))
        P.append(tube([(.13 * np.cos(a), 2.78, .13 * np.sin(a)) for a in np.linspace(0, 6.28, 13)[:-1]], .02, 'rope', sides=6, closed=True, keep=1)); P.append(tube([(0, 2.8, 0), (.02, 3.12, .0)], [.10, .03], 'straw', sides=8, n=4, lump=.15)); P.append(box((.66, .07, .26), 'stone', (0, .03, R + .22), bevel=.025, warp=.02, nx=3, seed=6, keep=2)); bucket(P, .62, R + .06, r=.10, h=.18)
    else:
        cut = lambda x, z: np.clip(.85 + .5 * np.sin(np.arctan2(z, x) * 2 + 1.2) + (noise(np.stack([x * 1., 0 * x, z * 1.], 1).astype(float), 4.5, 3, 4) - .5) * .9 - .8 * ((np.abs(x) < .33) & (z > .5)), .15, 1.45); hollow(P, R, R, cut, r=9, m=72); heap(P, R - .15, R - .15, .28)
        for i in range(9):
            a = i * .698 + .2; k = [1, .5, .9, .35, 1, .6, .3, 1, .45][i]; e = V3(.0, 2.75, 0); s = V3(R * 1.12 * np.sin(a), 1.31, R * 1.12 * np.cos(a)); P.append(tube([s, s + (e - s) * k * .5, s + (e - s) * k], [.045, .042, .035 if k == 1 else .012], char, sides=6, n=5, lump=.15, seed=i, keep=3 if i % 3 == 1 else 2))
        P.append(tube([((R + .02) * np.sin(a), 1.36 + .02 * np.sin(a * 3), (R + .02) * np.cos(a)) for a in np.linspace(0, 2 * np.pi, 17)[:-1]], .055, char, sides=6, closed=True, seed=3, keep=3))
        for a in (20, 100, 160, 220, 340): a = np.radians(a); P.append(tube([(R * 1.02 * np.sin(a), 0, R * 1.02 * np.cos(a)), (R * 1.02 * np.sin(a), 1.4, R * 1.02 * np.cos(a))], .05, char, sides=6, n=4, lump=.1, seed=5, keep=2))
        chimney(P, .45, -.5, .1, 2.2, .34); g = np.random.default_rng(5)
        for i in range(20): a = g.uniform(0, 6.28); r = R + g.uniform(-.2, .45); P.append(rock((np.cos(a) * r, .05, np.sin(a) * r), g.uniform(.05, .13, 3), soot(daub) if i % 2 else darkstone, seed=i, tris=36, keep=1 if i % 3 else 2))
        for i in range(7): a = g.uniform(0, 6.28); c = V3(np.cos(a) * .5, .3, np.sin(a) * .5); d = V3(np.cos(a * 2.3), .25, np.sin(a * 2.3)) * .5; P.append(beam(c - d, c + d, .06, .06, char, seed=i, keep=1))
    return P, (13000, 4200, 1300, 380)


def barn(dmg=False):
    P = []; hx_, hz, H, yr = 2.5, 1.6, 1.7, 3.0; footing(P, hx_, hz, 9, .24, [(-.8, .8)]); g = np.random.default_rng(12); W = 'plank' if not dmg else char
    P.append(box((hx_ * 2 - .1, H, hz * 2 - .1), 'darkwood', (0, H / 2, 0), keep=3, bevel=.01)) if not dmg else heap(P, hx_ - .2, hz - .2, .3)
    # upright boards, each its own
    def boards(a, b, n, h0, hf, keep=1):
        a, b = V3(*a), V3(*b); d = (b - a) / n; w = np.linalg.norm(d); ax = np.stack([V3(0, 1, 0), nz(d), np.cross(V3(0, 1, 0), nz(d))], 1)
        for i in range(n):
            c = a + d * (i + .5); 
            if np.allclose(a[2], b[2]) and a[2] > 0 and abs(c[0]) < .80 and h0 < 1: continue
            h = hf(c) + g.uniform(-.02, .0)
            if dmg: h *= np.clip(.55 + .5 * np.sin(c[0] * 1.7 + c[2] + 1) + g.uniform(-.25, .2), .1, 1)
            if h - h0 < .1: continue
            P.append(box((h - h0, w * .97, .035), W, c + V3(0, (h + h0) / 2, 0), ax, bevel=.006, warp=.006, nx=2, seed=int(g.integers(9999)), keep=keep, share=.7))
    boards((-hx_, 0, hz), (hx_, 0, hz), 26, .18, lambda c: H); boards((hx_, 0, -hz), (-hx_, 0, -hz), 26, .18, lambda c: H)
    gab = lambda c: H + (yr - H - .12) * (1 - abs(c[2]) / hz); boards((hx_, 0, hz), (hx_, 0, -hz), 17, .18, gab); boards((-hx_, 0, -hz), (-hx_, 0, hz), 17, .18, gab)
    frame(P, hx_ + .02, hz + .02, H, 14, [(-.95, .95)], mat='timber' if not dmg else char, bays=4)
    if not dmg:
        for s in (-1, 1): q = np.array([[(s * (hx_ - .06), H - .02, -hz + .05), (s * (hx_ - .06), H - .02, hz - .05)], [(s * (hx_ - .06), yr - .16, -.03), (s * (hx_ - .06), yr - .16, .03)]]); P.append(sheet(q, .06, 'darkwood'))
        ex, ez = hx_ + .28, hz + .36; 
        for s in (-1, 1):
            G = np.array([[(x, (H - .12) + (yr - H + .12) * v ** .95 + .05 * np.sin(np.pi * v) + .05 * (noise(np.array([[x, v * 2., s * 3.]]), 1.6, 3, 5)[0] - .5), s * (ez * (1 - v) + .02)) for x in np.linspace(-ex, ex, 19)] for v in np.linspace(0, 1, 9)]); o = sheet(G, .19, 'thatch', crease=75, seed=5 + s, share=1.5); o.flow *= -1; o.prism = sheet(G[[0, 4, 8]][:, [0, 9, 18]], .19, 'thatch'); o.prism.flow *= -1; P.append(o)
            for v in (.80, .88): P.append(tube([(x, (H - .12) + (yr - H + .12) * v + .15, s * (ez * (1 - v) + .07)) for x in np.linspace(-ex, ex, 7)], .013, 'timber', sides=5, n=13, keep=0))
            for i in range(80): x = g.uniform(-ex, ex); l = g.uniform(.05, .13); P.append(tube([(x, H - .15, s * (ez + .03)), (x + g.uniform(-.03, .03), H - .2 - l, s * (ez + .05))], [.015, .003], 'straw', sides=3, n=2, prism=False, keep=0, share=.3, seed=i % 5))
            P.append(beam((s * (ex - .04), H - .16, ez - .03), (s * (ex - .04), yr + .10, -.03), .05, .12, 'timber', bevel=.01, seed=21, keep=2)); P.append(beam((s * (ex - .04), H - .16, -ez + .03), (s * (ex - .04), yr + .10, .03), .05, .12, 'timber', bevel=.01, seed=22, keep=2))
        P.append(tube([(x, yr + .07 + .02 * np.sin(x * 3), 0) for x in np.linspace(-ex + .05, ex - .05, 7)], .13, 'thatch', sides=10, n=18, lump=.07, squash=.8, seed=3))
        for i in range(8): x = -ex + .35 + i * (2 * ex - .7) / 7; P.append(tube([(x, yr + .07 + np.sin(a) * .115, np.cos(a) * .14) for a in np.linspace(0, 2 * np.pi, 11)[:-1]], .014, 'rope', sides=5, closed=True, keep=0))
        # great doors, one ajar, laced with lime
        P.append(box((1.6, 1.36, .05), black, (0, .69, hz - .02), keep=2, bevel=.005))
        for s in (-1, 1):
            Q = [box((1.33, .042, .75 / 5 * .96), 'plank', (s * (.075 + i * .15), .69, 0), np.stack([V3(0, 1, 0), V3(0, 0, 1), V3(1, 0, 0)], 1), bevel=.007, seed=30 + i + s * 7, keep=1) for i in range(5)] + [box((.72, 1.3, .025), 'darkwood', (s * .375, .69, -.012), keep=3)]
            for y in (.22, 1.16): Q.append(box((.70, .12, .035), 'timber', (s * .375, y, .035), bevel=.01, seed=3, keep=2))
            Q.append(beam((s * .06, .28, .036), (s * .69, 1.10, .036), .11, .034, 'timber', (0, 0, 1), bevel=.01, seed=5, keep=2)); Q += [box((.5, .05, .012), 'iron', (s * .47, y, .058), bevel=.003, keep=0) for y in (.22, 1.16)]
            for i in range(9): y = .1 + i * .135; Q.append(tube([(s * .012, y, .028), (s * .045, y + .035, .042), (s * .075, y + .07, .028)], .010, seam, sides=5, n=4, keep=1))
            M = T((-s * .0, 0, 0)); h = V3(s * .76, 0, hz + .07)
            for q in Q: P.append(q.move(T(-V3(s * .75, 0, 0))).move(T(h, rot((0, 1, 0), 0 if s < 0 else 28))))
        for a, b in (((-.86, 0, hz + .06), (-.86, 1.46, hz + .06)), ((.86, 0, hz + .06), (.86, 1.46, hz + .06)), ((-1.0, 1.48, hz + .07), (1.0, 1.48, hz + .07))): P.append(beam(a, b, .15, .14, 'timber', (0, 0, 1), bevel=.018, warp=.01, nx=4, seed=int(a[0] * 10) + 20))
        P.append(box((.72, .02, .6), 'darkwood', (hx_ + .02, 2.12, 0), rot((0, 0, 1), 90), keep=1)); P.append(box((.62, .03, .05), 'timber', (hx_ + .05, 2.12, 0), rot((1, 0, 0), 40) @ rot((0, 0, 1), 90), keep=1)); lantern(P, 1.15, 1.05, hz + .15)
        for i in range(3): sack(P, 1.55 + .36 * i, hz + .32 - .06 * (i % 2), 1.45 + .1 * i, i)
        P.append(tube([(-1.5, 0, hz + .45), (-1.55, 1.35, hz + .10)], .018, 'pale', sides=6, keep=1)); [P.append(tube([(-1.55 + d, 1.33, hz + .11), (-1.55 + d * 1.4, 1.62, hz + .03)], [.009, .004], 'iron', sides=4, prism=False, keep=0)) for d in (-.07, 0, .07)]
    else:
        rafters(P, hx_, hz, H, yr, .95, frac=.85)
        for i in range(30): a = g.uniform(0, 6.28); P.append(rock((np.cos(a) * (hx_ + g.uniform(-.3, .5)), .05, np.sin(a) * (hz + g.uniform(-.2, .5))), g.uniform(.05, .13, 3), darkstone, seed=i, tris=36, keep=1 if i % 3 else 2))
    return P, (21000, 6800, 2100, 520)


def well():
    P = []; rg = np.random.default_rng(3)
    for j in range(4):
        n = 11; 
        for i in range(n): a = (i + .5 * (j % 2)) * 2 * np.pi / n; r = .60 - .008 * j; P.append(rock((0, 0, 0), (.185, .098, .115), 'stone', seed=int(rg.integers(9999)), tris=80, keep=1, rough=.22).move(T((r * np.sin(a), .09 + j * .165, r * np.cos(a)), rot((0, 1, 0), np.degrees(a)))))
    P.append(lathe([(.60, -.02), (.61, .68), (.50, .70), (.49, .35), (.01, .35)], 'darkstone', 20, keep=3)); P.append(lathe([(.49, .30), (.49, .40), (.01, .405)], lambda c: dict(c=np.tile(hx('#1b2a2c'), (len(c.P), 1)), h=noise(c.P.astype(float), 12, 2, 3) * .004, r=.05), 20, keep=2))
    for s in (-1, 1): P.append(beam((s * .60, 0, 0), (s * .57, 1.60, 0), .11, .11, 'timber', (0, 0, 1), seed=5 + s, bevel=.015, warp=.012, nx=4)); P.append(beam((s * .585, 1.18, 0), (s * .34, 1.50, 0), .06, .06, 'timber', (0, 0, 1), seed=8 + s, keep=1))
    P.append(tube([(-.78, 1.28, 0), (.78, 1.28, 0)], .035, 'timber', sides=8, n=2)); P.append(tube([(-.26, 1.28, 0), (.26, 1.28, 0)], .062, 'plank', sides=10, n=2, crease=50, keep=2)); P.append(tube([(.78, 1.28, 0), (.80, 1.10, .10), (.98, 1.09, .10)], .016, 'iron', sides=6, n=7, keep=1))
    for i in range(7): P.append(tube([(-.16 + i * .05 + .004 * np.sin(a), 1.28 + .072 * np.sin(a), .072 * np.cos(a)) for a in np.linspace(0, 6.28, 11)[:-1]], .014, 'rope', sides=5, closed=True, keep=0))
    P.append(tube([(.06, 1.26, .07), (.06, .98, .07)], .011, 'rope', sides=5, n=3, keep=2)); bucket(P, .06, .07, .70, .12, .2, True); thatched(P, .78, .55, 1.62, 2.02, .55, eave=.10, over=.14, thick=.14, m=60, seed=21); lantern(P, -.36, 1.12, .0); bucket(P, .85, .35, 0, .12, .2)
    return P, (9500, 3000, 950, 280)


def haystack():
    P = []; rg = np.random.default_rng(4); R = []
    for r, y in ((.80, 0), (.95, .10), (1.02, .35), (1.03, .70), (.93, 1.08), (.70, 1.46), (.40, 1.76), (.12, 1.95)): a = np.arange(40) * 2 * np.pi / 40; R.append(np.stack([r * np.cos(a), np.full(40, y), r * np.sin(a)], 1))
    R = np.array(R); n = noise(R.reshape(-1, 3), 2.6, 4, 3).reshape(8, 40) - .5; R += nz(R - [0, .7, 0]) * (n * .24)[..., None] * (R[..., 1:2] > .01); R[..., 1] = np.maximum(R[..., 1], -.03 + .03 * (R[..., 1] > .05)); b = loft(R, 'hay', seed=1); b.flow = nz(b.flow * -1 + .25 * np.stack([np.sin(b.V[:, 2] * 5), 0 * b.V[:, 0], np.cos(b.V[:, 0] * 5)], 1)); b.prism = loft(R[::1][:, ::3], 'hay'); P.append(b); P.append(tube([(0, 1.7, 0), (.03, 2.36, .01)], [.034, .022], 'timber', sides=7, n=5, lump=.08))
    for i in range(420):
        a = rg.uniform(0, 6.28); y = rg.uniform(.02, 1.85); r = np.interp(y, [0, .35, .7, 1.08, 1.46, 1.76, 1.95], [.86, 1.02, 1.03, .93, .70, .40, .12]) + .0; o = V3(np.cos(a), .15, np.sin(a)); p = V3(r * np.cos(a), y, r * np.sin(a)); d = nz(V3(0, -1, 0) + o * rg.uniform(.15, .7) + rg.uniform(-.7, .7, 3)); l = rg.uniform(.08, .22); P.append(tube([p - o * .04, p + d * l * .5 + o * .01, p + d * l], [.009, .007, .002], 'straw', sides=3, n=3, prism=False, keep=0, share=.2, seed=i % 9))
    for k in range(4): a = k * 1.571 + .4; P.append(tube([(.12 * np.cos(a), 1.93, .12 * np.sin(a)), (.72 * np.cos(a), 1.5, .72 * np.sin(a)), (1.0 * np.cos(a), .95, 1.0 * np.sin(a)), (1.06 * np.cos(a), .72, 1.06 * np.sin(a))], .014, 'rope', sides=5, n=12, keep=1)); P.append(rock((1.08 * np.cos(a), .66, 1.08 * np.sin(a)), (.07, .09, .07), 'stone', seed=k, tris=50, keep=1))
    P.append(tube([(.98, .02, .72), (.72, 1.42, .42)], .017, 'pale', sides=6, keep=1))
    for i in range(16): a = rg.uniform(0, 6.28); r = rg.uniform(1.0, 1.25); p = V3(r * np.cos(a), .012, r * np.sin(a)); d = rg.uniform(-.12, .12, 3) * [1, 0, 1]; P.append(tube([p - d, p + d], [.007, .004], 'straw', sides=3, n=2, prism=False, keep=0, share=.2))
    return P, (9000, 2600, 700, 200)


def fence():
    P = []; rg = np.random.default_rng(13); n = 7; xs = np.linspace(-1, 1, n)
    for i, x in enumerate(xs): h = .80 + rg.uniform(-.07, .07); P.append(tube([(x, -.05, 0), (x + rg.uniform(-.015, .015), h * .5, rg.uniform(-.01, .01)), (x + rg.uniform(-.02, .02), h, 0)], [.034, .031, .020], logm, sides=7, n=5, lump=.10, seed=i, crease=60, keep=3 if i % 2 == 0 else 2))
    for j in range(13):
        y = .09 + j * .046; r = rg.uniform(.013, .019); ph = j % 2; pts = []
        for k in range(n * 2 - 1): x = -1 + k * 2 / (n * 2 - 2); z = (0 if k % 2 else (.042 if (k // 2 + ph) % 2 else -.042)); pts.append((x, y + rg.uniform(-.006, .006), z))
        pts = [(-1.05 - rg.uniform(0, .05), y, -pts[0][2] * .3)] + pts + [(1.05 + rg.uniform(0, .05), y, -pts[-1][2] * .3)]; P.append(tube(pts, [r, r * 1.05, r * .75], withy, sides=5, n=30, lump=.06, seed=j, keep=1, prism=False))
    low = [box((2.1, .56, .07), withy, (0, .37, 0), bevel=.01, seed=2)]; low[0].flow[:] = [1, 0, 0]; return P, (6000, 2400, 220, 90), low
def withy(c):
    P = c.P.astype(float); g = strands(P, c.flow.astype(float), 130, .2, 10, 3); n = noise(P, 9, 3, 4); row = np.abs(np.sin(P[:, 1] * np.pi / .046)) if np.any(c.ext) else 1 + 0 * n; al = np.sign(np.sin(P[:, 0] * np.pi * 3) * np.sin(P[:, 1] * np.pi / .092)) if np.any(c.ext) else 0 * n
    return dict(c=mix(hx('#4b3825'), hx('#93754e'), g * .7 + n * .4 + al * .12) * (.45 + .55 * ss(.05, .5, row))[:, None], h=g * .001 + row * .006 * (np.any(c.ext)), r=.88 + 0 * n)


def awning(c):
    P = c.P.astype(float); st = ss(-.06, .06, np.sin((c.attr[:, 1] * 6.05) * 2 * np.pi)); w = np.abs(np.sin(P[:, 0] * 560)) * .5 + np.abs(np.sin(c.attr[:, 0] * 900)) * .5; n = noise(P, 3, 5, 4); col = mix(hx('#8f4634'), hx('#d3c5a2'), st) * (.78 + .2 * w + .25 * (n - .4))[:, None]; pt = (np.abs(P[:, 0] + .45) < .13) & (np.abs(c.attr[:, 0] - .45) < .13); col = mix(col, hx('#a08a62') * (.7 + .2 * w)[:, None], pt * 1.); col = mix(col, hx('#6b5a40'), ss(.6, .8, noise(P, 2, 4, 9)) * .4); return dict(c=col, h=w * .0006 + pt * .003, r=.94 + 0 * n)


def stall():
    P = []; rg = np.random.default_rng(6)
    for i in range(4): P.append(box((1.94, .045, .215), 'plank', (0, .775, -.335 + i * .223), bevel=.009, warp=.006, nx=3, seed=i + 3, keep=2 if i % 2 else 3))
    for sx in (-1, 1):
        for sz in (-1, 1): P.append(tube([(sx * .86, 0, sz * .38), (sx * .82, .76, sz * .34)], [.042, .038], 'timber', sides=7, n=3, lump=.08, seed=3))
        P.append(beam((sx * .84, .66, -.42), (sx * .84, .66, .42), .06, .07, 'timber', seed=4, keep=1)); P.append(tube([(sx * .98, 0, -.50), (sx * .97, 2.02, -.52)], [.05, .042], 'timber', sides=8, n=5, lump=.07, seed=6)); P.append(tube([(sx * 1.0, .0, .60), (sx * 1.02, 1.58, .74)], [.036, .028], 'timber', sides=7, n=4, lump=.08, seed=9, keep=2)); P.append(tube([(sx * .97, 1.93, -.52), (sx * 1.03, 1.70, .13), (sx * 1.05, 1.53, .76)], .022, 'timber', sides=6, n=3, keep=1))
    P.append(tube([(-1.12, 2.0, -.53), (1.12, 2.0, -.53)], .032, 'timber', sides=7, n=3)); P.append(tube([(-1.12, 1.57, .76), (1.12, 1.57, .76)], .026, 'timber', sides=6, n=3, keep=2)); P.append(beam((-.84, .30, 0), (.84, .30, 0), .05, .07, 'timber', seed=7, keep=1))
    U, V_ = np.linspace(0, 1, 13), np.linspace(0, 1, 25); G = np.array([[(-1.16 + 2.32 * v + 0, (2.045 - .45 * u - .075 * np.sin(np.pi * u) * (.7 + .3 * np.sin(v * 9)) - .02 * np.sin(np.pi * 3 * v) * u) if u <= 1 else 0, -.56 + 1.36 * u) for v in V_] for u in U]); vl = np.array([[(-1.16 + 2.32 * v, 1.595 - d * (.20 + .055 * abs(np.sin(v * np.pi * 6))), .805 + .03 * np.sin(v * 23) * d) for v in V_] for d in (.5, 1)]); G = np.concatenate([G, vl]); s = sheet(G, .012, awning, share=1.5); s.prism = sheet(G[[0, 6, 12, 14]][:, ::12], .03, awning); P.append(s)
    # goods
    for i, (x, w) in enumerate(((-.66, .38), (-.16, .38))):
        for s in (-1, 1): P.append(box((w, .13, .018), 'pale', (x, .87, .06 + s * .19), bevel=.004, seed=i + 3, keep=1)); P.append(box((.38, .13, .018), 'pale', (x + s * w / 2, .87, .06), rot((0, 1, 0), 90), bevel=.004, seed=i + 8, keep=1))
        P.append(box((w, .10, .38), 'sack', (x, .85, .06), keep=3))
        for k in range(17): c = V3(x + rg.uniform(-.14, .14), .925 + rg.uniform(0, .035), .06 + rg.uniform(-.14, .14)); r = rg.uniform(.036, .046); P.append(ball(c, (r, r * .9, r), (lambda q: dict(c=mix(hx('#8f2f22'), hx('#c98f35'), noise(q.P.astype(float), 9, 3, 5) * 1.6 - .4), h=0, r=.38)) if i == 0 else (lambda q: dict(c=mix(hx('#6b7a35'), hx('#b9a95a'), noise(q.P.astype(float), 11, 3, 8) * 1.4 - .2), h=np.abs(np.sin(np.arctan2(q.L[:, 2], q.L[:, 0]) * 5)) * .004, r=.6)), res=1, keep=1 if k < 9 else 0))
    for x, z, k in ((.32, .02, 1), (.62, -.14, 1.1)): P.append(lathe([(.10 * k, .0), (.135 * k, .05), (.14 * k, .14), (.115 * k, .20), (.10 * k, .22), (.125 * k, .27), (.09 * k, .265), (.02, .23)], 'sack', 14, (x, .80, z), wob=.06, seed=int(x * 50), keep=3)); P.append(tube([(x + .108 * k * np.cos(a), 1.015, z + .108 * k * np.sin(a)) for a in np.linspace(0, 6.28, 12)[:-1]], .009, 'rope', sides=5, closed=True, keep=0))
    P.append(lathe([(.075, 0), (.10, .06), (.085, .15), (.045, .19), (.055, .22), (.035, .22), (.02, .15)], lambda c: dict(c=mix(hx('#7a4a30'), hx('#a56a45'), noise(c.P.astype(float), 8, 4, 3)), h=np.sin(c.L[:, 1] * 260) * .001, r=.55), 14, (.86, .80, .16), keep=2)); lantern(P, -.7, 1.38, .60); lantern(P, .75, 1.38, .60)
    for i in range(3): P.append(tube([(.25 + i * .16, 1.62, .55), (.25 + i * .16, 1.40, .56)], [.012, .035], hay, sides=6, n=4, lump=.3, keep=1, seed=i))
    sack(P, -1.2, -.1, 1.5, 4); P.append(box((.36, .3, .3), 'plank', (1.18, .15, -.12), rot((0, 1, 0), 14), seed=5, keep=2)); return P, (12000, 3900, 1250, 380)


ALL = {'grubfolk-house': house, 'grubfolk-hut': hut, 'grubfolk-barn': barn, 'grubfolk-well': well, 'haystack': haystack, 'wattle-fence': fence, 'market-stall': stall}
if __name__ == '__main__':
    for n in sys.argv[1:] or ALL:
        r = ALL[n](); d = {'damaged': ALL[n](True)} if n in ('grubfolk-house', 'grubfolk-hut', 'grubfolk-barn') else None
        build(n, r[0], r[1], 2048 if n != 'wattle-fence' else 1024, low=r[2] if len(r) > 2 else (), looks=d, sub='hamlet', ao_dist=.7, emissive=n not in ('wattle-fence', 'haystack'))
