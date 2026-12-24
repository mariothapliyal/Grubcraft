"""Shrine, rally pennant and the frontier sites, on today's Root rig (the pennant: Root, F0..F5). Glowing parts are the team mask."""
import sys
import numpy as np
from kit import *
from mats import *
from hamlet import logm, char, ash
from banners import lacquer, shards, rope_ring, banner_cloth, splint

V3 = lambda *a: np.array(a, float); TAU = 2 * np.pi
def glow(c): P = c.P.astype(float); n = noise(P, 14, 4, 3); k = cells(P, 26, 5); return dict(c=hx('#d6d0c8') * (.55 + .5 * n + .15 * k[:, 0])[:, None], h=n * .001, r=.18 + .2 * n, team=1, e=np.ones((len(P), 3)) * (.20 + .45 * n)[:, None])
def flame(c): P = c.P.astype(float); t = c.attr[:, 0]; s = strands(P, np.tile([0., 1, 0], (len(P), 1)), 30, .15, 8, 3); return dict(c=hx('#e6dfd2') * (.75 + .3 * s)[:, None], h=0, r=.6, team=1, e=np.ones((len(P), 3)) * (.75 * (1 - t * .5) + .3 * (s - .5))[:, None])
hide = lambda c: (lambda o, n: dict(c=o['c'] * hx('#e2c8a2') * (1.0 + .7 * n)[:, None], h=o['h'] + n * .004, r=.85 + 0 * n))(leather(c), noise(c.P.astype(float), 4, 5, 9))
bark = lambda c: (lambda q, n, m: dict(c=mix(tint(q[0], 'Bark014', hx('#5b4632'), 1.1) * (.7 + .6 * n)[:, None], hx('#5e6b30') * (.6 + .7 * n)[:, None], m * .8), h=(q[1] - .5) * .03 + n * .01, r=.93 + 0 * n))(boxmap(c, 'Bark014', .8, c.P, c.N), noise(c.P.astype(float), 6, 5, 3), ss(.52, .68, noise(c.P.astype(float), 3, 5, 31) + .15 * c.N[:, 1]))


def oldbone(c):
    """Titan bone left out for centuries: chalky, hairline cracks along the grain, brown in the hollows, lichen on top."""
    P = (c.P + seedoff(c)).astype(float); f = np.median(c.flow.astype(float), 0) if len(P) else V3(0, 1, 0); f = f / (np.linalg.norm(f) + 1e-9); Q = P - .82 * (P @ f)[:, None] * f
    n = noise(P, 3.5, 5, 6); g = noise(Q, 34, 4, 9); w = noise(Q, 11, 5, 12); cr = ss(.022, .004, np.abs(w - .5)) * ss(.44, .58, noise(P, 5, 4, 21)); fine = noise(P, 90, 3, 5)
    col = mix(hx('#a08c66'), hx('#ded2b6'), np.clip(.15 + 1.0 * n + .35 * (g - .5), 0, 1)); col = mix(col, hx('#7a6242'), ss(.56, .74, noise(P, 2.3, 5, 44)) * .55); col = mix(col, hx('#33271a'), cr * .8); col = mix(col, hx('#6d7440'), ss(.56, .68, noise(P, 4, 5, 33) + .12 * c.N[:, 1]) * .6)
    return dict(c=grime(c, col, .3, .6) * (.93 + .14 * fine)[:, None], h=(g - .5) * .006 + (n - .5) * .014 + (fine - .5) * .0015 - cr * .006, r=.72 + .15 * n)


def ground(r, h, mat, seed=1, m=48, wob=.10, rings=((1, -.03), (.97, .15), (.85, .6), (.6, .9), (.3, 1.), (.04, 1.)), amp=.03):
    a = np.arange(m) * TAU / m; R = []
    for k, y in rings: w = 1 + wob * (noise(np.stack([np.cos(a), np.sin(a), 0 * a], 1) + seed, 1.6, 3, seed) - .5) * 2; R.append(np.stack([r * k * w * np.cos(a), np.full(m, y * h if y > 0 else y), r * k * w * np.sin(a)], 1))
    R = np.array(R); R[2:, :, 1] += (noise(R[2:].reshape(-1, 3) + seed, 3.5, 4, seed).reshape(len(R) - 2, m) - .5) * amp * 2; R[2:, :, 1] = np.maximum(R[2:, :, 1], .004); o = loft(R, mat, crease=80, seed=seed, share=1.2); o.prism = loft(R[[0, 1, 3, 5]][:, ::5], mat, seed=seed); return o


def tufts(P, spots, n, seed, h=.12):
    rg = np.random.default_rng(seed); g = lambda c: dict(c=mix(hx('#3b4a1e'), hx('#9aa055'), c.attr[:, 0]) * (.8 + .3 * noise(c.P.astype(float), 30, 2, 3))[:, None], h=0, r=.9)
    for (x, y, z) in spots:
        for i in range(n): a = rg.uniform(0, TAU); d = V3(np.cos(a), 0, np.sin(a)); b = V3(x, y, z) + d * rg.uniform(0, .05); l = h * rg.uniform(.6, 1.3); P.append(tube([b, b + V3(0, l * .6, 0) + d * l * .15, b + V3(0, l, 0) + d * l * .5], [.0055, .0045, .0008], g, sides=3, n=4, squash=.4, prism=False, keep=0, share=.35, seed=i % 5))


def crystal(c, r, up, dn, seed, mat=glow, tilt=0, sides=6):
    rg = np.random.default_rng(seed); a = np.arange(sides) * TAU / sides + rg.uniform(-.15, .15, sides); k = rg.uniform(.85, 1.1, sides); q = lambda s, y, off=0: np.stack([s * r * k * np.cos(a), y + off * np.cos(a * 2 + 1), s * r * k * np.sin(a)], 1)
    R = [q(.04, -dn), q(.72, -dn * .45, r * .1), q(1, 0, r * .12), q(.93, up * .55, r * .25), q(.30, up * .93, r * .1), q(.05, up)]; return loft(np.array(R), mat, crease=18, seed=seed, share=1.3).move(T(c, rot((.3, 0, 1), tilt)))


def carve(pts, r, **kw): return tube(pts, r, glow, sides=6, n=max(3, len(pts) * 3 - 2), squash=.6, keep=2, **kw)


def shrine():
    P = [ground(.80, .10, 'turf', 2)]; rg = np.random.default_rng(4)
    for k in range(13): a = TAU * k / 13 + rg.uniform(-.12, .12); s = rg.uniform(.10, .17); P.append(rock((.68 * np.cos(a), .09 + s * .2, .68 * np.sin(a)), (s * 1.1, s * .85, s), 'stone' if k % 3 else 'darkstone', seed=k, tris=150, keep=2))
    for i, (r, y, h) in enumerate(((.53, .06, .16), (.44, .21, .14))):          # two worn steps, each of fitted blocks
        n = 9 - i; P.append(lathe([(r - .02, y), (r - .03, y + h - .02), (.05, y + h - .015)], 'darkstone', 14, keep=3))
        for k in range(n):
            a0, a1 = TAU * k / n + i * .3, TAU * (k + .94) / n + i * .3; t = np.linspace(a0, a1, 5); o = r * rg.uniform(.97, 1.04); y1 = y + h * rg.uniform(.93, 1.05); inn, out = r - .17, o; ring = lambda a: [(inn * np.cos(a), y, inn * np.sin(a)), (out * np.cos(a), y, out * np.sin(a)), (out * 1.0 * np.cos(a), y1 - .02, out * np.sin(a)), ((out - .02) * np.cos(a), y1, (out - .02) * np.sin(a)), (inn * np.cos(a), y1, inn * np.sin(a))]; P.append(loft(np.array([ring(a) for a in t]), 'stone', crease=35, seed=int(rg.integers(999)), keep=2))
    # the tooth: a leaning blade of Titan bone, grown not cut
    b = Body(); b.cone((0, .30, 0), (.0, .95, -.01), .30, .27, k=.08, sq=.60).cone((0, .95, -.01), (.025, 1.62, -.015), .27, .185, k=.08, sq=.62).ell((-.24, .42, -.06), (.13, .20, .13), k=.08).ell((.25, .40, .03), (.12, .17, .12), k=.08).cone((-.235, .5, -.02), (-.165, 1.55, -.02), .055, .045, k=.05).cone((.225, .5, .0), (.19, 1.55, -.02), .05, .045, k=.05)
    for s in (1, -1): b.chain([(s * .13, 1.55, -.01), (s * .27, 1.80, -.01), (s * .325, 2.02, 0), (s * .27, 2.22, .01), (s * .15, 2.37, .015)], [.105, .083, .066, .045, .012], k=.05)
    b.ell((.16, 1.17, .22), (.07, .10, .055), k=.02, cut=True).ell((-.26, .86, .13), (.05, .13, .05), k=.02, cut=True); V, F = b.mesh(.0105, 6000, .010, 7); q = Part(V, F, oldbone, crease=60, share=1.6); q.flow = np.tile([0., 1, 0], (len(V), 1)); P.append(q)
    P.append(crystal(V3(0, 2.06, .0), .135, .34, .27, 5, tilt=4)); P.append(crystal(V3(.10, 1.86, .03), .055, .16, .10, 8, tilt=-24)); P.append(crystal(V3(-.09, 1.85, -.02), .05, .15, .10, 9, tilt=28))
    # runes, sunk to the surface of the bone itself
    from scipy.spatial import cKDTree
    for sd in (1, -1):
        W = V[(np.sign(V[:, 2]) == sd)]; T_ = cKDTree(W[:, :2])
        def on(x, y): d, i = T_.query((x, y), k=6); return V3(x, y, sd * (np.max(np.abs(W[i, 2])) + .002))
        for ln in (((0, .50), (.012, .85), (0, 1.2), (.008, 1.50)), ((0, 1.26), (-.07, 1.36), (-.145, 1.44)), ((0, 1.26), (.07, 1.36), (.145, 1.44)), ((-.155, .80), (-.08, .89), (0, .97)), ((.155, .80), (.08, .89), (0, .97)), ((-.16, .60), (0, .62), (.16, .60))): P.append(carve([on(*p) for p in ln], [.013, .017, .013]))
        c = [on(.075 * np.cos(a), 1.10 + .075 * np.sin(a)) for a in np.linspace(0, TAU, 15)[:-1]]; P.append(tube(c, .010, glow, sides=6, closed=True, keep=1))
    for k in range(8): a = TAU * k / 8 + .2; P.append(box((.12, .035, .07), glow, (.50 * np.cos(a), .222, .50 * np.sin(a)), rot((0, 1, 0), 90 - np.degrees(a)), bevel=.01, keep=2, seed=k))
    # offerings
    for x, z, r, h in ((.33, .36, .045, .05), (-.30, .40, .055, .06)): P.append(lathe([(r * .5, 0), (r, h * .6), (r * 1.05, h), (r * .9, h), (r * .7, h * .5), (.005, h * .4)], lambda c: dict(c=mix(hx('#6d4632'), hx('#a8714e'), noise(c.P.astype(float), 20, 3, 3)), h=0, r=.6), 12, (x, .205, z), keep=1))
    for i in range(4): P.append(tube([(-.10 + i * .06, .355, .37), (-.10 + i * .06, .40 + .02 * (i % 2), .37)], [.014, .011], 'linen', sides=7, n=3, keep=1))
    tufts(P, [(.74 * np.cos(a), .03, .74 * np.sin(a)) for a in (.3, 1.4, 2.2, 3.3, 4.1, 5.2, 5.9)], 12, 3); return P, (9500, 3400, 1100, 320), 2048


def flag():
    P = [ground(.36, .05, 'earth', 3, 28)]; rg = np.random.default_rng(6)
    for k in range(9): a = TAU * k / 9 + rg.uniform(-.2, .2); s = rg.uniform(.075, .12); P.append(rock((.21 * np.cos(a), .06, .21 * np.sin(a)), (s * 1.1, s * .8, s), 'stone', seed=k + 3, tris=110, keep=1 if k % 2 else 2))
    for k in range(5): a = TAU * k / 5; s = rg.uniform(.07, .10); P.append(rock((.10 * np.cos(a), .15, .10 * np.sin(a)), (s, s * .8, s), 'darkstone', seed=k + 30, tris=100, keep=1 if k else 3))
    P.append(tube([(0, 0, 0), (.008, .9, 0), (-.004, 1.7, 0), (0, 2.38, 0)], [.040, .036, .032, .028], lacquer, sides=10, n=14, lump=.03, keep=3, prism=True)); b = Body(); b.ell((0, 2.455, 0), (.05, .058, .062), k=.02).ell((0, 2.425, .035), (.034, .032, .035), k=.02).ell((.02, 2.462, .055), (.013, .015, .02), k=.006, cut=True).ell((-.02, 2.462, .055), (.013, .015, .02), k=.006, cut=True); v, f = b.mesh(.005, 420); P.append(Part(v, f, oldbone, crease=60, keep=2))
    for y in (.75, 2.36): P.append(lathe([(.034, 0), (.040, .008), (.040, .035), (.034, .042)], 'iron', 10, (0, y - .02, 0), keep=1))
    nu, nv = 31, 11; G = np.zeros((nu, nv, 3))
    for i, u in enumerate(np.linspace(0, 1, nu)):
        for j, v in enumerate(np.linspace(0, 1, nv)): h = .72 * (1 - .38 * u); tail = .30 * (1 - abs(v * 2 - 1)) * ss(.62, 1, np.array(u)); G[i, j] = (.045 + 1.12 * u - tail, 2.32 - (.72 - h) * .5 - h * v, .012 * np.sin(u * 14 + v * 3) * u)
    cl = banner_cloth(1., '#ded8cb', .35); s = sheet(G, .009, cl, bone='cloth', crease=75, share=1.6, keep=3); s.prism = sheet(G[[0, 10, 20, 30]][:, [0, 5, 10]], .02, cl, bone='cloth'); P.append(s)
    for j in range(5): y = 2.30 - j * .155; P.append(tube([(.046 * np.cos(a) + .006, y, .046 * np.sin(a)) for a in np.linspace(0, TAU, 10)[:-1]], .006, 'rope', sides=5, closed=True, keep=1))
    return P, (4600, 1700, 560, 170), 1024


def wheel(P, c, rad, axis, seed, gone=()):
    O = ortho(axis); c = V3(*c); ax, u, v = O; m = 28; at = lambda r, a, x=0: c + ax * x + r * (u * np.cos(a) + v * np.sin(a))
    P.append(loft(np.array([[at(r, a, x) for r, x in ((rad, -.028), (rad, .028), (rad - .055, .026), (rad - .055, -.026))] for a in np.arange(m) * TAU / m]), 'plank', closed=True, crease=45, keep=2, seed=seed)); P.append(loft(np.array([[at(r, a, x) for r, x in ((rad + .010, -.025), (rad + .010, .025), (rad - .001, .027), (rad - .001, -.027))] for a in np.arange(m) * TAU / m]), 'iron', closed=True, crease=45, keep=1))
    for i in range(8):
        if i in gone: continue
        a = i * TAU / 8; P.append(tube([at(.04, a), at(rad * .5, a), at(rad - .05, a)], [.020, .015, .017], 'timber', sides=6, n=4, keep=2, seed=i))
    P.append(tube([c - ax * .06, c - ax * .02, c + ax * .02, c + ax * .07], [.048, .060, .060, .042], 'timber', sides=10, n=7, crease=60, keep=2))


def waystation():
    P = [ground(1.02, .02, 'earth', 5, amp=.008, wob=.2)]; rg = np.random.default_rng(8)
    P.append(tube([(-.70, 0, -.45), (-.665, .9, -.44), (-.62, 1.86, -.42)], [.085, .078, .070], 'timber', sides=9, n=10, lump=.06, keep=3)); P.append(tube([(-.78, 1.60, -.43), (-.4, 1.66, -.40), (-.06, 1.70, -.38)], [.040, .038, .032], 'timber', sides=8, n=6, lump=.06, keep=3)); P.append(tube([(-.655, 1.28, -.44), (-.36, 1.64, -.40)], .030, 'timber', sides=7, n=3, keep=2)); P += rope_ring(V3(-.64, 1.62, -.42), V3(1, .12, .1), .062, .010)
    # roof board of the way-sign, hanging by one nail
    P.append(box((.52, .17, .028), 'plank', (-.62, 1.17, -.345), rot((0, 0, 1), -34), bevel=.008, warp=.008, nx=4, seed=4, keep=2))
    P.append(tube([(-.13, 1.685, -.38), (-.13, 1.62, -.38), (-.14, 1.57, -.38)], .007, 'iron', sides=5, n=4, keep=1)); q = lambda *p, mat='iron', **k: lathe(p, mat, 8, (-.14, 1.30, -.38), **k); P += [q((.10, 0), (.10, .02), (.06, .03), (.01, .03), keep=2), q((.115, .235), (.075, .275), (.03, .295), (.028, .31), (.01, .31), keep=2), q((.01, .03), (.068, .035), (.075, .13), (.066, .235), (.01, .235), mat=glow, keep=3)]
    for k in range(4): a = k * TAU / 4 + .4; P.append(tube([(-.14 + .088 * np.cos(a), 1.315, -.38 + .088 * np.sin(a)), (-.14 + .088 * np.cos(a), 1.545, -.38 + .088 * np.sin(a))], .007, 'iron', sides=5, n=2, keep=1))
    P.append(tube([(.72, 0, -.55), (.74, .35, -.55), (.76, .66, -.55)], [.085, .08, .075], 'timber', sides=9, n=6, lump=.07, keep=3, seed=4)); P += shards(V3(.762, .66, -.55), V3(.05, 1, 0), .075, 9, .17, 5); P.append(tube([(.20, .085, -.82), (-.35, .085, -.76), (-.88, .09, -.72)], [.080, .076, .068], 'timber', sides=9, n=8, lump=.07, keep=3, seed=7)); P += shards(V3(.20, .085, -.82), V3(1, .05, -.1), .075, 9, .18, 6)
    # the cart, tipped on its broken side
    R = rot((0, 1, 0), 26) @ rot((0, 0, 1), -16) @ rot((1, 0, 0), 7); M = T((.30, .30, .25), R); S = lambda o: P.append(o.move(M)); 
    for i in range(5):
        if i == 3: S(box((.42, .035, .115), 'plank', (-.27, 0, -.24 + i * .12), bevel=.007, warp=.006, nx=3, seed=i, keep=2)); continue
        S(box((.98 - .05 * (i % 2), .035, .115), 'plank', (0, 0, -.24 + i * .12), bevel=.007, warp=.008, nx=4, seed=i, keep=2 if i % 2 else 3))
    for x in (-.36, .02, .38): S(box((.60, .05, .06), 'timber', (x, -.04, 0), rot((0, 1, 0), 90), bevel=.008, seed=9, keep=2))
    for s in (1, -1):
        for j in range(2):
            L = .98 if s < 0 or j == 0 else .55; S(box((L, .085, .026), 'plank', (-(0.98 - L) / 2, .075 + j * .092, s * .30), bevel=.006, warp=.007, nx=4, seed=20 + j + s, keep=2))
        for x in (-.42, .0, .42): S(box((.27, .045, .04), 'timber', (x, .095, s * .325), rot((0, 0, 1), 90), bevel=.007, seed=30 + s, keep=1))
    for j in range(2): S(box((.58, .085, .026), 'plank', (-.49, .075 + j * .092, 0), rot((0, 1, 0), 90), bevel=.006, seed=50 + j, keep=2))
    P.append(tube([(.62, .16, .07), (.86, .10, -.05), (1.08, .035, -.17)], [.034, .032, .028], 'timber', sides=7, n=5, lump=.06, keep=2)); P.append(tube([(.05, .33, .52), (.40, .24, -.05)], .026, 'iron', sides=8, n=2, keep=1))
    wheel(P, (.02, .345, .62), .335, (.45, .2, .9), 3); wheel(P, (-.56, .075, .50), .32, (.10, 1, -.05), 6, gone=(2, 3)); P.append(tube([(-.30, .045, .92), (-.08, .04, 1.0)], .015, 'timber', sides=6, n=2, keep=1))
    # ragged awning cloth over the fallen beam
    G = np.array([[(-.62 + .55 * u + .02 * np.sin(v * 9), .03 + .150 * np.exp(-((v - .45) / .22) ** 2) + .02 * np.sin(u * 14 + v * 5), -1.02 + .62 * v + .02 * np.sin(u * 11)) for u in np.linspace(0, 1, 15)] for v in np.linspace(0, 1, 13)]); from banners import ragged; G = ragged(G, 5, .3); s = sheet(G, .010, cloth_('#8d6f4e'), keep=2, crease=75, share=1.2); s.prism = sheet(G[::4][:, ::7], .03, cloth_('#8d6f4e')); P.append(s)
    for c, s in (((-.88, .07, .1), .13), ((.88, .05, .55), .11), ((.48, .045, -.78), .09), ((-.95, .04, -.25), .08), ((.1, .03, -.95), .06)): P.append(rock(c, (s, s * .7, s * .9), 'stone', seed=int(s * 99), tris=120, keep=2))
    for i in range(9): a = rg.uniform(0, TAU); r = rg.uniform(.4, .95); P.append(box((rg.uniform(.10, .24), .016, .04), 'plank', (r * np.cos(a), .03, r * np.sin(a)), rot((0, 1, 0), rg.uniform(0, 180)), bevel=.004, seed=i, keep=1 if i < 3 else 0))
    tufts(P, [(np.cos(a) * .92, .015, np.sin(a) * .92) for a in (.2, .9, 1.9, 2.6, 3.4, 4.4, 5.3)] + [(-.70, .015, -.36), (.72, .015, -.45)], 12, 5); return P, (13000, 4600, 1500, 420), 2048


def cache():
    P = []; rg = np.random.default_rng(3)
    for (x, y, z, s, t, lid) in ((-.45, .205, -.02, .40, 17, 0), (-.78, .155, .30, .30, -23, 1), (-.50, .55, -.02, .28, 46, 0)):
        M = T((x, y, z), rot((0, 1, 0), t)); h = s / 2; Q = [box((s * .92, s * .92, s * .92), 'darkwood' if not lid else 'plank', (0, 0, 0), keep=3, bevel=.006, seed=2)]
        for ax in range(4):
            R = rot((0, 1, 0), ax * 90)
            for i in range(4): Q.append(box((s * .98, s * .235, .018), 'pale', tuple(R @ V3(0, -h + s * .125 + i * s * .25, h - .010)), R, bevel=.005, warp=.003, nx=3, seed=int(rg.integers(999)), keep=1))
            for e in (-1, 1): Q.append(box((s * 1.0, s * .13, .018), 'timber', tuple(R @ V3(e * h * .86, 0, h + .007)), R @ rot((0, 0, 1), 90), bevel=.005, seed=int(rg.integers(999)), keep=2)); [Q.append(ball(tuple(R @ V3(e * h * .86, k * h * .75, h + .017)), (.007, .007, .007), 'iron', res=1, keep=0)) for k in (-1, 0, 1)]
            Q.append(beam(R @ V3(-h * .72, -h * .85, h + .004), R @ V3(h * .72, h * .85, h + .004), s * .12, .014, 'timber', tuple(R @ V3(0, 0, 1)), bevel=.004, seed=int(rg.integers(999)), keep=1))
        for i in range(4): Q.append(box((s * 1.03, .020, s * .25), 'pale', (0, h + .008, -h + s * .128 + i * s * .25), rot((0, 0, 1), rg.uniform(-.7, .7)), bevel=.005, nx=3, warp=.003, seed=int(rg.integers(999)), keep=2))
        for q in Q: P.append(q.move(M))
    b = Body(); b.ell((-.10, .17, -.16), (.19, .18, .18), k=.05).ell((-.12, .08, -.15), (.20, .085, .19), k=.06).cone((-.09, .30, -.16), (-.07, .37, -.15), .065, .038, k=.05).ell((-.06, .41, -.14), (.075, .035, .065), k=.015); v, f = b.mesh(.009, 1100, .008, 11); q = Part(v, f, 'sack', crease=180, keep=3); q.flow = np.tile([0, -1., 0], (len(v), 1)); P.append(q); P += rope_ring(V3(-.073, .372, -.15), V3(.2, 1, .1), .040, .008)
    P.append(tube([(-.17, .035, .16), (-.06, .032, .28), (.08, .03, .22), (.07, .03, .10), (-.05, .035, .08), (-.12, .05, .16), (-.02, .052, .23), (.05, .05, .17)], .016, 'rope', sides=7, n=30, keep=1)); return P, (6200, 2200, 720, 200), 1024


def barrow():
    P = [ground(1.13, .92, 'turf', 7, 56, .06, ((1, -.04), (.985, .05), (.93, .23), (.80, .52), (.62, .76), (.40, .92), (.18, .99), (.03, 1.)), .035)]; rg = np.random.default_rng(9)
    P.append(box((.72, .66, .30), 'darkstone', (0, .36, .90), rot((0, 0, 1), 90), bevel=.02, keep=3)) ; F = 1.055
    for s in (1, -1): P.append(box((.70, .235, .10), 'palestone', (s * .127, .355, F - .02), rot((0, 0, 1), 90), bevel=.016, warp=.006, nx=4, seed=5 + s, keep=3))
    P.append(box((.68, .020, .05), glow, (0, .355, F + .012), rot((0, 0, 1), 90), bevel=.006, keep=3))
    for z in (.34, .52):
        for s in (1, -1): P.append(carve([(s * .02, z + .065, F + .036), (s * .10, z + .02, F + .036), (s * .19, z - .055, F + .036)], [.012, .017, .010]))
    for s in (1, -1):
        b = Body(); b.chain([(s * .40, -.05, 1.05), (s * .425, .25, 1.06), (s * .40, .60, 1.03), (s * .33, .90, .97)], [.125, .100, .090, .085], k=.05).ell((s * .40, .06, 1.06), (.145, .12, .14), k=.05).ell((s * .335, .90, .97), (.11, .085, .11), k=.04); v, f = b.mesh(.012, 1000, .008, 9); q = Part(v, f, oldbone, crease=60, seed=2 + s, keep=3); q.flow = np.tile([0, 1., 0], (len(v), 1)); P.append(q)
    b = Body(); b.cone((-.44, .92, 1.0), (.44, .945, 1.0), .105, .10, k=.05, sq=.9).ell((-.48, .92, 1.0), (.085, .125, .13), k=.05).ell((.48, .945, 1.0), (.085, .125, .13), k=.05).ell((0, .97, .99), (.20, .10, .12), k=.05); v, f = b.mesh(.012, 1200, .008, 9); q = Part(v, f, oldbone, crease=60, seed=3, keep=3); q.flow = np.tile([1., 0, 0], (len(v), 1)); P.append(q); P.append(crystal(V3(0, .955, 1.095), .045, .06, .06, 3))
    P.append(box((.78, .07, .30), 'stone', (0, .03, 1.17), bevel=.025, warp=.02, nx=3, seed=6, keep=2))
    for k in range(17):          # kerb stones
        a = np.pi / 2 + .58 + (TAU - 1.16) * k / 16; s = rg.uniform(.10, .175); P.append(rock((1.09 * np.cos(a), s * .55, 1.09 * np.sin(a)), (s * .95, s * 1.15, s * .8), 'stone' if k % 3 else 'palestone', seed=k + 5, tris=130, keep=2))
    for s, y0 in ((1, .30), (-1, .30)): [P.append(rock((s * (.60 + i * .06), .12 + i * .17, .93 - i * .07), (.13, .095, .12), 'stone', seed=20 + i + s * 5, tris=120, keep=2)) for i in range(3)]
    for pts, r in (([(-.38, .66, -.15), (-.22, .98, -.21), (-.02, 1.20, -.26), (.18, 1.27, -.30)], [.080, .066, .045, .010]), ([(.45, .45, -.30), (.61, .80, -.36), (.68, 1.03, -.39), (.64, 1.15, -.40)], [.070, .056, .036, .008]), ([(-.62, .45, -.45), (-.76, .70, -.52), (-.78, .86, -.55)], [.05, .036, .006])): P.append(tube(pts, r, oldbone, sides=9, n=12, lump=.06, keep=3))
    tufts(P, [(rg.uniform(-.8, .8), 0, 0) for _ in range(0)] + [(r * np.cos(a), .92 * (1 - (r / 1.15) ** 2.2) - .03, r * np.sin(a)) for r, a in zip(rg.uniform(.2, .95, 26), rg.uniform(-3.6, .5, 26))], 11, 4, .11); return P, (12500, 4400, 1400, 400), 2048


def hollow():
    P = [ground(1.02, .02, 'earth', 4, amp=.008, wob=.2)]; rg = np.random.default_rng(2)
    P.append(tube([(-1.12, -.05, -.28), (-1.02, .55, -.42), (-.78, 1.05, -.54), (-.15, 1.47, -.62), (.50, 1.24, -.58), (.95, .50, -.36), (1.12, -.05, -.06)], [.20, .165, .15, .165, .14, .12, .135], bark, sides=14, n=30, lump=.10, seed=4, keep=3, share=1.3))
    for pts, r in (([(-.15, 1.45, -.62), (-.36, .75, -.94), (-.42, -.02, -1.12)], [.10, .08, .09]), ([(-.95, .72, -.48), (-1.1, .35, -.75), (-1.02, -.02, -.95)], [.075, .055, .05]), ([(.86, .70, -.42), (1.04, .30, -.62), (1.0, -.02, -.82)], [.06, .045, .045]), ([(-1.08, .22, -.32), (-1.18, .06, -.02), (-1.14, -.03, .22)], [.07, .05, .02]), ([(1.06, .20, -.18), (1.15, .06, .12), (1.06, -.03, .36)], [.06, .042, .015]), ([(.2, 1.42, -.62), (.32, 1.66, -.52), (.30, 1.86, -.46)], [.06, .036, .008]), ([(-.4, 1.40, -.58), (-.56, 1.66, -.62), (-.74, 1.80, -.56)], [.055, .034, .007])): P.append(tube(pts, r, bark, sides=9, n=12, lump=.12, seed=int(r[0] * 900), keep=2))
    for i in range(12): x = rg.uniform(-.7, .75); y = np.interp(x, [-.78, -.15, .5, .95], [.92, 1.33, 1.12, .42]); P.append(tube([(x, y, -.56), (x + .01, y - .10, -.53), (x + rg.uniform(-.03, .03), y - rg.uniform(.16, .30), -.54)], [.009, .006, .002], bark, sides=5, n=5, keep=0))
    # hide roof, sagging between its poles, laced on
    G = np.array([[V3(*[(1 - v) * a + v * b for a, b in zip((-.86 + 1.46 * u, 1.10 + .20 * np.sin(np.pi * u * .9) - .02, -.62 + .04 * np.sin(u * 7)), (-.90 + 1.72 * u, .10 + .035 * np.sin(u * 17), -1.16 + .05 * np.sin(u * 9)))]) + V3(0, -.075 * np.sin(np.pi * v) * (.6 + .4 * np.cos(u * TAU * 2.5)), .03 * np.sin(v * 8 + u * 5)) for u in np.linspace(0, 1, 22)] for v in np.linspace(0, 1, 13)]); s = sheet(G, .022, hide, crease=75, share=1.5, keep=3); s.prism = sheet(G[[0, 6, 12]][:, [0, 10, 21]], .035, hide); P.append(s)
    for u in (.04, .36, .68, .97): i = int(u * 21); P.append(tube([G[0, i] + V3(0, .05, .05), G[6, i] + V3(0, -.02, .02), G[12, i] + V3(0, -.06, -.03)], [.026, .024, .02], 'timber', sides=7, n=6, lump=.08, seed=i, keep=2 if i in (0, 20) else 1))
    for i in range(1, 21, 2): P.append(tube([G[0, i] + V3(.0, .035, .015), G[0, i] + V3(.02, .13, .12), G[0, i] + V3(.04, .02, .16), G[0, i] + V3(.05, -.04, .03)], .0065, 'rope', sides=5, n=8, keep=0))
    P.append(tube([(.64, 0, -.28), (.62, .55, -.42), (.58, 1.16, -.56)], [.038, .035, .030], 'timber', sides=8, n=6, lump=.08, keep=3))
    # bed roll, furs, pot, fire
    bl = cloth_('#6e6079', '#a08c74', sw=2.); P.append(tube([(-.58, .125, -.58), (.18, .125, -.64)], .118, bl, sides=14, n=9, lump=.05, keep=3, crease=75)); [P.append(tube([(x + .0, .125 + .125 * np.sin(a), -.60 - (x + .2) * .08 + .125 * np.cos(a)) for a in np.linspace(0, TAU, 13)[:-1]], .012, 'leather', sides=5, closed=True, keep=1)) for x in (-.42, .02)]
    P.append(ground(.0, 0, 'earth')) if False else None
    P.append(lathe([(.06, .02), (.125, .05), (.150, .12), (.135, .20), (.105, .235), (.125, .262), (.110, .262), (.095, .235), (.11, .14), (.02, .12)], 'iron', 16, (.62, .0, .05), keep=3, wob=.02)); P.append(tube([(.51, .25, .05), (.56, .37, .07), (.68, .37, .07), (.73, .25, .05)], .008, 'iron', sides=5, n=10, keep=1))
    for k in range(9): a = TAU * k / 9; s = rg.uniform(.07, .095); P.append(rock((-.10 + .285 * np.cos(a), .045, .42 + .285 * np.sin(a)), (s, s * .75, s * .85), 'darkstone' if k % 2 else 'stone', seed=k, tris=100, keep=2))
    q = ground(.235, .03, ash, 2, 24); P.append(q.move(T((-.10, .012, .42))))
    for k in range(5): a = TAU * k / 5 + .4; P.append(tube([(-.10 + .24 * np.cos(a), .045, .42 + .24 * np.sin(a)), (-.10 + .02 * np.cos(a), .15, .42 + .02 * np.sin(a))], [.034, .026], char, sides=7, n=4, lump=.12, seed=k, keep=2 if k < 3 else 1))
    for (x, z, r, h, l) in ((-.10, .42, .085, .46, .05), (-.02, .47, .055, .30, .05), (-.18, .38, .052, .28, -.05), (-.12, .50, .045, .22, .02), (-.05, .35, .045, .24, .03)): P.append(tube([(x, .05, z), (x + l * .4, .05 + h * .30, z), (x - l * .6, .05 + h * .65, z + .01), (x + l, .05 + h, z)], [r * .7, r, r * .55, .003], flame, sides=8, n=11, squash=.8, lump=.10, seed=int(r * 999), keep=3 if h > .29 else 1, crease=180))
    for i in range(3): P.append(tube([(.30 + i * .09, .0, .60), (.32 + i * .08, .30, .52)], .012, 'pale', sides=5, n=2, keep=0))
    P.append(box((.34, .16, .30), 'timber', (-.62, .08, .30), rot((0, 1, 0), 30), bevel=.02, warp=.02, nx=3, seed=8, keep=2)); tufts(P, [(np.cos(a) * .95, .015, np.sin(a) * .9) for a in (.2, .8, 1.6, 2.3, 2.9, 3.6, 4.3, 5.4)], 12, 6); return P, (13000, 4600, 1500, 420), 2048


ALL = {'shrine': (shrine, 'Shrine Stone'), 'flag': (flag, 'Rally Pennant'), 'waystation': (waystation, 'Waystation Ruin'), 'cache': (cache, 'Waystation Crates'), 'barrow': (barrow, 'Relic Barrow'), 'hollow': (hollow, 'Hermit Hollow')}
if __name__ == '__main__':
    for k in sys.argv[1:] or ALL:
        fn, nm = ALL[k]; P, bud, sz = fn(); rig = Rig(OLD + f'/landmarks/marks/{k}.glb')
        def w(P_, PI, parts):
            J = np.zeros((len(P_), 4), np.uint8); W = np.zeros((len(P_), 4), np.float32); W[:, 0] = 1; J[:, 0] = rig.i['Root']; c = np.isin(PI, [i for i, p in enumerate(parts) if p.bone == 'cloth'])
            if c.any():          # as today: each point between its two cloth bones, the hoist on the pole
                x = P_[c, 0] - .04; t = np.clip(x / 1.12 * 6 - .5, 0, 5); a = t.astype(int); b = np.minimum(a + 1, 5); f = t - a; r = np.clip(1 - x / (1.12 / 6), 0, 1); F = np.array([rig.i[f'F{i}'] for i in range(6)]); J[c] = np.stack([np.full(len(x), rig.i['Root']), F[a], F[b], 0 * a], 1); W[c] = np.stack([r, (1 - r) * (1 - f), (1 - r) * f, 0 * r], 1); W[c] /= W[c].sum(1, keepdims=True); J[W == 0] = 0
            return J, W
        build(nm.lower().replace(' ', '-'), P, bud, sz, rig, w, sub='marks', ao_dist=.4, emissive=k not in ('flag', 'cache'))
