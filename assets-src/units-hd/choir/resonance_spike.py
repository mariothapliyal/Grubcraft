"""Resonance Spike: a lance of raw quartz hung in tuning-fork cradles under a roof of overlapping glass scales."""
from body import *
SG = '/mnt/project-files/assets-src/grubcraft/siege/choir/'
m = Model('resonance-spike', SG + 'resonance-spike/resonance-spike.glb'); m.budget = (26000, 9000, 2600, 700); S = .865
q = lambda x, y, z: V(x, z, -y) * S                          # the first model's drawing: x across, y towards the back, z up
ZC = 1.30; X = V(1, 0, 0); Y = V(0, 1, 0); Zf = V(0, 0, 1); rng = np.random.default_rng(81)
# ---- the spike: one great crystal, with slimmer ones grown along it
B = 'Spike'; m.gem(crystal(q(0, 1.78, ZC), Zf, 4.32 * S, .40 * S, sides=6, tip=.27, base_tip=.05, jit=.10, seed=2101, ref=Y), 'frost', B, bev=.010, glow=1.8, crack=12, dens=1.25)
for i in range(6):                                          # laid along its corners, ending short of the point
    a = 2 * math.pi * (i + .5) / 6; o = V(math.cos(a), math.sin(a), 0) * .345 * S; y0 = 1.70 - .12 * (i * 2 % 3); L = (3.1, 2.5, 2.8, 3.0, 2.4, 2.7)[i]
    m.gem(crystal(q(0, y0, ZC) + o, V(-o[0] * .06, -o[1] * .06, 1), L * S, (.115 + .02 * (i % 2)) * S, sides=5, tip=.16, base_tip=.05, jit=.14, seed=2102 + i, ref=o), ('shadow', 'violet', 'frost', 'deep', 'violet', 'frost')[i], B, bev=.006, lod=3 if i % 2 else 2, glow=1.2, crack=5)
for i in range(3):                                          # pewter veins closing on the tip
    a = 2 * math.pi * (i + .25) / 3; r = lambda k: V(math.cos(a), math.sin(a), 0) * k * S; m.bar([q(0, -1.42, ZC) + r(.375), q(0, -1.75, ZC) + r(.265), q(0, -2.15, ZC) + r(.13), q(0, -2.44, ZC) + r(.03)], .016 * S, B, segs=((14, 6), (6, 4), (3, 3)), seed=2110 + i)
m.gem(crystal(q(0, -2.30, ZC), Zf, .36 * S, .060 * S, sides=6, tip=.75, base_tip=.3, seed=2114), 'cyan', B, bev=.002, lod=2); m.ring(q(0, -2.28, ZC), Zf, .092 * S, B, w=.05 * S, t=.02 * S, sides=6, lod=1, n=18, seed=2115)
m.gem(crystal(q(0, 1.72, ZC), -Zf, .62 * S, .23 * S, sides=6, tip=.55, base_tip=.05, seed=2116, ref=Y), 'violet', B, bev=.005, lod=3, glow=1.6, crack=4)
for i in range(7): a = 2 * math.pi * i / 7; m.gem(crystal(q(math.cos(a) * .24, 1.72, ZC + math.sin(a) * .24), V(math.cos(a) * .55, math.sin(a) * .55, -1), rng.uniform(.24, .42) * S, .06 * S, sides=5, tip=.5, base_tip=0, seed=2117 + i), ('frost', 'deep', 'shadow')[i % 3], B, bev=.003, lod=2 if i % 2 else 1, glow=.9, crack=2)
def collar(b, y, r, i, studs=True):
    c = q(0, y, ZC); m.ring(c, Zf, r * S, b, w=.24 * S, t=.040 * S, sides=0, lod=3, n=40, seed=2130 + i, opt=dict(engrave=.05), dens=.9); m.ring(c, Zf, (r + .030) * S, b, w=.085 * S, t=.032 * S, lod=3, mat='team', n=40, seed=2134 + i)
    for d in (-.115, .115): m.ring(c + Zf * d * S, Zf, (r + .012) * S, b, w=.035 * S, t=.05 * S, lod=1, n=40, seed=int(2140 + 2 * i + (d > 0)))
    for j in range(6 if studs else 0):
        a = 2 * math.pi * j / 6; n = V(math.cos(a), math.sin(a), 0); m.gem(crystal(c + n * (r + .03) * S, n, .17 * S, .045 * S, sides=6, tip=.6, base_tip=0, seed=2150 + 6 * i + j), 'violet', b, bev=.002, lod=2, glow=1.3, crack=1); m.ring(c + n * (r + .055) * S, n, .05 * S, b, w=.02 * S, t=.012 * S, sides=6, n=12, lod=1, seed=2170 + 6 * i + j)
collar('Spike', 1.45, .53, 0, False); collar('Ring.F', -1.35, .53, 1); collar('Ring.B', .15, .53, 2)
# ---- cradle: a beam, four forks, crystal feet
B = 'Cradle'
m.gem(hull([q(sx * w, y, z) for y, w, z0, z1 in ((2.65, .13, .50, .66), (2.3, .17, .47, .69), (-1.35, .17, .47, .69), (-1.92, .09, .52, .66)) for sx in (-1, 1) for z in (z0, z1)], 2190, axis=Zf), 'iron', B, bev=.008, lod=3, opt=dict(engrave=.05))
for s in (-1, 1): m.bar([q(s * .175, 2.35, .58), q(s * .18, -1.3, .58), q(s * .10, -1.86, .59)], .030 * S, B, ry=.045 * S, segs=((10, 8), (4, 6), (2, 4)), mat='team', seed=2191 + s)
for i in range(7): y = 2.0 - .55 * i; m.gem(plate(q(0, y, .705), Zf, Y, .36 * S, .24 * S, .05 * S, seed=2195 + i), 'frost' if i % 2 else 'shadow', B, bev=.004, lod=2 if i % 2 else 1, glow=.8, crack=2)
R = .80
for n, y in enumerate((-1.0, .1, 1.2, 2.3)):
    pth = [(-1.0, .82), (-.955, .62), (-.88, .40)] + [(R * math.cos(math.pi + math.pi * i / 10), R * .95 * math.sin(math.pi + math.pi * i / 10)) for i in range(11)] + [(.88, .40), (.955, .62), (1.0, .82)]
    m.bar([q(x, y, ZC + z) for x, z in pth], .066 * S, B, ry=.080 * S, segs=((44, 10), (22, 6), (10, 4), (6, 3)), seed=2210 + n, opt=dict(engrave=.05), dens=.8); m.bar([q(x, y - .075, ZC + z) for x, z in pth[2:-2]], .016 * S, B, segs=((30, 6), (14, 4)), seed=2214 + n)
    m.patch(lathe(q(0, y, .60), Y, [(.10 * S, 0), (.13 * S, .02), (.10 * S, .05), (.070 * S, .10), (.075 * S, .16), (.11 * S, .19)]), [(14, 8), (10, 5), (6, 2)], 'pewter', B, seed=2218 + n)
    for a in (238, 270, 302): t = math.radians(a); c = q(R * math.cos(t), y, ZC + R * .95 * math.sin(t)); m.ring(c, V(-math.sin(t), math.cos(t), 0), .086 * S, B, w=.13 * S, t=.018 * S, ry=.098 * S, ref=Zf, mat='team', lod=3 if a == 270 else 1, n=16, seed=2222 + 3 * n + a)
    for s in (-1, 1):
        m.ring(q(s * .975, y, ZC + .70), V(s * .2, 1, 0), .078 * S, B, w=.12 * S, t=.018 * S, ry=.09 * S, ref=Zf, mat='team', lod=3, n=16, seed=2240 + 2 * n + s); m.gem(crystal(q(s * .99, y, ZC + .80), V(s * .16, 1, 0), .24 * S, .062 * S, sides=6, tip=.5, base_tip=.15, seed=2250 + 2 * n + s), 'cyan', B, bev=.003, lod=2)
        m.gem(crystal(q(s * .74, y, ZC - .36), V(-s * 1, .55, 0), .22 * S, .055 * S, sides=5, tip=.35, base_tip=0, seed=2260 + 2 * n + s), 'frost', B, bev=.003, lod=1, glow=1., crack=2)      # glass pads that hold the spike off the metal
for x, y in ((-.5, -1.0), (.5, -1.0), (-.5, 2.0), (.5, 2.0)):
    i = int(x * 4 + y + 9); s = 1 if x > 0 else -1; m.gem(crystal(q(x, y, .66), -Y, .66 * S, .135 * S, sides=6, tip=.55, base_tip=.12, seed=2270 + i), 'deep', B, bev=.006, lod=3, glow=1.5, crack=4); m.bar([q(s * .12, y, .58), q(s * .3, y, .64), q(x, y, .56)], .045 * S, B, segs=((10, 8), (4, 6), (2, 4)), seed=2280 + i); m.ring(q(x, y, .53), Y, .145 * S, B, w=.07 * S, t=.02 * S, sides=6, lod=2, n=18, seed=2290 + i)
    for j in range(3): a = 2 * math.pi * j / 3 + i; m.gem(crystal(q(x + .09 * math.cos(a), y + .09 * math.sin(a), .56), V(math.cos(a) * .25, -1, -math.sin(a) * .25), .36 * S, .05 * S, sides=5, tip=.5, base_tip=0, seed=2300 + 3 * i + j), 'frost' if j else 'violet', B, bev=.003, lod=1, glow=.9, crack=1)
m.bar([q(-.25, -2.0, 1.12), q(-.25, -2.0, .85), q(-.17, -2.0, .68), q(0, -2.0, .62), q(.17, -2.0, .68), q(.25, -2.0, .85), q(.25, -2.0, 1.12)], .045 * S, B, segs=((24, 8), (12, 6), (6, 4)), seed=2330); m.bar([q(0, -1.75, .59), q(0, -2.0, .62)], .055 * S, B, segs=((3, 8), (1, 6), (1, 4)), seed=2331)
for s in (-1, 1): m.gem(crystal(q(s * .25, -2.0, 1.10), V(s * .1, 1, .1), .16 * S, .05 * S, sides=5, tip=.6, base_tip=.1, seed=2333 + s), 'cyan', B, bev=.002, lod=2)
# ---- roof: scales of glass on a pewter frame
B = 'Roof'; SL = math.radians(21); RZ = 2.75; rz = lambda x: RZ - abs(x) * math.tan(SL)
m.bar([q(0, -1.72, RZ - .10), q(0, .5, RZ - .10), q(0, 2.82, RZ - .10)], .052 * S, B, segs=((12, 8), (4, 6), (1, 4), (1, 3)), seed=2340)
for s in (-1, 1):
    for x in (.70, 1.15): m.bar([q(s * x, -1.7, rz(x) - .10), q(s * x, 2.8, rz(x) - .10)], .028 * S, B, segs=((8, 6), (2, 5), (1, 4)), seed=int(2342 + s * 2 + x * 4))
    for j, y in enumerate((-1.4, 0., 1.4, 2.6)): m.bar([q(s * 1.36, y, rz(1.36) - .13), q(s * .7, y, rz(.7) - .10), q(0, y, RZ - .08)], .030 * S, B, segs=((8, 6), (2, 5), (1, 4)), seed=2350 + j + 4 * (s > 0)); m.gem(crystal(q(s * 1.36, y, rz(1.36) - .10), V(s * .5, -1, 0), .16 * S, .035 * S, sides=5, tip=.6, base_tip=.1, seed=2360 + j + 4 * (s > 0)), 'violet', B, bev=.002, lod=1, glow=1.2, crack=1)
def scale(s, x, y, L, W, i, mat, lod=3, lift=0.):
    sl = SL * s; n = V(math.sin(sl), math.cos(sl), .10 + rng.uniform(-.05, .05)); down = unit(V(s * math.cos(sl), -abs(math.sin(sl)), rng.uniform(-.10, .10)))
    c = q(s * x, y, rz(x) + lift); e = np.cross(n, down); e = unit(e); n = unit(np.cross(down, e)); n = n if n[1] > 0 else -n
    o = [(-.5, -.34), (-.5, .34), (-.05, .50), (.28, .40), (.5, .06), (.44, -.18), (.22, -.44), (-.1, -.5)]; o = [(a * (1 + rng.uniform(-.08, .08)), b * (1 + rng.uniform(-.08, .08))) for a, b in o]
    P = [c + down * a * W * S + e * b * L * S - n * .012 for a, b in o] + [c + down * a * W * S * .93 + e * b * L * S * .93 + n * .012 for a, b in o] + [c + down * a * W * S * .5 + e * b * L * S * .5 + n * .034 for a, b in o] + [c + down * a * W * S * .5 + e * b * L * S * .5 - n * .026 for a, b in o]
    m.gem(hull(P, 2400 + i, axis=e), mat, B, bev=.005, lod=lod, glow=1.2 if i % 5 == 0 else .8, crack=4)
    if mat != 'team': m.gem(crystal(c - down * W * .36 * S + n * .02, n, .05 * S, .035 * S, sides=6, tip=.4, base_tip=0, seed=2480 + i), 'pewter', B, bev=.002, lod=0)
k = 0
for s in (-1, 1):
    for col, y in enumerate((-1.42, -.48, .46, 1.40, 2.34)): scale(s, 1.24, y, 1.02, .52, k, ('shadow', 'frost', 'violet', 'frost', 'shadow')[col]); k += 1
    for col, y in enumerate((-1.05, -.10, .85, 1.80, 2.62)): scale(s, .86, y, 1.04, .58, k, ('frost', 'shadow', 'frost', 'shadow', 'frost')[col], 3, .045); k += 1
    for col, y in enumerate((-1.35, -.40, .55, 1.50, 2.38)): scale(s, .42, y, 1.06, .66, k, ('frost', 'violet', 'team', 'violet', 'frost')[col], 3, .085); k += 1
for i in range(11): y = -1.55 + .42 * i; m.gem(plate(q(0, y, RZ + .085), Zf, Y, .50 * S, .20 * S, .055 * S, seed=2500 + i), 'shadow' if i % 2 else 'frost', B, bev=.004, lod=2 if i % 2 else 1, glow=.8, crack=2)
for e, y in ((0, -1.62), (1, 2.62)):
    f = 1 if e == 0 else -1; m.gem(crystal(q(0, y, RZ + .04), V(0, 1, f * .75), .46 * S, .080 * S, sides=6, tip=.5, base_tip=.05, seed=2520 + e), 'cyan' if e == 0 else 'violet', B, bev=.003, lod=3, glow=1.4, crack=2)
    for i in range(6): m.gem(crystal(q(rng.uniform(-.12, .12), y + rng.uniform(-.1, .1), RZ + .04), V(rng.uniform(-.7, .7), 1, f * rng.uniform(.2, 1.1)), rng.uniform(.2, .36) * S, .046 * S, sides=5, tip=.45, base_tip=0, seed=2523 + 7 * e + i), ('frost', 'deep', 'shadow')[i % 3], B, bev=.003, lod=2 if i % 2 else 1, glow=.9, crack=2)
# ---- echoes
for s, b in ((1, 'L'), (-1, 'R')):
    B = f'Float.Echo.{b}'; m.gem(crystal(q(s * .95, -1.0, ZC + .30), Zf, 1.0 * S, .085 * S, sides=6, tip=.42, base_tip=.28, seed=2540 + s, ref=Y), 'violet', B, bev=.004, lod=3, glow=1.6, crack=4); m.gem(crystal(q(s * 1.05, -.80, ZC - .10), V(0, .1, 1), .62 * S, .055 * S, sides=5, tip=.42, base_tip=.3, seed=2543 + s), 'frost', B, bev=.003, lod=2, glow=1.2, crack=2)
    m.ring(q(s * .95, -1.45, ZC + .30), Zf, .092 * S, B, w=.05 * S, t=.016 * S, sides=6, lod=1, n=18, seed=2546 + s)
if __name__ == '__main__': finish(m)
