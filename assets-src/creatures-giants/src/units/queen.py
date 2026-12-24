"""The Queen-in-Waiting: a regal ant queen. A crown of seven horns, a raised plated bust, vestigial wings spread like a
mantle, a vast cream gaster with painted rings and lit egg glands, and two slim arms offering orbs of royal jelly."""
import sys, os; sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from giants import *
S = 1.15; K = .95; G = Giant('queen', 'brood/queen/queen.glb'); G.ao_off = .015
def D(*a): return V(*a) * S
SHELL = chitin(rim=.024, pit=.014, pit_h=.0009); ROYAL = chitin(rim=.020, pit=.014, pit_h=.0009, tone=('#7a3f12', '#c98630'), edge=('#d8a052', '#efd09a'))
# ---- gaster
ax = Path([D(0, .30, .67), D(0, .70, .60), D(0, 1.10, .52), D(0, 1.52, .435)]); R = lambda t: .50 * (.14 + .86 * np.sin(np.pi * (.045 + .945 * clamp(t))) ** .60)
g = ringed(ax, lambda t: float(R(t)) * S, 8, g=.10, soft=True, ry=.88, xs=lambda a, t: 1 + .012 * np.sin(3 * a + 9 * t) + .008 * np.sin(5 * a - 14 * t))
rng = np.random.default_rng(4); EG = [(c + rng.uniform(-.015, .015), (i + .5) / 8, rng.uniform(.8, 1.15)) for i in range(1, 7) for c in (.035, .465, .955, .545)]
def gf(u, v):
    r = g.feat(u, v); L = np.zeros(np.shape(u))
    for lu, lt, z in EG: L = np.maximum(L, smooth(1.1, .65, np.hypot((np.mod(u - lu + .5, 1) - .5) * 2 * np.pi * .47 * S / (.052 * z), (r['t'] - lt) * ax.length / (.066 * z))))
    r['larva'] = L * smooth(.1, .2, np.minimum(r['k'], 1 - r['k'])); r['lring'] = .8; return r
tb = lambda c: ((c.get('i') == 2) | (c.get('i') == 5)) * smooth(.10, .16, c.get('k') + .03 * noise(c.P, 10, 3, 3)) * smooth(.90, .84, c.get('k') + .03 * noise(c.P, 10, 3, 3))
G.add('Gaster', g, tube_lods(g, 34, 20, 12, 8), sc(larval(tone=('#b89a68', '#efe2b8'), team=tb), K), 'Abd', feat=gf)
ed = np.linspace(.05, .90, 7)
for i in range(6):
    w = 30 - 2 * abs(i - 2); p = backplate(ax, lambda t: (R(t) * S, R(t) * S * .88), ed[i], ed[i + 1] + .03, 90 - w, 90 + w, lift=.004, rise=.045, thick=.022, bow=.75, keel=.022, hump=.012, edge=.07, flare=-.008)
    G.add(f'Royal{i}', p, plate_lods(p, 11, 7), sc(ROYAL, K), 'Abd', feat=p.feat)
ov = spike(D(0, 1.47, .455), D(0, 1.70, .40), .115 * S, bend=(0, 0, -.16), sink=.05, flare=.03, tip_r=.010, n=9, xs=lambda a, t: 1 + .10 * np.abs(np.sin(t * 13)) * (1 - t)); spikes(G, 'Ovipositor', [(ov, 'Abd')], sc(horn_mat(rings=9), K), nu=11, nv=10, l3=True)
f = sweep(Path([D(0, .40, .64), D(0, .32, .74), D(0, .22, .82)]), [(0, 0), (.02, .10 * S), (.25, .125 * S), (.42, .085 * S), (.55, .115 * S), (.8, .13 * S), (1, 0)]); G.add('Petiole', f, ((14, f.kv), (9, f.kv), (6, f.kv[[0, 2, 5, 6]]), (4, f.kv[[0, 3, 6]])), sc(chitin(tone=BLACKENED, rim=0, pit=.013), K), lambda P: (lambda w: {'Abd': w, 'Thorax': 1 - w})(smooth(.29, .37, P[:, 1] / S)), dens=.7)
# ---- raised bust
tp = Path([D(0, .30, .76), D(0, .18, .87), D(0, .03, .97), D(0, -.14, 1.02)]); Rt = curve((0, .125), (.35, .168), (.7, .155), (1, .095))
f = sweep(tp, [(0, 0)] + [(t, float(Rt(t)) * S * .95) for t in np.linspace(0, 1, 8)] + [(1, 0)]); G.add('Bust', f, ((18, f.kv), (12, f.kv[::3]), (8, [0, .1, .5, .9, 1]), (5, [0, .15, .85, 1])), sc(blend_mat(flesh(fold=40), SHELL, 'one'), K), 'Thorax', feat=lambda u, v: dict(len=.4, one=smooth(.1, .3, np.abs(v - .5))), dens=.6)
RT = lambda t: (Rt(t) * S, Rt(t) * S)
for i, (a, b, l) in enumerate(((.42, -.04, 0), (.72, .26, .010), (1.0, .58, .020))):
    p = backplate(tp, RT, a, b, -22, 202, lift=.005 + l, rise=.028, thick=.022, bow=.14, flare=.022, keel=.014, hump=.010); G.add(f'Shield{i}', p, plate_lods(p, 19, 7), sc(ROYAL if i == 2 else SHELL, K), 'Thorax', feat=p.feat)
p = backplate(tp, RT, .10, .98, 212, 328, lift=.002, rise=.012, thick=.02, keel=.01, bow=.1); G.add('Breast', p, plate_lods(p, 11, 6, l3=False), sc(chitin(tone=BLACKENED, rim=.022, pit=.013), K), 'Thorax', feat=p.feat, dens=.7)
sh = [(spike(D(.15, y, z), D(.15, y, z) + D(.07, .06, .075), .028 * S, bend=(.1, 0, .1), sink=.04, flare=.01, tip_r=.002, n=6), 'Thorax') for y, z in ((.06, 1.04), (.19, .96))]; spikes(G, 'Shoulderspurs', sh, sc(horn_mat(rings=6), .7), two=True, nu=7, nv=5)
# ---- head and crown
hp = Path([D(0, -.12, 1.03), D(0, -.24, 1.075), D(0, -.38, 1.05), D(0, -.515, .955)]); hr = [(0, 0), (0, .085), (.08, .12), (.28, .155), (.48, .152), (.66, .118), (.70, .122), (.75, .105), (.88, .068), (.97, .036), (1, 0)]
skull(G, hp, [(t, r * S) for t, r in hr], .8, chitin(rim=.024, pit=.012, pit_h=.0007), lambda a, t: 1 - .10 * np.exp(-((np.sin(a) - .8) / .3) ** 2) * smooth(.6, 1, t), ry=.92, nu=22, brow=.70)
eyes(G, D(.128, -.325, 1.055), V(.042, .080, .056) * S, -20, .8)
band_ = Path([D(np.sin(a) * .150, -.225 + .015 * np.cos(2 * a), 1.075 + .155 * np.cos(a)) for a in np.radians(np.linspace(-98, 98, 15))], up=(0, 1, 0))
f = sweep(band_, [(0, 0), (.02, .018 * S)] + [(t, (.024 + .006 * np.abs(np.sin(t * 7 * np.pi))) * S) for t in np.linspace(.08, .92, 13)] + [(.98, .018 * S), (1, 0)], ry=1.5); G.add('CrownBand', f, ((8, f.kv), (5, f.kv[::2]), None, None), sc(ROYAL, .6), 'Head', feat=lambda u, v: dict(edge=.03, growth=np.sin(v * 120)))
cr = []
for i in range(7):
    a = np.radians(-72 + i * 24); b = D(np.sin(a) * .145, -.225, 1.075 + np.cos(a) * .155); h = .245 + .215 * (1 - abs(i - 3) / 3); tip = b + D(np.sin(a) * (.17 + .03 * abs(i - 3)), .02, h * (.65 + .35 * np.cos(a)))
    cr.append((spike(b, tip, (.030 + .010 * (1 - abs(i - 3) / 3)) * S, bend=(np.sin(a) * .16, .16, 0), sink=.03, flare=.014, tip_r=.0025, n=10), 'Head'))
cr = cr[3:4] + cr[:3] + cr[4:]; spikes(G, 'Crown', cr, sc(horn_mat('#6d3410', '#d49a48', '#3a1c0c', rings=14, tip_at=.95), .8), nu=9, nv=9, l3=True, dens=1.2)
jaws(G, D(.062, -.45, .985), D(.008, -.60, .925), .036 * S, (.36, 0, .06), k=.7, nv=10)
palps(G, [D(.03, -.48, .955), D(.055, -.53, .92), D(.05, -.555, .875), D(.03, -.55, .84)], .012 * S, k=.6)
antennae(G, D(.07, -.34, 1.16), D(.13, -.46, 1.34), D(.26, -.70, 1.42), .013 * S, k=.6, beads=12, club=1.5, thin=.6)
# ---- mantle wings
def wing(root, dr, ch, ln, wd, z0, th=.010):
    dr, ch = unit(np.array(dr, float)), unit(np.array(ch, float)); nn = unit(np.cross(dr, ch))
    def Q(v, t):
        rag = 1 - .10 * np.abs(np.sin(v * 11 * np.pi)) ** 3 * smooth(.3, .6, v) - .16 * np.exp(-((v - .56) / .035) ** 2) - .11 * np.exp(-((v - .80) / .03) ** 2); w = wd * (.16 + .84 * np.sin(np.pi * clamp(v * .72 + .10)) ** .9) * (1 - (1 - rag) * smooth(.55, 1, t)); s = ln * v * (1 - .10 * t * t)
        return (root + dr * s[..., None] + ch * (w * t)[..., None] + nn * (.035 * np.sin(5 * t + 3 * v) * v + .10 * v * v - .16 * t * t * wd * 2)[..., None] + V(0, 0, z0)) * S
    f = slab(lambda v, t: (Q(v, t), plate_normal(Q, v, t)), th, share=.5, edge=.03, edge_s=.03)
    def feat(u, v):
        t = np.where(u <= .5, u / .5, 1 - (u - .5) / .5); rib = 0
        for a in (.04, .22, .42, .64, .84): rib = np.maximum(rib, 1 - np.abs(t - a * (.35 + .65 * np.sqrt(np.maximum(v, 0)))) / .016)
        return dict(edge=np.minimum(np.minimum(t, 1 - t) * .25, np.minimum(v, 1 - v) * .8) * S, rib=clamp(rib), v=v)
    f.feat = feat; return f
w1 = lambda th=.010: wing(V(.09, .16, 1.03), (.42, .86, .20), (.66, -.16, -.30), .92, .36, 0, th); w2 = lambda th=.010: wing(V(.10, .22, .985), (.60, .72, .10), (.60, .10, -.42), .60, .24, 0, th); f, f2 = w1(), w2()
G.add2('Mantle', f, sheet_lods(w1, 9, 18), sc(membrane('#4a2c44', '#b98a86', '#2a1420', cell=.07, rough=.3), .9), 'Thorax', feat=f.feat, dens=.9); G.add2('Mantle2', f2, sheet_lods(w2, 6, 12)[:2] + (None, None), sc(membrane('#3a2438', '#9a6e78', '#241120', cell=.06, rough=.3), .9), 'Thorax', feat=f2.feat, dens=.7)
# ---- arms with jelly orbs, walking legs
P = [D(*p) for p in ((.12, -.10, .94), (.20, -.12, .96), (.40, -.26, .82), (.34, -.56, .92), (.28, -.66, 1.00))]; arm(G, 'L1', P, .46)
oc = D(.125, -.655, 1.00); f = blob(oc, V(.088, .088, .088) * S, xs=lambda p: 1 + .02 * np.sin(5 * p[..., 0] + 3 * p[..., 2])); G.add2('Orb', f, ((16, 11), (10, 7), (7, 4), (5, 3)), sc(sac_mat('#4f7a1c', '#c6e468', glow=.75), .6), 'L1.tarsus', dens=1.2)
fi = []
for z, y in ((.075, -.02), (.0, -.075), (-.075, -.01), (.0, .07)): b = P[4] + V(-.01, 0, z * .3); fi.append((spike(b, oc + D(-.005, y * 1.25, z * 1.25) + D(-.0, 0, 0), .013 * S, bend=(.25, y * 4, z * 4), sink=.015, tip_r=.0015, n=7), 'L1.tarsus'))
spikes(G, 'Fingers', fi, sc(CLAW, .6), two=True, nu=6, nv=6)
leg(G, 'L2', [D(*p) for p in ((.14, .18, .64), (.23, .18, .64), (.55, .14, .86), (.69, .12, .34), (.725, .12, 0))], .78, thorns=4)
leg(G, 'L3', [D(*p) for p in ((.14, .42, .60), (.23, .44, .60), (.54, .54, .80), (.67, .62, .32), (.705, .66, 0))], .78, thorns=4)
if __name__ == '__main__': G.main(die=dict(roll=104, rest=('Gaster', 'Shield')))
