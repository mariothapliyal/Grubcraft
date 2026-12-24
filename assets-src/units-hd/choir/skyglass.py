"""Skyglass: a kite of stained glass. A long faceted body with leaded wings, a crest of points and a tail of shards."""
from body import *
m = Model('skyglass', OLD + 'skyglass/skyglass.glb'); m.budget = (20000, 8000, 2000, 400); Y = .35
m.gem(hull([V(0, Y, .645), V(0, Y + .01, -.45)] + [p for a in (-1, 1) for p in (V(a * .14, Y, .10), V(a * .115, Y + .005, -.14), V(a * .072, Y + .052, .35), V(a * .075, Y - .035, .32), V(a * .085, Y + .095, .10), V(a * .06, Y - .10, .06), V(a * .05, Y + .075, -.22), V(a * .05, Y - .05, -.24))] + [V(0, Y + .135, .15), V(0, Y - .135, .05)], 601, axis=V(0, 0, 1)), 'frost', 'Body', bev=.005, glow=1.6, crack=7, dens=1.6)
t0 = len(m.parts)
# head: brow and jaw plates, eyes
m.gem(hull([V(.010, Y + .078, .30), V(.012, Y + .036, .575), V(.070, Y + .060, .35), V(.052, Y + .030, .50), V(.066, Y + .035, .30), V(.02, Y + .02, .45)], 602), 'shadow', 'Body', bev=.004, lod=2, glow=.8); m.gem(hull([V(.004, Y - .055, .28), V(.006, Y - .020, .60), V(.070, Y - .045, .32), V(.045, Y - .018, .50), V(.02, Y, .42), V(.03, Y - .01, .25)], 603), 'shadow', 'Body', bev=.004, lod=1, glow=.8)
m.gem(crystal(V(.054, Y + .022, .415), V(1, .3, .35), .024, .014, sides=6, tip=.6, base_tip=0, seed=604), 'cyan', 'Body', bev=.002, lod=2); m.ring(V(.063, Y + .025, .418), V(1, .3, .35), .018, 'Body', w=.006, t=.005, sides=6, n=12, lod=1, seed=605)
for i in range(3): m.gem(plate(V(.118 - .012 * i, Y + .045 - .004 * i, .13 - .14 * i), V(-.15, .15, 1), V(.8, .75, 0), .21, .095, .028, seed=606 + i), 'frost' if i % 2 else 'shadow', 'Body', bev=.004, lod=2 - i % 2, glow=.8)
came(m, 'Body', [(.004, Y + .012, .625), (.075, Y + .012, .36), (.145, Y + .004, .11), (.120, Y + .006, -.14), (.03, Y + .012, -.42)], r=.0060, seed=610, lod=2)
# wings: panes leaded together, a strong pewter spar in front, long blades behind
LE = [V(.115, Y, .165), V(.565, Y - .012, .055), V(1.10, Y - .036, -.135)]; TE = [V(.115, Y, -.270), V(.565, Y - .012, -.315), V(1.02, Y - .036, -.445)]
for w in (0, 1):
    B = f'Wing{w + 1}.L'; nx = 3 if w == 0 else 4; gr = [[None] * 4 for _ in range(nx + 1)]
    for i in range(nx + 1):
        for j in range(4):
            u = i / nx + (.045 * math.sin(3 * j + 5 * w) if 0 < i < nx else 0); v = j / 3 + (.05 * math.sin(4 * i + 2 * j + w) if 0 < j < 3 else 0); gr[i][j] = (LE[w] * (1 - u) + LE[w + 1] * u) * (1 - v) + (TE[w] * (1 - u) + TE[w + 1] * u) * v
    for i in range(nx):
        for j in range(3):
            q = [gr[i][j], gr[i + 1][j], gr[i + 1][j + 1], gr[i][j + 1]]; c = sum(q) / 4; e = [c + (p - c) * .97 for p in q]; k = [c + (p - c) * .62 for p in q]; k_ = V(0, .013, 0)
            m.gem(hull([p + V(0, .004, 0) for p in e] + [p - V(0, .004, 0) for p in e] + [p + k_ for p in k] + [p - k_ * .8 for p in k], 620 + 40 * w + 3 * i + j, axis=V(0, 0, 1)), ('violet', 'frost', 'shadow', 'frost', 'deep')[(i * 2 + j * 3 + w) % 5], B, bev=.0025, lod=1, glow=1.3 if (i + 2 * j + w) % 4 == 0 else .8, crack=2, dens=1.25)
    for i in range(nx + 1):
        if i or w == 0: m.bar([p + V(0, .002, 0) for p in gr[i]], .0075, B, ry=.0085, segs=((9, 6), (3, 5)), seed=700 + 10 * w + i, dens=.7)
    for j in range(1, 4): m.bar([gr[i][j] + V(0, .002, 0) for i in range(nx + 1)], .0065, B, ry=.008, segs=((10, 6), (4, 5)), seed=720 + 10 * w + j, dens=.7)
    m.bar([gr[i][0] for i in range(nx + 1)], .015 - .003 * w, B, ry=.017 - .003 * w, segs=((12, 8), (4, 6), (2, 4), (1, 3)), seed=730 + w); m.gem(hull([p + V(0, a, 0) for p in (gr[0][0], gr[nx][0], gr[nx][3], gr[0][3]) for a in (-.006, .006)], 735 + w, axis=V(0, 0, 1)), ('frost', 'shadow')[w], B, glow=1.); m.parts[-1].minlod = 2
    p, q = LE[w], LE[w + 1]; m.gem(hull([p + V(.05, .017, -.018), q + V(-.03, .013, -.018), p + V(.05, .016, -.052), q + V(-.03, .013, -.045), (p + q) / 2 + V(0, .026, -.034), p + V(.05, .008, -.03), q + V(-.03, .006, -.03)], 738 + w), 'team', B, bev=.003, lod=3, dens=1.1)     # enamel strip along the spar
J = V(.562, Y - .006, .055); joint(m, 'Wing2.L', J + V(0, .004, .004), .022, 740, ax=(0, 0, 1)); m.ring(J + V(0, .004, .003), V(0, 1, 0), .032, 'Wing2.L', w=.012, t=.008, sides=6, lod=1, seed=741)
for j in range(5):                                          # blade feathers
    t = j / 4; p = V(1.08 - .11 * j, Y - .034 + .004 * j, -.17 - .055 * j); d = V(.95 - .19 * j, -.04, -.55 - .14 * j); m.gem(crystal(p - unit(d) * .03, d, (.36, .42, .40, .36, .31)[j], .052, sides=4, tip=.6, base_tip=.12, flat=.25, ref=np.cross(d, V(0, 1, 0)), seed=745 + j), 'violet' if j % 2 == 0 else 'frost', 'Wing2.L', bev=.003, lod=3 if j < 3 else 2, glow=1.1, crack=2)
    m.ring(p + unit(d) * .02, d, .030, 'Wing2.L', w=.012, t=.007, ry=.014, ref=V(0, 1, 0), n=12, lod=1, seed=755 + j, dens=.6)
for j in range(3): m.gem(crystal(V(.20 + .15 * j, Y - .008, -.27 - .012 * j), V(.22, -.03, -1), .20 - .02 * j, .046, sides=4, tip=.6, base_tip=.1, flat=.25, ref=V(1, 0, 0), seed=760 + j), 'frost' if j % 2 else 'violet', 'Wing1.L', bev=.002, lod=2 if j != 1 else 1, glow=.9, crack=1)
m.mirror(t0)
rng = np.random.default_rng(3)
for i in range(8):                                          # crest
    z = .40 - .105 * i; m.gem(crystal(V(0, Y + .105 - .012 * abs(i - 2.4), z), V(rng.uniform(-.12, .12), 1, -.62), .185 - .012 * i + rng.uniform(-.015, .015), .026, sides=5, tip=.5, base_tip=0, flat=.7, seed=770 + i), 'violet' if i % 3 == 0 else 'shadow', 'Body', bev=.003, lod=3 if i in (1, 4) else 2 if i % 2 else 1, glow=1., crack=2)
m.ring((0, Y - .003, .245), (0, 0, 1), .108, 'Body', w=.030, t=.011, ry=.098, sides=8, lod=2, seed=780, opt=dict(engrave=.05)); m.ring((0, Y - .003, .245), (0, 0, 1), .112, 'Body', w=.014, t=.013, ry=.102, sides=8, lod=3, mat='team', seed=781); m.ring((0, Y + .004, -.265), (0, 0, 1), .066, 'Body', w=.026, t=.010, ry=.066, sides=8, lod=1, seed=782)
m.gem(crystal(V(0, Y - .105, .10), V(0, -1, .05), .125, .040, sides=6, tip=.55, base_tip=.1, seed=783), 'cyan', 'Body', bev=.003, lod=3); m.ring((0, Y - .118, .10), (0, 1, 0), .046, 'Body', w=.014, t=.010, sides=6, lod=2, seed=784)
for a in range(3): t = 2 * math.pi * a / 3 + .5; m.gem(crystal(V(math.sin(t) * .05, Y - .10, .10 + math.cos(t) * .05), V(math.sin(t) * .35, -1, math.cos(t) * .35), .10, .015, sides=5, tip=.5, base_tip=0, seed=785 + a), 'frost', 'Body', bev=.002, lod=1, glow=.9, crack=1)
for k, (z0, L, r, n) in enumerate(((-.31, .36, .034, 5), (-.63, .33, .026, 5))):
    B = f'Tail{k + 1}'
    for i in range(n): a = 2 * math.pi * i / n; s = .16 if i else 0; m.gem(crystal(V(math.cos(a) * .024 * (i > 0), Y + .01 + math.sin(a) * .016 * (i > 0), z0 + .02), V(math.cos(a) * s, math.sin(a) * s * .8, -1), L * (1.08 if i == 0 else rng.uniform(.6, .85)), r * (1 if i == 0 else .7), sides=5, tip=.45, base_tip=.2, seed=790 + 10 * k + i), ('violet' if k else 'shadow', 'frost', 'violet')[i % 3], B, bev=.003, lod=3 if i == 0 else 2 if i < 3 else 1, glow=1.2, crack=2)
    m.ring((0, Y + .008, z0 - .05), (0, 0, 1), .056 - .012 * k, B, w=.018, t=.009, sides=6, lod=1 if k else 2, seed=796 + k)
c = m.at('Float.Team') + V(0, .04, 0); q = lambda x, y, z: c + V(x, y, z) * 1.15
m.gem(hull([q(0, -.075, 0), q(.070, .042, .040), q(-.070, .042, .040), q(0, .042, -.080), q(0, .066, 0)], 7, axis=V(0, 1, 0)), 'team', 'Float.Team', bev=.004, dens=1.1)
P = [q(.072, .043, .041), q(-.072, .043, .041), q(0, .043, -.083)]
for i in range(3): m.bar([P[i], P[(i + 1) % 3]], .005, 'Float.Team', segs=((4, 6), (1, 4)), seed=800 + i, dens=.6); m.bar([P[i], q(0, -.078, 0)], .005, 'Float.Team', segs=((4, 6), (1, 4)), seed=804 + i, dens=.6)
if __name__ == '__main__': finish(m)
