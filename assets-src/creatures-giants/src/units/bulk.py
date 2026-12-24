"""Broodmother Bulk: a siege-mother. A small armoured forebody on six pillar legs drags a vast larval belly banded with team
paint, grubs glowing through its flanks, a ridge of amber plates, and a great flared launcher tube. Its size is the
test for every gate and passage, so the outline is held to the first model's box."""
import sys, os; sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from giants import *
S = 1.5; G = Giant('bulk', 'brood/bulk/bulk.glb'); K = 1.35; G.ao_off = .02
def D(*a): return V(*a) * S
SHELL = lambda team=None, **k: sc(chitin(rim=.028, pit=.019, pit_h=.0014, team=team, **k), K)
DARK = sc(chitin(tone=BLACKENED, rim=.028, pit=.016, mud=.5), K)
# ---- the belly
ax = Path([D(0, .13, .66), D(0, .55, .665), D(0, 1.05, .60), D(0, 1.50, .52), D(0, 1.80, .46)]); Rb = curve((0, .20), (.07, .37), (.22, .535), (.42, .585), (.62, .56), (.80, .455), (.93, .27), (1, .09))
sag = lambda a, t: np.where(np.sin(a) < 0, 1 + .035 * np.sin(-a) * 1.0, 1 + .02 * np.sin(a)) + .012 * np.sin(3 * a + 9 * t) + .010 * np.sin(5 * a - 14 * t)
g = ringed(ax, lambda t: Rb(t) * S * .985, 9, g=.085, soft=True, ry=.90, xs=sag)
rng = np.random.default_rng(5); LV = [(u + rng.uniform(-.015, .015), (i + .5) / 9 + rng.uniform(-.008, .008), rng.uniform(-.5, .5), rng.uniform(.85, 1.2)) for sd in (0, 1) for i in range(1, 8) for u in ([(.0, .085), (.985, .05)][i % 2] if sd == 0 else [(.5, .415), (.515, .45)][i % 2])]
def gf(u, v):
    r = g.feat(u, v); L = np.zeros(np.shape(u)); Q = np.zeros(np.shape(u))
    for lu, lt, an_, sz in LV:             # curled grubs under the skin
        du = (np.mod(u - lu + .5, 1) - .5) * 2 * np.pi * .52 * S; dv = (r['t'] - lt) * ax.length; x = (du * np.cos(an_) + dv * np.sin(an_)) / (.072 * S * sz); y = (dv * np.cos(an_) - du * np.sin(an_)) / (.046 * S * sz); y = y - .55 * (x ** 2 - .4)
        d = np.hypot(x, y); w = smooth(1.08, .72, d); k = w > L; L = np.maximum(L, w); Q = np.where(k, .5 + .5 * np.sin(x * 9), Q)
    r['larva'] = L * smooth(.10, .2, np.minimum(r['k'], 1 - r['k'])); r['lring'] = Q; return r
tb = lambda c: ((c.get('i') == 3) | (c.get('i') == 6)) * smooth(.10, .16, c.get('k') + .03 * noise(c.P, 8, 3, 3)) * smooth(.90, .84, c.get('k') + .03 * noise(c.P, 8, 3, 3))
G.add('Gaster', g, ((36, g.k0), (22, g.k1), (12, g.k2), (8, g.k3)), sc(larval(team=tb), K), 'Abd', feat=gf, dens=1.0)
# dorsal plates over it, each lapping the next
ed = np.linspace(.325, .93, 8)
for i in range(7):
    w = 52 - 2.5 * abs(i - 2.0) * 1.6
    p = backplate(ax, lambda t: (Rb(t) * S * .985, Rb(t) * S * .985 * .905), ed[i], ed[i + 1] + .035, 90 - w, 90 + w, lift=-.004, rise=.075, thick=.030, bow=.45, flare=-.012, keel=.022, hump=.010, edge=.06)
    G.add(f'Dorsal{i}', p, plate_lods(p, 14, 7), sc(KNEE, K), 'Abd', feat=p.feat, dens=.95)
ov = spike(D(0, 1.76, .465), D(0, 1.975, .42), .125 * S, bend=(0, 0, -.16), sink=.05, flare=.03, tip_r=.010, n=9, xs=lambda a, t: 1 + .10 * np.abs(np.sin(t * 13)) * (1 - t)); spikes(G, 'Ovipositor', [(ov, 'Abd')], sc(horn_mat(rings=9), K), nu=12, nv=11, l3=True)
# ---- forebody
f = sweep(Path([D(0, .30, .66), D(0, .10, .645), D(0, -.12, .61), D(0, -.36, .59)]), [(0, 0), (0, .20 * S), (.2, .27 * S), (.55, .285 * S), (.85, .215 * S), (1, 0)])
G.add('Chest', f, ((20, 10), (13, 6), (8, 4), (5, 3)), sc(flesh(fold=12, amp=.005), K), lambda P: (lambda h, a: {'Head': h, 'Abd': a, 'Thorax': 1 - h - a})(smooth(-.27, -.37, P[:, 1] / S), smooth(.14, .27, P[:, 1] / S)), feat=lambda u, v: dict(len=1.0), dens=.5)
tp = Path([D(0, .20, .635), D(0, .0, .63), D(0, -.20, .61), D(0, -.42, .575)]); Rt = curve((0, .27), (.35, .325), (.7, .295), (1, .20))
RT = lambda t: (Rt(t) * S, Rt(t) * S * .93)
for i, (a, b, l) in enumerate(((1.0, .60, .0), (.70, .28, .018), (.42, -.10, .036))):          # three shields, each over the one before
    p = backplate(tp, RT, a, b, -14, 194, lift=.006 + l, rise=.045, thick=.036, bow=.08, flare=.04, keel=.02, hump=.012, lobes=.012); G.add(f'Shield{i}', p, plate_lods(p, 21, 8), SHELL(), 'Thorax', feat=p.feat)
p = backplate(tp, lambda t: (Rt(t) * S, Rt(t) * S * .9), .02, .98, 200, 340, lift=.0, rise=.02, thick=.03, hump=.01); G.add('Breast', p, plate_lods(p, 11, 6, l3=False, l2=False), DARK, 'Thorax', feat=p.feat, dens=.6)
sh = []
for x, y, l in ((.235, -.16, .15), (.265, .04, .17)):
    b = D(x, y, .86 - .5 * abs(x - .2)); sh.append((spike(b, b + D(.09, .05, l), .050 * S, bend=(.12, 0, .05), sink=.07, flare=.016, tip_r=.003, n=7), 'Thorax'))
spikes(G, 'Shoulderhorns', sh, sc(horn_mat(rings=8), K), two=True, nu=9, nv=7)
# ---- head
hp = Path([D(0, -.28, .59), D(0, -.42, .615), D(0, -.56, .575), D(0, -.70, .49)]); hr = [(0, 0), (0, .13), (.06, .19), (.28, .232), (.48, .232), (.66, .195), (.70, .20), (.74, .175), (.88, .12), (.97, .06), (1, 0)]
skull(G, hp, [(t, r * S) for t, r in hr], K, chitin(tone=BLACKENED, rim=.03, pit=.014), lambda a, t: 1 - .10 * np.exp(-((np.sin(a) - .8) / .3) ** 2) * smooth(.6, 1, t) + .07 * np.exp(-((np.abs(np.cos(a)) - .85) / .16) ** 2 - ((t - .45) / .2) ** 2) * (np.sin(a) > 0), ry=.78, nu=24, brow=.70)
p = backplate(hp, lambda t: (curve(*hr[1:])(t) * S, curve(*hr[1:])(t) * S * .78),   .80, .12, 40, 140, lift=.012, rise=.05, thick=.030, bow=.30, keel=.02, hump=.02); G.add('Headplate', p, plate_lods(p, 15, 7), sc(KNEE, K), 'Head', feat=p.feat)
eyes(G, D(.200, -.560, .585), V(.044, .078, .054) * S, -22, K)
jaws(G, D(.105, -.62, .46), D(.012, -.835, .395), .072 * S, (.36, 0, .06), k=K, nv=12, nu=11)
palps(G, [D(.05, -.67, .42), D(.085, -.75, .37), D(.08, -.80, .31), D(.05, -.80, .26)], .021 * S, k=K)
f = blob(D(0, -.665, .455), V(.09, .06, .06) * S); G.add('Mouth', f, ((10, 6), (7, 4), None, None), sc(flesh(), K), 'Head', feat=lambda u, v: dict(len=.2), dens=.6)
antennae(G, D(.10, -.52, .70), D(.16, -.62, .80), D(.26, -.84, .84), .022 * S, k=K, beads=8, club=1.6, thin=.6)
# ---- launcher: ribbed tube, flared amber lip, a wet sac of acid loaded in its throat
lp = Path([D(0, .62, .86), D(0, .50, 1.03), D(0, .40, 1.21), D(0, .315, 1.40), D(0, .285, 1.47)]); L_ = lp.length
pr = [(0, 0), (0, .30), (.10, .255), (.20, .21), (.22, .235), (.27, .225), (.37, .185), (.39, .210), (.44, .200), (.55, .172), (.57, .197), (.62, .190), (.74, .185), (.84, .205), (.91, .245), (.955, .272), (.985, .270), (.985, .250), (.93, .222), (.82, .180), (.70, .155), (.62, .14), (.62, 0)]
lf_f = sweep(lp, [(t, r * S) for t, r in pr], xs=lambda a, t: 1 + .035 * np.abs(np.cos(4 * a)) ** 4 * smooth(.95, .7, t) + .022 * np.sin(7 * a + 1) * smooth(.80, .95, t)); kv = lf_f.kv
def lf(u, v):
    t = lf_f.t_of(v); inn = v > kv[16]; st = np.array([.20, .37, .55, .97]); e = np.min([np.where(t < s + .002, s + .002 - t, 9) for s in st], 0) * L_; return dict(edge=np.where(inn, .3, e), inside=inn * 1.0, len=L_, growth=np.sin(t * 90) * .5 * ~inn, t=t, v=t, inner=inn * 1.0)
G.add('Launcher', lf_f, ((26, kv), (17, kv[[0, 1, 3, 4, 6, 7, 9, 10, 12, 14, 15, 16, 18, 20, 21, 22]]), (10, kv[[0, 1, 5, 12, 15, 17, 20, 22]]), (6, kv[[0, 1, 9, 15, 17, 22]])), blend_mat(SHELL(team=lambda c: smooth(.625, .645, c.get('t')) * smooth(.79, .77, c.get('t')) * (1 - c.get('inside'))), sc(flesh(), K), 'inside'), 'Launch', feat=lf, dens=1.0)
tt = []
C, d_, s_, u_ = lp.at(np.array(.955))
for a in np.linspace(0, 2 * np.pi, 15)[:-1]:
    o = s_ * np.cos(a) + u_ * np.sin(a); b = C + o * .262 * S; tt.append((spike(b, b - o * .055 * S + d_ * .030 * S, .017 * S, bend=d_ * .25, sink=.02, tip_r=.002, n=4), 'Launch'))
spikes(G, 'Lipteeth', tt, sc(horn_mat('#8a6a42', '#e6d2a4', '#5a3a1c', rings=3), .8), nu=5, nv=3, l2=False)
f = blob(D(0, .345, 1.335), V(.142, .142, .13) * S, frame(d_)); G.add('Sac', f, ((16, 11), (10, 7), (7, 5), None), sc(sac_mat(glow=.45), K), 'Launch', dens=.9)
# ---- pillar legs
for n, p in {'L1': ((.26, -.26, .50), (.34, -.28, .51), (.66, -.40, .78), (.80, -.44, .30), (.84, -.46, .0)), 'L2': ((.28, .02, .50), (.36, .02, .51), (.72, .02, .80), (.86, .04, .30), (.895, .05, .0)), 'L3': ((.30, .36, .50), (.38, .38, .51), (.70, .52, .76), (.84, .62, .30), (.88, .66, .0))}.items():
    leg(G, n, [D(*q) for q in p], 1.42, thorns=4, beads=4, clawl=.62)
if __name__ == '__main__': G.main(die=dict(roll=104, rest=('Gaster', 'Shield')))
