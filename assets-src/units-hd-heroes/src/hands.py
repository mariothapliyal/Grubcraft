"""Hands: Ember Clans worker. Sedge hat, work kimono tucked up, gathered trousers, straw sandals, mallet, back basket heaped with glowing Grub."""
import sys, numpy as np
import rv, human
from rv import *
from garb import *
OUT = sys.argv[1]; rng = np.random.default_rng(5)
h = human.Human(age=.62, muscle=.62, weight=.36, asian=1., mods={'cheek/L-cheek-bones-incr': .7, 'cheek/L-cheek-volume-decr': .6, 'nose/nose-scale-horiz-incr': .4, 'expression/units/asian/eyebrows-LR-extern-up': .15})
h.sharpen(.5, 6)
rv.reset(); u = Unit('hands', '/mnt/project-files/assets-src/grubcraft/ember/hands/hands.glb'); d = Dress(u, h, 1); V0 = h.V; hw = d.hw
d.skin('middleage_asian_male/middleage_lightskinned_male_diffuse2.png', tan=(.74, .60, .50), grime=.55, stubble=.7, body=lambda C, N: (np.abs(C[:, 0]) > .33) | (C[:, 1] < .125) | ((C[:, 1] > 1.30) & (C[:, 2] > .02) & (np.abs(C[:, 0]) < .12)), head=lambda C, N: C[:, 1] < 1.76, low=(1700, 1500))
umber = Mat('umber', (.115, .058, .030), (.8, .95), scan='Fabric045', scale=7, amt=.8, bump=.7, bdist=.0018, var=.3, varf=5, wear=((.23, .14, .08), .35, .9, 0.), dirt=(.6, (.022, .013, .008)), mud=.15, mudh=.9)
indigo = Mat('indigo', (.026, .036, .072), (.8, .95), scan='Fabric062', scale=7, amt=.8, bump=.7, bdist=.0018, var=.35, varf=5, wear=((.08, .10, .15), .4, .9, 0.), dirt=(.6, (.01, .01, .012)), mud=.75, mudh=.62)
linen = Mat('linen', (.36, .30, .21), (.8, .95), scan='Fabric045', scale=7, amt=.8, bump=.7, bdist=.0018, dirt=(.7, (.08, .055, .035)), mud=.7, mudh=.36)
team = Mat('team', (.62, .62, .62), (.6, .8), scan='Fabric062', scale=7, amt=.7, bump=.6, bdist=.0015, var=.14, dirt=(.5, (.17, .16, .15)), team=True)
# ---- clothes
d.shirt('Coat', umber, off=lambda V: .014 + .006 * sm(-V[:, 1], -1.2, -1.0) - .009 * sm(np.abs(V[:, 0]), .19, .25), keep=lambda C, N: (C[:, 1] > .975) & (C[:, 1] < 1.52) & (np.abs(C[:, 0]) < .30) & ~((C[:, 2] > .02) & (np.abs(C[:, 0]) < .075 * sm(C[:, 1], 1.27, 1.44)) & (C[:, 1] > 1.27)) & ~((C[:, 1] > 1.488) & (np.abs(C[:, 0]) < .075)), low=1300, folds=.006)
for s in 'LR':
    d.sleeve(s, umber, x1=.372, x0=.165, r0=.094, r1=.082, drop=.045, grow=.10, endpin=False, low=560); d.trouser(s, indigo, y1=.40, r0=.110, rk=.098, r1=.062, low=640); d.shin(s, linen, y0=.415, y1=.09, low=280); d.forearm(s, indigo, x0=.455, x1=.552, turns=4, low=150)
G = d.drape(.985, .215, flare=.085, off=.034, m=22, n=100, gap=.16, grow=.06, seed=1); v, f = grid(G); u.add('CoatTail', v, f, umber, skirt(.98, .72, .10, .85), 620, .85, 'tail', sub=1, solid=.005, keep=True)
d.lapel('Collar', linen, w=.040, low=300, lift=.019)
v, f = d.band(.965, 1.045, off=.030, puff=.010, wob=.004); u.add('Obi', v, f, team, hw, 460, 1.1, 'obi', sub=2, disp=lambda P, N: .0025 * noise(P * [1, 4, 1], 13, 2))
fr = h.ring(1.0, a=[.32, 2.55], off=.050, dy=.03); kn = [lathe([(.0, -.035), (.026, -.028), (.034, 0), (.027, .028), (0, .035)], 14, fr[0], axis=(1, .3, 0))]
v, f = merge(*kn); u.add('Knot', v, f, team, 'Hips', 80, 1., 'knot', sub=2, disp=lambda P, N: .003 * np.sin(P[:, 0] * 170 + P[:, 1] * 80), keep=True)
def strip(p0, x, o, L, w, n=18, seed=0, k=.02):
    t = np.linspace(0, 1, n); G = [[np.array(p0) + np.array(x) * w * (.5 + .12 * q) * a + [0, -L * q, 0] + np.array(o) * (k * np.sin(q * 4.5 + seed) * q + .008 * np.sin(a * 4 + seed + q * 3) * (.3 + q) + .012 * q) for a in np.linspace(-1, 1, 7)] for q in t]; return grid(np.array(G))
sw = skirt(1.0, .66, .10, .75)
v, f = merge(strip(fr[0] + [0, -.01, .012], (.94, 0, -.34), (.34, 0, .94), .24, .055, seed=1), strip(fr[0] + [.022, -.012, .016], (.9, 0, -.42), (.42, 0, .9), .19, .05, seed=3)); u.add('Ends', v, f, team, sw, 200, 1., 'ends', sub=1, solid=.005, keep=True)
tw = h.ring(.985, a=[-1.25], off=.085, dy=.03)[0]; v, f = strip(tw, (.2, 0, .98), (-.98, 0, .2), .25, .13, seed=2, k=.012); u.add('Towel', v, f, linen, sw, 160, .9, 'towel', sub=2, solid=.007, keep=True)
straw = Mat('straw', (.36, .26, .12), (.8, .95), scan='Rope001', scale=5, amt=.4, bump=.8, bdist=.002, fine=(200, .9, 4), var=.25, dirt=(.9, (.05, .03, .012)), mud=.5, mudh=.22); d.sandals(straw)
# ---- hat, headband
hc = np.array([0, 1.735, .045]); hv, hf = strawhat(None, R=.315, H=.165); sedge = Mat('sedge', (0, 0, 0), (.7, .9), vcol=True, bump=.7, bdist=.002, fine=(240, .8, 4), var=.15, dirt=(.5, (.08, .05, .02)))
R0 = np.stack([[1, 0, 0], [0, np.cos(.07), -np.sin(.07)], [0, np.sin(.07), np.cos(.07)]]); hv = hv @ R0.T + hc; hx = R0 @ [0, 1, 0]
def hd(P, N): q = P - hc; x, _, z = basis(hx); a = np.arctan2(q @ x, q @ z); return .0010 * np.cos(a * 150) + .0016 * noise(P, 26, 3, 2)
u.add('Hat', hv, hf, sedge, 'Head', 620, 1.15, 'hat', sub=2, disp=hd, vcol=lambda P, N: sugecol(P, N, hc, .315, hx), keep=True)
rg = np.arange(60) * 2 * np.pi / 60; v, f = tube(hc + np.stack([np.sin(rg) * .315, 0 * rg, np.cos(rg) * .315], 1) @ R0.T, .0052, 6, closed=True); u.add('HatRim', v, f, straw, 'Head', 240, .6, 'rim', sub=0, keep=True); u.parts[-1]['drop'] = True
def hring(y, off, n=72):
    a = np.arange(n) * 2 * np.pi / n; q = V0[(np.abs(V0[:, 1] - y) < .012) & (np.abs(V0[:, 0]) < .105) & (V0[:, 1] > 1.5)][:, [0, 2]]; c = np.array([0, (q[:, 1].min() + q[:, 1].max()) / 2]); D = np.stack([np.sin(a), np.cos(a)], 1); r = ((q - c) @ D.T).max(0); r = ndi.gaussian_filter1d(r, 1.5, mode='wrap') + off; return np.stack([D[:, 0] * r, 0 * a + y, c[1] + D[:, 1] * r], 1)
ey = d.EC[0][0][1]; v, f = grid(np.array([hring(ey + .038 + .008 * k, .004 + .0045 * np.sin(np.pi * k / 4) + .001 * (k % 2)) for k in range(5)]), True); u.add('Hachimaki', v, f, team, 'Head', 240, 1.3, 'hachi', sub=2, disp=lambda P, N: .001 * noise(P * [1, 4, 1], 30, 2))
bk = hring(ey + .054, .008)[36]; v, f = merge(strip(bk + [.01, 0, 0], (.9, 0, -.3), (.3, 0, -.9), .13, .032, seed=0), strip(bk + [-.014, 0, 0], (.9, 0, .3), (-.3, 0, -.9), .10, .030, seed=2)); u.add('HachiEnds', v, f, team, 'Head', 120, 1., 'hends', sub=1, solid=.003, keep=True)
hair = Mat('hair', (.012, .010, .009), (.4, .65), scan='Wood026', scale=9, amt=.6, bump=.6, bdist=.0015, fine=(300, .8, 4), dirt=(.4, (.003, .002, .002)))
d.haircap(hair, cut=lambda C: C[:, 1] < 1.765); sp, sn = d.scalp(); k = (sp[:, 1] < ey + .05) & (sp[:, 2] < .07); idx = rng.choice(np.where(k)[0], 70); L_ = d.strands(sp[idx] + sn[idx] * .002, nz(sn[idx] * .35 + [0, -1, -.1]), .05, .006, n=6, droop=.1); v, f = merge(*L_); u.add('Hair', v, f, hair, 'Head', 620, .7, 'hair', sub=0)
jw = [hring(ey - .055, .003)[i] for i in (17, 55)]; cn = V0[(np.abs(V0[:, 0]) < .012) & (V0[:, 1] > 1.52) & (V0[:, 1] < 1.60) & (V0[:, 2] > .09)]; cn = cn[np.argmin(cn[:, 1])]
v, f = tube(spline([hc + [.105, .03, .0], hring(ey - .02, .006)[17], jw[0] + [0, -.01, .015], cn + [.012, -.006, -.004], cn + [-.012, -.006, -.004], jw[1] + [0, -.01, .015], hring(ey - .02, .006)[55], hc + [-.105, .03, .0]], 40), .0038, 6); u.add('ChinCord', v, f, team, 'Head', 200, .7, 'chin', sub=0, keep=True); u.parts[-1]['drop'] = True
# ---- basket with Grub
bc = np.array([0, 1.10, -.262]); sx, sz = 1., .74; wick = Mat('wicker', (0, 0, 0), (.65, .85), vcol=True, bump=.6, bdist=.002, fine=(220, .8, 4), var=.2, dirt=(1., (.035, .018, .008)))
t = np.linspace(0, 1, 73); r = np.interp(t, [0, .06, .5, 1], [.130, .150, .180, .205]); y = -.21 + .43 * t; n = 144; a = np.arange(n) * 2 * np.pi / n; sq = 1 + .05 * np.cos(4 * a) * (1 - .5 * t[:, None])
rowf = np.floor(t[:, None] * 24); wv = np.cos(a * 18 + np.pi * rowf) * np.sin(np.pi * ((t[:, None] * 24) % 1)) ** .6; rr = (r[:, None] * sq + .0062 * wv); G = np.stack([np.sin(a) * rr * sx, np.broadcast_to(y[:, None], rr.shape), np.cos(a) * rr * sz], 2) + bc
def wcol(P, N): q = P - bc; aa = np.arctan2(q[:, 0], q[:, 2] / sz); rw = np.floor((q[:, 1] + .21) / .43 * 24); g = np.random.default_rng(7).uniform(.65, 1.2, 40)[rw.astype(int) % 40]; return np.array([.27, .165, .070]) * (g * (1 + .25 * noise(np.stack([aa * 2, q[:, 1] * 30, 0 * aa], 1), 3, 3)))[:, None]
v, f = grid(G, True); f = Faces(list(f) + [tuple(range(n))[::-1]]); u.add('Basket', v, f, wick, 'Chest', 620, 1.05, 'basket', sub=0, vcol=wcol, keep=True, uv=None)
st = [tube(np.stack([np.sin(q + tw) * (.206 + .007 * np.cos(a * 14 + p)) * sx * 1.0, .222 + .007 * np.sin(a * 14 + p), np.cos(q) * (.206 + .007 * np.cos(a * 14 + p)) * sz], 1) * [1, 1, 1] + bc, .0075, 6, closed=True) for p in (0, np.pi) for q, tw in [(a, 0)]]
v, f = merge(*st); u.add('BasketRim', v, f, wick, 'Chest', 420, .7, 'brim', sub=0, vcol=lambda P, N: np.array([.24, .145, .06]) * np.ones((len(P), 1)), keep=True)
in_ = grid(np.stack([np.sin(a)[None] * np.array([.19, .05])[:, None], np.broadcast_to(np.array([.17, .19])[:, None], (2, n)), np.cos(a)[None] * np.array([.19, .05])[:, None] * sz], 2) + bc, True)
gm = Mat('grub', (0, 0, 0), (.22, .42), vcol=True, bump=.4, bdist=.002, fine=(120, .7), var=.1, dirt=(.9, (.03, .07, .004)), emit='col'); LP = []
for i in range(26):
    q = i * 2.39996; rr = .165 * np.sqrt((i + .5) / 26); c = bc + [np.sin(q) * rr, .205 + .085 * (1 - (rr / .165) ** 2) + rng.uniform(-.01, .015), np.cos(q) * rr * sz]; s_ = rng.uniform(.040, .060); x = nz(rng.normal(size=3)); LP.append(lathe([(s_ * np.sin(b) * (1 + .10 * np.cos(b * 9)), s_ * 1.25 * np.cos(b)) for b in np.linspace(np.pi - .05, .05, 13)], 14, c, axis=x))
CC = np.array([p[0].mean(0) for p in LP]); ct = cKDTree(CC)
def gcol(P, N): dd, _ = ct.query(P); f_ = np.clip(noise(P, 40, 3, 3) * .5 + .5, 0, 1); t = sm(f_, .2, .8); return (np.array([.045, .095, .004]) * (1 - t[:, None]) + np.array([.24, .42, .025]) * t[:, None]) * (.45 + .55 * sm(P[:, 1], bc[1] + .16, bc[1] + .26))[:, None]
v, f = merge(*LP); u.add('Grub', v, f, gm, 'Chest', 1500, .7, 'grub', sub=1, disp=lambda P, N: .003 * noise(P, 45, 2, 4), vcol=gcol)
# shoulder straps: twisted straw rope on a padded band
bv = BVHTree.FromPolygons((V0 + d.N * .024).tolist(), d.T.tolist()); SS = []
for s in (1, -1):
    pts = spline([(s * .105, 1.22, -.150), (s * .105, 1.40, -.105), (s * .105, 1.475, -.01), (s * .112, 1.42, .085), (s * .125, 1.28, .15), (s * .150, 1.12, .135), (s * .175, 1.02, .02), (s * .13, .955, -.135)], 40); G = []
    tg = nz(np.gradient(pts, axis=0))
    for p, t_ in zip(pts, tg):
        o = nz(p - [p[0] * .35, min(p[1], 1.36), .03]); hit = bv.ray_cast(Vector(p + o * .25), Vector(-o), .5)[0]; q = np.array(hit) + o * .004 if hit and np.linalg.norm(np.array(hit) - p) < .12 else p; b = nz(np.cross(t_, o)); G.append([q + b * w_ * .021 + o * .003 * (1 - w_ * w_) for w_ in (-1, -.5, 0, .5, 1)])
    G = ndi.gaussian_filter(np.array(G), (1.5, 0, 0), mode='nearest'); q = grid(G); n_ = vnormals(q[0], np.array([x[:3] for x in q[1]])); o = G[20, 2] - [0, 1.2, .03]; SS.append(q if n_[len(n_) // 2] @ o > 0 else (q[0], Faces([tuple(reversed(x)) for x in q[1]])))
v, f = merge(*SS); u.add('Straps', v, f, straw, blend(lambda P: {'Chest': sm(P[:, 1], 1.05, 1.22), 'Torso': 1 - sm(P[:, 1], 1.05, 1.22)}), 440, .8, 'straps', sub=2, solid=.007, disp=lambda P, N: .001 * np.sin(P[:, 1] * 420), keep=True)
# ---- mallet
ax = nz([-.446, -.0835, .8911]); C = np.array([-.8573, 1.3904, .5471]); at = lambda t: C + ax * t; X = nz(np.cross(ax, [0, 1, 0])); Y_ = np.cross(X, ax)
wood = Mat('wood', (.20, .115, .055), (.5, .7), scan='Wood026', scale=3, amt=.8, bump=.7, bdist=.0025, var=.25, wear=((.36, .25, .14), .5, .6, 0.), dirt=(.8, (.04, .02, .01))); iron = Mat('iron', (.10, .092, .088), (.45, .7), metal=.85, scan='Metal017', scale=4, amt=.6, bump=.6, bdist=.002, wear=((.40, .38, .36), .5, .35, 1.), dirt=(.9, (.06, .026, .012)))
t = np.linspace(-.70, .165, 30); v, f = tube([at(q) + Y_ * .003 * np.sin(q * 9) for q in t], .0165 + .0015 * np.sin(t * 14) + .002 * (t < -.68), 12); u.add('Haft', v, f, wood, 'Wrist.R', 180, .8, 'haft', sub=1, disp=lambda P, N: .0006 * noise(P, 50, 2), keep=True, thin=([at(-.70), at(.02)], .021))
v, f = tube([at(.09) + X * q for q in (-.142, -.138, -.10, 0, .10, .138, .142)], [.056, .064, .067, .069, .067, .064, .056], 22); u.add('Mallet', v, f, wood, 'Wrist.R', 260, 1.2, 'mal', sub=2, disp=lambda P, N: .0018 * noise(P, 30, 3) - .004 * sm(noise(P, 20, 2, 4), .5, .8), keep=True)
v, f = merge(*[tube([at(.09) + X * (q + e) for e in (-.012, -.010, .010, .012)], [.066, .0725, .0725, .066], 26) for q in (-.105, .105)]); u.add('Hoops', v, f, iron, 'Wrist.R', 220, .9, 'hoops', sub=1, keep=True)
if len(sys.argv) > 2: draft(u, sys.argv[2], [('Idle', .5, 25, 1.25, .95), ('Walk', .3, 205, 1.25, .95), ('Idle', .5, 20, 3.4, 1.6), ('Sword_Slash', .4, 330, 1.2, .95)])
else:
    u.assemble([(None, 0), ('Idle', .5), ('Walk', .3), ('Sword_Slash', .4), ('Death', 1.), ('Wave', .5)], only=('Body', 'Head', 'HairCap')); u.unwrap(); u.bake(); u.export(OUT, (8000, 2000, 400))
