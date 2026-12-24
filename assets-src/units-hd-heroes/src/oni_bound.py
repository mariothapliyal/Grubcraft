"""Oni-Bound: a red oni giant bound by rope, seals and iron; tiger hide, studded kanabo."""
import sys, numpy as np
import rv, human
from rv import *
from body import P as JP
OUT = sys.argv[1]; rng = np.random.default_rng(3)
rv.reset(); u = Unit('oni-bound', '/mnt/project-files/assets-src/grubcraft/ember/oni-bound/oni-bound.glb')
E = 'expression/units/caucasian/'
h = human.Human(age=.72, muscle=1., weight=.80, asian=.3, mods={
    'torso/torso-muscle-pectoral-incr': 1., 'torso/torso-muscle-dorsi-incr': 1., 'torso/torso-vshape-incr': .5, 'armslegs/L-upperarm-muscle-incr': 1., 'armslegs/L-upperarm-shoulder-muscle-incr': 1.,
    'armslegs/L-lowerarm-muscle-incr': 1., 'armslegs/L-upperleg-muscle-incr': 1., 'armslegs/L-lowerleg-muscle-incr': 1., 'nose/nose-scale-horiz-incr': 1., 'nose/nose-flaring-incr': 1., 'nose/nose-volume-incr': .8, 'nose/nose-hump-incr': .6,
    'chin/chin-prominent-incr': .9, 'chin/chin-width-incr': 1., 'chin/chin-bones-incr': 1., 'head/head-square': .8, 'cheek/L-cheek-bones-incr': 1., 'ears/L-ear-shape-pointed': 1., 'ears/L-ear-scale-incr': .8, 'mouth/mouth-scale-horiz-incr': .9,
    E + 'eyebrows-LR-down': 1.3, E + 'eyebrows-LR-extern-up': 1.1, E + 'mouth-open': .42, E + 'mouth-depression-retraction': .55, E + 'mouth-upward-retraction': .8, E + 'nose-compression': .9, E + 'nose-LR-dilatation': 1.})
face0 = h.V.copy(); EY = h.eyes()
head = sm(h.V[:, 1], 1.50, 1.56) * (np.abs(h.V[:, 0]) < .2)
h.sharpen(.9, 10, 1 - .55 * head)
h.bulk({'Body': 1.28, 'Hips': 1.28, 'Abdomen': 1.42, 'Torso': 1.45, 'Chest': 1.42, 'Neck': 1.7, 'Head': 1.0, 'Shoulder': 1.4, 'UpperArm': 1.42, 'LowerArm': 1.65, 'Wrist': 1.4, 'UpperLeg': 1.12, 'LowerLeg': 1.35, 'Foot': 1.25, 'finger': 1.4})
T0 = h.tris(); h.V = lap_smooth(h.V, T0, 3, .5, 1 - head); ax_ = np.abs(h.V[:, 0]); h.sharpen(1.0, 10, (1 - head) * (1 - sm(ax_, .5, .56)) * np.where(h.V[:, 1] < .95, .25, 1.) * (1 - .92 * np.exp(-((ax_ - .215) / .075) ** 2) * (h.V[:, 1] > 1.1)))
hd_ = sm(h.V[:, 1], 1.50, 1.54) * (np.abs(h.V[:, 0]) < .2); W2 = lap_smooth(h.W, T0, 8, .6, (1 - hd_) * (1 - sm(np.abs(h.V[:, 0]), .5, .56))); h.W = W2 / W2.sum(1, keepdims=True)
# belly and a hunched, heavy neck
y = h.V[:, 1]; z = h.V[:, 2]; tor = np.abs(h.V[:, 0]) < .3
h.V[:, 2] += tor * np.exp(-((y - 1.13) / .11) ** 2) * sm(z, .05, .2) * .045 * np.exp(-(h.V[:, 0] / .2) ** 2)
# brow ridge and cheek mass round the eyes
hv = h.V
for (c, r) in EY: hv += (np.exp(-(((hv - (c + [0, r * 1.55, r * .9])) / [r * 1.5, r * .55, r * 1.2]) ** 2).sum(1)) * .016)[:, None] * [0, -.3, 1.]
hw = h.weights(k=10)
# ------------------------------------------------ skin
skin = Mat('skin', (0, 0, 0), (.5, .74), bump=.7, bdist=.003, fine=(130, .9, 9), var=.22, varf=9, dirt=(.55, (.05, .006, .005)), vcol=True, mud=.55, mudh=.22)
EC = np.array([e[0] for e in EY])
def scol(P, N):
    c = np.array([.25, .024, .015]) * np.ones((len(P), 1)); d = np.array([.085, .008, .009]); hot = np.array([.36, .060, .03])
    q = sm(noise(P, 5, 5, 2), -.2, .6); c = c * (1 - .6 * q[:, None]) + d * .6 * q[:, None]
    ext = np.maximum(sm(np.abs(P[:, 0]), .42, .74), sm(-P[:, 1], -.55, -.05)); c = c * (1 - .8 * ext[:, None]) + d * .8 * ext[:, None]       # dark hands, shins and feet
    v = 1 - np.abs(noise(P * [1, 1, 1], 13, 3, 6)); v = sm(v, .95, .998) * (1 - head_(P)) * sm(np.abs(P[:, 0]), .2, .3); c = c * (1 - .4 * v[:, None]) + np.array([.12, .008, .02]) * .4 * v[:, None]          # veins
    f = (sm(N[:, 2], .2, .9) * np.exp(-((P[:, 1] - 1.3) / .3) ** 2) * (np.abs(P[:, 0]) < .3)); c = c + (hot - c) * .35 * f[:, None]
    for e in EC: s = np.exp(-(((P - e) / [.036, .028, .05]) ** 2).sum(1)); c = c * (1 - .85 * s[:, None]) + np.array([.022, .004, .004]) * .85 * s[:, None]
    m = np.exp(-(((P - [0, MY, MZ]) / [.05, .022, .05]) ** 2).sum(1)); c = c * (1 - .6 * m[:, None]) + np.array([.07, .006, .008]) * .6 * m[:, None]
    # pale war scars
    for a, b, w in SC: ab = b - a; t = np.clip(((P - a) @ ab) / (ab @ ab), 0, 1); s = np.exp(-(np.linalg.norm(P - a - t[:, None] * ab, axis=1) / w) ** 2); c = c + (np.array([.62, .22, .16]) - c) * .7 * s[:, None]
    return c
def head_(P): return sm(P[:, 1], 1.50, 1.56) * (np.abs(P[:, 0]) < .2)
tv, _ = h.helper('helper-upper-teeth'); lv, _ = h.helper('helper-lower-teeth'); MY = (tv[:, 1].min() + lv[:, 1].max()) / 2; MZ = tv[:, 2].max()
fz = lambda x, y, d=.03: hv[(np.abs(hv[:, 0] - x) < d) & (np.abs(hv[:, 1] - y) < d)][:, 2].max()
SC = [(np.array([.05, 1.40, fz(.05, 1.4)]), np.array([.20, 1.22, fz(.2, 1.22)]), .007), (np.array([-.21, 1.33, fz(-.21, 1.33)]), np.array([-.12, 1.13, fz(-.12, 1.13)]), .006), (np.array([.035, 1.72, fz(.035, 1.70)]), np.array([.07, 1.60, fz(.07, 1.6)]), .004)]
def sdisp(P, N):
    d = .0035 * noise(P, 16, 3, 1) * (1 - .6 * head_(P)); v = 1 - np.abs(noise(P, 13, 3, 6)); d = d + .0024 * sm(v, .95, .998) * (1 - head_(P)) * sm(np.abs(P[:, 0]), .2, .3)
    fr = head_(P) * sm(N[:, 2], .1, .6) * sm(P[:, 1], 1.665, 1.69); d = d + fr * .0018 * np.sin(P[:, 1] * 420 + 8 * P[:, 0] ** 2 * 60)
    for a, b, w in SC: ab = b - a; t = np.clip(((P - a) @ ab) / (ab @ ab), 0, 1); d = d - .004 * np.exp(-(np.linalg.norm(P - a - t[:, None] * ab, axis=1) / w) ** 2)
    return d
isH = lambda C, N: C[:, 1] > 1.53
V, F, ui, _ = h.region(lambda C, N: ~((C[:, 1] > 1.53) & (np.abs(C[:, 0]) < .2))); u.add('Body', V, F, skin, hw, 6600, 1., 'skin', sub=2, disp=sdisp, vcol=scol, uv=h.ref())
V, F, ui, _ = h.region(lambda C, N: (C[:, 1] > 1.53) & (np.abs(C[:, 0]) < .2)); u.add('Head', V, F, skin, hw, 3000, 2.3, 'skin', sub=2, disp=sdisp, vcol=scol, uv=h.ref())
# eyes: burning, tiny pupils
glow = Mat('eye', (0, 0, 0), (.2, .3), vcol=True, dirt=None, var=.05, emit='col')
for k, (c, r) in enumerate(EY):
    v, f = lathe([(r * np.sin(t), r * np.cos(t)) for t in np.linspace(.02, np.pi - .02, 14)], 20, c, axis=(0, 0, 1))
    u.add(f'Eye{k}', v, f, glow, 'Head', 60, 2.5, 'eyes', vcol=lambda P, N, c=c, r=r: np.where((np.linalg.norm((P - c)[:, :2] / [.7, 1.5], axis=1) < r * .24)[:, None], [.03, .0, .0], np.array([.95, .34, .03]) * (1.05 - .55 * np.clip(np.linalg.norm((P - c)[:, :2], axis=1) / r, 0, 1))[:, None]))
bone = Mat('horn', (.50, .39, .24), (.28, .5), scan='Wood026', scale=2.2, amt=.35, bump=.6, bdist=.003, fine=(60, .6), var=.3, dirt=(.6, (.04, .022, .012)), vcol=True)
ivory = Mat('ivory', (.62, .52, .34), (.25, .4), fine=(90, .4), bump=.3, bdist=.001, dirt=(.8, (.10, .05, .02)))
for nm in ('helper-upper-teeth', 'helper-lower-teeth'): v, f = h.helper(nm); u.add(nm[7:], v, f, ivory, 'Head', 150, 1.4, 'teeth', sub=1)
mouth = Mat('mouth', (.05, .005, .006), (.25, .4), fine=(80, .6)); v, f = h.helper('helper-tongue'); u.add('Tongue', v, f, mouth, 'Head', 60, .8, 'teeth')
tk = []
for s in (1, -1):   # tusks up from the lower jaw
    a = np.array([s * .030, MY - .012, MZ - .010]); t = np.linspace(0, 1, 8)[:, None]; pth = a + t * [s * .012, .058, .012] + t * t * [s * .004, 0, -.006]; tk.append(tube(pth, .0105 * (1 - t[:, 0] ** 1.6) + .0008, 10))
v, f = merge(*tk); u.add('Tusks', v, f, ivory, 'Head', 130, 1.6, 'tusks', keep=True)
# horns: two great curved horns, ringed at the root
TOP = hv[np.abs(hv[:, 0]) < .1][:, 1].max(); hs = []; band = []
def hcol(P, N): t = sm(P[:, 1], TOP - .02, TOP + .26); return np.array([.30, .20, .11]) * (1 - t[:, None]) + np.array([.60, .52, .38]) * t[:, None] * (1 - .75 * sm(t, .82, 1.))[:, None]
for s in (1, -1):
    r0 = np.array([s * .058, TOP - .040, .075]); t = np.linspace(0, 1, 26)[:, None]
    pth = r0 + t * [s * .085, .17, .055] + t * t * [s * .075, .10, -.02] + t ** 3 * [-s * .06, .03, -.035]; r = .037 * (1 - t[:, 0]) ** .75 + .002; r = r * (1 + .05 * np.sin(t[:, 0] * 75) * (1 - t[:, 0]))
    hs.append(tube(pth, r, 14)); band.append(tube(pth[1:4] + 0, [.0415, .043, .040], 16))
v, f = merge(*hs); u.add('Horns', v, f, bone, 'Head', 620, 1.3, 'horns', sub=1, disp=lambda P, N: .0018 * noise(P * [1, .25, 1], 60, 3), vcol=hcol, keep=True)
gold = Mat('gold', (.55, .36, .12), (.28, .5), metal=1., scan='Metal032', scale=5, amt=.4, bump=.3, bdist=.001, wear=((.85, .66, .32), .5, .25, 1.), dirt=(.8, (.05, .03, .012)))
v, f = merge(*band); u.add('HornBands', v, f, gold, 'Head', 160, 1., 'hornb', sub=1)
# hair: a wild mane of tapering locks, brows and beard
hair = Mat('hair', (.016, .012, .012), (.35, .6), scan='Wood026', scale=9, amt=.7, bump=.8, bdist=.002, fine=(260, .8, 4), dirt=(.5, (.003, .002, .002)), var=.4)
def lock(b, d, L, w, droop=.35, curl=.05, n=9):
    t = np.linspace(0, 1, n)[:, None]; sd = nz(np.cross(d, [0, 1, 0]) + 1e-6); ph = rng.random() * 6
    p = b + d * L * t + np.array([0, -1, -.15]) * L * droop * t * t + sd * curl * L * np.sin(t * 4 + ph) * t; r = w * np.clip(np.sin(np.pi * np.clip(t[:, 0] * .8 + .2, 0, 1)) ** .7, 0, 1) * (1 - t[:, 0] ** 3) + .0006
    return tube(p, r, 6, flat=.42, up=(0, 1, 0), twist=rng.normal(0, .5))
HC = np.array([0, TOP - .10, .035]); hd = hv[hv[:, 1] > 1.55]; hd = hd[np.abs(hd[:, 0]) < .13]; ht = cKDTree(nz(hd - HC)); L_ = []
for i in range(230):
    a = rng.uniform(-1, 1) * 2.55; e = rng.uniform(-.35, 1.45); d = np.array([np.sin(a) * np.cos(e), np.sin(e), -np.cos(a) * np.cos(e)])   # a = 0 is the back
    fr = d[2] > .15
    if fr and e < .50: continue
    b = hd[ht.query(d)[1]] * .97 + HC * .03; out = nz(d * [1, .55, 1] + [0, .25 if e > .5 else -.1, -.75] + rng.normal(0, .14, 3)); L_.append(lock(b, out, rng.uniform(.17, .34) * (.75 if fr else 1), rng.uniform(.012, .021), rng.uniform(.25, .6)))
v, f = merge(*L_); u.add('Mane', v, f, hair, blend(lambda P: {'Head': sm(P[:, 1], 1.36, 1.56) + .05, 'Neck': 1 - sm(P[:, 1], 1.36, 1.56)}), 4300, .5, 'hair', sub=1, keep=False)
B_ = []; jaw = hv[(hv[:, 1] < MY - .012) & (hv[:, 1] > 1.50) & (np.abs(hv[:, 0]) < .085) & (hv[:, 2] > .06)]
for i in range(70):
    b = jaw[rng.integers(len(jaw))]; 
    if b[2] < .085 and abs(b[0]) < .04: continue
    B_.append(lock(b - [0, 0, .004], nz([b[0] * 5, -1, .55 + rng.normal(0, .15)]), rng.uniform(.06, .14) * (1.2 - 6 * abs(b[0])), rng.uniform(.006, .010), -.12, .06, 7))
for s in (1, -1):
    c, r = EY[0] if np.sign(EY[0][0][0]) == s else EY[1]
    for i in range(16):
        q = i / 15; x = c[0] + s * (q - .42) * r * 3.1; yb = c[1] + r * (1.02 + 1.15 * q); zb = fz(x, yb, .007) - .001; B_.append(lock(np.array([x, yb, zb]), nz([s * .85, .55 + .3 * q, .28]), rng.uniform(.026, .046), .0058, .1, .04, 6))
    for i in range(12):   # moustache
        q = i / 11; x = s * (.010 + .030 * q); yb = MY + .024 - .004 * q; B_.append(lock(np.array([x, yb, fz(x, yb, .006) - .001]), nz([s * (1.1 + q), -.75, .3]), rng.uniform(.035, .06), .0052, .15, .04, 6))
v, f = merge(*B_); u.add('Beard', v, f, hair, 'Head', 1150, .8, 'beard', sub=1, keep=True)
# ------------------------------------------------ waist: tiger hide, obi, rope
A = np.linspace(0, 2 * np.pi, 97)[:-1]; W0 = .985; rows = 26; hem = .34 + .05 * noise(np.stack([np.sin(A), np.cos(A), 0 * A], 1), 2.2, 2, 4) + .035 * np.abs(((A * 4 / np.pi) % 1) - .5)
top = h.ring(W0, a=A, off=.012, dy=.03); cz = top[:, 2].mean(); G = []
for k in range(rows + 1):
    t = k / rows; yy = W0 - t * hem; fold = .016 * np.sin(A * 9 + 1.1 * np.sin(A * 2)) * sm(t, .05, .9) + .010 * noise(np.stack([np.sin(A) * 1.5, yy + 0 * A, np.cos(A) * 1.5], 1), 5, 2, 8) * t
    r = np.stack([top[:, 0], 0 * A, top[:, 2] - cz], 1); rl = np.linalg.norm(r, axis=1, keepdims=True); G.append(r / rl * (rl + (.055 * t ** .8 + fold)[:, None]) + np.stack([0 * A, yy, 0 * A + cz], 1))
V, F = grid(G, True); hide = Mat('hide', (0, 0, 0), (.75, .95), bump=.9, bdist=.004, fine=(230, .9, 3), vcol=True, var=.18, dirt=(.5, (.05, .025, .01)), mud=.3, mudh=.75)
def tig(P, N):
    a = np.arctan2(P[:, 0], P[:, 2] - cz); t = (W0 - P[:, 1]) / .33; w = noise(np.stack([np.sin(a) * 1.2, P[:, 1] * 1.4, np.cos(a) * 1.2], 1), 4.2, 3, 3); s = np.sin(P[:, 1] * 62 + 5.5 * w + 2.4 * np.sin(a * 5)); br = noise(np.stack([a * 1.1, P[:, 1] * .3, 0 * a], 1), 4, 2, 9)
    st = sm(s - .55 * sm(br, .1, .7) * 1.5, .12, .42); f = noise(P * [1, .22, 1], 150, 2, 5); base = np.array([.50, .215, .045]) * (1 + .3 * f[:, None]) * (1 - .25 * sm(t, .75, 1.)[:, None]) + np.array([.25, .22, .15]) * (.55 * sm(t, .7, 1.))[:, None]
    return np.clip(base * (1 - .95 * st[:, None]) + np.array([.016, .010, .008]) * st[:, None], 0, 1)
kw = skirt(.98, .70, .11, .95); u.add('Hide', V, F, hide, kw, 1500, .85, 'hide', sub=2, solid=.012, disp=lambda P, N: .0035 * noise(P * [1, .3, 1], 75, 2, 2), vcol=tig, keep=True)
FU = []   # fur tufts along the torn hem
for i in range(150):
    q = rng.integers(96); p = G[-1][q] * .5 + G[-1][(q + 1) % 96] * .5 + rng.normal(0, .004, 3); o = nz([p[0], 0, p[2] - cz]); FU.append(lock(p + [0, .012, 0], nz(o * .25 + [rng.normal(0, .2), -1, rng.normal(0, .2)]), rng.uniform(.03, .065), .0075, 0, .08, 5))
v, f = merge(*FU); fm = Mat('fur', (.30, .17, .07), (.8, .95), fine=(260, .9), var=.5, varf=20, bump=.7, mud=.3, mudh=.75); u.add('Fur', v, f, fm, kw, 1200, .42, 'fur', sub=0, keep=True)
lin = Mat('linen', (.20, .165, .12), (.8, .95), scan='Fabric045', scale=5, amt=.8, bump=.7, bdist=.002, dirt=(.7, (.05, .035, .02)))
def fund(P): return blend(lambda P: {'Hips': 1 + 0 * P[:, 0], 'UpperLeg.L': .4 * sm(P[:, 0], -.05, .05), 'UpperLeg.R': .4 * sm(-P[:, 0], -.05, .05)})(P)
fr0 = h.ring(.93, a=[0, np.pi], off=.03, dy=.03); q = np.linspace(-1, 1, 7); G = []
for t in np.linspace(0, 1, 16): zz = fr0[0][2] * (1 - t) + fr0[1][2] * t; yy = .93 - .30 * np.sin(np.pi * t) ** .55 ; G.append([[a * (.085 - .035 * np.sin(np.pi * t)), yy - .012 * a * a, zz + .008 * np.sin(a * 6 + t * 9)] for a in q])
v, f = grid(G); u.add('Fundoshi', v, f, lin, fund, 200, .6, 'fund', sub=2, solid=.012)
team = Mat('team', (.62, .62, .62), (.55, .75), scan='Fabric062', scale=6, amt=.7, bump=.6, bdist=.0015, var=.12, dirt=(.5, (.18, .17, .16)), team=True, mud=.35, mudh=.62)
def wrapband(y0, y1, off, m=8, wob=.004, seed=1):
    G = []
    for k in range(m + 1):
        t = k / m; yy = y0 + (y1 - y0) * t; r = h.ring(yy, a=A, off=off, dy=.035); o = nz(r - [0, yy, cz]); o[:, 1] = 0; G.append(r + o * (.010 * np.sin(np.pi * t) ** .5 + wob * np.sin(t * 21 + 1.5 * np.sin(A * 3 + seed)))[:, None])
    return grid(G, True)
v, f = wrapband(.955, 1.055, .030, 16); u.add('Obi', v, f, team, hw, 620, 1.1, 'obi', sub=2, disp=lambda P, N: .003 * noise(P * [1, 4, 1], 12, 2))
def sash(p0, dirs, L, w, n=22, seed=0, th=.006):
    """hanging cloth end: a rippled strip"""
    t = np.linspace(0, 1, n); s = np.linspace(-1, 1, 9); G = []; x = np.array(dirs[0], float); o = np.array(dirs[1], float)
    for q in t: G.append([np.array(p0) + x * w * (.5 + .22 * q) * a + [0, -L * q - .012 * abs(a) * q, 0] + o * (.030 * np.sin(q * 5.2 + seed) * q + .013 * np.sin(a * 5 + seed + q * 3) * (.3 + q) + .03 * q) for a in s])
    v, f = grid(G); return v, f
r = h.ring(1.0, a=A, off=.045, dy=.03); fr = r[np.argmin(np.abs(A - .55))]; bk = r[np.argmin(np.abs(A - np.pi))]
ends = [sash(fr + [0, -.005, .012], ((.85, 0, -.5), (.5, 0, .85)), .40, .10, seed=1), sash(fr + [.035, -.01, .014], ((.8, 0, -.6), (.6, 0, .8)), .30, .09, seed=3), sash(bk + [-.05, 0, -.02], ((1, 0, .1), (-.1, 0, -1)), .50, .15, seed=2), sash(bk + [.06, 0, -.025], ((1, 0, -.1), (.1, 0, -1)), .44, .14, seed=4)]
v, f = merge(*ends); u.add('Sash', v, f, team, skirt(1.0, .62, .11, .75), 640, 1., 'sash', sub=1, solid=.007, keep=True)
def loop(c, side, L, w):   # bow loop at the back
    t = np.linspace(0, 2 * np.pi, 20)[:-1]; G = []
    for a in np.linspace(-1, 1, 7): G.append([c + np.array(side) * L * (.5 - .5 * np.cos(q)) + np.array([0, .05 * np.sin(q) * (1 + .1 * a) - .03 * (.5 - .5 * np.cos(q)), -.012 - w * .5 * a * (.35 + .65 * (.5 - .5 * np.cos(q)))]) for q in t])
    return grid(G, True)
kn = [loop(bk + [0, .01, -.045], (1, .1, -.1), .19, .10), loop(bk + [0, .01, -.045], (-1, .1, -.1), .19, .10)]
v, f = merge(*kn); u.add('Bow', v, f, team, 'Hips', 340, 1., 'bow', sub=1, solid=.007, keep=True)
kv = lathe([(.0, -.045), (.035, -.036), (.045, 0), (.036, .036), (0, .045)], 14, bk + [0, .008, -.045]); kf = lathe([(.0, -.036), (.028, -.028), (.034, 0), (.028, .028), (0, .036)], 12, fr + [.005, .005, .012])
v, f = merge(kv, kf); u.add('Knots', v, f, team, 'Hips', 150, 1., 'knots', sub=2, disp=lambda P, N: .004 * np.sin(P[:, 1] * 190 + P[:, 0] * 90), keep=True)
straw = Mat('straw', (.40, .28, .115), (.8, .95), scan='Rope001', scale=5, amt=.35, bump=.8, bdist=.003, fine=(170, .9, 4), var=.25, dirt=(.9, (.05, .03, .012)), mud=.25, mudh=.75)
R_ = h.ring(1.105, a=np.linspace(0, 2 * np.pi, 241)[:-1], off=.034, dy=.04); a = np.linspace(0, 2 * np.pi, 241)[:-1]; o = nz(R_ - [0, 1.105, cz]); st = []
for s in range(3): tw = a * 13 + s * 2 * np.pi / 3; thick = .030 * (1 + .25 * np.exp(-((a - np.pi * 2 * (a > np.pi)) / .8) ** 2)); st.append(tube(R_ + o * (thick * .62 * np.cos(tw))[:, None] + np.stack([0 * a, thick * .62 * np.sin(tw) - .035 * np.exp(-((a - np.pi * 2 * (a > np.pi)) / .7) ** 2), 0 * a], 1), thick * .66, 9, closed=True))
v, f = merge(*st); u.add('Rope', v, f, straw, hw, 2300, .7, 'rope', sub=1, disp=lambda P, N: .0022 * noise(P, 90, 2))
STR = []; PAP = []
for q in (-.95, -.35, .35, .95, 2.35, 3.93):
    k = int((q % (2 * np.pi)) / (2 * np.pi) * 240); p = R_[k] + o[k] * .035 + [0, -.05 if abs(q) < 1 else -.02, 0]; x = np.array([o[k][2], 0, -o[k][0]])
    if q in (-.35, .35, 2.35, 3.93):   # straw tassel
        for i in range(9): STR.append(tube([p + x * (i % 3 - 1) * .008 + o[k] * (i // 3 - 1) * .008, p + x * (i % 3 - 1) * .015 + o[k] * (i // 3) * .010 + [0, -.10, 0], p + x * (i % 3 - 1) * .022 + o[k] * (i // 3) * .012 + [0, -.17 + rng.normal(0, .01), 0]], [.007, .006, .001], 5))
    if abs(q) > .5 and abs(q) < 1 or q > 2:   # shide: folded zigzag paper
        g = [];pp = p + x * .04 * (1 if q != 3.93 else -1) + o[k] * .012
        for j in range(5): c0 = pp + x * (.018 if j % 2 else -.018) + [0, -.046 * j, 0] + o[k] * .005 * (j % 2); g.append(([c0 - x * .024, c0 + x * .024, c0 + x * .024 + [0, -.05, 0] + o[k] * .008, c0 - x * .024 + [0, -.05, 0] + o[k] * .008], [(0, 1, 2, 3)]))
        PAP.append(merge(*g))
v, f = merge(*STR); u.add('Tassels', v, f, straw, skirt(1.05, .65, .11, .5), 520, .6, 'tass', sub=0, keep=True)
paper = Mat('paper', (.66, .60, .46), (.8, .95), scan='Paper001', scale=5, amt=.8, bump=.5, bdist=.002, var=.15, dirt=(.5, (.25, .17, .08)), vcol=True)
v, f = merge(*PAP); u.add('Shide', v, f, paper, skirt(1.05, .65, .11, .5), 260, 1., 'shide', sub=2, simple=True, solid=.0035, vcol=lambda P, N: np.array([.66, .60, .46]) * np.ones((len(P), 1)), keep=True)
# ------------------------------------------------ seals: paper strips on the chest, back and arm, inked in ember
from mathutils.bvhtree import BVHTree
bv = BVHTree.FromPolygons(h.V.tolist(), T0.tolist()); inkm = Mat('ink', (0, 0, 0), (.7, .9), vcol=True, dirt=None, var=.05, emit='col')
def seal(name, c, n, up, w, L, seed):
    n = nz(n); x = nz(np.cross(up, n)); yv = np.cross(n, x); m, q = 15, 41; G = []; r = np.random.default_rng(seed)
    for i in range(q):
        row = []
        for j in range(m):
            p = np.array(c) + x * w * (j / (m - 1) - .5) + yv * L * (.5 - i / (q - 1)) + n * .25; hit = bv.ray_cast(Vector(p), Vector(-n), .5)[0]; H = np.array(hit) if hit else row[-1]
            row.append(H)
        G.append(row)
    G = np.array(G); d = G @ n
    for _ in range(12): d2 = d.copy(); d2[1:-1] = (d[:-2] + d[2:]) / 2; d2[:, 1:-1] = (d2[:, :-2] + d2[:, 2:]) / 2; d = np.maximum(d, d2)
    lift = np.linspace(0, 1, q)[:, None] ** 4 * .022; G = G + n * ((d - G @ n) + .004 + lift)[..., None]; v, f = grid(G); W_ = hw(v)
    J = [(r.uniform(-.28, .28), r.uniform(-.28, .28)) for _ in range(24)]
    def col(P, N):
        X = (P - c) @ x / w; Y = (P - c) @ yv / L; on = np.zeros(len(P))
        def seg(ax, ay, bx, by, th):
            a = np.array([ax * w, ay * L]); b = np.array([bx * w, by * L]); q = np.stack([X * w, Y * L], 1); ab = b - a; t = np.clip(((q - a) @ ab) / (ab @ ab), 0, 1); on[np.linalg.norm(q - a - t[:, None] * ab, axis=1) < th] = 1
        for yy in (.42, -.42): seg(-.36, yy, .36, yy, .0025)
        for i in range(6):   # brush glyphs, original strokes
            yc = .31 - .125 * i; seg(-.3, yc, .3, yc + .015, .0042)
            for k in range(2): a, b = J[(i * 3 + k) % 24]; seg(a, yc + .035, b, yc - .045, .0036)
        c_ = np.array([.62, .53, .36]) * (1 + .12 * noise(P, 60, 2)[:, None]); e = np.maximum(np.abs(X) / .5, np.abs(Y) / .5); c_ = c_ * (1 - .55 * sm(e, .86, 1.)[:, None]); return c_, on
    p = u.add(name, v, f, paper, hw, 170, 1.7, name, sub=2, solid=.003, vcol=lambda P, N: (lambda a: a[0] * (1 - a[1][:, None]) + np.array([.10, .012, .006]) * a[1][:, None])(col(P, N)), keep=True); return p
seal('SealChest', (.075, 1.30, .2), (.15, 0, 1), (.10, 1, 0), .085, .25, 1); seal('SealChest2', (-.105, 1.235, .2), (-.3, 0, 1), (-.16, 1, 0), .075, .21, 2); seal('SealBack', (.0, 1.30, -.2), (0, .1, -1), (.05, 1, 0), .11, .30, 3)
seal('SealArm', (.265, 1.5, .06), (.1, 1, .25), (1, 0, .1), .065, .17, 4)
# ------------------------------------------------ irons and broken chains
iron = Mat('iron', (.115, .105, .10), (.42, .68), metal=.85, scan='Metal017', scale=3, amt=.6, bump=.7, bdist=.0025, fine=(45, .8), var=.3, wear=((.42, .40, .38), .55, .32, 1.), dirt=(.9, (.055, .024, .010)))
def hoop(c, ax, r, w, th=.016, rib=True):
    c = np.array(c, float); pr = [(r, -w), (r + th * .6, -w), (r + th * 1.2, -w * .85), (r + th, -w * .6), (r + th, w * .6), (r + th * 1.2, w * .85), (r + th * .6, w), (r, w)]; a = lathe(pr + pr[:1], 28, c, axis=ax); out = [a]; x, yv, z = basis(ax)
    for i in range(6): t = i * np.pi / 3; d = x * np.sin(t) + z * np.cos(t); out.append(lathe([(0.0001, .016), (.007, .013), (.0105, .004), (.011, -.004)], 8, c + d * (r + th - .002), axis=d))
    q = x * .0 + z; out.append(box(c + z * (r + th + .012), (.030, w * 1.5, .030), np.stack([x, yv, z]))); return merge(*out)
def chain(p, dirs, n, s=.030, r=.0072):
    out = []; p = np.array(p, float)
    for i in range(n):
        d = nz(np.array(dirs) + rng.normal(0, .13, 3)); x, yv, z = basis(d, (1, 0, 0) if i % 2 else (0, 0, 1)); t = np.arange(16) * 2 * np.pi / 16; c = p + d * s * .85; K = c + np.outer(np.cos(t) * s * .52, x) + np.outer(np.sin(t) * s + .0 * t, d); 
        if i == n - 1: K = K[1:-3]; out.append(tube(K, r, 6))
        else: out.append(tube(K, r, 6, closed=True))
        p = p + d * s * 1.62
    return merge(*out)
def rad(c, ax, w):   # biggest radius of flesh round an axis
    q = h.V - c; t = q @ nz(ax); m = np.abs(t) < w; rr = np.linalg.norm(q - np.outer(t, nz(ax)), axis=1)[m]; rr = rr[rr < .22]; return rr.max()
for s, S in ((1, 'L'), (-1, 'R')):
    wr = h.V[(np.abs(h.V[:, 0] - s * .53) < .012)]; c = (wr.min(0) + wr.max(0)) / 2; R = np.linalg.norm((wr - c)[:, 1:], axis=1).max() + .003
    v, f = hoop(c, (s, 0, 0), R, .034); u.add(f'Cuff{S}', v, f, iron, 'LowerArm.' + S, 420, 1., f'cuff{S}', sub=1, simple=True, disp=lambda P, N: .0016 * noise(P, 55, 3), keep=True)
    v, f = chain(c + [0, -R - .03, 0], (.1 * s, -1, 0), 5); u.add(f'Chain{S}', v, f, iron, 'LowerArm.' + S, 320, .7, f'chain{S}', sub=0, keep=True)
    an = h.V[(np.abs(h.V[:, 1] - .15) < .012) & (h.V[:, 0] * s > 0) & (np.abs(h.V[:, 0]) < .3)]; c = (an.min(0) + an.max(0)) / 2; R = np.linalg.norm((an - c)[:, [0, 2]], axis=1).max() + .003
    v, f = hoop(c, (0, 1, 0), R, .034); u.add(f'Anklet{S}', v, f, iron, 'LowerLeg.' + S, 380, .8, f'ank{S}', sub=1, simple=True, disp=lambda P, N: .0016 * noise(P, 55, 3), keep=True)
# kanabo: eight-sided iron club on a wrapped haft, on the old club's axis
ax = nz([.2595, -.0057, .9657]); C = np.array([-.4878, 1.4302, .6661]); X, Y_, Z = basis(ax); at = lambda t: C + ax * t; oc = lambda a: 1 / np.cos(((a + np.pi / 8) % (np.pi / 4)) - np.pi / 8)
pr = np.array([(-.545, .036), (-.52, .043), (-.45, .046), (-.2, .058), (.1, .069), (.4, .078), (.58, .083), (.605, .080), (.632, .062), (.634, .0)])
v, f = tube([at(t) for t in pr[:, 0]], np.maximum(pr[:, 1], .001), 16, shape=oc); STU = [];
dark = Mat('kanabo', (.075, .070, .070), (.36, .62), metal=.9, scan='Metal017', scale=2.6, amt=.6, bump=.8, bdist=.003, fine=(38, .9), var=.3, wear=((.50, .48, .46), .75, .28, 1.), dirt=(1., (.045, .018, .008)))
u.add('Kanabo', v, f, dark, 'Wrist.R', 420, 1., 'kan', sub=2, simple=True, bevel=.004, disp=lambda P, N: .0032 * noise(P, 26, 4) - .004 * sm(noise(P, 11, 2, 5), .45, .75), keep=True, thin=([at(-.9), at(-.5), at(-.45), at(.63)], [.028, .03, .055, .095]))
for j in range(9):
    t = -.40 + .115 * j; r = np.interp(t, pr[:, 0], pr[:, 1])
    for i in range(8):
        if (i + j) % 2: continue
        a = i * np.pi / 4; e = X * np.cos(a) + np.cross(ax, X) * np.sin(a); STU.append(lathe([(.0165, -.004), (.0155, .006), (.012, .012), (.0045, .030), (.0001, .033)], 6, at(t) + e * (r - .002), axis=e))
v, f = merge(*STU); u.add('Studs', v, f, dark, 'Wrist.R', 720, .8, 'studs', sub=1, simple=True, disp=lambda P, N: .001 * noise(P, 90, 2), keep=True); u.parts[-1]['drop'] = True
v, f = merge(*[tube([at(t - .013), at(t - .008), at(t + .008), at(t + .013)], [r, r + .009, r + .009, r], 18) for t, r in ((-.55, .036), (-.50, .044), (.56, .086))]); u.add('Bands', v, f, gold, 'Wrist.R', 260, .8, 'kband', sub=1, simple=True, keep=True); u.parts[-1]['drop'] = True
cord = Mat('cord', (.10, .012, .010), (.7, .9), scan='Leather030', scale=6, amt=.6, bump=.6, bdist=.002, fine=(120, .6), dirt=(1., (.02, .008, .006)))
t = np.linspace(-.90, -.555, 90); v, f = tube([at(q) for q in t], .0285 + .0032 * np.abs(np.sin((t + .9) * np.pi / .023)), 14); u.add('Grip', v, f, cord, 'Wrist.R', 260, .9, 'grip', sub=1, keep=True)
v, f = lathe([(.0, -.05), (.03, -.045), (.040, -.028), (.040, -.010), (.030, 0), (.0, 0)], 16, at(-.895), axis=ax); u.add('Pommel', v, f, dark, 'Wrist.R', 90, .8, 'pom', sub=1, keep=True)
if len(sys.argv) > 2:
    draft(u, sys.argv[2], [('Idle_Sword', .5, 30, 1.2, .95), ('Sword_Slash', .45, 200, 1.2, .95), ('Walk', .3, 330, 1.2, .95)])
else:
    poses = [(None, 0), ('Idle_Sword', .5), ('Walk', .3), ('Sword_Slash', .4), ('Kick_Right', .4), ('Death', 1.)]
    u.assemble(poses); u.unwrap(); u.bake(); u.export(OUT, (8000, 2000, 400))
