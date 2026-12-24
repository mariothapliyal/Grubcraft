"""The Titan's Heart, rebuilt for the realistic art set on its first skeleton and clips (Idle, Cheer).

    python titan_heart.py OUT_DIR [--size 2048] [--holes]

A half-buried heart of bare muscle breaking out of the ground inside a ring of old ribs, crusted with stone, its
thick vessels running back into the earth. Solid parts stay within 1.75 of the middle, 4.4 high, as before.
The team mask marks the veins and cracks the game lights in the holder's colour."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from titan_parts import *
RIG = os.environ.get('RIG', '/mnt/project-files/assets-src/grubcraft/landmarks/heart/heart.glb')
cr = Creature('heart', RIG); rg = np.random.default_rng(17)
PR = np.array([(-.2, .34, .0, .25, .22), (.25, .27, .0, .55, .48), (.8, .17, .0, .86, .74), (1.45, .06, .02, 1.10, .94), (2.05, -.03, .03, 1.15, .98), (2.55, -.07, .04, 1.00, .85), (2.95, -.08, .05, .72, .62), (3.15, -.08, .05, .42, .38)])
PF = PchipInterpolator(PR[:, 0], PR[:, 1:]); G = .88; Z0, Z1 = -.2, 3.15
wrap = lambda x: np.mod(x + np.pi, 2 * np.pi) - np.pi
def furrow(a, z): return np.exp(-(wrap(a + 1.25 + .28 * (2.0 - z)) / .17) ** 2) + .8 * np.exp(-(wrap(a - 1.9 + .2 * (2.0 - z)) / .17) ** 2)       # between the chambers, front and back
def groove(a, z): return np.exp(-((z - 2.42 - .10 * np.sin(a * 2 + 1)) / .10) ** 2)               # the ring furrow under the upper chambers
def S(a, z, o=0.0):
    if np.ndim(a) == 0 and np.ndim(z) == 0: return S(np.array([a]), np.array([z]), o)[0]
    a, z = np.broadcast_arrays(np.asarray(a, float), np.asarray(z, float)); q = PF(np.clip(z, Z0, Z1)); c, s = np.cos(a), np.sin(a); fb = np.abs(np.sin((a * 9 + z * 5) / 2))
    k = 1 - .13 * furrow(a, z) - .07 * groove(a, z) + .030 * (fb ** .6 - .6) + .05 * noise(np.stack([c, s, z * .7], -1), .7, 3, 2) + .05 * np.exp(-((z - 1.5) / .5) ** 2) * np.cos(a - 3.6)
    return np.stack([q[..., 0] + c * (q[..., 2] * G * k + o), q[..., 1] + s * (q[..., 3] * G * k + o), z], -1)
low = lambda X: clamp((.6 - X[:, 2]) / .6)
BW = lambda X: dict(Root=low(X), Body=1 - low(X))
def organ(u, v):
    z = Z0 + (Z1 - Z0) * clamp((v - .03) / .94); k = np.minimum(clamp(v / .03), clamp((1 - v) / .03))[..., None]; p = S(2 * np.pi * u, z); q = PF(z); c = np.stack([q[..., 0], q[..., 1], z], -1); return c + (p - c) * k
kv = lambda n: np.r_[0, .03, np.linspace(.03, .97, n)[1:-1], .97, 1]
def of(u, v):
    a, z = 2 * np.pi * u, Z0 + (Z1 - Z0) * clamp((v - .03) / .94); return dict(fib=(a * 9 + z * 5) / (2 * np.pi) * 2, fat=clamp(1.1 * furrow(a, z) * smooth(.9, 1.5, z) + 1.0 * groove(a, z)), dirt=smooth(.75, .25, z))
cr.add('Organ', organ, [(64, kv(32)), (36, kv(20)), (16, kv(9)), (8, kv(4))], muscle(tone=('#321012', '#84362f'), veins=.42, amp=.013), BW, feat=of, dens=1.25)
# ---- upper chambers with their ruffled ears
for n, c, r, sd in (('L', (-.54, .12, 2.75), (.47, .43, .43), 1), ('R', (.45, .20, 2.85), (.43, .41, .39), 2)):
    def xs(p, sd=sd): a = np.arctan2(p[..., 1], p[..., 0]); return 1 + .07 * np.abs(np.sin(a * 4 + p[..., 2] * 3 + sd)) ** .6 + .08 * noise(p, .8, sd, 2) - .04
    cr.add('Atrium' + n, blob(c, r, xs=xs), [(34, 20), (20, 12), (10, 7), (6, 4)], muscle(tone=('#36101a', '#8e3d42'), fat=.35, veins=.2, amp=.010), 'Crown', feat=lambda u, v: dict(fib=u * 11 + v * 3), dens=.9)
# ---- great vessels, torn off where the Titan was broken
def artery(tone, k=1.0):
    base = muscle(tone=tone, amp=.006 * k, wet=.8)
    def m(c):
        r = base(c); i = c.get('inner'); l = c.get('lipd'); d = smooth(.55, .95, i + .15 * noise(c.P, 6, 2, 3)); r['col'] = mix(r['col'], srgb('#c08a72'), clamp(l * .8 + .4 * i * (1 - d))); r['col'] = mix(r['col'], srgb(LIT), d); r['team'] = clamp(r['team'] + d); return r
    return m
def vf(f, nb): return lambda u, v: dict(f.feat(u, v), fib=8 * u + 1.6 * f.t_of(v))
VS = [('Aorta', [(-.05, .05, 2.7), (-.10, .08, 3.55), (-.40, .14, 4.02), (-.92, .24, 3.96), (-1.24, .32, 3.48)], .42, .29, ('#421616', '#944a40'), 22, 1), ('Trunk', [(.25, -.15, 2.75), (.42, -.28, 3.45), (.80, -.42, 3.95)], .29, .23, ('#28121c', '#5a303a'), 15, 2),
      ('Vena', [(.52, .28, 2.75), (.62, .38, 3.6), (.68, .43, 4.28)], .24, .20, ('#22131f', '#4b2e40'), 14, 3), ('Branch', [(-.30, .11, 3.78), (-.27, .16, 4.12), (-.22, .20, 4.43)], .15, .115, ('#421616', '#944a40'), 7, 4), ('Branch2', [(-.62, .18, 3.88), (-.66, .25, 4.12), (-.74, .30, 4.34)], .12, .09, ('#421616', '#944a40'), 6, 5)]
for n, p, r0, r1, tone, nb, sd in VS:
    f = torn(Path([V(*q) for q in p], up=(0, 1, 0)), r0, r1, depth=.10 + r1, mid=[(x, r0 + (r1 - r0) * x) for x in ((.14, .28, .42, .56, .70, .82) if n == 'Aorta' else (.25, .5, .75))], rag=r1 * .28, seed=sd, xs=lambda a, t: 1 + .04 * np.sin(2 * a + 5 * t) + .025 * np.sin(5 * a + 9 * t)); big = r0 > .2
    ls = torn_lods(f, *((20, 12, 7, 4) if big else (12, 8, 5, 3))); ls[3] = (4, ls[2][1]) if n == 'Aorta' else ls[3] if big else None
    cr.add(n, f, ls, artery(tone), 'Crown', feat=vf(f, nb), dens=.9)
# ---- the thick lit veins over it
vm, vs_ = [], []
def vein(a0, z0, a1, z1, rad, seed, forks=1):
    t = np.linspace(0, 1, 12); a = a0 + (a1 - a0) * t + .16 * np.sin(np.pi * t) * np.sin(t * 6 + seed * 1.7); z = z0 + (z1 - z0) * t; p = S(a, z, rad * .25)
    f = sweep(Path(p, up=(0, 0, 1)), [(0, 0), (0, rad * .25), (.06, rad * .7)] + [(x, rad * (1 - .62 * x)) for x in (.18, .35, .55, .78, .98)] + [(1, 0)], xs=lambda b, x: 1 + .10 * np.sin(x * 40 + seed)); (vm if forks else vs_).append((f, BW))
    if forks:
        for x, sd in ((.22, 1), (.45, -1), (.66, 1)):
            aa = np.interp(x, t, a); zz = z0 + (z1 - z0) * x; vein(aa, zz, aa + sd * rg.uniform(.30, .55), zz - rg.uniform(.35, .65), rad * .52, seed + x * 10, 0)
for k in range(7): a = 2 * np.pi * k / 7 + rg.uniform(-.2, .2) - 1.3; vein(a, 2.82, a + rg.uniform(-.5, .5), rg.uniform(.55, .95), .085, 11 + k * 5)
g = vm[0][0].kv; many(cr, 'Veins', vm, [(7, 15), (5, 9), (3, 5), None], lit, BW, dens=.5)
many(cr, 'Twigs', vs_, [(5, 7), (4, 4), (3, 2), None], lit, BW, dens=.5)
# ---- stone grown over it
for i, (a, z, s) in enumerate(((.25, 1.9, .46), (.65, 1.45, .34), (2.75, 2.2, .50), (3.2, 1.6, .40), (4.05, .95, .30), (1.6, 2.35, .40), (5.55, 2.35, .28))):
    p = S(a, z, -.07); o = V(np.cos(a), np.sin(a), 0); R = np.stack([o, V(-o[1], o[0], 0), V(0, 0, 1)], 1); s2 = s * 1.05
    cr.add(f'Crust{i}', rock(p, (s2 * .48, s2 * 1.0, s2 * .85), 30 + i, R, rough=.26, facets=14), [(20, 13), (12, 8), (7, 4), (4, 3)], stone(size=.13), BW, dens=.7)
# ---- the broken ground
CR = [2 * np.pi * k / 9 + rg.uniform(-.2, .2) for k in range(9)]; MP = np.array([(.0, .30), (.5, .36), (1.0, .27), (1.35, .13), (1.62, .06), (1.74, -.04), (1.70, -.28)])
def crackd(a, r): return np.min([np.abs(wrap(a - x - .14 * np.sin(r * 5 + i * 2) - .05 * np.sin(r * 13 + i))) * r for i, x in enumerate(CR)], 0)
def mound(u, v):
    a = 2 * np.pi * u; r = np.interp(v, [0, .12, .2, 1], [0, 1.70, 1.74, 0]); z = np.where(v < .2, np.interp(v, [0, .12, .2], [-.28, -.28, -.04]), PchipInterpolator(MP[:6, 0], MP[:6, 1])(r))
    q = np.stack([r * np.cos(a), r * np.sin(a), z], -1); top = smooth(.2, .28, v); wob = 1 + .035 * np.sin(5 * a + 1) * smooth(.5, 1.7, r) - .035 * smooth(.5, 1.7, r)
    q[..., 2] += top * smooth(1.76, 1.2, r) * (.07 * noise(q * [1, 1, 0], 1.6, 2, 3) - .09 * smooth(.09, .0, crackd(a, r)) + .05 * np.exp(-((crackd(a, r) - .12) / .05) ** 2)); q[..., :2] *= wob[..., None]; return q
def mf(u, v): a = 2 * np.pi * u; r = np.interp(v, [0, .12, .2, 1], [0, 1.70, 1.74, 0]); d = crackd(a, r); return dict(vein=smooth(.055, .015, d) * smooth(1.72, 1.45, r) * smooth(.6, .8, r), blood=smooth(1.25, .7, r) * .8 + .5 * smooth(.2, .0, d))
cr.add('Mound', mound, [(80, np.r_[0, .12, .2, np.linspace(.23, .72, 13), 1]), (40, np.r_[0, .2, np.linspace(.26, .72, 7), 1]), (18, [0, .2, .35, .6, 1]), (9, [0, .2, 1])], earth(vein=1), 'Root', feat=mf, dens=.75)
rk = []
for k in range(19):
    a = 2 * np.pi * k / 19 + rg.uniform(-.15, .15); d = rg.uniform(1.15, 1.46); s = rg.uniform(.12, .21) * (1.25 if k % 3 == 0 else 1); rk.append((rock((np.cos(a) * d, np.sin(a) * d, .08 + s * .2), (s, s * .8, s * rg.uniform(.7, 1.1)), k, rz(k * 77) @ rx(k * 31), rough=.3), 'Root'))
for i in range(3): many(cr, f'Slabs{i}', rk[i::3], [(10, 6), (7, 4), (5, 3), None], stone(size=.11), 'Root', dens=.8)
# ---- thick vessels into the earth
for k, (a, z, r) in enumerate(((.55, 1.75, .25), (2.2, 1.35, .29), (3.75, 1.9, .23), (5.05, 1.2, .26), (1.35, 1.1, .18))):
    o = V(np.cos(a), np.sin(a), 0); e = V(np.cos(a + .22) * 1.46, np.sin(a + .22) * 1.46, -.25); s0 = S(a, z, -.22); p = Path([s0, S(a + .06, z + .03, .16), o * 1.40 + V(0, 0, max(.60, z * .55)), e])
    f = sweep(p, [(0, 0), (0, r * 1.35), (.08, r * 1.30), (.18, r * 1.05)] + [(x, r * (1 + .10 * (i % 2)) * (1 - .12 * x)) for i, x in enumerate(np.linspace(.28, .9, 8))] + [(1, r * 1.1), (1, 0)], xs=lambda b, t: 1 + .05 * np.sin(3 * b + t * 9) + .03 * np.sin(6 * b - t * 20))
    def vw(X): x = clamp((1.50 - np.hypot(X[:, 0], X[:, 1])) / .5) * smooth(.1, .7, X[:, 2]); return dict(Body=x, Root=1 - x)
    cr.add(f'Vessel{k}', f, [(18, np.unique(np.r_[f.kv, (f.kv[4:-2] + f.kv[5:-1]) / 2])), (11, f.kv), (7, f.kv[[0, 1, 3, 6, 9, -2, -1]]), (4, f.kv[[0, 1, 6, -2, -1]])], muscle(tone=(('#260e14', '#582a34') if k % 2 else ('#3a1213', '#8a4038')), amp=.009, veins=.25), vw, feat=lambda u, v, f=f, p=p: dict(fib=f.t_of(v) * 2.5 + 7 * u, dirt=smooth(.55, .05, p.at(f.t_of(v))[0][..., 2])), dens=.85)
    q = np.array(p.at(np.array(.93))[0]); q[2] = .08; hr = r * 1.30
    def cx(u, v, q=q, hr=hr, k=k): b, w = 2 * np.pi * u, np.pi * 2 * v; j = 1 + .10 * np.sin(3 * b + k) + .06 * np.sin(8 * b + 2 * k); e = np.stack([q[0] + np.cos(b) * (hr + .15 * np.cos(w)) * j, q[1] + np.sin(b) * (hr + .15 * np.cos(w)) * j, q[2] - .04 + .13 * np.sin(w) * (1 + .35 * np.sin(5 * b + k))], -1); return e
    cr.add(f'Collar{k}', cx, [(20, 8), (11, 5), (6, 3), None], earth(blood=.35), 'Root', dens=.6)
# ---- old ribs round it, two of them snapped
for k, (a, tall, ln, bk) in enumerate(((3.55, 3.5, .72, 0), (2.55, 2.9, .82, 1), (5.95, 3.25, .76, 0), (.95, 2.5, .90, 0), (4.45, 1.35, 1.2, 1))):
    o = V(np.cos(a), np.sin(a), 0); sd = V(-o[1], o[0], 0); p = Path([o * 1.52 + V(0, 0, -.25), o * 1.575 + V(0, 0, tall * .38), o * (1.45 * ln + .20) + sd * .10 + V(0, 0, tall * .78), o * (1.02 * ln) + sd * .25 + V(0, 0, tall)], up=tuple(sd))
    pr = [(0, 0), (0, .21), (.08, .205), (.2, .175), (.4, .165), (.6, .150), (.78, .125)] + ([(.9, .115), (.97, .110), (1, .085), (.985, .05), (.97, 0)] if bk else [(.9, .075), (.97, .035), (1, 0)])
    f = sweep(p, pr, rx=.62, ry=1.1, xs=lambda b, t, k=k: 1 + .06 * np.sin(b * 2 + 3 * t + k) - .16 * np.exp(-((np.cos(b) - 1) / .25) ** 2) + .05 * np.sin(t * 17 + k)); g0 = f.kv
    if bk:
        f0 = f; f = (lambda f0, p: lambda u, v: f0(u, v) + p.D[-1] * (.10 * (np.sin(4 * np.pi * u + 1) + .6 * np.sin(10 * np.pi * u)) * smooth(g0[-5], g0[-3], v))[..., None])(f0, p); f.t_of = f0.t_of
    cr.add(f'Rib{k}', f, [(16, np.unique(np.r_[g0, (g0[2:-3] + g0[3:-2]) / 2])), (10, g0), (6, g0[[0, 1, 3, 5, 7, 9, -1] if bk else [0, 1, 3, 5, 6, -2, -1]]), (4, g0[[0, 1, 4, 7, 9, -1] if bk else [0, 1, 4, 6, -1]])], bone(), 'Root', feat=lambda u, v, f=f, bk=bk, g0=g0, L=p.length: dict(t=f.t_of(v), len=L, broke=bk * smooth(g0[-5], g0[-4], v), dirt=smooth(.14, .07, f.t_of(v))), dens=.9)
if __name__ == '__main__': main(cr)
