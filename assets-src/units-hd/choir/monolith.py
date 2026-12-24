"""Monolith: a cathedral spire that walks. Clustered crystal shafts, lancet windows of violet glass in pewter tracery,
a rose above them, pinnacles round a tall spire."""
from body import *
m = Model('monolith', OLD + 'monolith/monolith.glb'); m.budget = (30000, 10000, 3000, 800); B = 'Body'
def octa(y, r, ph=.5): return ((0, y, 0), r, r * .85, 8, ph)
def rad(y): return float(np.interp(y, [.55, .95, 1.0, 2.0, 3.0, 3.35], [.42, .62, .64, .60, .52, .48]))
def at_(a, y, r): return V(math.sin(a) * r, y, math.cos(a) * r * .85)
# shaft: a dark heart, seen between the clustered columns
m.gem(slab([octa(.98, .56), octa(2.0, .53), octa(3.0, .46), octa(3.36, .42)], 1601), 'shadow', B, bev=.012, glow=1.3, crack=9, dens=.9)
for i in range(8):                                          # one column on each corner: a long worn crystal, with a slimmer one beside it
    a = 2 * math.pi * (i + .5) / 8; p0, p1 = at_(a, .92 + .05 * (i % 3), .575), at_(a, 3.42 + .07 * ((i * 5) % 4), .45); m.gem(crystal(p0, p1 - p0, np.linalg.norm(p1 - p0), .118, sides=6, tip=.10, base_tip=.05, taper=.03, jit=.12, ref=V(math.sin(a), 0, math.cos(a)), seed=1610 + i), 'frost', B, bev=.008, glow=1.1 if i % 3 == 0 else .7, crack=5)
    b = a + .20 * (-1) ** i; q0, q1 = at_(b, 1.10, .640), at_(b, 2.55 + .3 * (i % 2), .60); m.gem(crystal(q0, q1 - q0, np.linalg.norm(q1 - q0), .050, sides=5, tip=.22, base_tip=.12, seed=1620 + i, ref=V(math.sin(a), 0, math.cos(a))), ('shadow', 'deep')[i % 2], B, bev=.004, lod=2 if i % 2 else 1, glow=1., crack=3)
    m.bar([at_(a + .33, y, rad(y) * 1.0 + .012) for y in (1.05, 1.6, 2.2, 2.8, 3.3)], .012, B, segs=((14, 6), (5, 4)), seed=1630 + i, dens=.6)
for i in range(8):                                          # side faces: tall slabs of frosted glass, broken into courses
    a = 2 * math.pi * i / 8
    if i in (0, 4): continue
    for j, (y, h) in enumerate(((1.32, .62), (1.80, .54), (2.30, .56), (2.78, .54))): r = rad(y) * .925; n = V(math.sin(a), .04, math.cos(a) * 1.1); m.gem(plate(at_(a, y + .02 * ((i + j) % 3), r - .01), V(0, 1, 0), n, h, .30 - .03 * j, .075, seed=1640 + 5 * i + j, top=.75, bot=.8), ('frost', 'shadow', 'violet', 'frost')[(i + 3 * j) % 4], B, bev=.006, lod=2 if (i + j) % 2 else 1, glow=1.2 if (i * 3 + j) % 7 == 0 else .7, crack=3, dens=.9)
# keel: a hanging cluster
m.gem(crystal(V(0, 1.02, 0), V(0, -1, 0), 1.02, .40, sides=8, tip=.62, base_tip=0, taper=.05, seed=1660, ref=V(math.sin(.39), 0, math.cos(.39))), 'shadow', B, bev=.010, glow=1.3, crack=6)
rng = np.random.default_rng(16)
for i in range(11):
    a = 2 * math.pi * i / 11 + rng.uniform(-.1, .1); L = rng.uniform(.38, .74); m.gem(crystal(at_(a, 1.03, .44), V(math.sin(a) * .10, -1, math.cos(a) * .10), L, rng.uniform(.075, .12), sides=6, tip=.42, base_tip=0, seed=1661 + i), ('frost', 'deep', 'frost', 'shadow', 'violet')[i % 5], B, bev=.006, lod=3 if i % 3 == 0 else 2 if i % 3 == 1 else 1, glow=1., crack=3)
# druse skirts grown out of the front corners
for i in range(16):
    s = (1, -1)[i % 2]; f_ = (1, -1)[i // 2 % 2]; b = V(s * rng.uniform(.18, .52), .93, f_ * rng.uniform(.30, .46)); L = rng.uniform(.22, .50); m.gem(crystal(b, V(s * rng.uniform(.35, 1.0), rng.uniform(-.15, .75), f_ * rng.uniform(.4, 1.0)), L, rng.uniform(.035, .062), sides=6, tip=.4, base_tip=0, seed=1680 + i), ('frost', 'shadow', 'deep')[i % 3], B, bev=.004, lod=2 if i % 3 == 0 else 1 if i % 3 == 1 else 0, glow=.9, crack=2)
# bands
for k, y in enumerate((1.02, 2.05, 3.30)):
    r = rad(y) * 1.13; e = opt = dict(engrave=.05); m.ring((0, y, 0), (0, 1, 0), r, B, w=.135, t=.030, ry=r * .85, sides=8, lod=3, n=48, seed=1700 + k, opt=e, dens=.8); m.ring((0, y, 0), (0, 1, 0), r + .013, B, w=.055, t=.028, ry=r * .85 + .013, sides=8, lod=3, mat='team', n=48, seed=1703 + k, dens=.9)
    for dy in (-.078, .078): m.ring((0, y + dy, 0), (0, 1, 0), r + .004, B, w=.018, t=.030, ry=r * .85 + .004, sides=8, lod=1, n=48, seed=int(1706 + k * 2 + (dy > 0)), dens=.6)
    for i in range(8): a = 2 * math.pi * (i + .5) / 8; p = at_(a, y, r + .035); m.gem(crystal(p - V(0, .085, 0), V(0, 1, 0), .17, .030, sides=6, tip=.45, base_tip=.45, seed=1712 + 8 * k + i), 'cyan' if i % 2 else 'frost', B, bev=.003, lod=1, glow=1., crack=1)
# lancet windows, front and back
for s in (1, -1):
    z = .588; F = lambda x, y, o=0.: V(x * s, y, s * (z - .055 * (y - 1.3) + o)); n = V(0, .055, s); W_ = .205; ys = 2.36; arch = [(-W_, ys), (-W_ * .86, ys + .17), (-W_ * .5, ys + .33), (0, ys + .47), (W_ * .5, ys + .33), (W_ * .86, ys + .17), (W_, ys)]
    lancets = []
    for q in (-1, 1):
        c = q * W_ * .5; w = W_ * .43
        for j in range(5): y0 = 1.24 + .235 * j; h = [F(c + a * w, y0 + b, o) for a in (-1, 1) for b in (.008, .225) for o in (-.05, 0.)] + [F(c + a * w * .55, y0 + b, .016) for a in (-1, 1) for b in (.06, .175)]; m.gem(hull(h, 1740 + j * 2 + (q > 0) + 10 * (s > 0), axis=V(0, 1, 0)), ('violet', 'deep', 'violet', 'frost')[(j * 3 + (q > 0) + (s > 0)) % 4], B, bev=.003, lod=2, glow=1.5 if (j + (q > 0)) % 2 else .9, crack=2, dens=1.1)
        y0 = 1.24 + .235 * 5; m.gem(hull([F(c + a * w, y0 + .008, o) for a in (-1, 1) for o in (-.05, 0)] + [F(c + a * w * .75, y0 + .10, o) for a in (-1, 1) for o in (-.05, 0)] + [F(c, y0 + .19, o) for o in (-.05, 0)] + [F(c, y0 + .06, .016)], 1761 + (q > 0) + 2 * (s > 0), axis=V(0, 1, 0)), 'violet', B, bev=.003, lod=2, glow=1.5, crack=2, dens=1.1)
        m.bar([F(c - w * 1.06, y0, .010), F(c - w * .75, y0 + .115, .010), F(c, y0 + .21, .010), F(c + w * .75, y0 + .115, .010), F(c + w * 1.06, y0, .010)], .012, B, segs=((14, 6), (6, 4)), seed=1765 + (q > 0) + 2 * (s > 0), dens=.7)
        m.gem(crystal(F(c, 1.24 + .235 * (2 if q > 0 else 3) + .115, .012), n, .05, .036, sides=6, tip=.55, base_tip=0, seed=1770 + q + 3 * (s > 0)), 'cyan', B, bev=.002, lod=1)
    m.bar([F(-W_, 1.22, .016)] + [F(x, y, .016) for x, y in arch] + [F(W_, 1.22, .016)], .026, B, ry=.030, segs=((30, 8), (14, 6), (8, 4), (8, 3)), seed=1780 + (s > 0)); m.bar([F(0, 1.22, .012), F(0, 2.50, .012)], .017, B, segs=((6, 8), (3, 6), (1, 4)), seed=1782 + (s > 0)); m.bar([F(-W_ - .03, 1.215, .02), F(W_ + .03, 1.215, .02)], .028, B, segs=((3, 8), (1, 6), (1, 4)), seed=1784 + (s > 0))
    for j in range(1, 5): m.bar([F(-W_, 1.24 + .235 * j, .006), F(W_, 1.24 + .235 * j, .006)], .010, B, segs=((4, 6), (1, 4)), seed=1786 + j + 5 * (s > 0), dens=.6)
    c = F(0, 2.625, .010); m.gem(crystal(c - n * .05, n, .075, .062, sides=8, tip=.3, base_tip=.1, seed=1800 + (s > 0)), 'cyan', B, bev=.003, lod=2, dens=1.2); rose(m, B, c + n * .012, n, .082, seed=1803 + (s > 0) * 20, petals=8, t=.011)
    # gablet over the window
    m.bar([F(-.29, 2.62, -.03), F(0, 3.16, -.012), F(.29, 2.62, -.03)], .020, B, segs=((12, 8), (4, 6), (2, 4)), seed=1845 + (s > 0)); m.gem(crystal(F(0, 3.12, -.01), V(0, 1, s * .05), .26, .040, sides=6, tip=.6, base_tip=.15, seed=1847 + (s > 0)), 'violet', B, bev=.003, lod=2, glow=1.3, crack=2)
    for q in (-1, 1):                                       # flying buttresses with little pinnacles
        m.gem(crystal(F(q * .345, 1.10, .0), V(q * .02, 1, -s * .03), 1.38, .060, sides=6, tip=.24, base_tip=.05, seed=1850 + q + 3 * (s > 0)), 'frost', B, bev=.005, lod=3, glow=1., crack=4); m.ring(F(q * .352, 1.80, .0), V(0, 1, 0), .066, B, w=.03, t=.012, sides=6, lod=1, seed=1856 + q + 3 * (s > 0)); m.ring(F(q * .36, 2.24, .0), V(0, 1, 0), .058, B, w=.03, t=.012, sides=6, lod=1, seed=1862 + q + 3 * (s > 0))
# arms: hanging crystals, banded
t0 = len(m.parts); A = V(1.04, 2.27, 0)
m.gem(crystal(A - V(.02, .745, 0), V(.03, 1, 0), 1.50, .175, sides=6, tip=.34, base_tip=.42, jit=.12, seed=1870, ref=V(1, 0, 0)), 'frost', 'Arm.L', bev=.010, glow=1.3, crack=7, dens=1.1)
for i, (dx, dz, y0, L, r) in enumerate(((.13, .09, 1.72, .95, .07), (-.10, .11, 1.80, .80, .06), (.10, -.12, 1.76, .86, .065), (-.09, -.11, 1.86, .70, .055))): m.gem(crystal(V(A[0] + dx, y0, dz), V(dx * .25, 1, dz * .3), L, r, sides=5, tip=.35, base_tip=.4, seed=1871 + i), ('shadow', 'violet', 'deep', 'shadow')[i], 'Arm.L', bev=.005, lod=2 if i < 2 else 1, glow=1., crack=3)
for y, w, k in ((2.30, .15, 0), (2.14, .05, 1), (2.47, .05, 2)): m.ring((A[0] - .02 + .03 * (y - 2.27) + .01, y, 0), (0, 1, 0), .208 - .012 * (k > 0), 'Arm.L', w=w, t=.024, ry=.200, sides=6, lod=3 if k == 0 else 1, n=40, seed=1880 + k, opt=dict(engrave=.05), dens=.9)
m.ring((A[0] - .01, 2.30, 0), (0, 1, 0), .220, 'Arm.L', w=.07, t=.024, ry=.212, sides=6, lod=3, mat='team', n=40, seed=1884)
m.gem(crystal(A + V(.20, 0.03, 0), V(1, 0, 0), .10, .06, sides=6, tip=.6, base_tip=0, seed=1885), 'cyan', 'Arm.L', bev=.003, lod=2); rose(m, 'Arm.L', A + V(.225, .03, 0), V(1, 0, 0), .075, seed=1886)
m.mirror(t0)
# spire: stepped caps, corner pinnacles, crockets climbing to a burning tip
S = 'Spire'
m.gem(slab([octa(3.36, .47), octa(3.54, .40), octa(3.60, .30), octa(3.92, .22)], 1900), 'frost', S, bev=.010, glow=1., crack=5); m.gem(crystal(V(0, 3.62, 0), V(0, 1, 0), 1.02, .20, sides=8, tip=.72, base_tip=0, seed=1901, ref=V(math.sin(.39), 0, math.cos(.39))), 'shadow', S, bev=.007, glow=1.5, crack=6, dens=1.2)
for k, (y, r) in enumerate(((3.38, .49), (3.58, .345), (3.92, .212), (4.16, .165))): m.ring((0, y, 0), (0, 1, 0), r, S, w=.05 - .006 * k, t=.020, ry=r * (.86 if k < 2 else .95), sides=8, lod=2 if k in (0, 2) else 1, n=40, seed=1903 + k)
for i in range(8):
    a = 2 * math.pi * (i + .5) / 8; big = i % 2 == 0; p = at_(a, 3.42, .43 if big else .40); m.gem(crystal(p, V(math.sin(a) * .16, 1, math.cos(a) * .14), .50 if big else .30, .062 if big else .042, sides=6, tip=.55, base_tip=.05, seed=1910 + i), 'frost' if big else 'violet', S, bev=.004, lod=3 if big else 1, glow=1., crack=2)
    if big: m.ring(p + V(math.sin(a) * .03, .17, math.cos(a) * .03), (math.sin(a) * .16, 1, math.cos(a) * .14), .066, S, w=.026, t=.011, sides=6, lod=1, seed=1920 + i)
    m.bar([at_(a, 3.60, .315), V(math.sin(a) * .20, 3.95, math.cos(a) * .19), V(math.sin(a) * .148, 4.18, math.cos(a) * .145), V(math.sin(a) * .03, 4.60, math.cos(a) * .03)], .008, S, segs=((12, 6), (4, 4)), seed=1930 + i, dens=.6)
    for j in range(3): y = 3.74 + .20 * j + .03 * (i % 2); r = float(np.interp(y, [3.6, 3.95, 4.18, 4.6], [.31, .2, .148, .03])); m.gem(crystal(V(math.sin(a) * r, y, math.cos(a) * r), V(math.sin(a), .75, math.cos(a)), .085 - .012 * j, .014, sides=4, tip=.6, base_tip=0, seed=1940 + 3 * i + j), 'frost', S, bev=.002, lod=1 if j == 0 else 0, glow=.7, crack=1, dens=.8)
m.gem(crystal(V(0, 4.38, 0), V(0, 1, 0), .31, .050, sides=6, tip=.6, base_tip=.4, seed=1970), 'cyan', S, bev=.003, lod=3); m.ring((0, 4.46, 0), (0, 1, 0), .056, S, w=.02, t=.010, lod=1, n=14, seed=1971)
# floating shards
for i in range(8):
    a = 2 * math.pi * i / 8; c = V(math.sin(a) * 1.385, 1.55 + (.03, 0, -.03, 0)[i % 4], math.cos(a) * 1.385); t = V(math.sin(a) * .12, 1, math.cos(a) * .12); m.gem(crystal(c - V(0, .20, 0), t, .40, .062, sides=6, tip=.4, base_tip=.42, seed=1980 + i), ('frost', 'violet')[i % 2], 'Float.Orbit', bev=.004, lod=3, glow=1.4, crack=3); m.ring(c, t, .066, 'Float.Orbit', w=.022, t=.010, sides=6, lod=1, seed=1988 + i)
for i in range(6): a = 2 * math.pi * i / 6; c = V(math.cos(a) * .64, 3.745 + .025 * (-1) ** i, math.sin(a) * .64); m.gem(crystal(c - V(0, .11, 0), V(0, 1, 0), .22, .036, sides=6, tip=.42, base_tip=.42, seed=2000 + i), 'cyan' if i % 2 else 'violet', 'Float.Halo', bev=.003, lod=3 if i % 2 else 2, glow=1.4, crack=2); m.ring(c, (0, 1, 0), .039, 'Float.Halo', w=.014, t=.008, sides=6, lod=1, seed=2006 + i)
m.ring((0, 3.745, 0), (0, 1, 0), .64, 'Float.Halo', w=.012, t=.010, lod=2, n=64, seed=2015)
if __name__ == '__main__': finish(m)
