"""Morale banners: wavering, routing, shattered (a fallen standard). Foot of the pole at the origin."""
import sys
import numpy as np
from kit import *
from mats import *

V3 = lambda *a: np.array(a, float)
def banner_cloth(team, base='#e4dfd2', dirt=.5):
    def f(c):
        P = c.P.astype(float); u, v = c.attr[:, 0], c.attr[:, 1]; w = np.where(np.floor(u * 190) % 2 == np.floor(v * 420) % 2, .5 + .5 * np.abs(np.sin(u * 190 * np.pi)), .5 + .5 * np.abs(np.sin(v * 420 * np.pi))); n = noise(P, 5, 5, 3); s = strands(P, c.flow.astype(float), 16, .4, 14, 5)
        col = hx(base) * (.74 + .18 * w + .22 * (n - .4) + .14 * (s - .5))[:, None]; mud = ss(.55, 1.0, v + (n - .5) * .7) * dirt; col = mix(col, hx('#75644c'), mud * .75); st = ss(.60, .72, noise(P, 3.1, 5, 40)) * dirt; col = mix(col, hx('#8a7454'), st * .5)
        hem = np.maximum(ss(.05, .04, u), ss(.95, .96, u)); col = mix(col, col * .72, hem); sti = (np.abs(np.sin(v * 260)) > .5) * (np.abs(np.abs(u - .5) - .458) < .004); col = mix(col, hx('#4a4034'), sti * .8)
        return dict(c=col * (.66 + .34 * ss(.1, .75, c.ao))[:, None], h=w * .0005 + s * .006 + hem * .002, r=.92 + 0 * n, team=team * (1 - .45 * mud))
    return f


def lacquer(c):
    P = c.P.astype(float); g = strands(P, c.flow.astype(float), 110, .3, 16, 3); n = noise(P, 14, 4, 4); w = ss(.62, .72, n + (g - .5) * .3); col = mix(hx('#2b1a12') * (.7 + .6 * g)[:, None], hx('#7a5a3c') * (.6 + .6 * g)[:, None], w); return dict(c=grime(c, col, .1, .4), h=g * .001 - w * .0008, r=.42 + .45 * w)


def splint(c): P = c.P.astype(float); g = strands(P, c.flow.astype(float), 160, .2, 14, 3); return dict(c=mix(hx('#9a7446'), hx('#e2c694'), g), h=g * .003, r=.9 + 0 * g)


def shards(p, d, r, n, L, seed, mat=splint):
    """fresh splinters at a break: p the middle of the break, d the way it points"""
    rg = np.random.default_rng(seed); O = ortho(d); P = []
    for i in range(n): a = i * 2 * np.pi / n + rg.uniform(-.3, .3); o = O[1] * np.cos(a) + O[2] * np.sin(a); b = p + o * r * rg.uniform(.3, .75) - O[0] * .05; l = L * rg.uniform(.35, 1); P.append(tube([b, b + O[0] * (.05 + l * .5) + o * .003, b + O[0] * (.05 + l) + o * rg.uniform(0, .02)], [r * .42, r * .30, .0015], mat, sides=5, n=4, squash=.55, seed=i, keep=1, crease=40))
    return P


def ragged(G, seed, amp, bite=()):
    """shorten each column of a cloth grid (rows go down) so the bottom edge is torn"""
    rg = np.random.default_rng(seed); n, m = G.shape[:2]; out = G.copy(); t = np.linspace(0, n - 1, n)
    for j in range(m):
        cut = 1 - amp * rg.random() ** 1.5
        for u0, w, d in bite: cut -= d * max(0, 1 - abs(j / (m - 1) - u0) / w)
        q = t * max(.1, cut)
        for a in range(3): out[:, j, a] = np.interp(q, t, G[:, j, a])
    return out


def cloth_part(G, mat, th=.009, step=(4, 5), **kw):
    s = sheet(G, th, mat, crease=70, share=1.6, **kw); a = np.unique(np.r_[0:G.shape[0]:step[0], G.shape[0] - 1]); b = np.unique(np.r_[0:G.shape[1]:step[1], G.shape[1] - 1]); s.prism = sheet(G[a][:, b], .03, mat, **kw)
    for q in (s, s.prism): q.attr = q.attr[:, [1, 0, 2]]
    return s


def rope_ring(c, d, r, w=.010, turns=3, **kw):
    O = ortho(d); return [tube([c + O[0] * (i - turns / 2) * w * 1.7 + r * (O[1] * np.cos(a) + O[2] * np.sin(a)) for a in np.linspace(0, 2 * np.pi, 11)[:-1]], w, 'rope', sides=5, closed=True, keep=1, prism=False, **kw) for i in range(turns)]


def wavering():
    R = rot((0, 0, 1), -20); Q = lambda x, y, z=0.: R @ V3(x, y, z); d = Q(0, 1); e = Q(1, 0); A = Q(0, 3.0); P = []
    P.append(tube([Q(0, -.1), Q(.01, 1.0), Q(-.005, 2.1, .005), Q(0, 3.22)], [.042, .038, .033, .027], lacquer, sides=10, n=14, lump=.04, seed=3, keep=3)); P.append(tube([A - e * .13, A + e * .3 + V3(0, -.008, 0), A + e * .73], [.022, .024, .018], lacquer, sides=8, n=8, lump=.05, keep=3)); P += rope_ring(A, e, .040) + rope_ring(A + V3(0, 0, 0), d, .044)
    P.append(lathe([(.030, 0), (.034, .02), (.022, .035), (.040, .07), (.034, .11), (.012, .15), (.003, .19)], 'iron', 12, keep=2).move(T(Q(0, 3.20), R)))
    for y in (.02, .9): P.append(lathe([(.044 - y * .004, 0), (.047 - y * .004, .01), (.047 - y * .004, .05), (.043 - y * .004, .06)], 'iron', 10, keep=1).move(T(Q(0, y), R)))
    nu, nv = 17, 30; G = np.zeros((nv, nu, 3))
    for i, v in enumerate(np.linspace(0, 1, nv)):
        for j, u in enumerate(np.linspace(0, 1, nu)):
            an = .85 * v ** 1.1 + .18 * np.sin(3 * v + .5); dx = (u - .5) * .58; s = .03 + u * .58 - dx * (1 - np.cos(an)); fold = .038 * np.sin(u * 15 + v * 3.5) * (.25 + v) * (1 - .3 * v); y = dx * np.sin(an) - .03 - .16 * v ** 1.3 * (.65 + .35 * np.sin(np.pi * 1.2 * u + .6)) + .04 * np.sin(6 * u + 4 * v) * v + fold; p = A + e * s; G[i, j] = (p[0] + .05 * v * np.sin(3 * v), p[1] - .02 - 1.36 * v - .03 * v * u, -y)
    P.append(cloth_part(ragged(G, 3, .10, [(1.0, .5, .55), (.32, .06, .22)]), banner_cloth(1.), keep=3))
    for j in np.linspace(.03, .97, 7): p = A + e * (.03 + j * .58); P.append(tube([p + d * .026 + V3(0, 0, .0), p + V3(0, 0, .028), p - d * .035, p + V3(0, 0, -.026)], .006, 'rope', sides=5, closed=True, keep=0))
    t = A - e * .08; P.append(tube([t, t + V3(-.06, -.08, .14), t + V3(-.16, -.22, .30), t + V3(-.24, -.42, .34), t + V3(-.20, -.60, .22), t + V3(-.30, -.70, .14)], [.011, .010, .009, .008, .006], 'rope', sides=6, n=22, keep=1)); return P, None


def routing():
    R = rot((0, 0, 1), 30); Q = lambda x, y, z=0.: R @ V3(x, y, z); P = []; d = Q(0, 1); rg = np.random.default_rng(5)
    P.append(tube([Q(0, -.05), Q(.008, 1.), Q(-.006, 2.), Q(0, 2.86)], [.042, .038, .034, .031], 'timber', sides=10, n=14, lump=.07, seed=9, keep=3)); P += shards(Q(0, 2.86), d, .034, 9, .20, 4)
    b = Body(); b.cone(Q(0, 2.05), Q(0, 2.42), .050, .054, k=.02).ell(Q(.05, 2.24, .03), (.06, .055, .05), k=.03).ell(Q(-.01, 2.34, .05), (.045, .05, .04), k=.03); v, f = b.mesh(.007, 500, .008, 22); rag = banner_cloth(0., '#efece2', .55); P.append(Part(v, f, linen, crease=180, keep=3)); P += rope_ring(Q(0, 2.12), d, .060, .007)
    dn = nz(V3(1, -.45, -.15))
    for k, (dz, az, L, hw, wob, drop, ph) in enumerate(((2.18, 0, .74, .10, .07, .12, 0), (2.36, 1.9, .55, .085, .09, .08, 1), (2.06, -1.2, .95, .078, .12, .38, 2), (2.30, .9, .42, .07, .06, .05, .5), (2.12, 2.9, .60, .058, .10, .24, 3))):
        k0 = Q(np.cos(az) * .05, dz, -np.sin(az) * .05); G = []; n = 20
        for t in np.linspace(0, 1, n):
            c = k0 + dn * L * t + V3(0, -drop * t * t, -wob * np.sin(7 * t + ph) * t); w = hw * (.35 + .75 * ss(0, .25, t)) * (1 - .35 * t) * (1 + .10 * np.sin(t * 23 + k)); tw = .6 * np.sin(4 * t + ph); up = nz(V3(.35, .9, 0) * np.cos(tw) + V3(0, 0, 1) * np.sin(tw)); G.append([c + up * w * q + V3(0, 0, .018 * np.sin(q * 5 + t * 9 + ph)) for q in np.linspace(-1, 1, 7)])
        G = ragged(np.array(G), k + 2, .28); P.append(cloth_part(G, rag, .008, (7, 3), keep=3 if k in (0, 2) else 2))
    return P, None


def shattered():
    P = []; rg = np.random.default_rng(8)
    P.append(tube([(0, -.05, 0), (.018, .4, 0), (0, .86, 0)], [.046, .043, .040], lacquer, sides=10, n=8, lump=.05, keep=3)); P += shards(V3(0, .86, 0), V3(.15, 1, 0), .040, 10, .22, 7)
    h = [(.24, .045, 0), (.9, .042, -.14), (1.5, .045, -.24), (2.1, .05, -.40), (2.42, .04, -.46)]; P.append(tube(h, [.038, .036, .034, .031, .028], lacquer, sides=9, n=14, lump=.04, keep=3)); P += shards(V3(.24, .045, 0), V3(-1, .05, .2), .036, 8, .18, 9)
    P.append(lathe([(.030, 0), (.034, .02), (.022, .035), (.040, .07), (.034, .11), (.012, .15), (.003, .19)], 'iron', 12, keep=1).move(T((2.41, .042, -.458), rot((0, 0, 1), -88) if False else rot((0, 1, 0), 12) @ rot((0, 0, 1), -90))))
    P.append(tube([(1.92, .09, -.06), (2.02, .085, -.36), (2.12, .07, -.72)], [.020, .023, .017], lacquer, sides=8, n=6, lump=.05, keep=2)); P += rope_ring(V3(2.02, .075, -.37), V3(.3, 0, -1), .042)
    nu, nv = 24, 30; G = np.zeros((nv, nu, 3))       # cloth across the ground and over the pole
    for i, v in enumerate(np.linspace(0, 1, nv)):
        for j, u in enumerate(np.linspace(0, 1, nu)):
            x = .42 + 1.28 * v + .10 * np.sin(u * 5) + .05 * np.sin(v * 11 + u * 3); z = .52 - .92 * u - .12 * v + .06 * np.sin(v * 7 + 1); zp = np.interp(x, [a[0] for a in h], [a[2] for a in h]); over = .085 * np.exp(-((z - zp) / .11) ** 2); f = .055 * max(0, np.sin(9 * v + 4.5 * u + .6)) * (.5 + .5 * np.cos(5 * u - 3 * v)) + .035 * max(0, np.sin(14 * u - 6 * v + 1)); G[i, j] = (x, .014 + max(over, f) + .25 * min(over, f), z)
    P.append(cloth_part(ragged(G, 12, .14, [(.12, .16, .30), (.7, .05, .2)]), banner_cloth(1., dirt=.8), .010, (4, 4), keep=3)); return P, None


ALL = {'banner-wavering': (wavering, (3800, 1400, 420, 110)), 'banner-routing': (routing, (3600, 1300, 380, 110)), 'banner-shattered': (shattered, (4200, 1500, 420, 120))}
if __name__ == '__main__':
    for n in sys.argv[1:] or ALL: build(n, ALL[n][0]()[0], ALL[n][1], 1024, sub='banners', ao_dist=.3)
