"""Phase Arch: a siege tower that is a doorway. A pointed arch of quartz stones on clustered piers, two membranes in the
opening, a landing deck at wall height and ghost echoes behind. Also writes the building stages and the broken pieces."""
from body import *
SG = '/mnt/project-files/assets-src/grubcraft/siege/choir/'
m = Model('phase-arch', SG + 'phase-arch/phase-arch.glb', res=4096); m.budget = (33000, 10500, 3000, 800); m.slim = (1.6, 2.15); S = .96; X, Y, Z = np.eye(3); PT = m.parts
q = lambda x, y, z: V(x, z, -y) * S; rng = np.random.default_rng(70)
ZS, RI, RO, CX = 3.8, 2.2, 3.1, 1.1; DI, DO = .70, .80; DZ = 4.4; NV = 8
def arc(R, f): p = math.acos(CX / R) * f; return (-CX + R * math.cos(p), ZS + R * math.sin(p))
dep = lambda R: DI + (DO - DI) * (R - RI) / (RO - RI)
def octa(rx, ry, z): return [q(math.sin(2 * math.pi * i / 8 + math.pi / 8) * rx, -math.cos(2 * math.pi * i / 8 + math.pi / 8) * ry, z) for i in range(8)]
# ---- base
PT.tag = 'base'; B = 'Root'
m.gem(hull(octa(2.05, 2.28, .42) + octa(2.17, 2.40, .50) + octa(2.17, 2.40, .72) + octa(2.10, 2.32, .78), 4001, axis=X), 'iron', B, bev=.012, lod=3)
m.gem(hull(octa(2.0, 2.22, .70) + octa(1.93, 2.13, .93) + octa(1.86, 2.06, 1.0), 4002, axis=X), 'shadow', B, bev=.010, lod=3, glow=1.8, crack=16)
for i in range(8):
    o = octa(2.185, 2.415, .60); a, b = o[i], o[(i + 1) % 8]; d = b - a; m.bar([a + V(0, .125, 0), b + V(0, .125, 0)], .030, B, segs=((8, 6), (2, 5), (1, 4)), seed=4010 + i); m.bar([a - V(0, .10, 0), b - V(0, .10, 0)], .024, B, segs=((8, 6), (1, 4)), seed=4020 + i)
    PT.tag = 'enamel'; m.bar([a + d * (.18 if i % 2 == 0 else .3), b - d * (.18 if i % 2 == 0 else .3)], .035, B, ry=.075, segs=((8, 8), (2, 6), (1, 4), (1, 3)), mat='team', seed=4030 + i); PT.tag = 'base'
    m.gem(crystal(a - V(0, .19, 0), Y, .40, .085, sides=6, tip=.4, base_tip=.35, seed=4040 + i), 'frost' if i % 2 else 'violet', B, bev=.004, lod=2, glow=1.1, crack=2)
    t = octa(1.80, 1.98, 1.002); m.bar([t[i], t[(i + 1) % 8]], .016, B, segs=((6, 5), (1, 4)), seed=4050 + i)
PT.tag = 'light'
for r, mat, i in ((.95, 'cyan', 0), (.72, 'team', 1), (.45, 'cyan', 2)): m.patch(tube(ring_path(q(0, 1.35, 1.004), Y, r * S, r * .92 * S, Z, sides=8), .035 if mat == 'team' else .022, .012, ref=Y, closed=True, p=.5), [(40, 6), (24, 4), (8, 3)], mat, B, seed=4060 + i)
for y in (-.74, .74): m.bar([q(-1.03, y, 1.004), q(1.03, y, 1.004)], .035, B, ry=.012, segs=((12, 6), (2, 4), (1, 3)), mat='cyan', seed=int(4065 + y * 2))
PT.tag = 'base'
for i, (x, y) in enumerate(((-1.4, -1.5), (1.4, -1.5), (-1.6, 0.), (1.6, 0.), (-1.4, 1.6), (1.4, 1.6), (0, -1.9), (0, 1.9))):
    m.gem(crystal(q(x, y, .58), -Y, .58 * S, .165, sides=6, tip=.55, base_tip=.05, seed=4070 + i), 'deep', B, bev=.007, lod=3, glow=1.6, crack=4); m.ring(q(x, y, .40), Y, .172, B, w=.05, t=.028, sides=6, lod=1, n=18, seed=4080 + i)
    for j in range(4): a = math.pi / 2 * j + i; m.gem(crystal(q(x + .14 * math.cos(a), y + .14 * math.sin(a), .46), V(math.cos(a) * .3, -1, -math.sin(a) * .3), rng.uniform(.22, .36), .062, sides=5, tip=.5, base_tip=0, seed=4090 + 4 * i + j), ('frost', 'shadow', 'violet', 'frost')[j], B, bev=.004, lod=2 if j == 0 else 1, glow=.9, crack=1)
# ---- the right half; the left is its mirror
n0 = len(PT); A = 'Arch.R'; PT.tag = 'pierR'; xc = 1.55
def pier(z0, z1, i, tag, seed0, top=False):
    PT.tag = tag; r = lambda k, z: [q(xc + math.sin(2 * math.pi * t / 8 + math.pi / 8) * .44 * k, -math.cos(2 * math.pi * t / 8 + math.pi / 8) * .74 * k, z) for t in range(8)]
    m.gem(hull(r(1, z0) + r(.97, z1), seed0, axis=Y), 'shadow', A, bev=.010, lod=3, glow=1.5, crack=8)
def cols(z0, z1, tag, seed0, jag=0.):                       # clustered crystal columns: corners, then front, back and outer side
    PT.tag = tag
    for i in range(8):
        a = 2 * math.pi * i / 8 + math.pi / 8; x, y = xc + math.sin(a) * .385, math.cos(a) * .70; e = z1 - (rng.uniform(0, jag) if jag else 0); m.gem(crystal(q(x, y, z0), Y, (e - z0) * S, .110, sides=6, tip=.05 if not jag else .22, base_tip=.03, jit=.12, seed=seed0 + i, ref=V(math.sin(a), 0, -math.cos(a))), 'frost', A, bev=.007, lod=3, glow=1.1 if i % 3 == 0 else .7, crack=4)
    for i, (x, y) in enumerate(((1.99, .0), (1.985, .24), (1.985, -.24), (1.27, .74), (1.83, .74), (1.27, -.74), (1.83, -.74))): e = z1 - (rng.uniform(0, jag) if jag else .12 + .25 * (i % 3)); m.gem(crystal(q(x - (.02 if i < 3 else 0), y, z0 + .05), Y, (e - z0) * S, .075, sides=5, tip=.10, base_tip=.06, jit=.14, seed=seed0 + 10 + i), ('shadow', 'violet', 'deep')[i % 3], A, bev=.005, lod=2 if i % 2 == 0 else 1, glow=1., crack=4)
pier(1.0, 3.78, 0, 'pierR', 4200); cols(1.0, 3.70, 'pierR', 4210)
def band(z, w, seed, team=True, k=1.):                      # rings follow the pillar's own eight sides, so the 2 m passage stays clear
    def ring(z, s, w, t, lod, mat, sd, **kw):
        a = (np.arange(48) / 6 * 1.); n = np.floor(a); f = (a - n)[:, None]; P = lambda h: np.array([q(xc + math.sin(2 * math.pi * h_ / 8 + math.pi / 8) * .44 * s, -math.cos(2 * math.pi * h_ / 8 + math.pi / 8) * .74 * (s * .5 + .56), z) for h_ in h])
        m.patch(tube(P(n) * (1 - f) + P(n + 1) * f, w / 2, t / 2, ref=Y, closed=True, p=.55), [(48, 8), (16, 6), (8, 4), (8, 3)][:lod + 1], mat, A, seed=sd, **kw)
    ring(z, 1.12 * k, w, .045, 3, 'pewter', seed, opt=dict(engrave=.06))
    if team: ring(z, 1.15 * k, w * .42, .045, 3, 'team', seed + 1)
    for d in (-1, 1): ring(z + d * w * .58 / S, 1.14 * k, .030, .050, 1, 'pewter', seed + 3 + d)
PT.tag = 'pierR'
for i, (z, w) in enumerate(((1.10, .20), (1.75, .13), (3.50, .13), (3.72, .17))): band(z, w, 4240 + 6 * i, i != 0)
for s in (1, -1):                                           # lancets, front and back
    F = lambda x, z, o=0.: q(xc + x, -s * (.765 + o), z); n = V(0, 0, s); w = .165
    for j in range(5): z0 = 1.92 + .24 * j; m.gem(hull([F(a * w, z0 + b, o) for a in (-1, 1) for b in (.008, .232) for o in (-.06, 0.)] + [F(a * w * .55, z0 + b, .020) for a in (-1, 1) for b in (.06, .18)], 4270 + j + 8 * (s > 0), axis=Y), ('violet', 'deep', 'violet', 'frost', 'violet')[(j + (s > 0)) % 5], A, bev=.004, lod=2, glow=1.6 if j % 2 == 0 else 1., crack=2)
    m.gem(hull([F(a * w * k, z, o) for a in (-1, 1) for k, z in ((1, 3.128), (.72, 3.24)) for o in (-.06, 0)] + [F(0, 3.36, o) for o in (-.06, 0)] + [F(0, 3.2, .02)], 4290 + (s > 0), axis=Y), 'violet', A, bev=.004, lod=2, glow=1.6, crack=2)
    m.bar([F(-w - .02, 1.90, .02), F(-w - .02, 3.12, .02), F(-w * .75, 3.27, .02), F(0, 3.41, .02), F(w * .75, 3.27, .02), F(w + .02, 3.12, .02), F(w + .02, 1.90, .02), F(-w - .02, 1.90, .02)], .026, A, segs=((36, 8), (18, 6), (8, 4), (8, 3)), seed=4295 + (s > 0))
    for j in range(1, 6): z = 1.92 + .24 * j; m.bar([F(-w, z, .008), F(w, z, .008)], .012, A, segs=((4, 6), (1, 4)), seed=4300 + j + 8 * (s > 0))
    m.gem(crystal(F(0, 2.52, .0), n, .07, .055, sides=6, tip=.5, base_tip=0, seed=4320 + (s > 0)), 'cyan', A, bev=.003, lod=1); rose(m, A, F(0, 2.52, .035), n, .075, seed=4325 + 20 * (s > 0), t=.010)
PT.tag = 'druseR'
for i in range(15):
    s = 1 if i % 5 < 3 else -1; z = (1.25, 1.35, 1.95)[i % 3]; L = rng.uniform(.30, .60); m.gem(crystal(q(1.82 + rng.uniform(-.08, .08), -s * .70, z + rng.uniform(-.1, .1)), V(rng.uniform(-.25, .30), rng.uniform(.15, .95), s * rng.uniform(.6, 1.1)), L, rng.uniform(.05, .085), sides=6, tip=.42, base_tip=0, seed=4360 + i), ('deep', 'frost', 'violet', 'shadow')[i % 4], A, bev=.005, lod=2 if i % 2 else 1, glow=1., crack=2)
def stone(i, tag, seed, f0=None, f1=None, off=V(0, 0, 0), full=True):
    PT.tag = tag; f0 = i / NV + .010 if f0 is None else f0; f1 = (i + 1) / NV - .010 if f1 is None else f1; ds = rng.uniform(-.03, .03)
    P = [q(*((lambda x, z: (x, sy * dep(R) * (1 + (ds if R == RO else 0)), z))(*arc(R + (rng.uniform(-.03, .05) if R == RO else 0), f)))) + off for R in (RI, RO) for f in (f0, f1) for sy in (-1, 1)]; g = 'frost' if i % 2 == 0 else 'shadow'
    m.gem(hull(P, seed, axis=Z), g, A, bev=.012, lod=3, glow=1.5 if i % 3 == 0 else .9, crack=6)
    if not full: return
    for s in (1, -1):                                       # a raised pane on each face
        P = []
        for R, ff, o in [(R, f, -.03) for R in (2.50, 3.0) for f in (f0 + .012, f1 - .012)] + [(R, f, .030) for R in (2.56, 2.94) for f in (f0 + .022, f1 - .022)]: x, z = arc(R, ff); P.append(q(x, -s * (dep(R) + o), z) + off)
        m.gem(hull(P, seed + 1 + (s > 0), axis=X), ('shadow', 'frost', 'violet')[i % 3], A, bev=.005, lod=2, glow=1.2, crack=2)
    x, z = arc(RO, (f0 + f1) / 2); n = unit(V(x + CX, z - ZS, 0))                   # crockets on the back
    if i % 2:
        for k, y in enumerate((-.42, .05, .46)): m.gem(crystal(q(x, y, z) - n * .03 + off, n + V(0, .5, rng.uniform(-.3, .3)), (.30, .42, .26)[k], .065, sides=6, tip=.45, base_tip=0, seed=seed + 4 + k), ('frost', 'violet', 'deep')[k], A, bev=.004, lod=2 if k == 1 else 1, glow=1.1, crack=2)
for i in range(NV - 1): stone(i, f'stone{i}R', 4400 + 10 * i)
for i in range(NV - 1):                                     # mouldings, cut stone by stone so that the arch can break
    PT.tag = f'stone{i}R'; f0, f1 = i / NV + .004, (i + 1) / NV - .004
    for s in (1, -1): p = lambda R, o: [q(arc(R, f)[0], -s * (dep(R) + o), arc(R, f)[1]) for f in np.linspace(f0, f1, 4)]; m.bar(p(RI + .11, .012), .080, A, ry=.038, ref=Z, segs=((6, 8), (3, 6), (1, 4), (1, 3)), seed=4500 + 4 * i + (s > 0)); m.bar(p(2.40, .012), .045, A, ry=.030, ref=Z, segs=((6, 8), (3, 6), (1, 4), (1, 3)), mat='team', seed=4530 + 4 * i + (s > 0)); m.bar(p(3.045, .002), .030, A, segs=((6, 6), (2, 4)), seed=4560 + 4 * i + (s > 0))
PT.tag = 'braceR'
pa = [q(1.65, 1.95 - 1.25 * t, 1.0 + 2.1 * math.sin(t * math.pi / 2)) for t in np.linspace(0, 1, 9)]; m.bar(pa, .080, A, ry=.065, segs=((26, 8), (12, 6), (5, 4), (3, 3)), seed=4600)
for k in (1, 4, 7): m.ring(pa[k], pa[k + 1] - pa[k - 1], .092, A, w=.12, t=.022, mat='team' if k == 4 else 'pewter', lod=2 if k == 4 else 1, n=16, seed=4602 + k)
for i in range(4): p = pa[2 * i + 1]; m.gem(crystal(p + V(0, .03, -.02), V(rng.uniform(-.3, .3), 1, -.9), .30 - .03 * i, .048, sides=5, tip=.45, base_tip=0, seed=4612 + i), 'frost' if i % 2 else 'violet', A, bev=.003, lod=1, glow=1., crack=2)
PT.tag = 'fork'; B = 'Root'; c = q(1.55, -1.75, 1.0); m.bar([c, c + Y * .32], .050, B, segs=((4, 8), (1, 6), (1, 4)), seed=4620); f = lambda a, h: c + V(a, h, 0)
m.bar([f(-.14, .86), f(-.14, .52), f(-.10, .38), f(0, .32), f(.10, .38), f(.14, .52), f(.14, .86)], .042, B, segs=((24, 8), (12, 6), (6, 4)), seed=4621); m.ring(c + Y * .16, Y, .060, B, w=.10, t=.02, mat='team', lod=1, n=14, seed=4622)
for a in (-1, 1): m.gem(crystal(f(a * .14, .84), Y, .16, .045, sides=5, tip=.6, base_tip=.1, seed=4624 + a), 'cyan', B, bev=.002, lod=1)
PT.tag = 'floatR'; b = 'Float.Shard.L'; p = m.at(b); m.gem(crystal(p - Y * .48, V(.06, 1, 0), 1.14, .120, sides=6, tip=.42, base_tip=.36, seed=4630), 'violet', b, bev=.005, lod=3, glow=1.6, crack=4); m.ring(p, V(.06, 1, 0), .128, b, w=.045, t=.018, sides=6, lod=1, n=18, seed=4631); m.gem(crystal(p + V(-.09, -.86, .34), V(.08, 1, 0), .58, .068, sides=5, tip=.42, base_tip=.36, seed=4632), 'frost', b, bev=.003, lod=2, glow=1.2, crack=2)
# echoes: the arch repeated behind itself in slivers of light
for k, (y, sc) in enumerate(((1.25, 1.0), (1.8, .93))):
    PT.tag = 'echo'; b = f'Echo.{k + 1}'; R = 3.0 * sc; pts = [V(1.95 * sc, 0, z) for z in np.linspace(1.5, ZS * sc, 5)] + [V(-CX + R * math.cos(math.acos(CX / R) * f), 0, ZS * sc + R * math.sin(math.acos(CX / R) * f)) for f in np.linspace(.09, .97, 9)]; pts[4][0] = (pts[3][0] + pts[5][0]) / 2
    D = np.r_[0, np.cumsum([np.linalg.norm(b_ - a_) for a_, b_ in zip(pts, pts[1:])])]; at = lambda d: V(*(np.interp(d, D, [p[i] for p in pts]) for i in range(3)))
    for i in range(12): d = D[-1] * (i + .5) / 12; a_, b_ = at(max(0, d - .22)), at(min(D[-1], d + .22)); u = unit(q(b_[0], 0, b_[2]) - q(a_[0], 0, a_[2])); c = at(d); L = D[-1] / 12 * 1.12 * S; m.gem(crystal(q(c[0], y, c[2]) - u * L / 2, u, L, .030 + .030 * (i / 11), sides=5, tip=.4, base_tip=.4, flat=.7, seed=4650 + 14 * k + i), 'cyan', b, bev=.003, lod=3)
# extra pieces that only the building stages use
for st, zc, sd in ((1, 1.85, 4700), (2, 3.72, 4740)):
    pier(1.0, zc - .06, 0, f'x{st}pierR', sd); cols(1.0, zc + .10, f'x{st}pierR', sd + 5, jag=.45); PT.tag = f'x{st}pierR'; band(1.10, .20, sd + 26, False)
    for i in range(6): a = rng.uniform(0, 6.28); m.gem(crystal(q(xc + .25 * math.sin(a), .5 * math.cos(a), zc - .08), V(rng.uniform(-.15, .15), 1, rng.uniform(-.2, .2)), rng.uniform(.16, .34), .05, sides=5, tip=.6, base_tip=0, seed=sd + 32 + i), 'cyan', A, bev=.003, lod=3 if i < 3 else 2)
stone(1, 'x2stoneR', 4780, f1=1.5 / NV, full=False); stone(4, 'x3stoneR', 4784, f1=4.5 / NV, full=False)
for i, o in ((5, V(.12, .50, 0)), (6, V(.05, .80, 0))): stone(i, 'x3stoneR', 4790 + 10 * i, off=o * S)
PT.tag = 'xsplitR'
for i in range(9): x, z = arc(2.65, 4 / NV); n = unit(V(-(z - ZS), x + CX, 0)); m.gem(crystal(q(x, 0, z) + V(rng.uniform(-.25, .25), rng.uniform(-.2, .2), rng.uniform(-.55, .55)) - n * .10, n + rng.normal(0, .3, 3), rng.uniform(.25, .5), .08, sides=5, tip=.6, base_tip=0, seed=4880 + i), 'deep' if i % 2 else 'shadow', A, bev=.004, lod=2 if i < 5 else 1, glow=.8, crack=2)
m.gem(hull([q(x, y, z) for x, y in ((0, -2.2), (0, -.85), (1.08, -.85), (1.92, -1.05), (1.92, -1.70), (.9, -1.99)) for z in (DZ - .22, DZ)], 4900, axis=X), 'shadow', 'Deck', bev=.01, lod=3, glow=.3, crack=6)
def swap(b): return {'Arch.R': 'Arch.L', 'Float.Shard.L': 'Float.Shard.R'}.get(b, b[:-1] + 'L' if b.endswith('R') and not b.startswith(('Float', 'Arch')) else b)
m.mirror(n0, swap)
# ---- crown
PT.tag = 'crown'; B = 'Crown'
P = [q(s * x, sy * dep(R), z) for s in (-1, 1) for R in (RI, RO) for f in (7 / 8 - .008, 1.) for sy in (-1, 1) for x, z in (arc(R, f),)]; m.gem(hull(P + [q(0, sy * .84, ZS + 2.35) for sy in (-1, 1)], 5001, axis=Z), 'frost', B, bev=.012, lod=3, glow=1.6, crack=6)
for s in (1, -1): c = q(0, -s * .84, ZS + 2.33); n = V(0, 0, s); m.gem(crystal(c - n * .06, n, .14, .15, sides=8, tip=.3, base_tip=0, seed=5003 + (s > 0)), 'glowviolet', B, bev=.004, lod=2); rose(m, B, c + n * .05, n, .19, seed=5006 + 30 * (s > 0), petals=8, t=.018, lod=1)
m.gem(crystal(q(0, 0, ZS + 2.70), Y, .66, .20, sides=6, tip=.60, base_tip=.05, seed=5070), 'frost', B, bev=.007, lod=3, glow=1.6, crack=4); m.ring(q(0, 0, ZS + 2.90), Y, .215, B, w=.07, t=.03, sides=6, lod=2, n=24, seed=5071)
for i in range(8): a = 2 * math.pi * i / 8; m.gem(crystal(q(.12 * math.cos(a), .30 * math.sin(a), ZS + 2.72), V(math.cos(a) * .5, 1, -math.sin(a) * .7), rng.uniform(.26, .42), .062, sides=5, tip=.5, base_tip=0, seed=5073 + i), ('violet', 'frost', 'deep', 'shadow')[i % 4], B, bev=.004, lod=2 if i % 2 else 1, glow=1., crack=2)
for s in (-1, 1): m.bar([q(0, .28 * s, ZS + 2.76), q(0, .42 * s, ZS + 2.98), q(0, .46 * s, ZS + 3.32)], .036, B, segs=((10, 8), (4, 6), (2, 4)), seed=5085 + s); m.gem(crystal(q(0, .46 * s, ZS + 3.30), Y, .14, .040, sides=5, tip=.6, base_tip=.1, seed=5088 + s), 'cyan', B, bev=.002, lod=1)
PT.tag = 'crownfloat'; c = m.at('Float.Crown')
for i in range(6): a = 2 * math.pi * i / 6; p = c + V(math.sin(a), 0, math.cos(a)) * .46; m.gem(crystal(p - Y * .135, Y, .27, .045, sides=6, tip=.42, base_tip=.4, seed=5095 + i), 'violet' if i % 2 else 'frost', 'Float.Crown', bev=.003, lod=3 if i % 2 else 2, glow=1.4, crack=2); m.ring(p, Y, .049, 'Float.Crown', w=.018, t=.010, sides=6, lod=1, n=12, seed=5102 + i)
# ---- membranes
def memb(y, z1=None): o = [(s * (CX - .06), 1.0) for s in (-1, 1)] + ([(s * x, z) for s in (-1, 1) for f in np.linspace(0, 1, 8) for x, z in (arc(RI - .06, f),)] if z1 is None else [(s * (CX - .06), z1) for s in (-1, 1)]); return hull([q(x, y + d, z) for x, z in o for d in (-.022, .022)], 5110, axis=Y)
PT.tag = 'membrane'; m.gem(memb(-.3), 'clear', 'Membrane.F', bev=.004, lod=3, glow=2., crack=9, nick=0); m.gem(memb(.3), 'violet', 'Membrane.B', bev=.004, lod=3, glow=2., crack=9, nick=0, seed=5111)
PT.tag = 'x3'; m.gem(memb(-.3, 2.9), 'clear', 'Membrane.F', bev=.004, lod=3, glow=2., crack=6, nick=0, seed=5112); m.bar([q(-1.03, -.3, 2.91), q(1.03, -.3, 2.91)], .035, 'Membrane.F', segs=((8, 6), (2, 4), (1, 3)), mat='cyan', seed=5113)
m.gem(hull([q(x, y, z) for x, y in ((-.98, .45), (.98, .45), (1.6, -.95), (-1.6, -.95), (1.5, -1.2), (-1.5, -1.2), (0, -1.45)) for z in (DZ - .22, DZ)], 5114, axis=X), 'shadow', 'Deck', bev=.01, lod=3, glow=1.4, crack=6)
for s in (-1, 1): m.gem(hull([q(s * x, sy * dep(R), z + 1.0) for R in (RI, RO) for f in (7 / 8, 1.) for sy in (-1, 1) for x, z in (arc(R, f),)], 5116 + s, axis=Z), 'frost', 'Crown', bev=.012, lod=3, glow=1., crack=4); m.bar([q(s * .5, 0, ZS + 2.6), q(s * .5, 0, ZS + 3.62)], .035, 'Crown', segs=((4, 6), (1, 4), (1, 3)), seed=5119 + s)
# ---- landing deck
PT.tag = 'deck'; B = 'Deck'; inner = [(-.98, .45), (.98, .45), (.98, -.75), (-.98, -.75)]; outer = [(-1.08, -.8), (1.08, -.8), (1.92, -1.0), (1.92, -1.72), (.9, -1.99), (0, -2.19), (-.9, -1.99), (-1.92, -1.72), (-1.92, -1.0)]
for i, (pl, sh) in enumerate(((inner, .9), (outer, .8))): m.gem(hull([q(x, y, DZ) for x, y in pl] + [q(x * sh, y * .97, DZ - .24) for x, y in pl] + ([q(0, -1.2, DZ - .60)] if i else []), 5130 + i, axis=X), 'shadow', B, bev=.008, lod=3, glow=1.8, crack=10)
gl = [(-.9, -1.12), (.9, -1.12), (.9, -1.76), (0, -1.98), (-.9, -1.76), (-.9, -1.12)]
for i, (a, b) in enumerate(zip(gl, gl[1:])): m.bar([q(*a, DZ + .006), q(*b, DZ + .006)], .028, B, ry=.012, segs=((6, 6), (2, 4), (1, 3)), mat='cyan', seed=5133 + i)
m.bar([q(0, -1.12, DZ + .006), q(0, -1.95, DZ + .006)], .028, B, ry=.012, segs=((6, 6), (2, 4)), mat='cyan', seed=5139)
rim = [(-1.93, -1.0), (-1.93, -1.73), (-.9, -2.01), (0, -2.21), (.9, -2.01), (1.93, -1.73), (1.93, -1.0)]
for i, (a, b) in enumerate(zip(rim, rim[1:])):
    a, b = q(*a, DZ), q(*b, DZ); d = b - a; m.bar([a, b], .050, B, ry=.095, segs=((6, 8), (2, 6), (1, 4), (1, 3)), mat='iron', seed=5140 + i); m.bar([a + d * .16 + Y * .085, b - d * .16 + Y * .085], .038, B, ry=.030, segs=((6, 8), (2, 6), (1, 4), (1, 3)), mat='team', seed=5147 + i); m.gem(crystal(a - Y * .16, Y, .32, .062, sides=6, tip=.4, base_tip=.45, seed=5154 + i), 'violet' if i % 2 else 'frost', B, bev=.003, lod=2, glow=1.2, crack=1)
for s in (-1, 1):
    m.gem(crystal(q(s * 1.85, -1.55, DZ + .05), V(s * .15, 1, .1), .74, .078, sides=6, tip=.5, base_tip=.05, seed=5162 + s), 'frost', B, bev=.004, lod=3, glow=1.4, crack=3)
    for i in range(3): m.gem(crystal(q(s * (.35 + .35 * i), -1.25 - .1 * i, DZ - .28), V(s * .2, -1, .1), (.62, .5, .36)[i], .11 - .015 * i, sides=6, tip=.5, base_tip=0, seed=5165 + 3 * i + s), ('deep', 'frost', 'violet')[i], B, bev=.005, lod=3 if i == 0 else 2 if i == 1 else 1, glow=1.1, crack=2)
def looks(out):
    t = lambda *a: (lambda p: any(p.tag == x or p.tag.startswith(x + '|') for x in a)); lr = lambda *a: [x + s for x in a for s in 'LR']
    bg = (20000, 6000, 1500, 400); m.look(out, 'stage1', t('base', 'fork', *lr('x1pier')), bg); m.look(out, 'stage2', t('base', 'fork', 'enamel', *lr('x2pier', 'stone0', 'x2stone', 'druse')), bg)
    m.look(out, 'stage3', t('base', 'fork', 'enamel', 'light', 'x3', *lr('pier', 'druse', 'brace', 'stone0', 'stone1', 'stone2', 'stone3', 'x3stone')), bg)
    pc = (12000, 4000, 1000, 250); m.look(out, 'piece1', t('crown', *lr('stone4', 'stone5', 'stone6', 'xsplit')), pc, True)
    for i, s in ((2, 'L'), (3, 'R')): m.look(out, f'piece{i}', t(*[x + s for x in ('pier', 'druse', 'brace', 'stone0', 'stone1', 'stone2', 'stone3', 'xsplit')]), pc, True)
    m.look(out, 'piece4', t('base', 'fork', 'enamel', 'light'), pc, True)
if __name__ == '__main__': finish(m); looks(f'{OUT}/{m.name}')
