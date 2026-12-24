"""Spitting Gorge: the Brood's wall-breaker. A bloated acid-spitter on six pillar legs: a banded larval belly with acid
pockets glowing through the skin, a shielded forebody, a huge caged throat sac and a ringed gullet that flares into a
toothed mouth aimed like a mortar.    python gorge.py OUT_DIR [-v] [--no-tex]"""
from giants import *
G = Giant('spitting-gorge', 'siege/brood/spitting-gorge/spitting-gorge.glb'); K = 2.0; G.ao_off = .03
D = lambda *a: V(*a)
SHELL = lambda **k: sc(chitin(rim=.026, pit=.017, pit_h=.0012, **k), K)
DARK = sc(chitin(tone=BLACKENED, rim=.026, pit=.016, mud=.5), K); AMBER_ = sc(KNEE, K); HORN = sc(horn_mat(rings=9), K)
NB, NM, MO = D(0, -1.10, 2.30), D(0, -1.62, 3.05), D(0, -2.15, 3.80); AX = unit(MO - NM); SACC = D(0, -1.38, 2.25)
BODYW = along_y(['Thorax', 'Abd', 'Abd2'], [.40, 1.50], .35)
def rng_(s): return np.random.default_rng(s)
# ---- the belly
ax = Path([D(0, -.05, 1.50), D(0, .45, 1.50), D(0, 1.05, 1.42), D(0, 1.65, 1.30), D(0, 2.16, 1.16)]); Rb = curve((0, .80), (.12, .97), (.32, 1.14), (.52, 1.17), (.70, 1.04), (.86, .76), (.96, .42), (1, .16))
sag = lambda a, t: np.where(np.sin(a) < 0, 1 + .04 * np.sin(-a), 1 + .02 * np.sin(a)) + .012 * np.sin(3 * a + 9 * t) + .010 * np.sin(5 * a - 14 * t)
g = ringed(ax, lambda t: Rb(t) * .985, 8, g=.085, soft=True, ry=.89, xs=sag)
r_ = rng_(5); LV = [(u + r_.uniform(-.02, .02), (i + .5) / 8 + r_.uniform(-.01, .01), r_.uniform(.8, 1.25)) for i in range(1, 7) for u in ((.03, .10, .47, .40) if i % 2 else (.985, .065, .515, .435))]
def gf(u, v):
    r = g.feat(u, v); L = np.zeros(np.shape(u)); Q = np.zeros(np.shape(u))
    for lu, lt, sz in LV:          # pockets of acid under the skin
        d = np.hypot((np.mod(u - lu + .5, 1) - .5) * 2 * np.pi * 1.05 / (.115 * sz), (r['t'] - lt) * ax.length / (.135 * sz)); w = smooth(1.05, .6, d); k = w > L; L = np.maximum(L, w); Q = np.where(k, .5 + .5 * smooth(.8, .1, d), Q)
    r['larva'] = L * smooth(.10, .2, np.minimum(r['k'], 1 - r['k'])); r['lring'] = Q; return r
tb = lambda c: ((c.get('i') == 1) | (c.get('i') == 3) | (c.get('i') == 5)) * smooth(.12, .18, c.get('k') + .03 * noise(c.P, 5, 3, 3)) * smooth(.88, .82, c.get('k') + .03 * noise(c.P, 5, 3, 3))
G.add('Gaster', g, ((36, g.k0), (22, g.k1), (12, g.k2), (8, g.k3)), sc(larval(team=tb), K), BODYW, feat=gf, dens=1.0)
ed = np.linspace(.13, .93, 7)
for i in range(6):                 # amber ridge plates
    w = 50 - 5 * abs(i - 2.0); p = backplate(ax, lambda t: (Rb(t) * .985, Rb(t) * .985 * .895), ed[i], ed[i + 1] + .03, 90 - w, 90 + w, lift=-.004, rise=.085, thick=.040, bow=.45, flare=-.014, keel=.03, hump=.012, edge=.06)
    G.add(f'Dorsal{i}', p, plate_lods(p, 14, 7), AMBER_, BODYW, feat=p.feat, dens=.9)
G.add('Vent', blob(D(0, 2.12, 1.15), V(.22, .16, .20), xs=lambda p: 1 + .08 * np.sin(9 * np.arctan2(p[..., 2], p[..., 0]))), ((14, 8), (9, 5), (6, 4), None), sc(flesh(fold=16, amp=.004), K), 'Abd2', feat=lambda u, v: dict(len=.5), dens=.6)
# ---- forebody
f = sweep(Path([D(0, .55, 1.62), D(0, .10, 1.72), D(0, -.60, 1.76), D(0, -1.45, 1.80)]), [(0, 0), (0, .70), (.2, .86), (.5, .90), (.8, .74), (.96, .44), (1, 0)], ry=.90)
G.add('Chest', f, ((22, 11), (14, 7), (8, 5), (6, 3)), sc(flesh(fold=8, amp=.006), K), BODYW, feat=lambda u, v: dict(len=1.9), dens=.5)
tp = Path([D(0, .42, 1.74), D(0, 0, 1.78), D(0, -.60, 1.79), D(0, -1.25, 1.76)]); Rt = curve((0, .90), (.30, .985), (.62, .97), (1, .74)); RT = lambda t: (Rt(t), Rt(t) * .87)
for i, (a, b, l) in enumerate(((1.0, .60, .0), (.70, .28, .024), (.42, -.10, .048))):
    tm = band(.22, .80) if i == 1 else None
    p = backplate(tp, RT, a, b, -16, 196, lift=.008 + l, rise=.055, thick=.048, bow=.08, flare=.05, keel=.025, hump=.016, lobes=.014); G.add(f'Shield{i}', p, plate_lods(p, 21, 8), SHELL(team=tm), 'Thorax', feat=p.feat)
p = backplate(tp, lambda t: (Rt(t), Rt(t) * .85), .02, .98, 202, 338, lift=0, rise=.025, thick=.04, hump=.012); G.add('Breast', p, plate_lods(p, 11, 6, l3=False, l2=False), DARK, 'Thorax', feat=p.feat, dens=.6)
sh = []
for b, t, r in ((D(.70, -.52, 2.32), D(1.00, -.33, 2.98), .125), (D(.58, .02, 2.42), D(.80, .22, 3.10), .115)): sh.append((spike(b, t, r, bend=(.10, 0, .10), sink=.12, flare=.03, tip_r=.006, n=8), 'Thorax'))
spikes(G, 'Shoulderhorns', sh, HORN, two=True, nu=10, nv=8, l3=True)
# ---- the throat sac in its amber cage
NR = 7
def sacf(u, v):                    # pole axis along y, front pole at v = 0; it bulges between the ribs
    a = 2 * np.pi * u; th = np.pi * v; b = 1 + .030 * np.abs(np.sin(NR * a / 2)) ** .7 * np.sin(th) + .010 * np.sin(6 * th + 2 * a); s = np.sin(th) * b
    return SACC + np.stack([.97 * s * np.cos(a), -.86 * np.cos(th) * (1 + .02 * np.sin(3 * a) * np.sin(th)), .82 * s * np.sin(a) - .06 * np.sin(th) ** 2], -1)
G.add('Sac', sacf, ((35, 18), (21, 11), (14, 7), (7, 5)), sc(sac_mat(glow=.42), K), 'Sac', dens=1.05)
rb = []
for k in range(NR):
    v = np.linspace(.03, .74, 12); P = sacf(np.full(12, k / NR), v); o = unit((P - SACC) / V(.94, .74, .67)); rb.append((sweep(Path(np.r_[(P[0] - o[0] * .06)[None], P + o * .010, (P[-1] - o[-1] * .10)[None]]), [(0, 0), (0, .035), (.12, .050), (.5, .042), (.88, .052), (1, .035), (1, 0)], ry=1.15), 'Sac'))
G.add('Rib', None, ((7, np.r_[0, np.linspace(.03, .97, 12), 1]), (5, np.r_[0, np.linspace(.05, .95, 7), 1]), (3, [0, .08, .3, .5, .7, .92, 1]), None), sc(horn_mat('#5a2a0d', '#d8963c', '#7a3e14', rings=18, tip_at=.96), K), None, inst=rb, feat=lambda u, v: dict(t=v), dens=.9)
G.add('SacBoss', blob(sacf(np.array(0.), np.array(0.)) + D(0, -.005, 0), V(.15, .07, .15), xs=lambda p: 1 + .05 * np.cos(NR * np.arctan2(p[..., 2], p[..., 0]))), ((14, 8), (9, 5), (6, 4), None), AMBER_, 'Sac', feat=lambda u, v: dict(edge=.05), dens=.9)
hv = .30; hp = sacf(np.linspace(0, 1, 36), np.full(36, hv)); hp = SACC + (hp - SACC) * 1.012
G.add('Hoop', sweep(Path(hp, up=(0, -1, 0)), [(0, .040), (.5, .044), (1, .040)]), ((7, 35), (5, 21), (3, 14), None), AMBER_, 'Sac', feat=lambda u, v: dict(edge=.05, growth=np.sin(v * 150)), dens=.8)
# ---- neck and gullet
def nw(P):
    s = (P - NB) @ AX; h = smooth(-.30, .05, s); q = smooth(.80, 1.02, s); return {'Thorax': 1 - h, 'Neck': h * (1 - q), 'Gullet': h * q}
nk = Path([NB - AX * .45 + D(0, .10, 0), NB - AX * .10, NM - AX * .35, NM + AX * .16]); nr = ringed(nk, curve((0, .74), (.35, .68), (.7, .61), (1, .53)), 5, g=.13, soft=True, xs=lambda a, t: 1 + .02 * np.sin(3 * a + 8 * t))
G.add('Neck', nr, ((26, nr.k0), (16, nr.k1), (10, nr.k2), (7, nr.k3)), sc(larval(), K), nw, feat=nr.feat, dens=.9)
for i, (a, b) in enumerate(((.98, .60), (.70, .32), (.42, .02))):     # nape plates, each lapping the one below
    p = backplate(nk, lambda t: (curve((0, .74), (.35, .68), (.7, .61), (1, .53))(t),) * 2, b, a, 38, 142, lift=.004, rise=.07, thick=.036, bow=.40, keel=.03, hump=.012, edge=.06); G.add(f'Nape{i}', p, plate_lods(p, 11, 6, l3=False), SHELL(), nw, feat=p.feat, dens=.85)
L0, L1_ = -.16, 1.10; gp = Path([NM + AX * L0, NM + AX * L1_], up=(0, 1, 0)); T = lambda s: (s - L0) / (L1_ - L0)
pr = [(-.12, 0), (-.12, .47), (.0, .545), (.05, .50), (.25, .485), (.28, .555), (.335, .550), (.36, .505), (.60, .535), (.63, .610), (.685, .605), (.71, .575), (.84, .70), (.94, .845), (1.01, .945), (1.055, .965), (1.075, .925), (1.04, .855), (.94, .735), (.80, .60), (.62, .50), (.46, .45), (.46, 0)]
gu = sweep(gp, [(T(s), r) for s, r in pr], xs=lambda a, t: 1 + .035 * np.abs(np.cos(5 * a)) ** 4 * smooth(.99, .78, t) + .020 * np.sin(7 * a + 1) * smooth(.80, .95, t)); kv = gu.kv
def guf(u, v):
    t = gu.t_of(v); inn = v > kv[16]; s = L0 + t * (L1_ - L0); e = np.min([np.where(s < q + .01, q + .01 - s, 9) for q in (.0, .335, .685, 1.055)], 0); return dict(edge=np.where(inn, .3, e), inside=smooth(kv[15], kv[17], v), len=1.2, growth=np.sin(t * 70) * .5 * ~inn, s=s)
G.add('Gullet', gu, ((30, kv), (20, kv[[0, 1, 2, 3, 4, 5, 7, 8, 9, 11, 13, 15, 16, 18, 20, 21, 22]]), (12, kv[[0, 1, 5, 7, 9, 11, 13, 15, 17, 20, 22]]), (8, kv[[0, 1, 9, 15, 17, 22]])),
      blend_mat(SHELL(tone=RED, team=lambda c: smooth(.375, .395, c.get('s')) * smooth(.605, .585, c.get('s')) * (1 - c.get('inside'))), sc(flesh(tone=('#4a1c34', '#a0526a'), fold=22, amp=.005), K), 'inside'), 'Gullet', feat=guf, dens=1.1)
FR = frame(AX)
G.add('Pool', blob(NM + AX * .70, V(.555, .555, .085), FR, xs=lambda p: 1 + .10 * np.sin(5 * p[..., 0] + 3) * np.sin(6 * p[..., 1])), ((20, 8), (13, 6), (8, 4), (6, 3)), sc(sac_mat(glow=.75, hi='#c4e66a'), K), 'Gullet', dens=.8)
tt = []
for i in range(18):
    a = 2 * np.pi * (i + .5) / 18; o = V(1, 0, 0) * np.cos(a) + unit(np.cross(AX, V(1, 0, 0))) * np.sin(a); b = NM + AX * 1.00 + o * .855; tt.append((spike(b, b - o * (.20 if i % 2 else .27) + AX * .10, .058, bend=AX * .22, sink=.012, tip_r=.005, n=5), 'Gullet'))
spikes(G, 'Teeth', tt, sc(horn_mat('#8a6a42', '#e6d2a4', '#5a3a1c', rings=3), 1.2), nu=6, nv=4, l2=True)
o = unit(np.cross(AX, V(1, 0, 0))); b = NM + AX * .97 + V(.90, 0, 0); spikes(G, 'Liphorns', [(spike(b, b + AX * .42 + V(.20, 0, 0), .125, bend=(.28, 0, 0), sink=.10, flare=.03, tip_r=.006, n=8), 'Gullet')], HORN, two=True, nu=9, nv=7, l3=True)
eyes(G, D(.560, -1.76, 2.87), V(.075, .135, .120), -14, K, bone='Neck')
antennae(G, D(.50, -1.60, 2.92), D(.66, -1.86, 3.20), D(.92, -2.25, 3.34), .042, k=K, beads=8, club=1.5, thin=.6)
# ---- acid: strands off the lower lip, and the four blobs that Attack throws
DR = []
for k, (an, ln) in enumerate(((-66, .62), (-114, .56), (-90, .80))):
    a = np.radians(an); q = NM + AX * 1.05 + (V(1, 0, 0) * np.cos(a) + o * np.sin(a)) * .93
    f = sweep(Path([q + D(0, 0, .05), q - D(0, 0, ln * .5), q - D(0, 0, ln)], up=(0, 1, 0)), [(0, 0), (0, .060), (.10, .040), (.35, .020), (.65, .016), (.80, .034), (.91, .060), (.97, .042), (1, 0)]); w = lambda P, q=q, ln=ln, k=k: (lambda z: {'Gullet': 1 - z * .6, f'Drool{k + 1}': z * .6})(smooth(0, 1, (q[2] - P[:, 2]) / ln))
    DR.append((f, w))
G.add('Drool', None, ((8, DR[0][0].kv), (5, DR[0][0].kv[[0, 1, 3, 5, 6, 8]]), (3, DR[0][0].kv[[0, 1, 4, 6, 8]]), None), sc(sac_mat(glow=.8, hi='#c4e66a'), K), None, inst=DR, dens=.7)
for k, r in enumerate((.33, .29, .25, .19)):
    G.add(f'Acid{k + 1}', blob(MO - AX * (.10 + .17 * k), V(r, r, r * .9), xs=lambda p, k=k: 1 + .05 * np.sin(5 * p[..., 0] + k) + .04 * np.sin(6 * p[..., 1] + 2)), ((14, 9), (9, 6), (6, 4), (5, 3) if k == 0 else None), sc(sac_mat(glow=.8, hi='#c4e66a'), K), f'Spit{k + 1}', dens=.6)
# ---- pillar legs
for n, p in {'L1': ((.62, -1.00, 1.36), (.80, -1.02, 1.42), (1.02, -1.08, 1.74), (1.10, -1.12, .72), (1.14, -1.14, .0)), 'L2': ((.68, -.10, 1.32), (.88, -.11, 1.38), (1.06, -.15, 1.74), (1.12, -.17, .72), (1.16, -.18, .0)), 'L3': ((.64, .95, 1.22), (.84, .96, 1.30), (1.02, 1.02, 1.66), (1.08, 1.08, .68), (1.12, 1.10, .0))}.items():
    leg(G, n, [D(*q) for q in p], 2.45, thorns=4, beads=4, clawl=.85, claws=4)
for c in ('Cheer', 'Die', 'Hit', 'Idle', 'Run', 'Walk'): follow(G, c, [f'Spit{k}' for k in (1, 2, 3, 4)], 'Gullet')     # the old clips let the acid slide out of the throat
for n, c in (('L1', (1.02, -1.08, 1.74)), ('L2', (1.06, -.15, 1.74)), ('L3', (1.02, 1.02, 1.66))): kneeball(G, n, D(*c), 2.45)
if __name__ == '__main__': G.main()
