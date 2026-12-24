"""The Onmyoji: court diviner. White hunting robe with deep sleeves, puffed team-silk trousers, tall black eboshi, gohei wand, wheel of ofuda and fox-fires."""
import os, sys
os.environ['GAME_SKEL'] = OLD = '/mnt/project-files/assets-src/grubcraft/ember/onmyoji/onmyoji.glb'
import numpy as np
import rv, human
from rv import *
from garb import *
OUT = sys.argv[1]; rng = np.random.default_rng(12)
h = human.Human(age=.70, muscle=.48, weight=.36, asian=1., mods={'cheek/L-cheek-bones-incr': .8, 'cheek/L-cheek-volume-decr': .7, 'head/head-oval': .5, 'chin/chin-height-incr': .4, 'nose/nose-scale-vert-incr': .3, 'expression/units/asian/eyebrows-LR-extern-up': .35})
rv.reset(); u = Unit('onmyoji', OLD); d = Dress(u, h, 7); V0 = h.V; hw = d.hw; EY = h.eyes(); ey, ez = EY[0][0][1], EY[0][0][2]
d.skin('middleage_asian_male/middleage_lightskinned_male_diffuse2.png', tan=(.92, .84, .76), grime=.05, stubble=.0, dark=(.05, .045, .045), body=lambda C, N: (np.abs(C[:, 0]) > .40) | ((C[:, 1] > 1.36) & (np.abs(C[:, 0]) < .11)), low=(1300, 2000))
silk = Mat('silk', (.60, .575, .52), (.55, .75), scan='Fabric062', scale=9, amt=.45, bump=.45, bdist=.0014, var=.14, varf=4, dirt=(.55, (.20, .165, .12)), mud=.35, mudh=.62)
scar = Mat('scarlet', (.34, .022, .016), (.5, .7), scan='Fabric062', scale=9, amt=.5, bump=.5, bdist=.0014, var=.2, dirt=(.6, (.06, .008, .006)))
team = Mat('team', (.62, .62, .62), (.45, .65), scan='Fabric045', scale=8, amt=.5, bump=.6, bdist=.0014, var=.14, dirt=(.5, (.17, .16, .15)), team=True, mud=.4, mudh=.3)
lac = Mat('lacquer', (.012, .011, .012), (.16, .34), scan='Fabric045', scale=6, amt=.5, bump=.6, bdist=.002, wear=((.07, .055, .045), .4, .5, 0.), dirt=(.5, (.03, .025, .02)))
gold = Mat('gold', (.62, .42, .15), (.28, .5), metal=1., scan='Metal032', scale=5, amt=.4, bump=.3, bdist=.001, dirt=(.8, (.05, .03, .012)))
paper = Mat('paper', (0, 0, 0), (.8, .95), scan='Paper001', scale=5, amt=.7, bump=.5, bdist=.0015, var=.1, dirt=(.4, (.25, .17, .08)), vcol=True)
fire = Mat('foxfire', (0, 0, 0), (.4, .6), vcol=True, var=.05, dirt=None, emit='col'); inkm = Mat('glyph', (.95, .26, .03), (.5, .6), var=.15, dirt=None, emit='col')
# trousers: ballooning silk gathered at the ankle
for s in 'LR': d.trouser(s, team, y1=.105, r0=.115, rk=.135, r1=.052, grow=.16, low=1000, dens=.85)
for p in u.parts[-2:]:   # slimmer thighs, so a wide stance never pushes through the skirt
    for q in ('HV', 'LV'):
        V = p[q]; sx = np.sign(V[:, 0].mean()); k = (1 - .30 * sm(V[:, 1], .46, .66))[:, None]; c = np.stack([np.interp(V[:, 1], [.08, .53, .95], [.121, .123, .098]) * sx, V[:, 1], np.interp(V[:, 1], [.08, .53, .95], [.030, .052, .035])], 1); p[q] = c + (V - c) * k
# robe
d.shirt('Yoke', silk, off=lambda V: .024 - .013 * sm(np.abs(V[:, 0]), .19, .24), keep=lambda C, N: (C[:, 1] > 1.30) & (C[:, 1] < 1.50) & (np.abs(C[:, 0]) < .28), low=620, folds=.004, smooth=10); u.parts[-1].update(uv=None, keep=True)
G = d.coat(y1=1.345, yb=.53, off=.030, flare=.12, gap=0, grow=.035, m=52, n=120, back=.10, key='kari'); 
fr_ = .045; a_ = np.arange(120) * 2 * np.pi / 120; j0 = 26
wl = lambda P: (lambda t, hp, lo, l: (lambda W: [W.__setitem__((slice(None), SK.i['Hips']), hp)] + [W.__setitem__((slice(None), SK.i[f'{b}.{s}']), (1 - hp) * q * (l if s == 'L' else 1 - l)) for s in 'LR' for b, q in (('UpperLeg', 1 - lo), ('LowerLeg', lo))] and W)(np.zeros((len(P), NB))))(1. - P[:, 1], 1 - sm(1. - P[:, 1], .0, .32), .3 * sm(1. - P[:, 1], .40, .5), sm(P[:, 0], -.11, .11))
def cw(P): W = np.zeros((len(P), NB)); W = np.array(wl(P)); t = sm(P[:, 1], .98, 1.10)[:, None]; return W * (1 - t) + hw(P) * t
T_ = G[0]; c_ = T_.mean(0); r_ = T_ - c_; L_ = np.linalg.norm(r_, axis=1, keepdims=True); tuck = [c_ + r_ * (1 - q / L_) + [0, h_, 0] for q, h_ in ((.045, .004), (.022, .010), (.006, .007))]   # the top edge turns in under the yoke
v, f = grid(np.concatenate([tuck, G[:22]])[::-1], True); u.add('RobeTop', v, f, silk, cw, 700, 1., 'robet', sub=1, disp=lambda P, N: .0035 * np.abs(noise(P * [1.5, .7, 1.5], 12, 3, 6)), keep=True)
# skirts split at the sides: front and back panels, scarlet under-robe at the hem
sp = lambda c, w: np.arange(c - w, c + w + 1) % 120
P_ = [G[18:][:, sp(0, 27)], G[18:][:, sp(60, 32)]]; v, f = merge(*[grid(p) for p in P_]); u.add('RobeSkirt', v, f, silk, cw, 1500, 1., 'robes', sub=1, solid=.006, disp=lambda P, N: .0018 * noise(P * [1, .5, 1], 16, 3, 6), keep=True)
def under(p): q = p[8:].copy(); o = nz((q - [0, 0, .04]) * [1, 0, 1]); q = q - o * .015; q[..., 1] -= .032 * np.linspace(0, 1, len(q))[:, None]; return q[-14:]
v, f = merge(*[grid(under(p)[:, 1:-1]) for p in P_]); u.add('Hitoe', v, f, scar, cw, 520, .8, 'hitoe', sub=1, solid=.004, keep=True)
v, f = d.band(1.0, 1.062, off=.052, puff=.008, wob=.003); u.add('Obi', v, f, team, hw, 420, 1.1, 'obi', sub=2, disp=lambda P, N: .002 * noise(P * [1, 4, 1], 13, 2))
fr = h.ring(1.03, a=[.0], off=.072, dy=.03)[0]
def strip(p0, x, o, L, w, n=18, seed=0, k=.012): t = np.linspace(0, 1, n); return grid(np.array([[np.array(p0) + np.array(x) * w * (.5 + .12 * q) * a + [0, -L * q, 0] + np.array(o) * (k * np.sin(q * 4.5 + seed) * q + .006 * np.sin(a * 4 + seed + q * 3) * (.3 + q) + .10 * q) for a in np.linspace(-1, 1, 7)] for q in t]))
v, f = merge(strip(fr + [.02, -.01, .008], (1, .08, 0), (.05, 0, 1), .34, .045, seed=1), strip(fr + [-.022, -.01, .006], (1, -.08, 0), (-.05, 0, 1), .30, .045, seed=3), lathe([(.0, -.030), (.020, -.024), (.027, 0), (.021, .024), (0, .030)], 14, fr, axis=(1, .1, 0))); u.add('ObiEnds', v, f, team, lambda P: cw(P), 330, 1., 'oends', sub=1, solid=.004, keep=True)
# round raised collar
def ringc(rx, rz, y, cz, lift, n=60): a = np.arange(n) * 2 * np.pi / n; return np.stack([np.sin(a) * rx, y - lift * np.cos(a), cz + np.cos(a) * rz], 1)
v, f = tube(ringc(.088, .086, 1.478, .030, .034), .019, 12, closed=True, flat=1.25); u.add('Collar', v, f, silk, hw, 420, 1., 'col', sub=1, disp=lambda P, N: .001 * noise(P, 40, 2), keep=True)
v, f = tube(ringc(.076, .072, 1.496, .030, .032), .0095, 8, closed=True); u.add('CollarIn', v, f, scar, hw, 220, .9, 'coli', sub=1, keep=True)
v, f = merge(*[lathe([(0, -.008), (.007, -.006), (.010, 0), (.007, .006), (0, .008)], 10, p) for p in ((-.082, 1.455, .098), (.0, 1.40, .165))]); u.add('Buttons', v, f, scar, hw, 60, .8, 'btn', sub=1, keep=True); u.parts[-1]['drop'] = True
# deep sleeves
import garb; SG = []; sg_ = garb.simgrid
def keepG(*a, **k): g = sg_(*a, **k); SG.append(g); return g
garb.simgrid = keepG
for s, sx in (('L', 1), ('R', -1)):
    d.sleeve(s, silk, x0=.125, x1=.535, r0=.100, r1=.082, drop=.34, grow=.03, endpin=False, solid=.005, low=1500, dens=1., name='Wide', gravity=.9, n=80, bend=.6); W_ = u.parts[-1]
    q = W_['LV']; e = u.parts[-1]['HV']; lo_ = e[np.abs(e[:, 0]) > .50]; b = lo_[np.argmin(lo_[:, 1])]
    v, f = merge(*[tube([b + [0, .012, dz], b + [sx * .002, -.03, dz], b + [0, -.075, dz * 1.3], b + [0, -.115, dz * 1.4]], [.0045, .0055, .008, .012], 8) for dz in (-.03, .03)]); u.add('Tsuyu' + s, v, f, team, d.armw, 130, .7, 'tsu' + s, sub=0, keep=True); u.parts[-1]['drop'] = True
    G = SG[-1][-8:]; c = G.mean(1, keepdims=True); r = G - c; L = np.linalg.norm(r, axis=2, keepdims=True); G = c + r * np.maximum(1 - .014 / L, .5); k = np.linspace(0, 1, 5)[1:, None, None]; e_ = G[-1:] + [sx * .016, 0, 0] * k; v, f = grid(np.concatenate([G, e_]), True)   # scarlet lining follows the outer sleeve
    u.add('Inner' + s, v, f, scar, d.armw, 420, .7, 'Inner' + s, sub=1, solid=.003, keep=True)
# black lacquered shoes
def shoe(sx):
    t = np.linspace(0, 1, 40); a = np.arange(36) * 2 * np.pi / 36; e = np.sin(np.pi * np.clip(t, .00001, .99999)) ** .33; w = np.interp(t, [0, .25, .65, 1], [.038, .040, .054, .046]) * e; H_ = np.interp(t, [0, .22, .42, .62, .85, 1], [.105, .125, .105, .076, .066, .066]) * np.where(t < .3, 1 - (1 - e) * .25, e); z = -.045 + .295 * t; x = sx * np.interp(t, [0, .5, 1], [.112, .124, .138])
    return grid(np.stack([x[:, None] + np.sin(a) * w[:, None], np.maximum((.5 + .5 * np.sign(np.cos(a)) * np.abs(np.cos(a)) ** .8) * H_[:, None], 0), np.broadcast_to(z[:, None], (40, 36))], 2)[::-1], True)
v, f = merge(shoe(1), shoe(-1)); u.add('Shoes', v, f, lac, from_body(V0[d.leg > .4], h.W[d.leg > .4], k=6), 420, .8, 'Shoes', sub=1, disp=lambda P, N: .0008 * noise(P, 40, 3), keep=True)
# hair, eboshi
hair = Mat('hair', (.030, .029, .030), (.30, .55), scan='Wood026', scale=9, amt=.6, bump=.8, bdist=.0016, fine=(300, .8, 4), dirt=(.4, (.003, .002, .002))); d.haircap(hair, low=520, off=.008)
B0 = np.array([0, ey + .064, .036]); pr = [(-.004, .104, .126), (.012, .106, .128), (.05, .104, .124), (.12, .096, .114), (.19, .084, .100), (.25, .068, .082), (.29, .048, .060), (.312, .024, .032), (.318, .001, .001)]; a = np.arange(72) * 2 * np.pi / 72
yy = np.interp(np.linspace(0, 1, 50), np.linspace(0, 1, 9), [q[0] for q in pr]); G = []
for y in yy: rx = np.interp(y, [q[0] for q in pr], [q[1] for q in pr]); rz = np.interp(y, [q[0] for q in pr], [q[2] for q in pr]); t = max(y, 0) / .318; G.append(np.stack([np.sin(a) * rx * (1 - .30 * t * t), 0 * a + y + .016 * np.cos(a) * (1 - t), np.cos(a) * rz + .02 * t + .055 * t ** 2.2], 1) + B0)
def hatd(P, N): q = P - B0; r = np.arctan2(q[:, 0], q[:, 2]); return .0022 * noise(P * [1, .8, 1], 24, 3, 2) + .004 * np.exp(-(q[:, 0] / .010) ** 2) * (q[:, 2] > 0) * sm(q[:, 1], .02, .08) - .005 * np.exp(-((q[:, 1] - .10 - .25 * np.abs(q[:, 0])) / .010) ** 2) * (q[:, 2] > 0)
v, f = grid(np.array(G), True); u.add('Eboshi', v, f, lac, 'Head', 620, 1.25, 'hat', sub=1, disp=hatd, keep=True)
jx = lambda y: np.abs(V0[(np.abs(V0[:, 1] - y) < .01) & (V0[:, 2] > .02) & (V0[:, 2] < .08) & (np.abs(V0[:, 0]) < .11)][:, 0]).max(); cn = V0[(np.abs(V0[:, 0]) < .012) & (V0[:, 1] > 1.52) & (V0[:, 1] < 1.62) & (V0[:, 2] > .09)]; cn = cn[np.argmin(cn[:, 1])]
v, f = merge(tube(spline([(.104, ey + .07, .05), (jx(ey) + .006, ey, .045), (jx(ey - .06) + .005, ey - .065, .06), cn + [.014, -.005, -.006], cn + [-.014, -.005, -.006], (-jx(ey - .06) - .005, ey - .065, .06), (-jx(ey) - .006, ey, .045), (-.104, ey + .07, .05)], 44), .0036, 6), tube([cn + [.003, -.005, -.004], cn + [.010, -.05, .012], cn + [.014, -.10, .014]], [.0035, .004, .007], 6), tube([cn + [-.003, -.005, -.004], cn + [-.012, -.045, .012], cn + [-.010, -.09, .016]], [.0035, .004, .007], 6)); u.add('ChinCord', v, f, silk, 'Head', 260, .7, 'chin', sub=0, keep=True); u.parts[-1]['drop'] = True
# grey moustache and pointed beard
gh = Mat('beard', (.22, .21, .20), (.5, .7), scan='Wood026', scale=9, amt=.4, bump=.6, bdist=.0012, fine=(300, .7, 4), dirt=(.5, (.03, .028, .026))); d.seed = 3; ch = V0[(np.abs(V0[:, 0]) < .020) & (V0[:, 1] > cn[1] - .004) & (V0[:, 1] < ey - .084) & (V0[:, 2] > .09)]; i = rng.choice(len(ch), 26); L_ = d.strands(ch[i] - [0, 0, .002], nz(np.array([[p[0] * 6, -1, .35] for p in ch[i]])), .075, .0045, n=7, droop=.05, curl=.03)
for s in (1, -1):
    for k in range(9): x = s * (.006 + .018 * k / 8); zf = V0[(np.abs(V0[:, 0] - x) < .008) & (np.abs(V0[:, 1] - ey + .060) < .007)][:, 2].max(); L_ += d.strands([np.array([x, ey - .0605, zf - .001])], nz(np.array([[s * 1.2, -.8 - .05 * k, .25]])), .045, .0026, n=6, droop=.4, curl=.05)
v, f = merge(*L_); u.add('Beard', v, f, gh, 'Head', 720, .8, 'beard', sub=0, keep=True)
# ---- gohei
ax = nz([-.0058, .1523, .9883]); C = np.array([-.6297, 1.4845, .4201]); at = lambda t: C + ax * t; X, _, Z = basis(ax, (0, 1, 0)); wood = Mat('wood', (.13, .035, .018), (.25, .45), scan='Wood026', scale=5, amt=.6, bump=.4, bdist=.001, dirt=(.7, (.02, .008, .005)))
v, f = tube([at(q) for q in np.linspace(-.47, .19, 20)], .0105, 12); u.add('Rod', v, f, wood, 'Wrist.R', 150, .9, 'rod', sub=1, keep=True, thin=([at(-.47), at(.19)], .018))
v, f = merge(lathe([(0, -.012), (.014, -.010), (.017, 0), (.012, .012), (.008, .022), (0, .040)], 14, at(.19), axis=ax), *[tube([at(q - .012), at(q - .009), at(q + .009), at(q + .012)], [.011, .0145, .0145, .011], 14) for q in (.13, -.34, -.455)]); u.add('RodGold', v, f, gold, 'Wrist.R', 230, .9, 'rodg', sub=1, keep=True); u.parts[-1]['drop'] = True
PA = []; dn = -nz(np.array([0, 1., 0]) - ax * ax[1])   # paper folds fall from the head of the wand
for s in (1, -1):
    side = nz(np.cross(ax, dn)) * s
    for lay in (0, 1):
        for i in range(6): o = at(.150 - .035 * lay) + side * (.014 + .020 * (i % 2) + .012 * lay + .010 * i) + dn * .040 * i - ax * .012 * i; w = ax * .034 - dn * .016; PA.append(([o - w * .5, o + w * .5, o + w * .5 + dn * .046 + side * .012, o - w * .5 + dn * .046 + side * .012], [(0, 1, 2, 3)]))
v, f = merge(*PA); u.add('Shide', v, f, paper, 'Wrist.R', 200, 1., 'shide', sub=2, simple=True, solid=.002, vcol=lambda P, N: np.array([.70, .67, .58]) * np.ones((len(P), 1)), keep=True)
# ---- the wheel
HC = np.array([0, 1.43, -.27]); R = .33; OF = []; GL = []; FF = []; TS = []
for i in range(12):
    a = 2 * np.pi * i / 12; o = np.array([np.sin(a), np.cos(a), 0]); t_ = np.array([np.cos(a), -np.sin(a), 0]); z = np.array([0, 0, 1.]); p = HC + o * R
    if i % 2 == 0:
        q = np.linspace(-1, 1, 11); OF.append(grid(np.array([[p + o * .115 * y + t_ * .042 * x + z * (.010 * np.sin(y * 2.4 + i) + .004 * x * x * np.cos(i)) for x in np.linspace(-1, 1, 5)] for y in q]))); zz = lambda y, i=i: .010 * np.sin(y * 2.4 + i)
        g = np.random.default_rng(i)
        for sd in (1, -1):
            for y0 in (.62, .22, -.18, -.58):
                for (x1, y1), (x2, y2) in (((-.55, y0), (.55, y0 + .05)), ((g.uniform(-.4, .4), y0 + .14), (g.uniform(-.5, .5), y0 - .16))):
                    c1 = p + o * .115 * y1 + t_ * .042 * x1 + z * (zz(y1) + sd * .0042); c2 = p + o * .115 * y2 + t_ * .042 * x2 + z * (zz(y2) + sd * .0042); GL.append(tube([c1, (c1 + c2) / 2, c2], [.0032, .0046, .0025], 4))
    else:
        t = np.linspace(0, 1, 16); c = p + np.outer(-.050 + .205 * t, o) + np.outer(.014 * np.sin(t * 5 + i) * t + .030 * t * t, t_) + np.outer(.012 * np.sin(t * 4 + 2 * i) * t, z); FF.append(tube(c, .046 * np.sin(np.pi * np.clip(t * .93 + .07, 0, 1) ** .60) ** .9 * (1 - .25 * t) + .001, 12)); 
        for k in (1, -1): c2 = p + np.outer(-.02 + .11 * t, o) + np.outer(k * (.022 + .034 * np.sin(t * 2.2)), t_); FF.append(tube(c2, .015 * np.sin(np.pi * np.clip(t * .9 + .1, 0, 1) ** .7) + .0008, 7))
v, f = merge(*OF); u.add('Ofuda', v, f, paper, 'Halo', 520, 1.1, 'ofuda', sub=2, solid=.0025, vcol=lambda P, N: np.array([.62, .54, .38]) * (1 - .45 * sm(np.abs(np.hypot(P[:, 0], P[:, 1] - HC[1]) - R), .10, .116))[:, None], keep=True)
v, f = merge(*GL); u.add('Glyphs', v, f, inkm, 'Halo', 760, .5, 'glyph', sub=0, keep=True); u.parts[-1]['drop'] = True
def fcol(P, N): r = np.hypot(P[:, 0], P[:, 1] - HC[1]); t = sm(r, R - .05, R + .13)[:, None]; k = (.85 + .15 * noise(P, 30, 3, 2))[:, None]; return np.clip((np.array([.80, .62, .28]) * (1 - t) + np.array([.55, .14, .012]) * t) * k, 0, 1)
v, f = merge(*FF); u.add('FoxFire', v, f, fire, 'Halo', 1300, .6, 'fox', sub=1, disp=lambda P, N: .003 * noise(P * [1, 1, 1], 28, 2, 3), vcol=fcol, keep=True)
a = np.arange(96) * 2 * np.pi / 96; cd = Mat('cord', (.20, .016, .012), (.7, .9), scan='Rope001', scale=8, amt=.5, bump=.7, bdist=.0015, dirt=(.8, (.04, .008, .006)))
v, f = merge(*[tube(HC + np.stack([np.sin(a) * (R + .0045 * np.cos(a * 40 + p)), np.cos(a) * (R + .0045 * np.cos(a * 40 + p)), .0045 * np.sin(a * 40 + p)], 1), .0052, 6, closed=True) for p in (0, np.pi)]); u.add('HaloCord', v, f, cd, 'Halo', 620, .5, 'hcord', sub=0, keep=True)
if len(sys.argv) > 2: draft(u, sys.argv[2], [('Idle_Staff', .5, 25, 1.2, .98), ('Walk_Staff', .3, 205, 1.2, .98), ('Idle_Staff', .5, 10, 5.5, 1.66), ('Spell_Call', .6, 330, 1.2, .98), ('Staff_Strike', .4, 60, 1.2, .98), ('Idle_Staff', .5, 40, 4, .12)])
else:
    u.assemble([(None, 0), ('Idle_Staff', .5), ('Walk_Staff', .3), ('Spell_Call', .6), ('Staff_Strike', .3), ('Death_Staff', .6), ('Run_Staff', .3), ('Hit_Staff', .3), ('Wave', .8)]); u.unwrap(); u.bake(); u.export(OUT, (8000, 2000, 400))
