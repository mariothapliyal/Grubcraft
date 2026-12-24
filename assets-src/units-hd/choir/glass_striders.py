"""Glass Striders: a rider on a horse of cut glass. A dark crystal inside, frosted barding plates outside, a violet mane."""
from body import *
m = Model('glass-striders', OLD + 'glass-striders/glass-striders.glb'); m.budget = (30000, 11000, 2800, 560)
def oval(z, y, rx, ry, n=8, ph=0., top=1.): a = [2 * math.pi * (i + ph) / n for i in range(n)]; return [V(math.sin(t) * rx, y + math.cos(t) * ry * (top if math.cos(t) > 0 else 1), z) for t in a]
def seg(b, *rings, mat='shadow', seed=0, lod=3, glow=.9, **k): m.gem(hull([p for r in rings for p in oval(*r)], seed, axis=V(0, 0, 1)), mat, b, bev=.006, lod=lod, glow=glow, crack=k.pop('crack', 4), **k)
# ---- barrel: one dark crystal for each bone, overlapping
seg('H_Back', (-.36, .60, .10, .12), (-.22, .585, .17, .175), (.03, .55, .19, .20), seed=1200)
seg('H_Torso', (.00, .54, .185, .20), (.20, .51, .205, .235), (.42, .50, .195, .225), seed=1201, glow=1.1)
seg('H_Torso2', (.40, .50, .19, .22), (.62, .49, .185, .235), (.80, .49, .16, .21), seed=1202)
seg('H_Torso3', (.76, .53, .165, .20), (.90, .55, .15, .18), (1.04, .56, .09, .12), seed=1203)
t0 = len(m.parts)
def bard(b, c, up, out, L, W, T, i, mat='frost', lod=2, **k): m.gem(plate(c, up, out, L, W, T, seed=1210 + i, **k), mat, b, bev=.005, lod=lod, glow=.8, crack=3)
# barding: ribs swept back along the flank, big plates over croup and shoulder
for i, (z, y, b) in enumerate(((.11, .44, 'H_Torso'), (.235, .43, 'H_Torso'), (.36, .425, 'H_Torso'), (.49, .43, 'H_Torso2'), (.61, .44, 'H_Torso2'))):
    bard(b, V(.188 - .006 * abs(i - 1), y, z), V(-.16, 1, .30), V(1, -.10, 0), .37, .125, .040, i, 'frost' if i % 2 == 0 else 'shadow', 2 if i % 2 == 0 else 1, top=.6, bot=.35)
bard('H_Back', V(.125, .675, -.17), V(-.55, .55, .62), V(.85, .72, -.25), .31, .25, .055, 6, lod=3); bard('H_Back', V(.155, .55, -.28), V(-.3, .75, .45), V(.9, .15, -.6), .27, .19, .045, 7, 'frost'); bard('H_Back', V(.165, .56, -.03), V(-.1, 1, .35), V(1, .25, 0), .30, .16, .04, 8, 'shadow', 1)
bard('H_Torso3', V(.140, .56, .84), V(-.25, .92, -.40), V(.95, .15, .25), .40, .24, .055, 9, lod=3); bard('H_Torso2', V(.150, .66, .70), V(-.5, .8, -.2), V(.85, .55, 0), .25, .22, .045, 10, 'frost'); bard('H_Torso3', V(.075, .50, 1.005), V(-.15, .95, .30), V(.45, -.15, .9), .31, .15, .045, 11, lod=3)
came(m, 'H_Back', [(.205, .52, .06), (.21, .60, -.06), (.17, .68, -.20), (.10, .70, -.34)], r=.006, seed=1230); came(m, 'H_Torso3', [(.015, .37, 1.02), (.09, .42, .98), (.17, .50, .90), (.19, .62, .80)], r=.006, seed=1231)
# ---- legs
def leg(p, front, i):
    n = [m.at(b) for b in p]
    if front:
        A, K, F, H = n[0], n[1], V(.185, -.60, .955), V(.185, -.70, .985)
        limb(m, p[0], A + V(0, .06, -.01), K + V(0, .03, 0), .092, .052, V(.55, 0, 1), seed=1240 + i, s=1.35, cuffs=(0, 1)); m.gem(plate(A + V(.035, .035, 0), V(-.1, 1, -.1), V(1, .1, .25), .34, .17, .045, seed=1246 + i), 'frost', p[0], bev=.005, lod=3, glow=.8)
        limb(m, p[1], K + V(0, -.02, 0), F + V(0, .02, .0), .042, .030, V(.2, 0, 1), seed=1260 + i, s=1.2, plates=1); kb = p[1]
        m.gem(plate(K + V(0, .0, .042), V(0, 1, 0), V(.1, .1, 1), .13, .075, .036, seed=1266 + i), 'frost', kb, bev=.004, lod=3, glow=.9); joint(m, kb, K, .024, 1267 + i)
    else:
        A, U, K, F, H = n[0], n[1], n[2], V(.184, -.60, -.42), V(.184, -.70, -.385)
        m.gem(crystal(A + V(-.01, .10, -.04), U - A + V(0, -.08, .02), .50, .115, sides=7, tip=.28, base_tip=.25, seed=1280, ref=V(1, 0, 0), flat=.8), 'shadow', p[0], bev=.005, glow=.9); m.gem(plate((A + U) / 2 + V(.075, .02, .02), V(0, 1, -.45), V(1, .1, .1), .42, .22, .05, seed=1281), 'frost', p[0], bev=.005, lod=3, glow=.8)
        limb(m, p[1], U + V(0, .05, .02), K + V(0, .03, .02), .078, .044, V(.5, .3, -.8), seed=1284, s=1.3, cuffs=(0, 1)); m.gem(plate((U + K) / 2 + V(.01, .03, .06), U - K, V(.45, -.4, .8), .30, .11, .035, seed=1289), 'frost', p[1], bev=.004, lod=1, glow=.7)
        limb(m, p[2], K + V(0, -.02, .0), F + V(0, .02, -.01), .045, .031, V(.2, 0, 1), seed=1300, s=1.2, plates=1); kb = p[2]
        m.gem(crystal(K + V(0, -.05, -.02), V(0, 1, -.45), .16, .030, sides=5, tip=.6, base_tip=.2, seed=1306), 'frost', kb, bev=.003, lod=2, glow=.9); joint(m, kb, K, .024, 1307)
    fb, hb = p[-2:]; m.gem(crystal(F + V(0, .03, -.005), H - F, .15, .034, sides=6, tip=.2, base_tip=.3, seed=1310 + i), 'frost', fb, bev=.003, lod=2, glow=.8); joint(m, fb, F + V(0, .02, 0), .018, 1311 + i)
    z = H[2]; m.gem(hull([V(.185 + math.sin(a) * .052, -.795, z + .018 + math.cos(a) * .072) for a in np.linspace(0, 2 * math.pi, 9)[:-1]] + [V(.185 + math.sin(a) * .036, -.705, z - .008 + math.cos(a) * .044) for a in np.linspace(0, 2 * math.pi, 9)[:-1]], 1320 + i, axis=V(0, 1, 0)), 'deep', hb, bev=.004, lod=3, glow=.7)
    m.ring((.185, -.712, z - .006), (0, 1, .2), .038, hb, w=.016, t=.010, ry=.046, lod=1, seed=1330 + i, dens=.7)
    for q in (-1, 1): m.gem(crystal(V(.185 + q * .022, -.70, z - .035), V(q * .3, -.35, -1), .085, .012, sides=5, tip=.6, base_tip=0, seed=1334 + i + q), 'frost', fb, bev=.002, lod=1, glow=.6, crack=1)   # feathering
leg(['H_FrontUpperLeg.L', 'H_FrontLowerLeg.L', 'H_IKFrontLeg.L', 'H_FF.L'], 1, 0); leg(['H_BackLeg.L', 'H_BackUpperLeg.L', 'H_BackLowerLeg.L', 'H_IKBackLeg.L', 'H_FFB.L'], 0, 40)
# ---- neck plates, cheek, ears
N = [m.at(f'H_Neck{i}') for i in (1, 2, 3)] + [m.at('H_Head')]; na = unit(V(0, .78, .62)); nf = unit(V(0, -.62, .78))
for i, (t, w, b) in enumerate(((.12, .23, 1), (.33, .20, 1), (.55, .175, 2), (.77, .15, 3))):
    c = N[0] + (N[3] - N[0]) * t; r = .125 - .055 * t; m.gem(plate(c + V(r * .92, 0, 0) + nf * .012, -na + nf * .35, V(1, .05, .1), w * 1.25, w, .04, seed=1340 + i, top=.6, bot=.4), 'frost' if i % 2 == 0 else 'shadow', f'H_Neck{b}', bev=.004, lod=3 if i in (0, 2) else 1, glow=.8)
E_ = m.at('H_Ear1.L'); m.gem(crystal(E_ + V(-.012, -.02, .01), V(.10, 1, .02), .165, .026, sides=5, tip=.62, base_tip=.1, flat=.6, seed=1350), 'frost', 'H_Ear1.L', bev=.003, lod=3, glow=1.)
hd = unit(V(0, -.59, .81)); hu = unit(V(0, .81, .59)); O = N[3]; h = lambda x, a, u: O + V(x, 0, 0) + hd * a + hu * u
m.gem(hull([h(.082, .06, -.02), h(.075, .10, .055), h(.088, .13, -.085), h(.070, .22, .03), h(.066, .25, -.085), h(.05, .02, .03), h(.03, .1, -.02), h(.03, .24, -.02), h(.05, .05, -.09)], 1352), 'frost', 'H_Head', bev=.004, lod=2, glow=.8)     # cheek plate
m.gem(crystal(h(.070, .135, .028), V(1, .1, .25), .026, .017, sides=6, tip=.6, base_tip=0, seed=1353), 'cyan', 'H_Head', bev=.002, lod=2); m.ring(h(.079, .135, .029), V(1, .1, .25), .022, 'H_Head', w=.008, t=.006, sides=6, n=12, lod=1, seed=1354, dens=.6)
came(m, 'H_Head', [h(.055, .03, .062), h(.078, .12, .05), h(.062, .26, .035), h(.045, .40, .015)], r=.0055, seed=1355); came(m, 'H_Head', [h(.066, .27, -.09), h(.066, .28, .03)], r=.007, seed=1356); m.ring(h(.068, .30, -.03), V(1, 0, 0), .020, 'H_Head', w=.007, t=.006, lod=0, n=12, seed=1357, dens=.6)
# ---- saddle cloth, stirrups
for i, (z, L) in enumerate(((-.17, .27), (-.03, .32), (.115, .32), (.25, .27))):
    b = 'H_Torso'; m.gem(plate(V(.212, .665 - L * .16, z), V(-.13, 1, 0), V(1, .16, 0), L, .145, .020, seed=1360 + i, top=.95, bot=.45), 'team', b, bev=.004, lod=3, dens=1.1); m.ring(V(.226, .665 - L * .50, z), V(1, .1, 0), .017, b, w=.007, t=.006, n=12, lod=0, seed=1366 + i, dens=.5)
m.bar([V(.222, .765, -.25), V(.236, .775, -.04), V(.236, .775, .16), V(.22, .765, .325)], .010, 'H_Torso', segs=((12, 8), (6, 5), (3, 3)), seed=1370)
came(m, 'H_Torso', [(.205, .76, .20), (.232, .58, .22), (.222, .36, .215), (.12, .28, .21), (.0, .262, .21)], r=.010, seed=1371, lod=1)     # girth
# rider's legs, bent round the barrel
H, K, F = m.at('UpperLeg.L'), m.at('LowerLeg.L'), m.at('Foot.L'); H = H + (K - H) * .06
limb(m, 'UpperLeg.L', H, K - (K - H) * .10, .076, .058, V(1, .55, .4), seed=1380, s=1.15); m.gem(plate((H + K) / 2 + V(.02, .075, .035), H - K, V(.25, 1, .55), .30, .13, .035, seed=1388), 'frost', 'UpperLeg.L', bev=.004, lod=2, glow=.7)
limb(m, 'LowerLeg.L', K + (F - K) * .10, F + V(0, .02, 0), .060, .038, V(.7, 0, 1), seed=1390, s=1.1); m.gem(plate(K + V(.012, .012, .045), V(0, 1, -.25), V(.25, .2, 1), .155, .10, .044, seed=1397, top=.35, bot=.4), 'frost', 'LowerLeg.L', bev=.004, lod=3, glow=.9); joint(m, 'LowerLeg.L', K, .024, 1398)
x, y, z = F; m.gem(hull([V(x + a * .036, y - .045, z - .05) for a in (-1, 1)] + [V(x + a * .042, y - .045, z + .08) for a in (-1, 1)] + [V(x, y - .035, z + .19), V(x, y - .02, z + .13)] + [V(x + a * .026, y + .035, z - .03) for a in (-1, 1)] + [V(x + a * .028, y + .035, z + .03) for a in (-1, 1)], 1400), 'frost', 'LowerLeg.L', bev=.004, lod=3, glow=.7)
m.bar([V(x - .05, y - .052, z + .05), V(x - .048, y + .03, z + .05), V(x - .012, y + .085, z + .05), V(x + .024, y + .085, z + .05), V(x + .05, y + .03, z + .05), V(x + .05, y - .052, z + .05), V(x, y - .058, z + .05), V(x - .05, y - .052, z + .05)], .007, 'LowerLeg.L', segs=((26, 6), (12, 4)), seed=1402, dens=.6)
m.mirror(t0)
# ---- middle pieces
for i, (z, y, b) in enumerate(((-.33, .705, 'H_Back'), (-.24, .745, 'H_Back'), (.43, .735, 'H_Torso2'), (.54, .735, 'H_Torso2'), (.65, .735, 'H_Torso2'), (.76, .735, 'H_Torso3'))): m.gem(plate(V(0, y, z), V(0, .30, -1), V(0, 1, .3), .15, .10, .035, seed=1410 + i), 'frost', b, bev=.004, lod=2 if i % 2 == 0 else 1, glow=.7)
for i in range(3):
    a, b = N[i], N[i + 1]; r = (.155, .125, .098, .085); d = unit(b - a); L = np.linalg.norm(b - a)
    def rg(c, r): return [c + V(math.sin(t) * r * .78, 0, 0) + nf * math.cos(t) * r for t in np.linspace(0, 2 * math.pi, 9)[:-1] + .4 * i]
    m.gem(hull(rg(a - d * .06, r[i]) + rg(b + d * .03, r[i + 1]), 1420 + i, axis=d), 'shadow', f'H_Neck{i + 1}', bev=.005, glow=1., crack=4)
m.gem(plate(N[0] + (N[3] - N[0]) * .25 + nf * .125, na, nf, .30, .13, .04, seed=1424), 'frost', 'H_Neck1', bev=.004, lod=2, glow=.8); m.gem(plate(N[0] + (N[3] - N[0]) * .62 + nf * .10, na, nf, .26, .10, .035, seed=1425), 'frost', 'H_Neck2', bev=.004, lod=1, glow=.8)
rng = np.random.default_rng(8)
for i in range(13):                                         # mane: a crest of violet points leaning back
    t = -.02 + i * .081; b = min(3, 1 + int(max(0, t) * 3)); c = N[0] + (N[3] - N[0]) * t - nf * (.118 - .04 * t); L = .25 - .010 * abs(i - 5) + rng.uniform(-.03, .03)
    m.gem(crystal(c + V(rng.uniform(-.012, .012), 0, 0), -nf * 1. + na * (.55 + rng.uniform(-.15, .15)) + V(rng.uniform(-.2, .2), 0, 0), L, .026, sides=5, tip=.5, base_tip=0, flat=.65, seed=1430 + i), 'violet' if i % 4 else 'frost', f'H_Neck{b}', bev=.003, lod=3 if i % 3 == 0 else 2 if i % 3 == 1 else 1, glow=1.1, crack=2)
m.gem(hull([h(a * .062, .0, .045) for a in (-1, 1)] + [h(a * .070, .12, .05) for a in (-1, 1)] + [h(a * .046, .30, .025) for a in (-1, 1)] + [h(a * .040, .43, -.005) for a in (-1, 1)] + [h(a * .036, .44, -.055) for a in (-1, 1)] + [h(a * .045, .30, -.075) for a in (-1, 1)] + [h(a * .058, .10, -.115) for a in (-1, 1)] + [h(a * .05, -.03, -.06) for a in (-1, 1)], 1450, axis=hd), 'shadow', 'H_Head', bev=.005, glow=1.2, crack=5, dens=1.3)
m.gem(hull([h(0, .01, .10), h(0, .20, .095), h(0, .42, .035)] + [h(a * .052, .05, .062) for a in (-1, 1)] + [h(a * .05, .18, .055) for a in (-1, 1)] + [h(a * .03, .38, .022) for a in (-1, 1)] + [h(0, .1, .02), h(0, .3, .01)], 1451, axis=hd), 'frost', 'H_Head', bev=.004, lod=2, glow=1., dens=1.3)      # chamfron
m.gem(crystal(h(0, .10, .08), hu + hd * .45, .20, .020, sides=6, tip=.75, base_tip=0, seed=1452), 'violet', 'H_Head', bev=.002, lod=2, glow=1.4, crack=1); m.ring(h(0, .108, .097), hu + hd * .45, .024, 'H_Head', w=.009, t=.007, sides=6, n=12, lod=1, seed=1453, dens=.6)
m.gem(hull([h(a * .026, .42, .0) for a in (-1, 1)] + [h(a * .028, .455, -.03) for a in (-1, 1)] + [h(a * .022, .43, -.065) for a in (-1, 1)] + [h(a * .03, .35, -.06) for a in (-1, 1)], 1454), 'frost', 'H_Head', bev=.003, lod=1, glow=.6)
T = [m.at(f'H_Tail{i}') for i in (1, 3, 5, 7)]; T.append(T[3] + V(0, -.20, -.13))
for k in range(4):                                          # tail: a sheaf of long shards on each bone
    a, b = T[k], T[k + 1]; d = b - a; L = np.linalg.norm(d) * 1.35 + .03
    for i in range(4 if k else 3): q = V(rng.uniform(-.24, .24), rng.uniform(-.1, .1), rng.uniform(-.28, .05)); m.gem(crystal(a - unit(d) * .02 + V(.022 * (i - 1.5), 0, 0), unit(d) + q, L * rng.uniform(.85, 1.1), .030 - .004 * k, sides=5, tip=.45, base_tip=.15, flat=.7, seed=1460 + 7 * k + i), ('violet', 'deep', 'violet', 'frost')[i], ('H_Tail1', 'H_Tail3', 'H_Tail5', 'H_Tail7')[k], bev=.003, lod=3 if i < 1 else 2 if i < 2 else 1, glow=1., crack=2)
m.ring(T[0] + V(0, .0, -.05), T[1] - T[0], .055, 'H_Tail1', w=.03, t=.012, lod=2, seed=1490)
# peytral: a pewter collar with team enamel and a rose on the breast
q = [V(-.215, .60, .74), V(-.17, .50, .93), V(-.085, .43, 1.035), V(0, .41, 1.065), V(.085, .43, 1.035), V(.17, .50, .93), V(.215, .60, .74)]
m.bar(q, .010, 'H_Torso3', ry=.026, segs=((26, 8), (12, 6), (6, 4)), seed=1491); m.bar([p + V(0, .0, .008) + V(p[0] * .03, 0, 0) for p in q], .007, 'H_Torso3', ry=.014, segs=((26, 6), (12, 4), (6, 3), (3, 3)), mat='team', seed=1492)
m.gem(crystal(V(0, .42, 1.055), V(0, .1, 1), .05, .032, sides=6, tip=.5, base_tip=0, seed=1493), 'cyan', 'H_Torso3', bev=.003, lod=2); rose(m, 'H_Torso3', V(0, .42, 1.08), V(0, .1, 1), .052, seed=1494)
# saddle: pewter tree with a high cantle and pommel
m.gem(hull([V(a * .16, .735, z_) for a in (-1, 1) for z_ in (-.20, .30)] + [V(a * .09, .835, z_) for a in (-1, 1) for z_ in (-.15, .24)] + [V(a * .2, .71, .05) for a in (-1, 1)], 1500), 'iron', 'H_Torso', bev=.008, lod=2)
for z_, y1, s_, i in ((-.205, .95, -.35, 0), (.275, .925, .35, 1)): m.gem(hull([V(a * w_, y_, z_ + dz + s_ * (y_ - .78)) for a in (-1, 1) for w_, y_ in ((.17, .77), (.14, .86), (.05, y1)) for dz in (-.014, .014)], 1502 + i), 'frost', 'H_Torso', bev=.004, lod=3, glow=.8); m.bar([V(a * w_, y_, z_ + s_ * (y_ - .78)) for a, w_, y_ in ((-1, .172, .77), (-1, .143, .862), (-1, .05, y1 + .005), (1, .05, y1 + .005), (1, .143, .862), (1, .172, .77))], .010, 'H_Torso', segs=((20, 6), (10, 4)), seed=1505 + i)
# ---- rider
torso(m, .19, .125, seed=41, tassets=0); arms(m, (.052, .046), seed=190, shards=False); yoke(m); head(m, 'kite', 1.5, 'frost', 311); team_shard(m)
W = 'Wrist.R'; G = V(-.632, 1.437, .092); d = unit(V(.262, -.004, .965)); f = wframe(G, G + d, V(0, 1, 0))
shaft(m, W, f, d, -.70, 1.28, .0195, ((-.13, -.05), (.05, .13), (.60, .72)), collars=(-.55, .35, 1.0, 1.24), mat='iron')
m.patch(lathe(f(0, 0), d, [(.018, .155), (.060, .165), (.066, .18), (.058, .20), (.030, .27), (.019, .33)]), [(18, 10), (12, 5), (6, 2), (4, 1)], 'pewter', W, seed=1510, opt=dict(engrave=.05))                       # vamplate
bl = lambda y, w, t: [f(w, y, 0), f(-w, y, 0), f(0, y, t), f(0, y, -t)]
m.gem(hull(bl(1.24, .022, .018) + bl(1.46, .078, .024) + bl(1.62, .062, .022) + [f(0, 2.02)], 1512, axis=d), 'frost', W, bev=.004, glow=1.6, crack=6, dens=1.4)
for a in (-1, 1): m.gem(hull([f(a * .02, 1.25, .012), f(a * .02, 1.25, -.012), f(a * .02, 1.34, 0), f(a * .11, 1.36, .008), f(a * .11, 1.36, -.008), f(a * .135, 1.58, 0), f(a * .088, 1.42, 0)], 1513 + a), 'violet', W, bev=.003, lod=2, glow=1.1, crack=2)
came(m, W, [f(0, 1.26, .022), f(0, 1.46, .028), f(0, 1.80, .013)], r=.004, seed=1516); came(m, W, [f(0, 1.26, -.022), f(0, 1.46, -.028), f(0, 1.80, -.013)], r=.004, seed=1517)
m.gem(crystal(f(0, -.69), -d, .12, .028, sides=6, tip=.55, base_tip=.2, seed=1518), 'shadow', W, bev=.003, lod=2, glow=.7); fist(m, W, G, d, .0205, V(-1, 0, 0), 'shadow', seed=1520)
if __name__ == '__main__': finish(m)
