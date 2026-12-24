"""The Devourer: an ant-lion. A hunched red-brown body under a hump of lapping shoulder plates and spikes, a broad flat head
with two enormous toothed sickle jaws gaping over a lit throat, thick digging legs and a banded wedge of an abdomen."""
import sys, os; sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from giants import *
S = 1.2; K = 1.05; G = Giant('devourer', 'brood/devourer/devourer.glb'); G.ao_off = .015
def D(*a): return V(*a) * S
RD = ('#3a110b', '#7c2a18'); SH = lambda team=None, **k: sc(chitin(tone=RD, rim=.028, pit=.018, pit_h=.0014, team=team, **k), K)
ax = Path([D(0, .30, .56), D(0, .58, .53), D(0, .88, .455), D(0, 1.16, .36)]); Ra = lambda t: .31 * (.22 + .78 * np.sin(np.pi * (.12 + .82 * clamp(t))) ** .75)
abdomen(G, ax, Ra, S, .85, 7, (1, 3, 5), K, lambda t: chitin(tone=RD, rim=.026, pit=.016, pit_h=.0012, team=t), t0=.05, rise=.026)
sd = []
for i, t in enumerate((.30, .44, .58, .72)):
    for a in (18, 62):
        C, d, s_, u_ = ax.at(np.array(t + .06)); o = s_ * -np.cos(np.radians(a)) + u_ * np.sin(np.radians(a)); o = o * V(np.sign(o[0]) or 1, 1, 1); b = C + o * float(Ra(t)) * S * (.92 if a > 40 else 1.02); sd.append((spike(b, b + o * .055 * S + d * .055 * S, .020 * S, bend=o * .15, sink=.02, tip_r=.002, n=4), 'Abd'))
spikes(G, 'Backthorns', sd, sc(CLAW, .8), two=True, nu=5, nv=3, l2=False)
st = spike(D(0, 1.10, .385), D(0, 1.30, .31), .062 * S, bend=(0, 0, -.2), sink=.05, flare=.015, tip_r=.004, n=9); spikes(G, 'Stinger', [(st, 'Abd')], sc(horn_mat(rings=8), K), nu=10, nv=8, l3=True)
# ---- the hump
tp = Path([D(0, .42, .55), D(0, .16, .60), D(0, -.12, .59), D(0, -.36, .55)]); Rt = curve((0, .20), (.35, .285), (.68, .30), (1, .20)); RT = lambda t: (Rt(t) * S, Rt(t) * S * .84)
f = sweep(tp, [(0, 0)] + [(t, float(Rt(t)) * S * .94) for t in np.linspace(0, 1, 8)] + [(1, 0)], ry=.84); G.add('Chest', f, ((18, f.kv), (12, f.kv[::3]), (8, [0, .1, .5, .9, 1]), (5, [0, .15, .85, 1])), sc(flesh(fold=16, amp=.005), K), lambda P: (lambda h, a: {'Head': h, 'Abd': a, 'Thorax': 1 - h - a})(smooth(-.28, -.36, P[:, 1] / S) * .8, smooth(.30, .42, P[:, 1] / S) * .8), feat=lambda u, v: dict(len=.9), dens=.5)
for i, (a, b, l) in enumerate(((.34, -.08, 0), (.58, .18, .012), (.80, .42, .024), (1.02, .66, .036))):
    p = backplate(tp, RT, a, b, -16, 196, lift=.006 + l, rise=.050, thick=.030, bow=.12, flare=.04, keel=.02, hump=.014, lobes=.012); G.add(f'Shield{i}', p, plate_lods(p, 21, 7), SH(), 'Thorax', feat=p.feat)
p = backplate(tp, RT, .04, .98, 205, 335, lift=.0, rise=.012, thick=.026); G.add('Breast', p, plate_lods(p, 11, 6, l3=False), sc(chitin(tone=BLACKENED, rim=.026, pit=.015, mud=.5), K), 'Thorax', feat=p.feat, dens=.6)
c = spike(D(0, .02, .87), D(0, .10, 1.055), .058 * S, bend=(0, -.16, 0), sink=.06, flare=.02, tip_r=.003, n=8); spikes(G, 'Crest', [(c, 'Thorax')], sc(horn_mat(rings=8), K), nu=9, nv=7, l3=True)
sh = [(spike(D(*b), D(*t), r * S, bend=(.16, -.08, 0), sink=.06, flare=.02, tip_r=.003, n=8), 'Thorax') for b, t, r in (((.22, -.10, .765), (.37, -.02, .97), .054), ((.15, .15, .82), (.24, .25, 1.03), .050), ((.255, .10, .70), (.40, .19, .81), .040), ((.12, -.20, .815), (.17, -.16, .95), .036))]
spikes(G, 'Spikes', sh, sc(horn_mat(rings=8), K), two=True, nu=9, nv=7, l3=True)
# ---- head
hp = Path([D(0, -.24, .55), D(0, -.36, .59), D(0, -.52, .575), D(0, -.70, .50)]); hr = [(0, 0), (0, .15), (.10, .215), (.28, .262), (.45, .262), (.62, .235), (.66, .243), (.72, .22), (.86, .16), (.96, .09), (1, 0)]
skull(G, hp, [(t, r * S) for t, r in hr], K, chitin(tone=RD, rim=.026, pit=.015), lambda a, t: 1 + .08 * np.exp(-((np.abs(np.cos(a)) - .9) / .15) ** 2 - ((t - .55) / .2) ** 2), ry=.62, nu=24, brow=.66)
p = backplate(hp, lambda t: (curve(*hr[1:])(t) * S, curve(*hr[1:])(t) * S * .62), .78, .08, 28, 152, lift=.010, rise=.045, thick=.028, bow=.30, keel=.022, hump=.018, notch=-.05); G.add('Browplate', p, plate_lods(p, 15, 7), sc(KNEE, K), 'Head', feat=p.feat)
eyes(G, D(.232, -.475, .585), V(.044, .080, .050) * S, -24, K)
f = blob(D(0, -.665, .465), V(.125, .07, .055) * S); G.add('Throat', f, ((14, 8), (9, 6), (6, 4), None), sc(sac_mat(glow=.7), .8), 'Head')
J = spike(D(.165, -.60, .50), D(.022, -1.15, .60), .098 * S, bend=(.44, .0, .10), flat=.66, sink=.08, flare=.03, tip_r=.005, n=18, power=.75); spikes(G, 'Sickle', [(J, 'Mand.L')], sc(horn_mat('#4a1c0c', '#b56a28', '#1c0d08', rings=12, tip_at=.85), K), two=True, lods=((12, skn(J, np.linspace(.04, .97, 17))), (8, skn(J, np.linspace(.08, .94, 8))), (5, skn(J, [.25, .5, .75])), (3, skn(J, [.35, .7]))), dens=1.3)
te = []
for i, t in enumerate(np.linspace(.26, .88, 8)):
    C, d, s_, u_ = J.path.at(np.array(t)); o = s_ * -np.sign(s_[0]); r = float(np.interp(t, [0, .3, .6, .9, 1], [.098, .082, .058, .024, .005])) * S; ln = (.115 if i in (2, 5) else .062) * (1.15 - .5 * t) * S; b = C + o * r * .8; te.append((spike(b, b + o * ln + d * ln * .28, (.034 if i in (2, 5) else .024) * S * (1.1 - .4 * t), bend=d * .12, flat=.7, sink=.03, flare=.006, tip_r=.002, n=5), 'Mand.L'))
te = te[2:3] + te[:2] + te[3:]; spikes(G, 'Jawteeth', te, sc(horn_mat('#7a4a22', '#d8b070', '#2a150c', rings=4, tip_at=.9), .8), two=True, nu=7, nv=4)
palps(G, [D(.07, -.67, .435), D(.115, -.78, .40), D(.11, -.84, .33), D(.07, -.84, .28)], .021 * S, k=.9)
antennae(G, D(.12, -.54, .66), D(.18, -.64, .77), D(.30, -.86, .82), .018 * S, k=.8, beads=8, club=1.6, thin=.6)
# ---- digging legs
leg(G, 'L1', [D(*p) for p in ((.20, -.16, .46), (.28, -.18, .47), (.54, -.34, .60), (.67, -.52, .22), (.71, -.60, 0))], 1.22, claws=4, clawl=1.05, thorns=4, beads=3, mat=chitin(tone=RD, rim=.022, pit=.015, mud=.5))
leg(G, 'L2', [D(*p) for p in ((.22, .08, .46), (.30, .08, .47), (.60, .06, .62), (.75, .08, .22), (.785, .10, 0))], 1.12, thorns=4, beads=3, clawl=.7, mat=chitin(tone=RD, rim=.022, pit=.015, mud=.5))
leg(G, 'L3', [D(*p) for p in ((.20, .26, .44), (.28, .28, .45), (.56, .42, .58), (.70, .56, .22), (.74, .64, 0))], 1.12, thorns=4, beads=3, clawl=.7, mat=chitin(tone=RD, rim=.022, pit=.015, mud=.5))
if __name__ == '__main__': G.main()
