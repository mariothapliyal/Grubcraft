"""The Ronin: a masterless swordsman. Faded haori over a grey kimono and pleated hakama, hat slung on his back, long katana with an ember edge."""
import sys, numpy as np
import rv, human
from rv import *
from garb import *
OUT = sys.argv[1]; rng = np.random.default_rng(8)
h = human.Human(age=.60, muscle=.78, weight=.42, asian=1., mods={'cheek/L-cheek-bones-incr': .9, 'cheek/L-cheek-volume-decr': .5, 'chin/chin-width-incr': .5, 'chin/chin-prominent-incr': .3, 'head/head-rectangular': .4, 'expression/units/asian/eyebrows-LR-down': .5, 'expression/units/asian/mouth-depression': .25, 'nose/nose-hump-incr': .5})
h.sharpen(.5, 6); rv.reset(); u = Unit('ronin', '/mnt/project-files/assets-src/grubcraft/ember/ronin/ronin.glb'); d = Dress(u, h, 5); V0 = h.V; hw = d.hw; EY = h.eyes(); ey, ez = EY[0][0][1], EY[0][0][2]
f_ = lambda x, y: V0[(np.abs(V0[:, 0] - x) < .012) & (np.abs(V0[:, 1] - y) < .012)][:, 2].max()
sc = (np.array([.044, ey + .045, f_(.044, ey + .045)]), np.array([.052, ey - .055, f_(.052, ey - .055)]), .0032)
d.skin('middleage_asian_male/middleage_lightskinned_male_diffuse2.png', tan=(.80, .67, .57), grime=.35, stubble=.95, scars=[sc], body=lambda C, N: (np.abs(C[:, 0]) > .40) | ((C[:, 1] > 1.28) & (C[:, 2] > .0) & (np.abs(C[:, 0]) < .13)), low=(1500, 2100))
navy = Mat('navy', (.030, .040, .072), (.78, .95), scan='Fabric062', scale=7, amt=.8, bump=.7, bdist=.0018, var=.4, varf=4, wear=((.12, .14, .19), .45, .9, 0.), dirt=(.5, (.012, .012, .016)), mud=.3, mudh=.9)
lining = Mat('kimono', (.30, .27, .21), (.8, .95), scan='Fabric045', scale=7, amt=.8, bump=.7, bdist=.0018, var=.25, dirt=(.7, (.06, .045, .03)))
grey = Mat('grey', (.115, .108, .098), (.8, .95), scan='Fabric030', scale=6, amt=.8, bump=.7, bdist=.002, var=.35, varf=4, wear=((.25, .235, .21), .4, .9, 0.), dirt=(.7, (.025, .022, .018)), mud=.85, mudh=.42)
team = Mat('team', (.62, .62, .62), (.6, .8), scan='Fabric062', scale=7, amt=.7, bump=.6, bdist=.0015, var=.14, dirt=(.5, (.17, .16, .15)), team=True)
white = Mat('tabi', (.42, .38, .31), (.8, .95), scan='Fabric045', scale=8, amt=.7, bump=.5, bdist=.0015, dirt=(.7, (.08, .06, .04)), mud=.9, mudh=.2)
straw = Mat('straw', (.36, .26, .12), (.8, .95), scan='Rope001', scale=5, amt=.4, bump=.8, bdist=.002, fine=(200, .9, 4), var=.25, dirt=(.9, (.05, .03, .012)), mud=.5, mudh=.22)
vneck = lambda C, w, y0: (C[:, 2] > .02) & (np.abs(C[:, 0]) < w * sm(C[:, 1], y0, 1.45)) & (C[:, 1] > y0)
d.shirt('Kimono', lining, off=.011, keep=lambda C, N: (C[:, 1] > .98) & (C[:, 1] < 1.50) & (np.abs(C[:, 0]) < .19) & ~vneck(C, .07, 1.29) & ~((C[:, 1] > 1.488) & (np.abs(C[:, 0]) < .075)), low=600, folds=.004)
d.lapel('Collar', lining, w=.036, low=240, lift=.015, neck=.068)
# hakama: deep pleats, sim over the legs
G = d.drape(1.035, .925, flare=.075, off=.022, pleats=15, depth=.016, m=58, n=150, grow=.02, seed=2, frames=36, key='hakama')
def hk(P):
    t = 1.03 - P[:, 1]; hp = 1 - sm(t, .02, .34); lo = sm(t, .40, .75) * .8; l = sm(P[:, 0], -.10, .10); return dict({'Hips': hp}, **{f'{b}.{s}': (1 - hp) * q * (l if s == 'L' else 1 - l) for s in 'LR' for b, q in (('UpperLeg', 1 - lo), ('LowerLeg', lo))})
v, f = grid(G, True); d.over.append(grid(G[::2, ::2], True)); u.add('Hakama', v, f, grey, blend(hk), 2300, 1., 'hakama', sub=1, solid=.006, disp=lambda P, N: .0014 * noise(P * [1, .4, 1], 24, 3, 4), keep=True)
v, f = d.band(1.005, 1.065, off=.030, puff=.007, wob=.003); u.add('Himo', v, f, team, hw, 420, 1.1, 'himo', sub=2, disp=lambda P, N: .002 * noise(P * [1, 4, 1], 13, 2))
fr = h.ring(1.03, a=[0.], off=.048, dy=.03)[0]
def strip(p0, x, o, L, w, n=18, seed=0, k=.02):
    t = np.linspace(0, 1, n); return grid(np.array([[np.array(p0) + np.array(x) * w * (.5 + .12 * q) * a + [0, -L * q, 0] + np.array(o) * (k * np.sin(q * 4.5 + seed) * q + .008 * np.sin(a * 4 + seed + q * 3) * (.3 + q) + .05 * q) for a in np.linspace(-1, 1, 7)] for q in t]))
v, f = merge(lathe([(.0, -.034), (.022, -.028), (.030, 0), (.024, .028), (0, .034)], 14, fr, axis=(1, .1, 0)), lathe([(.0, -.05), (.014, -.044), (.018, 0), (.014, .044), (0, .05)], 12, fr + [0, .012, -.008], axis=(1, -.35, 0))); u.add('Knot', v, f, team, 'Hips', 150, 1., 'knot', sub=2, disp=lambda P, N: .002 * noise(P, 60, 2), keep=True)
v, f = merge(strip(fr + [.018, -.01, .012], (1, .1, 0), (.1, 0, 1), .30, .040, seed=1), strip(fr + [-.02, -.01, .010], (1, -.1, 0), (-.1, 0, 1), .25, .038, seed=3)); u.add('HimoEnds', v, f, team, skirt(1.0, .62, .10, .8), 240, 1., 'hends', sub=1, solid=.004, keep=True)
# haori
d.shirt('Yoke', navy, off=lambda V: .026 - .018 * sm(np.abs(V[:, 0]), .19, .24), keep=lambda C, N: (C[:, 1] > 1.315) & (C[:, 1] < 1.50) & (np.abs(C[:, 0]) < .28) & ~((C[:, 2] > .02) & (np.abs(C[:, 0]) < .108)) & ~((C[:, 1] > 1.482) & (np.abs(C[:, 0]) < .080)), low=560, folds=.003, smooth=10, solid=.004)
G = d.coat(y1=1.345, yb=.70, off=.034, flare=.085, gap=.42, grow=.03); v, f = grid(G); wl = blend(hk)
def cw(P): t = sm(P[:, 1], .98, 1.08)[:, None]; return wl(P) * (1 - t) + hw(P) * t
u.add('Haori', v, f, navy, cw, 1700, 1., 'haori', sub=1, solid=.006, disp=lambda P, N: .002 * noise(P * [1, .5, 1], 18, 3, 6), keep=True)
for s in 'LR': d.sleeve(s, navy, x0=.15, x1=.49, r0=.100, r1=.086, drop=.10, grow=.025, endpin=False, solid=.005, low=1050, name='Wide', gravity=.8); d.sleeve(s, lining, x0=.435, x1=.478, r0=.052, r1=.054, drop=.02, grow=.04, endpin=False, low=260, name='Inner')
for s in 'LR': d.forearm(s, Mat('leather' + s, (.055, .032, .020), (.45, .7), scan='Leather030', scale=6, amt=.6, bump=.7, bdist=.002, wear=((.16, .10, .06), .5, .5, 0.), dirt=(.8, (.012, .008, .005))), x0=.47, x1=.575, turns=5, low=170)
def band_edge(s):   # haori's own collar band along the open front
    e = G[:, 0] if s > 0 else G[:, -1]; i = G[:, 5] if s > 0 else G[:, -6]; k = nz(i - e); up = np.array([(s * .072, 1.492, -.02), (s * .076, 1.474, .035), (s * .082, 1.42, .100)]); up = up + nz(up - [0, 1.40, 0]) * .022; c = spline(np.concatenate([[(0, 1.505, -.075)], up, e[1:-1:4], e[-1:]]), 46); t = nz(np.gradient(c, axis=0)); o = nz(c - [0, 0, .0] - np.stack([0 * c[:, 0], c[:, 1], 0 * c[:, 0]], 1)); b = nz(np.cross(t, o)); g = []
    for p, q, r in zip(c, b, o):
        row = []
        for w in (-1, -.5, 0, .5, 1): x_ = p + q * w * .022; hit = YB.ray_cast(Vector(x_ + r * .15), Vector(-r), .3)[0]; row.append((x_, (np.array(hit) - x_) @ r if hit else -.004, r))
        d_ = max(k_[1] for k_ in row); g.append([x_ + r * (d_ * .7 + e_ * .3 + .007) for x_, e_, r in row])
    return grid(ndi.gaussian_filter(np.array(g), (1.5, 0, 0), mode='nearest'))
_p = [p for p in u.parts if p['name'] in ('Yoke', 'Haori')]; YB = BVHTree.FromPolygons(np.concatenate([p['HV'] for p in _p]).tolist(), np.concatenate([_p[0]['HT'], _p[1]['HT'] + len(_p[0]['HV'])]).tolist())
B = []
for s in (1, -1): v, f = band_edge(s); n_ = vnormals(v, np.array([x[:3] for x in f])); m_ = len(v) // 2; B.append((v, f if n_[m_] @ nz(v[m_] * [1, 0, 1]) > 0 else Faces([tuple(reversed(x)) for x in f])))
v, f = merge(*B); u.add('HaoriBand', v, f, Mat('navy2', (.018, .022, .040), (.7, .9), scan='Fabric062', scale=8, amt=.8, bump=.7, bdist=.0018, wear=((.09, .10, .14), .5, .9, 0.)), cw, 380, .9, 'hband', sub=2, solid=.005, keep=True)
v, f = tube(spline([(.105, 1.215, .150), (.05, 1.185, .185), (0, 1.178, .192), (-.05, 1.185, .185), (-.105, 1.215, .150)], 24), .0055, 7); q = lathe([(.0, -.016), (.012, -.012), (.015, 0), (.012, .012), (0, .016)], 10, (0, 1.176, .194)); v, f = merge((v, f), q, tube([(.004, 1.17, .196), (.010, 1.12, .20), (.014, 1.08, .20)], [.005, .006, .010], 7), tube([(-.004, 1.17, .196), (-.012, 1.125, .20), (-.010, 1.09, .20)], [.005, .006, .010], 7)); u.add('HaoriCord', v, f, team, hw, 260, .9, 'hcord', sub=1, keep=True); u.parts[-1]['drop'] = True
d.sandals(straw, white)
# hair: oiled back to a topknot, loose strands
hair = Mat('hair', (.012, .010, .009), (.30, .55), scan='Wood026', scale=9, amt=.6, bump=.8, bdist=.0018, fine=(300, .8, 4), dirt=(.4, (.003, .002, .002)))
d.haircap(hair, low=620, off=.010); sp, sn = d.scalp(); top = V0[(np.abs(V0[:, 0]) < .03) & (V0[:, 1] > 1.5)]; T_ = top[np.argmax(top[:, 1])]; K = np.array([0, T_[1] + .006, T_[2] - .045]); L_ = []
idx = rng.choice(len(sp), 170)
for i in idx:   # locks lying on the skull, drawn to the knot
    p = sp[i] + sn[i] * .006; t = np.linspace(0, 1, 10)[:, None]; c = np.array([0, ey + .02, .03]); q = p * (1 - t) + K * t; r = np.linalg.norm(p - c) * (1 - t) + np.linalg.norm(K - c) * t; q = c + nz(q - c) * (r + .005 * np.sin(np.pi * t) + rng.uniform(0, .004)); L_.append(tube(q, .0062 * np.sin(np.pi * np.clip(t[:, 0] * .85 + .12, 0, 1)) ** .6 + .0006, 5, flat=.4, up=nz(p - c)))
t = np.linspace(0, 1, 14)[:, None]; KP = K + [0, .004, 0] + t * [0, .050, -.075] + np.sin(np.pi * t) * [0, .022, 0] + t ** 3 * [0, -.03, -.01]
for i in range(26): a = rng.random() * 6.3; r = rng.uniform(.004, .017); o = np.array([np.cos(a), np.sin(a) * .8, np.sin(a) * .5]) * r; L_.append(tube(KP + o * (.75 + .9 * t) , .0072 * (1 - t[:, 0] ** 5) + .0006, 5))
fr_ = np.where((sp[:, 1] > ey + .058) & (sp[:, 2] > ez - .05))[0]; idx = rng.choice(fr_, 14); L_ += d.strands(sp[idx] + sn[idx] * .006, nz(sn[idx] * [1.4, .3, .9] + [0, .1, .2]), .10, .0032, n=9, droop=.75, curl=.12)
v, f = merge(*L_); u.add('Hair', v, f, hair, 'Head', 2300, .75, 'hair', sub=1)
v, f = merge(*[tube(KP[2] + np.array([[np.cos(a) * .0225, .4 * np.sin(a) * .0225 + .003 * k, np.sin(a) * .0225] for a in np.arange(16) * 2 * np.pi / 16]), .0038, 6, closed=True) for k in (-1, 0, 1)]); u.add('KnotTie', v, f, team, 'Head', 200, 1., 'ktie', sub=1, keep=True)
# hat on his back
hx = nz([0, .20, -1.]); hc = np.array([0, 1.155, -.195]); hv, hf = strawhat(None, R=.29, H=.14); x, _, z = basis(hx); hv = hc + hv @ np.stack([x, hx, z]); sedge = Mat('sedge', (0, 0, 0), (.7, .9), vcol=True, bump=.7, bdist=.002, fine=(240, .8, 4), var=.2, dirt=(.5, (.08, .05, .02)))
u.add('Hat', hv, hf, sedge, 'Chest', 620, 1., 'hat', sub=2, disp=lambda P, N: .0016 * noise(P, 26, 3, 2), vcol=lambda P, N: sugecol(P, N, hc, .29, hx, base=(.30, .205, .09)), keep=True)
rg = np.arange(60) * 2 * np.pi / 60; v, f = tube(hc + np.outer(np.sin(rg) * .29, x) + np.outer(np.cos(rg) * .29, z), .0052, 6, closed=True); u.add('HatRim', v, f, straw, 'Chest', 240, .6, 'rim', sub=0, keep=True); u.parts[-1]['drop'] = True
v, f = tube(spline([(-.14, 1.30, -.19), (-.115, 1.485, -.06), (-.105, 1.46, .085), (-.05, 1.36, .172), (0, 1.325, .185), (.05, 1.36, .172), (.105, 1.46, .085), (.115, 1.485, -.06), (.14, 1.30, -.19)], 50), .0042, 6); u.add('HatCord', v, f, team, hw, 260, .7, 'hatcord', sub=0, keep=True); u.parts[-1]['drop'] = True
# ---- swords, gourd
steel = Mat('steel', (0, 0, 0), (.16, .30), metal=1., vcol=True, bump=.1, bdist=.0005, fine=(80, .3), var=.08, dirt=None); hot = Mat('hot', (.95, .30, .035), (.3, .4), var=.25, varf=30, dirt=None, emit='col')
wrap = Mat('tsuka', (.020, .018, .020), (.6, .8), scan='Fabric062', scale=12, amt=.6, bump=.8, bdist=.0015, dirt=(1., (.25, .22, .16))); iron = Mat('iron', (.10, .092, .088), (.4, .65), metal=.9, scan='Metal017', scale=5, amt=.6, bump=.6, bdist=.0015, wear=((.55, .42, .22), .6, .3, 1.), dirt=(.9, (.04, .02, .01))); brass = Mat('brass', (.50, .34, .12), (.3, .5), metal=1., scan='Metal032', scale=6, amt=.4, bump=.3, bdist=.001, dirt=(.9, (.05, .03, .012)))
lac = Mat('saya', (.014, .012, .013), (.12, .3), scan='Leather011', scale=5, amt=.3, bump=.15, bdist=.001, wear=((.10, .06, .04), .5, .5, 0.), dirt=(.6, (.03, .022, .015)))
ax = nz([.2545, .0298, .9666]); C = np.array([-.5775, 1.4416, .2782]); at = lambda t: C + ax * (t - .172); up = np.array([0, 1., 0]); K_ = katana(at, up, .785, wid=.032)
u.add('Tsuka', *K_['grip'], wrap, 'Wrist.R', 220, 1.2, 'tsuka', sub=2, disp=lambda P, N: .0012 * np.abs(np.sin((P - C) @ ax * np.pi / .0135 + np.arctan2((P - C) @ np.cross(ax, up), (P - C) @ up) * 2)), keep=True, thin=([at(-.29), at(0)], .02)); u.add('Fittings', *merge(K_['guard'], K_['pommel'], K_['habaki']), brass, 'Wrist.R', 240, 1.1, 'fit', sub=1, keep=True); u.parts[-1]['drop'] = True
u.add('Blade', *K_['blade'], steel, 'Wrist.R', 300, 1.2, 'blade', sub=1, vcol=bladecol(at, up, .785, wid=.032), keep=True, simple=True, thin=([at(.0), at(.78)], [.016, .010]))
s_ = np.linspace(.02, .985, 40); e_ = np.array([at(.006 + .785 * q) + nz(up - ax * (up @ ax)) * (4 * .02 * q * q * .55 - .016 * (1 - .24 * q) - .0002) for q in s_]); v, f = tube(e_, .0024 * np.sin(np.pi * np.clip(s_ * .97 + .02, 0, 1)) ** .3, 6, up=(0, 1, 0)); u.add('EmberEdge', v, f, hot, 'Wrist.R', 160, .8, 'hot', sub=0, keep=True)
def sheath(name, p, q, L, grip):
    p, q = np.array(p), np.array(q); a_ = nz(q - p); A = lambda t: p + a_ * t; O = katana(A, up, L, g0=-.17, blade=False, scab=True, grip=grip, guard=.032); u.add(name, *O['saya'], lac, 'Hips', 230, .9, name, sub=2, keep=True, thin=([A(0), A(L)], .018))
    c = spline([A(.10) + [0, .02, .0], A(.10) + [.02, 0, .01], A(.10) + [0, -.02, 0], A(.13) + [-.015, 0, 0], A(.13) + [0, .021, 0], A(.17) + [.02, -.015, 0], A(.24) + [.022, -.035, 0], A(.30) + [.018, -.02, 0]], 40); u.add(name + 'Cord', *tube(c, .0045, 6), team, 'Hips', 170, .7, name + 'c', sub=0, keep=True); u.parts[-1]['drop'] = True
    if grip: u.add(name + 'Grip', *O['grip'], wrap, 'Hips', 160, 1., name + 'g', sub=2, keep=True); u.add(name + 'Guard', *merge(O['guard'], O['pommel']), iron, 'Hips', 130, 1., name + 'k', sub=1, keep=True); u.parts[-1]['drop'] = True
sheath('Saya', (.205, 1.005, .165), (.36, .74, -.62), .80, False); sheath('Wakizashi', (.150, 1.02, .185), (.275, .83, -.25), .46, True)
gd = Mat('gourd', (.20, .085, .028), (.28, .5), scan='Leather011', scale=4, amt=.5, bump=.4, bdist=.0015, var=.35, varf=14, wear=((.42, .22, .09), .4, .4, 0.), dirt=(.7, (.03, .012, .006))); gc = h.ring(.86, a=[-1.35], off=.165, dy=.03)[0]; gc[1] = .72
v, f = lathe([(0, 0), (.03, .004), (.048, .03), (.055, .06), (.048, .09), (.032, .112), (.029, .125), (.040, .15), (.043, .17), (.036, .20), (.018, .222), (.012, .235), (.011, .25)], 24, gc); u.add('Gourd', v, f, gd, 'Hips', 280, .9, 'gourd', sub=2, disp=lambda P, N: .002 * noise(P, 18, 2), keep=True)
v, f = merge(tube(gc + np.array([[np.cos(a) * .033, .119, np.sin(a) * .033] for a in np.arange(16) * 2 * np.pi / 16]), .005, 6, closed=True), tube([gc + [.03, .12, 0], gc + [.05, .20, .0], gc + [.09, .30, -.0]], .0045, 6), lathe([(0, .0), (.010, .0), (.012, .02), (0, .028)], 8, gc + [0, .248, 0])); u.add('GourdCord', v, f, team, 'Hips', 190, .8, 'gcord', sub=0, keep=True); u.parts[-1]['drop'] = True
if len(sys.argv) > 2: draft(u, sys.argv[2], [('Idle_Sword', .5, 10, 1.25, .95), ('Walk', .3, 205, 1.25, .95), ('Idle_Sword', .5, 30, 3.4, 1.6), ('Sword_Slash', .4, 330, 1.2, .95)])
else:
    u.assemble([(None, 0), ('Idle_Sword', .5), ('Walk', .3), ('Sword_Slash', .4), ('Kick_Right', .4), ('Death', 1.)], only=('Body', 'Head', 'HairCap')); u.unwrap(); u.bake(); u.export(OUT, (8000, 2000, 400))
