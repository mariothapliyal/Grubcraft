"""Mantid Reapers: upright praying mantises. A long slim neck-shield, a three-cornered head with great lime eyes, two spiked
grasping forelegs ending in long amber scythes, leaf wings folded over a banded abdomen."""
import sys, os; sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from giants import *
S = .95; G = Giant('mantid', 'brood/mantid/mantid.glb')
def D(*a): return V(*a) * S
K = .62      # surface features at this size
DARK = chitin(tone=('#2a1712', '#5a2e1c'), rim=.022, pit=.013, pit_h=.0009, mud=.3); SHELL = chitin(rim=.024, pit=.013, pit_h=.0009)
# abdomen
ab = Path([D(0, .30, .80), D(0, .62, .80), D(0, .98, .71), D(0, 1.315, .565)]); Ra = curve((0, .085), (.12, .13), (.38, .195), (.65, .185), (.88, .115), (1, .035))
f = ringed(ab, lambda t: Ra(t) * S, 8, ry=.86); G.add('Belly', f, tube_lods(f, 18, 12, 8, 6), sc(blend_mat(chitin(tone=BLACKENED, rim=.022, pit=.012, mud=.4), flesh(), 'skin'), K), 'Abd', feat=f.feat, dens=.7)
ed = np.linspace(.10, .965, 8)
for i in range(7):
    p = backplate(ab, lambda t: (Ra(t) * S * .99, Ra(t) * S * .86), ed[i], ed[i + 1] + .022, -8, 188, lift=.004, rise=.017, thick=.015, bow=.10, flare=.012, keel=.006)
    G.add(f'Tergite{i}', p, plate_lods(p, 15, 7, l3=i % 2 == 0), sc(chitin(rim=.024, pit=.013, pit_h=.0009, team=band() if i in (1, 3, 5) else None), K), 'Abd', feat=p.feat, dens=.85)
cer = spike(D(.035, 1.27, .575), D(.12, 1.42, .60), .016 * S, bend=(.15, 0, .1), sink=.02, xs=lambda a, t: 1 + .18 * np.abs(np.sin(t * 16)))
spikes(G, 'Cerci', [(cer, 'Abd')], CLAW, two=True, nu=6, nv=7)
# leaf wings, folded like a tent over the abdomen
def leaf(z0, x0, wide, y0, y1, droop):
    def Q(v, t):
        y = lerp(y0, y1, v); w = wide * np.sin(np.pi * clamp(v * .80 + .16) ** .8) ** .8 * (1 + .025 * np.sin(v * 31) * t); x = x0 * (1 - v * .6) + w * t - .012; s = clamp((y - .30) / 1.0)
        top = np.interp(y, [.30, .62, .98, 1.32], [.93, .99, .905, .69]) + z0; z = top - droop * w * t ** 1.7 + .012 * np.sin(v * 5 + 3 * t) * t; return D(1, 1, 1) * np.stack([x, y, z], -1)
    def QN(v, t): n = plate_normal(Q, v, t); return Q(v, t), n * np.sign(n[..., 2:3] + .3 * n[..., 0:1])
    g = slab(QN, .008, share=.6, edge=.03, edge_s=.03)
    def feat(u, v):
        t = np.where(u <= .6, u / .6, 1 - (u - .6) / .4); rib = 0
        for a in (.10, .24, .42, .62, .82): rib = np.maximum(rib, 1 - np.abs(t - a * (1 - .25 * v) - .05 * np.sin(v * 4)) / .012 * (1 if a > .11 else .6))
        return dict(edge=np.minimum(np.minimum(t, 1 - t) * .22, np.minimum(v, 1 - v) * .8), rib=clamp(rib), v=v)
    g.feat = feat; return g
W1 = leaf(.052, .02, .20, .36, 1.40, .62); W0 = leaf(.034, .03, .22, .42, 1.30, .80)
WM = membrane('#1c4a44', '#4f9384', '#123029', cell=.05, rough=.3, team=lambda c: smooth(.70, .74, c.get('v')) * smooth(.90, .86, c.get('v')))
G.add2('Wing', W1, ((slab_us(11, .6, .03, 3), slab_vs(12, .03)), (slab_us(8, .6, .03, 1), slab_vs(7, .03)), ([0, .3, .6, 1], [0, .15, .5, .85, 1]), ([0, .3, .6, 1], [0, .4, 1])), sc(WM, .8), 'Abd', feat=W1.feat, dens=1.0)
G.add2('Hindwing', W0, ((slab_us(8, .6, .03, 1), slab_vs(8, .03)), (slab_us(7, .6, .03, 1), 5), None, None), sc(membrane('#4a3a30', '#a98a66', '#2a1c16', cell=.04), .8), 'Abd', feat=W0.feat, dens=.6)
# trunk: soft core, hip shield, and the long neck-shield with a toothed margin
tp = Path([D(0, .52, .74), D(0, .30, .81), D(0, .16, .93), D(0, .03, 1.13), D(0, -.07, 1.31)]); Rt = curve((0, .06), (.2, .125), (.36, .125), (.5, .082), (.75, .062), (1, .05))
tw = lambda P: (lambda a, h: {'Abd': a, 'Head': h, 'Thorax': 1 - a - h})(smooth(.36, .50, P[:, 1] / S), smooth(1.27, 1.33, P[:, 2] / S))
f = sweep(tp, [(0, 0), (0, .06 * S)] + [(t, float(Rt(t)) * S) for t in np.linspace(.1, .95, 9)] + [(1, 0)]); G.add('Trunk', f, ((16, f.kv), (11, f.kv[::2] if len(f.kv) % 2 else np.r_[f.kv[::2], 1]), (7, [0, .1, .35, .6, 1]), (4, [0, .2, .6, 1])), sc(flesh(fold=30), K), tw, feat=lambda u, v: dict(len=tp.length), dens=.6)
Rs = lambda t: (Rt(t) * S * (1.18 + .25 * smooth(.45, .9, t)), Rt(t) * S * 1.16)
p = backplate(tp, Rs, .47, .985, -28, 208, lift=.006, rise=.010, thick=.018, flare=.022, keel=.012, lobes=.006, bow=-.03)
G.add('Neckshield', p, ((slab_us(19, .74, .05, 4), slab_vs(12, .06)), (slab_us(11, .74, .05, 2), slab_vs(7, .07)), ([0, .2, .37, .54, .74, 1], [0, .4, 1]), ([0, .25, .5, .74, 1], [0, 1])), sc(SHELL, K), 'Thorax', feat=p.feat, dens=1.1)
nt = []
for i, t in enumerate(np.linspace(.52, .93, 7)):
    C, dd, s_, u_ = tp.at(np.array(t)); o = unit(s_ * 1.0 - u_ * .25); b = C + o * (Rs(np.array(t))[0] + .012); nt.append((spike(b, b + (o * .8 + dd * .35) * .034 * (1 + .3 * (i % 2)), .009, sink=.006, n=3, tip_r=.0008), 'Thorax'))
spikes(G, 'Neckthorns', nt, sc(CLAW, .5), two=True, nu=5, nv=2, l2=False)
p = backplate(tp, lambda t: (Rt(t) * S * 1.22, Rt(t) * S * 1.12), .47, .06, -20, 200, lift=.010, rise=.012, thick=.018, hump=.012, keel=.008, bow=.08, flare=.01); G.add('Hipshield', p, plate_lods(p, 17, 7), sc(SHELL, K), 'Thorax', feat=p.feat)
f = blob(D(0, .27, .765), V(.150, .20, .105) * S); G.add('Sternum', f, ((14, 9), (10, 6), None, None), sc(DARK, K), 'Thorax', dens=.5)
# head: hangs from its broad crown down to the jaws
hp = Path([D(0, -.115, 1.475), D(0, -.165, 1.42), D(0, -.215, 1.35), D(0, -.255, 1.275), D(0, -.285, 1.215)], up=(0, -1, 0)); hr = [(0, 0), (.0, .05), (.05, .085), (.2, .118), (.38, .115), (.55, .088), (.72, .060), (.86, .048), (.96, .034), (1, 0)]
def hx(a, t): f_ = np.sin(a); return 1 - .20 * np.exp(-((f_ - 1) / .35) ** 2) * smooth(.05, .3, t) * smooth(.75, .5, t) + .10 * np.exp(-((np.abs(np.cos(a)) - .55) / .15) ** 2) * (f_ > 0) * smooth(.6, .3, t)
skull(G, hp, [(t, r * S) for t, r in hr], K, chitin(rim=.02, pit=.011, pit_h=.0007), hx, rx=1.12, ry=.74, nu=20, brow=.62)
eyes(G, D(.118, -.170, 1.405), V(.050, .068, .088) * S, -22, .8)
oc = [(blob(D(x, -.225 + .03 * abs(x) * 10 * .3, z), V(.013, .013, .013) * S), 'Head') for x, z in ((0, 1.395), (.032, 1.43), (-.032, 1.43))]
G.add('Ocelli', None, ((8, 5), (5, 4), None, None), sc(eye_mat(cell=.02), .5), None, inst=oc)
jaws(G, D(.042, -.262, 1.255), D(.004, -.345, 1.185), .022 * S, (.3, 0, .05), k=.4, nv=8)
palps(G, [D(.03, -.275, 1.235), D(.055, -.32, 1.20), D(.05, -.335, 1.15), D(.03, -.33, 1.12)], .0085 * S, k=.5)
antennae(G, D(.05, -.20, 1.44), D(.12, -.32, 1.60), D(.26, -.52, 1.665), .0105 * S, k=.5, beads=12, club=1, thin=.35)
# grasping forelegs
hip, co, kn, an, ft = [D(*p) for p in ((.10, -.02, 1.16), (.17, -.12, 1.24), (.30, -.52, 1.28), (.28, -.30, .92), (.26, -.26, .80))]
inner = Path([hip, co, kn, kn + (an - kn) * .25], straight=True); G.add2('FleshL1', sweep(inner, [(0, 0), (0, .046), (.3, .038), (.6, .034), (.88, .028), (1, 0)]), ((8, 9), (6, 5), None, None), sc(flesh(), .5), chain(['L1.coxa', 'L1.femur', 'L1.tibia'], [hip, co, kn, an], .02), feat=lambda u, v: dict(len=inner.length), dens=.5)
armour(G, 'CoxaL1', Path([hip, co], straight=True), [(0, .085), (.35, .10), (.8, .075), (1, .068)], -.12, 1.05, .60, SEG, 'L1.coxa', n=10, l3=False)
fp = Path([co, (co + kn) / 2 + V(0, 0, .035), kn]); armour(G, 'FemurL1', fp, [(0, .060), (.15, .088), (.38, .108), (.65, .088), (.88, .062), (1, .058)], .04, .96, .66, SEG, 'L1.femur', n=13, rx=.72, ry=1.12, xs=ridged(4, .12, .3), dens=1.2)
sp = []; dt = unit(kn - co)
for i, t in enumerate(np.linspace(.20, .88, 8)):
    for sd in (-1, 1):
        C, dd, s_, u_ = fp.at(np.array(t)); o = unit(-u_ + s_ * sd * .45); b = C + o * .052 * (1.05 - .3 * abs(t - .4)); ln = (.034 if i % 2 else .062) * (1 if sd > 0 else .8); sp.append((spike(b, b + (o + dt * .25) * ln, .0085, bend=dt * .1, sink=.006, tip_r=.0008, n=4), 'L1.femur'))
spikes(G, 'ReapSpines', sp, sc(CLAW, .5), two=True, nu=5, nv=3, l2=False)
bw = chain(['L1.tibia', 'L1.tarsus'], [kn, an, ft], .02); tip = ft + (ft - an) * .55 + V(-.01, .02, 0); bend_ = unit(np.cross(tip - kn, V(1, 0, 0)))
bl = spike(kn + V(0, .008, .012), tip, .046, bend=(.0, -.17, -.03), flat=.36, up=(1, 0, 0), sink=.02, tip_r=.0012, power=.62, n=14, flare=.01, xs=lambda a, t: 1 + .22 * np.exp(-((np.cos(a) * BSG - 1) / .22) ** 2) * np.maximum(0, np.sin(t * 13 * 2 * np.pi)) * smooth(.06, .12, t) * smooth(.95, .8, t))
BSG = 1.0; s0 = bl.path.at(np.array(.5))[2]; BSG = float(np.sign(s0[1])) or 1.0
G.add2('Scythe', bl, ((10, skn(bl, np.linspace(.03, .97, 27))), (7, skn(bl, np.linspace(.08, .95, 10))), (4, skn(bl, [.3, .6, .85])), (3, skn(bl, [.5]))), sc(horn_mat('#4a210c', '#d08a34', '#24110a', rings=10, tip_at=.8), .7), bw, feat=lambda u, v: dict(t=v), dens=1.5)
el = sweep(Path([kn - dt * .035, kn + dt * .03]), [(0, 0), (0, .046), (.3, .058), (.7, .052), (1, 0)]); G.add2('Elbow', el, ((9, el.kv), (6, el.kv), None, None), sc(KNEE, .5), 'L1.tibia')
leg(G, 'L2', [D(*p) for p in ((.12, .24, .74), (.22, .24, .74), (.50, .20, .96), (.64, .18, .40), (.67, .18, .0))], .56, thorns=5)
leg(G, 'L3', [D(*p) for p in ((.12, .50, .70), (.22, .52, .70), (.50, .60, .90), (.62, .66, .38), (.66, .70, .0))], .56, thorns=5)
if __name__ == '__main__': G.main()
