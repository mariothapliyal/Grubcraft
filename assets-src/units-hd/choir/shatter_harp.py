"""Shatter Harp: a leaning pewter harp strung with rods of glass on a floating prow of crystal."""
from body import *
SG = '/mnt/project-files/assets-src/grubcraft/siege/choir/'
m = Model('shatter-harp', SG + 'shatter-harp/shatter-harp.glb'); m.budget = (30000, 10000, 3000, 800); S = .90
q = lambda x, y, z: V(x, z, -y) * S; TH = math.radians(28); X = V(1, 0, 0); Y = V(0, 1, 0); EV = V(0, math.cos(TH), -math.sin(TH)); EN = V(0, math.sin(TH), math.cos(TH)); O = q(0, -.5, .72)
W = lambda x, v, s=0.: O + (X * x + EV * v + EN * s) * S; rng = np.random.default_rng(90)
XS = [-.80 + .175 * i for i in range(11)]; PH = 3.5; P0, P1, P2 = (-1.1, PH), (0., PH - .2), (1.15, 1.9)
NECK = [((1 - t) ** 2 * P0[0] + 2 * t * (1 - t) * P1[0] + t * t * P2[0], (1 - t) ** 2 * P0[1] + 2 * t * (1 - t) * P1[1] + t * t * P2[1]) for t in np.linspace(0, 1, 25)]
vn = lambda x: float(np.interp(x, [p[0] for p in NECK], [p[1] for p in NECK])); vs = lambda x: 1.02 - .28 * (x + 1.1) / 2.25
def beam(p0, p1, w0, w1, d0, d1, mat, b, seed, ref=EN, **k):
    a = unit(p1 - p0); u = unit(np.cross(a, ref)); n = unit(np.cross(u, a)); m.gem(hull([p + u * su * w * .5 * S * cu + n * sn * d * .5 * S * cn for p, w, d in ((p0, w0, d0), (p1, w1, d1)) for su in (-1, 1) for sn in (-1, 1) for cu, cn in ((1, .6), (.6, 1))], seed, axis=a), mat, b, **{**dict(bev=.007), **k})
# ---- platform
B = 'Root'; oc = lambda r, d, z: [q(r * math.sin(2 * math.pi * i / 8), -d * math.cos(2 * math.pi * i / 8), z) for i in range(8)]
m.gem(hull(oc(1.18, 1.82, .44) + oc(1.25, 1.90, .50) + oc(1.25, 1.90, .62) + oc(1.20, 1.85, .66), 2601, axis=X), 'iron', B, bev=.008, lod=3, opt=dict(engrave=.05), dens=.9)
m.gem(hull(oc(1.13, 1.77, .60) + oc(1.11, 1.74, .70) + oc(1.06, 1.68, .725), 2602, axis=X), 'shadow', B, bev=.006, lod=3, glow=1.8, crack=14)
for i in range(8):
    a, b = oc(1.265, 1.92, .575)[i], oc(1.265, 1.92, .575)[(i + 1) % 8]; d = b - a; m.bar([a + d * .07, a + d * .93], .020 * S, B, ry=.036 * S, segs=((6, 8), (2, 6), (1, 4), (1, 3)), mat='team', seed=2610 + i); m.bar([a + V(0, .058 * S, 0), b + V(0, .058 * S, 0)], .018 * S, B, segs=((6, 6), (1, 4)), seed=2620 + i); m.gem(crystal(a - V(0, .11, 0), Y, .20 * S, .05 * S, sides=6, tip=.4, base_tip=.4, seed=2630 + i), 'violet' if i % 2 else 'frost', B, bev=.003, lod=2, glow=1.1, crack=1)
for i in range(4): t = oc(1.0, 1.60, .728); m.bar([t[i], (t[i] + t[i + 4]) / 2, t[i + 4]], .012 * S, B, segs=((8, 5), (2, 4)), seed=2640 + i)            # leading in the deck
for i, (x, y) in enumerate(((-.65, -.9), (.65, -.9), (-.7, .9), (.7, .9), (0, -1.5))):
    m.gem(crystal(q(x, y, .55), -Y, .55 * S, .155 * S, sides=6, tip=.55, base_tip=.05, seed=2650 + i), 'deep', B, bev=.006, lod=3, glow=1.6, crack=4); m.ring(q(x, y, .44), Y, .165 * S, B, w=.05 * S, t=.025 * S, sides=6, lod=1, n=18, seed=2656 + i)
    for j in range(4): a = math.pi / 2 * j + i; m.gem(crystal(q(x + .12 * math.cos(a), y + .12 * math.sin(a), .47), V(math.cos(a) * .3, -1, -math.sin(a) * .3), rng.uniform(.22, .34) * S, .055 * S, sides=5, tip=.5, base_tip=0, seed=2660 + 4 * i + j), ('frost', 'shadow', 'violet', 'frost')[j], B, bev=.003, lod=2 if j == 0 else 1, glow=.9, crack=1)
for s in (-1, 1):                                           # bumper forks, struts
    c = q(s * .95, -1.15, .70); d = unit(V(s * .12, 1, .25)); u = unit(V(math.cos(.5) * s, 0, .15)); m.bar([c, c + d * .28 * S], .045 * S, B, segs=((4, 8), (1, 6), (1, 4)), seed=2690 + s); f = lambda a, h: c + d * h * S + u * a * S
    m.bar([f(-.11, .88), f(-.11, .55), f(-.08, .40), f(0, .33), f(.08, .40), f(.11, .55), f(.11, .88)], .036 * S, B, segs=((22, 8), (10, 6), (5, 4)), seed=2693 + s); m.ring(c + d * .10 * S, d, .056 * S, B, w=.09 * S, t=.014 * S, mat='team', lod=1, n=14, seed=2696 + s)
    for k in (-1, 1): m.gem(crystal(f(k * .11, .86), d, .14 * S, .038 * S, sides=5, tip=.6, base_tip=.1, seed=2700 + s * 2 + k), 'cyan', B, bev=.002, lod=1)
    for j, (y, v, w0) in enumerate(((1.55, 2.7 if s < 0 else 1.75, .10), (.7, 1.0 if s < 0 else .8, .08))):
        a, b = q(s * .95, y, .70), W(-1.1 if s < 0 else 1.15, v, -.14); m.bar([a, (a + b) / 2 + V(0, 0, -.05), b], w0 * S, B, ry=w0 * .8 * S, segs=((14, 10), (6, 6), (3, 4), (1, 3)), seed=2710 + 3 * j + s, opt=dict(engrave=.05))
        for t in (.12, .38, .72): p = a + (b - a) * t + V(0, 0, -.05 * 4 * t * (1 - t)); m.ring(p, b - a, w0 * 1.13 * S, B, w=.09 * S, t=.018 * S, ry=w0 * .93 * S, mat='team' if t > .2 else 'pewter', lod=2 if t > .2 and j == 0 else 1, n=16, seed=int(2720 + 20 * j + s * 3 + t * 10))
        for i in range(3): g = rng.uniform(.0, .12); m.gem(crystal(a + V(rng.uniform(-.1, .1), -.02, rng.uniform(-.1, .1)), V(rng.uniform(-.5, .5) + s * .3, 1, rng.uniform(-.5, .3)), rng.uniform(.18, .34) * S, .048 * S, sides=5, tip=.45, base_tip=0, seed=2760 + 9 * j + 3 * (s > 0) + i), ('deep', 'frost', 'shadow')[i], B, bev=.003, lod=1, glow=.9, crack=2)
# ---- frame: a fluted pillar sheathed in glass, a curved neck
B = 'Harp'
beam(W(-1.1, -.12), W(-1.1, PH), .27, .18, .31, .21, 'iron', B, 2800, lod=3, dens=.9, opt=dict(engrave=.05))
for i in range(5):                                          # glass sheaths up the pillar, back and front
    for s in (1, -1): v = .72 + .62 * i; k = 1 - .30 * v / PH; m.gem(plate(W(-1.1, v, s * .165 * k), EV, EN * s, .60 * S, .27 * k * S, .075 * S, seed=2802 + 2 * i + (s > 0), top=.6, bot=.6), 'frost' if (i + (s > 0)) % 2 else 'shadow', B, bev=.005, lod=3 if s > 0 else 2, glow=1.2 if i % 2 else .8, crack=3)
for i, v in enumerate((.42, 1.03, 1.65, 2.27, 2.89, 3.36)): r = .185 - .055 * v / PH; m.ring(W(-1.1, v), EV, r * S, B, w=.12 * S, t=.026 * S, ry=r * 1.17 * S, ref=EN, sides=8, lod=3, n=28, seed=2815 + i, mat='team' if i % 2 == 0 else 'pewter'); [m.ring(W(-1.1, v + d), EV, (r + .012) * S, B, w=.026 * S, t=.03 * S, ry=(r * 1.17 + .012) * S, ref=EN, sides=8, lod=1, n=28, seed=int(2822 + 2 * i + (d > 0))) for d in (-.075, .075)]
beam(W(1.15, .55), W(1.15, 1.97), .22, .19, .29, .24, 'iron', B, 2840, lod=3, opt=dict(engrave=.05)); m.gem(plate(W(1.15, 1.30, .14), EV, EN, .95 * S, .22 * S, .06 * S, seed=2841), 'frost', B, bev=.005, lod=2, glow=1., crack=3); m.gem(crystal(W(1.15, 1.88), unit(X * .35 + EV), .52 * S, .10 * S, sides=6, tip=.5, base_tip=.1, seed=2842), 'frost', B, bev=.004, lod=3, glow=1.3, crack=3)
beam(W(-1.36, -.10), W(-.84, .36), .46, .34, .48, .36, 'iron', B, 2843, lod=2)
m.patch(tube(np.array([W(x, v) for x, v in NECK]), .145 * S, .120 * S, ref=EN, p=.45, taper=lambda t: 1 - .32 * t), [(40, 12), (20, 8), (10, 5), (5, 3)], 'iron', B, seed=2845, opt=dict(engrave=.05), dens=1.) if 0 else m.bar([W(x, v) for x, v in NECK[::2]], .125 * S, B, ry=.150 * S, segs=((40, 12), (20, 8), (10, 5), (5, 3)), mat='iron', seed=2845, dens=1., opt=dict(engrave=.05))
m.bar([W(x, v - .02, .150) for x, v in NECK[1:24:2]], .030 * S, B, ry=.048 * S, segs=((30, 8), (14, 6), (8, 4), (5, 3)), mat='team', seed=2846)
for i in range(9): x, v = NECK[1 + int(i * 2.7)]; x1, v1 = NECK[min(24, 3 + int(i * 2.7))]; t = unit(W(x1, v1) - W(x, v)); n = unit(np.cross(EN, t)); n = n if n @ EV > 0 else -n; m.gem(plate(W(x, v) + n * .13 * S, t, n, .36 * S, .24 * S, .07 * S, seed=2850 + i), 'frost' if i % 2 else 'violet', B, bev=.004, lod=2 if i % 2 == 0 else 1, glow=1.1, crack=2)
for i, x in enumerate(XS):                                  # pegs
    p = W(x, vn(x) + .02, .15); m.patch(lathe(p, EN, [(.040 * S, 0), (.046 * S, .02), (.030 * S, .035), (.032 * S, .07), (.050 * S, .08), (.050 * S, .10), (0, .11)]), [(10, 10), (8, 5), (5, 2)], 'pewter', B, seed=2860 + i); m.gem(crystal(p + EN * .095, EN, .055 * S, .032 * S, sides=6, tip=.5, base_tip=0, seed=2875 + i), 'cyan', B, bev=.002, lod=1)
# sound box: leaded glass over a dark heart, three roses
xs = (-1.2, 1.22); sb = [W(x, v, s * d) for x in xs for s in (-1, 1) for v, d in ((.0, .28), (vs(x) + .03, .38))] + [W(0, 0, .43), W(0, 0, -.43), W(0, vs(0) + .04, .43), W(0, vs(0) + .04, -.43)]; m.gem(hull(sb, 2890, axis=X), 'shadow', B, bev=.010, lod=3, glow=1.8, crack=8, dens=1.1)
for s in (1, -1):
    for i, x in enumerate((-.88, -.28, .32, .90)): h = vs(x); z = lambda x_, v: (.40 + .03 * (1 - abs(x_))) if v > .5 else (.32 + .1 * (1 - abs(x_))); P = [W(x + a * .275, v, s * (z(x + a * .275, v) + o)) for a in (-1, 1) for v in (.36, h - .10) for o in (-.05, .02)] + [W(x + a * .17, v, s * (z(x, v) + .055)) for a in (-1, 1) for v in (.46, h - .2)]; m.gem(hull(P, 2892 + i + 4 * (s > 0), axis=X), 'frost' if i % 3 else 'violet', B, bev=.005, lod=2, glow=1.1, crack=3)
    m.bar([W(-1.2, .27, s * .36), W(0, .27, s * .455), W(1.22, .27, s * .36)], .030 * S, B, ry=.055 * S, segs=((12, 8), (4, 6), (2, 4), (2, 3)), mat='team', seed=2902 + s); m.bar([W(-1.2, .19, s * .345), W(0, .19, s * .45), W(1.22, .19, s * .345)], .020 * S, B, segs=((12, 6), (4, 4)), seed=2905 + s); m.bar([W(-1.2, .345, s * .365), W(0, .345, s * .455), W(1.22, .345, s * .365)], .020 * S, B, segs=((12, 6), (4, 4)), seed=2908 + s)
for i, x in enumerate((-.58, .02, .62)): c = W(x, .60, .475); m.gem(crystal(c - EN * .04, EN, .08 * S, .12 * S, sides=8, tip=.3, base_tip=0, seed=2912 + i), 'glowviolet', B, bev=.003, lod=2); rose(m, B, c + EN * .025, EN, .135 * S, seed=2916 + 15 * i, petals=8, t=.012, lod=1)
a, b = W(-1.2, vs(-1.2) + .07), W(1.22, vs(1.22) + .07); m.gem(hull([p + (EV * sv * .05 + EN * sn * w) * S for p in (a, b) for sv, w in ((-1, .36), (1, .28)) for sn in (-1, 1)], 2960, axis=X), 'iron', B, bev=.007, lod=2, opt=dict(engrave=.05))
for i, x in enumerate(XS): m.patch(lathe(W(x, vs(x) + .10), EV, [(.095 * S, 0), (.095 * S, .02), (.072 * S, .035), (.070 * S, .06)]), [(12, 6), (8, 3)], 'pewter', B, seed=2965 + i)
for s, c in ((-1, W(-1.12, .02, -.3)), (1, W(1.2, .0, -.3))):
    for i in range(6): m.gem(crystal(c + rng.uniform(-.1, .1, 3), V(s * rng.uniform(.1, .8), rng.uniform(.15, .9), -rng.uniform(.4, 1)), rng.uniform(.28, .56) * S, rng.uniform(.05, .085) * S, sides=6, tip=.42, base_tip=0, seed=2980 + i + 6 * (s > 0)), ('deep', 'frost', 'violet')[i % 3], B, bev=.004, lod=2 if i % 2 else 1, glow=1., crack=2)
f = lambda x, v: W(-1.1 + x, PH + v); m.bar([f(-.11, .42), f(-.11, .20), f(-.08, .08), f(0, .02), f(.08, .08), f(.11, .20), f(.11, .42)], .036 * S, B, segs=((22, 8), (10, 6), (5, 4)), seed=3000); m.gem(crystal(f(0, .06), EV, .40 * S, .058 * S, sides=6, tip=.5, base_tip=.2, seed=3001), 'cyan', B, bev=.003, lod=2)
# ---- strings
for i, x in enumerate(XS):
    b = f'String.{i + 1}'; v0, v1 = vs(x) + .08, vn(x) - .02; L = (v1 - v0) * S; m.gem(crystal(W(x, v0), EV, L, .054 * S, sides=6, tip=.03, base_tip=.02, jit=.06, seed=3010 + i, ref=EN), ('violet', 'frost', 'shadow')[i % 3], b, bev=.004, lod=3, glow=1.4 if i % 2 else 1., crack=5, dens=1.)
    for k, t in enumerate((.10, .90)): m.ring(W(x, v0 + (v1 - v0) * t), EV, .060 * S, b, w=.05 * S, t=.014 * S, ref=EN, sides=6, lod=1, n=12, seed=3025 + 2 * i + k)
    m.gem(crystal(W(x, v0 + (v1 - v0) * (.62 + .05 * math.sin(2 * i)), .050), EV, .22 * S, .022 * S, sides=5, tip=.45, base_tip=.45, seed=3050 + i), 'cyan', b, bev=.002, lod=1)
# ---- sound waves, crown and shards
for i, (s, r) in enumerate(((.55, .75), (.95, 1.0), (1.35, 1.25))):
    c = W(0, 2.15, s); u = X; w = EV
    for j in range(3):
        a0 = 2 * math.pi * j / 3 + .5 * i; g = lambda k, r_=r: c + (u * math.cos(a0 + 1.5 * k) + w * math.sin(a0 + 1.5 * k)) * r_ * S
        for k in range(7): t = (k + .5) / 7; d = unit(g(t + .05) - g(t - .05)); sz = math.sin(math.pi * t) ** .6; m.gem(crystal(g(t) - d * .12 * r * S, d, .24 * r * S, (.018 + .034 * sz) * S, sides=5, tip=.42, base_tip=.42, flat=.6, seed=3070 + 21 * i + 7 * j + k, ref=EN), 'cyan', f'Wave.{i + 1}', bev=.002, lod=3 if k in (1, 3, 5) else 2)
c = m.at('Float.Crown')
for i in range(5): a = 2 * math.pi * i / 5; p = c + V(math.sin(a) * .30, 0, math.cos(a) * .30); m.gem(crystal(p - V(0, .155, 0), Y, .32, .046, sides=6, tip=.42, base_tip=.4, seed=3140 + i), 'violet' if i % 2 else 'frost', 'Float.Crown', bev=.003, lod=3 if i % 2 == 0 else 2, glow=1.4, crack=2); m.ring(p, Y, .050, 'Float.Crown', w=.018, t=.009, sides=6, lod=1, n=12, seed=3146 + i)
for s, b in ((1, 'Float.Shard.L'), (-1, 'Float.Shard.R')): p = m.at(b); m.gem(crystal(p - EV * .30, EV, .68, .078, sides=6, tip=.38, base_tip=.34, seed=3155 + s), 'frost', b, bev=.004, lod=3, glow=1.6, crack=4); m.ring(p, EV, .085, b, w=.03, t=.012, sides=6, lod=1, n=16, seed=3158 + s); m.gem(crystal(p - EV * .24 - X * s * .11 + EN * .05, EV, .30, .034, sides=5, tip=.42, base_tip=.4, seed=3161 + s), 'violet', b, bev=.002, lod=2, glow=1.2, crack=1)
if __name__ == '__main__': finish(m)
