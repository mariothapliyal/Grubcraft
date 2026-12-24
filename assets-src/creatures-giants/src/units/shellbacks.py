"""Shellbacks: living bastions. A low wide dome of seven overlapping plates like a pill-bug's, a small head under an amber
brow plate, six short splayed legs, and a ridge of amber lances against anything in the air."""
import sys, os; sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from giants import *
S = .95; G = Giant('shellbacks', 'brood/shellbacks/shellbacks.glb'); K = .95
def D(*a): return V(*a) * S
SH = lambda team=None: sc(chitin(tone=('#3d130c', '#7a2a17'), rim=.030, pit=.020, pit_h=.0015, team=team, wear=1.2, ribs=lambda c: -.0014 * smooth(.6, 1, c.get('rib')) * smooth(0, .02, c.get('edge'))), K)
bw = along_y(['Thorax', 'Abd'], [.45 * S], .12 * S)
ax = Path([D(0, -.40, .43), D(0, .10, .45), D(0, .60, .43), D(0, .965, .36)]); Rr = curve((0, .36), (.15, .49), (.4, .565), (.62, .545), (.82, .42), (.95, .26), (1, .16))
R = lambda t: (Rr(t) * S, Rr(t) * S * .80)
# soft underside with belly plates
core = Path([D(0, -.36, .40), D(0, .2, .41), D(0, .90, .36)]); f = ringed(core, lambda t: float(Rr(.03 + .93 * t)) * S * .88, 7, ry=1.0, xs=lambda a, t: np.where(np.sin(a) < 0, 1 - .50 * np.abs(np.sin(a)) ** 1.2, 1 - .28 * np.sin(a)))
G.add('Belly', f, tube_lods(f, 20, 13, 8, 5), sc(blend_mat(chitin(tone=BLACKENED, rim=.022, mud=.7), flesh(), 'skin'), K), bw, feat=f.feat, dens=.5)
ed = np.array([.005, .165, .315, .465, .61, .745, .87, .992])
for i in range(7):
    p = backplate(ax, R, ed[i], ed[i + 1] + .030, -24, 204, lift=.004, rise=.036, thick=.034, bow=.06, flare=.050, lobes=.010, hump=.010, keel=.010, edge=.04)
    G.add(f'Plate{i}', p, ((slab_us(23, .74, .04, 4), slab_vs(8, .07)), (slab_us(13, .74, .04, 2), slab_vs(5, .07)), ([0, .08, .22, .37, .52, .66, .74, 1], [0, .5, 1]), ([0, .15, .37, .59, .74, 1], [0, 1])), SH(band(.20, .80) if i in (2, 4) else None), 'Thorax' if i < 4 else 'Abd', feat=p.feat, dens=1.0)
# knobs along each plate's back edge, larger toward the middle
kn = []
for i in range(7):
    t = ed[i + 1] + .030 - .022
    for j, a in enumerate(np.radians([30, 48, 66])):
        C, d_, s_, u_ = ax.at(np.array(t)); r1, r2 = R(np.array(min(t, 1.))); q = C + s_ * (r1 + .030) * np.cos(a) + u_ * (r2 + .030) * np.sin(a); o = unit(s_ * np.cos(a) + u_ * np.sin(a)); kn.append((spike(q, q + (o + d_ * .9) * .030, .021, sink=.012, n=3, tip_r=.004), 'Thorax' if i < 4 else 'Abd'))
spikes(G, 'Knobs', kn, sc(CLAW, .8), two=True, nu=6, nv=2, l2=False, lods=((6, skn(kn[0][0], [.5])), (4, skn(kn[0][0], [])), None, None))
# amber brow plate over the head
bp = Path([D(0, -.16, .52), D(0, -.30, .50), D(0, -.44, .45), D(0, -.52, .40)]); p = backplate(bp, lambda t: (curve((0, .46), (.5, .42), (1, .34))(t) * S, curve((0, .365), (.5, .30), (1, .15))(t) * S), .0, .97, 26, 154, lift=.03, rise=.02, thick=.030, bow=.06, flare=.03, keel=.02, hump=.01)
G.add('Brow', p, plate_lods(p, 19, 9), sc(KNEE, 1.3), 'Thorax', feat=p.feat)
# neck and head
f = sweep(Path([D(0, -.10, .38), D(0, -.28, .355), D(0, -.42, .35)]), [(0, 0), (0, .19), (.4, .20), (.8, .15), (1, 0)]); G.add('Neck', f, ((14, 7), (9, 4), None, None), sc(flesh(fold=22), K), lambda P: (lambda h: {'Head': h, 'Thorax': 1 - h})(smooth(-.22, -.36, P[:, 1] / S)), feat=lambda u, v: dict(len=.35), dens=.5)
hp = Path([D(0, -.28, .35), D(0, -.42, .355), D(0, -.55, .335), D(0, -.68, .285)]); hr = [(0, 0), (0, .10), (.08, .15), (.3, .178), (.5, .175), (.70, .145), (.76, .150), (.80, .128), (.93, .085), (.985, .04), (1, 0)]
skull(G, hp, [(t, r * S) for t, r in hr], .8, chitin(tone=BLACKENED, rim=.03, pit=.013), lambda a, t: 1 - .10 * np.exp(-((np.sin(a) - .8) / .3) ** 2) * smooth(.6, 1, t) + .05 * np.sin(3 * a + 1.5) * smooth(.8, .3, t), ry=.78, nu=20, brow=.76)
eyes(G, D(.142, -.505, .365), V(.036, .062, .042) * S, -22, .8)
jaws(G, D(.075, -.625, .265), D(.012, -.815, .215), .046 * S, (.34, 0, .06), k=.85, nv=10)
palps(G, [D(.045, -.65, .245), D(.075, -.72, .20), D(.07, -.755, .15), D(.045, -.76, .11)], .014 * S, k=.8)
antennae(G, D(.09, -.58, .38), D(.15, -.70, .50), D(.26, -.88, .52), .020 * S, k=.8, beads=7, club=1.5, thin=.6)
# the anti-air lances, each out of a swollen socket
la, so = [], []
for x, ys in ((0.0, (.02, .27, .52, .75)), (.27, (.13, .42, .69))):
    for y in ys:
        t = float(np.interp(y, ax.C[:, 1] / S, ax.t)); r1, r2 = R(np.array(t)); z = ax.at(np.array(t))[0][2] + (r2 + .022) * np.sqrt(1 - (x * S / r1) ** 2); b = V(x * S, y * S, z); o = unit(V(x * 1.4, -.15, 1.0)); L = (.21 if x == 0 else .175) * S
        lx = [mirf, None] if x else [None]
        for m in lx:
            a = spike(b, b + o * L, .036, bend=(0, .10, 0), sink=.05, tip_r=.0015, flare=.016, n=8, xs=lambda a, t: 1 + .10 * np.abs(np.cos(1.5 * a)) ** 5); q = sweep(Path([b - o * .035, b + o * .028]), [(0, 0), (0, .070), (.45, .064), (.75, .056), (1.0, .046), (.98, .036), (.6, .02), (.6, 0)])
            la.append((mirf(a) if m else a, 'Spines')); so.append((mirf(q) if m else q, 'Thorax' if y < .5 else 'Abd'))
spikes(G, 'Lances', la, sc(horn_mat('#5a2a0d', '#d8963c', '#2a150c', rings=9), .9), nu=9, nv=8, l3=True)
G.add('Sockets', so[0][0], ((10, so[0][0].kv), (7, [0, .2, .5, 1]), None, None), sc(chitin(rim=.012), .8), 'Thorax', inst=so, feat=lambda u, v: dict(edge=np.abs(v - .72) * .1))
for n, p in {'L1': ((.28, -.12, .34), (.36, -.14, .34), (.62, -.18, .34), (.76, -.22, .15), (.82, -.24, .0)), 'L2': ((.30, .18, .34), (.38, .18, .34), (.66, .14, .36), (.82, .16, .15), (.88, .17, .0)), 'L3': ((.28, .46, .34), (.36, .48, .34), (.62, .50, .34), (.76, .56, .15), (.82, .60, .0))}.items():
    leg(G, n, [D(*q) for q in p], .86, thorns=3, beads=3, clawl=.62)
if __name__ == '__main__': G.main()
