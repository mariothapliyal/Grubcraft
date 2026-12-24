"""The Choir's crystal body on the stock 28-bone men rig: cut-glass plates over a darker inner crystal,
held in pewter like a church window. Every piece is rigid on one bone."""
from kit import *
import sys
OLD = '/mnt/project-files/assets-src/grubcraft/choir/'
OUT = os.environ.get('CHOIR_OUT', '/tmp/w/out')

def fist(m, bone, G, d, r, away, mat='shadow', seed=60, s=1., dens=1.1):
    """a closed crystal hand round a shaft: G grip centre, d shaft direction, away = from the wrist to the knuckles"""
    away = unit(away - d * (away @ d)); side = np.cross(d, away); q = r + .012 * s
    m.gem(slab([(V(0, 0, 0), 1, 1, 6, 0)]) if 0 else hull([G - away * (q + .028 * s) + d * a * .044 * s + side * b * .024 * s + away * c * .012 * s for a in (-1, 1) for b in (-1, 1) for c in (-1, 1)] +
          [G - away * (q + .062 * s) + d * a * .026 * s + side * b * .018 * s for a in (-1, 1) for b in (-1, 1)] + [G - away * (q + .02 * s) + side * .034 * s + d * a * .03 * s for a in (-1, 1)], seed), mat, bone, bev=.003, lod=3, glow=.5, dens=dens)
    for i in range(4):
        o = G + d * (i - 1.5) * .0215 * s; L = (.034 - .003 * abs(i - 1.3)) * s
        for k, (a0, a1) in enumerate(((2.3, 1.1), (1.0, -.25), (-.35, -1.5))):
            p0 = o + (away * -math.cos(a0) * -1 * 0 + side * math.sin(a0) - away * math.cos(math.pi - a0) * -1 * 0) * 0 + (away * math.cos(a0) + side * math.sin(a0)) * q * 1.12
            p1 = o + (away * math.cos(a1) + side * math.sin(a1)) * q * 1.12
            ax = p1 - p0; m.gem(crystal(p0 - ax * .12, ax, np.linalg.norm(ax) * 1.24, .0125 * s, sides=5, tip=.22, base_tip=.2, seed=seed + 5 * i + k, ref=d), mat if k else 'frost', bone, bev=.002, lod=1 if k else 2, crack=1, dens=.8 * dens)
    p0 = G - away * (q + .02 * s) + d * .040 * s + side * .01 * s; p1 = G - side * q * 1.0 + d * .052 * s + away * .006
    m.gem(crystal(p0, p1 - p0, np.linalg.norm(p1 - p0) * 1.25, .0145 * s, sides=5, seed=seed + 40), mat, bone, bev=.002, lod=1, crack=1, dens=.8 * dens)

def limb(m, bone, a, b, r0, r1, out, mats=('shadow', 'frost'), seed=0, cuffs=(1, 1), plates=2, s=1., lodp=2, glow=.8, band='pewter'):
    """core crystal from a to b, outer plates facing `out`, a pewter cuff near each end"""
    a, b = np.asarray(a), np.asarray(b); ax = unit(b - a); L = np.linalg.norm(b - a); out = unit(np.asarray(out) - ax * (np.asarray(out) @ ax))
    m.gem(crystal(a, ax, L, r0, sides=6, tip=.24, base_tip=.16, taper=(r0 - r1) * 1.25, seed=seed, ref=out), mats[0], bone, bev=.005, glow=glow)
    sd = np.cross(ax, out)
    for i in range(plates):
        t = .40 + .26 * i - (.08 if plates == 1 else 0); rr = r0 + (r1 - r0) * t
        m.gem(plate(a + ax * L * t + out * rr * .74, -ax, out + ax * .10, L * (.62 - .08 * i), rr * 1.75, rr * .62, seed=seed + 3 + i), mats[1], bone, bev=.004, lod=lodp if i else 3, glow=glow * .7)
    for k, (t, rr) in enumerate(((.16, r0), (.80, r1 * 1.05))):
        if cuffs[k]:
            m.ring(a + ax * L * t, ax, rr * 1.10, bone, w=.022 * s, t=.011, mat=band, sides=6, ref=out, lod=2 if k == 0 else 1, seed=seed + k, dens=.7)
            m.ring(a + ax * L * (t + .055), ax, rr * 1.09, bone, w=.006, t=.008, mat=band, sides=6, ref=out, lod=0, seed=seed + k + 9, dens=.5)

def joint(m, bone, c, r, seed=0, mat='cyan', ax=(0, 1, 0)):
    """the light that holds a joint together"""
    m.gem(crystal(np.asarray(c) - unit(ax) * r * 1.3, ax, r * 2.6, r, sides=6, tip=.45, base_tip=.45, seed=seed), mat, bone, bev=.002, lod=2, dens=.7)

def rose(m, bone, c, n, r, seed=0, petals=6, t=.007, lod=1):
    """a pewter rose window: ring, spokes and an inner ring"""
    x, y, z = frame(n, (0, 1, 0)); c = np.asarray(c, float)
    m.ring(c, n, r, bone, w=.012, t=.012, lod=2, seed=seed, dens=.9)
    m.ring(c, n, r * .52, bone, w=.009, t=.007, lod=0, seed=seed + 1, n=16, dens=.7)
    for i in range(petals):
        a = 2 * math.pi * (i + .5) / petals; d = x * math.cos(a) + y * math.sin(a)
        m.bar([c + d * r * .5, c + d * r * 1.02], t * .55, bone, segs=((2, 6), (1, 4)), seed=seed + 2 + i, dens=.6)

def came(m, bone, pts, r=.0045, seed=0, lod=1, **k):
    m.bar(pts, r, bone, segs=((max(3, 3 * len(pts)), 6), (len(pts), 4))[:lod + 1], seed=seed, dens=.6, **k)

def torso(m, w=.2, d=.13, seed=1, mats=('shadow', 'frost'), heart='cyan', druse=True, tassets=6, tl=.17, spine=True, enamel=True, s=1., hl=1.):
    z0 = .045; C = 'Chest'; far = lambda z: z0 + z
    # inner crystal, dark, wasp-waisted
    m.gem(slab([((0, 1.075, z0), w * .40, d * .60, 7, 0), ((0, 1.19, z0), w * .62, d * .80, 8, .3), ((0, 1.40, z0), w * .86, d * .88, 9, .1), ((0, 1.485, z0), w * .52, d * .62, 7, .4)], seed), mats[0], C, bev=.006, glow=1., crack=7)
    since = len(m.parts)                                    # left half, mirrored
    m.gem(hull([V(.012, 1.445, z0 + d * .97), V(.010, 1.215, z0 + d * 1.16), V(w * .56, 1.50, z0 + d * .55), V(w * 1.03, 1.44, z0 + d * .42), V(w * .98, 1.33, z0 + d * .55), V(w * .55, 1.20, z0 + d * .98), V(.012, 1.33, z0 + d * 1.34), V(w * .5, 1.35, z0 + d * 1.17),
                V(.02, 1.43, z0 + d * .6), V(.02, 1.23, z0 + d * .7), V(w * .9, 1.42, z0 + d * .2), V(w * .85, 1.34, z0 + d * .25)], seed + 1), mats[1], C, bev=.005, glow=.9, crack=5, dens=1.25)
    for i in range(3):                                      # ribs
        y = 1.205 - .052 * i; k = 1 - .15 * i
        m.gem(plate((w * .40 * k, y - .012, z0 + d * (.84 - .10 * i)), V(.95, .42, -.62), V(.45, .05, 1), .19 * k * s, .062, .026, seed=seed + 10 + i, top=.6, bot=.5), mats[1] if i % 2 == 0 else mats[0], C, bev=.003, lod=2 if i == 0 else 1, glow=.7)
    m.gem(plate((w * .80, 1.28, z0 - .005), V(-.42, 1, 0), V(1, .3, .05), .24, .13, .035, seed=seed + 15), mats[0], C, bev=.004, lod=2, glow=.6)   # flank
    m.gem(plate((w * .46, 1.375, z0 - d * .80), V(.35, 1, .15), V(.35, .1, -1), .23, .17, .045, seed=seed + 16), mats[1], C, bev=.004, lod=2, glow=.6)     # shoulder blade
    came(m, C, [(.0135, 1.445, z0 + d * 1.0), (w * .55, 1.505, z0 + d * .58), (w * 1.04, 1.446, z0 + d * .42)], seed=seed + 17)
    came(m, C, [(.0135, 1.212, z0 + d * 1.18), (w * .56, 1.196, z0 + d * .99), (w * 1.0, 1.326, z0 + d * .55)], seed=seed + 18)
    m.gem(plate((w * .62, 1.505, z0 + .005), V(1, -.18, 0), V(.1, 1, 0), .19, .13, .03, seed=seed + 19), mats[1], C, bev=.004, lod=1, glow=.5)            # trapezius
    if druse:
        rng = np.random.default_rng(seed + 40)
        for i in range(6):
            L = rng.uniform(.11, .27) * (1.15 if i < 2 else 1); b = V(w * rng.uniform(.18, .62), rng.uniform(1.34, 1.47), z0 - d * rng.uniform(.62, .8))
            m.gem(crystal(b, V(rng.uniform(.15, .75), rng.uniform(.55, 1.1), -rng.uniform(.5, .95)), L, rng.uniform(.017, .031), sides=6, tip=.3, base_tip=0, seed=seed + 41 + i), ('deep', mats[1], mats[0])[i % 3], C, bev=.003, lod=2 if i < 2 else 1 if i < 4 else 0, glow=.9, crack=2)
    if tassets:
        for i in range(tassets // 2):
            a = (.42, 1.25, 2.25)[i] if tassets == 6 else (.38, .95, 1.6, 2.35)[i]; n = V(math.sin(a), .10, math.cos(a)); q = V(math.sin(a) * w * .74, .885 - (tl - .17) * .42, z0 + math.cos(a) * d * 1.02)
            m.gem(plate(q, V(-n[0] * .25, 1, -n[2] * .25), n, tl * (1.05 - .1 * i), .115 * w / .2, .028, seed=seed + 24 + i, top=.75, bot=.25), mats[1], 'Hips', bev=.004, lod=2, glow=.6)
            m.ring(q + V(0, tl * .47, 0) - n * .01 + V(-n[0], 0, -n[2]) * .02, V(n[2], 0, -n[0]), .013, 'Hips', w=.006, t=.006, lod=0, n=10, seed=seed + 27 + i, dens=.5)
    m.mirror(since)
    if spine:
        for i in range(5):
            m.gem(plate((0, 1.12 + .075 * i, z0 - d * (.62 + .10 * i)), V(0, 1, -.25), V(0, .35, -1), .10, .055 + .006 * i, .032, seed=seed + 30 + i), mats[1], C, bev=.003, lod=1, glow=.6)
    # sternum heart
    hz = z0 + d * 1.33; hc = V(0, 1.305, hz)
    m.gem(crystal(hc - V(0, 0, .035), (0, .08, 1), .075 * s, .030 * s * hl, sides=6, tip=.42, base_tip=.1, seed=seed + 5), heart, C, bev=.003, dens=1.3)
    rose(m, C, hc + V(0, 0, .004), V(0, .08, 1), .050 * s * hl, seed=seed + 50)
    came(m, C, [(0, 1.45, z0 + d * 1.02), (0, 1.35, hz - .004)], r=.006, seed=seed + 60); came(m, C, [(0, 1.255, hz - .006), (0, 1.12, z0 + d * .86)], r=.006, seed=seed + 61)
    # gorget
    m.ring((0, 1.497, z0), (0, 1, .10), .074 * s, C, w=.022, t=.012, ry=.066 * s, sides=8, seed=seed + 62)
    m.ring((0, 1.512, z0), (0, 1, .10), .067 * s, C, w=.007, t=.010, ry=.060 * s, sides=8, lod=0, seed=seed + 63)
    # waist: stacked glass discs with pewter between
    for i, (y, k) in enumerate(((1.145, .80), (1.095, .74), (1.045, .78))):
        m.gem(slab([((0, y - .021, z0 - .004), w * .54 * k, d * .80 * k, 8, .5 * i), ((0, y, z0 - .004), w * .62 * k, d * .92 * k, 8, .5 * i), ((0, y + .021, z0 - .004), w * .54 * k, d * .80 * k, 8, .5 * i)], seed + 20 + i), mats[i % 2], 'Abdomen', bev=.003, lod=3 if i == 1 else 2, glow=.9)
        if i < 2: m.ring((0, y - .025, z0 - .004), (0, 1, 0), w * .47 * k, 'Abdomen', w=.008, t=.012, ry=d * .72 * k, sides=8, lod=1, seed=seed + 23 + i, dens=.6)
    # belt and pelvis
    m.ring((0, .985, z0), (0, 1, 0), w * .62, 'Hips', w=.044, t=.014, ry=d * .90, sides=8, lod=3, seed=seed + 64, n=40, opt=dict(engrave=.05))
    if enamel: m.ring((0, .985, z0), (0, 1, 0), w * .635, 'Hips', w=.021, t=.016, ry=d * .93, sides=8, lod=3, mat='team', seed=seed + 65, n=40)
    m.gem(hull([V(0, .93, z0 + d * 1.02), V(-.036, 1.012, z0 + d * .97), V(.036, 1.012, z0 + d * .97), V(0, .985, z0 + d * 1.13), V(0, .95, z0 + d * .85), V(-.03, 1.0, z0 + d * .85), V(.03, 1.0, z0 + d * .85)], seed + 66), heart, 'Hips', bev=.002, lod=2)
    m.gem(slab([((0, 1.022, z0), w * .40, d * .62, 7, .2), ((0, .97, z0), w * .54, d * .80, 7, 0), ((0, .89, z0), w * .62, d * .84, 7, .5), ((0, .80, z0 + .005), w * .26, d * .42, 5, 0)], seed + 67), mats[0], 'Hips', bev=.005, glow=.8)

def arms(m, r=(.052, .046), mats=('shadow', 'frost'), seed=10, pauldron=1., shards=True, right=True, left_hand=True, shard=.17):
    z = .06; n0 = len(m.parts); W = m.at('Wrist.L')
    U, E = m.at('UpperArm.L'), m.at('LowerArm.L')
    limb(m, 'UpperArm.L', U + V(.022, 0, 0), E - V(.012, 0, 0), r[0], r[0] * .84, V(0, 1, .15), mats, seed, (1, 1), 1)
    ax = unit(W - E); limb(m, 'LowerArm.L', E + ax * .026, W - ax * .022, r[1] * 1.06, r[1] * .74, V(0, .8, -.6), mats, seed + 20, (1, 1), 2)
    m.gem(crystal(E + ax * .035 + V(0, .012, -.03), V(-.75, .25, -.75), .10, .021, sides=5, base_tip=0, seed=seed + 27), mats[1], 'LowerArm.L', bev=.003, lod=1, glow=.8)   # elbow spur
    joint(m, 'LowerArm.L', E + V(.004, 0, 0), .017, seed + 28, ax=(1, 0, 0)); joint(m, 'Wrist.L', W + V(-.004, 0, 0), .013, seed + 29, ax=(1, 0, 0))
    S = m.at('Shoulder.L'); T = V(.185, 1.445, .06); q = pauldron
    for i in range(3):                                      # layered pauldron
        m.gem(plate(T + V(.012 + .036 * i, .046 - .030 * i, 0) * q, V(-1, .28 + .3 * i, 0), V(.25 + .42 * i, 1, 0), .15 * q, (.185 - .018 * i) * q, .034 * q, seed=seed + 40 + i, top=.65, bot=.45), mats[1] if i != 1 else mats[0], 'Shoulder.L', bev=.004, lod=3 if i == 0 else 2 if i == 1 else 1, glow=.8)
    came(m, 'Shoulder.L', [T + V(.05 * a, .070 - .018 * a, z_) * q for a, z_ in ((.9, -.085), (1.35, -.04), (1.5, 0), (1.35, .04), (.9, .085))], r=.005, seed=seed + 44)
    if shards:
        F = m.at('Float.Shard.L')
        m.gem(crystal(F - V(.012, .055, 0) * shard / .17, (.35, 1, 0), shard * 1.05, .031 * shard / .17, sides=6, tip=.36, base_tip=.28, seed=seed + 45), mats[1], 'Float.Shard.L', bev=.003, glow=1.1, crack=3)
        m.gem(crystal(F + V(.018, -.028, .022), (.3, 1, .25), shard * .5, .014, sides=5, tip=.4, base_tip=.3, seed=seed + 46), mats[0], 'Float.Shard.L', bev=.002, lod=1, glow=1.)
        m.ring(F + V(.004, .0, 0), (.35, 1, 0), .0385 * shard / .17, 'Float.Shard.L', w=.010, t=.006, sides=6, lod=1, seed=seed + 47, dens=.6)
    m.mirror(n0)
    if left_hand: fist(m, 'Wrist.L', W + V(.062, -.004, .004), V(0, .1, 1), .011, V(1, 0, 0), mats[0], seed + 60)

def legs(m, r=(.074, .058), mats=('shadow', 'frost'), seed=20, knee=1., foot=1.):
    n0 = len(m.parts); H, K, F = m.at('UpperLeg.L'), m.at('LowerLeg.L'), V(.121, .075, .055)
    limb(m, 'UpperLeg.L', H + V(0, -.065, .004), K + V(0, .036, -.004), r[0], r[0] * .74, V(.35, 0, 1), mats, seed, (1, 1), 2, s=1.15)
    limb(m, 'LowerLeg.L', K + V(0, -.030, -.004), F + V(0, .01, 0), r[1] * 1.08, r[1] * .62, V(.12, 0, 1), mats, seed + 20, (1, 1), 2, s=1.1)
    m.gem(plate(K + V(0, -.15, -.055), V(0, 1, .12), V(0, 0, -1), .20, .085, .035, seed=seed + 35), mats[1], 'LowerLeg.L', bev=.004, lod=1, glow=.7)    # calf
    m.gem(plate(K + V(0, .012, .052 * knee), V(0, 1, -.1), V(0, .15, 1), .155 * knee, .100 * knee, .044 * knee, seed=seed + 36, top=.35, bot=.4), mats[1], 'LowerLeg.L', bev=.004, lod=3, glow=.9)
    m.ring(K + V(0, .004, .070 * knee), V(0, .15, 1), .030 * knee, 'LowerLeg.L', w=.008, t=.007, sides=6, lod=1, seed=seed + 38, dens=.6)
    joint(m, 'LowerLeg.L', K + V(0, .002, -.004), .024, seed + 37); joint(m, 'Foot.L', F + V(0, .008, .004), .017, seed + 39)
    x = .121; f = foot; B = 'Foot.L'; z = .045                 # sabaton: heel, instep and overlapping toe plates
    m.gem(hull([V(x + a * .036 * f, 0, z - .058) for a in (-1, 1)] + [V(x + a * .046 * f, 0, z + .05) for a in (-1, 1)] + [V(x + a * .026 * f, .072, z - .04) for a in (-1, 1)] + [V(x + a * .030 * f, .078, z + .02) for a in (-1, 1)], seed + 50), mats[0], B, bev=.004, glow=.6)
    for i in range(3):
        zz = z + .025 + .046 * i; h = .066 - .017 * i; wd = (.050 - .007 * i) * f
        m.gem(hull([V(x - wd, .0, zz - .02), V(x + wd, 0, zz - .02), V(x - wd * .8, 0, zz + .05), V(x + wd * .8, 0, zz + .05), V(x, h, zz - .022), V(x - wd * .55, h * .82, zz - .02), V(x + wd * .55, h * .82, zz - .02), V(x, .004, zz + .082 + .012 * i), V(x, h * .62, zz + .045)], seed + 51 + i), mats[1] if i % 2 == 0 else mats[0], B, bev=.003, lod=(2, 1, 3)[i], glow=.6)
    m.ring((x, .062, z - .008), (0, 1, .1), .038 * f, B, w=.012, t=.009, ry=.044, sides=6, lod=1, seed=seed + 55, dens=.6)
    m.mirror(n0)

def yoke(m, seed=30, h=.10, gap=.05, bone='Neck'):
    """a tuning fork whose prongs cup the floating head"""
    y0 = 1.485; a = np.linspace(math.pi, 2 * math.pi, 9); c = V(0, y0 + .058, .043)
    m.bar([V(0, y0, .043), V(0, y0 + .03, .043)], .011, bone, segs=((3, 8), (1, 6), (1, 4)), seed=seed)
    m.bar([V(-gap, c[1] + h * .75, .043)] + [c + V(math.cos(t) * gap, math.sin(t) * .034, 0) for t in a] + [V(gap, c[1] + h * .75, .043)], .0085, bone, ry=.0095, segs=((22, 8), (10, 6), (5, 3)), seed=seed + 1)
    joint(m, bone, c + V(0, .0, 0), .016, seed + 2)

def head(m, kind='kite', s=1.5, mat='frost', seed=300, light='cyan', bone='Float.Head', wings=True):
    h, z = 1.66, .045; c = V(0, h, z)
    if kind == 'kite':                                      # a tall diamond: the Choir's face is a facet, not a face
        q = lambda *a: c + V(*a) * s; P = [q(0, -.06, .005), q(0, .22, 0), q(.075, .08, .015), q(-.075, .08, .015), q(0, .09, .095), q(0, .08, -.085), q(.045, .13, .065), q(-.045, .13, .065), q(.04, .15, -.045), q(-.04, .15, -.045)]
        m.gem(hull(P, seed, axis=V(0, 1, 0)), mat, bone, bev=.004, glow=1.15, crack=5, dens=1.5)
        for a, b in ((0, 4), (4, 6), (4, 7), (6, 1), (7, 1), (0, 2), (0, 3), (2, 6), (3, 7), (2, 8), (3, 9), (8, 1), (9, 1), (0, 5), (5, 8), (5, 9)): came(m, bone, [P[a], P[b]], r=.0042, seed=seed + 5 + a * 11 + b, lod=1 if a != 5 and b != 5 else 0)
        f = q(0, .085, .098); w = .125 * s
    else:                                                   # a quartz point, banded
        r = .07 * s; m.gem(crystal(c - V(0, .04, 0), (0, 1, 0), .3 * s, r, sides=6, tip=.34, base_tip=.2, seed=seed), mat, bone, bev=.004, glow=1.15, crack=5, dens=1.5)
        for y in (.045, .165): m.ring(c + V(0, y * s, 0), (0, 1, 0), r * 1.09, bone, w=.014, t=.009, sides=6, lod=2, seed=seed + int(y * 1000))
        for i in range(6):
            a = math.pi / 6 * (seed % 2) + i * math.pi / 3 + math.pi / 6; d = V(math.sin(a), 0, math.cos(a)) * r * 1.09; came(m, bone, [c + d + V(0, .045 * s, 0), c + d + V(0, .165 * s, 0)], r=.0038, seed=seed + 20 + i)
        f = c + V(0, .10 * s, r * .98); w = r * 1.5
    m.gem(crystal(f - V(0, 0, .010), (0, .12, 1), .030, .017, sides=6, tip=.6, base_tip=0, seed=seed + 60), light, bone, bev=.002, lod=2); rose(m, bone, f, V(0, .12, 1), .026, seed=seed + 61, petals=3)
    if wings:
        for a in (-1, 1): m.gem(crystal(c + V(a * w, .02 * s, -.02), (a * .2, 1, -.12), .17, .015, sides=5, tip=.4, base_tip=.3, seed=seed + 70 + a), 'frost' if mat != 'frost' else 'shadow', bone, bev=.002, lod=2, glow=1., crack=2)

def shaft(m, W, f, d, y0, y1, r, grips, mat='iron', seed=400, collars=()):
    pr = [(0, y0), (r * .8, y0), (r, y0 + .04)]
    for c in sorted(collars): pr += [(r, c - .018), (r * 1.35, c - .012), (r * 1.35, c + .012), (r, c + .018)]
    pr += [(r, y1 - .04), (r * .8, y1), (0, y1)]; m.patch(lathe(f(0, 0), d, pr), [(12, len(pr) + 4), (8, len(pr)), (4, 4), (3, 1)], mat, W, seed=seed, dens=.6)
    for i, (a, b) in enumerate(grips):
        m.patch(lathe(f(0, 0), d, [(r * .95, a), (r * 1.3, a + .004), (r * 1.3, b - .004), (r * .95, b)]), [(12, 3), (8, 3), (4, 1), (3, 1)], 'team', W, seed=seed + 10 + i, dens=.8)
        for y in (a, b): m.ring(f(0, y), d, r * 1.32, W, w=.008, t=.006, lod=1, n=14, seed=seed + 20 + i, dens=.5)

def team_shard(m, bone='Float.Team', s=1.):
    c = m.at(bone) + V(0, .03, 0); q = lambda x, y, z: c + V(x, y, z) * s
    m.gem(hull([q(0, -.085, 0), q(.070, .042, .040), q(-.070, .042, .040), q(0, .042, -.080), q(0, .066, 0)], 7, axis=V(0, 1, 0)), 'team', bone, bev=.004, dens=1.1)
    P = [q(.072, .043, .041), q(-.072, .043, .041), q(0, .043, -.083)]
    for i in range(3): m.bar([P[i], P[(i + 1) % 3]], .0045 * s, bone, segs=((4, 6), (1, 4)), seed=70 + i, dens=.6); m.bar([P[i], q(0, -.088, 0)], .0045 * s, bone, segs=((4, 6), (1, 4)), seed=74 + i, dens=.6)

def wframe(o, tip, side):
    """weapon frame: returns f(x, y, z) with y along the weapon from the grip, x towards side"""
    x, z, y = frame(unit(np.asarray(tip) - o), side); return lambda a, b, c=0.: np.asarray(o) + x * a + y * b + z * c
def fork_prongs(m, bone, f, y, L, gap, r=.009, base=.05, seed=80, mat='pewter', dens=.8, lod=2):
    a = np.linspace(math.pi, 2 * math.pi, 9)
    m.bar([f(-gap, y + L)] + [f(math.cos(t) * gap, y + base + math.sin(t) * base) for t in a] + [f(gap, y + L)], r, bone, ry=r * .8, segs=((24, 8), (10, 6), (5, 3), (3, 3))[:lod + 1], seed=seed, mat=mat, dens=dens)

def finish(m):
    m.pack(); m.paint(); m.bake_ao(); t = m.export(f'{OUT}/{m.name}')
    if m.name in WEAPON:                                    # weapons that today's clips push into the ground
        import subprocess; subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), 'fix_clips.py'), f'{OUT}/{m.name}/{m.name}_lod0.glb', *WEAPON[m.name]], check=True)
    return t
WEAPON = {**{n: ['Wrist.R'] for n in ('prism-lancers', 'the-refractor', 'shardlings', 'tuner', 'harmonic-walkers', 'the-hollow-bell', 'the-maestro')}, 'conductor': ['Wrist.L'], 'glass-striders': ['Wrist.R', '-.795']}
