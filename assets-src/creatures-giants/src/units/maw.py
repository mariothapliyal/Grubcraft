"""Colossus Maw: a giant armoured centipede-worm, a third of it reared up like a cobra and ending in a great round maw,
a flared rim, three rings of teeth turning inward, two curved fangs and a throat lit with Grub."""
import sys, os; sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from giants import *
G = Giant('maw', 'brood/maw/maw.glb'); K = 1.5; G.ao_off = .025; N = 22
Q = [V(0, y, z) for y, z in ((3.6, .10), (3.1, .14), (2.6, .20), (2.1, .28), (1.6, .40), (1.15, .60), (.80, .95), (.55, 1.35), (.38, 1.78), (.28, 2.20), (.18, 2.60))]
sp = Path(Q); ix = lambda t: np.interp(t, sp.knots, np.linspace(0, 1, 11))
def Rb(t): s = ix(t); return 1.6 * (.12 + .19 * np.sin(np.pi * np.minimum(1, s * 1.15) ** .9) ** .8 * (1 - .18 * s) + .04 * s)
W = chain(['B5', 'B4', 'B3', 'B2', 'B1', 'Root', 'F1', 'F2', 'F3', 'F4'], Q, .22)
at_ = lambda b: (lambda P, w=W(b[None] * V(0, 1, 1)): {k: np.full(len(P), x[0]) for k, x in w.items()})
g = ringed(sp, lambda t: float(Rb(t)) * .985 * (1 - .35 * smooth(.95, 1, t)), N, g=.12, soft=True, ry=.97, xs=lambda a, t: 1 + .012 * np.sin(5 * a + 20 * t))
def gf(u, v):
    r = g.feat(u, v); L = 0
    for c in (.0, .5, 1.0): L = np.maximum(L, smooth(1.1, .6, np.hypot((u - c + .012) * 2 * np.pi * .4 / .05, (r['k'] - .5) * sp.length / N / .042)))
    r['larva'] = L; r['lring'] = 1.0 * (L > .8); return r
G.add('Belly', g, ((22, g.k0), (12, g.k1), (8, g.kv[np.unique(np.r_[0, 1, np.arange(3, len(g.kv) - 3, 8), len(g.kv) - 2, len(g.kv) - 1])]), (5, g.k3)), sc(larval(tone=('#9c7c50', '#dccb9a')), K), W, feat=gf, dens=.8)
# back plates, each lapping the one behind it
PL = [backplate(sp, lambda t: (Rb(t), Rb(t) * .97), (k + 1.05) / N, (k - .32) / N, -4, 184, lift=.012, rise=.055, thick=.034, bow=.16, flare=.03, keel=.028, hump=.012, lobes=.008) for k in range(N - 1)]
TM = (3, 8, 13); lo = lambda f: ((slab_us(14, .74, .05, 4), slab_vs(6, .08)), (slab_us(8, .74, .05, 2), [0, .06, .5, .93, 1]), ([0, .2, .37, .54, .74, 1], [0, .5, 1]), ([0, .24, .5, .74, 1], [0, 1]))
for n, ks in (('PlateA', [k for k in range(N - 1) if k % 2 == 0 and k not in TM]), ('PlateB', [k for k in range(N - 1) if k % 2 and k not in TM]), ('PlateT', TM)):
    f = PL[ks[len(ks) // 2]]; ks = [ks[len(ks) // 2]] + [k for k in ks if k != ks[len(ks) // 2]]
    m = chitin(rim=.026, pit=.016, pit_h=.0012, team=band(.12, .86)) if n == 'PlateT' else chitin(rim=.022, pit=.016, pit_h=.0012, tone=('#54240e', '#a3591c'), edge=AMB['edge'])
    G.add(n, f, lo(f), sc(m, K), W, inst=[(PL[k], W) for k in ks], feat=f.feat, dens=1.5)
# short spines down the ridge of the reared neck
rs = []
for k in range(9, N - 1):
    C, d, s_, u_ = sp.at(np.array((k + .1) / N)); r = float(Rb((k + .1) / N)); b = C + u_ * (r + .07); rs.append((spike(b, b + u_ * .11 - d * .13, .045, bend=u_ * .12, sink=.05, tip_r=.004, n=5), at_(b)))
spikes(G, 'Spines', rs, sc(horn_mat(rings=6), K), nu=6, nv=4)
# legs: a jointed amber pair on every ring, the hind ones walking, the front ones hanging hooked
lg = [[], []]
for k in range(N):
    t = (k + .5) / N; C, d, s_, u_ = sp.at(np.array(t)); r = float(Rb(t)); x = V(1, 0, 0); z = C[2]; q = .55 + .45 * min(1, k / 6); up = smooth(.45, 1.0, z)
    b = C + x * r * .90 - u_ * r * .42; kn = b + x * (.17 * q) + u_ * .05 * q + d * .03; f1 = V(kn[0] + .05, C[1] - .04, .0); f2 = kn + (x * .10 - u_ * .95 + d * .25) * .23 * (1 - .25 * smooth(15, 21, k)); f = f1 * (1 - up) + f2 * up
    p = Path([b - x * .08, b + x * .02, (b + kn) / 2 + u_ * .03, kn, (kn + f) / 2 + x * .03, f]); a, c = p.knots[1], p.knots[3]
    pr = [(0, 0), (0, .050), (a, .062), (a + .03, .050), ((a + c) / 2, .058), (c - .03, .060), (c + .01, .044), (c + .05, .054), (c + .45 * (1 - c), .040), (c + .5 * (1 - c), .030), (.86, .026), (1, 0)]
    fn = sweep(p, [(t_, r_ * q * 1.0) for t_, r_ in pr]); fn.path = p; lg[k % 2].append((fn, at_(b)))
for i, (n, l) in enumerate(zip(('LegA', 'LegB'), lg)):
    f = l[5][0]; l = [l[5]] + l[:5] + l[6:]; kv = f.kv
    G.add2(n, f, ((7, kv), (5, kv[[0, 2, 5, 7, 9, 11]]), (3, kv[[0, 2, 6, 11]]), (3, kv[[0, 6, 11]]) if i else None), sc(blend_mat(chitin(tone=('#5a2a10', '#a5611f'), rim=0, pit=.01, mud=.35), CLAW, 'tip'), K), l[0][1], inst=l, feat=lambda u, v, f=f: dict(edge=.02 + .1 * np.abs(np.mod(f.t_of(v) * 3.2, 1) - .5), tip=smooth(.72, .9, f.t_of(v)), t=f.t_of(v)), dens=1.3)
cer = spike(V(.06, 3.55, .11), V(.24, 3.77, .05), .040, bend=(.2, 0, .1), sink=.05, n=6); spikes(G, 'Cerci', [(cer, 'B5')], sc(horn_mat(rings=6), K), two=True)
# ---- the maw
ax = unit(V(0, -.8, .6)); HP = Q[-1] + ax * .20; ux = V(1, 0, 0); uy = np.cross(ax, ux); Mh = Path([HP - ax * .44, HP + ax * .10], up=(0, 1, .2)); LM = Mh.length; d2 = lambda d: (d + .44) / LM
pr = [(-.44, 0), (-.44, .26), (-.36, .325), (-.24, .37), (-.22, .345), (-.10, .46), (-.02, .56), (-.04, .60), (.0, .66), (.045, .715), (.085, .705), (.095, .66), (.07, .615), (.02, .56), (-.03, .48), (-.09, .39), (-.15, .29), (-.20, .16), (-.205, 0)]
fl = sweep(Mh, [(d2(d), r) for d, r in pr], xs=lambda a, t: 1 + .016 * np.cos(14 * a) * smooth(.1, .5, t) + .010 * np.sin(5 * a + 1)); kv = fl.kv
def mf(u, v):
    inn = smooth(kv[11], kv[12], v); t = fl.t_of(v); e = np.minimum(np.where(t < d2(-.22), d2(-.22) - t, 9), np.where(v < kv[11], d2(.09) - t, 9)) * LM
    return dict(edge=np.maximum(e, 0) + inn * .3, inside=inn, len=LM, growth=np.sin(t * 70) * (1 - inn) * .6)
G.add('Flange', fl, ((42, kv), (22, kv[[0, 1, 3, 5, 6, 8, 9, 11, 13, 15, 17, 18]]), (13, kv[[0, 1, 5, 9, 11, 14, 17, 18]]), (8, kv[[0, 1, 9, 11, 17, 18]])), blend_mat(sc(chitin(rim=.05, pit=.018, pit_h=.0014, tone=('#5e2a10', '#a85f1f'), edge=AMB['edge']), K), sc(flesh(tone=('#4a1c30', '#b0626c'), fold=16, amp=.008), K), 'inside'), 'Head', feat=mf, dens=1.2)
for ri, (r, dp, n, L, r0) in enumerate(((.615, .06, 30, .21, .036), (.475, -.035, 22, .175, .033), (.335, -.125, 14, .13, .028))):
    te = []; rng = np.random.default_rng(ri)
    for i in range(n):
        a = 2 * np.pi * (i + .5 * ri) / n + rng.uniform(-.03, .03); o = ux * np.cos(a) + uy * np.sin(a); b = HP + ax * dp + o * r; l = L * rng.uniform(.8, 1.18)
        te.append((spike(b, b - o * l * .62 + ax * l * .72, r0, bend=ax * .16, sink=.04, tip_r=.003, n=5, flare=.006), 'Head'))
    spikes(G, f'Teeth{ri}', te, sc(horn_mat('#a88c60', '#efe0b8', '#7a5230', rings=5, tip_at=1.15, base_at=.04), K), nu=6, nv=3, l2=ri == 0, dens=.8)
f = blob(HP - ax * .165, (.215, .215, .085), frame(ax)); G.add('Throat', f, ((16, 9), (10, 6), (7, 4), (5, 3)), sc(sac_mat(glow=.6), K), 'Head')
fg = spike(HP + ux * .625 - ax * .06, HP + ux * .44 + ax * .47, .115, bend=ux * .22 + uy * .05, sink=.06, flare=.03, tip_r=.005, n=11); spikes(G, 'Fangs', [(fg, 'Head')], sc(horn_mat('#6a3412', '#c98a3c', rings=12), K), two=True, nu=11, nv=9, l3=True)
if __name__ == '__main__': G.main()
