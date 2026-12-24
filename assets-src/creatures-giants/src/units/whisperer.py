"""The Whisperer: a tall, thin ant-mind. A slim ringed trunk, a long pale-crested skull under branching fungal antlers tipped
with lit pods, a ragged veil hanging from its shoulders, two spidery arms with a spore pod on every finger, drifting motes."""
import sys, os; sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from giants import *
S = 1.1; K = .7; G = Giant('whisperer', 'brood/whisperer/whisperer.glb'); G.ao_off = .010
def D(*a): return V(*a) * S
DK = dict(tone=('#21130f', '#4f2c1e'), edge=('#8d7350', '#e2d2ab')); BONE = chitin(tone=('#8f7c5c', '#dccda6'), edge=('#c9b68c', '#f0e6cc'), rim=.016, pit=.012, pit_h=.0008); SH = lambda team=None: chitin(rim=.022, pit=.012, pit_h=.0008, team=team, **DK)
ax = Path([D(0, .36, .88), D(0, .62, .85), D(0, .92, .76), D(0, 1.18, .65)]); Ra = lambda t: .150 * (.30 + .70 * np.sin(np.pi * (.08 + .86 * clamp(t))) ** .7)
abdomen(G, ax, Ra, S, .88, 7, (1, 3, 5), K, SH, rise=.016)
f = blob(D(0, .30, .87), V(.135, .175, .125) * S, xs=lambda p: 1 + .03 * np.sin(5 * p[..., 1] + 2)); G.add('Hips', f, ((16, 10), (10, 7), (7, 4), (5, 3)), sc(SH(), K), 'Thorax', feat=lambda u, v: dict(edge=.03 + .1 * np.abs(v - .5)), dens=.8)
tp = Path([D(0, .27, .86), D(0, .20, .98), D(0, .11, 1.12), D(0, .02, 1.28), D(0, -.05, 1.455)]); Rt = curve((0, .125), (.3, .112), (.6, .105), (.8, .092), (1, .062))
g = ringed(tp, lambda t: float(Rt(t)) * S * .94, 7, g=.12, h=.07); G.add('Trunk', g, tube_lods(g, 18, 12, 8, 6), sc(blend_mat(SH(), flesh(), 'skin'), K), lambda P: (lambda h: {'Head': h, 'Thorax': 1 - h})(smooth(1.42, 1.47, P[:, 2] / S)), feat=g.feat)
for i, (a, b) in enumerate(((.46, .16), (.68, .40), (.90, .62))):
    p = backplate(tp, lambda t: (Rt(t) * S, Rt(t) * S), a, b, 8, 172, lift=.006 + .005 * i, rise=.030, thick=.016, bow=.45, keel=.016, flare=.012); G.add(f'Mantle{i}', p, plate_lods(p, 13, 7), sc(BONE, K), 'Thorax', feat=p.feat)
# ---- skull
hp = Path([D(0, .01, 1.46), D(0, -.10, 1.545), D(0, -.235, 1.555), D(0, -.335, 1.47), D(0, -.375, 1.385)], up=(0, .3, 1)); hr = [(0, 0), (0, .055), (.08, .09), (.25, .118), (.45, .116), (.62, .088), (.75, .062), (.88, .046), (.97, .03), (1, 0)]
skull(G, hp, [(t, r * S) for t, r in hr], K, chitin(rim=.016, pit=.010, pit_h=.0006, **DK), lambda a, t: 1 - .16 * np.exp(-((t - .52) / .12) ** 2 - ((np.abs(np.cos(a)) - .95) / .3) ** 2), ry=.98, nu=20, brow=.78)
p = backplate(hp, lambda t: (curve(*hr[1:])(t) * S, curve(*hr[1:])(t) * S * .98), .93, .06, 40, 140, lift=.006, rise=.022, thick=.022, bow=.15, keel=.010, hump=.014); G.add('Crest', p, plate_lods(p, 13, 9), sc(BONE, K), 'Head', feat=p.feat, dens=1.2)
eyes(G, D(.093, -.262, 1.515), V(.024, .044, .046) * S, -26, .5)
jaws(G, D(.03, -.345, 1.405), D(.006, -.425, 1.33), .018 * S, (.32, 0, .05), k=.4, nv=8, nu=7)
palps(G, [D(.018, -.36, 1.385), D(.034, -.395, 1.34), D(.03, -.40, 1.28), D(.015, -.39, 1.24)], .008 * S, k=.4)
antennae(G, D(.06, -.22, 1.62), D(.12, -.32, 1.76), D(.24, -.50, 1.84), .009 * S, k=.4, beads=12, club=1.2, thin=.5)
# ---- fungal antlers, forking twice, and their pods
POD = sac_mat('#5d8a24', '#c9e874', glow=.85); FUN = larval(tone=('#6e5a58', '#c4b49c'))
def pod(c, r): return blob(c, V(r, r, r * 1.25), xs=lambda p: 1 + .05 * np.cos(5 * np.arctan2(p[..., 1], p[..., 0])) * (1 - np.abs(p[..., 2])))
st = [[], [], []]; pods = []; rng = np.random.default_rng(11)
def ant(b, d, L, lv):
    tip = b + d * L; r = (.024, .0165, .011)[2 - lv] * S; w = unit(rng.normal(size=3)); sd = L * .07 * w; pa = Path([b - d * r * .8, b + d * L * .35 + sd, b + d * L * .7 - sd * .5, tip])
    st[2 - lv].append((sweep(pa, [(0, 0), (.02, r * 1.35), (.25, r), (.45, r * 1.12), (.6, r * .85), (.85, r * .95), (1, 0)]), 'Head'))
    if lv == 0: pods.append((pod(tip + d * .010 * S, .030 * S * rng.uniform(.8, 1.2)), 'Head')); return
    for tn in (-1, 1): ant(tip, unit(d + V(tn * .55 + .25, -.15 + rng.uniform(-.2, .2), .35)), L * .62, lv - 1)
    ant(tip, unit(d + V(.05, -.1, .5)), L * .55, lv - 1)
ant(D(.055, -.14, 1.61), unit(V(.40, -.12, 1.0)), .29 * S, 2)
for i, l in enumerate(st):
    kv = l[0][0].kv; G.add2(f'Antler{i}', None, ((8 - i, kv), (5, kv[[0, 1, 3, 6]]), (3, kv[[0, 1, 6]]) if i < 2 else None, (3, kv[[0, 1, 6]]) if i < 1 else None), sc(FUN, .4), None, inst=l, feat=lambda u, v: dict(crease=.5 * smooth(.5, 1, np.abs(np.sin(v * 25)))), dens=1.4)
G.add2('Pods', None, ((8, 5), (5, 4), (4, 3), (3, 2)), sc(POD, .35), None, inst=pods[::2], dens=1.4); G.add2('Pods2', None, ((8, 5), (5, 4), (4, 3), None), sc(POD, .35), None, inst=pods[1::2], dens=1.4)
# ---- veil: ragged strips
def strip(k, off, ln, out_, back, wd, th=.018):
    wd_ = unit(V(.72, .69, 0) if k else V(.5, .85, 0)); nn = V(wd_[1], -wd_[0], 0)
    def Q(v, t):
        rag = 1 - .20 * np.abs(np.sin((t * 2.5 + k * .37) * np.pi)) ** 1.5 * v; s = v * rag; w = wd * (.45 + .75 * np.sin(np.pi * clamp(.15 + .62 * s))) * (1 - .22 * np.exp(-((v - .7 + .05 * k) / .04) ** 2) * (t > .5) * (2 * t - 1))
        c = np.stack([off + out_ * s ** 1.5 + .025 * np.sin(5 * s + k), .11 + .02 * k + back * s ** .85, 1.385 - .030 * k - ln * s + .03 * np.sin(np.pi * s)], -1)
        return (c + wd_ * (w * (t - .5))[..., None] + nn * ((.020 * np.sin(t * 1.4 * 2 * np.pi + 3 * s + k) + .02 * np.sin(4 * s + 2 * k)) * smooth(0, .3, v))[..., None]) * S
    f = slab(lambda v, t: (Q(v, t), plate_normal(Q, v, t)), th, share=.5, edge=.04, edge_s=.02)
    def feat(u, v): t = np.where(u <= .5, u / .5, 1 - (u - .5) / .5); return dict(edge=np.minimum(np.minimum(t, 1 - t) * wd, np.minimum(v + .05, 1 - v) * ln) * S, rib=clamp(1 - np.abs(np.sin((t * 2 + .1 * np.sin(5 * v)) * np.pi)) / .07) * .8, v=v)
    f.feat = feat; return f
for k, a in enumerate(((.085, 1.30, .10, .44, .15), (.115, 1.22, .20, .30, .16), (.13, 1.26, .30, .14, .15), (.125, 1.02, .33, -.02, .12))):
    f = strip(k, *a); G.add2(f'Veil{k}', f, sheet_lods(lambda th, k=k, a=a: strip(k, *a, th), 9, 14, k == 0), sc(membrane('#3a2142', '#8f6488', '#24121f', cell=.06, rough=.45, team=lambda c: smooth(.60, .63, c.get('v')) * smooth(.77, .74, c.get('v'))), .8), 'Thorax', feat=f.feat, dens=.8)
cl = sweep(Path([D(.0, .125, 1.39), D(.10, .10, 1.385), D(.155, .02, 1.36), D(.12, -.06, 1.33)]), [(0, .024 * S), (.1, .030 * S), (.5, .034 * S), (.85, .026 * S), (1, 0)]); G.add2('Yoke', cl, ((9, 12), (6, 6), (4, 4), None), sc(BONE, K), 'Thorax', feat=lambda u, v: dict(edge=.03))
# ---- arms and fingers
P = [D(*p) for p in ((.09, -.02, 1.27), (.17, -.08, 1.30), (.42, -.34, 1.18), (.38, -.60, 1.255), (.335, -.72, 1.305))]; arm(G, 'L1', P, .36, mat=SH(), knee=BONE)
fi, fp = [], []
for o, up in ((-1, .10), (0, .20), (1, .12), (1.9, -.12)):
    d = unit(V(o * .30 - .05, -.8, .35 + up)); ln = (.205 if o < 1.5 else .13) * S; b = P[4] + V(o * .010, .0, 0); tip = b + d * ln; fi.append((sweep(Path([b - d * .01, b + d * ln * .45 + V(0, 0, .030), tip]), [(0, 0), (.02, .014 * S), (.3, .010 * S), (.42, .0135 * S), (.52, .009 * S), (.72, .011 * S), (1, 0)]), 'L1.tarsus')); fp.append((pod(tip + d * .010, .025 * S), 'L1.tarsus'))
kv = fi[0][0].kv; G.add2('Fingers', None, ((7, kv), (4, kv[[0, 1, 3, 6]]), (3, kv[[0, 1, 6]]), None), sc(SH(), .4), None, inst=fi, feat=lambda u, v: dict(edge=.02), dens=1.1); G.add2('Fingerpods', None, ((8, 5), (5, 4), (4, 3), None), sc(POD, .3), None, inst=fp, dens=1.3)
rng = np.random.default_rng(3); mo = [(blob(D(rng.uniform(-.5, .5), rng.uniform(-.5, .35), rng.uniform(1.3, 1.95)) * V(1, 1, .92), V(1, 1, 1) * .011 * S * rng.uniform(.6, 1.2)), 'Thorax') for _ in range(12)]; G.add('Motes', None, ((6, 4), (4, 3), None, None), sc(POD, .3), None, inst=mo)
leg(G, 'L2', [D(*p) for p in ((.10, .22, .84), (.20, .22, .85), (.50, .18, 1.00), (.655, .16, .42), (.69, .16, 0))], .60, thorns=4, mat=SH(), knee=BONE)
leg(G, 'L3', [D(*p) for p in ((.10, .42, .82), (.20, .46, .83), (.50, .60, .96), (.635, .66, .40), (.67, .70, 0))], .60, thorns=4, mat=SH(), knee=BONE)
if __name__ == '__main__': G.main(die=dict(roll=88, rest=('Trunk', 'Hips', 'Tergite', 'Head', 'Crest')))
