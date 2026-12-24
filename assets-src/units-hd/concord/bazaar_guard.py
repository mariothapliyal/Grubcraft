"""Bazaar Guard: the best that merchants' money buys. White turban round a spiked brass helm, brass scale coat, team sleeves and sash, wide red
trousers, round brass shield, tasselled partisan."""
from grubfolk import *
U, M = start('Bazaar Guard', 'bazaar-guard', .52, .85, .58, {'nose/nose-hump-incr': .7, 'head/head-square': .4}, (.62, .50, .42))
M.head(stubble=.9); M.hair(top=1.735); M.beard(wide=.074, low=.165)
for s in 'LR': M.hand(s); M.forearm(s, mat='brass', off=.010); M.sleeve(s, 'team', x1=.40, r0=.096, r1=.070, grow=.16, cuffmat='red')
M.shirt('team', low=.90, neck=1.505, arm=.172); M.trousers('red', y1=.31, r0=.130, rk=.128, r1=.082, grow=.2); M.boots(mat='leather', r=.070, top=.30, toe=1.5)
# scale coat: overlapping rows from the arm holes to the thighs
tw = M.wt(M.m.arm < .5); ys = np.linspace(1.33, .84, 10); lw = legw(U, 1.0, .78)
for i, y in enumerate(ys):
    N = 26; hang = .036 * smooth(-y, -1.02, -.84); mat = 'brass' if i % 2 == 0 else 'steel'
    M.ring(f'Scale{i}', (y + .034, y - .036, 7), lambda a, t, h=hang, i=i: .020 + h + .012 * t + .0035 * np.abs(np.sin((a + (i % 2) * np.pi / N) * N / 2)) ** .4, mat, tw if y > 1.0 else lw, 190, n=156, sheet=True, th=.005, imp=1.25, g2=('ScaleA' if y > 1.02 else 'ScaleB', 'hull', 60), g3=('ScaleA' if y > 1.02 else 'ScaleB', 'hull', 22))
V, F = M.trunk; a = np.arctan2(V[:, 0], V[:, 2] - .035); y = V[:, 1]; keep = (y > 1.30) & (y < 1.462) & (np.abs(V[:, 0]) < .150 - .045 * smooth(y, 1.35, 1.45)); f = np.asarray(F); f = f[keep[f].all(1)]; us = np.unique(f); re = np.full(len(V), -1); re[us] = np.arange(len(us)); WV = (V + nz((V - [0, 1.2, .035]) * [1, .3, 1]) * .013)[us]; WV, WF, _ = modded(WV, re[f], [('SMOOTH', dict(factor=.5, iterations=8))]); WV, WF = soften(WV, WF, 30); U.add('Yoke', (WV, WF), 'leather_dark', tw, 700, sheet=True, th=.009, imp=1.3)
collar(U, 'brass', r=.096, k=.8, name='Gorget')
# team sash: three wraps, a knot and two long tails at the left hip
M.ring('Sash', (1.085, .985, 17), lambda a, t: .034 + .010 * np.abs(np.sin(t * np.pi * 3 + .15 * np.sin(a * 2))), 'team', 'Hips', 420, amp=.004, fold=4, mods=[('SOLIDIFY', dict(thickness=.008, offset=-1))], imp=1.5, g3=('Sash', 'hull', 18)); U.add('SashKnot', (lambda b: (cloth.puff(b[0], .006, 30), b[1]))(ball((.135, 1.035, .175), .032, 14, 10)), 'team', 'Hips', 80, g3=('drop',))
for k, (dx, ln) in enumerate(((.0, .36), (.045, .29))): band(U, f'SashTail{k}', bez([(.135 + dx * .3, 1.03, .185), (.150 + dx, .94, .222), (.155 + dx * 1.2, .85, .225), (.160 + dx * 1.2, 1.03 - ln, .215)], 18), np.interp(np.linspace(0, 1, 18), [0, .3, 1], [.016, .034, .040]), 'team', lw, 150, up=lambda i, q: np.array([.35, .1, 1.]), puff=.008, seed=k * 5, mods=[('SUBSURF', dict(levels=1))], imp=1.6, g3=(f'SashT', 'hull', 8))
# turban: wound linen rolls round a brass dome with a spike and a jewel
U.add('Dome', spun([(.0025, .225), (.006, .195), (.011, .172), (.024, .160), (.056, .145), (.082, .115), (.096, .075), (.100, .030)], n=72), 'brass', 'Head', 260, sheet=True, th=.006, imp=2, g2=('Turban', 'hull', 90), g3=('Turban', 'hull', 28)); rl = []
for i in range(7):
    R, y0, r, tl, ph = .112 + .014 * np.sin(i * 1.9), -.012 + i * .0165, .030, .024 * (1 if i % 2 else -1), i * .9; c = np.stack([np.sin(T_) * R * .95, y0 + tl * np.sin(T_ + ph), np.cos(T_) * R * 1.06], 1); q = np.linspace(0, 2 * np.pi, 11); V, F = grid(np.array([c + np.stack([np.sin(T_) * np.cos(p), 0 * T_ + np.sin(p) * .85, np.cos(T_) * np.cos(p)], 1) * r for p in q]), True); rl.append(fix(cloth.puff(V, .006, 24, i), F))
V, F = join(*rl); U.add('Turban', (V + HC, F), 'lace', 'Head', 1300, imp=1.9, g2=('Turban', 'hull', 90), g3=('Turban', 'hull', 28)); U.add('Jewel', join(ball(HC + [0, .045, .152], .017, 14, 10, (1, 1.3, .6)), ring(HC + [0, .045, .150], .020, .005, (0, 0, 1), 20, 6)), 'brass', 'Head', 90, imp=1.5, g2=('drop',), g3=('drop',))
props.plume(U, [HC + [0, .070, .150], HC + [0, .160, .140], HC + [.005, .240, .100], HC + [.010, .285, .030]], 'Head', mat='team', n=2, w=.026, name='Aigrette', seed=5, spread=.4)
# brass shield: rings and a pointed boss, team field between
U.add('Dish', tf(dish(.215, .055, .012, 64, rows=12), None, SC), 'brass', 'Shield', 360, dens=1.1, imp=1.4, g2=('Board', 'hull', 60), g3=('Board', 'hull', 24)); r_ = np.linspace(.095, .165, 5); V, F = grid(np.array([np.stack([np.sin(T_) * q, np.cos(T_) * q, np.full(72, .055 * (1 - (q / .215) ** 2) + (.005 if 0 < i < 4 else -.001))], 1) for i, q in enumerate(r_)]), True); V, F = outward(V, F, (0, 0, -1)); U.add('Field', (V + SC, F), 'team', 'Shield', 280, imp=1.4, g2=('Field', 'hull', 24), g3=('drop',))
U.add('Rims', join(*[tf(ring((0, 0, .055 * (1 - (q / .215) ** 2)), q, w, (0, 0, 1), 56, 8), None, SC) for q, w in ((.213, .011), (.168, .006), (.092, .006))]), 'brass', 'Shield', 620, g2=('drop',), g3=('drop',)); U.add('Boss', tf(tf(lathe([(.060, 0), (.056, .012), (.040, .030), (.018, .042), (.008, .060), (0, .078)], 28), rx(90)), None, SC + [0, 0, .046]), 'steel', 'Shield', 130, imp=1.5, g3=('Boss', 'hull', 10)); handle(U)
# partisan: broad winged blade, brass collar, team tassel
shaft(U, top=1.38, mat='wood_dark', wrap='red', butt='brass'); U.add('Partisan', on_spear(blade([(1.38, .014), (1.405, .070), (1.42, .078), (1.435, .040), (1.47, .046), (1.56, .038), (1.66, .021), (1.745, .001)], .011)), 'steel', 'Weapon', 150, imp=3, g3=('spearhead', 'hull', 8)); U.add('Socket', on_spear(lathe([(.0170, 1.24), (.024, 1.245), (.021, 1.27), (.022, 1.33), (.030, 1.35), (.022, 1.37), (.015, 1.41)], 16)), 'brass', 'Weapon', 130, g2=('drop',), g3=('drop',)); tassel(U, 1.24, .20)
if __name__ == '__main__': U.build(sys.argv[1] if len(sys.argv) > 1 else '/tmp/cc/out/bazaar-guard')
